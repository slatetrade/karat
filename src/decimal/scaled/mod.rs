//! A decimal that keeps the scale of its text.

use core::{
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  iter::Sum,
  ops::{Add, AddAssign, Neg, Sub, SubAssign},
  str::FromStr,
};

use super::{
  ConstDecimalOne, ConstFixedDecimal, ConvertError, ConvertTo, DecimalAssign, DecimalFloat,
  DecimalOne, DivRound, DivideError, FixedDecimal, ParseError, QuantizeError, SignedFixedDecimal,
  UnsignedFixedDecimal, WidenTo, WideningMul, float, format, ops::overflow,
};
use crate::{
  BinaryFloat, FloatSource, FromFloatError,
  float::convert::{Source, Unpacked},
  layout::{DigitBuf, InlineCore, Storage, StorageCore, Token},
  rounding::RoundingMode,
};

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap;
#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;

/// A decimal and the scale of the text it came from: the number of fraction digits that the text
/// showed.
///
/// `D` is a [`Decimal`](crate::Decimal), whose text depends only on its value: `0.00100000` parses
/// into a decimal that prints as `0.001`. A `Scaled` keeps the scale beside the value, here 8, and
/// [`Display`](fmt::Display) writes at least that many fraction digits, so the text comes back as
/// it came. The scale is presentation only. Equality, ordering and hashing compare the value, so
/// `0.001` and `0.00100000` are equal, hash alike and are one element of a set; code that must
/// reproduce a text compares [`scale`](Self::scale) as well. [`Debug`](fmt::Debug) shows both, as
/// in `Scaled { value: 0.001, scale: 8 }`.
///
/// ```
/// use karat::{
///   Decimal, Scaled,
///   traits::FixedDecimal,
///   typenum::{U8, U11},
/// };
///
/// type Amount = Scaled<Decimal<U11, U8, u64>>;
///
/// let padded: Amount = "0.00100000".parse()?;
/// let short: Amount = "0.001".parse()?;
/// assert_eq!(padded.to_string(), "0.00100000");
/// assert_eq!((padded.scale(), short.scale()), (8, 3));
///
/// // The scale is presentation only.
/// assert_eq!(padded, short);
/// assert_eq!(padded.value(), short.value());
///
/// // A precision raises the number of fraction digits and never lowers it.
/// assert_eq!(format!("{short:.5}"), "0.00100");
/// assert_eq!(format!("{padded:.2}"), "0.00100000");
///
/// // A sum takes the larger scale.
/// let sum = padded.checked_add(&short).unwrap();
/// assert_eq!(sum.to_string(), "0.00200000");
/// # Ok::<(), karat::ParseError>(())
/// ```
///
/// # Text
///
/// `parse`, a `const fn` of each inline storage, and [`FromStr`](core::str::FromStr) read the text
/// as [`Decimal::parse`](crate::Decimal::parse) does, with the same grammar, value and errors, and
/// take its scale: the number of fraction digits written, not counting `_`, minus the exponent,
/// and at least 0. So `2.50` and `250e-2` have scale 2, and `1E+2` has scale 0. The scale may
/// exceed the fraction digits of `D`: a type with 8 fraction digits keeps
/// `9999999999.0000000000000000` with scale 16 and writes it back. A scale above 65535 is
/// [`ScaleTooLarge`](crate::ParseErrorKind::ScaleTooLarge), which only a text that
/// `Decimal::parse` accepts can give. [`dec!`](crate::dec) reads a literal in the same way and
/// keeps its scale, so `dec!(1.50)` writes `1.50`. A `Scaled` over a decimal in a heap storage has
/// no inherent `parse`, and is parsed through `FromStr`, as the `Scaled` over the inline twin of
/// the decimal parses, which then stores the decimal.
///
/// The text comes back as written except for these forms: a `+` sign; an exponent, which is
/// written out with the same scale, so `25e-1` comes back as `2.5` and `1E+2` as `100`; `_`
/// separators; leading zeros of the integral part, as in `007.10`, which comes back as `7.10`; a
/// missing integral digit, as in `.5` for `0.5`; a point without fraction digits, as in `5.` for
/// `5`; and a negative zero, which a signed storage writes back without its sign, as in `-0.0` for
/// `0.0`, and an unsigned storage rejects as
/// [`Negative`](crate::ParseErrorKind::Negative).
///
/// [`Display`](fmt::Display) writes at least `scale` fraction digits, or the precision of the
/// format spec where that is larger: every significant digit of the value, padded with zeros,
/// never rounded or truncated, and never in exponent notation. The width, fill, alignment, `+` and
/// `0` flags behave as for the decimal. The zeros are written in chunks, so no precision needs a
/// buffer of its size. `{:e}` and `{:E}` are not implemented.
///
/// A value made from a decimal rather than from text has scale 0, so its text is the shortest exact
/// text of the decimal: [`From`], [`Default`], and the zero, limits, one and coefficients of the
/// traits below. [`new`](Self::new) takes any scale.
///
/// # Arithmetic
///
/// Every decimal trait of this crate is implemented for `Scaled<D>` once, for every decimal `D`
/// that implements it: [`FixedDecimal`], [`DecimalAssign`], [`ConstFixedDecimal`],
/// [`SignedFixedDecimal`], [`UnsignedFixedDecimal`], [`DecimalOne`], [`ConstDecimalOne`] and
/// [`DecimalFloat`], and between `Scaled` types [`WideningMul`], [`WidenTo`], [`ConvertTo`] and
/// [`DivRound`]. Generic code bounded by them takes a `Scaled` and a bare decimal alike. The
/// operators `+`, `-`, `+=` and `-=` and [`Sum`](core::iter::Sum) are implemented as for a decimal,
/// and panic where `checked_add` and `checked_sub` return `None`; the methods of a `Scaled` are
/// reached through the traits, with the trait in scope. A `Scaled` relates only to a `Scaled`: no
/// trait converts a bare decimal into a `Scaled`, or multiplies one by the other.
///
/// A result has the value that the decimal's own operation gives, and the scale of the operation:
///
/// - a sum, a difference or a remainder takes the larger scale of its operands, whether an
///   operator, a checked or a saturating method gives it, also where the result saturates to a
///   limit;
/// - a sum over an iterator takes the largest scale of its items, and scale 0 without an item;
/// - an exact product takes the sum of the scales, saturating at 65535, which only limits the text:
///   the product is never rounded;
/// - [`quantize`](FixedDecimal::quantize) takes the scale of the step;
/// - [`widen`](WidenTo::widen) and [`try_convert`](ConvertTo::try_convert) keep the scale;
/// - [`round_to`](ConvertTo::round_to) and [`div_round`](DivRound::div_round) take the fraction
///   digits of the target type, so an exact `1.00 / 4` into a type with 8 fraction digits is
///   `0.25000000`, where the General Decimal Arithmetic would give `0.25`;
/// - [`trunc`](FixedDecimal::trunc), [`floor`](FixedDecimal::floor) and
///   [`ceil`](FixedDecimal::ceil) take scale 0, and [`fract`](FixedDecimal::fract) keeps the scale;
/// - [`round_significant`](FixedDecimal::round_significant) takes the scale that the significant
///   digits of its result need, between 0 and 65535, so `305.459` to four digits is `305.5`, to
///   seven `305.4590`, and `999.96` to four digits `1000`;
/// - [`order_of_magnitude`](FixedDecimal::order_of_magnitude),
///   [`significant_digits`](FixedDecimal::significant_digits),
///   [`fraction_digits`](FixedDecimal::fraction_digits) and
///   [`is_integer`](FixedDecimal::is_integer) are those of the value, whatever the scale: `2.50`
///   has one fraction digit and scale 2, and `2.00` is an integer;
/// - negation and [`abs`](SignedFixedDecimal::abs) keep the scale;
/// - [`round_from_f64`](DecimalFloat::round_from_f64), its `f32` form and
///   [`round_from_float`](DecimalFloat::round_from_float) take the fraction digits of the type, and
///   [`shortest_from_f64`](DecimalFloat::shortest_from_f64), its `f32` form and
///   [`shortest_from_float`](DecimalFloat::shortest_from_float) the fraction digits of the shortest
///   text, at most those of the type, so that `0.5` has scale 1;
/// - zero, the limits, one and a value made by [`from_repr`](FixedDecimal::from_repr) have scale
///   0, and `Scaled::new` gives a coefficient another scale.
///
/// A concrete `Scaled<Decimal<I, F, R>>` has every trait with no bound of its own. Its parsing is
/// defined for each storage, so code generic over the decimal `D` that computes with `Scaled<D>`
/// adds the bound `Scaled<D>: FixedDecimal`, as code generic over the storage adds
/// `Decimal<I, F, R>: FixedDecimal`. A `Scaled` over anything but a decimal of this crate, such as
/// a `Scaled<Scaled<D>>`, has none of the traits.
///
/// ```
/// use karat::{
///   Decimal, Scaled,
///   traits::{WideningMul, FixedDecimal},
///   typenum::{U8, U10, U12},
/// };
///
/// type Price = Scaled<Decimal<U10, U8>>;
/// type Quantity = Scaled<Decimal<U12, U8>>;
///
/// // Generic code takes a `Scaled` and a bare decimal alike.
/// fn total<T: FixedDecimal>(values: &[T]) -> Option<T> {
///   values.iter().try_fold(T::zero(), |sum, value| sum.checked_add(value))
/// }
///
/// let prices: [Price; 2] = ["64250.5".parse()?, "0.25000".parse()?];
/// assert_eq!(total(&prices).unwrap().to_string(), "64250.75000");
/// let bare = prices.map(|price| *price.value());
/// assert_eq!(total(&bare).unwrap().to_string(), "64250.75");
///
/// // A product takes the sum of the scales.
/// let quantity: Quantity = "0.0015".parse()?;
/// assert_eq!(prices[0].widening_mul(&quantity).to_string(), "96.37575");
///
/// // Code generic over the decimal names the bound of the `Scaled`.
/// fn doubled<D>(value: D, scale: u16) -> Option<Scaled<D>>
/// where
///   D: FixedDecimal,
///   Scaled<D>: FixedDecimal,
/// {
///   let scaled = Scaled::new(value, scale);
///   scaled.checked_add(&scaled)
/// }
/// assert_eq!(doubled(bare[1], 2).unwrap().to_string(), "0.50");
/// # Ok::<(), karat::ParseError>(())
/// ```
///
/// # Layout
///
/// The scale is a plain `u16` beside the decimal, so a `Scaled` over a storage of at least 16 bits
/// takes the size of its decimal plus the padding to its alignment. Over an inline storage,
/// `Option<Scaled<D>>` has no niche: where an `i128` is aligned to 16 bytes,
/// `Scaled<Decimal<U20, U18>>` takes 32 bytes and its `Option` 48. Over an `i8` or a `u8` storage
/// a `Scaled` takes 4 bytes, on a target that aligns a `u16` to two bytes. Over a heap storage, the
/// pointer is a niche, so the `Option` takes the size of the `Scaled`, a pointer and the scale
/// with its padding.
#[derive(Debug)]
#[cfg_attr(
  feature = "zerocopy",
  derive(zerocopy::Immutable, zerocopy::KnownLayout)
)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Numeric)
)]
pub struct Scaled<D> {
  value: D,
  scale: u16,
}

