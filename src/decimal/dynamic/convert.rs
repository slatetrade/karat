//! Exact precision and storage conversions between [`VariableScale`] dynamic decimal types.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError, VariableScale,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{load_small_u32, load_small_u64},
  words::{lend_words_b32, lend_words_b64, lend_words_u128},
};
use crate::{Int, Uint, layout::Layout, width::FillsRepr};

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

macro_rules! impl_fixed_convert {
  (
    $(#[$doc_cfg:meta])* $kind:ident, $repr:ty, $inline:ty, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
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
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_convert!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          lend_words_u128(neg, mag, |sign, words| {
            U::from_words_le(sign, words, self.scale)
          })
        } else {
          impl_fixed_convert!(@lend_wide $mod, Self::SIGNED, limbs, self.scale)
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
  (@lend_wide b32, $signed:expr, $limbs:expr, $scale:expr) => {
    lend_words_b32::<N, _>($signed, $limbs, |sign, words| {
      U::from_words_le(sign, words, $scale)
    })
  };
  (@lend_wide b64, $signed:expr, $limbs:expr, $scale:expr) => {
    lend_words_b64::<N, _>($signed, $limbs, |sign, words| {
      U::from_words_le(sign, words, $scale)
    })
  };
}

macro_rules! impl_array_convert {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_convert!(
      inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_convert {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_convert!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_convert);
dynamic_array_shapes!(impl_array_convert);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_convert, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_convert, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_convert,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_convert,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
