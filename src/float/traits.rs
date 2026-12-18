//! Standard operator implementations for [`Float`].

use core::{cmp::Ordering, ops::Neg};

use super::{
  Float,
  format::{FloatLayout, FloatRepr},
  word,
};
use crate::layout::Token;

/// Dispatches a kernel on one or more `Float<E, M, C, R>` operands through `FloatCore::word`.
macro_rules! repr_kernel {
  ($kernel:ident($($value:expr),+)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.repr.word(Token::new()) as u32),+)
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.repr.word(Token::new())),+)
    }
  };
}

/// Dispatches a word-returning kernel on one or more `Float<E, M, C, R>` operands through
/// `FloatCore::word`, returning the result word as a `u128`.
macro_rules! repr_kernel_word {
  ($kernel:ident($($value:expr),+)) => {
    if Self::BITS <= u32::BITS {
      word::small::$kernel::<(E, M, C)>($($value.repr.word(Token::new()) as u32),+) as u128
    } else {
      word::wide::$kernel::<(E, M, C)>($($value.repr.word(Token::new())),+)
    }
  };
}

impl<E, M, C, R> Neg for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Self;

  #[inline]
  fn neg(self) -> Self {
    Self::wrap(R::from_word(repr_kernel_word!(neg(self)), Token::new()))
  }
}

impl<E, M, C, R> Neg for &Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Output = Float<E, M, C, R>;

  #[inline]
  fn neg(self) -> Float<E, M, C, R> {
    let word = if Float::<E, M, C, R>::BITS <= u32::BITS {
      word::small::neg::<(E, M, C)>(self.repr.word(Token::new()) as u32) as u128
    } else {
      word::wide::neg::<(E, M, C)>(self.repr.word(Token::new()))
    };
    Float::wrap(R::from_word(word, Token::new()))
  }
}

impl<E, M, C, R> PartialEq for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    repr_kernel!(eq(self, other))
  }
}

impl<E, M, C, R> PartialOrd for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    repr_kernel!(partial_cmp(self, other))
  }
}
