//! Checked left-to-right summation over iterators of borrowed or owned [`DynamicDecimal`] values.
//!
//! Heap storages keep the running accumulator inline on the stack and allocate only the single
//! returned result when the fold succeeds.

use core::borrow::Borrow;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  add::{combine_b32, combine_b64, combine_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{load_small_u32, load_small_u64, pack_u32_small, pack_u64_small},
};
use crate::{Int, Uint, layout::Layout, width::FillsRepr};

macro_rules! impl_native_sum {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Sums an iterator left to right at each prefix's finest scale, returning `0` at scale `0`
      /// for an empty iterator and stopping at the first failing prefix.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] on the first prefix whose exact aligned sum
      /// exceeds `DIGITS` coefficient digits.
      pub fn try_sum<I>(iter: I) -> Result<Self, DynamicDecimalError>
      where
        I: IntoIterator,
        I::Item: Borrow<Self>,
      {
        let mut iter = iter.into_iter();
        let Some(first) = iter.next() else {
          return Ok(Self::ZERO);
        };
        let first = first.borrow();
        let (mut acc_neg, mut acc_mag) = impl_native_sum!(@load $sign first.coefficient);
        let mut acc_scale = first.scale;
        for item in iter {
          let rhs = item.borrow();
          let (b_neg, b_mag) = impl_native_sum!(@load $sign rhs.coefficient);
          (acc_neg, acc_mag, acc_scale) = combine_u128(
            (acc_neg, acc_mag, acc_scale),
            (b_neg, b_mag, rhs.scale),
            false,
            Self::SIGNED,
            Self::DIGITS,
            Self::MAX_MAG,
          )?;
        }
        Ok(Self::from_valid_parts(
          impl_native_sum!(@pack $sign $repr, acc_neg, acc_mag),
          acc_scale,
        ))
      }

      /// Returns `Some(sum)` or `None` if any prefix sum fails.
      #[must_use]
      #[inline]
      pub fn checked_sum<I>(iter: I) -> Option<Self>
      where
        I: IntoIterator,
        I::Item: Borrow<Self>,
      {
        Self::try_sum(iter).ok()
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
  (@pack unsigned $repr:ident, $neg:expr, $mag:expr) => {{
    let _ = $neg;
    $mag as $repr
  }};
}

macro_rules! impl_fixed_sum {
  (
    $(#[$doc_cfg:meta])* $kind:ident, $repr:ty, $inline:ty, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Sums an iterator left to right at each prefix's finest scale, returning `0` at scale `0`
      /// for an empty iterator and stopping at the first failing prefix.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::OutOfRange`] on the first prefix whose exact aligned sum
      /// exceeds `DIGITS` coefficient digits.
      pub fn try_sum<I>(iter: I) -> Result<Self, DynamicDecimalError>
      where
        I: IntoIterator,
        I::Item: Borrow<Self>,
      {
        let mut iter = iter.into_iter();
        let Some(first) = iter.next() else {
          return Ok(Self::zero());
        };
        let first = first.borrow();
        let (limbs, scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let first_limbs = row_op!(@as_limbs $kind, $repr, &first.coefficient);
          let (mut acc_neg, mut acc_mag) =
            impl_fixed_sum!(@load_small $limb, Self::SIGNED, first_limbs, B::U32);
          let mut acc_scale = first.scale;
          for item in iter {
            let rhs = item.borrow();
            let rhs_limbs = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
            let (b_neg, b_mag) =
              impl_fixed_sum!(@load_small $limb, Self::SIGNED, rhs_limbs, B::U32);
            (acc_neg, acc_mag, acc_scale) = combine_u128(
              (acc_neg, acc_mag, acc_scale),
              (b_neg, b_mag, rhs.scale),
              false,
              Self::SIGNED,
              Self::DIGITS,
              Self::MAX_SMALL,
            )?;
          }
          (impl_fixed_sum!(@pack_small $limb, acc_neg, acc_mag), acc_scale)
        } else {
          let mut acc_limbs = *row_op!(@as_limbs $kind, $repr, &first.coefficient);
          let mut acc_scale = first.scale;
          for item in iter {
            let rhs = item.borrow();
            let rhs_limbs = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
            (acc_limbs, acc_scale) = impl_fixed_sum!(
              @combine_wide $mod, Self::SIGNED, (&acc_limbs, acc_scale), (rhs_limbs, rhs.scale),
              Self::DIGITS, &Self::MAX_WIDE
            )?;
          }
          (acc_limbs, acc_scale)
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), scale))
      }

      /// Returns `Some(sum)` or `None` if any prefix sum fails.
      #[must_use]
      #[inline]
      pub fn checked_sum<I>(iter: I) -> Option<Self>
      where
        I: IntoIterator,
        I::Item: Borrow<Self>,
      {
        Self::try_sum(iter).ok()
      }
    }
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@pack_small u32, $neg:expr, $mag:expr) => {
    pack_u32_small::<N>($neg, $mag)
  };
  (@pack_small u64, $neg:expr, $mag:expr) => {
    pack_u64_small::<N>($neg, $mag)
  };
  (@combine_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    combine_b32::<N>($signed, $lhs, $rhs, false, $digits, $max)
  };
  (@combine_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    combine_b64::<N>($signed, $lhs, $rhs, false, $digits, $max)
  };
}

macro_rules! impl_array_sum {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_sum!(
      inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_sum {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_sum!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_sum);
dynamic_array_shapes!(impl_array_sum);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_sum, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_sum, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_sum,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_sum,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
