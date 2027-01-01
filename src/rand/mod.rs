//! `rand` (`0.10`, `no_std`) distributions and unbiased uniform range samplers for karat's types.
//!
//! All implementations depend only on `rand` with `default-features = false` (`rand_core` in
//! `core`), work on 16-, 32-, and 64-bit targets, and never introduce modulo bias for this crate's
//! own types:
//!
//! - [`StandardUniform`] samples [`Uint`], [`Int`], [`FixedBits`], [`FixedBytes`], and
//!   [`FixedHash`] uniformly over all `2^Bits` canonical bit patterns (masking or sign-extending
//!   bits above `Bits`, and consuming zero RNG output at zero bits).
//! - [`StandardUniform`] samples [`NonZeroUint`] and [`NonZeroInt`] (requiring `Bits: NonZero`)
//!   uniformly over all non-zero values via rejection sampling on the inline storage.
//! - [`StandardUniform`] samples [`Decimal`] uniformly over all representable coefficients in
//!   `MIN..=MAX` via unbiased rejection sampling.
//! - [`StandardUniform`] samples [`Wrapping`], [`Saturating`], and [`Rounded`] as their inner type
//!   does; for a native integer that is `rand`'s own algorithm and its use of the generator.
//! - [`StandardUniform`], `OpenClosed01`, and `Open01` sample [`Float`](crate::Float) as they do an
//!   `f32`: the multiples of `2^-n` in the interval, each with the same probability, for the
//!   precision `n` of the format, or fewer bits where it has no number so small.
//! - [`SampleUniform`] and [`UniformSampler`] (backing `rand::distr::Uniform` and
//!   `RngExt::random_range`) are implemented for [`Uint`], [`Int`], [`Decimal`], and
//!   [`DynamicDecimal`](crate::DynamicDecimal) (including `GrowableDecimal`) using bit-masked
//!   rejection sampling without a bias over the exact span `high - low` (handling full-width
//!   `MIN..=MAX` spans without overflow, single-value ranges with zero RNG draws, and returning
//!   [`Error::EmptyRange`] on empty intervals). For [`DynamicDecimal`](crate::DynamicDecimal),
//!   bounds are brought to the finer of their two scales exactly (returning [`Error::NonFinite`]
//!   when one has more than `D` digits there), and [`StandardUniform`] is intentionally omitted
//!   because no useful uniform distribution exists across all `i32` scales — use ranges instead.
//! - [`SampleUniform`] and [`UniformSampler`] for [`Wrapping`], [`Saturating`], and [`Rounded`]
//!   delegate to the inner type's sampler. For a native integer that is `rand`'s own algorithm,
//!   with its tiny bias and its use of the generator; the "without a bias" promise is for this
//!   crate's own types.
//! - [`UniformFloat`] samples a range of [`Float`](crate::Float): a number on an even grid between
//!   the ends, rounded into the format. Its own text says how fine the grid is.
//!
//! When sampling a [`Uint`] or [`Int`], [`StandardUniform`] draws all the words into inline
//! storage before allocating the result. A generator can panic on any draw.
//!
//! One state of a generator gives the same value in every storage of a type, and the same
//! [`Float`](crate::Float) on every target. The sequence can change in any release.

use core::{
  cell::{Cell, RefCell},
  cmp::Ordering,
  convert::Infallible,
  fmt,
  marker::PhantomData,
};

use ::rand::{
  Rng,
  distr::{
    Distribution, StandardUniform,
    uniform::{Error, SampleBorrow, SampleUniform, UniformSampler},
  },
};
use typenum::{NonZero, Sum};

use crate::{
  BitWidth, BytesRepr, Decimal, DigitCount, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash,
  FixedNonZero, InlineStorage, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, Saturating, Uint, UintRepr, Wrapping,
  int::unsigned::b64,
  layout::{InlineCore, Layout, Storage, Token},
  width::{IntCore, UintCore},
};

