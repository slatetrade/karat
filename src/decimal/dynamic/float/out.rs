//! Exact, shortest, and single-rounded binary floating-point outputs for [`DynamicDecimal`].

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::super::{
  DynamicDecimal, DynamicDecimalError,
  digits::{strip_b32, strip_b64, strip_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_small_u32, load_small_u64,
    load_unsigned_u32_small, load_unsigned_u64_small,
  },
  words::{unsigned_mag_b32, unsigned_mag_b64},
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::ArrayInteger;
use crate::{
  BinaryFloat, Int, RoundingMode, Uint,
  float::dynamic::{
    parse_f64_checked, parse_f64_exact, read_target_checked, read_target_exact, shortest_parts,
    shortest_parts_f64,
  },
  int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Writes optional `'-'`, decimal digits `digits[start..]`, `'e'`, and `-i64(scale)` (without
/// `'+'`) into `out`, returning the byte length written.
///
/// Requires `out.len() >= (digits.len() - start) + 13`.
pub(in super::super) const fn write_compact(
  negative: bool,
  digits: &[u8],
  start: usize,
  scale: i32,
  out: &mut [u8],
) -> usize {
  let mut pos = 0_usize;
  if negative {
    out[pos] = b'-';
    pos += 1;
  }
  let mut i = start;
  while i < digits.len() {
    out[pos] = digits[i];
    pos += 1;
    i += 1;
  }
  out[pos] = b'e';
  pos += 1;

  let exp = -(scale as i64);
  if exp < 0 {
    out[pos] = b'-';
    pos += 1;
  }
  let mut mag = exp.unsigned_abs();
  let mut exp_buf = [0_u8; 10];
  let mut exp_start = 10_usize;
  if mag == 0 {
    exp_start -= 1;
    exp_buf[exp_start] = b'0';
  } else {
    while mag > 0 {
      exp_start -= 1;
      exp_buf[exp_start] = b'0' + (mag % 10) as u8;
      mag /= 10;
    }
  }
  let mut j = exp_start;
  while j < 10 {
    out[pos] = exp_buf[j];
    pos += 1;
    j += 1;
  }
  pos
}

/// Formats a nonzero `u128` magnitude and scale as compact ASCII `[-]<digits>e<exp>` into a
/// fixed 51-byte buffer (`38 + 13`).
#[inline]
const fn compact_text_u128(
  negative: bool,
  mag: u128,
  scale: i32,
  out: &mut [u8; 51],
) -> Result<&str, DynamicDecimalError> {
  let mut digit_buf = [0_u8; 39];
  let start = int::u128::write_digits(mag, &mut digit_buf);
  let len = write_compact(negative, &digit_buf, start, scale, out);
  match core::str::from_utf8(out.split_at(len).0) {
    Ok(text) => Ok(text),
    Err(_) => Err(DynamicDecimalError::InvalidSyntax),
  }
}

/// Wide digit scratch buffer capacity covering up to 308 digits plus margin.
const DBUF: usize = 310;
/// Compact scientific text buffer capacity: 308 digits plus 13 for signs, marker, and exponent.
const OBUF: usize = 321;

/// Formats a nonzero wide `u32` limb magnitude and scale as compact ASCII `[-]<digits>e<exp>`.
#[inline]
const fn compact_text_b32<'a, const N: usize>(
  negative: bool,
  mag: &[u32; N],
  scale: i32,
  out: &'a mut [u8; OBUF],
) -> Result<&'a str, DynamicDecimalError> {
  let mut digit_buf = [0_u8; DBUF];
  let start = int::unsigned::b32::write_digits_into(mag, &mut digit_buf);
  let len = write_compact(negative, &digit_buf, start, scale, out);
  match core::str::from_utf8(out.split_at(len).0) {
    Ok(text) => Ok(text),
    Err(_) => Err(DynamicDecimalError::InvalidSyntax),
  }
}

/// Formats a nonzero wide `u64` limb magnitude and scale as compact ASCII `[-]<digits>e<exp>`.
#[inline]
const fn compact_text_b64<'a, const N: usize>(
  negative: bool,
  mag: &[u64; N],
  scale: i32,
  out: &'a mut [u8; OBUF],
) -> Result<&'a str, DynamicDecimalError> {
  let mut digit_buf = [0_u8; DBUF];
  let start = int::unsigned::b64::write_digits_into(mag, &mut digit_buf);
  let len = write_compact(negative, &digit_buf, start, scale, out);
  match core::str::from_utf8(out.split_at(len).0) {
    Ok(text) => Ok(text),
    Err(_) => Err(DynamicDecimalError::InvalidSyntax),
  }
}

