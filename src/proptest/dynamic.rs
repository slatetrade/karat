//! `proptest` support for [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

use core::{fmt, marker::PhantomData};

use ::proptest::{
  arbitrary::Arbitrary,
  strategy::{NewTree, Strategy, ValueTree},
  test_runner::TestRunner,
};

use super::Runner;
use crate::{
  DynamicDecimal, Scaled,
  sample::dynamic::{self, DynamicChain},
  traits::{FixedDecimal, VariableScale},
};

/// The strategy of [`DynamicDecimal<D, R>`](DynamicDecimal) (including `GrowableDecimal`), returned
/// by `any::<DynamicDecimal<D, R>>()`.
///
/// For `GrowableDecimal`, generated digit lengths are capped at `min(DIGITS, 100)` with probability
/// 7/8 and `min(DIGITS, 1000)` with probability 1/8, and scales use `min(DIGITS, 100)` as their
/// bound (7/8 in `0..=bound`, 1/8 in `-bound..=2 * bound`). Scales near the ends of `i32` are not
/// drawn so sums do not always overflow; use [`VariableScale::from_parts`] to test extreme scales.
/// Its value tree is a [`DynamicDecimalValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct DynamicDecimalStrategy<D, R> {
  _marker: PhantomData<fn() -> DynamicDecimal<D, R>>,
}

impl<D, R> fmt::Debug for DynamicDecimalStrategy<D, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("DynamicDecimalStrategy")
  }
}

impl<D, R> Clone for DynamicDecimalStrategy<D, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<D, R> Copy for DynamicDecimalStrategy<D, R> {}

impl<D, R> Strategy for DynamicDecimalStrategy<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Tree = DynamicDecimalValueTree<D, R>;
  type Value = DynamicDecimal<D, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner::new(runner);
    let value = dynamic::dynamic_decimal::<D, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(DynamicDecimalValueTree::new(value)),
    }
  }
}

/// The value tree of [`DynamicDecimal<D, R>`](DynamicDecimal) (including `GrowableDecimal`),
/// shrinking by zero at scale `0`, magnitude, scale `0`, and decimal truncation toward zero.
///
/// Each truncation keeps the first `1, 2, ..., d - 1` digits and lowers the scale by the digits
/// dropped (`rescale` with [`RoundingMode::Down`](crate::RoundingMode::Down)). Candidates that are
/// not strictly simpler or whose lowered scale does not fit `i32` are skipped, and the value
/// itself is never a candidate.
pub struct DynamicDecimalValueTree<D, R> {
  parent: DynamicDecimal<D, R>,
  current: DynamicDecimal<D, R>,
  cursor: Option<u32>,
  exhausted: bool,
}

impl<D, R> DynamicDecimalValueTree<D, R>
where
  DynamicDecimal<D, R>: Clone,
{
  /// Returns a tree starting at `value`.
  pub(crate) fn new(value: DynamicDecimal<D, R>) -> Self {
    Self {
      parent: value.clone(),
      current: value,
      cursor: None,
      exhausted: false,
    }
  }
}

impl<D, R> DynamicDecimalValueTree<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  /// Advances to the first valid shrink candidate of `parent` at or after `start`, or restores
  /// `parent` as exhausted if none remain.
  fn move_from(&mut self, start: u32) -> bool {
    let chain = DynamicChain::new(self.parent.clone());
    match chain.next_from(start) {
      Some((slot, candidate)) => {
        self.current = candidate;
        self.cursor = Some(slot);
        true
      }
      None => {
        self.current = self.parent.clone();
        self.cursor = None;
        self.exhausted = true;
        false
      }
    }
  }
}

impl<D, R> fmt::Debug for DynamicDecimalValueTree<D, R>
where
  DynamicDecimal<D, R>: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("DynamicDecimalValueTree")
      .field("parent", &self.parent)
      .field("current", &self.current)
      .field("cursor", &self.cursor)
      .field("exhausted", &self.exhausted)
      .finish()
  }
}

impl<D, R> Clone for DynamicDecimalValueTree<D, R>
where
  DynamicDecimal<D, R>: Clone,
{
  fn clone(&self) -> Self {
    Self {
      parent: self.parent.clone(),
      current: self.current.clone(),
      cursor: self.cursor,
      exhausted: self.exhausted,
    }
  }
}

impl<D, R> Copy for DynamicDecimalValueTree<D, R> where DynamicDecimal<D, R>: Copy {}

