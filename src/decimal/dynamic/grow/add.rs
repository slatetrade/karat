//! Exact aligned addition, subtraction, negation, absolute value, and left-to-right summation for
//! [`DynamicDecimal<D, Growable>`].

use core::{borrow::Borrow, cmp::Ordering};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  ops::{FAST_WORDS, commit_staged, stage_add_sub},
  order::count_digits,
  round::shift_growable,
  words::{cmp_mag, fits_decimal, mul_pow10_assign, room_u64, space, trim_slice, trimmed_len},
};
use crate::{DynamicDecimal, DynamicDecimalError, int::work::WorkBuf, width::Canonical};

/// Adds two unsigned little-endian `u64` slices with explicit carry into a guarded [`WorkBuf`].
pub(crate) fn add_mag(a: &[u64], b: &[u64]) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let max_len = a.len().max(b.len());
  let cap = max_len
    .checked_add(1)
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let mut out = space(cap)?;
  let mut carry = false;
  for i in 0..max_len {
    let av = a.get(i).copied().unwrap_or(0);
    let bv = b.get(i).copied().unwrap_or(0);
    let (s1, c1) = av.overflowing_add(bv);
    let (s2, c2) = s1.overflowing_add(u64::from(carry));
    out[i] = s2;
    carry = c1 || c2;
  }
  if carry {
    out[max_len] = 1;
  }
  let used = trimmed_len(&out);
  Ok((out, used))
}

/// Subtracts `smaller` from `larger` (`larger >= smaller`) with explicit borrow into a guarded
/// [`WorkBuf`].
pub(crate) fn sub_mag(
  larger: &[u64],
  smaller: &[u64],
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  debug_assert!(!matches!(cmp_mag(larger, smaller), Ordering::Less));
  let mut out = space(larger.len())?;
  let mut borrow = false;
  for i in 0..larger.len() {
    let av = larger[i];
    let bv = smaller.get(i).copied().unwrap_or(0);
    let (d1, b1) = av.overflowing_sub(bv);
    let (d2, b2) = d1.overflowing_sub(u64::from(borrow));
    out[i] = d2;
    borrow = b1 || b2;
  }
  debug_assert!(!borrow);
  let used = trimmed_len(&out);
  Ok((out, used))
}

/// Combines `lhs = (neg, words, scale)` and `rhs = (neg, words, scale)` at
/// `max(lhs.2, rhs.2)`, inverting `rhs`'s sign when `subtract` is `true` and validating the final
/// result against `10^max_digits - 1`.
pub(crate) fn combine_growable(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  subtract: bool,
  max_digits: u32,
) -> Result<(Growable, i32), DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  let b_neg = if subtract { !b_neg } else { b_neg };
  let target = a_scale.max(b_scale);

  if a.is_empty() && b.is_empty() {
    return Ok((Growable::zero(), target));
  }
  if a.is_empty() {
    let coeff = shift_growable(b_neg, b, b_scale, target, max_digits, None)?;
    return Ok((coeff, target));
  }
  if b.is_empty() {
    let coeff = shift_growable(a_neg, a, a_scale, target, max_digits, None)?;
    return Ok((coeff, target));
  }

  let (coarse_neg, coarse, coarse_scale, fine_neg, fine, fine_scale) = if a_scale <= b_scale {
    (a_neg, a, a_scale, b_neg, b, b_scale)
  } else {
    (b_neg, b, b_scale, a_neg, a, a_scale)
  };
  let gap = (i64::from(fine_scale) - i64::from(coarse_scale)) as u64;
  let same_sign = coarse_neg == fine_neg;

  if gap == 0 {
    return combine_aligned(coarse_neg, coarse, fine_neg, fine, max_digits)
      .map(|coeff| (coeff, target));
  }

  let coarse_len = count_digits(coarse)?;
  let max_aligned = if same_sign {
    u64::from(max_digits)
  } else {
    u64::from(max_digits) + 1
  };
  if u64::from(coarse_len) + gap > max_aligned {
    return Err(DynamicDecimalError::OutOfRange);
  }

  let cap = room_u64(u64::from(coarse_len) + gap)?.max(coarse.len());
  let mut scaled = space(cap)?;
  scaled[..coarse.len()].copy_from_slice(coarse);
  let mut scaled_used = coarse.len();
  mul_pow10_assign(&mut scaled, &mut scaled_used, gap as u32)?;

  combine_aligned(
    coarse_neg,
    &scaled[..scaled_used],
    fine_neg,
    fine,
    max_digits,
  )
  .map(|coeff| (coeff, target))
}

