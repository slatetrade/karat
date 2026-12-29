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
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal,
  digits::{divisible_by_5_b32, divisible_by_5_b64, room_to_min, strip_b32, strip_b64, strip_u128},
  rows::dynamic_rows,
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_unsigned_u32_small, load_unsigned_u64_small,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::ArrayInteger;
use crate::{
  Int, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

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

/// Compares two nonzero `u32` limb magnitudes at distinct scales (`a_scale != b_scale`) in `N`
/// limbs without widening.
#[inline]
const fn cmp_mag_b32<const N: usize>(
  a_mag: &[u32; N],
  a_scale: i32,
  b_mag: &[u32; N],
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  if a_scale < b_scale {
    let gap = (b_scale as i64 - a_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Greater;
    }
    match int::unsigned::b32::checked_mul_pow10(a_mag, gap as u32) {
      Some(scaled_a) => int::unsigned::b32::cmp(&scaled_a, b_mag),
      None => Ordering::Greater,
    }
  } else {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Less;
    }
    match int::unsigned::b32::checked_mul_pow10(b_mag, gap as u32) {
      Some(scaled_b) => int::unsigned::b32::cmp(a_mag, &scaled_b),
      None => Ordering::Less,
    }
  }
}

/// Compares two wide `u32` limb dynamic decimals by numeric value.
#[inline]
const fn cmp_b32<const N: usize>(
  signed: bool,
  a: &[u32; N],
  a_scale: i32,
  b: &[u32; N],
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  if a_scale == b_scale {
    return if signed {
      int::signed::b32::cmp(a, b)
    } else {
      int::unsigned::b32::cmp(a, b)
    };
  }
  let a_zero = int::unsigned::b32::is_zero(a);
  let b_zero = int::unsigned::b32::is_zero(b);
  let a_neg = signed && !a_zero && int::signed::b32::is_negative(a);
  let b_neg = signed && !b_zero && int::signed::b32::is_negative(b);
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
    let a_mag = int::signed::b32::unsigned_abs(a);
    let b_mag = int::signed::b32::unsigned_abs(b);
    cmp_mag_b32(&a_mag, a_scale, &b_mag, b_scale, max_digits)
  } else {
    cmp_mag_b32(a, a_scale, b, b_scale, max_digits)
  };
  if a_neg {
    reverse_ordering(mag_ord)
  } else {
    mag_ord
  }
}

/// Compares two nonzero `u64` limb magnitudes at distinct scales (`a_scale != b_scale`) in `N`
/// limbs without widening.
#[inline]
const fn cmp_mag_b64<const N: usize>(
  a_mag: &[u64; N],
  a_scale: i32,
  b_mag: &[u64; N],
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  if a_scale < b_scale {
    let gap = (b_scale as i64 - a_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Greater;
    }
    match int::unsigned::b64::checked_mul_pow10(a_mag, gap as u32) {
      Some(scaled_a) => int::unsigned::b64::cmp(&scaled_a, b_mag),
      None => Ordering::Greater,
    }
  } else {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap >= max_digits as u64 {
      return Ordering::Less;
    }
    match int::unsigned::b64::checked_mul_pow10(b_mag, gap as u32) {
      Some(scaled_b) => int::unsigned::b64::cmp(a_mag, &scaled_b),
      None => Ordering::Less,
    }
  }
}

/// Compares two wide `u64` limb dynamic decimals by numeric value.
#[inline]
const fn cmp_b64<const N: usize>(
  signed: bool,
  a: &[u64; N],
  a_scale: i32,
  b: &[u64; N],
  b_scale: i32,
  max_digits: u32,
) -> Ordering {
  if a_scale == b_scale {
    return if signed {
      int::signed::b64::cmp(a, b)
    } else {
      int::unsigned::b64::cmp(a, b)
    };
  }
  let a_zero = int::unsigned::b64::is_zero(a);
  let b_zero = int::unsigned::b64::is_zero(b);
  let a_neg = signed && !a_zero && int::signed::b64::is_negative(a);
  let b_neg = signed && !b_zero && int::signed::b64::is_negative(b);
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
    let a_mag = int::signed::b64::unsigned_abs(a);
    let b_mag = int::signed::b64::unsigned_abs(b);
    cmp_mag_b64(&a_mag, a_scale, &b_mag, b_scale, max_digits)
  } else {
    cmp_mag_b64(a, a_scale, b, b_scale, max_digits)
  };
  if a_neg {
    reverse_ordering(mag_ord)
  } else {
    mag_ord
  }
}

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

