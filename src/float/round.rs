//! Rounding results, unpacked operands, conversions between binary floating-point formats and
//! small-format decoding tables.

use core::num::FpCategory;

use super::{
  FloatExceptions,
  format::{Binary32, Binary64, Binary128, Encoding, Spec},
  word,
};
use crate::{FromFloatError, RoundingMode, aliases};

/// A value rounded into a format.
#[derive(Clone, Copy)]
pub(super) struct Packed<W> {
  /// The bits of the result, its sign included, canonical for an x87 format.
  pub(super) bits: W,
  /// Whether the value, rounded as if the exponent had no bound above, exceeds `MAX` in magnitude.
  pub(super) overflow: bool,
  /// Whether the result is not the value itself; an overflow's is not.
  pub(super) inexact: bool,
  /// Whether the result is inexact and tiny: the value, rounded as if the exponent had no bound
  /// below, is less than the smallest normal number in magnitude.
  pub(super) underflow: bool,
  /// Whether the operation is invalid.
  pub(super) invalid: bool,
  /// Whether it divides a number that is not zero by zero.
  pub(super) divide_by_zero: bool,
}

impl<W> Packed<W> {
  /// The exceptions that the operation raised.
  #[inline]
  pub(super) const fn exceptions(&self) -> FloatExceptions {
    FloatExceptions {
      invalid: self.invalid,
      divide_by_zero: self.divide_by_zero,
      overflow: self.overflow,
      underflow: self.underflow,
      inexact: self.inexact,
    }
  }
}

/// A number, an infinity or a NaN taken apart, whatever type it comes from.
#[derive(Clone, Copy)]
pub struct Unpacked {
  /// The floating-point category of the value.
  pub(crate) category: FpCategory,
  /// Whether the sign bit is set; `false` for an unsupported `X87` encoding.
  pub(crate) negative: bool,
  /// For a nonzero number, the exponent of the lowest bit of `significand`; zero otherwise.
  pub(crate) exponent: i32,
  /// For a nonzero number, its significand. For a NaN, its payload without the quiet bit, moved to
  /// the top of the word. Zero otherwise.
  pub(crate) significand: u128,
  /// Whether the magnitude is above `significand * 2^exponent`, by less than one unit of its
  /// lowest bit.
  pub(crate) sticky: bool,
  /// Whether it is a signaling NaN, or an unsupported encoding, which makes a conversion invalid.
  pub(crate) signaling: bool,
}

/// What a conversion into a target format found about the source value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
  /// The source is a value of the target, or an infinity or a NaN that the target has too.
  Exact,
  /// The source was rounded without overflowing.
  Inexact,
  /// The rounded value exceeded the finite range of the target.
  Overflow,
  /// The source is an infinity, and the target encoding has none.
  Infinite,
  /// The source is a NaN, and the target encoding has none.
  Nan,
}

/// The bits and outcome of converting an [`Unpacked`] value into a target format.
#[derive(Clone, Copy)]
pub(super) struct Converted {
  /// The bits of the result of `round_from_*`.
  pub(super) bits: u128,
  /// Whether the conversion was exact, rounded, overflowed, or hit a missing special value.
  pub(super) outcome: Outcome,
  /// Whether the conversion underflowed: see [`Packed`].
  pub(super) underflow: bool,
}

/// The exceptions that the conversion of `source` into `converted` raised.
pub(super) const fn exceptions(source: &Unpacked, converted: &Converted) -> FloatExceptions {
  let mut raised = FloatExceptions::NONE;
  raised.invalid = source.signaling;
  match converted.outcome {
    Outcome::Exact => {}
    Outcome::Inexact => {
      raised.inexact = true;
      raised.underflow = converted.underflow;
    }
    Outcome::Overflow => {
      raised.inexact = true;
      raised.overflow = true;
    }
    // The target has no value for the source.
    Outcome::Infinite | Outcome::Nan => raised.invalid = true,
  }
  raised
}

/// The top 32 bits of a significand, the exponent of the lowest of them, and whether anything of
/// the value lies below them.
#[inline]
const fn narrow(significand: u128, exponent: i32, sticky: bool) -> (u32, i32, bool) {
  let length = u128::BITS - significand.leading_zeros();
  if length <= u32::BITS {
    return (significand as u32, exponent, sticky);
  }
  let dropped = length - u32::BITS;
  let below = significand & ((1u128 << dropped) - 1);
  (
    (significand >> dropped) as u32,
    exponent + dropped as i32,
    sticky || below != 0,
  )
}

/// Rounds a nonzero finite `source` once into `T` with `mode`.
#[inline]
const fn round_finite<T: Spec>(source: Unpacked, mode: RoundingMode) -> Converted {
  let (bits, overflow, inexact, underflow) = if T::BITS <= u32::BITS {
    let (significand, exponent, sticky) =
      narrow(source.significand, source.exponent, source.sticky);
    let packed = word::small::round_pack::<T>(source.negative, exponent, significand, sticky, mode);
    (
      packed.bits as u128,
      packed.overflow,
      packed.inexact,
      packed.underflow,
    )
  } else {
    let packed = word::wide::round_pack::<T>(
      source.negative,
      source.exponent,
      source.significand,
      source.sticky,
      mode,
    );
    (
      packed.bits,
      packed.overflow,
      packed.inexact,
      packed.underflow,
    )
  };
  let outcome = if overflow {
    Outcome::Overflow
  } else if inexact {
    Outcome::Inexact
  } else {
    Outcome::Exact
  };
  Converted {
    bits,
    outcome,
    underflow,
  }
}

