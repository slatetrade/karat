//! Exact precision, fixed-decimal, integer, and binary floating-point bridges for
//! [`DynamicDecimal<D, Growable>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  order::{count_digits, divisible_by_5_slice, strip_growable},
  round::{add_one_in_place, shift_growable, with_cut},
  text::append19,
  words::{
    byte_space, fits_decimal, format_mag_digits, mul_pow10_assign, mul_pow10_in_place, room,
    trim_slice,
  },
};
use crate::{
  BinaryFloat, Decimal, DynamicDecimal, DynamicDecimalError, RoundingMode, Scaled, VariableScale,
  decimal::{
    dynamic::{digits::strip_u128, fixed::fixed_parts, float::out::write_compact},
    rounded,
  },
  float::dynamic::{
    BinaryDigits, exact_scale, finite_parts, finite_parts_f64, parse_f64_checked, parse_f64_exact,
    read_binary_digits_alloc, read_target_checked, read_target_exact, shortest_parts,
    shortest_parts_f64,
  },
  int::{self, float::FloatParts, work::WorkBuf},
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

/// Formats nonzero growable parts `(negative, live, scale)` as compact ASCII `[-]<digits>e<exp>`
/// in guarded bytes of length at most `digits.len() + 13`.
fn compact_text_growable(
  negative: bool,
  live: &[u64],
  scale: i32,
) -> Result<(WorkBuf<u8>, usize), DynamicDecimalError> {
  debug_assert!(!live.is_empty());
  if live.len() == 1 {
    let mut digit_buf = [0_u8; 20];
    let start = int::u64::write_digits(live[0], &mut digit_buf);
    let digits = &digit_buf[start..];
    let mut out = byte_space(digits.len() + 13)?;
    let len = write_compact(negative, digits, 0, scale, &mut out);
    return Ok((out, len));
  }
  let (digit_buf, start) = format_mag_digits(live)?;
  let digits = &digit_buf[start..];
  let cap = digits
    .len()
    .checked_add(13)
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let mut out = byte_space(cap)?;
  let len = write_compact(negative, digits, 0, scale, &mut out);
  Ok((out, len))
}

/// Returns `true` iff nonzero growable `(self_neg, live, self_scale)` equals the candidate binary
/// float's shortest decimal pair `(cand_neg, cand_digits, cand_scale)` numerically, ignoring
/// trailing zeros.
fn shortest_agrees_growable(
  self_neg: bool,
  live: &[u64],
  self_scale: i32,
  cand: (bool, u128, i32),
) -> Result<bool, DynamicDecimalError> {
  let (cand_neg, cand_digits, cand_scale) = cand;
  if cand_digits == 0 || cand_neg != self_neg {
    return Ok(false);
  }
  let len = count_digits(live)?;
  let (a_norm, a_used, a_drop) = strip_growable(live, len)?;
  let a_scale = i64::from(self_scale) - i64::from(a_drop);
  let (b_mag, b_drop) = strip_u128(cand_digits, 38);
  let b_scale = i64::from(cand_scale) - i64::from(b_drop);
  if a_scale != b_scale || a_used > 2 {
    return Ok(false);
  }
  let a_low = u128::from(a_norm[0])
    | if a_used > 1 {
      u128::from(a_norm[1]) << 64
    } else {
      0
    };
  Ok(a_low == b_mag)
}

/// Converts streamed binary float decimal digits into a validated [`Growable`] coefficient at
/// `scale`, either requiring exactness (`mode == None`) or rounding once under `mode`.
fn finish_binary_growable(
  bd: BinaryDigits,
  digits: &[u8],
  mode: Option<RoundingMode>,
  max_digits: u32,
) -> Result<Growable, DynamicDecimalError> {
  let (mut words, mut used) = if bd.written == 0 {
    (WorkBuf::default(), 0_usize)
  } else {
    append19(digits, 0, bd.written, bd.written as u32)?
  };

  let trailing = bd.total_digits - bd.written;
  if trailing > 0 && used > 0 {
    let total_u32 = u32::try_from(bd.total_digits).map_err(|_| DynamicDecimalError::OutOfRange)?;
    let cap = room(total_u32)?.max(used);
    super::words::ensure(&mut words, used, cap)?;
    mul_pow10_assign(&mut words, &mut used, trailing as u32)?;
  }

  match mode {
    None => {
      if bd.lost {
        return Err(DynamicDecimalError::Inexact);
      }
      if !fits_decimal(&words[..used], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(Growable::from_parts_raw(bd.negative, used, words))
    }
    Some(m) => {
      let odd = used > 0 && (words[0] & 1) != 0;
      let ends05 = used == 0 || divisible_by_5_slice(&words[..used]);
      if rounding::increments(m, bd.negative, !bd.lost, bd.half, odd, ends05) {
        add_one_in_place(&mut words, &mut used)?;
      }
      if !fits_decimal(&words[..used], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(Growable::from_parts_raw(bd.negative, used, words))
    }
  }
}

/// Imports finite binary `parts` at `scale` into a growable decimal with optional single rounding.
fn import_binary_parts<D>(
  parts: FloatParts<u128>,
  scale: i32,
  mode: Option<RoundingMode>,
) -> Result<DynamicDecimal<D, Growable>, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let (bd, digit_buf) = read_binary_digits_alloc(parts, scale, D::U32, true)?;
  let coeff = finish_binary_growable(bd, &digit_buf, mode, D::U32)?;
  Ok(DynamicDecimal::from_valid_parts(coeff, scale))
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
    let max_words = room(Self::DIGITS)?;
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

  /// Converts `self` directly into any [`BinaryFloat`] only when `B` represents the exact numeric
  /// value without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn exact_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(B::ZERO);
    }
    let (buf, len) = compact_text_growable(self.coefficient.is_negative(), live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    read_target_exact(text)
  }

  /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal of
  /// the nearest `HalfEven` candidate in `B`, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn shortest_to_float<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(B::ZERO);
    }
    let neg = self.coefficient.is_negative();
    let (buf, len) = compact_text_growable(neg, live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    let candidate: B = read_target_checked(text, RoundingMode::HalfEven)?;
    let cand_parts = shortest_parts(candidate)?;
    if shortest_agrees_growable(neg, live, self.scale, cand_parts)? {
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
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(B::ZERO);
    }
    let (buf, len) = compact_text_growable(self.coefficient.is_negative(), live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    read_target_checked(text, mode)
  }

  /// Converts `self` directly into `f64` only when `f64` represents the exact numeric value.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn exact_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(0.0_f64);
    }
    let (buf, len) = compact_text_growable(self.coefficient.is_negative(), live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    parse_f64_exact(text)
  }

  /// Converts `self` directly into `f64` on shortest-decimal agreement, ignoring trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
  pub fn shortest_to_f64(&self) -> Result<f64, DynamicDecimalError> {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(0.0_f64);
    }
    let neg = self.coefficient.is_negative();
    let (buf, len) = compact_text_growable(neg, live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    let candidate = parse_f64_checked(text, RoundingMode::HalfEven)?;
    let cand_parts = shortest_parts_f64(candidate)?;
    if shortest_agrees_growable(neg, live, self.scale, cand_parts)? {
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
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(0.0_f64);
    }
    let (buf, len) = compact_text_growable(self.coefficient.is_negative(), live, self.scale)?;
    let text = core::str::from_utf8(&buf[..len]).map_err(|_| DynamicDecimalError::InvalidSyntax)?;
    parse_f64_checked(text, mode)
  }
}
