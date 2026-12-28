//! Tests for the bridge between [`Float`](crate::Float) and karat's arbitrary-width integers:
//! [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], native [`core::num::NonZero`], `From` into
//! exact formats, `to_f128`, `*_from_f128`, `*_from_float`, and `to_int_*`.

use core::{cell::RefCell, num::NonZero};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
use std::{
  boxed::Box,
  panic::{self, AssertUnwindSafe},
  string::String,
  sync::Once,
  thread_local, vec,
  vec::Vec,
};

use num_bigint::{BigInt, Sign};
use typenum::{
  U0, U1, U2, U3, U4, U5, U7, U8, U9, U10, U11, U12, U15, U17, U64, U65, U100, U112, U113, U114,
  U128, U129, U130, U200, U256, U1024, U16384, U32768, U65536,
};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, Model,
  StoragePattern,
  exact::{self, Exact},
  small_encodings,
};
use crate::{
  BinaryFloat, BoundedCastFrom, FiniteOnly, FixedInteger, Float, FloatLayout, FloatSource,
  FromFloatError, Ieee, Int, IntegerFloat, NanOnly, NonZeroInt, NonZeroUint, ParseFloatError,
  ParseFloatErrorKind, RoundingMode, Uint, X87,
  aliases::{
    self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80, i7, i1024, u0, u7, u256, u1024,
  },
  bigint::{self, MODES, Tier, floats::Words, tier},
};

/// Test-local adapter extracting and constructing the raw encoding bits of any binary float.
trait FloatBits: BinaryFloat {
  fn bits_u128(self) -> u128;
  fn from_bits_u128(bits: u128) -> Self;
}

impl<E, M, C, R> FloatBits for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn bits_u128(self) -> u128 {
    self.to_bits().to_u128()
  }

  fn from_bits_u128(bits: u128) -> Self {
    Self::from_bits(R::from_u128(bits))
  }
}

impl FloatBits for f32 {
  fn bits_u128(self) -> u128 {
    u128::from(self.to_bits())
  }

  fn from_bits_u128(bits: u128) -> Self {
    f32::from_bits(bits as u32)
  }
}

impl FloatBits for f64 {
  fn bits_u128(self) -> u128 {
    u128::from(self.to_bits())
  }

  fn from_bits_u128(bits: u128) -> Self {
    f64::from_bits(bits as u64)
  }
}

/// Reads an integer of up to 1024 bits back into a `BigInt` through `u1024`/`i1024`.
fn to_big<T>(value: &T) -> BigInt
where
  T: FixedInteger,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
{
  if T::SIGNED {
    let wide = i1024::wrapping_cast_from(value);
    bigint::from_limbs(&wide.to_limbs(), true)
  } else {
    let wide = u1024::wrapping_cast_from(value);
    bigint::from_limbs(&wide.to_limbs(), false)
  }
}

/// Builds an integer of up to 1024 bits from a `BigInt` and checks the round-trip back to `BigInt`.
fn from_big<T>(value: &BigInt) -> T
where
  T: FixedInteger + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
{
  let out = if T::SIGNED {
    let limbs = bigint::to_limbs::<16>(value, true).expect("signed value fits 1024 bits");
    T::wrapping_cast_from(i1024::from_limbs(limbs))
  } else {
    let limbs = bigint::to_limbs::<16>(value, false).expect("unsigned value fits 1024 bits");
    T::wrapping_cast_from(u1024::from_limbs(limbs))
  };
  assert_eq!(to_big(&out), *value, "roundtrip mismatch for {value}");
  out
}

/// Builds a `BigInt` with `bit_len` random bits from `words`.
fn random_magnitude(bit_len: u32, words: &mut Words) -> BigInt {
  if bit_len == 0 {
    return BigInt::ZERO;
  }
  let full_words = (bit_len / 64) as usize;
  let rem = bit_len % 64;
  let mut limbs = Vec::with_capacity(full_words + usize::from(rem > 0));
  for _ in 0..full_words {
    limbs.push(words.next());
  }
  if rem > 0 {
    limbs.push(words.next() & ((1u64 << rem) - 1));
  }
  bigint::from_limbs(&limbs, false)
}

/// Boundary, tie and random integers of `bits` bits (signed if `signed`)
/// for a target precision `p`.
fn integer_samples(bits: u32, signed: bool, precision: u32, seed: u64) -> Vec<BigInt> {
  let min = bigint::min(bits, signed);
  let max = bigint::max(bits, signed);
  let mut values = vec![
    BigInt::ZERO,
    BigInt::from(1u8),
    BigInt::from(-1i8),
    min.clone(),
    &min + 1u8,
    &max - 1u8,
    max.clone(),
  ];
  let ks = [
    precision,
    63,
    64,
    127,
    128,
    129,
    191,
    192,
    bits.saturating_sub(1),
  ];
  for k in ks {
    if k >= bits {
      continue;
    }
    let p2 = BigInt::from(1u8) << (k as usize);
    values.extend([&p2 - 1u8, p2.clone(), &p2 + 1u8]);
    if signed {
      values.extend([1u8 - &p2, -&p2, -&p2 - 1u8]);
    }
    if k >= precision {
      let half = BigInt::from(1u8) << ((k - precision) as usize);
      for mult in [1u8, 3u8] {
        let tie = &p2 + &half * mult;
        values.extend([&tie - 1u8, tie.clone(), &tie + 1u8]);
        if signed {
          values.extend([1u8 - &tie, -&tie, -&tie - 1u8]);
        }
      }
    }
  }
  let random_count = match tier() {
    Tier::Full => 1 << 10,
    Tier::Debug => 32,
    Tier::Miri => 2,
  };
  let mut words = Words::new(seed ^ (u64::from(bits) << 16) ^ u64::from(precision));
  if bits > 0 {
    let mag_bits = if signed { bits - 1 } else { bits };
    for _ in 0..random_count {
      let len = if mag_bits == 0 {
        0
      } else {
        1 + (words.next() % u64::from(mag_bits)) as u32
      };
      let mut val = random_magnitude(len, &mut words);
      if signed && (words.next() & 1) == 1 {
        val = -val;
      }
      values.push(val);
    }
  }
  values.retain(|v| min <= *v && *v <= max);
  values.sort_unstable();
  values.dedup();
  values
}

/// Converts a `BigInt` into an [`Exact`] dyadic number at exponent 0.
fn exact_of_big(v: &BigInt) -> Exact {
  match v.sign() {
    Sign::Minus => Exact {
      negative: true,
      significand: BigInt::from(v.magnitude().clone()),
      exponent: 0,
    },
    Sign::NoSign => Exact {
      negative: false,
      significand: BigInt::ZERO,
      exponent: 0,
    },
    Sign::Plus => Exact {
      negative: false,
      significand: BigInt::from(v.magnitude().clone()),
      exponent: 0,
    },
  }
}

/// Checks all four conversion forms of `F` on every sample of `T`, plus `to_f128`/`to_f64`/`to_f32`
/// parity when `F` is `f128`, `f64` or `f32`.
#[inline(never)]
fn check_into_float<T, F>(model: Model, seed: u64, check_inherent_to_f128: Option<fn(&T) -> u128>)
where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
  F: FloatBits,
{
  let samples = integer_samples(T::BITS, T::SIGNED, model.precision(), seed);
  for v in &samples {
    let x: T = from_big(v);
    let exact_val = exact_of_big(v);
    for mode in MODES {
      let expected = exact::convert_number(model, &exact_val, mode);
      assert_eq!(
        F::round_from(&x, mode).bits_u128(),
        expected.round_bits,
        "round_from {v} into {model:?} {mode:?}"
      );
      assert_eq!(
        F::saturating_from(&x, mode).bits_u128(),
        expected.saturating_bits,
        "saturating_from {v} into {model:?} {mode:?}"
      );
      assert_eq!(
        F::checked_from(&x, mode).map(FloatBits::bits_u128),
        expected.checked_bits,
        "checked_from {v} into {model:?} {mode:?}"
      );
    }
    let expected_exact = exact::convert_number(model, &exact_val, RoundingMode::HalfEven);
    assert_eq!(
      F::exact_from(&x).map(FloatBits::bits_u128),
      expected_exact.exact_bits,
      "exact_from {v} into {model:?}"
    );
    // Also exercise owned `FloatSource` conversion on `HalfEven`.
    assert_eq!(
      F::round_from(x.clone(), RoundingMode::HalfEven).bits_u128(),
      expected_exact.round_bits,
      "owned round_from {v} into {model:?}"
    );
    if let Some(inherent) = check_inherent_to_f128 {
      let via_round = aliases::f128::round_from(&x, RoundingMode::HalfEven).to_bits();
      assert_eq!(inherent(&x), via_round, "inherent to_f128 {v}");
      assert_eq!(
        IntegerFloat::to_f128(&x).to_bits(),
        via_round,
        "trait to_f128 {v}"
      );
      assert_eq!(
        IntegerFloat::to_f64(&x).to_bits(),
        f64::round_from(&x, RoundingMode::HalfEven).to_bits(),
        "to_f64 parity {v}"
      );
      assert_eq!(
        IntegerFloat::to_f32(&x).to_bits(),
        f32::round_from(&x, RoundingMode::HalfEven).to_bits(),
        "to_f32 parity {v}"
      );
    }
  }
}

