//! Exact and single-rounded multiplication for [`DynamicDecimal<D, Growable>`].

use core::cmp::Ordering;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  order::count_digits,
  round::shift_growable_diff,
  words::{fits_decimal, space, trim_slice, trimmed_len},
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode,
  int::{self, work::WorkBuf},
  rounding,
  width::Canonical,
};

/// Computes the exact unsigned product `a * b` in guarded words using `b64::multiply_basecase`,
/// placing the longer operand first and trimming high zero words.
pub(crate) fn full_product(
  a: &[u64],
  b: &[u64],
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  if a.is_empty() || b.is_empty() {
    return Ok((WorkBuf::default(), 0));
  }
  let (ap, bp) = if a.len() >= b.len() { (a, b) } else { (b, a) };
  let prod_len = ap
    .len()
    .checked_add(bp.len())
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let mut prod = space(prod_len)?;
  int::unsigned::b64::multiply_basecase(&mut prod, ap, bp);
  let used = trimmed_len(&prod);
  Ok((prod, used))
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
    let scale_wide = i64::from(self.scale) + i64::from(rhs.scale);
    let scale = i32::try_from(scale_wide).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    if self.is_zero() || rhs.is_zero() {
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }
    let (prod, used) = checked_mul_mag(
      self.coefficient.live(),
      rhs.coefficient.live(),
      Self::DIGITS,
    )?;
    let neg = self.coefficient.is_negative() ^ rhs.coefficient.is_negative();
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(neg, used, prod),
      scale,
    ))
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
    let a = self.coefficient.live();
    let b = rhs.coefficient.live();
    let neg = self.coefficient.is_negative() ^ rhs.coefficient.is_negative();
    let exact_scale = i64::from(self.scale) + i64::from(rhs.scale);
    let diff = i64::from(scale) - exact_scale;

    let la = count_digits(a)?;
    let lb = count_digits(b)?;
    let min_digits = i64::from(la) + i64::from(lb) - 1;
    let max_digits_prod = u64::from(la) + u64::from(lb);

    if min_digits + diff > i64::from(Self::DIGITS) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    if diff < 0 && diff.unsigned_abs() > max_digits_prod {
      if rounding::increments(mode, neg, false, Ordering::Less, false, true) {
        let mut out = space(1)?;
        out[0] = 1;
        return Ok(Self::from_valid_parts(
          Growable::from_parts_raw(neg, 1, out),
          scale,
        ));
      }
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }

    let (prod, used) = full_product(a, b)?;
    let coeff = shift_growable_diff(neg, &prod[..used], diff, Self::DIGITS, Some(mode))?;
    Ok(Self::from_valid_parts(coeff, scale))
  }
}
