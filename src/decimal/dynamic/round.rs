//! Rescaling and explicit single-pass rounding for [`DynamicDecimal`].
//!
//! All rounding paths — `rescale`, `round_integer`, `round_dp`, `round_significant`, and rounded
//! multiplication — share the same chunked `cut` and `rounding::increments` kernels so every
//! operation rounds at most once.

use core::{cmp::Ordering, num::NonZeroU32};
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

/// Drops `drop > 0` trailing decimal places from a nonzero `u128` magnitude.
///
/// Returns `(quotient, discarded_nonzero, half_ordering)` where `half_ordering` compares the exact
/// remainder `mag % 10^drop` against `10^drop / 2`.
pub(super) const fn cut_u128(
  mut mag: u128,
  drop: u64,
  max_possible_digits: u32,
) -> (u128, bool, Ordering) {
  if drop > max_possible_digits as u64 {
    return (0, true, Ordering::Less);
  }
  let mut sticky = false;
  let mut remaining = drop;
  while remaining > 38 {
    let divisor = int::u128::pow10(38);
    let q = mag / divisor;
    let r = mag % divisor;
    if r != 0 {
      sticky = true;
    }
    mag = q;
    remaining -= 38;
    if mag == 0 {
      return (0, true, Ordering::Less);
    }
  }
  let divisor = int::u128::pow10(remaining as u32);
  let q = mag / divisor;
  let r = mag % divisor;
  let lost = sticky || r != 0;
  let rest = divisor - r;
  let half = if r < rest {
    Ordering::Less
  } else if r > rest || sticky {
    Ordering::Greater
  } else {
    Ordering::Equal
  };
  (q, lost, half)
}

/// Drops `drop > 0` trailing decimal places from a nonzero `u32` limb magnitude in 9-digit chunks.
///
/// Returns `(quotient, discarded_nonzero, half_ordering)`.
pub(super) const fn cut_b32<const M: usize>(
  mut mag: [u32; M],
  drop: u64,
  max_possible_digits: u32,
) -> ([u32; M], bool, Ordering) {
  if drop > max_possible_digits as u64 {
    return ([0; M], true, Ordering::Less);
  }
  let mut sticky = false;
  let mut remaining = drop;
  while remaining > 9 {
    let (q, rem) = int::unsigned::b32::div_rem_pow10(&mag, 9);
    if rem[0] != 0 {
      sticky = true;
    }
    mag = q;
    remaining -= 9;
    if int::unsigned::b32::is_zero(&mag) {
      return ([0; M], true, Ordering::Less);
    }
  }
  let step = remaining as u32;
  let (q, rem) = int::unsigned::b32::div_rem_pow10(&mag, step);
  let r = rem[0];
  let divisor = int::u32::pow10(step);
  let lost = sticky || r != 0;
  let rest = divisor - r;
  let half = if r < rest {
    Ordering::Less
  } else if r > rest || sticky {
    Ordering::Greater
  } else {
    Ordering::Equal
  };
  (q, lost, half)
}

/// Drops `drop > 0` trailing decimal places from a nonzero `u64` limb magnitude in 19-digit chunks.
///
/// Returns `(quotient, discarded_nonzero, half_ordering)`.
pub(super) const fn cut_b64<const M: usize>(
  mut mag: [u64; M],
  drop: u64,
  max_possible_digits: u32,
) -> ([u64; M], bool, Ordering) {
  if drop > max_possible_digits as u64 {
    return ([0; M], true, Ordering::Less);
  }
  let mut sticky = false;
  let mut remaining = drop;
  while remaining > 19 {
    let (q, rem) = int::unsigned::b64::div_rem_pow10(&mag, 19);
    if rem[0] != 0 {
      sticky = true;
    }
    mag = q;
    remaining -= 19;
    if int::unsigned::b64::is_zero(&mag) {
      return ([0; M], true, Ordering::Less);
    }
  }
  let step = remaining as u32;
  let (q, rem) = int::unsigned::b64::div_rem_pow10(&mag, step);
  let r = rem[0];
  let divisor = int::u64::pow10(step);
  let lost = sticky || r != 0;
  let rest = divisor - r;
  let half = if r < rest {
    Ordering::Less
  } else if r > rest || sticky {
    Ordering::Greater
  } else {
    Ordering::Equal
  };
  (q, lost, half)
}

