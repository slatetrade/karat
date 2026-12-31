//! `proptest` support for [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
//! [`Wrapping`], and [`Saturating`]: their [`Arbitrary`] impls, strategies, and value trees.

use core::{fmt, marker::PhantomData};

use ::proptest::{
  arbitrary::Arbitrary,
  strategy::{Map, NewTree, Strategy, ValueTree},
  test_runner::TestRunner,
};
use typenum::NonZero;

use super::Runner;
use crate::{
  FitsBits, FixedBits, FixedNonZero, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Saturating, Uint, UintRepr, Wrapping,
  layout::Token,
  sample::integer::{
    self, FixedBitsMarker, IntMarker, IntSearch, UintMarker, UintSearch, bits_shrink_candidate,
  },
};

/// The strategy of [`Uint<B, R>`](Uint), returned by `any::<Uint<B, R>>()`.
///
/// It draws values as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
/// describes, and its value tree is a [`UintValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct UintStrategy<B, R> {
  nonzero: bool,
  uint: UintMarker<B, R>,
}

impl<B, R> fmt::Debug for UintStrategy<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("UintStrategy")
  }
}

impl<B, R> Clone for UintStrategy<B, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<B, R> Copy for UintStrategy<B, R> {}

impl<B, R> Strategy for UintStrategy<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Tree = UintValueTree<B, R>;
  type Value = Uint<B, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner {
      runner,
      reason: None,
    };
    let inline = integer::uint::<B, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(UintValueTree::new_with_min(inline, self.nonzero)),
    }
  }
}

/// The value tree of [`Uint<B, R>`](Uint), which shrinks toward zero (or toward one for
/// [`NonZeroUint`]) by binary search, matching `proptest::num::u*::BinarySearch`.
pub struct UintValueTree<B, R> {
  lo: R,
  curr: R,
  hi: R,
  uint: UintMarker<B, R>,
}

impl<B, R> UintValueTree<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Returns a tree that starts from canonical inline value `start` and searches down to zero.
  #[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
  pub(crate) fn new(start: R::Inline) -> Self {
    Self::from_search(UintSearch::new(start, B::U32))
  }

  /// Returns a tree that starts from `start` and searches down to zero, or down to one when
  /// `nonzero` is `true` (`B::U32 >= 1`).
  pub(crate) fn new_with_min(start: R::Inline, nonzero: bool) -> Self {
    Self::from_search(UintSearch::new_with_min(start, B::U32, nonzero))
  }

  fn from_search(search: UintSearch<R::Inline>) -> Self {
    Self {
      lo: R::from_inline(&search.lo, Token::new()),
      curr: R::from_inline(&search.curr, Token::new()),
      hi: R::from_inline(&search.hi, Token::new()),
      uint: PhantomData,
    }
  }

  fn to_search(&self) -> UintSearch<R::Inline> {
    UintSearch::from_parts(
      *self.lo.inline(Token::new()),
      *self.curr.inline(Token::new()),
      *self.hi.inline(Token::new()),
    )
  }

  fn store(&mut self, search: UintSearch<R::Inline>) {
    self.lo = R::from_inline(&search.lo, Token::new());
    self.curr = R::from_inline(&search.curr, Token::new());
    self.hi = R::from_inline(&search.hi, Token::new());
  }
}

impl<B, R> fmt::Debug for UintValueTree<B, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UintValueTree")
      .field("lo", &self.lo)
      .field("curr", &self.curr)
      .field("hi", &self.hi)
      .finish()
  }
}

impl<B, R> Clone for UintValueTree<B, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      lo: self.lo.clone(),
      curr: self.curr.clone(),
      hi: self.hi.clone(),
      uint: PhantomData,
    }
  }
}

impl<B, R> Copy for UintValueTree<B, R> where R: Copy {}

