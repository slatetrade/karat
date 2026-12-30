//! Exact nonnegative integer powers for [`DynamicDecimal`].

use core::cmp::Ordering;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, load_small_u32, load_small_u64, pack_b32, pack_b64,
    pack_u32_small, pack_u64_small, unit_u32, unit_u64,
  },
};
use crate::{Int, Uint, int, layout::Layout, width::FillsRepr};

/// Exact nonnegative integer power for `u128`-backed storages.
#[inline]
const fn power_u128(
  neg: bool,
  mag: u128,
  scale: i32,
  exponent: u32,
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  if exponent == 0 {
    return Ok((false, 1, 0));
  }
  let target_scale = (scale as i64) * (exponent as i64);
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if mag == 0 {
    return Ok((false, 0, target_scale as i32));
  }
  let result_neg = neg && (exponent & 1) != 0;
  if exponent == 1 {
    return Ok((neg, mag, scale));
  }
  if mag == 1 {
    return Ok((result_neg, 1, target_scale as i32));
  }
  let mut acc = 1_u128;
  let mut base = mag;
  let mut exp = exponent;
  loop {
    if (exp & 1) != 0 {
      match acc.checked_mul(base) {
        Some(next) if next <= max_mag => acc = next,
        _ => return Err(DynamicDecimalError::OutOfRange),
      }
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    match base.checked_mul(base) {
      Some(next) if next <= max_mag => base = next,
      _ => return Err(DynamicDecimalError::OutOfRange),
    }
  }
  finish_u128(result_neg, acc, target_scale, signed, max_mag)
}

/// Checked bounded magnitude product in `N` `u32` limbs.
#[inline]
const fn mul_bounded_b32<const N: usize>(
  a: &[u32; N],
  b: &[u32; N],
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  let (low, high) = int::unsigned::b32::widening_mul(a, b);
  if !int::unsigned::b32::is_zero(&high) || !int::unsigned::b32::le(&low, max_mag) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(low)
}

/// Exact nonnegative integer power for wide `u32` limb storages.
#[inline]
const fn power_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  exponent: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  if exponent == 0 {
    return Ok((unit_u32::<N>(), 0));
  }
  let target_scale = (scale as i64) * (exponent as i64);
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(([0; N], target_scale as i32));
  }
  let neg = signed && int::signed::b32::is_negative(limbs);
  let mag = if neg {
    int::signed::b32::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let result_neg = neg && (exponent & 1) != 0;
  if exponent == 1 {
    return Ok((*limbs, scale));
  }
  let one = unit_u32::<N>();
  if matches!(int::unsigned::b32::cmp(&mag, &one), Ordering::Equal) {
    return Ok((pack_b32(result_neg, &one), target_scale as i32));
  }
  let mut acc = one;
  let mut base = mag;
  let mut exp = exponent;
  loop {
    if (exp & 1) != 0 {
      match mul_bounded_b32(&acc, &base, max_mag) {
        Ok(next) => acc = next,
        Err(err) => return Err(err),
      }
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    match mul_bounded_b32(&base, &base, max_mag) {
      Ok(next) => base = next,
      Err(err) => return Err(err),
    }
  }
  match finish_b32(result_neg, &acc, target_scale, signed, max_mag) {
    Ok((n, out_scale)) => Ok((pack_b32(n, &acc), out_scale)),
    Err(err) => Err(err),
  }
}

/// Checked bounded magnitude product in `N` `u64` limbs.
#[inline]
const fn mul_bounded_b64<const N: usize>(
  a: &[u64; N],
  b: &[u64; N],
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  let (low, high) = int::unsigned::b64::widening_mul(a, b);
  if !int::unsigned::b64::is_zero(&high) || !int::unsigned::b64::le(&low, max_mag) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok(low)
}

/// Exact nonnegative integer power for wide `u64` limb storages.
#[inline]
const fn power_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  exponent: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  if exponent == 0 {
    return Ok((unit_u64::<N>(), 0));
  }
  let target_scale = (scale as i64) * (exponent as i64);
  if target_scale < i32::MIN as i64 || target_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(([0; N], target_scale as i32));
  }
  let neg = signed && int::signed::b64::is_negative(limbs);
  let mag = if neg {
    int::signed::b64::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let result_neg = neg && (exponent & 1) != 0;
  if exponent == 1 {
    return Ok((*limbs, scale));
  }
  let one = unit_u64::<N>();
  if matches!(int::unsigned::b64::cmp(&mag, &one), Ordering::Equal) {
    return Ok((pack_b64(result_neg, &one), target_scale as i32));
  }
  let mut acc = one;
  let mut base = mag;
  let mut exp = exponent;
  loop {
    if (exp & 1) != 0 {
      match mul_bounded_b64(&acc, &base, max_mag) {
        Ok(next) => acc = next,
        Err(err) => return Err(err),
      }
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    match mul_bounded_b64(&base, &base, max_mag) {
      Ok(next) => base = next,
      Err(err) => return Err(err),
    }
  }
  match finish_b64(result_neg, &acc, target_scale, signed, max_mag) {
    Ok((n, out_scale)) => Ok((pack_b64(n, &acc), out_scale)),
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_pow {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Raises `self` to a nonnegative integer `exponent`, returning `1` at scale `0` for
      /// `exponent == 0` (including `0^0`).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `exponent * self.scale()` lies
      /// outside `i32` (including for zero), or [`DynamicDecimalError::OutOfRange`] if the exact
      /// power exceeds `DIGITS` coefficient digits.
      #[inline]
      pub const fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
        let (neg, mag) = impl_native_pow!(@load $sign self.coefficient);
        match power_u128(neg, mag, self.scale, exponent, Self::SIGNED, Self::MAX_MAG) {
          Ok((out_neg, out_mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_pow!(@pack $sign $repr, out_neg, out_mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self^exponent)` or `None` if exact exponentiation fails.
      #[must_use]
      #[inline]
      pub const fn checked_pow(&self, exponent: u32) -> Option<Self> {
        match self.try_pow(exponent) {
          Ok(value) => Some(value),
          Err(_) => None,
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

macro_rules! impl_fixed_pow {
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
      /// Raises `self` to a nonnegative integer `exponent`, returning `1` at scale `0` for
      /// `exponent == 0` (including `0^0`).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] or [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn try_pow(&self, exponent: u32) -> Result<Self, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let (out, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_pow!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          let (out_neg, out_mag, out_scale) = row_op!(
            @try [$($c)*],
            power_u128(neg, mag, self.scale, exponent, Self::SIGNED, Self::MAX_SMALL)
          );
          (impl_fixed_pow!(@pack_small $limb, out_neg, out_mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_pow!(
              @power_wide $mod, Self::SIGNED, limbs, self.scale, exponent, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, out), out_scale))
      }

      /// Returns `Some(self^exponent)` or `None` if exact exponentiation fails.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_pow(&self, exponent: u32) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_pow(exponent))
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
  (@power_wide b32, $signed:expr, $limbs:expr, $scale:expr, $exp:expr, $max:expr) => {
    power_b32::<N>($signed, $limbs, $scale, $exp, $max)
  };
  (@power_wide b64, $signed:expr, $limbs:expr, $scale:expr, $exp:expr, $max:expr) => {
    power_b64::<N>($signed, $limbs, $scale, $exp, $max)
  };
}

macro_rules! impl_array_pow {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_pow!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_pow {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_pow!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      [], heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_pow);
dynamic_array_shapes!(impl_array_pow);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_pow, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_pow, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_pow,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_pow,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
