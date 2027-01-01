//! Unbiased uniform range sampling for [`DynamicDecimal`] over fixed storages and `Growable`.
//!
//! [`StandardUniform`](::rand::distr::StandardUniform) is intentionally omitted for
//! [`DynamicDecimal`] and `GrowableDecimal`: a run-time `i32` scale gives no sensible "every value"
//! distribution. Use `rand::distr::Uniform` or `RngExt::random_range` (backed by
//! [`UniformDynamicDecimal`]) with explicit bounds instead.

use core::{cmp::Ordering, fmt};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::borrow::Cow;

use ::rand::{
  Rng,
  distr::uniform::{Error, SampleBorrow, SampleUniform, UniformSampler},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use crate::{
  DigitCount, DynamicDecimal, DynamicDecimalError, VariableScale,
  decimal::{DynamicSealed, FixedRow},
  layout::Token,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growable, width::Canonical};

/// Unpacks `bytes` (`bytes.len() <= 128`) in little-endian order into 16 `u64` words.
#[inline]
fn le_bytes_to_words(bytes: &[u8]) -> [u64; 16] {
  let mut out = [0u64; 16];
  for (slot, chunk) in out.iter_mut().zip(bytes.chunks(8)) {
    let mut word = [0u8; 8];
    word[..chunk.len()].copy_from_slice(chunk);
    *slot = u64::from_le_bytes(word);
  }
  out
}

/// Packs the low `dst.len()` (`<= 128`) bytes of `words` in little-endian order into `dst`.
#[inline]
fn words_to_le_bytes(words: &[u64; 16], dst: &mut [u8]) {
  for (chunk, &word) in dst.chunks_mut(8).zip(words.iter()) {
    chunk.copy_from_slice(&word.to_le_bytes()[..chunk.len()]);
  }
}

/// Compares two unsigned little-endian word slices of equal length.
#[inline]
fn cmp_fixed_words(a: &[u64], b: &[u64]) -> Ordering {
  let mut i = a.len();
  while i > 0 {
    i -= 1;
    match a[i].cmp(&b[i]) {
      Ordering::Equal => {}
      ord => return ord,
    }
  }
  Ordering::Equal
}

/// Bit length of the first `count` little-endian words (`0` when all are zero).
#[inline]
fn fixed_words_bit_len(words: &[u64]) -> u32 {
  let mut i = words.len();
  while i > 0 {
    i -= 1;
    if words[i] != 0 {
      return (i as u32) * 64 + (64 - words[i].leading_zeros());
    }
  }
  0
}

/// Computes `(high - low) mod 2^(8 * width)` in `width.div_ceil(8)` little-endian `u64` words.
#[inline]
fn sub_words_mod(high: &[u64; 16], low: &[u64; 16], width: usize) -> [u64; 16] {
  let mut out = [0u64; 16];
  let word_count = width.div_ceil(8);
  let mut borrow = false;
  for i in 0..word_count {
    let (d1, b1) = high[i].overflowing_sub(low[i]);
    let (d2, b2) = d1.overflowing_sub(u64::from(borrow));
    out[i] = d2;
    borrow = b1 || b2;
  }
  let rem = width % 8;
  if rem != 0 {
    out[word_count - 1] &= (1u64 << (rem * 8)) - 1;
  }
  out
}

/// Subtracts `1` in place from `words[..word_count]`.
#[inline]
fn sub_one_words(words: &mut [u64], word_count: usize) {
  for slot in &mut words[..word_count] {
    let (next, borrow) = slot.overflowing_sub(1);
    *slot = next;
    if !borrow {
      break;
    }
  }
}

/// Computes `(low + offset) mod 2^(8 * width)` in `width.div_ceil(8)` little-endian `u64` words.
#[inline]
fn add_words_mod(low: &[u64; 16], offset: &[u64; 16], width: usize) -> [u64; 16] {
  let mut out = [0u64; 16];
  let word_count = width.div_ceil(8);
  let mut carry = false;
  for i in 0..word_count {
    let (s1, c1) = low[i].overflowing_add(offset[i]);
    let (s2, c2) = s1.overflowing_add(u64::from(carry));
    out[i] = s2;
    carry = c1 || c2;
  }
  let rem = width % 8;
  if rem != 0 {
    out[word_count - 1] &= (1u64 << (rem * 8)) - 1;
  }
  out
}

/// Rejection-samples a uniformly distributed unsigned offset in `0..=span` using `span_bits`
/// random bits per trial (0 draws for `span_bits == 0`, one `next_u32()` for `1..=32`, and
/// `ceil(span_bits / 64)` `next_u64()` draws above 32 bits).
#[inline]
fn sample_offset_fixed<RngT: Rng + ?Sized>(
  span: &[u64; 16],
  span_bits: u32,
  rng: &mut RngT,
) -> [u64; 16] {
  if span_bits == 0 {
    return [0u64; 16];
  }
  let active = (span_bits as usize).div_ceil(64);
  let top_bits = ((span_bits - 1) % 64) + 1;
  let top_mask = if top_bits == 64 {
    u64::MAX
  } else {
    (1u64 << top_bits) - 1
  };
  loop {
    let mut cand = [0u64; 16];
    if span_bits <= 32 {
      cand[0] = u64::from(rng.next_u32()) & top_mask;
    } else {
      for slot in &mut cand[..active] {
        *slot = rng.next_u64();
      }
      cand[active - 1] &= top_mask;
    }
    if cmp_fixed_words(&cand[..active], &span[..active]) != Ordering::Greater {
      return cand;
    }
  }
}

/// Tells whether a range whose bounds compare as `order` holds no value.
#[inline]
const fn is_empty_range(order: Ordering, inclusive: bool) -> bool {
  match order {
    Ordering::Less => false,
    Ordering::Equal => !inclusive,
    Ordering::Greater => true,
  }
}

/// The error of a range whose bounds have no common scale within the digits of their type. The
/// bound that has too many digits is farther from zero than the other one: `reversed` tells that
/// it lies on the wrong side, so that the range is empty.
#[inline]
const fn misaligned(reversed: bool) -> Error {
  if reversed {
    Error::EmptyRange
  } else {
    Error::NonFinite
  }
}

/// A validated fixed-width range at the greater of its two scales, in words: no value is built for
/// it, so a heap row allocates only what is returned.
struct AlignedFixed {
  scale: i32,
  low: [u64; 16],
  span: [u64; 16],
  span_bits: u32,
}

/// Returns the coefficient of `value` in words.
#[inline]
fn words_of_fixed<T: FixedRow>(value: &T) -> [u64; 16] {
  let mut bytes = [0u8; 128];
  let bytes = &mut bytes[..T::COEFF_BYTES];
  value.write_coeff_le(bytes);
  le_bytes_to_words(bytes)
}

/// Returns the coefficient of `value` at `scale` in words.
#[inline]
fn words_of_fixed_at<T: FixedRow>(value: &T, scale: i32) -> Result<[u64; 16], DynamicDecimalError> {
  let mut bytes = [0u8; 128];
  let bytes = &mut bytes[..T::COEFF_BYTES];
  value.write_coeff_le_at(scale, bytes)?;
  Ok(le_bytes_to_words(bytes))
}

/// Builds the value of a valid coefficient in words.
#[inline]
fn fixed_of_words<T: FixedRow>(words: &[u64; 16], scale: i32) -> T {
  let mut bytes = [0u8; 128];
  let bytes = &mut bytes[..T::COEFF_BYTES];
  words_to_le_bytes(words, bytes);
  T::from_validated_coeff_le(bytes, scale)
}

/// Compares two full-width coefficients of `T`.
fn cmp_coeff_words<T>(a: &[u64; 16], b: &[u64; 16]) -> Ordering
where
  T: VariableScale + FixedRow,
{
  // Two's complement with its sign bit flipped is in the order of unsigned numbers.
  let top = T::COEFF_BYTES.div_ceil(8) - 1;
  let flip = if T::SIGNED {
    1_u64 << ((T::COEFF_BYTES * 8 - 1) % 64)
  } else {
    0
  };
  (a[top] ^ flip)
    .cmp(&(b[top] ^ flip))
    .then_with(|| cmp_fixed_words(&a[..top], &b[..top]))
}

/// Validates and aligns a fixed-width dynamic range.
fn align_fixed<T>(low: &T, high: &T, inclusive: bool) -> Result<AlignedFixed, Error>
where
  T: VariableScale + FixedRow,
{
  let scale = low.scale().max(high.scale());
  let low = words_of_fixed_at(low, scale).map_err(|_| misaligned(!low.is_negative()))?;
  let high = words_of_fixed_at(high, scale).map_err(|_| misaligned(high.is_negative()))?;
  if is_empty_range(cmp_coeff_words::<T>(&low, &high), inclusive) {
    return Err(Error::EmptyRange);
  }
  let width = T::COEFF_BYTES;
  let word_count = width.div_ceil(8);
  let mut span = sub_words_mod(&high, &low, width);
  if !inclusive {
    sub_one_words(&mut span, word_count);
  }
  let span_bits = fixed_words_bit_len(&span[..word_count]);
  Ok(AlignedFixed {
    scale,
    low,
    span,
    span_bits,
  })
}

/// Builds the precomputed inclusive range bounds `(low_aligned, high_inclusive, span_bits)` for a
/// fixed-width [`DynamicDecimal`].
pub(crate) fn bounds_fixed<T>(low: &T, high: &T, inclusive: bool) -> Result<(T, T, u32), Error>
where
  T: VariableScale + FixedRow,
{
  let range = align_fixed(low, high, inclusive)?;
  let high = add_words_mod(&range.low, &range.span, T::COEFF_BYTES);
  Ok((
    fixed_of_words(&range.low, range.scale),
    fixed_of_words(&high, range.scale),
    range.span_bits,
  ))
}

/// Draws one unbiased sample from precomputed inclusive fixed-width [`DynamicDecimal`] bounds.
pub(crate) fn sample_fixed<T, RngT>(low: &T, high: &T, span_bits: u32, rng: &mut RngT) -> T
where
  T: VariableScale + FixedRow,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return low.clone();
  }
  let low_words = words_of_fixed(low);
  let span = sub_words_mod(&words_of_fixed(high), &low_words, T::COEFF_BYTES);
  let offset = sample_offset_fixed(&span, span_bits, rng);
  let sum = add_words_mod(&low_words, &offset, T::COEFF_BYTES);
  fixed_of_words(&sum, low.scale())
}

