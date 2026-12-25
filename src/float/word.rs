//! Bit patterns of the value constants of each binary floating-point format, computed once as
//! `u128` words, and the kernels on the bits: classification, sign and order, in a `u32` family
//! for the formats of up to 32 bits and a `u128` family for the wider ones.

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
  ($family:ident, $word:ty) => {
    #[doc = concat!("The kernels on the bits of a format, in a `", stringify!($word), "`.")]
    pub(super) mod $family {
      use core::{cmp::Ordering, num::FpCategory};

      use super::super::{
        FloatClass,
        format::{Encoding, Spec},
      };

      #[inline(always)]
      const fn sign_bit<F: Spec>() -> $word {
        (1 as $word) << (F::BITS - 1)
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

      #[inline]
      pub(in crate::float) const fn maximum<F: Spec>(a: $word, b: $word) -> $word {
        if is_unsupported::<F>(a) || is_unsupported::<F>(b) {
          return default_nan::<F>();
        }
        if is_nan::<F>(a) {
          return quiet::<F>(a);
        }
        if is_nan::<F>(b) {
          return quiet::<F>(b);
        }
        if value_key::<F>(b) > value_key::<F>(a) {
          b
        } else {
          a
        }
      }

      #[inline]
      pub(in crate::float) const fn minimum<F: Spec>(a: $word, b: $word) -> $word {
        if is_unsupported::<F>(a) || is_unsupported::<F>(b) {
          return default_nan::<F>();
        }
        if is_nan::<F>(a) {
          return quiet::<F>(a);
        }
        if is_nan::<F>(b) {
          return quiet::<F>(b);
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
    }
  };
}

kernels!(small, u32);
kernels!(wide, u128);
