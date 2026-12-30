//! Exact standard arithmetic operators (`+`, `-`, `*`, `%`, unary `-`, compound assignments, and
//! `Sum`) for [`DynamicDecimal`].
//!
//! Every operator matches its paired checked method (`try_add`, `try_sub`, `try_mul`, `try_rem`,
//! `try_neg`, `try_sum`) and panics on failure in every build profile before mutating any operand
//! or allocating a heap result. Division (`/` and `/=`) is intentionally omitted; call
//! [`DynamicDecimal::div_round`], [`DynamicDecimal::div_exact`], [`DynamicDecimal::div_exact_at`],
//! or [`DynamicDecimal::div_significant`] explicitly.

use core::{
  iter::Sum,
  ops::{Add, AddAssign, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign},
};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::U0;

use super::{
  DynamicDecimal, DynamicDecimalError,
  add::{combine_b32, combine_b64, combine_u128},
  mul::{product_b32, product_b64, product_u128},
  rem::{try_rem_b32, try_rem_b64, try_rem_u128},
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows},
  storage::{load_small_u32, load_small_u64, pack_u32_small, pack_u64_small},
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::int;
use crate::{
  Int, Uint,
  decimal::ops::overflow,
  integer::{ArrayInteger, FromLimbs},
  layout::Layout,
  width::FillsRepr,
};

/// Identifies which binary operator panicked.
#[derive(Clone, Copy)]
pub(super) enum BinaryOp {
  Add,
  Sub,
  Mul,
  Rem,
}

/// Panics in every build profile when an exact operator fails.
#[cold]
#[track_caller]
pub(super) const fn panic_op(op: BinaryOp, _err: DynamicDecimalError) -> ! {
  match op {
    BinaryOp::Add => overflow::add(),
    BinaryOp::Sub => overflow::sub(),
    BinaryOp::Mul => overflow::mul(),
    BinaryOp::Rem => overflow::rem_by_zero(),
  }
}

/// Computes exact `u128`-backed binary parts without allocating.
#[inline]
const fn binary_parts_u128(
  op: BinaryOp,
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  match op {
    BinaryOp::Add => combine_u128(lhs, rhs, false, signed, max_digits, max_mag),
    BinaryOp::Sub => combine_u128(lhs, rhs, true, signed, max_digits, max_mag),
    BinaryOp::Mul => product_u128(lhs, rhs, signed, max_mag),
    BinaryOp::Rem => try_rem_u128(lhs, rhs, max_digits),
  }
}

macro_rules! impl_wide_ops_kernels {
  ($limb:ident, $combine:ident, $product:ident, $try_rem:ident, $binary_parts:ident) => {
    /// Computes exact wide-limb binary parts without allocating.
    #[inline]
    const fn $binary_parts<const N: usize>(
      op: BinaryOp,
      signed: bool,
      lhs: (&[$limb; N], i32),
      rhs: (&[$limb; N], i32),
      max_digits: u32,
      max_mag: &[$limb; N],
    ) -> Result<([$limb; N], i32), DynamicDecimalError> {
      match op {
        BinaryOp::Add => $combine::<N>(signed, lhs, rhs, false, max_digits, max_mag),
        BinaryOp::Sub => $combine::<N>(signed, lhs, rhs, true, max_digits, max_mag),
        BinaryOp::Mul => $product::<N>(signed, lhs, rhs, max_mag),
        BinaryOp::Rem => $try_rem::<N>(signed, lhs, rhs, max_digits),
      }
    }
  };
}

impl_wide_ops_kernels!(u32, combine_b32, product_b32, try_rem_b32, binary_parts_b32);
impl_wide_ops_kernels!(u64, combine_b64, product_b64, try_rem_b64, binary_parts_b64);

