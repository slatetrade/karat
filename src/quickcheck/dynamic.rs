//! `quickcheck` support for [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

use ::quickcheck::{Arbitrary, Gen};

use super::{Box, Choices};
use crate::{
  DynamicDecimal, Scaled,
  sample::dynamic::{self, DynamicChain},
  traits::{FixedDecimal, VariableScale},
};

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<D, R> Arbitrary for DynamicDecimal<D, R>
where
  Self: VariableScale + 'static,
{
  /// Draws a [`DynamicDecimal`] with edge values (1/8) or uniform digit-length values (7/8) and
  /// trailing zeros (1/4), paired with a scale in `0..=DIGITS` (7/8) or `-DIGITS..=2 * DIGITS`
  /// (1/8).
  ///
  /// For `GrowableDecimal`, generated digit lengths are capped at `min(DIGITS, 100)` (7/8) or
  /// `min(DIGITS, 1000)` (1/8), and scales use `min(DIGITS, 100)` as their bound. Scales near the
  /// extremes of `i32` are omitted so sums do not always overflow; use [`VariableScale::from_parts`]
  /// for extreme scales. The size of `g` is not used.
  fn arbitrary(g: &mut Gen) -> Self {
    dynamic::dynamic_decimal::<D, R>(&mut Choices(g))
  }

  /// Shrinks toward `0` at scale `0`, then magnitude, then scale `0`, then decimal truncations
  /// toward zero with lowered scales (`rescale` with [`RoundingMode::Down`](crate::RoundingMode::Down)).
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    Box::new(DynamicChain::new(self.clone()))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "quickcheck")))]
impl<D> Arbitrary for Scaled<D>
where
  D: FixedDecimal + Arbitrary,
{
  /// Draws an inner value `D` and a presentation scale in `0..=D::FRACTION` (7/8) or
  /// `D::FRACTION..=min(D::FRACTION + 8, u16::MAX)` (1/8).
  fn arbitrary(g: &mut Gen) -> Self {
    let value = D::arbitrary(g);
    let scale = dynamic::scaled_scale(D::FRACTION, &mut Choices(g));
    Self::new(value, scale)
  }

  /// Shrinks the inner value `D` first, then shrinks the presentation scale toward `0`.
  fn shrink(&self) -> Box<dyn Iterator<Item = Self>> {
    let scale = self.scale();
    let value_shrinks = self.value().shrink().map(move |v| Self::new(v, scale));
    let val = self.value().clone();
    let scale_shrinks = scale.shrink().map(move |s| Self::new(val.clone(), s));
    Box::new(value_shrinks.chain(scale_shrinks))
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
