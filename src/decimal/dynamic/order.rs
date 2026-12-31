//! Exact numeric equality, ordering, reference extrema, and value-based hashing for
//! [`DynamicDecimal`].

use core::{
  cmp::Ordering,
  hash::{Hash, Hasher},
};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::U0;

use super::{
  DynamicDecimal,
  digits::{divisible_by_5_b32, divisible_by_5_b64, room_to_min, strip_b32, strip_b64, strip_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{load_small_u32, load_small_u64},
};
use crate::{Int, Uint, int, layout::Layout, width::FillsRepr};

/// Reverses an [`Ordering`] in `const` contexts without calling a trait method.
#[inline]
const fn reverse_ordering(ord: Ordering) -> Ordering {
  match ord {
    Ordering::Less => Ordering::Greater,
    Ordering::Equal => Ordering::Equal,
    Ordering::Greater => Ordering::Less,
  }
}

/// Compares two `u128` integers in `const` contexts.
#[inline]
const fn cmp_raw_u128(a: u128, b: u128) -> Ordering {
  if a < b {
    Ordering::Less
  } else if a > b {
    Ordering::Greater
  } else {
    Ordering::Equal
  }
}

/// Compares two nonzero `u128` magnitudes at distinct scales (`a_scale != b_scale`) in the same
/// width without widening.
#[inline]
const fn cmp_mag_u128(
  a_mag: u128,
  a_scale: i32,
  b_mag: u128,
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  if a_scale < b_scale {
    let gap = (b_scale as i64 - a_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Greater;
    }
    match int::u128::checked_mul_pow10(a_mag, gap as u32) {
      Some(scaled_a) => cmp_raw_u128(scaled_a, b_mag),
      None => Ordering::Greater,
    }
  } else {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Less;
    }
    match int::u128::checked_mul_pow10(b_mag, gap as u32) {
      Some(scaled_b) => cmp_raw_u128(a_mag, scaled_b),
      None => Ordering::Less,
    }
  }
}

/// Compares two `u128`-backed dynamic decimals by numeric value.
#[inline]
const fn cmp_u128(
  a_neg: bool,
  a_mag: u128,
  a_scale: i32,
  b_neg: bool,
  b_mag: u128,
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  let a_zero = a_mag == 0;
  let b_zero = b_mag == 0;
  let a_neg = !a_zero && a_neg;
  let b_neg = !b_zero && b_neg;
  if a_zero && b_zero {
    return Ordering::Equal;
  }
  if a_zero {
    return if b_neg {
      Ordering::Greater
    } else {
      Ordering::Less
    };
  }
  if b_zero {
    return if a_neg {
      Ordering::Less
    } else {
      Ordering::Greater
    };
  }
  if a_neg != b_neg {
    return if a_neg {
      Ordering::Less
    } else {
      Ordering::Greater
    };
  }
  let mag_ord = if a_scale == b_scale {
    cmp_raw_u128(a_mag, b_mag)
  } else {
    cmp_mag_u128(a_mag, a_scale, b_mag, b_scale, max_digits)
  };
  if a_neg {
    reverse_ordering(mag_ord)
  } else {
    mag_ord
  }
}