/// Runs `check_into_float` across the six representative formats for an inline integer type.
#[inline(never)]
fn check_into_six_inline<T>(seed: u64, inherent_f128: fn(&T) -> u128)
where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
{
  check_into_float::<T, aliases::f16>(F16, seed + 1, None);
  check_into_float::<T, bf16>(BF16, seed + 2, None);
  check_into_float::<T, f8e4m3>(F8E4M3, seed + 3, None);
  check_into_float::<T, f64>(F64, seed + 4, None);
  check_into_float::<T, f80>(F80, seed + 5, None);
  check_into_float::<T, aliases::f128>(F128, seed + 6, Some(inherent_f128));
}

/// Runs `check_into_float` across the six representative formats for a heap integer type.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(never)]
fn check_into_six_heap<T>(seed: u64)
where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
{
  let via_trait: fn(&T) -> u128 = |x| IntegerFloat::to_f128(x).to_bits();
  check_into_float::<T, aliases::f16>(F16, seed + 1, None);
  check_into_float::<T, bf16>(BF16, seed + 2, None);
  check_into_float::<T, f8e4m3>(F8E4M3, seed + 3, None);
  check_into_float::<T, f64>(F64, seed + 4, None);
  check_into_float::<T, f80>(F80, seed + 5, None);
  check_into_float::<T, aliases::f128>(F128, seed + 6, Some(via_trait));
}

