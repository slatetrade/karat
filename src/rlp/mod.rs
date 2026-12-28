//! Ethereum scalars and fixed-length strings. An error leaves the input at the start of the item.

use alloy_rlp::{BufMut, Decodable, Encodable, Error, Header, Result, length_of_length};

use crate::{
  BytesRepr, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, NonZeroUint, NonZeroUintRepr,
  Saturating, Uint, UintRepr, Wrapping,
  integer::{Parts, byte_count},
  layout::Token,
  width::UintCore,
};

fn item<T>(buf: &mut &[u8], read: impl FnOnce(&[u8]) -> Result<T>) -> Result<T> {
  let mut rest = *buf;
  let value = read(Header::decode_bytes(&mut rest, false)?)?;
  *buf = rest;
  Ok(value)
}

fn scalar<R: UintCore>(bytes: &[u8], bits: u32) -> Result<R> {
  if bytes.first() == Some(&0) {
    return Err(Error::LeadingZero);
  }
  if bytes.len() > byte_count(bits) {
    return Err(Error::Overflow);
  }
  R::checked_read_bytes(bytes, true, bits, Token::new()).ok_or(Error::Overflow)
}

const fn fixed(bytes: &[u8], bits: u32) -> Result<()> {
  if bytes.len() != byte_count(bits) {
    return Err(Error::UnexpectedLength);
  }
  Ok(())
}

// A string consisting of a single low byte is its own header, even if that byte is zero.
fn bare<R: UintCore>(value: &R, len: usize) -> bool {
  len == 1 && value.byte_at(0, Token::new()) < 0x80
}

fn length<R: UintCore>(value: &R, len: usize) -> usize {
  if bare(value, len) {
    1
  } else {
    length_of_length(len) + len
  }
}

fn write<R: UintCore>(value: &R, len: usize, out: &mut dyn BufMut) {
  if !bare(value, len) {
    Header {
      list: false,
      payload_length: len,
    }
    .encode(out);
  }
  // The output can be much smaller than the storage, especially for a scalar.
  let mut buf = [0; 256];
  let mut end = len;
  while end != 0 {
    let count = end.min(buf.len());
    for (i, slot) in buf[..count].iter_mut().enumerate() {
      *slot = value.byte_at(end - 1 - i, Token::new());
    }
    out.put_slice(&buf[..count]);
    end -= count;
  }
}

fn scalar_len<B: FitsBits<R>, R: UintRepr>(value: &Uint<B, R>) -> usize {
  byte_count(B::U32 - value.repr.leading_zeros_bits(B::U32, Token::new()))
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R>, R: UintRepr> Encodable for Uint<B, R> {
  fn length(&self) -> usize {
    length(&self.repr, scalar_len(self))
  }

  fn encode(&self, out: &mut dyn BufMut) {
    write(&self.repr, scalar_len(self), out);
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R>, R: UintRepr> Decodable for Uint<B, R> {
  fn decode(buf: &mut &[u8]) -> Result<Self> {
    item(buf, |bytes| scalar(bytes, B::U32).map(Self::wrap))
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> Encodable for NonZeroUint<B, R> {
  fn length(&self) -> usize {
    self.integer().length()
  }

  fn encode(&self, out: &mut dyn BufMut) {
    self.integer().encode(out);
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> Decodable for NonZeroUint<B, R> {
  fn decode(buf: &mut &[u8]) -> Result<Self> {
    item(buf, |bytes| {
      if bytes.is_empty() {
        return Err(Error::Custom("non-zero integer cannot be zero"));
      }
      // A nonempty canonical scalar starts with a nonzero byte.
      scalar::<R::Integer>(bytes, B::U32).map(|repr| Self::known(Uint::wrap(repr)))
    })
  }
}

macro_rules! wrapper {
  ($($name:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr"))))]
    impl<B: FitsBits<R>, R: UintRepr> Encodable for $name<Uint<B, R>> {
      fn length(&self) -> usize {
        self.0.length()
      }

      fn encode(&self, out: &mut dyn BufMut) {
        self.0.encode(out);
      }
    }

    #[cfg_attr(docsrs, doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr"))))]
    impl<B: FitsBits<R>, R: UintRepr> Decodable for $name<Uint<B, R>> {
      fn decode(buf: &mut &[u8]) -> Result<Self> {
        Uint::<B, R>::decode(buf).map(Self)
      }
    }
  )+};
}

wrapper!(Wrapping, Saturating);

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R>, R: UintRepr> Encodable for FixedBits<B, R> {
  fn length(&self) -> usize {
    length(&self.as_uint().repr, byte_count(B::U32))
  }

  fn encode(&self, out: &mut dyn BufMut) {
    write(&self.as_uint().repr, byte_count(B::U32), out);
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBits<R>, R: UintRepr> Decodable for FixedBits<B, R> {
  fn decode(buf: &mut &[u8]) -> Result<Self> {
    item(buf, |bytes| {
      fixed(bytes, B::U32)?;
      R::checked_read_bytes(bytes, true, B::U32, Token::new())
        .map(|repr| Self::from_uint(Uint::wrap(repr)))
        .ok_or(Error::Overflow)
    })
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBytes<R>, R: BytesRepr> Encodable for FixedBytes<B, R> {
  fn length(&self) -> usize {
    let len = byte_count(B::U32);
    if len == 1 && self.repr.be_byte_at(0, B::U32, Token::new()) < 0x80 {
      1
    } else {
      length_of_length(len) + len
    }
  }

  fn encode(&self, out: &mut dyn BufMut) {
    self
      .repr
      .with_be_bytes(B::U32, |bytes| bytes.encode(out), Token::new());
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBytes<R>, R: BytesRepr> Decodable for FixedBytes<B, R> {
  fn decode(buf: &mut &[u8]) -> Result<Self> {
    item(buf, |bytes| {
      fixed(bytes, B::U32)?;
      R::try_read_be_bytes(bytes, B::U32, Token::new())
        .map(Self::wrap)
        .map_err(|_| Error::Overflow)
    })
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBytes<R>, R: BytesRepr> Encodable for FixedHash<B, R> {
  fn length(&self) -> usize {
    self.bytes.length()
  }

  fn encode(&self, out: &mut dyn BufMut) {
    self.bytes.encode(out);
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
impl<B: FitsBytes<R>, R: BytesRepr> Decodable for FixedHash<B, R> {
  fn decode(buf: &mut &[u8]) -> Result<Self> {
    FixedBytes::<B, R>::decode(buf).map(Self::from_fixed_bytes)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
