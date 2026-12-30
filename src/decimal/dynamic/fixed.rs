//! Exact conversions between [`DynamicDecimal`] and fixed-scale [`Decimal`] / [`Scaled`] types.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError, VariableScale,
  digits::count_digits_b64,
  round::cut_b64,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_small_u32, load_small_u64,
    load_unsigned_u32_small, load_unsigned_u64_small,
  },
  words::{lend_words_b32, lend_words_b64, lend_words_u128},
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::ArrayInteger;
use crate::{
  Decimal, Int, Scaled, Uint,
  decimal::rounded,
  int,
  layout::{InlineCore, Layout, LayoutDigits, Storage, StorageCore, Token},
  width::{Canonical, FillsRepr},
};

/// Reads `(negative, magnitude_16, scale)` from a fixed [`Decimal`].
#[inline]
pub(super) fn fixed_parts<I, F, S>(x: &Decimal<I, F, S>) -> (bool, [u64; 16], i32)
where
  S: Storage,
  (I, F): Layout<S>,
{
  let twin = x.as_repr().twin(Token::new());
  let negative = twin.is_negative(Token::new());
  let magnitude = twin.magnitude::<16>(Token::new());
  let scale = <(I, F) as LayoutDigits<S>>::FRACTION as i32;
  (negative, magnitude, scale)
}

/// Copies a lent magnitude word slice (at most 16 words) into a zero-padded `[u64; 16]` array.
#[inline]
pub(super) const fn mag16_from_slice(words: &[u64]) -> [u64; 16] {
  let mut out = [0_u64; 16];
  let mut i = 0;
  while i < words.len() {
    out[i] = words[i];
    i += 1;
  }
  out
}