/// Applies one rounding decision to a truncated `u128` quotient using the pre-round sign.
#[inline]
pub(super) const fn increment_u128(
  negative: bool,
  cut: (u128, bool, Ordering),
  mode: RoundingMode,
  signed: bool,
  max_mag: u128,
  target_scale: i64,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (mut q, lost, half) = cut;
  let odd = (q & 1) != 0;
  let ends05 = q % 5 == 0;
  if rounding::increments(mode, negative, !lost, half, odd, ends05) {
    match q.checked_add(1) {
      Some(next) => q = next,
      None => return Err(DynamicDecimalError::OutOfRange),
    }
  }
  finish_u128(negative, q, target_scale, signed, max_mag)
}

/// Applies one rounding decision to a truncated `u32` limb quotient using the pre-round sign.
#[inline]
pub(super) const fn increment_b32<const N: usize>(
  negative: bool,
  cut: ([u32; N], bool, Ordering),
  mode: RoundingMode,
  signed: bool,
  max_mag: &[u32; N],
  target_scale: i64,
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (mut q, lost, half) = cut;
  let odd = (q[0] & 1) != 0;
  let ends05 = divisible_by_5_b32(&q);
  if rounding::increments(mode, negative, !lost, half, odd, ends05) {
    let (next, carry) = int::unsigned::b32::overflowing_add(&q, &unit_u32::<N>());
    if carry {
      return Err(DynamicDecimalError::OutOfRange);
    }
    q = next;
  }
  match finish_b32(negative, &q, target_scale, signed, max_mag) {
    Ok((neg, scale)) => Ok((pack_b32(neg, &q), scale)),
    Err(err) => Err(err),
  }
}

/// Applies one rounding decision to a truncated `u64` limb quotient using the pre-round sign.
#[inline]
pub(super) const fn increment_b64<const N: usize>(
  negative: bool,
  cut: ([u64; N], bool, Ordering),
  mode: RoundingMode,
  signed: bool,
  max_mag: &[u64; N],
  target_scale: i64,
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (mut q, lost, half) = cut;
  let odd = (q[0] & 1) != 0;
  let ends05 = divisible_by_5_b64(&q);
  if rounding::increments(mode, negative, !lost, half, odd, ends05) {
    let (next, carry) = int::unsigned::b64::overflowing_add(&q, &unit_u64::<N>());
    if carry {
      return Err(DynamicDecimalError::OutOfRange);
    }
    q = next;
  }
  match finish_b64(negative, &q, target_scale, signed, max_mag) {
    Ok((neg, scale)) => Ok((pack_b64(neg, &q), scale)),
    Err(err) => Err(err),
  }
}

/// Expands a nonzero `u128` magnitude by `10^gap` and validates against `max_mag` and `target_scale`.
#[inline]
pub(super) const fn expand_u128(
  negative: bool,
  mag: u128,
  gap: u64,
  target_scale: i64,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if gap == 0 {
    return finish_u128(negative, mag, target_scale, signed, max_mag);
  }
  if gap >= max_digits as u64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match mag.checked_mul(int::u128::pow10(gap as u32)) {
    Some(scaled) => finish_u128(negative, scaled, target_scale, signed, max_mag),
    None => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Expands a nonzero `u32` limb magnitude by `10^gap` and validates against `max_mag`.
#[inline]
pub(super) const fn expand_b32<const N: usize>(
  negative: bool,
  mag: &[u32; N],
  gap: u64,
  target_scale: i64,
  signed: bool,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if gap == 0 {
    return match finish_b32(negative, mag, target_scale, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b32(neg, mag), scale)),
      Err(err) => Err(err),
    };
  }
  if gap >= max_digits as u64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match int::unsigned::b32::checked_mul_pow10(mag, gap as u32) {
    Some(scaled) => match finish_b32(negative, &scaled, target_scale, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b32(neg, &scaled), scale)),
      Err(err) => Err(err),
    },
    None => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Expands a nonzero `u64` limb magnitude by `10^gap` and validates against `max_mag`.
