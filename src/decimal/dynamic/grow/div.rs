//! Multi-word unsigned division and explicit-scale decimal division (`div_round`,
//! `checked_div_round`, and `div_exact_at`) for [`DynamicDecimal<D, Growable>`].

use core::cmp::Ordering;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{
  Growable,
  add::sub_mag,
  order::{count_digits, divisible_by_5_slice},
  round::add_one_in_place,
  words::{cmp_mag, fits_decimal, mul_pow10_assign, room_u64, space, trim_slice, trimmed_len},
};
use crate::{
  DynamicDecimal, DynamicDecimalError, RoundingMode,
  int::{self, work::WorkBuf},
  rounding,
  width::Canonical,
};

/// Normalizes `(u, v)` (`u.len() >= v.len() >= 2`) by shifting both left by `shift` bits
/// (`shift = v.last().leading_zeros()`), placing the numerator carry in `un[u.len()]`.
fn normalize_pair(
  u: &[u64],
  v: &[u64],
  shift: u32,
) -> Result<(WorkBuf<u64>, WorkBuf<u64>), DynamicDecimalError> {
  let n = u.len();
  let m = v.len();
  let un_len = n.checked_add(1).ok_or(DynamicDecimalError::OutOfRange)?;
  let mut un = space(un_len)?;
  un[..n].copy_from_slice(u);
  let mut vn = space(m)?;
  vn.copy_from_slice(v);
  if shift > 0 {
    let v_carry = int::unsigned::b64::shl_assign(&mut vn[..m], shift);
    debug_assert_eq!(v_carry, 0);
    un[n] = int::unsigned::b64::shl_assign(&mut un[..n], shift);
  }
  Ok((un, vn))
}

/// Subtracts `*qhat * vn` from the `m + 1`-word window `win`, performing at most one add-back if
/// the trial quotient overestimated by one, and asserts the post-step invariant (`win[m] == 0`
/// and `win[..m] < vn`).
fn subtract_trial(win: &mut [u64], vn: &[u64], qhat: &mut u64) {
  let m = vn.len();
  debug_assert_eq!(win.len(), m + 1);
  let q = *qhat;
  if q != 0 {
    let mut mul_carry = 0_u64;
    let mut sub_borrow = false;
    for (w, &v) in win[..m].iter_mut().zip(vn.iter()) {
      let (prod_lo, prod_hi) = int::unsigned::b64::carrying_mul_add(v, q, mul_carry, 0);
      mul_carry = prod_hi;
      let (d1, b1) = w.overflowing_sub(prod_lo);
      let (d2, b2) = d1.overflowing_sub(u64::from(sub_borrow));
      *w = d2;
      sub_borrow = b1 || b2;
    }
    let (d1, b1) = win[m].overflowing_sub(mul_carry);
    let (d2, b2) = d1.overflowing_sub(u64::from(sub_borrow));
    win[m] = d2;
    let final_borrow = b1 || b2;
    if final_borrow {
      *qhat -= 1;
      let mut add_carry = false;
      for (w, &v) in win[..m].iter_mut().zip(vn.iter()) {
        let (s1, c1) = w.overflowing_add(v);
        let (s2, c2) = s1.overflowing_add(u64::from(add_carry));
        *w = s2;
        add_carry = c1 || c2;
      }
      win[m] = win[m].wrapping_add(u64::from(add_carry));
    }
  }
  debug_assert_eq!(win[m], 0);
  debug_assert!(matches!(cmp_mag(trim_slice(&win[..m]), vn), Ordering::Less));
}

/// Shifts the `m`-word normalized remainder right by `shift` bits once, asserting that all
/// discarded low bits are zero, and returns `(rem, rem_used)`.
fn unshift_remainder(
  rem_norm: &[u64],
  shift: u32,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let m = rem_norm.len();
  let mut r = space(m)?;
  if shift == 0 {
    r.copy_from_slice(rem_norm);
  } else {
    let lost = rem_norm[0] & ((1_u64 << shift) - 1);
    debug_assert_eq!(lost, 0);
    let inv = 64 - shift;
    for (i, dst) in r.iter_mut().enumerate().take(m) {
      let next = if i + 1 < m { rem_norm[i + 1] } else { 0 };
      *dst = (rem_norm[i] >> shift) | (next << inv);
    }
  }
  let used = trimmed_len(&r);
  Ok((r, used))
}