pub(crate) mod dynamic;
mod float;

pub use dynamic::UniformDynamicDecimal;
pub use float::UniformFloat;

/// Draws `k` uniformly distributed random bits into an inline `Uint` storage (`0 <= k <= Bits`),
/// setting all bits at index `>= k` to zero.
///
/// Consumes zero RNG output when `k == 0`, one `next_u32()` when `1 <= k <= 32`, and
/// `ceil(k / 64)` `next_u64()` calls when `k > 32`.
#[inline]
fn sample_inline_uint_bits<U, RngT>(k: u32, rng: &mut RngT) -> U
where
  U: UintCore,
  RngT: Rng + ?Sized,
{
  if k == 0 {
    return U::zero(Token::new());
  }
  let active_words = usize::try_from(k.div_ceil(64)).unwrap_or(usize::MAX);
  let rng_cell = RefCell::new(rng);
  let last_idx = Cell::new(None::<usize>);
  let last_word = Cell::new(0u64);
  U::from_words(
    |index| {
      if index >= active_words {
        return 0;
      }
      if last_idx.get() == Some(index) {
        return last_word.get();
      }
      let word = if k <= 32 {
        u64::from(rng_cell.borrow_mut().next_u32())
      } else {
        rng_cell.borrow_mut().next_u64()
      };
      last_idx.set(Some(index));
      last_word.set(word);
      word
    },
    k,
    Token::new(),
  )
}

/// Draws `k` uniformly distributed random bits into an inline `Int` storage, sign-extending bit
/// `k - 1` into all higher bits (or returning zero when `k == 0`).
#[inline]
fn sample_inline_int_bits<I, RngT>(k: u32, rng: &mut RngT) -> I
where
  I: IntCore,
  RngT: Rng + ?Sized,
{
  if k == 0 {
    return I::zero(Token::new());
  }
  let active_words = usize::try_from(k.div_ceil(64)).unwrap_or(usize::MAX);
  let rng_cell = RefCell::new(rng);
  let last_idx = Cell::new(None::<usize>);
  let last_word = Cell::new(0u64);
  I::from_words(
    |index| {
      if index >= active_words {
        return 0;
      }
      if last_idx.get() == Some(index) {
        return last_word.get();
      }
      let word = if k <= 32 {
        u64::from(rng_cell.borrow_mut().next_u32())
      } else {
        rng_cell.borrow_mut().next_u64()
      };
      last_idx.set(Some(index));
      last_word.set(word);
      word
    },
    k,
    Token::new(),
  )
}

/// Rejection-samples a uniformly distributed offset in `0..=span` using `span_bits` random bits
/// per trial. It is strictly unbiased, and accepts a trial with a probability above one half, so
/// fewer than two trials are expected.
#[inline]
fn sample_uint_offset_inclusive<U, RngT>(span: &U, span_bits: u32, rng: &mut RngT) -> U
where
  U: UintCore,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return U::zero(Token::new());
  }
  loop {
    let candidate = sample_inline_uint_bits::<U, RngT>(span_bits, rng);
    if candidate.compare(span, Token::new()) != Ordering::Greater {
      return candidate;
    }
  }
}

/// Validates the range from `low` to `high`, `high` included if `inclusive`, whose limits compare
/// as `order`, and returns its span, the difference between its last and its first value, with the
/// bits of the span. The limits are given as unsigned integers of `bits` bits, a signed one by its
/// two's complement: the span is their difference modulo `2^bits`.
#[inline]
fn checked_span<U>(
  order: Ordering,
  low: &U,
  high: &U,
  bits: u32,
  inclusive: bool,
) -> Result<(U, u32), Error>
where
  U: UintCore,
{
  match order {
    Ordering::Greater => return Err(Error::EmptyRange),
    Ordering::Equal if !inclusive => return Err(Error::EmptyRange),
    _ => {}
  }
  let (mut span, _) = high.overflowing_sub_bits(low, bits, Token::new());
  if !inclusive {
    let one = U::from_words(|index| u64::from(index == 0), bits, Token::new());
    span = span.overflowing_sub_bits(&one, bits, Token::new()).0;
  }
  let span_bits = match span.highest_one_bits(bits, Token::new()) {
    Some(index) => index + 1,
    None => 0,
  };
  Ok((span, span_bits))
}

