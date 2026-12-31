use core::fmt;

/// The error returned when constructing, parsing, computing with, or converting a
/// [`DynamicDecimal`](crate::DynamicDecimal) fails.
///
/// The error carries no rejected input data; the `is_*` predicates identify the failure reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DynamicDecimalError {
  /// The input text is empty.
  Empty,
  /// The input text is syntactically malformed.
  InvalidSyntax,
  /// The input is NaN or infinite, which a decimal cannot represent.
  NotFinite,
  /// An explicit input limit, such as maximum bytes, digits, or absolute scale, was exceeded.
  LimitExceeded,
  /// The resulting scale cannot be stored in the target representation.
  ScaleOutOfRange,
  /// A negative value or leading minus sign was given for an unsigned decimal type.
  Negative,
  /// The coefficient magnitude or requested division precision exceeds the type's capacity.
  OutOfRange,
  /// An exact operation or conversion would discard nonzero digits.
  Inexact,
  /// An exact division has a non-terminating decimal expansion.
  NonTerminating,
  /// The divisor is zero.
  DivisionByZero,
  /// The quantization step is zero or negative.
  InvalidStep,
  /// The destination buffer is too small to hold the output.
  BufferTooSmall,
}

impl DynamicDecimalError {
  /// Returns `true` if this error is [`Empty`](Self::Empty).
  #[must_use]
  #[inline]
  pub const fn is_empty(&self) -> bool {
    matches!(self, Self::Empty)
  }

  /// Returns `true` if this error is [`InvalidSyntax`](Self::InvalidSyntax).
  #[must_use]
  #[inline]
  pub const fn is_invalid_syntax(&self) -> bool {
    matches!(self, Self::InvalidSyntax)
  }

  /// Returns `true` if this error is [`NotFinite`](Self::NotFinite).
  #[must_use]
  #[inline]
  pub const fn is_not_finite(&self) -> bool {
    matches!(self, Self::NotFinite)
  }

  /// Returns `true` if this error is [`LimitExceeded`](Self::LimitExceeded).
  #[must_use]
  #[inline]
  pub const fn is_limit_exceeded(&self) -> bool {
    matches!(self, Self::LimitExceeded)
  }

  /// Returns `true` if this error is [`ScaleOutOfRange`](Self::ScaleOutOfRange).
  #[must_use]
  #[inline]
  pub const fn is_scale_out_of_range(&self) -> bool {
    matches!(self, Self::ScaleOutOfRange)
  }

  /// Returns `true` if this error is [`Negative`](Self::Negative).
  #[must_use]
  #[inline]
  pub const fn is_negative(&self) -> bool {
    matches!(self, Self::Negative)
  }

  /// Returns `true` if this error is [`OutOfRange`](Self::OutOfRange).
  #[must_use]
  #[inline]
  pub const fn is_out_of_range(&self) -> bool {
    matches!(self, Self::OutOfRange)
  }

  /// Returns `true` if this error is [`Inexact`](Self::Inexact).
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    matches!(self, Self::Inexact)
  }

  /// Returns `true` if this error is [`NonTerminating`](Self::NonTerminating).
  #[must_use]
  #[inline]
  pub const fn is_non_terminating(&self) -> bool {
    matches!(self, Self::NonTerminating)
  }

  /// Returns `true` if this error is [`DivisionByZero`](Self::DivisionByZero).
  #[must_use]
  #[inline]
  pub const fn is_division_by_zero(&self) -> bool {
    matches!(self, Self::DivisionByZero)
  }

  /// Returns `true` if this error is [`InvalidStep`](Self::InvalidStep).
  #[must_use]
  #[inline]
  pub const fn is_invalid_step(&self) -> bool {
    matches!(self, Self::InvalidStep)
  }

  /// Returns `true` if this error is [`BufferTooSmall`](Self::BufferTooSmall).
  #[must_use]
  #[inline]
  pub const fn is_buffer_too_small(&self) -> bool {
    matches!(self, Self::BufferTooSmall)
  }
}

impl fmt::Display for DynamicDecimalError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Empty => "cannot parse decimal from empty string",
      Self::InvalidSyntax => "invalid decimal syntax",
      Self::NotFinite => "decimal cannot represent infinity or NaN",
      Self::LimitExceeded => "decimal input limit exceeded",
      Self::ScaleOutOfRange => "decimal scale out of range",
      Self::Negative => "decimal is negative, and the target type is unsigned",
      Self::OutOfRange => "decimal magnitude or precision out of range",
      Self::Inexact => "decimal cannot be represented exactly",
      Self::NonTerminating => "decimal quotient does not terminate",
      Self::DivisionByZero => "division by zero",
      Self::InvalidStep => "step must be positive",
      Self::BufferTooSmall => "destination buffer is too small",
    })
  }
}

impl core::error::Error for DynamicDecimalError {}
