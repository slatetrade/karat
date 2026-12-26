//! Bit patterns of the value constants of each binary floating-point format, computed once as
//! `u128` words, and the kernels on the bits: classification, sign, order, rounding, unpacking,
//! arithmetic, fused multiplication and addition, division, remainders, square root, powers of
//! two, integral rounding, neighbors and the shortest decimal digits, in a `u32` family for the
//! formats of up to 32 bits and a `u128` family for the wider ones.

use super::format::{Encoding, Spec};

/// The sign bit of `F`, at index `BITS - 1`.
#[inline(always)]
const fn sign_bit<F: Spec>() -> u128 {
  1u128 << (F::BITS - 1)
}

/// The all-ones biased exponent of `F`, `2^EXPONENT_BITS - 1`.
#[inline(always)]
const fn xmax<F: Spec>() -> u128 {
  (1u128 << F::EXPONENT_BITS) - 1
}

/// The mask of `F`'s significand field, `2^SIGNIFICAND_BITS - 1`.
#[inline(always)]
const fn significand_mask<F: Spec>() -> u128 {
  u128::MAX >> (128 - F::SIGNIFICAND_BITS)
}

/// The explicit integer bit of a normal `X87` number, `1 << (SIGNIFICAND_BITS - 1)`, or `0` for
/// encodings with an implicit leading bit.
#[inline(always)]
const fn explicit_bit<F: Spec>() -> u128 {
  match F::ENCODING {
    Encoding::X87 => 1u128 << (F::SIGNIFICAND_BITS - 1),
    Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => 0,
  }
}

/// `+0`.
pub(super) const fn zero<F: Spec>() -> u128 {
  0
}

/// `-0`.
pub(super) const fn neg_zero<F: Spec>() -> u128 {
  sign_bit::<F>()
}

/// `+1`.
pub(super) const fn one<F: Spec>() -> u128 {
  ((F::BIAS as u128) << F::SIGNIFICAND_BITS) | explicit_bit::<F>()
}

/// `-1`.
pub(super) const fn neg_one<F: Spec>() -> u128 {
  sign_bit::<F>() | one::<F>()
}

/// The largest finite value.
pub(super) const fn max<F: Spec>() -> u128 {
  let mask = significand_mask::<F>();
  match F::ENCODING {
    Encoding::Ieee | Encoding::X87 => ((xmax::<F>() - 1) << F::SIGNIFICAND_BITS) | mask,
    Encoding::NanOnly => (xmax::<F>() << F::SIGNIFICAND_BITS) | (mask - 1),
    Encoding::FiniteOnly => (xmax::<F>() << F::SIGNIFICAND_BITS) | mask,
  }
}

/// The smallest finite value, `-MAX`.
pub(super) const fn min<F: Spec>() -> u128 {
  sign_bit::<F>() | max::<F>()
}

/// The smallest positive normal value.
pub(super) const fn min_positive<F: Spec>() -> u128 {
  (1u128 << F::SIGNIFICAND_BITS) | explicit_bit::<F>()
}

/// The smallest positive value, a subnormal.
pub(super) const fn min_positive_subnormal<F: Spec>() -> u128 {
  1
}

/// The largest subnormal value.
pub(super) const fn max_subnormal<F: Spec>() -> u128 {
  match F::ENCODING {
    Encoding::X87 => u128::MAX >> (128 - (F::SIGNIFICAND_BITS - 1)),
    Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => significand_mask::<F>(),
  }
}

/// Machine epsilon, `2^(1 - PRECISION)`.
pub(super) const fn epsilon<F: Spec>() -> u128 {
  let k = 1 - F::PRECISION as i32;
  let b = k + F::BIAS;
  if b >= 1 {
    ((b as u128) << F::SIGNIFICAND_BITS) | explicit_bit::<F>()
  } else {
    1u128 << (k - F::EMIN + F::PRECISION as i32 - 1) as u32
  }
}

/// The default quiet NaN: positive, quiet, with a zero payload.
pub(super) const fn nan<F: Spec>() -> u128 {
  match F::ENCODING {
    Encoding::Ieee => (xmax::<F>() << F::SIGNIFICAND_BITS) | (1u128 << (F::SIGNIFICAND_BITS - 1)),
    Encoding::X87 => {
      (xmax::<F>() << F::SIGNIFICAND_BITS) | explicit_bit::<F>() | (1u128 << F::QUIET_BIT)
    }
    Encoding::NanOnly => (xmax::<F>() << F::SIGNIFICAND_BITS) | significand_mask::<F>(),
    Encoding::FiniteOnly => panic!("the encoding has no NaN"),
  }
}

/// Positive infinity.
pub(super) const fn infinity<F: Spec>() -> u128 {
  match F::ENCODING {
    Encoding::Ieee => xmax::<F>() << F::SIGNIFICAND_BITS,
    Encoding::X87 => (xmax::<F>() << F::SIGNIFICAND_BITS) | explicit_bit::<F>(),
    Encoding::NanOnly | Encoding::FiniteOnly => panic!("the encoding has no infinity"),
  }
}

/// Negative infinity.
pub(super) const fn neg_infinity<F: Spec>() -> u128 {
  sign_bit::<F>() | infinity::<F>()
}

