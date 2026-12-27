//! The exceptions that the operations on floats raise: [`FloatExceptions`].

use core::ops::{BitOr, BitOrAssign};

/// The exceptions that an operation on floats raised, as IEEE 754 defines them in its section 7.
///
/// The status forms of [`Float`](crate::Float) return them with their result:
/// [`add_status`](crate::Float::add_status), [`div_status`](crate::Float::div_status) and the
/// others. Nothing keeps them between two operations; a computation collects them with
/// [`union`](Self::union) or `|`.
///
/// | Exception | Raised when |
/// |---|---|
/// | [`is_invalid`](Self::is_invalid) | the operation has no result (`∞ - ∞`, `0 * ∞` including in `mul_add` whatever the addend is, `0 / 0`, `∞ / ∞`, the remainder of an infinity or by a zero, the square root of a negative value other than `-0`, a mathematical function outside its domain, as the logarithm of -1 or the sine of an infinity), an operand is a signaling NaN (including an unsupported [`X87`](crate::X87) encoding, even beside a quiet NaN that comes first and is the result), or a conversion finds no value in the target (a NaN into [`FiniteOnly`](crate::FiniteOnly), an infinity into [`NanOnly`](crate::NanOnly) or [`FiniteOnly`](crate::FiniteOnly)) |
/// | [`is_divide_by_zero`](Self::is_divide_by_zero) | a nonzero finite number is divided by zero (not an infinity over zero, whose result is exact), or a mathematical function of finite operands has a pole, as the logarithm at zero |
/// | [`is_overflow`](Self::is_overflow) | the exact result, rounded as if the exponent had no bound above, exceeds `MAX` in magnitude, in every mode (including where the result is `MAX` itself, or the NaN of [`NanOnly`](crate::NanOnly)); inexact comes with it |
/// | [`is_underflow`](Self::is_underflow) | the result is inexact and tiny: the exact result, rounded to the precision as if the exponent had no bound below, is less than the smallest normal value in magnitude |
/// | [`is_inexact`](Self::is_inexact) | the result is not the exact one |
///
/// Underflow is decided after rounding, as x86 processors do: a value just below the smallest
/// normal one that rounds up to it, at the precision of the format, does not raise it. IEEE 754
/// leaves the choice to the implementation, and other processors decide before rounding.
///
/// ```
/// use karat::{FloatExceptions, RoundingMode, aliases::f16};
///
/// let (third, raised) = f16::ONE.div_status(&f16::from_f64(3.0), RoundingMode::HalfEven);
/// assert_eq!(third.to_bits(), 0x3555);
/// assert!(raised.is_inexact() && !raised.is_underflow());
///
/// // The exceptions of a computation, together.
/// let mut all = FloatExceptions::NONE;
/// let (large, raised) = f16::MAX.mul_status(&f16::from_f64(2.0), RoundingMode::Down);
/// all |= raised;
/// let (_, raised) = large.div_status(&f16::ZERO, RoundingMode::Down);
/// all |= raised;
/// assert!(large == f16::MAX); // and an overflow all the same
/// assert!(all.is_overflow() && all.is_inexact() && all.is_divide_by_zero() && !all.is_invalid());
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FloatExceptions {
  pub(super) invalid: bool,
  pub(super) divide_by_zero: bool,
  pub(super) overflow: bool,
  pub(super) underflow: bool,
  pub(super) inexact: bool,
}

impl FloatExceptions {
  /// No exception, as `default` gives it.
  ///
  /// For constant contexts.
  pub const NONE: Self = Self {
    invalid: false,
    divide_by_zero: false,
    overflow: false,
    underflow: false,
    inexact: false,
  };

  /// Returns `true` if an operation was invalid: it had no result, or an operand was a signaling
  /// NaN.
  #[must_use]
  #[inline]
  pub const fn is_invalid(&self) -> bool {
    self.invalid
  }

  /// Returns `true` if a number other than zero was divided by a zero, or a mathematical function
  /// had a pole.
  #[must_use]
  #[inline]
  pub const fn is_divide_by_zero(&self) -> bool {
    self.divide_by_zero
  }

  /// Returns `true` if a rounded result exceeded the largest finite value in magnitude, whatever
  /// the mode gave for it.
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    self.overflow
  }

  /// Returns `true` if an inexact result was tiny: rounded with an unbounded exponent, it is less
  /// than the smallest normal value in magnitude.
  ///
  /// Tininess is decided after rounding, as x86 processors do. IEEE 754 allows either, and others
  /// decide before it.
  #[must_use]
  #[inline]
  pub const fn is_underflow(&self) -> bool {
    self.underflow
  }

  /// Returns `true` if a result was not the exact one.
  ///
  /// An overflow is inexact too.
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    self.inexact
  }

  /// Returns `true` if nothing was raised.
  #[must_use]
  #[inline]
  pub const fn is_empty(&self) -> bool {
    !(self.invalid || self.divide_by_zero || self.overflow || self.underflow || self.inexact)
  }

  /// Returns the exceptions of `self` and of `other` together, as the status flags of IEEE 754
  /// collect them.
  #[must_use]
  #[inline]
  pub const fn union(&self, other: &Self) -> Self {
    Self {
      invalid: self.invalid || other.invalid,
      divide_by_zero: self.divide_by_zero || other.divide_by_zero,
      overflow: self.overflow || other.overflow,
      underflow: self.underflow || other.underflow,
      inexact: self.inexact || other.inexact,
    }
  }
}

impl BitOr for FloatExceptions {
  type Output = Self;

  #[inline]
  fn bitor(self, rhs: Self) -> Self {
    self.union(&rhs)
  }
}

impl BitOrAssign for FloatExceptions {
  #[inline]
  fn bitor_assign(&mut self, rhs: Self) {
    *self = self.union(&rhs);
  }
}
