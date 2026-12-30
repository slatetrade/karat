//! Exact, shortest, and single-rounded binary floating-point conversions for [`DynamicDecimal`].

pub(super) mod out;

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  round::{increment_b32, increment_b64, increment_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    finish_b32, finish_b64, finish_u128, pack_b32, pack_b64, pack_u32_small, pack_u64_small,
  },
  words::{unpack_words_b32, unpack_words_b64},
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::FromLimbs;
use crate::{
  BinaryFloat, Int, RoundingMode, Uint,
  float::dynamic::{
    BinaryDigits, exact_scale, finite_parts, finite_parts_f64, read_binary_digits, shortest_parts,
    shortest_parts_f64,
  },
  int::{self, float::FloatParts},
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Finishes a `u128`-backed binary float import from streamed decimal digits.
const fn finish_binary_u128(
  bd: BinaryDigits,
  buf: &[u8],
  scale: i32,
  mode: Option<RoundingMode>,
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let mut mag = if bd.written == 0 {
    0_u128
  } else {
    int::u128::push_digits(0, buf, 0, bd.written)
  };
  let trailing = bd.total_digits - bd.written;
  if trailing > 0 && mag != 0 {
    mag = match int::u128::checked_mul_pow10(mag, trailing as u32) {
      Some(scaled) => scaled,
      None => return Err(DynamicDecimalError::OutOfRange),
    };
  }
  match mode {
    None => {
      if bd.lost {
        return Err(DynamicDecimalError::Inexact);
      }
      finish_u128(bd.negative, mag, scale as i64, signed, max_mag)
    }
    Some(rounding_mode) => increment_u128(
      bd.negative,
      (mag, bd.lost, bd.half),
      rounding_mode,
      signed,
      max_mag,
      scale as i64,
    ),
  }
}

/// Finishes a wide `u32` limb-array binary float import from streamed decimal digits.
const fn finish_binary_b32<const N: usize>(
  bd: BinaryDigits,
  buf: &[u8],
  scale: i32,
  mode: Option<RoundingMode>,
  signed: bool,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let mut mag = if bd.written == 0 {
    [0_u32; N]
  } else {
    int::unsigned::b32::push_digits(&[0_u32; N], buf, 0, bd.written)
  };
  let trailing = bd.total_digits - bd.written;
  if trailing > 0 && !int::unsigned::b32::is_zero(&mag) {
    mag = match int::unsigned::b32::checked_mul_pow10(&mag, trailing as u32) {
      Some(scaled) => scaled,
      None => return Err(DynamicDecimalError::OutOfRange),
    };
  }
  match mode {
    None => {
      if bd.lost {
        return Err(DynamicDecimalError::Inexact);
      }
      match finish_b32(bd.negative, &mag, scale as i64, signed, max_mag) {
        Ok((neg, checked_scale)) => Ok((pack_b32(neg, &mag), checked_scale)),
        Err(err) => Err(err),
      }
    }
    Some(rounding_mode) => increment_b32(
      bd.negative,
      (mag, bd.lost, bd.half),
      rounding_mode,
      signed,
      max_mag,
      scale as i64,
    ),
  }
}

/// Finishes a wide `u64` limb-array binary float import from streamed decimal digits.
const fn finish_binary_b64<const N: usize>(
  bd: BinaryDigits,
  buf: &[u8],
  scale: i32,
  mode: Option<RoundingMode>,
  signed: bool,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let mut mag = if bd.written == 0 {
    [0_u64; N]
  } else {
    int::unsigned::b64::push_digits(&[0_u64; N], buf, 0, bd.written)
  };
  let trailing = bd.total_digits - bd.written;
  if trailing > 0 && !int::unsigned::b64::is_zero(&mag) {
    mag = match int::unsigned::b64::checked_mul_pow10(&mag, trailing as u32) {
      Some(scaled) => scaled,
      None => return Err(DynamicDecimalError::OutOfRange),
    };
  }
  match mode {
    None => {
      if bd.lost {
        return Err(DynamicDecimalError::Inexact);
      }
      match finish_b64(bd.negative, &mag, scale as i64, signed, max_mag) {
        Ok((neg, checked_scale)) => Ok((pack_b64(neg, &mag), checked_scale)),
        Err(err) => Err(err),
      }
    }
    Some(rounding_mode) => increment_b64(
      bd.negative,
      (mag, bd.lost, bd.half),
      rounding_mode,
      signed,
      max_mag,
      scale as i64,
    ),
  }
}

/// Converts finite `parts` into a validated `u128`-backed pair, either exact (`mode == None`) or
/// rounded once to `scale` (`mode == Some(m)`).
const fn read_float_u128(
  parts: FloatParts<u128>,
  scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
  signed: bool,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  if parts.significand == 0 {
    return Ok((false, 0, scale));
  }
  let mut buf = [0_u8; 39];
  let bd = match read_binary_digits(parts, scale, max_digits, signed, &mut buf) {
    Ok(bd) => bd,
    Err(err) => return Err(err),
  };
  finish_binary_u128(bd, &buf, scale, mode, signed, max_mag)
}

/// Wide digit scratch buffer capacity covering up to 308 decimal digits.
const CAP: usize = 308;

/// Converts finite `parts` into a validated wide `u32` limb-array pair, either exact or rounded.
const fn read_float_b32<const N: usize>(
  parts: FloatParts<u128>,
  scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
  signed: bool,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  if parts.significand == 0 {
    return Ok(([0_u32; N], scale));
  }
  let mut buf = [0_u8; CAP];
  let bd = match read_binary_digits(parts, scale, max_digits, signed, &mut buf) {
    Ok(bd) => bd,
    Err(err) => return Err(err),
  };
  finish_binary_b32(bd, &buf, scale, mode, signed, max_mag)
}

/// Converts finite `parts` into a validated wide `u64` limb-array pair, either exact or rounded.
const fn read_float_b64<const N: usize>(
  parts: FloatParts<u128>,
  scale: i32,
  mode: Option<RoundingMode>,
  max_digits: u32,
  signed: bool,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  if parts.significand == 0 {
    return Ok(([0_u64; N], scale));
  }
  let mut buf = [0_u8; CAP];
  let bd = match read_binary_digits(parts, scale, max_digits, signed, &mut buf) {
    Ok(bd) => bd,
    Err(err) => return Err(err),
  };
  finish_binary_b64(bd, &buf, scale, mode, signed, max_mag)
}

/// Imports a shortest `(negative, digits, scale)` tuple into a validated wide `u32` limb array.
#[inline]
const fn shortest_b32<const N: usize>(
  negative: bool,
  digits: u128,
  scale: i32,
  signed: bool,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let words = [digits as u64, (digits >> 64) as u64];
  unpack_words_b32(negative, &words, scale, signed, max_mag)
}

/// Imports a shortest `(negative, digits, scale)` tuple into a validated wide `u64` limb array.
#[inline]
const fn shortest_b64<const N: usize>(
  negative: bool,
  digits: u128,
  scale: i32,
  signed: bool,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let words = [digits as u64, (digits >> 64) as u64];
  unpack_words_b64(negative, &words, scale, signed, max_mag)
}

macro_rules! impl_native_float {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts a finite [`BinaryFloat`] to its exact decimal value at the smallest nonnegative
      /// scale that represents its binary bits without rounding.
      ///
      /// Either zero maps to `0` at scale `0`.
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::NotFinite`] if `x` is NaN, infinite, or an unsupported
      ///   [`X87`](crate::X87) encoding.
      /// - [`DynamicDecimalError::Negative`] if `x` is strictly negative and `Self` is unsigned.
      /// - [`DynamicDecimalError::OutOfRange`] if the exact coefficient exceeds `10^DIGITS - 1`.
      #[inline]
      pub fn from_float_exact<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
        let parts = finite_parts(x)?;
        let scale = if parts.significand == 0 {
          0
        } else {
          exact_scale(parts)
        };
        let (_neg, mag, checked_scale) =
          read_float_u128(parts, scale, None, Self::DIGITS, Self::SIGNED, Self::MAX_MAG)?;
        Ok(Self::from_valid_parts(
          impl_native_float!(@pack $sign $repr, _neg, mag),
          checked_scale,
        ))
      }

      /// Converts a finite [`BinaryFloat`] to the shortest decimal that uniquely identifies it in
      /// its own format, without rounding or padding.
      ///
      /// Either zero maps to `0` at scale `0`. Negative scales are preserved (for example,
      /// `1000.0_f64` becomes `1 @ -3`).
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::NotFinite`] if `x` is NaN, infinite, or an unsupported
      ///   [`X87`](crate::X87) encoding.
      /// - [`DynamicDecimalError::Negative`] if `x` is strictly negative and `Self` is unsigned.
      /// - [`DynamicDecimalError::OutOfRange`] if the shortest decimal digits exceed `DIGITS`.
      #[inline]
      pub fn from_float_shortest<B: BinaryFloat>(x: B) -> Result<Self, DynamicDecimalError> {
        let (neg, digits, scale) = shortest_parts(x)?;
        let (_neg, mag, checked_scale) =
          finish_u128(neg, digits, scale as i64, Self::SIGNED, Self::MAX_MAG)?;
        Ok(Self::from_valid_parts(
          impl_native_float!(@pack $sign $repr, _neg, mag),
          checked_scale,
        ))
      }

      /// Rounds the exact binary value of a finite [`BinaryFloat`] once to `scale` under `mode`.
      ///
      /// Either zero maps to positive `0` at `scale`.
      ///
      /// # Errors
      ///
      /// - [`DynamicDecimalError::NotFinite`] if `x` is NaN, infinite, or an unsupported
      ///   [`X87`](crate::X87) encoding.
      /// - [`DynamicDecimalError::Negative`] if the rounded value is strictly negative and `Self`
      ///   is unsigned.
      /// - [`DynamicDecimalError::OutOfRange`] if the rounded coefficient exceeds `10^DIGITS - 1`.
      #[inline]
      pub fn round_from_float<B: BinaryFloat>(
        x: B,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let parts = finite_parts(x)?;
        let (_neg, mag, checked_scale) = read_float_u128(
          parts,
          scale,
          Some(mode),
          Self::DIGITS,
          Self::SIGNED,
          Self::MAX_MAG,
        )?;
        Ok(Self::from_valid_parts(
          impl_native_float!(@pack $sign $repr, _neg, mag),
          checked_scale,
        ))
      }

      /// `const` counterpart of [`from_float_exact`](Self::from_float_exact) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub const fn from_f64_exact(x: f64) -> Result<Self, DynamicDecimalError> {
        let parts = match finite_parts_f64(x) {
          Ok(parts) => parts,
          Err(err) => return Err(err),
        };
        let scale = if parts.significand == 0 {
          0
        } else {
          exact_scale(parts)
        };
        match read_float_u128(parts, scale, None, Self::DIGITS, Self::SIGNED, Self::MAX_MAG) {
          Ok((_neg, mag, checked_scale)) => Ok(Self::from_valid_parts(
            impl_native_float!(@pack $sign $repr, _neg, mag),
            checked_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// `const` counterpart of [`from_float_shortest`](Self::from_float_shortest) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub const fn from_f64_shortest(x: f64) -> Result<Self, DynamicDecimalError> {
        let (neg, digits, scale) = match shortest_parts_f64(x) {
          Ok(parts) => parts,
          Err(err) => return Err(err),
        };
        match finish_u128(neg, digits, scale as i64, Self::SIGNED, Self::MAX_MAG) {
          Ok((_neg, mag, checked_scale)) => Ok(Self::from_valid_parts(
            impl_native_float!(@pack $sign $repr, _neg, mag),
            checked_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// `const` counterpart of [`round_from_float`](Self::round_from_float) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub const fn round_from_f64(
        x: f64,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let parts = match finite_parts_f64(x) {
          Ok(parts) => parts,
          Err(err) => return Err(err),
        };
        match read_float_u128(
          parts,
          scale,
          Some(mode),
          Self::DIGITS,
          Self::SIGNED,
          Self::MAX_MAG,
        ) {
          Ok((_neg, mag, checked_scale)) => Ok(Self::from_valid_parts(
            impl_native_float!(@pack $sign $repr, _neg, mag),
            checked_scale,
          )),
          Err(err) => Err(err),
        }
      }
    }
  )+};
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

macro_rules! impl_fixed_float {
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
      /// Converts a finite [`BinaryFloat`] to its exact decimal value at the smallest nonnegative
      /// scale that represents its binary bits without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub fn from_float_exact<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
        let parts = finite_parts(x)?;
        let scale = if parts.significand == 0 {
          0
        } else {
          exact_scale(parts)
        };
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) = read_float_u128(
            parts,
            scale,
            None,
            Self::DIGITS,
            Self::SIGNED,
            Self::MAX_SMALL,
          )?;
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          impl_fixed_float!(
            @read_wide $mod, parts, scale, None, Self::DIGITS, Self::SIGNED, &Self::MAX_WIDE
          )?
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }

      /// Converts a finite [`BinaryFloat`] to the shortest decimal that uniquely identifies it in
      /// its own format, without rounding or padding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub fn from_float_shortest<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
        let (neg, digits, scale) = shortest_parts(x)?;
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) =
            finish_u128(neg, digits, scale as i64, Self::SIGNED, Self::MAX_SMALL)?;
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          impl_fixed_float!(
            @shortest_wide $mod, neg, digits, scale, Self::SIGNED, &Self::MAX_WIDE
          )?
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }

      /// Rounds the exact binary value of a finite [`BinaryFloat`] once to `scale` under `mode`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub fn round_from_float<F: BinaryFloat>(
        x: F,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let parts = finite_parts(x)?;
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) = read_float_u128(
            parts,
            scale,
            Some(mode),
            Self::DIGITS,
            Self::SIGNED,
            Self::MAX_SMALL,
          )?;
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          impl_fixed_float!(
            @read_wide $mod, parts, scale, Some(mode), Self::DIGITS, Self::SIGNED, &Self::MAX_WIDE
          )?
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }

      /// `const` counterpart of [`from_float_exact`](Self::from_float_exact) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn from_f64_exact(x: f64) -> Result<Self, DynamicDecimalError> {
        let parts = row_op!(@try [$($c)*], finite_parts_f64(x));
        let scale = if parts.significand == 0 {
          0
        } else {
          exact_scale(parts)
        };
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) = row_op!(
            @try [$($c)*],
            read_float_u128(parts, scale, None, Self::DIGITS, Self::SIGNED, Self::MAX_SMALL)
          );
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_float!(
              @read_wide $mod, parts, scale, None, Self::DIGITS, Self::SIGNED, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }

      /// `const` counterpart of [`from_float_shortest`](Self::from_float_shortest) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn from_f64_shortest(x: f64) -> Result<Self, DynamicDecimalError> {
        let (neg, digits, scale) = row_op!(@try [$($c)*], shortest_parts_f64(x));
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) = row_op!(
            @try [$($c)*],
            finish_u128(neg, digits, scale as i64, Self::SIGNED, Self::MAX_SMALL)
          );
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_float!(
              @shortest_wide $mod, neg, digits, scale, Self::SIGNED, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }

      /// `const` counterpart of [`round_from_float`](Self::round_from_float) for `f64`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
      /// [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub $($c)* fn round_from_f64(
        x: f64,
        scale: i32,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let parts = row_op!(@try [$($c)*], finite_parts_f64(x));
        let (limbs, checked_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag, checked_scale) = row_op!(
            @try [$($c)*],
            read_float_u128(
              parts,
              scale,
              Some(mode),
              Self::DIGITS,
              Self::SIGNED,
              Self::MAX_SMALL,
            )
          );
          (impl_fixed_float!(@pack_small $limb, neg, mag), checked_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_float!(
              @read_wide $mod, parts, scale, Some(mode), Self::DIGITS, Self::SIGNED, &Self::MAX_WIDE
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), checked_scale))
      }
    }
  };
  (@pack_small u32, $neg:expr, $mag:expr) => {
    pack_u32_small::<N>($neg, $mag)
  };
  (@pack_small u64, $neg:expr, $mag:expr) => {
    pack_u64_small::<N>($neg, $mag)
  };
  (@read_wide b32, $parts:expr, $scale:expr, $mode:expr, $digits:expr, $signed:expr, $max:expr) => {
    read_float_b32::<N>($parts, $scale, $mode, $digits, $signed, $max)
  };
  (@read_wide b64, $parts:expr, $scale:expr, $mode:expr, $digits:expr, $signed:expr, $max:expr) => {
    read_float_b64::<N>($parts, $scale, $mode, $digits, $signed, $max)
  };
  (@shortest_wide b32, $neg:expr, $digits:expr, $scale:expr, $signed:expr, $max:expr) => {
    shortest_b32::<N>($neg, $digits, $scale, $signed, $max)
  };
  (@shortest_wide b64, $neg:expr, $digits:expr, $scale:expr, $signed:expr, $max:expr) => {
    shortest_b64::<N>($neg, $digits, $scale, $signed, $max)
  };
}

