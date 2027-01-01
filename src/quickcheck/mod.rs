//! `quickcheck` support: generation and shrinking for [`Decimal`], [`Scaled`](crate::Scaled),
//! [`DynamicDecimal`](crate::DynamicDecimal) (including `GrowableDecimal`), [`Rounded`], [`Float`],
//! [`RoundingMode`], [`Uint`](crate::Uint), [`Int`](crate::Int),
//! [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt),
//! [`FixedBits`](crate::FixedBits), [`FixedBytes`], [`FixedHash`], [`Wrapping`](crate::Wrapping),
//! and [`Saturating`](crate::Saturating).
//!
//! The choices come from `Gen::choose` over an identity table, which is uniform and stable across
//! `quickcheck` 1.x, not from the `Arbitrary` impls of the integers, which return extreme values a
//! tenth of the time. Shrinking returns the boxed iterator that the trait requires, the only
//! allocation of these impls.

// The trait returns a `Box`, and `quickcheck` uses the standard library, so every build of this
// module has it, whatever the features of this crate.
#[cfg(not(feature = "std"))]
extern crate std;

use core::iter;
pub(super) use std::boxed::Box;

use ::quickcheck::{Arbitrary, Gen};

use crate::{
  BytesRepr, Decimal, FitsBytes, FixedBytes, FixedHash, Float, FloatLayout, FloatRepr, Rounded,
  RoundingMode,
  float::{self, sample::Search},
  layout::{Layout, Storage, Token},
  sample::{self, BytesChain, Chain, MODES, Source},
};

mod integer;

/// `0..=511` in order, so that `Gen::choose` picks a uniform value below `n` from `INDEX[..n]`.
const INDEX: [u16; 512] = {
  let mut index = [0; 512];
  let mut i = 0;
  while i < index.len() {
    index[i] = i as u16;
    i += 1;
  }
  index
};

/// A source that draws from a `quickcheck` generator.
pub(super) struct Choices<'g>(pub(super) &'g mut Gen);

impl Source for Choices<'_> {
  fn below(&mut self, n: u32) -> u32 {
    // `choose` returns `None` only for an empty slice, and `n` is at least one.
    u32::from(*self.0.choose(&INDEX[..n as usize]).unwrap_or(&0))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<I, F, R> Arbitrary for Decimal<I, F, R>
where
  R: Storage + 'static,
  I: 'static,
  F: 'static,
  (I, F): Layout<R>,
{
  /// Draws a decimal as the crate documentation describes. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    let coeff = sample::coefficient::<I, F, R>(&mut Choices(g));
    // The coefficient has at most the digits of the type.
    Decimal::from_coeff(R::from_twin(coeff, Token::new()))
  }

  /// Returns zero, then the magnitude of a negative value, then the value truncated toward zero to
  /// its first digit, its first two digits, and so on: each simpler than the value, which is never
  /// among them. The iterator is boxed, as the trait requires.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    // The chain holds the twin of the coefficient, so that nothing of the storage is cloned
    // before a candidate is made.
    Box::new(Chain::<I, F, R, R::Inline>::new(
      self.repr.twin(Token::new()),
    ))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl Arbitrary for RoundingMode {
  /// Chooses a mode uniformly.
  fn arbitrary(g: &mut Gen) -> Self {
    sample::mode(&mut Choices(g))
  }

  /// Returns the modes before this one in the order `Down`, `Up`, `Ceiling`, `Floor`, `HalfUp`,
  /// `HalfDown`, `HalfEven`, `Up05`, so shrinking moves toward [`Down`](RoundingMode::Down).
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    let mode = *self;
    let before = MODES
      .iter()
      .copied()
      .take_while(move |&other| other != mode);
    Box::new(before)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for FixedBytes<B, R>
where
  B: FitsBytes<R> + 'static,
  R: BytesRepr + 'static,
{
  /// Draws a `FixedBytes` with probability 1/8 structured boundary values and probability 7/8
  /// uniform canonical bytes. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    let inline = sample::bytes::<B, R>(&mut Choices(g));
    FixedBytes::wrap(R::from_inline(&inline, Token::new()))
  }

  /// Shrinks toward zero by clearing trailing non-zero bytes and trailing set bits of the last
  /// non-zero byte.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(BytesChain::<B, R, R::Inline>::new(
      *self.repr.inline(Token::new()),
    ))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<B, R> Arbitrary for FixedHash<B, R>
where
  B: FitsBytes<R> + 'static,
  R: BytesRepr + 'static,
{
  /// Draws a `FixedHash` with the same boundary and uniform distribution as [`FixedBytes`].
  fn arbitrary(g: &mut Gen) -> Self {
    Self::from_fixed_bytes(FixedBytes::<B, R>::arbitrary(g))
  }

  /// Shrinks toward zero by clearing trailing non-zero bytes and trailing set bits of the last
  /// non-zero byte.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(
      BytesChain::<B, R, R::Inline>::new(*self.bytes.repr.inline(Token::new()))
        .map(Self::from_fixed_bytes),
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<D, P> Arbitrary for Rounded<D, P>
where
  D: Arbitrary,
  P: 'static,
{
  /// Draws an inner value `D` and wraps it with policy `P`.
  #[inline]
  fn arbitrary(g: &mut Gen) -> Self {
    Self::new(D::arbitrary(g))
  }

  /// Delegates shrinking to `D`.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(self.as_inner().shrink().map(Self::new))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<E, M, C, R> Arbitrary for Float<E, M, C, R>
where
  E: 'static,
  M: 'static,
  C: 'static,
  R: FloatRepr + 'static,
  (E, M, C): FloatLayout<R>,
{
  /// Draws a float as the crate documentation describes. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    float::sample::float(&mut Choices(g))
  }

  /// Shrinks a float toward zero, and a number toward few significant bits and toward one.
  ///
  /// Returns, in this order and without the value itself: `+0`; for a NaN the default NaN, for an
  /// infinity `+∞` and then the largest number of its sign, and for an [`X87`](crate::X87)
  /// pseudo-denormal the canonical encoding of its value; for a number the highest set bit of its
  /// significand alone, then its two highest, and so on; the magnitude of a negative number; and
  /// the number with the exponent 0 and then with exponents ever nearer to its own, each halfway
  /// from the last one. Each is simpler than the value, which is never among them. The iterator is
  /// boxed, as the trait requires.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    let mut search = Search::new(self.repr.word(Token::new()));
    // As if every candidate passed: the trait does not say which do.
    Box::new(iter::from_fn(move || {
      search
        .passed::<(E, M, C)>()
        .then(|| Self::wrap(R::from_word(search.current, Token::new())))
    }))
  }
}

mod dynamic;

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
