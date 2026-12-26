//! The mathematical functions of [`Float`](super::Float), each its exact value rounded once.
//!
//! A function reads the bits of its operands and gives a [`Value`], which knows no rounding mode,
//! and [`finish`] rounds that once, as the arithmetic rounds a sum. A *breakpoint* is a number of at
//! most `PRECISION + 1` bits, that is a value of the format or the middle of two: between two
//! neighboring ones no mode changes its result. So a function goes through these steps:
//!
//! 1. The special values: NaNs, infinities, zeros, and operands without a result.
//! 2. The cutoffs: operands whose result is closer to a breakpoint than an evaluation could tell,
//!    but on a side of it that the function itself tells.
//! 3. An evaluation in a few limbs, with a bound of its error. If no breakpoint is within the
//!    bound, the exact value rounds as the computed one does, in every mode.
//! 4. The exact cases: operands whose result is a breakpoint.
//! 5. The evaluation again, in more limbs.

use core::num::FpCategory;

use super::{
  format::Spec,
  round::{self, Unpacked},
  word,
};
use crate::{RoundingMode, maths};

pub use traits::FloatMaths;

pub(super) mod algebraic;
mod ladder;
pub(super) mod methods;
mod traits;

/// A number of `N` limbs.
type BigFloat<const N: usize> = maths::BigFloat<N, true>;

/// A number of `N` limbs with a bound of its error.
type Approx<const N: usize> = maths::Approx<N, true>;

/// What a function gives before its one rounding.
#[derive(Clone, Copy)]
pub(super) enum Value {
  /// No value: the default NaN.
  Invalid,
  /// An infinity from finite operands, negative if the flag is set.
  Pole(bool),
  /// A number, a zero, an infinity, or a NaN operand.
  Number(Unpacked),
}

/// The bits in `F` of `value`, rounded once with `mode`.
pub(super) const fn finish<F: Spec>(value: Value, mode: RoundingMode) -> u128 {
  let number = match value {
    Value::Invalid => special(FpCategory::Nan, false),
    Value::Pole(negative) => special(FpCategory::Infinite, negative),
    Value::Number(number) => number,
  };
  round::convert::<F>(number, mode).bits
}

/// A zero, an infinity, or a NaN without a payload.
const fn special(category: FpCategory, negative: bool) -> Unpacked {
  Unpacked {
    category,
    negative,
    exponent: 0,
    significand: 0,
    sticky: false,
    signaling: false,
  }
}

/// The number `(-1)^negative * significand * 2^exponent`, or one a little farther from zero if
/// `sticky`: by less than a unit of the lowest bit. `significand` is not zero, and has more than
/// `PRECISION` bits if `sticky`.
const fn number(negative: bool, significand: u128, exponent: i32, sticky: bool) -> Unpacked {
  Unpacked {
    category: FpCategory::Normal,
    negative,
    exponent,
    significand,
    sticky,
    signaling: false,
  }
}

/// A number right beside the breakpoint `(-1)^negative * significand * 2^exponent`: a little
/// farther from zero, or a little nearer. No mode asks how little.
pub(super) const fn beside(
  negative: bool,
  significand: u128,
  exponent: i32,
  farther: bool,
) -> Unpacked {
  let zeros = significand.leading_zeros();
  let top = significand << zeros;
  let below = if farther { top } else { top - 1 };
  number(negative, below, exponent - zeros as i32, true)
}

/// The exponent `e` of a number that is not zero, with `2^(e - 1) <= |x| < 2^e`, as a [`BigFloat`]
/// has it.
const fn bit_length(x: &Unpacked) -> i32 {
  x.exponent + (u128::BITS - x.significand.leading_zeros()) as i32
}

/// A finite operand that is not zero. `N` limbs hold all of its bits.
const fn operand<const N: usize>(x: &Unpacked) -> Approx<N> {
  let limbs = [x.significand as u64, (x.significand >> 64) as u64];
  Approx::exact(BigFloat::from_limbs_slice(
    &limbs,
    x.negative,
    N,
    x.exponent as i64,
  ))
}

/// What two operands give if one of them is a NaN, by the rule of the arithmetic: the default NaN if
/// either is unsupported, and otherwise the first NaN.
const fn nan<F: Spec>(x: u128, y: u128) -> Option<Value> {
  let (bits, signaling) = if F::BITS <= u32::BITS {
    match word::small::propagate::<F>(x as u32, y as u32) {
      Some(nan) => (nan.bits as u128, nan.invalid),
      None => return None,
    }
  } else {
    match word::wide::propagate::<F>(x, y) {
      Some(nan) => (nan.bits, nan.invalid),
      None => return None,
    }
  };
  Some(Value::Number(Unpacked {
    signaling,
    ..round::unpack::<F>(bits)
  }))
}
