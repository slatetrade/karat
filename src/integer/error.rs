use core::fmt;

/// The error returned by `try_new` of [`Uint`](crate::Uint::try_new) and
/// [`Int`](crate::Int::try_new) when the value does not fit in `Bits` bits, and by `try_from_bits`
/// of [`Float`](crate::Float) and [`BinaryFloat`](crate::BinaryFloat) when a bit at index `BITS`
/// or above is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
#[error("the value does not fit in {0} bits")]
#[repr(transparent)]
pub struct TryNewError(u32);

impl TryNewError {
  /// Returns the number of bits that the value does not fit in.
  #[inline(always)]
  pub const fn bits(&self) -> u32 {
    self.0
  }

  #[inline(always)]
  pub(crate) const fn new(bits: u32) -> Self {
    Self(bits)
  }
}

/// The error returned by the conversions of a float to [`Uint`], [`Int`], [`Decimal`] and
/// [`Float`] that report why the float has no value in the target type:
/// [`round_from_f64`](crate::Uint::round_from_f64), which rounds the float with a mode, the
/// decimals' [`round_from_float`](crate::Decimal::round_from_float),
/// [`from_f64_shortest`](crate::Decimal::from_f64_shortest) and
/// [`from_float_shortest`](crate::Decimal::from_float_shortest), which read its exact value or its
/// shortest text, the integers' [`exact_from_f64`](crate::Uint::exact_from_f64), which takes only
/// an integer, `exact_from_f32`, `exact_from_f64` and `exact_from_f128` of [`Float`], which take
/// only a value that the format holds, and their forms for an `f32`, an `f128` and any float, and
/// by `exact_from` of [`Float`](crate::Float) and [`BinaryFloat`](crate::BinaryFloat), which takes
/// any source, a native integer included.
///
/// The error does not contain the float. NaN, the infinities, a value above the range and one below
/// it, as a negative value is for [`Uint`], are reported apart.
///
/// [`Uint`]: crate::Uint
/// [`Int`]: crate::Int
/// [`Decimal`]: crate::Decimal
/// [`Float`]: crate::Float
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FromFloatError {
  /// The float is NaN; for a [`Float`](crate::Float), only where the format has none.
  Nan,
  /// The float is an infinity, positive or negative; for a [`Float`](crate::Float), only where the
  /// format has none.
  Infinite,
  /// The value is above `MAX`: the rounded value for `round_from_f64` and `from_f64_shortest`, and
  /// the value of the float itself for `exact_from_f64`, so that `255.5` is above the range of 8
  /// unsigned bits.
  PosOverflow,
  /// The value is below `MIN`, as a negative value is for an unsigned integer: the rounded value
  /// for `round_from_f64` and `from_f64_shortest`, so that a negative value that rounds to zero
  /// converts, and the value of the float itself for `exact_from_f64`, so that `-0.5` is below the
  /// range of an unsigned one.
  NegOverflow,
  /// The value is in the range of the target type, which does not hold it exactly: it has a
  /// fraction, for an integer, or more digits than the format has, for a float. Only the exact
  /// conversions report it.
  Inexact,
}

impl FromFloatError {
  /// Returns `true` if this value is of type `Nan`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_nan(&self) -> bool {
    matches!(self, Self::Nan)
  }

  /// Returns `true` if this value is of type `Infinite`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_infinite(&self) -> bool {
    matches!(self, Self::Infinite)
  }

  /// Returns `true` if this value is of type `PosOverflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_pos_overflow(&self) -> bool {
    matches!(self, Self::PosOverflow)
  }

  /// Returns `true` if this value is of type `NegOverflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_neg_overflow(&self) -> bool {
    matches!(self, Self::NegOverflow)
  }

  /// Returns `true` if this value is of type `Inexact`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    matches!(self, Self::Inexact)
  }
}

impl fmt::Display for FromFloatError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Nan => "NaN cannot be converted to the target type",
      Self::Infinite => "infinity cannot be converted to the target type",
      Self::PosOverflow => "number too large to fit in target type",
      Self::NegOverflow => "number too small to fit in target type",
      Self::Inexact => "the target type does not hold the value exactly",
    })
  }
}

impl core::error::Error for FromFloatError {}

/// The error returned when parsing [`FixedBits`](crate::FixedBits) from text with
/// [`FromStr`](core::str::FromStr).
///
/// [`FixedBits`](crate::FixedBits) parses the strict fixed-width hexadecimal grammar that its
/// [`Display`](fmt::Display) writes: `0x` or `0X`, followed by `2 * BYTES` ASCII hexadecimal
/// digits of either case (`2 * ceil(Bits / 8)` digits, none at zero bits), with every bit of the
/// first byte at `Bits` or above equal to zero. The rules are checked in the order of the
/// variants, so a text that breaks more than one rule reports the first.
///
/// ```
/// use karat::{
///   FixedBits, ParseBitsError,
///   typenum::{U12, U32},
/// };
///
/// assert_eq!("deadbeef".parse::<FixedBits<U32>>(), Err(ParseBitsError::Prefix));
/// assert_eq!("0xdead".parse::<FixedBits<U32>>(), Err(ParseBitsError::Length));
/// assert_eq!("0xdeadbeeg".parse::<FixedBits<U32>>(), Err(ParseBitsError::InvalidDigit));
/// assert_eq!("0x1fff".parse::<FixedBits<U12>>(), Err(ParseBitsError::Overflow));
/// assert!(ParseBitsError::Prefix.is_prefix());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseBitsError {
  /// The text does not start with `0x` or `0X`.
  Prefix,
  /// The number of bytes after the prefix is not two for each byte of the width.
  Length,
  /// A byte after the prefix is not an ASCII hexadecimal digit (`0`–`9`, `a`–`f`, `A`–`F`).
  InvalidDigit,
  /// A bit of the first byte at `Bits` or above is set.
  Overflow,
}

impl ParseBitsError {
  /// Returns `true` if this value is of type `Prefix`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_prefix(&self) -> bool {
    matches!(self, Self::Prefix)
  }

  /// Returns `true` if this value is of type `Length`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` if this value is of type `InvalidDigit`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_invalid_digit(&self) -> bool {
    matches!(self, Self::InvalidDigit)
  }

  /// Returns `true` if this value is of type `Overflow`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_overflow(&self) -> bool {
    matches!(self, Self::Overflow)
  }
}

impl fmt::Display for ParseBitsError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Prefix => "hexadecimal string without the 0x prefix",
      Self::Length => "hexadecimal string does not match the width",
      Self::InvalidDigit => "invalid digit found in string",
      Self::Overflow => "number too large to fit in target type",
    })
  }
}

impl core::error::Error for ParseBitsError {}
