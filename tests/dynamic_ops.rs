use std::panic::{AssertUnwindSafe, catch_unwind};

use karat::{
  DynamicDecimal, Int, Uint,
  aliases::{D18, D28, D38, D76, D307},
  typenum::{U2, U28, U38, U96, U160, U308, U1024},
  u1024,
};

#[test]
#[allow(clippy::op_ref, reason = "the operators on references are under test")]
fn native_and_array_all_ownership_shapes_and_order() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;

  // Non-commutative `&x - y` and `&x % y` across all 4 ownership shapes, including independent
  // lifetimes.
  let a = D18::parse("-5.50").unwrap();
  let b = D18::parse("2").unwrap();
  assert_eq!((a + b).into_parts(), (-350, 2));
  assert_eq!((a + &b).into_parts(), (-350, 2));
  assert_eq!((&a + b).into_parts(), (-350, 2));
  assert_eq!((&a + &b).into_parts(), (-350, 2));

  assert_eq!((a - b).into_parts(), (-750, 2));
  assert_eq!((a - &b).into_parts(), (-750, 2));
  assert_eq!((&a - b).into_parts(), (-750, 2));
  assert_eq!((&a - &b).into_parts(), (-750, 2));
  assert_eq!((&b - a).into_parts(), (750, 2));

  assert_eq!((a * b).into_parts(), (-1100, 2));
  assert_eq!((a * &b).into_parts(), (-1100, 2));
  assert_eq!((&a * b).into_parts(), (-1100, 2));
  assert_eq!((&a * &b).into_parts(), (-1100, 2));

  assert_eq!((a % b).into_parts(), (-150, 2));
  assert_eq!((a % &b).into_parts(), (-150, 2));
  assert_eq!((&a % b).into_parts(), (-150, 2));
  assert_eq!((&a % &b).into_parts(), (-150, 2));
  assert_eq!((&b % a).into_parts(), (200, 2));

  // Signed Neg on value and reference preserves scale (including zero).
  assert_eq!((-a).into_parts(), (550, 2));
  assert_eq!((-&a).into_parts(), (550, 2));
  let zero_scaled = D18::from_parts(0, -5).unwrap();
  assert_eq!((-zero_scaled).into_parts(), (0, -5));
  assert_eq!((-&zero_scaled).into_parts(), (0, -5));

  // Independent lifetimes for `&T op &T`.
  let outer = D18::parse("10.25").unwrap();
  let sum_inner = {
    let inner = D18::parse("0.005").unwrap();
    &outer + &inner
  };
  assert_eq!(sum_inner.into_parts(), (10_255, 3));

  // Assignments on inline native.
  let mut acc = D18::parse("10.5").unwrap();
  acc += D18::parse("0.25").unwrap();
  assert_eq!(acc.into_parts(), (1075, 2));
  acc -= &D18::parse("0.75").unwrap();
  assert_eq!(acc.into_parts(), (1000, 2));
  acc *= &D18::parse("0.5").unwrap();
  assert_eq!(acc.into_parts(), (5000, 3));
  acc %= D18::parse("3").unwrap();
  assert_eq!(acc.into_parts(), (2000, 3));

  // Unsigned inline operators (no Neg).
  let ua = U2Dec::parse("9.5").unwrap();
  let ub = U2Dec::parse("2").unwrap();
  assert_eq!((&ua - ub).into_parts(), (75, 1));
  assert_eq!((&ua % ub).into_parts(), (15, 1));

  // Inline array rows (Compact28 [u32; 3], Wide32 [u32; 5], D76 [u64; 4], D307, u1024).
  let ca = Compact28::parse("1.50").unwrap();
  let cb = Compact28::parse("0.25").unwrap();
  assert_eq!((&ca - cb).to_string(), "1.25");
  assert_eq!((-&ca).to_string(), "-1.50");

  let wa = Wide32::parse("-10.50").unwrap();
  let wb = Wide32::parse("4").unwrap();
  assert_eq!((&wa % wb).to_string(), "-2.50");
  assert_eq!((wa * &wb).to_string(), "-42.00");

  let d76a = D76::parse("1").unwrap();
  let d76b = D76::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  let d76_diff = &d76a - &d76b;
  assert_eq!(d76_diff.scale(), 76);
  assert_eq!(d76_diff.as_repr().to_string(), "1");

  let d28a = D28::parse("12.34").unwrap();
  let d28b = D28::parse("0.006").unwrap();
  assert_eq!((d28a + d28b).into_parts(), (12_346, 3));

  let d38a = D38::parse("12.34").unwrap();
  let d38b = D38::parse("0.006").unwrap();
  assert_eq!((d38a + d38b).into_parts(), (12_346, 3));

  let d307a = D307::parse("-1").unwrap();
  assert_eq!((-d307a).to_string(), "1");

  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let m64a = Max64::parse("7.5").unwrap();
  let m64b = Max64::parse("2").unwrap();
  assert_eq!((&m64a % m64b).to_string(), "1.5");
  let m32a = Max32::parse("7.5").unwrap();
  let m32b = Max32::parse("2").unwrap();
  assert_eq!((&m32a % m32b).to_string(), "1.5");

  // Sum empty = 0 @ 0, single negative-scale item preserves scale, owned and borrowed.
  let empty_sum: D2 = core::iter::empty::<D2>().sum();
  assert_eq!(empty_sum.into_parts(), (0, 0));
  let single = [D18::from_parts(7, -4).unwrap()];
  let s_ref: D18 = single.iter().sum();
  let s_own: D18 = single.into_iter().sum();
  assert_eq!(s_ref.into_parts(), (7, -4));
  assert_eq!(s_own.into_parts(), (7, -4));
}

