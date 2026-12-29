//! Integration tests for [`DynamicDecimal`] construction, parts, predicates, traits, and layout.

use core::{
  any::TypeId,
  hash::{Hash, Hasher},
};
use std::collections::hash_map::DefaultHasher;

use karat::{
  DynamicDecimal, DynamicDecimalError,
  traits::{ConstVariableScale, VariableScale},
  typenum::{U1, U2, U3, U4, U5, U9, U10, U18, U19, U20, U38},
};
use num_bigint::BigInt;

const TEST_SCALES: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

fn max_magnitude(digits: u32) -> BigInt {
  BigInt::from(10_u32).pow(digits) - BigInt::from(1_u32)
}

fn assert_abi_layout<D, R>() {
  let expected_align = align_of::<R>().max(align_of::<i32>());
  let scale_offset = size_of::<R>().next_multiple_of(align_of::<i32>());
  let expected_size = (scale_offset + size_of::<i32>()).next_multiple_of(expected_align);
  assert_eq!(align_of::<DynamicDecimal<D, R>>(), expected_align);
  assert_eq!(size_of::<DynamicDecimal<D, R>>(), expected_size);
}

fn check_generic_variable<T: VariableScale>(
  sample_pos: T::Repr,
  sample_neg: Option<T::Repr>,
  zero_repr: T::Repr,
  one_repr: T::Repr,
  expected_digits: u32,
  expected_signed: bool,
) where
  T::Repr: PartialEq + core::fmt::Debug,
{
  assert_eq!(T::DIGITS, expected_digits);
  assert_eq!(T::SIGNED, expected_signed);

  assert_eq!(T::zero().into_parts(), (zero_repr.clone(), 0));
  assert_eq!(T::one().into_parts(), (one_repr, 0));
  assert_eq!(T::default().into_parts(), (zero_repr, 0));

  let pos = T::from_parts(sample_pos.clone(), -7).unwrap();
  assert_eq!(pos.as_repr(), &sample_pos);
  assert_eq!(pos.as_parts(), (&sample_pos, -7));
  assert_eq!(pos.scale(), -7);
  assert!(!pos.is_zero() && !pos.is_negative() && pos.is_positive());

  let cloned = pos.clone();
  assert_eq!(cloned.into_parts(), (sample_pos.clone(), -7));

  let mut target = T::one();
  target.clone_from(&pos);
  assert_eq!(target.into_parts(), (sample_pos, -7));

  if let Some(neg_repr) = sample_neg {
    let neg = T::from_parts(neg_repr.clone(), 12).unwrap();
    assert_eq!(neg.as_parts(), (&neg_repr, 12));
    assert!(!neg.is_zero() && neg.is_negative() && !neg.is_positive());
    assert_eq!(neg.into_parts(), (neg_repr, 12));
  }
}

fn check_generic_const<T: ConstVariableScale>(
  sample_pos: T::Repr,
  sample_neg: Option<T::Repr>,
  zero_repr: T::Repr,
  one_repr: T::Repr,
  expected_digits: u32,
  expected_signed: bool,
) where
  T::Repr: PartialEq + core::fmt::Debug,
{
  assert_eq!(T::ZERO.into_parts(), (zero_repr.clone(), 0));
  assert_eq!(T::ONE.into_parts(), (one_repr.clone(), 0));
  assert!(T::ZERO.is_zero() && !T::ZERO.is_negative() && !T::ZERO.is_positive());
  assert!(!T::ONE.is_zero() && !T::ONE.is_negative() && T::ONE.is_positive());

  let pos = T::from_parts(sample_pos.clone(), 5).unwrap();
  let copied = pos;
  assert_eq!(copied.into_parts(), (sample_pos.clone(), 5));

  check_generic_variable::<T>(
    sample_pos,
    sample_neg,
    zero_repr,
    one_repr,
    expected_digits,
    expected_signed,
  );
}

