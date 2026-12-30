//! Exact and single-rounded multiplication for [`DynamicDecimal`].
//!
//! `try_mul` computes the exact product at `lhs.scale() + rhs.scale()` without dropping trailing
//! zeros. `mul_round` rounds the exact full-width product once into the requested `scale` under
//! `mode`, even when the intermediate product or `lhs.scale() + rhs.scale()` alone would overflow.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  lens::with_lens,
  round::{
    cut_b32, cut_b64, cut_u128, expand_b32, expand_b64, expand_u128, increment_b32, increment_b64,
    increment_u128,
  },
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, load_signed_u32_small, load_signed_u64_small,
    load_small_u32, load_small_u64, load_unsigned_u32_small, load_unsigned_u64_small, pack_b32,
    pack_b64, pack_u32_small, pack_u64_small,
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
  width::{Canonical, FillsRepr},
};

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
const fn low_half_u32<const N: usize, const N2: usize>(limbs: &[u32; N2]) -> [u32; N] {
  let mut out = [0_u32; N];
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
const fn low_half_u64<const N: usize, const N2: usize>(limbs: &[u64; N2]) -> [u64; N] {
  let mut out = [0_u64; N];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Exact `u128`-backed product at `lhs.2 + rhs.2`.
#[inline]
pub(super) const fn product_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  let scale = a_scale as i64 + b_scale as i64;
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if a_mag == 0 || b_mag == 0 {
    return Ok((false, 0, scale as i32));
  }
  let neg = a_neg ^ b_neg;
  match a_mag.checked_mul(b_mag) {
    Some(prod) => finish_u128(neg, prod, scale, signed, max_mag),
    None => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Exact wide `u32` limb product at `lhs.1 + rhs.1`.
#[inline]
pub(super) const fn product_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  let scale = a_scale as i64 + b_scale as i64;
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b32::is_zero(a_limbs) || int::unsigned::b32::is_zero(b_limbs) {
    return Ok(([0; N], scale as i32));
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
  let (low, high) = int::unsigned::b32::widening_mul(&a_mag, &b_mag);
  if !int::unsigned::b32::is_zero(&high) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match finish_b32(a_neg ^ b_neg, &low, scale, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b32(neg, &low), out_scale)),
    Err(err) => Err(err),
  }
}

/// Exact wide `u64` limb product at `lhs.1 + rhs.1`.
#[inline]
pub(super) const fn product_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  let scale = a_scale as i64 + b_scale as i64;
  if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b64::is_zero(a_limbs) || int::unsigned::b64::is_zero(b_limbs) {
    return Ok(([0; N], scale as i32));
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
  let (low, high) = int::unsigned::b64::widening_mul(&a_mag, &b_mag);
  if !int::unsigned::b64::is_zero(&high) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match finish_b64(a_neg ^ b_neg, &low, scale, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b64(neg, &low), out_scale)),
    Err(err) => Err(err),
  }
}

