//! Integration tests for [`DynamicDecimal`] construction, parts, predicates, traits, and layout.

use core::{
  any::TypeId,
  hash::{Hash, Hasher},
};
use std::collections::hash_map::DefaultHasher;

use karat::{
  DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D38, D76, D100, D307},
  i192, i256, i384, i1024,
  traits::{ConstVariableScale, VariableScale},
  typenum::{
    U1, U2, U3, U4, U5, U9, U10, U18, U19, U20, U28, U32, U38, U47, U48, U57, U64, U76, U77, U96,
    U100, U124, U125, U128, U153, U154, U160, U182, U183, U192, U201, U202, U230, U231, U256, U259,
    U260, U307, U308, U320, U384, U416, U512, U608, U672, U768, U864, U1024,
  },
  u192, u256, u1024,
};
use num_bigint::{BigInt, Sign};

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
  const DEFAULT_ZERO: DynamicDecimal = <DynamicDecimal>::ZERO;
  const DEFAULT_ONE: DynamicDecimal = <DynamicDecimal>::ONE;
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
  assert_eq!(REJECTED.err(), Some(DynamicDecimalError::OutOfRange));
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
    DynamicDecimal::<U2, i128>::from_parts(100, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    DynamicDecimal::<U2, i128>::from_parts(-100, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    DynamicDecimal::<U2, u128>::from_parts(100, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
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

fn bigint_to_u32_signed<const N: usize>(value: &BigInt) -> [u32; N] {
  let fill = if value.sign() == Sign::Minus {
    0xff_u8
  } else {
    0x00_u8
  };
  let mut bytes = vec![fill; 4 * N];
  let raw = value.to_signed_bytes_le();
  assert!(
    raw.len() <= bytes.len(),
    "value does not fit in {} bits",
    32 * N
  );
  bytes[..raw.len()].copy_from_slice(&raw);
  let mut limbs = [0_u32; N];
  for (i, chunk) in bytes.chunks_exact(4).enumerate() {
    limbs[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
  }
  limbs
}

fn bigint_to_u32_unsigned<const N: usize>(value: &BigInt) -> [u32; N] {
  assert_ne!(value.sign(), Sign::Minus);
  let mut bytes = vec![0_u8; 4 * N];
  let (_, raw) = value.to_bytes_le();
  assert!(
    raw.len() <= bytes.len(),
    "value does not fit in {} bits",
    32 * N
  );
  bytes[..raw.len()].copy_from_slice(&raw);
  let mut limbs = [0_u32; N];
  for (i, chunk) in bytes.chunks_exact(4).enumerate() {
    limbs[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
  }
  limbs
}

fn bigint_to_u64_signed<const N: usize>(value: &BigInt) -> [u64; N] {
  let fill = if value.sign() == Sign::Minus {
    0xff_u8
  } else {
    0x00_u8
  };
  let mut bytes = vec![fill; 8 * N];
  let raw = value.to_signed_bytes_le();
  assert!(
    raw.len() <= bytes.len(),
    "value does not fit in {} bits",
    64 * N
  );
  bytes[..raw.len()].copy_from_slice(&raw);
  let mut limbs = [0_u64; N];
  for (i, chunk) in bytes.chunks_exact(8).enumerate() {
    limbs[i] = u64::from_le_bytes([
      chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
    ]);
  }
  limbs
}

fn bigint_to_u64_unsigned<const N: usize>(value: &BigInt) -> [u64; N] {
  assert_ne!(value.sign(), Sign::Minus);
  let mut bytes = vec![0_u8; 8 * N];
  let (_, raw) = value.to_bytes_le();
  assert!(
    raw.len() <= bytes.len(),
    "value does not fit in {} bits",
    64 * N
  );
  bytes[..raw.len()].copy_from_slice(&raw);
  let mut limbs = [0_u64; N];
  for (i, chunk) in bytes.chunks_exact(8).enumerate() {
    limbs[i] = u64::from_le_bytes([
      chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
    ]);
  }
  limbs
}

macro_rules! check_signed_array_row {
  ($d:ty, $bits:ty, $limb:ty, $n:literal, $conv:ident) => {{
    type Coeff = Int<$bits, [$limb; $n]>;
    type T = DynamicDecimal<$d, Coeff>;
    let limit = max_magnitude(T::DIGITS);
    let bit_width = (size_of::<$limb>() * 8 * $n) as u32;
    let min_int = -(BigInt::from(1_u32) << (bit_width - 1));
    let max_int = (BigInt::from(1_u32) << (bit_width - 1)) - BigInt::from(1_u32);
    let sparse_pos = (BigInt::from(1_u32) << (bit_width - 2)) + BigInt::from(1_u32);
    let sparse_neg = -&sparse_pos;
    let mut samples = vec![
      min_int,
      max_int,
      -&limit,
      limit.clone(),
      -&limit - BigInt::from(1_u32),
      &limit + BigInt::from(1_u32),
      sparse_pos,
      sparse_neg,
      BigInt::from(-1_i32),
      BigInt::from(0_i32),
      BigInt::from(1_i32),
    ];
    if $n > 1 {
      let low_high = (BigInt::from(1_u32) << (size_of::<$limb>() * 8)) + BigInt::from(7_u32);
      samples.push(low_high.clone());
      samples.push(-low_high);
    }
    for big in samples {
      let in_range = big >= -&limit && big <= limit;
      let limbs = $conv::<$n>(&big);
      let coeff = Coeff::from_limbs(limbs);
      for &scale in &TEST_SCALES {
        match T::from_parts(coeff, scale) {
          Ok(val) => {
            assert!(
              in_range,
              "unexpected Ok for D={} bits={bit_width}",
              T::DIGITS
            );
            assert_eq!(val.into_parts(), (coeff, scale));
            assert_eq!(val.is_zero(), big.sign() == Sign::NoSign);
            assert_eq!(val.is_negative(), big.sign() == Sign::Minus);
            assert_eq!(val.is_positive(), big.sign() == Sign::Plus);
          }
          Err(err) => {
            assert!(
              !in_range,
              "unexpected Err({err:?}) for D={} bits={bit_width}",
              T::DIGITS
            );
            assert!(err.is_out_of_range());
          }
        }
      }
    }
    let mut one_limbs: [$limb; $n] = [0; $n];
    one_limbs[0] = 1;
    let neg_one = Coeff::from_limbs($conv::<$n>(&BigInt::from(-1_i32)));
    let pos_seven = Coeff::from_limbs($conv::<$n>(&BigInt::from(7_i32)));
    check_generic_const::<T>(
      pos_seven,
      Some(neg_one),
      Coeff::from_limbs([0; $n]),
      Coeff::from_limbs(one_limbs),
      T::DIGITS,
      true,
    );
    assert_abi_layout::<$d, Coeff>();
  }};
}

macro_rules! check_unsigned_array_row {
  ($d:ty, $bits:ty, $limb:ty, $n:literal, $conv:ident) => {{
    type Coeff = Uint<$bits, [$limb; $n]>;
    type T = DynamicDecimal<$d, Coeff>;
    let limit = max_magnitude(T::DIGITS);
    let bit_width = (size_of::<$limb>() * 8 * $n) as u32;
    let max_int = (BigInt::from(1_u32) << bit_width) - BigInt::from(1_u32);
    let sparse_high = (BigInt::from(1_u32) << (bit_width - 1)) + BigInt::from(1_u32);
    let mut samples = vec![
      BigInt::from(0_u32),
      BigInt::from(1_u32),
      limit.clone(),
      &limit + BigInt::from(1_u32),
      sparse_high,
      max_int,
    ];
    if $n > 1 {
      samples.push((BigInt::from(1_u32) << (size_of::<$limb>() * 8)) + BigInt::from(7_u32));
    }
    for big in samples {
      let in_range = big <= limit;
      let limbs = $conv::<$n>(&big);
      let coeff = Coeff::from_limbs(limbs);
      for &scale in &TEST_SCALES {
        match T::from_parts(coeff, scale) {
          Ok(val) => {
            assert!(
              in_range,
              "unexpected Ok for D={} bits={bit_width}",
              T::DIGITS
            );
            assert_eq!(val.into_parts(), (coeff, scale));
            assert_eq!(val.is_zero(), big.sign() == Sign::NoSign);
            assert!(!val.is_negative());
            assert_eq!(val.is_positive(), big.sign() == Sign::Plus);
          }
          Err(err) => {
            assert!(
              !in_range,
              "unexpected Err({err:?}) for D={} bits={bit_width}",
              T::DIGITS
            );
            assert!(err.is_out_of_range());
          }
        }
      }
    }
    let mut one_limbs: [$limb; $n] = [0; $n];
    one_limbs[0] = 1;
    let pos_seven = Coeff::from_limbs($conv::<$n>(&BigInt::from(7_u32)));
    check_generic_const::<T>(
      pos_seven,
      None,
      Coeff::from_limbs([0; $n]),
      Coeff::from_limbs(one_limbs),
      T::DIGITS,
      false,
    );
    assert_abi_layout::<$d, Coeff>();
  }};
}

#[test]
fn array_96bit_compact_and_min_refusal() {
  type CompactSigned = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type CompactUnsigned = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;

  // `[0, 0, 0x8000_0000]` is signed 96-bit MIN (-2^95), which exceeds 10^28 - 1.
  let signed_min = Int::<U96, [u32; 3]>::from_limbs([0, 0, 0x8000_0000]);
  assert_eq!(
    CompactSigned::from_parts(signed_min, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    CompactSigned::from_parts(signed_min, i32::MIN).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Accept exact +/-(10^28 - 1) and refuse +/-10^28.
  let limit = max_magnitude(28);
  let pos_max = Int::<U96, [u32; 3]>::from_limbs(bigint_to_u32_signed(&limit));
  let neg_max = Int::<U96, [u32; 3]>::from_limbs(bigint_to_u32_signed(&-&limit));
  let pos_over = Int::<U96, [u32; 3]>::from_limbs(bigint_to_u32_signed(&(&limit + 1_u32)));
  let neg_over = Int::<U96, [u32; 3]>::from_limbs(bigint_to_u32_signed(&(-&limit - 1_u32)));

  let ok_pos = CompactSigned::from_parts(pos_max, 6).unwrap();
  let ok_neg = CompactSigned::from_parts(neg_max, -6).unwrap();
  assert_eq!(ok_pos.into_parts(), (pos_max, 6));
  assert_eq!(ok_neg.into_parts(), (neg_max, -6));
  assert!(ok_pos.is_positive() && !ok_pos.is_negative() && !ok_pos.is_zero());
  assert!(ok_neg.is_negative() && !ok_neg.is_positive() && !ok_neg.is_zero());
  assert_eq!(
    CompactSigned::from_parts(pos_over, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    CompactSigned::from_parts(neg_over, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Const construction on 96-bit 3x32-bit arrays.
  const CONST_COMPACT: CompactSigned = match CompactSigned::from_parts(
    Int::<U96, [u32; 3]>::from_limbs([u32::MAX, u32::MAX, u32::MAX]),
    -3,
  ) {
    Ok(v) => v,
    Err(_) => panic!("valid -1"),
  };
  assert!(CONST_COMPACT.is_negative());
  assert_eq!(CONST_COMPACT.scale(), -3);

  let u_max = Uint::<U96, [u32; 3]>::from_limbs(bigint_to_u32_unsigned(&limit));
  let u_over = Uint::<U96, [u32; 3]>::from_limbs(bigint_to_u32_unsigned(&(&limit + 1_u32)));
  assert!(CompactUnsigned::from_parts(u_max, 0).is_ok());
  assert_eq!(
    CompactUnsigned::from_parts(u_over, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  assert_abi_layout::<U28, Int<U96, [u32; 3]>>();
  assert_abi_layout::<U28, Uint<U96, [u32; 3]>>();
  if align_of::<u32>() == 4 && align_of::<i32>() == 4 {
    assert_eq!(size_of::<CompactSigned>(), 16);
    assert_eq!(align_of::<CompactSigned>(), 4);
    assert_eq!(size_of::<CompactUnsigned>(), 16);
    assert_eq!(align_of::<CompactUnsigned>(), 4);
  }
}

#[test]
fn array_u32_and_u64_widths_and_307_308_limits() {
  // Small widths (<= 128 bits, u128 fast path including 128-bit mask special case).
  check_signed_array_row!(U9, U32, u32, 1, bigint_to_u32_signed);
  check_unsigned_array_row!(U9, U32, u32, 1, bigint_to_u32_unsigned);
  check_signed_array_row!(U18, U64, u32, 2, bigint_to_u32_signed);
  check_unsigned_array_row!(U19, U64, u32, 2, bigint_to_u32_unsigned);
  check_signed_array_row!(U28, U96, u32, 3, bigint_to_u32_signed);
  check_unsigned_array_row!(U28, U96, u32, 3, bigint_to_u32_unsigned);
  check_signed_array_row!(U38, U128, u32, 4, bigint_to_u32_signed);
  check_unsigned_array_row!(U38, U128, u32, 4, bigint_to_u32_unsigned);

  check_signed_array_row!(U18, U64, u64, 1, bigint_to_u64_signed);
  check_unsigned_array_row!(U19, U64, u64, 1, bigint_to_u64_unsigned);
  check_signed_array_row!(U38, U128, u64, 2, bigint_to_u64_signed);
  check_unsigned_array_row!(U38, U128, u64, 2, bigint_to_u64_unsigned);

  // Every width where unsigned adds one digit over signed (160, 256, 416, 512, 608, 672, 768, 864, 1024).
  check_signed_array_row!(U47, U160, u32, 5, bigint_to_u32_signed);
  check_unsigned_array_row!(U48, U160, u32, 5, bigint_to_u32_unsigned);
  check_signed_array_row!(U76, U256, u32, 8, bigint_to_u32_signed);
  check_unsigned_array_row!(U77, U256, u32, 8, bigint_to_u32_unsigned);
  check_signed_array_row!(U124, U416, u32, 13, bigint_to_u32_signed);
  check_unsigned_array_row!(U125, U416, u32, 13, bigint_to_u32_unsigned);
  check_signed_array_row!(U153, U512, u32, 16, bigint_to_u32_signed);
  check_unsigned_array_row!(U154, U512, u32, 16, bigint_to_u32_unsigned);
  check_signed_array_row!(U182, U608, u32, 19, bigint_to_u32_signed);
  check_unsigned_array_row!(U183, U608, u32, 19, bigint_to_u32_unsigned);
  check_signed_array_row!(U201, U672, u32, 21, bigint_to_u32_signed);
  check_unsigned_array_row!(U202, U672, u32, 21, bigint_to_u32_unsigned);
  check_signed_array_row!(U230, U768, u32, 24, bigint_to_u32_signed);
  check_unsigned_array_row!(U231, U768, u32, 24, bigint_to_u32_unsigned);
  check_signed_array_row!(U259, U864, u32, 27, bigint_to_u32_signed);
  check_unsigned_array_row!(U260, U864, u32, 27, bigint_to_u32_unsigned);
  check_signed_array_row!(U307, U1024, u32, 32, bigint_to_u32_signed);
  check_unsigned_array_row!(U308, U1024, u32, 32, bigint_to_u32_unsigned);

  // Layout-backed wide u64 arrays, including signed 307 and unsigned 308.
  check_signed_array_row!(U57, U192, u64, 3, bigint_to_u64_signed);
  check_unsigned_array_row!(U57, U192, u64, 3, bigint_to_u64_unsigned);
  check_signed_array_row!(U76, U256, u64, 4, bigint_to_u64_signed);
  check_unsigned_array_row!(U77, U256, u64, 4, bigint_to_u64_unsigned);
  check_signed_array_row!(U96, U320, u64, 5, bigint_to_u64_signed);
  check_signed_array_row!(U100, U384, u64, 6, bigint_to_u64_signed);
  check_signed_array_row!(U153, U512, u64, 8, bigint_to_u64_signed);
  check_unsigned_array_row!(U154, U512, u64, 8, bigint_to_u64_unsigned);
  check_signed_array_row!(U230, U768, u64, 12, bigint_to_u64_signed);
  check_unsigned_array_row!(U231, U768, u64, 12, bigint_to_u64_unsigned);
  check_signed_array_row!(U307, U1024, u64, 16, bigint_to_u64_signed);
  check_unsigned_array_row!(U308, U1024, u64, 16, bigint_to_u64_unsigned);

  // Wider storage never relaxes D on array rows either.
  type SmallInWide = DynamicDecimal<U2, Int<U1024, [u64; 16]>>;
  assert!(
    SmallInWide::from_parts(
      i1024::from_limbs(bigint_to_u64_signed(&BigInt::from(99))),
      0
    )
    .is_ok()
  );
  assert!(
    SmallInWide::from_parts(
      i1024::from_limbs(bigint_to_u64_signed(&BigInt::from(-99))),
      0
    )
    .is_ok()
  );
  assert_eq!(
    SmallInWide::from_parts(
      i1024::from_limbs(bigint_to_u64_signed(&BigInt::from(100))),
      0
    )
    .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    SmallInWide::from_parts(
      i1024::from_limbs(bigint_to_u64_signed(&BigInt::from(-100))),
      0
    )
    .err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Const construction on wide signed 307 and unsigned 308.
  const CONST_307: DynamicDecimal<U307, i1024> = DynamicDecimal::<U307, i1024>::ONE;
  const CONST_308: DynamicDecimal<U308, u1024> = DynamicDecimal::<U308, u1024>::ONE;
  assert_eq!(CONST_307.into_parts(), (i1024::ONE, 0));
  assert_eq!(CONST_308.into_parts(), (u1024::ONE, 0));
  assert_eq!(DynamicDecimal::<U57, i192>::DIGITS, 57);
  assert_eq!(DynamicDecimal::<U57, u192>::DIGITS, 57);
  assert_eq!(DynamicDecimal::<U77, u256>::DIGITS, 77);
}

#[test]
fn aliases_match_expected_types_and_layouts() {
  assert_eq!(
    TypeId::of::<D18>(),
    TypeId::of::<DynamicDecimal<U18, i64>>()
  );
  assert_eq!(
    TypeId::of::<D38>(),
    TypeId::of::<DynamicDecimal<U38, i128>>()
  );
  assert_eq!(
    TypeId::of::<D76>(),
    TypeId::of::<DynamicDecimal<U76, i256>>()
  );
  assert_eq!(
    TypeId::of::<D100>(),
    TypeId::of::<DynamicDecimal<U100, i384>>()
  );
  assert_eq!(
    TypeId::of::<D307>(),
    TypeId::of::<DynamicDecimal<U307, i1024>>()
  );

  assert_eq!(D18::DIGITS, 18);
  assert_eq!(D38::DIGITS, 38);
  assert_eq!(D76::DIGITS, 76);
  assert_eq!(D100::DIGITS, 100);
  assert_eq!(D307::DIGITS, 307);

  const { assert!(D18::SIGNED && D38::SIGNED && D76::SIGNED && D100::SIGNED && D307::SIGNED) };
  assert_eq!(D18::ZERO.into_parts(), (0_i64, 0));
  assert_eq!(D38::ONE.into_parts(), (1_i128, 0));
  assert_eq!(D76::ONE.into_parts(), (i256::ONE, 0));
  assert_eq!(D100::ONE.into_parts(), (i384::ONE, 0));
  assert_eq!(D307::ONE.into_parts(), (i1024::ONE, 0));

  assert_abi_layout::<U18, i64>();
  assert_abi_layout::<U38, i128>();
  assert_abi_layout::<U76, i256>();
  assert_abi_layout::<U100, i384>();
  assert_abi_layout::<U307, i1024>();
}

fn generic_i192_zero<D>() -> DynamicDecimal<D, i192>
where
  (D, karat::typenum::U0): karat::traits::Layout<i192>,
{
  DynamicDecimal::<D, i192>::ZERO
}

#[test]
fn layout_bound_alone_proves_i192_zero() {
  assert_eq!(generic_i192_zero::<U1>().into_parts(), (i192::ZERO, 0));
  assert_eq!(generic_i192_zero::<U57>().into_parts(), (i192::ZERO, 0));
}

#[test]
fn wide_const_fronts_and_full_capacity_wide_division() {
  use karat::RoundingMode;

  macro_rules! check_wide_const_fronts {
    ($ty:ty, $div_scale:literal, $div_text:literal) => {{
      type T = $ty;
      // 1. `add::combine_*`: build `m = (10^DIGITS - 1) @ 0` by subtracting `1 @ 0` from `1 @ -D`.
      const TEN_D: T = match T::from_parts(T::ONE.into_parts().0, -(T::DIGITS as i32)) {
        Ok(value) => value,
        Err(_) => panic!("1 @ -DIGITS fits"),
      };
      const MAX_VAL: T = match TEN_D.try_sub(&T::ONE) {
        Ok(value) => value,
        Err(_) => panic!("10^DIGITS - 1 fits"),
      };
      const CANCELLED: T = match TEN_D.try_sub(&MAX_VAL) {
        Ok(value) => value,
        Err(_) => panic!("exact cancellation fits"),
      };
      const OVERFLOW_ADD: bool = matches!(
        MAX_VAL.try_add(&T::ONE),
        Err(DynamicDecimalError::OutOfRange)
      );
      const { assert!(OVERFLOW_ADD) };

      // 2. `mul::mul_round_*`: `(10^D - 1)^2 = (10^D - 2) * 10^D + 1`.
      const PROD_EVEN: T = match MAX_VAL.mul_round(
        &MAX_VAL,
        -(T::DIGITS as i32),
        RoundingMode::HalfEven,
      ) {
        Ok(value) => value,
        Err(_) => panic!("rounded square fits"),
      };
      const PROD_UP: T = match MAX_VAL.mul_round(&MAX_VAL, -(T::DIGITS as i32), RoundingMode::Up) {
        Ok(value) => value,
        Err(_) => panic!("rounded-up square fits"),
      };
      const PROD_EVEN_PLUS_STEP: T = match PROD_EVEN.try_add(&TEN_D) {
        Ok(value) => value,
        Err(_) => panic!("(10^D - 2) + 1 = 10^D - 1 fits"),
      };

      // 3. `div::quotient_raw_*_wide`: `m * 10^div_scale` overflows `N` limbs, forcing `2N` division.
      const QUOT_EXACT: T = match MAX_VAL.div_exact_at(&MAX_VAL, $div_scale) {
        Ok(value) => value,
        Err(_) => panic!("m / m at div_scale is exact"),
      };
      const QUOT_ROUND: T = match MAX_VAL.div_round(&MAX_VAL, $div_scale, RoundingMode::HalfEven) {
        Ok(value) => value,
        Err(_) => panic!("m / m rounded at div_scale fits"),
      };

      // 4. `rem::rem_magnitude_*`: `gap <= DIGITS` (`rem_scaled_*_wide`) and `gap > DIGITS` (`mod_product_*`).
      const TEN: T = match T::parse("10") {
        Ok(value) => value,
        Err(_) => panic!("10 fits"),
      };
      const THREE_HUNDREDTHS: T = match T::parse("0.03") {
        Ok(value) => value,
        Err(_) => panic!("0.03 fits"),
      };
      const REM_SCALED: T = match TEN.try_rem(&THREE_HUNDREDTHS) {
        Ok(value) => value,
        Err(_) => panic!("10 % 0.03 fits"),
      };
      const SEVEN_E_NEG_400: T = match T::parse("7e-400") {
        Ok(value) => value,
        Err(_) => panic!("7e-400 fits"),
      };
      const REM_MODPOW: T = match T::ONE.try_rem(&SEVEN_E_NEG_400) {
        Ok(value) => value,
        Err(_) => panic!("1 % 7e-400 fits"),
      };

      assert_eq!(MAX_VAL.coefficient_digits(), T::DIGITS);
      assert_eq!(MAX_VAL.scale(), 0);
      assert_eq!(CANCELLED.into_parts(), T::ONE.into_parts());
      assert_eq!(
        PROD_UP.into_parts(),
        (MAX_VAL.into_parts().0, -(T::DIGITS as i32))
      );
      assert_eq!(PROD_EVEN_PLUS_STEP.into_parts(), PROD_UP.into_parts());
      assert_eq!(
        QUOT_EXACT.into_parts(),
        T::parse($div_text).unwrap().into_parts()
      );
      assert_eq!(QUOT_EXACT.to_string(), $div_text);
      assert_eq!(QUOT_ROUND.into_parts(), QUOT_EXACT.into_parts());
      assert_eq!(REM_SCALED.to_string(), "0.01");
      assert_eq!(REM_SCALED.scale(), 2);
      assert_eq!(REM_MODPOW.to_string(), "4e-400");
      assert_eq!(REM_MODPOW.scale(), 400);
    }};
  }

  check_wide_const_fronts!(DynamicDecimal<U47, Int<U160, [u32; 5]>>, 2, "1.00");
  check_wide_const_fronts!(DynamicDecimal<U48, Uint<U160, [u32; 5]>>, 1, "1.0");
  check_wide_const_fronts!(DynamicDecimal<U307, Int<U1024, [u32; 32]>>, 2, "1.00");
  check_wide_const_fronts!(DynamicDecimal<U308, Uint<U1024, [u32; 32]>>, 1, "1.0");
  check_wide_const_fronts!(DynamicDecimal<U57, i192>, 2, "1.00");
  check_wide_const_fronts!(DynamicDecimal<U57, u192>, 1, "1.0");
  check_wide_const_fronts!(DynamicDecimal<U307, i1024>, 2, "1.00");
  check_wide_const_fronts!(DynamicDecimal<U308, u1024>, 1, "1.0");
}
