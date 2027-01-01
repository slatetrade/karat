//! Terminating exact decimal division (`div_exact` and `checked_div_exact`) for
//! [`DynamicDecimal`].
//!
//! Brings the unsigned ratio to lowest terms before checking scale or coefficient capacity. What
//! the divisor has beside twos and fives has to divide the dividend, or the ratio is refused with
//! [`DynamicDecimalError::NonTerminating`]. The twos and fives that both have cancel. Of those that
//! stay in the divisor, the larger number is the number of decimal places to add.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::U0;

use super::{
  DynamicDecimal, DynamicDecimalError,
  digits::{divisible_by_5_b32, divisible_by_5_b64},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, load_small_u32, load_small_u64, pack_b32, pack_b64,
    pack_u32_small, pack_u64_small,
  },
};
use crate::{Int, Uint, int, layout::Layout, width::FillsRepr};

/// Strips `5^exponent` from `$mag` for each `$exponent` in turn, unless `$stripped` would pass
/// `$most` or the power does not divide.
///
/// The product of the magnitude and the inverse of the power modulo `2^BITS` is the quotient if the
/// power divides. If it does not, the product is above `MAX / power`: the power times a number up
/// to there does not wrap, so it would be the magnitude.
macro_rules! strip_powers_of_5 {
  ($uint:ident, $mag:ident, $stripped:ident, $most:ident; $($exponent:literal)+) => {$(
    if $most - $stripped >= $exponent {
      const POWER: $uint = $uint::pow(5, $exponent);
      const INVERSE: $uint = int::$uint::inv_ring_bits(POWER, $uint::BITS).unwrap();
      const LARGEST: $uint = $uint::MAX / POWER;
      let quotient = $mag.wrapping_mul(INVERSE);
      if quotient <= LARGEST {
        $mag = quotient;
        $stripped += $exponent;
      }
    }
  )+};
}

/// Strips up to `most` factors of five from a nonzero `u64`, which has at most 27.
///
/// Returns `(stripped_magnitude, stripped)`.
#[inline]
pub(super) const fn strip_fives_u64(mut mag: u64, most: u32) -> (u64, u32) {
  let mut stripped = 0;
  if most != 0 && mag.is_multiple_of(5) {
    strip_powers_of_5!(u64, mag, stripped, most; 16 8 4 2 1);
  }
  (mag, stripped)
}

/// Strips up to `twos` factors of two and `fives` factors of five from a nonzero `u128`, which has
/// at most 55 fives.
///
/// Returns `(stripped_magnitude, twos, fives)` with the numbers of factors stripped.
const fn strip_2_5_u128(mut mag: u128, twos: u32, fives: u32) -> (u128, u32, u32) {
  let own = mag.trailing_zeros();
  let twos = if own < twos { own } else { twos };
  mag >>= twos;
  if mag <= u64::MAX as u128 {
    let (mag, fives) = strip_fives_u64(mag as u64, fives);
    return (mag as u128, twos, fives);
  }
  let mut stripped = 0;
  if fives != 0 && mag.is_multiple_of(5) {
    strip_powers_of_5!(u128, mag, stripped, fives; 32 16 8 4 2 1);
  }
  (mag, twos, stripped)
}