/// Single-rounded `u128`-backed product at `target_scale`, widening to 256 bits via
/// `b64::short_product::<4>` whenever the native product overflows `u128`.
#[inline]
pub(super) const fn mul_round_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  target_scale: i32,
  mode: RoundingMode,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  if a_mag == 0 || b_mag == 0 {
    return Ok((false, 0, target_scale));
  }
  let neg = a_neg ^ b_neg;
  let shift = target_scale as i64 - a_scale as i64 - b_scale as i64;
  match a_mag.checked_mul(b_mag) {
    Some(prod) => {
      if shift >= 0 {
        expand_u128(
          neg,
          prod,
          shift as u64,
          target_scale as i64,
          signed,
          max_digits,
          max_mag,
        )
      } else {
        let cut = cut_u128(prod, (-shift) as u64, 2 * max_digits);
        increment_u128(neg, cut, mode, signed, max_mag, target_scale as i64)
      }
    }
    None => {
      if shift >= 0 {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let prod4 = int::unsigned::b64::short_product::<4>(
        &[a_mag as u64, (a_mag >> 64) as u64],
        &[b_mag as u64, (b_mag >> 64) as u64],
        false,
      );
      let (q4, lost, half) = cut_b64::<4>(prod4, (-shift) as u64, 2 * max_digits);
      if q4[2] != 0 || q4[3] != 0 {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let q = (q4[0] as u128) | ((q4[1] as u128) << 64);
      increment_u128(
        neg,
        (q, lost, half),
        mode,
        signed,
        max_mag,
        target_scale as i64,
      )
    }
  }
}

/// Single-rounded wide `u32` limb product at `target_scale`, retaining the exact `N2 = 2 * N`
/// product before cutting and narrowing.
#[inline]
const fn mul_round_b32_in<const N: usize, const N2: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  target_scale: i32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b32::is_zero(a_limbs) || int::unsigned::b32::is_zero(b_limbs) {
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
  let shift = target_scale as i64 - a_scale as i64 - b_scale as i64;
  let mut prod = [0_u32; N2];
  int::unsigned::b32::multiply_basecase(&mut prod, &a_mag, &b_mag);
  if shift >= 0 {
    if high_nonzero_u32::<N, N2>(&prod) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let low = low_half_u32::<N, N2>(&prod);
    expand_b32(
      neg,
      &low,
      shift as u64,
      target_scale as i64,
      signed,
      max_digits,
      max_mag,
    )
  } else {
    let (q2n, lost, half) = cut_b32::<N2>(prod, (-shift) as u64, 2 * max_digits);
    if high_nonzero_u32::<N, N2>(&q2n) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let q = low_half_u32::<N, N2>(&q2n);
    increment_b32(
      neg,
      (q, lost, half),
      mode,
      signed,
      max_mag,
      target_scale as i64,
    )
  }
}

/// Single-rounded wide `u32` limb product at `target_scale`.
#[inline]
pub(super) const fn mul_round_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  target_scale: i32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  with_lens!(u32, N, |K| mul_round_b32_in::<N, { 2 * K }>(
    signed,
    lhs,
    rhs,
    target_scale,
    mode,
    max_digits,
    max_mag,
  ))
}

/// Single-rounded wide `u64` limb product at `target_scale`, retaining the exact `N2 = 2 * N`
/// product before cutting and narrowing.
#[inline]
const fn mul_round_b64_in<const N: usize, const N2: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  target_scale: i32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b64::is_zero(a_limbs) || int::unsigned::b64::is_zero(b_limbs) {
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
  let shift = target_scale as i64 - a_scale as i64 - b_scale as i64;
  let mut prod = [0_u64; N2];
  int::unsigned::b64::multiply_basecase(&mut prod, &a_mag, &b_mag);
  if shift >= 0 {
    if high_nonzero_u64::<N, N2>(&prod) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let low = low_half_u64::<N, N2>(&prod);
    expand_b64(
      neg,
      &low,
      shift as u64,
      target_scale as i64,
      signed,
      max_digits,
      max_mag,
    )
  } else {
    let (q2n, lost, half) = cut_b64::<N2>(prod, (-shift) as u64, 2 * max_digits);
    if high_nonzero_u64::<N, N2>(&q2n) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let q = low_half_u64::<N, N2>(&q2n);
    increment_b64(
      neg,
      (q, lost, half),
      mode,
      signed,
      max_mag,
      target_scale as i64,
    )
  }
}

/// Single-rounded wide `u64` limb product at `target_scale`.
#[inline]
pub(super) const fn mul_round_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  target_scale: i32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  with_lens!(u64, N, |K| mul_round_b64_in::<N, { 2 * K }>(
    signed,
    lhs,
    rhs,
    target_scale,
    mode,
    max_digits,
    max_mag,
  ))
}

