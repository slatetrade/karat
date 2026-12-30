//! Exact addition, subtraction, negation, and absolute value for [`DynamicDecimal`].
//!
//! Every sum or difference aligns operands to `max(lhs.scale(), rhs.scale())` without implicit
//! normalization or rounding, failing with [`DynamicDecimalError::Negative`] on unsigned negative
//! results and [`DynamicDecimalError::OutOfRange`] when the exact aligned coefficient exceeds
//! `10^DIGITS - 1`.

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
  lens::with_lens,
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
  Int, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Returns the error when a dominant coarse operand overflows capacity.
#[inline]
const fn dominance_err(signed: bool, negative: bool) -> DynamicDecimalError {
  if !signed && negative {
    DynamicDecimalError::Negative
  } else {
    DynamicDecimalError::OutOfRange
  }
}

/// Zero-extends `N` little-endian `u32` limbs into `N1 = N + 1` limbs.
#[inline]
const fn widen_u32<const N: usize, const N1: usize>(limbs: &[u32; N]) -> [u32; N1] {
  let mut out = [0_u32; N1];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Copies the low `N` little-endian `u32` limbs from an `N1 = N + 1` limb array.
#[inline]
const fn narrow_u32<const N1: usize, const N: usize>(limbs: &[u32; N1]) -> [u32; N] {
  let mut out = [0_u32; N];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Zero-extends `N` little-endian `u64` limbs into `N1 = N + 1` limbs.
#[inline]
const fn widen_u64<const N: usize, const N1: usize>(limbs: &[u64; N]) -> [u64; N1] {
  let mut out = [0_u64; N1];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Copies the low `N` little-endian `u64` limbs from an `N1 = N + 1` limb array.
#[inline]
const fn narrow_u64<const N1: usize, const N: usize>(limbs: &[u64; N1]) -> [u64; N] {
  let mut out = [0_u64; N];
  let mut i = 0;
  while i < N {
    out[i] = limbs[i];
    i += 1;
  }
  out
}

/// Combines two `u128`-backed dynamic decimals (adding when `subtract == false`, subtracting when
/// `subtract == true`) at `max(lhs.2, rhs.2)`.
#[inline]
pub(super) const fn combine_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  subtract: bool,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (b_neg, b_mag, b_scale) = rhs;
  let a_neg = if a_mag == 0 { false } else { a_neg };
  let b_neg = if b_mag == 0 {
    false
  } else if subtract {
    !b_neg
  } else {
    b_neg
  };

  if a_scale == b_scale {
    if a_neg == b_neg {
      return match a_mag.checked_add(b_mag) {
        Some(sum) => finish_u128(a_neg, sum, a_scale as i64, signed, max_mag),
        None => Err(dominance_err(signed, a_neg)),
      };
    }
    return if a_mag > b_mag {
      finish_u128(a_neg, a_mag - b_mag, a_scale as i64, signed, max_mag)
    } else if b_mag > a_mag {
      finish_u128(b_neg, b_mag - a_mag, a_scale as i64, signed, max_mag)
    } else {
      Ok((false, 0, a_scale))
    };
  }

  let (target_scale, gap, fine_neg, fine_mag, coarse_neg, coarse_mag) = if a_scale > b_scale {
    (
      a_scale,
      (a_scale as i64 - b_scale as i64) as u64,
      a_neg,
      a_mag,
      b_neg,
      b_mag,
    )
  } else {
    (
      b_scale,
      (b_scale as i64 - a_scale as i64) as u64,
      b_neg,
      b_mag,
      a_neg,
      a_mag,
    )
  };

  if coarse_mag == 0 {
    return finish_u128(fine_neg, fine_mag, target_scale as i64, signed, max_mag);
  }
  if gap > max_digits as u64 {
    return Err(dominance_err(signed, coarse_neg));
  }
  let scaled = match coarse_mag.checked_mul(int::u128::pow10(gap as u32)) {
    Some(v) => v,
    None => return Err(dominance_err(signed, coarse_neg)),
  };
  // `max_mag <= 10^38 - 1`, so `2 * max_mag` and `3 * max_mag` both fit in `u128`.
  if scaled > 2 * max_mag {
    return Err(dominance_err(signed, coarse_neg));
  }
  if coarse_neg == fine_neg {
    finish_u128(
      coarse_neg,
      scaled + fine_mag,
      target_scale as i64,
      signed,
      max_mag,
    )
  } else if scaled > fine_mag {
    finish_u128(
      coarse_neg,
      scaled - fine_mag,
      target_scale as i64,
      signed,
      max_mag,
    )
  } else if fine_mag > scaled {
    finish_u128(
      fine_neg,
      fine_mag - scaled,
      target_scale as i64,
      signed,
      max_mag,
    )
  } else {
    Ok((false, 0, target_scale))
  }
}

/// Combines two wide `u32` limb decimals at `max(lhs.1, rhs.1)`, using `N1 = N + 1` guard limbs
/// when scaling the coarser operand.
#[inline]
const fn combine_b32_in<const N: usize, const N1: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  subtract: bool,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  let a_zero = int::unsigned::b32::is_zero(a_limbs);
  let a_neg = !a_zero && signed && int::signed::b32::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b32::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };

  let b_zero = int::unsigned::b32::is_zero(b_limbs);
  let b_raw_neg = !b_zero && signed && int::signed::b32::is_negative(b_limbs);
  let b_neg = if b_zero {
    false
  } else if subtract {
    !b_raw_neg
  } else {
    b_raw_neg
  };
  let b_mag = if b_raw_neg {
    int::signed::b32::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };

  if a_scale == b_scale {
    if a_neg == b_neg {
      let (sum, carry) = int::unsigned::b32::overflowing_add(&a_mag, &b_mag);
      if carry {
        return Err(dominance_err(signed, a_neg));
      }
      return match finish_b32(a_neg, &sum, a_scale as i64, signed, max_mag) {
        Ok((neg, scale)) => Ok((pack_b32(neg, &sum), scale)),
        Err(err) => Err(err),
      };
    }
    return match int::unsigned::b32::cmp(&a_mag, &b_mag) {
      Ordering::Greater => {
        let diff = int::unsigned::b32::overflowing_sub(&a_mag, &b_mag).0;
        match finish_b32(a_neg, &diff, a_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b32(neg, &diff), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Less => {
        let diff = int::unsigned::b32::overflowing_sub(&b_mag, &a_mag).0;
        match finish_b32(b_neg, &diff, a_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b32(neg, &diff), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Equal => Ok(([0; N], a_scale)),
    };
  }

  let (target_scale, gap, fine_neg, fine_mag, coarse_zero, coarse_neg, coarse_mag) =
    if a_scale > b_scale {
      (
        a_scale,
        (a_scale as i64 - b_scale as i64) as u64,
        a_neg,
        a_mag,
        b_zero,
        b_neg,
        b_mag,
      )
    } else {
      (
        b_scale,
        (b_scale as i64 - a_scale as i64) as u64,
        b_neg,
        b_mag,
        a_zero,
        a_neg,
        a_mag,
      )
    };

  if coarse_zero {
    return match finish_b32(fine_neg, &fine_mag, target_scale as i64, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b32(neg, &fine_mag), scale)),
      Err(err) => Err(err),
    };
  }
  if gap > max_digits as u64 {
    return Err(dominance_err(signed, coarse_neg));
  }
  let coarse_w = widen_u32::<N, N1>(&coarse_mag);
  let scaled = match int::unsigned::b32::checked_mul_pow10::<N1>(&coarse_w, gap as u32) {
    Some(v) => v,
    None => return Err(dominance_err(signed, coarse_neg)),
  };
  let fine_w = widen_u32::<N, N1>(&fine_mag);
  if coarse_neg == fine_neg {
    if scaled[N] != 0 {
      return Err(dominance_err(signed, coarse_neg));
    }
    let (sum_w, carry) = int::unsigned::b32::overflowing_add::<N1>(&scaled, &fine_w);
    if carry || sum_w[N] != 0 {
      return Err(dominance_err(signed, coarse_neg));
    }
    let out = narrow_u32::<N1, N>(&sum_w);
    match finish_b32(coarse_neg, &out, target_scale as i64, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b32(neg, &out), scale)),
      Err(err) => Err(err),
    }
  } else {
    match int::unsigned::b32::cmp::<N1>(&scaled, &fine_w) {
      Ordering::Greater => {
        let diff_w = int::unsigned::b32::overflowing_sub::<N1>(&scaled, &fine_w).0;
        if diff_w[N] != 0 {
          return Err(dominance_err(signed, coarse_neg));
        }
        let out = narrow_u32::<N1, N>(&diff_w);
        match finish_b32(coarse_neg, &out, target_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b32(neg, &out), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Less => {
        let diff_w = int::unsigned::b32::overflowing_sub::<N1>(&fine_w, &scaled).0;
        let out = narrow_u32::<N1, N>(&diff_w);
        match finish_b32(fine_neg, &out, target_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b32(neg, &out), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Equal => Ok(([0; N], target_scale)),
    }
  }
}

/// Combines two wide `u32` limb decimals at `max(lhs.1, rhs.1)`.
#[inline]
pub(super) const fn combine_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  subtract: bool,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  with_lens!(u32, N, |K| combine_b32_in::<N, { K + 1 }>(
    signed, lhs, rhs, subtract, max_digits, max_mag,
  ))
}

/// Combines two wide `u64` limb decimals at `max(lhs.1, rhs.1)`, using `N1 = N + 1` guard limbs
/// when scaling the coarser operand.
#[inline]
const fn combine_b64_in<const N: usize, const N1: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  subtract: bool,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  let a_zero = int::unsigned::b64::is_zero(a_limbs);
  let a_neg = !a_zero && signed && int::signed::b64::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b64::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };

  let b_zero = int::unsigned::b64::is_zero(b_limbs);
  let b_raw_neg = !b_zero && signed && int::signed::b64::is_negative(b_limbs);
  let b_neg = if b_zero {
    false
  } else if subtract {
    !b_raw_neg
  } else {
    b_raw_neg
  };
  let b_mag = if b_raw_neg {
    int::signed::b64::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };

  if a_scale == b_scale {
    if a_neg == b_neg {
      let (sum, carry) = int::unsigned::b64::overflowing_add(&a_mag, &b_mag);
      if carry {
        return Err(dominance_err(signed, a_neg));
      }
      return match finish_b64(a_neg, &sum, a_scale as i64, signed, max_mag) {
        Ok((neg, scale)) => Ok((pack_b64(neg, &sum), scale)),
        Err(err) => Err(err),
      };
    }
    return match int::unsigned::b64::cmp(&a_mag, &b_mag) {
      Ordering::Greater => {
        let diff = int::unsigned::b64::overflowing_sub(&a_mag, &b_mag).0;
        match finish_b64(a_neg, &diff, a_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b64(neg, &diff), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Less => {
        let diff = int::unsigned::b64::overflowing_sub(&b_mag, &a_mag).0;
        match finish_b64(b_neg, &diff, a_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b64(neg, &diff), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Equal => Ok(([0; N], a_scale)),
    };
  }

  let (target_scale, gap, fine_neg, fine_mag, coarse_zero, coarse_neg, coarse_mag) =
    if a_scale > b_scale {
      (
        a_scale,
        (a_scale as i64 - b_scale as i64) as u64,
        a_neg,
        a_mag,
        b_zero,
        b_neg,
        b_mag,
      )
    } else {
      (
        b_scale,
        (b_scale as i64 - a_scale as i64) as u64,
        b_neg,
        b_mag,
        a_zero,
        a_neg,
        a_mag,
      )
    };

  if coarse_zero {
    return match finish_b64(fine_neg, &fine_mag, target_scale as i64, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b64(neg, &fine_mag), scale)),
      Err(err) => Err(err),
    };
  }
  if gap > max_digits as u64 {
    return Err(dominance_err(signed, coarse_neg));
  }
  let coarse_w = widen_u64::<N, N1>(&coarse_mag);
  let scaled = match int::unsigned::b64::checked_mul_pow10::<N1>(&coarse_w, gap as u32) {
    Some(v) => v,
    None => return Err(dominance_err(signed, coarse_neg)),
  };
  let fine_w = widen_u64::<N, N1>(&fine_mag);
  if coarse_neg == fine_neg {
    if scaled[N] != 0 {
      return Err(dominance_err(signed, coarse_neg));
    }
    let (sum_w, carry) = int::unsigned::b64::overflowing_add::<N1>(&scaled, &fine_w);
    if carry || sum_w[N] != 0 {
      return Err(dominance_err(signed, coarse_neg));
    }
    let out = narrow_u64::<N1, N>(&sum_w);
    match finish_b64(coarse_neg, &out, target_scale as i64, signed, max_mag) {
      Ok((neg, scale)) => Ok((pack_b64(neg, &out), scale)),
      Err(err) => Err(err),
    }
  } else {
    match int::unsigned::b64::cmp::<N1>(&scaled, &fine_w) {
      Ordering::Greater => {
        let diff_w = int::unsigned::b64::overflowing_sub::<N1>(&scaled, &fine_w).0;
        if diff_w[N] != 0 {
          return Err(dominance_err(signed, coarse_neg));
        }
        let out = narrow_u64::<N1, N>(&diff_w);
        match finish_b64(coarse_neg, &out, target_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b64(neg, &out), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Less => {
        let diff_w = int::unsigned::b64::overflowing_sub::<N1>(&fine_w, &scaled).0;
        let out = narrow_u64::<N1, N>(&diff_w);
        match finish_b64(fine_neg, &out, target_scale as i64, signed, max_mag) {
          Ok((neg, scale)) => Ok((pack_b64(neg, &out), scale)),
          Err(err) => Err(err),
        }
      }
      Ordering::Equal => Ok(([0; N], target_scale)),
    }
  }
}

/// Combines two wide `u64` limb decimals at `max(lhs.1, rhs.1)`.
#[inline]
pub(super) const fn combine_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  subtract: bool,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  with_lens!(u64, N, |K| combine_b64_in::<N, { K + 1 }>(
    signed, lhs, rhs, subtract, max_digits, max_mag,
  ))
}

macro_rules! impl_native_add {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned sum exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      pub const fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_add!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_add!(@load $sign rhs.coefficient);
        match combine_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          false,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, scale)) => Ok(Self::from_valid_parts(
            impl_native_add!(@pack $sign $repr, neg, mag),
            scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self + rhs)` or `None` if exact addition fails.
      #[must_use]
      #[inline]
      pub const fn checked_add(&self, rhs: &Self) -> Option<Self> {
        match self.try_add(rhs) {
          Ok(value) => Some(value),
          Err(_) => None,
        }
      }

      /// Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if an unsigned difference is negative, or
      /// [`DynamicDecimalError::OutOfRange`] if the aligned difference exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      pub const fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_add!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_add!(@load $sign rhs.coefficient);
        match combine_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          true,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, scale)) => Ok(Self::from_valid_parts(
            impl_native_add!(@pack $sign $repr, neg, mag),
            scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self - rhs)` or `None` if exact subtraction fails.
      #[must_use]
      #[inline]
      pub const fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        match self.try_sub(rhs) {
          Ok(value) => Some(value),
          Err(_) => None,
        }
      }

      /// Reverses the sign while preserving `self.scale()`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] for a nonzero unsigned value.
      #[inline]
      pub const fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
        impl_native_add!(@try_neg $sign self)
      }

      /// Returns `Some(-self)` or `None` for a nonzero unsigned value.
      #[must_use]
      #[inline]
      pub const fn checked_neg(&self) -> Option<Self> {
        match self.try_neg() {
          Ok(value) => Some(value),
          Err(_) => None,
        }
      }

      /// Returns the nonnegative magnitude while preserving `self.scale()`.
      #[must_use]
      #[inline]
      pub const fn abs(&self) -> Self {
        impl_native_add!(@abs $sign self)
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
  (@try_neg signed $self:ident) => {
    Ok(Self::from_valid_parts($self.coefficient.wrapping_neg(), $self.scale))
  };
  (@try_neg unsigned $self:ident) => {
    if $self.coefficient == 0 {
      Ok(*$self)
    } else {
      Err(DynamicDecimalError::Negative)
    }
  };
  (@abs signed $self:ident) => {
    Self::from_valid_parts($self.coefficient.wrapping_abs(), $self.scale)
  };
  (@abs unsigned $self:ident) => {
    *$self
  };
}

macro_rules! impl_fixed_add {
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
      /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] if the exact aligned sum exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      pub $($c)* fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_add!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_add!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, scale) = row_op!(
            @try [$($c)*],
            combine_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              false,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_add!(@pack_small $limb, neg, mag), scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_add!(
              @combine_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              false, Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), scale))
      }

      /// Returns `Some(self + rhs)` or `None` if exact addition fails.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_add(&self, rhs: &Self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_add(rhs))
      }

      /// Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if an unsigned difference is negative, or
      /// [`DynamicDecimalError::OutOfRange`] if the aligned difference exceeds `DIGITS` coefficient
      /// digits.
      #[inline]
      pub $($c)* fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_add!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_add!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, scale) = row_op!(
            @try [$($c)*],
            combine_u128(
              (a_neg, a_mag, self.scale),
              (b_neg, b_mag, rhs.scale),
              true,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_add!(@pack_small $limb, neg, mag), scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_add!(
              @combine_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale),
              true, Self::DIGITS, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), scale))
      }

      /// Returns `Some(self - rhs)` or `None` if exact subtraction fails.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_sub(&self, rhs: &Self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_sub(rhs))
      }

      /// Reverses the sign while preserving `self.scale()`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] for a nonzero unsigned value.
      #[inline]
      pub $($c)* fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
        impl_fixed_add!(@try_neg $sign, $kind, $repr, $mod, self)
      }

      /// Returns `Some(-self)` or `None` for a nonzero unsigned value.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_neg(&self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_neg())
      }

      /// Returns the nonnegative magnitude while preserving `self.scale()`.
      #[must_use]
      #[inline]
      pub $($c)* fn abs(&self) -> Self {
        impl_fixed_add!(@abs $sign, $kind, $repr, $mod, self)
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
  (@combine_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $sub:expr, $digits:expr, $max:expr) => {
    combine_b32::<N>($signed, $lhs, $rhs, $sub, $digits, $max)
  };
  (@combine_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $sub:expr, $digits:expr, $max:expr) => {
    combine_b64::<N>($signed, $lhs, $rhs, $sub, $digits, $max)
  };
  (@try_neg signed, $kind:ident, $repr:ty, $mod:ident, $self:ident) => {{
    let limbs = row_op!(@as_limbs $kind, $repr, &$self.coefficient);
    Ok(Self::from_valid_parts(
      row_op!(@from_limbs $kind, $repr, int::signed::$mod::neg(limbs)),
      $self.scale,
    ))
  }};
  (@try_neg unsigned, $kind:ident, $repr:ty, $mod:ident, $self:ident) => {{
    let limbs = row_op!(@as_limbs $kind, $repr, &$self.coefficient);
    if int::unsigned::$mod::is_zero(limbs) {
      Ok(Self::from_valid_parts(
        row_op!(@from_limbs $kind, $repr, *limbs),
        $self.scale,
      ))
    } else {
      Err(DynamicDecimalError::Negative)
    }
  }};
  (@abs signed, $kind:ident, $repr:ty, $mod:ident, $self:ident) => {{
    let limbs = row_op!(@as_limbs $kind, $repr, &$self.coefficient);
    let mag = if int::signed::$mod::is_negative(limbs) {
      int::signed::$mod::unsigned_abs(limbs)
    } else {
      *limbs
    };
    Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, mag), $self.scale)
  }};
  (@abs unsigned, $kind:ident, $repr:ty, $_mod:ident, $self:ident) => {{
    let limbs = row_op!(@as_limbs $kind, $repr, &$self.coefficient);
    Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, *limbs), $self.scale)
  }};
}

