use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D28, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U38, U160, U308, U1024},
  u1024,
};
use num_bigint::{BigInt, BigUint, Sign};

const ALL_MODES: [RoundingMode; 8] = [
  RoundingMode::Up,
  RoundingMode::Down,
  RoundingMode::Ceiling,
  RoundingMode::Floor,
  RoundingMode::HalfUp,
  RoundingMode::HalfDown,
  RoundingMode::HalfEven,
  RoundingMode::Up05,
];

/// Independent BigInt modular-powering remainder oracle.
fn reference_rem(
  a_coeff: &BigInt,
  a_scale: i32,
  b_coeff: &BigInt,
  b_scale: i32,
) -> Result<(BigInt, i32), DynamicDecimalError> {
  let zero = BigUint::from(0_u32);
  let b_mag = b_coeff.magnitude();
  if *b_mag == zero {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let u = a_scale.max(b_scale);
  let a_mag = a_coeff.magnitude();
  if *a_mag == zero {
    return Ok((BigInt::from(0_u32), u));
  }
  let rem_mag = if a_scale >= b_scale {
    let gap = u64::try_from(i64::from(a_scale) - i64::from(b_scale)).unwrap();
    // If gap exceeds digit length of a_mag, B * 10^gap > a_mag.
    let a_digits = a_mag.to_string().len() as u64;
    if gap >= a_digits {
      a_mag.clone()
    } else {
      let scaled_b = b_mag * BigUint::from(10_u32).pow(gap as u32);
      a_mag % scaled_b
    }
  } else {
    let gap = u64::try_from(i64::from(b_scale) - i64::from(a_scale)).unwrap();
    let pow10 = BigUint::from(10_u32).modpow(&BigUint::from(gap), b_mag);
    ((a_mag % b_mag) * pow10) % b_mag
  };
  let signed_rem = if rem_mag == zero {
    BigInt::from(0_u32)
  } else if a_coeff.sign() == Sign::Minus {
    -BigInt::from(rem_mag)
  } else {
    BigInt::from(rem_mag)
  };
  Ok((signed_rem, u))
}

#[test]
fn const_rem_quantize_and_is_multiple() {
  const A: D18 = match D18::parse("-5.50") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const TWO: D18 = match D18::from_parts(2, 0) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const REM: D18 = match A.try_rem(&TWO) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const CHECKED_REM: Option<D18> = A.checked_rem(&TWO);
  const TICK: D18 = match D18::parse("0.05") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const Q: D18 = match D18::parse("1.025") {
    Ok(v) => match v.quantize(&TICK, RoundingMode::HalfEven) {
      Ok(r) => r,
      Err(_) => panic!("valid"),
    },
    Err(_) => panic!("valid"),
  };
  const MULT: bool = match D18::parse("1.05") {
    Ok(v) => v.is_multiple_of(&TICK),
    Err(_) => panic!("valid"),
  };

  assert_eq!(REM.into_parts(), (-150, 2));
  assert_eq!(CHECKED_REM.unwrap().into_parts(), (-150, 2));
  assert_eq!(Q.into_parts(), (100, 2));
  const { assert!(MULT) };
}

#[test]
fn canonical_remainder_and_extreme_modular_gaps() {
  // -5.50 % 2 = -150 @ 2; independent of divisor sign.
  let neg_550 = D18::parse("-5.50").unwrap();
  let two = D18::parse("2").unwrap();
  let neg_two = D18::parse("-2").unwrap();
  assert_eq!(neg_550.try_rem(&two).unwrap().into_parts(), (-150, 2));
  assert_eq!(neg_550.try_rem(&neg_two).unwrap().into_parts(), (-150, 2));
  assert_eq!(
    D18::parse("5.50")
      .unwrap()
      .try_rem(&neg_two)
      .unwrap()
      .into_parts(),
    (150, 2)
  );

  // 1.2 % 1 = 2 @ 1 (B = 1 before scaling does NOT imply zero remainder when s > t).
  assert_eq!(
    D18::parse("1.2")
      .unwrap()
      .try_rem(&D18::ONE)
      .unwrap()
      .into_parts(),
    (2, 1)
  );

  // Zero remainder from negative dividend loses sign and retains max(s, t).
  let exact_neg = D18::parse("-6.00")
    .unwrap()
    .try_rem(&D18::parse("2").unwrap())
    .unwrap();
  assert_eq!(exact_neg.into_parts(), (0, 2));
  assert!(!exact_neg.is_negative());

  // Zero divisor always fails DivisionByZero.
  assert_eq!(
    D18::ZERO.try_rem(&D18::ZERO).err(),
    Some(DynamicDecimalError::DivisionByZero)
  );
  assert_eq!(D18::ONE.checked_rem(&D18::ZERO), None);

  // Extreme gap: -1 @ MIN % 97 @ MAX = -52 @ MAX (verifies 32-bit modular powering!).
  let div_97 = D18::from_parts(97, i32::MAX).unwrap();
  let num_min = D18::from_parts(-1, i32::MIN).unwrap();
  let rem_extreme = num_min.try_rem(&div_97).unwrap();
  assert_eq!(rem_extreme.into_parts(), (-52, i32::MAX));
  let (ref_c, ref_s) = reference_rem(
    &BigInt::from(-1_i32),
    i32::MIN,
    &BigInt::from(97_i32),
    i32::MAX,
  )
  .unwrap();
  assert_eq!(BigInt::from(rem_extreme.into_parts().0), ref_c);
  assert_eq!(rem_extreme.scale(), ref_s);

  // Also test extreme modular powering when modulus > 2^64 (exercises 256-bit mod_product_u128_wide).
  let big_mod_str = format!("{}7", "9".repeat(37));
  let d38_mod = D38::parse(&format!("{big_mod_str}e-{}", i32::MAX)).unwrap();
  let d38_num = D38::from_parts(-12345, i32::MIN).unwrap();
  let d38_rem = d38_num.try_rem(&d38_mod).unwrap();
  let (d38_exp_c, d38_exp_s) = reference_rem(
    &BigInt::from(-12345_i32),
    i32::MIN,
    &big_mod_str.parse::<BigInt>().unwrap(),
    i32::MAX,
  )
  .unwrap();
  assert_eq!(BigInt::from(d38_rem.into_parts().0), d38_exp_c);
  assert_eq!(d38_rem.scale(), d38_exp_s);

  // Sweep small signed pairs against BigInt oracle across gaps 0, 1, 2, 5, and extreme.
  type D2 = DynamicDecimal<U2, i8>;
  for &(ac, asc) in &[
    (0_i8, -3),
    (1, -2),
    (-1, i32::MIN),
    (12, 1),
    (-55, 1),
    (99, 2),
  ] {
    let a = D2::from_parts(ac, asc).unwrap();
    for &(bc, bsc) in &[(0_i8, 0), (1, 0), (-2, 0), (7, 3), (97, i32::MAX)] {
      let b = D2::from_parts(bc, bsc).unwrap();
      let got = a.try_rem(&b);
      let exp = reference_rem(&BigInt::from(ac), asc, &BigInt::from(bc), bsc);
      match (got, exp) {
        (Ok(v), Ok((ec, es))) => {
          assert_eq!(BigInt::from(v.into_parts().0), ec);
          assert_eq!(v.scale(), es);
        }
        (Err(ge), Err(ee)) => assert_eq!(ge, ee),
        (g, e) => panic!("rem mismatch ({ac},{asc})%({bc},{bsc}): got={g:?} exp={e:?}"),
      }
    }
  }
}

#[test]
fn tick_quantization_no_double_rounding_and_invalid_steps() {
  let tick = D18::parse("0.05").unwrap();

  // HalfEven ties on 0.05 tick: 1.025 -> 1.00 (20 ticks, even), 1.075 -> 1.10 (22 ticks, even).
  assert_eq!(
    D18::parse("1.025")
      .unwrap()
      .quantize(&tick, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (100, 2)
  );
  assert_eq!(
    D18::parse("1.075")
      .unwrap()
      .quantize(&tick, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (110, 2)
  );
  // 1.0251 is strictly above the half-tick midpoint -> 1.05 (catches two-place pre-rounding!).
  assert_eq!(
    D18::parse("1.0251")
      .unwrap()
      .quantize(&tick, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (105, 2)
  );
  assert_eq!(
    D18::parse("-1.0251")
      .unwrap()
      .quantize(&tick, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-105, 2)
  );

  // Pre-round negative sign preserved when rounding below 1 tick.
  let neg_tiny = D18::parse("-0.01").unwrap();
  assert_eq!(
    neg_tiny
      .quantize(&tick, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (-5, 2)
  );
  let ceil_zero = neg_tiny.quantize(&tick, RoundingMode::Ceiling).unwrap();
  assert_eq!(ceil_zero.into_parts(), (0, 2));
  assert!(!ceil_zero.is_negative());

  // Up05 checks the tick count modulo 5 (20 ticks -> ends in 0 -> rounds away to 21 ticks = 1.05;
  // 21 ticks = 1.05 -> 1.06 has q = 21 not divisible by 5 -> stays 1.05).
  assert_eq!(
    D18::parse("1.01")
      .unwrap()
      .quantize(&tick, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (105, 2)
  );
  assert_eq!(
    D18::parse("1.06")
      .unwrap()
      .quantize(&tick, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (105, 2)
  );

  // Invalid steps (zero or negative) always fail InvalidStep / false, even for zero dividend.
  let neg_tick = D18::parse("-0.05").unwrap();
  for bad in [D18::ZERO, D18::from_parts(0, 4).unwrap(), neg_tick] {
    assert_eq!(
      D18::ZERO.quantize(&bad, RoundingMode::HalfEven).err(),
      Some(DynamicDecimalError::InvalidStep)
    );
    assert_eq!(
      D18::ONE.quantize(&bad, RoundingMode::HalfEven).err(),
      Some(DynamicDecimalError::InvalidStep)
    );
    assert!(!D18::ZERO.is_multiple_of(&bad));
    assert!(!D18::ONE.is_multiple_of(&bad));
  }

  // Zero value quantized to positive step gets step.scale() and is_multiple_of is true.
  assert_eq!(
    D18::from_parts(0, -5)
      .unwrap()
      .quantize(&tick, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (0, 2)
  );
  assert!(D18::from_parts(0, -5).unwrap().is_multiple_of(&tick));
  assert!(D18::parse("1.0500").unwrap().is_multiple_of(&tick));
  assert!(!D18::parse("1.025").unwrap().is_multiple_of(&tick));

  // Tick product overflow: D=2, step = 50 @ 0, value = 75 @ 0 -> HalfUp gives q = 2, 2 * 50 = 100 > 99.
  type D2 = DynamicDecimal<U2, i8>;
  let step50 = D2::from_parts(50, 0).unwrap();
  let val75 = D2::from_parts(75, 0).unwrap();
  assert_eq!(
    val75.quantize(&step50, RoundingMode::HalfUp).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    val75
      .quantize(&step50, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (50, 0)
  );
  // All 8 modes agree on exact multiples.
  let exact100 = D18::parse("1.10").unwrap();
  for mode in ALL_MODES {
    assert_eq!(
      exact100.quantize(&tick, mode).unwrap().into_parts(),
      (110, 2)
    );
  }
}

#[test]
fn wide_compact_unsigned_and_heap_rem_and_ticks() {
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  // Extreme modular powering on Wide32, D76, D307, u1024, and Uint<U1024, [u32; 32]>.
  let w32_rem = Wide32::parse(&format!("-1e{}", -(i32::MIN as i64)))
    .unwrap()
    .try_rem(&Wide32::parse(&format!("97e-{}", i32::MAX)).unwrap())
    .unwrap();
  assert_eq!(w32_rem.as_repr().to_string(), "-52");
  assert_eq!(w32_rem.scale(), i32::MAX);

  // D76 with multi-limb modulus > 2^192 across extreme gap!
  let d76_mod_str = format!("{}73", "9".repeat(74));
  let d76_mod = D76::parse(&format!("{d76_mod_str}e-{}", i32::MAX)).unwrap();
  let d76_num = D76::parse(&format!("-7e{}", -(i32::MIN as i64))).unwrap();
  let d76_rem = d76_num.try_rem(&d76_mod).unwrap();
  let (d76_exp_c, d76_exp_s) = reference_rem(
    &BigInt::from(-7_i32),
    i32::MIN,
    &d76_mod_str.parse::<BigInt>().unwrap(),
    i32::MAX,
  )
  .unwrap();
  assert_eq!(d76_rem.as_repr().to_string(), d76_exp_c.to_string());
  assert_eq!(d76_rem.scale(), d76_exp_s);

  // D307, u1024, Uint<U1024, [u32; 32]> quantize & is_multiple_of.
  let d307_tick = D307::parse("0.05").unwrap();
  assert_eq!(
    D307::parse("1.0251")
      .unwrap()
      .quantize(&d307_tick, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.05"
  );
  assert!(D307::parse("1.05").unwrap().is_multiple_of(&d307_tick));

  let m64_tick = Max64::parse("0.05").unwrap();
  let m32_tick = Max32::parse("0.05").unwrap();
  assert_eq!(
    Max64::parse("1.075")
      .unwrap()
      .quantize(&m64_tick, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.10"
  );
  assert_eq!(
    Max32::parse("1.025")
      .unwrap()
      .quantize(&m32_tick, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.00"
  );
  assert!(Max64::parse("1.10").unwrap().is_multiple_of(&m64_tick));
  assert!(Max32::parse("1.00").unwrap().is_multiple_of(&m32_tick));

  // Generic VariableScale + D28 + unsigned.
  fn tick_generic<T: VariableScale>(val: &str, step: &str) -> (T, T, bool) {
    let v = T::parse(val).unwrap();
    let s = T::parse(step).unwrap();
    let r = v.try_rem(&s).unwrap();
    assert_eq!(v.checked_rem(&s), Some(r.clone()));
    let q = v.quantize(&s, RoundingMode::HalfEven).unwrap();
    let m = q.is_multiple_of(&s);
    (r, q, m)
  }

  let (r28, q28, m28) = tick_generic::<D28>("1.0251", "0.05");
  assert_eq!(r28.to_string(), "0.0251");
  assert_eq!(q28.to_string(), "1.05");
  assert!(m28);

  let (ru, qu, mu) = tick_generic::<DynamicDecimal<U18, u64>>("1.075", "0.05");
  assert_eq!(ru.to_string(), "0.025");
  assert_eq!(qu.to_string(), "1.10");
  assert!(mu);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_rem_and_ticks() {
  use std::rc::Rc;

  use karat::typenum::{U28, U76, U96, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b_val = BoxedSmall::parse("-5.50").unwrap();
  let b_two = BoxedSmall::parse("2").unwrap();
  assert_eq!(b_val.try_rem(&b_two).unwrap().to_string(), "-1.50");

  let r_val = RcWide::parse("1.0251").unwrap();
  let r_tick = RcWide::parse("0.05").unwrap();
  assert_eq!(
    r_val
      .quantize(&r_tick, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1.05"
  );
  assert!(!r_val.is_multiple_of(&r_tick));
  assert!(RcWide::parse("1.05").unwrap().is_multiple_of(&r_tick));
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_rem_and_ticks() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("1.075").unwrap();
  let s = ArcWide::parse("0.05").unwrap();
  assert_eq!(
    a.quantize(&s, RoundingMode::HalfEven).unwrap().to_string(),
    "1.10"
  );
  assert!(ArcWide::parse("1.10").unwrap().is_multiple_of(&s));
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_rem_and_ticks() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let a = TriWide::parse("-5.50").unwrap();
  let s = TriWide::parse("2").unwrap();
  assert_eq!(a.try_rem(&s).unwrap().to_string(), "-1.50");
}
