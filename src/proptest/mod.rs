//! `proptest` support: [`Arbitrary`] for [`Decimal`], [`RoundingMode`], [`FixedBytes`], and
//! [`FixedHash`], together with their strategies and value trees.
//!
//! `any::<Decimal<I, F, R>>()` returns a [`DecimalStrategy`], which draws values from the runner's
//! random number generator as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
//! describes. Its [`DecimalValueTree`] shrinks a failing value by decimal truncation: it tries
//! zero, then the magnitude of a negative value, then the value truncated toward zero to its first
//! digit, its first two digits, and so on, and continues from the first candidate that fails.
//! Shrinking stops at a failing value none of whose candidates fail, which is not necessarily the
//! smallest failing value. `any::<RoundingMode>()` chooses a mode uniformly and shrinks toward
//! [`Down`](RoundingMode::Down).
//!
//! `any::<FixedBytes<B, R>>()` and `any::<FixedHash<B, R>>()` return [`FixedBytesStrategy`] and
//! [`FixedHashStrategy`], drawing structured boundary values with probability 1/8 and uniform
//! canonical bytes with probability 7/8. [`FixedBytesValueTree`] and [`FixedHashValueTree`] shrink
//! failing values by clearing trailing non-zero bytes and bits toward zero.
//!
//! The feature enables the `std` feature of `proptest`.

use core::{fmt, marker::PhantomData};

use ::proptest::{
  arbitrary::Arbitrary,
  sample::{Select, select},
  strategy::{NewTree, Strategy, ValueTree},
  test_runner::{Reason, TestRunner},
};

use crate::{
  BytesRepr, Decimal, FitsBytes, FixedBytes, FixedHash, Rounded, RoundingMode,
  layout::{Layout, Storage, Token},
  sample::{self, BytesMarker, Chain, DecimalMarker, MODES, Source, bytes_shrink_candidate},
};

/// The strategy of [`Decimal<I, F, R>`](Decimal), which `any::<Decimal<I, F, R>>()` returns.
///
/// It draws values as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
/// describes, and its value tree is a [`DecimalValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct DecimalStrategy<I, F, R> {
  decimal: DecimalMarker<I, F, R>,
}

impl<I, F, R> fmt::Debug for DecimalStrategy<I, F, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("DecimalStrategy")
  }
}

impl<I, F, R> Clone for DecimalStrategy<I, F, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<I, F, R> Copy for DecimalStrategy<I, F, R> {}

impl<I, F, R> Strategy for DecimalStrategy<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Tree = DecimalValueTree<I, F, R>;
  type Value = Decimal<I, F, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner {
      runner,
      reason: None,
    };
    let coeff = sample::coefficient::<I, F, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(DecimalValueTree::new(R::from_twin(coeff, Token::new()))),
    }
  }
}

/// A source that draws from a runner through integer range strategies, whose interface is stable
/// across `proptest` 1.x, unlike the random number generator traits beneath them. It keeps the
/// first reason that drawing reports, which the strategy returns instead of a tree.
struct Runner<'a> {
  runner: &'a mut TestRunner,
  reason: Option<Reason>,
}

impl Source for Runner<'_> {
  fn below(&mut self, n: u32) -> u32 {
    match (0..n as usize).new_tree(self.runner) {
      Ok(tree) => tree.current() as u32,
      Err(reason) => {
        if self.reason.is_none() {
          self.reason = Some(reason);
        }
        0
      }
    }
  }

  fn below_wide(&mut self, n: u32) -> u32 {
    match (0..n).new_tree(self.runner) {
      Ok(tree) => tree.current(),
      Err(reason) => {
        if self.reason.is_none() {
          self.reason = Some(reason);
        }
        0
      }
    }
  }
}

