//! `rand` (`0.10`, `no_std`) distributions and unbiased uniform range samplers for karat's types.
//!
//! All implementations depend only on `rand` with `default-features = false` (`rand_core` in
//! `core`), work on 16-, 32-, and 64-bit targets, and never introduce modulo bias:
//!
//! - [`StandardUniform`] samples [`Uint`], [`Int`], [`FixedBits`], [`FixedBytes`], and
//!   [`FixedHash`] uniformly over all `2^Bits` canonical bit patterns (masking or sign-extending
//!   bits above `Bits`, and consuming zero RNG output at zero bits).
//! - [`StandardUniform`] samples [`NonZeroUint`] and [`NonZeroInt`] (requiring `Bits: NonZero`)
//!   uniformly over all non-zero values via rejection sampling on the inline storage.
//! - [`StandardUniform`] samples [`Decimal`] uniformly over all representable coefficients in
//!   `MIN..=MAX` via unbiased rejection sampling.
//! - [`StandardUniform`] samples [`Wrapping`], [`Saturating`], and [`Rounded`] by delegating to
//!   their inner types.
//! - [`SampleUniform`] and [`UniformSampler`] (backing `rand::distr::Uniform` and
//!   `RngExt::random_range`) are implemented for [`Uint`], [`Int`], [`Decimal`], [`Wrapping`],
//!   [`Saturating`], and [`Rounded`] using bit-masked rejection sampling over the exact span
//!   `high - low` (handling full-width `MIN..=MAX` spans without overflow, single-value ranges
//!   with zero RNG draws, and returning [`Error::EmptyRange`] on empty intervals).

use core::{
  cell::{Cell, RefCell},
  cmp::Ordering,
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
  FixedNonZero, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded,
  Saturating, Uint, UintRepr, Wrapping,
  bytes::repr::BytesCore,
  i1024,
  integer::byte_count,
  layout::{InlineCore, Layout, Storage, Token},
  u1024,
  width::{IntCore, UintCore},
};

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
/// per trial (strictly unbiased; acceptance probability `> 1/2`, expected draws `< 2`).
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

/// Validates `[low, high)` or `[low, high]` for `Uint` and returns `(span, span_bits)`.
#[inline]
fn uint_inline_span<U>(low: &U, high: &U, bits: u32, inclusive: bool) -> Result<(U, u32), Error>
where
  U: UintCore,
{
  match low.compare(high, Token::new()) {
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
    Some(idx) => idx + 1,
    None => 0,
  };
  Ok((span, span_bits))
}

/// Validates `[low, high)` or `[low, high]` for `Int` and returns the unsigned span and bit width.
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
  match low.repr.compare(&high.repr, Token::new()) {
    Ordering::Greater => return Err(Error::EmptyRange),
    Ordering::Equal if !inclusive => return Err(Error::EmptyRange),
    _ => {}
  }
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
  let (mut span_u, _) = high_u.overflowing_sub_bits(&low_u, B::U32, Token::new());
  if !inclusive {
    let one = <<R::Inline as IntCore>::Magnitude as UintCore>::from_words(
      |index| u64::from(index == 0),
      B::U32,
      Token::new(),
    );
    span_u = span_u.overflowing_sub_bits(&one, B::U32, Token::new()).0;
  }
  let span_bits = match span_u.highest_one_bits(B::U32, Token::new()) {
    Some(idx) => idx + 1,
    None => 0,
  };
  Ok((span_u, span_bits))
}

