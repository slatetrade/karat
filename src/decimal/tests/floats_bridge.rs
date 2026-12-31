//! Tests for the bridge between [`Decimal`], [`Scaled`] and [`Float`](crate::Float) in every
//! format and storage: conversions from decimals into any float (`FloatSource`, `to_f128`), from
//! any float's exact binary value (`round_from_float`, `round_from_f128`), and from any float's
//! shortest text (`shortest_from_float`), including `Scaled`, constants, heap storages and generic
//! code.

use core::any::type_name;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};
use std::{
  format,
  string::{String, ToString},
  vec::Vec,
};

use num_bigint::{BigInt, Sign};
use rustc_apfloat::{Round, ieee};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{
  U0, U1, U2, U3, U4, U5, U8, U9, U10, U18, U19, U34, U35, U38, U39, U58, U77, U78, U96, U97, U116,
  U135, U154, U155, U173, U174, U192, U193, U211, U212, U231, U232, U250, U251, U269, U270, U288,
  U289, U307, U308,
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
  BinaryFloat, Decimal, DecimalFloat, FixedDecimal, Float, FloatLayout, FromFloatError,
  RoundingMode, Scaled,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{self, MODES, Tier, floats::Words, tier},
  float::tests::{
    BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    StoragePattern,
    exact::{self, Exact},
    exceptions::letters,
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
  if !(-1200..=1100).contains(&approx_top) {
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
  let max38 = Decimal::<U38, U0, i128>::MAX;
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
#[expect(
  clippy::needless_borrows_for_generic_args,
  reason = "compare borrowed Scaled values with the decimal reference from value()"
)]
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
  #[expect(
    clippy::needless_borrows_for_generic_args,
    reason = "compare both storages through borrowed sources"
  )]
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

/// Checks whether `coefficient` fits in `T`, returning `Ok` or the overflow of its sign.
fn in_type<T: FixedDecimal>(coefficient: &BigInt) -> Result<T, FromFloatError> {
  let negative = coefficient.sign() == Sign::Minus;
  let beyond = coefficient.magnitude() >= bigint::pow10(T::DIGITS).magnitude();
  match (beyond || (negative && !T::SIGNED), negative) {
    (false, _) => Ok(of_coefficient(coefficient)),
    (true, true) => Err(FromFloatError::NegOverflow),
    (true, false) => Err(FromFloatError::PosOverflow),
  }
}

/// Oracle for `T::round_from_float(bits, mode)` on any float described by `model`.
fn expected_exact_from_float<T: FixedDecimal>(
  model: Model,
  bits: u128,
  mode: RoundingMode,
) -> Result<T, FromFloatError> {
  let (class, negative) = model.decode(bits);
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => return Err(FromFloatError::Nan),
    Class::Infinity => return Err(FromFloatError::Infinite),
    Class::Zero => return Ok(T::zero()),
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {}
  }
  let (sig, exp) = model.finite(bits);
  if sig == 0 {
    return Ok(T::zero());
  }
  if exp > 1100 {
    return Err(if negative {
      FromFloatError::NegOverflow
    } else {
      FromFloatError::PosOverflow
    });
  }
  let rounded = if exp < -1200 {
    let unit = if negative {
      BigInt::from(-1i8)
    } else {
      BigInt::from(1u8)
    };
    bigint::round(&unit, &BigInt::from(10u8), mode)
  } else {
    let mut val = BigInt::from(sig) * bigint::pow10(T::FRACTION);
    let mut div = BigInt::from(1u8);
    if exp >= 0 {
      val <<= exp.unsigned_abs();
    } else {
      div <<= exp.unsigned_abs();
    }
    if negative {
      val = -val;
    }
    bigint::round(&val, &div, mode)
  };
  in_type(&rounded)
}

