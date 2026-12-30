//! Terminating exact decimal division (`div_exact` and `checked_div_exact`) for
//! [`DynamicDecimal`].
//!
//! Reduces the unsigned ratio by `gcd(A, B)`, factors out twos and fives from the reduced
//! denominator before checking scale or coefficient capacity, and refuses any remaining factor
//! with [`DynamicDecimalError::NonTerminating`].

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
  Int, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// `5^13`, the largest power of five fitting in `u32`.
const FIVE_CHUNK_U32: u32 = 1_220_703_125;

/// `5^27`, the largest power of five fitting in `u64`.
const FIVE_CHUNK_U64: u64 = 7_450_580_596_923_828_125;

/// Factors a nonzero reduced `u128` denominator into `2^i * 5^j`, or rejects any other factor.
#[inline]
const fn factor_denominator_u128(b: u128) -> Result<(u32, u32), DynamicDecimalError> {
  let i = b.trailing_zeros();
  let mut cur = b >> i;
  let mut j = 0_u32;
  while cur.is_multiple_of(FIVE_CHUNK_U64 as u128) {
    cur /= FIVE_CHUNK_U64 as u128;
    j += 27;
  }
  while cur.is_multiple_of(5) {
    cur /= 5;
    j += 1;
  }
  if cur != 1 {
    return Err(DynamicDecimalError::NonTerminating);
  }
  Ok((i, j))
}

/// Multiplies a nonzero `u128` magnitude by `2^twos * 5^fives` (at most one exponent nonzero),
/// checking overflow against `max_mag`.
#[inline]
const fn scale_2_5_u128(
  mut mag: u128,
  twos: u32,
  fives: u32,
  max_mag: u128,
) -> Result<u128, DynamicDecimalError> {
  if twos > 0 {
    if twos >= 128 || mag.leading_zeros() < twos {
      return Err(DynamicDecimalError::OutOfRange);
    }
    mag <<= twos;
    if mag > max_mag {
      return Err(DynamicDecimalError::OutOfRange);
    }
    return Ok(mag);
  }
  let mut rem = fives;
  while rem > 0 {
    let step = if rem > 27 { 27 } else { rem };
    match mag.checked_mul(5_u128.pow(step)) {
      Some(next) if next <= max_mag => mag = next,
      _ => return Err(DynamicDecimalError::OutOfRange),
    }
    rem -= step;
  }
  Ok(mag)
}

/// Exact terminating division for `u128`-backed storages.
#[inline]
const fn div_exact_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  if b_mag == 0 {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a_mag == 0 {
    let scale = a_scale as i64 - b_scale as i64;
    if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
      return Err(DynamicDecimalError::ScaleOutOfRange);
    }
    return Ok((false, 0, scale as i32));
  }
  let g = int::u128::gcd(a_mag, b_mag);
  let a_red = a_mag / g;
  let b_red = b_mag / g;
  let (i, j) = match factor_denominator_u128(b_red) {
    Ok(pair) => pair,
    Err(err) => return Err(err),
  };
  let l = if i >= j { i } else { j };
  let final_scale = a_scale as i64 - b_scale as i64 + l as i64;
  if final_scale < i32::MIN as i64 || final_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let coeff = match scale_2_5_u128(a_red, l - i, l - j, max_mag) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  finish_u128(a_neg ^ b_neg, coeff, final_scale, signed, max_mag)
}

/// Counts trailing zero bits in a nonzero `u32` limb array.
#[inline]
const fn trailing_zeros_b32<const N: usize>(limbs: &[u32; N]) -> u32 {
  let mut i = 0;
  while i < N {
    if limbs[i] != 0 {
      return (i as u32) * 32 + limbs[i].trailing_zeros();
    }
    i += 1;
  }
  (N as u32) * 32
}

/// Right-shifts a `u32` limb array by `bits` (`bits < 32 * N`).
#[inline]
const fn shr_b32<const N: usize>(limbs: &[u32; N], bits: u32) -> [u32; N] {
  if bits == 0 {
    return *limbs;
  }
  let word_shift = (bits / 32) as usize;
  let bit_shift = bits % 32;
  let mut out = [0_u32; N];
  let mut i = 0;
  while i + word_shift < N {
    let lo = limbs[i + word_shift] >> bit_shift;
    let hi = if bit_shift != 0 && i + word_shift + 1 < N {
      limbs[i + word_shift + 1] << (32 - bit_shift)
    } else {
      0
    };
    out[i] = lo | hi;
    i += 1;
  }
  out
}