/// Validates `[low, high)` or `[low, high]` for decimal coefficients and returns
/// `(low, high_inclusive, span_bits)`.
#[inline]
fn decimal_range_bounds<R>(
  low: R::Inline,
  high: R::Inline,
  inclusive: bool,
) -> Result<(R::Inline, R::Inline, u32), Error>
where
  R: Storage,
{
  match low.cmp(&high) {
    Ordering::Greater => return Err(Error::EmptyRange),
    Ordering::Equal if !inclusive => return Err(Error::EmptyRange),
    _ => {}
  }
  let (high_inc, span): (R::Inline, u1024) = if R::SIGNED {
    let lo: i1024 = low.convert(Token::new());
    let mut hi: i1024 = high.convert(Token::new());
    if !inclusive {
      hi = hi.wrapping_sub(&i1024::ONE);
    }
    let span = hi.cast_unsigned().wrapping_sub(&lo.cast_unsigned());
    (hi.convert(Token::new()), span)
  } else {
    let lo: u1024 = low.convert(Token::new());
    let mut hi: u1024 = high.convert(Token::new());
    if !inclusive {
      hi = hi.wrapping_sub(&u1024::ONE);
    }
    let span = hi.wrapping_sub(&lo);
    (hi.convert(Token::new()), span)
  };
  let span_bits = match span.repr.highest_one_bits(1024, Token::new()) {
    Some(idx) => idx + 1,
    None => 0,
  };
  Ok((low, high_inc, span_bits))
}

/// Samples a uniformly distributed decimal coefficient in `low..=high` given precomputed
/// `span_bits`.
#[inline]
fn sample_decimal_coeff_inclusive<R, RngT>(
  low: R::Inline,
  high: R::Inline,
  span_bits: u32,
  rng: &mut RngT,
) -> R::Inline
where
  R: Storage,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return low;
  }
  if R::SIGNED {
    let lo: i1024 = low.convert(Token::new());
    let hi: i1024 = high.convert(Token::new());
    let span = hi.cast_unsigned().wrapping_sub(&lo.cast_unsigned());
    let offset = Uint::wrap(sample_uint_offset_inclusive(&span.repr, span_bits, rng));
    lo.wrapping_add_unsigned(&offset).convert(Token::new())
  } else {
    let lo: u1024 = low.convert(Token::new());
    let hi: u1024 = high.convert(Token::new());
    let span = hi.wrapping_sub(&lo);
    let offset = Uint::wrap(sample_uint_offset_inclusive(&span.repr, span_bits, rng));
    lo.wrapping_add(&offset).convert(Token::new())
  }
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
    Uint::wrap(R::from_inline(inline, Token::new()))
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
    Int::wrap(R::from_inline(inline, Token::new()))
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
        let repr = <R::Integer as UintCore>::from_inline(inline, Token::new());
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
        let repr = <R::Integer as IntCore>::from_inline(inline, Token::new());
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
    let bytes = byte_count(B::U32);
    let mut word = 0u64;
    let mut rem = 0usize;
    let inline = <R::Inline as BytesCore>::from_be_byte_fn(
      B::U32,
      |_| {
        if rem == 0 {
          if bytes <= 4 {
            word = u64::from(rng.next_u32());
            rem = 4;
          } else {
            word = rng.next_u64();
            rem = 8;
          }
        }
        let byte = word as u8;
        word >>= 8;
        rem -= 1;
        byte
      },
      Token::new(),
    );
    FixedBytes::wrap(R::from_inline(inline, Token::new()))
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
    // Signed layouts hold at most 307 digits (`2 * (10^307 - 1) < 2^1024`), and unsigned layouts
    // at most 308 digits (`10^308 - 1 < 2^1024`).
    let (max_u, span, span_bits): (u1024, u1024, u32) = const {
      let max_u = crate::int::u1024::max_magnitude(Decimal::<I, F, R>::DIGITS);
      let span = if R::SIGNED {
        max_u.wrapping_add(&max_u)
      } else {
        max_u
      };
      let span_bits = match span.highest_one() {
        Some(idx) => idx + 1,
        None => 0,
      };
      (max_u, span, span_bits)
    };
    let offset = Uint::wrap(sample_uint_offset_inclusive(&span.repr, span_bits, rng));
    let coeff: R::Inline = if R::SIGNED {
      let lo: i1024 = max_u.cast_signed().wrapping_neg();
      lo.wrapping_add_unsigned(&offset).convert(Token::new())
    } else {
      offset.convert(Token::new())
    };
    Decimal::from_coeff(R::from_twin(coeff, Token::new()))
  }
}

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
      span: Uint::wrap(R::from_inline(span_inline, Token::new())),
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
      span: Uint::wrap(R::from_inline(span_inline, Token::new())),
      span_bits,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    let low = self.low.repr.inline(Token::new());
    let span = self.span.repr.inline(Token::new());
    let offset = sample_uint_offset_inclusive(span, self.span_bits, rng);
    let (result, _) = low.overflowing_add_bits(&offset, B::U32, Token::new());
    Uint::wrap(R::from_inline(result, Token::new()))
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
    Ok(Uint::wrap(R::from_inline(result, Token::new())))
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
    Ok(Uint::wrap(R::from_inline(result, Token::new())))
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
  high: Decimal<I, F, R>,
  span_bits: u32,
}