/// The value tree of [`Decimal<I, F, R>`](Decimal), which shrinks by decimal truncation.
///
/// The candidates for a value `v` with `d` digits in its coefficient are, in order, zero, then the
/// magnitude of `v` if `v` is negative, then `v` truncated toward zero to its first digit, its
/// first two digits, and so on up to `d - 1` digits, each simpler than `v`. The tree tries them in
/// order, and when one fails, it continues from that candidate, skipping zero, which it has
/// already tried. It stops at a failing value none of whose candidates fail, which is not
/// necessarily the smallest failing value.
pub struct DecimalValueTree<I, F, R> {
  /// The last value known to fail.
  parent: R,
  current: R,
  /// The index of `current` among the candidates for `parent`, or `None` when `current` is
  /// `parent`.
  cursor: Option<u16>,
  /// `true` once every candidate for `parent` has passed.
  exhausted: bool,
  decimal: DecimalMarker<I, F, R>,
}

impl<I, F, R> DecimalValueTree<I, F, R>
where
  R: Clone,
{
  /// Returns a tree that starts from `repr`, a coefficient in the range of `Decimal<I, F, R>`.
  pub(crate) fn new(repr: R) -> Self {
    Self {
      parent: repr.clone(),
      current: repr,
      cursor: None,
      exhausted: false,
      decimal: PhantomData,
    }
  }
}

impl<I, F, R> DecimalValueTree<I, F, R>
where
  R: Storage,
{
  /// Moves to the candidate for `parent` at `index` and returns `true`, or, past the last
  /// candidate, back to `parent`, which is then exhausted, and returns `false`.
  fn move_to(&mut self, index: u16) -> bool {
    // The candidates are computed in the twin of the parent, and only the one that the tree moves
    // to is stored.
    let chain = Chain::<I, F, R, R::Inline>::new(self.parent.twin(Token::new()));
    match chain.get(u32::from(index)) {
      Some(candidate) => {
        self.current = R::from_twin(candidate, Token::new());
        self.cursor = Some(index);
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

impl<I, F, R> fmt::Debug for DecimalValueTree<I, F, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("DecimalValueTree")
      .field("parent", &self.parent)
      .field("current", &self.current)
      .field("cursor", &self.cursor)
      .field("exhausted", &self.exhausted)
      .finish()
  }
}

impl<I, F, R> Clone for DecimalValueTree<I, F, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      parent: self.parent.clone(),
      current: self.current.clone(),
      cursor: self.cursor,
      exhausted: self.exhausted,
      decimal: PhantomData,
    }
  }
}

impl<I, F, R> Copy for DecimalValueTree<I, F, R> where R: Copy {}

impl<I, F, R> ValueTree for DecimalValueTree<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Value = Decimal<I, F, R>;

  fn current(&self) -> Decimal<I, F, R> {
    // Every candidate has at most the digits of the value it was made from.
    Decimal::from_coeff(self.current.clone())
  }

  fn simplify(&mut self) -> bool {
    let first = if self.cursor.is_some() {
      // The candidate failed, so the next level shrinks it. Zero comes first among the
      // candidates of every value, and the first level has tried it.
      self.parent = self.current.clone();
      self.exhausted = false;
      1
    } else if self.exhausted {
      return false;
    } else {
      0
    };
    self.move_to(first)
  }

  fn complicate(&mut self) -> bool {
    match self.cursor {
      Some(cursor) => {
        // Past the last candidate, this returns to the parent, which has failed, so the state
        // changes either way.
        self.move_to(cursor + 1);
        true
      }
      None => false,
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<I, F, R> Arbitrary for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Parameters = ();
  type Strategy = DecimalStrategy<I, F, R>;

  fn arbitrary_with(_: ()) -> DecimalStrategy<I, F, R> {
    DecimalStrategy {
      decimal: PhantomData,
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl Arbitrary for RoundingMode {
  type Parameters = ();
  type Strategy = Select<RoundingMode>;

  /// Chooses a mode uniformly, shrinking toward [`Down`](RoundingMode::Down) in the order `Down`,
  /// `Up`, `Ceiling`, `Floor`, `HalfUp`, `HalfDown`, `HalfEven`, `Up05`.
  fn arbitrary_with(_: ()) -> Select<RoundingMode> {
    select(&MODES[..])
  }
}

/// The strategy of [`FixedBytes<B, R>`](FixedBytes), returned by `any::<FixedBytes<B, R>>()`.
///
/// It draws structured boundary values with probability 1/8 and uniform canonical bytes with
/// probability 7/8, and its value tree is a [`FixedBytesValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct FixedBytesStrategy<B, R> {
  bytes: BytesMarker<B, R>,
}

impl<B, R> fmt::Debug for FixedBytesStrategy<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("FixedBytesStrategy")
  }
}

impl<B, R> Clone for FixedBytesStrategy<B, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<B, R> Copy for FixedBytesStrategy<B, R> {}

impl<B, R> Strategy for FixedBytesStrategy<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Tree = FixedBytesValueTree<B, R>;
  type Value = FixedBytes<B, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner {
      runner,
      reason: None,
    };
    let inline = sample::bytes::<B, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(FixedBytesValueTree::new(R::from_inline(
        inline,
        Token::new(),
      ))),
    }
  }
}