impl<D> Scaled<D> {
  /// Wraps `value` with the scale `scale`: the minimum number of fraction digits of its text. Any
  /// scale is allowed, also one beyond the fraction digits of `D`.
  #[must_use]
  #[inline]
  pub const fn new(value: D, scale: u16) -> Self {
    Self { value, scale }
  }

  /// Returns the decimal.
  #[must_use]
  #[inline]
  pub const fn value(&self) -> &D {
    &self.value
  }

  /// Returns the scale: the minimum number of fraction digits of the text.
  #[must_use]
  #[inline]
  pub const fn scale(&self) -> u16 {
    self.scale
  }

  /// Borrows the wrapped decimal mutably for crate-internal wrappers such as `Rounded`.
  #[inline]
  pub(crate) const fn value_mut(&mut self) -> &mut D {
    &mut self.value
  }

  /// Updates the scale for crate-internal wrappers such as `Rounded`.
  #[inline]
  pub(crate) const fn set_scale(&mut self, scale: u16) {
    self.scale = scale;
  }

  /// Borrows the scale mutably, for `zeroize`.
  #[cfg(feature = "zeroize")]
  #[inline]
  pub(crate) const fn scale_mut(&mut self) -> &mut u16 {
    &mut self.scale
  }
}

// Not `const`: stable Rust rejects a `const fn` that moves a field out of a value of a generic
// type, whose destructor it cannot evaluate (E0493).
impl<D> Scaled<D> {
  /// Returns the decimal, dropping the scale.
  #[must_use]
  #[inline]
  pub fn into_value(self) -> D {
    self.value
  }