macro_rules! impl_array_add {
  ($($sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_add!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $sign, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_add {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_add!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $mod, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_add!(@body $pointer, $sign, $int, $bits, $limb, $mod, $tier, $n);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_add!(@body $pointer, $sign, $int, $bits, $limb, $mod, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident,
    $tier:ident, $n:literal
  ) => {
    /// Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`, allocating only on
    /// success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::OutOfRange`] without allocating if the aligned sum exceeds
    /// `DIGITS` coefficient digits.
    #[inline]
    pub fn try_add(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, scale) = impl_heap_add!(
        @combine $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, false, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        scale,
      ))
    }

    /// Returns `Some(self + rhs)` or `None` if exact addition fails.
    #[must_use]
    #[inline]
    pub fn checked_add(&self, rhs: &Self) -> Option<Self> {
      self.try_add(rhs).ok()
    }

    /// Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`, allocating
    /// only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn try_sub(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, scale) = impl_heap_add!(
        @combine $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, true, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        scale,
      ))
    }

    /// Returns `Some(self - rhs)` or `None` if exact subtraction fails.
    #[must_use]
    #[inline]
    pub fn checked_sub(&self, rhs: &Self) -> Option<Self> {
      self.try_sub(rhs).ok()
    }

    /// Reverses the sign while preserving `self.scale()`, allocating the result only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] without allocating for a nonzero unsigned value.
    #[inline]
    pub fn try_neg(&self) -> Result<Self, DynamicDecimalError> {
      impl_heap_add!(@try_neg $sign, $pointer, $int, $limb, $mod, $n, self)
    }

    /// Returns `Some(-self)` or `None` for a nonzero unsigned value.
    #[must_use]
    #[inline]
    pub fn checked_neg(&self) -> Option<Self> {
      self.try_neg().ok()
    }

    /// Returns the nonnegative magnitude while preserving `self.scale()`.
    #[must_use]
    #[inline]
    pub fn abs(&self) -> Self {
      impl_heap_add!(@abs $sign, $pointer, $int, $limb, $mod, $n, self)
    }
  };
  (
    @combine small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match combine_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $sub, true, $digits, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u32_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @combine small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match combine_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $sub, false, $digits, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u32_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @combine small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match combine_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $sub, true, $digits, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u64_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @combine small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match combine_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $sub, false, $digits, $max_mag) {
      Ok((neg, mag, scale)) => Ok((pack_u64_small::<$n>(neg, mag), scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @combine wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {
    combine_b32::<$n>(
      row_op!(@is_signed $sign),
      ($a, $as),
      ($b, $bs),
      $sub,
      $digits,
      &$max_mag,
    )
  };
  (
    @combine wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $sub:expr, $digits:expr, $max_mag:expr
  ) => {
    combine_b64::<$n>(
      row_op!(@is_signed $sign),
      ($a, $as),
      ($b, $bs),
      $sub,
      $digits,
      &$max_mag,
    )
  };
  (@try_neg signed, $pointer:ident, $int:ident, $limb:ident, $mod:ident, $n:literal, $self:ident) => {{
    let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&$self.coefficient);
    Ok(Self::from_valid_parts(
      <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(int::signed::$mod::neg(limbs)),
      $self.scale,
    ))
  }};
  (@try_neg unsigned, $pointer:ident, $int:ident, $limb:ident, $mod:ident, $n:literal, $self:ident) => {{
    let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&$self.coefficient);
    if int::unsigned::$mod::is_zero(limbs) {
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(*limbs),
        $self.scale,
      ))
    } else {
      Err(DynamicDecimalError::Negative)
    }
  }};
  (@abs signed, $pointer:ident, $int:ident, $limb:ident, $mod:ident, $n:literal, $self:ident) => {{
    let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&$self.coefficient);
    let out = if int::signed::$mod::is_negative(limbs) {
      int::signed::$mod::unsigned_abs(limbs)
    } else {
      *limbs
    };
    Self::from_valid_parts(
      <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
      $self.scale,
    )
  }};
  (@abs unsigned, $pointer:ident, $int:ident, $limb:ident, $_mod:ident, $n:literal, $self:ident) => {{
    let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&$self.coefficient);
    Self::from_valid_parts(
      <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(*limbs),
      $self.scale,
    )
  }};
}

dynamic_rows!(@natives impl_native_add);
dynamic_array_shapes!(impl_array_add);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_add, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_add, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_add,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_add,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