/// Feeds a normalized nonzero `u32` limb magnitude packed as little-endian `u64` words so all
/// storage representations produce identical hash feeds for equal numeric values.
#[inline]
fn hash_nonzero_b32<const N: usize, H: Hasher>(
  negative: bool,
  norm_scale: i32,
  mag: &[u32; N],
  state: &mut H,
) {
  let mut used_u32 = N;
  while used_u32 > 0 && mag[used_u32 - 1] == 0 {
    used_u32 -= 1;
  }
  let word_count = used_u32.div_ceil(2);
  let tag = if negative { 2_u8 } else { 1_u8 };
  tag.hash(state);
  norm_scale.hash(state);
  word_count.hash(state);
  for w in 0..word_count {
    let lo = u64::from(mag[2 * w]);
    let hi = if 2 * w + 1 < used_u32 {
      u64::from(mag[2 * w + 1])
    } else {
      0
    };
    (lo | (hi << 32)).hash(state);
  }
}

/// Hashes a wide `u32` limb dynamic decimal by canonical numeric key without allocating.
#[inline]
fn hash_key_b32<const N: usize, H: Hasher>(
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  state: &mut H,
) {
  if int::unsigned::b32::is_zero(limbs) {
    hash_zero(state);
    return;
  }
  let room = room_to_min(scale);
  if signed && int::signed::b32::is_negative(limbs) {
    let mag = int::signed::b32::unsigned_abs(limbs);
    if room == 0 || (mag[0] & 1) != 0 || !divisible_by_5_b32(&mag) {
      hash_nonzero_b32(true, scale, &mag, state);
    } else {
      let (norm_mag, dropped) = strip_b32(mag, room);
      let norm_scale = (scale as i64 - dropped as i64) as i32;
      hash_nonzero_b32(true, norm_scale, &norm_mag, state);
    }
  } else if room == 0 || (limbs[0] & 1) != 0 || !divisible_by_5_b32(limbs) {
    hash_nonzero_b32(false, scale, limbs, state);
  } else {
    let (norm_mag, dropped) = strip_b32(*limbs, room);
    let norm_scale = (scale as i64 - dropped as i64) as i32;
    hash_nonzero_b32(false, norm_scale, &norm_mag, state);
  }
}

/// Returns the number of significant `u64` limbs in a nonzero magnitude.
#[inline]
fn used_u64_limbs<const N: usize>(mag: &[u64; N]) -> usize {
  let mut used = N;
  while used > 0 && mag[used - 1] == 0 {
    used -= 1;
  }
  used
}

/// Hashes a wide `u64` limb dynamic decimal by canonical numeric key without allocating.
#[inline]
fn hash_key_b64<const N: usize, H: Hasher>(
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  state: &mut H,
) {
  if int::unsigned::b64::is_zero(limbs) {
    hash_zero(state);
    return;
  }
  let room = room_to_min(scale);
  if signed && int::signed::b64::is_negative(limbs) {
    let mag = int::signed::b64::unsigned_abs(limbs);
    if room == 0 || (mag[0] & 1) != 0 || !divisible_by_5_b64(&mag) {
      let used = used_u64_limbs(&mag);
      hash_nonzero_words(true, scale, &mag[..used], state);
    } else {
      let (norm_mag, dropped) = strip_b64(mag, room);
      let norm_scale = (scale as i64 - dropped as i64) as i32;
      let used = used_u64_limbs(&norm_mag);
      hash_nonzero_words(true, norm_scale, &norm_mag[..used], state);
    }
  } else if room == 0 || (limbs[0] & 1) != 0 || !divisible_by_5_b64(limbs) {
    let used = used_u64_limbs(limbs);
    hash_nonzero_words(false, scale, &limbs[..used], state);
  } else {
    let (norm_mag, dropped) = strip_b64(*limbs, room);
    let norm_scale = (scale as i64 - dropped as i64) as i32;
    let used = used_u64_limbs(&norm_mag);
    hash_nonzero_words(false, norm_scale, &norm_mag[..used], state);
  }
}