/// Checked left-shift of a nonzero `u32` limb array by `bits`.
#[inline]
const fn shl_checked_b32<const N: usize>(limbs: &[u32; N], bits: u32) -> Option<[u32; N]> {
  if bits == 0 {
    return Some(*limbs);
  }
  if bits >= (N as u32) * 32 {
    return None;
  }
  let top = int::unsigned::b32::significant_limbs(limbs);
  let lz = ((N - top) as u32) * 32 + limbs[top - 1].leading_zeros();
  if bits > lz {
    return None;
  }
  let word_shift = (bits / 32) as usize;
  let bit_shift = bits % 32;
  let mut out = [0_u32; N];
  let mut i = top;
  while i > 0 {
    i -= 1;
    let dst = i + word_shift;
    out[dst] |= limbs[i] << bit_shift;
    if bit_shift != 0 && dst + 1 < N {
      out[dst + 1] |= limbs[i] >> (32 - bit_shift);
    }
  }
  Some(out)
}

/// Checked multiplication of a `u32` limb array by a single `u32` limb.
#[inline]
const fn checked_mul_limb_b32<const N: usize>(limbs: &[u32; N], factor: u32) -> Option<[u32; N]> {
  let mut out = [0_u32; N];
  let mut carry = 0_u64;
  let mut i = 0;
  while i < N {
    let wide = (limbs[i] as u64) * (factor as u64) + carry;
    out[i] = wide as u32;
    carry = wide >> 32;
    i += 1;
  }
  if carry != 0 { None } else { Some(out) }
}

/// Divides `num` by nonzero `den` (exact quotient), taking `div_rem_limb` for 1-word divisors.
#[inline]
const fn div_exact_limbs_b32<const N: usize>(num: &[u32; N], den: &[u32; N]) -> [u32; N] {
  if int::unsigned::b32::significant_limbs(den) == 1 {
    if den[0] == 1 {
      return *num;
    }
    int::unsigned::b32::div_rem_limb(num, den[0]).0
  } else {
    int::unsigned::b32::div_rem(num, den).0
  }
}

/// Factors a nonzero reduced `u32` limb denominator into `2^i * 5^j`, or returns `NonTerminating`.
#[inline]
const fn factor_denominator_b32<const N: usize>(
  b: &[u32; N],
) -> Result<(u32, u32), DynamicDecimalError> {
  let i = trailing_zeros_b32(b);
  let mut cur = shr_b32(b, i);
  let mut j = 0_u32;
  loop {
    let (q, r) = int::unsigned::b32::div_rem_limb(&cur, FIVE_CHUNK_U32);
    if r == 0 {
      cur = q;
      j += 13;
    } else {
      break;
    }
  }
  loop {
    let (q, r) = int::unsigned::b32::div_rem_limb(&cur, 5);
    if r == 0 {
      cur = q;
      j += 1;
    } else {
      break;
    }
  }
  if !matches!(
    int::unsigned::b32::cmp(&cur, &unit_u32::<N>()),
    Ordering::Equal
  ) {
    return Err(DynamicDecimalError::NonTerminating);
  }
  Ok((i, j))
}

/// Multiplies a nonzero `u32` limb magnitude by `2^twos * 5^fives`, checking `max_mag`.
#[inline]
const fn scale_2_5_b32<const N: usize>(
  mut mag: [u32; N],
  twos: u32,
  fives: u32,
  max_mag: &[u32; N],
) -> Result<[u32; N], DynamicDecimalError> {
  if twos > 0 {
    return match shl_checked_b32(&mag, twos) {
      Some(shifted) if int::unsigned::b32::le(&shifted, max_mag) => Ok(shifted),
      _ => Err(DynamicDecimalError::OutOfRange),
    };
  }
  let mut rem = fives;
  while rem > 0 {
    let step = if rem > 13 { 13 } else { rem };
    match checked_mul_limb_b32(&mag, 5_u32.pow(step)) {
      Some(next) if int::unsigned::b32::le(&next, max_mag) => mag = next,
      _ => return Err(DynamicDecimalError::OutOfRange),
    }
    rem -= step;
  }
  Ok(mag)
}

/// Exact terminating division for wide `u32` limb storages.
#[inline]
const fn div_exact_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b32::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if int::unsigned::b32::is_zero(a_limbs) {
    let scale = a_scale as i64 - b_scale as i64;
    if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
      return Err(DynamicDecimalError::ScaleOutOfRange);
    }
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
  let g = int::unsigned::b32::gcd(&a_mag, &b_mag);
  let a_red = div_exact_limbs_b32(&a_mag, &g);
  let b_red = div_exact_limbs_b32(&b_mag, &g);
  let (i, j) = match factor_denominator_b32(&b_red) {
    Ok(pair) => pair,
    Err(err) => return Err(err),
  };
  let l = if i >= j { i } else { j };
  let final_scale = a_scale as i64 - b_scale as i64 + l as i64;
  if final_scale < i32::MIN as i64 || final_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let coeff = match scale_2_5_b32(a_red, l - i, l - j, max_mag) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  match finish_b32(a_neg ^ b_neg, &coeff, final_scale, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b32(neg, &coeff), out_scale)),
    Err(err) => Err(err),
  }
}

