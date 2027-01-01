//! Exact scale shifting and explicit single-pass rounding for [`DynamicDecimal<D, Growable>`].

use core::{cmp::Ordering, num::NonZeroU32};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::add_in_place,
  order::{count_digits, digits_exceed, divisible_by_5_slice},
  text::take19,
  words::{
    POW10_U64, cmp_pow10, ensure, fits_decimal, scale_up, scaled_bits, space, trailing_zero_bits,
    trim_slice, trimmed_len, with_space,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode, int::work::WorkBuf, rounding, width::Canonical,
};

/// Adds `1` to `buf[..*used]` in place with carry across all live words, growing through guarded
/// replacement if the carry extends past `buf.len()`.
pub(crate) fn add_one_in_place(
  buf: &mut WorkBuf<u64>,
  used: &mut usize,
) -> Result<(), DynamicDecimalError> {
  if *used == 0 {
    ensure(buf, 0, 1)?;
    buf[0] = 1;
    *used = 1;
    return Ok(());
  }
  let mut carry = 1_u64;
  for slot in &mut buf[..*used] {
    let (next, overflow) = slot.overflowing_add(carry);
    *slot = next;
    if !overflow {
      return Ok(());
    }
    carry = 1;
  }
  let next_used = used.checked_add(1).ok_or(DynamicDecimalError::OutOfRange)?;
  ensure(buf, *used, next_used)?;
  buf[*used] = 1;
  *used = next_used;
  Ok(())
}

/// Returns the magnitude to which `mode` rounds a value between zero and one unit: zero or one.
/// `half` compares the value with half a unit.
pub(crate) const fn round_fraction(
  negative: bool,
  half: Ordering,
  mode: RoundingMode,
) -> &'static [u64] {
  if rounding::increments(mode, negative, false, half, false, true) {
    &[1]
  } else {
    &[]
  }
}

/// Divides `words[..used]` by `10^drop` in place: cut to an integer, or with a `mode` rounded once.
/// Returns the new length, and whether nothing but zeros went.
///
/// `drop` is not zero. `words` is not empty, and zero from `used` on. At the end it is zero from
/// the new length on.
pub(crate) fn cut_digits(
  negative: bool,
  words: &mut [u64],
  mut used: usize,
  mut drop: u32,
  mode: Option<RoundingMode>,
) -> (usize, bool) {
  let mut sticky = false;
  while drop > 19 {
    let (next, rem) = take19(words, used, 19);
    sticky |= rem != 0;
    used = next;
    drop -= 19;
  }
  let (mut used, rem) = take19(words, used, drop);
  let exact = rem == 0 && !sticky;
  if let (Some(mode), false) = (mode, exact) {
    // `rem` has the highest digits that go. If any below them was not zero, a half there is more
    // than a half.
    let rest = POW10_U64[drop as usize] - rem;
    let half = rem.cmp(&rest).then(if sticky {
      Ordering::Greater
    } else {
      Ordering::Equal
    });
    let odd = words[0] & 1 != 0;
    let ends05 = matches!(mode, RoundingMode::Up05) && divisible_by_5_slice(&words[..used]);
    if rounding::increments(mode, negative, false, half, odd, ends05) {
      // A digit has gone, so that the words that held the number hold the carry too.
      add_in_place(false, words, false, &[1]);
      used = trimmed_len(words);
    }
  }
  (used, exact)
}

/// Calls `f` with `words / 10^drop` cut to an integer, and with whether nothing but zeros went, for
/// a trimmed nonzero magnitude and a `drop` that is not zero. `f` runs while working space is
/// taken, so it asks for none itself.
pub(crate) fn with_cut<T>(
  words: &[u64],
  drop: u32,
  f: impl FnOnce(&[u64], bool) -> Result<T, DynamicDecimalError>,
) -> Result<T, DynamicDecimalError> {
  // With fewer than `drop` digits it is below a tenth of a unit. The `1` counts for one digit.
  if !digits_exceed(words, &[1], i64::from(drop))? {
    return f(&[], false);
  }
  with_space(words.len(), |cut| {
    cut.copy_from_slice(words);
    let (used, exact) = cut_digits(false, cut, words.len(), drop, None);
    f(&cut[..used], exact)
  })
}

