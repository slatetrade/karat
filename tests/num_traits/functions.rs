//! `FloatCore`, `Float` and `Pow` on [`karat::Float`]: every method against the inherent item of
//! its name, and `integer_decode` against the value.

use core::num::FpCategory;

use ::num_traits::{Pow, float::FloatCore};
use karat::{
  RoundingMode,
  aliases::{f16, f128},
  bf16, f8e4m3, f8e5m2, f80,
};

/// The results of the methods that `FloatCore` and `Float` have in common, called through `$trait`.
macro_rules! common_results {
  ($trait:path, $x:expr, $y:expr, $z:expr) => {{
    fn constants<T: $trait>() -> [T; 8] {
      [
        T::infinity(),
        T::neg_infinity(),
        T::nan(),
        T::neg_zero(),
        T::min_value(),
        T::min_positive_value(),
        T::epsilon(),
        T::max_value(),
      ]
    }
    fn results<T: $trait>(x: T, y: T, bound: T) -> [T; 16] {
      [
        x.floor(),
        x.ceil(),
        x.round(),
        x.trunc(),
        x.fract(),
        x.abs(),
        x.signum(),
        x.min(y),
        x.max(y),
        x.recip(),
        x.to_degrees(),
        x.to_radians(),
        x.clamp(-bound, bound),
        x.powi(3),
        x.powi(-2),
        x.powi(0),
      ]
    }
    fn answers<T: $trait>(x: T) -> ([bool; 7], FpCategory, i8) {
      let answers = [
        x.is_nan(),
        x.is_infinite(),
        x.is_finite(),
        x.is_normal(),
        x.is_subnormal(),
        x.is_sign_positive(),
        x.is_sign_negative(),
      ];
      // The sign of `x` too, by a number that every format can take apart.
      (answers, x.classify(), x.signum().integer_decode().2)
    }
    (constants(), results($x, $y, $z), answers($x))
  }};
}

/// Checks the methods in common, called through `$trait`, for operands of every class.
macro_rules! check_common_methods {
  ($trait:path: $($format:ident)+) => {$({
    let number = |n: f64| $format::round_from(n, RoundingMode::HalfEven);
    let operands = [
      $format::ZERO, $format::NEG_ZERO, $format::ONE, number(-2.5), number(0.3), number(-7.25),
      $format::MAX, $format::MIN, $format::MIN_POSITIVE, $format::MIN_POSITIVE_SUBNORMAL,
      $format::INFINITY, $format::NEG_INFINITY, $format::NAN,
    ];
    let bound = number(2.0);
    for x in operands {
      for y in operands {
        let (constants, results, (answers, category, sign)): ([$format; 8], [$format; 16], _) =
          common_results!($trait, x, y, bound);
        let expected = [
          $format::INFINITY, $format::NEG_INFINITY, $format::NAN, $format::NEG_ZERO, $format::MIN,
          $format::MIN_POSITIVE, $format::EPSILON, $format::MAX,
        ];
        assert_eq!(constants.map(|x| x.to_bits()), expected.map(|x| x.to_bits()));
        let expected = [
          $format::floor(&x), $format::ceil(&x), $format::round(&x), $format::trunc(&x),
          $format::fract(&x), $format::abs(&x), $format::signum(&x), $format::min(&x, &y),
          $format::max(&x, &y), $format::recip(&x), $format::to_degrees(&x),
          $format::to_radians(&x), $format::clamp(&x, &-bound, &bound), $format::powi(&x, 3),
          $format::powi(&x, -2), $format::powi(&x, 0),
        ];
        assert_eq!(
          results.map(|x| x.to_bits()),
          expected.map(|x| x.to_bits()),
          "{} {x:?} {y:?}",
          stringify!($format)
        );
        let expected = [
          $format::is_nan(&x), $format::is_infinite(&x), $format::is_finite(&x),
          $format::is_normal(&x), $format::is_subnormal(&x), $format::is_sign_positive(&x),
          $format::is_sign_negative(&x),
        ];
        assert_eq!(answers, expected, "{} {x:?}", stringify!($format));
        assert_eq!(category, $format::classify(&x));
        assert_eq!(sign, if $format::is_sign_negative(&x) { -1 } else { 1 });
      }
    }
  })+};
}

#[test]
fn float_core_is_that_of_the_format() {
  check_common_methods!(FloatCore: f16 bf16 f80 f128 f8e5m2);
}