#[test]
fn into_floats_small_types() {
  check_into_six_inline::<u0>(0x100, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U1>>(0x110, |x| x.to_f128().to_bits());
  check_into_six_inline::<u7>(0x120, |x| x.to_f128().to_bits());
  check_into_six_inline::<i7>(0x130, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U8, [u64; 1]>>(0x140, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U64, u64>>(0x150, |x| x.to_f128().to_bits());
  check_into_six_inline::<Int<U64, [u8; 8]>>(0x160, |x| x.to_f128().to_bits());
}

#[test]
fn into_floats_wide_types() {
  check_into_six_inline::<Uint<U100, [u32; 4]>>(0x200, |x| x.to_f128().to_bits());
  check_into_six_inline::<Int<U128, i128>>(0x210, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U128, [u16; 8]>>(0x220, |x| x.to_f128().to_bits());
  check_into_six_inline::<Int<U129>>(0x230, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U200, [u8; 25]>>(0x240, |x| x.to_f128().to_bits());
  check_into_six_inline::<Int<U256, [u128; 2]>>(0x250, |x| x.to_f128().to_bits());
  check_into_six_inline::<Uint<U1024>>(0x260, |x| x.to_f128().to_bits());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn into_floats_heap_types() {
  check_into_six_heap::<Uint<U256, Box<[u64; 4]>>>(0x270);
  check_into_six_heap::<Int<U200, Rc<[u32; 7]>>>(0x280);
}

#[test]
fn into_floats_all_eleven_formats() {
  type Wide = Int<U256, [u128; 2]>;
  check_into_float::<Wide, f32>(F32, 0x301, None);
  check_into_float::<Wide, f8e5m2>(F8E5M2, 0x302, None);
  check_into_float::<Wide, f6e2m3>(F6E2M3, 0x303, None);
  check_into_float::<Wide, f6e3m2>(F6E3M2, 0x304, None);
  check_into_float::<Wide, f4e2m1>(F4E2M1, 0x305, None);
}

/// Checks one golden row across all eight `MODES`.
#[inline(never)]
fn check_golden_into<T, F>(value: &T, expected: [u128; 8], label: &str)
where
  T: FloatSource,
  F: FloatBits,
{
  for (mode, exp_bits) in MODES.into_iter().zip(expected) {
    assert_eq!(
      F::round_from(value, mode).bits_u128(),
      exp_bits,
      "{label} {mode:?}"
    );
  }
}

#[test]
fn into_floats_golden_rows() {
  let pow2 = |k: u32| BigInt::from(1u8) << (k as usize);

  let i256_min: Int<U256> = from_big(&-pow2(255));
  check_golden_into::<_, aliases::f128>(
    &i256_min,
    [0xc0fe_0000_0000_0000_0000_0000_0000_0000; 8],
    "i256 -2^255 -> f128",
  );

  let i256_min_p1: Int<U256> = from_big(&-(pow2(255) - 1u8));
  check_golden_into::<_, aliases::f128>(
    &i256_min_p1,
    [
      0xc0fe_0000_0000_0000_0000_0000_0000_0000,
      0xc0fd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0xc0fd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0xc0fe_0000_0000_0000_0000_0000_0000_0000,
      0xc0fe_0000_0000_0000_0000_0000_0000_0000,
      0xc0fe_0000_0000_0000_0000_0000_0000_0000,
      0xc0fe_0000_0000_0000_0000_0000_0000_0000,
      0xc0fd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ],
    "i256 -(2^255 - 1) -> f128",
  );

  let u256_max: Uint<U256> = from_big(&(pow2(256) - 1u8));
  check_golden_into::<_, aliases::f128>(
    &u256_max,
    [
      0x40ff_0000_0000_0000_0000_0000_0000_0000,
      0x40fe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x40ff_0000_0000_0000_0000_0000_0000_0000,
      0x40fe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x40ff_0000_0000_0000_0000_0000_0000_0000,
      0x40ff_0000_0000_0000_0000_0000_0000_0000,
      0x40ff_0000_0000_0000_0000_0000_0000_0000,
      0x40fe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ],
    "u256 2^256 - 1 -> f128",
  );

  let u256_tie: Uint<U256> = from_big(&(pow2(200) + pow2(87)));
  check_golden_into::<_, aliases::f128>(
    &u256_tie,
    [
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
    ],
    "u256 2^200 + 2^87 -> f128",
  );

  let u256_above: Uint<U256> = from_big(&(pow2(200) + pow2(87) + 1u8));
  check_golden_into::<_, aliases::f128>(
    &u256_above,
    [
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
    ],
    "u256 2^200 + 2^87 + 1 -> f128",
  );

  let u256_below: Uint<U256> = from_big(&(pow2(200) + pow2(87) - 1u8));
  check_golden_into::<_, aliases::f128>(
    &u256_below,
    [
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0000,
      0x40c7_0000_0000_0000_0000_0000_0000_0001,
    ],
    "u256 2^200 + 2^87 - 1 -> f128",
  );

  let i256_neg_tie: Int<U256> = from_big(&-(pow2(200) + pow2(87)));
  check_golden_into::<_, aliases::f128>(
    &i256_neg_tie,
    [
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0000,
      0xc0c7_0000_0000_0000_0000_0000_0000_0000,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0000,
      0xc0c7_0000_0000_0000_0000_0000_0000_0000,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
    ],
    "i256 -(2^200 + 2^87) -> f128",
  );

  let i256_neg_odd_tie: Int<U256> = from_big(&-(pow2(200) + pow2(87) * 3u8));
  check_golden_into::<_, aliases::f128>(
    &i256_neg_odd_tie,
    [
      0xc0c7_0000_0000_0000_0000_0000_0000_0002,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0002,
      0xc0c7_0000_0000_0000_0000_0000_0000_0002,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
      0xc0c7_0000_0000_0000_0000_0000_0000_0002,
      0xc0c7_0000_0000_0000_0000_0000_0000_0001,
    ],
    "i256 -(2^200 + 3*2^87) -> f128",
  );

  let u129_tie: Uint<U129> = from_big(&(pow2(128) + pow2(64)));
  check_golden_into::<_, f80>(
    &u129_tie,
    [
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0001,
    ],
    "u129 2^128 + 2^64 -> f80",
  );

  let u129_above: Uint<U129> = from_big(&(pow2(128) + pow2(64) + 1u8));
  check_golden_into::<_, f80>(
    &u129_above,
    [
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0000,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0001,
      0x407f_8000_0000_0000_0001,
    ],
    "u129 2^128 + 2^64 + 1 -> f80",
  );

  let i130_near: Int<U130> = from_big(&-(pow2(129) - 1u8));
  check_golden_into::<_, f80>(
    &i130_near,
    [
      0xc080_8000_0000_0000_0000,
      0xc07f_ffff_ffff_ffff_ffff,
      0xc07f_ffff_ffff_ffff_ffff,
      0xc080_8000_0000_0000_0000,
      0xc080_8000_0000_0000_0000,
      0xc080_8000_0000_0000_0000,
      0xc080_8000_0000_0000_0000,
      0xc07f_ffff_ffff_ffff_ffff,
    ],
    "i130 -(2^129 - 1) -> f80",
  );

  let u256_f64_tie: Uint<U256> = from_big(&(pow2(200) + pow2(147)));
  check_golden_into::<_, f64>(
    &u256_f64_tie,
    [
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0001,
    ],
    "u256 2^200 + 2^147 -> f64",
  );

  let u256_f64_above: Uint<U256> = from_big(&(pow2(200) + pow2(147) + 1u8));
  check_golden_into::<_, f64>(
    &u256_f64_above,
    [
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0000,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0001,
      0x4c70_0000_0000_0001,
    ],
    "u256 2^200 + 2^147 + 1 -> f64",
  );

  let i200_f32_ovf: Int<U200> = from_big(&-(pow2(140) - 1u8));
  check_golden_into::<_, f32>(
    &i200_f32_ovf,
    [
      0xff80_0000,
      0xff7f_ffff,
      0xff7f_ffff,
      0xff80_0000,
      0xff80_0000,
      0xff80_0000,
      0xff80_0000,
      0xff7f_ffff,
    ],
    "i200 -(2^140 - 1) -> f32",
  );

  let u128_f32: Uint<U128> = from_big(&(pow2(127) + pow2(103) + 1u8));
  check_golden_into::<_, f32>(
    &u128_f32,
    [
      0x7f00_0001,
      0x7f00_0000,
      0x7f00_0001,
      0x7f00_0000,
      0x7f00_0001,
      0x7f00_0001,
      0x7f00_0001,
      0x7f00_0001,
    ],
    "u128 2^127 + 2^103 + 1 -> f32",
  );

  let u200_bf16_tie: Uint<U200> = from_big(&(pow2(100) + pow2(92)));
  check_golden_into::<_, bf16>(
    &u200_bf16_tie,
    [
      0x7181, 0x7180, 0x7181, 0x7180, 0x7181, 0x7180, 0x7180, 0x7181,
    ],
    "u200 2^100 + 2^92 -> bf16",
  );

  let u200_bf16_above: Uint<U200> = from_big(&(pow2(100) + pow2(92) + 1u8));
  check_golden_into::<_, bf16>(
    &u200_bf16_above,
    [
      0x7181, 0x7180, 0x7181, 0x7180, 0x7181, 0x7181, 0x7181, 0x7181,
    ],
    "u200 2^100 + 2^92 + 1 -> bf16",
  );

  let u200_bf16_ovf: Uint<U200> = from_big(&(pow2(150) + pow2(142) + 1u8));
  check_golden_into::<_, bf16>(
    &u200_bf16_ovf,
    [
      0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f,
    ],
    "u200 2^150 + 2^142 + 1 -> bf16",
  );

  check_golden_into::<_, bf16>(
    &Uint::<U9>::new(257),
    [
      0x4381, 0x4380, 0x4381, 0x4380, 0x4381, 0x4380, 0x4380, 0x4381,
    ],
    "u9 257 -> bf16",
  );
  check_golden_into::<_, bf16>(
    &Uint::<U9>::new(259),
    [
      0x4382, 0x4381, 0x4382, 0x4381, 0x4382, 0x4381, 0x4382, 0x4381,
    ],
    "u9 259 -> bf16",
  );
  check_golden_into::<_, aliases::f16>(
    &Int::<U17>::new(-65519),
    [
      0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfbff, 0xfbff, 0xfbff, 0xfbff,
    ],
    "i17 -65519 -> f16",
  );
  check_golden_into::<_, aliases::f16>(
    &Int::<U17>::new(-65520),
    [
      0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfbff, 0xfc00, 0xfbff,
    ],
    "i17 -65520 -> f16",
  );

  let u256_2p200: Uint<U256> = from_big(&pow2(200));
  check_golden_into::<_, f8e4m3>(
    &u256_2p200,
    [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
    "u256 2^200 -> f8e4m3",
  );
  check_golden_into::<_, f6e2m3>(&Int::<U4>::new(-7), [0x3e; 8], "i4 -7 -> f6e2m3");
  check_golden_into::<_, f4e2m1>(
    &Uint::<U3>::new(5),
    [0x7, 0x6, 0x7, 0x6, 0x7, 0x6, 0x6, 0x7],
    "u3 5 -> f4e2m1",
  );
  check_golden_into::<_, aliases::f16>(&Uint::<U200>::ZERO, [0x0000; 8], "u200 0 -> f16");
}

#[inline(never)]
fn check_f128_overflow_uint16384() {
  // 2^16384 - 2^16270: bits 16270..16384 set; 16270 = 254 * 64 + 14.
  let mut limbs = [0u64; 256];
  limbs[254] = u64::MAX << 14;
  limbs[255] = u64::MAX;
  let half = Uint::<U16384>::from_limbs(limbs);
  let below = half.wrapping_sub(&Uint::<U16384>::ONE);
  check_golden_into::<_, aliases::f128>(
    &half,
    [
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ],
    "u16384 2^16384 - 2^16270 -> f128",
  );
  check_golden_into::<_, aliases::f128>(
    &below,
    [
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ],
    "u16384 2^16384 - 2^16270 - 1 -> f128",
  );
}

#[inline(never)]
fn check_f128_overflow_int32768() {
  // -2^16384 in two's complement of 32768 bits: bits 0..16384 clear, bits 16384..32768 set.
  let mut limbs = [0u64; 512];
  limbs[256..].fill(u64::MAX);
  let neg = Int::<U32768>::from_limbs(limbs);
  check_golden_into::<_, aliases::f128>(
    &neg,
    [
      0xffff_0000_0000_0000_0000_0000_0000_0000,
      0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0xffff_0000_0000_0000_0000_0000_0000_0000,
      0xffff_0000_0000_0000_0000_0000_0000_0000,
      0xffff_0000_0000_0000_0000_0000_0000_0000,
      0xffff_0000_0000_0000_0000_0000_0000_0000,
      0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ],
    "i32768 -2^16384 -> f128",
  );
}

#[test]
fn into_f128_overflow() {
  if tier().is_miri() {
    return;
  }
  check_f128_overflow_uint16384();
  check_f128_overflow_int32768();
}

/// Checks that a non-zero source converts identically to its underlying integer under `HalfEven`
/// and `Up05`, by value and by reference, across representative floats.
#[expect(
  clippy::needless_borrows_for_generic_args,
  reason = "both owned and borrowed non-zero sources are under test"
)]
fn check_nonzero_pair<N: FloatSource + Copy, I: FloatSource>(nz: N, raw: &I) {
  for mode in [RoundingMode::HalfEven, RoundingMode::Up05] {
    assert_eq!(
      aliases::f16::round_from(nz, mode).to_bits(),
      aliases::f16::round_from(raw, mode).to_bits()
    );
    assert_eq!(
      aliases::f16::round_from(&nz, mode).to_bits(),
      aliases::f16::round_from(raw, mode).to_bits()
    );
    assert_eq!(
      bf16::round_from(nz, mode).to_bits(),
      bf16::round_from(raw, mode).to_bits()
    );
    assert_eq!(
      f80::round_from(nz, mode).to_bits(),
      f80::round_from(raw, mode).to_bits()
    );
    assert_eq!(
      aliases::f128::round_from(nz, mode).to_bits(),
      aliases::f128::round_from(raw, mode).to_bits()
    );
    assert_eq!(
      f64::round_from(&nz, mode).to_bits(),
      f64::round_from(raw, mode).to_bits()
    );
  }
}

#[test]
fn into_floats_nonzero() {
  // Karat non-zero integers: NonZeroUint<U200>, NonZeroInt<U7, NonZero<i8>>,
  // NonZeroInt<U256, [u64; 4]>.
  let u200_vals = integer_samples(200, false, 113, 0x4001);
  for v in u200_vals
    .iter()
    .filter(|v| v.sign() != Sign::NoSign)
    .take(16)
  {
    let raw: Uint<U200> = from_big(v);
    let nz = NonZeroUint::<U200>::new(raw).expect("nonzero");
    check_nonzero_pair(nz, &raw);
  }

  let i7_vals = [
    -64i8, -63, -33, -17, -9, -5, -2, -1, 1, 2, 5, 9, 17, 33, 62, 63,
  ];
  for v in i7_vals {
    let raw = i7::new(v);
    let nz = NonZeroInt::<U7, NonZero<i8>>::new(raw).expect("nonzero");
    check_nonzero_pair(nz, &raw);
  }

  let i256_vals = integer_samples(256, true, 113, 0x4002);
  for v in i256_vals
    .iter()
    .filter(|v| v.sign() != Sign::NoSign)
    .take(16)
  {
    let raw: Int<U256, [u64; 4]> = from_big(v);
    let nz = NonZeroInt::<U256, [u64; 4]>::new(raw).expect("nonzero");
    check_nonzero_pair(nz, &raw);
  }

  // All twelve native `core::num::NonZero` integers, 16 nonzero values each.
  macro_rules! check_native_nonzero {
    (unsigned $($ty:ident)+) => {$(
      let vals: [$ty; 16] = [
        1,
        2,
        3,
        5,
        7,
        9,
        15,
        16,
        17,
        31,
        63,
        127,
        $ty::MAX / 3,
        $ty::MAX / 2,
        $ty::MAX - 1,
        $ty::MAX,
      ];
      for v in vals {
        let nz = NonZero::<$ty>::new(v).expect("nonzero");
        check_nonzero_pair(nz, &v);
      }
    )+};
    (signed $($ty:ident)+) => {$(
      let vals: [$ty; 16] = [
        $ty::MIN,
        $ty::MIN + 1,
        $ty::MIN / 2,
        -63,
        -17,
        -9,
        -3,
        -1,
        1,
        3,
        9,
        17,
        63,
        $ty::MAX / 2,
        $ty::MAX - 1,
        $ty::MAX,
      ];
      for v in vals {
        let nz = NonZero::<$ty>::new(v).expect("nonzero");
        check_nonzero_pair(nz, &v);
      }
    )+};
  }
  check_native_nonzero!(unsigned u8 u16 u32 u64 u128 usize);
  check_native_nonzero!(signed i8 i16 i32 i64 i128 isize);
}

/// Checks lossless `From<T> for F` against `exact::encode` and `F::exact_from`.
#[inline(never)]
fn check_from_exact<T, F>(model: Model, seed: u64)
where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
  F: FloatBits + From<T>,
{
  let min = bigint::min(T::BITS, T::SIGNED);
  let max = bigint::max(T::BITS, T::SIGNED);
  let samples: Vec<BigInt> = if T::BITS <= 12 {
    let lo = i64::try_from(&min).unwrap();
    let hi = i64::try_from(&max).unwrap();
    match tier() {
      Tier::Full => (lo..=hi).map(BigInt::from).collect(),
      Tier::Debug => {
        let mut out: Vec<i64> = (lo..=hi).step_by(7).collect();
        for edge in [lo, lo + 1, -1, 0, 1, hi - 1, hi] {
          if (lo..=hi).contains(&edge) {
            out.push(edge);
          }
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(BigInt::from).collect()
      }
      Tier::Miri => {
        let mut out: Vec<i64> = [lo, -1, 0, 1, hi]
          .into_iter()
          .filter(|v| (lo..=hi).contains(v))
          .collect();
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(BigInt::from).collect()
      }
    }
  } else {
    integer_samples(T::BITS, T::SIGNED, model.precision(), seed)
  };
  for v in &samples {
    let x: T = from_big(v);
    let exact_val = exact_of_big(v);
    let expected = exact::encode(model, exact_val.negative, &exact_val.significand, 0);
    assert_eq!(
      F::from(x.clone()).bits_u128(),
      expected,
      "From {v} into {model:?}"
    );
    assert_eq!(
      F::exact_from(&x).map(FloatBits::bits_u128),
      Ok(expected),
      "exact_from {v} into {model:?}"
    );
  }
}

#[test]
fn from_exact_widths() {
  // f16: Uint<U11>, Int<U12>
  check_from_exact::<Uint<U11>, aliases::f16>(F16, 0x5001);
  check_from_exact::<Int<U12>, aliases::f16>(F16, 0x5002);
  check_from_exact::<Uint<U11, [u8; 2]>, Float<U5, U10, Ieee, [u8; 2]>>(F16, 0x5003);
  check_from_exact::<Int<U12, [u16; 1]>, Float<U5, U10, Ieee, [u8; 2]>>(F16, 0x5004);

  // bf16: Uint<U8>, Int<U9>
  check_from_exact::<Uint<U8>, bf16>(BF16, 0x5005);
  check_from_exact::<Int<U9>, bf16>(BF16, 0x5006);
  check_from_exact::<Uint<U8, [u8; 1]>, Float<U8, U7, Ieee, [u8; 2]>>(BF16, 0x5007);
  check_from_exact::<Int<U9, [u8; 2]>, Float<U8, U7, Ieee, [u8; 2]>>(BF16, 0x5008);

  // f128: Uint<U113>, Int<U114>
  check_from_exact::<Uint<U113>, aliases::f128>(F128, 0x5009);
  check_from_exact::<Int<U114>, aliases::f128>(F128, 0x500a);
  check_from_exact::<Uint<U113, [u64; 2]>, Float<U15, U112, Ieee, [u64; 2]>>(F128, 0x500b);
  check_from_exact::<Int<U114, [u64; 2]>, Float<U15, U112, Ieee, [u64; 2]>>(F128, 0x500c);

  // f80: Uint<U64>, Int<U65>
  check_from_exact::<Uint<U64>, f80>(F80, 0x500d);
  check_from_exact::<Int<U65>, f80>(F80, 0x500e);
  check_from_exact::<Uint<U64, [u32; 2]>, Float<U15, U64, X87, [u8; 10]>>(F80, 0x500f);
  check_from_exact::<Int<U65, [u64; 2]>, Float<U15, U64, X87, [u8; 10]>>(F80, 0x5010);

  // f8e4m3: Uint<U4>, Int<U5>
  check_from_exact::<Uint<U4>, f8e4m3>(F8E4M3, 0x5011);
  check_from_exact::<Int<U5>, f8e4m3>(F8E4M3, 0x5012);
  check_from_exact::<Uint<U4, [u8; 1]>, Float<U4, U3, NanOnly, [u8; 1]>>(F8E4M3, 0x5013);
  check_from_exact::<Int<U5, [u8; 1]>, Float<U4, U3, NanOnly, [u8; 1]>>(F8E4M3, 0x5014);

  // f8e5m2: Uint<U3>, Int<U4>
  check_from_exact::<Uint<U3>, f8e5m2>(F8E5M2, 0x5015);
  check_from_exact::<Int<U4>, f8e5m2>(F8E5M2, 0x5016);
  check_from_exact::<Uint<U3, [u8; 1]>, Float<U5, U2, Ieee, [u8; 1]>>(F8E5M2, 0x5017);
  check_from_exact::<Int<U4, [u8; 1]>, Float<U5, U2, Ieee, [u8; 1]>>(F8E5M2, 0x5018);

  // f6e2m3: Uint<U3>, Int<U3>
  check_from_exact::<Uint<U3>, f6e2m3>(F6E2M3, 0x5019);
  check_from_exact::<Int<U3>, f6e2m3>(F6E2M3, 0x501a);
  check_from_exact::<Uint<U3, [u8; 1]>, Float<U2, U3, FiniteOnly, [u8; 1]>>(F6E2M3, 0x501b);
  check_from_exact::<Int<U3, [u8; 1]>, Float<U2, U3, FiniteOnly, [u8; 1]>>(F6E2M3, 0x501c);

  // f6e3m2: Uint<U3>, Int<U4>
  check_from_exact::<Uint<U3>, f6e3m2>(F6E3M2, 0x501d);
  check_from_exact::<Int<U4>, f6e3m2>(F6E3M2, 0x501e);
  check_from_exact::<Uint<U3, [u8; 1]>, Float<U3, U2, FiniteOnly, [u8; 1]>>(F6E3M2, 0x501f);
  check_from_exact::<Int<U4, [u8; 1]>, Float<U3, U2, FiniteOnly, [u8; 1]>>(F6E3M2, 0x5020);

  // f4e2m1: Uint<U2>, Int<U3>
  check_from_exact::<Uint<U2>, f4e2m1>(F4E2M1, 0x5021);
  check_from_exact::<Int<U3>, f4e2m1>(F4E2M1, 0x5022);
  check_from_exact::<Uint<U2, [u8; 1]>, Float<U2, U1, FiniteOnly, [u8; 1]>>(F4E2M1, 0x5023);
  check_from_exact::<Int<U3, [u8; 1]>, Float<U2, U1, FiniteOnly, [u8; 1]>>(F4E2M1, 0x5024);
}

#[test]
fn const_and_generic_usage() {
  const MAX_F128: aliases::f128 = Uint::<U200>::MAX.to_f128();
  const ONE_F128: aliases::f128 = u7::ONE.to_f128();
  // 2^200 - 1 rounds HalfEven to 2^200 (biased exponent 16383 + 200 = 16583 = 0x40c7).
  assert_eq!(
    MAX_F128.to_bits(),
    0x40c7_0000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(ONE_F128.to_bits(), aliases::f128::ONE.to_bits());

  const FIVE_HALF: aliases::f128 = aliases::f128::from_f64(5.5);
  const ROUNDED_5_5: [Result<u7, FromFloatError>; 8] = [
    u7::round_from_f128(FIVE_HALF, RoundingMode::Up),
    u7::round_from_f128(FIVE_HALF, RoundingMode::Down),
    u7::round_from_f128(FIVE_HALF, RoundingMode::Ceiling),
    u7::round_from_f128(FIVE_HALF, RoundingMode::Floor),
    u7::round_from_f128(FIVE_HALF, RoundingMode::HalfUp),
    u7::round_from_f128(FIVE_HALF, RoundingMode::HalfDown),
    u7::round_from_f128(FIVE_HALF, RoundingMode::HalfEven),
    u7::round_from_f128(FIVE_HALF, RoundingMode::Up05),
  ];
  assert_eq!(
    ROUNDED_5_5,
    [6, 5, 6, 5, 6, 5, 6, 6].map(|n| Ok(u7::new(n)))
  );

  const EXACT_5_5: Result<u7, FromFloatError> = u7::exact_from_f128(FIVE_HALF);
  const EXACT_5: Result<u7, FromFloatError> = u7::exact_from_f128(aliases::f128::from_f64(5.0));
  assert_eq!(EXACT_5_5, Err(FromFloatError::Inexact));
  assert_eq!(EXACT_5, Ok(u7::new(5)));

  const TWO_200: aliases::f128 =
    aliases::f128::from_bits(0x40c7_0000_0000_0000_0000_0000_0000_0000);
  const CHK_256: Option<u256> = u256::checked_from_f128(TWO_200);
  const SAT_256: u256 = u256::saturating_from_f128(TWO_200);
  const CHK_128: Option<Uint<U128>> = Uint::<U128>::checked_from_f128(TWO_200);
  const SAT_128: Uint<U128> = Uint::<U128>::saturating_from_f128(TWO_200);
  let expected_2p200 = u256::from_limbs([0, 0, 0, 1 << 8]);
  assert_eq!(CHK_256, Some(expected_2p200));
  assert_eq!(SAT_256, expected_2p200);
  assert_eq!(CHK_128, None);
  assert_eq!(SAT_128, Uint::<U128>::MAX);

  // Generic code with `IntegerFloat` and `BinaryFloat` alone, and `FixedInteger + IntegerFloat`
  // with unambiguous `T::BITS`.
  fn half<T: IntegerFloat, F: BinaryFloat>(x: &T, mode: RoundingMode) -> Result<T, FromFloatError> {
    let float = F::round_from(x, mode);
    T::round_from_float(float, mode)
  }

  fn most<T: FixedInteger + IntegerFloat>() -> u32 {
    T::BITS
  }

  let u200_val: Uint<U200> = from_big(&(BigInt::from(1u8) << 199));
  assert_eq!(
    half::<Uint<U200>, aliases::f128>(&u200_val, RoundingMode::HalfEven),
    Ok(u200_val)
  );
  assert_eq!(
    half::<Int<U7>, aliases::f16>(&i7::new(-45), RoundingMode::HalfEven),
    Ok(i7::new(-45))
  );
  assert_eq!(
    half::<Uint<U200>, aliases::f16>(&u200_val, RoundingMode::HalfEven),
    Err(FromFloatError::Infinite)
  );
  assert_eq!(most::<u7>(), 7);
  assert_eq!(most::<Int<U200>>(), 200);
  assert_eq!(most::<u64>(), 64);
}

#[test]
fn wide_integer_const_conversion_avoids_double_rounding() {
  const N: Uint<U128> = Uint::<U128>::new((1u128 << 113) + 1);
  const DIGITS: &str = "10384593717069655257060992658440193";
  assert_eq!(DIGITS.parse::<u128>(), Ok(N.value()));

  // Converting `2^113 + 1` through `f128` rounds to `2^113` first, so `bf16` upward gives
  // `0x7800` instead of `0x7801`.
  const VIA_F128: bf16 = bf16::round_from_f128(N.to_f128(), RoundingMode::Up);
  const EXACT_VIA_F128: Result<bf16, FromFloatError> = bf16::exact_from_f128(N.to_f128());
  assert_eq!(VIA_F128.to_bits(), 0x7800);
  assert_eq!(EXACT_VIA_F128.map(|x| x.to_bits()), Ok(0x7800));

  // Direct conversion and `const` decimal parsing round once, giving `0x7801` and `Inexact`.
  const VIA_STR: Result<bf16, ParseFloatError> = bf16::round_from_str(DIGITS, RoundingMode::Up);
  const EXACT_VIA_STR: Result<bf16, ParseFloatError> = bf16::exact_from_str(DIGITS);
  assert_eq!(VIA_STR.map(|x| x.to_bits()), Ok(0x7801));
  assert_eq!(
    EXACT_VIA_STR.map_err(|e| e.kind()),
    Err(ParseFloatErrorKind::Inexact)
  );
  assert_eq!(bf16::round_from(N, RoundingMode::Up).to_bits(), 0x7801);
  assert_eq!(
    bf16::round_from(N.value(), RoundingMode::Up).to_bits(),
    0x7801
  );
  assert_eq!(
    bf16::exact_from(N).map(|x| x.to_bits()),
    Err(FromFloatError::Inexact)
  );
  assert_eq!(
    bf16::exact_from(N.value()).map(|x| x.to_bits()),
    Err(FromFloatError::Inexact)
  );
}

/// Independent big-integer oracle for `round_from_float(bits, mode)` into `(target_bits, signed)`.
fn oracle_round_out(
  model: Model,
  bits: u128,
  mode: RoundingMode,
  target_bits: u32,
  signed: bool,
) -> Result<BigInt, FromFloatError> {
  let (class, neg) = model.decode(bits);
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => Err(FromFloatError::Nan),
    Class::Infinity => Err(FromFloatError::Infinite),
    Class::Zero => Ok(BigInt::ZERO),
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      if sig == 0 {
        return Ok(BigInt::ZERO);
      }
      let min = bigint::min(target_bits, signed);
      let max = bigint::max(target_bits, signed);
      let rounded = if exp >= 0 {
        let len = (u128::BITS - sig.leading_zeros()) + exp as u32;
        if len > target_bits + 1 {
          return Err(if neg {
            FromFloatError::NegOverflow
          } else {
            FromFloatError::PosOverflow
          });
        }
        let mag = BigInt::from(sig) << (exp as usize);
        if neg { -mag } else { mag }
      } else {
        let shift = (-exp) as u32;
        let sig_len = u128::BITS - sig.leading_zeros();
        if shift > sig_len {
          let small = BigInt::from(if neg { -1i8 } else { 1i8 });
          bigint::round(&small, &BigInt::from(4u8), mode)
        } else {
          let divisor = BigInt::from(1u8) << (shift as usize);
          let num = if neg {
            -BigInt::from(sig)
          } else {
            BigInt::from(sig)
          };
          bigint::round(&num, &divisor, mode)
        }
      };
      if rounded < min {
        Err(FromFloatError::NegOverflow)
      } else if rounded > max {
        Err(FromFloatError::PosOverflow)
      } else {
        Ok(rounded)
      }
    }
  }
}

/// Independent big-integer oracle for `exact_from_float(bits)` into `(target_bits, signed)`.
fn oracle_exact_out(
  model: Model,
  bits: u128,
  target_bits: u32,
  signed: bool,
) -> Result<BigInt, FromFloatError> {
  let (class, neg) = model.decode(bits);
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => Err(FromFloatError::Nan),
    Class::Infinity => Err(FromFloatError::Infinite),
    Class::Zero => Ok(BigInt::ZERO),
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      if sig == 0 {
        return Ok(BigInt::ZERO);
      }
      let min = bigint::min(target_bits, signed);
      let max = bigint::max(target_bits, signed);
      if exp >= 0 {
        let len = (u128::BITS - sig.leading_zeros()) + exp as u32;
        if len > target_bits + 1 {
          return Err(if neg {
            FromFloatError::NegOverflow
          } else {
            FromFloatError::PosOverflow
          });
        }
        let mag = BigInt::from(sig) << (exp as usize);
        let val = if neg { -mag } else { mag };
        if val < min {
          Err(FromFloatError::NegOverflow)
        } else if val > max {
          Err(FromFloatError::PosOverflow)
        } else {
          Ok(val)
        }
      } else {
        let shift = (-exp) as u32;
        let sig_len = u128::BITS - sig.leading_zeros();
        if shift > sig_len {
          if neg {
            if min == BigInt::ZERO {
              Err(FromFloatError::NegOverflow)
            } else {
              Err(FromFloatError::Inexact)
            }
          } else if max == BigInt::ZERO {
            Err(FromFloatError::PosOverflow)
          } else {
            Err(FromFloatError::Inexact)
          }
        } else {
          let divisor = BigInt::from(1u8) << (shift as usize);
          let num = if neg {
            -BigInt::from(sig)
          } else {
            BigInt::from(sig)
          };
          if num < &min * &divisor {
            Err(FromFloatError::NegOverflow)
          } else if num > &max * &divisor {
            Err(FromFloatError::PosOverflow)
          } else if (&num % &divisor).sign() != Sign::NoSign {
            Err(FromFloatError::Inexact)
          } else {
            Ok(&num / &divisor)
          }
        }
      }
    }
  }
}

/// Bit patterns of `model` for testing conversions into an integer of `target_bits` bits.
fn float_samples_for_target(model: Model, target_bits: u32, seed: u64) -> Vec<u128> {
  if model.bits() <= 8 {
    return small_encodings(model.bits());
  }
  let total_bits = model.bits();
  let mask = u128::MAX >> (128 - total_bits);
  let sign_bit = 1u128 << (total_bits - 1);
  let sig_mask = u128::MAX >> (128 - model.sig_bits);
  let exp_max = (1u128 << model.exp_bits) - 1;

  let mut out = vec![
    0,
    sign_bit,
    1,
    sign_bit | 1,
    model.max_bits(),
    sign_bit | model.max_bits(),
  ];
  if let Some(inf) = model.infinity_bits() {
    out.push(inf);
    out.push(sign_bit | inf);
    // Signaling NaN (low payload bit set, quiet bit clear).
    out.push(inf | 1);
    out.push(sign_bit | inf | 1);
  }
  if let Some(nan) = model.nan_bits() {
    out.push(nan);
    out.push(sign_bit | nan);
  }
  if model.kind == Kind::X87 {
    // Unnormals and pseudo-denormals.
    out.extend([
      0x0000_8000_0000_0000_0000,
      0x8000_8000_0000_0000_0000,
      0x3fff_0000_0000_0000_0000,
      0xbfff_0000_0000_0000_0000,
    ]);
  }
  // 0.25, 0.5, 1.5, 2.5, 5.5, 6.5, 10.5 and their negations (multiples of 2^-2).
  for quarters in [1u8, 2, 6, 10, 22, 26, 42] {
    for neg in [false, true] {
      out.push(exact::encode(model, neg, &BigInt::from(quarters), -2));
    }
  }
  // `2^(B - 1)` and `2^B`, with both neighbors and `± 0.5` where representable.
  for exp in [target_bits.saturating_sub(1), target_bits] {
    let e = exp as i32;
    if e < model.emin() || e > model.emax() {
      continue;
    }
    let biased = (e + model.bias()) as u128;
    let pow_bits = match model.kind {
      Kind::X87 => (biased << model.sig_bits) | (1u128 << (model.sig_bits - 1)),
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => biased << model.sig_bits,
    };
    let below = match model.kind {
      Kind::X87 => {
        if biased > 1 {
          ((biased - 1) << model.sig_bits) | sig_mask
        } else {
          (1u128 << (model.sig_bits - 1)) - 1
        }
      }
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => pow_bits - 1,
    };
    let above = pow_bits + 1;
    for p in [below, pow_bits, above] {
      let (cls, _) = model.decode(p);
      if !cls.is_unsupported() {
        out.push(p);
        out.push(sign_bit | p);
      }
    }
    // `2^exp ± 0.5` = `(2^(exp + 1) ± 1) * 2^-1`.
    let base_halves = BigInt::from(1u8) << ((exp + 1) as usize);
    for half_val in [&base_halves - 1u8, &base_halves + 1u8] {
      let ex = Exact {
        negative: false,
        significand: half_val,
        exponent: -1,
      };
      if let Ok(b) = exact::convert_number(model, &ex, RoundingMode::HalfEven).exact_bits {
        out.push(b);
        out.push(sign_bit | b);
      }
    }
  }

  let random_count = match tier() {
    Tier::Full => 1 << 10,
    Tier::Debug => 32,
    Tier::Miri => 2,
  };
  let lo_e = (-3i32).max(model.emin());
  let hi_e = (target_bits as i32 + 2).min(model.emax());
  let span = (hi_e - lo_e + 1).max(1) as u64;
  let mut words = Words::new(seed ^ (u64::from(target_bits) << 16) ^ u64::from(model.bits()));
  for _ in 0..random_count {
    let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    let e = lo_e + (words.next() % span) as i32;
    let biased = (e + model.bias()).clamp(0, exp_max as i32) as u128;
    let mut pat = (raw & sign_bit) | (biased << model.sig_bits) | (raw & sig_mask);
    if model.kind == Kind::X87 && biased != 0 {
      pat |= 1u128 << (model.sig_bits - 1);
    }
    out.push(pat);
  }
  out.sort_unstable();
  out.dedup();
  out
}

/// Inherent `*_from_float` entry points on a concrete `Uint` or `Int` type.
struct InherentOut<T, F> {
  checked: fn(F) -> Option<T>,
  saturating: fn(F) -> T,
  strict: fn(F) -> T,
  round: fn(F, RoundingMode) -> Result<T, FromFloatError>,
  exact: fn(F) -> Result<T, FromFloatError>,
}

/// Inherent `const fn *_from_f128` entry points on an inline `Uint` or `Int` type.
struct ConstF128Out<T> {
  checked: fn(aliases::f128) -> Option<T>,
  saturating: fn(aliases::f128) -> T,
  strict: fn(aliases::f128) -> T,
  round: fn(aliases::f128, RoundingMode) -> Result<T, FromFloatError>,
  exact: fn(aliases::f128) -> Result<T, FromFloatError>,
}

/// Checks inherent generic, `IntegerFloat`, `BinaryFloat::to_int_*`, and (for inline `f128`)
/// `const fn *_from_f128` against the big-integer oracle.
#[inline(never)]
fn check_out_of_float<T, F>(
  model: Model,
  seed: u64,
  inherent: InherentOut<T, F>,
  const_f128: Option<ConstF128Out<T>>,
) where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
  F: FloatBits,
{
  let patterns = float_samples_for_target(model, T::BITS, seed);
  let min = bigint::min(T::BITS, T::SIGNED);
  let max = bigint::max(T::BITS, T::SIGNED);
  for &bits in &patterns {
    let x = F::from_bits_u128(bits);
    let (_, neg) = model.decode(bits);
    for mode in MODES {
      let exp_round = oracle_round_out(model, bits, mode, T::BITS, T::SIGNED);
      let got_inh = (inherent.round)(x, mode).map(|v| to_big(&v));
      let got_tr = T::round_from_float(x, mode).map(|v| to_big(&v));
      assert_eq!(
        got_inh, exp_round,
        "inherent round_from_float {model:?} {bits:#x} {mode:?}"
      );
      assert_eq!(
        got_tr, exp_round,
        "trait round_from_float {model:?} {bits:#x} {mode:?}"
      );
    }
    let exp_exact = oracle_exact_out(model, bits, T::BITS, T::SIGNED);
    assert_eq!(
      (inherent.exact)(x).map(|v| to_big(&v)),
      exp_exact,
      "inherent exact_from_float {model:?} {bits:#x}"
    );
    assert_eq!(
      T::exact_from_float(x).map(|v| to_big(&v)),
      exp_exact,
      "trait exact_from_float {model:?} {bits:#x}"
    );

    let down = oracle_round_out(model, bits, RoundingMode::Down, T::BITS, T::SIGNED);
    let (exp_chk, exp_sat) = match down {
      Ok(v) => (Some(v.clone()), v),
      Err(FromFloatError::Nan) => (None, BigInt::ZERO),
      Err(_) => (None, if neg { min.clone() } else { max.clone() }),
    };
    assert_eq!(
      (inherent.checked)(x).map(|v| to_big(&v)),
      exp_chk,
      "inherent checked_from_float {model:?} {bits:#x}"
    );
    assert_eq!(
      T::checked_from_float(x).map(|v| to_big(&v)),
      exp_chk,
      "trait checked_from_float {model:?} {bits:#x}"
    );
    assert_eq!(
      BinaryFloat::to_int_checked::<T>(&x).map(|v| to_big(&v)),
      exp_chk,
      "to_int_checked {model:?} {bits:#x}"
    );
    assert_eq!(
      to_big(&(inherent.saturating)(x)),
      exp_sat,
      "inherent saturating_from_float {model:?} {bits:#x}"
    );
    assert_eq!(
      to_big(&T::saturating_from_float(x)),
      exp_sat,
      "trait saturating_from_float {model:?} {bits:#x}"
    );
    assert_eq!(
      to_big(&BinaryFloat::to_int_saturating::<T>(&x)),
      exp_sat,
      "to_int_saturating {model:?} {bits:#x}"
    );
    if let Some(ref exp_val) = exp_chk {
      assert_eq!(to_big(&(inherent.strict)(x)), *exp_val);
      assert_eq!(to_big(&T::strict_from_float(x)), *exp_val);
      assert_eq!(to_big(&BinaryFloat::to_int_strict::<T>(&x)), *exp_val);
    }

    if let Some(ref c) = const_f128 {
      let x128 = x.to_f128();
      for mode in MODES {
        let exp_round = oracle_round_out(model, bits, mode, T::BITS, T::SIGNED);
        assert_eq!(
          (c.round)(x128, mode).map(|v| to_big(&v)),
          exp_round,
          "const round_from_f128 {bits:#x} {mode:?}"
        );
      }
      assert_eq!(
        (c.exact)(x128).map(|v| to_big(&v)),
        exp_exact,
        "const exact_from_f128 {bits:#x}"
      );
      assert_eq!(
        (c.checked)(x128).map(|v| to_big(&v)),
        exp_chk,
        "const checked_from_f128 {bits:#x}"
      );
      assert_eq!(
        to_big(&(c.saturating)(x128)),
        exp_sat,
        "const saturating_from_f128 {bits:#x}"
      );
      if let Some(ref exp_val) = exp_chk {
        assert_eq!(to_big(&(c.strict)(x128)), *exp_val);
      }
    }
  }
}

macro_rules! inherent_out {
  ($t:ty, $f:ty) => {
    InherentOut::<$t, $f> {
      checked: <$t>::checked_from_float::<$f>,
      saturating: <$t>::saturating_from_float::<$f>,
      strict: <$t>::strict_from_float::<$f>,
      round: <$t>::round_from_float::<$f>,
      exact: <$t>::exact_from_float::<$f>,
    }
  };
}

macro_rules! const_f128_out {
  ($t:ty) => {
    ConstF128Out::<$t> {
      checked: <$t>::checked_from_f128,
      saturating: <$t>::saturating_from_f128,
      strict: <$t>::strict_from_f128,
      round: <$t>::round_from_f128,
      exact: <$t>::exact_from_f128,
    }
  };
}

macro_rules! check_out_seven_inline {
  ($t:ty, $seed:expr) => {{
    check_out_of_float::<$t, aliases::f16>(F16, $seed + 1, inherent_out!($t, aliases::f16), None);
    check_out_of_float::<$t, f8e4m3>(F8E4M3, $seed + 2, inherent_out!($t, f8e4m3), None);
    check_out_of_float::<$t, f6e2m3>(F6E2M3, $seed + 3, inherent_out!($t, f6e2m3), None);
    check_out_of_float::<$t, f32>(F32, $seed + 4, inherent_out!($t, f32), None);
    check_out_of_float::<$t, f64>(F64, $seed + 5, inherent_out!($t, f64), None);
    check_out_of_float::<$t, f80>(F80, $seed + 6, inherent_out!($t, f80), None);
    check_out_of_float::<$t, aliases::f128>(
      F128,
      $seed + 7,
      inherent_out!($t, aliases::f128),
      Some(const_f128_out!($t)),
    );
  }};
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! check_out_seven_heap {
  ($t:ty, $seed:expr) => {{
    check_out_of_float::<$t, aliases::f16>(F16, $seed + 1, inherent_out!($t, aliases::f16), None);
    check_out_of_float::<$t, f8e4m3>(F8E4M3, $seed + 2, inherent_out!($t, f8e4m3), None);
    check_out_of_float::<$t, f6e2m3>(F6E2M3, $seed + 3, inherent_out!($t, f6e2m3), None);
    check_out_of_float::<$t, f32>(F32, $seed + 4, inherent_out!($t, f32), None);
    check_out_of_float::<$t, f64>(F64, $seed + 5, inherent_out!($t, f64), None);
    check_out_of_float::<$t, f80>(F80, $seed + 6, inherent_out!($t, f80), None);
    check_out_of_float::<$t, aliases::f128>(
      F128,
      $seed + 7,
      inherent_out!($t, aliases::f128),
      None,
    );
  }};
}

#[test]
fn out_of_floats_small_types() {
  check_out_seven_inline!(u0, 0x6100);
  check_out_seven_inline!(Uint<U1>, 0x6110);
  check_out_seven_inline!(u7, 0x6120);
  check_out_seven_inline!(i7, 0x6130);
  check_out_seven_inline!(Uint<U8, [u64; 1]>, 0x6140);
  check_out_seven_inline!(Uint<U64, u64>, 0x6150);
  check_out_seven_inline!(Int<U64, [u8; 8]>, 0x6160);
}

#[test]
fn out_of_floats_wide_types() {
  check_out_seven_inline!(Uint<U100, [u32; 4]>, 0x6200);
  check_out_seven_inline!(Int<U128, i128>, 0x6210);
  check_out_seven_inline!(Uint<U128, [u16; 8]>, 0x6220);
  check_out_seven_inline!(Int<U129>, 0x6230);
  check_out_seven_inline!(Uint<U200, [u8; 25]>, 0x6240);
  check_out_seven_inline!(Int<U256, [u128; 2]>, 0x6250);
  check_out_seven_inline!(Uint<U1024>, 0x6260);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn out_of_floats_heap_types() {
  check_out_seven_heap!(Uint<U256, Box<[u64; 4]>>, 0x6270);
  check_out_seven_heap!(Int<U200, Rc<[u32; 7]>>, 0x6280);
}

/// Checks one literal table row of `round_from_float` (all 8 modes) and `exact_from_float`.
#[inline(never)]
fn check_table_row<T, F>(
  x: F,
  expected_modes: [Result<BigInt, FromFloatError>; 8],
  expected_exact: Result<BigInt, FromFloatError>,
  label: &str,
) where
  T: FixedInteger + IntegerFloat + BoundedCastFrom<u1024> + BoundedCastFrom<i1024>,
  for<'a> u1024: BoundedCastFrom<&'a T>,
  for<'a> i1024: BoundedCastFrom<&'a T>,
  F: FloatBits,
{
  for (mode, expected) in MODES.into_iter().zip(expected_modes.iter()) {
    assert_eq!(
      T::round_from_float(x, mode).map(|v| to_big(&v)),
      *expected,
      "{label} {mode:?}"
    );
  }
  assert_eq!(
    T::exact_from_float(x).map(|v| to_big(&v)),
    expected_exact,
    "{label} exact"
  );
  let exp_chk = expected_modes[1].clone().ok();
  assert_eq!(
    BinaryFloat::to_int_checked::<T>(&x).map(|v| to_big(&v)),
    exp_chk,
    "{label} to_int_checked"
  );
}

#[inline(never)]
fn check_f80_into_i65536() {
  let x = f80::from_bits(0xfffe_8000_0000_0000_0000);
  // -2^16383 in two's complement of 65536 bits: 16383 = 255 * 64 + 63.
  let mut limbs = [0u64; 1024];
  limbs[255] = 1u64 << 63;
  limbs[256..].fill(u64::MAX);
  let expected = Int::<U65536>::from_limbs(limbs);
  for mode in MODES {
    assert_eq!(Int::<U65536>::round_from_float(x, mode), Ok(expected));
  }
  assert_eq!(Int::<U65536>::exact_from_float(x), Ok(expected));
  assert_eq!(x.to_int_checked::<Int<U65536>>(), Some(expected));
  assert_eq!(x.to_int_saturating::<Int<U65536>>(), expected);
  assert_eq!(x.to_int_strict::<Int<U65536>>(), expected);
}

#[test]
fn out_of_floats_tables() {
  let ok = |n: i128| Ok(BigInt::from(n));
  let pos: Result<BigInt, FromFloatError> = Err(FromFloatError::PosOverflow);
  let neg: Result<BigInt, FromFloatError> = Err(FromFloatError::NegOverflow);
  let inx: Result<BigInt, FromFloatError> = Err(FromFloatError::Inexact);

  // Also exercise inherent `Float::to_int_*` directly on a `Float` value.
  let f16_5_5 = aliases::f16::from_bits(0x4580);
  assert_eq!(
    f16_5_5.to_int_checked::<Uint<U3>>(),
    Some(Uint::<U3>::new(5))
  );
  assert_eq!(f16_5_5.to_int_saturating::<Uint<U3>>(), Uint::<U3>::new(5));
  assert_eq!(f16_5_5.to_int_strict::<Uint<U3>>(), Uint::<U3>::new(5));

  // Narrow-format table rows across all eight rounding modes and `exact_from_float`.
  check_table_row::<Uint<U3>, _>(
    f16_5_5,
    [ok(6), ok(5), ok(6), ok(5), ok(6), ok(5), ok(6), ok(6)],
    inx.clone(),
    "f16 5.5 -> u3",
  );
  check_table_row::<Uint<U3>, _>(
    aliases::f16::from_bits(0x4680),
    [ok(7), ok(6), ok(7), ok(6), ok(7), ok(6), ok(6), ok(6)],
    inx.clone(),
    "f16 6.5 -> u3",
  );
  check_table_row::<Uint<U3>, _>(
    aliases::f16::from_bits(0x4780),
    [
      pos.clone(),
      ok(7),
      pos.clone(),
      ok(7),
      pos.clone(),
      ok(7),
      pos.clone(),
      ok(7),
    ],
    pos.clone(),
    "f16 7.5 -> u3",
  );
  check_table_row::<Uint<U4>, _>(
    aliases::f16::from_bits(0x4940),
    [
      ok(11),
      ok(10),
      ok(11),
      ok(10),
      ok(11),
      ok(10),
      ok(10),
      ok(11),
    ],
    inx.clone(),
    "f16 10.5 -> u4",
  );
  check_table_row::<Uint<U8>, _>(
    aliases::f16::from_bits(0xb800),
    [
      neg.clone(),
      ok(0),
      ok(0),
      neg.clone(),
      neg.clone(),
      ok(0),
      ok(0),
      neg.clone(),
    ],
    neg.clone(),
    "f16 -0.5 -> u8",
  );
  check_table_row::<Uint<U8>, _>(
    aliases::f16::from_bits(0xb400),
    [
      neg.clone(),
      ok(0),
      ok(0),
      neg.clone(),
      ok(0),
      ok(0),
      ok(0),
      neg.clone(),
    ],
    neg.clone(),
    "f16 -0.25 -> u8",
  );
  check_table_row::<Int<U1>, _>(
    aliases::f16::from_bits(0xb800),
    [ok(-1), ok(0), ok(0), ok(-1), ok(-1), ok(0), ok(0), ok(-1)],
    inx.clone(),
    "f16 -0.5 -> i1",
  );
  check_table_row::<Int<U1>, _>(
    aliases::f16::from_bits(0xbe00),
    [
      neg.clone(),
      ok(-1),
      ok(-1),
      neg.clone(),
      neg.clone(),
      ok(-1),
      neg.clone(),
      ok(-1),
    ],
    neg.clone(),
    "f16 -1.5 -> i1",
  );
  check_table_row::<Uint<U8>, _>(
    aliases::f16::from_bits(0x5bfc),
    [
      pos.clone(),
      ok(255),
      pos.clone(),
      ok(255),
      pos.clone(),
      ok(255),
      pos.clone(),
      pos.clone(),
    ],
    pos.clone(),
    "f16 255.5 -> u8",
  );
  check_table_row::<Int<U8>, _>(
    aliases::f16::from_bits(0xd804),
    [
      neg.clone(),
      ok(-128),
      ok(-128),
      neg.clone(),
      neg.clone(),
      ok(-128),
      ok(-128),
      ok(-128),
    ],
    neg.clone(),
    "f16 -128.5 -> i8",
  );
  check_table_row::<Uint<U8>, _>(
    f8e4m3::from_bits(0x7e),
    [
      pos.clone(),
      pos.clone(),
      pos.clone(),
      pos.clone(),
      pos.clone(),
      pos.clone(),
      pos.clone(),
      pos.clone(),
    ],
    pos.clone(),
    "f8e4m3 448 -> u8",
  );
  check_table_row::<Int<U4>, _>(
    f6e2m3::from_bits(0x3f),
    [
      ok(-8),
      ok(-7),
      ok(-7),
      ok(-8),
      ok(-8),
      ok(-7),
      ok(-8),
      ok(-7),
    ],
    inx.clone(),
    "f6e2m3 -7.5 -> i4",
  );
  check_table_row::<Uint<U0>, _>(
    aliases::f16::from_bits(0x3800),
    [
      pos.clone(),
      ok(0),
      pos.clone(),
      ok(0),
      pos.clone(),
      ok(0),
      ok(0),
      pos.clone(),
    ],
    pos.clone(),
    "f16 0.5 -> u0",
  );

  // Wide-format table rows.
  let pow2 = |k: u32| BigInt::from(1u8) << (k as usize);
  let all8 = |r: Result<BigInt, FromFloatError>| {
    [
      r.clone(),
      r.clone(),
      r.clone(),
      r.clone(),
      r.clone(),
      r.clone(),
      r.clone(),
      r,
    ]
  };

  let v_200_88 = pow2(200) + pow2(88);
  check_table_row::<Uint<U256>, _>(
    aliases::f128::from_bits(0x40c7_0000_0000_0000_0000_0000_0000_0001),
    all8(Ok(v_200_88.clone())),
    Ok(v_200_88),
    "f128 2^200+2^88 -> u256",
  );
  check_table_row::<Uint<U200>, _>(
    aliases::f128::from_bits(0x40c7_0000_0000_0000_0000_0000_0000_0001),
    all8(pos.clone()),
    pos.clone(),
    "f128 2^200+2^88 -> u200",
  );
  let v_neg_255 = -pow2(255);
  check_table_row::<Int<U256>, _>(
    aliases::f128::from_bits(0xc0fe_0000_0000_0000_0000_0000_0000_0000),
    all8(Ok(v_neg_255.clone())),
    Ok(v_neg_255),
    "f128 -2^255 -> i256",
  );
  check_table_row::<Int<U256>, _>(
    aliases::f128::from_bits(0xc0fe_0000_0000_0000_0000_0000_0000_0001),
    all8(neg.clone()),
    neg.clone(),
    "f128 -(2^255+ulp) -> i256",
  );
  let v_112_p1 = pow2(112) + 1u8;
  check_table_row::<Uint<U113>, _>(
    aliases::f128::from_bits(0x406f_0000_0000_0000_0000_0000_0000_0001),
    all8(Ok(v_112_p1.clone())),
    Ok(v_112_p1),
    "f128 2^112+1 -> u113",
  );
  let p111 = pow2(111);
  let p111_p1 = &p111 + 1u8;
  let p111_p2 = &p111 + 2u8;
  check_table_row::<Uint<U112>, _>(
    aliases::f128::from_bits(0x406e_0000_0000_0000_0000_0000_0000_0001),
    [
      Ok(p111_p1.clone()),
      Ok(p111.clone()),
      Ok(p111_p1.clone()),
      Ok(p111.clone()),
      Ok(p111_p1.clone()),
      Ok(p111.clone()),
      Ok(p111.clone()),
      Ok(p111.clone()),
    ],
    inx.clone(),
    "f128 2^111+0.5 -> u112",
  );
  check_table_row::<Uint<U112>, _>(
    aliases::f128::from_bits(0x406e_0000_0000_0000_0000_0000_0000_0003),
    [
      Ok(p111_p2.clone()),
      Ok(p111_p1.clone()),
      Ok(p111_p2.clone()),
      Ok(p111_p1.clone()),
      Ok(p111_p2.clone()),
      Ok(p111_p1.clone()),
      Ok(p111_p2),
      Ok(p111_p1.clone()),
    ],
    inx.clone(),
    "f128 2^111+1.5 -> u112",
  );
  let neg_p111 = -&p111;
  let neg_p111_p1 = -&p111_p1;
  check_table_row::<Int<U200>, _>(
    aliases::f128::from_bits(0xc06e_0000_0000_0000_0000_0000_0000_0001),
    [
      Ok(neg_p111_p1.clone()),
      Ok(neg_p111.clone()),
      Ok(neg_p111.clone()),
      Ok(neg_p111_p1.clone()),
      Ok(neg_p111_p1),
      Ok(neg_p111.clone()),
      Ok(neg_p111.clone()),
      Ok(neg_p111),
    ],
    inx.clone(),
    "f128 -(2^111+0.5) -> i200",
  );
  check_table_row::<Uint<U200>, _>(
    aliases::f128::from_bits(0x0000_0000_0000_0000_0000_0000_0000_0001),
    [ok(1), ok(0), ok(1), ok(0), ok(0), ok(0), ok(0), ok(1)],
    inx.clone(),
    "f128 min subnormal -> u200",
  );
  check_table_row::<Int<U200>, _>(
    aliases::f128::from_bits(0x8000_0000_0000_0000_0000_0000_0000_0001),
    [ok(-1), ok(0), ok(0), ok(-1), ok(0), ok(0), ok(0), ok(-1)],
    inx.clone(),
    "f128 -min subnormal -> i200",
  );
  let v_255_192 = pow2(255) + pow2(192);
  check_table_row::<Uint<U256>, _>(
    f80::from_bits(0x40fe_8000_0000_0000_0001),
    all8(Ok(v_255_192.clone())),
    Ok(v_255_192),
    "f80 2^255+2^192 -> u256",
  );
  check_table_row::<Uint<U256>, _>(
    f80::from_bits(0x40ff_8000_0000_0000_0000),
    all8(pos.clone()),
    pos,
    "f80 2^256 -> u256",
  );
  let p62 = pow2(62);
  let p62_p1 = &p62 + 1u8;
  check_table_row::<Int<U129>, _>(
    f80::from_bits(0x403d_8000_0000_0000_0001),
    [
      Ok(p62_p1.clone()),
      Ok(p62.clone()),
      Ok(p62_p1.clone()),
      Ok(p62.clone()),
      Ok(p62_p1),
      Ok(p62.clone()),
      Ok(p62.clone()),
      Ok(p62),
    ],
    inx,
    "f80 2^62+0.5 -> i129",
  );
  check_f80_into_i65536();
}

/// A panic: its message, and the file and line reported by `#[track_caller]`.
type Panic = (String, String, u32);

thread_local! {
  static CAPTURED: RefCell<Option<Option<Panic>>> = const { RefCell::new(None) };
}

pub(super) fn panic_of<T>(f: impl FnOnce() -> T) -> Option<Panic> {
  static HOOK: Once = Once::new();
  HOOK.call_once(|| {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
      let recorded = CAPTURED.with(|captured| match captured.borrow_mut().as_mut() {
        Some(slot) => {
          let message = String::from(info.payload_as_str().unwrap_or_default());
          let (file, line) = info.location().map_or((String::new(), 0), |at| {
            (String::from(at.file()), at.line())
          });
          *slot = Some((message, file, line));
          true
        }
        None => false,
      });
      if !recorded {
        previous(info);
      }
    }));
  });
  CAPTURED.with(|captured| *captured.borrow_mut() = Some(None));
  let result = panic::catch_unwind(AssertUnwindSafe(f));
  let recorded = CAPTURED
    .with(|captured| captured.borrow_mut().take())
    .flatten();
  assert_eq!(
    result.is_err(),
    recorded.is_some(),
    "a panic and its record"
  );
  recorded
}

macro_rules! panics_here {
  ($value:expr, $message:expr) => {{
    let expected = Some((
      std::string::String::from($message),
      std::string::String::from(file!()),
      line!(),
    ));
    assert_eq!(
      $crate::float::tests::bridge::panic_of(|| $value),
      expected,
      "{}",
      stringify!($value)
    );
  }};
}

pub(super) use panics_here;

#[test]
fn out_of_floats_strict_panics() {
  const MSG: &str = "the value cannot be represented in the target integer type";

  let f16_nan = aliases::f16::NAN;
  let f16_inf = aliases::f16::INFINITY;
  let f16_ninf = aliases::f16::NEG_INFINITY;
  let f16_128 = aliases::f16::from_f64(128.0);
  let f16_m1 = aliases::f16::NEG_ONE;

  // Inherent `strict_from_float` on an inline storage.
  panics_here!(u7::strict_from_float(f16_nan), MSG);
  panics_here!(u7::strict_from_float(f16_inf), MSG);
  panics_here!(u7::strict_from_float(f16_ninf), MSG);
  panics_here!(u7::strict_from_float(f16_128), MSG);
  panics_here!(u7::strict_from_float(f16_m1), MSG);

  // Trait `IntegerFloat::strict_from_float` on an inline storage.
  let ninf64 = f64::NEG_INFINITY;
  panics_here!(<i7 as IntegerFloat>::strict_from_float(f64::NAN), MSG);
  panics_here!(<i7 as IntegerFloat>::strict_from_float(f64::INFINITY), MSG);
  panics_here!(<i7 as IntegerFloat>::strict_from_float(ninf64), MSG);
  panics_here!(<i7 as IntegerFloat>::strict_from_float(64.0f64), MSG);
  panics_here!(<i7 as IntegerFloat>::strict_from_float(-65.0f64), MSG);

  // Inherent `const fn strict_from_f128` on an inline storage.
  let q_nan = aliases::f128::NAN;
  let q_inf = aliases::f128::INFINITY;
  let q_ninf = aliases::f128::NEG_INFINITY;
  let q_128 = aliases::f128::from_f64(128.0);
  let q_m1 = aliases::f128::NEG_ONE;
  panics_here!(u7::strict_from_f128(q_nan), MSG);
  panics_here!(u7::strict_from_f128(q_inf), MSG);
  panics_here!(u7::strict_from_f128(q_ninf), MSG);
  panics_here!(u7::strict_from_f128(q_128), MSG);
  panics_here!(u7::strict_from_f128(q_m1), MSG);

  // Inherent and trait `strict_from_float` on a heap storage.
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type Boxed = Uint<U256, Box<[u64; 4]>>;
    let over = aliases::f128::from_bits(0x40ff_0000_0000_0000_0000_0000_0000_0000);
    panics_here!(Boxed::strict_from_float(f16_nan), MSG);
    panics_here!(Boxed::strict_from_float(q_inf), MSG);
    panics_here!(Boxed::strict_from_float(q_ninf), MSG);
    panics_here!(Boxed::strict_from_float(over), MSG);
    panics_here!(Boxed::strict_from_float(-1.0f64), MSG);
    let inf32 = f32::INFINITY;
    panics_here!(<Boxed as IntegerFloat>::strict_from_float(f32::NAN), MSG);
    panics_here!(<Boxed as IntegerFloat>::strict_from_float(inf32), MSG);
    panics_here!(<Boxed as IntegerFloat>::strict_from_float(over), MSG);
    panics_here!(<Boxed as IntegerFloat>::strict_from_float(-1.0f32), MSG);
  }
}