/// Shifts `(src_neg, src_mag)` from `src_scale` to `dst_scale` exactly.
///
/// Refusal order:
/// 1. Negative nonzero source into an unsigned destination -> [`DynamicDecimalError::Negative`].
/// 2. Reduction (`dst_scale < src_scale`): truncate via `cut_b64`, check truncated target range
///    first ([`DynamicDecimalError::OutOfRange`]), then nonzero discarded tail
///    ([`DynamicDecimalError::Inexact`]).
/// 3. Expansion (`dst_scale > src_scale`): skip zero, reject `src_len + gap > dst_digits`, then
///    multiply in destination width and check `dst_max_mag`.
pub(super) const fn exact_shift(
  src: (bool, &[u64; 16], i32),
  dst_scale: i32,
  dst_signed: bool,
  dst_digits: u32,
  dst_max_mag: &[u64; 16],
) -> Result<(bool, [u64; 16]), DynamicDecimalError> {
  let (src_neg, src_mag, src_scale) = src;
  if int::unsigned::b64::is_zero(src_mag) {
    return Ok((false, [0; 16]));
  }
  if src_neg && !dst_signed {
    return Err(DynamicDecimalError::Negative);
  }
  let diff = dst_scale as i64 - src_scale as i64;
  if diff == 0 {
    if !int::unsigned::b64::le(src_mag, dst_max_mag) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    return Ok((src_neg, *src_mag));
  }
  if diff < 0 {
    let drop = (-diff) as u64;
    let (q, lost, _) = cut_b64::<16>(*src_mag, drop, 308);
    if !int::unsigned::b64::le(&q, dst_max_mag) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    if lost {
      return Err(DynamicDecimalError::Inexact);
    }
    return Ok((src_neg, q));
  }
  let gap = diff as u64;
  let src_len = count_digits_b64::<16>(src_mag) as u64;
  if gap >= dst_digits as u64 || src_len + gap > dst_digits as u64 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match int::unsigned::b64::checked_mul_pow10(src_mag, gap as u32) {
    Some(expanded) if int::unsigned::b64::le(&expanded, dst_max_mag) => Ok((src_neg, expanded)),
    _ => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Imports a fixed [`Decimal`] into a [`VariableScale`] dynamic decimal at scale `F`.
#[inline]
fn import_from_decimal<U: VariableScale, I, F, S>(
  x: &Decimal<I, F, S>,
) -> Result<U, DynamicDecimalError>
where
  S: Storage,
  (I, F): Layout<S>,
{
  let (src_neg, src_mag, src_scale) = fixed_parts(x);
  let dst_max = int::unsigned::b64::max_magnitude(U::DIGITS);
  let (neg, mag) = exact_shift(
    (src_neg, &src_mag, src_scale),
    src_scale,
    U::SIGNED,
    U::DIGITS,
    &dst_max,
  )?;
  U::from_words_le(neg, &mag, src_scale)
}

/// Imports a [`Scaled`] fixed decimal into a [`VariableScale`] dynamic decimal at `x.scale()`.
#[inline]
fn import_from_scaled<U: VariableScale, I, F, S>(
  x: &Scaled<Decimal<I, F, S>>,
) -> Result<U, DynamicDecimalError>
where
  S: Storage,
  (I, F): Layout<S>,
{
  let (src_neg, src_mag, src_scale) = fixed_parts(x.value());
  let dst_scale = i32::from(x.scale());
  let dst_max = int::unsigned::b64::max_magnitude(U::DIGITS);
  let (neg, mag) = exact_shift(
    (src_neg, &src_mag, src_scale),
    dst_scale,
    U::SIGNED,
    U::DIGITS,
    &dst_max,
  )?;
  U::from_words_le(neg, &mag, dst_scale)
}

/// Exports validated dynamic parts `(src_neg, words, src_scale)` into a fixed [`Decimal`].
#[inline]
pub(super) fn export_to_decimal<I, F, S>(
  src_neg: bool,
  words: &[u64],
  src_scale: i32,
) -> Result<Decimal<I, F, S>, DynamicDecimalError>
where
  S: Storage,
  (I, F): Layout<S>,
{
  let src_mag = mag16_from_slice(words);
  let dst_scale = <(I, F) as LayoutDigits<S>>::FRACTION as i32;
  let dst_digits = <(I, F) as LayoutDigits<S>>::DIGITS;
  let dst_max = int::unsigned::b64::max_magnitude(dst_digits);
  let (neg, mag) = exact_shift(
    (src_neg, &src_mag, src_scale),
    dst_scale,
    <S as StorageCore>::SIGNED,
    dst_digits,
    &dst_max,
  )?;
  let inline =
    rounded::from_magnitude::<I, F, S, 16>(neg, &mag).ok_or(DynamicDecimalError::OutOfRange)?;
  Ok(Decimal::from_inline(inline))
}

/// Exports validated dynamic parts `(src_neg, words, src_scale)` into a [`Scaled`] fixed decimal,
/// validating `src_scale` in `0..=65535` first and preserving `src_scale` as the presentation
/// scale.
#[inline]
pub(super) fn export_to_scaled<I, F, S>(
  src_neg: bool,
  words: &[u64],
  src_scale: i32,
) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
where
  S: Storage,
  (I, F): Layout<S>,
{
  let out_scale = u16::try_from(src_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  let value = export_to_decimal::<I, F, S>(src_neg, words, src_scale)?;
  Ok(Scaled::new(value, out_scale))
}

macro_rules! impl_native_fixed {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts a fixed [`Decimal`] into `Self` without rounding, preserving scale `F`
      /// (including for zeros).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if `x` is negative and `Self` is unsigned, or
      /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `Self::DIGITS` digits.
      #[inline]
      pub fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        import_from_decimal(x)
      }

      /// Converts `self` into a fixed [`Decimal`] at scale `F` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        let (neg, mag) = impl_native_fixed!(@load $sign self.coefficient);
        lend_words_u128(neg, mag, |sign, words| {
          export_to_decimal(sign, words, self.scale)
        })
      }

      /// Converts a [`Scaled`] fixed decimal into `Self` at `x.scale()` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`] if `x.scale()` cannot represent `x.value()` exactly.
      #[inline]
      pub fn from_scaled<I, F, S>(
        x: &Scaled<Decimal<I, F, S>>,
      ) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        import_from_scaled(x)
      }

      /// Converts `self` into a [`Scaled`] fixed decimal, preserving `self.scale()` as the
      /// presentation scale and requiring exact representation at `F`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`] if `self.scale()` is outside
      /// `0..=65535`, then [`DynamicDecimalError::Negative`],
      /// [`DynamicDecimalError::OutOfRange`], or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        let (neg, mag) = impl_native_fixed!(@load $sign self.coefficient);
        lend_words_u128(neg, mag, |sign, words| {
          export_to_scaled(sign, words, self.scale)
        })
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

macro_rules! impl_fixed_fixed {
  (
    $(#[$doc_cfg:meta])* $kind:ident, $repr:ty, $inline:ty, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Converts a fixed [`Decimal`] into `Self` without rounding, preserving scale `F`
      /// (including for zeros).
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] or [`DynamicDecimalError::OutOfRange`].
      #[inline]
      pub fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        import_from_decimal(x)
      }

      /// Converts `self` into a fixed [`Decimal`] at scale `F` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_fixed!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          lend_words_u128(neg, mag, |sign, words| {
            export_to_decimal(sign, words, self.scale)
          })
        } else {
          impl_fixed_fixed!(
            @lend_wide $mod, Self::SIGNED, limbs,
            |sign, words| export_to_decimal(sign, words, self.scale)
          )
        }
      }

      /// Converts a [`Scaled`] fixed decimal into `Self` at `x.scale()` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn from_scaled<I, F, S>(
        x: &Scaled<Decimal<I, F, S>>,
      ) -> Result<Self, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        import_from_scaled(x)
      }

      /// Converts `self` into a [`Scaled`] fixed decimal, preserving `self.scale()` as the
      /// presentation scale and requiring exact representation at `F`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::ScaleOutOfRange`], [`DynamicDecimalError::Negative`],
      /// [`DynamicDecimalError::OutOfRange`], or [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
      where
        S: Storage,
        (I, F): Layout<S>,
      {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_fixed!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          lend_words_u128(neg, mag, |sign, words| {
            export_to_scaled(sign, words, self.scale)
          })
        } else {
          impl_fixed_fixed!(
            @lend_wide $mod, Self::SIGNED, limbs,
            |sign, words| export_to_scaled(sign, words, self.scale)
          )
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
  (@lend_wide b32, $signed:expr, $limbs:expr, $f:expr) => {
    lend_words_b32::<N, _>($signed, $limbs, $f)
  };
  (@lend_wide b64, $signed:expr, $limbs:expr, $f:expr) => {
    lend_words_b64::<N, _>($signed, $limbs, $f)
  };
}