macro_rules! kernels {
  ($family:ident, $word:ident) => {
    #[doc = concat!("The kernels on the bits of a format, in a `", stringify!($word), "`.")]
    pub(super) mod $family {
      use core::{cmp::Ordering, num::FpCategory};

      use super::super::{
        FloatClass, division,
        format::{Encoding, Spec},
        power,
        round::{Packed, Unpacked},
      };
      use crate::{RoundingMode, rounding};

      #[inline(always)]
      const fn sign_bit<F: Spec>() -> $word {
        (1 as $word) << (F::BITS - 1)
      }

      #[inline(always)]
      const fn signed<F: Spec>(negative: bool, magnitude: $word) -> $word {
        if negative {
          magnitude | sign_bit::<F>()
        } else {
          magnitude
        }
      }

      #[inline(always)]
      const fn magnitude<F: Spec>(bits: $word) -> $word {
        bits & (sign_bit::<F>() - 1)
      }

      #[inline(always)]
      const fn xmax<F: Spec>() -> $word {
        ((1 as $word) << F::EXPONENT_BITS) - 1
      }

      #[inline(always)]
      const fn sig_mask<F: Spec>() -> $word {
        <$word>::MAX >> (<$word>::BITS - F::SIGNIFICAND_BITS)
      }

      #[inline(always)]
      const fn inf_mag<F: Spec>() -> $word {
        xmax::<F>() << F::SIGNIFICAND_BITS
      }

      #[inline(always)]
      const fn min_normal_mag<F: Spec>() -> $word {
        (1 as $word) << F::SIGNIFICAND_BITS
      }

      #[inline(always)]
      const fn j_mask<F: Spec>() -> $word {
        (1 as $word) << (F::SIGNIFICAND_BITS - 1)
      }

      #[inline(always)]
      const fn quiet_mask<F: Spec>() -> $word {
        (1 as $word) << F::QUIET_BIT
      }

      #[inline(always)]
      const fn is_unsupported<F: Spec>(bits: $word) -> bool {
        match F::ENCODING {
          Encoding::X87 => {
            let x = magnitude::<F>(bits) >> F::SIGNIFICAND_BITS;
            x != 0 && (bits & j_mask::<F>()) == 0
          }
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => false,
        }
      }

      #[inline(always)]
      const fn quiet<F: Spec>(bits: $word) -> $word {
        match F::ENCODING {
          Encoding::Ieee | Encoding::X87 => bits | quiet_mask::<F>(),
          Encoding::NanOnly | Encoding::FiniteOnly => bits,
        }
      }

      #[inline(always)]
      const fn default_nan<F: Spec>() -> $word {
        super::nan::<F>() as $word
      }

      #[inline(always)]
      const fn is_pseudo_denormal<F: Spec>(bits: $word) -> bool {
        match F::ENCODING {
          Encoding::X87 => {
            let m = magnitude::<F>(bits);
            m < min_normal_mag::<F>() && (m & j_mask::<F>()) != 0
          }
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => false,
        }
      }

      #[inline(always)]
      const fn value_key<F: Spec>(bits: $word) -> $word {
        let s = sign_bit::<F>();
        let m = bits & (s - 1);
        let mp = if is_pseudo_denormal::<F>(bits) {
          m | min_normal_mag::<F>()
        } else {
          m
        };
        if (bits & s) == 0 {
          s | mp
        } else {
          (s - 1) - mp
        }
      }

      #[inline(always)]
      const fn total_key<F: Spec>(bits: $word) -> $word {
        let s = sign_bit::<F>();
        let m = bits & (s - 1);
        match F::ENCODING {
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => {
            if (bits & s) == 0 {
              s | m
            } else {
              (s - 1) - m
            }
          }
          Encoding::X87 => {
            let k = if is_nan::<F>(bits) {
              ((1 as $word) << F::BITS) | m
            } else if is_pseudo_denormal::<F>(bits) {
              let mp = m | min_normal_mag::<F>();
              (mp << 1) | 1
            } else {
              m << 1
            };
            let top = (1 as $word) << (F::BITS + 1);
            if (bits & s) == 0 {
              top | k
            } else {
              (top - 1) - k
            }
          }
        }
      }

      #[inline(always)]
      const fn cmp_words(a: $word, b: $word) -> Ordering {
        if a < b {
          Ordering::Less
        } else if a > b {
          Ordering::Greater
        } else {
          Ordering::Equal
        }
      }

      #[inline]
      pub(in crate::float) const fn is_sign_negative<F: Spec>(bits: $word) -> bool {
        (bits & sign_bit::<F>()) != 0
      }

      #[inline]
      pub(in crate::float) const fn is_sign_positive<F: Spec>(bits: $word) -> bool {
        (bits & sign_bit::<F>()) == 0
      }

      #[inline]
      pub(in crate::float) const fn is_nan<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => m > inf_mag::<F>(),
          Encoding::NanOnly => m == sign_bit::<F>() - 1,
          Encoding::FiniteOnly => false,
          Encoding::X87 => {
            let x = m >> F::SIGNIFICAND_BITS;
            let jm = j_mask::<F>();
            let t = bits & sig_mask::<F>();
            let j = (t & jm) != 0;
            let fr = t & (jm - 1);
            if x == 0 {
              false
            } else if !j {
              true
            } else {
              x == xmax::<F>() && fr != 0
            }
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn is_signaling_nan<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => m > inf_mag::<F>() && (bits & quiet_mask::<F>()) == 0,
          Encoding::NanOnly | Encoding::FiniteOnly => false,
          Encoding::X87 => {
            let x = m >> F::SIGNIFICAND_BITS;
            let jm = j_mask::<F>();
            let t = bits & sig_mask::<F>();
            let j = (t & jm) != 0;
            let fr = t & (jm - 1);
            if x == 0 {
              false
            } else if !j {
              true
            } else {
              x == xmax::<F>() && fr != 0 && (bits & quiet_mask::<F>()) == 0
            }
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn is_infinite<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => m == inf_mag::<F>(),
          Encoding::NanOnly | Encoding::FiniteOnly => false,
          Encoding::X87 => m == (inf_mag::<F>() | j_mask::<F>()),
        }
      }

      #[inline]
      pub(in crate::float) const fn is_finite<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => m < inf_mag::<F>(),
          Encoding::NanOnly => m < sign_bit::<F>() - 1,
          Encoding::FiniteOnly => true,
          Encoding::X87 => {
            let x = m >> F::SIGNIFICAND_BITS;
            x == 0 || (x < xmax::<F>() && (bits & j_mask::<F>()) != 0)
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn is_zero<F: Spec>(bits: $word) -> bool {
        magnitude::<F>(bits) == 0
      }

      #[inline]
      pub(in crate::float) const fn is_subnormal<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => {
            m != 0 && m < min_normal_mag::<F>()
          }
          Encoding::X87 => m != 0 && m < j_mask::<F>(),
        }
      }

      #[inline]
      pub(in crate::float) const fn is_normal<F: Spec>(bits: $word) -> bool {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => m >= min_normal_mag::<F>() && m < inf_mag::<F>(),
          Encoding::NanOnly => m >= min_normal_mag::<F>() && m < sign_bit::<F>() - 1,
          Encoding::FiniteOnly => m >= min_normal_mag::<F>(),
          Encoding::X87 => {
            let x = m >> F::SIGNIFICAND_BITS;
            x < xmax::<F>() && (bits & j_mask::<F>()) != 0
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn is_canonical<F: Spec>(bits: $word) -> bool {
        match F::ENCODING {
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => true,
          Encoding::X87 => {
            let x = magnitude::<F>(bits) >> F::SIGNIFICAND_BITS;
            let j = (bits & j_mask::<F>()) != 0;
            (x == 0) != j
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn classify<F: Spec>(bits: $word) -> FpCategory {
        let m = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee => {
            let i = inf_mag::<F>();
            if m == 0 {
              FpCategory::Zero
            } else if m < min_normal_mag::<F>() {
              FpCategory::Subnormal
            } else if m < i {
              FpCategory::Normal
            } else if m == i {
              FpCategory::Infinite
            } else {
              FpCategory::Nan
            }
          }
          Encoding::NanOnly => {
            if m == 0 {
              FpCategory::Zero
            } else if m < min_normal_mag::<F>() {
              FpCategory::Subnormal
            } else if m == sign_bit::<F>() - 1 {
              FpCategory::Nan
            } else {
              FpCategory::Normal
            }
          }
          Encoding::FiniteOnly => {
            if m == 0 {
              FpCategory::Zero
            } else if m < min_normal_mag::<F>() {
              FpCategory::Subnormal
            } else {
              FpCategory::Normal
            }
          }
          Encoding::X87 => {
            let x = m >> F::SIGNIFICAND_BITS;
            let jm = j_mask::<F>();
            let t = bits & sig_mask::<F>();
            let j = (t & jm) != 0;
            let fr = t & (jm - 1);
            if x == 0 {
              if j {
                FpCategory::Normal
              } else if fr == 0 {
                FpCategory::Zero
              } else {
                FpCategory::Subnormal
              }
            } else if !j {
              FpCategory::Nan
            } else if x < xmax::<F>() {
              FpCategory::Normal
            } else if fr == 0 {
              FpCategory::Infinite
            } else {
              FpCategory::Nan
            }
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn class<F: Spec>(bits: $word) -> FloatClass {
        let neg = is_sign_negative::<F>(bits);
        match classify::<F>(bits) {
          FpCategory::Nan => {
            if is_signaling_nan::<F>(bits) {
              FloatClass::SignalingNan
            } else {
              FloatClass::QuietNan
            }
          }
          FpCategory::Infinite => {
            if neg {
              FloatClass::NegativeInfinity
            } else {
              FloatClass::PositiveInfinity
            }
          }
          FpCategory::Normal => {
            if neg {
              FloatClass::NegativeNormal
            } else {
              FloatClass::PositiveNormal
            }
          }
          FpCategory::Subnormal => {
            if neg {
              FloatClass::NegativeSubnormal
            } else {
              FloatClass::PositiveSubnormal
            }
          }
          FpCategory::Zero => {
            if neg {
              FloatClass::NegativeZero
            } else {
              FloatClass::PositiveZero
            }
          }
        }
      }

      #[inline]
      pub(in crate::float) const fn abs<F: Spec>(bits: $word) -> $word {
        bits & !sign_bit::<F>()
      }

      #[inline]
      pub(in crate::float) const fn neg<F: Spec>(bits: $word) -> $word {
        bits ^ sign_bit::<F>()
      }

      #[inline]
      pub(in crate::float) const fn copysign<F: Spec>(bits: $word, sign: $word) -> $word {
        (bits & !sign_bit::<F>()) | (sign & sign_bit::<F>())
      }

      #[inline]
      pub(in crate::float) const fn signum<F: Spec>(bits: $word) -> $word {
        if is_unsupported::<F>(bits) {
          return default_nan::<F>();
        }
        if is_nan::<F>(bits) {
          return quiet::<F>(bits);
        }
        (bits & sign_bit::<F>()) | (super::one::<F>() as $word)
      }

      #[inline]
      pub(in crate::float) const fn eq<F: Spec>(a: $word, b: $word) -> bool {
        if is_nan::<F>(a) || is_nan::<F>(b) {
          return false;
        }
        if is_zero::<F>(a) && is_zero::<F>(b) {
          return true;
        }
        value_key::<F>(a) == value_key::<F>(b)
      }

      #[inline]
      pub(in crate::float) const fn partial_cmp<F: Spec>(a: $word, b: $word) -> Option<Ordering> {
        if is_nan::<F>(a) || is_nan::<F>(b) {
          return None;
        }
        if is_zero::<F>(a) && is_zero::<F>(b) {
          return Some(Ordering::Equal);
        }
        Some(cmp_words(value_key::<F>(a), value_key::<F>(b)))
      }

      #[inline]
      pub(in crate::float) const fn total_cmp<F: Spec>(a: $word, b: $word) -> Ordering {
        cmp_words(total_key::<F>(a), total_key::<F>(b))
      }

      #[inline]
      pub(in crate::float) const fn max<F: Spec>(a: $word, b: $word) -> $word {
        let a_nan = is_nan::<F>(a);
        let b_nan = is_nan::<F>(b);
        if a_nan && b_nan {
          // An unsupported encoding has no payload to keep.
          if is_unsupported::<F>(a) || is_unsupported::<F>(b) {
            return default_nan::<F>();
          }
          return quiet::<F>(a);
        }
        if a_nan {
          return b;
        }
        if b_nan {
          return a;
        }
        if value_key::<F>(b) > value_key::<F>(a) {
          b
        } else {
          a
        }
      }

      #[inline]
      pub(in crate::float) const fn min<F: Spec>(a: $word, b: $word) -> $word {
        let a_nan = is_nan::<F>(a);
        let b_nan = is_nan::<F>(b);
        if a_nan && b_nan {
          // An unsupported encoding has no payload to keep.
          if is_unsupported::<F>(a) || is_unsupported::<F>(b) {
            return default_nan::<F>();
          }
          return quiet::<F>(a);
        }
        if a_nan {
          return b;
        }
        if b_nan {
          return a;
        }
        if value_key::<F>(b) < value_key::<F>(a) {
          b
        } else {
          a
        }
      }

      /// The result of an operation on `a` and `b` if one of them is a NaN: the default NaN if
      /// either is unsupported, and otherwise the first NaN, quieted. The operation is invalid if
      /// either is signaling, as an unsupported one is.
      #[inline(always)]
      pub(in crate::float) const fn propagate<F: Spec>(
        a: $word,
        b: $word,
      ) -> Option<Packed<$word>> {
        let nan = if is_unsupported::<F>(a) || is_unsupported::<F>(b) {
          default_nan::<F>()
        } else if is_nan::<F>(a) {
          quiet::<F>(a)
        } else if is_nan::<F>(b) {
          quiet::<F>(b)
        } else {
          return None;
        };
        Some(Packed {
          invalid: is_signaling_nan::<F>(a) || is_signaling_nan::<F>(b),
          ..unrounded(nan)
        })
      }

      /// The result of an invalid operation.
      #[inline(always)]
      const fn invalid<F: Spec>() -> Packed<$word> {
        Packed {
          invalid: true,
          ..unrounded(default_nan::<F>())
        }
      }

      #[inline]
      pub(in crate::float) const fn maximum<F: Spec>(a: $word, b: $word) -> $word {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan.bits;
        }
        if value_key::<F>(b) > value_key::<F>(a) {
          b
        } else {
          a
        }
      }

      #[inline]
      pub(in crate::float) const fn minimum<F: Spec>(a: $word, b: $word) -> $word {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan.bits;
        }
        if value_key::<F>(b) < value_key::<F>(a) {
          b
        } else {
          a
        }
      }

      #[inline]
      pub(in crate::float) const fn clamp_bounds<F: Spec>(min: $word, max: $word) -> bool {
        match partial_cmp::<F>(min, max) {
          Some(Ordering::Less | Ordering::Equal) => true,
          Some(Ordering::Greater) | None => false,
        }
      }

      #[inline]
      pub(in crate::float) const fn clamp<F: Spec>(value: $word, min: $word, max: $word) -> $word {
        if is_unsupported::<F>(value) {
          return default_nan::<F>();
        }
        if is_nan::<F>(value) {
          return quiet::<F>(value);
        }
        match partial_cmp::<F>(value, max) {
          Some(Ordering::Greater) => max,
          _ => match partial_cmp::<F>(value, min) {
            Some(Ordering::Less) => min,
            _ => value,
          },
        }
      }

      /// The significand of a finite encoding, with its leading bit, and the exponent of its
      /// lowest bit: the magnitude is `significand * 2^exponent`. A zero has the significand zero.
      #[inline(always)]
      pub(in crate::float) const fn parts<F: Spec>(bits: $word) -> ($word, i32) {
        let field = magnitude::<F>(bits) >> F::SIGNIFICAND_BITS;
        let stored = bits & sig_mask::<F>();
        let significand = match F::ENCODING {
          Encoding::X87 => stored,
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => {
            if field == 0 {
              stored
            } else {
              stored | min_normal_mag::<F>()
            }
          }
        };
        // A subnormal number has the exponent of the smallest normal one.
        let biased = if field == 0 { 1 } else { field as i32 };
        (significand, biased - F::BIAS - (F::PRECISION as i32 - 1))
      }

      /// The NaN payload without the quiet bit, moved to the top of a `u128`, for a supported NaN
      /// of `Ieee` or `X87`, and zero otherwise.
      #[inline(always)]
      const fn payload<F: Spec>(bits: $word) -> u128 {
        match F::ENCODING {
          Encoding::Ieee | Encoding::X87 if !is_unsupported::<F>(bits) => {
            ((bits & (quiet_mask::<F>() - 1)) as u128) << (u128::BITS - F::QUIET_BIT)
          }
          Encoding::Ieee | Encoding::X87 | Encoding::NanOnly | Encoding::FiniteOnly => 0,
        }
      }

      /// Returns `(significand + t) / 2^shift` rounded to an integer in `mode`, where `t = 0` if
      /// `!sticky` and `0 < t < 1` otherwise, and whether the result is inexact. Requires
      /// `shift >= 1`.
      #[inline]
      pub(in crate::float) const fn shift_round(
        negative: bool,
        significand: $word,
        shift: u32,
        sticky: bool,
        mode: RoundingMode,
      ) -> ($word, bool) {
        let length = <$word>::BITS - significand.leading_zeros();
        let (quotient, exact, half) = if shift > length {
          // Below `2^length`, which is at most half of `2^shift`.
          (0, significand == 0 && !sticky, Ordering::Less)
        } else {
          let tie = (1 as $word) << (shift - 1);
          let rest = significand & (tie | (tie - 1));
          let half = if rest < tie {
            Ordering::Less
          } else if rest > tie || sticky {
            Ordering::Greater
          } else {
            Ordering::Equal
          };
          // Two shifts, because `shift` can be the width of the word.
          (
            (significand >> (shift - 1)) >> 1,
            rest == 0 && !sticky,
            half,
          )
        };
        let odd = quotient & 1 == 1;
        let away = rounding::increments(mode, negative, exact, half, odd, !odd);
        // `shift >= 1` leaves the top bit of the quotient clear, so one more does not overflow.
        (quotient + away as $word, !exact)
      }

      /// The result of an overflow in `mode` for a value of sign `negative`.
      #[inline]
      const fn overflow<F: Spec>(negative: bool, mode: RoundingMode) -> Packed<$word> {
        let away = match mode {
          RoundingMode::HalfEven
          | RoundingMode::HalfUp
          | RoundingMode::HalfDown
          | RoundingMode::Up => true,
          RoundingMode::Ceiling => !negative,
          RoundingMode::Floor => negative,
          RoundingMode::Down | RoundingMode::Up05 => false,
        };
        let pattern = match F::ENCODING {
          Encoding::Ieee | Encoding::X87 if away => super::infinity::<F>(),
          Encoding::NanOnly if away => super::nan::<F>(),
          _ => super::max::<F>(),
        };
        Packed {
          overflow: true,
          inexact: true,
          ..unrounded(signed::<F>(negative, pattern as $word))
        }
      }

      /// Rounds `(-1)^negative * (significand + t) * 2^exponent` once in `mode` and packs it into
      /// `F`, where `t = 0` if `!sticky` and `0 < t < 1` otherwise.
      ///
      /// Requires `significand != 0`, `length > F::PRECISION` whenever `sticky` is set, and
      /// `-2^30 <= exponent <= 2^30`.
      #[inline]
      pub(in crate::float) const fn round_pack<F: Spec>(
        negative: bool,
        exponent: i32,
        significand: $word,
        sticky: bool,
        mode: RoundingMode,
      ) -> Packed<$word> {
        debug_assert!(
          significand != 0,
          "the sign of a zero is the operation's to choose"
        );
        let length = <$word>::BITS - significand.leading_zeros();
        debug_assert!(
          !sticky || length > F::PRECISION,
          "too few bits above a sticky bit"
        );
        // The exponent of the leading bit.
        let top = exponent + length as i32 - 1;
        if top > F::EMAX {
          return overflow::<F>(negative, mode);
        }
        // The binade whose step the result has, and the bits below that step.
        let binade = if top < F::EMIN { F::EMIN } else { top };
        let dropped = binade - (F::PRECISION as i32 - 1) - exponent;
        let (rounded, inexact) = if dropped > 0 {
          shift_round(negative, significand, dropped.unsigned_abs(), sticky, mode)
        } else {
          (significand << dropped.unsigned_abs(), false)
        };
        let above = (binade - F::EMIN) as $word;
        let magnitude = match F::ENCODING {
          // The leading bit adds one to the exponent field, and a carry out of the significand
          // another.
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => {
            (above << F::SIGNIFICAND_BITS) + rounded
          }
          // The leading bit is stored, and a carry leaves it alone in the significand, one binade
          // up.
          Encoding::X87 => {
            let carry = (rounded >> (F::PRECISION - 1)) >> 1;
            let significand = rounded >> carry as u32;
            let leading = significand >> (F::PRECISION - 1);
            ((above + carry + leading) << F::SIGNIFICAND_BITS) | significand
          }
        };
        // The rounding carried the value past `MAX`.
        if magnitude > super::max::<F>() as $word {
          return overflow::<F>(negative, mode);
        }
        // Tiny after the rounding: the value, rounded to the precision alone, as if the exponent
        // had no bound below, is less than the smallest normal number. Only from the binade next
        // to that number can the rounding reach it.
        let underflow = inexact
          && top < F::EMIN
          && (top < F::EMIN - 1
            || length <= F::PRECISION
            || shift_round(negative, significand, length - F::PRECISION, sticky, mode).0
              < (1 as $word) << F::PRECISION);
        Packed {
          inexact,
          underflow,
          ..unrounded(signed::<F>(negative, magnitude))
        }
      }

      /// A result that needed no rounding.
      #[inline(always)]
      const fn unrounded(bits: $word) -> Packed<$word> {
        Packed {
          bits,
          overflow: false,
          inexact: false,
          underflow: false,
          invalid: false,
          divide_by_zero: false,
        }
      }

      /// `value / 2^shift` rounded to odd: the quotient, with its lowest bit set if a bit below it
      /// was.
      #[inline]
      const fn shift_right_odd(value: $word, shift: u32) -> $word {
        if shift >= $word::BITS {
          (value != 0) as $word
        } else {
          (value >> shift) | (value & (((1 as $word) << shift) - 1) != 0) as $word
        }
      }

      /// A finite number: its sign, its significand, and the exponent of the lowest bit of that.
      pub(in crate::float) type Number = (bool, $word, i32);

      /// The number that a finite encoding holds.
      #[inline(always)]
      const fn number<F: Spec>(bits: $word) -> Number {
        let (significand, exponent) = parts::<F>(bits);
        (is_sign_negative::<F>(bits), significand, exponent)
      }

      /// An exact sum of zero: two zeros of one sign keep it, and any other sum is `+0`, or `-0`
      /// under `Floor`.
      #[inline(always)]
      const fn zero_sum<F: Spec>(
        a_negative: bool,
        b_negative: bool,
        mode: RoundingMode,
      ) -> Packed<$word> {
        let negative = if a_negative == b_negative {
          a_negative
        } else {
          matches!(mode, RoundingMode::Floor)
        };
        unrounded(signed::<F>(negative, 0))
      }

      /// `x + y`, rounded once with `mode`. Requires significands whose sum fits the word, and a
      /// sum of at least `PRECISION + 2` bits wherever a bit of the one with the smaller exponent
      /// is shifted out.
      #[inline]
      const fn combine<F: Spec>(x: Number, y: Number, mode: RoundingMode) -> Packed<$word> {
        // `x` has the larger exponent.
        let (x, y) = if x.2 < y.2 { (y, x) } else { (x, y) };
        let small = shift_right_odd(y.1, x.2.abs_diff(y.2));
        let (negative, significand) = if x.0 == y.0 {
          (x.0, x.1 + small)
        } else if x.1 >= small {
          (x.0, x.1 - small)
        } else {
          // At most one bit was shifted, and it was zero.
          (y.0, small - x.1)
        };
        if significand == 0 {
          return zero_sum::<F>(x.0, y.0, mode);
        }
        round_pack::<F>(negative, x.2, significand, false, mode)
      }

      /// The exact product of two significands of the format in two words, the low one first.
      #[inline(always)]
      const fn exact_product<F: Spec>(a: $word, b: $word) -> ($word, $word) {
        if 2 * F::PRECISION <= $word::BITS {
          (a * b, 0)
        } else {
          crate::int::$word::carrying_mul_add(a, b, 0, 0)
        }
      }

      /// As `round_pack`, for a significand of two words that is not zero, the top bit of which is
      /// clear.
      #[inline]
      const fn round_pair<F: Spec>(
        negative: bool,
        exponent: i32,
        high: $word,
        low: $word,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if high == 0 {
          return round_pack::<F>(negative, exponent, low, false, mode);
        }
        // The top word of the significand, and a sticky bit for the bits below it.
        let free = high.leading_zeros();
        let dropped = $word::BITS - free;
        round_pack::<F>(
          negative,
          exponent + dropped as i32,
          (high << free) | (low >> dropped),
          low << free != 0,
          mode,
        )
      }

      /// `(a + b) * 2^scale`, or `(a - b) * 2^scale` if `subtract`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn sum<F: Spec>(
        a: $word,
        b: $word,
        subtract: bool,
        scale: i32,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan;
        }
        // A difference adds `-b`. A NaN keeps its sign, and has returned.
        let b = if subtract { neg::<F>(b) } else { b };
        let (a_negative, b_negative) = (is_sign_negative::<F>(a), is_sign_negative::<F>(b));
        if is_infinite::<F>(a) {
          return if is_infinite::<F>(b) && a_negative != b_negative {
            invalid::<F>()
          } else {
            unrounded(a)
          };
        }
        if is_infinite::<F>(b) {
          return unrounded(b);
        }
        // Three bits below the significands: a shift that cuts bits off then leaves enough above
        // them.
        let (x, y) = (number::<F>(a), number::<F>(b));
        combine::<F>(
          (x.0, x.1 << 3, x.2 - 3 + scale),
          (y.0, y.1 << 3, y.2 - 3 + scale),
          mode,
        )
      }

      #[inline]
      pub(in crate::float) const fn add<F: Spec>(a: $word, b: $word, mode: RoundingMode) -> $word {
        sum::<F>(a, b, false, 0, mode).bits
      }

      #[inline]
      pub(in crate::float) const fn sub<F: Spec>(a: $word, b: $word, mode: RoundingMode) -> $word {
        sum::<F>(a, b, true, 0, mode).bits
      }

      #[inline]
      pub(in crate::float) const fn midpoint<F: Spec>(a: $word, b: $word) -> $word {
        sum::<F>(a, b, false, -1, RoundingMode::HalfEven).bits
      }

      /// `a * b`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn product<F: Spec>(
        a: $word,
        b: $word,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan;
        }
        let negative = is_sign_negative::<F>(a) != is_sign_negative::<F>(b);
        let zero = is_zero::<F>(a) || is_zero::<F>(b);
        if is_infinite::<F>(a) || is_infinite::<F>(b) {
          return if zero {
            invalid::<F>()
          } else {
            unrounded(signed::<F>(negative, super::infinity::<F>() as $word))
          };
        }
        if zero {
          return unrounded(signed::<F>(negative, 0));
        }
        let (a, b) = (parts::<F>(a), parts::<F>(b));
        let (low, high) = exact_product::<F>(a.0, b.0);
        round_pair::<F>(negative, a.1 + b.1, high, low, mode)
      }

      #[inline]
      pub(in crate::float) const fn mul<F: Spec>(a: $word, b: $word, mode: RoundingMode) -> $word {
        product::<F>(a, b, mode).bits
      }

      /// `a * b + c` in one word. Requires finite numbers that are not zero, and
      /// `2 * PRECISION + 4 <= BITS`.
      #[inline]
      const fn fused_word<F: Spec>(
        a: Number,
        b: Number,
        c: Number,
        mode: RoundingMode,
      ) -> Packed<$word> {
        // Each leading bit goes to the third place from the top, or that of the product one below
        // it.
        let shift = a.1.leading_zeros() + b.1.leading_zeros() - ($word::BITS + 2);
        let up = c.1.leading_zeros() - 2;
        combine::<F>(
          (a.0 != b.0, (a.1 * b.1) << shift, a.2 + b.2 - shift as i32),
          (c.0, c.1 << up, c.2 - up as i32),
          mode,
        )
      }

      /// A finite number whose significand has two words: its sign, the high word, the low word,
      /// and the exponent of the lowest bit of the low word.
      type WideNumber = (bool, $word, $word, i32);

      /// `(high * 2^BITS + low) / 2^shift` rounded to odd, the high word first.
      #[inline]
      const fn shift_right_odd_pair(high: $word, low: $word, shift: u32) -> ($word, $word) {
        if shift >= $word::BITS {
          let low_lost = (low != 0) as $word;
          (0, shift_right_odd(high, shift - $word::BITS) | low_lost)
        } else {
          // An unbounded shift by the width gives zero, so a shift by zero needs no case of its
          // own.
          let up = $word::BITS - shift;
          let lost = (low.unbounded_shl(up) != 0) as $word;
          (
            high >> shift,
            high.unbounded_shl(up) | (low >> shift) | lost,
          )
        }
      }

      /// As `combine`, for numbers of two words, of which none is zero.
      #[inline]
      const fn combine_pair<F: Spec>(
        x: WideNumber,
        y: WideNumber,
        mode: RoundingMode,
      ) -> Packed<$word> {
        // `x` has the larger exponent.
        let (x, y) = if x.3 < y.3 { (y, x) } else { (x, y) };
        let (high, low) = shift_right_odd_pair(y.1, y.2, x.3.abs_diff(y.3));
        if x.0 == y.0 {
          let (low, carry) = x.2.overflowing_add(low);
          return round_pair::<F>(x.0, x.3, x.1 + high + carry as $word, low, mode);
        }
        let (negative, large, small) = if x.1 < high || (x.1 == high && x.2 < low) {
          (y.0, (high, low), (x.1, x.2))
        } else {
          (x.0, (x.1, x.2), (high, low))
        };
        let (low, borrow) = large.1.overflowing_sub(small.1);
        let high = large.0 - small.0 - borrow as $word;
        if high == 0 && low == 0 {
          return zero_sum::<F>(x.0, y.0, mode);
        }
        round_pair::<F>(negative, x.3, high, low, mode)
      }

      /// `a * b + c` in two words. Requires finite numbers that are not zero.
      #[inline]
      pub(in crate::float) const fn fused_pair<F: Spec>(
        a: Number,
        b: Number,
        c: Number,
        mode: RoundingMode,
      ) -> Packed<$word> {
        // As in `fused_word`, from the top of the high word.
        let shift = a.1.leading_zeros() + b.1.leading_zeros() - 2;
        let (low, high) = exact_product::<F>(a.1, b.1);
        let (high, low) = if shift >= $word::BITS {
          // The product has fewer bits than a word, so `high` is zero.
          (low << (shift - $word::BITS), 0)
        } else {
          (
            (high << shift) | (low >> ($word::BITS - shift)),
            low << shift,
          )
        };
        let up = c.1.leading_zeros() - 2;
        combine_pair::<F>(
          (a.0 != b.0, high, low, a.2 + b.2 - shift as i32),
          (c.0, c.1 << up, 0, c.2 - (up + $word::BITS) as i32),
          mode,
        )
      }

      /// `a * b + c`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn fused<F: Spec>(
        a: $word,
        b: $word,
        c: $word,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if !is_finite::<F>(a) || !is_finite::<F>(b) || is_zero::<F>(a) || is_zero::<F>(b) {
          // The product is a zero, an infinity or a NaN, which needs no rounding. The NaN of a
          // zero times an infinity comes before `c` in the sum, so it is the result whatever `c`
          // is.
          let product = product::<F>(a, b, mode);
          let sum = sum::<F>(product.bits, c, false, 0, mode);
          return Packed {
            invalid: product.invalid || sum.invalid,
            ..sum
          };
        }
        if !is_finite::<F>(c) {
          // The product is a number, as `a` is, and no number changes an infinite or a NaN `c`.
          return sum::<F>(a, c, false, 0, mode);
        }
        if is_zero::<F>(c) {
          // The product is not zero. Where it rounds to zero, it keeps its sign.
          return product::<F>(a, b, mode);
        }
        let (a, b, c) = (number::<F>(a), number::<F>(b), number::<F>(c));
        if 2 * F::PRECISION + 4 <= $word::BITS {
          fused_word::<F>(a, b, c, mode)
        } else {
          fused_pair::<F>(a, b, c, mode)
        }
      }

      #[inline]
      pub(in crate::float) const fn mul_add<F: Spec>(
        a: $word,
        b: $word,
        c: $word,
        mode: RoundingMode,
      ) -> $word {
        fused::<F>(a, b, c, mode).bits
      }

      /// The infinity with the sign `negative`, or the NaN that stands for it where the encoding
      /// has none.
      #[inline(always)]
      const fn unbounded<F: Spec>(negative: bool) -> $word {
        overflow::<F>(negative, RoundingMode::Up).bits
      }

      /// `a / b`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn quotient<F: Spec>(
        a: $word,
        b: $word,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan;
        }
        let negative = is_sign_negative::<F>(a) != is_sign_negative::<F>(b);
        if is_infinite::<F>(a) || is_zero::<F>(b) {
          let both = if is_infinite::<F>(a) {
            is_infinite::<F>(b)
          } else {
            is_zero::<F>(a)
          };
          return if both {
            invalid::<F>()
          } else {
            Packed {
              // An infinity over a zero is exact.
              divide_by_zero: !is_infinite::<F>(a),
              ..unrounded(unbounded::<F>(negative))
            }
          };
        }
        if is_zero::<F>(a) || is_infinite::<F>(b) {
          return unrounded(signed::<F>(negative, 0));
        }
        let (a, b) = (parts::<F>(a), parts::<F>(b));
        // As far as gives the quotient `PRECISION + 1` or `PRECISION + 2` bits.
        let shift = F::PRECISION + 1 + a.0.leading_zeros() - b.0.leading_zeros();
        let (quotient, rest) = division::$family::divide::<F>(a.0, b.0, shift);
        let exponent = a.1 - b.1 - shift as i32;
        round_pack::<F>(negative, exponent, quotient, rest != 0, mode)
      }

      #[inline]
      pub(in crate::float) const fn div<F: Spec>(a: $word, b: $word, mode: RoundingMode) -> $word {
        quotient::<F>(a, b, mode).bits
      }

      /// `a - n * b`, which is exact, for the integer `n` next to `a / b`: the one toward zero, or
      /// if `nearest` the nearest, the even one of two.
      #[inline]
      pub(in crate::float) const fn residue<F: Spec>(
        a: $word,
        b: $word,
        nearest: bool,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, b) {
          return nan;
        }
        if is_infinite::<F>(a) || is_zero::<F>(b) {
          return invalid::<F>();
        }
        let negative = is_sign_negative::<F>(a);
        let (x, y) = (parts::<F>(a), parts::<F>(b));
        let (negative, rest, exponent) = if is_infinite::<F>(b) || x.1 + 1 < y.1 {
          // `|a|` is below half of `|b|`.
          (negative, x.0, x.1)
        } else {
          let (rest, divisor, exponent, odd) = if x.1 < y.1 {
            // One binade apart: `|a|` is below `|b|`, whose significand doubles at the exponent of
            // `a`.
            (x.0, y.0 << 1, x.1, false)
          } else {
            let (n, rest) = division::$family::divide::<F>(x.0, y.0, (x.1 - y.1) as u32);
            (rest, y.0, y.1, n & 1 == 1)
          };
          let twice = rest << 1;
          if nearest && (twice > divisor || (twice == divisor && odd)) {
            (!negative, divisor - rest, exponent)
          } else {
            (negative, rest, exponent)
          }
        };
        if rest == 0 {
          return unrounded(signed::<F>(negative, 0));
        }
        // Below `2^PRECISION`, at an exponent of the format: nothing is rounded.
        round_pack::<F>(negative, exponent, rest, false, RoundingMode::Down)
      }

      #[inline]
      pub(in crate::float) const fn rem<F: Spec>(a: $word, b: $word) -> $word {
        residue::<F>(a, b, false).bits
      }

      #[inline]
      pub(in crate::float) const fn remainder<F: Spec>(a: $word, b: $word) -> $word {
        residue::<F>(a, b, true).bits
      }

      /// The integer `n` of `a = n * b + r` with `0 <= r < |b|`, rounded once to nearest, ties to
      /// even.
      #[inline]
      pub(in crate::float) const fn div_euclid<F: Spec>(a: $word, b: $word) -> $word {
        if !is_finite::<F>(a) || is_zero::<F>(a) || is_nan::<F>(b) || is_zero::<F>(b) {
          return quotient::<F>(a, b, RoundingMode::HalfEven).bits;
        }
        let negative = is_sign_negative::<F>(a) != is_sign_negative::<F>(b);
        let (x, y) = (parts::<F>(a), parts::<F>(b));
        if is_infinite::<F>(b) || x.1 < y.1 {
          // `0 < |a| < |b|`.
          let n = if is_sign_negative::<F>(a) {
            super::one::<F>() as $word
          } else {
            0
          };
          return signed::<F>(negative, n);
        }
        let apart = (x.1 - y.1) as u32;
        // The largest shift that keeps the quotient below `2^(BITS - 1)`. A quotient with that
        // shift has more bits than the precision.
        let most = $word::BITS - 2 + x.0.leading_zeros() - y.0.leading_zeros();
        let shift = if apart < most { apart } else { most };
        let above = apart - shift;
        let (quotient, rest) = division::$family::divide::<F>(x.0, y.0, shift);
        // The exact `|a / b|` is `(quotient + rest / |b|) * 2^above`. A negative `a` takes the
        // integer above it.
        let up = is_sign_negative::<F>(a) && rest != 0;
        let (n, gap) = if up {
          (quotient + 1, y.0 - rest)
        } else {
          (quotient, rest)
        };
        // `gap * 2^above < |b|`: no integer lies between `|a / b|` and `n * 2^above`, which is the
        // result.
        if gap <= (y.0 - 1).unbounded_shr(above) {
          if n == 0 {
            signed::<F>(negative, 0)
          } else {
            round_pack::<F>(negative, above as i32, n, false, RoundingMode::HalfEven).bits
          }
        } else {
          round_pack::<F>(
            negative,
            above as i32,
            quotient,
            true,
            RoundingMode::HalfEven,
          )
          .bits
        }
      }

      /// The remainder `r` of `a = n * b + r` with `0 <= r < |b|`, rounded once to nearest, ties
      /// to even.
      #[inline]
      pub(in crate::float) const fn rem_euclid<F: Spec>(a: $word, b: $word) -> $word {
        let rest = residue::<F>(a, b, false).bits;
        if is_zero::<F>(rest) || !is_sign_negative::<F>(rest) {
          return rest;
        }
        // `rest` is exact, so this rounds once. A NaN passes through the sum as it is.
        sum::<F>(rest, abs::<F>(b), false, 0, RoundingMode::HalfEven).bits
      }

      /// The square root of `a`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn root<F: Spec>(a: $word, mode: RoundingMode) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, a) {
          return nan;
        }
        if is_zero::<F>(a) {
          return unrounded(a);
        }
        if is_sign_negative::<F>(a) {
          return invalid::<F>();
        }
        if is_infinite::<F>(a) {
          return unrounded(a);
        }
        let (significand, exponent) = parts::<F>(a);
        // The leading bit at the top of the word, or one below it to make the exponent even. The
        // lowest bit is zero, so nothing is lost.
        let zeros = significand.leading_zeros();
        let (mut radicand, mut exponent) = (significand << zeros, exponent - zeros as i32);
        if exponent & 1 == 1 {
          radicand >>= 1;
          exponent += 1;
        }
        let (root, scale, inexact) = division::$family::root::<F>(radicand);
        round_pack::<F>(false, exponent / 2 - scale, root, inexact, mode)
      }

      #[inline]
      pub(in crate::float) const fn sqrt<F: Spec>(a: $word, mode: RoundingMode) -> $word {
        root::<F>(a, mode).bits
      }

      /// `a * 2^n`, rounded once with `mode`.
      #[inline]
      pub(in crate::float) const fn scale<F: Spec>(
        a: $word,
        n: i32,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, a) {
          return nan;
        }
        if is_zero::<F>(a) || is_infinite::<F>(a) {
          return unrounded(a);
        }
        // No format spans `2^16` binades: a larger `n` changes no result, and the sum stays in
        // `i32`.
        const MOST: i32 = 1 << 16;
        let n = if n > MOST {
          MOST
        } else if n < -MOST {
          -MOST
        } else {
          n
        };
        let (significand, exponent) = parts::<F>(a);
        round_pack::<F>(
          is_sign_negative::<F>(a),
          exponent + n,
          significand,
          false,
          mode,
        )
      }

      #[inline]
      pub(in crate::float) const fn scalbn<F: Spec>(a: $word, n: i32, mode: RoundingMode) -> $word {
        scale::<F>(a, n, mode).bits
      }

      /// The exponent of the leading bit of `a`, or `None` if `a` is zero, an infinity or a NaN.
      #[inline]
      pub(in crate::float) const fn ilogb<F: Spec>(a: $word) -> Option<i32> {
        if !is_finite::<F>(a) || is_zero::<F>(a) {
          return None;
        }
        let (significand, exponent) = parts::<F>(a);
        Some(exponent + ($word::BITS - 1 - significand.leading_zeros()) as i32)
      }

      /// Takes an encoding of `F` apart into its category, sign, exponent and significand or NaN
      /// payload. An unsupported `X87` encoding unpacks as a positive NaN with a zero payload.
      #[inline]
      pub(in crate::float) const fn unpack<F: Spec>(bits: $word) -> Unpacked {
        let category = classify::<F>(bits);
        let negative = is_sign_negative::<F>(bits) && !is_unsupported::<F>(bits);
        let (exponent, significand) = match category {
          FpCategory::Subnormal | FpCategory::Normal => {
            let (significand, exponent) = parts::<F>(bits);
            (exponent, significand as u128)
          }
          FpCategory::Nan => (0, payload::<F>(bits)),
          FpCategory::Zero | FpCategory::Infinite => (0, 0),
        };
        Unpacked {
          category,
          negative,
          exponent,
          significand,
          sticky: false,
          signaling: is_signaling_nan::<F>(bits),
        }
      }

      /// `a` rounded to an integer with `mode`.
      #[inline]
      pub(in crate::float) const fn integral<F: Spec>(
        a: $word,
        mode: RoundingMode,
      ) -> Packed<$word> {
        if let Some(nan) = propagate::<F>(a, a) {
          return nan;
        }
        if is_infinite::<F>(a) || is_zero::<F>(a) {
          return unrounded(a);
        }
        let (significand, exponent) = parts::<F>(a);
        if exponent >= 0 {
          return unrounded(a);
        }
        let negative = is_sign_negative::<F>(a);
        let (integer, inexact) =
          shift_round(negative, significand, exponent.unsigned_abs(), false, mode);
        if integer == 0 {
          return Packed {
            inexact,
            ..unrounded(signed::<F>(negative, 0))
          };
        }
        // Exact, but for an integer beyond `MAX`.
        let packed = round_pack::<F>(negative, 0, integer, false, mode);
        Packed {
          inexact: inexact || packed.inexact,
          ..packed
        }
      }

      /// Rounds `bits` to an integral value in `mode`.
      #[inline]
      pub(in crate::float) const fn round_to_integral<F: Spec>(
        bits: $word,
        mode: RoundingMode,
      ) -> $word {
        integral::<F>(bits, mode).bits
      }

      /// Returns the fractional part of `bits`, `bits - trunc(bits)`, exactly.
      #[inline]
      pub(in crate::float) const fn fract<F: Spec>(bits: $word) -> $word {
        if is_unsupported::<F>(bits) || is_infinite::<F>(bits) {
          return default_nan::<F>();
        }
        if is_nan::<F>(bits) {
          return quiet::<F>(bits);
        }
        let (significand, exponent) = parts::<F>(bits);
        if significand == 0 || exponent >= 0 {
          return 0;
        }
        let below = exponent.unsigned_abs();
        let rest = if below >= <$word>::BITS {
          significand
        } else {
          significand & (((1 as $word) << below) - 1)
        };
        if rest == 0 {
          return 0;
        }
        round_pack::<F>(
          is_sign_negative::<F>(bits),
          exponent,
          rest,
          false,
          RoundingMode::Down,
        )
        .bits
      }

      /// The count of canonical non-negative magnitudes below that of `bits`.
      #[inline(always)]
      const fn place<F: Spec>(bits: $word) -> $word {
        let mag = magnitude::<F>(bits);
        match F::ENCODING {
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => mag,
          Encoding::X87 => {
            let x = mag >> F::SIGNIFICAND_BITS;
            let s = bits & sig_mask::<F>();
            if x == 0 {
              s
            } else {
              ((x - 1) << (F::SIGNIFICAND_BITS - 1)) + s
            }
          }
        }
      }

      /// The canonical non-negative magnitude whose count of lesser canonical magnitudes is
      /// `place`.
      #[inline(always)]
      const fn at_place<F: Spec>(place: $word) -> $word {
        match F::ENCODING {
          Encoding::Ieee | Encoding::NanOnly | Encoding::FiniteOnly => place,
          Encoding::X87 => {
            let x = place >> (F::SIGNIFICAND_BITS - 1);
            if x == 0 {
              place
            } else {
              (x << F::SIGNIFICAND_BITS) | j_mask::<F>() | (place & (j_mask::<F>() - 1))
            }
          }
        }
      }

      /// Returns the least value of `F` above `bits` if `up`, or the greatest below it otherwise.
      #[inline]
      pub(in crate::float) const fn neighbor<F: Spec>(bits: $word, up: bool) -> $word {
        if is_unsupported::<F>(bits) {
          return default_nan::<F>();
        }
        if is_nan::<F>(bits) {
          return quiet::<F>(bits);
        }
        let k = place::<F>(bits);
        if k == 0 {
          return signed::<F>(!up, 1);
        }
        let negative = is_sign_negative::<F>(bits);
        if negative == up {
          signed::<F>(negative, at_place::<F>(k - 1))
        } else if is_infinite::<F>(bits)
          || (matches!(F::ENCODING, Encoding::FiniteOnly)
            && magnitude::<F>(bits) == super::max::<F>() as $word)
        {
          bits
        } else {
          signed::<F>(negative, at_place::<F>(k + 1))
        }
      }

      /// The shortest decimal of the nonzero number `bits`, whose sign it ignores: `(digits,
      /// exponent)`, the value `digits * 10^exponent`. Of the decimals that round to the number,
      /// ties to even, as if the exponent had no bound above, it is one with the fewest
      /// significant digits, among those the nearest, and of two equally near the larger. The
      /// digits can end in zeros.
      ///
      /// The algorithm is Schubfach, by Raffaello Giulietti.
      pub(in crate::float) const fn shortest<F: Spec>(bits: $word) -> ($word, i32) {
        let (significand, exponent) = parts::<F>(bits);
        debug_assert!(significand != 0, "zero has no shortest digits");
        // Below a power of two the numbers are half as far apart, but not below the smallest normal
        // one.
        let narrow = significand == (1 as $word) << (F::PRECISION - 1)
          && exponent > F::EMIN - (F::PRECISION as i32 - 1);
        // The width of the interval of the decimals that round to the number is at least
        // `10^scale` and less than `10^(scale + 1)`.
        let scale = if narrow {
          power::floor_log10_three_quarters_pow2(exponent)
        } else {
          power::floor_log10_pow2(exponent)
        };
        let five = power::$family::power(-scale);
        let shift = power::$family::BITS - 1 - (exponent - scale + power::floor_log2_pow5(-scale));
        // The ends of the interval and the number, in quarters of `10^scale`, rounded to odd. The
        // ends round to the number if its significand is even, and are moved inward if it is odd.
        let odd = significand & 1;
        let near = 4 * significand - 2 + narrow as $word;
        let low = power::$family::scale(near, &five, shift as u32) + odd;
        let value = power::$family::scale(4 * significand, &five, shift as u32);
        let high = power::$family::scale(4 * significand + 2, &five, shift as u32) - odd;
        let digits = value / 4;
        if digits >= 10 {
          // At most one multiple of `10^(scale + 1)` lies in the interval. If one does, no decimal
          // with fewer digits is another number.
          let tens = digits / 10;
          let (below, above) = (low <= 40 * tens, 40 * tens + 40 <= high);
          if below != above {
            return (tens + above as $word, scale + 1);
          }
        }
        // At least one multiple of `10^scale` does.
        let (below, above) = (low <= 4 * digits, 4 * digits + 4 <= high);
        let up = if below != above {
          above
        } else {
          value >= 4 * digits + 2
        };
        (digits + up as $word, scale)
      }
    }
  };
}

kernels!(small, u32);
kernels!(wide, u128);
