//! Exact unsigned little-endian `u64` magnitude word import and export for [`DynamicDecimal`].

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  rows::dynamic_rows,
  storage::{
    finish_b32, finish_b64, finish_u128, load_signed_u32_small, load_signed_u64_small,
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

/// Returns the minimal prefix length of `magnitude` with all trailing zero words trimmed.
#[inline]
pub(super) const fn trimmed_word_len(magnitude: &[u64]) -> usize {
  let mut used = magnitude.len();
  while used > 0 && magnitude[used - 1] == 0 {
    used -= 1;
  }
  used
}

/// Unpacks `(negative, magnitude, scale)` into a validated `u128` magnitude and sign.
#[inline]
pub(super) const fn unpack_words_u128(
  negative: bool,
  magnitude: &[u64],
  scale: i32,
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let used = trimmed_word_len(magnitude);
  if used == 0 {
    return Ok((false, 0, scale));
  }
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if used > 2 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let lo = magnitude[0] as u128;
  let hi = if used == 2 {
    (magnitude[1] as u128) << 64
  } else {
    0
  };
  finish_u128(negative, lo | hi, scale as i64, signed, max_mag)
}

/// Unpacks `(negative, magnitude, scale)` into validated signed or unsigned `u32` limbs.
pub(super) const fn unpack_words_b32<const N: usize>(
  negative: bool,
  magnitude: &[u64],
  scale: i32,
  signed: bool,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let used = trimmed_word_len(magnitude);
  if used == 0 {
    return Ok(([0; N], scale));
  }
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  let max_words = N.div_ceil(2);
  if used > max_words {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut limbs = [0_u32; N];
  let mut i = 0;
  while i < used {
    let w = magnitude[i];
    limbs[2 * i] = w as u32;
    if 2 * i + 1 < N {
      limbs[2 * i + 1] = (w >> 32) as u32;
    } else if (w >> 32) != 0 {
      return Err(DynamicDecimalError::OutOfRange);
    }
    i += 1;
  }
  match finish_b32(negative, &limbs, scale as i64, signed, max_mag) {
    Ok((neg, checked_scale)) => Ok((pack_b32(neg, &limbs), checked_scale)),
    Err(err) => Err(err),
  }
}

/// Unpacks `(negative, magnitude, scale)` into validated signed or unsigned `u64` limbs.
pub(super) const fn unpack_words_b64<const N: usize>(
  negative: bool,
  magnitude: &[u64],
  scale: i32,
  signed: bool,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let used = trimmed_word_len(magnitude);
  if used == 0 {
    return Ok(([0; N], scale));
  }
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if used > N {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut limbs = [0_u64; N];
  let mut i = 0;
  while i < used {
    limbs[i] = magnitude[i];
    i += 1;
  }
  match finish_b64(negative, &limbs, scale as i64, signed, max_mag) {
    Ok((neg, checked_scale)) => Ok((pack_b64(neg, &limbs), checked_scale)),
    Err(err) => Err(err),
  }
}

/// Returns the minimal number of little-endian `u64` words required to hold `mag`.
#[inline]
pub(super) const fn mag_len_u128(mag: u128) -> usize {
  if mag == 0 {
    0
  } else if (mag >> 64) == 0 {
    1
  } else {
    2
  }
}

/// Copies the minimal little-endian `u64` words of `mag` into `words`, leaving `words` untouched
/// if it is too short.
#[inline]
pub(super) const fn copy_mag_u128(
  mag: u128,
  words: &mut [u64],
) -> Result<usize, DynamicDecimalError> {
  let len = mag_len_u128(mag);
  if words.len() < len {
    return Err(DynamicDecimalError::BufferTooSmall);
  }
  if len >= 1 {
    words[0] = mag as u64;
  }
  if len == 2 {
    words[1] = (mag >> 64) as u64;
  }
  Ok(len)
}

/// Extracts `(negative, unsigned_magnitude)` from a `u32` limb array.
#[inline]
pub(super) const fn unsigned_mag_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
) -> (bool, [u32; N]) {
  if signed && int::signed::b32::is_negative(limbs) {
    (true, int::signed::b32::unsigned_abs(limbs))
  } else {
    (false, *limbs)
  }
}

/// Extracts `(negative, unsigned_magnitude)` from a `u64` limb array.
#[inline]
pub(super) const fn unsigned_mag_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
) -> (bool, [u64; N]) {
  if signed && int::signed::b64::is_negative(limbs) {
    (true, int::signed::b64::unsigned_abs(limbs))
  } else {
    (false, *limbs)
  }
}

/// Returns the minimal number of `u64` words required to hold the magnitude of `limbs`.
#[inline]
pub(super) const fn mag_len_b32<const N: usize>(signed: bool, limbs: &[u32; N]) -> usize {
  let (_, mag) = unsigned_mag_b32(signed, limbs);
  int::unsigned::b32::significant_limbs(&mag).div_ceil(2)
}

/// Copies the minimal little-endian `u64` words of the magnitude of `limbs` into `words`, leaving
/// `words` untouched if it is too short.
pub(super) const fn copy_mag_b32<const N: usize>(
  signed: bool,
  limbs: &[u32; N],
  words: &mut [u64],
) -> Result<usize, DynamicDecimalError> {
  let (_, mag) = unsigned_mag_b32(signed, limbs);
  let len = int::unsigned::b32::significant_limbs(&mag).div_ceil(2);
  if words.len() < len {
    return Err(DynamicDecimalError::BufferTooSmall);
  }
  let mut i = 0;
  while i < len {
    let lo = mag[2 * i] as u64;
    let hi = if 2 * i + 1 < N {
      (mag[2 * i + 1] as u64) << 32
    } else {
      0
    };
    words[i] = lo | hi;
    i += 1;
  }
  Ok(len)
}

/// Returns the minimal number of `u64` words required to hold the magnitude of `limbs`.
#[inline]
pub(super) const fn mag_len_b64<const N: usize>(signed: bool, limbs: &[u64; N]) -> usize {
  let (_, mag) = unsigned_mag_b64(signed, limbs);
  int::unsigned::b64::significant_limbs(&mag)
}

/// Copies the minimal little-endian `u64` words of the magnitude of `limbs` into `words`, leaving
/// `words` untouched if it is too short.
pub(super) const fn copy_mag_b64<const N: usize>(
  signed: bool,
  limbs: &[u64; N],
  words: &mut [u64],
) -> Result<usize, DynamicDecimalError> {
  let (_, mag) = unsigned_mag_b64(signed, limbs);
  let len = int::unsigned::b64::significant_limbs(&mag);
  if words.len() < len {
    return Err(DynamicDecimalError::BufferTooSmall);
  }
  let mut i = 0;
  while i < len {
    words[i] = mag[i];
    i += 1;
  }
  Ok(len)
}

/// Lends the exact minimal little-endian `u64` magnitude slice of a `u128` value to `f`.
#[inline]
pub(super) fn lend_words_u128<R>(
  negative: bool,
  mag: u128,
  f: impl FnOnce(bool, &[u64]) -> R,
) -> R {
  let mut buf = [0_u64; 2];
  let len = match copy_mag_u128(mag, &mut buf) {
    Ok(n) => n,
    Err(_) => unreachable!(),
  };
  f(if len == 0 { false } else { negative }, &buf[..len])
}

/// Lends the exact minimal little-endian `u64` magnitude slice of a `u32` limb array (at most 16
/// words) to `f`.
#[inline]
pub(super) fn lend_words_b32<const N: usize, R>(
  signed: bool,
  limbs: &[u32; N],
  f: impl FnOnce(bool, &[u64]) -> R,
) -> R {
  let (neg, mag) = unsigned_mag_b32(signed, limbs);
  let len = int::unsigned::b32::significant_limbs(&mag).div_ceil(2);
  let mut buf = [0_u64; 16];
  let mut i = 0;
  while i < len {
    let lo = mag[2 * i] as u64;
    let hi = if 2 * i + 1 < N {
      (mag[2 * i + 1] as u64) << 32
    } else {
      0
    };
    buf[i] = lo | hi;
    i += 1;
  }
  f(if len == 0 { false } else { neg }, &buf[..len])
}

/// Lends the exact minimal little-endian `u64` magnitude slice of a `u64` limb array (at most 16
/// words) to `f`.
#[inline]
pub(super) fn lend_words_b64<const N: usize, R>(
  signed: bool,
  limbs: &[u64; N],
  f: impl FnOnce(bool, &[u64]) -> R,
) -> R {
  let (neg, mag) = unsigned_mag_b64(signed, limbs);
  let len = int::unsigned::b64::significant_limbs(&mag);
  let mut buf = [0_u64; 16];
  let mut i = 0;
  while i < len {
    buf[i] = mag[i];
    i += 1;
  }
  f(if len == 0 { false } else { neg }, &buf[..len])
}

macro_rules! impl_native_words {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Builds a dynamic decimal from a sign flag, unsigned little-endian `u64` magnitude words,
      /// and a decimal `scale`.
      ///
      /// Trailing zero words are ignored, an empty or all-zero slice clears `negative` and yields
      /// zero at `scale`, and unsigned storages reject negative nonzero values before checking
      /// magnitude capacity.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if `negative` is set for a nonzero magnitude on
      /// an unsigned storage, or [`DynamicDecimalError::OutOfRange`] if the magnitude exceeds
      /// `10^DIGITS - 1`.
      #[inline]
      pub const fn from_words_le(
        negative: bool,
        magnitude: &[u64],
        scale: i32,
      ) -> Result<Self, DynamicDecimalError> {
        match unpack_words_u128(negative, magnitude, scale, Self::SIGNED, Self::MAX_MAG) {
          Ok((_neg, mag, checked_scale)) => Ok(Self::from_valid_parts(
            impl_native_words!(@pack $sign $repr, _neg, mag),
            checked_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns the minimal number of little-endian `u64` words needed to hold `|coefficient|`.
      ///
      /// Zero requires `0` words.
      #[must_use]
      #[inline]
      pub const fn magnitude_len(&self) -> usize {
        let (_, mag) = impl_native_words!(@load $sign self.coefficient);
        mag_len_u128(mag)
      }

      /// Copies the minimal little-endian `u64` words of `|coefficient|` into `words`, returning
      /// the number of words written without touching any trailing elements of `words`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::BufferTooSmall`] without modifying `words` if
      /// `words.len() < self.magnitude_len()`.
      #[inline]
      pub const fn copy_magnitude_to(
        &self,
        words: &mut [u64],
      ) -> Result<usize, DynamicDecimalError> {
        let (_, mag) = impl_native_words!(@load $sign self.coefficient);
        copy_mag_u128(mag, words)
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
  (@pack unsigned $repr:ident, $_neg:expr, $mag:expr) => {
    $mag as $repr
  };
}

macro_rules! impl_array_words {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_words!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_array_words!(@body $sign, $int, $bits, $limb, $tier, $n);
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
      impl_array_words!(@body $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (@body $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal) => {
    /// Builds a dynamic decimal from a sign flag, unsigned little-endian `u64` magnitude words,
    /// and a decimal `scale`.
    ///
    /// Trailing zero words are ignored, an empty or all-zero slice clears `negative` and yields
    /// zero at `scale`, and unsigned storages reject negative nonzero values before checking
    /// magnitude capacity.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] if `negative` is set for a nonzero magnitude on
    /// an unsigned storage, or [`DynamicDecimalError::OutOfRange`] if the magnitude exceeds
    /// `10^DIGITS - 1`.
    #[inline]
    pub const fn from_words_le(
      negative: bool,
      magnitude: &[u64],
      scale: i32,
    ) -> Result<Self, DynamicDecimalError> {
      match impl_array_words!(@unpack $tier, $sign, $limb, $n, negative, magnitude, scale, Self::MAX_MAG) {
        Ok((limbs, checked_scale)) => Ok(Self::from_valid_parts(
          $int::<B, [$limb; $n]>::from_limbs(limbs),
          checked_scale,
        )),
        Err(err) => Err(err),
      }
    }

    /// Returns the minimal number of little-endian `u64` words needed to hold `|coefficient|`.
    ///
    /// Zero requires `0` words.
    #[must_use]
    #[inline]
    pub const fn magnitude_len(&self) -> usize {
      impl_array_words!(@mag_len $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs())
    }

    /// Copies the minimal little-endian `u64` words of `|coefficient|` into `words`, returning
    /// the number of words written without touching any trailing elements of `words`.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::BufferTooSmall`] without modifying `words` if
    /// `words.len() < self.magnitude_len()`.
    #[inline]
    pub const fn copy_magnitude_to(
      &self,
      words: &mut [u64],
    ) -> Result<usize, DynamicDecimalError> {
      impl_array_words!(@copy_mag $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs(), words)
    }
  };
  (
    @unpack small, $sign:ident, u32, $n:literal, $neg:expr, $mag:expr, $scale:expr, $max_mag:expr
  ) => {
    match unpack_words_u128($neg, $mag, $scale, impl_array_words!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u32_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @unpack small, $sign:ident, u64, $n:literal, $neg:expr, $mag:expr, $scale:expr, $max_mag:expr
  ) => {
    match unpack_words_u128($neg, $mag, $scale, impl_array_words!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u64_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @unpack wide, $sign:ident, u32, $n:literal, $neg:expr, $mag:expr, $scale:expr, $max_mag:expr
  ) => {
    unpack_words_b32::<$n>($neg, $mag, $scale, impl_array_words!(@is_signed $sign), &$max_mag)
  };
  (
    @unpack wide, $sign:ident, u64, $n:literal, $neg:expr, $mag:expr, $scale:expr, $max_mag:expr
  ) => {
    unpack_words_b64::<$n>($neg, $mag, $scale, impl_array_words!(@is_signed $sign), &$max_mag)
  };
  (@mag_len small, signed, u32, $bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_signed_u32_small($limbs, $bits);
    mag_len_u128(mag)
  }};
  (@mag_len small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_unsigned_u32_small($limbs);
    mag_len_u128(mag)
  }};
  (@mag_len small, signed, u64, $bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_signed_u64_small($limbs, $bits);
    mag_len_u128(mag)
  }};
  (@mag_len small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr) => {{
    let (_, mag) = load_unsigned_u64_small($limbs);
    mag_len_u128(mag)
  }};
  (@mag_len wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr) => {
    mag_len_b32::<$n>(impl_array_words!(@is_signed $sign), $limbs)
  };
  (@mag_len wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr) => {
    mag_len_b64::<$n>(impl_array_words!(@is_signed $sign), $limbs)
  };
  (@copy_mag small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $words:expr) => {{
    let (_, mag) = load_signed_u32_small($limbs, $bits);
    copy_mag_u128(mag, $words)
  }};
  (@copy_mag small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $words:expr) => {{
    let (_, mag) = load_unsigned_u32_small($limbs);
    copy_mag_u128(mag, $words)
  }};
  (@copy_mag small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $words:expr) => {{
    let (_, mag) = load_signed_u64_small($limbs, $bits);
    copy_mag_u128(mag, $words)
  }};
  (@copy_mag small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $words:expr) => {{
    let (_, mag) = load_unsigned_u64_small($limbs);
    copy_mag_u128(mag, $words)
  }};
  (@copy_mag wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $words:expr) => {
    copy_mag_b32::<$n>(impl_array_words!(@is_signed $sign), $limbs, $words)
  };
  (@copy_mag wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $words:expr) => {
    copy_mag_b64::<$n>(impl_array_words!(@is_signed $sign), $limbs, $words)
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
macro_rules! impl_heap_words {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_words!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_words!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_words!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal
  ) => {
    /// Builds a dynamic decimal from a sign flag, unsigned little-endian `u64` magnitude words,
    /// and a decimal `scale`, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn from_words_le(
      negative: bool,
      magnitude: &[u64],
      scale: i32,
    ) -> Result<Self, DynamicDecimalError> {
      let (limbs, checked_scale) = impl_array_words!(
        @unpack $tier, $sign, $limb, $n, negative, magnitude, scale, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
        checked_scale,
      ))
    }

    /// Returns the minimal number of little-endian `u64` words needed to hold `|coefficient|`.
    ///
    /// Zero requires `0` words.
    #[must_use]
    #[inline]
    pub fn magnitude_len(&self) -> usize {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_array_words!(@mag_len $tier, $sign, $limb, $bits, $n, limbs)
    }

    /// Copies the minimal little-endian `u64` words of `|coefficient|` into `words`, returning
    /// the number of words written without touching any trailing elements of `words`.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::BufferTooSmall`] without modifying `words` if
    /// `words.len() < self.magnitude_len()`.
    #[inline]
    pub fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_array_words!(@copy_mag $tier, $sign, $limb, $bits, $n, limbs, words)
    }
  };
}

dynamic_rows!(@natives impl_native_words);
dynamic_rows!(@arrays impl_array_words);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_words, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_words, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_words,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_words,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
