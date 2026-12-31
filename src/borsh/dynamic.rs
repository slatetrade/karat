//! `borsh` (`1`, `no_std` + `alloc`) codecs for [`DynamicDecimal`] over fixed storages and
//! `Growing`.
//!
//! - **Fixed storages (`DynamicDecimal<D, R>: VariableScale + FixedRow`):** constant-size
//!   full-width little-endian two's-complement coefficient (`COEFF_BYTES` bytes, matching
//!   [`Decimal`](crate::Decimal) on shared storages) followed by `scale: i32` little-endian.
//! - **`Growing` (`GrowingDecimal<D>`):** `sign: u8` (`0` or `1`), `len: u32` little-endian
//!   magnitude byte count, `len` little-endian magnitude bytes (with a non-zero last byte; zero is
//!   `sign = 0, len = 0`), then `scale: i32` little-endian. Reads reject invalid signs, negative
//!   zero, trailing zero magnitude bytes, out-of-range coefficients, and lengths exceeding what `D`
//!   digits can hold before allocating, reading magnitude bytes in chunks of at most 4 KiB.

use ::borsh::{BorshDeserialize, BorshSerialize, io};
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::read_exact_borsh;
use crate::{
  DynamicDecimal, VariableScale,
  decimal::{DynamicSealed, FixedRow},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growing, width::Canonical};

/// Maximum magnitude read chunk size in bytes for `Growing` decoding (4 KiB, 512 `u64` words).
#[cfg(any(feature = "std", feature = "alloc"))]
const GROWING_CHUNK: usize = 4096;

/// Returns an `io::Error` with `ErrorKind::InvalidData`.
#[cold]
fn invalid_data(message: &'static str) -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Exact maximum minimal byte length of a `digits`-digit unsigned decimal integer (`10^digits - 1`)
/// for every `1 <= digits <= 1_048_576`.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) const fn max_mag_bytes(digits: u32) -> u32 {
  // `floor(log2(10) * 2^64)`. Across `1..=1_048_576`, `digits * log2(10)` never approaches an
  // integer closer than `2^-21`, while truncation error is below `2^-44`.
  const LOG2_10_Q64: u128 = 61_278_757_397_652_712_441;
  let bits = (((digits as u128) * LOG2_10_Q64) >> 64) as u32 + 1;
  bits.div_ceil(8)
}

/// Minimal little-endian byte length of a trimmed `u64` magnitude slice (`0` for empty/zero).
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn growing_mag_byte_len(live: &[u64]) -> usize {
  let Some(&top) = live.last() else {
    return 0;
  };
  let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
  (live.len() - 1) * 8 + top_bytes
}

/// Packs little-endian `bytes` into `dst` (`dst.len() == bytes.len().div_ceil(8)`).
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn pack_le_bytes_to_words(bytes: &[u8], dst: &mut [u64]) {
  for (slot, chunk) in dst.iter_mut().zip(bytes.chunks(8)) {
    let mut word = [0u8; 8];
    word[..chunk.len()].copy_from_slice(chunk);
    *slot = u64::from_le_bytes(word);
  }
}

/// Writes a fixed-width [`DynamicDecimal`] as full-width LE coefficient followed by `scale: i32`
/// LE.
pub(crate) fn serialize_fixed<T, W>(value: &T, writer: &mut W) -> io::Result<()>
where
  T: VariableScale + FixedRow,
  W: io::Write,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128 + 4];
  value.write_coeff_le(&mut buf[..width]);
  buf[width..width + 4].copy_from_slice(&value.scale().to_le_bytes());
  writer.write_all(&buf[..width + 4])
}

/// Reads and validates a fixed-width [`DynamicDecimal`] from full-width LE coefficient followed by
/// `scale: i32` LE without allocating on failure.
pub(crate) fn deserialize_fixed<T, Rd>(reader: &mut Rd) -> io::Result<T>
where
  T: VariableScale + FixedRow,
  Rd: io::Read,
{
  let width = T::COEFF_BYTES;
  let mut buf = [0u8; 128];
  read_exact_borsh(reader, &mut buf[..width])?;
  T::validate_coeff_le(&buf[..width])
    .map_err(|_| invalid_data("decimal coefficient out of range"))?;
  let mut scale_bytes = [0u8; 4];
  read_exact_borsh(reader, &mut scale_bytes)?;
  let scale = i32::from_le_bytes(scale_bytes);
  Ok(T::from_validated_coeff_le(&buf[..width], scale))
}

/// Writes a `Growing` [`DynamicDecimal`] as `sign: u8`, `len: u32` LE, `len` LE magnitude bytes,
/// then `scale: i32` LE.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn serialize_growing<D, W>(
  value: &DynamicDecimal<D, Growing>,
  writer: &mut W,
) -> io::Result<()>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  W: io::Write,
{
  let live = value.as_repr().live();
  let sign = u8::from(value.as_repr().is_negative());
  let byte_len = growing_mag_byte_len(live);
  let len_le = (byte_len as u32).to_le_bytes();
  writer.write_all(&[sign, len_le[0], len_le[1], len_le[2], len_le[3]])?;
  if let Some((&top, init)) = live.split_last() {
    let mut chunk = [0u8; 256];
    let mut pos = 0usize;
    for &word in init {
      chunk[pos..pos + 8].copy_from_slice(&word.to_le_bytes());
      pos += 8;
      if pos == chunk.len() {
        writer.write_all(&chunk)?;
        pos = 0;
      }
    }
    let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
    if pos + top_bytes > chunk.len() {
      writer.write_all(&chunk[..pos])?;
      pos = 0;
    }
    chunk[pos..pos + top_bytes].copy_from_slice(&top.to_le_bytes()[..top_bytes]);
    writer.write_all(&chunk[..pos + top_bytes])?;
  }
  writer.write_all(&value.scale().to_le_bytes())
}