/// Bit patterns of `model` for testing `round_from_float` into `T`: every encoding for `f8e4m3`;
/// for the others both zeros, both infinities, a NaN, an unnormal and a pseudo-denormal of `f80`,
/// `MAX`, smallest subnormal, values near `10^k`, `MAX`, `MIN` and `n + 1/2` units, and random
/// numbers with exponents from one unit less 3 to `MAX` and 2.
fn float_samples<T: FixedDecimal>(model: Model, words: &mut Words) -> Vec<u128> {
  if model.bits() == 8 {
    let all: Vec<u128> = (0..256u128).collect();
    if tier().is_miri() {
      return all.into_iter().step_by(8).collect();
    }
    return all;
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let mut patterns = Vec::from([
    0u128,
    sign_bit,
    1u128,
    sign_bit | 1u128,
    model.max_bits(),
    sign_bit | model.max_bits(),
  ]);
  if let Some(inf) = model.infinity_bits() {
    patterns.push(inf);
    patterns.push(sign_bit | inf);
  }
  if let Some(nan) = model.nan_bits() {
    patterns.push(nan);
    patterns.push(sign_bit | nan);
  }
  if model.bits() == 80 {
    // Unnormal (unsupported) and pseudo-denormal of `f80`.
    patterns.push(0x3fff_0000_0000_0000_0000u128);
    patterns.push(0x0000_8000_0000_0000_0000u128);
    patterns.push(0x8000_8000_0000_0000_0000u128);
  }

  // Numbers of `model` near `MAX`, `MIN`, `10^k`, and `n + 1/2` units of `T`.
  let max_coeff = bigint::pow10(T::DIGITS) - 1u8;
  let mut targets = Vec::from([max_coeff.clone()]);
  if T::SIGNED {
    targets.push(-&max_coeff);
  }
  for k in [0u32, 1, T::FRACTION, T::DIGITS.saturating_sub(1)] {
    if k < T::DIGITS {
      let p = bigint::pow10(k);
      targets.push(p.clone());
      if T::SIGNED {
        targets.push(-p);
      }
    }
  }
  for coeff in targets {
    let exact = exact_of_decimal(&coeff, T::FRACTION);
    let near = exact::round(model, &exact, RoundingMode::HalfEven).bits;
    patterns.push(near);
    let mag = near & !sign_bit;
    if mag > 0 {
      patterns.push((near & sign_bit) | (mag - 1));
    }
    if mag < model.max_bits() {
      patterns.push((near & sign_bit) | (mag + 1));
    }
  }
  for n in [0i32, 1, 2, 5, -1, -2] {
    let exact = exact_of_decimal(&BigInt::from(2 * n + 1), T::FRACTION);
    let half = Exact {
      negative: exact.negative,
      significand: exact.significand,
      exponent: exact.exponent - 1,
    };
    let near = exact::round(model, &half, RoundingMode::HalfEven).bits;
    patterns.push(near);
  }

  // Random floats from exponent of one unit less 3 to `MAX` and 2.
  let random_count = match tier() {
    Tier::Full => 256,
    Tier::Debug => 12,
    Tier::Miri => 2,
  };
  let unit_exp = -(T::FRACTION as i32) * 3 - (T::FRACTION as i32) / 3 - 3;
  let max_exp = (T::INTEGRAL as i32) * 3 + (T::INTEGRAL as i32) / 3 + 2;
  let low_e = unit_exp.max(model.emin());
  let high_e = max_exp.min(model.emax());
  let p = model.precision();
  let frac_mask = (1u128 << (p - 1)) - 1;
  let explicit_j = if model.bits() == 80 { 1u128 << 63 } else { 0 };
  if low_e <= high_e {
    let span = (high_e - low_e + 1) as u64;
    for _ in 0..random_count {
      let e = low_e + (words.next() % span) as i32;
      let biased = (e + model.bias()) as u128;
      let r = (u128::from(words.next()) << 64) | u128::from(words.next());
      let sign = if words.next() & 1 == 1 { sign_bit } else { 0 };
      patterns.push(sign | (biased << model.sig_bits) | explicit_j | (r & frac_mask));
    }
  }
  patterns
}

type RoundFromFloat<S, T> = fn(S, RoundingMode) -> Result<T, FromFloatError>;

/// Checks `T::round_from_float` (via `DecimalFloat` and the inherent function `inherent`), and
/// optionally `f64`/`f32`/`f128` inherent counterparts, across all 8 modes.
#[inline(never)]
fn check_float_into_decimal<T: DecimalFloat, S: FloatBits>(
  model: Model,
  base_seed: u64,
  inherent: RoundFromFloat<S, T>,
  extra: Option<RoundFromFloat<S, T>>,
) {
  let mut words = Words::new(seed::<T>(base_seed));
  for bits in float_samples::<T>(model, &mut words) {
    let x = S::from_bits_u128(bits);
    for mode in MODES {
      let expected = expected_exact_from_float::<T>(model, bits, mode);
      let got_trait = <T as DecimalFloat>::round_from_float(x, mode);
      let got_inherent = inherent(x, mode);
      assert_eq!(
        got_trait,
        expected,
        "DecimalFloat::round_from_float {bits:#x} ({}) into {} ({mode})",
        type_name::<S>(),
        type_name::<T>()
      );
      assert_eq!(
        got_inherent,
        expected,
        "inherent round_from_float {bits:#x} ({}) into {} ({mode})",
        type_name::<S>(),
        type_name::<T>()
      );
      if let Some(other) = extra {
        assert_eq!(
          other(x, mode),
          expected,
          "extra exact reading {bits:#x} ({}) into {} ({mode})",
          type_name::<S>(),
          type_name::<T>()
        );
      }
    }
  }
}

macro_rules! check_all_floats_into_type {
  ($ty:ty) => {{
    #[inline(never)]
    fn run() {
      check_float_into_decimal::<$ty, aliases::f16>(F16, 0x2161, <$ty>::round_from_float, None);
      check_float_into_decimal::<$ty, f8e4m3>(F8E4M3, 0x2841, <$ty>::round_from_float, None);
      check_float_into_decimal::<$ty, f32>(
        F32,
        0x2321,
        <$ty>::round_from_float,
        Some(<$ty>::round_from_f32),
      );
      check_float_into_decimal::<$ty, f64>(
        F64,
        0x2641,
        <$ty>::round_from_float,
        Some(<$ty>::round_from_f64),
      );
      check_float_into_decimal::<$ty, f80>(F80, 0x2801, <$ty>::round_from_float, None);
      check_float_into_decimal::<$ty, aliases::f128>(
        F128,
        0x2128,
        <$ty>::round_from_float,
        Some(<$ty>::round_from_f128),
      );
    }
    run();
  }};
}

/// Every storage reads `f16`, `f8e4m3`, `f32`, `f64`, `f80` and `f128` by their exact binary value
/// in all eight rounding modes, matching `bigint::round` and the range of the type, and matching
/// `round_from_f32`, `round_from_f64` and `round_from_f128`.
#[test]
fn floats_of_any_format_round_into_every_storage() {
  macro_rules! sweep {
    ($($ty:ty),+ $(,)?) => {$(
      check_all_floats_into_type!($ty);
    )+};
  }
  sweep!(Di8, Du64, Di256);
  if tier().is_miri() {
    return;
  }
  sweep!(
    Di16, Di32, Di64, Di128, Di192, Di320, Di384, Di448, Di512, Di576, Di640, Di704, Di768, Di832,
    Di896, Di960, Di1024, D0x307, D0x38, Du8, Du16, Du32, Du128, Du192, Du256, Du320, Du384, Du448,
    Du512, D0x154, Du576, Du640, Du704, Du768, Du832, Du896, Du960, Du1024, D0x308, D0x38u128,
  );
}

/// Golden exact readings of floats into decimals across all eight modes.
#[test]
fn golden_exact_floats_into_decimals() {
  fn assert_texts<T: DecimalFloat, S: BinaryFloat>(x: S, expected: [&str; 8], label: &str) {
    for (mode, text) in MODES.into_iter().zip(expected) {
      assert_eq!(
        T::round_from_float(x, mode),
        Ok(value(text)),
        "{label} ({mode})"
      );
    }
  }
  fn assert_coeffs<T: DecimalFloat, S: BinaryFloat>(x: S, expected: [&str; 8], label: &str) {
    for (mode, coeff) in MODES.into_iter().zip(expected) {
      let big: BigInt = coeff.parse().expect("coefficient");
      assert_eq!(
        T::round_from_float(x, mode),
        Ok(of_coefficient(&big)),
        "{label} ({mode})"
      );
    }
  }

  type Cents = Decimal<U10, U2, i64>;
  let f16_tenth = aliases::f16::from_bits(0x2e66);
  assert_texts::<Di64, _>(
    f16_tenth,
    [
      "0.09997559",
      "0.09997558",
      "0.09997559",
      "0.09997558",
      "0.09997559",
      "0.09997559",
      "0.09997559",
      "0.09997558",
    ],
    "f16 0x2e66 F=8",
  );
  assert_texts::<Cents, _>(
    f16_tenth,
    ["0.1", "0.09", "0.1", "0.09", "0.1", "0.1", "0.1", "0.09"],
    "f16 0x2e66 F=2",
  );
  assert_texts::<Di64, _>(
    bf16::from_bits(0x3dcd),
    [
      "0.10009766",
      "0.10009765",
      "0.10009766",
      "0.10009765",
      "0.10009766",
      "0.10009766",
      "0.10009766",
      "0.10009766",
    ],
    "bf16 0x3dcd F=8",
  );
  assert_texts::<Di64, _>(
    f80::from_bits(0x3ffb_cccc_cccc_cccc_cccd),
    [
      "0.10000001",
      "0.1",
      "0.10000001",
      "0.1",
      "0.1",
      "0.1",
      "0.1",
      "0.10000001",
    ],
    "f80 0.1 F=8",
  );
  assert_texts::<Cents, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    ["0.11", "0.1", "0.11", "0.1", "0.1", "0.1", "0.1", "0.11"],
    "f128 0.1 F=2",
  );
  assert_texts::<Cents, _>(
    f64::from_bits(0x4005_6666_6666_6666),
    [
      "2.68", "2.67", "2.68", "2.67", "2.67", "2.67", "2.67", "2.67",
    ],
    "f64 2.675 F=2",
  );
  assert_texts::<Di64, _>(
    aliases::f16::from_bits(0xb555),
    [
      "-0.33325196",
      "-0.33325195",
      "-0.33325195",
      "-0.33325196",
      "-0.33325195",
      "-0.33325195",
      "-0.33325195",
      "-0.33325196",
    ],
    "f16 -1/3 F=8",
  );
  assert_texts::<Cents, _>(aliases::f16::from_bits(0x7bff), ["65504"; 8], "f16 65504");
  assert_texts::<Cents, _>(f8e4m3::from_bits(0x7e), ["448"; 8], "f8e4m3 448");
  assert_texts::<Cents, _>(
    aliases::f16::from_bits(0x3000),
    [
      "0.13", "0.12", "0.13", "0.12", "0.13", "0.12", "0.12", "0.12",
    ],
    "f16 0.125 F=2",
  );

  // Coefficient rows across formats and widths.
  assert_coeffs::<Di64, _>(
    aliases::f16::from_bits(0x0001),
    ["6", "5", "6", "5", "6", "6", "6", "6"],
    "f16 0x0001 F=8",
  );
  assert_coeffs::<Di64, _>(
    aliases::f16::from_bits(0x03ff),
    [
      "6098", "6097", "6098", "6097", "6098", "6098", "6098", "6097",
    ],
    "f16 0x03ff F=8",
  );
  assert_coeffs::<Decimal<U10, U0, i64>, _>(
    aliases::f16::from_bits(0x7bff),
    ["65504"; 8],
    "f16 0x7bff F=0",
  );
  assert_coeffs::<Cents, _>(
    bf16::from_bits(0x4049),
    ["315", "314", "315", "314", "314", "314", "314", "314"],
    "bf16 0x4049 F=2",
  );
  assert_coeffs::<Decimal<U39, U0, i192>, _>(
    bf16::from_bits(0x7f7f),
    ["338953138925153547590470800371487866880"; 8],
    "bf16 0x7f7f F=0",
  );
  assert_coeffs::<Decimal<U5, U4, i32>, _>(
    f8e5m2::from_bits(0x2e),
    ["938", "937", "938", "937", "938", "937", "938", "937"],
    "f8e5m2 0x2e F=4",
  );
  assert_coeffs::<Decimal<U2, U0, i8>, _>(
    f6e2m3::from_bits(0x3f),
    ["-8", "-7", "-7", "-8", "-8", "-7", "-8", "-7"],
    "f6e2m3 0x3f F=0",
  );
  assert_coeffs::<Decimal<U1, U18, i128>, _>(
    f80::from_bits(0x4000_c90f_daa2_2168_c235),
    [
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793239",
      "3141592653589793239",
      "3141592653589793238",
    ],
    "f80 pi F=18",
  );
  assert_coeffs::<Decimal<U1, U18, i128>, _>(
    aliases::f128::from_bits(0x4000_921f_b544_42d1_8469_898c_c517_01b8),
    [
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
    ],
    "f128 pi F=18",
  );
  assert_coeffs::<Decimal<U3, U35, i128>, _>(
    aliases::f128::from_bits(0x4000_921f_b544_42d1_8469_898c_c517_01b8),
    [
      "314159265358979323846264338327950280",
      "314159265358979323846264338327950279",
      "314159265358979323846264338327950280",
      "314159265358979323846264338327950279",
      "314159265358979323846264338327950280",
      "314159265358979323846264338327950280",
      "314159265358979323846264338327950280",
      "314159265358979323846264338327950279",
    ],
    "f128 pi F=35",
  );
  assert_coeffs::<Decimal<U4, U34, i128>, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    [
      "1000000000000000000000000000000001",
      "1000000000000000000000000000000000",
      "1000000000000000000000000000000001",
      "1000000000000000000000000000000000",
      "1000000000000000000000000000000000",
      "1000000000000000000000000000000000",
      "1000000000000000000000000000000000",
      "1000000000000000000000000000000001",
    ],
    "f128 0.1 F=34",
  );
  assert_coeffs::<Decimal<U3, U35, i128>, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    [
      "10000000000000000000000000000000001",
      "10000000000000000000000000000000000",
      "10000000000000000000000000000000001",
      "10000000000000000000000000000000000",
      "10000000000000000000000000000000000",
      "10000000000000000000000000000000000",
      "10000000000000000000000000000000000",
      "10000000000000000000000000000000001",
    ],
    "f128 0.1 F=35",
  );
  assert_coeffs::<D0x38, _>(
    aliases::f128::from_bits(1),
    ["1", "0", "1", "0", "0", "0", "0", "1"],
    "f128 min subnormal F=38",
  );
  assert_coeffs::<Decimal<U38, U0, i128>, _>(
    aliases::f128::from_bits(0x406e_0000_0000_0000_0000_0000_0000_0001),
    [
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610048",
    ],
    "f128 0x406e...1 F=0",
  );
}