#[inline]
pub(super) const fn expand_b64<const N: usize>(
  negative: bool,
  mag: &[u64; N],
  gap: u64,
  target_scale: i64,
  signed: bool,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if gap == 0 {
    return match finish_b64(negative, mag, target_scale, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b64(neg, mag), scale)),
      Err(err) => Err(err),
    };
  }
  if gap >= max_digits as u64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match int::unsigned::b64::checked_mul_pow10(mag, gap as u32) {
    Some(scaled) => match finish_b64(negative, &scaled, target_scale, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b64(neg, &scaled), scale)),
      Err(err) => Err(err),
    },
    None => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Shifts a `u128`-backed decimal from `src.2` to `target_scale`, exactly when `mode` is `None` or
/// rounding once under `Some(mode)`.
#[inline]
const fn shift_u128(
  src: (bool, u128, i32),
  target_scale: i64,
  mode: Option<RoundingMode>,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (negative, mag, src_scale) = src;
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if mag == 0 {
    return Ok((false, 0, target_scale as i32));
  }
  let delta = target_scale - src_scale as i64;
  if delta >= 0 {
    return expand_u128(
      negative,
      mag,
      delta as u64,
      target_scale,
      signed,
      max_digits,
      max_mag,
    );
  }
  let drop = (-delta) as u64;
  let (q, lost, half) = cut_u128(mag, drop, max_digits);
  match mode {
    None => {
      if lost {
        Err(DynamicDecimalError::Inexact)
      } else {
        finish_u128(negative, q, target_scale, signed, max_mag)
      }
    }
    Some(m) => increment_u128(negative, (q, lost, half), m, signed, max_mag, target_scale),
  }
}

/// Shifts a wide `u32` limb decimal from `src_scale` to `target_scale`.
#[inline]
const fn shift_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  src_scale: i32,
  target_scale: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(([0; N], target_scale as i32));
  }
  let negative = signed && int::signed::b32::is_negative(limbs);
  let mag = if negative {
    int::signed::b32::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let delta = target_scale - src_scale as i64;
  if delta >= 0 {
    return expand_b32(
      negative,
      &mag,
      delta as u64,
      target_scale,
      signed,
      max_digits,
      max_mag,
    );
  }
  let drop = (-delta) as u64;
  let (q, lost, half) = cut_b32(mag, drop, max_digits);
  match mode {
    None => {
      if lost {
        Err(DynamicDecimalError::Inexact)
      } else {
        match finish_b32(negative, &q, target_scale, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b32(neg, &q), scale)),
          Err(err) => Err(err),
        }
      }
    }
    Some(m) => increment_b32(negative, (q, lost, half), m, signed, max_mag, target_scale),
  }
}

/// Shifts a wide `u64` limb decimal from `src_scale` to `target_scale`.
#[inline]
const fn shift_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  src_scale: i32,
  target_scale: i64,
  mode: Option<RoundingMode>,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(([0; N], target_scale as i32));
  }
  let negative = signed && int::signed::b64::is_negative(limbs);
  let mag = if negative {
    int::signed::b64::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let delta = target_scale - src_scale as i64;
  if delta >= 0 {
    return expand_b64(
      negative,
      &mag,
      delta as u64,
      target_scale,
      signed,
      max_digits,
      max_mag,
    );
  }
  let drop = (-delta) as u64;
  let (q, lost, half) = cut_b64(mag, drop, max_digits);
  match mode {
    None => {
      if lost {
        Err(DynamicDecimalError::Inexact)
      } else {
        match finish_b64(negative, &q, target_scale, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b64(neg, &q), scale)),
          Err(err) => Err(err),
        }
      }
    }
    Some(m) => increment_b64(negative, (q, lost, half), m, signed, max_mag, target_scale),
  }
}

/// Computes `min(scale, places)` in `i64` before narrowing back to `i32`.
#[inline]
const fn dp_target(scale: i32, places: u32) -> i32 {
  if (scale as i64) < (places as i64) {
    scale
  } else {
    places as i32
  }
}

