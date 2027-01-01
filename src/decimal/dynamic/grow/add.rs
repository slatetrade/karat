//! Exact aligned addition, subtraction, negation, absolute value, and left-to-right summation for
//! [`DynamicDecimal<D, Growable>`].

use core::{borrow::Borrow, cmp::Ordering};

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  ops::{commit_staged, stage_add_sub},
  words::{FAST_WORDS, cmp_mag, space, trimmed_len},
};
use crate::{
  DynamicDecimal, DynamicDecimalError,
  int::{self, work::WorkBuf},
  width::Canonical,
};

/// Adds the signed `b` to the signed `a` in place and returns the sign of the sum. `a` has room for
/// it, and no fewer words than `b`.
pub(crate) fn add_in_place(a_neg: bool, a: &mut [u64], b_neg: bool, b: &[u64]) -> bool {
  let mut carry = false;
  if a_neg == b_neg {
    for (i, word) in a.iter_mut().enumerate() {
      (*word, carry) = word.carrying_add(b.get(i).copied().unwrap_or(0), carry);
    }
    debug_assert!(!carry);
    return a_neg;
  }
  for (i, word) in a.iter_mut().enumerate() {
    (*word, carry) = word.borrowing_sub(b.get(i).copied().unwrap_or(0), carry);
  }
  if !carry {
    return a_neg;
  }
  // `b` is the larger one, so the words hold the difference plus `2^n`.
  int::unsigned::b64::negate_in_place(a);
  b_neg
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

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Returns `self + rhs`, or `self - rhs` to `subtract`.
  fn combine(&self, rhs: &Self, subtract: bool) -> Result<Self, DynamicDecimalError> {
    let mut words = [0; FAST_WORDS];
    let staged = stage_add_sub(self, rhs, subtract, &mut words)?;
    let mut value = Self::zero();
    commit_staged(&mut value, &mut words, staged);
    Ok(value)
  }

  /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned sum exceeds `DIGITS`
  /// coefficient digits.
  pub fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
    self.combine(rhs, false)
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
    self.combine(rhs, true)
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
