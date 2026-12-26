//! [`DbError`], why a stored form or a value from a server does not read.

use core::{error::Error, fmt};

/// Why a stored form, or a value that a database server sent, does not read as a value of the type.
/// [`NotANumber`](Self::NotANumber), [`Infinity`](Self::Infinity), [`OutOfRange`](Self::OutOfRange)
/// and [`ScaleTooLarge`](Self::ScaleTooLarge) also say why a value cannot be written.
///
/// Reading never repairs:
/// [`OrderedBytes::try_from_slice`](super::OrderedBytes::try_from_slice) and the
/// [`FromStr`](core::str::FromStr) of [`CanonicalText`](super::CanonicalText) return a value for
/// exactly what writing that value gives, and one of these errors for everything else. The error
/// does not contain the bytes or the text. Where more than one variant applies, which of them is
/// returned is not promised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DbError {
  /// The value has a type that this type does not read: an integer for a decimal, which may count
  /// cents, a float for an integer, or a text for bytes.
  UnexpectedType,
  /// The value is not in the form of its type: a text that is no number in the syntax of the type,
  /// which is that of [`Decimal::parse`](crate::Decimal::parse) for a decimal, that of `f64` for a
  /// float and decimal digits after an optional sign for an integer, or a broken `NUMERIC`.
  Malformed,
  /// The text is a number that the type holds, in another spelling than the canonical one, as
  /// `1.50` and `+1.5` are for 1.5, or for a float one that is rounded to a value of the type.
  NotCanonical,
  /// The bytes are more or fewer than those of the type.
  Length,
  /// The bytes are those of a decimal with another number of fraction digits.
  Scale,
  /// The value is a NaN, which the type cannot hold. On writing, it is the NaN of a float, for
  /// which a text has no place, and not every server.
  NotANumber,
  /// The value is an infinity, which the type cannot hold. On writing, it is that of a float, for
  /// which the server has no place.
  Infinity,
  /// The value is negative, and the type is unsigned. A text with a minus is negative, `-0` too.
  Negative,
  /// The value is zero, and the type is a non-zero integer.
  Zero,
  /// The value has a digit below the last one of the type, and that digit is not zero: a fraction
  /// digit too many for a decimal, and any for an integer.
  Inexact,
  /// The value is above the largest value of the type or below the smallest one. On writing, an
  /// integer has more digits than the 131072 of PostgreSQL's `NUMERIC`.
  OutOfRange,
  /// The scale is above 65535, the largest that a [`Scaled`](crate::Scaled) keeps. On writing, it
  /// is above 16383, the largest of PostgreSQL's `NUMERIC`.
  ScaleTooLarge,
}

impl DbError {
  /// Returns `true` if this value is of type `UnexpectedType`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_unexpected_type(&self) -> bool {
    matches!(self, Self::UnexpectedType)
  }

  /// Returns `true` if this value is of type `Malformed`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_malformed(&self) -> bool {
    matches!(self, Self::Malformed)
  }

  /// Returns `true` if this value is of type `NotCanonical`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_not_canonical(&self) -> bool {
    matches!(self, Self::NotCanonical)
  }

  /// Returns `true` if this value is of type `Length`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` if this value is of type `Scale`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_scale(&self) -> bool {
    matches!(self, Self::Scale)
  }

  /// Returns `true` if this value is of type `NotANumber`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_not_a_number(&self) -> bool {
    matches!(self, Self::NotANumber)
  }

  /// Returns `true` if this value is of type `Infinity`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_infinity(&self) -> bool {
    matches!(self, Self::Infinity)
  }

  /// Returns `true` if this value is of type `Negative`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_negative(&self) -> bool {
    matches!(self, Self::Negative)
  }

  /// Returns `true` if this value is of type `Zero`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_zero(&self) -> bool {
    matches!(self, Self::Zero)
  }

  /// Returns `true` if this value is of type `Inexact`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    matches!(self, Self::Inexact)
  }

  /// Returns `true` if this value is of type `OutOfRange`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_out_of_range(&self) -> bool {
    matches!(self, Self::OutOfRange)
  }

  /// Returns `true` if this value is of type `ScaleTooLarge`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_scale_too_large(&self) -> bool {
    matches!(self, Self::ScaleTooLarge)
  }

  /// Finds the `DbError` in `error`: the error itself, or the first of its
  /// [sources](Error::source) that is one.
  ///
  /// An error that names this one as its source keeps it, however many errors are around it. For a
  /// `Box<dyn Error>`, pass what is in the box, `&*boxed`.
  ///
  /// ```
  /// use core::{error::Error, fmt};
  /// use karat::db::DbError;
  ///
  /// #[derive(Debug)]
  /// struct ReadRow(DbError);
  ///
  /// impl fmt::Display for ReadRow {
  ///   fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
  ///     f.write_str("the row cannot be read")
  ///   }
  /// }
  ///
  /// impl Error for ReadRow {
  ///   fn source(&self) -> Option<&(dyn Error + 'static)> {
  ///     Some(&self.0)
  ///   }
  /// }
  ///
  /// assert_eq!(DbError::find(&ReadRow(DbError::Scale)), Some(DbError::Scale));
  /// assert_eq!(DbError::find(&fmt::Error), None);
  /// ```
  #[must_use]
  pub fn find(error: &(dyn Error + 'static)) -> Option<Self> {
    let mut next = Some(error);
    while let Some(error) = next {
      if let Some(found) = error.downcast_ref::<Self>() {
        return Some(*found);
      }
      next = error.source();
    }
    None
  }
}

impl fmt::Display for DbError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::UnexpectedType => "the value has a type that this type does not read",
      Self::Malformed => "the value is not in the form of its type",
      Self::NotCanonical => "the text is not the canonical text of its value",
      Self::Length => "the number of bytes is not that of the type",
      Self::Scale => "the bytes have another scale than the type",
      Self::NotANumber => "the value is not a number",
      Self::Infinity => "the value is an infinity",
      Self::Negative => "the value is negative, and the type is unsigned",
      Self::Zero => "the value is zero, and the type has no zero",
      Self::Inexact => "the type cannot hold the value exactly",
      Self::OutOfRange => "the value is out of range of the type",
      Self::ScaleTooLarge => "the scale is larger than the form can hold",
    })
  }
}

impl Error for DbError {}