/// The value tree of [`FixedBytes<B, R>`](FixedBytes), which shrinks by clearing trailing non-zero
/// bytes and then trailing set bits of the last non-zero byte toward zero.
pub struct FixedBytesValueTree<B, R> {
  /// The last value known to fail.
  parent: R,
  current: R,
  /// The index of `current` among the candidates for `parent`, or `None` when `current` is
  /// `parent`.
  cursor: Option<usize>,
  /// `true` once every candidate for `parent` has passed.
  exhausted: bool,
  bytes: BytesMarker<B, R>,
}

impl<B, R> FixedBytesValueTree<B, R>
where
  R: Clone,
{
  /// Returns a tree that starts from canonical representation `repr`.
  pub(crate) fn new(repr: R) -> Self {
    Self {
      parent: repr.clone(),
      current: repr,
      cursor: None,
      exhausted: false,
      bytes: PhantomData,
    }
  }
}

impl<B, R> FixedBytesValueTree<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Moves to the candidate for `parent` at `index` and returns `true`, or, past the last
  /// candidate, back to `parent`, which is then exhausted, and returns `false`.
  fn move_to(&mut self, index: usize) -> bool {
    match bytes_shrink_candidate(self.parent.inline(Token::new()), B::U32, index) {
      Some(candidate) => {
        self.current = R::from_inline(candidate, Token::new());
        self.cursor = Some(index);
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

impl<B, R> fmt::Debug for FixedBytesValueTree<B, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("FixedBytesValueTree")
      .field("parent", &self.parent)
      .field("current", &self.current)
      .field("cursor", &self.cursor)
      .field("exhausted", &self.exhausted)
      .finish()
  }
}

impl<B, R> Clone for FixedBytesValueTree<B, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      parent: self.parent.clone(),
      current: self.current.clone(),
      cursor: self.cursor,
      exhausted: self.exhausted,
      bytes: PhantomData,
    }
  }
}

impl<B, R> Copy for FixedBytesValueTree<B, R> where R: Copy {}

impl<B, R> ValueTree for FixedBytesValueTree<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Value = FixedBytes<B, R>;

  fn current(&self) -> FixedBytes<B, R> {
    FixedBytes::wrap(self.current.clone())
  }

  fn simplify(&mut self) -> bool {
    let first = if self.cursor.is_some() {
      // Zero comes first among the candidates of every non-zero value and was already tried on
      // the first level.
      self.parent = self.current.clone();
      self.exhausted = false;
      1
    } else if self.exhausted {
      return false;
    } else {
      0
    };
    self.move_to(first)
  }

  fn complicate(&mut self) -> bool {
    match self.cursor {
      Some(cursor) => {
        self.move_to(cursor + 1);
        true
      }
      None => false,
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Parameters = ();
  type Strategy = FixedBytesStrategy<B, R>;

  fn arbitrary_with(_: ()) -> FixedBytesStrategy<B, R> {
    FixedBytesStrategy { bytes: PhantomData }
  }
}

/// The strategy of [`FixedHash<B, R>`](FixedHash), returned by `any::<FixedHash<B, R>>()`.
///
/// It draws structured boundary values with probability 1/8 and uniform canonical bytes with
/// probability 7/8, and its value tree is a [`FixedHashValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct FixedHashStrategy<B, R> {
  inner: FixedBytesStrategy<B, R>,
}

impl<B, R> fmt::Debug for FixedHashStrategy<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("FixedHashStrategy")
  }
}

