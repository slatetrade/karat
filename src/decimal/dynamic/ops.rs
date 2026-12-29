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
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{DynamicDecimal, DynamicDecimalError, rows::dynamic_rows};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use super::{
  add::{combine_b32, combine_b64, combine_u128},
  mul::{product_b32, product_b64, product_u128},
  rem::{try_rem_b32, try_rem_b64, try_rem_u128},
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_unsigned_u32_small, load_unsigned_u64_small,
    pack_u32_small, pack_u64_small,
  },
};
use crate::{
  Int, Uint,
  decimal::ops::overflow,
  layout::Layout,
  width::{Canonical, FillsRepr},
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::{
  int,
  integer::{ArrayInteger, FromLimbs},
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
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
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

/// Computes exact wide `u32`-limb binary parts without allocating.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[inline]
const fn binary_parts_b32<const N: usize, const N1: usize, const N2: usize>(
  op: BinaryOp,
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  match op {
    BinaryOp::Add => combine_b32::<N, N1>(signed, lhs, rhs, false, max_digits, max_mag),
    BinaryOp::Sub => combine_b32::<N, N1>(signed, lhs, rhs, true, max_digits, max_mag),
    BinaryOp::Mul => product_b32::<N>(signed, lhs, rhs, max_mag),
    BinaryOp::Rem => try_rem_b32::<N, N2>(signed, lhs, rhs, max_digits),
  }
}

/// Computes exact wide `u64`-limb binary parts without allocating.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[inline]
const fn binary_parts_b64<const N: usize, const N1: usize, const N2: usize>(
  op: BinaryOp,
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  match op {
    BinaryOp::Add => combine_b64::<N, N1>(signed, lhs, rhs, false, max_digits, max_mag),
    BinaryOp::Sub => combine_b64::<N, N1>(signed, lhs, rhs, true, max_digits, max_mag),
    BinaryOp::Mul => product_b64::<N>(signed, lhs, rhs, max_mag),
    BinaryOp::Rem => try_rem_b64::<N, N2>(signed, lhs, rhs, max_digits),
  }
}

/// Emits `Add`, `Sub`, `Mul`, `Rem`, their `*Assign` counterparts, signed `Neg`, and `Sum` for an
/// inline (`Copy`) dynamic decimal row.
macro_rules! impl_inline_ops_body {
  (
    [$($generics:tt)*] $self_ty:ty, $sign:ident, [$($where_clause:tt)*]
  ) => {
    impl_inline_ops_body!(
      @binary [$($generics)*] $self_ty, [$($where_clause)*],
      Add, add, AddAssign, add_assign, try_add, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary [$($generics)*] $self_ty, [$($where_clause)*],
      Sub, sub, SubAssign, sub_assign, try_sub, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary [$($generics)*] $self_ty, [$($where_clause)*],
      Mul, mul, MulAssign, mul_assign, try_mul, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits."
    );
    impl_inline_ops_body!(
      @binary [$($generics)*] $self_ty, [$($where_clause)*],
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
    @binary [$($generics:tt)*] $self_ty:ty, [$($where_clause:tt)*],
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
        match self.$checked(&rhs) {
          Ok(value) => *self = value,
          Err(err) => panic_op($op, err),
        }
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
        match self.$checked(rhs) {
          Ok(value) => *self = value,
          Err(err) => panic_op($op, err),
        }
      }
    }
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
      [D] DynamicDecimal<D, $repr>, $sign, [(D, U0): Layout<$repr>]
    );
  )+};
}

macro_rules! impl_array_ops {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_ops!(@row $bound, $sign, $int, $limb, $n, $cap);
  )+};
  (@row layout, $sign:ident, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    impl_inline_ops_body!(
      [D, B] DynamicDecimal<D, $int<B, [$limb; $n]>>, $sign,
      [B: FillsRepr<[$limb; $n]>, (D, U0): Layout<$int<B, [$limb; $n]>>]
    );
  };
  (@row cap, $sign:ident, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    impl_inline_ops_body!(
      [D, B] DynamicDecimal<D, $int<B, [$limb; $n]>>, $sign,
      [
        B: FillsRepr<[$limb; $n]>,
        D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>
      ]
    );
  };
}

