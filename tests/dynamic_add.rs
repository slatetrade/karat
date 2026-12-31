use karat::{
  DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U28, U38, U96, U160, U308, U1024},
  u1024,
};
use num_bigint::BigInt;

/// Reference exact add/sub oracle returning `Ok((coeff, scale))` or `Err(DynamicDecimalError)`.
fn reference_combine(
  a_coeff: &BigInt,
  a_scale: i32,
  b_coeff: &BigInt,
  b_scale: i32,
  subtract: bool,
  signed: bool,
  digits: u32,
) -> Result<(BigInt, i32), DynamicDecimalError> {
  let target = a_scale.max(b_scale);
  let ten = BigInt::from(10_u32);
  let max_mag = ten.pow(digits) - 1_u32;
  let rhs = if subtract { -b_coeff } else { b_coeff.clone() };
  let gap_a = u32::try_from(i64::from(target) - i64::from(a_scale)).unwrap();
  let gap_b = u32::try_from(i64::from(target) - i64::from(b_scale)).unwrap();
  let aligned_a = if *a_coeff == BigInt::from(0_u32) {
    BigInt::from(0_u32)
  } else {
    a_coeff * ten.pow(gap_a)
  };
  let aligned_b = if rhs == BigInt::from(0_u32) {
    BigInt::from(0_u32)
  } else {
    rhs * ten.pow(gap_b)
  };
  let total = aligned_a + aligned_b;
  if !signed && total < BigInt::from(0_u32) {
    return Err(DynamicDecimalError::Negative);
  }
  if total.magnitude() > max_mag.magnitude() {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((total, target))
}

#[test]
fn const_add_sub_neg_abs() {
  const A: D18 = match D18::parse("12.34") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const B: D18 = match D18::parse("0.006") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const SUM: D18 = match A.try_add(&B) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const DIFF: D18 = match A.checked_sub(&B) {
    Some(v) => v,
    None => panic!("valid"),
  };
  const NEG: D18 = match A.try_neg() {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const ABS: D18 = NEG.abs();
  const CHECKED_NEG: Option<D18> = A.checked_neg();

  assert_eq!(SUM.into_parts(), (12_346, 3));
  assert_eq!(DIFF.into_parts(), (12_334, 3));
  assert_eq!(NEG.into_parts(), (-1_234, 2));
  assert_eq!(ABS.into_parts(), (1_234, 2));
  assert_eq!(CHECKED_NEG.unwrap().into_parts(), (-1_234, 2));
}

#[test]
fn d2_boundary_cancellation_and_strict_rejections() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;

  // D=2 gives `1 @ -2 - 99 @ 0 = 1 @ 0` (gap == D cancellation).
  let one_e2 = D2::from_parts(1, -2).unwrap();
  let ninety_nine = D2::from_parts(99, 0).unwrap();
  assert_eq!(one_e2.try_sub(&ninety_nine).unwrap().into_parts(), (1, 0));
  assert_eq!(ninety_nine.try_sub(&one_e2).unwrap().into_parts(), (-1, 0));
  assert_eq!(
    one_e2
      .try_add(&ninety_nine.try_neg().unwrap())
      .unwrap()
      .into_parts(),
    (1, 0)
  );

  // D=2 rejects 9.9 + 0.1 (no implicit normalization to 10 @ 0).
  let nine_nine = D2::parse("9.9").unwrap();
  let zero_one = D2::parse("0.1").unwrap();
  assert_eq!(
    nine_nine.try_add(&zero_one).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(nine_nine.checked_add(&zero_one), None);

  // D=2 rejects [99, 1, -1] at scale 0 (first failing prefix stops).
  let seq = [
    D2::from_parts(99, 0).unwrap(),
    D2::from_parts(1, 0).unwrap(),
    D2::from_parts(-1, 0).unwrap(),
  ];
  assert_eq!(
    D2::try_sum(seq).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(D2::checked_sum(seq), None);

  // Reordered [99, -1, 1] succeeds cleanly.
  let ok_seq = [
    D2::from_parts(99, 0).unwrap(),
    D2::from_parts(-1, 0).unwrap(),
    D2::from_parts(1, 0).unwrap(),
  ];
  assert_eq!(D2::try_sum(ok_seq).unwrap().into_parts(), (99, 0));

  // gap > D cannot cancel into range.
  let one_e3 = D2::from_parts(1, -3).unwrap();
  assert_eq!(
    one_e3.try_sub(&ninety_nine).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    ninety_nine.try_sub(&one_e3).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Exact cancellation produces positive zero at the finest scale.
  let a = D2::from_parts(5, 1).unwrap();
  let b = D2::from_parts(50, 2).unwrap();
  let cancelled = a.try_sub(&b).unwrap();
  assert_eq!(cancelled.into_parts(), (0, 2));
  assert!(!cancelled.is_negative());

  // Unsigned D=2: gap == D cancellation, dominance Negative vs OutOfRange, negation, abs.
  let u_one_e2 = U2Dec::from_parts(1, -2).unwrap();
  let u_99 = U2Dec::from_parts(99, 0).unwrap();
  assert_eq!(u_one_e2.try_sub(&u_99).unwrap().into_parts(), (1, 0));
  assert_eq!(
    u_99.try_sub(&u_one_e2).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Unsigned negative dominance when gap > D and when scaled coarse > 2M.
  let u_zero_hi = U2Dec::from_parts(0, 5).unwrap();
  let u_one_lo = U2Dec::from_parts(1, 0).unwrap();
  assert_eq!(
    u_zero_hi.try_sub(&u_one_lo).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    u_one_lo.try_sub(&u_zero_hi).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  let u_99_hi = U2Dec::from_parts(99, 5).unwrap();
  assert_eq!(
    u_99_hi.try_sub(&u_one_lo).err(),
    Some(DynamicDecimalError::Negative)
  );
  let u_two_e2 = U2Dec::from_parts(2, -2).unwrap();
  assert_eq!(
    u_99.try_sub(&u_two_e2).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Unsigned negation: zero keeps its scale; nonzero returns Negative.
  let u_zero_neg_scale = U2Dec::from_parts(0, -7).unwrap();
  assert_eq!(u_zero_neg_scale.try_neg().unwrap().into_parts(), (0, -7));
  assert_eq!(
    u_one_lo.try_neg().err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(u_one_lo.checked_neg(), None);
  assert_eq!(u_one_lo.abs().into_parts(), (1, 0));
}

#[test]
fn extreme_scales_zeros_and_sum_conventions() {
  // Zero at i32::MAX plus a coarse nonzero must overflow (gap > D), not drop the zero's scale.
  let zero_max = D18::from_parts(0, i32::MAX).unwrap();
  let coarse = D18::from_parts(1, 0).unwrap();
  assert_eq!(
    zero_max.try_add(&coarse).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    coarse.try_add(&zero_max).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // Zero at i32::MIN plus a fine nonzero needs no shift of the zero.
  let zero_min = D18::from_parts(0, i32::MIN).unwrap();
  let fine = D18::from_parts(42, i32::MAX).unwrap();
  assert_eq!(
    zero_min.try_add(&fine).unwrap().into_parts(),
    (42, i32::MAX)
  );
  // Two zeros take max(s, t).
  assert_eq!(
    zero_min.try_add(&zero_max).unwrap().into_parts(),
    (0, i32::MAX)
  );
  assert_eq!(
    zero_min.try_sub(&zero_max).unwrap().into_parts(),
    (0, i32::MAX)
  );

  // Sum conventions: empty -> 0 @ 0; single negative-scale item preserves its negative scale.
  let empty: [D18; 0] = [];
  assert_eq!(D18::try_sum(empty).unwrap().into_parts(), (0, 0));
  assert_eq!(D18::checked_sum(empty).unwrap().into_parts(), (0, 0));

  let neg_scale = [D18::from_parts(7, -5).unwrap()];
  assert_eq!(D18::try_sum(neg_scale).unwrap().into_parts(), (7, -5));
  assert_eq!(
    D18::try_sum(neg_scale.iter()).unwrap().into_parts(),
    (7, -5)
  );

  // Signed negation and abs preserve extreme scales.
  let min_scale = D18::from_parts(-999_999_999_999_999_999, i32::MIN).unwrap();
  assert_eq!(
    min_scale.try_neg().unwrap().into_parts(),
    (999_999_999_999_999_999, i32::MIN)
  );
  assert_eq!(
    min_scale.abs().into_parts(),
    (999_999_999_999_999_999, i32::MIN)
  );
}

#[test]
fn bigint_oracle_across_small_and_wide_storages() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;

  // Sweep signed D=2 combinations around gap 0..=3 and boundary magnitudes.
  let signed_vals: &[(i8, i32)] = &[
    (0, -2),
    (0, 0),
    (0, 2),
    (1, -2),
    (-1, -2),
    (2, -2),
    (99, 0),
    (-99, 0),
    (50, 1),
    (-50, 1),
    (1, 2),
    (-1, 2),
  ];
  for &(ac, asc) in signed_vals {
    let a = D2::from_parts(ac, asc).unwrap();
    for &(bc, bsc) in signed_vals {
      let b = D2::from_parts(bc, bsc).unwrap();
      for subtract in [false, true] {
        let got = if subtract {
          a.try_sub(&b)
        } else {
          a.try_add(&b)
        };
        let expected = reference_combine(
          &BigInt::from(ac),
          asc,
          &BigInt::from(bc),
          bsc,
          subtract,
          true,
          2,
        );
        match (got, expected) {
          (Ok(v), Ok((ec, es))) => {
            assert_eq!(BigInt::from(v.into_parts().0), ec);
            assert_eq!(v.scale(), es);
          }
          (Err(ge), Err(ee)) => assert_eq!(ge, ee),
          (g, e) => {
            panic!("mismatch a=({ac},{asc}) b=({bc},{bsc}) sub={subtract}: got={g:?} exp={e:?}")
          }
        }
      }
    }
  }

  // Sweep unsigned D=2 combinations.
  let unsigned_vals: &[(u8, i32)] = &[
    (0, -2),
    (0, 0),
    (0, 2),
    (1, -2),
    (2, -2),
    (99, 0),
    (50, 1),
    (1, 2),
  ];
  for &(ac, asc) in unsigned_vals {
    let a = U2Dec::from_parts(ac, asc).unwrap();
    for &(bc, bsc) in unsigned_vals {
      let b = U2Dec::from_parts(bc, bsc).unwrap();
      for subtract in [false, true] {
        let got = if subtract {
          a.try_sub(&b)
        } else {
          a.try_add(&b)
        };
        let expected = reference_combine(
          &BigInt::from(ac),
          asc,
          &BigInt::from(bc),
          bsc,
          subtract,
          false,
          2,
        );
        match (got, expected) {
          (Ok(v), Ok((ec, es))) => {
            assert_eq!(BigInt::from(v.into_parts().0), ec);
            assert_eq!(v.scale(), es);
          }
          (Err(ge), Err(ee)) => assert_eq!(ge, ee),
          (g, e) => panic!(
            "unsigned mismatch a=({ac},{asc}) b=({bc},{bsc}) sub={subtract}: got={g:?} exp={e:?}"
          ),
        }
      }
    }
  }

  // D=38 gap == 38 exact cancellation in u128: `1 @ 0 - (10^38 - 1) @ 38 = 1 @ 38`.
  let d38_one = D38::from_parts(1, 0).unwrap();
  let d38_max_frac = D38::parse(&format!("0.{}", "9".repeat(38))).unwrap();
  assert_eq!(
    d38_one.try_sub(&d38_max_frac).unwrap().into_parts(),
    (1, 38)
  );
  assert_eq!(
    d38_max_frac.try_sub(&d38_one).unwrap().into_parts(),
    (-1, 38)
  );

  // Compact 96-bit [u32; 3] (`U28`) gap == 28 cancellation.
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  let c_one = Compact28::parse("1").unwrap();
  let c_max_frac = Compact28::parse(&format!("0.{}", "9".repeat(28))).unwrap();
  assert_eq!(
    c_one.try_sub(&c_max_frac).unwrap().to_string(),
    format!("0.{}1", "0".repeat(27))
  );
  assert_eq!(
    c_max_frac.try_sub(&c_one).unwrap().abs(),
    c_one.try_sub(&c_max_frac).unwrap()
  );

  // Wide [u32; 5] (U38) and [u64; 4] (D76) and [u64; 16] (D307) and u1024 (U308) gap == D
  // cancellations and binary-carry dominance checks.
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  let w32_one = Wide32::parse("1").unwrap();
  let w32_frac = Wide32::parse(&format!("0.{}", "9".repeat(38))).unwrap();
  assert_eq!(
    w32_one.try_sub(&w32_frac).unwrap().as_repr().to_string(),
    "1"
  );
  assert_eq!(w32_one.try_sub(&w32_frac).unwrap().scale(), 38);

  let d76_one = D76::parse("1").unwrap();
  let d76_frac = D76::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  let d76_diff = d76_one.try_sub(&d76_frac).unwrap();
  assert_eq!(d76_diff.as_repr().to_string(), "1");
  assert_eq!(d76_diff.scale(), 76);
  assert_eq!(
    D76::parse("2").unwrap().try_sub(&d76_frac).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // D307 signed and U308 unsigned (u1024 and Uint<U1024, [u32; 32]>) gap == D cancellation.
  let d307_one = D307::parse("1").unwrap();
  let d307_frac = D307::parse(&format!("0.{}", "9".repeat(307))).unwrap();
  let d307_diff = d307_one.try_sub(&d307_frac).unwrap();
  assert_eq!(d307_diff.as_repr().to_string(), "1");
  assert_eq!(d307_diff.scale(), 307);

  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let max_frac_str = format!("0.{}", "9".repeat(308));
  let m64_one = Max64::parse("1").unwrap();
  let m64_frac = Max64::parse(&max_frac_str).unwrap();
  let m64_diff = m64_one.try_sub(&m64_frac).unwrap();
  assert_eq!(m64_diff.as_repr().to_string(), "1");
  assert_eq!(m64_diff.scale(), 308);
  assert_eq!(
    m64_frac.try_sub(&m64_one).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    Max64::parse("2").unwrap().try_sub(&m64_frac).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  let m32_one = Max32::parse("1").unwrap();
  let m32_frac = Max32::parse(&max_frac_str).unwrap();
  let m32_diff = m32_one.try_sub(&m32_frac).unwrap();
  assert_eq!(m32_diff.as_repr().to_string(), "1");
  assert_eq!(m32_diff.scale(), 308);
  assert_eq!(
    m32_frac.try_sub(&m32_one).err(),
    Some(DynamicDecimalError::Negative)
  );
}

fn sum_and_ops_generic<T: VariableScale>(items: &[&str]) -> T {
  let parsed: Vec<T> = items.iter().map(|s| T::parse(s).unwrap()).collect();
  let total = T::try_sum(&parsed).unwrap();
  let doubled = total.try_add(&total).unwrap();
  let back = doubled.try_sub(&total).unwrap();
  assert_eq!(back, total);
  back.abs()
}

#[test]
fn generic_variable_scale_add_and_sum() {
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  assert_eq!(
    sum_and_ops_generic::<Compact28>(&["-1.50", "0.25", "-0.750"]).to_string(),
    "2.000"
  );
  assert_eq!(
    sum_and_ops_generic::<DynamicDecimal<U18, u64>>(&["1.25", "2.750"]).to_string(),
    "4.000"
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_add_sub_neg_abs_and_sum() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
  type BoxedUnsigned = DynamicDecimal<U76, Uint<U256, Box<[u64; 4]>>>;

  let b_items = [
    BoxedSmall::parse("1.25").unwrap(),
    BoxedSmall::parse("-0.250").unwrap(),
    BoxedSmall::parse("9.0").unwrap(),
  ];
  let b_sum = BoxedSmall::try_sum(&b_items).unwrap();
  assert_eq!(b_sum.to_string(), "10.000");
  assert_eq!(b_sum.try_neg().unwrap().to_string(), "-10.000");
  assert_eq!(b_sum.try_neg().unwrap().abs().to_string(), "10.000");

  let r_one = RcWide::parse("1").unwrap();
  let r_frac = RcWide::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  let r_diff = r_one.try_sub(&r_frac).unwrap();
  assert_eq!(r_diff.as_repr().to_string(), "1");
  assert_eq!(r_diff.scale(), 76);
  // Empty sum on heap returns 0 @ 0; single negative-scale item preserves its scale.
  assert_eq!(
    RcWide::try_sum(core::iter::empty::<RcWide>())
      .unwrap()
      .scale(),
    0
  );
  let single = [RcWide::parse("5e4").unwrap()];
  assert_eq!(RcWide::try_sum(&single).unwrap().scale(), -4);

  let u_small = BoxedUnsigned::parse("1").unwrap();
  let u_big = BoxedUnsigned::parse("2").unwrap();
  assert_eq!(
    u_small.try_sub(&u_big).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(u_small.try_neg().err(), Some(DynamicDecimalError::Negative));
  assert_eq!(
    BoxedUnsigned::parse("0.00")
      .unwrap()
      .try_neg()
      .unwrap()
      .scale(),
    2
  );

  // Shared Rc results always own their own allocation, even when unchanged.
  type RcUnsigned = DynamicDecimal<U76, Uint<U256, Rc<[u64; 4]>>>;
  let rc_pos = RcWide::parse("12.34").unwrap();
  let rc_pos_abs = rc_pos.abs();
  assert_eq!(rc_pos_abs.scale(), 2);
  let rc_pos_ptr: Rc<[u64; 4]> = rc_pos_abs.into_parts().0.into();
  assert!(Rc::try_unwrap(rc_pos_ptr).is_ok());
  assert_eq!(rc_pos.to_string(), "12.34");

  let rc_zero = RcWide::parse("0.00").unwrap();
  let rc_zero_abs = rc_zero.abs();
  assert_eq!(rc_zero_abs.scale(), 2);
  let rc_zero_abs_ptr: Rc<[u64; 4]> = rc_zero_abs.into_parts().0.into();
  assert!(Rc::try_unwrap(rc_zero_abs_ptr).is_ok());
  let rc_zero_neg = rc_zero.try_neg().unwrap();
  assert_eq!(rc_zero_neg.scale(), 2);
  let rc_zero_neg_ptr: Rc<[u64; 4]> = rc_zero_neg.into_parts().0.into();
  assert!(Rc::try_unwrap(rc_zero_neg_ptr).is_ok());
  assert_eq!(rc_zero.to_string(), "0.00");

  let rc_u = RcUnsigned::parse("9.50").unwrap();
  let rc_u_abs = rc_u.abs();
  assert_eq!(rc_u_abs.scale(), 2);
  let rc_u_abs_ptr: Rc<[u64; 4]> = rc_u_abs.into_parts().0.into();
  assert!(Rc::try_unwrap(rc_u_abs_ptr).is_ok());
  assert_eq!(rc_u.to_string(), "9.50");

  let rc_u_zero = RcUnsigned::parse("0.000").unwrap();
  let rc_u_neg = rc_u_zero.try_neg().unwrap();
  assert_eq!(rc_u_neg.scale(), 3);
  let rc_u_neg_ptr: Rc<[u64; 4]> = rc_u_neg.into_parts().0.into();
  assert!(Rc::try_unwrap(rc_u_neg_ptr).is_ok());
  assert_eq!(rc_u_zero.to_string(), "0.000");
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_add_and_sum() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  type ArcUnsigned = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let items = [
    ArcWide::parse("10.5").unwrap(),
    ArcWide::parse("-0.50").unwrap(),
  ];
  assert_eq!(ArcWide::try_sum(&items).unwrap().to_string(), "10.00");

  let pos = ArcWide::parse("12.34").unwrap();
  let pos_abs = pos.abs();
  assert_eq!(pos_abs.scale(), 2);
  let pos_ptr: Arc<[u64; 4]> = pos_abs.into_parts().0.into();
  assert!(Arc::try_unwrap(pos_ptr).is_ok());
  assert_eq!(pos.to_string(), "12.34");

  let s_zero = ArcWide::parse("0.00").unwrap();
  let s_zero_neg = s_zero.try_neg().unwrap();
  assert_eq!(s_zero_neg.scale(), 2);
  let s_zero_ptr: Arc<[u64; 4]> = s_zero_neg.into_parts().0.into();
  assert!(Arc::try_unwrap(s_zero_ptr).is_ok());
  assert_eq!(s_zero.to_string(), "0.00");

  let u_val = ArcUnsigned::parse("9.50").unwrap();
  let u_abs = u_val.abs();
  assert_eq!(u_abs.scale(), 2);
  let u_abs_ptr: Arc<[u64; 4]> = u_abs.into_parts().0.into();
  assert!(Arc::try_unwrap(u_abs_ptr).is_ok());
  assert_eq!(u_val.to_string(), "9.50");

  let u_zero = ArcUnsigned::parse("0.000").unwrap();
  let u_neg = u_zero.try_neg().unwrap();
  assert_eq!(u_neg.scale(), 3);
  let u_neg_ptr: Arc<[u64; 4]> = u_neg.into_parts().0.into();
  assert!(Arc::try_unwrap(u_neg_ptr).is_ok());
  assert_eq!(u_zero.to_string(), "0.000");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_add_and_sum() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  type TriUnsigned = DynamicDecimal<U76, Uint<U256, triomphe::Arc<[u64; 4]>>>;
  let items = [
    TriWide::parse("3.25").unwrap(),
    TriWide::parse("0.750").unwrap(),
  ];
  assert_eq!(TriWide::try_sum(&items).unwrap().to_string(), "4.000");

  let pos = TriWide::parse("12.34").unwrap();
  let pos_abs = pos.abs();
  assert_eq!(pos_abs.scale(), 2);
  let pos_ptr: triomphe::Arc<[u64; 4]> = pos_abs.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(pos_ptr).is_ok());
  assert_eq!(pos.to_string(), "12.34");

  let s_zero = TriWide::parse("0.00").unwrap();
  let s_zero_neg = s_zero.try_neg().unwrap();
  assert_eq!(s_zero_neg.scale(), 2);
  let s_zero_ptr: triomphe::Arc<[u64; 4]> = s_zero_neg.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(s_zero_ptr).is_ok());
  assert_eq!(s_zero.to_string(), "0.00");

  let u_val = TriUnsigned::parse("9.50").unwrap();
  let u_abs = u_val.abs();
  assert_eq!(u_abs.scale(), 2);
  let u_abs_ptr: triomphe::Arc<[u64; 4]> = u_abs.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(u_abs_ptr).is_ok());
  assert_eq!(u_val.to_string(), "9.50");

  let u_zero = TriUnsigned::parse("0.000").unwrap();
  let u_neg = u_zero.try_neg().unwrap();
  assert_eq!(u_neg.scale(), 3);
  let u_neg_ptr: triomphe::Arc<[u64; 4]> = u_neg.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(u_neg_ptr).is_ok());
  assert_eq!(u_zero.to_string(), "0.000");
}
