//! Tests for the bridge between [`Float`](crate::Float) and karat's arbitrary-width integers:
//! [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], native [`core::num::NonZero`], `From` into
//! exact formats, and `to_f128`.

use core::num::NonZero;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};
use std::{vec, vec::Vec};

use num_bigint::{BigInt, Sign};
use typenum::{
  U1, U2, U3, U4, U5, U7, U8, U9, U10, U11, U12, U15, U17, U64, U65, U100, U112, U113, U114, U128,
  U129, U130, U200, U256, U1024, U16384, U32768,
};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model, StoragePattern,
  exact::{self, Exact},
};
use crate::{
  BinaryFloat, BoundedCastFrom, FiniteOnly, FixedInteger, Float, FloatLayout, FloatSource, Ieee,
  Int, IntegerFloat, NanOnly, NonZeroInt, NonZeroUint, RoundingMode, Uint, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80, i7, i1024, u0, u7, u1024},
  bigint::{self, MODES, Tier, floats::Words, tier},
};

/// Test-local adapter extracting the raw encoding bits of any binary float as a `u128`.
trait FloatBits: BinaryFloat {
  fn bits_u128(self) -> u128;
}

impl<E, M, C, R> FloatBits for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn bits_u128(self) -> u128 {
    self.to_bits().to_u128()
  }
}

impl FloatBits for f32 {
  fn bits_u128(self) -> u128 {
    u128::from(self.to_bits())
  }
}

impl FloatBits for f64 {
  fn bits_u128(self) -> u128 {
    u128::from(self.to_bits())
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

/// Boundary, tie and random integers of `bits` bits (signed if `signed`) for a target precision `p`.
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
  // Karat non-zero integers: NonZeroUint<U200>, NonZeroInt<U7, NonZero<i8>>, NonZeroInt<U256, [u64; 4]>.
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
fn const_to_f128() {
  const MAX_F128: aliases::f128 = Uint::<U200>::MAX.to_f128();
  const ONE_F128: aliases::f128 = u7::ONE.to_f128();
  // 2^200 - 1 rounds HalfEven to 2^200 (biased exponent 16383 + 200 = 16583 = 0x40c7).
  assert_eq!(
    MAX_F128.to_bits(),
    0x40c7_0000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(ONE_F128.to_bits(), aliases::f128::ONE.to_bits());
}