impl<B, R> ValueTree for UintValueTree<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Value = Uint<B, R>;

  fn current(&self) -> Uint<B, R> {
    Uint::wrap(R::from_inline(self.curr.inline(Token::new()), Token::new()))
  }

  fn simplify(&mut self) -> bool {
    let mut search = self.to_search();
    let changed = search.simplify(B::U32);
    self.store(search);
    changed
  }

  fn complicate(&mut self) -> bool {
    let mut search = self.to_search();
    let changed = search.complicate(B::U32);
    self.store(search);
    changed
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Parameters = ();
  type Strategy = UintStrategy<B, R>;

  fn arbitrary_with(_: ()) -> UintStrategy<B, R> {
    UintStrategy {
      nonzero: false,
      uint: PhantomData,
    }
  }
}

/// The strategy of [`Int<B, R>`](Int), returned by `any::<Int<B, R>>()`.
///
/// It draws values as the [crate documentation](crate#arbitrary-proptest-and-quickcheck)
/// describes, and its value tree is an [`IntValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct IntStrategy<B, R> {
  nonzero: bool,
  int: IntMarker<B, R>,
}

impl<B, R> fmt::Debug for IntStrategy<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("IntStrategy")
  }
}

impl<B, R> Clone for IntStrategy<B, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<B, R> Copy for IntStrategy<B, R> {}

impl<B, R> Strategy for IntStrategy<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  type Tree = IntValueTree<B, R>;
  type Value = Int<B, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner {
      runner,
      reason: None,
    };
    let inline = integer::int::<B, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(IntValueTree::new_with_min(inline, self.nonzero)),
    }
  }
}

/// The value tree of [`Int<B, R>`](Int), which shrinks by unsigned magnitude toward zero (or
/// toward `1`/`-1` for [`NonZeroInt`]) while keeping sign, avoiding overflow at `MIN`, `MAX`, and
/// one bit.
pub struct IntValueTree<B, R> {
  lo: R,
  curr: R,
  hi: R,
  int: IntMarker<B, R>,
}

impl<B, R> IntValueTree<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// Returns a tree that starts from canonical inline value `start` and searches toward zero.
  #[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
  pub(crate) fn new(start: R::Inline) -> Self {
    Self::from_search(IntSearch::new(start, B::U32))
  }

  /// Returns a tree that starts from `start` and searches toward zero, or toward `1`/`-1` when
  /// `nonzero` is `true` (`B::U32 >= 1`).
  pub(crate) fn new_with_min(start: R::Inline, nonzero: bool) -> Self {
    Self::from_search(IntSearch::new_with_min(start, B::U32, nonzero))
  }

  fn from_search(search: IntSearch<R::Inline>) -> Self {
    let lo = search.lo(B::U32);
    let curr = search.current(B::U32);
    let hi = search.hi(B::U32);
    Self {
      lo: R::from_inline(&lo, Token::new()),
      curr: R::from_inline(&curr, Token::new()),
      hi: R::from_inline(&hi, Token::new()),
      int: PhantomData,
    }
  }

  fn to_search(&self) -> IntSearch<R::Inline> {
    IntSearch::from_parts(
      *self.lo.inline(Token::new()),
      *self.curr.inline(Token::new()),
      *self.hi.inline(Token::new()),
    )
  }

  fn store(&mut self, search: IntSearch<R::Inline>) {
    let lo = search.lo(B::U32);
    let curr = search.current(B::U32);
    let hi = search.hi(B::U32);
    self.lo = R::from_inline(&lo, Token::new());
    self.curr = R::from_inline(&curr, Token::new());
    self.hi = R::from_inline(&hi, Token::new());
  }
}

impl<B, R> fmt::Debug for IntValueTree<B, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("IntValueTree")
      .field("lo", &self.lo)
      .field("curr", &self.curr)
      .field("hi", &self.hi)
      .finish()
  }
}

impl<B, R> Clone for IntValueTree<B, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      lo: self.lo.clone(),
      curr: self.curr.clone(),
      hi: self.hi.clone(),
      int: PhantomData,
    }
  }
}