macro_rules! impl_wide_order_kernels {
  ($limb:ident, $mod:ident, $cmp_mag:ident, $cmp:ident) => {
    /// Compares two nonzero limb magnitudes at distinct scales (`a_scale != b_scale`) in `N`
    /// limbs without widening.
    #[inline]
    const fn $cmp_mag<const N: usize>(
      a_mag: &[$limb; N],
      a_scale: i32,
      b_mag: &[$limb; N],
      b_scale: i32,
      max_digits: u32,
    ) -> Ordering {
      if a_scale < b_scale {
        let gap = (b_scale as i64 - a_scale as i64) as u64;
        if gap >= max_digits as u64 {
          return Ordering::Greater;
        }
        match int::unsigned::$mod::checked_mul_pow10(a_mag, gap as u32) {
          Some(scaled_a) => int::unsigned::$mod::cmp(&scaled_a, b_mag),
          None => Ordering::Greater,
        }
      } else {
        let gap = (a_scale as i64 - b_scale as i64) as u64;
        if gap >= max_digits as u64 {
          return Ordering::Less;
        }
        match int::unsigned::$mod::checked_mul_pow10(b_mag, gap as u32) {
          Some(scaled_b) => int::unsigned::$mod::cmp(a_mag, &scaled_b),
          None => Ordering::Less,
        }
      }
    }

    /// Compares two wide limb dynamic decimals by numeric value.
    #[inline]
    const fn $cmp<const N: usize>(
      signed: bool,
      a: &[$limb; N],
      a_scale: i32,
      b: &[$limb; N],
      b_scale: i32,
      max_digits: u32,
    ) -> Ordering {
      if a_scale == b_scale {
        return if signed {
          int::signed::$mod::cmp(a, b)
        } else {
          int::unsigned::$mod::cmp(a, b)
        };
      }
      let a_zero = int::unsigned::$mod::is_zero(a);
      let b_zero = int::unsigned::$mod::is_zero(b);
      let a_neg = signed && !a_zero && int::signed::$mod::is_negative(a);
      let b_neg = signed && !b_zero && int::signed::$mod::is_negative(b);
      if a_zero && b_zero {
        return Ordering::Equal;
      }
      if a_zero {
        return if b_neg {
          Ordering::Greater
        } else {
          Ordering::Less
        };
      }
      if b_zero {
        return if a_neg {
          Ordering::Less
        } else {
          Ordering::Greater
        };
      }
      if a_neg != b_neg {
        return if a_neg {
          Ordering::Less
        } else {
          Ordering::Greater
        };
      }
      let mag_ord = if a_neg {
        let a_mag = int::signed::$mod::unsigned_abs(a);
        let b_mag = int::signed::$mod::unsigned_abs(b);
        $cmp_mag(&a_mag, a_scale, &b_mag, b_scale, max_digits)
      } else {
        $cmp_mag(a, a_scale, b, b_scale, max_digits)
      };
      if a_neg {
        reverse_ordering(mag_ord)
      } else {
        mag_ord
      }
    }
  };
}

impl_wide_order_kernels!(u32, b32, cmp_mag_b32, cmp_b32);
impl_wide_order_kernels!(u64, b64, cmp_mag_b64, cmp_b64);

/// Feeds the canonical zero tag to `state`.
#[inline]
pub(crate) fn hash_zero<H: Hasher>(state: &mut H) {
  0_u8.hash(state);
}

/// Feeds a canonical nonzero key: distinct sign tag, normalized scale, word count, and used
/// unsigned `u64` words least-significant first.
#[inline]
pub(crate) fn hash_nonzero_words<H: Hasher>(
  negative: bool,
  norm_scale: i32,
  words: &[u64],
  state: &mut H,
) {
  let tag = if negative { 2_u8 } else { 1_u8 };
  tag.hash(state);
  norm_scale.hash(state);
  words.len().hash(state);
  for &word in words {
    word.hash(state);
  }
}

/// Hashes a `u128`-backed dynamic decimal by canonical numeric key.
#[inline]
fn hash_key_u128<H: Hasher>(negative: bool, mag: u128, scale: i32, state: &mut H) {
  if mag == 0 {
    hash_zero(state);
    return;
  }
  let (norm_mag, dropped) = strip_u128(mag, room_to_min(scale));
  let norm_scale = (scale as i64 - dropped as i64) as i32;
  let lo = norm_mag as u64;
  let hi = (norm_mag >> 64) as u64;
  if hi == 0 {
    hash_nonzero_words(negative, norm_scale, &[lo], state);
  } else {
    hash_nonzero_words(negative, norm_scale, &[lo, hi], state);
  }
}