  /// Splits the value into the decimal and its scale.
  #[must_use]
  #[inline]
  pub fn into_parts(self) -> (D, u16) {
    (self.value, self.scale)
  }
}

// By hand, for `clone_from`, which forwards to that of the decimal: the derived one would clone the
// decimal whole.
impl<D> Clone for Scaled<D>
where
  D: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self::new(self.value.clone(), self.scale)
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.value.clone_from(&source.value);
    self.scale = source.scale;
  }
}

impl<D> Copy for Scaled<D> where D: Copy {}

impl<D> From<D> for Scaled<D> {
  /// Wraps `value` with scale 0, so that its text is the shortest exact text of the decimal.
  #[inline]
  fn from(value: D) -> Self {
    Self::new(value, 0)
  }
}

impl<D> Default for Scaled<D>
where
  D: Default,
{
  /// Returns the default decimal, zero, with scale 0.
  #[inline]
  fn default() -> Self {
    Self::new(D::default(), 0)
  }
}

// Hand-written, because the derived implementations would compare the scale, which is
// presentation only.
impl<D> PartialEq for Scaled<D>
where
  D: PartialEq,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.value == other.value
  }
}

impl<D> Eq for Scaled<D> where D: Eq {}

impl<D> PartialOrd for Scaled<D>
where
  D: Ord,
{
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

impl<D> Ord for Scaled<D>
where
  D: Ord,
{
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.value.cmp(&other.value)
  }
}

impl<D> Hash for Scaled<D>
where
  D: Hash,
{
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.value.hash(state);
  }
}

