//! The error of parsing a float.

use core::fmt;

/// The error returned when parsing a [`Float`](crate::Float) fails.
///
/// The error does not contain the input; [`kind`](Self::kind) tells why parsing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParseFloatError {
  kind: ParseFloatErrorKind,
}

impl ParseFloatError {
  pub(crate) const fn new(kind: ParseFloatErrorKind) -> Self {
    Self { kind }
  }

  /// Returns why parsing failed.
  #[must_use]
  pub const fn kind(&self) -> ParseFloatErrorKind {
    self.kind
  }
}

impl fmt::Display for ParseFloatError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self.kind {
      ParseFloatErrorKind::Empty => "cannot parse float from empty string",
      ParseFloatErrorKind::Invalid => "invalid float literal",
      ParseFloatErrorKind::Unrepresentable => "the target format has no such infinity or NaN",
      ParseFloatErrorKind::Overflow => "float out of range of the target format",
      ParseFloatErrorKind::Inexact => "float cannot be represented exactly in the target format",
      ParseFloatErrorKind::UnsupportedRadix => "the radix is not 10",
    })
  }
}

impl core::error::Error for ParseFloatError {}

/// Why parsing a [`Float`](crate::Float) failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseFloatErrorKind {
  /// The input is empty.
  Empty,
  /// The input is not a number, an infinity or a NaN as `f64` reads them.
  Invalid,
  /// The input is an infinity or a NaN, and the format has none.
  Unrepresentable,
  /// The number is beyond the finite range of the format. Only `checked_from_str` and
  /// `exact_from_str` report it, the first for the rounded number and the second for the number
  /// itself.
  Overflow,
  /// The number is in the range of the format, which does not hold it exactly. Only
  /// `exact_from_str` reports it.
  Inexact,
  /// The radix is not 10. Only `from_str_radix` of the trait `num_traits::Num` reports it, which the
  /// feature `num-traits` implements.
  UnsupportedRadix,
}

impl ParseFloatErrorKind {
  /// Returns `true` if this value is of type `Empty`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_empty(&self) -> bool {
    matches!(self, Self::Empty)
  }

  /// Returns `true` if this value is of type `Invalid`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid(&self) -> bool {
    matches!(self, Self::Invalid)
  }

  /// Returns `true` if this value is of type `Unrepresentable`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_unrepresentable(&self) -> bool {
    matches!(self, Self::Unrepresentable)
  }

  /// Returns `true` if this value is of type `Overflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    matches!(self, Self::Overflow)
  }

  /// Returns `true` if this value is of type `Inexact`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    matches!(self, Self::Inexact)
  }

  /// Returns `true` if this value is of type `UnsupportedRadix`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_unsupported_radix(&self) -> bool {
    matches!(self, Self::UnsupportedRadix)
  }
}