/// Draws one unbiased sample directly from `low..high` or `low..=high` for a fixed-width
/// [`DynamicDecimal`].
pub(crate) fn sample_single_fixed<T, RngT>(
  low: &T,
  high: &T,
  inclusive: bool,
  rng: &mut RngT,
) -> Result<T, Error>
where
  T: VariableScale + FixedRow,
  RngT: Rng + ?Sized,
{
  let range = align_fixed(low, high, inclusive)?;
  let offset = sample_offset_fixed(&range.span, range.span_bits, rng);
  let sum = add_words_mod(&range.low, &offset, T::COEFF_BYTES);
  Ok(fixed_of_words(&sum, range.scale))
}

/// Returns the coefficient of `value` at `scale`, borrowed if it has that scale.
#[cfg(any(feature = "std", feature = "alloc"))]
fn growable_at<D>(
  value: &DynamicDecimal<D, Growable>,
  scale: i32,
) -> Result<Cow<'_, Growable>, DynamicDecimalError>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  if value.scale() == scale {
    return Ok(Cow::Borrowed(value.as_repr()));
  }
  let (coefficient, _) = value.rescale_exact(scale)?.into_parts();
  Ok(Cow::Owned(coefficient))
}

/// The length of a span in bits and its top word, both 0 for a span of 0.
#[cfg(any(feature = "std", feature = "alloc"))]
#[derive(Clone, Copy)]
struct SpanTop {
  bits: u32,
  word: u64,
}