/// Brings the ratio `a / b` of nonzero `u128` magnitudes to lowest terms `quotient / (2^i * 5^j)`.
///
/// Returns `(quotient, i, j)`, or `None` if the reduced divisor has another prime factor.
const fn reduce_u128(a: u128, b: u128) -> Option<(u128, u32, u32)> {
  let (rest, twos, fives) = strip_2_5_u128(b, u32::MAX, u32::MAX);
  let quotient = if rest == 1 {
    a
  } else if (a | rest) <= u64::MAX as u128 {
    // One instruction, where the division of a `u128` is a library call.
    (a as u64 / rest as u64) as u128
  } else {
    a / rest
  };
  if quotient * rest != a {
    return None;
  }
  let (quotient, shared_twos, shared_fives) = strip_2_5_u128(quotient, twos, fives);
  Some((quotient, twos - shared_twos, fives - shared_fives))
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
  let Some((quotient, i, j)) = reduce_u128(a_mag, b_mag) else {
    return Err(DynamicDecimalError::NonTerminating);
  };
  let l = if i >= j { i } else { j };
  let final_scale = a_scale as i64 - b_scale as i64 + l as i64;
  if final_scale < i32::MIN as i64 || final_scale > i32::MAX as i64 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let coeff = match scale_2_5_u128(quotient, l - i, l - j, max_mag) {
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

macro_rules! impl_wide_exact_kernels {
  (
    $limb:ident, $mod:ident, $trailing_zeros:ident, $shr:ident, $divisible_by_5:ident,
    $scale_2_5:ident, $finish:ident, $pack:ident, $strip_2_5:ident, $whole_quotient:ident,
    $reduce:ident, $div_exact:ident
  ) => {
    /// Strips up to `twos` factors of two and `fives` factors of five from a nonzero limb
    /// magnitude.
    ///
    /// Returns `(stripped_magnitude, twos, fives)` with the numbers of factors stripped.
    const fn $strip_2_5<const N: usize>(
      mag: &[$limb; N],
      twos: u32,
      fives: u32,
    ) -> ([$limb; N], u32, u32) {
      if let (low, true) = int::unsigned::$mod::low_u128(mag, 0) {
        let (low, twos, fives) = strip_2_5_u128(low, twos, fives);
        return (int::unsigned::$mod::from_u128(low), twos, fives);
      }
      let own = $trailing_zeros(mag);
      let twos = if own < twos { own } else { twos };
      let mut mag = $shr(mag, twos);
      let mut stripped = 0;
      while stripped < fives && $divisible_by_5(&mag) {
        // `5^27` is the largest power of five in a `u64`.
        let left = fives - stripped;
        let step = if left < 27 { left } else { 27 };
        let (quotient, remainder) = int::unsigned::$mod::div_rem_chunk(&mag, 5_u64.pow(step));
        if remainder != 0 {
          // The magnitude and its remainder modulo `5^step` have the same fives, fewer than `step`.
          let (_, last) = strip_fives_u64(remainder, step);
          mag = int::unsigned::$mod::div_rem_chunk(&mag, 5_u64.pow(last)).0;
          stripped += last;
          break;
        }
        mag = quotient;
        stripped += step;
      }
      (mag, twos, stripped)
    }

    /// Returns the quotient of `a` by the nonzero `b` if it is whole.
    const fn $whole_quotient<const N: usize>(a: &[$limb; N], b: &[$limb; N]) -> Option<[$limb; N]> {
      if int::unsigned::$mod::is_one(b) {
        Some(*a)
      } else {
        int::unsigned::$mod::checked_div_exact_bits(a, b, $limb::BITS * N as u32)
      }
    }

    /// Brings the ratio `a / b` of nonzero limb magnitudes to lowest terms
    /// `quotient / (2^i * 5^j)`, in `u128` where that holds both.
    ///
    /// Returns `(quotient, i, j)`, or `None` if the reduced divisor has another prime factor.
    const fn $reduce<const N: usize>(
      a: &[$limb; N],
      b: &[$limb; N],
    ) -> Option<([$limb; N], u32, u32)> {
      if let ((a, true), (b, true)) = (
        int::unsigned::$mod::low_u128(a, 0),
        int::unsigned::$mod::low_u128(b, 0),
      ) {
        return match reduce_u128(a, b) {
          Some((quotient, i, j)) => Some((int::unsigned::$mod::from_u128(quotient), i, j)),
          None => None,
        };
      }
      let twos = $trailing_zeros(b);
      let i = twos.saturating_sub($trailing_zeros(a));
      let a = $shr(a, twos - i);
      // `b` is `rest * 2^twos * 5^fives`. If `rest` divides `a`, the fives that stayed in it are in
      // both, and that one division takes them all out, while stripping needs one for each `5^27`.
      // So at first only about as many leave `b` as it has more than `a`. For decimals that is
      // mostly about `i`, which is rounded up to whole `5^27`.
      let most = (i / 27 + 1) * 27;
      let (rest, _, mut fives) = $strip_2_5(b, u32::MAX, most);
      let mut quotient = $whole_quotient(&a, &rest);
      if quotient.is_none() && fives == most {
        // `rest` can have more fives than `a`.
        let (rest, _, more) = $strip_2_5(&rest, 0, u32::MAX);
        quotient = $whole_quotient(&a, &rest);
        fives += more;
      }
      let Some(quotient) = quotient else {
        return None;
      };
      let (quotient, _, shared) = $strip_2_5(&quotient, 0, fives);
      Some((quotient, i, fives - shared))
    }

    /// Exact terminating division for wide limb storages.
    #[inline]
    const fn $div_exact<const N: usize>(
      signed: bool,
      lhs: (&[$limb; N], i32),
      rhs: (&[$limb; N], i32),
      max_mag: &[$limb; N],
    ) -> Result<([$limb; N], i32), DynamicDecimalError> {
      let (a_limbs, a_scale) = lhs;
      let (b_limbs, b_scale) = rhs;
      if int::unsigned::$mod::is_zero(b_limbs) {
        return Err(DynamicDecimalError::DivisionByZero);
      }
      if int::unsigned::$mod::is_zero(a_limbs) {
        let scale = a_scale as i64 - b_scale as i64;
        if scale < i32::MIN as i64 || scale > i32::MAX as i64 {
          return Err(DynamicDecimalError::ScaleOutOfRange);
        }
        return Ok(([0; N], scale as i32));
      }
      let a_neg = signed && int::signed::$mod::is_negative(a_limbs);
      let a_mag = if a_neg {
        int::signed::$mod::unsigned_abs(a_limbs)
      } else {
        *a_limbs
      };
      let b_neg = signed && int::signed::$mod::is_negative(b_limbs);
      let b_mag = if b_neg {
        int::signed::$mod::unsigned_abs(b_limbs)
      } else {
        *b_limbs
      };
      let Some((quotient, i, j)) = $reduce(&a_mag, &b_mag) else {
        return Err(DynamicDecimalError::NonTerminating);
      };
      let l = if i >= j { i } else { j };
      let final_scale = a_scale as i64 - b_scale as i64 + l as i64;
      if final_scale < i32::MIN as i64 || final_scale > i32::MAX as i64 {
        return Err(DynamicDecimalError::ScaleOutOfRange);
      }
      let coeff = match $scale_2_5(quotient, l - i, l - j, max_mag) {
        Ok(v) => v,
        Err(err) => return Err(err),
      };
      match $finish(a_neg ^ b_neg, &coeff, final_scale, signed, max_mag) {
        Ok((neg, out_scale)) => Ok(($pack(neg, &coeff), out_scale)),
        Err(err) => Err(err),
      }
    }
  };
}

impl_wide_exact_kernels!(
  u32,
  b32,
  trailing_zeros_b32,
  shr_b32,
  divisible_by_5_b32,
  scale_2_5_b32,
  finish_b32,
  pack_b32,
  strip_2_5_b32,
  whole_quotient_b32,
  reduce_b32,
  div_exact_b32
);
impl_wide_exact_kernels!(
  u64,
  b64,
  trailing_zeros_b64,
  shr_b64,
  divisible_by_5_b64,
  scale_2_5_b64,
  finish_b64,
  pack_b64,
  strip_2_5_b64,
  whole_quotient_b64,
  reduce_b64,
  div_exact_b64
);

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
      /// [`DynamicDecimalError::NonTerminating`] if the reduced divisor has a prime factor other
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
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_exact!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      [], heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_exact);
dynamic_array_shapes!(impl_array_exact);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_exact, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_exact, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_exact,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_exact,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
