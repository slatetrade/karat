//! `parity-scale-codec` (`3`, `no_std` + `alloc`) implementations for [`DynamicDecimal`] over
//! fixed storages and `Growing`, producing the exact same wire bytes as `borsh`.
//!
//! - **Fixed storages (`DynamicDecimal<D, R>: VariableScale + FixedRow`):** implement `Encode`,
//!   `EncodeLike`, `Decode`, `DecodeWithMemTracking`, and `MaxEncodedLen` (`COEFF_BYTES + 4`).
//!   Decoding validates coefficient bounds and reads the scale before accounting for any heap
//!   storage allocation via [`store`].
//! - **`Growing` (`GrowingDecimal<D>`):** implements `Encode`, `EncodeLike`, `Decode`, and
//!   `DecodeWithMemTracking` (omitting `MaxEncodedLen`, as encoded length depends on magnitude),
//!   validating headers and reading magnitude bytes in chunks of at most 4 KiB while accounting
//!   for guarded word allocations before allocating.

use parity_scale_codec::{
  Decode, DecodeWithMemTracking, Encode, EncodeLike, Error, Input, MaxEncodedLen, Output,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::store;
use crate::{
  DynamicDecimal, VariableScale,
  decimal::{DynamicSealed, FixedRow},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growing, width::Canonical};

/// Maximum magnitude read chunk size in bytes for `Growing` decoding (4 KiB, 512 `u64` words).
#[cfg(any(feature = "std", feature = "alloc"))]
const GROWING_CHUNK: usize = 4096;

/// Lends the fixed-width SCALE wire bytes (`COEFF_BYTES + 4`) of `value` to `f`.
pub(crate) fn using_encoded_fixed<T, R, F>(value: &T, f: F) -> R
where
  T: VariableScale + FixedRow,
  F: FnOnce(&[u8]) -> R,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128 + 4];
  value.write_coeff_le(&mut buf[..width]);
  buf[width..width + 4].copy_from_slice(&value.scale().to_le_bytes());
  f(&buf[..width + 4])
}

/// Writes the fixed-width SCALE wire bytes (`COEFF_BYTES + 4`) of `value` into `out`.
pub(crate) fn encode_to_fixed<T, O>(value: &T, out: &mut O)
where
  T: VariableScale + FixedRow,
  O: Output + ?Sized,
{
  using_encoded_fixed(value, |bytes| out.write(bytes));
}

/// Reads and validates a fixed-width [`DynamicDecimal`] from SCALE wire bytes, accounting for any
/// heap storage allocation via [`store`] only after validation succeeds.
pub(crate) fn decode_fixed<T, I>(input: &mut I) -> Result<T, Error>
where
  T: VariableScale + FixedRow,
  I: Input,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128];
  input.read(&mut buf[..width])?;
  T::validate_coeff_le(&buf[..width])
    .map_err(|_| Error::from("decimal coefficient out of range"))?;
  let scale = i32::decode(input)?;
  store(input, T::HEAP_BYTES, || {
    T::from_validated_coeff_le(&buf[..width], scale)
  })
}

/// Exact SCALE encoded byte length for a `Growing` decimal (`1 + 4 + mag_bytes + 4`).
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn encoded_size_growing<D>(value: &DynamicDecimal<D, Growing>) -> usize
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  9 + Growing::mag_byte_len(value.as_repr().live())
}

/// Writes the complete `Growing` wire encoding into `dst` (`dst.len() == encoded_size_growing`).
#[cfg(any(feature = "std", feature = "alloc"))]
fn write_growing_to_slice<D>(value: &DynamicDecimal<D, Growing>, dst: &mut [u8])
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let live = value.as_repr().live();
  let sign = u8::from(value.as_repr().is_negative());
  let byte_len = Growing::mag_byte_len(live);
  dst[0] = sign;
  dst[1..5].copy_from_slice(&(byte_len as u32).to_le_bytes());
  let mut pos = 5;
  if let Some((&top, init)) = live.split_last() {
    for &word in init {
      dst[pos..pos + 8].copy_from_slice(&word.to_le_bytes());
      pos += 8;
    }
    let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
    dst[pos..pos + top_bytes].copy_from_slice(&top.to_le_bytes()[..top_bytes]);
    pos += top_bytes;
  }
  dst[pos..pos + 4].copy_from_slice(&value.scale().to_le_bytes());
}