/// Returns `true` iff nonzero `(self_neg, self_mag, self_scale)` equals the candidate float's
/// shortest decimal pair `(cand_neg, cand_digits, cand_scale)` numerically, ignoring trailing
/// zeros including across scale zero.
#[inline]
const fn shortest_agrees_u128(
  self_neg: bool,
  self_mag: u128,
  self_scale: i32,
  max_digits: u32,
  cand: (bool, u128, i32),
) -> bool {
  let (cand_neg, cand_digits, cand_scale) = cand;
  if cand_digits == 0 || cand_neg != self_neg {
    return false;
  }
  let (a_mag, a_drop) = strip_u128(self_mag, max_digits);
  let a_scale = self_scale as i64 - a_drop as i64;
  let (b_mag, b_drop) = strip_u128(cand_digits, 38);
  let b_scale = cand_scale as i64 - b_drop as i64;
  a_mag == b_mag && a_scale == b_scale
}

/// Wide `u32` limb counterpart of [`shortest_agrees_u128`].
#[inline]
const fn shortest_agrees_b32<const N: usize>(
  self_neg: bool,
  self_mag: &[u32; N],
  self_scale: i32,
  max_digits: u32,
  cand: (bool, u128, i32),
) -> bool {
  let (cand_neg, cand_digits, cand_scale) = cand;
  if cand_digits == 0 || cand_neg != self_neg {
    return false;
  }
  let (a_limbs, a_drop) = strip_b32(*self_mag, max_digits);
  let a_scale = self_scale as i64 - a_drop as i64;
  let (b_mag, b_drop) = strip_u128(cand_digits, 38);
  let b_scale = cand_scale as i64 - b_drop as i64;
  if a_scale != b_scale {
    return false;
  }
  let mut i = 4;
  while i < N {
    if a_limbs[i] != 0 {
      return false;
    }
    i += 1;
  }
  let mut low = 0_u128;
  let limit = if N < 4 { N } else { 4 };
  let mut j = 0;
  while j < limit {
    low |= (a_limbs[j] as u128) << (32 * j);
    j += 1;
  }
  low == b_mag
}

/// Wide `u64` limb counterpart of [`shortest_agrees_u128`].
#[inline]
const fn shortest_agrees_b64<const N: usize>(
  self_neg: bool,
  self_mag: &[u64; N],
  self_scale: i32,
  max_digits: u32,
  cand: (bool, u128, i32),
) -> bool {
  let (cand_neg, cand_digits, cand_scale) = cand;
  if cand_digits == 0 || cand_neg != self_neg {
    return false;
  }
  let (a_limbs, a_drop) = strip_b64(*self_mag, max_digits);
  let a_scale = self_scale as i64 - a_drop as i64;
  let (b_mag, b_drop) = strip_u128(cand_digits, 38);
  let b_scale = cand_scale as i64 - b_drop as i64;
  if a_scale != b_scale {
    return false;
  }
  let mut i = 2;
  while i < N {
    if a_limbs[i] != 0 {
      return false;
    }
    i += 1;
  }
  let low = (a_limbs[0] as u128) | if N > 1 { (a_limbs[1] as u128) << 64 } else { 0 };
  low == b_mag
}

/// Exports a `u128`-backed decimal into any [`BinaryFloat`] exactly.
#[inline]
fn to_float_exact_u128<B: BinaryFloat>(
  negative: bool,
  mag: u128,
  scale: i32,
) -> Result<B, DynamicDecimalError> {
  if mag == 0 {
    return Ok(B::ZERO);
  }
  let mut buf = [0_u8; 51];
  let text = compact_text_u128(negative, mag, scale, &mut buf)?;
  read_target_exact(text)
}

