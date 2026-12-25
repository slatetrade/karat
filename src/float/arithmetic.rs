//! Arithmetic operators and iterator folds for [`Float`].

use core::{
  iter::{Product, Sum},
  ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Rem, RemAssign, Sub, SubAssign},
};

use super::{
  Float,
  format::{FloatLayout, FloatRepr, NanEncoding},
  traits::FloatNan,
};
use crate::RoundingMode;

/// Implements the operator `$op` in its four forms of values and references, and its assignment
/// `$assign` for a value and a reference, by `$function` of references to the two operands, which
/// takes `$mode` after them if there is one.
macro_rules! float_operator {
  (
    $op:ident $method:ident, $assign:ident $assign_method:ident, $function:path $(, $mode:expr)?
  ) => {
    impl<E, M, C: NanEncoding, R> $op for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      type Output = Self;

      #[inline]
      fn $method(self, rhs: Self) -> Self {
        $function(&self, &rhs $(, $mode)?)
      }
    }

    impl<E, M, C: NanEncoding, R> $op<&Float<E, M, C, R>> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      type Output = Self;

      #[inline]
      fn $method(self, rhs: &Self) -> Self {
        $function(&self, rhs $(, $mode)?)
      }
    }

    impl<E, M, C: NanEncoding, R> $op<Float<E, M, C, R>> for &Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      type Output = Float<E, M, C, R>;

      #[inline]
      fn $method(self, rhs: Float<E, M, C, R>) -> Float<E, M, C, R> {
        $function(self, &rhs $(, $mode)?)
      }
    }

    impl<E, M, C: NanEncoding, R> $op<&Float<E, M, C, R>> for &Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      type Output = Float<E, M, C, R>;

      #[inline]
      fn $method(self, rhs: &Float<E, M, C, R>) -> Float<E, M, C, R> {
        $function(self, rhs $(, $mode)?)
      }
    }

    impl<E, M, C: NanEncoding, R> $assign for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      #[inline]
      fn $assign_method(&mut self, rhs: Self) {
        *self = $function(self, &rhs $(, $mode)?);
      }
    }

    impl<E, M, C: NanEncoding, R> $assign<&Float<E, M, C, R>> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      #[inline]
      fn $assign_method(&mut self, rhs: &Self) {
        *self = $function(self, rhs $(, $mode)?);
      }
    }
  };
}

float_operator!(Add add, AddAssign add_assign, FloatNan::add_round, RoundingMode::HalfEven);
float_operator!(Sub sub, SubAssign sub_assign, FloatNan::sub_round, RoundingMode::HalfEven);
float_operator!(Mul mul, MulAssign mul_assign, FloatNan::mul_round, RoundingMode::HalfEven);
float_operator!(Div div, DivAssign div_assign, FloatNan::div_round, RoundingMode::HalfEven);
float_operator!(Rem rem, RemAssign rem_assign, Float::rem_toward_zero);

impl<E, M, C: NanEncoding, R> Sum for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Adds the values in order, from `-0`, rounding each step to nearest, ties to even, as the sum
  /// of `f32` values does. The sum of no values is `-0`.
  #[inline]
  fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
    // `-0` is the zero that leaves every value as it is, `-0` included.
    iter.fold(Self::NEG_ZERO, |total, value| total + value)
  }
}

impl<'a, E, M, C: NanEncoding, R> Sum<&'a Float<E, M, C, R>> for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Adds the values in order, from `-0`, rounding each step to nearest, ties to even, as the sum
  /// of `f32` values does. The sum of no values is `-0`.
  #[inline]
  fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
    iter.fold(Self::NEG_ZERO, |total, value| total + value)
  }
}

impl<E, M, C: NanEncoding, R> Product for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Multiplies the values in order, from 1, rounding each step to nearest, ties to even, as the
  /// product of `f32` values does.
  #[inline]
  fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
    iter.fold(Self::ONE, |total, value| total * value)
  }
}

impl<'a, E, M, C: NanEncoding, R> Product<&'a Float<E, M, C, R>> for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Multiplies the values in order, from 1, rounding each step to nearest, ties to even, as the
  /// product of `f32` values does.
  #[inline]
  fn product<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
    iter.fold(Self::ONE, |total, value| total * value)
  }
}