/// Counts trailing zero bits in a nonzero `u64` limb array.
#[inline]
const fn trailing_zeros_b64<const N: usize>(limbs: &[u64; N]) -> u32 {
  let mut i = 0;
  while i < N {
    if limbs[i] != 0 {
      return (i as u32) * 64 + limbs[i].trailing_zeros();
    }
    i += 1;
  }
  (N as u32) * 64
}

/// Right-shifts a `u64` limb array by `bits` (`bits < 64 * N`).
#[inline]
const fn shr_b64<const N: usize>(limbs: &[u64; N], bits: u32) -> [u64; N] {
  if bits == 0 {
    return *limbs;
  }
  let word_shift = (bits / 64) as usize;
  let bit_shift = bits % 64;
  let mut out = [0_u64; N];
  let mut i = 0;
  while i + word_shift < N {
    let lo = limbs[i + word_shift] >> bit_shift;
    let hi = if bit_shift != 0 && i + word_shift + 1 < N {
      limbs[i + word_shift + 1] << (64 - bit_shift)
    } else {
      0
    };
    out[i] = lo | hi;
    i += 1;
  }
  out
}

/// Checked left-shift of a nonzero `u64` limb array by `bits`.
#[inline]
const fn shl_checked_b64<const N: usize>(limbs: &[u64; N], bits: u32) -> Option<[u64; N]> {
  if bits == 0 {
    return Some(*limbs);
  }
  if bits >= (N as u32) * 64 {
    return None;
  }
  let top = int::unsigned::b64::significant_limbs(limbs);
  let lz = ((N - top) as u32) * 64 + limbs[top - 1].leading_zeros();
  if bits > lz {
    return None;
  }
  let word_shift = (bits / 64) as usize;
  let bit_shift = bits % 64;
  let mut out = [0_u64; N];
  let mut i = top;
  while i > 0 {
    i -= 1;
    let dst = i + word_shift;
    out[dst] |= limbs[i] << bit_shift;
    if bit_shift != 0 && dst + 1 < N {
      out[dst + 1] |= limbs[i] >> (64 - bit_shift);
    }
  }
  Some(out)
}

/// Checked multiplication of a `u64` limb array by a single `u64` limb.
#[inline]
const fn checked_mul_limb_b64<const N: usize>(limbs: &[u64; N], factor: u64) -> Option<[u64; N]> {
  let mut out = [0_u64; N];
  let mut carry = 0_u128;
  let mut i = 0;
  while i < N {
    let wide = (limbs[i] as u128) * (factor as u128) + carry;
    out[i] = wide as u64;
    carry = wide >> 64;
    i += 1;
  }
  if carry != 0 { None } else { Some(out) }
}

/// Divides `num` by nonzero `den` (exact quotient), taking `div_rem_limb` for 1-word divisors.
#[inline]
const fn div_exact_limbs_b64<const N: usize>(num: &[u64; N], den: &[u64; N]) -> [u64; N] {
  if int::unsigned::b64::significant_limbs(den) == 1 {
    if den[0] == 1 {
      return *num;
    }
    int::unsigned::b64::div_rem_limb(num, den[0]).0
  } else {
    int::unsigned::b64::div_rem(num, den).0
  }
}

/// Factors a nonzero reduced `u64` limb denominator into `2^i * 5^j`, or returns `NonTerminating`.
#[inline]
const fn factor_denominator_b64<const N: usize>(
  b: &[u64; N],
) -> Result<(u32, u32), DynamicDecimalError> {
  let i = trailing_zeros_b64(b);
  let mut cur = shr_b64(b, i);
  let mut j = 0_u32;
  loop {
    let (q, r) = int::unsigned::b64::div_rem_limb(&cur, FIVE_CHUNK_U64);
    if r == 0 {
      cur = q;
      j += 27;
    } else {
      break;
    }
  }
  loop {
    let (q, r) = int::unsigned::b64::div_rem_limb(&cur, 5);
    if r == 0 {
      cur = q;
      j += 1;
    } else {
      break;
    }
  }
  if !matches!(
    int::unsigned::b64::cmp(&cur, &unit_u64::<N>()),
    Ordering::Equal
  ) {
    return Err(DynamicDecimalError::NonTerminating);
  }
  Ok((i, j))
}