/// Rounds a `u128`-backed decimal to at most `digits` coefficient digits, handling carry to `10^p`.
#[inline]
const fn round_significant_u128(
  src: (bool, u128, i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (negative, mag, scale) = src;
  if mag == 0 {
    return Ok((false, 0, scale));
  }
  let len = count_digits_u128(mag);
  let p = digits.get();
  if p >= len {
    return Ok((negative, mag, scale));
  }
  let drop = (len - p) as u64;
  let mut target_scale = scale as i64 - drop as i64;
  let (mut q, lost, half) = cut_u128(mag, drop, max_digits);
  if rounding::increments(mode, negative, !lost, half, (q & 1) != 0, q % 5 == 0) {
    q += 1;
  }
  // `p < len <= max_digits <= 38`, so `10^p` fits in `u128`.
  if q == int::u128::pow10(p) {
    q = int::u128::pow10(p - 1);
    target_scale -= 1;
  }
  finish_u128(negative, q, target_scale, signed, max_mag)
}

/// Rounds a wide `u32` limb decimal to at most `digits` coefficient digits.
#[inline]
const fn round_significant_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(([0; N], scale));
  }
  let negative = signed && int::signed::b32::is_negative(limbs);
  let mag = if negative {
    int::signed::b32::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let len = count_digits_b32::<N>(&mag);
  let p = digits.get();
  if p >= len {
    return Ok((*limbs, scale));
  }
  let drop = (len - p) as u64;
  let mut target_scale = scale as i64 - drop as i64;
  let (mut q, lost, half) = cut_b32(mag, drop, max_digits);
  let odd = (q[0] & 1) != 0;
  let ends05 = divisible_by_5_b32(&q);
  if rounding::increments(mode, negative, !lost, half, odd, ends05) {
    q = int::unsigned::b32::overflowing_add(&q, &unit_u32::<N>()).0;
  }
  if matches!(
    int::unsigned::b32::cmp(&q, &int::unsigned::b32::pow10::<N>(p)),
    Ordering::Equal
  ) {
    q = int::unsigned::b32::pow10::<N>(p - 1);
    target_scale -= 1;
  }
  match finish_b32(negative, &q, target_scale, signed, max_mag) {
    Ok((neg, checked_scale)) => Ok((pack_b32(neg, &q), checked_scale)),
    Err(err) => Err(err),
  }
}