macro_rules! impl_array_fixed {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_fixed!(
      inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_fixed {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_fixed!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_fixed!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_fixed!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal
  ) => {
    /// Converts a fixed [`Decimal`] into `Self` without rounding, preserving scale `F`
    /// (including for zeros).
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn from_decimal<I, F, S>(x: &Decimal<I, F, S>) -> Result<Self, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      import_from_decimal(x)
    }

    /// Converts `self` into a fixed [`Decimal`] at scale `F` without rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
    /// [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_decimal<I, F, S>(&self) -> Result<Decimal<I, F, S>, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_fixed!(
        @lend $tier, $sign, $limb, $bits, $n, limbs,
        |sign, words| export_to_decimal(sign, words, self.scale)
      )
    }

    /// Converts a [`Scaled`] fixed decimal into `Self` at `x.scale()` without rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
    /// [`DynamicDecimalError::Inexact`] without allocating.
    #[inline]
    pub fn from_scaled<I, F, S>(
      x: &Scaled<Decimal<I, F, S>>,
    ) -> Result<Self, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      import_from_scaled(x)
    }

    /// Converts `self` into a [`Scaled`] fixed decimal, preserving `self.scale()` as the
    /// presentation scale and requiring exact representation at `F`.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::ScaleOutOfRange`], [`DynamicDecimalError::Negative`],
    /// [`DynamicDecimalError::OutOfRange`], or [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_scaled<I, F, S>(&self) -> Result<Scaled<Decimal<I, F, S>>, DynamicDecimalError>
    where
      S: Storage,
      (I, F): Layout<S>,
    {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_heap_fixed!(
        @lend $tier, $sign, $limb, $bits, $n, limbs,
        |sign, words| export_to_scaled(sign, words, self.scale)
      )
    }
  };
  (@lend small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $f:expr) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    lend_words_u128(neg, mag, $f)
  }};
  (@lend small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $f:expr) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    lend_words_u128(neg, mag, $f)
  }};
  (@lend small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $f:expr) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    lend_words_u128(neg, mag, $f)
  }};
  (@lend small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $f:expr) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    lend_words_u128(neg, mag, $f)
  }};
  (@lend wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $f:expr) => {
    lend_words_b32::<$n, _>(row_op!(@is_signed $sign), $limbs, $f)
  };
  (@lend wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $f:expr) => {
    lend_words_b64::<$n, _>(row_op!(@is_signed $sign), $limbs, $f)
  };
}

dynamic_rows!(@natives impl_native_fixed);
dynamic_array_shapes!(impl_array_fixed);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_fixed, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_fixed, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_fixed,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_fixed,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
