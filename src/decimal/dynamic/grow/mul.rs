//! Exact and single-rounded multiplication for [`DynamicDecimal<D, Growable>`].

use core::cmp::Ordering;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  ops::{from_stage, stage_mul},
  order::digits_exceed,
  round::cut_digits,
  words::{
    bit_length, cmp_pow10_in_place, fits_decimal, mul_pow10_in_place, pow10_bits, scaled_bits,
    space, trim_slice, trimmed_len, with_space, words_for,
  },
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode,
  int::{unsigned::b64, work::WorkBuf},
  rounding,
  width::Canonical,
};

/// Writes `a * b` over all of `out`, which has as many words as both together, and returns its
/// length. Neither is empty.
pub(crate) fn multiply(out: &mut [u64], a: &[u64], b: &[u64]) -> usize {
  let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
  b64::multiply_basecase(out, a, b);
  trimmed_len(out)
}

/// Returns `a * b` and its length in a block that becomes a value, or in none for zero.
pub(crate) fn full_product(
  a: &[u64],
  b: &[u64],
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  if a.is_empty() || b.is_empty() {
    return Ok((WorkBuf::default(), 0));
  }
  let mut product = space(a.len() + b.len())?;
  let used = multiply(&mut product, a, b);
  Ok((product, used))
}

/// Multiplies two trimmed unsigned magnitudes and enforces `< 10^max_digits`, rejecting proven
/// digit-count overflow before allocating product scratch.
pub(crate) fn checked_mul_mag(
  a: &[u64],
  b: &[u64],
  max_digits: u32,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  if a.is_empty() || b.is_empty() {
    return Ok((WorkBuf::default(), 0));
  }
  let la = count_digits(a)?;
  let lb = count_digits(b)?;
  if u64::from(la) + u64::from(lb) - 1 > u64::from(max_digits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let (prod, used) = full_product(a, b)?;
  if !fits_decimal(&prod[..used], max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((prod, used))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `self.scale() + rhs.scale()` lies
  /// outside `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact
  /// product exceeds `DIGITS` coefficient digits.
  pub fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    from_stage(|words| stage_mul(self, rhs, words))
  }

  /// Returns `Some(self * rhs)` or `None` if exact multiplication fails.
  #[must_use]
  #[inline]
  pub fn checked_mul(&self, rhs: &Self) -> Option<Self> {
    self.try_mul(rhs).ok()
  }

  /// Multiplies `self` and `rhs` at full precision and rounds the exact product once to `scale`
  /// under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the rounded product exceeds `DIGITS`
  /// coefficient digits.
  pub fn mul_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    if self.is_zero() || rhs.is_zero() {
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }
    let (a, b) = (self.coefficient.live(), rhs.coefficient.live());
    let negative = self.coefficient.is_negative() != rhs.coefficient.is_negative();
    let diff = i64::from(scale) - i64::from(self.scale) - i64::from(rhs.scale);
    // A product has as many digits as its factors have together, or one less.
    if digits_exceed(a, b, i64::from(Self::DIGITS) + 1 - diff)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let len = a.len() + b.len();
    // What the mode makes of a product below half a unit.
    let tiny = || {
      let up = rounding::increments(mode, negative, false, Ordering::Less, false, true);
      let unit: &[u64] = if up { &[1] } else { &[] };
      Growable::from_words(negative, unit)
    };
    let value = if diff >= 0 {
      // The product gets its zeros in the block of the result, if they fit.
      let gap = diff as u32;
      let room = match gap {
        0 => len,
        _ => words_for(bit_length(a) + scaled_bits(b, gap))?.max(len),
      };
      let mut out = space(room)?;
      let used = multiply(&mut out[..len], a, b);
      if !fits_decimal(&out[..used], Self::DIGITS - gap)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let used = mul_pow10_in_place(&mut out, used, gap);
      Growable::from_parts_raw(negative, used, out)
    } else if bit_length(a) + bit_length(b) <= pow10_bits((-diff - 1) as u32)
      || !digits_exceed(a, b, -diff - 1)?
    {
      // With no more bits than a tenth of a unit it is below a fifth of one, and with fewer digits
      // below a tenth. The cast can only lower the bound.
      tiny()
    } else {
      let drop = (-diff) as u32;
      with_space(len, |words| {
        let used = multiply(words, a, b);
        // The product can have one bit less than its factors have together.
        if bit_length(&words[..used]) <= pow10_bits(drop - 1) {
          return Ok(tiny());
        }
        let (used, _) = cut_digits(negative, words, used, drop, Some(mode));
        let words = &words[..used];
        if cmp_pow10_in_place(words, Self::DIGITS).is_some_and(Ordering::is_ge) {
          return Err(DynamicDecimalError::OutOfRange);
        }
        Ok(Growable::from_words(negative, words))
      })?
    };
    if diff < 0 && !fits_decimal(value.live(), Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    Ok(Self::from_valid_parts(value, scale))
  }
}
