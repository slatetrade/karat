//! Division at an explicit scale (`div_round`, `checked_div`, and `div_exact_at`) and shared
//! full-precision unsigned quotient kernels for [`DynamicDecimal`].

use core::cmp::Ordering;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  digits::{
    count_digits_b32, count_digits_b64, count_digits_u128, divisible_by_5_b32, divisible_by_5_b64,
  },
  lens::with_lens,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, load_signed_u32_small, load_signed_u64_small,
    load_small_u32, load_small_u64, load_unsigned_u32_small, load_unsigned_u64_small, pack_b32,
    pack_b64, pack_u32_small, pack_u64_small, unit_u32, unit_u64,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::{ArrayInteger, FromLimbs};
use crate::{
  Int, RoundingMode, Uint, int,
  layout::Layout,
  rounding,
  width::{Canonical, FillsRepr},
};

/// Zero-extends `N` `u32` limbs into `N2 = 2 * N` limbs.
#[inline]
pub(super) const fn widen2_u32<const N: usize, const N2: usize>(limbs: &[u32; N]) -> [u32; N2] {
  let mut out = [0_u32; N2];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Returns `true` if any limb in `limbs[N..N2]` is nonzero.
#[inline]
const fn high_nonzero_u32<const N: usize, const N2: usize>(limbs: &[u32; N2]) -> bool {
  let mut i = N;
  while i < N2 {
    if limbs[i] != 0 {
      return true;
    }
    i += 1;
  }
  false
}

/// Returns the low `N` limbs of an `N2 = 2 * N` `u32` array.
#[inline]
pub(super) const fn low_half_u32<const N: usize, const N2: usize>(limbs: &[u32; N2]) -> [u32; N] {
  let mut out = [0_u32; N];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Zero-extends `N` `u64` limbs into `N2 = 2 * N` limbs.
#[inline]
pub(super) const fn widen2_u64<const N: usize, const N2: usize>(limbs: &[u64; N]) -> [u64; N2] {
  let mut out = [0_u64; N2];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Returns `true` if any limb in `limbs[N..N2]` is nonzero.
#[inline]
const fn high_nonzero_u64<const N: usize, const N2: usize>(limbs: &[u64; N2]) -> bool {
  let mut i = N;
  while i < N2 {
    if limbs[i] != 0 {
      return true;
    }
    i += 1;
  }
  false
}

/// Returns the low `N` limbs of an `N2 = 2 * N` `u64` array.
#[inline]
pub(super) const fn low_half_u64<const N: usize, const N2: usize>(limbs: &[u64; N2]) -> [u64; N] {
  let mut out = [0_u64; N];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Compares `rem` against `divisor - rem` for `rem < divisor`.
#[inline]
const fn half_order_u128(rem: u128, divisor: u128) -> Ordering {
  let rest = divisor - rem;
  if rem < rest {
    Ordering::Less
  } else if rem > rest {
    Ordering::Greater
  } else {
    Ordering::Equal
  }
}

/// Compares `rem` against `divisor - rem` for `rem < divisor`.
#[inline]
const fn half_order_u64(rem: u64, divisor: u64) -> Ordering {
  let rest = divisor - rem;
  if rem < rest {
    Ordering::Less
  } else if rem > rest {
    Ordering::Greater
  } else {
    Ordering::Equal
  }
}

/// Compares `rem` against `divisor - rem` for `rem < divisor`.
#[inline]
const fn half_order_u32(rem: u32, divisor: u32) -> Ordering {
  let rest = divisor - rem;
  if rem < rest {
    Ordering::Less
  } else if rem > rest {
    Ordering::Greater
  } else {
    Ordering::Equal
  }
}

/// Applies exact-at or rounded division decision on a native `u128` quotient and remainder.
#[inline]
const fn decide_u128(
  neg: bool,
  mut q: u128,
  rem: u128,
  divisor: u128,
  mode: Option<RoundingMode>,
  max_mag: u128,
) -> Result<u128, DynamicDecimalError> {
  match mode {
    None => {
      if q > max_mag {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if rem != 0 {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok(q)
    }
    Some(m) => {
      let half = half_order_u128(rem, divisor);
      if rounding::increments(m, neg, rem == 0, half, (q & 1) != 0, q % 5 == 0) {
        q += 1;
      }
      Ok(q)
    }
  }
}

/// Four-word (`[u64; 4]`) fallback when scaled `u128` operands exceed 128 bits.
#[inline(never)]
const fn quotient_raw_u128_wide(
  neg: bool,
  a_mag: u128,
  b_mag: u128,
  shift: i64,
  mode: Option<RoundingMode>,
  max_mag: u128,
) -> Result<u128, DynamicDecimalError> {
  let a4 = [a_mag as u64, (a_mag >> 64) as u64, 0, 0];
  let b4 = [b_mag as u64, (b_mag >> 64) as u64, 0, 0];
  let (num, den) = if shift >= 0 {
    match int::unsigned::b64::checked_mul_pow10::<4>(&a4, shift as u32) {
      Some(scaled) => (scaled, b4),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  } else {
    match int::unsigned::b64::checked_mul_pow10::<4>(&b4, (-shift) as u32) {
      Some(scaled) => (a4, scaled),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  };
  let (mut q, r_zero, half) = if int::unsigned::b64::significant_limbs(&den) == 1 {
    let d0 = den[0];
    let (q, r0) = int::unsigned::b64::div_rem_limb(&num, d0);
    (q, r0 == 0, half_order_u64(r0, d0))
  } else {
    let (q, r) = int::unsigned::b64::div_rem(&num, &den);
    let r_zero = int::unsigned::b64::is_zero(&r);
    let rest = int::unsigned::b64::overflowing_sub(&den, &r).0;
    (q, r_zero, int::unsigned::b64::cmp(&r, &rest))
  };
  match mode {
    None => {
      if q[2] != 0 || q[3] != 0 {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let q_u128 = (q[0] as u128) | ((q[1] as u128) << 64);
      if q_u128 > max_mag {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if !r_zero {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok(q_u128)
    }
    Some(m) => {
      let odd = (q[0] & 1) != 0;
      let ends05 = divisible_by_5_b64(&q);
      if rounding::increments(m, neg, r_zero, half, odd, ends05) {
        q = int::unsigned::b64::overflowing_add(&q, &unit_u64::<4>()).0;
      }
      if q[2] != 0 || q[3] != 0 {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok((q[0] as u128) | ((q[1] as u128) << 64))
    }
  }
}

/// Computes the raw unsigned quotient magnitude of `(a_mag / b_mag) * 10^shift` for nonzero
/// `a_mag, b_mag` in `u128`-backed storages.
///
/// For `mode == None` (`div_exact_at`), checks `q <= max_mag` before rejecting a nonzero
/// remainder as `Inexact`. For `mode == Some(m)`, returns the rounded unsigned magnitude (which
/// may reach `10^max_digits` for `div_significant` carry handling before the caller's final check).
#[inline]
pub(super) const fn quotient_raw_u128(
  neg: bool,
  mags: (u128, u128),
  shift: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: u128,
) -> Result<u128, DynamicDecimalError> {
  let (a_mag, b_mag) = mags;
  let len_a = count_digits_u128(a_mag) as i64;
  let len_b = count_digits_u128(b_mag) as i64;
  let h = len_a + shift - len_b;
  if h > max_digits as i64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if h < -1 {
    return match mode {
      None => Err(DynamicDecimalError::Inexact),
      Some(m) => {
        if rounding::increments(m, neg, false, Ordering::Less, false, true) {
          Ok(1)
        } else {
          Ok(0)
        }
      }
    };
  }
  if shift >= 0 {
    let k = shift as u32;
    let scaled = if k <= 38 {
      a_mag.checked_mul(int::u128::pow10(k))
    } else {
      None
    };
    if let Some(num) = scaled {
      return decide_u128(neg, num / b_mag, num % b_mag, b_mag, mode, max_mag);
    }
  } else {
    let k = (-shift) as u32;
    let scaled = if k <= 38 {
      b_mag.checked_mul(int::u128::pow10(k))
    } else {
      None
    };
    if let Some(den) = scaled {
      return decide_u128(neg, a_mag / den, a_mag % den, den, mode, max_mag);
    }
  }
  quotient_raw_u128_wide(neg, a_mag, b_mag, shift, mode, max_mag)
}

/// Applies exact-at or rounded division decision on an `M`-limb `u32` quotient and remainder.
#[inline]
const fn decide_b32<const N: usize, const M: usize>(
  neg: bool,
  num: &[u32; M],
  den: &[u32; M],
  mode: Option<RoundingMode>,
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  let (mut q, r_zero, half) = if int::unsigned::b32::significant_limbs(den) == 1 {
    let d0 = den[0];
    let (q, r0) = int::unsigned::b32::div_rem_limb(num, d0);
    (q, r0 == 0, half_order_u32(r0, d0))
  } else {
    let (q, r) = int::unsigned::b32::div_rem(num, den);
    let r_zero = int::unsigned::b32::is_zero(&r);
    let rest = int::unsigned::b32::overflowing_sub(den, &r).0;
    (q, r_zero, int::unsigned::b32::cmp(&r, &rest))
  };
  match mode {
    None => {
      if high_nonzero_u32::<N, M>(&q) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let low = low_half_u32::<N, M>(&q);
      if !int::unsigned::b32::le(&low, max_mag) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if !r_zero {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok(low)
    }
    Some(m) => {
      let odd = (q[0] & 1) != 0;
      let ends05 = divisible_by_5_b32(&q);
      if rounding::increments(m, neg, r_zero, half, odd, ends05) {
        q = int::unsigned::b32::overflowing_add(&q, &unit_u32::<M>()).0;
      }
      if high_nonzero_u32::<N, M>(&q) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(low_half_u32::<N, M>(&q))
    }
  }
}

/// Isolated `2N`-limb `u32` division fallback when `N`-limb scaling carries out.
#[inline(never)]
const fn quotient_raw_b32_wide_in<const N: usize, const N2: usize>(
  neg: bool,
  a_mag: &[u32; N],
  b_mag: &[u32; N],
  shift: i64,
  mode: Option<RoundingMode>,
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  let a2 = widen2_u32::<N, N2>(a_mag);
  let b2 = widen2_u32::<N, N2>(b_mag);
  let (num, den) = if shift >= 0 {
    match int::unsigned::b32::checked_mul_pow10::<N2>(&a2, shift as u32) {
      Some(scaled) => (scaled, b2),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  } else {
    match int::unsigned::b32::checked_mul_pow10::<N2>(&b2, (-shift) as u32) {
      Some(scaled) => (a2, scaled),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  };
  decide_b32::<N, N2>(neg, &num, &den, mode, max_mag)
}

/// Dispatches the `2N`-limb `u32` division fallback for `N`.
#[inline]
const fn quotient_raw_b32_wide<const N: usize>(
  neg: bool,
  a_mag: &[u32; N],
  b_mag: &[u32; N],
  shift: i64,
  mode: Option<RoundingMode>,
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  with_lens!(u32, N, |K| quotient_raw_b32_wide_in::<N, { 2 * K }>(
    neg, a_mag, b_mag, shift, mode, max_mag,
  ))
}

/// Computes the raw unsigned quotient magnitude of `(a_mag / b_mag) * 10^shift` for nonzero
/// `a_mag, b_mag` in wide `u32` limb storages.
#[inline]
pub(super) const fn quotient_raw_b32<const N: usize>(
  neg: bool,
  mags: (&[u32; N], &[u32; N]),
  shift: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  let (a_mag, b_mag) = mags;
  let len_a = count_digits_b32::<N>(a_mag) as i64;
  let len_b = count_digits_b32::<N>(b_mag) as i64;
  let h = len_a + shift - len_b;
  if h > max_digits as i64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if h < -1 {
    return match mode {
      None => Err(DynamicDecimalError::Inexact),
      Some(m) => {
        if rounding::increments(m, neg, false, Ordering::Less, false, true) {
          Ok(unit_u32::<N>())
        } else {
          Ok([0; N])
        }
      }
    };
  }
  if shift >= 0 {
    if let Some(num) = int::unsigned::b32::checked_mul_pow10::<N>(a_mag, shift as u32) {
      return decide_b32::<N, N>(neg, &num, b_mag, mode, max_mag);
    }
  } else if let Some(den) = int::unsigned::b32::checked_mul_pow10::<N>(b_mag, (-shift) as u32) {
    return decide_b32::<N, N>(neg, a_mag, &den, mode, max_mag);
  }
  quotient_raw_b32_wide::<N>(neg, a_mag, b_mag, shift, mode, max_mag)
}

/// Applies exact-at or rounded division decision on an `M`-limb `u64` quotient and remainder.
#[inline]
const fn decide_b64<const N: usize, const M: usize>(
  neg: bool,
  num: &[u64; M],
  den: &[u64; M],
  mode: Option<RoundingMode>,
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  let (mut q, r_zero, half) = if int::unsigned::b64::significant_limbs(den) == 1 {
    let d0 = den[0];
    let (q, r0) = int::unsigned::b64::div_rem_limb(num, d0);
    (q, r0 == 0, half_order_u64(r0, d0))
  } else {
    let (q, r) = int::unsigned::b64::div_rem(num, den);
    let r_zero = int::unsigned::b64::is_zero(&r);
    let rest = int::unsigned::b64::overflowing_sub(den, &r).0;
    (q, r_zero, int::unsigned::b64::cmp(&r, &rest))
  };
  match mode {
    None => {
      if high_nonzero_u64::<N, M>(&q) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let low = low_half_u64::<N, M>(&q);
      if !int::unsigned::b64::le(&low, max_mag) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if !r_zero {
        return Err(DynamicDecimalError::Inexact);
      }
      Ok(low)
    }
    Some(m) => {
      let odd = (q[0] & 1) != 0;
      let ends05 = divisible_by_5_b64(&q);
      if rounding::increments(m, neg, r_zero, half, odd, ends05) {
        q = int::unsigned::b64::overflowing_add(&q, &unit_u64::<M>()).0;
      }
      if high_nonzero_u64::<N, M>(&q) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      Ok(low_half_u64::<N, M>(&q))
    }
  }
}

/// Isolated `2N`-limb `u64` division fallback when `N`-limb scaling carries out.
#[inline(never)]
const fn quotient_raw_b64_wide_in<const N: usize, const N2: usize>(
  neg: bool,
  a_mag: &[u64; N],
  b_mag: &[u64; N],
  shift: i64,
  mode: Option<RoundingMode>,
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  let a2 = widen2_u64::<N, N2>(a_mag);
  let b2 = widen2_u64::<N, N2>(b_mag);
  let (num, den) = if shift >= 0 {
    match int::unsigned::b64::checked_mul_pow10::<N2>(&a2, shift as u32) {
      Some(scaled) => (scaled, b2),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  } else {
    match int::unsigned::b64::checked_mul_pow10::<N2>(&b2, (-shift) as u32) {
      Some(scaled) => (a2, scaled),
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  };
  decide_b64::<N, N2>(neg, &num, &den, mode, max_mag)
}

/// Dispatches the `2N`-limb `u64` division fallback for `N`.
#[inline]
const fn quotient_raw_b64_wide<const N: usize>(
  neg: bool,
  a_mag: &[u64; N],
  b_mag: &[u64; N],
  shift: i64,
  mode: Option<RoundingMode>,
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  with_lens!(u64, N, |K| quotient_raw_b64_wide_in::<N, { 2 * K }>(
    neg, a_mag, b_mag, shift, mode, max_mag,
  ))
}

/// Computes the raw unsigned quotient magnitude of `(a_mag / b_mag) * 10^shift` for nonzero
/// `a_mag, b_mag` in wide `u64` limb storages.
#[inline]
pub(super) const fn quotient_raw_b64<const N: usize>(
  neg: bool,
  mags: (&[u64; N], &[u64; N]),
  shift: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  let (a_mag, b_mag) = mags;
  let len_a = count_digits_b64::<N>(a_mag) as i64;
  let len_b = count_digits_b64::<N>(b_mag) as i64;
  let h = len_a + shift - len_b;
  if h > max_digits as i64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if h < -1 {
    return match mode {
      None => Err(DynamicDecimalError::Inexact),
      Some(m) => {
        if rounding::increments(m, neg, false, Ordering::Less, false, true) {
          Ok(unit_u64::<N>())
        } else {
          Ok([0; N])
        }
      }
    };
  }
  if shift >= 0 {
    if let Some(num) = int::unsigned::b64::checked_mul_pow10::<N>(a_mag, shift as u32) {
      return decide_b64::<N, N>(neg, &num, b_mag, mode, max_mag);
    }
  } else if let Some(den) = int::unsigned::b64::checked_mul_pow10::<N>(b_mag, (-shift) as u32) {
    return decide_b64::<N, N>(neg, a_mag, &den, mode, max_mag);
  }
  quotient_raw_b64_wide::<N>(neg, a_mag, b_mag, shift, mode, max_mag)
}

/// Full `u128`-backed division at an explicit `target_scale`, exact when `mode == None`.
#[inline]
const fn div_at_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  target_scale: i32,
  mode: Option<RoundingMode>,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  if b_mag == 0 {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a_mag == 0 {
    return Ok((false, 0, target_scale));
  }
  let neg = a_neg ^ b_neg;
  let shift = target_scale as i64 + b_scale as i64 - a_scale as i64;
  match quotient_raw_u128(neg, (a_mag, b_mag), shift, mode, max_digits, max_mag) {
    Ok(q) => finish_u128(neg, q, target_scale as i64, signed, max_mag),
    Err(err) => Err(err),
  }
}

/// Full wide `u32` limb division at an explicit `target_scale`, exact when `mode == None`.
#[inline]
const fn div_at_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  target_scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b32::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if int::unsigned::b32::is_zero(a_limbs) {
    return Ok(([0; N], target_scale));
  }
  let a_neg = signed && int::signed::b32::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b32::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let b_neg = signed && int::signed::b32::is_negative(b_limbs);
  let b_mag = if b_neg {
    int::signed::b32::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };
  let neg = a_neg ^ b_neg;
  let shift = target_scale as i64 + b_scale as i64 - a_scale as i64;
  match quotient_raw_b32::<N>(neg, (&a_mag, &b_mag), shift, mode, max_digits, max_mag) {
    Ok(q) => match finish_b32(neg, &q, target_scale as i64, signed, max_mag) {
      Ok((out_neg, out_scale)) => Ok((pack_b32(out_neg, &q), out_scale)),
      Err(err) => Err(err),
    },
    Err(err) => Err(err),
  }
}

/// Full wide `u64` limb division at an explicit `target_scale`, exact when `mode == None`.
#[inline]
const fn div_at_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  target_scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b64::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if int::unsigned::b64::is_zero(a_limbs) {
    return Ok(([0; N], target_scale));
  }
  let a_neg = signed && int::signed::b64::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b64::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let b_neg = signed && int::signed::b64::is_negative(b_limbs);
  let b_mag = if b_neg {
    int::signed::b64::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };
  let neg = a_neg ^ b_neg;
  let shift = target_scale as i64 + b_scale as i64 - a_scale as i64;
  match quotient_raw_b64::<N>(neg, (&a_mag, &b_mag), shift, mode, max_digits, max_mag) {
    Ok(q) => match finish_b64(neg, &q, target_scale as i64, signed, max_mag) {
      Ok((out_neg, out_scale)) => Ok((pack_b64(out_neg, &q), out_scale)),
      Err(err) => Err(err),
    },
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_div {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero (including `0 / 0`), or
      /// [`DynamicDecimalError::OutOfRange`] if the rounded quotient at `scale` exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      pub const fn div_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_div!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_div!(@load $sign rhs.coefficient);
        match div_at_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          scale,
          Some(mode),
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_div!(@pack $sign $repr, neg, mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
      #[must_use]
      #[inline]
      pub const fn checked_div(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
        match self.div_round(rhs, scale, mode) {
          Ok(value) => Some(value),
          Err(_) => None,
        }
      }

      /// Computes the exact quotient `self / rhs` at `scale` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
      /// [`DynamicDecimalError::OutOfRange`] if the truncated quotient exceeds `DIGITS` digits, or
      /// [`DynamicDecimalError::Inexact`] if the quotient has any nonzero remainder at `scale`.
      #[inline]
      pub const fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_div!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_div!(@load $sign rhs.coefficient);
        match div_at_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          scale,
          None,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_div!(@pack $sign $repr, neg, mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }
    }
  )+};
  (@load signed $raw:expr) => {
    ($raw < 0, $raw.unsigned_abs() as u128)
  };
  (@load unsigned $raw:expr) => {
    (false, $raw as u128)
  };
  (@pack signed $repr:ident, $neg:expr, $mag:expr) => {
    if $neg {
      (0 as $repr).wrapping_sub($mag as $repr)
    } else {
      $mag as $repr
    }
  };
  (@pack unsigned $repr:ident, $neg:expr, $mag:expr) => {{
    let _ = $neg;
    $mag as $repr
  }};
}

macro_rules! impl_fixed_div {
  (
    $(#[$doc_cfg:meta])* [$($c:tt)*], $kind:ident, $repr:ty, $inline:ty,
    $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] or [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn div_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_div!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_div!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            div_at_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              scale,
              Some(mode),
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_div!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_div!(
              @div_at_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              scale, Some(mode), Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), out_scale))
      }

      /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_div(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
        row_op!(@ok [$($c)*], self.div_round(rhs, scale, mode))
      }

      /// Computes the exact quotient `self / rhs` at `scale` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub $($c)* fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_div!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_div!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            div_at_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              scale,
              None,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_div!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_div!(
              @div_at_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              scale, None, Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), out_scale))
      }
    }
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@pack_small u32, $neg:expr, $mag:expr) => {
    pack_u32_small::<N>($neg, $mag)
  };
  (@pack_small u64, $neg:expr, $mag:expr) => {
    pack_u64_small::<N>($neg, $mag)
  };
  (@div_at_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $scale:expr, $mode:expr, $digits:expr, $max:expr) => {
    div_at_b32::<N>($signed, $lhs, $rhs, $scale, $mode, $digits, $max)
  };
  (@div_at_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $scale:expr, $mode:expr, $digits:expr, $max:expr) => {
    div_at_b64::<N>($signed, $lhs, $rhs, $scale, $mode, $digits, $max)
  };
}

macro_rules! impl_array_div {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_div!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_div {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_div!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $_cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_div!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_div!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Divides `self` by `rhs` and rounds the exact quotient once to `scale` under `mode`,
    /// allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::DivisionByZero`] or [`DynamicDecimalError::OutOfRange`]
    /// without allocating.
    #[inline]
    pub fn div_round(
      &self,
      rhs: &Self,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, out_scale) = impl_heap_div!(
        @div_at $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, scale, Some(mode), Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Returns `Some(self / rhs)` rounded once to `scale` under `mode`, or `None` on failure.
    #[must_use]
    #[inline]
    pub fn checked_div(&self, rhs: &Self, scale: i32, mode: RoundingMode) -> Option<Self> {
      self.div_round(rhs, scale, mode).ok()
    }

    /// Computes the exact quotient `self / rhs` at `scale` without rounding, allocating only on
    /// success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::OutOfRange`], or
    /// [`DynamicDecimalError::Inexact`] without allocating.
    #[inline]
    pub fn div_exact_at(&self, rhs: &Self, scale: i32) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, out_scale) = impl_heap_div!(
        @div_at $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, scale, None, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }
  };
  (
    @div_at small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match div_at_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_at small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match div_at_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_at small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match div_at_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_at small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match div_at_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_at wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    div_at_b32::<$n>(
      row_op!(@is_signed $sign),
      ($a, $as),
      ($b, $bs),
      $scale,
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @div_at wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    div_at_b64::<$n>(
      row_op!(@is_signed $sign),
      ($a, $as),
      ($b, $bs),
      $scale,
      $mode,
      $digits,
      &$max_mag,
    )
  };
}

dynamic_rows!(@natives impl_native_div);
dynamic_array_shapes!(impl_array_div);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_div, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_div, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_div,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_div,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