impl<B, R> Clone for FixedHashStrategy<B, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<B, R> Copy for FixedHashStrategy<B, R> {}

impl<B, R> Strategy for FixedHashStrategy<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Tree = FixedHashValueTree<B, R>;
  type Value = FixedHash<B, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    self
      .inner
      .new_tree(runner)
      .map(|inner| FixedHashValueTree { inner })
  }
}

/// The value tree of [`FixedHash<B, R>`](FixedHash), delegating shrinking to
/// [`FixedBytesValueTree`].
pub struct FixedHashValueTree<B, R> {
  inner: FixedBytesValueTree<B, R>,
}

impl<B, R> fmt::Debug for FixedHashValueTree<B, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("FixedHashValueTree")
      .field("inner", &self.inner)
      .finish()
  }
}

impl<B, R> Clone for FixedHashValueTree<B, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

impl<B, R> Copy for FixedHashValueTree<B, R> where R: Copy {}

impl<B, R> ValueTree for FixedHashValueTree<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Value = FixedHash<B, R>;

  fn current(&self) -> FixedHash<B, R> {
    FixedHash::from_fixed_bytes(self.inner.current())
  }

  fn simplify(&mut self) -> bool {
    self.inner.simplify()
  }

  fn complicate(&mut self) -> bool {
    self.inner.complicate()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  type Parameters = ();
  type Strategy = FixedHashStrategy<B, R>;

  fn arbitrary_with(_: ()) -> FixedHashStrategy<B, R> {
    FixedHashStrategy {
      inner: FixedBytesStrategy { bytes: PhantomData },
    }
  }
}

/// The strategy of [`Rounded<D, P>`](Rounded), returned by `any::<Rounded<D, P>>()`.
///
/// It delegates generation and shrinking to the strategy `S` of the wrapped type `D`.
#[must_use = "strategies do nothing unless used"]
pub struct RoundedStrategy<S, P> {
  inner: S,
  _policy: PhantomData<fn() -> P>,
}

impl<S: fmt::Debug, P> fmt::Debug for RoundedStrategy<S, P> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("RoundedStrategy")
      .field("inner", &self.inner)
      .finish()
  }
}

impl<S: Clone, P> Clone for RoundedStrategy<S, P> {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _policy: PhantomData,
    }
  }
}

impl<S: Copy, P> Copy for RoundedStrategy<S, P> {}

impl<S, P> Strategy for RoundedStrategy<S, P>
where
  S: Strategy,
{
  type Tree = RoundedValueTree<S::Tree, P>;
  type Value = Rounded<S::Value, P>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    self.inner.new_tree(runner).map(|inner| RoundedValueTree {
      inner,
      _policy: PhantomData,
    })
  }
}

/// The value tree of [`Rounded<D, P>`](Rounded), delegating shrinking to the inner value tree `T`.
pub struct RoundedValueTree<T, P> {
  inner: T,
  _policy: PhantomData<fn() -> P>,
}

impl<T: fmt::Debug, P> fmt::Debug for RoundedValueTree<T, P> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("RoundedValueTree")
      .field("inner", &self.inner)
      .finish()
  }
}

impl<T: Clone, P> Clone for RoundedValueTree<T, P> {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _policy: PhantomData,
    }
  }
}

impl<T: Copy, P> Copy for RoundedValueTree<T, P> {}

impl<T, P> ValueTree for RoundedValueTree<T, P>
where
  T: ValueTree,
{
  type Value = Rounded<T::Value, P>;

  fn current(&self) -> Rounded<T::Value, P> {
    Rounded::new(self.inner.current())
  }

  fn simplify(&mut self) -> bool {
    self.inner.simplify()
  }

  fn complicate(&mut self) -> bool {
    self.inner.complicate()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<D, P> Arbitrary for Rounded<D, P>
where
  D: Arbitrary,
  P: 'static,
{
  type Parameters = D::Parameters;
  type Strategy = RoundedStrategy<D::Strategy, P>;

  fn arbitrary_with(args: Self::Parameters) -> Self::Strategy {
    RoundedStrategy {
      inner: D::arbitrary_with(args),
      _policy: PhantomData,
    }
  }
}

#[cfg(test)]
mod tests;