/// Rounds a wide `u64` limb decimal to at most `digits` coefficient digits.
#[inline]
const fn round_significant_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(([0; N], scale));
  }
  let negative = signed && int::signed::b64::is_negative(limbs);
  let mag = if negative {
    int::signed::b64::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let len = count_digits_b64::<N>(&mag);
  let p = digits.get();
  if p >= len {
    return Ok((*limbs, scale));
  }
  let drop = (len - p) as u64;
  let mut target_scale = scale as i64 - drop as i64;
  let (mut q, lost, half) = cut_b64(mag, drop, max_digits);
  let odd = (q[0] & 1) != 0;
  let ends05 = divisible_by_5_b64(&q);
  if rounding::increments(mode, negative, !lost, half, odd, ends05) {
    q = int::unsigned::b64::overflowing_add(&q, &unit_u64::<N>()).0;
  }
  if matches!(
    int::unsigned::b64::cmp(&q, &int::unsigned::b64::pow10::<N>(p)),
    Ordering::Equal
  ) {
    q = int::unsigned::b64::pow10::<N>(p - 1);
    target_scale -= 1;
  }
  match finish_b64(negative, &q, target_scale, signed, max_mag) {
    Ok((neg, checked_scale)) => Ok((pack_b64(neg, &q), checked_scale)),
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_round {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Changes the scale to `scale` without rounding, padding or dropping only trailing zeros.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Inexact`] if lowering the scale would discard nonzero
      /// digits, or [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed
      /// `DIGITS` coefficient digits.
      #[inline]
      pub const fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
        let (negative, mag) = impl_native_round!(@load $sign self.coefficient);
        match shift_u128(
          (negative, mag, self.scale),
          scale as i64,
          None,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, coeff, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_round!(@pack $sign $repr, neg, coeff),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Changes the scale to `scale`, rounding once under `mode` when reducing scale.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS`
      /// coefficient digits.
      #[inline]
      pub const fn rescale(
        &self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (negative, mag) = impl_native_round!(@load $sign self.coefficient);
        match shift_u128(
          (negative, mag, self.scale),
          scale as i64,
          Some(mode),
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, coeff, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_round!(@pack $sign $repr, neg, coeff),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Rounds to an integer at scale `0` under `mode`, expanding if `self.scale() < 0`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if expanding from a negative scale exceeds
      /// `DIGITS` coefficient digits.
      #[inline]
      pub const fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        self.rescale(0, mode)
      }

      /// Rounds to at most `places` decimal places under `mode` without padding shorter scales.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError`] only on an internal scale check failure (unreachable for
      /// non-expanding scales).
      #[inline]
      pub const fn round_dp(
        &self,
        places: u32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        self.rescale(dp_target(self.scale, places), mode)
      }

      /// Rounds a nonzero coefficient to at most `digits` total coefficient digits under `mode`,
      /// leaving zero and shorter coefficients unchanged.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if reducing the scale (including a
      /// carry to `10^digits`) would fall below `i32::MIN`.
      #[inline]
      pub const fn round_significant(
        &self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (negative, mag) = impl_native_round!(@load $sign self.coefficient);
        match round_significant_u128(
          (negative, mag, self.scale),
          digits,
          mode,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, coeff, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_round!(@pack $sign $repr, neg, coeff),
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

macro_rules! impl_fixed_round {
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
      /// Changes the scale to `scale` without rounding, padding or dropping only trailing zeros.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Inexact`] if lowering the scale would discard nonzero
      /// digits, or [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS`
      /// coefficient digits.
      #[inline]
      pub $($c)* fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let (out, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_round!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          let (neg, coeff, out_scale) = row_op!(
            @try [$($c)*],
            shift_u128(
              (neg, mag, self.scale),
              scale as i64,
              None,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_round!(@pack_small $limb, neg, coeff), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_round!(
              @shift_wide $mod, Self::SIGNED, limbs, self.scale, scale as i64, None,
              Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, out), out_scale))
      }

      /// Changes the scale to `scale`, rounding once under `mode` when reducing scale.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if raising the scale would exceed `DIGITS`
      /// coefficient digits.
      #[inline]
      pub $($c)* fn rescale(
        &self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let (out, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_round!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          let (neg, coeff, out_scale) = row_op!(
            @try [$($c)*],
            shift_u128(
              (neg, mag, self.scale),
              scale as i64,
              Some(mode),
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_round!(@pack_small $limb, neg, coeff), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_round!(
              @shift_wide $mod, Self::SIGNED, limbs, self.scale, scale as i64, Some(mode),
              Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, out), out_scale))
      }

      /// Rounds to an integer at scale `0` under `mode`, expanding if `self.scale() < 0`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if expanding from a negative scale exceeds
      /// `DIGITS` coefficient digits.
      #[inline]
      pub $($c)* fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
        self.rescale(0, mode)
      }

      /// Rounds to at most `places` decimal places under `mode` without padding shorter scales.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError`] only on an internal scale check failure.
      #[inline]
      pub $($c)* fn round_dp(
        &self,
        places: u32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        self.rescale(dp_target(self.scale, places), mode)
      }

      /// Rounds a nonzero coefficient to at most `digits` total coefficient digits under `mode`,
      /// leaving zero and shorter coefficients unchanged.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if reducing the scale (including a carry
      /// to `10^digits`) would fall below `i32::MIN`.
      #[inline]
      pub $($c)* fn round_significant(
        &self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let (out, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_round!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          let (neg, coeff, out_scale) = row_op!(
            @try [$($c)*],
            round_significant_u128(
              (neg, mag, self.scale),
              digits,
              mode,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_round!(@pack_small $limb, neg, coeff), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_round!(
              @round_sig_wide $mod, Self::SIGNED, limbs, self.scale, digits, mode,
              Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, out), out_scale))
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
  (@shift_wide b32, $signed:expr, $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max:expr) => {
    shift_b32::<N>($signed, $limbs, $src, $target, $mode, $digits, $max)
  };
  (@shift_wide b64, $signed:expr, $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max:expr) => {
    shift_b64::<N>($signed, $limbs, $src, $target, $mode, $digits, $max)
  };
  (@round_sig_wide b32, $signed:expr, $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max:expr) => {
    round_significant_b32::<N>($signed, $limbs, $src, $p, $mode, $digits, $max)
  };
  (@round_sig_wide b64, $signed:expr, $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max:expr) => {
    round_significant_b64::<N>($signed, $limbs, $src, $p, $mode, $digits, $max)
  };
}

macro_rules! impl_array_round {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_round!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_round {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_round!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_round!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_round!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Changes the scale to `scale` without rounding, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Inexact`] or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn rescale_exact(&self, scale: i32) -> Result<Self, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let (out, out_scale) = impl_heap_round!(
        @shift $tier, $sign, $limb, $bits, $n,
        limbs, self.scale, scale as i64, None, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Changes the scale to `scale`, rounding once under `mode` when reducing scale, allocating
    /// only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] without allocating if raising the scale
    /// exceeds `DIGITS`.
    #[inline]
    pub fn rescale(&self, scale: i32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let (out, out_scale) = impl_heap_round!(
        @shift $tier, $sign, $limb, $bits, $n,
        limbs, self.scale, scale as i64, Some(mode), Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Rounds to an integer at scale `0` under `mode`, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] without allocating if expanding from a
    /// negative scale exceeds `DIGITS`.
    #[inline]
    pub fn round_integer(&self, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      self.rescale(0, mode)
    }

    /// Rounds to at most `places` decimal places under `mode` without padding shorter scales.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError`] only on an internal scale check failure.
    #[inline]
    pub fn round_dp(&self, places: u32, mode: RoundingMode) -> Result<Self, DynamicDecimalError> {
      self.rescale(dp_target(self.scale, places), mode)
    }

    /// Rounds a nonzero coefficient to at most `digits` total coefficient digits under `mode`,
    /// allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::ScaleOutOfRange`] without allocating if reducing the scale
    /// falls below `i32::MIN`.
    #[inline]
    pub fn round_significant(
      &self,
      digits: NonZeroU32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let (out, out_scale) = impl_heap_round!(
        @round_sig $tier, $sign, $limb, $bits, $n,
        limbs, self.scale, digits, mode, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }
  };
  (
    @shift small, signed, u32, $bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    match shift_u128((neg, mag, $src), $target, $mode, true, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u32_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @shift small, unsigned, u32, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    match shift_u128((neg, mag, $src), $target, $mode, false, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u32_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @shift small, signed, u64, $bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    match shift_u128((neg, mag, $src), $target, $mode, true, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u64_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @shift small, unsigned, u64, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    match shift_u128((neg, mag, $src), $target, $mode, false, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u64_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @shift wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    shift_b32::<$n>(
      row_op!(@is_signed $sign),
      $limbs,
      $src,
      $target,
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @shift wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $target:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    shift_b64::<$n>(
      row_op!(@is_signed $sign),
      $limbs,
      $src,
      $target,
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @round_sig small, signed, u32, $bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    match round_significant_u128((neg, mag, $src), $p, $mode, true, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u32_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @round_sig small, unsigned, u32, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    match round_significant_u128((neg, mag, $src), $p, $mode, false, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u32_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @round_sig small, signed, u64, $bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    match round_significant_u128((neg, mag, $src), $p, $mode, true, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u64_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @round_sig small, unsigned, u64, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    match round_significant_u128((neg, mag, $src), $p, $mode, false, $digits, $max_mag) {
      Ok((neg, coeff, out_scale)) => Ok((pack_u64_small::<$n>(neg, coeff), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @round_sig wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    round_significant_b32::<$n>(
      row_op!(@is_signed $sign),
      $limbs,
      $src,
      $p,
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @round_sig wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $limbs:expr, $src:expr, $p:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    round_significant_b64::<$n>(
      row_op!(@is_signed $sign),
      $limbs,
      $src,
      $p,
      $mode,
      $digits,
      &$max_mag,
    )
  };
}

dynamic_rows!(@natives impl_native_round);
dynamic_array_shapes!(impl_array_round);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_round, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_round, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_round,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_round,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
