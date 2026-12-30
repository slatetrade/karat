//! Digit counting, trailing-zero stripping, integrality queries, and normalization for
//! [`DynamicDecimal`].

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_small_u32, load_small_u64,
    load_unsigned_u32_small, load_unsigned_u64_small, pack_b32, pack_b64, pack_u32_small,
    pack_u64_small,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::{ArrayInteger, FromLimbs};
use crate::{
  Int, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Returns the maximum scale decrease `scale - i32::MIN` that still stays within `i32`.
#[inline]
pub(crate) const fn room_to_min(scale: i32) -> u32 {
  (scale as i64 - i32::MIN as i64) as u32
}

/// Counts trailing decimal zeros of a nonzero `u32` remainder `< 10^9`, capped at `max_drop`.
#[inline]
const fn trailing_zeros_u32(mut r: u32, max_drop: u32) -> u32 {
  if max_drop == 0 || (r & 1) != 0 || r % 5 != 0 {
    return 0;
  }
  let mut zeros = 0_u32;
  if zeros + 4 <= max_drop && r % 10_000 == 0 {
    r /= 10_000;
    zeros += 4;
  }
  if zeros + 2 <= max_drop && r % 100 == 0 {
    r /= 100;
    zeros += 2;
  }
  if zeros + 2 <= max_drop && r % 100 == 0 {
    r /= 100;
    zeros += 2;
  }
  if zeros < max_drop && r % 10 == 0 {
    zeros += 1;
  }
  zeros
}

/// Counts trailing decimal zeros of a nonzero `u64` remainder `< 10^19`, capped at `max_drop`.
#[inline]
pub(crate) const fn trailing_zeros_u64(mut r: u64, max_drop: u32) -> u32 {
  if max_drop == 0 || (r & 1) != 0 || r % 5 != 0 {
    return 0;
  }
  let mut zeros = 0_u32;
  while zeros + 8 <= max_drop && r % 100_000_000 == 0 {
    r /= 100_000_000;
    zeros += 8;
  }
  if zeros + 4 <= max_drop && r % 10_000 == 0 {
    r /= 10_000;
    zeros += 4;
  }
  if zeros + 2 <= max_drop && r % 100 == 0 {
    r /= 100;
    zeros += 2;
  }
  if zeros < max_drop && r % 10 == 0 {
    zeros += 1;
  }
  zeros
}

/// Returns `true` iff the unsigned `u32` limb array is divisible by 5 (`2^32 ≡ 1 (mod 5)`).
#[inline]
pub(super) const fn divisible_by_5_b32<const N: usize>(mag: &[u32; N]) -> bool {
  let mut sum = 0_u32;
  let mut i = 0;
  while i < N {
    sum += mag[i] % 5;
    i += 1;
  }
  sum % 5 == 0
}

/// Returns `true` iff the unsigned `u64` limb array is divisible by 5 (`2^64 ≡ 1 (mod 5)`).
#[inline]
pub(super) const fn divisible_by_5_b64<const N: usize>(mag: &[u64; N]) -> bool {
  let mut sum = 0_u32;
  let mut i = 0;
  while i < N {
    sum += (mag[i] % 5) as u32;
    i += 1;
  }
  sum % 5 == 0
}

/// Strips up to `max_drop` trailing decimal zero factors from a `u128` magnitude.
///
/// Returns `(stripped_magnitude, dropped)`. Zero returns `(0, 0)`.
pub(crate) const fn strip_u128(mut mag: u128, max_drop: u32) -> (u128, u32) {
  if mag == 0 || max_drop == 0 {
    return (mag, 0);
  }
  if (mag & 1) != 0 || mag % 5 != 0 {
    return (mag, 0);
  }
  let mut dropped = 0_u32;
  let mut remaining = max_drop;
  while remaining > 0 {
    let step = if remaining > 19 { 19 } else { remaining };
    let divisor = int::u128::pow10(step);
    let q = mag / divisor;
    let r = mag % divisor;
    if r == 0 {
      mag = q;
      dropped += step;
      remaining -= step;
      if (mag & 1) != 0 || mag % 5 != 0 {
        break;
      }
    } else {
      let extra = trailing_zeros_u64(r as u64, step);
      if extra > 0 {
        mag /= int::u128::pow10(extra);
        dropped += extra;
      }
      break;
    }
  }
  (mag, dropped)
}

/// Strips up to `max_drop` trailing decimal zero factors from a `u32` limb magnitude in 9-digit
/// chunks, dividing the pre-division magnitude once when a chunk leaves a nonzero remainder.
pub(super) const fn strip_b32<const N: usize>(mut mag: [u32; N], max_drop: u32) -> ([u32; N], u32) {
  if max_drop == 0 || int::unsigned::b32::is_zero(&mag) {
    return (mag, 0);
  }
  if (mag[0] & 1) != 0 || !divisible_by_5_b32(&mag) {
    return (mag, 0);
  }
  let mut dropped = 0_u32;
  let mut remaining = max_drop;
  while remaining > 0 {
    let step = if remaining > 9 { 9 } else { remaining };
    let (q, rem) = int::unsigned::b32::div_rem_pow10(&mag, step);
    if rem[0] == 0 {
      mag = q;
      dropped += step;
      remaining -= step;
      if (mag[0] & 1) != 0 || !divisible_by_5_b32(&mag) {
        break;
      }
    } else {
      let extra = trailing_zeros_u32(rem[0], step);
      if extra > 0 {
        mag = int::unsigned::b32::div_rem_pow10(&mag, extra).0;
        dropped += extra;
      }
      break;
    }
  }
  (mag, dropped)
}

/// Strips up to `max_drop` trailing decimal zero factors from a `u64` limb magnitude in 19-digit
/// chunks, dividing the pre-division magnitude once when a chunk leaves a nonzero remainder.
pub(super) const fn strip_b64<const N: usize>(mut mag: [u64; N], max_drop: u32) -> ([u64; N], u32) {
  if max_drop == 0 || int::unsigned::b64::is_zero(&mag) {
    return (mag, 0);
  }
  if (mag[0] & 1) != 0 || !divisible_by_5_b64(&mag) {
    return (mag, 0);
  }
  let mut dropped = 0_u32;
  let mut remaining = max_drop;
  while remaining > 0 {
    let step = if remaining > 19 { 19 } else { remaining };
    let (q, rem) = int::unsigned::b64::div_rem_pow10(&mag, step);
    if rem[0] == 0 {
      mag = q;
      dropped += step;
      remaining -= step;
      if (mag[0] & 1) != 0 || !divisible_by_5_b64(&mag) {
        break;
      }
    } else {
      let extra = trailing_zeros_u64(rem[0], step);
      if extra > 0 {
        mag = int::unsigned::b64::div_rem_pow10(&mag, extra).0;
        dropped += extra;
      }
      break;
    }
  }
  (mag, dropped)
}

/// Counts the decimal digits of a `u128` magnitude (zero has 1 digit).
#[inline]
pub(crate) const fn count_digits_u128(mag: u128) -> u32 {
  if mag == 0 { 1 } else { mag.ilog10() + 1 }
}

/// Counts the decimal digits of a `u32` limb magnitude (zero has 1 digit).
#[inline]
pub(super) const fn count_digits_b32<const N: usize>(mag: &[u32; N]) -> u32 {
  let mut i = 4;
  let mut high_nonzero = false;
  while i < N {
    if mag[i] != 0 {
      high_nonzero = true;
      break;
    }
    i += 1;
  }
  if !high_nonzero {
    let mut raw = 0_u128;
    let limit = if N < 4 { N } else { 4 };
    let mut j = 0;
    while j < limit {
      raw |= (mag[j] as u128) << (32 * j);
      j += 1;
    }
    return count_digits_u128(raw);
  }
  let b = match int::unsigned::b32::checked_ilog2(mag) {
    Some(log2) => log2 + 1,
    None => return 1,
  };
  let lo = (((b - 1) * 315_653) >> 20) + 1;
  let hi = ((b * 315_653) >> 20) + 1;
  if lo == hi || int::unsigned::b32::le(mag, &int::unsigned::b32::max_magnitude::<N>(lo)) {
    lo
  } else {
    hi
  }
}

/// Counts the decimal digits of a `u64` limb magnitude (zero has 1 digit).
#[inline]
pub(super) const fn count_digits_b64<const N: usize>(mag: &[u64; N]) -> u32 {
  let mut i = 2;
  let mut high_nonzero = false;
  while i < N {
    if mag[i] != 0 {
      high_nonzero = true;
      break;
    }
    i += 1;
  }
  if !high_nonzero {
    let mut raw = 0_u128;
    let limit = if N < 2 { N } else { 2 };
    let mut j = 0;
    while j < limit {
      raw |= (mag[j] as u128) << (64 * j);
      j += 1;
    }
    return count_digits_u128(raw);
  }
  let b = match int::unsigned::b64::checked_ilog2(mag) {
    Some(log2) => log2 + 1,
    None => return 1,
  };
  let lo = (((b - 1) * 315_653) >> 20) + 1;
  let hi = ((b * 315_653) >> 20) + 1;
  if lo == hi || int::unsigned::b64::le(mag, &int::unsigned::b64::max_magnitude::<N>(lo)) {
    lo
  } else {
    hi
  }
}

/// Counts significant digits (excluding trailing zeros; zero has 1) for a `u128` magnitude.
#[inline]
const fn significant_digits_u128(mag: u128, max_digits: u32) -> u32 {
  if mag == 0 {
    return 1;
  }
  let total = count_digits_u128(mag);
  let (_, dropped) = strip_u128(mag, max_digits);
  total - dropped
}

/// Counts significant digits (excluding trailing zeros; zero has 1) for a `u32` limb magnitude.
#[inline]
const fn significant_digits_b32<const N: usize>(mag: &[u32; N], max_digits: u32) -> u32 {
  if int::unsigned::b32::is_zero(mag) {
    return 1;
  }
  let total = count_digits_b32::<N>(mag);
  if (mag[0] & 1) != 0 || !divisible_by_5_b32(mag) {
    return total;
  }
  let (_, dropped) = strip_b32(*mag, max_digits);
  total - dropped
}

/// Counts significant digits (excluding trailing zeros; zero has 1) for a `u64` limb magnitude.
#[inline]
const fn significant_digits_b64<const N: usize>(mag: &[u64; N], max_digits: u32) -> u32 {
  if int::unsigned::b64::is_zero(mag) {
    return 1;
  }
  let total = count_digits_b64::<N>(mag);
  if (mag[0] & 1) != 0 || !divisible_by_5_b64(mag) {
    return total;
  }
  let (_, dropped) = strip_b64(*mag, max_digits);
  total - dropped
}

/// Returns `true` iff `mag * 10^(-scale)` has no nonzero fractional digits.
#[inline]
const fn is_integer_u128(mag: u128, scale: i32, max_digits: u32) -> bool {
  if scale <= 0 || mag == 0 {
    return true;
  }
  let need = scale as u32;
  if need >= max_digits {
    return false;
  }
  strip_u128(mag, need).1 == need
}

/// Returns `true` iff `mag * 10^(-scale)` has no nonzero fractional digits (`u32` limbs).
#[inline]
const fn is_integer_b32<const N: usize>(mag: &[u32; N], scale: i32, max_digits: u32) -> bool {
  if scale <= 0 || int::unsigned::b32::is_zero(mag) {
    return true;
  }
  let need = scale as u32;
  if need >= max_digits {
    return false;
  }
  if (mag[0] & 1) != 0 || !divisible_by_5_b32(mag) {
    return false;
  }
  strip_b32(*mag, need).1 == need
}

/// Returns `true` iff `mag * 10^(-scale)` has no nonzero fractional digits (`u64` limbs).
#[inline]
const fn is_integer_b64<const N: usize>(mag: &[u64; N], scale: i32, max_digits: u32) -> bool {
  if scale <= 0 || int::unsigned::b64::is_zero(mag) {
    return true;
  }
  let need = scale as u32;
  if need >= max_digits {
    return false;
  }
  if (mag[0] & 1) != 0 || !divisible_by_5_b64(mag) {
    return false;
  }
  strip_b64(*mag, need).1 == need
}

/// Normalizes `(negative, mag, scale)` by stripping trailing zeros down to `i32::MIN`, mapping
/// every zero to `(false, 0, 0)`.
#[inline]
const fn normalize_u128(negative: bool, mag: u128, scale: i32) -> (bool, u128, i32) {
  if mag == 0 {
    return (false, 0, 0);
  }
  let (stripped, dropped) = strip_u128(mag, room_to_min(scale));
  let new_scale = (scale as i64 - dropped as i64) as i32;
  (negative, stripped, new_scale)
}

/// Normalizes a wide `u32` limb array by stripping trailing zeros down to `i32::MIN`, mapping
/// every zero to `([0; N], 0)`.
#[inline]
const fn normalize_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
) -> ([u32; N], i32) {
  if int::unsigned::b32::is_zero(limbs) {
    return ([0; N], 0);
  }
  let negative = signed && int::signed::b32::is_negative(limbs);
  let mag = if negative {
    int::signed::b32::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let (stripped, dropped) = strip_b32(mag, room_to_min(scale));
  let new_scale = (scale as i64 - dropped as i64) as i32;
  (pack_b32(negative, &stripped), new_scale)
}

/// Normalizes a wide `u64` limb array by stripping trailing zeros down to `i32::MIN`, mapping
/// every zero to `([0; N], 0)`.
#[inline]
const fn normalize_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
) -> ([u64; N], i32) {
  if int::unsigned::b64::is_zero(limbs) {
    return ([0; N], 0);
  }
  let negative = signed && int::signed::b64::is_negative(limbs);
  let mag = if negative {
    int::signed::b64::unsigned_abs(limbs)
  } else {
    *limbs
  };
  let (stripped, dropped) = strip_b64(mag, room_to_min(scale));
  let new_scale = (scale as i64 - dropped as i64) as i32;
  (pack_b64(negative, &stripped), new_scale)
}