impl<D, R> ValueTree for DynamicDecimalValueTree<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Value = DynamicDecimal<D, R>;

  fn current(&self) -> DynamicDecimal<D, R> {
    self.current.clone()
  }

  fn simplify(&mut self) -> bool {
    let start = if self.cursor.is_some() {
      self.parent = self.current.clone();
      self.exhausted = false;
      1
    } else if self.exhausted {
      return false;
    } else {
      0
    };
    self.move_from(start)
  }

  fn complicate(&mut self) -> bool {
    match self.cursor {
      Some(slot) => {
        // Past the last candidate, this returns to the parent, which has failed, so the state
        // changes either way.
        self.move_from(slot + 1);
        true
      }
      None => false,
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<D, R> Arbitrary for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  type Parameters = ();
  type Strategy = DynamicDecimalStrategy<D, R>;

  fn arbitrary_with(_: ()) -> Self::Strategy {
    DynamicDecimalStrategy {
      _marker: PhantomData,
    }
  }
}

/// The strategy of [`Scaled<D>`](Scaled), returned by `any::<Scaled<D>>()`.
///
/// It draws an inner value from `S` and a presentation scale in `0..=FRACTION` with probability
/// 7/8 or `FRACTION..=min(FRACTION + 8, u16::MAX)` with probability 1/8. Its value tree is a
/// [`ScaledValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct ScaledStrategy<S> {
  inner: S,
}

impl<S: fmt::Debug> fmt::Debug for ScaledStrategy<S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ScaledStrategy")
      .field("inner", &self.inner)
      .finish()
  }
}

impl<S: Clone> Clone for ScaledStrategy<S> {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

impl<S: Copy> Copy for ScaledStrategy<S> {}

impl<S> Strategy for ScaledStrategy<S>
where
  S: Strategy,
  S::Value: FixedDecimal,
{
  type Tree = ScaledValueTree<S::Tree>;
  type Value = Scaled<S::Value>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let inner = self.inner.new_tree(runner)?;
    let mut source = Runner::new(runner);
    let scale = dynamic::scaled_scale(S::Value::FRACTION, &mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(ScaledValueTree::new(inner, scale)),
    }
  }
}

/// The value tree of [`Scaled<D>`](Scaled), shrinking the inner value `T` first and then shrinking
/// the presentation scale toward `0`.
pub struct ScaledValueTree<T> {
  inner: T,
  scale_lo: u16,
  scale_curr: u16,
  scale_prev: Option<u16>,
  tried_zero: bool,
  shrinking_scale: bool,
}

impl<T> ScaledValueTree<T> {
  /// Returns a tree wrapping `inner` with initial presentation scale `scale`.
  pub(crate) fn new(inner: T, scale: u16) -> Self {
    Self {
      inner,
      scale_lo: 0,
      scale_curr: scale,
      scale_prev: None,
      tried_zero: false,
      shrinking_scale: false,
    }
  }
}

impl<T: fmt::Debug> fmt::Debug for ScaledValueTree<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ScaledValueTree")
      .field("inner", &self.inner)
      .field("scale_curr", &self.scale_curr)
      .field("shrinking_scale", &self.shrinking_scale)
      .finish()
  }
}

impl<T: Clone> Clone for ScaledValueTree<T> {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      scale_lo: self.scale_lo,
      scale_curr: self.scale_curr,
      scale_prev: self.scale_prev,
      tried_zero: self.tried_zero,
      shrinking_scale: self.shrinking_scale,
    }
  }
}

impl<T: Copy> Copy for ScaledValueTree<T> {}

impl<T> ValueTree for ScaledValueTree<T>
where
  T: ValueTree,
{
  type Value = Scaled<T::Value>;

  fn current(&self) -> Scaled<T::Value> {
    Scaled::new(self.inner.current(), self.scale_curr)
  }

  fn simplify(&mut self) -> bool {
    if !self.shrinking_scale {
      if self.inner.simplify() {
        return true;
      }
      self.shrinking_scale = true;
    }
    if self.scale_curr <= self.scale_lo {
      // The current scale has failed, so there is nothing to go back to.
      self.scale_prev = None;
      return false;
    }
    self.scale_prev = Some(self.scale_curr);
    self.scale_curr = if !self.tried_zero {
      self.tried_zero = true;
      0
    } else {
      self.scale_lo + (self.scale_curr - self.scale_lo) / 2
    };
    true
  }

  fn complicate(&mut self) -> bool {
    if !self.shrinking_scale {
      return self.inner.complicate();
    }
    let Some(prev) = self.scale_prev else {
      return false;
    };
    self.scale_lo = self.scale_curr + 1;
    if self.scale_lo >= prev {
      // Restores the last failing scale, so the state changes; the next `simplify` stops on
      // `scale_curr <= scale_lo`.
      self.scale_curr = prev;
      self.scale_prev = None;
      return true;
    }
    self.scale_curr = self.scale_lo + (prev - self.scale_lo) / 2;
    true
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<D> Arbitrary for Scaled<D>
where
  D: FixedDecimal + Arbitrary,
{
  type Parameters = D::Parameters;
  type Strategy = ScaledStrategy<D::Strategy>;

  fn arbitrary_with(args: Self::Parameters) -> Self::Strategy {
    ScaledStrategy {
      inner: D::arbitrary_with(args),
    }
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
