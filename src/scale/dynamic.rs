//! `parity-scale-codec` (`3`, `no_std` + `alloc`) implementations for [`DynamicDecimal`] over
//! fixed storages and `Growing`, producing the exact same wire bytes as `borsh`.
//!
//! - **Fixed storages (`DynamicDecimal<D, R>: VariableScale + FixedRow`):** implement `Encode`,
//!   `EncodeLike`, `Decode`, `DecodeWithMemTracking`, and `MaxEncodedLen` (`COEFF_BYTES + 4`).
//!   Decoding validates coefficient bounds and reads the scale before accounting for any heap
//!   storage allocation via [`store`].
//! - **`Growing` (`GrowingDecimal<D>`):** implements `Encode`, `EncodeLike`, `Decode`, and
//!   `DecodeWithMemTracking` (omitting `MaxEncodedLen`, as encoded length depends on magnitude),
//!   validating headers before allocating, allocating at most 4 KiB for a false length before its
//!   bytes arrive, and accounting for guarded word allocations before allocating.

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
  let Ok(()) = value
    .as_repr()
    .write_wire::<core::convert::Infallible>(value.scale(), |bytes| {
      out.write(bytes);
      Ok(())
    });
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

/// Reads and validates a `Growing` decimal from SCALE wire bytes, rejecting invalid headers
/// before allocating, allocating at most 4 KiB for a false length before its bytes arrive, and
/// accounting for word memory via `input` hooks.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn decode_growing<D, I>(input: &mut I) -> Result<DynamicDecimal<D, Growing>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  I: Input,
{
  let mut descended = false;
  let result = Growing::read_wire(
    input,
    D::U32,
    I::read,
    |input, bytes| {
      if !descended {
        input.descend_ref()?;
        descended = true;
      }
      input.on_before_alloc_mem(bytes)
    },
    Error::from,
  );
  if descended {
    input.ascend_ref();
  }
  result.map(|(g, scale)| DynamicDecimal::from_validated_growing(g, scale))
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
