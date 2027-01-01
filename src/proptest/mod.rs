//! `proptest` support: [`Arbitrary`] for [`Decimal`], [`Scaled`](crate::Scaled),
//! [`DynamicDecimal`](crate::DynamicDecimal) (including `GrowableDecimal`), [`Rounded`], [`Float`],
//! [`RoundingMode`], [`Uint`](crate::Uint), [`Int`](crate::Int),
//! [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt),
//! [`FixedBits`](crate::FixedBits), [`FixedBytes`], [`FixedHash`], [`Wrapping`](crate::Wrapping),
//! and [`Saturating`](crate::Saturating), together with their strategies and value trees.
//!
//! `any::<Decimal<I, F, R>>()` returns a [`DecimalStrategy`], which draws values from the runner's
//! random number generator as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
//! describes. Its [`DecimalValueTree`] shrinks a failing value by decimal truncation: it tries
//! zero, then the magnitude of a negative value, then the value truncated toward zero to its first
//! digit, its first two digits, and so on, and continues from the first candidate that fails.
//! Shrinking stops at a failing value none of whose candidates fail, which is not necessarily the
//! smallest failing value. `Scaled` shrinks its inner decimal first and then its displayed scale
//! toward zero; `DynamicDecimal` and `GrowableDecimal` draw digits and scales as the crate
//! documentation describes and shrink toward zero at scale 0, positive magnitude, scale 0, and
//! shorter prefixes with lowered scales. `any::<RoundingMode>()` chooses a mode uniformly and
//! shrinks toward [`Down`](RoundingMode::Down).
//!
//! `any::<Uint<B, R>>()` and `any::<Int<B, R>>()` return [`UintStrategy`] and [`IntStrategy`],
//! drawing edge values (1/8), word-patterned values above 64 bits (1/8), and uniform bit-length
//! values otherwise. [`UintValueTree`] and [`IntValueTree`] shrink by binary search toward zero
//! (by magnitude for `Int`, preserving sign, without overflowing at `MIN`, `MAX`, or one bit).
//! [`NonZeroUint`](crate::NonZeroUint) and [`NonZeroInt`](crate::NonZeroInt) draw the same values
//! with zero mapped to `1` (`-1` at one signed bit) and binary-search toward `1` (or `-1`), while
//! [`Wrapping`](crate::Wrapping) and [`Saturating`](crate::Saturating) delegate to their inner
//! type.
//!
//! `any::<Float<E, M, C, R>>()` returns a [`FloatStrategy`], whose [`FloatValueTree`] shrinks a
//! failing float toward zero, and a number toward few significant bits and toward one, and does not
//! try a value again that has passed.
//!
//! `any::<FixedBits<B, R>>()`, `any::<FixedBytes<B, R>>()`, and `any::<FixedHash<B, R>>()` return
//! [`FixedBitsStrategy`], [`FixedBytesStrategy`], and [`FixedHashStrategy`], drawing structured
//! boundary values with probability 1/8 and uniform canonical bits/bytes with probability 7/8.
//! [`FixedBitsValueTree`], [`FixedBytesValueTree`], and [`FixedHashValueTree`] shrink failing
//! values by clearing trailing non-zero bytes and bits toward zero.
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
  BytesRepr, Decimal, FitsBytes, FixedBytes, FixedHash, Float, FloatLayout, FloatRepr, Rounded,
  RoundingMode,
  float::{self, sample::Search},
  layout::{Layout, Storage, Token},
  sample::{self, BytesMarker, Chain, DecimalMarker, MODES, Source, bytes_shrink_candidate},
};

mod integer;

pub use integer::{
  FixedBitsStrategy, FixedBitsValueTree, IntStrategy, IntValueTree, UintStrategy, UintValueTree,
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
    let mut source = Runner::new(runner);
    let coeff = sample::coefficient::<I, F, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(DecimalValueTree::new(R::from_twin(coeff, Token::new()))),
    }
  }
}

/// A source that draws from a runner through `proptest::num::u32::ANY`, whose interface is stable
/// across `proptest` 1.x, unlike the random number generator traits beneath it. It keeps the first
/// reason that drawing reports, which the strategy returns instead of a tree.
pub(super) struct Runner<'a> {
  runner: &'a mut TestRunner,
  pub(super) reason: Option<Reason>,
}

impl<'a> Runner<'a> {
  /// Wraps `runner` as a [`Source`].
  pub(super) fn new(runner: &'a mut TestRunner) -> Self {
    Self {
      runner,
      reason: None,
    }
  }
}