impl<D> fmt::Display for Scaled<D>
where
  D: FixedDecimal,
{
  /// Writes at least `scale` fraction digits, or the precision of the format spec where that is
  /// larger, honoring width, fill, alignment, `+` and `0` as described on [`Scaled`]. Nothing is
  /// rounded or truncated.
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    // The coefficient of the inline twin, which is a copy: the decimal is not cloned.
    let coeff = self.value.to_inline().into_repr().twin(Token::new());
    let mut buf = DigitBuf::<<<D::Inline as FixedDecimal>::Repr as Storage>::Inline>::default();
    let start = coeff.write_digits(&mut buf, Token::new());
    let scale = usize::from(self.scale);
    let min_fraction = f
      .precision()
      .map_or(scale, |precision| precision.max(scale));
    format::write(
      f,
      coeff.is_negative(Token::new()),
      &buf[start..],
      D::FRACTION as usize,
      min_fraction,
    )
  }
}

/// The scale of a value rounded or divided into `T`: the fraction digits of `T`, which a `u16`
/// always holds.
pub(super) fn fraction_scale<T: FixedDecimal>() -> u16 {
  u16::try_from(T::FRACTION).unwrap_or(u16::MAX)
}

/// The scale of a value read from the shortest text of a float into `T`: the fraction digits of
/// the text, whose last digit has the exponent `exponent`, at most those of `T`.
fn text_scale<T: FixedDecimal>(exponent: i32) -> u16 {
  // A text whose last digit is at the point or above it has no fraction digit.
  let digits = u32::try_from(-i64::from(exponent))
    .unwrap_or(0)
    .min(T::FRACTION);
  u16::try_from(digits).unwrap_or(u16::MAX)
}

