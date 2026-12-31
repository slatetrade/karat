//! Unbiased uniform range sampling for [`DynamicDecimal`] over fixed storages and `Growing`.
//!
//! [`StandardUniform`](::rand::distr::StandardUniform) is intentionally omitted for
//! [`DynamicDecimal`] and `GrowingDecimal`: a run-time `i32` scale gives no sensible "every value"
//! distribution. Use `rand::distr::Uniform` or `RngExt::random_range` (backed by
//! [`UniformDynamicDecimal`]) with explicit bounds instead.

use core::{cmp::Ordering, fmt};

use ::rand::{
  Rng,
  distr::uniform::{Error, SampleBorrow, SampleUniform, UniformSampler},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use crate::{
  DigitCount, DynamicDecimal, VariableScale,
  decimal::{DynamicSealed, FixedRow},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growing, width::Canonical};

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

/// Computes `(words - 1) mod 2^(8 * width)` in `width.div_ceil(8)` little-endian `u64` words.
#[inline]
fn sub_one_words_mod(words: &[u64; 16], width: usize) -> [u64; 16] {
  let mut out = *words;
  let word_count = width.div_ceil(8);
  sub_one_words(&mut out, word_count);
  let rem = width % 8;
  if rem != 0 {
    out[word_count - 1] &= (1u64 << (rem * 8)) - 1;
  }
  out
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

/// Validated and scale-aligned fixed-width range state.
struct AlignedFixed<T> {
  low: T,
  high: T,
  low_words: [u64; 16],
  span: [u64; 16],
  span_bits: u32,
}

/// Validates and aligns a fixed-width dynamic range.
fn align_fixed<T>(low: &T, high: &T, inclusive: bool) -> Result<AlignedFixed<T>, Error>
where
  T: VariableScale + FixedRow,
{
  match low.compare(high) {
    Ordering::Greater => return Err(Error::EmptyRange),
    Ordering::Equal if !inclusive => return Err(Error::EmptyRange),
    _ => {}
  }
  let target = low.scale().max(high.scale());
  let low_a = low.rescale_exact(target).map_err(|_| Error::NonFinite)?;
  let high_a = high.rescale_exact(target).map_err(|_| Error::NonFinite)?;
  let width = T::COEFF_BYTES;
  let mut low_bytes = [0u8; 128];
  let mut high_bytes = [0u8; 128];
  low_a.write_coeff_le(&mut low_bytes[..width]);
  high_a.write_coeff_le(&mut high_bytes[..width]);
  let low_words = le_bytes_to_words(&low_bytes[..width]);
  let high_words = le_bytes_to_words(&high_bytes[..width]);
  let mut span = sub_words_mod(&high_words, &low_words, width);
  let word_count = width.div_ceil(8);
  let high_incl = if inclusive {
    high_a
  } else {
    sub_one_words(&mut span, word_count);
    let hi_words = sub_one_words_mod(&high_words, width);
    let mut hi_bytes = [0u8; 128];
    words_to_le_bytes(&hi_words, &mut hi_bytes[..width]);
    T::from_validated_coeff_le(&hi_bytes[..width], target)
  };
  let span_bits = fixed_words_bit_len(&span[..word_count]);
  Ok(AlignedFixed {
    low: low_a,
    high: high_incl,
    low_words,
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
  let aligned = align_fixed(low, high, inclusive)?;
  Ok((aligned.low, aligned.high, aligned.span_bits))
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
  let width = T::COEFF_BYTES;
  let mut low_bytes = [0u8; 128];
  let mut high_bytes = [0u8; 128];
  low.write_coeff_le(&mut low_bytes[..width]);
  high.write_coeff_le(&mut high_bytes[..width]);
  let low_words = le_bytes_to_words(&low_bytes[..width]);
  let high_words = le_bytes_to_words(&high_bytes[..width]);
  let span_words = sub_words_mod(&high_words, &low_words, width);
  let offset = sample_offset_fixed(&span_words, span_bits, rng);
  let sum = add_words_mod(&low_words, &offset, width);
  let mut out_bytes = [0u8; 128];
  words_to_le_bytes(&sum, &mut out_bytes[..width]);
  T::from_validated_coeff_le(&out_bytes[..width], low.scale())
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
  let aligned = align_fixed(low, high, inclusive)?;
  if aligned.span_bits == 0 {
    return Ok(aligned.low);
  }
  let offset = sample_offset_fixed(&aligned.span, aligned.span_bits, rng);
  let width = T::COEFF_BYTES;
  let sum = add_words_mod(&aligned.low_words, &offset, width);
  let mut out_bytes = [0u8; 128];
  words_to_le_bytes(&sum, &mut out_bytes[..width]);
  Ok(T::from_validated_coeff_le(
    &out_bytes[..width],
    aligned.low.scale(),
  ))
}

/// Computes the unsigned word span `high - low` for two aligned `Growing` decimals (`low <= high`).
#[cfg(any(feature = "std", feature = "alloc"))]
fn growing_span_words<D>(
  low: &DynamicDecimal<D, Growing>,
  high: &DynamicDecimal<D, Growing>,
) -> Result<(crate::int::work::WorkBuf<u64>, usize), Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let l_neg = low.as_repr().is_negative();
  let l_words = low.as_repr().live();
  let h_neg = high.as_repr().is_negative();
  let h_words = high.as_repr().live();
  if l_neg && !h_neg {
    Growing::add_words(l_words, h_words).map_err(|_| Error::NonFinite)
  } else if !l_neg && !h_neg {
    Growing::sub_words(h_words, l_words).map_err(|_| Error::NonFinite)
  } else {
    Growing::sub_words(l_words, h_words).map_err(|_| Error::NonFinite)
  }
}

/// Validated and scale-aligned `Growing` range state.
#[cfg(any(feature = "std", feature = "alloc"))]
struct AlignedGrowing<D> {
  low: DynamicDecimal<D, Growing>,
  high: DynamicDecimal<D, Growing>,
  span_buf: crate::int::work::WorkBuf<u64>,
  span_used: usize,
  span_bits: u32,
}

/// Precomputed inclusive bounds and span bit width for a `Growing` decimal range.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) type GrowingBounds<D> = (DynamicDecimal<D, Growing>, DynamicDecimal<D, Growing>, u32);

/// Validates and aligns a `Growing` range.
#[cfg(any(feature = "std", feature = "alloc"))]
fn align_growing<D>(
  low: &DynamicDecimal<D, Growing>,
  high: &DynamicDecimal<D, Growing>,
  inclusive: bool,
) -> Result<AlignedGrowing<D>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  match low.compare(high) {
    Ordering::Greater => return Err(Error::EmptyRange),
    Ordering::Equal if !inclusive => return Err(Error::EmptyRange),
    _ => {}
  }
  let target = low.scale().max(high.scale());
  let low_a = low.rescale_exact(target).map_err(|_| Error::NonFinite)?;
  let high_a = high.rescale_exact(target).map_err(|_| Error::NonFinite)?;
  let high_incl = if inclusive {
    high_a
  } else {
    let h_neg = high_a.as_repr().is_negative();
    let h_words = high_a.as_repr().live();
    if h_words.is_empty() {
      let mut buf = Growing::alloc_words(1).map_err(|_| Error::NonFinite)?;
      buf[0] = 1;
      DynamicDecimal::from_validated_growing(Growing::from_parts_raw(true, 1, buf), target)
    } else if !h_neg {
      let (buf, used) = Growing::sub_words(h_words, &[1]).map_err(|_| Error::NonFinite)?;
      DynamicDecimal::from_validated_growing(Growing::from_parts_raw(false, used, buf), target)
    } else {
      let (buf, used) = Growing::add_words(h_words, &[1]).map_err(|_| Error::NonFinite)?;
      DynamicDecimal::from_validated_growing(Growing::from_parts_raw(true, used, buf), target)
    }
  };
  let (span_buf, span_used) = growing_span_words(&low_a, &high_incl)?;
  let span_bits =
    u32::try_from(Growing::words_bit_len(&span_buf[..span_used])).map_err(|_| Error::NonFinite)?;
  Ok(AlignedGrowing {
    low: low_a,
    high: high_incl,
    span_buf,
    span_used,
    span_bits,
  })
}

/// Builds the precomputed inclusive range bounds `(low_aligned, high_inclusive, span_bits)` for a
/// `Growing` decimal.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn bounds_growing<D>(
  low: &DynamicDecimal<D, Growing>,
  high: &DynamicDecimal<D, Growing>,
  inclusive: bool,
) -> Result<GrowingBounds<D>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let aligned = align_growing(low, high, inclusive)?;
  Ok((aligned.low, aligned.high, aligned.span_bits))
}

