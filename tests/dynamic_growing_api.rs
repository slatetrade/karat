//! Integration tests for [`GrowingDecimal`], exact arithmetic operators across every ownership
//! combination, assignment panic safety, generic [`VariableScale`] interoperability, and optional
//! `serde`, `num-traits`, `rust-decimal`, and `bigdecimal` integrations.
#![cfg(any(feature = "std", feature = "alloc"))]

use core::{
  num::NonZeroU32,
  ops::{Add, AddAssign, Mul, Neg, Rem, Sub},
};
use std::panic::{AssertUnwindSafe, catch_unwind};

use karat::{
  DynamicDecimal, Growing, GrowingDecimal, Int, RoundingMode,
  aliases::{D18, D76},
  traits::VariableScale,
  typenum::{U1, U76, U256, U309, U4096},
};

fn generic_workflow<T>(a: &str, b: &str, step: &str, scale: i32) -> (String, String, String, bool)
where
  T: VariableScale
    + Add<Output = T>
    + Sub<Output = T>
    + Mul<Output = T>
    + Rem<Output = T>
    + Neg<Output = T>,
  for<'a> &'a T: Add<&'a T, Output = T> + Sub<&'a T, Output = T> + Mul<&'a T, Output = T>,
{
  let va = T::parse(a).unwrap();
  let vb = T::parse(b).unwrap();
  let vstep = T::parse(step).unwrap();
  let sum = &va + &vb;
  let diff = &va - &vb;
  let prod = &va * &vb;
  let q = sum.div_round(&vb, scale, RoundingMode::HalfEven).unwrap();
  let quant = diff.quantize(&vstep, RoundingMode::HalfEven).unwrap();
  let is_mult = quant.is_multiple_of(&vstep);
  let neg = -prod;
  (q.to_string(), quant.to_string(), neg.to_string(), is_mult)
}

#[test]
fn growing_decimal_default_alias_and_generic_parity_without_copy() {
  type BoxD76 = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;

  // Default budget is U4096.
  assert_eq!(<GrowingDecimal>::DIGITS, 4096);
  const { assert!(<GrowingDecimal>::SIGNED) };
  let z: GrowingDecimal = <GrowingDecimal>::zero();
  let o: GrowingDecimal = <GrowingDecimal>::one();
  assert_eq!(z.scale(), 0);
  assert_eq!(o.to_string(), "1");
  let _: DynamicDecimal<U4096, Growing> = o;

  // Generic VariableScale code runs identically across inline, boxed, and growing storages.
  let r_d18 = generic_workflow::<D18>("12.345", "1.50", "0.05", 4);
  let r_d76 = generic_workflow::<D76>("12.345", "1.50", "0.05", 4);
  let r_box = generic_workflow::<BoxD76>("12.345", "1.50", "0.05", 4);
  let r_grow = generic_workflow::<GrowingDecimal>("12.345", "1.50", "0.05", 4);
  assert_eq!(r_grow, r_d18);
  assert_eq!(r_grow, r_d76);
  assert_eq!(r_grow, r_box);

  // Generic VariableScale trait calls on GrowingDecimal.
  let a = <GrowingDecimal as VariableScale>::parse("100.250").unwrap();
  let b = <GrowingDecimal as VariableScale>::parse("4").unwrap();
  assert_eq!(
    <GrowingDecimal as VariableScale>::div_exact(&a, &b)
      .unwrap()
      .to_string(),
    "25.0625"
  );
  assert_eq!(
    <GrowingDecimal as VariableScale>::div_significant(
      &a,
      &b,
      NonZeroU32::new(5).unwrap(),
      RoundingMode::HalfEven
    )
    .unwrap()
    .to_string(),
    "25.062"
  );
}