macro_rules! impl_native_digits {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Returns the number of decimal digits in `|coefficient|`, including trailing zeros.
      ///
      /// Zero has length `1`.
      #[must_use]
      #[inline]
      pub const fn coefficient_digits(&self) -> u32 {
        let (_, magnitude) = impl_native_digits!(@load $sign self.coefficient);
        count_digits_u128(magnitude)
      }

      /// Returns the number of significant decimal digits in `|coefficient|`, excluding trailing
      /// zeros.
      ///
      /// Zero has `1` significant digit.
      #[must_use]
      #[inline]
      pub const fn significant_digits(&self) -> u32 {
        let (_, magnitude) = impl_native_digits!(@load $sign self.coefficient);
        significant_digits_u128(magnitude, Self::DIGITS)
      }

      /// Returns `true` if the value has no nonzero fractional digits.
      #[must_use]
      #[inline]
      pub const fn is_integer(&self) -> bool {
        let (_, magnitude) = impl_native_digits!(@load $sign self.coefficient);
        is_integer_u128(magnitude, self.scale, Self::DIGITS)
      }

      /// Removes trailing factors of ten from the coefficient, decreasing the scale down to
      /// `i32::MIN`.
      ///
      /// Any zero normalizes to `0` at scale `0`.
      #[must_use]
      #[inline]
      pub const fn normalize(&self) -> Self {
        let (negative, magnitude) = impl_native_digits!(@load $sign self.coefficient);
        let (neg, mag, scale) = normalize_u128(negative, magnitude, self.scale);
        Self::from_valid_parts(impl_native_digits!(@pack $sign $repr, neg, mag), scale)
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

macro_rules! impl_fixed_digits {
  (
    $(#[$doc_cfg:meta])* [$($c:tt)*], $kind:ident, $repr:ty, $inline:ty,
    $sign:ident, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Returns the number of decimal digits in `|coefficient|`, including trailing zeros.
      ///
      /// Zero has length `1`.
      #[must_use]
      #[inline]
      pub $($c)* fn coefficient_digits(&self) -> u32 {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (_, mag) = impl_fixed_digits!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          count_digits_u128(mag)
        } else {
          impl_fixed_digits!(@coeff_wide $sign, $mod, limbs)
        }
      }

      /// Returns the number of significant decimal digits in `|coefficient|`, excluding trailing
      /// zeros.
      ///
      /// Zero has `1` significant digit.
      #[must_use]
      #[inline]
      pub $($c)* fn significant_digits(&self) -> u32 {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (_, mag) = impl_fixed_digits!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          significant_digits_u128(mag, Self::DIGITS)
        } else {
          impl_fixed_digits!(@sig_wide $sign, $mod, limbs, Self::DIGITS)
        }
      }

      /// Returns `true` if the value has no nonzero fractional digits.
      #[must_use]
      #[inline]
      pub $($c)* fn is_integer(&self) -> bool {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (_, mag) = impl_fixed_digits!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          is_integer_u128(mag, self.scale, Self::DIGITS)
        } else {
          impl_fixed_digits!(@int_wide $sign, $mod, limbs, self.scale, Self::DIGITS)
        }
      }

      /// Removes trailing factors of ten from the coefficient, decreasing the scale down to
      /// `i32::MIN`.
      ///
      /// Any zero normalizes to `0` at scale `0`.
      #[must_use]
      #[inline]
      pub $($c)* fn normalize(&self) -> Self {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let (out, scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_digits!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          let (neg, mag, scale) = normalize_u128(neg, mag, self.scale);
          (impl_fixed_digits!(@pack_small $limb, neg, mag), scale)
        } else {
          impl_fixed_digits!(@norm_wide $mod, Self::SIGNED, limbs, self.scale)
        };
        Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, out), scale)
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
  (@coeff_wide signed, b32, $limbs:expr) => {
    if int::signed::b32::is_negative($limbs) {
      let mag = int::signed::b32::unsigned_abs($limbs);
      count_digits_b32::<N>(&mag)
    } else {
      count_digits_b32::<N>($limbs)
    }
  };
  (@coeff_wide unsigned, b32, $limbs:expr) => {
    count_digits_b32::<N>($limbs)
  };
  (@coeff_wide signed, b64, $limbs:expr) => {
    if int::signed::b64::is_negative($limbs) {
      let mag = int::signed::b64::unsigned_abs($limbs);
      count_digits_b64::<N>(&mag)
    } else {
      count_digits_b64::<N>($limbs)
    }
  };
  (@coeff_wide unsigned, b64, $limbs:expr) => {
    count_digits_b64::<N>($limbs)
  };
  (@sig_wide signed, b32, $limbs:expr, $digits:expr) => {
    if int::signed::b32::is_negative($limbs) {
      let mag = int::signed::b32::unsigned_abs($limbs);
      significant_digits_b32::<N>(&mag, $digits)
    } else {
      significant_digits_b32::<N>($limbs, $digits)
    }
  };
  (@sig_wide unsigned, b32, $limbs:expr, $digits:expr) => {
    significant_digits_b32::<N>($limbs, $digits)
  };
  (@sig_wide signed, b64, $limbs:expr, $digits:expr) => {
    if int::signed::b64::is_negative($limbs) {
      let mag = int::signed::b64::unsigned_abs($limbs);
      significant_digits_b64::<N>(&mag, $digits)
    } else {
      significant_digits_b64::<N>($limbs, $digits)
    }
  };
  (@sig_wide unsigned, b64, $limbs:expr, $digits:expr) => {
    significant_digits_b64::<N>($limbs, $digits)
  };
  (@int_wide signed, b32, $limbs:expr, $scale:expr, $digits:expr) => {
    if int::signed::b32::is_negative($limbs) {
      let mag = int::signed::b32::unsigned_abs($limbs);
      is_integer_b32::<N>(&mag, $scale, $digits)
    } else {
      is_integer_b32::<N>($limbs, $scale, $digits)
    }
  };
  (@int_wide unsigned, b32, $limbs:expr, $scale:expr, $digits:expr) => {
    is_integer_b32::<N>($limbs, $scale, $digits)
  };
  (@int_wide signed, b64, $limbs:expr, $scale:expr, $digits:expr) => {
    if int::signed::b64::is_negative($limbs) {
      let mag = int::signed::b64::unsigned_abs($limbs);
      is_integer_b64::<N>(&mag, $scale, $digits)
    } else {
      is_integer_b64::<N>($limbs, $scale, $digits)
    }
  };
  (@int_wide unsigned, b64, $limbs:expr, $scale:expr, $digits:expr) => {
    is_integer_b64::<N>($limbs, $scale, $digits)
  };
  (@norm_wide b32, $signed:expr, $limbs:expr, $scale:expr) => {
    normalize_b32::<N>($signed, $limbs, $scale)
  };
  (@norm_wide b64, $signed:expr, $limbs:expr, $scale:expr) => {
    normalize_b64::<N>($signed, $limbs, $scale)
  };
}