/// Adds a non-negative `offset` slice to `low_a` (preserving `low_a.scale()`).
#[cfg(any(feature = "std", feature = "alloc"))]
fn add_growing_offset<D>(
  low_a: &DynamicDecimal<D, Growing>,
  offset: &[u64],
) -> DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let scale = low_a.scale();
  if offset.is_empty() {
    return low_a.clone();
  }
  let l_neg = low_a.as_repr().is_negative();
  let l_words = low_a.as_repr().live();
  if !l_neg {
    let (words, used) =
      Growing::add_words(l_words, offset).expect("sampled growing value fits within range bounds");
    return DynamicDecimal::from_validated_growing(
      Growing::from_parts_raw(false, used, words),
      scale,
    );
  }
  match Growing::cmp_words(offset, l_words) {
    Ordering::Equal => DynamicDecimal::from_validated_growing(Growing::zero(), scale),
    Ordering::Greater => {
      let (words, used) = Growing::sub_words(offset, l_words)
        .expect("sampled growing value fits within range bounds");
      DynamicDecimal::from_validated_growing(Growing::from_parts_raw(false, used, words), scale)
    }
    Ordering::Less => {
      let (words, used) = Growing::sub_words(l_words, offset)
        .expect("sampled growing value fits within range bounds");
      DynamicDecimal::from_validated_growing(Growing::from_parts_raw(true, used, words), scale)
    }
  }
}

