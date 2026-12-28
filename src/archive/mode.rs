use core::{
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
};

use rkyv::Place;
use typenum::U1;

use super::{ArchiveError, Bytes, Codec, format_value};
use crate::{RoundingMode, layout::Token};

const fn tag(value: RoundingMode) -> u8 {
  match value {
    RoundingMode::Up => 0,
    RoundingMode::Down => 1,
    RoundingMode::Ceiling => 2,
    RoundingMode::Floor => 3,
    RoundingMode::HalfUp => 4,
    RoundingMode::HalfDown => 5,
    RoundingMode::HalfEven => 6,
    RoundingMode::Up05 => 7,
  }
}

const fn mode(bytes: &[u8]) -> Result<RoundingMode, ArchiveError> {
  match bytes {
    [0] => Ok(RoundingMode::Up),
    [1] => Ok(RoundingMode::Down),
    [2] => Ok(RoundingMode::Ceiling),
    [3] => Ok(RoundingMode::Floor),
    [4] => Ok(RoundingMode::HalfUp),
    [5] => Ok(RoundingMode::HalfDown),
    [6] => Ok(RoundingMode::HalfEven),
    [7] => Ok(RoundingMode::Up05),
    [_] => Err(ArchiveError::Mode),
    _ => Err(ArchiveError::Length),
  }
}

impl Codec for RoundingMode {
  type Len = U1;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, _: Token) {
    out.write(tag(*self));
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    mode(bytes).map(|_| ())
  }

  fn read_field(bytes: &[u8], _: Token) -> Result<Self, ArchiveError> {
    mode(bytes)
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    a.cmp(b)
  }

  fn compare_value(a: &[u8], b: &Self, _: Token) -> Ordering {
    a[0].cmp(&tag(*b))
  }

  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
    if let Ok(value) = mode(bytes) {
      value.hash(state);
    }
  }

  fn fmt_field(bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    format_value(&mode(bytes).map_err(|_| fmt::Error)?, debug, f)
  }
}