#[test]
fn panics_and_unchanged_targets_on_failure() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;

  // Sum [99, 1, -1] at D=2 must panic on prefix overflow (both owned and borrowed).
  let seq = [
    D2::from_parts(99, 0).unwrap(),
    D2::from_parts(1, 0).unwrap(),
    D2::from_parts(-1, 0).unwrap(),
  ];
  assert!(catch_unwind(|| seq.iter().sum::<D2>()).is_err());
  assert!(catch_unwind(|| seq.into_iter().sum::<D2>()).is_err());

  // Reordered [99, -1, 1] succeeds.
  let ok_seq = [
    D2::from_parts(99, 0).unwrap(),
    D2::from_parts(-1, 0).unwrap(),
    D2::from_parts(1, 0).unwrap(),
  ];
  assert_eq!(ok_seq.iter().sum::<D2>().into_parts(), (99, 0));

  // Failed assignments leave target value and scale untouched.
  let mut target = D2::from_parts(90, 1).unwrap();
  assert!(catch_unwind(AssertUnwindSafe(|| target += D2::from_parts(10, 1).unwrap())).is_err());
  assert_eq!(target.into_parts(), (90, 1));

  assert!(
    catch_unwind(AssertUnwindSafe(
      || target -= D2::from_parts(-10, 1).unwrap()
    ))
    .is_err()
  );
  assert_eq!(target.into_parts(), (90, 1));

  assert!(catch_unwind(AssertUnwindSafe(|| target *= D2::from_parts(2, 0).unwrap())).is_err());
  assert_eq!(target.into_parts(), (90, 1));

  assert!(catch_unwind(AssertUnwindSafe(|| target %= D2::from_parts(0, 3).unwrap())).is_err());
  assert_eq!(target.into_parts(), (90, 1));

  // Unsigned subtraction underflow leaves target unchanged.
  let mut u_target = U2Dec::from_parts(5, 2).unwrap();
  assert!(
    catch_unwind(AssertUnwindSafe(
      || u_target -= U2Dec::from_parts(6, 2).unwrap()
    ))
    .is_err()
  );
  assert_eq!(u_target.into_parts(), (5, 2));

  // Product scale overflow panics.
  let hi = D18::from_parts(1, i32::MAX).unwrap();
  assert!(catch_unwind(|| hi * D18::from_parts(1, 1).unwrap()).is_err());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_reuse_shared_fresh_and_failed_assign() {
  use std::rc::Rc;

  use karat::{
    traits::ArrayInteger,
    typenum::{U76, U256},
  };

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type BoxSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type BoxU = DynamicDecimal<U76, Uint<U256, Box<[u64; 4]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  // Box owned left reuse, owned right reuse (preserving operand order), and in-place assignment.
  let a = BoxWide::parse("10.50").unwrap();
  let a_ptr = a.as_repr().as_limbs().as_ptr();
  let b = BoxWide::parse("3.2").unwrap();
  let r1 = a - &b;
  assert!(core::ptr::eq(r1.as_repr().as_limbs().as_ptr(), a_ptr));
  assert_eq!(r1.to_string(), "7.30");

  // `&x - y` and `&x % y` reuse `y`'s Box while keeping `x - y` and `x % y` order!
  let b_ptr = b.as_repr().as_limbs().as_ptr();
  let r2 = &r1 - b;
  assert!(core::ptr::eq(r2.as_repr().as_limbs().as_ptr(), b_ptr));
  assert_eq!(r2.to_string(), "4.10");

  let div = BoxWide::parse("2").unwrap();
  let div_ptr = div.as_repr().as_limbs().as_ptr();
  let rem = &r2 % div;
  assert!(core::ptr::eq(rem.as_repr().as_limbs().as_ptr(), div_ptr));
  assert_eq!(rem.to_string(), "0.10");

  // Owned Box Neg reuses allocation.
  let rem_ptr = rem.as_repr().as_limbs().as_ptr();
  let neg = -rem;
  assert!(core::ptr::eq(neg.as_repr().as_limbs().as_ptr(), rem_ptr));
  assert_eq!(neg.to_string(), "-0.10");

  // Failed Box assignment leaves value, scale, and Box pointer untouched.
  let mut bx = BoxSmall::parse(&"9".repeat(28)).unwrap();
  let bx_ptr = bx.as_repr().as_limbs().as_ptr();
  let one = BoxSmall::parse("1").unwrap();
  let zero = BoxSmall::parse("0.00").unwrap();
  assert!(catch_unwind(AssertUnwindSafe(|| bx += &one)).is_err());
  assert!(core::ptr::eq(bx.as_repr().as_limbs().as_ptr(), bx_ptr));
  assert_eq!(bx.scale(), 0);
  assert_eq!(bx.to_string(), "9".repeat(28));
  assert!(catch_unwind(AssertUnwindSafe(|| bx %= &zero)).is_err());
  assert!(core::ptr::eq(bx.as_repr().as_limbs().as_ptr(), bx_ptr));
  assert_eq!(bx.scale(), 0);

  // Unsigned Box assignment underflow leaves target untouched.
  let mut bu = BoxU::parse("1.25").unwrap();
  let bu_ptr = bu.as_repr().as_limbs().as_ptr();
  let bigger = BoxU::parse("2.000").unwrap();
  assert!(catch_unwind(AssertUnwindSafe(|| bu -= &bigger)).is_err());
  assert!(core::ptr::eq(bu.as_repr().as_limbs().as_ptr(), bu_ptr));
  assert_eq!(bu.scale(), 2);
  assert_eq!(bu.to_string(), "1.25");

  // Box owned Sum reuses first item's Box.
  let items = vec![
    BoxWide::parse("1.2").unwrap(),
    BoxWide::parse("2.30").unwrap(),
    BoxWide::parse("3.500").unwrap(),
  ];
  let first_ptr = items[0].as_repr().as_limbs().as_ptr();
  let total: BoxWide = items.into_iter().sum();
  assert!(core::ptr::eq(
    total.as_repr().as_limbs().as_ptr(),
    first_ptr
  ));
  assert_eq!(total.to_string(), "7.000");

  // Shared Rc results always get fresh storage (`try_unwrap` succeeds while operands live).
  let rx = RcWide::parse("5.50").unwrap();
  let ry = RcWide::parse("2").unwrap();
  let r_rem = &rx % &ry;
  assert_eq!(r_rem.to_string(), "1.50");
  let r_rem_rc: Rc<[u64; 4]> = r_rem.into_parts().0.into();
  assert!(Rc::try_unwrap(r_rem_rc).is_ok());

  let r_zero = RcWide::parse("0.00").unwrap();
  let r_neg_z = -&r_zero;
  assert_eq!(r_neg_z.scale(), 2);
  let r_neg_rc: Rc<[u64; 4]> = r_neg_z.into_parts().0.into();
  assert!(Rc::try_unwrap(r_neg_rc).is_ok());
  assert_eq!(r_zero.to_string(), "0.00");

  let r_single = RcWide::parse("7.5").unwrap();
  let r_sum: RcWide = [r_single.clone()].into_iter().sum();
  let r_sum_rc: Rc<[u64; 4]> = r_sum.into_parts().0.into();
  assert!(Rc::try_unwrap(r_sum_rc).is_ok());
  assert_eq!(r_single.to_string(), "7.5");
  assert_eq!(rx.to_string(), "5.50");
  assert_eq!(ry.to_string(), "2");
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_operators_fresh_storage() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("-5.50").unwrap();
  let b = ArcWide::parse("2").unwrap();
  let diff = &a - b.clone();
  assert_eq!(diff.to_string(), "-7.50");
  let diff_arc: Arc<[u64; 4]> = diff.into_parts().0.into();
  assert!(Arc::try_unwrap(diff_arc).is_ok());
  let sum: ArcWide = [&a, &b].into_iter().sum();
  assert_eq!(sum.to_string(), "-3.50");
  let sum_arc: Arc<[u64; 4]> = sum.into_parts().0.into();
  assert!(Arc::try_unwrap(sum_arc).is_ok());
  assert_eq!(a.to_string(), "-5.50");
  assert_eq!(b.to_string(), "2");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_operators_fresh_storage() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let a = TriWide::parse("-5.50").unwrap();
  let b = TriWide::parse("2").unwrap();
  let prod = &a * &b;
  assert_eq!(prod.to_string(), "-11.00");
  let prod_arc: triomphe::Arc<[u64; 4]> = prod.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(prod_arc).is_ok());
  let neg = -&a;
  assert_eq!(neg.to_string(), "5.50");
  let neg_arc: triomphe::Arc<[u64; 4]> = neg.into_parts().0.into();
  assert!(triomphe::Arc::try_unwrap(neg_arc).is_ok());
  assert_eq!(a.to_string(), "-5.50");
  assert_eq!(b.to_string(), "2");
}