/// Draws one unbiased sample from `low` with precomputed unsigned `span_words` and `span_bits`.
#[cfg(any(feature = "std", feature = "alloc"))]
fn sample_growing_span<D, RngT>(
  low: &DynamicDecimal<D, Growing>,
  span_words: &[u64],
  span_bits: u32,
  rng: &mut RngT,
) -> DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return low.clone();
  }
  let active = (span_bits as usize).div_ceil(64);
  let top_bits = ((span_bits - 1) % 64) + 1;
  let top_mask = if top_bits == 64 {
    u64::MAX
  } else {
    (1u64 << top_bits) - 1
  };
  if active <= 16 {
    let mut cand = [0u64; 16];
    loop {
      if span_bits <= 32 {
        cand[0] = u64::from(rng.next_u32()) & top_mask;
      } else {
        for slot in &mut cand[..active] {
          *slot = rng.next_u64();
        }
        cand[active - 1] &= top_mask;
      }
      let used = Growing::words_trimmed_len(&cand[..active]);
      if Growing::cmp_words(&cand[..used], span_words) != Ordering::Greater {
        return add_growing_offset(low, &cand[..used]);
      }
    }
  }
  let mut cand = Growing::alloc_words(active).expect("span word buffer fits allocation limits");
  loop {
    for slot in &mut cand[..active] {
      *slot = rng.next_u64();
    }
    cand[active - 1] &= top_mask;
    let used = Growing::words_trimmed_len(&cand[..active]);
    if Growing::cmp_words(&cand[..used], span_words) != Ordering::Greater {
      return add_growing_offset(low, &cand[..used]);
    }
  }
}

/// Draws one unbiased sample from precomputed inclusive `Growing` decimal bounds.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn sample_growing<D, RngT>(
  low: &DynamicDecimal<D, Growing>,
  high: &DynamicDecimal<D, Growing>,
  span_bits: u32,
  rng: &mut RngT,
) -> DynamicDecimal<D, Growing>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  RngT: Rng + ?Sized,
{
  if span_bits == 0 {
    return low.clone();
  }
  let (span_buf, span_used) =
    growing_span_words(low, high).expect("validated growing bounds fit allocation limits");
  sample_growing_span(low, &span_buf[..span_used], span_bits, rng)
}

/// Draws one unbiased sample directly from `low..high` or `low..=high` for a `Growing` decimal.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn sample_single_growing<D, RngT>(
  low: &DynamicDecimal<D, Growing>,
  high: &DynamicDecimal<D, Growing>,
  inclusive: bool,
  rng: &mut RngT,
) -> Result<DynamicDecimal<D, Growing>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  RngT: Rng + ?Sized,
{
  let aligned = align_growing(low, high, inclusive)?;
  Ok(sample_growing_span(
    &aligned.low,
    &aligned.span_buf[..aligned.span_used],
    aligned.span_bits,
    rng,
  ))
}

/// The [`UniformSampler`] back-end for [`DynamicDecimal<D, R>`](DynamicDecimal) (including
/// `GrowingDecimal`).
///
/// Both bounds are brought to the finer of their two scales (`max(low.scale(), high.scale())`)
/// exactly; every multiple of that unit in the range is sampled uniformly without bias, and the
/// result carries that scale. Empty ranges return [`Error::EmptyRange`], and bounds with no
/// common scale within `D` digits return [`Error::NonFinite`].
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
    <DynamicDecimal<D, R> as DynamicSealed>::rand_sample(&self.low, &self.high, self.span_bits, rng)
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