// `parse` and `FromStr` are per storage, emitted by `storage_decimal!` beside `Decimal::parse`, so
// the implementations over a generic decimal require the `FromStr` that `FixedDecimal` needs. The
// twin of a `Scaled` is the `Scaled` over the twin of its decimal, which has to be a decimal of the
// const layer, as the twin of every decimal is.
impl<D> FixedDecimal for Scaled<D>
where
  D: FixedDecimal,
  Self: FromStr<Err = ParseError>,
  Scaled<D::Inline>: ConstFixedDecimal,
{
  const INTEGRAL: u32 = D::INTEGRAL;
  const FRACTION: u32 = D::FRACTION;
  const DIGITS: u32 = D::DIGITS;
  const SIGNED: bool = D::SIGNED;

  type Repr = D::Repr;

  type Inline = Scaled<D::Inline>;

  /// Returns the value in its inline storage, with the same scale.
  #[inline]
  fn to_inline(&self) -> Scaled<D::Inline> {
    Scaled::new(self.value.to_inline(), self.scale)
  }

  /// Returns `value` in the storage of `D`, with the scale of `value`.
  #[inline]
  fn from_inline(value: Scaled<D::Inline>) -> Self {
    Self::new(D::from_inline(value.value), value.scale)
  }

  /// Returns the coefficient of the decimal, which does not depend on the scale.
  #[inline]
  fn into_repr(self) -> D::Repr {
    self.value.into_repr()
  }

  /// Returns the coefficient of the decimal by reference, which does not depend on the scale.
  #[inline]
  fn as_repr(&self) -> &D::Repr {
    self.value().as_repr()
  }

  /// Creates a value from its coefficient with scale 0, or returns `None` if the coefficient is
  /// outside the range of `D`.
  #[inline]
  fn from_repr(repr: D::Repr) -> Option<Self> {
    D::from_repr(repr).map(Self::from)
  }

  /// Fills the whole of `buf` with the coefficient of the decimal, least significant byte first,
  /// ignoring the scale; or returns `None`, and leaves `buf` unchanged, if the coefficient does
  /// not fit in `buf.len()` bytes.
  #[inline]
  fn checked_copy_coefficient_le(&self, buf: &mut [u8]) -> Option<()> {
    self.value.checked_copy_coefficient_le(buf)
  }

  /// Creates a value with scale 0 from the integer coefficient in `bytes`, least significant byte
  /// first, or returns `None` if it is outside the range of `D`.
  #[inline]
  fn checked_from_coefficient_le(bytes: &[u8]) -> Option<Self> {
    D::checked_from_coefficient_le(bytes).map(Self::from)
  }

  /// Returns zero with scale 0.
  #[inline]
  fn zero() -> Self {
    Self::from(D::zero())
  }

  /// Returns the largest value with scale 0.
  #[inline]
  fn max_value() -> Self {
    Self::from(D::max_value())
  }

  /// Returns the smallest value with scale 0.
  #[inline]
  fn min_value() -> Self {
    Self::from(D::min_value())
  }

  #[inline]
  fn is_zero(&self) -> bool {
    self.value.is_zero()
  }

  #[inline]
  fn is_positive(&self) -> bool {
    self.value.is_positive()
  }

  /// Adds two values, returning `None` if the sum is outside the range of `D`. The sum takes the
  /// larger of the two scales.
  fn checked_add(&self, rhs: &Self) -> Option<Self> {
    let sum = self.value.checked_add(&rhs.value)?;
    Some(Self::new(sum, self.scale.max(rhs.scale)))
  }

  /// Subtracts `rhs` from `self`, returning `None` if the difference is outside the range of `D`.
  /// The difference takes the larger of the two scales.
  fn checked_sub(&self, rhs: &Self) -> Option<Self> {
    let difference = self.value.checked_sub(&rhs.value)?;
    Some(Self::new(difference, self.scale.max(rhs.scale)))
  }

  /// Returns the remainder of `self` divided by `rhs`, or `None` if `rhs` is zero. The remainder
  /// takes the larger of the two scales.
  fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    let remainder = self.value.checked_rem(&rhs.value)?;
    Some(Self::new(remainder, self.scale.max(rhs.scale)))
  }

  /// Adds two values, returning the limit that the sum passes if it is outside the range of `D`.
  /// The result takes the larger of the two scales, also when it is a limit.
  fn saturating_add(&self, rhs: &Self) -> Self {
    Self::new(
      self.value.saturating_add(&rhs.value),
      self.scale.max(rhs.scale),
    )
  }

  /// Subtracts `rhs` from `self`, returning the limit that the difference passes if it is outside
  /// the range of `D`. The result takes the larger of the two scales, also when it is a limit.
  fn saturating_sub(&self, rhs: &Self) -> Self {
    Self::new(
      self.value.saturating_sub(&rhs.value),
      self.scale.max(rhs.scale),
    )
  }

  /// Rounds to a multiple of `step` with `mode`, as [`Decimal::quantize`](crate::Decimal::quantize)
  /// describes. The result takes the scale of `step`.
  fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, QuantizeError> {
    let quantized = self.value.quantize(&step.value, mode)?;
    Ok(Self::new(quantized, step.scale))
  }

  #[inline]
  fn is_multiple_of(&self, step: &Self) -> bool {
    self.value.is_multiple_of(&step.value)
  }

  /// Returns the integral part, rounded toward zero, with scale 0.
  #[inline]
  fn trunc(&self) -> Self {
    Self::from(self.value.trunc())
  }

  /// Returns the fraction, with the sign of `self` and the same scale.
  #[inline]
  fn fract(&self) -> Self {
    Self::new(self.value.fract(), self.scale)
  }

  /// Returns the largest integer at most `self`, with scale 0, or
  /// [`ConvertError::OutOfRange`] if it is outside the range of `D`.
  fn floor(&self) -> Result<Self, ConvertError> {
    self.value.floor().map(Self::from)
  }

  /// Returns the smallest integer at least `self`, with scale 0, or
  /// [`ConvertError::OutOfRange`] if it is outside the range of `D`.
  fn ceil(&self) -> Result<Self, ConvertError> {
    self.value.ceil().map(Self::from)
  }

  /// Returns `true` if every fraction digit of the value is zero, whatever the scale: `2.00` is
  /// an integer.
  #[inline]
  fn is_integer(&self) -> bool {
    self.value.is_integer()
  }

  /// Returns the order of magnitude of the value, whatever the scale.
  #[inline]
  fn order_of_magnitude(&self) -> i32 {
    self.value.order_of_magnitude()
  }

  /// Returns the significant digits of the value, whatever the scale.
  #[inline]
  fn significant_digits(&self) -> u32 {
    self.value.significant_digits()
  }

  /// Returns the fraction digits that the decimal writes for the value, whatever the scale: a
  /// `Scaled` `2.50` has one fraction digit and scale 2.
  #[inline]
  fn fraction_digits(&self) -> u32 {
    self.value.fraction_digits()
  }

  /// Rounds to `digits` significant digits with `mode`, or returns
  /// [`ConvertError::OutOfRange`] if the result is outside the range of `D`. The result takes the
  /// scale that `digits` significant digits of it need, `digits - 1 - order_of_magnitude` with
  /// the order of magnitude of the result, at least 0 and at most 65535, and 0 for zero:
  /// `305.459` to four digits is `305.5` and to seven `305.4590`, and `999.96` to four digits is
  /// `1000`. The scale of `self` plays no part.
  fn round_significant(
    &self,
    digits: core::num::NonZero<u32>,
    mode: RoundingMode,
  ) -> Result<Self, ConvertError> {
    let rounded = self.value.round_significant(digits, mode)?;
    if rounded.is_zero() {
      return Ok(Self::from(rounded));
    }
    // The count reaches `u32::MAX` and the order of magnitude is negative below one, so the
    // difference is computed in a type that holds both.
    let scale = i64::from(digits.get()) - 1 - i64::from(rounded.order_of_magnitude());
    Ok(Self::new(
      rounded,
      u16::try_from(scale.max(0)).unwrap_or(u16::MAX),
    ))
  }
}

impl<D> ConstFixedDecimal for Scaled<D>
where
  D: ConstFixedDecimal,
  Self: FromStr<Err = ParseError>,
{
  /// Zero with scale 0.
  const ZERO: Self = Self::new(D::ZERO, 0);

  /// The largest value with scale 0.
  const MAX: Self = Self::new(D::MAX, 0);

  /// The smallest value with scale 0.
  const MIN: Self = Self::new(D::MIN, 0);
}