impl<B, R> Copy for IntValueTree<B, R> where R: Copy {}

impl<B, R> ValueTree for IntValueTree<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  type Value = Int<B, R>;

  fn current(&self) -> Int<B, R> {
    Int::wrap(R::from_inline(self.curr.inline(Token::new()), Token::new()))
  }

  fn simplify(&mut self) -> bool {
    let mut search = self.to_search();
    let changed = search.simplify(B::U32);
    self.store(search);
    changed
  }

  fn complicate(&mut self) -> bool {
    let mut search = self.to_search();
    let changed = search.complicate(B::U32);
    self.store(search);
    changed
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  type Parameters = ();
  type Strategy = IntStrategy<B, R>;

  fn arbitrary_with(_: ()) -> IntStrategy<B, R> {
    IntStrategy {
      nonzero: false,
      int: PhantomData,
    }
  }
}

/// Wraps a non-zero `Uint` produced by `UintStrategy { nonzero: true, .. }` into `NonZeroUint`.
fn wrap_nonzero_uint<B, R>(value: Uint<B, R::Integer>) -> NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroUintRepr,
{
  <NonZeroUint<B, R> as FixedNonZero>::new(value).expect("nonzero uint strategy never yields zero")
}

/// Wraps a non-zero `Int` produced by `IntStrategy { nonzero: true, .. }` into `NonZeroInt`.
fn wrap_nonzero_int<B, R>(value: Int<B, R::Integer>) -> NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroIntRepr,
{
  <NonZeroInt<B, R> as FixedNonZero>::new(value).expect("nonzero int strategy never yields zero")
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroUintRepr,
{
  type Parameters = ();
  type Strategy = Map<UintStrategy<B, R::Integer>, fn(Uint<B, R::Integer>) -> Self>;

  fn arbitrary_with(_: ()) -> Self::Strategy {
    UintStrategy {
      nonzero: true,
      uint: PhantomData,
    }
    .prop_map(wrap_nonzero_uint::<B, R> as fn(Uint<B, R::Integer>) -> Self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<B, R> Arbitrary for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroIntRepr,
{
  type Parameters = ();
  type Strategy = Map<IntStrategy<B, R::Integer>, fn(Int<B, R::Integer>) -> Self>;

  fn arbitrary_with(_: ()) -> Self::Strategy {
    IntStrategy {
      nonzero: true,
      int: PhantomData,
    }
    .prop_map(wrap_nonzero_int::<B, R> as fn(Int<B, R::Integer>) -> Self)
  }
}

/// The strategy of [`FixedBits<B, R>`](FixedBits), returned by `any::<FixedBits<B, R>>()`.
///
/// It draws structured boundary values with probability 1/8 and uniform canonical bits with
/// probability 7/8, matching [`FixedBytesStrategy`](super::FixedBytesStrategy), and its value tree
/// is a [`FixedBitsValueTree`].
#[must_use = "strategies do nothing unless used"]
pub struct FixedBitsStrategy<B, R> {
  bits: FixedBitsMarker<B, R>,
}

impl<B, R> fmt::Debug for FixedBitsStrategy<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("FixedBitsStrategy")
  }
}

impl<B, R> Clone for FixedBitsStrategy<B, R> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<B, R> Copy for FixedBitsStrategy<B, R> {}

impl<B, R> Strategy for FixedBitsStrategy<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Tree = FixedBitsValueTree<B, R>;
  type Value = FixedBits<B, R>;

  fn new_tree(&self, runner: &mut TestRunner) -> NewTree<Self> {
    let mut source = Runner {
      runner,
      reason: None,
    };
    let inline = integer::bits::<B, R>(&mut source);
    match source.reason {
      Some(reason) => Err(reason),
      None => Ok(FixedBitsValueTree::new(R::from_inline(
        &inline,
        Token::new(),
      ))),
    }
  }
}

/// The value tree of [`FixedBits<B, R>`](FixedBits), which shrinks by clearing trailing non-zero
/// bytes and then trailing set bits of the last non-zero byte toward zero, matching
/// [`FixedBytesValueTree`](super::FixedBytesValueTree).
pub struct FixedBitsValueTree<B, R> {
  /// The last value known to fail.
  parent: R,
  current: R,
  /// The index of `current` among the candidates for `parent`, or `None` when `current` is
  /// `parent`.
  cursor: Option<usize>,
  /// `true` once every candidate for `parent` has passed.
  exhausted: bool,
  bits: FixedBitsMarker<B, R>,
}

impl<B, R> FixedBitsValueTree<B, R>
where
  R: UintRepr,
{
  /// Returns a tree that starts from canonical representation `repr`.
  pub(crate) fn new(repr: R) -> Self {
    let copy = R::from_inline(repr.inline(Token::new()), Token::new());
    Self {
      parent: copy,
      current: repr,
      cursor: None,
      exhausted: false,
      bits: PhantomData,
    }
  }
}

impl<B, R> FixedBitsValueTree<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Moves to the candidate for `parent` at `index` and returns `true`, or, past the last
  /// candidate, back to `parent`, which is then exhausted, and returns `false`.
  fn move_to(&mut self, index: usize) -> bool {
    match bits_shrink_candidate(self.parent.inline(Token::new()), B::U32, index) {
      Some(candidate) => {
        self.current = R::from_inline(&candidate, Token::new());
        self.cursor = Some(index);
        true
      }
      None => {
        self.current = R::from_inline(self.parent.inline(Token::new()), Token::new());
        self.cursor = None;
        self.exhausted = true;
        false
      }
    }
  }
}

