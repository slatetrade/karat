//! Exact integer imports into [`DynamicDecimal`].

mod out;

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::U0;

use super::{
  DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows},
};
use crate::{
  Int, Uint,
  integer::{DecimalInteger, magnitude_words},
  layout::Layout,
  width::FillsRepr,
};

/// Imports any [`DecimalInteger`] into a [`VariableScale`] dynamic decimal at scale `0`.
#[inline]
fn import_integer<T: VariableScale, U: DecimalInteger>(x: &U) -> Result<T, DynamicDecimalError> {
  let (negative, words, used) = magnitude_words(x, T::SIGNED)?;
  T::from_words_le(negative, &words[..used], 0)
}

macro_rules! impl_native_integer_in {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Converts an exact integer `x` into `Self` at scale `0` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if `x < 0` and `Self` is unsigned, or
      /// [`DynamicDecimalError::OutOfRange`] if `|x|` exceeds `10^DIGITS - 1`.
      #[inline]
      pub fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
        import_integer(x)
      }
    }
  )+};
}

macro_rules! impl_fixed_integer_in {
  ($(#[$doc_cfg:meta])* $repr:ty, $inline:ty, $limb:ident) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Converts an exact integer `x` into `Self` at scale `0` without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`] if `x < 0` and `Self` is unsigned, or
      /// [`DynamicDecimalError::OutOfRange`] if `|x|` exceeds `10^DIGITS - 1`.
      #[inline]
      pub fn from_integer<U: DecimalInteger>(x: &U) -> Result<Self, DynamicDecimalError> {
        import_integer(x)
      }
    }
  };
}

macro_rules! impl_array_integer_in {
  ($($_sign:ident, $int:ident, $limb:ident, $_mod:ident;)+) => {$(
    impl_fixed_integer_in!($int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb);
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_integer_in {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $_mod:ident;)+
  ) => {$(
    impl_fixed_integer_in!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb
    );
  )+};
}

dynamic_rows!(@natives impl_native_integer_in);
dynamic_array_shapes!(impl_array_integer_in);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_integer_in, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_integer_in, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_integer_in,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_integer_in,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
