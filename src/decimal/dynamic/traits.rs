use core::{borrow::Borrow, cmp::Ordering, fmt, hash::Hash, num::NonZeroU32, str::FromStr};

use super::{DecimalLimits, DynamicDecimalError};
use crate::{
  BinaryFloat, Decimal, RoundingMode, Scaled,
  integer::DecimalInteger,
  layout::{Layout, Storage},
};

pub(super) mod sealed {
  use core::fmt::{self, Formatter};

  #[cfg(any(feature = "std", feature = "alloc", feature = "rand"))]
  use crate::layout::Token;

  /// Internal exponent-formatting hook implemented for every validated dynamic decimal row.
  pub trait DynamicExp {
    /// Formats `self` in scientific or engineering notation with `marker` (`b'e'` or `b'E'`).
    fn fmt_exp(&self, f: &mut Formatter<'_>, marker: u8) -> fmt::Result;
  }

  /// Seals [`VariableScale`](super::VariableScale) and
  /// [`ConstVariableScale`](super::ConstVariableScale) to validated dynamic decimal rows.
  pub trait Sealed: DynamicExp {
    /// `true` for the dynamically growable storage `Growable`.
    #[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
    const IS_GROWABLE: bool = false;

    /// Tells whether the value is `1` at any scale, without building a `1`.
    #[cfg(feature = "num-traits")]
    #[inline]
    fn is_one_row(&self) -> bool
    where
      Self: super::VariableScale,
    {
      self.to_integer::<u8>() == Ok(1)
    }

    /// Builds a value of `coefficient`, which has at most `DIGITS` digits: the `Token` vouches for
    /// it. A growable row keeps the block.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    fn from_growable(
      coefficient: crate::Growable,
      scale: i32,
      _: Token,
    ) -> Result<Self, super::DynamicDecimalError>
    where
      Self: super::VariableScale,
    {
      Self::from_le_words(coefficient.live(), coefficient.is_negative(), scale)
    }

    /// Writes this dynamic decimal in Borsh wire format.
    #[cfg(feature = "borsh")]
    fn borsh_serialize_row<W: ::borsh::io::Write>(&self, writer: &mut W)
    -> ::borsh::io::Result<()>;

    /// Reads and validates a dynamic decimal in Borsh wire format.
    #[cfg(feature = "borsh")]
    fn borsh_deserialize_row<Rd: ::borsh::io::Read>(reader: &mut Rd) -> ::borsh::io::Result<Self>
    where
      Self: Sized;

    /// Returns the constant SCALE wire length for fixed rows, or `None` for growable rows.
    #[cfg(feature = "parity-scale-codec")]
    fn scale_fixed_size() -> Option<usize>;

    /// Returns the exact SCALE encoded length in bytes.
    #[cfg(feature = "parity-scale-codec")]
    fn scale_encoded_size(&self) -> usize;

    /// Writes this dynamic decimal in SCALE wire format.
    #[cfg(feature = "parity-scale-codec")]
    fn scale_encode_to<O: ::parity_scale_codec::Output + ?Sized>(&self, out: &mut O);

    /// Lends the SCALE encoded bytes to `f`.
    #[cfg(feature = "parity-scale-codec")]
    fn scale_using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T;

    /// Reads, validates, accounts for heap memory, and builds a dynamic decimal from SCALE wire
    /// bytes.
    #[cfg(feature = "parity-scale-codec")]
    fn scale_decode_row<I: ::parity_scale_codec::Input>(
      input: &mut I,
    ) -> Result<Self, ::parity_scale_codec::Error>
    where
      Self: Sized;

    /// Aligns `low` and `high` to `max(low.scale(), high.scale())` and returns `(aligned_low,
    /// aligned_high_inclusive, span_bits)` for unbiased uniform sampling.
    #[cfg(feature = "rand")]
    fn rand_bounds(
      low: &Self,
      high: &Self,
      inclusive: bool,
    ) -> Result<(Self, Self, u32), ::rand::distr::uniform::Error>
    where
      Self: Sized;

    /// Draws one uniform sample from a precomputed inclusive `(low, high, span_bits)` range.
    /// The three values come from one call of `rand_bounds`, which the `Token` vouches for.
    #[cfg(feature = "rand")]
    fn rand_sample<RngT: ::rand::Rng + ?Sized>(
      low: &Self,
      high: &Self,
      span_bits: u32,
      rng: &mut RngT,
      token: Token,
    ) -> Self;