/// Exports a `u128`-backed decimal into any [`BinaryFloat`] when `self` agrees with its shortest
/// decimal.
#[inline]
fn to_float_shortest_u128<B: BinaryFloat>(
  negative: bool,
  mag: u128,
  scale: i32,
  max_digits: u32,
) -> Result<B, DynamicDecimalError> {
  if mag == 0 {
    return Ok(B::ZERO);
  }
  let mut buf = [0_u8; 51];
  let text = compact_text_u128(negative, mag, scale, &mut buf)?;
  let candidate: B = read_target_checked(text, RoundingMode::HalfEven)?;
  let cand_parts = shortest_parts(candidate)?;
  if shortest_agrees_u128(negative, mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// Rounds a `u128`-backed decimal directly into any [`BinaryFloat`] under `mode`.
#[inline]
fn round_to_float_u128<B: BinaryFloat>(
  negative: bool,
  mag: u128,
  scale: i32,
  mode: RoundingMode,
) -> Result<B, DynamicDecimalError> {
  if mag == 0 {
    return Ok(B::ZERO);
  }
  let mut buf = [0_u8; 51];
  let text = compact_text_u128(negative, mag, scale, &mut buf)?;
  read_target_checked(text, mode)
}

/// `const` exact `f64` export for `u128`-backed decimals.
#[inline]
const fn to_f64_exact_u128(
  negative: bool,
  mag: u128,
  scale: i32,
) -> Result<f64, DynamicDecimalError> {
  if mag == 0 {
    return Ok(0.0_f64);
  }
  let mut buf = [0_u8; 51];
  let text = match compact_text_u128(negative, mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_exact(text)
}

/// `const` shortest `f64` export for `u128`-backed decimals.
#[inline]
const fn to_f64_shortest_u128(
  negative: bool,
  mag: u128,
  scale: i32,
  max_digits: u32,
) -> Result<f64, DynamicDecimalError> {
  if mag == 0 {
    return Ok(0.0_f64);
  }
  let mut buf = [0_u8; 51];
  let text = match compact_text_u128(negative, mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  let candidate = match parse_f64_checked(text, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  let cand_parts = match shortest_parts_f64(candidate) {
    Ok(parts) => parts,
    Err(err) => return Err(err),
  };
  if shortest_agrees_u128(negative, mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// `const` checked rounded `f64` export for `u128`-backed decimals.
#[inline]
const fn round_to_f64_u128(
  negative: bool,
  mag: u128,
  scale: i32,
  mode: RoundingMode,
) -> Result<f64, DynamicDecimalError> {
  if mag == 0 {
    return Ok(0.0_f64);
  }
  let mut buf = [0_u8; 51];
  let text = match compact_text_u128(negative, mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_checked(text, mode)
}

/// Exports a wide `u32` limb-array decimal into any [`BinaryFloat`] exactly.
#[inline]
fn to_float_exact_b32<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b32::<N>(negative, &mag, scale, &mut buf)?;
  read_target_exact(text)
}

/// Exports a wide `u32` limb-array decimal into any [`BinaryFloat`] on shortest-decimal agreement.
#[inline]
fn to_float_shortest_b32<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  max_digits: u32,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b32::<N>(negative, &mag, scale, &mut buf)?;
  let candidate: B = read_target_checked(text, RoundingMode::HalfEven)?;
  let cand_parts = shortest_parts(candidate)?;
  if shortest_agrees_b32(negative, &mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// Rounds a wide `u32` limb-array decimal directly into any [`BinaryFloat`] under `mode`.
#[inline]
fn round_to_float_b32<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  mode: RoundingMode,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b32::<N>(negative, &mag, scale, &mut buf)?;
  read_target_checked(text, mode)
}

/// `const` exact `f64` export for wide `u32` limb-array decimals.
#[inline]
const fn to_f64_exact_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b32::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_exact(text)
}

/// `const` shortest `f64` export for wide `u32` limb-array decimals.
#[inline]
const fn to_f64_shortest_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  max_digits: u32,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b32::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  let candidate = match parse_f64_checked(text, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  let cand_parts = match shortest_parts_f64(candidate) {
    Ok(parts) => parts,
    Err(err) => return Err(err),
  };
  if shortest_agrees_b32(negative, &mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// `const` checked rounded `f64` export for wide `u32` limb-array decimals.
#[inline]
const fn round_to_f64_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  mode: RoundingMode,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b32::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b32(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b32::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_checked(text, mode)
}

/// Exports a wide `u64` limb-array decimal into any [`BinaryFloat`] exactly.
#[inline]
fn to_float_exact_b64<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b64::<N>(negative, &mag, scale, &mut buf)?;
  read_target_exact(text)
}

/// Exports a wide `u64` limb-array decimal into any [`BinaryFloat`] on shortest-decimal agreement.
#[inline]
fn to_float_shortest_b64<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  max_digits: u32,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b64::<N>(negative, &mag, scale, &mut buf)?;
  let candidate: B = read_target_checked(text, RoundingMode::HalfEven)?;
  let cand_parts = shortest_parts(candidate)?;
  if shortest_agrees_b64(negative, &mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// Rounds a wide `u64` limb-array decimal directly into any [`BinaryFloat`] under `mode`.
#[inline]
fn round_to_float_b64<B: BinaryFloat, const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  mode: RoundingMode,
) -> Result<B, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(B::ZERO);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = compact_text_b64::<N>(negative, &mag, scale, &mut buf)?;
  read_target_checked(text, mode)
}

/// `const` exact `f64` export for wide `u64` limb-array decimals.
#[inline]
const fn to_f64_exact_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b64::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_exact(text)
}

/// `const` shortest `f64` export for wide `u64` limb-array decimals.
#[inline]
const fn to_f64_shortest_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  max_digits: u32,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b64::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  let candidate = match parse_f64_checked(text, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  let cand_parts = match shortest_parts_f64(candidate) {
    Ok(parts) => parts,
    Err(err) => return Err(err),
  };
  if shortest_agrees_b64(negative, &mag, scale, max_digits, cand_parts) {
    Ok(candidate)
  } else {
    Err(DynamicDecimalError::Inexact)
  }
}

/// `const` checked rounded `f64` export for wide `u64` limb-array decimals.
#[inline]
const fn round_to_f64_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  mode: RoundingMode,
) -> Result<f64, DynamicDecimalError> {
  if int::unsigned::b64::is_zero(limbs) {
    return Ok(0.0_f64);
  }
  let (negative, mag) = unsigned_mag_b64(signed, limbs);
  let mut buf = [0_u8; OBUF];
  let text = match compact_text_b64::<N>(negative, &mag, scale, &mut buf) {
    Ok(text) => text,
    Err(err) => return Err(err),
  };
  parse_f64_checked(text, mode)
}

macro_rules! impl_native_float_out {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts `self` directly into any [`BinaryFloat`] only when `B` represents the exact
      /// numeric value without rounding.
      ///
      /// Decimal zero always returns `+0`.
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::OutOfRange`] if `self` lies outside the finite range of `B`.
      /// - [`DynamicDecimalError::Inexact`] if `B` cannot represent `self` exactly.
      #[inline]
      pub fn to_float_exact<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        to_float_exact_u128(neg, mag, self.scale)
      }

      /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal
      /// of the nearest `HalfEven` candidate in `B`, ignoring trailing zeros.
      ///
      /// Decimal zero always returns `+0`; a nonzero decimal that rounds to zero is rejected.
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::OutOfRange`] if `self` overflows `B`.
      /// - [`DynamicDecimalError::Inexact`] if `self` does not equal the candidate's shortest
      ///   decimal or maps a nonzero value to zero.
      #[inline]
      pub fn to_float_shortest<B: BinaryFloat>(&self) -> Result<B, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        to_float_shortest_u128(neg, mag, self.scale, Self::DIGITS)
      }

      /// Rounds `self` once directly into any [`BinaryFloat`] under `mode`, rejecting overflow.
      ///
      /// Decimal zero always returns `+0`; only explicit rounding of a tiny nonzero value can
      /// underflow to a signed zero.
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::OutOfRange`] if the rounded value lies outside the finite range
      ///   of `B`.
      #[inline]
      pub fn round_to_float<B: BinaryFloat>(
        &self,
        mode: RoundingMode,
      ) -> Result<B, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        round_to_float_u128(neg, mag, self.scale, mode)
      }

      /// `const` counterpart of [`to_float_exact`](Self::to_float_exact) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub const fn to_f64_exact(&self) -> Result<f64, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        to_f64_exact_u128(neg, mag, self.scale)
      }

      /// `const` counterpart of [`to_float_shortest`](Self::to_float_shortest) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub const fn to_f64_shortest(&self) -> Result<f64, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        to_f64_shortest_u128(neg, mag, self.scale, Self::DIGITS)
      }

      /// `const` counterpart of [`round_to_float`](Self::round_to_float) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if the rounded `f64` overflows.
      #[inline]
      pub const fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
        let (neg, mag) = impl_native_float_out!(@load $sign self.coefficient);
        round_to_f64_u128(neg, mag, self.scale, mode)
      }
    }
  )+};
  (@load signed $raw:expr) => {
    ($raw < 0, $raw.unsigned_abs() as u128)
  };
  (@load unsigned $raw:expr) => {
    (false, $raw as u128)
  };
}

macro_rules! impl_fixed_float_out {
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
      /// Converts `self` directly into any [`BinaryFloat`] only when `F` represents the exact
      /// numeric value without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_float_exact<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          to_float_exact_u128(neg, mag, self.scale)
        } else {
          impl_fixed_float_out!(@exact_wide $mod, Self::SIGNED, limbs, self.scale)
        }
      }

      /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal
      /// of the nearest `HalfEven` candidate in `F`, ignoring trailing zeros.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_float_shortest<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          to_float_shortest_u128(neg, mag, self.scale, Self::DIGITS)
        } else {
          impl_fixed_float_out!(@shortest_wide $mod, Self::SIGNED, limbs, self.scale, Self::DIGITS)
        }
      }

      /// Rounds `self` once directly into any [`BinaryFloat`] under `mode`, rejecting overflow.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
      #[inline]
      pub fn round_to_float<F: BinaryFloat>(
        &self,
        mode: RoundingMode,
      ) -> Result<F, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          round_to_float_u128(neg, mag, self.scale, mode)
        } else {
          impl_fixed_float_out!(@round_wide $mod, Self::SIGNED, limbs, self.scale, mode)
        }
      }

      /// `const` counterpart of [`to_float_exact`](Self::to_float_exact) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub $($c)* fn to_f64_exact(&self) -> Result<f64, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          to_f64_exact_u128(neg, mag, self.scale)
        } else {
          impl_fixed_float_out!(@f64_exact_wide $mod, Self::SIGNED, limbs, self.scale)
        }
      }

      /// `const` counterpart of [`to_float_shortest`](Self::to_float_shortest) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub $($c)* fn to_f64_shortest(&self) -> Result<f64, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          to_f64_shortest_u128(neg, mag, self.scale, Self::DIGITS)
        } else {
          impl_fixed_float_out!(
            @f64_shortest_wide $mod, Self::SIGNED, limbs, self.scale, Self::DIGITS
          )
        }
      }

      /// `const` counterpart of [`round_to_float`](Self::round_to_float) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
      #[inline]
      pub $($c)* fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_float_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          round_to_f64_u128(neg, mag, self.scale, mode)
        } else {
          impl_fixed_float_out!(@f64_round_wide $mod, Self::SIGNED, limbs, self.scale, mode)
        }
      }
    }
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@exact_wide b32, $signed:expr, $limbs:expr, $scale:expr) => {
    to_float_exact_b32::<_, N>($signed, $limbs, $scale)
  };
  (@exact_wide b64, $signed:expr, $limbs:expr, $scale:expr) => {
    to_float_exact_b64::<_, N>($signed, $limbs, $scale)
  };
  (@shortest_wide b32, $signed:expr, $limbs:expr, $scale:expr, $digits:expr) => {
    to_float_shortest_b32::<_, N>($signed, $limbs, $scale, $digits)
  };
  (@shortest_wide b64, $signed:expr, $limbs:expr, $scale:expr, $digits:expr) => {
    to_float_shortest_b64::<_, N>($signed, $limbs, $scale, $digits)
  };
  (@round_wide b32, $signed:expr, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_float_b32::<_, N>($signed, $limbs, $scale, $mode)
  };
  (@round_wide b64, $signed:expr, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_float_b64::<_, N>($signed, $limbs, $scale, $mode)
  };
  (@f64_exact_wide b32, $signed:expr, $limbs:expr, $scale:expr) => {
    to_f64_exact_b32::<N>($signed, $limbs, $scale)
  };
  (@f64_exact_wide b64, $signed:expr, $limbs:expr, $scale:expr) => {
    to_f64_exact_b64::<N>($signed, $limbs, $scale)
  };
  (@f64_shortest_wide b32, $signed:expr, $limbs:expr, $scale:expr, $digits:expr) => {
    to_f64_shortest_b32::<N>($signed, $limbs, $scale, $digits)
  };
  (@f64_shortest_wide b64, $signed:expr, $limbs:expr, $scale:expr, $digits:expr) => {
    to_f64_shortest_b64::<N>($signed, $limbs, $scale, $digits)
  };
  (@f64_round_wide b32, $signed:expr, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_f64_b32::<N>($signed, $limbs, $scale, $mode)
  };
  (@f64_round_wide b64, $signed:expr, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_f64_b64::<N>($signed, $limbs, $scale, $mode)
  };
}

macro_rules! impl_array_float_out {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_float_out!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_float_out {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_float_out!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_float_out!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_float_out!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal
  ) => {
    /// Converts `self` directly into any [`BinaryFloat`] only when `F` represents the exact
    /// numeric value without rounding, without allocating.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_float_exact<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(@exact $tier, $sign, $limb, $bits, $n, limbs, self.scale)
    }

    /// Converts `self` directly into any [`BinaryFloat`] when `self` equals the shortest decimal
    /// of the nearest `HalfEven` candidate in `F`, without allocating.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_float_shortest<F: BinaryFloat>(&self) -> Result<F, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(
        @shortest $tier, $sign, $limb, $bits, $n, limbs, self.scale, Self::DIGITS
      )
    }

    /// Rounds `self` once directly into any [`BinaryFloat`] under `mode`, without allocating.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
    #[inline]
    pub fn round_to_float<F: BinaryFloat>(
      &self,
      mode: RoundingMode,
    ) -> Result<F, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(@round $tier, $sign, $limb, $bits, $n, limbs, self.scale, mode)
    }

    /// Converts `self` directly into `f64` only when `f64` represents the exact numeric value.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_f64_exact(&self) -> Result<f64, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(@f64_exact $tier, $sign, $limb, $bits, $n, limbs, self.scale)
    }

    /// Converts `self` directly into `f64` on shortest-decimal agreement, without allocating.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] or [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_f64_shortest(&self) -> Result<f64, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(
        @f64_shortest $tier, $sign, $limb, $bits, $n, limbs, self.scale, Self::DIGITS
      )
    }

    /// Rounds `self` once directly into `f64` under `mode`, without allocating.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] on overflow.
    #[inline]
    pub fn round_to_f64(&self, mode: RoundingMode) -> Result<f64, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_float_out!(
        @f64_round $tier, $sign, $limb, $bits, $n, limbs, self.scale, mode
      )
    }
  };
  (@load_small signed, u32, $bits:literal, $limbs:expr) => {
    load_signed_u32_small($limbs, $bits)
  };
  (@load_small unsigned, u32, $_bits:literal, $limbs:expr) => {
    load_unsigned_u32_small($limbs)
  };
  (@load_small signed, u64, $bits:literal, $limbs:expr) => {
    load_signed_u64_small($limbs, $bits)
  };
  (@load_small unsigned, u64, $_bits:literal, $limbs:expr) => {
    load_unsigned_u64_small($limbs)
  };
  (@exact small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    to_float_exact_u128(neg, mag, $scale)
  }};
  (@exact wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    to_float_exact_b32::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
  (@exact wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    to_float_exact_b64::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
  (@shortest small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $digits:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    to_float_shortest_u128(neg, mag, $scale, $digits)
  }};
  (@shortest wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $digits:expr) => {
    to_float_shortest_b32::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale, $digits)
  };
  (@shortest wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $digits:expr) => {
    to_float_shortest_b64::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale, $digits)
  };
  (@round small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $mode:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    round_to_float_u128(neg, mag, $scale, $mode)
  }};
  (@round wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_float_b32::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale, $mode)
  };
  (@round wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_float_b64::<_, $n>(row_op!(@is_signed $sign), $limbs, $scale, $mode)
  };
  (@f64_exact small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    to_f64_exact_u128(neg, mag, $scale)
  }};
  (@f64_exact wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    to_f64_exact_b32::<$n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
  (@f64_exact wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    to_f64_exact_b64::<$n>(row_op!(@is_signed $sign), $limbs, $scale)
  };
  (@f64_shortest small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $digits:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    to_f64_shortest_u128(neg, mag, $scale, $digits)
  }};
  (@f64_shortest wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $digits:expr) => {
    to_f64_shortest_b32::<$n>(row_op!(@is_signed $sign), $limbs, $scale, $digits)
  };
  (@f64_shortest wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $digits:expr) => {
    to_f64_shortest_b64::<$n>(row_op!(@is_signed $sign), $limbs, $scale, $digits)
  };
  (@f64_round small, $sign:ident, $limb:ident, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $mode:expr) => {{
    let (neg, mag) = impl_heap_float_out!(@load_small $sign, $limb, $bits, $limbs);
    round_to_f64_u128(neg, mag, $scale, $mode)
  }};
  (@f64_round wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_f64_b32::<$n>(row_op!(@is_signed $sign), $limbs, $scale, $mode)
  };
  (@f64_round wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $mode:expr) => {
    round_to_f64_b64::<$n>(row_op!(@is_signed $sign), $limbs, $scale, $mode)
  };
}

dynamic_rows!(@natives impl_native_float_out);
dynamic_array_shapes!(impl_array_float_out);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_float_out, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_float_out, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_float_out,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_float_out,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
