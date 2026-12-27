use core::{cmp::Ordering, fmt};

use rkyv::Place;

use super::{ArchiveError, Bytes, Codec, integer::hex, pack::ByteLen, write_bytes};
use crate::{
  BytesRepr, FitsBytes, FixedBytes, FixedHash, bytes::repr::sets_unused_bits, integer::byte_count,
  layout::Token,
};

impl<B: FitsBytes<R> + ByteLen, R: BytesRepr> Codec for FixedBytes<B, R> {
  type Len = B::Count;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, _: Token) {
    write_bytes::<Self>(out, |i| self.repr.be_byte_at(i, B::U32, Token::new()));
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    if bytes.len() != byte_count(B::U32) {
      Err(ArchiveError::Length)
    } else if sets_unused_bits(bytes, B::U32) {
      Err(ArchiveError::HighBits)
    } else {
      Ok(())
    }
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    R::try_read_be_bytes(bytes, B::U32, token)
      .map(Self::wrap)
      .map_err(|_| ArchiveError::HighBits)
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    a.cmp(b)
  }

  fn compare_value(a: &[u8], b: &Self, _: Token) -> Ordering {
    a.iter()
      .copied()
      .cmp((0..a.len()).map(|i| b.repr.be_byte_at(i, B::U32, Token::new())))
  }

  fn fmt_field(bytes: &[u8], _: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    hex(bytes, B::U32, true, f)
  }
}

impl<B: FitsBytes<R> + ByteLen, R: BytesRepr> Codec for FixedHash<B, R> {
  type Len = B::Count;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
    self.as_fixed_bytes().write_field(out, token);
  }

  fn validate_field(bytes: &[u8], token: Token) -> Result<(), ArchiveError> {
    FixedBytes::<B, R>::validate_field(bytes, token)
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    FixedBytes::<B, R>::read_field(bytes, token).map(Self::from_fixed_bytes)
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    a.cmp(b)
  }

  fn compare_value(a: &[u8], b: &Self, token: Token) -> Ordering {
    FixedBytes::<B, R>::compare_value(a, b.as_fixed_bytes(), token)
  }

  fn fmt_field(bytes: &[u8], _: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    hex(bytes, B::U32, true, f)
  }
}