#[test]
fn small_signed_arrays_arithmetic_rounding_bounds_and_hash() {
  use core::{
    cmp::Ordering,
    hash::{Hash, Hasher},
  };
  use std::collections::hash_map::DefaultHasher;

  use karat::{
    DynamicDecimalError, RoundingMode,
    typenum::{U9, U18, U32, U64, U128},
  };

  fn hash_value<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
  }

  macro_rules! check_small_signed_array {
    ($ty:ty, $max:literal, $min:literal, $over:literal, $under:literal) => {{
      let neg5 = <$ty>::parse("-5").unwrap();
      let neg5_0 = <$ty>::parse("-5.0").unwrap();
      let two = <$ty>::parse("2").unwrap();
      let one = <$ty>::parse("1").unwrap();
      let zero = <$ty>::parse("0").unwrap();
      let neg_quarter = <$ty>::parse("-0.25").unwrap();
      let neg50 = <$ty>::parse("-50").unwrap();

      assert_eq!((neg5 + two).to_string(), "-3");
      assert_eq!((two - neg5).to_string(), "7");
      assert_eq!((neg5 - two).to_string(), "-7");
      assert_eq!((neg5 * two).to_string(), "-10");
      assert_eq!((-neg5).to_string(), "5");
      assert_eq!(neg5.abs().to_string(), "5");

      let mut acc = neg5;
      acc += &two;
      assert_eq!(acc.to_string(), "-3");
      acc -= &two;
      assert_eq!(acc.to_string(), "-5");
      acc *= &two;
      assert_eq!(acc.to_string(), "-10");

      let norm = neg50.normalize();
      assert_eq!(norm.scale(), -1);
      assert_eq!(norm.to_string(), "-5e1");

      let rescaled = neg5.rescale(1, RoundingMode::HalfEven).unwrap();
      assert_eq!(rescaled.scale(), 1);
      assert_eq!(rescaled.to_string(), "-5.0");

      assert_eq!(
        neg_quarter
          .rescale(1, RoundingMode::HalfEven)
          .unwrap()
          .to_string(),
        "-0.2"
      );
      assert_eq!(
        neg_quarter
          .rescale(1, RoundingMode::Floor)
          .unwrap()
          .to_string(),
        "-0.3"
      );

      assert_eq!(neg5.cmp(&neg5_0), Ordering::Equal);
      assert_eq!(neg5.cmp(&neg_quarter), Ordering::Less);
      assert_eq!(neg_quarter.cmp(&zero), Ordering::Less);
      assert_eq!(zero.cmp(&two), Ordering::Less);
      assert_eq!(two.cmp(&(-neg5)), Ordering::Less);
      assert_eq!(hash_value(&neg5), hash_value(&neg5_0));

      let max = <$ty>::parse($max).unwrap();
      let min = <$ty>::parse($min).unwrap();
      assert_eq!(max.to_string(), $max);
      assert_eq!(min.to_string(), $min);
      assert_eq!((-max).to_string(), $min);
      assert_eq!((-min).to_string(), $max);
      assert_eq!((max + min).to_string(), "0");
      assert_eq!(max.try_add(&one), Err(DynamicDecimalError::OutOfRange));
      assert_eq!(min.try_sub(&one), Err(DynamicDecimalError::OutOfRange));
      assert_eq!(<$ty>::parse($over), Err(DynamicDecimalError::OutOfRange));
      assert_eq!(<$ty>::parse($under), Err(DynamicDecimalError::OutOfRange));
    }};
  }

  check_small_signed_array!(
    DynamicDecimal<U9, Int<U32, [u32; 1]>>,
    "999999999",
    "-999999999",
    "1000000000",
    "-1000000000"
  );
  check_small_signed_array!(
    DynamicDecimal<U18, Int<U64, [u32; 2]>>,
    "999999999999999999",
    "-999999999999999999",
    "1000000000000000000",
    "-1000000000000000000"
  );
  check_small_signed_array!(
    DynamicDecimal<U18, Int<U64, [u64; 1]>>,
    "999999999999999999",
    "-999999999999999999",
    "1000000000000000000",
    "-1000000000000000000"
  );
  check_small_signed_array!(
    DynamicDecimal<U28, Int<U96, [u32; 3]>>,
    "9999999999999999999999999999",
    "-9999999999999999999999999999",
    "10000000000000000000000000000",
    "-10000000000000000000000000000"
  );
  check_small_signed_array!(
    DynamicDecimal<U38, Int<U128, [u64; 2]>>,
    "99999999999999999999999999999999999999",
    "-99999999999999999999999999999999999999",
    "100000000000000000000000000000000000000",
    "-100000000000000000000000000000000000000"
  );
  check_small_signed_array!(
    DynamicDecimal<U38, Int<U128, [u32; 4]>>,
    "99999999999999999999999999999999999999",
    "-99999999999999999999999999999999999999",
    "100000000000000000000000000000000000000",
    "-100000000000000000000000000000000000000"
  );
}
