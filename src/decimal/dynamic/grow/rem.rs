//! Exact truncating remainder (`try_rem`, `checked_rem`), single-round tick quantization
//! (`quantize`), and exact tick divisibility (`is_multiple_of`) for
//! [`DynamicDecimal<D, Growing>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growing,
  div::{divide, quotient_raw_growing},
  mul::{checked_mul_mag, full_product},
  order::count_digits,
  words::{fits_decimal, mul_pow10_assign, room_u64, space, trim_slice},
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode, int::work::WorkBuf, width::Canonical,
};

/// Computes `(x * y) % m` for trimmed unsigned magnitudes with nonzero `m` (`x, y < m`).
fn mod_mul(x: &[u64], y: &[u64], m: &[u64]) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  if x.is_empty() || y.is_empty() {
    return Ok((WorkBuf::default(), 0));
  }
  let (prod, prod_used) = full_product(x, y)?;
  let (_, _, r, r_used) = divide(&prod[..prod_used], m)?;
  Ok((r, r_used))
}

/// Computes the exact unsigned remainder magnitude of `a @ a_scale % b @ b_scale` at
/// `max(a_scale, b_scale)` for trimmed `a` and nonzero trimmed `b`.
pub(crate) fn rem_scaled(
  a: &[u64],
  a_scale: i32,
  b: &[u64],
  b_scale: i32,
  max_digits: u32,
) -> Result<(WorkBuf<u64>, usize, i32), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  debug_assert!(!b.is_empty());

  let target_scale = a_scale.max(b_scale);
  if a.is_empty() {
    return Ok((WorkBuf::default(), 0, target_scale));
  }

  if a_scale >= b_scale {
    let gap = (i64::from(a_scale) - i64::from(b_scale)) as u64;
    if gap == 0 {
      let (_, _, r, r_used) = divide(a, b)?;
      return Ok((r, r_used, target_scale));
    }
    let la = count_digits(a)?;
    let lb = count_digits(b)?;
    if u64::from(lb) + gap > u64::from(la) {
      // `b * 10^gap >= 10^(lb - 1 + gap) >= 10^la > a`, so `a % (b * 10^gap) == a`.
      let mut copy = space(a.len())?;
      copy.copy_from_slice(a);
      return Ok((copy, a.len(), target_scale));
    }
    let cap = room_u64(u64::from(lb) + gap)?.max(b.len());
    let mut den = space(cap)?;
    den[..b.len()].copy_from_slice(b);
    let mut den_used = b.len();
    mul_pow10_assign(&mut den, &mut den_used, gap as u32)?;
    let (_, _, r, r_used) = divide(a, &den[..den_used])?;
    return Ok((r, r_used, target_scale));
  }

  // `a_scale < b_scale`: compute `(a * 10^(b_scale - a_scale)) % b`.
  if b.len() == 1 && b[0] == 1 {
    return Ok((WorkBuf::default(), 0, target_scale));
  }
  let gap = (i64::from(b_scale) - i64::from(a_scale)) as u64;
  if gap <= u64::from(max_digits) {
    let la = count_digits(a)?;
    let cap = room_u64(u64::from(la) + gap)?.max(a.len());
    let mut num = space(cap)?;
    num[..a.len()].copy_from_slice(a);
    let mut num_used = a.len();
    mul_pow10_assign(&mut num, &mut num_used, gap as u32)?;
    let (_, _, r, r_used) = divide(&num[..num_used], b)?;
    return Ok((r, r_used, target_scale));
  }

  let (_, _, mut ans, mut ans_used) = divide(a, b)?;
  if ans_used == 0 {
    return Ok((WorkBuf::default(), 0, target_scale));
  }
  let ten = [10_u64];
  let (_, _, mut base, mut base_used) = divide(&ten, b)?;
  let mut exp = gap as u32;
  loop {
    if (exp & 1) != 0 {
      (ans, ans_used) = mod_mul(&ans[..ans_used], &base[..base_used], b)?;
      if ans_used == 0 {
        return Ok((WorkBuf::default(), 0, target_scale));
      }
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    (base, base_used) = mod_mul(&base[..base_used], &base[..base_used], b)?;
  }
  Ok((ans, ans_used, target_scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
  /// carrying the sign of `self` when nonzero.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero.
  pub fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    if rhs.is_zero() {
      return Err(DynamicDecimalError::DivisionByZero);
    }
    let (r, r_used, scale) = rem_scaled(
      self.coefficient.live(),
      self.scale,
      rhs.coefficient.live(),
      rhs.scale,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(
      Growing::from_parts_raw(self.coefficient.is_negative(), r_used, r),
      scale,
    ))
  }

  /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
  #[must_use]
  #[inline]
  pub fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    self.try_rem(rhs).ok()
  }

  /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, returning the
  /// result at `step.scale()`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::InvalidStep`] if `step <= 0` (even when `self` is zero), or
  /// [`DynamicDecimalError::OutOfRange`] if the quantized multiple exceeds `DIGITS` coefficient
  /// digits.
  pub fn quantize(&self, step: &Self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
    if step.is_zero() || step.is_negative() {
      return Err(DynamicDecimalError::InvalidStep);
    }
    if self.is_zero() {
      return Ok(Self::from_valid_parts(Growing::zero(), step.scale));
    }
    let neg = self.coefficient.is_negative();
    let shift = i64::from(step.scale) - i64::from(self.scale);
    let (q, q_used) = quotient_raw_growing(
      neg,
      self.coefficient.live(),
      step.coefficient.live(),
      shift,
      Some(mode),
      Self::DIGITS,
    )?;
    if q_used == 0 {
      return Ok(Self::from_valid_parts(Growing::zero(), step.scale));
    }
    if !fits_decimal(&q[..q_used], Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let (prod, prod_used) = checked_mul_mag(&q[..q_used], step.coefficient.live(), Self::DIGITS)?;
    Ok(Self::from_valid_parts(
      Growing::from_parts_raw(neg, prod_used, prod),
      step.scale,
    ))
  }

  /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`.
  #[must_use]
  pub fn is_multiple_of(&self, step: &Self) -> bool {
    if step.is_zero() || step.is_negative() {
      return false;
    }
    if self.is_zero() {
      return true;
    }
    match rem_scaled(
      self.coefficient.live(),
      self.scale,
      step.coefficient.live(),
      step.scale,
      Self::DIGITS,
    ) {
      Ok((_, r_used, _)) => r_used == 0,
      Err(_) => false,
    }
  }
}
