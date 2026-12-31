//! `quickcheck` support for [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
//! [`Wrapping`], and [`Saturating`].

use std::boxed::Box;

use ::quickcheck::{Arbitrary, Gen};
use typenum::NonZero;

use super::Choices;
use crate::{
  FitsBits, FixedBits, FixedNonZero, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Saturating, Uint, UintRepr, Wrapping,
  integer::Parts,
  layout::Token,
  sample::integer::{self, BitsChain, IntChain, UintChain},
  width::{IntCore, UintCore},
};

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for Uint<B, R>
where
  B: FitsBits<R> + 'static,
  R: UintRepr + Clone + 'static,
{
  /// Draws a `Uint` as the crate documentation describes. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    let inline = integer::uint::<B, R>(&mut Choices(g));
    Self::wrap(R::from_inline(&inline, Token::new()))
  }

  /// Shrinks toward zero using `quickcheck`'s integer halving sequence: `0`, then `x - x/2`,
  /// `x - x/4`, ... toward `x`, never yielding `x` itself.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(
      UintChain::new(*self.repr.inline(Token::new()), B::U32, true)
        .map(|candidate| Self::wrap(R::from_inline(&candidate, Token::new()))),
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for Int<B, R>
where
  B: FitsBits<R> + 'static,
  R: IntRepr + Clone + 'static,
{
  /// Draws an `Int` as the crate documentation describes. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    let inline = integer::int::<B, R>(&mut Choices(g));
    Self::wrap(R::from_inline(&inline, Token::new()))
  }

  /// Shrinks toward zero using `quickcheck`'s signed integer sequence: `0`, then `|x|` when
  /// negative and it fits (`x != MIN`), then `x - x/2`, `x - x/4`, ... toward `x`, never yielding
  /// `x` itself.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(
      IntChain::new(*self.repr.inline(Token::new()), B::U32, true)
        .map(|candidate| Self::wrap(R::from_inline(&candidate, Token::new()))),
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + NonZero + 'static,
  R: NonZeroUintRepr + 'static,
  R::Integer: 'static,
{
  /// Draws a `NonZeroUint` using the [`Uint`] generator, mapping zero to one.
  fn arbitrary(g: &mut Gen) -> Self {
    integer::nonzero_uint::<B, R>(&mut Choices(g))
  }

  /// Shrinks toward one using [`Uint`]'s halving sequence without zero.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    let inline = *Parts::integer(self).repr.inline(Token::new());
    Box::new(UintChain::new(inline, B::U32, false).map(|candidate| {
      let repr = <R::Integer as UintCore>::from_inline(&candidate, Token::new());
      <Self as FixedNonZero>::new(Uint::wrap(repr)).expect("nonzero uint shrink never yields zero")
    }))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + NonZero + 'static,
  R: NonZeroIntRepr + 'static,
  R::Integer: 'static,
{
  /// Draws a `NonZeroInt` using the [`Int`] generator, mapping zero to one (or `-1` at one bit).
  fn arbitrary(g: &mut Gen) -> Self {
    integer::nonzero_int::<B, R>(&mut Choices(g))
  }

  /// Shrinks toward one (or `-1` at one signed bit) using [`Int`]'s halving sequence without zero.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    let inline = *Parts::integer(self).repr.inline(Token::new());
    Box::new(IntChain::new(inline, B::U32, false).map(|candidate| {
      let repr = <R::Integer as IntCore>::from_inline(&candidate, Token::new());
      <Self as FixedNonZero>::new(Int::wrap(repr)).expect("nonzero int shrink never yields zero")
    }))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for FixedBits<B, R>
where
  B: FitsBits<R> + 'static,
  R: UintRepr + Clone + 'static,
{
  /// Draws a `FixedBits` with the same structured boundary and uniform distribution as
  /// [`FixedBytes`](crate::FixedBytes) at the same width.
  fn arbitrary(g: &mut Gen) -> Self {
    let inline = integer::bits::<B, R>(&mut Choices(g));
    Self::from_uint(Uint::wrap(R::from_inline(&inline, Token::new())))
  }

  /// Shrinks toward zero by clearing trailing non-zero bytes and trailing set bits of the last
  /// non-zero byte, matching [`FixedBytes`](crate::FixedBytes).
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(BitsChain::<B, R, R::Inline>::new(
      *self.as_uint().repr.inline(Token::new()),
    ))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<T> Arbitrary for Wrapping<T>
where
  T: Arbitrary,
{
  /// Draws an inner value `T` and wraps it in [`Wrapping`].
  #[inline]
  fn arbitrary(g: &mut Gen) -> Self {
    Self(T::arbitrary(g))
  }

  /// Delegates shrinking to `T`.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(self.0.shrink().map(Self))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<T> Arbitrary for Saturating<T>
where
  T: Arbitrary,
{
  /// Draws an inner value `T` and wraps it in [`Saturating`].
  #[inline]
  fn arbitrary(g: &mut Gen) -> Self {
    Self(T::arbitrary(g))
  }

  /// Delegates shrinking to `T`.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(self.0.shrink().map(Self))
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