/// Returns the length and the top word of `high - low - offset`, less one for an exclusive range,
/// or `None` if that is negative.
#[cfg(any(feature = "std", feature = "alloc"))]
fn growable_rest(
  low: &Growable,
  high: &Growable,
  inclusive: bool,
  offset: &[u64],
) -> Option<SpanTop> {
  let word = |value: &Growable, i: usize| {
    let word = i128::from(value.live().get(i).copied().unwrap_or(0));
    if value.is_negative() { -word } else { word }
  };
  let mut carry = -i128::from(!inclusive);
  let mut top = SpanTop { bits: 0, word: 0 };
  // The difference can have one bit more than the longer bound, hence one word more.
  for i in 0..=low.live().len().max(high.live().len()) {
    let offset = i128::from(offset.get(i).copied().unwrap_or(0));
    let sum = word(high, i) - word(low, i) - offset + carry;
    let rest = sum as u64;
    if rest != 0 {
      top = SpanTop {
        bits: i as u32 * 64 + (64 - rest.leading_zeros()),
        word: rest,
      };
    }
    carry = sum >> 64;
  }
  (carry == 0).then_some(top)
}

/// A validated `Growable` range at the greater of its two scales. A bound that has that scale is
/// borrowed. `high` is the bound itself, which an exclusive range leaves out, and the span, which
/// reaches the last value of the range, is known by its length and its top word.
#[cfg(any(feature = "std", feature = "alloc"))]
struct AlignedGrowable<'a> {
  scale: i32,
  low: Cow<'a, Growable>,
  high: Cow<'a, Growable>,
  span: SpanTop,
}