/// [`checked_span`] for the limits of a range of `Uint`.
#[inline]
fn uint_inline_span<U>(low: &U, high: &U, bits: u32, inclusive: bool) -> Result<(U, u32), Error>
where
  U: UintCore,
{
  checked_span(low.compare(high, Token::new()), low, high, bits, inclusive)
}

/// [`checked_span`] for the limits of a range of `Int`.
#[inline]
fn int_inline_span<B, R>(
  low: &Int<B, R>,
  high: &Int<B, R>,
  inclusive: bool,
) -> Result<(<R::Inline as IntCore>::Magnitude, u32), Error>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let low_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
    |index| low.repr.word(index, Token::new()),
    B::U32,
    Token::new(),
  );
  let high_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
    |index| high.repr.word(index, Token::new()),
    B::U32,
    Token::new(),
  );
  let order = low.repr.compare(&high.repr, Token::new());
  checked_span(order, &low_u, &high_u, B::U32, inclusive)
}

/// The bits of `C`, the inline storage of a decimal, and of its unsigned integer.
const fn storage_bits<C>() -> u32 {
  8 * size_of::<C>() as u32
}

/// [`checked_span`] for the limits of a range of coefficients, in the unsigned integer of their
/// storage. It holds every span: `10^D - 1`, the largest coefficient of `D` digits, is at most
/// `2^(bits - 1) - 1` in a signed storage of `bits` bits, and twice that is below `2^bits`.
#[inline]
fn coeff_span<C>(low: &C, high: &C, inclusive: bool) -> Result<(C::Unsigned, u32), Error>
where
  C: InlineStorage,
{
  checked_span(
    low.cmp(high),
    &low.to_unsigned(Token::new()),
    &high.to_unsigned(Token::new()),
    storage_bits::<C>(),
    inclusive,
  )
}

/// Samples a uniformly distributed coefficient from the one at `low` up to the one `span` above it,
/// both in the unsigned integer of the storage.
#[inline]
fn sample_coeff<C, RngT>(low: &C::Unsigned, span: &C::Unsigned, span_bits: u32, rng: &mut RngT) -> C
where
  C: InlineCore,
  RngT: Rng + ?Sized,
{
  let offset = sample_uint_offset_inclusive(span, span_bits, rng);
  // Modulo the width of the storage: a sum past it takes a negative coefficient to a positive one.
  let (coeff, _) = low.overflowing_add_bits(&offset, storage_bits::<C>(), Token::new());
  C::from_unsigned(coeff, Token::new())
}