/// `Scaled::round_from_float` always takes the fraction digits of the type as its scale.
#[test]
fn scaled_round_from_float_uses_fraction_scale() {
  type Cents = Scaled<Decimal<U10, U2, i64>>;
  type Fine = Scaled<Di64>;
  let half = aliases::f16::from_f64(0.5);
  for x in [
    aliases::f16::ZERO,
    aliases::f16::NEG_ZERO,
    half,
    aliases::f16::MAX,
  ] {
    let c = Cents::round_from_float(x, RoundingMode::HalfEven).unwrap();
    let f = Fine::round_from_float(x, RoundingMode::HalfEven).unwrap();
    assert_eq!(c.scale(), 2);
    assert_eq!(f.scale(), 8);
  }
}

/// `round_from_f128` evaluates in `const` items across all eight rounding modes.
#[test]
fn round_from_f128_in_constants() {
  type Cents = Decimal<U10, U2, i64>;
  const TENTH: aliases::f128 = aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a);
  const RESULTS: [Result<Cents, FromFloatError>; 8] = [
    Cents::round_from_f128(TENTH, RoundingMode::Up),
    Cents::round_from_f128(TENTH, RoundingMode::Down),
    Cents::round_from_f128(TENTH, RoundingMode::Ceiling),
    Cents::round_from_f128(TENTH, RoundingMode::Floor),
    Cents::round_from_f128(TENTH, RoundingMode::HalfUp),
    Cents::round_from_f128(TENTH, RoundingMode::HalfDown),
    Cents::round_from_f128(TENTH, RoundingMode::HalfEven),
    Cents::round_from_f128(TENTH, RoundingMode::Up05),
  ];
  let expected = ["0.11", "0.1", "0.11", "0.1", "0.1", "0.1", "0.1", "0.11"];
  for (got, text) in RESULTS.into_iter().zip(expected) {
    assert_eq!(got, Ok(value(text)));
  }
}

