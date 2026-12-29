use core::{fmt, str::FromStr};

use super::{DecimalLimits, DynamicDecimalError};

pub(super) mod sealed {
  /// Seals [`VariableScale`](super::VariableScale) and
  /// [`ConstVariableScale`](super::ConstVariableScale) to validated dynamic decimal rows.
  pub trait Sealed {}
}

/// A finite decimal number whose scale is carried at run time alongside a bounded integer
/// coefficient.
///
/// Generic code uses this trait to operate over any validated
/// [`DynamicDecimal`](crate::DynamicDecimal) storage without requiring `Copy` or an inline twin.
/// Concrete inline types also provide inherent `const fn` counterparts and implement
/// [`ConstVariableScale`].
///
/// ```
/// use karat::{
///   DynamicDecimal, DynamicDecimalError,
///   traits::VariableScale,
///   typenum::U18,
/// };
///
/// fn scaled_one<T: VariableScale>(scale: i32) -> Result<T, DynamicDecimalError>
/// where
///   T::Repr: From<i8>,
/// {
///   T::from_parts(T::Repr::from(1_i8), scale)
/// }
///
/// let value: DynamicDecimal<U18, i64> = scaled_one(4)?;
/// assert_eq!(value.into_parts(), (1, 4));
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait VariableScale:
  sealed::Sealed
  + Sized
  + Clone
  + Default
  + fmt::Display
  + fmt::Debug
  + FromStr<Err = DynamicDecimalError>
{
  /// The maximum number of decimal coefficient digits, including trailing zeros.
  const DIGITS: u32;

  /// `true` if negative numbers are representable, `false` for unsigned storages.
  const SIGNED: bool;

  /// The coefficient storage type, which may own a heap allocation.
  type Repr: Clone;

  /// Returns `0` at scale `0`.
  #[must_use]
  fn zero() -> Self;

  /// Returns `1` at scale `0`.
  #[must_use]
  fn one() -> Self;

  /// Validates that `|coefficient| <= 10^DIGITS - 1` and pairs it with `scale`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the coefficient magnitude exceeds
  /// `10^DIGITS - 1`.
  fn from_parts(coefficient: Self::Repr, scale: i32) -> Result<Self, DynamicDecimalError>;

  /// Parses a finite decimal string under the type's default byte ceiling, preserving the exact
  /// coefficient and scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] if the input exceeds the byte ceiling, is empty, has invalid
  /// syntax, is non-finite, has a leading `-` for an unsigned type, has a scale outside `i32`, or
  /// has more than `DIGITS` coefficient digits.
  fn parse(text: &str) -> Result<Self, DynamicDecimalError>;

  /// Parses a finite decimal string with explicit [`DecimalLimits`], preserving the exact
  /// coefficient and scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] on byte-limit, syntax, sign, scale, custom-limit, or
  /// type-capacity failure.
  fn parse_with_limits(text: &str, limits: DecimalLimits) -> Result<Self, DynamicDecimalError>;

  /// Borrows the unscaled integer coefficient.
  #[must_use]
  fn as_repr(&self) -> &Self::Repr;

  /// Borrows the coefficient and copies the scale.
  #[must_use]
  fn as_parts(&self) -> (&Self::Repr, i32);

  /// Moves both the coefficient and the scale out of `self`.
  #[must_use]
  fn into_parts(self) -> (Self::Repr, i32);

  /// Returns the signed scale `s`, representing `coefficient * 10^(-s)`.
  #[must_use]
  fn scale(&self) -> i32;

  /// Returns `true` if the value is zero at any scale.
  #[must_use]
  fn is_zero(&self) -> bool;

  /// Returns `true` if the value is strictly less than zero.
  #[must_use]
  fn is_negative(&self) -> bool;

  /// Returns `true` if the value is strictly greater than zero.
  #[must_use]
  fn is_positive(&self) -> bool;
}

/// An inline [`VariableScale`] decimal whose zero and one values are compile-time constants.
///
/// Implemented for every validated inline [`DynamicDecimal`](crate::DynamicDecimal) storage.
///
/// ```
/// use karat::{DynamicDecimal, traits::ConstVariableScale, typenum::U18};
///
/// const fn unit_pair<T: ConstVariableScale>() -> [T; 2] {
///   [T::ZERO, T::ONE]
/// }
///
/// const PAIR: [DynamicDecimal<U18, i64>; 2] = unit_pair();
/// assert_eq!(PAIR[0].into_parts(), (0, 0));
/// assert_eq!(PAIR[1].into_parts(), (1, 0));
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait ConstVariableScale: VariableScale + Copy {
  /// Inline zero at scale zero.
  const ZERO: Self;

  /// Inline one at scale zero.
  const ONE: Self;
}
