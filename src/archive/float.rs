use core::{cmp::Ordering, fmt};

use rkyv::Place;

use super::{ArchiveError, Bytes, Codec, format_value, pack::ByteLen, write_bytes};
use crate::{
  BinaryFloat, BinaryFormat, Float, FloatLayout, FloatRepr, int::slice, integer::byte_count,
  layout::Token,
};

fn word(bytes: &[u8]) -> u128 {
  let mut wide = [0; 16];
  wide[..bytes.len()].copy_from_slice(bytes);
  u128::from_le_bytes(wide)
}

// Compare and format in the format's default storage, even for an arbitrarily long array.
// The input word already fits the format, including NaN payloads and noncanonical x87 encodings.
fn small<E, M, C, R: FloatRepr>(bits: u128) -> Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
{
  Float::wrap(R::from_word(bits, Token::new()))
}

impl<E, M, C, R> Codec for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
  <(E, M, C) as BinaryFormat>::Bits: ByteLen,
{
  type Len = <<(E, M, C) as BinaryFormat>::Bits as ByteLen>::Count;
  type Comparison = Option<Ordering>;

  fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
    let bytes = self.repr.word(token).to_le_bytes();
    write_bytes::<Self>(out, |i| bytes[i]);
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    if bytes.len() != byte_count(Self::BITS) {
      Err(ArchiveError::Length)
    } else if !slice::fits_bits(bytes, false, Self::BITS, false) {
      Err(ArchiveError::HighBits)
    } else {
      Ok(())
    }
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    <Self as BinaryFloat>::try_from_bits(R::from_word(word(bytes), token))
      .map_err(|_| ArchiveError::HighBits)
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Option<Ordering> {
    let left: Float<E, M, C> = small(word(a));
    let right: Float<E, M, C> = small(word(b));
    left.partial_cmp(&right)
  }

  fn compare_value(a: &[u8], b: &Self, token: Token) -> Option<Ordering> {
    let left: Float<E, M, C> = small(word(a));
    let right: Float<E, M, C> = small(b.repr.word(token));
    left.partial_cmp(&right)
  }

  fn fmt_field(bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    let value: Float<E, M, C> = small(word(bytes));
    format_value(&value, debug, f)
  }
}