macro_rules! impl_native_order {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Compares two dynamic decimals by exact numeric value.
      #[must_use]
      #[inline]
      pub const fn compare(&self, rhs: &Self) -> Ordering {
        if self.scale == rhs.scale {
          return if self.coefficient < rhs.coefficient {
            Ordering::Less
          } else if self.coefficient > rhs.coefficient {
            Ordering::Greater
          } else {
            Ordering::Equal
          };
        }
        let (a_neg, a_mag) = impl_native_order!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_order!(@load $sign rhs.coefficient);
        cmp_u128(a_neg, a_mag, self.scale, b_neg, b_mag, rhs.scale, Self::DIGITS)
      }

      /// Returns a reference to the smaller value, choosing `self` when equal.
      #[must_use]
      #[inline]
      pub const fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
        match self.compare(rhs) {
          Ordering::Greater => rhs,
          Ordering::Less | Ordering::Equal => self,
        }
      }

      /// Returns a reference to the larger value, choosing `rhs` when equal.
      #[must_use]
      #[inline]
      pub const fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
        match self.compare(rhs) {
          Ordering::Greater => self,
          Ordering::Less | Ordering::Equal => rhs,
        }
      }
    }

    impl<D> PartialEq for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[inline]
      fn eq(&self, other: &Self) -> bool {
        matches!(self.compare(other), Ordering::Equal)
      }
    }

    impl<D> Eq for DynamicDecimal<D, $repr> where (D, U0): Layout<$repr> {}

    impl<D> PartialOrd for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[inline]
      fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
      }
    }

    impl<D> Ord for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[inline]
      fn cmp(&self, other: &Self) -> Ordering {
        self.compare(other)
      }
    }

    impl<D> Hash for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      #[inline]
      fn hash<H: Hasher>(&self, state: &mut H) {
        let (negative, magnitude) = impl_native_order!(@load $sign self.coefficient);
        hash_key_u128(negative, magnitude, self.scale, state);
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

macro_rules! impl_array_order {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_order!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row layout, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      impl_array_order!(@body $sign, $bits, $limb, $tier, $n);
    }

    impl<D, B> PartialEq for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      #[inline]
      fn eq(&self, other: &Self) -> bool {
        matches!(self.compare(other), Ordering::Equal)
      }
    }

    impl<D, B> Eq for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
    }

    impl<D, B> PartialOrd for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      #[inline]
      fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
      }
    }

    impl<D, B> Ord for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      #[inline]
      fn cmp(&self, other: &Self) -> Ordering {
        self.compare(other)
      }
    }

    impl<D, B> Hash for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      #[inline]
      fn hash<H: Hasher>(&self, state: &mut H) {
        impl_array_order!(
          @hash $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs(), self.scale, state
        );
      }
    }
  };
  (
    @row cap, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_array_order!(@body $sign, $bits, $limb, $tier, $n);
    }

    impl<D, B> PartialEq for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn eq(&self, other: &Self) -> bool {
        matches!(self.compare(other), Ordering::Equal)
      }
    }

    impl<D, B> Eq for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    impl<D, B> PartialOrd for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
      }
    }

    impl<D, B> Ord for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn cmp(&self, other: &Self) -> Ordering {
        self.compare(other)
      }
    }

    impl<D, B> Hash for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn hash<H: Hasher>(&self, state: &mut H) {
        impl_array_order!(
          @hash $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs(), self.scale, state
        );
      }
    }
  };
  (@body $sign:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal) => {
    /// Compares two dynamic decimals by exact numeric value.
    #[must_use]
    #[inline]
    pub const fn compare(&self, rhs: &Self) -> Ordering {
      impl_array_order!(
        @cmp $tier, $sign, $limb, $bits, $n,
        self.coefficient.as_limbs(), self.scale,
        rhs.coefficient.as_limbs(), rhs.scale,
        Self::DIGITS
      )
    }

    /// Returns a reference to the smaller value, choosing `self` when equal.
    #[must_use]
    #[inline]
    pub const fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      match self.compare(rhs) {
        Ordering::Greater => rhs,
        Ordering::Less | Ordering::Equal => self,
      }
    }

    /// Returns a reference to the larger value, choosing `rhs` when equal.
    #[must_use]
    #[inline]
    pub const fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      match self.compare(rhs) {
        Ordering::Greater => self,
        Ordering::Less | Ordering::Equal => rhs,
      }
    }
  };
  (
    @cmp small, signed, u32, $bits:literal, $_n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($lhs, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($rhs, $bits);
    cmp_u128(a_neg, a_mag, $ls, b_neg, b_mag, $rs, $digits)
  }};
  (
    @cmp small, unsigned, u32, $_bits:literal, $_n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($lhs);
    let (b_neg, b_mag) = load_unsigned_u32_small($rhs);
    cmp_u128(a_neg, a_mag, $ls, b_neg, b_mag, $rs, $digits)
  }};
  (
    @cmp small, signed, u64, $bits:literal, $_n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($lhs, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($rhs, $bits);
    cmp_u128(a_neg, a_mag, $ls, b_neg, b_mag, $rs, $digits)
  }};
  (
    @cmp small, unsigned, u64, $_bits:literal, $_n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($lhs);
    let (b_neg, b_mag) = load_unsigned_u64_small($rhs);
    cmp_u128(a_neg, a_mag, $ls, b_neg, b_mag, $rs, $digits)
  }};
  (
    @cmp wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {
    cmp_b32::<$n>(impl_array_order!(@is_signed $sign), $lhs, $ls, $rhs, $rs, $digits)
  };
  (
    @cmp wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $lhs:expr, $ls:expr, $rhs:expr, $rs:expr, $digits:expr
  ) => {
    cmp_b64::<$n>(impl_array_order!(@is_signed $sign), $lhs, $ls, $rhs, $rs, $digits)
  };
  (@hash small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $state:expr) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    hash_key_u128(neg, mag, $scale, $state);
  }};
  (@hash small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr, $state:expr) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    hash_key_u128(neg, mag, $scale, $state);
  }};
  (@hash small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $scale:expr, $state:expr) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    hash_key_u128(neg, mag, $scale, $state);
  }};
  (@hash small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr, $state:expr) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    hash_key_u128(neg, mag, $scale, $state);
  }};
  (@hash wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $state:expr) => {
    hash_key_b32::<$n, _>(impl_array_order!(@is_signed $sign), $limbs, $scale, $state);
  };
  (@hash wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr, $state:expr) => {
    hash_key_b64::<$n, _>(impl_array_order!(@is_signed $sign), $limbs, $scale, $state);
  };
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_order {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_order!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_order!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> PartialEq for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      #[inline]
      fn eq(&self, other: &Self) -> bool {
        matches!(self.compare(other), Ordering::Equal)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Eq for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> PartialOrd for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      #[inline]
      fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Ord for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      #[inline]
      fn cmp(&self, other: &Self) -> Ordering {
        self.compare(other)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Hash for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      #[inline]
      fn hash<H: Hasher>(&self, state: &mut H) {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_order!(@hash $tier, $sign, $limb, $bits, $n, limbs, self.scale, state);
      }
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
      impl_heap_order!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> PartialEq for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn eq(&self, other: &Self) -> bool {
        matches!(self.compare(other), Ordering::Equal)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Eq for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> PartialOrd for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Ord for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn cmp(&self, other: &Self) -> Ordering {
        self.compare(other)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Hash for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      #[inline]
      fn hash<H: Hasher>(&self, state: &mut H) {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_order!(@hash $tier, $sign, $limb, $bits, $n, limbs, self.scale, state);
      }
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Compares two dynamic decimals by exact numeric value without allocating.
    #[must_use]
    #[inline]
    pub fn compare(&self, rhs: &Self) -> Ordering {
      let lhs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let other = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      impl_array_order!(
        @cmp $tier, $sign, $limb, $bits, $n,
        lhs, self.scale,
        other, rhs.scale,
        Self::DIGITS
      )
    }

    /// Returns a reference to the smaller value, choosing `self` when equal, without allocating.
    #[must_use]
    #[inline]
    pub fn min_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      match self.compare(rhs) {
        Ordering::Greater => rhs,
        Ordering::Less | Ordering::Equal => self,
      }
    }

    /// Returns a reference to the larger value, choosing `rhs` when equal, without allocating.
    #[must_use]
    #[inline]
    pub fn max_ref<'a>(&'a self, rhs: &'a Self) -> &'a Self {
      match self.compare(rhs) {
        Ordering::Greater => self,
        Ordering::Less | Ordering::Equal => rhs,
      }
    }
  };
}

dynamic_rows!(@natives impl_native_order);
dynamic_rows!(@arrays impl_array_order);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_order, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_order, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_order,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_order,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