// ============================================================================
// `Distribution<T> for StandardUniform`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<Uint<B, R>> for StandardUniform
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Uint<B, R> {
    let inline = sample_inline_uint_bits::<R::Inline, RngT>(B::U32, rng);
    Uint::wrap(R::from_inline(&inline, Token::new()))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<Int<B, R>> for StandardUniform
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Int<B, R> {
    let inline = sample_inline_int_bits::<R::Inline, RngT>(B::U32, rng);
    Int::wrap(R::from_inline(&inline, Token::new()))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<NonZeroUint<B, R>> for StandardUniform
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroUintRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> NonZeroUint<B, R> {
    loop {
      let inline = sample_inline_uint_bits::<<R::Integer as UintCore>::Inline, RngT>(B::U32, rng);
      if !inline.is_zero(Token::new()) {
        let repr = <R::Integer as UintCore>::from_inline(&inline, Token::new());
        if let Some(nonzero) = <NonZeroUint<B, R> as FixedNonZero>::new(Uint::wrap(repr)) {
          return nonzero;
        }
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<NonZeroInt<B, R>> for StandardUniform
where
  B: FitsBits<R::Integer> + NonZero,
  R: NonZeroIntRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> NonZeroInt<B, R> {
    loop {
      let inline = sample_inline_int_bits::<<R::Integer as IntCore>::Inline, RngT>(B::U32, rng);
      if !inline.is_zero(Token::new()) {
        let repr = <R::Integer as IntCore>::from_inline(&inline, Token::new());
        if let Some(nonzero) = <NonZeroInt<B, R> as FixedNonZero>::new(Int::wrap(repr)) {
          return nonzero;
        }
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<FixedBits<B, R>> for StandardUniform
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> FixedBits<B, R> {
    FixedBits::from_uint(StandardUniform.sample(rng))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<FixedBytes<B, R>> for StandardUniform
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> FixedBytes<B, R> {
    if B::U32 == 0 {
      return FixedBytes::wrap(R::zero(Token::new()));
    }
    let fill = |bytes: &mut [u8]| {
      if bytes.len() <= 4 {
        let word = rng.next_u32().to_le_bytes();
        bytes.copy_from_slice(&word[..bytes.len()]);
      } else {
        for chunk in bytes.chunks_mut(8) {
          let word = rng.next_u64().to_le_bytes();
          chunk.copy_from_slice(&word[..chunk.len()]);
        }
      }
      if let Some(first) = bytes.first_mut() {
        *first &= u8::MAX >> (B::U32.wrapping_neg() % 8);
      }
      Ok::<_, Infallible>(())
    };
    let Ok(repr) = R::try_from_be_bytes_with(B::U32, fill, Token::new());
    FixedBytes::wrap(repr)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> Distribution<FixedHash<B, R>> for StandardUniform
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> FixedHash<B, R> {
    FixedHash::from_fixed_bytes(StandardUniform.sample(rng))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<I, F, R> Distribution<Decimal<I, F, R>> for StandardUniform
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Decimal<I, F, R> {
    // The smallest coefficient, in two's complement, and the span from it to the largest one, in 16
    // words, of which the storage takes the low ones: 1024 bits hold the span of every type,
    // `2 * (10^307 - 1)` at most in a signed storage and `10^308 - 1` in an unsigned one.
    let (low, span, span_bits): ([u64; 16], [u64; 16], u32) = const {
      let max: [u64; 16] = b64::max_magnitude(Decimal::<I, F, R>::DIGITS);
      let (low, span) = if R::SIGNED {
        (
          b64::overflowing_sub(&[0; 16], &max).0,
          b64::overflowing_add(&max, &max).0,
        )
      } else {
        ([0; 16], max)
      };
      let span_bits = match b64::highest_one_bits(&span, 1024) {
        Some(index) => index + 1,
        None => 0,
      };
      (low, span, span_bits)
    };
    let in_storage = |words: &[u64; 16]| {
      <<R::Inline as InlineCore>::Unsigned as UintCore>::from_words(
        |index| words[index],
        storage_bits::<R::Inline>(),
        Token::new(),
      )
    };
    let coeff: R::Inline = sample_coeff(&in_storage(&low), &in_storage(&span), span_bits, rng);
    Decimal::from_coeff(R::from_twin(coeff, Token::new()))
  }
}

/// Samples [`Wrapping<T>`](Wrapping) as the inner type `T` does.
///
/// For a native integer that is `rand`'s own algorithm and its use of the generator; the
/// "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T> Distribution<Wrapping<T>> for StandardUniform
where
  StandardUniform: Distribution<T>,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Wrapping<T> {
    Wrapping(StandardUniform.sample(rng))
  }
}

/// Samples [`Saturating<T>`](Saturating) as the inner type `T` does.
///
/// For a native integer that is `rand`'s own algorithm and its use of the generator; the
/// "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T> Distribution<Saturating<T>> for StandardUniform
where
  StandardUniform: Distribution<T>,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Saturating<T> {
    Saturating(StandardUniform.sample(rng))
  }
}

/// Samples [`Rounded<D, P>`](Rounded) as the inner type `D` does.
///
/// For a native integer that is `rand`'s own algorithm and its use of the generator; the
/// "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D, P> Distribution<Rounded<D, P>> for StandardUniform
where
  StandardUniform: Distribution<D>,
{
  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Rounded<D, P> {
    Rounded::new(StandardUniform.sample(rng))
  }
}

// ============================================================================
// `UniformUint<B, R>`
// ============================================================================

/// The [`UniformSampler`] back-end for [`Uint<B, R>`](Uint).
///
/// Samples uniformly over a range of `Uint<B, R>` values using strictly unbiased bit-masked
/// rejection sampling.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformUint<B, R = <B as BitWidth>::Unsigned> {
  low: Uint<B, R>,
  span: Uint<B, R>,
  span_bits: u32,
}

impl<B, R: Clone> Clone for UniformUint<B, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      low: self.low.clone(),
      span: self.span.clone(),
      span_bits: self.span_bits,
    }
  }
}

impl<B, R: Copy> Copy for UniformUint<B, R> {}

impl<B, R: PartialEq> PartialEq for UniformUint<B, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.low == other.low && self.span == other.span && self.span_bits == other.span_bits
  }
}

impl<B, R: Eq> Eq for UniformUint<B, R> {}

impl<B, R: UintRepr> fmt::Debug for UniformUint<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformUint")
      .field("low", &self.low)
      .field("span", &self.span)
      .field("span_bits", &self.span_bits)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> UniformSampler for UniformUint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type X = Uint<B, R>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_inline, span_bits) = uint_inline_span(
      low_ref.repr.inline(Token::new()),
      high_ref.repr.inline(Token::new()),
      B::U32,
      false,
    )?;
    let low_copy = R::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    Ok(Self {
      low: Uint::wrap(low_copy),
      span: Uint::wrap(R::from_inline(&span_inline, Token::new())),
      span_bits,
    })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_inline, span_bits) = uint_inline_span(
      low_ref.repr.inline(Token::new()),
      high_ref.repr.inline(Token::new()),
      B::U32,
      true,
    )?;
    let low_copy = R::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    Ok(Self {
      low: Uint::wrap(low_copy),
      span: Uint::wrap(R::from_inline(&span_inline, Token::new())),
      span_bits,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    let low = self.low.repr.inline(Token::new());
    let span = self.span.repr.inline(Token::new());
    let offset = sample_uint_offset_inclusive(span, self.span_bits, rng);
    let (result, _) = low.overflowing_add_bits(&offset, B::U32, Token::new());
    Uint::wrap(R::from_inline(&result, Token::new()))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_inline = low.borrow().repr.inline(Token::new());
    let high_inline = high.borrow().repr.inline(Token::new());
    let (span_inline, span_bits) = uint_inline_span(low_inline, high_inline, B::U32, false)?;
    let offset = sample_uint_offset_inclusive(&span_inline, span_bits, rng);
    let (result, _) = low_inline.overflowing_add_bits(&offset, B::U32, Token::new());
    Ok(Uint::wrap(R::from_inline(&result, Token::new())))
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_inline = low.borrow().repr.inline(Token::new());
    let high_inline = high.borrow().repr.inline(Token::new());
    let (span_inline, span_bits) = uint_inline_span(low_inline, high_inline, B::U32, true)?;
    let offset = sample_uint_offset_inclusive(&span_inline, span_bits, rng);
    let (result, _) = low_inline.overflowing_add_bits(&offset, B::U32, Token::new());
    Ok(Uint::wrap(R::from_inline(&result, Token::new())))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> SampleUniform for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  type Sampler = UniformUint<B, R>;
}

// ============================================================================
// `UniformInt<B, R>`
// ============================================================================

/// The [`UniformSampler`] back-end for [`Int<B, R>`](Int).
///
/// Samples uniformly over a range of `Int<B, R>` values using strictly unbiased bit-masked
/// rejection sampling in unsigned modular span arithmetic, handling `MIN..=MAX` and `Bits = 1`
/// without overflow.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformInt<B, R = <B as BitWidth>::Signed> {
  low: Int<B, R>,
  span_repr: Int<B, R>,
  span_bits: u32,
}