impl<D> DecimalAssign for Scaled<D>
where
  D: DecimalAssign,
  Self: FixedDecimal,
{
}

// The operators exist where the `Scaled` is a `FixedDecimal`, the bound of its other traits, and
// take the larger scale: each form on values is the same form of the decimal, and each form on
// references calls the checked method of the `Scaled`. A bound on `D` alone would hold one level
// further out too, and give the operators to a `Scaled<Scaled<D>>`, which is not a decimal.
impl<D> Add for Scaled<D>
where
  D: Add<Output = D>,
  Self: FixedDecimal,
{
  type Output = Self;

  /// Adds two values. The sum takes the larger of the two scales.
  ///
  /// # Panics
  ///
  /// Panics if the sum is outside the range of `D`, in every build, whatever `overflow-checks`
  /// is. [`checked_add`](FixedDecimal::checked_add) returns `None` instead.
  #[inline]
  #[track_caller]
  fn add(self, rhs: Self) -> Self {
    Self::new(self.value + rhs.value, self.scale.max(rhs.scale))
  }
}

impl<D> Add<&Scaled<D>> for &Scaled<D>
where
  Scaled<D>: FixedDecimal,
{
  type Output = Scaled<D>;

  /// Adds two values by reference. The sum takes the larger of the two scales.
  ///
  /// # Panics
  ///
  /// Panics if the sum is outside the range of `D`, in every build, whatever `overflow-checks`
  /// is. [`checked_add`](FixedDecimal::checked_add) returns `None` instead.
  #[inline]
  #[track_caller]
  fn add(self, rhs: &Scaled<D>) -> Scaled<D> {
    match FixedDecimal::checked_add(self, rhs) {
      Some(sum) => sum,
      None => overflow::add(),
    }
  }
}

impl<D> AddAssign for Scaled<D>
where
  D: AddAssign,
  Self: FixedDecimal,
{
  /// Adds `rhs` to `self`, which takes the larger of the two scales.
  ///
  /// # Panics
  ///
  /// Panics if the sum is outside the range of `D`, in every build, whatever `overflow-checks`
  /// is, and leaves `self` unchanged. [`checked_add`](FixedDecimal::checked_add) returns `None`
  /// instead.
  #[inline]
  #[track_caller]
  fn add_assign(&mut self, rhs: Self) {
    self.value += rhs.value;
    self.scale = self.scale.max(rhs.scale);
  }
}

impl<D> Sub for Scaled<D>
where
  D: Sub<Output = D>,
  Self: FixedDecimal,
{
  type Output = Self;

  /// Subtracts `rhs` from `self`. The difference takes the larger of the two scales.
  ///
  /// # Panics
  ///
  /// Panics if the difference is outside the range of `D`, which for an unsigned storage is every
  /// difference below zero, in every build, whatever `overflow-checks` is.
  /// [`checked_sub`](FixedDecimal::checked_sub) returns `None` instead.
  #[inline]
  #[track_caller]
  fn sub(self, rhs: Self) -> Self {
    Self::new(self.value - rhs.value, self.scale.max(rhs.scale))
  }
}

impl<D> Sub<&Scaled<D>> for &Scaled<D>
where
  Scaled<D>: FixedDecimal,
{
  type Output = Scaled<D>;

  /// Subtracts `rhs` from `self`, by reference. The difference takes the larger of the two
  /// scales.
  ///
  /// # Panics
  ///
  /// Panics if the difference is outside the range of `D`, which for an unsigned storage is every
  /// difference below zero, in every build, whatever `overflow-checks` is.
  /// [`checked_sub`](FixedDecimal::checked_sub) returns `None` instead.
  #[inline]
  #[track_caller]
  fn sub(self, rhs: &Scaled<D>) -> Scaled<D> {
    match FixedDecimal::checked_sub(self, rhs) {
      Some(difference) => difference,
      None => overflow::sub(),
    }
  }
}

impl<D> SubAssign for Scaled<D>
where
  D: SubAssign,
  Self: FixedDecimal,
{
  /// Subtracts `rhs` from `self`, which takes the larger of the two scales.
  ///
  /// # Panics
  ///
  /// Panics if the difference is outside the range of `D`, which for an unsigned storage is every
  /// difference below zero, in every build, whatever `overflow-checks` is, and leaves `self`
  /// unchanged. [`checked_sub`](FixedDecimal::checked_sub) returns `None` instead.
  #[inline]
  #[track_caller]
  fn sub_assign(&mut self, rhs: Self) {
    self.value -= rhs.value;
    self.scale = self.scale.max(rhs.scale);
  }
}

impl<D> Sum for Scaled<D>
where
  Self: FixedDecimal,
{
  /// Adds the values, from zero with scale 0, so the sum has the largest scale of the values.
  ///
  /// # Panics
  ///
  /// Panics if a partial sum is outside the range of `D`, in every build, whatever
  /// `overflow-checks` is, also where the whole sum would be in range. A fold with
  /// [`checked_add`](FixedDecimal::checked_add) returns `None` instead.
  fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
    // The running sum is a twin, from the zero of the twin, and the total is stored once.
    let zero = <<Self as FixedDecimal>::Inline as ConstFixedDecimal>::ZERO;
    Self::from_inline(iter.fold(zero, |sum, value| sum + value.to_inline()))
  }
}