/// `Float` has the other functions too.
#[cfg(feature = "std")]
#[test]
fn float_is_that_of_the_format() {
  fn results<T: ::num_traits::Float>(x: T, y: T, z: T) -> [T; 30] {
    let (sin, cos) = x.sin_cos();
    [
      x.mul_add(y, z),
      x.powf(y),
      x.sqrt(),
      x.exp(),
      x.exp2(),
      x.ln(),
      x.log(y),
      x.log2(),
      x.log10(),
      x.abs_sub(y),
      x.cbrt(),
      x.hypot(y),
      x.sin(),
      x.cos(),
      x.tan(),
      x.asin(),
      x.acos(),
      x.atan(),
      x.atan2(y),
      sin,
      cos,
      x.exp_m1(),
      x.ln_1p(),
      x.sinh(),
      x.cosh(),
      x.tanh(),
      x.asinh(),
      x.acosh(),
      x.atanh(),
      x.copysign(y),
    ]
  }
  macro_rules! check {
    ($($format:ident)+) => {$({
      let number = |n: f64| $format::round_from(n, RoundingMode::HalfEven);
      let operands = [
        $format::ZERO, $format::ONE, number(-0.75), number(0.3), number(2.5), $format::MAX,
        $format::NEG_INFINITY, $format::NAN,
      ];
      let z = number(-7.0);
      for x in operands {
        for y in operands {
          let (sin, cos) = $format::sin_cos(&x);
          let expected = [
            $format::mul_add(&x, &y, &z), $format::powf(&x, &y), $format::sqrt(&x),
            $format::exp(&x), $format::exp2(&x), $format::ln(&x), $format::log(&x, &y),
            $format::log2(&x), $format::log10(&x), if x <= y { $format::ZERO } else { x - y },
            $format::cbrt(&x), $format::hypot(&x, &y), $format::sin(&x), $format::cos(&x),
            $format::tan(&x), $format::asin(&x), $format::acos(&x), $format::atan(&x),
            $format::atan2(&x, &y), sin, cos, $format::exp_m1(&x), $format::ln_1p(&x),
            $format::sinh(&x), $format::cosh(&x), $format::tanh(&x), $format::asinh(&x),
            $format::acosh(&x), $format::atanh(&x), $format::copysign(&x, &y),
          ];
          assert_eq!(
            results(x, y, z).map(|x| x.to_bits()),
            expected.map(|x| x.to_bits()),
            "{} {x:?} {y:?}",
            stringify!($format)
          );
        }
      }
    })+};
  }
  check_common_methods!(::num_traits::Float: f16 bf16 f80 f128 f8e5m2);
  check!(f16 bf16 f80 f128 f8e5m2);
}

/// Every encoding of three small formats: the three numbers give the value back, and those of an
/// infinity are its fields.
#[test]
fn integer_decode_gives_the_value_back() {
  macro_rules! check {
    ($($format:ident $repr:ident $infinity:expr;)+) => {$(
      for bits in 0..=$repr::MAX {
        let x = $format::from_bits(bits);
        let (significand, exponent, sign) = FloatCore::integer_decode(x);
        assert_eq!(sign, if $format::is_sign_negative(&x) { -1 } else { 1 }, "{bits:#x}");
        if $format::is_finite(&x) {
          let unit = f64::from_bits(((1023 + i64::from(exponent)) as u64) << 52);
          let value = f64::from(sign) * significand as f64 * unit;
          assert_eq!(value.to_bits(), $format::to_f64(&x).to_bits(), "{bits:#x}");
        } else if $format::is_infinite(&x) {
          assert_eq!((significand, exponent), $infinity, "{bits:#x}");
        } else {
          let fields: (u64, i16) = $infinity;
          assert!(significand > fields.0 && exponent == fields.1, "{bits:#x}");
        }
      }
    )+};
  }
  check! {
    f16 u16 (1 << 10, 6);
    bf16 u16 (1 << 7, 121);
    f8e5m2 u8 (1 << 2, 14);
  }
}