/// Emits `Add`, `Sub`, `Mul`, `Rem`, their `*Assign` counterparts, signed `Neg`, and `Sum` for an
/// inline (`Copy`) dynamic decimal row.
macro_rules! impl_inline_ops_body {
  (
    $assign_kind:ident, [$($generics:tt)*] $self_ty:ty, $sign:ident, [$($where_clause:tt)*]
  ) => {
    impl_inline_ops_body!(
      @binary $assign_kind, [$($generics)*] $self_ty, [$($where_clause)*],
      Add, add, AddAssign, add_assign, try_add, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary $assign_kind, [$($generics)*] $self_ty, [$($where_clause)*],
      Sub, sub, SubAssign, sub_assign, try_sub, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary $assign_kind, [$($generics)*] $self_ty, [$($where_clause)*],
      Mul, mul, MulAssign, mul_assign, try_mul, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary $assign_kind, [$($generics)*] $self_ty, [$($where_clause)*],
      Rem, rem, RemAssign, rem_assign, try_rem, BinaryOp::Rem,
      "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`.\n\n# Panics\n\nPanics in every build if `rhs` is zero."
    );
    impl_inline_ops_body!(@neg $sign, [$($generics)*] $self_ty, [$($where_clause)*]);

    impl<$($generics)*> Sum for $self_ty
    where
      $($where_clause)*
    {
      /// Sums an iterator left to right at each prefix's finest scale, returning `0` at scale `0`
      /// for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        match Self::try_sum(iter) {
          Ok(value) => value,
          Err(err) => panic_op(BinaryOp::Add, err),
        }
      }
    }

    impl<'a, $($generics)*> Sum<&'a $self_ty> for $self_ty
    where
      $($where_clause)*
    {
      /// Sums an iterator of references left to right at each prefix's finest scale, returning `0`
      /// at scale `0` for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        match Self::try_sum(iter) {
          Ok(value) => value,
          Err(err) => panic_op(BinaryOp::Add, err),
        }
      }
    }
  };
  (
    @binary $assign_kind:ident, [$($generics:tt)*] $self_ty:ty, [$($where_clause:tt)*],
    $trait:ident, $method:ident, $assign_trait:ident, $assign_method:ident,
    $checked:ident, $op:expr, $doc:literal
  ) => {
    impl<$($generics)*> $trait for $self_ty
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: Self) -> Self {
        match self.$checked(&rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    impl<$($generics)*> $trait<&$self_ty> for $self_ty
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Self) -> Self {
        match self.$checked(rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    impl<$($generics)*> $trait<$self_ty> for &$self_ty
    where
      $($where_clause)*
    {
      type Output = $self_ty;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: $self_ty) -> $self_ty {
        match self.$checked(&rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    impl<$($generics)*> $trait<&$self_ty> for &$self_ty
    where
      $($where_clause)*
    {
      type Output = $self_ty;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &$self_ty) -> $self_ty {
        match self.$checked(rhs) {
          Ok(value) => value,
          Err(err) => panic_op($op, err),
        }
      }
    }

    impl<$($generics)*> $assign_trait for $self_ty
    where
      $($where_clause)*
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        impl_inline_ops_body!(@assign $assign_kind, self, &rhs, $checked, $op);
      }
    }

    impl<$($generics)*> $assign_trait<&$self_ty> for $self_ty
    where
      $($where_clause)*
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        impl_inline_ops_body!(@assign $assign_kind, self, rhs, $checked, $op);
      }
    }
  };
  (@assign native, $self:ident, $rhs:expr, $checked:ident, $op:expr) => {
    match $self.$checked($rhs) {
      Ok(value) => *$self = value,
      Err(err) => panic_op($op, err),
    }
  };
  (@assign array, $self:ident, $rhs:expr, $_checked:ident, $op:expr) => {
    $self.assign_parts($rhs, $op);
  };
  (@neg signed, [$($generics:tt)*] $self_ty:ty, [$($where_clause:tt)*]) => {
    impl<$($generics)*> Neg for $self_ty
    where
      $($where_clause)*
    {
      type Output = Self;

      /// Reverses the sign while preserving `self.scale()`.
      #[inline]
      fn neg(self) -> Self {
        match self.try_neg() {
          Ok(value) => value,
          Err(_) => unreachable!(),
        }
      }
    }

    impl<$($generics)*> Neg for &$self_ty
    where
      $($where_clause)*
    {
      type Output = $self_ty;

      /// Reverses the sign while preserving `self.scale()`.
      #[inline]
      fn neg(self) -> $self_ty {
        match self.try_neg() {
          Ok(value) => value,
          Err(_) => unreachable!(),
        }
      }
    }
  };
  (@neg unsigned, [$($generics:tt)*] $self_ty:ty, [$($where_clause:tt)*]) => {};
}

macro_rules! impl_native_ops {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl_inline_ops_body!(
      native, [D] DynamicDecimal<D, $repr>, $sign, [(D, U0): Layout<$repr>]
    );
  )+};
}

