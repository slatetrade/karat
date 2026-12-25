//! Tests for the bridge between [`Decimal`], [`Scaled`] and [`Float`](crate::Float) in every
//! format and storage: conversions from decimals into any float (`FloatSource`, `to_f128`), from
//! any float's exact binary value (`round_from_float`, `round_from_f128`), and from any float's
//! shortest text (`from_float_shortest`), including `Scaled`, constants, heap storages and generic
//! code.

use core::any::type_name;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};
use std::{format, string::String, vec::Vec};

use num_bigint::{BigInt, Sign};
use rustc_apfloat::{Float as _, Round, ieee};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{
  U0, U1, U2, U4, U5, U8, U9, U10, U18, U19, U38, U39, U58, U77, U78, U96, U97, U116, U135, U154,
  U155, U173, U174, U192, U193, U211, U212, U231, U232, U250, U251, U269, U270, U288, U289, U307,
  U308,
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use typenum::{U56, U256};

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::Int;
use crate::{
  BinaryFloat, Decimal, DecimalFloat, FixedDecimal, Float, FloatLayout, RoundingMode, Scaled,
  aliases::{self, bf16, f4e2m1, f6e2m3, f8e4m3, f8e5m2, f80},
  bigint::{self, MODES, Tier, floats::Words, tier},
  float::tests::{
    BF16, F8E4M3, F8E5M2, F16, F64, F80, F128, Model, StoragePattern,
    exact::{self, Exact},
  },
  i192, i256, i320, i384, i448, i512, i576, i640, i704, i768, i832, i896, i960, i1024, u192, u256,
  u320, u384, u448, u512, u576, u640, u704, u768, u832, u896, u960, u1024,
};

type Di8 = Decimal<U1, U1, i8>;
type Di16 = Decimal<U0, U4, i16>;
type Di32 = Decimal<U5, U4, i32>;
type Di64 = Decimal<U10, U8, i64>;
type Di128 = Decimal<U19, U19, i128>;
type Di192 = Decimal<U39, U18, i192>;
type Di256 = Decimal<U58, U18, i256>;
type Di320 = Decimal<U96, U0, i320>;
type Di384 = Decimal<U97, U18, i384>;
type Di448 = Decimal<U116, U18, i448>;
type Di512 = Decimal<U135, U18, i512>;
type Di576 = Decimal<U155, U18, i576>;
type Di640 = Decimal<U174, U18, i640>;
type Di704 = Decimal<U193, U18, i704>;
type Di768 = Decimal<U212, U18, i768>;
type Di832 = Decimal<U232, U18, i832>;
type Di896 = Decimal<U251, U18, i896>;
type Di960 = Decimal<U270, U18, i960>;
type Di1024 = Decimal<U289, U18, i1024>;
type D0x307 = Decimal<U0, U307, i1024>;
type Du8 = Decimal<U1, U1, u8>;
type Du16 = Decimal<U2, U2, u16>;
type Du32 = Decimal<U0, U9, u32>;
type Du64 = Decimal<U10, U9, u64>;
type Du128 = Decimal<U19, U19, u128>;
type Du192 = Decimal<U39, U18, u192>;
type Du256 = Decimal<U77, U0, u256>;
type Du320 = Decimal<U78, U18, u320>;
type Du384 = Decimal<U97, U18, u384>;
type Du448 = Decimal<U116, U18, u448>;
type Du512 = Decimal<U154, U0, u512>;
type D0x154 = Decimal<U0, U154, u512>;
type Du576 = Decimal<U173, U0, u576>;
type Du640 = Decimal<U192, U0, u640>;
type Du704 = Decimal<U211, U0, u704>;
type Du768 = Decimal<U231, U0, u768>;
type Du832 = Decimal<U250, U0, u832>;
type Du896 = Decimal<U269, U0, u896>;
type Du960 = Decimal<U288, U0, u960>;
type Du1024 = Decimal<U308, U0, u1024>;
type D0x308 = Decimal<U0, U308, u1024>;
type D0x38 = Decimal<U0, U38, i128>;
type D0x38u128 = Decimal<U0, U38, u128>;

/// Adapter extracting and constructing the raw encoding bits of any binary float.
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

/// The five rounding modes that `rustc_apfloat` provides.
const APFLOAT_MODES: [(RoundingMode, Round); 5] = [
  (RoundingMode::HalfEven, Round::NearestTiesToEven),
  (RoundingMode::HalfUp, Round::NearestTiesToAway),
  (RoundingMode::Ceiling, Round::TowardPositive),
  (RoundingMode::Floor, Round::TowardNegative),
  (RoundingMode::Down, Round::TowardZero),
];

fn value<T: FixedDecimal>(text: &str) -> T {
  text.parse().unwrap_or_else(|err| panic!("{text:?}: {err}"))
}

fn of_coefficient<T: FixedDecimal>(coefficient: &BigInt) -> T {
  value(&format!("{coefficient}e-{}", T::FRACTION))
}

fn random_magnitude(words: &mut Words, digits: u32) -> BigInt {
  let mut text = String::from(char::from(b'1' + (words.next() % 9) as u8));
  for _ in 1..digits {
    text.push(char::from(b'0' + (words.next() % 10) as u8));
  }
  text.parse().expect("digits")
}

fn seed<T: FixedDecimal>(base: u64) -> u64 {
  base ^ (u64::from(T::DIGITS) << 32 | u64::from(T::FRACTION) << 8 | u64::from(T::SIGNED))
}

/// Represents `coeff / 10^fraction` as an [`Exact`] dyadic number rounded to odd in at least 201
/// bits, which decides every rounding into a format of precision at most 113.
fn exact_of_decimal(coeff: &BigInt, fraction: u32) -> Exact {
  if coeff.sign() == Sign::NoSign {
    return Exact {
      negative: false,
      significand: BigInt::ZERO,
      exponent: 0,
    };
  }
  let negative = coeff.sign() == Sign::Minus;
  let mag = BigInt::from(coeff.magnitude().clone());
  let five = BigInt::from(5u8).pow(fraction);
  let shift = (five.bits() + 201).saturating_sub(mag.bits()) as u32;
  let scaled = mag << (shift as usize);
  let (q, r) = num_integer::Integer::div_rem(&scaled, &five);
  let k = shift as i32 + fraction as i32;
  if r.sign() == Sign::NoSign {
    Exact {
      negative,
      significand: q,
      exponent: -k,
    }
  } else {
    Exact {
      negative,
      significand: (q << 1usize) | BigInt::from(1u8),
      exponent: -(k + 1),
    }
  }
}

/// Floor of `m * 10^fraction`, where `m = (2 * sig + 1) * 2^(exp - 1)` is the midpoint above a
/// finite float `sig * 2^exp`, if it fits within `max_coeff`.
fn midpoint_floor(sig: u128, exp: i32, fraction: u32, max_coeff: &BigInt) -> Option<BigInt> {
  // Value is `m = (2 * sig + 1) * 2^(exp - 1)`.
  let mid_exp = exp - 1;
  // Rough magnitude check before shifting.
  let approx_top = mid_exp + (u128::BITS - (2 * sig + 1).leading_zeros()) as i32;
  if approx_top > 1100 || approx_top < -1200 {
    return None;
  }
  let num = BigInt::from(2 * sig + 1) * bigint::pow10(fraction);
  let floor = if mid_exp >= 0 {
    num << (mid_exp as usize)
  } else {
    num >> ((-mid_exp) as usize)
  };
  if floor <= *max_coeff {
    Some(floor)
  } else {
    None
  }
}

/// Coefficients for testing conversions of `T` into the float `model`: zero, ±1 unit, ±1, `MAX`,
/// `MIN`, powers `10^k` and `5 * 10^k`, the two coefficients straddling midpoints of `model`
/// (including above `model::MAX`), and random coefficients.
fn decimal_samples<T: FixedDecimal>(model: Model, words: &mut Words) -> Vec<BigInt> {
  let max_coeff = bigint::pow10(T::DIGITS) - 1u8;
  let mut coeffs = Vec::from([BigInt::ZERO, BigInt::from(1u8), max_coeff.clone()]);
  if T::SIGNED {
    coeffs.push(BigInt::from(-1i8));
    coeffs.push(-&max_coeff);
  }
  if T::INTEGRAL > 0 {
    let one = bigint::pow10(T::FRACTION);
    coeffs.push(one.clone());
    if T::SIGNED {
      coeffs.push(-one);
    }
  }
  for k in [0u32, 1, 2, T::FRACTION, T::DIGITS.saturating_sub(1)] {
    if k < T::DIGITS {
      let p = bigint::pow10(k);
      coeffs.push(p.clone());
      if T::SIGNED {
        coeffs.push(-&p);
      }
      let five_p = &p * 5u8;
      if five_p <= max_coeff {
        coeffs.push(five_p.clone());
        if T::SIGNED {
          coeffs.push(-five_p);
        }
      }
    }
  }

  // Midpoint above `model::MAX`.
  let (max_sig, max_exp) = model.finite(model.max_bits());
  if let Some(floor) = midpoint_floor(max_sig, max_exp, T::FRACTION, &max_coeff) {
    for c in [floor.clone(), &floor + 1u8] {
      if c <= max_coeff {
        coeffs.push(c.clone());
        if T::SIGNED {
          coeffs.push(-c);
        }
      }
    }
  }

  // Midpoints above a few random finite floats of `model` in the range of `T`.
  let mid_count = match tier() {
    Tier::Full => 32,
    Tier::Debug => 4,
    Tier::Miri => 1,
  };
  let low_exp = (-(T::FRACTION as i32) * 4).max(model.emin());
  let high_exp = ((T::INTEGRAL as i32) * 4).min(model.emax());
  if low_exp <= high_exp {
    let span = (high_exp - low_exp + 1) as u64;
    let p = model.precision();
    let frac_mask = (1u128 << (p - 1)) - 1;
    for _ in 0..mid_count {
      let e = low_exp + (words.next() % span) as i32;
      let rand128 = (u128::from(words.next()) << 64) | u128::from(words.next());
      let sig = (1u128 << (p - 1)) | (rand128 & frac_mask);
      let exp = e - (p as i32 - 1);
      if let Some(floor) = midpoint_floor(sig, exp, T::FRACTION, &max_coeff) {
        for c in [floor.clone(), &floor + 1u8] {
          if c <= max_coeff {
            coeffs.push(c.clone());
            if T::SIGNED && (words.next() & 1 == 1) {
              coeffs.push(-c);
            }
          }
        }
      }
    }
  }

  let random_count = match tier() {
    Tier::Full => 256,
    Tier::Debug => 12,
    Tier::Miri => 2,
  };
  for _ in 0..random_count {
    let digits = 1 + (words.next() % u64::from(T::DIGITS)) as u32;
    let mag = random_magnitude(words, digits);
    let neg = T::SIGNED && (words.next() & 1 == 1);
    coeffs.push(if neg { -mag } else { mag });
  }
  coeffs
}

/// Checks converting `T` into `F` (`round_from` in all 8 modes, and `exact_from`, `checked_from`,
/// `saturating_from` under `HalfEven`) against the exact 200-bit oracle.
#[inline(never)]
fn check_decimal_into_float<T: DecimalFloat, F: FloatBits>(
  model: Model,
  base_seed: u64,
  check_to_f128: bool,
  check_to_f64: bool,
) {
  let mut words = Words::new(seed::<T>(base_seed));
  for coeff in decimal_samples::<T>(model, &mut words) {
    let dec: T = of_coefficient(&coeff);
    let exact = exact_of_decimal(&coeff, T::FRACTION);
    for mode in MODES {
      let expected = exact::convert_number(model, &exact, mode);
      assert_eq!(
        F::round_from(&dec, mode).bits_u128(),
        expected.round_bits,
        "round_from {coeff}e-{} ({}) into {} ({mode})",
        T::FRACTION,
        type_name::<T>(),
        type_name::<F>()
      );
      if matches!(mode, RoundingMode::HalfEven) {
        assert_eq!(
          F::saturating_from(&dec, mode).bits_u128(),
          expected.saturating_bits,
          "saturating_from {coeff}e-{} into {}",
          T::FRACTION,
          type_name::<F>()
        );
        assert_eq!(
          F::checked_from(&dec, mode).map(FloatBits::bits_u128),
          expected.checked_bits,
          "checked_from {coeff}e-{} into {}",
          T::FRACTION,
          type_name::<F>()
        );
        assert_eq!(
          F::exact_from(&dec).map(FloatBits::bits_u128),
          expected.exact_bits,
          "exact_from {coeff}e-{} into {}",
          T::FRACTION,
          type_name::<F>()
        );
        if check_to_f128 {
          assert_eq!(
            dec.to_f128().to_bits(),
            expected.round_bits,
            "to_f128 {coeff}e-{} ({})",
            T::FRACTION,
            type_name::<T>()
          );
        }
        if check_to_f64 {
          assert_eq!(
            u128::from(dec.to_f64().to_bits()),
            expected.round_bits,
            "to_f64 parity {coeff}e-{} ({})",
            T::FRACTION,
            type_name::<T>()
          );
          assert_eq!(
            f32::round_from(&dec, mode).to_bits(),
            dec.to_f32().to_bits(),
            "to_f32 parity {coeff}e-{} ({})",
            T::FRACTION,
            type_name::<T>()
          );
        }
      }
    }
  }
}

#[inline(never)]
fn check_type_into_all_floats<T: DecimalFloat>() {
  check_decimal_into_float::<T, aliases::f16>(F16, 0x1601, false, false);
  check_decimal_into_float::<T, bf16>(BF16, 0xbf01, false, false);
  check_decimal_into_float::<T, f8e4m3>(F8E4M3, 0x8401, false, false);
  check_decimal_into_float::<T, f64>(F64, 0x6401, false, true);
  check_decimal_into_float::<T, f80>(F80, 0x8001, false, false);
  check_decimal_into_float::<T, aliases::f128>(F128, 0x1281, true, false);
}

macro_rules! for_each_bridge_type {
  ($check:ident) => {
    $check::<Di8>();
    $check::<Du64>();
    $check::<Di256>();
    if tier().is_miri() {
      return;
    }
    $check::<Di16>();
    $check::<Di32>();
    $check::<Di64>();
    $check::<Di128>();
    $check::<Di192>();
    $check::<Di320>();
    $check::<Di384>();
    $check::<Di448>();
    $check::<Di512>();
    $check::<Di576>();
    $check::<Di640>();
    $check::<Di704>();
    $check::<Di768>();
    $check::<Di832>();
    $check::<Di896>();
    $check::<Di960>();
    $check::<Di1024>();
    $check::<D0x307>();
    $check::<D0x38>();
    $check::<Du8>();
    $check::<Du16>();
    $check::<Du32>();
    $check::<Du128>();
    $check::<Du192>();
    $check::<Du256>();
    $check::<Du320>();
    $check::<Du384>();
    $check::<Du448>();
    $check::<Du512>();
    $check::<D0x154>();
    $check::<Du576>();
    $check::<Du640>();
    $check::<Du704>();
    $check::<Du768>();
    $check::<Du832>();
    $check::<Du896>();
    $check::<Du960>();
    $check::<Du1024>();
    $check::<D0x308>();
    $check::<D0x38u128>();
  };
}

/// Every storage converts into `f16`, `bf16`, `f8e4m3`, `f64`, `f80` and `f128` in all eight
/// rounding modes and in `exact_from`, `checked_from` and `saturating_from` matching the exact
/// 200-bit oracle, and `to_f128`, `to_f64` and `to_f32` agree with `round_from` under `HalfEven`.
#[test]
fn decimals_of_every_storage_convert_into_any_float() {
  for_each_bridge_type!(check_type_into_all_floats);
}

/// Cross-checks random decimals of 18, 38 and 76 digits against `rustc_apfloat::Float::from_str_r`
/// in its five modes across `Half`, `BFloat`, `X87DoubleExtended`, `Quad`, `Float8E5M2` and
/// `Float8E4M3FN`.
#[inline(never)]
fn check_apfloat_into<T: DecimalFloat, F: FloatBits, A: rustc_apfloat::Float>(
  model: Model,
  skip_overflow: bool,
  base_seed: u64,
) {
  let count = match tier() {
    Tier::Full => 1 << 12,
    Tier::Debug => 256,
    Tier::Miri => 4,
  };
  let mut words = Words::new(seed::<T>(base_seed));
  for _ in 0..count {
    let digits = 1 + (words.next() % u64::from(T::DIGITS)) as u32;
    let mag = random_magnitude(&mut words, digits);
    let coeff = if T::SIGNED && (words.next() & 1 == 1) {
      -mag
    } else {
      mag
    };
    let dec: T = of_coefficient(&coeff);
    let text = format!("{coeff}e-{}", T::FRACTION);
    let exact = if skip_overflow {
      Some(exact_of_decimal(&coeff, T::FRACTION))
    } else {
      None
    };
    for (mode, ap_round) in APFLOAT_MODES {
      if let Some(ref ex) = exact
        && exact::convert_number(model, ex, mode)
          .checked_bits
          .is_none()
      {
        continue;
      }
      let expected = A::from_str_r(&text, ap_round)
        .expect("apfloat parses decimal")
        .value
        .to_bits();
      assert_eq!(
        F::round_from(&dec, mode).bits_u128(),
        expected,
        "apfloat {text} into {} ({mode})",
        type_name::<F>()
      );
    }
  }
}

#[test]
fn decimals_into_floats_match_rustc_apfloat() {
  macro_rules! sweep {
    ($($ty:ty),+) => {$(
      check_apfloat_into::<$ty, aliases::f16, ieee::Half>(F16, false, 0xa916);
      check_apfloat_into::<$ty, bf16, ieee::BFloat>(BF16, false, 0xa9bf);
      check_apfloat_into::<$ty, f80, ieee::X87DoubleExtended>(F80, false, 0xa980);
      check_apfloat_into::<$ty, aliases::f128, ieee::Quad>(F128, false, 0xa9128);
      check_apfloat_into::<$ty, f8e5m2, ieee::Float8E5M2>(F8E5M2, false, 0xa952);
      check_apfloat_into::<$ty, f8e4m3, ieee::Float8E4M3FN>(F8E4M3, true, 0xa943);
    )+};
  }
  sweep!(Di64, Di128, Di256);
}

/// Golden bit patterns for decimals converted into every float format in all eight modes.
#[test]
fn golden_decimals_into_floats() {
  fn assert_modes<T: DecimalFloat, F: FloatBits>(dec: &T, expected: [u128; 8], label: &str) {
    for (mode, bits) in MODES.into_iter().zip(expected) {
      assert_eq!(
        F::round_from(dec, mode).bits_u128(),
        bits,
        "{label} ({mode})"
      );
    }
  }

  let tenth: Di64 = value("0.1");
  assert_modes::<_, aliases::f16>(
    &tenth,
    [
      0x2e67, 0x2e66, 0x2e67, 0x2e66, 0x2e66, 0x2e66, 0x2e66, 0x2e67,
    ],
    "0.1 -> f16",
  );
  assert_modes::<_, bf16>(
    &tenth,
    [
      0x3dcd, 0x3dcc, 0x3dcd, 0x3dcc, 0x3dcd, 0x3dcd, 0x3dcd, 0x3dcd,
    ],
    "0.1 -> bf16",
  );
  assert_modes::<_, f8e4m3>(
    &tenth,
    [0x1d, 0x1c, 0x1d, 0x1c, 0x1d, 0x1d, 0x1d, 0x1d],
    "0.1 -> f8e4m3",
  );
  let neg_2675: Di64 = value("-2.675");
  assert_modes::<_, f64>(
    &neg_2675,
    [
      0xc005_6666_6666_6667,
      0xc005_6666_6666_6666,
      0xc005_6666_6666_6666,
      0xc005_6666_6666_6667,
      0xc005_6666_6666_6666,
      0xc005_6666_6666_6666,
      0xc005_6666_6666_6666,
      0xc005_6666_6666_6667,
    ],
    "-2.675 -> f64",
  );
  assert_modes::<_, aliases::f16>(
    &value::<Di64>("65519.99999999"),
    [
      0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
    ],
    "65519.99999999 -> f16",
  );
  assert_modes::<_, aliases::f16>(
    &value::<Di64>("65520"),
    [
      0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff,
    ],
    "65520 -> f16",
  );
  assert_modes::<_, bf16>(
    &value::<Di64>("1.00390624"),
    [
      0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f80, 0x3f80, 0x3f81,
    ],
    "1.00390624 -> bf16",
  );
  assert_modes::<_, bf16>(
    &value::<Di64>("1.00390625"),
    [
      0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f81,
    ],
    "1.00390625 -> bf16",
  );
  assert_modes::<_, bf16>(
    &value::<Di64>("1.00390626"),
    [
      0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f81, 0x3f81, 0x3f81, 0x3f81,
    ],
    "1.00390626 -> bf16",
  );
  assert_modes::<_, f8e4m3>(
    &value::<Di64>("0.00000001"),
    [0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x01],
    "1e-8 -> f8e4m3",
  );
  assert_modes::<_, f6e2m3>(&value::<Di64>("-7.75"), [0x3f; 8], "-7.75 -> f6e2m3");
  assert_modes::<_, f4e2m1>(
    &value::<Di64>("0.3"),
    [0x1, 0x0, 0x1, 0x0, 0x1, 0x1, 0x1, 0x1],
    "0.3 -> f4e2m1",
  );

  // Wide formats (`f80` and `f128`).
  assert_modes::<_, f80>(
    &tenth,
    [
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3ffb_cccc_cccc_cccc_cccc,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3ffb_cccc_cccc_cccc_cccc,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3ffb_cccc_cccc_cccc_cccd,
    ],
    "0.1 -> f80",
  );
  assert_modes::<_, aliases::f128>(
    &tenth,
    [
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3ffb_9999_9999_9999_9999_9999_9999_9999,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3ffb_9999_9999_9999_9999_9999_9999_9999,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3ffb_9999_9999_9999_9999_9999_9999_9999,
    ],
    "0.1 -> f128",
  );
  assert_modes::<_, aliases::f128>(
    &neg_2675,
    [
      0xc000_5666_6666_6666_6666_6666_6666_6667,
      0xc000_5666_6666_6666_6666_6666_6666_6666,
      0xc000_5666_6666_6666_6666_6666_6666_6666,
      0xc000_5666_6666_6666_6666_6666_6666_6667,
      0xc000_5666_6666_6666_6666_6666_6666_6666,
      0xc000_5666_6666_6666_6666_6666_6666_6666,
      0xc000_5666_6666_6666_6666_6666_6666_6666,
      0xc000_5666_6666_6666_6666_6666_6666_6667,
    ],
    "-2.675 -> f128",
  );
  assert_modes::<_, f80>(
    &value::<Di64>("64250.50000001"),
    [
      0x400e_fafa_8000_002a_f31e,
      0x400e_fafa_8000_002a_f31d,
      0x400e_fafa_8000_002a_f31e,
      0x400e_fafa_8000_002a_f31d,
      0x400e_fafa_8000_002a_f31e,
      0x400e_fafa_8000_002a_f31e,
      0x400e_fafa_8000_002a_f31e,
      0x400e_fafa_8000_002a_f31d,
    ],
    "64250.50000001 -> f80",
  );
  assert_modes::<_, aliases::f128>(
    &value::<Di64>("-0.00000001"),
    [
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d74,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d74,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
      0xbfe4_5798_ee23_08c3_9df9_fb84_1a56_6d75,
    ],
    "-1e-8 -> f128",
  );
  let tiny_308: D0x308 = value("1e-308");
  assert_modes::<_, f80>(
    &tiny_308,
    [
      0x3bff_e61a_cf03_3d1a_45e0,
      0x3bff_e61a_cf03_3d1a_45df,
      0x3bff_e61a_cf03_3d1a_45e0,
      0x3bff_e61a_cf03_3d1a_45df,
      0x3bff_e61a_cf03_3d1a_45df,
      0x3bff_e61a_cf03_3d1a_45df,
      0x3bff_e61a_cf03_3d1a_45df,
      0x3bff_e61a_cf03_3d1a_45df,
    ],
    "1e-308 -> f80",
  );
  assert_modes::<_, aliases::f128>(
    &tiny_308,
    [
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531d,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531c,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531d,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531c,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531c,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531c,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531c,
      0x3bff_cc35_9e06_7a34_8bbe_df72_490e_531d,
    ],
    "1e-308 -> f128",
  );
  assert_modes::<_, f80>(
    &Du1024::MAX,
    [
      0x43fe_8e67_9c2f_5e44_ff90,
      0x43fe_8e67_9c2f_5e44_ff8f,
      0x43fe_8e67_9c2f_5e44_ff90,
      0x43fe_8e67_9c2f_5e44_ff8f,
      0x43fe_8e67_9c2f_5e44_ff8f,
      0x43fe_8e67_9c2f_5e44_ff8f,
      0x43fe_8e67_9c2f_5e44_ff8f,
      0x43fe_8e67_9c2f_5e44_ff8f,
    ],
    "10^308 - 1 -> f80",
  );
  assert_modes::<_, aliases::f128>(
    &Du1024::MAX,
    [
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd4,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd4,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
      0x43fe_1ccf_385e_bc89_ff1e_ae1e_13d5_4fd5,
    ],
    "10^308 - 1 -> f128",
  );
  let max38: Decimal<U38, U0, i128> = Decimal::MAX;
  assert_modes::<_, aliases::f128>(
    &max38,
    [
      0x407d_2ced_32a1_6a1b_11e8_2628_8900_0000,
      0x407d_2ced_32a1_6a1b_11e8_2628_88ff_ffff,
      0x407d_2ced_32a1_6a1b_11e8_2628_8900_0000,
      0x407d_2ced_32a1_6a1b_11e8_2628_88ff_ffff,
      0x407d_2ced_32a1_6a1b_11e8_2628_8900_0000,
      0x407d_2ced_32a1_6a1b_11e8_2628_8900_0000,
      0x407d_2ced_32a1_6a1b_11e8_2628_8900_0000,
      0x407d_2ced_32a1_6a1b_11e8_2628_88ff_ffff,
    ],
    "10^38 - 1 -> f128",
  );
  let neg_34: Decimal<U38, U0, i128> = of_coefficient(&-(bigint::pow10(34) + 1u8));
  assert_modes::<_, aliases::f128>(
    &neg_34,
    [0xc06f_ed09_bead_87c0_378d_8e64_0000_0001; 8],
    "-(10^34 + 1) -> f128",
  );
}

/// `Scaled` converts into any float by its value, whatever its scale.
#[test]
fn scaled_converts_into_any_float_ignoring_scale() {
  let a: Scaled<Di64> = value("0.1");
  let b: Scaled<Di64> = value("0.10000000");
  assert_eq!((a.scale(), b.scale()), (1, 8));
  for mode in MODES {
    assert_eq!(
      aliases::f16::round_from(&a, mode).to_bits(),
      aliases::f16::round_from(&b, mode).to_bits()
    );
    assert_eq!(
      aliases::f16::round_from(&a, mode).to_bits(),
      aliases::f16::round_from(a.value(), mode).to_bits()
    );
    assert_eq!(
      aliases::f128::round_from(&a, mode).to_bits(),
      aliases::f128::round_from(&b, mode).to_bits()
    );
  }
  assert_eq!(a.to_f128().to_bits(), b.to_f128().to_bits());
  assert_eq!(a.to_f128().to_bits(), a.value().to_f128().to_bits());
}

/// `to_f128` evaluates in `const` items.
#[test]
fn to_f128_in_constants() {
  const TENTH: Di64 = match Di64::parse("0.1") {
    Ok(v) => v,
    Err(_) => panic!("valid decimal"),
  };
  const QUAD: aliases::f128 = TENTH.to_f128();
  assert_eq!(QUAD.to_bits(), 0x3ffb_9999_9999_9999_9999_9999_9999_999a);
}

/// Heap storages convert into any float identically to their inline twin.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_storages_convert_into_any_float() {
  fn check<T: DecimalFloat>()
  where
    T::Inline: DecimalFloat,
  {
    for text in ["0", "0.1", "-2.675", "64250.5"] {
      let heap: T = value(text);
      let inline = heap.to_inline();
      assert_eq!(heap.to_f128().to_bits(), inline.to_f128().to_bits());
      for mode in MODES {
        assert_eq!(
          aliases::f16::round_from(&heap, mode).to_bits(),
          aliases::f16::round_from(&inline, mode).to_bits()
        );
        assert_eq!(
          aliases::f128::round_from(&heap, mode).to_bits(),
          aliases::f128::round_from(&inline, mode).to_bits()
        );
      }
    }
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check::<Decimal<U19, U56, Int<U256, Box<[u64; 4]>>>>();
    check::<Decimal<U19, U56, Int<U256, Rc<[u64; 4]>>>>();
  }
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  check::<Decimal<U19, U56, Int<U256, Arc<[u64; 4]>>>>();
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check::<Decimal<U19, U56, Int<U256, TriompheArc<[u64; 4]>>>>();
}