#[test]
fn all_ownership_pairs_operand_order_sum_and_assignment_panic_safety() {
  type G1 = GrowingDecimal<U1>;
  type G309 = GrowingDecimal<U309>;

  // Build rhs with larger guarded reserve than lhs to verify &lhs - rhs and &lhs % rhs keep exact
  // operand order when reusing rhs's storage.
  let a = <GrowingDecimal>::parse("10.5").unwrap();
  let mut b_big_reserve = <GrowingDecimal>::from_le_words(&[1, 2, 3, 4, 5, 6], false, 1).unwrap();
  b_big_reserve.clone_from(&<GrowingDecimal>::parse("3.2").unwrap());
  assert_eq!(b_big_reserve.to_string(), "3.2");

  // All 4 ownership forms for +, -, *, %.
  assert_eq!((a.clone() + b_big_reserve.clone()).to_string(), "13.7");
  assert_eq!((a.clone() + &b_big_reserve).to_string(), "13.7");
  assert_eq!((&a + b_big_reserve.clone()).to_string(), "13.7");
  assert_eq!((&a + &b_big_reserve).to_string(), "13.7");

  assert_eq!((a.clone() - b_big_reserve.clone()).to_string(), "7.3");
  assert_eq!((a.clone() - &b_big_reserve).to_string(), "7.3");
  assert_eq!((&a - b_big_reserve.clone()).to_string(), "7.3");
  assert_eq!((&a - &b_big_reserve).to_string(), "7.3");
  assert_eq!((&b_big_reserve - a.clone()).to_string(), "-7.3");

  assert_eq!((a.clone() * b_big_reserve.clone()).to_string(), "33.60");
  assert_eq!((a.clone() * &b_big_reserve).to_string(), "33.60");
  assert_eq!((&a * b_big_reserve.clone()).to_string(), "33.60");
  assert_eq!((&a * &b_big_reserve).to_string(), "33.60");

  assert_eq!((a.clone() % b_big_reserve.clone()).to_string(), "0.9");
  assert_eq!((a.clone() % &b_big_reserve).to_string(), "0.9");
  assert_eq!((&a % b_big_reserve.clone()).to_string(), "0.9");
  assert_eq!((&a % &b_big_reserve).to_string(), "0.9");
  assert_eq!((&b_big_reserve % a.clone()).to_string(), "3.2");

  // Unary Neg (owned & borrowed).
  assert_eq!((-a.clone()).to_string(), "-10.5");
  assert_eq!((-&a).to_string(), "-10.5");
  let z = <GrowingDecimal>::parse("0.00").unwrap();
  assert_eq!((-z.clone()).to_string(), "0.00");
  assert!(!(-z).is_negative());

  // Compound assignments (both owned and borrowed RHS).
  let mut acc = <GrowingDecimal>::parse("1.50").unwrap();
  acc += <GrowingDecimal>::parse("2.25").unwrap();
  assert_eq!(acc.to_string(), "3.75");
  acc += &<GrowingDecimal>::parse("0.250").unwrap();
  assert_eq!(acc.to_string(), "4.000");
  acc -= <GrowingDecimal>::parse("1.5").unwrap();
  assert_eq!(acc.to_string(), "2.500");
  acc -= &<GrowingDecimal>::parse("0.500").unwrap();
  assert_eq!(acc.to_string(), "2.000");
  acc *= <GrowingDecimal>::parse("3").unwrap();
  assert_eq!(acc.to_string(), "6.000");
  acc *= &<GrowingDecimal>::parse("-0.5").unwrap();
  assert_eq!(acc.to_string(), "-3.0000");
  acc %= <GrowingDecimal>::parse("2.0").unwrap();
  assert_eq!(acc.to_string(), "-1.0000");
  acc %= &<GrowingDecimal>::parse("0.4").unwrap();
  assert_eq!(acc.to_string(), "-0.2000");

  // Assignment panic safety: target stays completely unchanged on overflow or zero remainder.
  let mut target = G1::parse("7").unwrap();
  let seven = target.clone();
  assert!(catch_unwind(AssertUnwindSafe(|| target += G1::parse("5").unwrap())).is_err());
  assert_eq!(target.as_parts(), seven.as_parts());
  assert!(catch_unwind(AssertUnwindSafe(|| target -= G1::parse("-5").unwrap())).is_err());
  assert_eq!(target.as_parts(), seven.as_parts());
  assert!(catch_unwind(AssertUnwindSafe(|| target *= G1::parse("2").unwrap())).is_err());
  assert_eq!(target.as_parts(), seven.as_parts());
  assert!(catch_unwind(AssertUnwindSafe(|| target %= G1::zero())).is_err());
  assert_eq!(target.as_parts(), seven.as_parts());

  // Wide (>32-word) arithmetic operators exercise the Owned fallback path cleanly.
  let wide_a = G309::parse(&format!("1{}", "2".repeat(300))).unwrap();
  let wide_b = G309::parse(&format!("2{}", "3".repeat(300))).unwrap();
  let mut wide_acc = wide_a.clone();
  wide_acc += &wide_b;
  assert_eq!(wide_acc, &wide_a + &wide_b);
  let mut wide_sub = wide_acc.clone();
  wide_sub -= &wide_b;
  assert_eq!(wide_sub, wide_a);

  // Sum (owned and borrowed): empty -> 0 @ 0, left-to-right fold, panic on first bad prefix.
  let empty_owned: GrowingDecimal = core::iter::empty::<GrowingDecimal>().sum();
  let empty_ref: GrowingDecimal = core::iter::empty::<&GrowingDecimal>().sum();
  assert!(empty_owned.is_zero() && empty_owned.scale() == 0);
  assert!(empty_ref.is_zero() && empty_ref.scale() == 0);

  let items = [
    <GrowingDecimal>::parse("1.2").unwrap(),
    <GrowingDecimal>::parse("3.45").unwrap(),
    <GrowingDecimal>::parse("-0.650").unwrap(),
  ];
  let sum_ref: GrowingDecimal = items.iter().sum();
  let sum_owned: GrowingDecimal = items.into_iter().sum();
  assert_eq!(sum_ref.to_string(), "4.000");
  assert_eq!(sum_owned.as_parts(), sum_ref.as_parts());

  // Left-to-right prefix overflow panics even though later terms would cancel.
  let bad_prefix = [
    G1::parse("9").unwrap(),
    G1::parse("5").unwrap(),
    G1::parse("-9").unwrap(),
  ];
  assert!(catch_unwind(AssertUnwindSafe(|| bad_prefix.iter().sum::<G1>())).is_err());

  // Generic AddAssign works cleanly on GrowingDecimal.
  fn add_twice<T: AddAssign + Clone>(dst: &mut T, x: &T) {
    *dst += x.clone();
    *dst += x.clone();
  }
  let mut g = <GrowingDecimal>::parse("1.0").unwrap();
  add_twice(&mut g, &<GrowingDecimal>::parse("0.25").unwrap());
  assert_eq!(g.to_string(), "1.50");
}