impl<'a, D> Sum<&'a Scaled<D>> for Scaled<D>
where
  Self: FixedDecimal,
{
  /// Adds the values, from zero with scale 0, so the sum has the largest scale of the values.
  ///
  /// # Panics
  ///
  /// Panics if a partial sum is outside the range of `D`, in every build, whatever
  /// `overflow-checks` is, also where the whole sum would be in range. A fold with
  /// [`checked_add`](FixedDecimal::checked_add) returns `None` instead.
  fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
    // The running sum is a twin, from the zero of the twin, and the total is stored once.
    let zero = <<Self as FixedDecimal>::Inline as ConstFixedDecimal>::ZERO;
    Self::from_inline(iter.fold(zero, |sum, value| sum + value.to_inline()))
  }
}

// The unary minus exists where the `Scaled` is a `SignedFixedDecimal` and is its own negation, as
// the binary operators exist where it is a `FixedDecimal`. A bound on `D` alone would hold one
// level further out, and for any type that negates into itself, and give the unary minus to a
// `Scaled<Scaled<D>>` or a `Scaled<i32>`, which are not decimals.
impl<D> Neg for Scaled<D>
where
  D: Neg<Output = D>,
  Self: SignedFixedDecimal,
{
  type Output = Self;

  /// Returns `-self`, with the same scale.
  #[inline]
  fn neg(self) -> Self {
    Self::new(-self.value, self.scale)
  }
}

impl<D> SignedFixedDecimal for Scaled<D>
where
  D: SignedFixedDecimal,
  Self: FixedDecimal,
{
  #[inline]
  fn is_negative(&self) -> bool {
    self.value.is_negative()
  }

  /// Returns `-self`, with the same scale.
  #[inline]
  fn neg(&self) -> Self {
    Self::new(SignedFixedDecimal::neg(&self.value), self.scale)
  }

  /// Returns the absolute value, with the same scale.
  #[inline]
  fn abs(&self) -> Self {
    Self::new(self.value.abs(), self.scale)
  }
}

impl<D> UnsignedFixedDecimal for Scaled<D>
where
  D: UnsignedFixedDecimal,
  Self: FixedDecimal,
{
}

impl<D> DecimalOne for Scaled<D>
where
  D: DecimalOne,
  Self: FixedDecimal,
{
  /// Returns one with scale 0.
  #[inline]
  fn one() -> Self {
    Self::from(D::one())
  }
}

impl<D> ConstDecimalOne for Scaled<D>
where
  D: ConstDecimalOne,
  Self: FromStr<Err = ParseError>,
{
  /// One with scale 0.
  const ONE: Self = Self::new(D::ONE, 0);
}

impl<D> Source for Scaled<D>
where
  D: DecimalFloat,
  Self: FixedDecimal,
{
  #[inline]
  fn unpacked(&self, token: Token) -> Unpacked {
    Source::unpacked(&self.value, token)
  }
}

impl<D> FloatSource for Scaled<D>
where
  D: DecimalFloat,
  Self: FixedDecimal,
{
}

