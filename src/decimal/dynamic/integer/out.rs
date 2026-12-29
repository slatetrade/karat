//! Exact integer exports from [`DynamicDecimal`] to any [`DecimalInteger`] width and storage.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::super::{
  DynamicDecimal, DynamicDecimalError,
  fixed::mag16_from_slice,
  round::cut_b64,
  rows::dynamic_rows,
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_unsigned_u32_small, load_unsigned_u64_small,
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
  Int, Uint,
  integer::{DecimalInteger, build_expanded_integer, build_integer},
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Exports validated dynamic parts `(src_neg, words, src_scale)` into any [`DecimalInteger`].
#[inline]
pub(in super::super) fn export_integer<U: DecimalInteger>(
  src_neg: bool,
  words: &[u64],
  src_scale: i32,
) -> Result<U, DynamicDecimalError> {
  if words.is_empty() {
    return build_integer(false, &[], false);
  }
  let mag16 = mag16_from_slice(words);
  if src_scale >= 0 {
    if src_scale == 0 {
      return build_integer(src_neg, words, false);
    }
    let (q, lost, _) = cut_b64::<16>(mag16, src_scale as u64, 308);
    return build_integer(src_neg, &q, lost);
  }
  let k = -(src_scale as i64) as u64;
  build_expanded_integer(src_neg, &mag16, words.len(), k)
}

macro_rules! impl_native_integer_out {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
      ///
      /// Refusal order: negative nonzero values for unsigned targets return
      /// [`DynamicDecimalError::Negative`], then truncated integer range returns
      /// [`DynamicDecimalError::OutOfRange`], then any nonzero fractional digits return
      /// [`DynamicDecimalError::Inexact`].
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
        let (neg, mag) = impl_native_integer_out!(@load $sign self.coefficient);
        lend_words_u128(neg, mag, |sign, words| {
          export_integer(sign, words, self.scale)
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

macro_rules! impl_array_integer_out {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_integer_out!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_array_integer_out!(@body $sign, $bits, $limb, $tier, $n);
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
      impl_array_integer_out!(@body $sign, $bits, $limb, $tier, $n);
    }
  };
  (@body $sign:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal) => {
    /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
    /// [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
      impl_array_integer_out!(
        @lend $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs(),
        |sign, words| export_integer(sign, words, self.scale)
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
    lend_words_b32::<$n, _>(impl_array_integer_out!(@is_signed $sign), $limbs, $f)
  };
  (@lend wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $f:expr) => {
    lend_words_b64::<$n, _>(impl_array_integer_out!(@is_signed $sign), $limbs, $f)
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
macro_rules! impl_heap_integer_out {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_integer_out!(
      @row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap
    );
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
      impl_heap_integer_out!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_integer_out!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal
  ) => {
    /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
    /// [`DynamicDecimalError::Inexact`].
    #[inline]
    pub fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_array_integer_out!(
        @lend $tier, $sign, $limb, $bits, $n, limbs,
        |sign, words| export_integer(sign, words, self.scale)
      )
    }
  };
}

dynamic_rows!(@natives impl_native_integer_out);
dynamic_rows!(@arrays impl_array_integer_out);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_integer_out, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_integer_out, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_integer_out,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_integer_out,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