#[cfg(feature = "serde")]
#[test]
fn serde_json_and_postcard_round_trip_for_growing_decimal() {
  let wide_text = format!("-{}.{}", "1234567890".repeat(40), "9876543210".repeat(40));
  let val = <GrowingDecimal>::parse(&wide_text).unwrap();
  let json = serde_json::to_string(&val).unwrap();
  assert_eq!(json, format!("\"{wide_text}\""));
  let back_json: GrowingDecimal = serde_json::from_str(&json).unwrap();
  assert_eq!(back_json.as_parts(), val.as_parts());

  // Non-string JSON rejected.
  assert!(serde_json::from_str::<GrowingDecimal>("12.34").is_err());
  assert!(serde_json::from_str::<GrowingDecimal>("\"NaN\"").is_err());

  // Binary format (postcard) also encodes as exact Display string.
  let encoded = postcard::to_stdvec(&val).unwrap();
  let back_pc: GrowingDecimal = postcard::from_bytes(&encoded).unwrap();
  assert_eq!(back_pc.as_parts(), val.as_parts());
}

#[cfg(feature = "num-traits")]
#[test]
fn num_traits_generic_checks_on_growing_decimal() {
  use ::num_traits::{CheckedAdd, CheckedMul, CheckedNeg, CheckedRem, CheckedSub, One};

  let one = <GrowingDecimal as One>::one();
  let two = <GrowingDecimal>::parse("2.50").unwrap();
  let zero = <GrowingDecimal>::zero();
  assert_eq!(
    <GrowingDecimal as CheckedAdd>::checked_add(&one, &two)
      .unwrap()
      .to_string(),
    "3.50"
  );
  assert_eq!(
    <GrowingDecimal as CheckedSub>::checked_sub(&one, &two)
      .unwrap()
      .to_string(),
    "-1.50"
  );
  assert_eq!(
    <GrowingDecimal as CheckedMul>::checked_mul(&one, &two)
      .unwrap()
      .to_string(),
    "2.50"
  );
  assert_eq!(
    <GrowingDecimal as CheckedRem>::checked_rem(&two, &one)
      .unwrap()
      .to_string(),
    "0.50"
  );
  assert_eq!(
    <GrowingDecimal as CheckedRem>::checked_rem(&two, &zero),
    None
  );
  assert_eq!(
    <GrowingDecimal as CheckedNeg>::checked_neg(&two)
      .unwrap()
      .to_string(),
    "-2.50"
  );
}

#[cfg(feature = "rust-decimal")]
#[test]
fn rust_decimal_round_trip_with_growing_decimal() {
  use ::rust_decimal::Decimal as Rd;

  let rd = Rd::new(-12_345_678_900, 4);
  let g = <GrowingDecimal>::try_from(&rd).unwrap();
  assert_eq!(g.scale(), 4);
  assert_eq!(g.to_string(), "-1234567.8900");
  let back = Rd::try_from(&g).unwrap();
  assert_eq!(back.unpack(), rd.unpack());
}

#[cfg(feature = "bigdecimal")]
#[test]
fn bigdecimal_4096_digit_signed_round_trip_with_growing_decimal() {
  use ::bigdecimal::{BigDecimal as Bd, num_bigint::BigInt as BdInt};

  // Positive and negative 4096-digit signed pairs round-trip through BigDecimal without text or
  // truncation.
  let mag_digits = format!("9{}7", "3141592653".repeat(409) + "5897");
  assert_eq!(mag_digits.len(), 4096);
  for (sign_str, scale) in [("", 1234_i64), ("-", -777_i64), ("", 0_i64)] {
    let int_val: BdInt = format!("{sign_str}{mag_digits}").parse().unwrap();
    let bd = Bd::new(int_val, scale);
    let g = <GrowingDecimal>::try_from(&bd).unwrap();
    assert_eq!(g.scale(), scale as i32);
    assert_eq!(g.coefficient_digits(), 4096);
    assert_eq!(g.is_negative(), sign_str == "-");
    let back = Bd::try_from(&g).unwrap();
    assert_eq!(back.as_bigint_and_scale(), bd.as_bigint_and_scale());
  }

  // 4097 digits rejected as OutOfRange.
  let over_int: BdInt = "9".repeat(4097).parse().unwrap();
  let over_bd = Bd::new(over_int, 0);
  assert_eq!(
    <GrowingDecimal>::try_from(&over_bd),
    Err(karat::DynamicDecimalError::OutOfRange)
  );
}