macro_rules! impl_native_mul {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `self.scale() + rhs.scale()` lies
      /// outside `i32` (including when either operand is zero), or
      /// [`DynamicDecimalError::OutOfRange`] if the exact product exceeds `DIGITS` digits.
      #[inline]
      pub const fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_mul!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_mul!(@load $sign rhs.coefficient);
        match product_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          Self::SIGNED,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, scale)) => Ok(Self::from_valid_parts(
            impl_native_mul!(@pack $sign $repr, neg, mag),
            scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self * rhs)` or `None` if exact multiplication fails.
      #[must_use]
      #[inline]
      pub const fn checked_mul(&self, rhs: &Self) -> Option<Self> {
        match self.try_mul(rhs) {
          Ok(value) => Some(value),
          Err(_) => None,
        }
      }

      /// Multiplies `self` and `rhs` at full precision and rounds the exact product once to
      /// `scale` under `mode`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if the rounded product at `scale` exceeds
      /// `DIGITS` coefficient digits.
      #[inline]
      pub const fn mul_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_mul!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_mul!(@load $sign rhs.coefficient);
        match mul_round_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          scale,
          mode,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_mul!(@pack $sign $repr, neg, mag),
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

macro_rules! impl_fixed_mul {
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
      /// Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] or [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_mul!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_mul!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, scale) = row_op!(
            @try [$($c)*],
            product_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              Self::SIGNED,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_mul!(@pack_small $limb, neg, mag), scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_mul!(
              @product_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale), &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), scale))
      }

      /// Returns `Some(self * rhs)` or `None` if exact multiplication fails.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_mul(&self, rhs: &Self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_mul(rhs))
      }

      /// Multiplies `self` and `rhs` at full precision and rounds the exact product once to `scale`
      /// under `mode`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if the rounded product exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      pub $($c)* fn mul_round(
        &self,
        rhs: &Self,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_mul!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_mul!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            mul_round_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              scale,
              mode,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_mul!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_mul!(
              @mul_round_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              scale, mode, Self::DIGITS, &Self::MAX_WIDE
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
  (@product_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $max:expr) => {
    product_b32::<N>($signed, $lhs, $rhs, $max)
  };
  (@product_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $max:expr) => {
    product_b64::<N>($signed, $lhs, $rhs, $max)
  };
  (@mul_round_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $scale:expr, $mode:expr, $digits:expr, $max:expr) => {
    mul_round_b32::<N>($signed, $lhs, $rhs, $scale, $mode, $digits, $max)
  };
  (@mul_round_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $scale:expr, $mode:expr, $digits:expr, $max:expr) => {
    mul_round_b64::<N>($signed, $lhs, $rhs, $scale, $mode, $digits, $max)
  };
}

macro_rules! impl_array_mul {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_mul!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_mul {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_mul!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_mul!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_mul!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`, allocating only on
    /// success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::ScaleOutOfRange`] or [`DynamicDecimalError::OutOfRange`]
    /// without allocating.
    #[inline]
    pub fn try_mul(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, scale) = impl_heap_mul!(
        @product $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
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
    /// under `mode`, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] without allocating if the rounded product
    /// exceeds `DIGITS` coefficient digits.
    #[inline]
    pub fn mul_round(
      &self,
      rhs: &Self,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, out_scale) = impl_heap_mul!(
        @mul_round $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, scale, mode, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }
  };
  (
    @product small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match product_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), true, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u32_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @product small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match product_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), false, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u32_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @product small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match product_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), true, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u64_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @product small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match product_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), false, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u64_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @product wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {
    product_b32::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), &$max_mag)
  };
  (
    @product wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {
    product_b64::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), &$max_mag)
  };
  (
    @mul_round small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match mul_round_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @mul_round small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match mul_round_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @mul_round small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match mul_round_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @mul_round small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match mul_round_u128(
      (a_neg, a_mag, $as), (b_neg, b_mag, $bs), $scale, $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @mul_round wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    mul_round_b32::<$n>(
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
    @mul_round wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    mul_round_b64::<$n>(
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

dynamic_rows!(@natives impl_native_mul);
dynamic_array_shapes!(impl_array_mul);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_mul, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_mul, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_mul,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_mul,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