/// Divides unsigned magnitude `u` by positive unsigned magnitude `v` in guarded `u64` words,
/// returning trimmed `(quotient, q_used, remainder, r_used)` satisfying `u == q * v + r` and
/// `0 <= r < v`.
pub(crate) fn divide(
  u: &[u64],
  v: &[u64],
) -> Result<(WorkBuf<u64>, usize, WorkBuf<u64>, usize), DynamicDecimalError> {
  let u = trim_slice(u);
  let v = trim_slice(v);
  debug_assert!(!v.is_empty(), "division by zero magnitude");

  if u.is_empty() {
    return Ok((WorkBuf::default(), 0, WorkBuf::default(), 0));
  }

  match cmp_mag(u, v) {
    Ordering::Less => {
      let mut r = space(u.len())?;
      r.copy_from_slice(u);
      return Ok((WorkBuf::default(), 0, r, u.len()));
    }
    Ordering::Equal => {
      let mut q = space(1)?;
      q[0] = 1;
      return Ok((q, 1, WorkBuf::default(), 0));
    }
    Ordering::Greater => {}
  }

  if v.len() == 1 {
    let mut q = space(u.len())?;
    q.copy_from_slice(u);
    if v[0] == 1 {
      return Ok((q, u.len(), WorkBuf::default(), 0));
    }
    let (q_used, rem) = int::unsigned::b64::div_rem_chunk_assign(&mut q, u.len(), v[0]);
    if rem == 0 {
      return Ok((q, q_used, WorkBuf::default(), 0));
    }
    let mut r = space(1)?;
    r[0] = rem;
    return Ok((q, q_used, r, 1));
  }

  let n = u.len();
  let m = v.len();
  let shift = v[m - 1].leading_zeros();
  let (mut un, vn) = normalize_pair(u, v, shift)?;
  let q_len = n - m + 1;
  let mut q = space(q_len)?;

  let d1 = vn[m - 1];
  let d0 = vn[m - 2];
  let v_inv = int::unsigned::b64::reciprocal_pair(d1, d0);

  for (j, slot) in q.iter_mut().enumerate().rev() {
    let win = &mut un[j..=j + m];
    let u2 = win[m];
    let u1 = win[m - 1];
    let u0 = win[m - 2];
    let mut qhat = if u2 == d1 && u1 == d0 {
      u64::MAX
    } else {
      debug_assert!(u2 < d1 || (u2 == d1 && u1 < d0));
      int::unsigned::b64::quotient_limb(u2, u1, u0, d1, d0, v_inv).0
    };
    subtract_trial(win, &vn[..m], &mut qhat);
    *slot = qhat;
  }

  let (r, r_used) = unshift_remainder(&un[..m], shift)?;
  let q_used = trimmed_len(&q);
  Ok((q, q_used, r, r_used))
}