macro_rules! impl_array_ops {
  ($($sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl<D, B, const N: usize> DynamicDecimal<D, $int<B, [$limb; N]>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>,
    {
      #[inline]
      #[track_caller]
      fn assign_parts(&mut self, rhs: &Self, op: BinaryOp) {
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, op, Self::SIGNED, self.coefficient.as_limbs(), self.scale,
          rhs.coefficient.as_limbs(), rhs.scale, Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op(op, err),
        };
        self.coefficient = $int::<B, [$limb; N]>::from_limbs(limbs);
        self.scale = scale;
      }
    }

    impl_inline_ops_body!(
      array, [D, B, const N: usize] DynamicDecimal<D, $int<B, [$limb; N]>>, $sign,
      [B: FillsRepr<[$limb; N]>, D: RowDigits<$int<B, [$limb; N]>, $int<B, [$limb; N]>>]
    );
  )+};
}

/// Computes binary parts and folds for array and heap storages without allocating intermediate
/// results.
macro_rules! value_parts {
  (
    @binary $limb:ident, $mod:ident, $op:expr, $signed:expr, $a:expr, $a_scale:expr,
    $b:expr, $b_scale:expr, $digits:expr, $max_small:expr, $max_wide:expr
  ) => {
    if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
      let (a_neg, a_mag) = value_parts!(@load_small $limb, $signed, $a, B::U32);
      let (b_neg, b_mag) = value_parts!(@load_small $limb, $signed, $b, B::U32);
      binary_parts_u128(
        $op,
        (a_neg, a_mag, $a_scale),
        (b_neg, b_mag, $b_scale),
        $signed,
        $digits,
        $max_small,
      )
      .map(|(neg, mag, scale)| (value_parts!(@pack_small $limb, neg, mag), scale))
    } else {
      value_parts!(
        @binary_wide $mod, $op, $signed, ($a, $a_scale), ($b, $b_scale), $digits, &$max_wide
      )
    }
  };
  (
    @fold $pointer:ident, $int:ident, $limb:ident, $mod:ident, $first:expr, $iter:ident
  ) => {
    if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
      let first_limbs =
        <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&$first.coefficient);
      let (mut acc_neg, mut acc_mag) =
        value_parts!(@load_small $limb, Self::SIGNED, first_limbs, B::U32);
      let mut acc_scale = $first.scale;
      for item in $iter {
        let rhs = core::borrow::Borrow::<Self>::borrow(&item);
        let rhs_limbs =
          <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (b_neg, b_mag) = value_parts!(@load_small $limb, Self::SIGNED, rhs_limbs, B::U32);
        match combine_u128(
          (acc_neg, acc_mag, acc_scale),
          (b_neg, b_mag, rhs.scale),
          false,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_SMALL,
        ) {
          Ok((n, m, s)) => {
            acc_neg = n;
            acc_mag = m;
            acc_scale = s;
          }
          Err(err) => panic_op(BinaryOp::Add, err),
        }
      }
      (value_parts!(@pack_small $limb, acc_neg, acc_mag), acc_scale)
    } else {
      let mut acc_limbs =
        *<$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&$first.coefficient);
      let mut acc_scale = $first.scale;
      for item in $iter {
        let rhs = core::borrow::Borrow::<Self>::borrow(&item);
        let rhs_limbs =
          <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        match value_parts!(
          @combine_wide $mod, Self::SIGNED, (&acc_limbs, acc_scale), (rhs_limbs, rhs.scale),
          Self::DIGITS, &Self::MAX_WIDE
        ) {
          Ok((l, s)) => {
            acc_limbs = l;
            acc_scale = s;
          }
          Err(err) => panic_op(BinaryOp::Add, err),
        }
      }
      (acc_limbs, acc_scale)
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
  (@binary_wide b32, $op:expr, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    binary_parts_b32::<N>($op, $signed, $lhs, $rhs, $digits, $max)
  };
  (@binary_wide b64, $op:expr, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    binary_parts_b64::<N>($op, $signed, $lhs, $rhs, $digits, $max)
  };
  (@combine_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    combine_b32::<N>($signed, $lhs, $rhs, false, $digits, $max)
  };
  (@combine_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr, $max:expr) => {
    combine_b64::<N>($signed, $lhs, $rhs, false, $digits, $max)
  };
}

