//! Significant-digit decimal division (`div_significant`) for [`DynamicDecimal`].
//!
//! Computes `floor(log10(A / B))` with one aligned comparison in `N` limbs, rounds once at
//! `p - 1 - order`, and adjusts any carry to `10^p` before checking the final `i32` scale.

use core::{cmp::Ordering, num::NonZeroU32};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  digits::{count_digits_b32, count_digits_b64, count_digits_u128},
  div::{quotient_raw_b32, quotient_raw_b64, quotient_raw_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, load_small_u32, load_small_u64, pack_b32, pack_b64,
    pack_u32_small, pack_u64_small,
  },
};
use crate::{Int, RoundingMode, Uint, int, layout::Layout, width::FillsRepr};

/// Returns `floor(log10(a / b))` for nonzero `a, b < 10^38`.
#[inline]
const fn order_ratio_u128(a: u128, b: u128) -> i64 {
  let len_a = count_digits_u128(a) as i64;
  let len_b = count_digits_u128(b) as i64;
  let f = len_a - len_b;
  let smaller = if f >= 0 {
    // `len(b) + f == len(a) <= 38`, so `b * 10^f < 10^38` fits in `u128`.
    a < b * int::u128::pow10(f as u32)
  } else {
    // `len(a) + (-f) == len(b) <= 38`, so `a * 10^(-f) < 10^38` fits in `u128`.
    a * int::u128::pow10((-f) as u32) < b
  };
  if smaller { f - 1 } else { f }
}

/// Returns `floor(log10(a / b))` for nonzero wide `u32` limb magnitudes `< 10^DIGITS`.
#[inline]
const fn order_ratio_b32<const N: usize>(a: &[u32; N], b: &[u32; N]) -> i64 {
  let len_a = count_digits_b32::<N>(a) as i64;
  let len_b = count_digits_b32::<N>(b) as i64;
  let f = len_a - len_b;
  let smaller = if f >= 0 {
    let scaled = int::unsigned::b32::mul_pow10(b, f as u32);
    matches!(int::unsigned::b32::cmp(a, &scaled), Ordering::Less)
  } else {
    let scaled = int::unsigned::b32::mul_pow10(a, (-f) as u32);
    matches!(int::unsigned::b32::cmp(&scaled, b), Ordering::Less)
  };
  if smaller { f - 1 } else { f }
}

/// Returns `floor(log10(a / b))` for nonzero wide `u64` limb magnitudes `< 10^DIGITS`.
#[inline]
const fn order_ratio_b64<const N: usize>(a: &[u64; N], b: &[u64; N]) -> i64 {
  let len_a = count_digits_b64::<N>(a) as i64;
  let len_b = count_digits_b64::<N>(b) as i64;
  let f = len_a - len_b;
  let smaller = if f >= 0 {
    let scaled = int::unsigned::b64::mul_pow10(b, f as u32);
    matches!(int::unsigned::b64::cmp(a, &scaled), Ordering::Less)
  } else {
    let scaled = int::unsigned::b64::mul_pow10(a, (-f) as u32);
    matches!(int::unsigned::b64::cmp(&scaled, b), Ordering::Less)
  };
  if smaller { f - 1 } else { f }
}

/// Significant-digit division for `u128`-backed storages.
#[inline]
const fn div_sig_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  if b_mag == 0 {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let p = digits.get();
  if p > max_digits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if a_mag == 0 {
    return Ok((false, 0, 0));
  }
  let neg = a_neg ^ b_neg;
  let order = order_ratio_u128(a_mag, b_mag);
  let k = p as i64 - 1 - order;
  let mut target_scale = a_scale as i64 - b_scale as i64 + k;
  let mut q = match quotient_raw_u128(neg, (a_mag, b_mag), k, Some(mode), max_digits, max_mag) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  // `1 <= p <= max_digits <= 38`, so `10^p <= 10^38 < u128::MAX`.
  if q == int::u128::pow10(p) {
    q = int::u128::pow10(p - 1);
    target_scale -= 1;
  }
  finish_u128(neg, q, target_scale, signed, max_mag)
}