/// Computes the raw unsigned quotient magnitude of `(a / b) * 10^shift` for nonzero trimmed
/// magnitudes `a` and `b`, enforcing `max_digits` on exact-at (`mode == None`) and returning the
/// single-rounded quotient magnitude (which may reach `10^max_digits` on a carry for
/// `div_significant` before the caller's final check) when `mode == Some`.
pub(crate) fn quotient_raw_growable(
  neg: bool,
  a: &[u64],
  b: &[u64],
  shift: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
) -> Result<(WorkBuf<u64>, usize), DynamicDecimalError> {
  let a = trim_slice(a);
  let b = trim_slice(b);
  debug_assert!(!a.is_empty() && !b.is_empty());

  let la = i64::from(count_digits(a)?);
  let lb = i64::from(count_digits(b)?);
  let h = la + shift - lb;
  if h > i64::from(max_digits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if h < -1 {
    let Some(m) = mode else {
      return Err(DynamicDecimalError::Inexact);
    };
    if rounding::increments(m, neg, false, Ordering::Less, false, true) {
      let mut one = space(1)?;
      one[0] = 1;
      return Ok((one, 1));
    }
    return Ok((WorkBuf::default(), 0));
  }

  let (mut q, mut q_used, r_zero, half) = if shift >= 0 {
    let exp = shift as u32;
    let (q, q_used, r, r_used) = if exp == 0 {
      divide(a, b)?
    } else {
      let num_digits = (la + shift) as u64;
      let cap = room_u64(num_digits)?.max(a.len());
      let mut num = space(cap)?;
      num[..a.len()].copy_from_slice(a);
      let mut num_used = a.len();
      mul_pow10_assign(&mut num, &mut num_used, exp)?;
      divide(&num[..num_used], b)?
    };
    let r_zero = r_used == 0;
    let half = if r_zero {
      Ordering::Less
    } else {
      let (rest, rest_used) = sub_mag(b, &r[..r_used])?;
      cmp_mag(&r[..r_used], &rest[..rest_used])
    };
    (q, q_used, r_zero, half)
  } else {
    let exp = (-shift) as u32;
    let den_digits = (lb - shift) as u64;
    let cap = room_u64(den_digits)?.max(b.len());
    let mut den = space(cap)?;
    den[..b.len()].copy_from_slice(b);
    let mut den_used = b.len();
    mul_pow10_assign(&mut den, &mut den_used, exp)?;
    let (q, q_used, r, r_used) = divide(a, &den[..den_used])?;
    let r_zero = r_used == 0;
    let half = if r_zero {
      Ordering::Less
    } else {
      let (rest, rest_used) = sub_mag(&den[..den_used], &r[..r_used])?;
      cmp_mag(&r[..r_used], &rest[..rest_used])
    };
    (q, q_used, r_zero, half)
  };

  match mode {
    None => {
      if !fits_decimal(&q[..q_used], max_digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if !r_zero {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok((q, q_used))
    }
    Some(m) => {
      let odd = q_used > 0 && (q[0] & 1) != 0;
      let ends05 = q_used == 0 || divisible_by_5_slice(&q[..q_used]);
      if rounding::increments(m, neg, r_zero, half, odd, ends05) {
        add_one_in_place(&mut q, &mut q_used)?;
      }
      Ok((q, q_used))
    }
  }
}

/// Divides `lhs` by `rhs` at `target_scale`, checking `rhs == 0` first and enforcing `max_digits`
/// on the final quotient.
pub(crate) fn divide_at(
  lhs: (bool, &[u64], i32),
  rhs: (bool, &[u64], i32),
  target_scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
) -> Result<Growable, DynamicDecimalError> {
  let (a_neg, a, a_scale) = lhs;
  let (b_neg, b, b_scale) = rhs;
  let a = trim_slice(a);
  let b = trim_slice(b);
  if b.is_empty() {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a.is_empty() {
    return Ok(Growable::zero());
  }
  let neg = a_neg ^ b_neg;
  let shift = i64::from(target_scale) + i64::from(b_scale) - i64::from(a_scale);
  let (q, q_used) = quotient_raw_growable(neg, a, b, shift, mode, max_digits)?;
  if !fits_decimal(&q[..q_used], max_digits)? {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(Growable::from_parts_raw(neg, q_used, q))
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero, or
  /// [`DynamicDecimalError::OutOfRange`] if the rounded quotient at `scale` exceeds `DIGITS`
  /// coefficient digits.
  pub fn div_round(
    &self,
    rhs: &Self,
    scale: i32,
    mode: RoundingMode,
  ) -> Result<Self, DynamicDecimalError> {
    let coeff = divide_at(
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
      scale,
      Some(mode),
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }

  /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
  #[must_use]
  #[inline]
  pub fn checked_div_round(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
    self.div_round(rhs, scale, mode).ok()
  }

  /// Computes the exact quotient `self / rhs` at `scale` without rounding.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
  /// [`DynamicDecimalError::OutOfRange`] if the truncated quotient exceeds `DIGITS` coefficient
  /// digits, or [`DynamicDecimalError::Inexact`] if the quotient is not exact at `scale`.
  pub fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
    let coeff = divide_at(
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
      scale,
      None,
      Self::DIGITS,
    )?;
    Ok(Self::from_valid_parts(coeff, scale))
  }
}
