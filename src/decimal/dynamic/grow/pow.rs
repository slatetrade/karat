//! Exact nonnegative integer powers for [`DynamicDecimal<D, Growable>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  mul::checked_mul_mag,
  words::{bit_length, space},
};
use crate::{DynamicDecimal, DynamicDecimalError, width::Canonical};

/// Raises `(neg, live)` at `scale` to `exponent` under digit cap `max_digits` without allocating
/// on an unchecked exponent.
fn pow_growable(
  neg: bool,
  live: &[u64],
  scale: i32,
  exponent: u32,
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  if exponent == 0 {
    return Ok((Growable::one()?, 0));
  }
  let target_scale = i64::from(scale) * i64::from(exponent);
  let checked_scale =
    i32::try_from(target_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  if live.is_empty() {
    return Ok((Growable::zero(), checked_scale));
  }
  let result_neg = neg && (exponent & 1) != 0;
  if live.len() == 1 && live[0] == 1 {
    let mut one = space(1)?;
    one[0] = 1;
    return Ok((Growable::from_parts_raw(result_neg, 1, one), checked_scale));
  }
  if exponent == 1 {
    let mut copy = space(live.len())?;
    copy.copy_from_slice(live);
    return Ok((
      Growable::from_parts_raw(neg, live.len(), copy),
      checked_scale,
    ));
  }

  // |c| >= 2^(bits - 1) >= 2, and 10^D < 2^ceil(3322 * D / 1000). Reject guaranteed overflow
  // before allocating any scratch.
  let min_bits = bit_length(live) - 1;
  let max_bits = (u64::from(max_digits) * 3322).div_ceil(1000);
  if min_bits.saturating_mul(u64::from(exponent)) >= max_bits {
    return Err(DynamicDecimalError::OutOfRange);
  }

  let mut base = space(live.len())?;
  base.copy_from_slice(live);
  let mut base_used = live.len();

  let mut acc = space(1)?;
  acc[0] = 1;
  let mut acc_used = 1_usize;

  let mut exp = exponent;
  loop {
    if (exp & 1) != 0 {
      (acc, acc_used) = checked_mul_mag(&acc[..acc_used], &base[..base_used], max_digits)?;
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    (base, base_used) = checked_mul_mag(&base[..base_used], &base[..base_used], max_digits)?;
  }

  Ok((
    Growable::from_parts_raw(result_neg, acc_used, acc),
    checked_scale,
  ))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Raises `self` to a nonnegative integer `exponent`, returning `1` at scale `0` for
  /// `exponent == 0` (including `0^0`).
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `exponent * self.scale()` lies outside
  /// `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact power exceeds
  /// `DIGITS` coefficient digits.
  pub fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = pow_growable(
      self.coefficient.is_negative(),
      self.coefficient.live(),
      self.scale,
      exponent,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self^exponent)` or `None` if exact exponentiation fails.
  #[must_use]
  #[inline]
  pub fn checked_pow(&self, exponent: u32) -> Option<Self> {
    self.try_pow(exponent).ok()
  }
}