macro_rules! impl_array_digits {
  ($($sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_digits!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $sign, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_digits {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_digits!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_digits!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_digits!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Returns the number of decimal digits in `|coefficient|`, including trailing zeros, without
    /// allocating.
    #[must_use]
    #[inline]
    pub fn coefficient_digits(&self) -> u32 {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_digits!(@coeff_digits $tier, $sign, $limb, $bits, $n, limbs)
    }

    /// Returns the number of significant decimal digits in `|coefficient|`, excluding trailing
    /// zeros, without allocating.
    #[must_use]
    #[inline]
    pub fn significant_digits(&self) -> u32 {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_digits!(@sig_digits $tier, $sign, $limb, $bits, $n, limbs, Self::DIGITS)
    }

    /// Returns `true` if the value has no nonzero fractional digits, without allocating.
    #[must_use]
    #[inline]
    pub fn is_integer(&self) -> bool {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_digits!(
        @is_integer $tier, $sign, $limb, $bits, $n, limbs, self.scale, Self::DIGITS
      )
    }

    /// Removes trailing factors of ten from the coefficient, decreasing the scale down to
    /// `i32::MIN`, allocating the returned storage once.
    ///
    /// Any zero normalizes to `0` at scale `0`.
    #[must_use]
    #[inline]
    pub fn normalize(&self) -> Self {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let (out, scale) = impl_heap_digits!(@normalize $tier, $sign, $limb, $bits, $n, limbs, self.scale);
      Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        scale,
      )
    }
  };
  (@coeff_digits small, signed, u32, $bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_signed_u32_small($limbs, $bits);
    count_digits_u128(mag)
  }};
  (@coeff_digits small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_unsigned_u32_small($limbs);
    count_digits_u128(mag)
  }};
  (@coeff_digits small, signed, u64, $bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_signed_u64_small($limbs, $bits);
    count_digits_u128(mag)
  }};
  (@coeff_digits small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_unsigned_u64_small($limbs);
    count_digits_u128(mag)
  }};
  (@coeff_digits wide, signed, u32, $_bits:literal, $n:literal, $limbs:expr) => {{
    let limbs = $limbs;
    if int::signed::b32::is_negative(limbs) {
      let mag = int::signed::b32::unsigned_abs(limbs);
      count_digits_b32::<$n>(&mag)
    } else {
      count_digits_b32::<$n>(limbs)
    }
  }};
  (@coeff_digits wide, unsigned, u32, $_bits:literal, $n:literal, $limbs:expr) => {
    count_digits_b32::<$n>($limbs)
  };
  (@coeff_digits wide, signed, u64, $_bits:literal, $n:literal, $limbs:expr) => {{
    let limbs = $limbs;
    if int::signed::b64::is_negative(limbs) {
      let mag = int::signed::b64::unsigned_abs(limbs);
      count_digits_b64::<$n>(&mag)
    } else {
      count_digits_b64::<$n>(limbs)
    }
  }};
  (@coeff_digits wide, unsigned, u64, $_bits:literal, $n:literal, $limbs:expr) => {
    count_digits_b64::<$n>($limbs)
  };
  (
    @sig_digits small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $digits:expr
  ) => {{
    let (_, mag) = load_signed_u32_small($limbs, $bits);
    significant_digits_u128(mag, $digits)
  }};
  (
    @sig_digits small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $digits:expr
  ) => {{
    let (_, mag) = load_unsigned_u32_small($limbs);
    significant_digits_u128(mag, $digits)
  }};
  (
    @sig_digits small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $digits:expr
  ) => {{
    let (_, mag) = load_signed_u64_small($limbs, $bits);
    significant_digits_u128(mag, $digits)
  }};
  (
    @sig_digits small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $digits:expr
  ) => {{
    let (_, mag) = load_unsigned_u64_small($limbs);
    significant_digits_u128(mag, $digits)
  }};
  (
    @sig_digits wide, signed, u32, $_bits:literal, $n:literal, $limbs:expr, $digits:expr
  ) => {{
    let limbs = $limbs;
    if int::signed::b32::is_negative(limbs) {
      let mag = int::signed::b32::unsigned_abs(limbs);
      significant_digits_b32::<$n>(&mag, $digits)
    } else {
      significant_digits_b32::<$n>(limbs, $digits)
    }
  }};
  (
    @sig_digits wide, unsigned, u32, $_bits:literal, $n:literal, $limbs:expr, $digits:expr
  ) => {
    significant_digits_b32::<$n>($limbs, $digits)
  };
  (
    @sig_digits wide, signed, u64, $_bits:literal, $n:literal, $limbs:expr, $digits:expr
  ) => {{
    let limbs = $limbs;
    if int::signed::b64::is_negative(limbs) {
      let mag = int::signed::b64::unsigned_abs(limbs);
      significant_digits_b64::<$n>(&mag, $digits)
    } else {
      significant_digits_b64::<$n>(limbs, $digits)
    }
  }};
  (
    @sig_digits wide, unsigned, u64, $_bits:literal, $n:literal, $limbs:expr, $digits:expr
  ) => {
    significant_digits_b64::<$n>($limbs, $digits)
  };
  (
    @is_integer small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let (_, mag) = load_signed_u32_small($limbs, $bits);
    is_integer_u128(mag, $scale, $digits)
  }};
  (
    @is_integer small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let (_, mag) = load_unsigned_u32_small($limbs);
    is_integer_u128(mag, $scale, $digits)
  }};
  (
    @is_integer small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let (_, mag) = load_signed_u64_small($limbs, $bits);
    is_integer_u128(mag, $scale, $digits)
  }};
  (
    @is_integer small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let (_, mag) = load_unsigned_u64_small($limbs);
    is_integer_u128(mag, $scale, $digits)
  }};
  (
    @is_integer wide, signed, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let limbs = $limbs;
    if int::signed::b32::is_negative(limbs) {
      let mag = int::signed::b32::unsigned_abs(limbs);
      is_integer_b32::<$n>(&mag, $scale, $digits)
    } else {
      is_integer_b32::<$n>(limbs, $scale, $digits)
    }
  }};
  (
    @is_integer wide, unsigned, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {
    is_integer_b32::<$n>($limbs, $scale, $digits)
  };
  (
    @is_integer wide, signed, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {{
    let limbs = $limbs;
    if int::signed::b64::is_negative(limbs) {
      let mag = int::signed::b64::unsigned_abs(limbs);
      is_integer_b64::<$n>(&mag, $scale, $digits)
    } else {
      is_integer_b64::<$n>(limbs, $scale, $digits)
    }
  }};
  (
    @is_integer wide, unsigned, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr,
    $digits:expr
  ) => {
    is_integer_b64::<$n>($limbs, $scale, $digits)
  };
  (@normalize small, signed, u32, $bits:literal, $n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    let (neg, mag, scale) = normalize_u128(neg, mag, $scale);
    (pack_u32_small::<$n>(neg, mag), scale)
  }};
  (@normalize small, unsigned, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    let (neg, mag, scale) = normalize_u128(neg, mag, $scale);
    (pack_u32_small::<$n>(neg, mag), scale)
  }};
  (@normalize small, signed, u64, $bits:literal, $n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    let (neg, mag, scale) = normalize_u128(neg, mag, $scale);
    (pack_u64_small::<$n>(neg, mag), scale)
  }};
  (@normalize small, unsigned, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    let (neg, mag, scale) = normalize_u128(neg, mag, $scale);
    (pack_u64_small::<$n>(neg, mag), scale)
  }};
  (@normalize wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    normalize_b32::<$n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
  (@normalize wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    normalize_b64::<$n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
}

dynamic_rows!(@natives impl_native_digits);
dynamic_array_shapes!(impl_array_digits);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_digits, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_digits, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_digits,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_digits,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests {
  use std::string::ToString;

  use num_bigint::BigInt;

  use super::{count_digits_b32, count_digits_b64};
  use crate::bigint::to_limbs_of;

  fn check(value: &BigInt) {
    let expected = value.to_string().len() as u32;
    let limbs32: [u32; 32] = to_limbs_of(value, false).expect("value fits in 1024 bits");
    let limbs64: [u64; 16] = to_limbs_of(value, false).expect("value fits in 1024 bits");
    assert_eq!(count_digits_b32(&limbs32), expected, "b32 for {value}");
    assert_eq!(count_digits_b64(&limbs64), expected, "b64 for {value}");
  }

  #[test]
  fn count_digits_matches_decimal_text_for_raw_1024_bit_boundaries() {
    check(&BigInt::ZERO);

    let one = BigInt::from(1u8);
    for b in 1..=1024usize {
      let low = &one << (b - 1);
      let high = (&one << b) - 1u8;
      check(&low);
      check(&high);
    }

    let mut pow10 = BigInt::from(1u8);
    for _ in 0..=308u32 {
      check(&(&pow10 - 1u8));
      check(&pow10);
      check(&(&pow10 + 1u8));
      pow10 *= 10u8;
    }
  }
}
