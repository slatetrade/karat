//! Exact precision and storage conversions between [`VariableScale`] dynamic decimal types.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError, VariableScale,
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
  layout::Layout,
  width::{Canonical, FillsRepr},
};

macro_rules! impl_native_convert {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts `self` to another [`VariableScale`] precision or storage, preserving both the
      /// exact unscaled coefficient and the scale without normalizing or rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if `self` is negative and `U` is unsigned, or
      /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `U`'s capacity.
      #[inline]
      pub fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
        let (neg, mag) = impl_native_convert!(@load $sign self.coefficient);
        lend_words_u128(neg, mag, |sign, words| {
          U::from_words_le(sign, words, self.scale)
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

macro_rules! impl_array_convert {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_convert!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_array_convert!(@body $sign, $bits, $limb, $tier, $n);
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
      impl_array_convert!(@body $sign, $bits, $limb, $tier, $n);
    }
  };
  (@body $sign:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal) => {
    /// Converts `self` to another [`VariableScale`] precision or storage, preserving both the
    /// exact unscaled coefficient and the scale without normalizing or rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] if `self` is negative and `U` is unsigned, or
    /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `U`'s capacity.
    #[inline]
    pub fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
      impl_array_convert!(@lend $tier, $sign, $limb, $bits, $n, self.coefficient.as_limbs(), self.scale)
    }
  };
  (@lend small, signed, u32, $bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_signed_u32_small($limbs, $bits);
    lend_words_u128(neg, mag, |sign, words| U::from_words_le(sign, words, $scale))
  }};
  (@lend small, unsigned, u32, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_unsigned_u32_small($limbs);
    lend_words_u128(neg, mag, |sign, words| U::from_words_le(sign, words, $scale))
  }};
  (@lend small, signed, u64, $bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_signed_u64_small($limbs, $bits);
    lend_words_u128(neg, mag, |sign, words| U::from_words_le(sign, words, $scale))
  }};
  (@lend small, unsigned, u64, $_bits:literal, $_n:literal, $limbs:expr, $scale:expr) => {{
    let (neg, mag) = load_unsigned_u64_small($limbs);
    lend_words_u128(neg, mag, |sign, words| U::from_words_le(sign, words, $scale))
  }};
  (@lend wide, $sign:ident, u32, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    lend_words_b32::<$n, _>(impl_array_convert!(@is_signed $sign), $limbs, |sign, words| {
      U::from_words_le(sign, words, $scale)
    })
  };
  (@lend wide, $sign:ident, u64, $_bits:literal, $n:literal, $limbs:expr, $scale:expr) => {
    lend_words_b64::<$n, _>(impl_array_convert!(@is_signed $sign), $limbs, |sign, words| {
      U::from_words_le(sign, words, $scale)
    })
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
macro_rules! impl_heap_convert {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_convert!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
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
      impl_heap_convert!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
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
      impl_heap_convert!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal
  ) => {
    /// Converts `self` to another [`VariableScale`] precision or storage, preserving both the
    /// exact unscaled coefficient and the scale without normalizing or rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::Negative`] if `self` is negative and `U` is unsigned, or
    /// [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `U`'s capacity.
    #[inline]
    pub fn to_precision<U: VariableScale>(&self) -> Result<U, DynamicDecimalError> {
      let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      impl_array_convert!(@lend $tier, $sign, $limb, $bits, $n, limbs, self.scale)
    }
  };
}

dynamic_rows!(@natives impl_native_convert);
dynamic_rows!(@arrays impl_array_convert);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_convert, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_convert, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_convert,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_convert,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