macro_rules! impl_array_float {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_float!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_float {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_float!(@row $pointer, [$cfg], $bound, $sign, $int, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $limb:ident, $tier:ident,
    $n:literal, $_cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_float!(@body $pointer, $sign, $int, $limb, $tier, $n);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $limb:ident, $tier:ident,
    $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_float!(@body $pointer, $sign, $int, $limb, $tier, $n);
    }
  };
  (@body $pointer:ident, $sign:ident, $int:ident, $limb:ident, $tier:ident, $n:literal) => {
    /// Converts a finite [`BinaryFloat`] to its exact decimal value, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn from_float_exact<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
      let parts = finite_parts(x)?;
      let scale = if parts.significand == 0 {
        0
      } else {
        exact_scale(parts)
      };
      let (limbs, checked_scale) = impl_heap_float!(
        @read $tier, $sign, $limb, $n, parts, scale, None, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
        checked_scale,
      ))
    }

    /// Converts a finite [`BinaryFloat`] to its shortest decimal representation, allocating only
    /// on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn from_float_shortest<F: BinaryFloat>(x: F) -> Result<Self, DynamicDecimalError> {
      let (neg, digits, scale) = shortest_parts(x)?;
      let (limbs, checked_scale) = impl_heap_float!(
        @shortest $tier, $sign, $limb, $n, neg, digits, scale, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
        checked_scale,
      ))
    }

    /// Rounds the exact binary value of a finite [`BinaryFloat`] once to `scale` under `mode`,
    /// allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn round_from_float<F: BinaryFloat>(
      x: F,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      let parts = finite_parts(x)?;
      let (limbs, checked_scale) = impl_heap_float!(
        @read $tier, $sign, $limb, $n, parts, scale, Some(mode), Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
        checked_scale,
      ))
    }

    /// Converts a finite `f64` to its exact decimal value, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn from_f64_exact(x: f64) -> Result<Self, DynamicDecimalError> {
      Self::from_float_exact(x)
    }

    /// Converts a finite `f64` to its shortest decimal representation, allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn from_f64_shortest(x: f64) -> Result<Self, DynamicDecimalError> {
      Self::from_float_shortest(x)
    }

    /// Rounds the exact binary value of a finite `f64` once to `scale` under `mode`, allocating
    /// only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::NotFinite`], [`DynamicDecimalError::Negative`], or
    /// [`DynamicDecimalError::OutOfRange`] without allocating.
    #[inline]
    pub fn round_from_f64(
      x: f64,
      scale: i32,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      Self::round_from_float(x, scale, mode)
    }
  };
  (
    @read small, $sign:ident, u32, $n:literal,
    $parts:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    match read_float_u128($parts, $scale, $mode, $digits, row_op!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u32_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @read small, $sign:ident, u64, $n:literal,
    $parts:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    match read_float_u128($parts, $scale, $mode, $digits, row_op!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u64_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @read wide, $sign:ident, u32, $n:literal,
    $parts:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    read_float_b32::<$n>($parts, $scale, $mode, $digits, row_op!(@is_signed $sign), &$max_mag)
  };
  (
    @read wide, $sign:ident, u64, $n:literal,
    $parts:expr, $scale:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    read_float_b64::<$n>($parts, $scale, $mode, $digits, row_op!(@is_signed $sign), &$max_mag)
  };
  (
    @shortest small, $sign:ident, u32, $n:literal, $neg:expr, $digits:expr, $scale:expr, $max_mag:expr
  ) => {
    match finish_u128($neg, $digits, $scale as i64, row_op!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u32_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @shortest small, $sign:ident, u64, $n:literal, $neg:expr, $digits:expr, $scale:expr, $max_mag:expr
  ) => {
    match finish_u128($neg, $digits, $scale as i64, row_op!(@is_signed $sign), $max_mag) {
      Ok((neg, mag, checked_scale)) => Ok((pack_u64_small::<$n>(neg, mag), checked_scale)),
      Err(err) => Err(err),
    }
  };
  (
    @shortest wide, $sign:ident, u32, $n:literal, $neg:expr, $digits:expr, $scale:expr, $max_mag:expr
  ) => {
    shortest_b32::<$n>($neg, $digits, $scale, row_op!(@is_signed $sign), &$max_mag)
  };
  (
    @shortest wide, $sign:ident, u64, $n:literal, $neg:expr, $digits:expr, $scale:expr, $max_mag:expr
  ) => {
    shortest_b64::<$n>($neg, $digits, $scale, row_op!(@is_signed $sign), &$max_mag)
  };
}

dynamic_rows!(@natives impl_native_float);
dynamic_array_shapes!(impl_array_float);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_float, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_float, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_float,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_float,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