/// Converts `source` into `T`, rounded once with `mode`.
#[inline]
pub(super) const fn convert<T: Spec>(source: Unpacked, mode: RoundingMode) -> Converted {
  let sign = if source.negative {
    word::neg_zero::<T>()
  } else {
    0
  };
  let (bits, outcome) = match source.category {
    FpCategory::Zero => (sign, Outcome::Exact),
    FpCategory::Nan => match T::ENCODING {
      Encoding::Ieee | Encoding::X87 => (
        sign | word::nan::<T>() | (source.significand >> (u128::BITS - T::QUIET_BIT)),
        Outcome::Exact,
      ),
      Encoding::NanOnly => (sign | word::nan::<T>(), Outcome::Exact),
      // A NaN has no sign to give to a zero.
      Encoding::FiniteOnly => (0, Outcome::Nan),
    },
    FpCategory::Infinite => match T::ENCODING {
      Encoding::Ieee | Encoding::X87 => (sign | word::infinity::<T>(), Outcome::Exact),
      Encoding::NanOnly => (sign | word::nan::<T>(), Outcome::Infinite),
      Encoding::FiniteOnly => (sign | word::max::<T>(), Outcome::Infinite),
    },
    FpCategory::Subnormal | FpCategory::Normal => return round_finite::<T>(source, mode),
  };
  Converted {
    bits,
    outcome,
    underflow: false,
  }
}

/// Unpacks the low `F::BITS` bits of `bits` as an encoding of `F`.
#[inline]
pub(super) const fn unpack<F: Spec>(bits: u128) -> Unpacked {
  if F::BITS <= u32::BITS {
    word::small::unpack::<F>(bits as u32)
  } else {
    word::wide::unpack::<F>(bits)
  }
}

/// Unpacks an `f32`.
#[inline]
pub(super) const fn of_f32(value: f32) -> Unpacked {
  unpack::<Binary32>(value.to_bits() as u128)
}

/// Unpacks an `f64`.
#[inline]
pub(super) const fn of_f64(value: f64) -> Unpacked {
  unpack::<Binary64>(value.to_bits() as u128)
}

/// Unpacks an [`aliases::f128`].
#[inline]
pub(super) const fn of_f128(value: aliases::f128) -> Unpacked {
  unpack::<Binary128>(value.repr)
}

/// Converts a [`Converted`] result for `T` into its saturating form, replacing any overflow or
/// infinity with `±MAX` of the same sign.
#[inline]
pub(super) const fn saturate<T: Spec>(converted: Converted) -> u128 {
  let sign_bit = word::neg_zero::<T>();
  let saturate = match converted.outcome {
    Outcome::Overflow | Outcome::Infinite => true,
    Outcome::Exact => match T::ENCODING {
      Encoding::Ieee | Encoding::X87 => (converted.bits & !sign_bit) == word::infinity::<T>(),
      Encoding::NanOnly | Encoding::FiniteOnly => false,
    },
    Outcome::Inexact | Outcome::Nan => false,
  };
  if saturate {
    (converted.bits & sign_bit) | word::max::<T>()
  } else {
    converted.bits
  }
}

/// Converts a [`Converted`] result into its checked form, returning `None` on overflow or a
/// special value that the target format lacks.
#[inline]
pub(super) const fn checked(converted: Converted) -> Option<u128> {
  match converted.outcome {
    Outcome::Exact | Outcome::Inexact => Some(converted.bits),
    Outcome::Overflow | Outcome::Infinite | Outcome::Nan => None,
  }
}

/// Converts `source` into `T` only if `T` holds it exactly.
#[inline]
pub(super) const fn exact<T: Spec>(source: Unpacked) -> Result<u128, FromFloatError> {
  let converted = convert::<T>(source, RoundingMode::Up);
  match converted.outcome {
    Outcome::Exact => Ok(converted.bits),
    Outcome::Inexact => Err(FromFloatError::Inexact),
    Outcome::Overflow => Err(if source.negative {
      FromFloatError::NegOverflow
    } else {
      FromFloatError::PosOverflow
    }),
    Outcome::Infinite => Err(FromFloatError::Infinite),
    Outcome::Nan => Err(FromFloatError::Nan),
  }
}

/// The bits of the `f32` of each encoding of `F`, indexed by the raw encoding.
pub(super) const fn decode_table<F: Spec, const N: usize>() -> [u32; N] {
  let mut table = [0; N];
  let mut index = 0;
  while index < N {
    let value = unpack::<F>(index as u128);
    table[index] = convert::<Binary32>(value, RoundingMode::HalfEven).bits as u32;
    index += 1;
  }
  table
}

/// The bits of the `f32` that `bits` of `F` converts into under `mode`.
#[inline]
pub(super) const fn to_binary32<F: Spec>(bits: u128, mode: RoundingMode) -> u32 {
  if !F::DECODE.is_empty() {
    // Every value of these formats is an `f32`, so no mode changes an entry.
    F::DECODE[bits as usize & F::DECODE.len().saturating_sub(1)]
  } else {
    convert::<Binary32>(unpack::<F>(bits), mode).bits as u32
  }
}