impl<B, R: Clone> Clone for UniformInt<B, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      low: self.low.clone(),
      span_repr: self.span_repr.clone(),
      span_bits: self.span_bits,
    }
  }
}

impl<B, R: Copy> Copy for UniformInt<B, R> {}

impl<B, R: PartialEq> PartialEq for UniformInt<B, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.low == other.low && self.span_repr == other.span_repr && self.span_bits == other.span_bits
  }
}

impl<B, R: Eq> Eq for UniformInt<B, R> {}

impl<B, R: IntRepr> fmt::Debug for UniformInt<B, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformInt")
      .field("low", &self.low)
      .field("span_bits", &self.span_bits)
      .finish_non_exhaustive()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> UniformSampler for UniformInt<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  type X = Int<B, R>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_u, span_bits) = int_inline_span(low_ref, high_ref, false)?;
    let low_copy = R::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let span_repr = R::from_words(
      |index| span_u.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    Ok(Self {
      low: Int::wrap(low_copy),
      span_repr: Int::wrap(span_repr),
      span_bits,
    })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_u, span_bits) = int_inline_span(low_ref, high_ref, true)?;
    let low_copy = R::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let span_repr = R::from_words(
      |index| span_u.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    Ok(Self {
      low: Int::wrap(low_copy),
      span_repr: Int::wrap(span_repr),
      span_bits,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    let span_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
      |index| self.span_repr.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let offset = sample_uint_offset_inclusive(&span_u, self.span_bits, rng);
    let low_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
      |index| self.low.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let (sum_u, _) = low_u.overflowing_add_bits(&offset, B::U32, Token::new());
    Int::wrap(R::from_words(
      |index| sum_u.word(index, Token::new()),
      B::U32,
      Token::new(),
    ))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_u, span_bits) = int_inline_span(low_ref, high_ref, false)?;
    let offset = sample_uint_offset_inclusive(&span_u, span_bits, rng);
    let low_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let (sum_u, _) = low_u.overflowing_add_bits(&offset, B::U32, Token::new());
    Ok(Int::wrap(R::from_words(
      |index| sum_u.word(index, Token::new()),
      B::U32,
      Token::new(),
    )))
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let low_ref = low.borrow();
    let high_ref = high.borrow();
    let (span_u, span_bits) = int_inline_span(low_ref, high_ref, true)?;
    let offset = sample_uint_offset_inclusive(&span_u, span_bits, rng);
    let low_u = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
      |index| low_ref.repr.word(index, Token::new()),
      B::U32,
      Token::new(),
    );
    let (sum_u, _) = low_u.overflowing_add_bits(&offset, B::U32, Token::new());
    Ok(Int::wrap(R::from_words(
      |index| sum_u.word(index, Token::new()),
      B::U32,
      Token::new(),
    )))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<B, R> SampleUniform for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  type Sampler = UniformInt<B, R>;
}