impl<I, F, R: Clone> Clone for UniformDecimal<I, F, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      low: self.low.clone(),
      high: self.high.clone(),
      span_bits: self.span_bits,
    }
  }
}

impl<I, F, R: Copy> Copy for UniformDecimal<I, F, R> {}

impl<I, F, R: PartialEq> PartialEq for UniformDecimal<I, F, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.low == other.low && self.high == other.high && self.span_bits == other.span_bits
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
      .field("high", &self.high)
      .field("span_bits", &self.span_bits)
      .finish()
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
    let (lo, hi, span_bits) = decimal_range_bounds::<R>(
      low.borrow().repr.twin(Token::new()),
      high.borrow().repr.twin(Token::new()),
      false,
    )?;
    Ok(Self {
      low: Decimal::from_coeff(R::from_twin(lo, Token::new())),
      high: Decimal::from_coeff(R::from_twin(hi, Token::new())),
      span_bits,
    })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let (lo, hi, span_bits) = decimal_range_bounds::<R>(
      low.borrow().repr.twin(Token::new()),
      high.borrow().repr.twin(Token::new()),
      true,
    )?;
    Ok(Self {
      low: Decimal::from_coeff(R::from_twin(lo, Token::new())),
      high: Decimal::from_coeff(R::from_twin(hi, Token::new())),
      span_bits,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    let coeff = sample_decimal_coeff_inclusive::<R, RngT>(
      self.low.repr.twin(Token::new()),
      self.high.repr.twin(Token::new()),
      self.span_bits,
      rng,
    );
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
    let (lo, hi, span_bits) = decimal_range_bounds::<R>(
      low.borrow().repr.twin(Token::new()),
      high.borrow().repr.twin(Token::new()),
      false,
    )?;
    let coeff = sample_decimal_coeff_inclusive::<R, RngT>(lo, hi, span_bits, rng);
    Ok(Decimal::from_coeff(R::from_twin(coeff, Token::new())))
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
    let (lo, hi, span_bits) = decimal_range_bounds::<R>(
      low.borrow().repr.twin(Token::new()),
      high.borrow().repr.twin(Token::new()),
      true,
    )?;
    let coeff = sample_decimal_coeff_inclusive::<R, RngT>(lo, hi, span_bits, rng);
    Ok(Decimal::from_coeff(R::from_twin(coeff, Token::new())))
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
// `UniformWrapping<T>`, `UniformSaturating<T>`, and `UniformRounded<D, P>`
// ============================================================================

/// The [`UniformSampler`] back-end for [`Wrapping<T>`](Wrapping).
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformWrapping<T: SampleUniform> {
  inner: T::Sampler,
}

impl<T: SampleUniform> Clone for UniformWrapping<T>
where
  T::Sampler: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

impl<T: SampleUniform> Copy for UniformWrapping<T> where T::Sampler: Copy {}

impl<T: SampleUniform> PartialEq for UniformWrapping<T>
where
  T::Sampler: PartialEq,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.inner == other.inner
  }
}