/// Shifts a signed magnitude from `src_scale` to `target_scale` in the block of the result, which
/// has at most `max_digits` digits. With a `mode` it is rounded once, and without one it is exact.
pub(crate) fn shift_growable(
  negative: bool,
  words: &[u64],
  src_scale: i32,
  target_scale: i32,
  max_digits: u32,
  mode: Option<RoundingMode>,
) -> Result<Growable, DynamicDecimalError> {
  let words = trim_slice(words);
  if words.is_empty() {
    return Ok(Growable::zero());
  }
  let gap = target_scale.abs_diff(src_scale);
  if target_scale >= src_scale {
    // At least one digit stands before the zeros, and the digits are below the power that is left.
    if gap >= max_digits || !fits_decimal(words, max_digits - gap)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let (scaled, used) = scale_up(words, gap, scaled_bits(words, gap))?;
    return Ok(Growable::from_parts_raw(negative, used, scaled));
  }
  // With fewer than `gap` digits it is below a tenth of a unit. The `1` counts for one digit.
  if !digits_exceed(words, &[1], i64::from(gap))? {
    let mode = mode.ok_or(DynamicDecimalError::Inexact)?;
    let unit = round_fraction(negative, Ordering::Less, mode);
    return Ok(Growable::from_words(negative, unit));
  }
  let mut cut = space(words.len())?;
  cut.copy_from_slice(words);
  let (used, exact) = cut_digits(negative, &mut cut, words.len(), gap, mode);
  if !fits_decimal(&cut[..used], max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if mode.is_none() && !exact {
    return Err(DynamicDecimalError::Inexact);
  }
  Ok(Growable::from_parts_raw(negative, used, cut))
}

/// Turns a `value` of `10^digits`, to which rounding can carry a number of `digits` digits, into
/// `10^(digits - 1)`, and tells whether it was that. Its scale is one less then.
pub(crate) fn drop_carry(value: &mut Growable, digits: u32) -> Result<bool, DynamicDecimalError> {
  // The power ends in exactly `digits` zero bits. Hardly any other value does, so few are compared.
  let carried = trailing_zero_bits(value.live()) == u64::from(digits)
    && cmp_pow10(value.live(), digits)?.is_eq();
  if carried {
    (value.used, _) = take19(&mut value.words, value.used, 1);
  }
  Ok(carried)
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Changes the scale to `scale` without rounding, padding or dropping only trailing zeros.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::Inexact`] if lowering the scale would discard nonzero digits,
  /// or [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS` digits.
  pub fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
    if scale == self.scale {
      return Ok(self.clone());
    }
    let coeff = shift_growable(
      self.coefficient.is_negative(),
      self.coefficient.live(),
      self.scale,
      scale,
      Self::DIGITS,
      None,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Changes the scale to `scale`, rounding once under `mode` when reducing scale.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS`
  /// coefficient digits.
  pub fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    if scale == self.scale {
      return Ok(self.clone());
    }
    let coeff = shift_growable(
      self.coefficient.is_negative(),
      self.coefficient.live(),
      self.scale,
      scale,
      Self::DIGITS,
      Some(mode),
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Rounds to an integer at scale `0` under `mode`, expanding if `self.scale() < 0`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if expanding from a negative scale exceeds
  /// `DIGITS` coefficient digits.
  #[inline]
  pub fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    self.rescale(0, mode)
  }

  /// Rounds to at most `places` decimal places under `mode` without padding shorter scales.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError`] only on an internal scale check failure.
  pub fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    let target = if i64::from(self.scale) < i64::from(places) {
      self.scale
    } else {
      places as i32
    };
    self.rescale(target, mode)
  }

  /// Rounds a nonzero coefficient to at most `digits` total coefficient digits under `mode`,
  /// leaving zero and shorter coefficients unchanged.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if reducing the scale (including a carry to
  /// `10^digits`) would fall below `i32::MIN`.
  pub fn round_significant(
    &self,
    digits: NonZeroU32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let p = digits.get();
    // Zero counts as one digit.
    let len = count_digits(self.coefficient.live())?;
    if len <= p {
      return Ok(self.clone());
    }
    let scale = self
      .scale
      .checked_sub_unsigned(len - p)
      .ok_or(DynamicDecimalError::ScaleOutOfRange)?;
    let mut rounded = self.rescale(scale, mode)?;
    if drop_carry(&mut rounded.coefficient, p)? {
      rounded.scale = scale
        .checked_sub(1)
        .ok_or(DynamicDecimalError::ScaleOutOfRange)?;
    }
    Ok(rounded)
  }
}