// ============================================================================
// `UniformDecimal<I, F, R>`
// ============================================================================

/// The [`UniformSampler`] back-end for [`Decimal<I, F, R>`](Decimal).
///
/// Samples uniformly over the discrete coefficient interval between `low` and `high` (with step
/// `10^-Fraction`) using strictly unbiased bit-masked rejection sampling.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformDecimal<I, F, R = <Sum<I, F> as DigitCount>::Signed> {
  low: Decimal<I, F, R>,
  // The bits of an unsigned integer, which passes the range of a signed coefficient.
  span: R,
  span_bits: u32,
}

impl<I, F, R: Clone> Clone for UniformDecimal<I, F, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      low: self.low.clone(),
      span: self.span.clone(),
      span_bits: self.span_bits,
    }
  }
}

impl<I, F, R: Copy> Copy for UniformDecimal<I, F, R> {}

impl<I, F, R: PartialEq> PartialEq for UniformDecimal<I, F, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.low == other.low && self.span == other.span && self.span_bits == other.span_bits
  }
}

impl<I, F, R: Eq> Eq for UniformDecimal<I, F, R> {}

impl<I, F, R> fmt::Debug for UniformDecimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformDecimal")
      .field("low", &self.low)
      .field("span_bits", &self.span_bits)
      .finish_non_exhaustive()
  }
}

