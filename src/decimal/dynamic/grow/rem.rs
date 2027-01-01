//! Exact truncating remainder (`try_rem`, `checked_rem`), single-round tick quantization
//! (`quantize`), and exact tick divisibility (`is_multiple_of`) for
//! [`DynamicDecimal<D, Growable>`].

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  div::{divide, with_quotient},
  mul::full_product,
  order::count_digits,
  words::{bit_length, fits_decimal, mul_pow10_assign, pow10_bits, room_u64, space, trim_slice},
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

  // `a_scale < b_scale`: compute `(a * 10^(b_scale - a_scale)) % b` modulo `b` alone so memory
  // depends on the divisor rather than the digit budget.
  if b.len() == 1 && b[0] == 1 {
    return Ok((WorkBuf::default(), 0, target_scale));
  }
  let gap = (i64::from(b_scale) - i64::from(a_scale)) as u64;

  let (_, _, mut ans, mut ans_used) = divide(a, b)?;
  if ans_used == 0 {
    return Ok((WorkBuf::default(), 0, target_scale));
  }
  let ten = [10_u64];
  let (_, _, mut base, mut base_used) = divide(&ten, b)?;
  if base_used == 0 {
    return Ok((WorkBuf::default(), 0, target_scale));
  }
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
    if base_used == 0 {
      return Ok((WorkBuf::default(), 0, target_scale));
    }
  }
  Ok((ans, ans_used, target_scale))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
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
    )?;
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(self.coefficient.is_negative(), r_used, r),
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
      return Ok(Self::from_valid_parts(Growable::zero(), step.scale));
    }
    let neg = self.coefficient.is_negative();
    let unit = step.coefficient.live();
    let (value, _) = with_quotient(
      neg,
      self.coefficient.live(),
      unit,
      i64::from(step.scale) - i64::from(self.scale),
      Some(mode),
      Self::DIGITS,
      |quotient| {
        // A product has as many bits as its factors have together, or one less.
        if bit_length(quotient) + bit_length(unit) - 1 > pow10_bits(Self::DIGITS) {
          return Err(DynamicDecimalError::OutOfRange);
        }
        let (product, used) = full_product(quotient, unit)?;
        Ok(Growable::from_parts_raw(neg, used, product))
      },
    )?;
    // The step is at least one unit, so that a quotient above the limit has a product above it.
    if !fits_decimal(value.live(), Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    Ok(Self::from_valid_parts(value, step.scale))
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
    ) {
      Ok((_, r_used, _)) => r_used == 0,
      Err(_) => false,
    }
  }
}
