//! Exact precision, fixed-decimal, integer, and binary floating-point bridges for
//! [`DynamicDecimal<D, Growable>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::add_in_place,
  order::{divisible_by_5_slice, with_stripped},
  round::{round_fraction, shift_growable, with_cut},
  text::{TEXT_BYTES, append19, with_digits},
  words::{fits_decimal, join_u128, mul_pow10_in_place, pow10_bits, trim_slice},
};
use crate::{
  BinaryFloat, Decimal, DynamicDecimal, DynamicDecimalError, RoundingMode, Scaled, VariableScale,
  decimal::{
    dynamic::{digits::strip_u128, fixed::fixed_parts, format::exponent_text},
    rounded,
  },
  float::dynamic::{
    binary_digits_room, exact_scale, finite_parts, finite_parts_f64, parse_f64_checked,
    parse_f64_exact, read_binary_digits, read_target_checked, read_target_exact, shortest_parts,
    shortest_parts_f64,
  },
  int::{float::FloatParts, work::with_scratch},
  integer::{
    DecimalInteger, build_expanded_growable_integer, build_integer, magnitude_words_growable,
  },
  layout::{Layout, LayoutDigits, Storage, StorageCore},
  rounding,
  width::Canonical,
};

/// Lends the exact live `u64` magnitude prefix of a growable coefficient for cross-type transfer.
#[inline]
pub(crate) fn transfer<T>(live: &[u64], f: impl FnOnce(&[u64]) -> T) -> T {
  f(trim_slice(live))
}