impl<I, F, R> UniformDecimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// The sampler of the range from `low` to `high`, `high` included if `inclusive`.
  #[inline]
  fn of_range(
    low: &Decimal<I, F, R>,
    high: &Decimal<I, F, R>,
    inclusive: bool,
  ) -> Result<Self, Error> {
    let low = low.repr.twin(Token::new());
    let (span, span_bits) = coeff_span(&low, &high.repr.twin(Token::new()), inclusive)?;
    let span = <R::Inline as InlineCore>::from_unsigned(span, Token::new());
    Ok(Self {
      low: Decimal::from_coeff(R::from_twin(low, Token::new())),
      span: R::from_twin(span, Token::new()),
      span_bits,
    })
  }

  /// One value of the range that [`of_range`](Self::of_range) takes, without a sampler.
  #[inline]
  fn sample_range<RngT: Rng + ?Sized>(
    low: &Decimal<I, F, R>,
    high: &Decimal<I, F, R>,
    inclusive: bool,
    rng: &mut RngT,
  ) -> Result<Decimal<I, F, R>, Error> {
    let low = low.repr.twin(Token::new());
    let (span, span_bits) = coeff_span(&low, &high.repr.twin(Token::new()), inclusive)?;
    let coeff: R::Inline = sample_coeff(&low.to_unsigned(Token::new()), &span, span_bits, rng);
    Ok(Decimal::from_coeff(R::from_twin(coeff, Token::new())))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<I, F, R> UniformSampler for UniformDecimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type X = Decimal<I, F, R>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::of_range(low.borrow(), high.borrow(), false)
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::of_range(low.borrow(), high.borrow(), true)
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    let low = self.low.repr.twin(Token::new()).to_unsigned(Token::new());
    let span = self.span.twin(Token::new()).to_unsigned(Token::new());
    let coeff: R::Inline = sample_coeff(&low, &span, self.span_bits, rng);
    Decimal::from_coeff(R::from_twin(coeff, Token::new()))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::sample_range(low.borrow(), high.borrow(), false, rng)
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    Self::sample_range(low.borrow(), high.borrow(), true, rng)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<I, F, R> SampleUniform for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Sampler = UniformDecimal<I, F, R>;
}

// ============================================================================
// `UniformWrapping<S>`, `UniformSaturating<S>`, and `UniformRounded<S, P>`
// ============================================================================

/// The [`UniformSampler`] back-end for [`Wrapping<T>`](Wrapping), over the sampler `S` of `T`.
///
/// Samples as the inner type `T` does: for a native integer that is `rand`'s own algorithm, with
/// its tiny bias and its use of the generator. The "without a bias" promise is for this crate's
/// own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformWrapping<S> {
  inner: S,
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<S: UniformSampler> UniformSampler for UniformWrapping<S>
where
  S::X: SampleUniform,
{
  type X = Wrapping<S::X>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new_inclusive(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    Wrapping(self.inner.sample(rng))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single(&low.borrow().0, &high.borrow().0, rng).map(Wrapping)
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single_inclusive(&low.borrow().0, &high.borrow().0, rng).map(Wrapping)
  }
}