/// Writes the `Growing` SCALE wire bytes to `out` in chunks without allocating.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn encode_to_growing<D, O>(value: &DynamicDecimal<D, Growing>, out: &mut O)
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  O: Output + ?Sized,
{
  let live = value.as_repr().live();
  let sign = u8::from(value.as_repr().is_negative());
  let byte_len = Growing::mag_byte_len(live);
  let len_le = (byte_len as u32).to_le_bytes();
  out.write(&[sign, len_le[0], len_le[1], len_le[2], len_le[3]]);
  if let Some((&top, init)) = live.split_last() {
    let mut chunk = [0u8; 256];
    let mut pos = 0usize;
    for &word in init {
      chunk[pos..pos + 8].copy_from_slice(&word.to_le_bytes());
      pos += 8;
      if pos == chunk.len() {
        out.write(&chunk);
        pos = 0;
      }
    }
    let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
    if pos + top_bytes > chunk.len() {
      out.write(&chunk[..pos]);
      pos = 0;
    }
    chunk[pos..pos + top_bytes].copy_from_slice(&top.to_le_bytes()[..top_bytes]);
    out.write(&chunk[..pos + top_bytes]);
  }
  out.write(&value.scale().to_le_bytes());
}

/// Lends the `Growing` SCALE wire bytes to `f`.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn using_encoded_growing<D, T, F>(value: &DynamicDecimal<D, Growing>, f: F) -> T
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  F: FnOnce(&[u8]) -> T,
{
  let len = encoded_size_growing(value);
  if len <= 256 {
    let mut buf = [0u8; 256];
    write_growing_to_slice(value, &mut buf[..len]);
    return f(&buf[..len]);
  }
  let mut buf = std::vec![0u8; len];
  write_growing_to_slice(value, &mut buf);
  f(&buf)
}