/// Computes binary parts and folds for heap storages without allocating intermediate results.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! heap_parts {
  (
    @binary small, signed, u32, $bits:literal, $n:literal, $_n1:literal, $_n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    binary_parts_u128($op, (a_neg, a_mag, $a_scale), (b_neg, b_mag, $b_scale), true, $digits, $max_mag)
      .map(|(neg, mag, scale)| (pack_u32_small::<$n>(neg, mag), scale))
  }};
  (
    @binary small, unsigned, u32, $_bits:literal, $n:literal, $_n1:literal, $_n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    binary_parts_u128($op, (a_neg, a_mag, $a_scale), (b_neg, b_mag, $b_scale), false, $digits, $max_mag)
      .map(|(neg, mag, scale)| (pack_u32_small::<$n>(neg, mag), scale))
  }};
  (
    @binary small, signed, u64, $bits:literal, $n:literal, $_n1:literal, $_n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    binary_parts_u128($op, (a_neg, a_mag, $a_scale), (b_neg, b_mag, $b_scale), true, $digits, $max_mag)
      .map(|(neg, mag, scale)| (pack_u64_small::<$n>(neg, mag), scale))
  }};
  (
    @binary small, unsigned, u64, $_bits:literal, $n:literal, $_n1:literal, $_n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    binary_parts_u128($op, (a_neg, a_mag, $a_scale), (b_neg, b_mag, $b_scale), false, $digits, $max_mag)
      .map(|(neg, mag, scale)| (pack_u64_small::<$n>(neg, mag), scale))
  }};
  (
    @binary wide, $sign:ident, u32, $_bits:literal, $n:literal, $n1:literal, $n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {
    binary_parts_b32::<$n, $n1, $n2>(
      $op,
      heap_parts!(@is_signed $sign),
      ($a, $a_scale),
      ($b, $b_scale),
      $digits,
      &$max_mag,
    )
  };
  (
    @binary wide, $sign:ident, u64, $_bits:literal, $n:literal, $n1:literal, $n2:literal,
    $op:expr, $a:expr, $a_scale:expr, $b:expr, $b_scale:expr, $digits:expr, $max_mag:expr
  ) => {
    binary_parts_b64::<$n, $n1, $n2>(
      $op,
      heap_parts!(@is_signed $sign),
      ($a, $a_scale),
      ($b, $b_scale),
      $digits,
      &$max_mag,
    )
  };
  (
    @fold $pointer:ident, $int:ident, small, signed, u32, $bits:literal, $n:literal, $_n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let first_limbs = <$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let (mut acc_neg, mut acc_mag) = load_signed_u32_small(first_limbs, $bits);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (b_neg, b_mag) = load_signed_u32_small(rhs_limbs, $bits);
      match combine_u128(
        (acc_neg, acc_mag, acc_scale),
        (b_neg, b_mag, rhs.scale),
        false,
        true,
        $digits,
        $max_mag,
      ) {
        Ok((n, m, s)) => {
          acc_neg = n;
          acc_mag = m;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (pack_u32_small::<$n>(acc_neg, acc_mag), acc_scale)
  }};
  (
    @fold $pointer:ident, $int:ident, small, unsigned, u32, $_bits:literal, $n:literal, $_n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let first_limbs = <$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let (mut acc_neg, mut acc_mag) = load_unsigned_u32_small(first_limbs);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (b_neg, b_mag) = load_unsigned_u32_small(rhs_limbs);
      match combine_u128(
        (acc_neg, acc_mag, acc_scale),
        (b_neg, b_mag, rhs.scale),
        false,
        false,
        $digits,
        $max_mag,
      ) {
        Ok((n, m, s)) => {
          acc_neg = n;
          acc_mag = m;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (pack_u32_small::<$n>(acc_neg, acc_mag), acc_scale)
  }};
  (
    @fold $pointer:ident, $int:ident, small, signed, u64, $bits:literal, $n:literal, $_n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let first_limbs = <$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let (mut acc_neg, mut acc_mag) = load_signed_u64_small(first_limbs, $bits);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (b_neg, b_mag) = load_signed_u64_small(rhs_limbs, $bits);
      match combine_u128(
        (acc_neg, acc_mag, acc_scale),
        (b_neg, b_mag, rhs.scale),
        false,
        true,
        $digits,
        $max_mag,
      ) {
        Ok((n, m, s)) => {
          acc_neg = n;
          acc_mag = m;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (pack_u64_small::<$n>(acc_neg, acc_mag), acc_scale)
  }};
  (
    @fold $pointer:ident, $int:ident, small, unsigned, u64, $_bits:literal, $n:literal, $_n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let first_limbs = <$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let (mut acc_neg, mut acc_mag) = load_unsigned_u64_small(first_limbs);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (b_neg, b_mag) = load_unsigned_u64_small(rhs_limbs);
      match combine_u128(
        (acc_neg, acc_mag, acc_scale),
        (b_neg, b_mag, rhs.scale),
        false,
        false,
        $digits,
        $max_mag,
      ) {
        Ok((n, m, s)) => {
          acc_neg = n;
          acc_mag = m;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (pack_u64_small::<$n>(acc_neg, acc_mag), acc_scale)
  }};
  (
    @fold $pointer:ident, $int:ident, wide, $sign:ident, u32, $_bits:literal, $n:literal, $n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let mut acc_limbs =
      *<$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u32; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      match combine_b32::<$n, $n1>(
        heap_parts!(@is_signed $sign),
        (&acc_limbs, acc_scale),
        (rhs_limbs, rhs.scale),
        false,
        $digits,
        &$max_mag,
      ) {
        Ok((l, s)) => {
          acc_limbs = l;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (acc_limbs, acc_scale)
  }};
  (
    @fold $pointer:ident, $int:ident, wide, $sign:ident, u64, $_bits:literal, $n:literal, $n1:literal,
    $first:expr, $iter:ident, $digits:expr, $max_mag:expr
  ) => {{
    let mut acc_limbs =
      *<$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&$first.coefficient);
    let mut acc_scale = $first.scale;
    for item in $iter {
      let rhs = core::borrow::Borrow::<Self>::borrow(&item);
      let rhs_limbs = <$int<B, $pointer<[u64; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      match combine_b64::<$n, $n1>(
        heap_parts!(@is_signed $sign),
        (&acc_limbs, acc_scale),
        (rhs_limbs, rhs.scale),
        false,
        $digits,
        &$max_mag,
      ) {
        Ok((l, s)) => {
          acc_limbs = l;
          acc_scale = s;
        }
        Err(err) => panic_op(BinaryOp::Add, err),
      }
    }
    (acc_limbs, acc_scale)
  }};
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
}

/// Emits operators for `Box<[L; N]>` dynamic decimal rows, reusing owned `Box` allocations on
/// success and mutating targets in place only after validation succeeds.
#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! impl_box_ops_body {
  (
    [$cfg:meta], $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident, $tier:ident,
    $n:literal, $n1:literal, $n2:literal, [$($where_clause:tt)*]
  ) => {
    impl_box_ops_body!(
      @binary [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Add, add, AddAssign, add_assign, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Sub, sub, SubAssign, sub_assign, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Mul, mul, MulAssign, mul_assign, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without allocating or mutating."
    );
    impl_box_ops_body!(
      @binary [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Rem, rem, RemAssign, rem_assign, BinaryOp::Rem,
      "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`, reusing an owned `Box` when available.\n\n# Panics\n\nPanics in every build if `rhs` is zero, without allocating or mutating."
    );
    impl_box_ops_body!(@neg [$cfg], $sign, $int, $limb, $mod, $n, [$($where_clause)*]);

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Sum for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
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
        let (limbs, scale) = heap_parts!(
          @fold Box, $int, $tier, $sign, $limb, $bits, $n, $n1,
          first, iter, Self::DIGITS, Self::MAX_MAG
        );
        first.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<'a, D, B> Sum<&'a DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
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
        let (limbs, scale) = heap_parts!(
          @fold Box, $int, $tier, $sign, $limb, $bits, $n, $n1,
          first, iter, Self::DIGITS, Self::MAX_MAG
        );
        Self::from_valid_parts(
          <$int<B, Box<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (
    @binary [$cfg:meta], $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal, $n1:literal, $n2:literal, [$($where_clause:tt)*],
    $trait:ident, $method:ident, $assign_trait:ident, $assign_method:ident, $op:expr, $doc:literal
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: Self) -> Self {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<&DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Self) -> Self {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>>
      for &DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>) -> Self::Output {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, Box<[$limb; $n]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, Box<[$limb; $n]>>>::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        rhs.reuse_valid_parts(limbs, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<&DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>>
      for &DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>) -> Self::Output {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, Box<[$limb; $n]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, Box<[$limb; $n]>>>::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, Box<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $assign_trait for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.store_valid_parts(&limbs, scale);
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $assign_trait<&DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>>
      for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        let a = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        self.store_valid_parts(&limbs, scale);
      }
    }
  };
  (
    @neg [$cfg:meta], signed, $int:ident, $limb:ident, $mod:ident, $n:literal,
    [$($where_clause:tt)*]
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Neg for DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      /// Reverses the sign while preserving `self.scale()`, reusing `self`'s `Box`.
      #[inline]
      fn neg(self) -> Self {
        let limbs = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        let scale = self.scale;
        self.reuse_valid_parts(out, scale)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Neg for &DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, Box<[$limb; $n]>>>;

      /// Reverses the sign while preserving `self.scale()`, allocating a new `Box`.
      #[inline]
      fn neg(self) -> Self::Output {
        let limbs = <$int<B, Box<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        DynamicDecimal::from_valid_parts(
          <$int<B, Box<[$limb; $n]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }
  };
  (
    @neg [$cfg:meta], unsigned, $_int:ident, $_limb:ident, $_mod:ident, $_n:literal,
    [$($where_clause:tt)*]
  ) => {};
}

/// Emits operators for shared heap storages (`Rc`, `Arc`, `triomphe::Arc`): no compound
/// assignments, fresh allocation for every result, zero allocation on panic.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_shared_ops_body {
  (
    $pointer:ident, [$cfg:meta], $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident,
    $tier:ident, $n:literal, $n1:literal, $n2:literal, [$($where_clause:tt)*]
  ) => {
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Add, add, BinaryOp::Add,
      "Computes the exact sum `self + rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if the exact aligned sum exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Sub, sub, BinaryOp::Sub,
      "Computes the exact difference `self - rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if the exact aligned difference is negative on an unsigned storage or exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Mul, mul, BinaryOp::Mul,
      "Computes the exact product `self * rhs` at `self.scale() + rhs.scale()` in a fresh allocation.\n\n# Panics\n\nPanics in every build if `self.scale() + rhs.scale()` overflows `i32` or the exact product exceeds `DIGITS` coefficient digits, without allocating."
    );
    impl_shared_ops_body!(
      @binary $pointer, [$cfg], $sign, $int, $bits, $limb, $tier, $n, $n1, $n2, [$($where_clause)*],
      Rem, rem, BinaryOp::Rem,
      "Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())` in a fresh allocation.\n\n# Panics\n\nPanics in every build if `rhs` is zero, without allocating."
    );
    impl_shared_ops_body!(@neg $pointer, [$cfg], $sign, $int, $limb, $mod, $n, [$($where_clause)*]);

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Sum for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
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
        let (limbs, scale) = heap_parts!(
          @fold $pointer, $int, $tier, $sign, $limb, $bits, $n, $n1,
          first, iter, Self::DIGITS, Self::MAX_MAG
        );
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<'a, D, B> Sum<&'a DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>>
      for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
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
        let (limbs, scale) = heap_parts!(
          @fold $pointer, $int, $tier, $sign, $limb, $bits, $n, $n1,
          first, iter, Self::DIGITS, Self::MAX_MAG
        );
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (
    @binary $pointer:ident, [$cfg:meta], $sign:ident, $int:ident, $bits:literal, $limb:ident,
    $tier:ident, $n:literal, $n1:literal, $n2:literal, [$($where_clause:tt)*],
    $trait:ident, $method:ident, $op:expr, $doc:literal
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: Self) -> Self {
        let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<&DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>>
      for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Self) -> Self {
        let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale, Self::DIGITS, Self::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>>
      for &DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>) -> Self::Output {
        let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; $n]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; $n]>>>::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> $trait<&DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>>
      for &DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>;

      #[doc = $doc]
      #[inline]
      #[track_caller]
      fn $method(self, rhs: &DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>) -> Self::Output {
        let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
        let (limbs, scale) = match heap_parts!(
          @binary $tier, $sign, $limb, $bits, $n, $n1, $n2,
          $op, a, self.scale, b, rhs.scale,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; $n]>>>::DIGITS,
          DynamicDecimal::<D, $int<B, $pointer<[$limb; $n]>>>::MAX_MAG
        ) {
          Ok(parts) => parts,
          Err(err) => panic_op($op, err),
        };
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
          scale,
        )
      }
    }
  };
  (
    @neg $pointer:ident, [$cfg:meta], signed, $int:ident, $limb:ident, $mod:ident, $n:literal,
    [$($where_clause:tt)*]
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Neg for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = Self;

      /// Reverses the sign while preserving `self.scale()` in a fresh allocation.
      #[inline]
      fn neg(self) -> Self {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        Self::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> Neg for &DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      $($where_clause)*
    {
      type Output = DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>;

      /// Reverses the sign while preserving `self.scale()` in a fresh allocation.
      #[inline]
      fn neg(self) -> Self::Output {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        let out = int::signed::$mod::neg(limbs);
        DynamicDecimal::from_valid_parts(
          <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
          self.scale,
        )
      }
    }
  };
  (
    @neg $_pointer:ident, [$cfg:meta], unsigned, $_int:ident, $_limb:ident, $_mod:ident, $_n:literal,
    [$($where_clause:tt)*]
  ) => {};
}

#[cfg(any(feature = "std", feature = "alloc"))]
macro_rules! impl_box_ops {
  (
    $_pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_box_ops!(
      @row [$cfg], $bound, $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2, $cap
    );
  )+};
  (
    @row [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident,
    $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident
  ) => {
    impl_box_ops_body!(
      [$cfg], $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2,
      [B: FillsRepr<[$limb; $n]>, (D, U0): Layout<$int<B, Box<[$limb; $n]>>>]
    );
  };
  (
    @row [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal, $limb:ident, $mod:ident,
    $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident
  ) => {
    impl_box_ops_body!(
      [$cfg], $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2,
      [
        B: FillsRepr<[$limb; $n]>,
        D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>
      ]
    );
  };
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_shared_ops {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_shared_ops!(
      @row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2, $cap
    );
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal, $limb:ident,
    $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident
  ) => {
    impl_shared_ops_body!(
      $pointer, [$cfg], $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2,
      [B: FillsRepr<[$limb; $n]>, (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>]
    );
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal, $limb:ident,
    $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident
  ) => {
    impl_shared_ops_body!(
      $pointer, [$cfg], $sign, $int, $bits, $limb, $mod, $tier, $n, $n1, $n2,
      [
        B: FillsRepr<[$limb; $n]>,
        D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>
      ]
    );
  };
}

dynamic_rows!(@natives impl_native_ops);
dynamic_rows!(@arrays impl_array_ops);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_box_ops, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_shared_ops, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_shared_ops,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_shared_ops,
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