/// Precomputed inclusive bounds and span bit width for a `Growable` decimal range.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) type GrowableBounds<D> = (
  DynamicDecimal<D, Growable>,
  DynamicDecimal<D, Growable>,
  u32,
);

/// Validates and aligns a `Growable` range.
#[cfg(any(feature = "std", feature = "alloc"))]
fn align_growable<'a, D>(
  low: &'a DynamicDecimal<D, Growable>,
  high: &'a DynamicDecimal<D, Growable>,
  inclusive: bool,
) -> Result<AlignedGrowable<'a>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  // Only long bounds that nearly agree are converted before their order is known.
  if let Some(order) = low.compare_in_place(high)
    && is_empty_range(order, inclusive)
  {
    return Err(Error::EmptyRange);
  }
  let scale = low.scale().max(high.scale());
  let low = growable_at(low, scale).map_err(|_| misaligned(!low.is_negative()))?;
  let high = growable_at(high, scale).map_err(|_| misaligned(high.is_negative()))?;
  let span = growable_rest(&low, &high, inclusive, &[]).ok_or(Error::EmptyRange)?;
  Ok(AlignedGrowable {
    scale,
    low,
    high,
    span,
  })
}

/// Builds the precomputed inclusive range bounds `(low_aligned, high_inclusive, span_bits)` for a
/// `Growable` decimal.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn bounds_growable<D>(
  low: &DynamicDecimal<D, Growable>,
  high: &DynamicDecimal<D, Growable>,
  inclusive: bool,
) -> Result<GrowableBounds<D>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let range = align_growable(low, high, inclusive)?;
  let high = if inclusive {
    range.high.into_owned()
  } else {
    Growable::less_one(range.high).map_err(|_| Error::NonFinite)?
  };
  Ok((
    DynamicDecimal::from_validated_growable(range.low.into_owned(), range.scale),
    DynamicDecimal::from_validated_growable(high, range.scale),
    range.span.bits,
  ))
}

/// Draws one unbiased value of a range whose `span` is not 0.
#[cfg(any(feature = "std", feature = "alloc"))]
fn draw_growable<RngT>(
  low: &Growable,
  high: &Growable,
  inclusive: bool,
  span: SpanTop,
  rng: &mut RngT,
) -> Growable
where
  RngT: Rng + ?Sized,
{
  let active = span.bits.div_ceil(64) as usize;
  let mask = u64::MAX >> span.word.leading_zeros();
  // The value is drawn in this block, and is no longer than the bounds.
  let room = active.max(low.live().len()).max(high.live().len());
  let mut words = Growable::alloc_words(room).expect("a value of the range fits allocation limits");
  loop {
    if span.bits <= 32 {
      words[0] = u64::from(rng.next_u32());
    } else {
      for word in &mut words[..active] {
        *word = rng.next_u64();
      }
    }
    words[active - 1] &= mask;
    // The top word tells, unless it is that of the span.
    let accepted = match words[active - 1].cmp(&span.word) {
      Ordering::Less => true,
      Ordering::Equal => growable_rest(low, high, inclusive, &words[..active]).is_some(),
      Ordering::Greater => false,
    };
    if accepted {
      return low.add_to(words);
    }
  }
}

/// Draws one unbiased sample from precomputed inclusive `Growable` decimal bounds.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn sample_growable<D, RngT>(
  low: &DynamicDecimal<D, Growable>,
  high: &DynamicDecimal<D, Growable>,
  span_bits: u32,
  rng: &mut RngT,
) -> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return low.clone();
  }
  let (from, to) = (low.as_repr(), high.as_repr());
  let span = growable_rest(from, to, true, &[]).expect("a sampler holds a range");
  let drawn = draw_growable(from, to, true, span, rng);
  DynamicDecimal::from_validated_growable(drawn, low.scale())
}