/// Significant-digit division for wide `u32` limb storages.
#[inline]
const fn div_sig_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b32::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let p = digits.get();
  if p > max_digits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if int::unsigned::b32::is_zero(a_limbs) {
    return Ok(([0; N], 0));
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
  let order = order_ratio_b32::<N>(&a_mag, &b_mag);
  let k = p as i64 - 1 - order;
  let mut target_scale = a_scale as i64 - b_scale as i64 + k;
  let mut q = match quotient_raw_b32::<N>(neg, (&a_mag, &b_mag), k, Some(mode), max_digits, max_mag)
  {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  let ten_p = int::unsigned::b32::pow10::<N>(p);
  if matches!(int::unsigned::b32::cmp(&q, &ten_p), Ordering::Equal) {
    q = int::unsigned::b32::pow10::<N>(p - 1);
    target_scale -= 1;
  }
  match finish_b32(neg, &q, target_scale, signed, max_mag) {
    Ok((out_neg, out_scale)) => Ok((pack_b32(out_neg, &q), out_scale)),
    Err(err) => Err(err),
  }
}

/// Significant-digit division for wide `u64` limb storages.
#[inline]
const fn div_sig_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  digits: NonZeroU32,
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b64::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let p = digits.get();
  if p > max_digits {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if int::unsigned::b64::is_zero(a_limbs) {
    return Ok(([0; N], 0));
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
  let order = order_ratio_b64::<N>(&a_mag, &b_mag);
  let k = p as i64 - 1 - order;
  let mut target_scale = a_scale as i64 - b_scale as i64 + k;
  let mut q = match quotient_raw_b64::<N>(neg, (&a_mag, &b_mag), k, Some(mode), max_digits, max_mag)
  {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  let ten_p = int::unsigned::b64::pow10::<N>(p);
  if matches!(int::unsigned::b64::cmp(&q, &ten_p), Ordering::Equal) {
    q = int::unsigned::b64::pow10::<N>(p - 1);
    target_scale -= 1;
  }
  match finish_b64(neg, &q, target_scale, signed, max_mag) {
    Ok((out_neg, out_scale)) => Ok((pack_b64(out_neg, &q), out_scale)),
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_sig {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Divides `self` by `rhs` and rounds once to precisely `digits` coefficient digits under
      /// `mode` (returning `0` at scale `0` when `self` is zero).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
      /// [`DynamicDecimalError::OutOfRange`] if `digits.get() > DIGITS`, or
      /// [`DynamicDecimalError::ScaleOutOfRange`] if the post-carry scale lies outside `i32`.
      #[inline]
      pub const fn div_significant(
        &self,
        rhs: &Self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_sig!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_sig!(@load $sign rhs.coefficient);
        match div_sig_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          digits,
          mode,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_sig!(@pack $sign $repr, neg, mag),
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

macro_rules! impl_fixed_sig {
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
      /// Divides `self` by `rhs` and rounds once to precisely `digits` coefficient digits under
      /// `mode` (returning `0` at scale `0` when `self` is zero).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::ScaleOutOfRange`].
      #[inline]
      pub $($c)* fn div_significant(
        &self,
        rhs: &Self,
        digits: NonZeroU32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_sig!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_sig!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            div_sig_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              digits,
              mode,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_sig!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_sig!(
              @div_sig_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              digits, mode, Self::DIGITS, &Self::MAX_WIDE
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
  (@div_sig_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $p:expr, $mode:expr, $digits:expr, $max:expr) => {
    div_sig_b32::<N>($signed, $lhs, $rhs, $p, $mode, $digits, $max)
  };
  (@div_sig_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $p:expr, $mode:expr, $digits:expr, $max:expr) => {
    div_sig_b64::<N>($signed, $lhs, $rhs, $p, $mode, $digits, $max)
  };
}

macro_rules! impl_array_sig {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_sig!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_sig {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_sig!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      [], heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_sig);
dynamic_array_shapes!(impl_array_sig);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_sig, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_sig, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_sig,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_sig,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