impl<B, R> fmt::Debug for FixedBitsValueTree<B, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("FixedBitsValueTree")
      .field("parent", &self.parent)
      .field("current", &self.current)
      .field("cursor", &self.cursor)
      .field("exhausted", &self.exhausted)
      .finish()
  }
}

impl<B, R> Clone for FixedBitsValueTree<B, R>
where
  R: Clone,
{
  fn clone(&self) -> Self {
    Self {
      parent: self.parent.clone(),
      current: self.current.clone(),
      cursor: self.cursor,
      exhausted: self.exhausted,
      bits: PhantomData,
    }
  }
}

impl<B, R> Copy for FixedBitsValueTree<B, R> where R: Copy {}

impl<B, R> ValueTree for FixedBitsValueTree<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Value = FixedBits<B, R>;

  fn current(&self) -> FixedBits<B, R> {
    FixedBits::from_uint(Uint::wrap(R::from_inline(
      self.current.inline(Token::new()),
      Token::new(),
    )))
  }

  fn simplify(&mut self) -> bool {
    let first = if let Some(cursor) = self.cursor {
      self.parent = R::from_inline(self.current.inline(Token::new()), Token::new());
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
impl<B, R> Arbitrary for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Parameters = ();
  type Strategy = FixedBitsStrategy<B, R>;

  fn arbitrary_with(_: ()) -> FixedBitsStrategy<B, R> {
    FixedBitsStrategy { bits: PhantomData }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<T> Arbitrary for Wrapping<T>
where
  T: Arbitrary,
{
  type Parameters = T::Parameters;
  type Strategy = Map<T::Strategy, fn(T) -> Self>;

  fn arbitrary_with(args: Self::Parameters) -> Self::Strategy {
    T::arbitrary_with(args).prop_map(Wrapping as fn(T) -> Self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
impl<T> Arbitrary for Saturating<T>
where
  T: Arbitrary,
{
  type Parameters = T::Parameters;
  type Strategy = Map<T::Strategy, fn(T) -> Self>;

  fn arbitrary_with(args: Self::Parameters) -> Self::Strategy {
    T::arbitrary_with(args).prop_map(Saturating as fn(T) -> Self)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
mod tests;
