//! Bit patterns of the value constants of each binary floating-point format, computed once as
//! `u128` words.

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