#[test]
fn error_predicates_display_and_traits() {
  let variants = [
    DynamicDecimalError::Empty,
    DynamicDecimalError::InvalidSyntax,
    DynamicDecimalError::NotFinite,
    DynamicDecimalError::LimitExceeded,
    DynamicDecimalError::ScaleOutOfRange,
    DynamicDecimalError::Negative,
    DynamicDecimalError::OutOfRange,
    DynamicDecimalError::Inexact,
    DynamicDecimalError::NonTerminating,
    DynamicDecimalError::DivisionByZero,
    DynamicDecimalError::InvalidStep,
    DynamicDecimalError::BufferTooSmall,
  ];
  let predicates: [fn(&DynamicDecimalError) -> bool; 12] = [
    DynamicDecimalError::is_empty,
    DynamicDecimalError::is_invalid_syntax,
    DynamicDecimalError::is_not_finite,
    DynamicDecimalError::is_limit_exceeded,
    DynamicDecimalError::is_scale_out_of_range,
    DynamicDecimalError::is_negative,
    DynamicDecimalError::is_out_of_range,
    DynamicDecimalError::is_inexact,
    DynamicDecimalError::is_non_terminating,
    DynamicDecimalError::is_division_by_zero,
    DynamicDecimalError::is_invalid_step,
    DynamicDecimalError::is_buffer_too_small,
  ];

  let mut messages = Vec::new();
  for (i, &variant) in variants.iter().enumerate() {
    for (j, pred) in predicates.iter().enumerate() {
      assert_eq!(pred(&variant), i == j, "variant {i}, predicate {j}");
    }
    let copied = variant;
    let cloned = copied;
    assert_eq!(variant, cloned);
    assert!(!format!("{variant:?}").is_empty());

    let msg = variant.to_string();
    assert!(!msg.is_empty());
    assert!(!messages.contains(&msg), "duplicate error message: {msg}");
    messages.push(msg);

    let err_ref: &dyn core::error::Error = &variant;
    assert!(err_ref.source().is_none());

    let mut h1 = DefaultHasher::new();
    let mut h2 = DefaultHasher::new();
    variant.hash(&mut h1);
    cloned.hash(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
  }
}

#[test]
fn native_const_construction_and_defaults() {
  const DEFAULT_ZERO: DynamicDecimal = DynamicDecimal::ZERO;
  const DEFAULT_ONE: DynamicDecimal = DynamicDecimal::ONE;
  const PAIR: DynamicDecimal<U18, i64> = match DynamicDecimal::<U18, i64>::from_parts(-42, 3) {
    Ok(value) => value,
    Err(_) => panic!("valid"),
  };
  const REJECTED: Result<DynamicDecimal<U2, i8>, DynamicDecimalError> =
    DynamicDecimal::<U2, i8>::from_parts(i8::MIN, 0);
  const ZERO_MIN_SCALE: DynamicDecimal<U19, u64> =
    match DynamicDecimal::<U19, u64>::from_parts(0, i32::MIN) {
      Ok(value) => value,
      Err(_) => panic!("valid zero"),
    };
  const PARTS: (i64, i32) = PAIR.into_parts();
  const BORROWED_SCALE: i32 = PAIR.as_parts().1;
  const BORROWED_COEFF: i64 = *PAIR.as_repr();
  const FLAGS: [bool; 6] = [
    PAIR.is_zero(),
    PAIR.is_negative(),
    PAIR.is_positive(),
    ZERO_MIN_SCALE.is_zero(),
    ZERO_MIN_SCALE.is_negative(),
    ZERO_MIN_SCALE.is_positive(),
  ];

  assert_eq!(
    TypeId::of::<DynamicDecimal>(),
    TypeId::of::<DynamicDecimal<U38, i128>>()
  );
  assert_eq!(
    TypeId::of::<DynamicDecimal<U18>>(),
    TypeId::of::<DynamicDecimal<U18, i64>>()
  );
  assert_eq!(DEFAULT_ZERO.into_parts(), (0_i128, 0));
  assert_eq!(DEFAULT_ONE.into_parts(), (1_i128, 0));
  assert_eq!(DynamicDecimal::<U18, i64>::zero().into_parts(), (0, 0));
  assert_eq!(DynamicDecimal::<U18, i64>::one().into_parts(), (1, 0));
  assert_eq!(PARTS, (-42, 3));
  assert_eq!(BORROWED_SCALE, 3);
  assert_eq!(BORROWED_COEFF, -42);
  assert_eq!(FLAGS, [false, true, false, true, false, false]);
  assert_eq!(REJECTED, Err(DynamicDecimalError::OutOfRange));
  assert_eq!(ZERO_MIN_SCALE.scale(), i32::MIN);
  assert_eq!(DynamicDecimal::<U18, i64>::default().into_parts(), (0, 0));
}

macro_rules! check_signed_native_exhaustive {
  ($d:ty, $repr:ty, $iter:expr) => {{
    type T = DynamicDecimal<$d, $repr>;
    let limit = max_magnitude(T::DIGITS);
    for raw in $iter {
      let big = BigInt::from(raw);
      let in_range = big >= -&limit && big <= limit;
      for &scale in &TEST_SCALES {
        match T::from_parts(raw, scale) {
          Ok(val) => {
            assert!(in_range, "unexpected Ok for raw={raw} digits={}", T::DIGITS);
            assert_eq!(*val.as_repr(), raw);
            assert_eq!(val.as_parts(), (&raw, scale));
            assert_eq!(val.scale(), scale);
            assert_eq!(val.into_parts(), (raw, scale));
            assert_eq!(val.is_zero(), raw == 0);
            assert_eq!(val.is_negative(), raw < 0);
            assert_eq!(val.is_positive(), raw > 0);
          }
          Err(err) => {
            assert!(
              !in_range,
              "unexpected Err({err:?}) for raw={raw} digits={}",
              T::DIGITS
            );
            assert!(err.is_out_of_range());
          }
        }
      }
    }
  }};
}

macro_rules! check_unsigned_native_exhaustive {
  ($d:ty, $repr:ty, $iter:expr) => {{
    type T = DynamicDecimal<$d, $repr>;
    let limit = max_magnitude(T::DIGITS);
    for raw in $iter {
      let big = BigInt::from(raw);
      let in_range = big <= limit;
      for &scale in &TEST_SCALES {
        match T::from_parts(raw, scale) {
          Ok(val) => {
            assert!(in_range, "unexpected Ok for raw={raw} digits={}", T::DIGITS);
            assert_eq!(*val.as_repr(), raw);
            assert_eq!(val.as_parts(), (&raw, scale));
            assert_eq!(val.scale(), scale);
            assert_eq!(val.into_parts(), (raw, scale));
            assert_eq!(val.is_zero(), raw == 0);
            assert!(!val.is_negative());
            assert_eq!(val.is_positive(), raw > 0);
          }
          Err(err) => {
            assert!(
              !in_range,
              "unexpected Err({err:?}) for raw={raw} digits={}",
              T::DIGITS
            );
            assert!(err.is_out_of_range());
          }
        }
      }
    }
  }};
}

#[test]
fn exhaust_8bit_and_16bit_natives() {
  check_signed_native_exhaustive!(U1, i8, i8::MIN..=i8::MAX);
  check_signed_native_exhaustive!(U2, i8, i8::MIN..=i8::MAX);
  check_unsigned_native_exhaustive!(U1, u8, u8::MIN..=u8::MAX);
  check_unsigned_native_exhaustive!(U2, u8, u8::MIN..=u8::MAX);

  if !cfg!(miri) {
    check_signed_native_exhaustive!(U1, i16, i16::MIN..=i16::MAX);
    check_signed_native_exhaustive!(U2, i16, i16::MIN..=i16::MAX);
    check_signed_native_exhaustive!(U3, i16, i16::MIN..=i16::MAX);
    check_signed_native_exhaustive!(U4, i16, i16::MIN..=i16::MAX);
    check_unsigned_native_exhaustive!(U1, u16, u16::MIN..=u16::MAX);
    check_unsigned_native_exhaustive!(U2, u16, u16::MIN..=u16::MAX);
    check_unsigned_native_exhaustive!(U3, u16, u16::MIN..=u16::MAX);
    check_unsigned_native_exhaustive!(U4, u16, u16::MIN..=u16::MAX);
  } else {
    let signed_samples: [i16; 19] = [
      i16::MIN,
      -10_000,
      -9_999,
      -1_000,
      -999,
      -100,
      -99,
      -10,
      -9,
      -1,
      0,
      1,
      9,
      10,
      99,
      100,
      999,
      9_999,
      i16::MAX,
    ];
    let unsigned_samples: [u16; 12] = [
      0,
      1,
      9,
      10,
      99,
      100,
      999,
      1_000,
      9_999,
      10_000,
      32_768,
      u16::MAX,
    ];
    check_signed_native_exhaustive!(U1, i16, signed_samples);
    check_signed_native_exhaustive!(U2, i16, signed_samples);
    check_signed_native_exhaustive!(U3, i16, signed_samples);
    check_signed_native_exhaustive!(U4, i16, signed_samples);
    check_unsigned_native_exhaustive!(U1, u16, unsigned_samples);
    check_unsigned_native_exhaustive!(U2, u16, unsigned_samples);
    check_unsigned_native_exhaustive!(U3, u16, unsigned_samples);
    check_unsigned_native_exhaustive!(U4, u16, unsigned_samples);
  }
}

macro_rules! check_signed_native_boundaries {
  ($d:ty, $repr:ty) => {{
    type T = DynamicDecimal<$d, $repr>;
    let limit = max_magnitude(T::DIGITS);
    let max_val: $repr = limit.clone().try_into().unwrap();
    let min_val: $repr = -max_val;
    let mut samples = vec![<$repr>::MIN, <$repr>::MAX, min_val, max_val, -1, 0, 1];
    if let Some(below) = min_val.checked_sub(1) {
      samples.push(below);
    }
    if let Some(above) = max_val.checked_add(1) {
      samples.push(above);
    }
    for raw in samples {
      let big = BigInt::from(raw);
      let in_range = big >= -&limit && big <= limit;
      for &scale in &TEST_SCALES {
        match T::from_parts(raw, scale) {
          Ok(val) => {
            assert!(in_range);
            assert_eq!(val.into_parts(), (raw, scale));
            assert_eq!(val.is_zero(), raw == 0);
            assert_eq!(val.is_negative(), raw < 0);
            assert_eq!(val.is_positive(), raw > 0);
          }
          Err(err) => {
            assert!(!in_range);
            assert!(err.is_out_of_range());
          }
        }
      }
    }
  }};
}

macro_rules! check_unsigned_native_boundaries {
  ($d:ty, $repr:ty) => {{
    type T = DynamicDecimal<$d, $repr>;
    let limit = max_magnitude(T::DIGITS);
    let max_val: $repr = limit.clone().try_into().unwrap();
    let mut samples = vec![0, 1, max_val, <$repr>::MAX];
    if let Some(above) = max_val.checked_add(1) {
      samples.push(above);
    }
    for raw in samples {
      let big = BigInt::from(raw);
      let in_range = big <= limit;
      for &scale in &TEST_SCALES {
        match T::from_parts(raw, scale) {
          Ok(val) => {
            assert!(in_range);
            assert_eq!(val.into_parts(), (raw, scale));
            assert_eq!(val.is_zero(), raw == 0);
            assert!(!val.is_negative());
            assert_eq!(val.is_positive(), raw > 0);
          }
          Err(err) => {
            assert!(!in_range);
            assert!(err.is_out_of_range());
          }
        }
      }
    }
  }};
}

#[test]
fn native_32_64_128_boundaries() {
  check_signed_native_boundaries!(U1, i32);
  check_signed_native_boundaries!(U5, i32);
  check_signed_native_boundaries!(U9, i32);
  check_unsigned_native_boundaries!(U1, u32);
  check_unsigned_native_boundaries!(U9, u32);

  check_signed_native_boundaries!(U1, i64);
  check_signed_native_boundaries!(U10, i64);
  check_signed_native_boundaries!(U18, i64);
  check_unsigned_native_boundaries!(U1, u64);
  check_unsigned_native_boundaries!(U18, u64);
  check_unsigned_native_boundaries!(U19, u64);

  check_signed_native_boundaries!(U1, i128);
  check_signed_native_boundaries!(U20, i128);
  check_signed_native_boundaries!(U38, i128);
  check_unsigned_native_boundaries!(U1, u128);
  check_unsigned_native_boundaries!(U20, u128);
  check_unsigned_native_boundaries!(U38, u128);

  // Wider storage never relaxes D.
  assert_eq!(
    DynamicDecimal::<U2, i128>::from_parts(100, 0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    DynamicDecimal::<U2, i128>::from_parts(-100, 0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    DynamicDecimal::<U2, u128>::from_parts(100, 0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert!(DynamicDecimal::<U2, i128>::from_parts(-99, i32::MAX).is_ok());
}

#[test]
fn native_traits_and_abi_layout() {
  check_generic_const::<DynamicDecimal<U2, i8>>(7, Some(-7), 0, 1, 2, true);
  check_generic_const::<DynamicDecimal<U2, u8>>(7, None, 0, 1, 2, false);
  check_generic_const::<DynamicDecimal<U4, i16>>(7, Some(-7), 0, 1, 4, true);
  check_generic_const::<DynamicDecimal<U4, u16>>(7, None, 0, 1, 4, false);
  check_generic_const::<DynamicDecimal<U9, i32>>(7, Some(-7), 0, 1, 9, true);
  check_generic_const::<DynamicDecimal<U9, u32>>(7, None, 0, 1, 9, false);
  check_generic_const::<DynamicDecimal<U18, i64>>(7, Some(-7), 0, 1, 18, true);
  check_generic_const::<DynamicDecimal<U19, u64>>(7, None, 0, 1, 19, false);
  check_generic_const::<DynamicDecimal<U38, i128>>(7, Some(-7), 0, 1, 38, true);
  check_generic_const::<DynamicDecimal<U38, u128>>(7, None, 0, 1, 38, false);

  assert_abi_layout::<U2, i8>();
  assert_abi_layout::<U2, u8>();
  assert_abi_layout::<U4, i16>();
  assert_abi_layout::<U4, u16>();
  assert_abi_layout::<U9, i32>();
  assert_abi_layout::<U9, u32>();
  assert_abi_layout::<U18, i64>();
  assert_abi_layout::<U19, u64>();
  assert_abi_layout::<U38, i128>();
  assert_abi_layout::<U38, u128>();
}