/// Combines two already-aligned nonzero trimmed magnitudes and verifies `fits_decimal`.
fn combine_aligned(
  a_neg: bool,
  a: &[u64],
  b_neg: bool,
  b: &[u64],
  max_digits: u32,
) -> Result<Growable, DynamicDecimalError> {
  if a_neg == b_neg {
    let (words, used) = add_mag(a, b)?;
    if !fits_decimal(&words[..used], max_digits)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    return Ok(Growable::from_parts_raw(a_neg, used, words));
  }
  match cmp_mag(a, b) {
    Ordering::Equal => Ok(Growable::zero()),
    Ordering::Greater => {
      let (words, used) = sub_mag(a, b)?;
      if !fits_decimal(&words[..used], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(Growable::from_parts_raw(a_neg, used, words))
    }
    Ordering::Less => {
      let (words, used) = sub_mag(b, a)?;
      if !fits_decimal(&words[..used], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(Growable::from_parts_raw(b_neg, used, words))
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned sum exceeds `DIGITS`
  /// coefficient digits.
  pub fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = combine_growable(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      false,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self + rhs)` or `None` if exact addition fails.
  #[must_use]
  #[inline]
  pub fn checked_add(&self, rhs: &Self) -> Option<Self> {
    self.try_add(rhs).ok()
  }

  /// Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned difference exceeds `DIGITS`
  /// coefficient digits.
  pub fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    let (coeff, scale) = combine_growable(
      (
        self.coefficient.is_negative(),
        self.coefficient.live(),
        self.scale,
      ),
      (
        rhs.coefficient.is_negative(),
        rhs.coefficient.live(),
        rhs.scale,
      ),
      true,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self - rhs)` or `None` if exact subtraction fails.
  #[must_use]
  #[inline]
  pub fn checked_sub(&self, rhs: &Self) -> Option<Self> {
    self.try_sub(rhs).ok()
  }

  /// Reverses the sign while preserving `self.scale()`.
  ///
  /// # Errors
  ///
  /// Never fails for signed [`Growable`] storage.
  pub fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Ok(Self::from_valid_parts(Growable::zero(), self.scale));
    }
    let mut words = space(live.len())?;
    words.copy_from_slice(live);
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(!self.coefficient.is_negative(), live.len(), words),
      self.scale,
    ))
  }

  /// Returns `Some(-self)` while preserving `self.scale()`.
  #[must_use]
  #[inline]
  pub fn checked_neg(&self) -> Option<Self> {
    self.try_neg().ok()
  }

  /// Returns the nonnegative magnitude while preserving `self.scale()`.
  #[must_use]
  pub fn abs(&self) -> Self {
    let live = self.coefficient.live();
    if live.is_empty() {
      return Self::from_valid_parts(Growable::zero(), self.scale);
    }
    let mut words =
      space(live.len()).expect("existing growable coefficient fits allocation limits");
    words.copy_from_slice(live);
    Self::from_valid_parts(
      Growable::from_parts_raw(false, live.len(), words),
      self.scale,
    )
  }

  /// Sums an iterator left to right at each prefix's finest scale, returning `0` at scale `0` for
  /// an empty iterator and stopping at the first failing prefix.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] on the first prefix whose exact aligned sum
  /// exceeds `DIGITS` coefficient digits.
  pub fn try_sum<I: IntoIterator>(iter: I) -> Result<Self, DynamicDecimalError>
  where
    I::Item: Borrow<Self>,
  {
    let mut iter = iter.into_iter();
    let Some(first) = iter.next() else {
      return Ok(Self::zero());
    };
    let mut acc = first.borrow().clone();
    let mut words = [0; FAST_WORDS];
    for item in iter {
      let staged = stage_add_sub(&acc, item.borrow(), false, &mut words)?;
      commit_staged(&mut acc, &mut words, staged);
    }
    Ok(acc)
  }

  /// Returns `Some(sum)` or `None` if any prefix sum fails.
  #[must_use]
  #[inline]
  pub fn checked_sum<I: IntoIterator>(iter: I) -> Option<Self>
  where
    I::Item: Borrow<Self>,
  {
    Self::try_sum(iter).ok()
  }
}