/// Heap storages read exact floats identically to their inline twin.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_storages_round_from_float() {
  fn check<T: DecimalFloat>()
  where
    T::Inline: DecimalFloat,
  {
    let f16s = [
      aliases::f16::ZERO,
      aliases::f16::NEG_ZERO,
      aliases::f16::from_bits(0x2e66),
      aliases::f16::MAX,
      aliases::f16::NAN,
      aliases::f16::INFINITY,
    ];
    let f128s = [
      aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
      aliases::f128::MAX,
      aliases::f128::NEG_INFINITY,
    ];
    for mode in MODES {
      for x in f16s {
        assert_eq!(
          T::round_from_float(x, mode).map(|v| v.to_inline()),
          <T::Inline as DecimalFloat>::round_from_float(x, mode)
        );
      }
      for x in f128s {
        assert_eq!(
          T::round_from_float(x, mode).map(|v| v.to_inline()),
          <T::Inline as DecimalFloat>::round_from_float(x, mode)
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

/// Oracle for `T::shortest_from_float(x, mode)` derived from `format!("{x:e}")` rounded once by
/// `bigint::round`.
fn expected_shortest_from_float<T: FixedDecimal, S: FloatBits>(
  model: Model,
  bits: u128,
  mode: RoundingMode,
) -> Result<T, FromFloatError> {
  let (class, _) = model.decode(bits);
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => return Err(FromFloatError::Nan),
    Class::Infinity => return Err(FromFloatError::Infinite),
    Class::Zero => return Ok(T::zero()),
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {}
  }
  let x = S::from_bits_u128(bits);
  let text = format!("{x:e}");
  let (negative, body) = match text.strip_prefix('-') {
    Some(rest) => (true, rest),
    None => (false, text.as_str()),
  };
  let (mantissa, exp_text) = body.split_once('e').expect("scientific text");
  let exp: i32 = exp_text.parse().expect("exponent");
  let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
  let digits: BigInt = format!("{whole}{frac}").parse().expect("digits");
  if digits.sign() == Sign::NoSign {
    return Ok(T::zero());
  }
  let last_exp = i64::from(exp) - frac.len() as i64;
  let places = i64::from(T::FRACTION) + last_exp;
  let rounded = if places >= 0 {
    // Digit count check before building huge powers of ten (e.g. `1e4900`).
    let digit_count = (whole.len() + frac.len()) as i64;
    if digit_count + places > i64::from(T::DIGITS) + 2 {
      return Err(if negative {
        FromFloatError::NegOverflow
      } else {
        FromFloatError::PosOverflow
      });
    }
    let val = digits * bigint::pow10(places as u32);
    if negative { -val } else { val }
  } else {
    let dropped = -places;
    if dropped > 45 {
      // Every shortest decimal has at most 36 digits, so below `10^-9 < 1/2`.
      let unit = if negative {
        BigInt::from(-1i8)
      } else {
        BigInt::from(1u8)
      };
      bigint::round(&unit, &BigInt::from(10u8), mode)
    } else {
      let val = if negative { -digits } else { digits };
      bigint::round(&val, &bigint::pow10(dropped as u32), mode)
    }
  };
  in_type(&rounded)
}

/// `shortest_from_float` on `f64` and `f32` matches `shortest_from_f64` and `shortest_from_f32`,
/// which read core's formatted text.
#[test]
fn shortest_from_float_matches_core_for_f64_and_f32() {
  type Wide = Decimal<U38, U38, i256>;
  let f64s = [
    0.0,
    -0.0,
    0.1,
    -0.1,
    0.1 + 0.2,
    2.675,
    -2.675,
    64250.5,
    1e21,
    1e-21,
    f64::MIN_POSITIVE,
    -f64::MIN_POSITIVE,
    f64::from_bits(1),
    f64::MAX,
    f64::MIN,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
  ];
  let f32s = [
    0.0f32,
    -0.0,
    0.1,
    -0.1,
    2.675,
    -2.675,
    64250.5,
    1e21,
    f32::MIN_POSITIVE,
    -f32::MIN_POSITIVE,
    f32::from_bits(1),
    f32::MAX,
    f32::MIN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::NAN,
  ];
  for mode in MODES {
    for x in f64s {
      assert_eq!(
        Di64::shortest_from_float(x, mode),
        Di64::shortest_from_f64(x, mode),
        "f64 {x:e} into Di64 ({mode})"
      );
      assert_eq!(
        Wide::shortest_from_float(x, mode),
        Wide::shortest_from_f64(x, mode),
        "f64 {x:e} into Wide ({mode})"
      );
      assert_eq!(
        Du64::shortest_from_float(x, mode),
        Du64::shortest_from_f64(x, mode),
        "f64 {x:e} into Du64 ({mode})"
      );
    }
    for x in f32s {
      assert_eq!(
        Di64::shortest_from_float(x, mode),
        Di64::shortest_from_f32(x, mode),
        "f32 {x:e} into Di64 ({mode})"
      );
      assert_eq!(
        Wide::shortest_from_float(x, mode),
        Wide::shortest_from_f32(x, mode),
        "f32 {x:e} into Wide ({mode})"
      );
      assert_eq!(
        Du64::shortest_from_float(x, mode),
        Du64::shortest_from_f32(x, mode),
        "f32 {x:e} into Du64 ({mode})"
      );
    }
  }
}

/// Checks `shortest_from_float` on `patterns` of format `S` against `format!("{x:e}")` rounded by
/// `bigint::round`, into `Di64`, `Di128`, `Decimal<U38, U38, i256>` and `D0x308`.
#[inline(never)]
fn check_shortest_patterns<S: FloatBits>(model: Model, patterns: &[u128]) {
  type D38x38 = Decimal<U38, U38, i256>;
  let modes: &[RoundingMode] = if tier().is_miri() {
    &[RoundingMode::HalfEven, RoundingMode::Up05]
  } else {
    &MODES
  };
  for &bits in patterns {
    let x = S::from_bits_u128(bits);
    for &mode in modes {
      assert_eq!(
        Di64::shortest_from_float(x, mode),
        expected_shortest_from_float::<Di64, S>(model, bits, mode),
        "{bits:#x} ({}) -> Di64 ({mode})",
        type_name::<S>()
      );
      assert_eq!(
        Di128::shortest_from_float(x, mode),
        expected_shortest_from_float::<Di128, S>(model, bits, mode),
        "{bits:#x} ({}) -> Di128 ({mode})",
        type_name::<S>()
      );
      assert_eq!(
        D38x38::shortest_from_float(x, mode),
        expected_shortest_from_float::<D38x38, S>(model, bits, mode),
        "{bits:#x} ({}) -> D38x38 ({mode})",
        type_name::<S>()
      );
      assert_eq!(
        D0x308::shortest_from_float(x, mode),
        expected_shortest_from_float::<D0x308, S>(model, bits, mode),
        "{bits:#x} ({}) -> D0x308 ({mode})",
        type_name::<S>()
      );
    }
  }
}

/// All nine karat float formats read through `shortest_from_float` match `format!("{x:e}")`
/// rounded by `bigint::round`: every number of the formats of 8 bits or fewer, every 61st of the
/// 16-bit formats (all in Full), and random `f80` and `f128` values (whose shortest texts reach 36
/// digits).
#[test]
fn karat_formats_shortest_from_float_match_display_text() {
  let step_small = if tier().is_miri() { 16 } else { 1 };
  let p8: Vec<u128> = (0..256u128).step_by(step_small).collect();
  let p6: Vec<u128> = (0..64u128).step_by(step_small.min(8)).collect();
  let p4: Vec<u128> = (0..16u128).collect();
  check_shortest_patterns::<f8e4m3>(F8E4M3, &p8);
  check_shortest_patterns::<f8e5m2>(F8E5M2, &p8);
  check_shortest_patterns::<f6e2m3>(F6E2M3, &p6);
  check_shortest_patterns::<f6e3m2>(F6E3M2, &p6);
  check_shortest_patterns::<f4e2m1>(F4E2M1, &p4);

  let step16 = match tier() {
    Tier::Full => 1,
    Tier::Debug => 61,
    Tier::Miri => 2053,
  };
  let p16: Vec<u128> = (0..65536u128).step_by(step16).collect();
  check_shortest_patterns::<aliases::f16>(F16, &p16);
  check_shortest_patterns::<bf16>(BF16, &p16);

  let wide_count = match tier() {
    Tier::Full => 256,
    Tier::Debug => 64,
    Tier::Miri => 4,
  };
  let mut words = Words::new(0x5eed_5407);
  let mut make_wide = |model: Model| -> Vec<u128> {
    let sign_bit = 1u128 << (model.bits() - 1);
    let mut out = Vec::from([
      0u128,
      sign_bit,
      1u128,
      model.max_bits(),
      model.infinity_bits().unwrap(),
      model.nan_bits().unwrap(),
    ]);
    let p = model.precision();
    let frac_mask = (1u128 << (p - 1)) - 1;
    let explicit_j = if model.bits() == 80 { 1u128 << 63 } else { 0 };
    for _ in 0..wide_count {
      // Mix of in-range exponents and full-range exponents.
      let e = if words.next() & 1 == 0 {
        -1000 + (words.next() % 2000) as i32
      } else {
        model.emin() + (words.next() % (model.emax() - model.emin() + 1) as u64) as i32
      };
      let biased = (e + model.bias()) as u128;
      let r = (u128::from(words.next()) << 64) | u128::from(words.next());
      let sign = if words.next() & 1 == 1 { sign_bit } else { 0 };
      out.push(sign | (biased << model.sig_bits) | explicit_j | (r & frac_mask));
    }
    out
  };
  let f80s = make_wide(F80);
  let f128s = make_wide(F128);
  check_shortest_patterns::<f80>(F80, &f80s);
  check_shortest_patterns::<aliases::f128>(F128, &f128s);
}

/// Direct tests of `Decimal::shortest_from` at the edges of `u128`, especially 38 vs 39 dropped
/// digits (`10^38` fits in `u128`, `10^39` does not).
#[test]
fn shortest_from_at_u128_edges() {
  type Small = Decimal<U1, U0, i8>;
  type Full128 = Decimal<U38, U0, i128>;
  let half_36 = 5u128 * 10u128.pow(35);
  let nines_36 = 10u128.pow(36) - 1;
  let half_38 = 5u128 * 10u128.pow(37);
  let nines_38 = 10u128.pow(38) - 1;
  let digits_list = [
    1u128,
    half_36,
    nines_36,
    half_38 - 1,
    half_38,
    half_38 + 1,
    nines_38,
    u128::MAX,
  ];
  let exponents = [-36i32, -37, -38, -39, -40, -41, -5000, 0];

  for digits in digits_list {
    for exponent in exponents {
      for negative in [false, true] {
        for mode in MODES {
          let expected_coeff = if exponent >= 0 {
            let v = BigInt::from(digits) * bigint::pow10(exponent as u32);
            if negative { -v } else { v }
          } else {
            let dropped = exponent.unsigned_abs();
            if dropped > 45 {
              let unit = if negative {
                BigInt::from(-1i8)
              } else {
                BigInt::from(1u8)
              };
              bigint::round(&unit, &BigInt::from(10u8), mode)
            } else {
              let v = if negative {
                -BigInt::from(digits)
              } else {
                BigInt::from(digits)
              };
              bigint::round(&v, &bigint::pow10(dropped), mode)
            }
          };
          assert_eq!(
            Small::shortest_from(negative, digits, exponent, mode),
            in_type::<Small>(&expected_coeff),
            "Small shortest_from neg={negative} digits={digits} exp={exponent} mode={mode}"
          );
          assert_eq!(
            Full128::shortest_from(negative, digits, exponent, mode),
            in_type::<Full128>(&expected_coeff),
            "Full128 shortest_from neg={negative} digits={digits} exp={exponent} mode={mode}"
          );
        }
      }
    }
  }
}

/// Golden shortest-text readings of floats into decimals across all eight modes.
#[test]
fn golden_shortest_floats_into_decimals() {
  fn assert_texts<T: DecimalFloat, S: BinaryFloat>(x: S, expected: [&str; 8], label: &str) {
    for (mode, text) in MODES.into_iter().zip(expected) {
      assert_eq!(
        T::shortest_from_float(x, mode),
        Ok(value(text)),
        "{label} ({mode})"
      );
    }
  }
  fn assert_coeffs<T: DecimalFloat, S: BinaryFloat>(x: S, expected: [&str; 8], label: &str) {
    for (mode, coeff) in MODES.into_iter().zip(expected) {
      let big: BigInt = coeff.parse().expect("coefficient");
      assert_eq!(
        T::shortest_from_float(x, mode),
        Ok(of_coefficient(&big)),
        "{label} ({mode})"
      );
    }
  }

  type Cents = Decimal<U10, U2, i64>;
  let f16_tenth = aliases::f16::from_bits(0x2e66);
  assert_texts::<Di64, _>(f16_tenth, ["0.1"; 8], "f16 0x2e66 F=8");
  assert_texts::<Cents, _>(f16_tenth, ["0.1"; 8], "f16 0x2e66 F=2");
  assert_texts::<Di64, _>(bf16::from_bits(0x3dcd), ["0.1"; 8], "bf16 0x3dcd F=8");
  assert_texts::<Di64, _>(
    f80::from_bits(0x3ffb_cccc_cccc_cccc_cccd),
    ["0.1"; 8],
    "f80 0.1 F=8",
  );
  assert_texts::<Cents, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    ["0.1"; 8],
    "f128 0.1 F=2",
  );
  assert_texts::<Cents, _>(
    f64::from_bits(0x4005_6666_6666_6666),
    [
      "2.68", "2.67", "2.68", "2.67", "2.68", "2.67", "2.68", "2.67",
    ],
    "f64 2.675 F=2",
  );
  assert_texts::<Di64, _>(aliases::f16::from_bits(0xb555), ["-0.3333"; 8], "f16 -1/3");
  assert_texts::<Cents, _>(aliases::f16::from_bits(0x7bff), ["65500"; 8], "f16 65504");
  assert_texts::<Cents, _>(f8e4m3::from_bits(0x7e), ["450"; 8], "f8e4m3 448");
  assert_texts::<Cents, _>(
    aliases::f16::from_bits(0x3000),
    [
      "0.13", "0.12", "0.13", "0.12", "0.13", "0.12", "0.12", "0.12",
    ],
    "f16 0.125 F=2",
  );

  // Coefficient rows across formats and widths.
  assert_coeffs::<Di64, _>(aliases::f16::from_bits(0x0001), ["6"; 8], "f16 0x0001 F=8");
  assert_coeffs::<Di64, _>(
    aliases::f16::from_bits(0x03ff),
    ["6100"; 8],
    "f16 0x03ff F=8",
  );
  assert_coeffs::<Decimal<U10, U0, i64>, _>(
    aliases::f16::from_bits(0x7bff),
    ["65500"; 8],
    "f16 0x7bff F=0",
  );
  assert_coeffs::<Cents, _>(bf16::from_bits(0x4049), ["314"; 8], "bf16 0x4049 F=2");
  assert_coeffs::<Decimal<U39, U0, i192>, _>(
    bf16::from_bits(0x7f7f),
    ["339000000000000000000000000000000000000"; 8],
    "bf16 0x7f7f F=0",
  );
  assert_coeffs::<Decimal<U5, U4, i32>, _>(f8e5m2::from_bits(0x2e), ["900"; 8], "f8e5m2 0x2e F=4");
  assert_coeffs::<Decimal<U2, U0, i8>, _>(
    f6e2m3::from_bits(0x3f),
    ["-8", "-7", "-7", "-8", "-8", "-7", "-8", "-7"],
    "f6e2m3 0x3f F=0",
  );
  assert_coeffs::<Decimal<U1, U18, i128>, _>(
    f80::from_bits(0x4000_c90f_daa2_2168_c235),
    [
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
    ],
    "f80 pi F=18",
  );
  assert_coeffs::<Decimal<U1, U18, i128>, _>(
    aliases::f128::from_bits(0x4000_921f_b544_42d1_8469_898c_c517_01b8),
    [
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793239",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
      "3141592653589793238",
    ],
    "f128 pi F=18",
  );
  assert_coeffs::<Decimal<U3, U35, i128>, _>(
    aliases::f128::from_bits(0x4000_921f_b544_42d1_8469_898c_c517_01b8),
    ["314159265358979323846264338327950280"; 8],
    "f128 pi F=35",
  );
  assert_coeffs::<Decimal<U4, U34, i128>, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    ["1000000000000000000000000000000000"; 8],
    "f128 0.1 F=34",
  );
  assert_coeffs::<Decimal<U3, U35, i128>, _>(
    aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    ["10000000000000000000000000000000000"; 8],
    "f128 0.1 F=35",
  );
  assert_coeffs::<D0x38, _>(
    aliases::f128::from_bits(1),
    ["1", "0", "1", "0", "0", "0", "0", "1"],
    "f128 min subnormal F=38",
  );
  assert_coeffs::<Decimal<U38, U0, i128>, _>(
    aliases::f128::from_bits(0x406e_0000_0000_0000_0000_0000_0000_0001),
    [
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610049",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610048",
      "2596148429267413814265248164610048",
    ],
    "f128 0x406e...1 F=0",
  );
}

/// `Scaled::shortest_from_float` takes the fraction digits of the shortest text, at most those of
/// the type.
#[test]
fn scaled_shortest_from_float_scales() {
  type Fine = Scaled<Di64>;
  type Cents = Scaled<Decimal<U10, U2, i64>>;
  let tenth =
    Fine::shortest_from_float(aliases::f16::from_bits(0x2e66), RoundingMode::HalfEven).unwrap();
  assert_eq!((tenth.to_string(), tenth.scale()), (String::from("0.1"), 1));
  let max =
    Fine::shortest_from_float(aliases::f16::from_bits(0x7bff), RoundingMode::HalfEven).unwrap();
  assert_eq!((max.to_string(), max.scale()), (String::from("65500"), 0));
  let neg_zero = Fine::shortest_from_float(aliases::f16::NEG_ZERO, RoundingMode::HalfEven).unwrap();
  assert_eq!(
    (neg_zero.to_string(), neg_zero.scale()),
    (String::from("0"), 0)
  );
  // Clamped to `FRACTION` when the shortest text has more fraction digits than the type.
  let third =
    Cents::shortest_from_float(aliases::f16::from_bits(0xb555), RoundingMode::HalfEven).unwrap();
  assert_eq!(
    (third.to_string(), third.scale()),
    (String::from("-0.33"), 2)
  );
}

/// Heap storages read shortest-text floats identically to their inline twin.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_storages_shortest_from_float() {
  fn check<T: DecimalFloat>()
  where
    T::Inline: DecimalFloat,
  {
    let f16s = [
      aliases::f16::ZERO,
      aliases::f16::NEG_ZERO,
      aliases::f16::from_bits(0x2e66),
      aliases::f16::MAX,
      aliases::f16::NAN,
      aliases::f16::INFINITY,
    ];
    let f128s = [
      aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a),
      aliases::f128::MAX,
      aliases::f128::NEG_INFINITY,
    ];
    for mode in MODES {
      for x in f16s {
        assert_eq!(
          T::shortest_from_float(x, mode).map(|v| v.to_inline()),
          <T::Inline as DecimalFloat>::shortest_from_float(x, mode)
        );
      }
      for x in f128s {
        assert_eq!(
          T::shortest_from_float(x, mode).map(|v| v.to_inline()),
          <T::Inline as DecimalFloat>::shortest_from_float(x, mode)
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

/// Generic round-trip converting a decimal into a float and back through its shortest text.
fn twice<D: DecimalFloat, T: BinaryFloat>(x: &D, mode: RoundingMode) -> Result<D, FromFloatError> {
  D::shortest_from_float(T::round_from(x, mode), mode)
}

/// Converting an 18-digit decimal (or its `Scaled`) into `f128` and back through its shortest text
/// recovers the decimal exactly, because `f128` preserves 33 decimal digits.
#[test]
fn generic_round_trip_through_f128() {
  let samples = [
    "0",
    "0.1",
    "-0.1",
    "64250.5",
    "-2.675",
    "0.00000001",
    "-9999999999.99999999",
    "9999999999.99999999",
    "1234567890.12345678",
  ];
  for text in samples {
    let dec: Di64 = value(text);
    let scaled: Scaled<Di64> = value(text);
    assert_eq!(
      twice::<Di64, aliases::f128>(&dec, RoundingMode::HalfEven),
      Ok(dec)
    );
    assert_eq!(
      twice::<Scaled<Di64>, aliases::f128>(&scaled, RoundingMode::HalfEven),
      Ok(scaled)
    );
  }
}

/// Mirrors the new statements of the `# Floats` doc example on `Decimal`.
#[test]
#[expect(
  clippy::needless_borrows_for_generic_args,
  reason = "the example passes decimals by reference"
)]
fn the_bridge_example_in_the_docs() -> Result<(), FromFloatError> {
  type Quote = Decimal<U10, U8>;

  let tenth: Quote = value("0.1");
  let half = aliases::f16::round_from(&tenth, RoundingMode::HalfEven);
  assert_eq!(half.to_bits(), 0x2e66);
  assert_eq!(
    Quote::round_from_float(half, RoundingMode::HalfEven)?.to_string(),
    "0.09997559"
  );
  assert_eq!(
    Quote::shortest_from_float(half, RoundingMode::HalfEven)?,
    tenth
  );

  let tie: Quote = value("1.00390625");
  assert_eq!(
    bf16::round_from(&tie, RoundingMode::HalfEven).to_bits(),
    0x3f80
  );
  assert_eq!(
    bf16::round_from(&tie, RoundingMode::HalfUp).to_bits(),
    0x3f81
  );
  assert_eq!(
    Quote::shortest_from_float(tenth.to_f128(), RoundingMode::Down)?,
    tenth
  );
  Ok(())
}

/// `Scaled` reads the value that its decimal reads, in every mode.
#[test]
fn scaled_reads_the_value_of_its_decimal() {
  type Cents = Scaled<Decimal<U10, U2, i64>>;
  type Fine = Scaled<Di64>;
  let tenth = aliases::f16::from_bits(0x2e66); // 0.0999755859375, whose text is 0.1
  let eighth = aliases::f16::from_bits(0x3000);
  let cents = [
    "0.10", "0.09", "0.10", "0.09", "0.10", "0.10", "0.10", "0.09",
  ];
  let fine = [
    "0.09997559",
    "0.09997558",
    "0.09997559",
    "0.09997558",
    "0.09997559",
    "0.09997559",
    "0.09997559",
    "0.09997558",
  ];
  let shortest = [
    "0.13", "0.12", "0.13", "0.12", "0.13", "0.12", "0.12", "0.12",
  ];
  for (index, mode) in MODES.into_iter().enumerate() {
    let text = |read: Result<Cents, FromFloatError>| read.unwrap().to_string();
    assert_eq!(
      text(Cents::round_from_float(tenth, mode)),
      cents[index],
      "{mode}"
    );
    assert_eq!(
      text(Cents::shortest_from_float(eighth, mode)),
      shortest[index],
      "{mode}"
    );
    assert_eq!(
      Fine::round_from_float(tenth, mode).unwrap().to_string(),
      fine[index],
      "{mode}"
    );
  }
  for (x, error) in [
    (aliases::f16::NAN, FromFloatError::Nan),
    (aliases::f16::NEG_INFINITY, FromFloatError::Infinite),
  ] {
    assert_eq!(Fine::round_from_float(x, RoundingMode::Down), Err(error));
    assert_eq!(Fine::shortest_from_float(x, RoundingMode::Down), Err(error));
  }
}

#[test]
#[expect(
  clippy::needless_borrows_for_generic_args,
  reason = "check the status flags for borrowed Decimal and Scaled sources"
)]
fn a_decimal_raises_what_its_rounding_raises() {
  let rows: [(&str, [(u16, &str); 8]); 5] = [
    ("0.5", [(0x3800, ""); 8]),
    (
      "65519.99999999",
      [
        (0x7c00, "OX"),
        (0x7bff, "X"),
        (0x7c00, "OX"),
        (0x7bff, "X"),
        (0x7bff, "X"),
        (0x7bff, "X"),
        (0x7bff, "X"),
        (0x7bff, "X"),
      ],
    ),
    // Both give 2^-14 to nearest. Rounded to 11 bits alone, the first stays below it.
    (
      "0.00006102",
      [
        (0x0400, "X"),
        (0x03ff, "UX"),
        (0x0400, "X"),
        (0x03ff, "UX"),
        (0x0400, "UX"),
        (0x0400, "UX"),
        (0x0400, "UX"),
        (0x03ff, "UX"),
      ],
    ),
    (
      "0.00006103",
      [
        (0x0400, "X"),
        (0x03ff, "UX"),
        (0x0400, "X"),
        (0x03ff, "UX"),
        (0x0400, "X"),
        (0x0400, "X"),
        (0x0400, "X"),
        (0x03ff, "UX"),
      ],
    ),
    (
      "-70000",
      [
        (0xfc00, "OX"),
        (0xfbff, "OX"),
        (0xfbff, "OX"),
        (0xfc00, "OX"),
        (0xfc00, "OX"),
        (0xfc00, "OX"),
        (0xfc00, "OX"),
        (0xfbff, "OX"),
      ],
    ),
  ];
  for (text, cells) in rows {
    let (decimal, scaled): (Di64, Scaled<Di64>) = (value(text), value(text));
    for (mode, (bits, flags)) in MODES.into_iter().zip(cells) {
      for (got, raised) in [
        aliases::f16::round_from_status(&decimal, mode),
        aliases::f16::round_from_status(&scaled, mode),
      ] {
        let raised: String = letters(raised).into_iter().collect();
        assert_eq!(
          (got.to_bits(), raised.as_str()),
          (bits, flags),
          "{text} {mode}"
        );
      }
    }
  }
}
