//! Exact scale shifting and explicit single-pass rounding for [`DynamicDecimal<D, Growable>`].

use core::{cmp::Ordering, num::NonZeroU32};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::add_in_place,
  order::{count_digits, divisible_by_5_slice},
  text::take19,
  words::{POW10_U64, ensure, fits_decimal, scale_up, scaled_bits, space, trim_slice, trimmed_len},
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

/// Shifts a signed magnitude `(negative, words)` by `diff = target_scale - src_scale` decimal
/// places, enforcing `max_digits` and either requiring exactness (`mode == None`) or rounding once
/// under `mode`.
pub(crate) fn shift_growable_diff(
  negative: bool,
  words: &[u64],
  diff: i64,
  max_digits: u32,
  mode: Option<RoundingMode>,
) -> Result<Growable, DynamicDecimalError> {
  let words = trim_slice(words);
  if words.is_empty() {
    return Ok(Growable::zero());
  }

  if diff == 0 {
    if !fits_decimal(words, max_digits)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let mut out = space(words.len())?;
    out.copy_from_slice(words);
    return Ok(Growable::from_parts_raw(negative, words.len(), out));
  }

  if diff > 0 {
    let gap = u32::try_from(diff).unwrap_or(u32::MAX);
    // At least one digit stands before the zeros, and the digits are below the power that is left.
    if gap >= max_digits || !fits_decimal(words, max_digits - gap)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let (out, used) = scale_up(words, gap, scaled_bits(words, gap))?;
    return Ok(Growable::from_parts_raw(negative, used, out));
  }

  let len = count_digits(words)?;
  let drop = diff.unsigned_abs();
  if drop > u64::from(len) {
    let Some(m) = mode else {
      return Err(DynamicDecimalError::Inexact);
    };
    if rounding::increments(m, negative, false, Ordering::Less, false, true) {
      let mut out = space(1)?;
      out[0] = 1;
      return Ok(Growable::from_parts_raw(negative, 1, out));
    }
    return Ok(Growable::zero());
  }

  // 1 <= drop <= len.
  let mut scratch = space(words.len())?;
  scratch.copy_from_slice(words);
  let mut cur_len = words.len();
  let mut sticky = false;
  let mut remaining = drop as u32;

  while remaining > 19 {
    let (next_len, rem) = take19(&mut scratch, cur_len, 19);
    if rem != 0 {
      sticky = true;
    }
    cur_len = next_len;
    remaining -= 19;
  }

  let divisor = POW10_U64[remaining as usize];
  let (next_len, rem) = take19(&mut scratch, cur_len, remaining);
  cur_len = next_len;
  let lost = sticky || rem != 0;

  match mode {
    None => {
      if !fits_decimal(&scratch[..cur_len], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if lost {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok(Growable::from_parts_raw(negative, cur_len, scratch))
    }
    Some(m) => {
      let rest = divisor - rem;
      let half = if rem < rest {
        Ordering::Less
      } else if rem > rest || sticky {
        Ordering::Greater
      } else {
        Ordering::Equal
      };
      let q_odd = cur_len > 0 && (scratch[0] & 1) != 0;
      let q_05 = cur_len == 0 || divisible_by_5_slice(&scratch[..cur_len]);
      if rounding::increments(m, negative, !lost, half, q_odd, q_05) {
        add_one_in_place(&mut scratch, &mut cur_len)?;
      }
      if !fits_decimal(&scratch[..cur_len], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(Growable::from_parts_raw(negative, cur_len, scratch))
    }
  }
}

/// Shifts a growable decimal from `src_scale` to `target_scale`.
#[inline]
pub(crate) fn shift_growable(
  negative: bool,
  words: &[u64],
  src_scale: i32,
  target_scale: i32,
  max_digits: u32,
  mode: Option<RoundingMode>,
) -> Result<Growable, DynamicDecimalError> {
  shift_growable_diff(
    negative,
    words,
    i64::from(target_scale) - i64::from(src_scale),
    max_digits,
    mode,
  )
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
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(self.clone());
    }
    let len = count_digits(live)?;
    let p = digits.get();
    if p >= len {
      return Ok(self.clone());
    }
    let drop = len - p;
    let mut target_scale = i64::from(self.scale) - i64::from(drop);

    let mut scratch = space(live.len())?;
    scratch.copy_from_slice(live);
    let mut cur_len = live.len();
    let mut sticky = false;
    let mut remaining = drop;

    while remaining > 19 {
      let (next_len, rem) = take19(&mut scratch, cur_len, 19);
      if rem != 0 {
        sticky = true;
      }
      cur_len = next_len;
      remaining -= 19;
    }

    let divisor = POW10_U64[remaining as usize];
    let (next_len, rem) = take19(&mut scratch, cur_len, remaining);
    cur_len = next_len;
    let lost = sticky || rem != 0;
    let rest = divisor - rem;
    let half = if rem < rest {
      Ordering::Less
    } else if rem > rest || sticky {
      Ordering::Greater
    } else {
      Ordering::Equal
    };
    let negative = self.coefficient.is_negative();
    let q_odd = cur_len > 0 && (scratch[0] & 1) != 0;
    let q_05 = cur_len == 0 || divisible_by_5_slice(&scratch[..cur_len]);
    if rounding::increments(mode, negative, !lost, half, q_odd, q_05) {
      add_one_in_place(&mut scratch, &mut cur_len)?;
      if count_digits(&scratch[..cur_len])? > p {
        // Carry reached 10^p: drop one zero to 10^(p - 1) and decrease scale by 1.
        let (next_len, rem10) = take19(&mut scratch, cur_len, 1);
        debug_assert_eq!(rem10, 0);
        cur_len = next_len;
        target_scale -= 1;
      }
    }

    let checked_scale =
      i32::try_from(target_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(negative, cur_len, scratch),
      checked_scale,
    ))
  }
}
