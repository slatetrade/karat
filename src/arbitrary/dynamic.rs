//! `arbitrary` support for [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

use ::arbitrary::{Arbitrary, MaxRecursionReached, Result, Unstructured};

use super::{Bytes, choice_bytes};
use crate::{
  DynamicDecimal, Scaled,
  decimal::is_growable,
  sample::dynamic::{self, GROWABLE_LARGE_CAP, GROWABLE_SMALL_CAP},
  traits::{FixedDecimal, VariableScale},
};

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, D, R> Arbitrary<'a> for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Draws a [`DynamicDecimal`] with edge values (1/8) or uniform digit-length values (7/8) and
  /// trailing zeros (1/4), paired with a scale in `0..=DIGITS` (7/8) or `-DIGITS..=2 * DIGITS`
  /// (1/8).
  ///
  /// For `GrowableDecimal`, generated digit lengths are capped at `min(DIGITS, 100)` (7/8) or
  /// `min(DIGITS, 1000)` (1/8), and scales use `min(DIGITS, 100)` as their bound. Scales near the
  /// extremes of `i32` are intentionally omitted so sums do not always overflow; construct those
  /// with [`VariableScale::from_parts`]. Empty input yields `0` at scale `0`.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let mut source = Bytes::new(u);
    let value = dynamic::dynamic_decimal::<D, R>(&mut source);
    source.finish(value)
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    let _ = depth;
    let digits = Self::DIGITS;
    let growable = is_growable::<Self>();
    let grow_choice = usize::from(growable && digits > GROWABLE_SMALL_CAP);
    let max_cap = if growable && digits > GROWABLE_LARGE_CAP {
      GROWABLE_LARGE_CAP
    } else {
      digits
    };
    let scale_cap = if growable && digits > GROWABLE_SMALL_CAP {
      GROWABLE_SMALL_CAP
    } else {
      digits
    };
    let lower = grow_choice + 2 + 1 + choice_bytes(scale_cap + 1);
    let max_cap_choice = choice_bytes(max_cap);
    let upper = grow_choice
      + 1
      + max_cap_choice
      + max_cap as usize
      + 1
      + max_cap_choice
      + usize::from(Self::SIGNED)
      + 1
      + choice_bytes(scale_cap * 3 + 1);
    (lower, Some(upper))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
impl<'a, D> Arbitrary<'a> for Scaled<D>
where
  D: FixedDecimal + Arbitrary<'a>,
{
  /// Draws an inner value `D` and a presentation scale in `0..=D::FRACTION` (7/8) or
  /// `D::FRACTION..=min(D::FRACTION + 8, u16::MAX)` (1/8). Empty input yields `D`'s empty-input
  /// value at scale `0`.
  fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
    let value = D::arbitrary(u)?;
    let mut source = Bytes::new(u);
    let scale = dynamic::scaled_scale(D::FRACTION, &mut source);
    source.finish(Self::new(value, scale))
  }

  fn size_hint(depth: usize) -> (usize, Option<usize>) {
    Self::try_size_hint(depth).unwrap_or_default()
  }

  fn try_size_hint(depth: usize) -> Result<(usize, Option<usize>), MaxRecursionReached> {
    let base = if D::FRACTION > u16::MAX as u32 {
      u16::MAX as u32
    } else {
      D::FRACTION
    };
    let ext_hi = if base.saturating_add(8) > u16::MAX as u32 {
      u16::MAX as u32
    } else {
      base + 8
    };
    let lo_bytes = choice_bytes(base + 1);
    let ext_bytes = choice_bytes(ext_hi - base + 1);
    let scale_min = 1
      + if lo_bytes < ext_bytes {
        lo_bytes
      } else {
        ext_bytes
      };
    let scale_max = 1
      + if lo_bytes > ext_bytes {
        lo_bytes
      } else {
        ext_bytes
      };
    Ok(::arbitrary::size_hint::and(
      D::try_size_hint(depth)?,
      (scale_min, Some(scale_max)),
    ))
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