/// Samples a range of [`Wrapping<T>`](Wrapping) as the inner type `T` does.
///
/// For a native integer that is `rand`'s own algorithm, with its tiny bias and its use of the
/// generator; the "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> SampleUniform for Wrapping<T> {
  type Sampler = UniformWrapping<T::Sampler>;
}

/// The [`UniformSampler`] back-end for [`Saturating<T>`](Saturating), over the sampler `S` of `T`.
///
/// Samples as the inner type `T` does: for a native integer that is `rand`'s own algorithm, with
/// its tiny bias and its use of the generator. The "without a bias" promise is for this crate's
/// own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UniformSaturating<S> {
  inner: S,
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<S: UniformSampler> UniformSampler for UniformSaturating<S>
where
  S::X: SampleUniform,
{
  type X = Saturating<S::X>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new_inclusive(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    Saturating(self.inner.sample(rng))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single(&low.borrow().0, &high.borrow().0, rng).map(Saturating)
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single_inclusive(&low.borrow().0, &high.borrow().0, rng).map(Saturating)
  }
}

/// Samples a range of [`Saturating<T>`](Saturating) as the inner type `T` does.
///
/// For a native integer that is `rand`'s own algorithm, with its tiny bias and its use of the
/// generator; the "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> SampleUniform for Saturating<T> {
  type Sampler = UniformSaturating<T::Sampler>;
}

/// The [`UniformSampler`] back-end for [`Rounded<D, P>`](Rounded), over the sampler `S` of `D`.
///
/// Samples as the inner type `D` does: for a native integer that is `rand`'s own algorithm, with
/// its tiny bias and its use of the generator. The "without a bias" promise is for this crate's
/// own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformRounded<S, P> {
  inner: S,
  _policy: PhantomData<fn() -> P>,
}

// By hand, as for `Rounded`: a derived implementation would bound the policy, which holds nothing.
impl<S: Clone, P> Clone for UniformRounded<S, P> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _policy: PhantomData,
    }
  }
}

impl<S: Copy, P> Copy for UniformRounded<S, P> {}

impl<S: PartialEq, P> PartialEq for UniformRounded<S, P> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.inner == other.inner
  }
}

impl<S: Eq, P> Eq for UniformRounded<S, P> {}

impl<S: fmt::Debug, P> fmt::Debug for UniformRounded<S, P> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformRounded")
      .field("inner", &self.inner)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<S: UniformSampler, P> UniformSampler for UniformRounded<S, P>
where
  S::X: SampleUniform,
{
  type X = Rounded<S::X, P>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new(low.borrow().as_inner(), high.borrow().as_inner()).map(|inner| Self {
      inner,
      _policy: PhantomData,
    })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::new_inclusive(low.borrow().as_inner(), high.borrow().as_inner()).map(|inner| Self {
      inner,
      _policy: PhantomData,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    Rounded::new(self.inner.sample(rng))
  }

  #[inline]
  fn sample_single<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single(low.borrow().as_inner(), high.borrow().as_inner(), rng).map(Rounded::new)
  }

  #[inline]
  fn sample_single_inclusive<RngT: Rng + ?Sized, B1, B2>(
    low: B1,
    high: B2,
    rng: &mut RngT,
  ) -> Result<Self::X, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    S::sample_single_inclusive(low.borrow().as_inner(), high.borrow().as_inner(), rng)
      .map(Rounded::new)
  }
}

/// Samples a range of [`Rounded<D, P>`](Rounded) as the inner type `D` does.
///
/// For a native integer that is `rand`'s own algorithm, with its tiny bias and its use of the
/// generator; the "without a bias" promise is for this crate's own types.
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D: SampleUniform, P> SampleUniform for Rounded<D, P> {
  type Sampler = UniformRounded<D::Sampler, P>;
}