/// Emits operators for `Box<[L; N]>` dynamic decimal rows, reusing owned `Box` allocations on
/// success and mutating targets in place only after validation succeeds.
#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! impl_box_ops_body {
  ([$cfg:meta], $sign:ident, $int:ident, $limb:ident, $mod:ident) => {
    impl_box_ops_body!(
      @binary [$cfg], $int, $limb, $mod,
      Add, add, AddAssign, add_assign, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $int, $limb, $mod,
      Sub, sub, SubAssign, sub_assign, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $int, $limb, $mod,
      Mul, mul, MulAssign, mul_assign, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $int, $limb, $mod,
      Rem, rem, RemAssign, rem_assign, BinaryOp::Rem,
      "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if `rhs` is zero, without allocating or mutating."
    );
    impl_box_ops_body!(@neg [$cfg], $sign, $int, $limb, $mod);

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Sum for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Sums an iterator of owned values left to right, reusing the first item's `Box` on
      /// success and returning `0` at scale `0` for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = Self>>(mut iter: I) -> Self {
        let Some(first) = iter.next() else {
          return Self::zero();
        };
        let (limbs, scale) = value_parts!(@fold Box, $int, $limb, $mod, first, iter);
        first.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<'a, D, B, const N: usize> Sum<&'a DynamicDecimal<D, $int<B, Box<[$limb; N]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Sums an iterator of references left to right, allocating one `Box` only on success and
      /// returning `0` at scale `0` for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits, without allocating.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = &'a Self>>(mut iter: I) -> Self {
        let Some(first) = iter.next() else {
          return Self::zero();
        };
        let (limbs, scale) = value_parts!(@fold Box, $int, $limb, $mod, first, iter);
        Self::from_valid_parts(
          <$int<B, Box<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (
    @binary [$cfg:meta], $int:ident, $limb:ident, $mod:ident,
    $trait:ident, $method:ident, $assign_trait:ident, $assign_method:ident, $op:expr, $doc:literal
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: Self) -> Self {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<&DynamicDecimal<D, $int<B, Box<[$limb; N]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Self) -> Self {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<DynamicDecimal<D, $int<B, Box<[$limb; N]>>>>
      for &DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; N]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: DynamicDecimal<D, $int<B, Box<[$limb; N]>>>) -> Self::Output {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::SIGNED,
          a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::MAX_SMALL,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        rhs.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<&DynamicDecimal<D, $int<B, Box<[$limb; N]>>>>
      for &DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; N]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, $int<B, Box<[$limb; N]>>>) -> Self::Output {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::SIGNED,
          a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::MAX_SMALL,
          DynamicDecimal::<D, $int<B, Box<[$limb; N]>>>::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, Box<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $assign_trait for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.store_valid_parts(&limbs, scale);
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $assign_trait<&DynamicDecimal<D, $int<B, Box<[$limb; N]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        let a = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.store_valid_parts(&limbs, scale);
      }
    }
  };
  (@neg [$cfg:meta], signed, $int:ident, $limb:ident, $mod:ident) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Neg for DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      /// Reverses the sign while preserving `self.scale()`, reusing `self`'s `Box`.
      #[inline]
      fn neg(self) -> Self {
        let limbs = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        let scale = self.scale;
        self.reuse_valid_parts(out, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Neg for &DynamicDecimal<D, $int<B, Box<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, Box<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; N]>>>;

      /// Reverses the sign while preserving `self.scale()`, allocating a new `Box`.
      #[inline]
      fn neg(self) -> Self::Output {
        let limbs = <$int<B, Box<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        DynamicDecimal::from_valid_parts(
          <$int<B, Box<[$limb; N]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }
  };
  (@neg [$cfg:meta], unsigned, $_int:ident, $_limb:ident, $_mod:ident) => {};
}