/// Reads and validates a `Growing` [`DynamicDecimal`] in chunks of at most 4 KiB, rejecting
/// invalid signs, negative zero, lengths exceeding `D` digits, trailing zero magnitude bytes, and
/// out-of-range coefficients as `InvalidData`.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn deserialize_growing<D, Rd>(reader: &mut Rd) -> io::Result<DynamicDecimal<D, Growing>>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  Rd: io::Read,
{
  let mut sign_buf = [0u8; 1];
  read_exact_borsh(reader, &mut sign_buf)?;
  let sign = sign_buf[0];
  if sign > 1 {
    return Err(invalid_data("invalid growing decimal sign"));
  }
  let mut len_buf = [0u8; 4];
  read_exact_borsh(reader, &mut len_buf)?;
  let len = u32::from_le_bytes(len_buf);
  if len == 0 {
    if sign != 0 {
      return Err(invalid_data("negative sign on zero growing decimal"));
    }
    let mut scale_buf = [0u8; 4];
    read_exact_borsh(reader, &mut scale_buf)?;
    return Ok(DynamicDecimal::from_validated_growing(
      Growing::zero(),
      i32::from_le_bytes(scale_buf),
    ));
  }
  if len > max_mag_bytes(D::U32) {
    return Err(invalid_data(
      "growing decimal length exceeds digit capacity",
    ));
  }
  let byte_len = usize::try_from(len)
    .map_err(|_| invalid_data("growing decimal length exceeds platform limit"))?;
  let total_words = byte_len.div_ceil(8);

  if byte_len <= GROWING_CHUNK {
    let mut buf = [0u8; GROWING_CHUNK];
    read_exact_borsh(reader, &mut buf[..byte_len])?;
    if buf[byte_len - 1] == 0 {
      return Err(invalid_data(
        "non-canonical trailing zero byte in growing decimal",
      ));
    }
    let mut scale_buf = [0u8; 4];
    read_exact_borsh(reader, &mut scale_buf)?;
    let mut words = [0u64; GROWING_CHUNK / 8];
    pack_le_bytes_to_words(&buf[..byte_len], &mut words[..total_words]);
    if !Growing::fits_digits(&words[..total_words], D::U32)
      .map_err(|_| invalid_data("decimal coefficient out of range"))?
    {
      return Err(invalid_data("decimal coefficient out of range"));
    }
    let mut out = Growing::alloc_words(total_words)
      .map_err(|_| invalid_data("growing decimal exceeds allocation limits"))?;
    out.copy_from_slice(&words[..total_words]);
    return Ok(DynamicDecimal::from_validated_growing(
      Growing::from_parts_raw(sign == 1, total_words, out),
      i32::from_le_bytes(scale_buf),
    ));
  }

  let mut chunk = [0u8; GROWING_CHUNK];
  let mut words = Growing::alloc_words(0)
    .map_err(|_| invalid_data("growing decimal exceeds allocation limits"))?;
  let mut offset = 0usize;
  let mut word_offset = 0usize;
  while offset < byte_len {
    let take = (byte_len - offset).min(GROWING_CHUNK);
    read_exact_borsh(reader, &mut chunk[..take])?;
    if offset + take == byte_len && chunk[take - 1] == 0 {
      return Err(invalid_data(
        "non-canonical trailing zero byte in growing decimal",
      ));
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
      Growing::ensure_words(&mut words, word_offset, next_cap)
        .map_err(|_| invalid_data("growing decimal exceeds allocation limits"))?;
    }
    pack_le_bytes_to_words(&chunk[..take], &mut words[word_offset..next_words]);
    offset += take;
    word_offset = next_words;
  }
  let mut scale_buf = [0u8; 4];
  read_exact_borsh(reader, &mut scale_buf)?;
  if !Growing::fits_digits(&words[..total_words], D::U32)
    .map_err(|_| invalid_data("decimal coefficient out of range"))?
  {
    return Err(invalid_data("decimal coefficient out of range"));
  }
  Ok(DynamicDecimal::from_validated_growing(
    Growing::from_parts_raw(sign == 1, total_words, words),
    i32::from_le_bytes(scale_buf),
  ))
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, R> BorshSerialize for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Writes the exact coefficient and scale without rounding or normalization.
  #[inline]
  fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
    <Self as DynamicSealed>::borsh_serialize_row(self, writer)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
impl<D, R> BorshDeserialize for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Reads and validates the exact coefficient and scale, rejecting out-of-range or non-canonical
  /// encodings with `ErrorKind::InvalidData` before allocating result storage.
  #[inline]
  fn deserialize_reader<Rd: io::Read>(reader: &mut Rd) -> io::Result<Self> {
    <Self as DynamicSealed>::borsh_deserialize_row(reader)
  }
}