/// Multiplies a nonzero `u64` limb magnitude by `2^twos * 5^fives`, checking `max_mag`.
#[inline]
const fn scale_2_5_b64<const N: usize>(
  mut mag: [u64; N],
  twos: u32,
  fives: u32,
  max_mag: &[u64; N],
) -> Result<[u64; N], DynamicDecimalError> {
  if twos > 0 {
    return match shl_checked_b64(&mag, twos) {
      Some(shifted) if int::unsigned::b64::le(&shifted, max_mag) => Ok(shifted),
      _ => Err(DynamicDecimalError::OutOfRange),
    };
  }
  let mut rem = fives;
  while rem > 0 {
    let step = if rem > 27 { 27 } else { rem };
    match checked_mul_limb_b64(&mag, 5_u64.pow(step)) {
      Some(next) if int::unsigned::b64::le(&next, max_mag) => mag = next,
      _ => return Err(DynamicDecimalError::OutOfRange),
    }
    rem -= step;
  }
  Ok(mag)
}

/// Exact terminating division for wide `u64` limb storages.
#[inline]
const fn div_exact_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b64::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if int::unsigned::b64::is_zero(a_limbs) {
    let scale = a_scale as i64 - b_scale as i64;
    if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
      return Err(DynamicDecimalError::ScaleOutOfRange);
    }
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
  let g = int::unsigned::b64::gcd(&a_mag, &b_mag);
  let a_red = div_exact_limbs_b64(&a_mag, &g);
  let b_red = div_exact_limbs_b64(&b_mag, &g);
  let (i, j) = match factor_denominator_b64(&b_red) {
    Ok(pair) => pair,
    Err(err) => return Err(err),
  };
  let l = if i >= j { i } else { j };
  let final_scale = a_scale as i64 - b_scale as i64 + l as i64;
  if final_scale < i32::MIN as i64 || final_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let coeff = match scale_2_5_b64(a_red, l - i, l - j, max_mag) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  match finish_b64(a_neg ^ b_neg, &coeff, final_scale, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b64(neg, &coeff), out_scale)),
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_exact {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Computes the exact terminating decimal quotient `self / rhs`, adding only the minimal
      /// fractional places beyond `self.scale() - rhs.scale()` required for termination.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero,
      /// [`DynamicDecimalError::NonTerminating`] if the reduced ratio has a prime factor other
      /// than `2` or `5`, [`DynamicDecimalError::ScaleOutOfRange`] if the final scale leaves
      /// `i32`, or [`DynamicDecimalError::OutOfRange`] if the coefficient exceeds `DIGITS` digits.
      #[inline]
      pub const fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_exact!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_exact!(@load $sign rhs.coefficient);
        match div_exact_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          Self::SIGNED,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_exact!(@pack $sign $repr, neg, mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
      #[must_use]
      #[inline]
      pub const fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
        match self.div_exact(rhs) {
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

macro_rules! impl_fixed_exact {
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
      /// Computes the exact terminating decimal quotient `self / rhs`, adding only the minimal
      /// fractional places beyond `self.scale() - rhs.scale()` required for termination.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::NonTerminating`],
      /// [`DynamicDecimalError::ScaleOutOfRange`], or [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_exact!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_exact!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            div_exact_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              Self::SIGNED,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_exact!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_exact!(
              @div_exact_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale), &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), out_scale))
      }

      /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.div_exact(rhs))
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
  (@div_exact_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $max:expr) => {
    div_exact_b32::<N>($signed, $lhs, $rhs, $max)
  };
  (@div_exact_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $max:expr) => {
    div_exact_b64::<N>($signed, $lhs, $rhs, $max)
  };
}

macro_rules! impl_array_exact {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_exact!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_exact {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_exact!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_exact!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_exact!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Computes the exact terminating decimal quotient `self / rhs`, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::DivisionByZero`], [`DynamicDecimalError::NonTerminating`],
    /// [`DynamicDecimalError::ScaleOutOfRange`], or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn div_exact(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, out_scale) = impl_heap_exact!(
        @div_exact $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Returns `Some(self / rhs)` when the exact terminating quotient fits, or `None` otherwise.
    #[must_use]
    #[inline]
    pub fn checked_div_exact(&self, rhs: &Self) -> Option<Self> {
      self.div_exact(rhs).ok()
    }
  };
  (
    @div_exact small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match div_exact_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), true, $max_mag) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_exact small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match div_exact_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), false, $max_mag) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_exact small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match div_exact_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), true, $max_mag) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_exact small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match div_exact_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), false, $max_mag) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @div_exact wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {
    div_exact_b32::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), &$max_mag)
  };
  (
    @div_exact wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $max_mag:expr
  ) => {
    div_exact_b64::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), &$max_mag)
  };
}

dynamic_rows!(@natives impl_native_exact);
dynamic_array_shapes!(impl_array_exact);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_exact, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_exact, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_exact,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_exact,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