/// Draws one unbiased sample directly from `low..high` or `low..=high` for a `Growable` decimal.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn sample_single_growable<D, RngT>(
  low: &DynamicDecimal<D, Growable>,
  high: &DynamicDecimal<D, Growable>,
  inclusive: bool,
  rng: &mut RngT,
) -> Result<DynamicDecimal<D, Growable>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  RngT: Rng + ?Sized,
{
  let range = align_growable(low, high, inclusive)?;
  let drawn = if range.span.bits != 0 {
    draw_growable(&range.low, &range.high, inclusive, range.span, rng)
  } else {
    // One value, in the block of a bound that was converted.
    match (range.low, range.high) {
      (Cow::Borrowed(low), Cow::Owned(mut block)) => {
        block.clone_from(low);
        block
      }
      (low, _) => low.into_owned(),
    }
  };
  Ok(DynamicDecimal::from_validated_growable(drawn, range.scale))
}

/// The [`UniformSampler`] back-end for [`DynamicDecimal<D, R>`](DynamicDecimal) (including
/// `GrowableDecimal`).
///
/// Both bounds are brought to the finer of their two scales (`max(low.scale(), high.scale())`)
/// exactly; every multiple of that unit in the range is sampled uniformly without bias, and the
/// result carries that scale. Empty ranges return [`Error::EmptyRange`], and a bound that has more
/// than `D` digits at that scale gives [`Error::NonFinite`].
///
/// `StandardUniform` is intentionally not implemented for `DynamicDecimal` because a run-time
/// `i32` scale has no sensible uniform distribution over all values; use ranges instead:
///
/// ```compile_fail,E0277
/// use karat::aliases::D18;
/// use rand::distr::{Distribution, StandardUniform};
///
/// fn need_standard<T>() where StandardUniform: Distribution<T> {}
/// need_standard::<D18>();
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub struct UniformDynamicDecimal<D, R = <D as DigitCount>::Signed> {
  low: DynamicDecimal<D, R>,
  high: DynamicDecimal<D, R>,
  span_bits: u32,
}

impl<D, R: Clone> Clone for UniformDynamicDecimal<D, R> {
  #[inline]
  fn clone(&self) -> Self {
    Self {
      low: self.low.clone(),
      high: self.high.clone(),
      span_bits: self.span_bits,
    }
  }
}

impl<D, R: Copy> Copy for UniformDynamicDecimal<D, R> {}

impl<D, R: PartialEq> PartialEq for UniformDynamicDecimal<D, R> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.low.as_parts() == other.low.as_parts()
      && self.high.as_parts() == other.high.as_parts()
      && self.span_bits == other.span_bits
  }
}

impl<D, R: Eq> Eq for UniformDynamicDecimal<D, R> {}

impl<D, R: fmt::Debug> fmt::Debug for UniformDynamicDecimal<D, R> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UniformDynamicDecimal")
      .field("low", &self.low)
      .field("high", &self.high)
      .field("span_bits", &self.span_bits)
      .finish()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D, R> UniformSampler for UniformDynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type X = DynamicDecimal<D, R>;

  #[inline]
  fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let (low, high, span_bits) =
      <DynamicDecimal<D, R> as DynamicSealed>::rand_bounds(low.borrow(), high.borrow(), false)?;
    Ok(Self {
      low,
      high,
      span_bits,
    })
  }

  #[inline]
  fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
  where
    B1: SampleBorrow<Self::X> + Sized,
    B2: SampleBorrow<Self::X> + Sized,
  {
    let (low, high, span_bits) =
      <DynamicDecimal<D, R> as DynamicSealed>::rand_bounds(low.borrow(), high.borrow(), true)?;
    Ok(Self {
      low,
      high,
      span_bits,
    })
  }

  #[inline]
  fn sample<RngT: Rng + ?Sized>(&self, rng: &mut RngT) -> Self::X {
    <DynamicDecimal<D, R> as DynamicSealed>::rand_sample(
      &self.low,
      &self.high,
      self.span_bits,
      rng,
      Token::new(),
    )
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
    <DynamicDecimal<D, R> as DynamicSealed>::rand_sample_single(
      low.borrow(),
      high.borrow(),
      false,
      rng,
    )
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
    <DynamicDecimal<D, R> as DynamicSealed>::rand_sample_single(
      low.borrow(),
      high.borrow(),
      true,
      rng,
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
impl<D, R> SampleUniform for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  type Sampler = UniformDynamicDecimal<D, R>;
}
