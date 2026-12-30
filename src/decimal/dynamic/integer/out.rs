//! Exact integer exports from [`DynamicDecimal`] to any [`DecimalInteger`] width and storage.

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{U0, Unsigned};

use super::super::{
  DynamicDecimal, DynamicDecimalError,
  fixed::mag16_from_slice,
  round::cut_b64,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{load_small_u32, load_small_u64},
  words::{lend_words_b32, lend_words_b64, lend_words_u128},
};
use crate::{
  Int, Uint,
  integer::{DecimalInteger, build_expanded_integer, build_integer},
  layout::Layout,
  width::FillsRepr,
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

macro_rules! impl_fixed_integer_out {
  (
    $(#[$doc_cfg:meta])* $kind:ident, $repr:ty, $inline:ty, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Converts an exact integral value into any [`DecimalInteger`] without rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::Negative`], [`DynamicDecimalError::OutOfRange`], or
      /// [`DynamicDecimalError::Inexact`].
      #[inline]
      pub fn to_integer<U: DecimalInteger>(&self) -> Result<U, DynamicDecimalError> {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (neg, mag) = impl_fixed_integer_out!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          lend_words_u128(neg, mag, |sign, words| {
            export_integer(sign, words, self.scale)
          })
        } else {
          impl_fixed_integer_out!(
            @lend_wide $mod, Self::SIGNED, limbs,
            |sign, words| export_integer(sign, words, self.scale)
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

macro_rules! impl_array_integer_out {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_integer_out!(
      inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_integer_out {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_integer_out!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_integer_out);
dynamic_array_shapes!(impl_array_integer_out);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_integer_out, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_integer_out, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_integer_out,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_integer_out,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
