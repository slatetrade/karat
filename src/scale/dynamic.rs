//! `parity-scale-codec` (`3`, `no_std` + `alloc`) implementations for [`DynamicDecimal`] over
//! fixed storages and `Growable`.
//!
//! One `(coefficient, scale)` pair has one encoding, whereas equal numeric values can have
//! different bytes (`1.5` and `1.50`): call
//! [`normalize()`](crate::traits::VariableScale::normalize) before bytes are hashed, signed, or
//! compared.
//!
//! - **Fixed storages (`DynamicDecimal<D, R>: VariableScale + FixedRow`):** produce the exact same
//!   wire bytes as `borsh`, implementing `Encode`, `EncodeLike`, `Decode`, `DecodeWithMemTracking`,
//!   and `MaxEncodedLen` (`COEFF_BYTES + 4`). Decoding validates coefficient bounds and reads the
//!   scale before accounting for any heap storage allocation via [`store`].
//! - **`Growable` (`GrowableDecimal<D>`):** encodes as SCALE's `(bool, Vec<u8>, i32)` (`sign: u8`,
//!   magnitude byte length as `Compact<u32>`, minimal little-endian magnitude bytes with a
//!   non-zero last byte, and `scale: i32` little-endian), differing from `borsh` in the length
//!   prefix alone. Implements `Encode`, `EncodeLike`, `Decode`, and `DecodeWithMemTracking`
//!   (omitting `MaxEncodedLen`), checking the sign, digit capacity, and `input.remaining_len()`
//!   before allocating, and accounting for guarded word allocations before they are made. When
//!   the input length is unknown, a false length takes at most 4 KiB, or three times the bytes that
//!   have arrived if that is more.

#[cfg(any(feature = "std", feature = "alloc"))]
use parity_scale_codec::{Compact, CompactLen};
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
use crate::{Growable, int::work::WorkBuf, width::Canonical};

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

/// Exact SCALE encoded byte length for a `Growable` decimal
/// (`1 + Compact::<u32>::compact_len(&len) + len + 4`).
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(crate) fn encoded_size_growable<D>(value: &DynamicDecimal<D, Growable>) -> usize
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let mag_len = Growable::mag_byte_len(value.as_repr().live());
  let len = mag_len as u32;
  1 + Compact::<u32>::compact_len(&len) + mag_len + 4
}

/// Writes the complete `Growable` SCALE wire encoding into `dst`
/// (`dst.len() == encoded_size_growable`).
#[cfg(any(feature = "std", feature = "alloc"))]
fn write_growable_to_slice<D>(value: &DynamicDecimal<D, Growable>, dst: &mut [u8])
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  let live = value.as_repr().live();
  let sign = u8::from(value.as_repr().is_negative());
  let byte_len = Growable::mag_byte_len(live);
  dst[0] = sign;
  let mut pos = 1;
  Compact(byte_len as u32).using_encoded(|len_bytes| {
    dst[pos..pos + len_bytes.len()].copy_from_slice(len_bytes);
    pos += len_bytes.len();
  });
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

/// Writes the `Growable` SCALE wire bytes to `out` in chunks without allocating.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn encode_to_growable<D, O>(value: &DynamicDecimal<D, Growable>, out: &mut O)
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  O: Output + ?Sized,
{
  let Ok(()) = value.as_repr().write_wire::<O, core::convert::Infallible>(
    out,
    value.scale(),
    |out, len| {
      Compact(len).encode_to(out);
      Ok(())
    },
    |out, bytes| {
      out.write(bytes);
      Ok(())
    },
  );
}

/// Lends the `Growable` SCALE wire bytes to `f`, using a guarded [`WorkBuf`] for values over 256
/// bytes so temporary copies are zeroed before being freed under `zeroize`.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn using_encoded_growable<D, T, F>(value: &DynamicDecimal<D, Growable>, f: F) -> T
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  F: FnOnce(&[u8]) -> T,
{
  let len = encoded_size_growable(value);
  if len <= 256 {
    let mut buf = [0u8; 256];
    write_growable_to_slice(value, &mut buf[..len]);
    return f(&buf[..len]);
  }
  let mut buf = WorkBuf::new(std::vec![0u8; len]);
  write_growable_to_slice(value, &mut buf);
  f(&buf)
}

/// Reads and validates a `Growable` decimal from SCALE wire bytes (`(bool, Vec<u8>, i32)`),
/// rejecting invalid signs, non-canonical compact lengths, lengths exceeding `D` digits, and a
/// magnitude that `input.remaining_len()` does not hold together with the scale, before allocating,
/// and accounting for word memory via `input` hooks. When the input length is unknown, a false
/// length takes at most 4 KiB, or three times the bytes that have arrived if that is more.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn decode_growable<D, I>(input: &mut I) -> Result<DynamicDecimal<D, Growable>, Error>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
  I: Input,
{
  let mut descended = false;
  let result = Growable::read_wire(
    input,
    D::U32,
    |input| Compact::<u32>::decode(input).map(|c| c.0),
    |input, byte_len| {
      // The four bytes of the scale follow the magnitude.
      if input
        .remaining_len()?
        .is_some_and(|remaining| remaining.saturating_sub(4) < byte_len)
      {
        return Err(Error::from("Not enough data to fill buffer"));
      }
      Ok(())
    },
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
  result.map(|(g, scale)| DynamicDecimal::from_validated_growable(g, scale))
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