    /// Draws one uniform sample directly from `low..high` or `low..=high`.
    #[cfg(feature = "rand")]
    fn rand_sample_single<RngT: ::rand::Rng + ?Sized>(
      low: &Self,
      high: &Self,
      inclusive: bool,
      rng: &mut RngT,
    ) -> Result<Self, ::rand::distr::uniform::Error>
    where
      Self: Sized;
  }

  /// Marks validated fixed-width [`DynamicDecimal`](crate::DynamicDecimal) rows (inline and heap,
  /// up to 308 digits), keeping dynamically growable storages out of fixed-buffer codecs.
  #[cfg(any(
    feature = "borsh",
    feature = "parity-scale-codec",
    feature = "rkyv",
    feature = "rand"
  ))]
  pub trait FixedRow: Sealed {
    /// Exact byte width of the full-width little-endian coefficient (`<= 128`), which a signed row
    /// writes in two's complement.
    const COEFF_BYTES: usize;

    /// Bytes of the heap block holding the coefficient, including reference counts, or `None` if
    /// inline.
    #[cfg(feature = "parity-scale-codec")]
    const HEAP_BYTES: Option<usize>;

    /// Type-level archive byte length (`COEFF_BYTES + 4`).
    #[cfg(feature = "rkyv")]
    type ArchiveLen: crate::archive::Pack<u8>;

    /// Writes the full-width little-endian coefficient into `dst`
    /// (`dst.len() == Self::COEFF_BYTES`).
    fn write_coeff_le(&self, dst: &mut [u8]);

    /// Writes the full-width coefficient at `scale` into `dst` (`dst.len() == Self::COEFF_BYTES`)
    /// without allocating, with the errors of `rescale_exact`.
    #[cfg(feature = "rand")]
    fn write_coeff_le_at(
      &self,
      scale: i32,
      dst: &mut [u8],
    ) -> Result<(), super::DynamicDecimalError>;

    /// Validates a full-width little-endian coefficient against `10^DIGITS - 1` without allocating.
    #[cfg(any(feature = "borsh", feature = "parity-scale-codec", feature = "rkyv"))]
    fn validate_coeff_le(bytes: &[u8]) -> Result<(), super::DynamicDecimalError>;

    /// Builds `Self` from an already-validated `COEFF_BYTES` little-endian coefficient and `scale`.
    fn from_validated_coeff_le(bytes: &[u8], scale: i32) -> Self
    where
      Self: Sized;

    /// Compares two validated archive byte slices (`COEFF_BYTES + 4` bytes) by exact numeric value
    /// without allocating.
    #[cfg(feature = "rkyv")]
    fn cmp_archive_fields(a: &[u8], b: &[u8]) -> core::cmp::Ordering;

    /// Compares a validated archive byte slice against a native value by exact numeric value
    /// without allocating.
    #[cfg(feature = "rkyv")]
    fn cmp_archive_value(a: &[u8], b: &Self) -> core::cmp::Ordering;

    /// Hashes a validated archive byte slice identically to `Self::hash` without allocating.
    #[cfg(feature = "rkyv")]
    fn hash_archive_field<H: core::hash::Hasher>(bytes: &[u8], state: &mut H);

    /// Formats a validated archive byte slice identically to `Display` or `Debug` without
    /// allocating heap storage.
    #[cfg(feature = "rkyv")]
    fn fmt_archive_field(bytes: &[u8], debug: bool, f: &mut Formatter<'_>) -> fmt::Result;
  }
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
  + Ord
  + Hash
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

  /// Returns `true` if the value has no nonzero fractional digits.
  #[must_use]
  fn is_integer(&self) -> bool;

  /// Returns the number of decimal digits in `|coefficient|`, including trailing zeros.
  ///
  /// Zero has length `1`.
  #[must_use]
  fn coefficient_digits(&self) -> u32;

  /// Returns the number of significant decimal digits in `|coefficient|`, excluding trailing zeros.
  ///
  /// Zero has `1` significant digit.
  #[must_use]
  fn significant_digits(&self) -> u32;

  /// Removes trailing factors of ten from the coefficient, decreasing the scale down to `i32::MIN`.
  /// Below scale zero the text changes too: `12000` becomes `12` at scale `-3`, which `Display`
  /// writes as `12e3`.
  ///
  /// Any zero normalizes to `0` at scale `0`.
  #[must_use]
  fn normalize(&self) -> Self;

  /// Compares two dynamic decimals by exact numeric value.
  #[must_use]
  fn compare(&self, rhs: &Self) -> Ordering;

  /// Returns a reference to the smaller value, choosing `self` when equal.
  #[must_use]
  fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self;

  /// Returns a reference to the larger value, choosing `rhs` when equal.
  #[must_use]
  fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self;

  /// Changes the scale to `scale` without rounding, padding or dropping only trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Inexact`] if lowering the scale would discard nonzero digits,
  /// or [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS` digits.
  fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError>;

  /// Changes the scale to `scale`, rounding once under `mode` when reducing scale.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS`
  /// coefficient digits.
  fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError>;

  /// Rounds to an integer at scale `0` under `mode`, expanding if `self.scale() < 0`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if expanding from a negative scale exceeds
  /// `DIGITS` coefficient digits.
  fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError>;

  /// Rounds to at most `places` decimal places under `mode` without padding shorter scales.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] only on an internal scale check failure.
  fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError>;

  /// Rounds a nonzero coefficient to at most `digits` total coefficient digits under `mode`,
  /// leaving zero and shorter coefficients unchanged.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if reducing the scale (including a carry to
  /// `10^digits`) would fall below `i32::MIN`.
  fn round_significant(
    &self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError>;

  /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned sum exceeds `DIGITS`
  /// coefficient digits.
  fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self + rhs)` or `None` if exact addition fails.
  #[must_use]
  fn checked_add(&self, rhs: &Self) -> Option<Self>;

  /// Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] if an unsigned difference is negative, or
  /// [`DynamicDecimalError::OutOfRange`] if the aligned difference exceeds `DIGITS` coefficient
  /// digits.
  fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self - rhs)` or `None` if exact subtraction fails.
  #[must_use]
  fn checked_sub(&self, rhs: &Self) -> Option<Self>;

  /// Reverses the sign while preserving `self.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] for a nonzero unsigned value.
  fn try_neg(&self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(-self)` or `None` for a nonzero unsigned value.
  #[must_use]
  fn checked_neg(&self) -> Option<Self>;

  /// Returns the nonnegative magnitude while preserving `self.scale()`.
  #[must_use]
  fn abs(&self) -> Self;

  /// Sums an iterator left to right at each prefix's finest scale, returning `0` at scale `0` for
  /// an empty iterator and stopping at the first failing prefix.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on the first prefix whose exact aligned sum
  /// exceeds `DIGITS` coefficient digits.
  fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, DynamicDecimalError>
  where
    I::Item: Borrow<Self>;

  /// Returns `Some(sum)` or `None` if any prefix sum fails.
  #[must_use]
  fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
  where
    I::Item: Borrow<Self>;

  /// Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `self.scale() + rhs.scale()` lies outside
  /// `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact product
  /// exceeds `DIGITS` coefficient digits.
  fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self * rhs)` or `None` if exact multiplication fails.
  #[must_use]
  fn checked_mul(&self, rhs: &Self) -> Option<Self>;

  /// Multiplies `self` and `rhs` at full precision and rounds the exact product once to `scale`
  /// under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the rounded product exceeds `DIGITS`
  /// coefficient digits.
  fn mul_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError>;

  /// Raises `self` to a nonnegative integer `exponent`, returning `1` at scale `0` for
  /// `exponent == 0` (including `0^0`).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `exponent * self.scale()` lies outside
  /// `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact power exceeds
  /// `DIGITS` coefficient digits.
  fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self^exponent)` or `None` if exact exponentiation fails.
  #[must_use]
  fn checked_pow(&self, exponent: u32) -> Option<Self>;

  /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero, or
  /// [`DynamicDecimalError::OutOfRange`] if the rounded quotient at `scale` exceeds `DIGITS`
  /// coefficient digits.
  fn div_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
  #[must_use]
  fn checked_div_round(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self>;

  /// Computes the exact quotient `self / rhs` at `scale` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError>;

  /// Computes the exact terminating decimal quotient `self / rhs`, adding only the minimal
  /// fractional places beyond `self.scale() - rhs.scale()` required for termination.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::NonTerminating`],
  /// [`DynamicDecimalError::ScaleOutOfRange`], or [`DynamicDecimalError::OutOfRange`].
  fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
  #[must_use]
  fn checked_div_exact(&self, rhs: &Self) -> Option<Self>;

  /// Divides `self` by `rhs` and rounds once to precisely `digits` coefficient digits under `mode`
  /// (returning `0` at scale `0` when `self` is zero).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::ScaleOutOfRange`].
  fn div_significant(
    &self,
    rhs: &Self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError>;

  /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
  /// carrying the sign of `self` when nonzero.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero.
  fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError>;

  /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
  #[must_use]
  fn checked_rem(&self, rhs: &Self) -> Option<Self>;

  /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, returning the
  /// result at `step.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::InvalidStep`] if `step <= 0`, or
  /// [`DynamicDecimalError::OutOfRange`] if the quantized multiple exceeds `DIGITS` digits.
  fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError>;

  /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`.
  #[must_use]
  fn is_multiple_of(&self, step: &Self) -> bool;

  /// Builds a value from unsigned little-endian `u64` `magnitude` words, a `negative` sign flag,
  /// and `scale`.
  ///
  /// Trailing zero words are ignored, an empty or all-zero slice clears `negative` and yields zero
  /// at `scale`, and unsigned storages reject negative nonzero values before checking capacity.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] for a negative nonzero magnitude on an unsigned
  /// storage, or [`DynamicDecimalError::OutOfRange`] if the magnitude exceeds `10^DIGITS - 1`.
  fn from_le_words(
    magnitude: &[u64],
    negative: bool,
    scale: i32,
  ) -> Result<Self, DynamicDecimalError>;

  /// Returns the minimal number of little-endian `u64` words required to hold `|coefficient|`.
  ///
  /// Zero requires `0` words.
  #[must_use]
  fn magnitude_len(&self) -> usize;

  /// Copies the minimal little-endian `u64` words of `|coefficient|` into `words` and returns
  /// the number of words written without touching any trailing elements.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::BufferTooSmall`] without modifying `words` if
  /// `words.len() < self.magnitude_len()`.
  fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError>;

  /// Converts `self` to another [`VariableScale`] precision or storage, preserving both the exact
  /// coefficient and the scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] if `self` is negative and `U` is unsigned, or
  /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `U`'s capacity.
  fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError>;

  /// Converts a fixed [`Decimal`] into `Self` without rounding, preserving scale `F` (including
  /// for zeros).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] if `x` is negative and `Self` is unsigned, or
  /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `DIGITS` digits.
  fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>;

  /// Converts `self` into a fixed [`Decimal`] at scale `F` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>;

  /// Converts a [`Scaled`] fixed decimal into `Self` at `x.scale()` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  fn from_scaled<I, F, S>(x: &Scaled<Decimal<I, F, S>>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>;

  /// Converts `self` into a [`Scaled`] fixed decimal, preserving `self.scale()` as the
  /// presentation scale and requiring exact representation at `F`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`], [`DynamicDecimalError::Negative`],
  /// [`DynamicDecimalError::OutOfRange`], or [`DynamicDecimalError::Inexact`].
  fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>;

  /// Converts an exact integer `x` into `Self` at scale `0` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] if `x < 0` and `Self` is unsigned, or
  /// [`DynamicDecimalError::OutOfRange`] if `|x|` exceeds `10^DIGITS - 1`.
  fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError>;

  /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError>;

  /// Converts a finite [`BinaryFloat`] to its exact decimal value at the smallest nonnegative
  /// scale that represents its binary bits without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn exact_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError>;

  /// Converts a finite [`BinaryFloat`] to the shortest decimal that uniquely identifies it in its
  /// own format, without rounding or padding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn shortest_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError>;

  /// Rounds the exact binary value of a finite [`BinaryFloat`] once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn round_from_float<B: BinaryFloat>(
    x: B,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError>;

  /// Converts a finite `f64` to its exact decimal value without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn exact_from_f64(x: f64) -> Result<Self, DynamicDecimalError>;

  /// Converts a finite `f64` to the shortest decimal that uniquely identifies it in `f64`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn shortest_from_f64(x: f64) -> Result<Self, DynamicDecimalError>;

  /// Rounds the exact binary value of a finite `f64` once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
  /// [`DynamicDecimalError::OutOfRange`].
  fn round_from_f64(x: f64, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError>;

  /// Converts `self` directly into any [`BinaryFloat`] only when `B` represents the exact numeric
  /// value without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  fn exact_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError>;

  /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal of
  /// the nearest `HalfEven` candidate in `B`, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  fn shortest_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError>;

  /// Rounds `self` once directly into any [`BinaryFloat`] under `mode`, rejecting overflow.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
  fn round_to_float<B: BinaryFloat>(&self, mode: RoundingMode) -> Result<B, DynamicDecimalError>;

  /// Converts `self` directly into `f64` only when `f64` represents the exact numeric value.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  fn exact_to_f64(&self) -> Result<f64, DynamicDecimalError>;

  /// Converts `self` directly into `f64` on shortest-decimal agreement, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  fn shortest_to_f64(&self) -> Result<f64, DynamicDecimalError>;

  /// Rounds `self` once directly into `f64` under `mode`, rejecting overflow.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
  fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError>;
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