/// The formats that an `f64` does not hold, as literals.
#[test]
fn integer_decode_of_the_wide_formats() {
  macro_rules! rows {
    ($($format:ident $bits:literal => $expected:expr;)+) => {$(
      let bits: u128 = $bits;
      let decoded = FloatCore::integer_decode($format::from_bits(bits));
      assert_eq!(decoded, $expected, "{} {bits:#x}", stringify!($format));
    )+};
  }
  rows! {
    // One, the largest number, the smallest one, zeros and infinities.
    f80 0x3fff_8000_0000_0000_0000 => (1 << 63, -63, 1);
    f80 0xffff_8000_0000_0000_0000 => (1 << 63, 16321, -1);
    f80 0x7ffe_ffff_ffff_ffff_ffff => (u64::MAX, 16320, 1);
    f80 0x8000_0000_0000_0000_0001 => (1, -16445, -1);
    f80 0x0000_0000_0000_0000_0000 => (0, -16445, 1);
    // A pseudo-denormal is a number. An unnormal and a pseudo-infinity are none, and their fields
    // are those of the default NaN.
    f80 0x0000_8000_0000_0000_0000 => (1 << 63, -16445, 1);
    f80 0xbfff_0000_0000_0000_0001 => (3 << 62, 16321, 1);
    f80 0x7fff_0000_0000_0000_0000 => (3 << 62, 16321, 1);
    // The 113 bits of an `f128` move right by 49 places, and fewer below its normal numbers.
    f128 0x3fff_0000_0000_0000_0000_0000_0000_0000 => (1 << 63, -63, 1);
    f128 0xbfff_0000_0000_0000_0002_0000_0000_0000 => ((1 << 63) | 1, -63, -1);
    f128 0x0000_0000_0000_0000_0000_0000_0000_0001 => (1, -16494, 1);
    f128 0x0000_0000_0000_0000_ffff_ffff_ffff_ffff => (u64::MAX, -16494, 1);
    f128 0x0000_0000_0000_0001_ffff_ffff_ffff_fffe => (u64::MAX, -16493, 1);
    f128 0x0000_0000_0000_0000_0000_0000_0000_0000 => (0, -16494, 1);
    f128 0x7fff_0000_0000_0000_0000_0000_0000_0000 => (1 << 63, 16321, 1);
    // A NaN drops the bits of its payload that do not fit, and has its lowest bit set for them.
    f128 0xffff_8000_0000_0000_0000_0000_0000_0001 => ((3 << 62) | 1, 16321, -1);
    f128 0x7fff_0000_0000_0000_0000_0000_0000_0001 => ((1 << 63) | 1, 16321, 1);
  }
}

/// 1 and `2^-64`, whose 65 bits a `u64` does not hold.
#[test]
#[should_panic(expected = "more than 64 significant bits")]
fn integer_decode_does_not_cut_a_number() {
  let _ = FloatCore::integer_decode(f128::from_bits(0x3fff_0000_0000_0000_0001_0000_0000_0000));
}

#[test]
#[should_panic]
fn clamp_panics_for_a_minimum_above_the_maximum() {
  let _ = FloatCore::clamp(f16::ZERO, f16::ONE, f16::NEG_ONE);
}

/// The powers of a value and a reference by a value and a reference.
#[test]
fn powers_are_those_of_the_format() {
  fn powers<T, N>(x: T, n: N) -> [T; 4]
  where
    T: Copy + Pow<N, Output = T> + for<'a> Pow<&'a N, Output = T>,
    N: Copy,
    for<'a> &'a T: Pow<N, Output = T> + Pow<&'a N, Output = T>,
  {
    [x.pow(n), x.pow(&n), (&x).pow(n), (&x).pow(&n)]
  }
  macro_rules! check {
    ($($format:ident)+) => {$(
      for base in [1.5, -2.0, 0.0, 3.0] {
        let x = $format::from_f64(base);
        for n in [0, 1, -1, 2, 5, -3] {
          let expected = [$format::powi(&x, n).to_bits(); 4];
          assert_eq!(powers(x, n).map(|x| x.to_bits()), expected, "{base} {n}");
          let y = $format::from_f64(f64::from(n) / 2.0);
          let expected = [$format::powf(&x, &y).to_bits(); 4];
          assert_eq!(powers(x, y).map(|x| x.to_bits()), expected, "{base} {n} / 2");
        }
      }
    )+};
  }
  check!(f16 bf16 f80 f128 f8e4m3 f8e5m2);
}

/// The least of some numbers, from infinity on: what a format without infinities could not do.
#[test]
fn generic_code_searches_a_minimum() {
  fn least<T: FloatCore>(values: &[T]) -> T {
    values.iter().fold(T::infinity(), |least, &x| least.min(x))
  }
  let values = [2.5, -0.5, 7.0].map(f16::from_f64);
  assert!(least(&values) == f16::from_f64(-0.5));
  assert!(least::<f8e5m2>(&[]) == f8e5m2::INFINITY);
}