// The bound of the operators, which names the supertrait itself: `D: DecimalFloat` alone would
// hold one level further out too, and give the conversions to a `Scaled<Scaled<D>>`.
impl<D> DecimalFloat for Scaled<D>
where
  D: DecimalFloat,
  Self: FixedDecimal,
{
  /// Converts the value to the nearest `f64`, whatever the scale.
  #[inline]
  fn to_f64(&self) -> f64 {
    self.value.to_f64()
  }

  /// Converts the value to the nearest `f32`, whatever the scale.
  #[inline]
  fn to_f32(&self) -> f32 {
    self.value.to_f32()
  }

  /// Converts the exact binary value of `value` as `D` does. The result takes the fraction digits
  /// of `D` as its scale, also for zero.
  #[inline]
  fn round_from_f64(value: f64, mode: RoundingMode) -> Result<Self, FromFloatError> {
    Ok(Self::new(
      D::round_from_f64(value, mode)?,
      fraction_scale::<Self>(),
    ))
  }

  /// Converts the exact binary value of `value` as `D` does. The result takes the fraction digits
  /// of `D` as its scale, also for zero.
  #[inline]
  fn round_from_f32(value: f32, mode: RoundingMode) -> Result<Self, FromFloatError> {
    Ok(Self::new(
      D::round_from_f32(value, mode)?,
      fraction_scale::<Self>(),
    ))
  }

  /// Converts the exact binary value of `value` as `D` does. The result takes the fraction digits
  /// of `D` as its scale, also for zero.
  #[inline]
  fn round_from_float<S: BinaryFloat>(
    value: S,
    mode: RoundingMode,
  ) -> Result<Self, FromFloatError> {
    Ok(Self::new(
      D::round_from_float(value, mode)?,
      fraction_scale::<Self>(),
    ))
  }

  /// Converts the decimal that the shortest text of `value` names as `D` does. The result takes
  /// the fraction digits of the text as its scale, at most those of `D`: `0.5` has scale 1 and
  /// `1e21` scale 0, `1.9999` into two fraction digits is `2.00` with scale 2, and `-0.0` is zero
  /// with scale 0.
  fn shortest_from_f64(value: f64, mode: RoundingMode) -> Result<Self, FromFloatError> {
    // `D` reports NaN and the infinities first: only a finite float has a text to take the scale
    // from.
    let decimal = D::shortest_from_f64(value, mode)?;
    Ok(Self::new(
      decimal,
      text_scale::<Self>(float::shortest(value).1),
    ))
  }

  /// Converts the decimal that the shortest text of `value` names as `D` does. The result takes
  /// the fraction digits of the text of the `f32` as its scale, at most those of `D`.
  fn shortest_from_f32(value: f32, mode: RoundingMode) -> Result<Self, FromFloatError> {
    // `D` reports NaN and the infinities first: only a finite float has a text to take the scale
    // from.
    let decimal = D::shortest_from_f32(value, mode)?;
    Ok(Self::new(
      decimal,
      text_scale::<Self>(float::shortest(value).1),
    ))
  }

  /// Converts the decimal that the shortest text of `value` names as `D` does. The result takes
  /// the fraction digits of the text of `value`'s own format as its scale, at most those of `D`:
  /// `f16` `0x2e66` gives `0.1` with scale 1, `65504` gives `65500` with scale 0, and `-0` is zero
  /// with scale 0.
  fn shortest_from_float<S: BinaryFloat>(
    value: S,
    mode: RoundingMode,
  ) -> Result<Self, FromFloatError> {
    // `D` reports NaN and the infinities first: only a finite float has a text to take the scale
    // from.
    let decimal = D::shortest_from_float(value, mode)?;
    Ok(Self::new(
      decimal,
      text_scale::<Self>(value.shortest(Token::new()).exponent),
    ))
  }
}

// Every `Scaled` that the implementations below relate is a `FixedDecimal`, so that a `Scaled` over
// anything but a decimal of this crate, such as a `Scaled<Scaled<D>>`, has none of the traits
// between decimal types. Bounds on the inner decimals alone would hold one level further out too,
// because each `Scaled<D>` relates as its `D` does.
impl<D, D2> WideningMul<Scaled<D2>> for Scaled<D>
where
  D: WideningMul<D2>,
  Self: FixedDecimal,
  Scaled<D2>: FixedDecimal,
  Scaled<<D as WideningMul<D2>>::Output>: FixedDecimal,
{
  type Output = Scaled<<D as WideningMul<D2>>::Output>;

  /// Multiplies exactly. The product takes the sum of the two scales, saturating at 65535; its
  /// value is never rounded.
  #[inline]
  fn widening_mul(&self, rhs: &Scaled<D2>) -> Self::Output {
    Scaled::new(
      self.value.widening_mul(&rhs.value),
      self.scale.saturating_add(rhs.scale),
    )
  }
}

impl<D, T> WidenTo<Scaled<T>> for Scaled<D>
where
  D: WidenTo<T>,
  Self: FixedDecimal,
  Scaled<T>: FixedDecimal,
{
  /// Widens the decimal, keeping the scale.
  #[inline]
  fn widen(self) -> Scaled<T> {
    Scaled::new(self.value.widen(), self.scale)
  }
}

impl<D, T> ConvertTo<Scaled<T>> for Scaled<D>
where
  D: ConvertTo<T>,
  Self: FixedDecimal,
  Scaled<T>: FixedDecimal,
{
  /// Converts the decimal exactly, keeping the scale.
  #[inline]
  fn try_convert(self) -> Result<Scaled<T>, ConvertError> {
    Ok(Scaled::new(self.value.try_convert()?, self.scale))
  }

  /// Rounds the decimal into `T`. The result takes the fraction digits of `T` as its scale.
  #[inline]
  fn round_to(self, mode: RoundingMode) -> Result<Scaled<T>, ConvertError> {
    Ok(Scaled::new(
      self.value.round_to(mode)?,
      fraction_scale::<Scaled<T>>(),
    ))
  }
}

impl<D, D2, T> DivRound<Scaled<D2>, Scaled<T>> for Scaled<D>
where
  D: DivRound<D2, T>,
  Self: FixedDecimal,
  Scaled<D2>: FixedDecimal,
  Scaled<T>: FixedDecimal,
{
  /// Divides and rounds into `T`. The quotient takes the fraction digits of `T` as its scale.
  #[inline]
  fn div_round(&self, rhs: &Scaled<D2>, mode: RoundingMode) -> Result<Scaled<T>, DivideError> {
    Ok(Scaled::new(
      self.value.div_round(&rhs.value, mode)?,
      fraction_scale::<Scaled<T>>(),
    ))
  }
}