/// Reads and validates a `Growing` decimal from SCALE wire bytes in chunks of at most 4 KiB,
/// rejecting malformed inputs before allocating and accounting for word memory via `input` hooks.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn decode_growing<D, I>(input: &mut I) -> Result<DynamicDecimal<D, Growing>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  I: Input,
{
  let sign = input.read_byte()?;
  if sign > 1 {
    return Err("invalid growing decimal sign".into());
  }
  let len = u32::decode(input)?;
  if len == 0 {
    if sign != 0 {
      return Err("negative sign on zero growing decimal".into());
    }
    let scale = i32::decode(input)?;
    return Ok(DynamicDecimal::from_validated_growing(
      Growing::zero(),
      scale,
    ));
  }
  if len > Growing::max_mag_bytes(D::U32) {
    return Err("growing decimal length exceeds digit capacity".into());
  }
  let byte_len = usize::try_from(len)
    .map_err(|_| Error::from("growing decimal length exceeds platform limit"))?;
  let total_words = byte_len.div_ceil(8);
  let total_alloc = total_words
    .checked_mul(size_of::<u64>())
    .filter(|&bytes| bytes <= isize::MAX as usize)
    .ok_or("growing decimal exceeds allocation limits")?;

  if byte_len <= GROWING_CHUNK {
    let mut buf = [0u8; GROWING_CHUNK];
    input.read(&mut buf[..byte_len])?;
    if buf[byte_len - 1] == 0 {
      return Err("non-canonical trailing zero byte in growing decimal".into());
    }
    let scale = i32::decode(input)?;
    let mut words = [0u64; GROWING_CHUNK / 8];
    Growing::pack_le_bytes(&buf[..byte_len], &mut words[..total_words]);
    if !Growing::fits_digits(&words[..total_words], D::U32)
      .map_err(|_| Error::from("decimal coefficient out of range"))?
    {
      return Err("decimal coefficient out of range".into());
    }
    return store(input, Some(total_alloc), || {
      let mut out = Growing::alloc_words(total_words)
        .expect("validated growing word count fits allocation limits");
      out.copy_from_slice(&words[..total_words]);
      DynamicDecimal::from_validated_growing(
        Growing::from_parts_raw(sign == 1, total_words, out),
        scale,
      )
    });
  }

  let mut chunk = [0u8; GROWING_CHUNK];
  input.read(&mut chunk)?;
  input.descend_ref()?;
  let result = (|| -> Result<DynamicDecimal<D, Growing>, Error> {
    let mut words = Growing::alloc_words(0)
      .map_err(|_| Error::from("growing decimal exceeds allocation limits"))?;
    let mut charged_words = 0usize;
    let mut offset = 0usize;
    let mut word_offset = 0usize;
    let mut first = true;
    while offset < byte_len {
      let take = (byte_len - offset).min(GROWING_CHUNK);
      if !first {
        input.read(&mut chunk[..take])?;
      }
      first = false;
      if offset + take == byte_len && chunk[take - 1] == 0 {
        return Err("non-canonical trailing zero byte in growing decimal".into());
      }
      let chunk_words = take.div_ceil(8);
      let next_words = word_offset + chunk_words;
      if words.len() < next_words {
        let next_cap = if words.is_empty() {
          (GROWING_CHUNK / 8).min(total_words)
        } else {
          words.len().saturating_mul(2).min(total_words)
        }
        .max(next_words);
        let delta = (next_cap - charged_words) * size_of::<u64>();
        input.on_before_alloc_mem(delta)?;
        charged_words = next_cap;
        Growing::ensure_words(&mut words, word_offset, next_cap)
          .map_err(|_| Error::from("growing decimal exceeds allocation limits"))?;
      }
      Growing::pack_le_bytes(&chunk[..take], &mut words[word_offset..next_words]);
      offset += take;
      word_offset = next_words;
    }
    let scale = i32::decode(input)?;
    if !Growing::fits_digits(&words[..total_words], D::U32)
      .map_err(|_| Error::from("decimal coefficient out of range"))?
    {
      return Err("decimal coefficient out of range".into());
    }
    Ok(DynamicDecimal::from_validated_growing(
      Growing::from_parts_raw(sign == 1, total_words, words),
      scale,
    ))
  })();
  input.ascend_ref();
  result
}

#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
impl<D, R> Encode for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  #[inline]
  fn size_hint(&self) -> usize {
    <Self as DynamicSealed>::scale_encoded_size(self)
  }

  #[inline]
  fn encoded_size(&self) -> usize {
    <Self as DynamicSealed>::scale_encoded_size(self)
  }

  #[inline]
  fn encode_to<O: Output + ?Sized>(&self, out: &mut O) {
    <Self as DynamicSealed>::scale_encode_to(self, out);
  }

  #[inline]
  fn using_encoded<T, F: FnOnce(&[u8]) -> T>(&self, f: F) -> T {
    <Self as DynamicSealed>::scale_using_encoded(self, f)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
impl<D, R> EncodeLike for DynamicDecimal<D, R> where Self: VariableScale {}

#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
impl<D, R> MaxEncodedLen for DynamicDecimal<D, R>
where
  Self: VariableScale + FixedRow,
{
  #[inline]
  fn max_encoded_len() -> usize {
    Self::COEFF_BYTES + 4
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
impl<D, R> Decode for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  #[inline]
  fn decode<I: Input>(input: &mut I) -> Result<Self, Error> {
    <Self as DynamicSealed>::scale_decode_row(input)
  }

  #[inline]
  fn encoded_fixed_size() -> Option<usize> {
    <Self as DynamicSealed>::scale_fixed_size()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
impl<D, R> DecodeWithMemTracking for DynamicDecimal<D, R> where Self: VariableScale {}