impl Source for Runner<'_> {
  fn below(&mut self, n: u32) -> u32 {
    // A word above `last` is in the incomplete last block of `n` words, and refusing it keeps the
    // choice unbiased. The block refused is the last, not the first, as a runner whose seed is used
    // up returns zeros for ever.
    let last = u32::MAX - n.wrapping_neg() % n;
    loop {
      match ::proptest::num::u32::ANY.new_tree(self.runner) {
        Ok(tree) => {
          let word = tree.current();
          if word <= last {
            return word % n;
          }
        }
        Err(reason) => {
          self.reason.get_or_insert(reason);
          return 0;
        }
      }
    }
  }

  fn below_wide(&mut self, n: u32) -> u32 {
    self.below(n)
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
    let mut source = Runner::new(runner);
    let inline = sample::bytes::<B, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(FixedBytesValueTree::new(R::from_inline(
        &inline,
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
        self.current = R::from_inline(&candidate, Token::new());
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
    let first = if let Some(cursor) = self.cursor {
      // Up to this index, the candidates of the new parent are those of the old one, which have
      // passed.
      self.parent = self.current.clone();
      self.exhausted = false;
      cursor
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

/// Marks a type that produces floats without holding one, as `DecimalMarker` does for the decimals.
type FloatMarker<E, M, C, R> = PhantomData<fn() -> Float<E, M, C, R>>;

/// The strategy of [`Float<E, M, C, R>`](Float), which `any::<Float<E, M, C, R>>()` returns.
///
/// It draws values as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
/// describes, and its value tree is a [`FloatValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct FloatStrategy<E, M, C, R> {
  float: FloatMarker<E, M, C, R>,
}

impl<E, M, C, R> fmt::Debug for FloatStrategy<E, M, C, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("FloatStrategy")
  }
}

impl<E, M, C, R> Clone for FloatStrategy<E, M, C, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<E, M, C, R> Copy for FloatStrategy<E, M, C, R> {}

impl<E, M, C, R> Strategy for FloatStrategy<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  type Tree = FloatValueTree<E, M, C, R>;
  type Value = Float<E, M, C, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner::new(runner);
    let value: Float<E, M, C, R> = float::sample::float(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(FloatValueTree::new(value.repr.word(Token::new()))),
    }
  }
}

/// The value tree of [`Float<E, M, C, R>`](Float), which shrinks a float toward zero, and a number
/// toward few significant bits and toward one.
///
/// Its candidates for a failing value are, in this order and without the value itself:
///
/// - `+0`;
/// - for a NaN, the default NaN; for an infinity, `+∞` and then the largest number of its sign; for
///   an [`X87`](crate::X87) pseudo-denormal, the canonical encoding of its value;
/// - for a number, the highest set bit of its significand alone, then its two highest, and so on;
/// - the magnitude of a negative number;
/// - the number with the exponent 0, so that it lies between 1 and 2 in magnitude, and then with
///   exponents ever nearer to its own, each halfway from the last one.
///
/// When a candidate fails, the tree continues from it, and it does not try a value again that has
/// passed. It stops at a failing value, which is not necessarily the simplest one.
pub struct FloatValueTree<E, M, C, R> {
  search: Search,
  float: FloatMarker<E, M, C, R>,
}

impl<E, M, C, R> FloatValueTree<E, M, C, R> {
  /// Returns a tree that starts from `bits`, those of a float of the type.
  pub(crate) const fn new(bits: u128) -> Self {
    Self {
      search: Search::new(bits),
      float: PhantomData,
    }
  }
}

impl<E, M, C, R> fmt::Debug for FloatValueTree<E, M, C, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("FloatValueTree")
      .field("search", &self.search)
      .finish()
  }
}

impl<E, M, C, R> Clone for FloatValueTree<E, M, C, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<E, M, C, R> Copy for FloatValueTree<E, M, C, R> {}

impl<E, M, C, R> ValueTree for FloatValueTree<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  type Value = Float<E, M, C, R>;

  fn current(&self) -> Float<E, M, C, R> {
    Float::wrap(R::from_word(self.search.current, Token::new()))
  }

  fn simplify(&mut self) -> bool {
    self.search.failed::<(E, M, C)>()
  }

  fn complicate(&mut self) -> bool {
    // Past the last candidate the search steps back to the failing value, so the state changes
    // either way. A tuple of strategies shrinks its next component only after a `true`.
    let trying = self.search.is_trying();
    if trying {
      self.search.passed::<(E, M, C)>();
    }
    trying
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<E, M, C, R> Arbitrary for Float<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  type Parameters = ();
  type Strategy = FloatStrategy<E, M, C, R>;

  fn arbitrary_with(_: ()) -> FloatStrategy<E, M, C, R> {
    FloatStrategy { float: PhantomData }
  }
}

mod dynamic;
pub use dynamic::{
  DynamicDecimalStrategy, DynamicDecimalValueTree, ScaledStrategy, ScaledValueTree,
};

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