/// Emits operators for shared heap storages (`Rc`, `Arc`, `triomphe::Arc`): no compound
/// assignments, fresh allocation for every result, zero allocation on panic.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_shared_ops_body {
  ($pointer:ident, [$cfg:meta], $sign:ident, $int:ident, $limb:ident, $mod:ident) => {
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $int, $limb, $mod,
      Add, add, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $int, $limb, $mod,
      Sub, sub, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $int, $limb, $mod,
      Mul, mul, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()` in a fresh allocation.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $int, $limb, $mod,
      Rem, rem, BinaryOp::Rem,
      "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if `rhs` is zero, without allocating."
    );
    impl_shared_ops_body!(@neg $pointer, [$cfg], $sign, $int, $limb, $mod);

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Sum for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Sums an iterator of owned values left to right into a fresh allocation, returning `0` at
      /// scale `0` for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits, without allocating.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = Self>>(mut iter: I) -> Self {
        let Some(first) = iter.next() else {
          return Self::zero();
        };
        let (limbs, scale) = value_parts!(@fold $pointer, $int, $limb, $mod, first, iter);
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<'a, D, B, const N: usize> Sum<&'a DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>>
      for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      /// Sums an iterator of references left to right into a fresh allocation, returning `0` at
      /// scale `0` for an empty iterator.
      ///
      /// # Panics
      ///
      /// Panics in every build on the first prefix whose exact aligned sum exceeds `DIGITS`
      /// coefficient digits, without allocating.
      #[inline]
      #[track_caller]
      fn sum<I: Iterator<Item = &'a Self>>(mut iter: I) -> Self {
        let Some(first) = iter.next() else {
          return Self::zero();
        };
        let (limbs, scale) = value_parts!(@fold $pointer, $int, $limb, $mod, first, iter);
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (
    @binary $pointer:ident, [$cfg:meta], $int:ident, $limb:ident, $mod:ident,
    $trait:ident, $method:ident, $op:expr, $doc:literal
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: Self) -> Self {
        let a = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<&DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>>
      for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Self) -> Self {
        let a = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op, Self::SIGNED, a, self.scale, b, rhs.scale,
          Self::DIGITS, Self::MAX_SMALL, Self::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>>
      for &DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>) -> Self::Output {
        let a = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::SIGNED,
          a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::MAX_SMALL,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> $trait<&DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>>
      for &DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>) -> Self::Output {
        let a = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match value_parts!(
          @binary $limb, $mod, $op,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::SIGNED,
          a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::MAX_SMALL,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; N]>>>::MAX_WIDE
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (@neg $pointer:ident, [$cfg:meta], signed, $int:ident, $limb:ident, $mod:ident) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Neg for DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = Self;

      /// Reverses the sign while preserving `self.scale()` in a fresh allocation.
      #[inline]
      fn neg(self) -> Self {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B, const N: usize> Neg for &DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>>,
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; N]>>>;

      /// Reverses the sign while preserving `self.scale()` in a fresh allocation.
      #[inline]
      fn neg(self) -> Self::Output {
        let limbs = <$int<B, $pointer<[$limb; N]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; N]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }
  };
  (@neg $_pointer:ident, [$cfg:meta], unsigned, $_int:ident, $_limb:ident, $_mod:ident) => {};
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! impl_box_ops {
  (
    $_pointer:ident, [$cfg:meta];
    $($sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_box_ops_body!([$cfg], $sign, $int, $limb, $mod);
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_shared_ops {
  (
    $pointer:ident, [$cfg:meta];
    $($sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_shared_ops_body!($pointer, [$cfg], $sign, $int, $limb, $mod);
  )+};
}

dynamic_rows!(@natives impl_native_ops);
dynamic_array_shapes!(impl_array_ops);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_box_ops, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_shared_ops, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_shared_ops,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_shared_ops,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);

/// Operator refusals checked at compile time: no `/`, no unsigned unary `-`, and no mixed
/// capacities.
///
/// ```compile_fail,E0369
/// use karat::aliases::D18;
///
/// let a = D18::parse("10").unwrap();
/// let b = D18::parse("2").unwrap();
/// let _ = a / b;
/// ```
///
/// ```compile_fail,E0600
/// use karat::{DynamicDecimal, typenum::U18};
///
/// let a = DynamicDecimal::<U18, u64>::parse("1").unwrap();
/// let _ = -a;
/// ```
///
/// ```compile_fail,E0308
/// use karat::aliases::{D18, D38};
///
/// let a = D18::parse("1").unwrap();
/// let b = D38::parse("2").unwrap();
/// let _ = a + b;
/// ```
#[cfg(doctest)]
mod operator_refusals {}

/// Shared heap storages intentionally omit compound assignments.
///
/// ```compile_fail,E0368
/// use std::rc::Rc;
///
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U76, U256},
/// };
///
/// type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
/// let mut a = RcWide::parse("1").unwrap();
/// let b = RcWide::parse("2").unwrap();
/// a += &b;
/// ```
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
mod shared_assign_refusal {}