/// Imports nonzero binary `parts` at `scale` into a growable decimal: exactly, or with a `mode`
/// rounded once.
fn import_binary_parts<D>(
  parts: FloatParts<u128>,
  scale: i32,
  mode: Option<RoundingMode>,
) -> Result<DynamicDecimal<D, Growable>, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  // The digits are counted in a `usize`, which can have 16 bits.
  let most = D::U32.min(u32::try_from(usize::MAX).unwrap_or(u32::MAX));
  let room = binary_digits_room(parts, scale, most);
  let value = with_scratch::<u8, TEXT_BYTES, _>(room, |digits| {
    let read = read_binary_digits(parts, scale, most, true, digits)?;
    if read.lost && mode.is_none() {
      return Err(DynamicDecimalError::Inexact);
    }
    // Where no digit is lost, no mode rounds.
    let mode = mode.unwrap_or(RoundingMode::Down);
    if read.written == 0 {
      let unit = round_fraction(read.negative, read.half, mode);
      return Ok(Growable::from_words(read.negative, unit));
    }
    // The block has room for the zeros behind the digits, and for a carry to `10^total_digits`.
    let (mut words, used) = append19(digits, 0, read.written, read.total_digits as u32)?;
    let used = mul_pow10_in_place(&mut words, used, (read.total_digits - read.written) as u32);
    let odd = words[0] & 1 != 0;
    let ends05 = divisible_by_5_slice(&words[..used]);
    if rounding::increments(mode, read.negative, !read.lost, read.half, odd, ends05) {
      add_in_place(false, &mut words, false, &[1]);
    }
    Ok(Growable::from_parts_raw(read.negative, words.len(), words))
  })
  .ok_or(DynamicDecimalError::OutOfRange)??;
  // Only a carry passes the limit here.
  if !fits_decimal(value.live(), D::U32)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(DynamicDecimal::from_valid_parts(value, scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Converts `self` to another [`VariableScale`] precision or storage, preserving both the exact
  /// coefficient and the scale without normalizing or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`] if `self` is negative and `U` is unsigned, or
  /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `U`'s capacity.
  #[inline]
  pub fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
    transfer(self.coefficient.live(), |words| {
      U::from_le_words(words, self.coefficient.is_negative(), self.scale)
    })
  }

  /// Converts a fixed [`Decimal`] into `Self` without rounding, preserving scale `F` (including
  /// for zeros).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `DIGITS` digits.
  #[inline]
  pub fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    let (neg, mag16, scale) = fixed_parts(x);
    Self::from_le_words(&mag16, neg, scale)
  }

  /// Converts `self` into a fixed [`Decimal`] at scale `F` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  pub fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    if self.is_zero() {
      let inline = rounded::from_magnitude::<I, F, S, 16>(false, &[0; 16])
        .ok_or(DynamicDecimalError::OutOfRange)?;
      return Ok(Decimal::from_inline(inline));
    }
    let neg = self.coefficient.is_negative();
    if neg && !<S as StorageCore>::SIGNED {
      return Err(DynamicDecimalError::Negative);
    }
    let dst_scale = <(I, F) as LayoutDigits<S>>::FRACTION as i32;
    let dst_digits = <(I, F) as LayoutDigits<S>>::DIGITS;
    let (live, mut magnitude) = (self.coefficient.live(), [0_u64; 16]);
    let gap = dst_scale.abs_diff(self.scale);
    if dst_scale >= self.scale {
      if gap >= dst_digits || !fits_decimal(live, dst_digits - gap)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      // With its zeros the number is below `10^dst_digits`, which sixteen words hold.
      magnitude[..live.len()].copy_from_slice(live);
      mul_pow10_in_place(&mut magnitude, live.len(), gap);
    } else {
      let exact = with_cut(live, gap, |words, exact| {
        let Some(head) = magnitude.get_mut(..words.len()) else {
          return Err(DynamicDecimalError::OutOfRange);
        };
        head.copy_from_slice(words);
        Ok(exact)
      })?;
      if !fits_decimal(&magnitude, dst_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if !exact {
        return Err(DynamicDecimalError::Inexact);
      }
    }
    let inline = rounded::from_magnitude::<I, F, S, 16>(neg, &magnitude)
      .ok_or(DynamicDecimalError::OutOfRange)?;
    Ok(Decimal::from_inline(inline))
  }

  /// Converts a [`Scaled`] fixed decimal into `Self` at `x.scale()` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn from_scaled<I, F, S>(x: &Scaled<Decimal<I, F, S>>) -> Result<Self, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    let (neg, mag16, src_scale) = fixed_parts(x.value());
    let dst_scale = i32::from(x.scale());
    let coeff = shift_growable(
      neg,
      trim_slice(&mag16),
      src_scale,
      dst_scale,
      Self::DIGITS,
      None,
    )?;
    Ok(Self::from_valid_parts(coeff, dst_scale))
  }

  /// Converts `self` into a [`Scaled`] fixed decimal, preserving `self.scale()` as the
  /// presentation scale and requiring exact representation at `F`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`], [`DynamicDecimalError::Negative`],
  /// [`DynamicDecimalError::OutOfRange`], or [`DynamicDecimalError::Inexact`].
  pub fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
  where
    S: Storage,
    (I, F): Layout<S>,
  {
    let out_scale = u16::try_from(self.scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    let value = self.to_decimal::<I, F, S>()?;
    Ok(Scaled::new(value, out_scale))
  }

  /// Converts an exact integer `x` into `Self` at scale `0` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if `|x|` exceeds `10^DIGITS - 1`.
  pub fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
    // This bounds the length of `x` alone: no block has to hold so many words.
    let max_words = pow10_bits(Self::DIGITS).div_ceil(64) as usize;
    let (neg, words, used) = magnitude_words_growable(x, true, max_words)?;
    if used == 0 {
      return Ok(Self::zero());
    }
    if !fits_decimal(&words[..used], Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(neg, used, words),
      0,
    ))
  }

  /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
  ///
  /// Refusal order: negative nonzero values for unsigned targets return
  /// [`DynamicDecimalError::Negative`], then truncated integer range returns
  /// [`DynamicDecimalError::OutOfRange`], then any nonzero fractional digits return
  /// [`DynamicDecimalError::Inexact`].
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
  /// [`DynamicDecimalError::Inexact`].
  pub fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
    let live = self.coefficient.live();
    let neg = self.coefficient.is_negative();
    if live.is_empty() || self.scale == 0 {
      return build_integer(neg, live, false);
    }
    if self.scale > 0 {
      return with_cut(live, self.scale as u32, |words, exact| {
        build_integer(neg, words, !exact)
      });
    }
    let k = (-i64::from(self.scale)) as u64;
    build_expanded_growable_integer(neg, live, k)
  }

  /// Converts a finite [`BinaryFloat`] to its exact decimal value at the smallest nonnegative
  /// scale that represents its binary bits without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn exact_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
    let parts = finite_parts(x)?;
    if parts.significand == 0 {
      return Ok(Self::zero());
    }
    let scale = exact_scale(parts);
    import_binary_parts(parts, scale, None)
  }

  /// Converts a finite [`BinaryFloat`] to the shortest decimal that uniquely identifies it in its
  /// own format, without rounding or padding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn shortest_from_float<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
    let (neg, digits, scale) = shortest_parts(x)?;
    if digits == 0 {
      return Ok(Self::zero());
    }
    let words = [digits as u64, (digits >> 64) as u64];
    Self::from_le_words(&words, neg, scale)
  }

  /// Rounds the exact binary value of a finite [`BinaryFloat`] once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn round_from_float<B: BinaryFloat>(
    x: B,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let parts = finite_parts(x)?;
    if parts.significand == 0 {
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }
    import_binary_parts(parts, scale, Some(mode))
  }

  /// Converts a finite `f64` to its exact decimal value without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn exact_from_f64(x: f64) -> Result<Self, DynamicDecimalError> {
    let parts = finite_parts_f64(x)?;
    if parts.significand == 0 {
      return Ok(Self::zero());
    }
    let scale = exact_scale(parts);
    import_binary_parts(parts, scale, None)
  }

  /// Converts a finite `f64` to the shortest decimal that uniquely identifies it in `f64`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn shortest_from_f64(x: f64) -> Result<Self, DynamicDecimalError> {
    let (neg, digits, scale) = shortest_parts_f64(x)?;
    if digits == 0 {
      return Ok(Self::zero());
    }
    let words = [digits as u64, (digits >> 64) as u64];
    Self::from_le_words(&words, neg, scale)
  }

  /// Rounds the exact binary value of a finite `f64` once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::NotFinite`] or [`DynamicDecimalError::OutOfRange`].
  pub fn round_from_f64(
    x: f64,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let parts = finite_parts_f64(x)?;
    if parts.significand == 0 {
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }
    import_binary_parts(parts, scale, Some(mode))
  }

  /// Calls `f` with the nonzero `self` as `[-]<digits>e<exponent>`. `f` runs while working space is
  /// taken, so it asks for none itself.
  fn with_compact_text<T>(
    &self,
    f: impl FnOnce(&str) -> Result<T, DynamicDecimalError>,
  ) -> Result<T, DynamicDecimalError> {
    // `e-2147483647`
    const TAIL: usize = 12;
    with_digits(self.coefficient.live(), TAIL, |text, mut start| {
      let mut exponent = [0; TAIL];
      let exponent = exponent_text(&mut exponent, b'e', -i64::from(self.scale))
        .map_err(|_| DynamicDecimalError::InvalidSyntax)?;
      let digits_end = text.len() - TAIL;
      let end = digits_end + exponent.len();
      text[digits_end..end].copy_from_slice(exponent.as_bytes());
      if self.is_negative() {
        start -= 1;
        text[start] = b'-';
      }
      let text = core::str::from_utf8(&text[start..end]);
      f(text.map_err(|_| DynamicDecimalError::InvalidSyntax)?)
    })?
  }

  /// Tells whether the nonzero `self` equals the shortest decimal of a float, which is given by its
  /// sign, its digits and its scale.
  fn equals_shortest(&self, (negative, digits, scale): (bool, u128, i32)) -> bool {
    if digits == 0 || negative != self.is_negative() {
      return false;
    }
    let (digits, zeros) = strip_u128(digits, 38);
    let scale = i64::from(scale) - i64::from(zeros);
    with_stripped(self.coefficient.live(), u32::MAX, |words, zeros| {
      i64::from(self.scale) - i64::from(zeros) == scale
        && words.len() <= 2
        && join_u128(words) == digits
    })
  }

  /// Converts `self` directly into any [`BinaryFloat`] only when `B` represents the exact numeric
  /// value without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn exact_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(B::ZERO);
    }
    self.with_compact_text(read_target_exact)
  }

  /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal of
  /// the nearest `HalfEven` candidate in `B`, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn shortest_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(B::ZERO);
    }
    let candidate: B =
      self.with_compact_text(|text| read_target_checked(text, RoundingMode::HalfEven))?;
    if self.equals_shortest(shortest_parts(candidate)?) {
      Ok(candidate)
    } else {
      Err(DynamicDecimalError::Inexact)
    }
  }

  /// Rounds `self` once directly into any [`BinaryFloat`] under `mode`, rejecting overflow.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
  pub fn round_to_float<B: BinaryFloat>(
    &self,
    mode: RoundingMode,
  ) -> Result<B, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(B::ZERO);
    }
    self.with_compact_text(|text| read_target_checked(text, mode))
  }

  /// Converts `self` directly into `f64` only when `f64` represents the exact numeric value.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn exact_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(0.0);
    }
    self.with_compact_text(parse_f64_exact)
  }

  /// Converts `self` directly into `f64` on shortest-decimal agreement, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn shortest_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(0.0);
    }
    let candidate =
      self.with_compact_text(|text| parse_f64_checked(text, RoundingMode::HalfEven))?;
    if self.equals_shortest(shortest_parts_f64(candidate)?) {
      Ok(candidate)
    } else {
      Err(DynamicDecimalError::Inexact)
    }
  }

  /// Rounds `self` once directly into `f64` under `mode`, rejecting overflow.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
  pub fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
    if self.is_zero() {
      return Ok(0.0);
    }
    self.with_compact_text(|text| parse_f64_checked(text, mode))
  }
}