impl<T: SampleUniform> Eq for UniformWrapping<T> where T::Sampler: Eq {}

impl<T: SampleUniform> fmt::Debug for UniformWrapping<T>
where
  T::Sampler: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformWrapping")
      .field("inner", &self.inner)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> UniformSampler for UniformWrapping<T> {
  type X = Wrapping<T>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    T::Sampler::new(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    T::Sampler::new_inclusive(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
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
    T::Sampler::sample_single(&low.borrow().0, &high.borrow().0, rng).map(Wrapping)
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
    T::Sampler::sample_single_inclusive(&low.borrow().0, &high.borrow().0, rng).map(Wrapping)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> SampleUniform for Wrapping<T> {
  type Sampler = UniformWrapping<T>;
}

/// The [`UniformSampler`] back-end for [`Saturating<T>`](Saturating).
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformSaturating<T: SampleUniform> {
  inner: T::Sampler,
}

impl<T: SampleUniform> Clone for UniformSaturating<T>
where
  T::Sampler: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
    }
  }
}

impl<T: SampleUniform> Copy for UniformSaturating<T> where T::Sampler: Copy {}

impl<T: SampleUniform> PartialEq for UniformSaturating<T>
where
  T::Sampler: PartialEq,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.inner == other.inner
  }
}

impl<T: SampleUniform> Eq for UniformSaturating<T> where T::Sampler: Eq {}

impl<T: SampleUniform> fmt::Debug for UniformSaturating<T>
where
  T::Sampler: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformSaturating")
      .field("inner", &self.inner)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> UniformSampler for UniformSaturating<T> {
  type X = Saturating<T>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    T::Sampler::new(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    T::Sampler::new_inclusive(&low.borrow().0, &high.borrow().0).map(|inner| Self { inner })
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
    T::Sampler::sample_single(&low.borrow().0, &high.borrow().0, rng).map(Saturating)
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
    T::Sampler::sample_single_inclusive(&low.borrow().0, &high.borrow().0, rng).map(Saturating)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<T: SampleUniform> SampleUniform for Saturating<T> {
  type Sampler = UniformSaturating<T>;
}

/// The [`UniformSampler`] back-end for [`Rounded<D, P>`](Rounded).
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformRounded<D: SampleUniform, P> {
  inner: D::Sampler,
  _policy: PhantomData<fn() -> P>,
}

impl<D: SampleUniform, P> Clone for UniformRounded<D, P>
where
  D::Sampler: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      _policy: PhantomData,
    }
  }
}

impl<D: SampleUniform, P> Copy for UniformRounded<D, P> where D::Sampler: Copy {}

impl<D: SampleUniform, P> PartialEq for UniformRounded<D, P>
where
  D::Sampler: PartialEq,
{
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.inner == other.inner
  }
}

impl<D: SampleUniform, P> Eq for UniformRounded<D, P> where D::Sampler: Eq {}

impl<D: SampleUniform, P> fmt::Debug for UniformRounded<D, P>
where
  D::Sampler: fmt::Debug,
{
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformRounded")
      .field("inner", &self.inner)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D: SampleUniform, P> UniformSampler for UniformRounded<D, P> {
  type X = Rounded<D, P>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    D::Sampler::new(low.borrow().as_inner(), high.borrow().as_inner()).map(|inner| Self {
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
    D::Sampler::new_inclusive(low.borrow().as_inner(), high.borrow().as_inner()).map(|inner| Self {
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
    D::Sampler::sample_single(low.borrow().as_inner(), high.borrow().as_inner(), rng)
      .map(Rounded::new)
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
    D::Sampler::sample_single_inclusive(low.borrow().as_inner(), high.borrow().as_inner(), rng)
      .map(Rounded::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D: SampleUniform, P> SampleUniform for Rounded<D, P> {
  type Sampler = UniformRounded<D, P>;
}
