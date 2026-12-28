use core::{cmp::Ordering, fmt, hash::Hasher};

use rkyv::Place;

use super::{ArchiveError, Bytes, Codec, pack::ByteLen, write_bytes};
use crate::{
  FitsBits, FixedBits, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr,
  Uint, UintRepr, format,
  int::slice,
  integer::{Parts, byte_count},
  layout::Token,
  width::{IntCore, UintCore},
};

const fn check(bytes: &[u8], bits: u32, signed: bool) -> Result<(), ArchiveError> {
  if bytes.len() != byte_count(bits) {
    Err(ArchiveError::Length)
  } else if !slice::fits_bits(bytes, false, bits, signed) {
    Err(ArchiveError::HighBits)
  } else {
    Ok(())
  }
}

// A canonical partial top byte already copies the sign up to bit seven. Flipping that bit
// makes the two's complement order unsigned. Zero bits need no sign byte.
fn compare(a: &[u8], b: impl Fn(usize) -> u8, signed: bool) -> Ordering {
  for (i, &x) in a.iter().enumerate().rev() {
    let mask = if signed && i == a.len() - 1 { 0x80 } else { 0 };
    let order = (x ^ mask).cmp(&(b(i) ^ mask));
    if order != Ordering::Equal {
      return order;
    }
  }
  Ordering::Equal
}

// Match the native hash, including sign extension in the last incomplete 64-bit word.
fn hash_words<H: Hasher>(bytes: &[u8], signed: bool, state: &mut H) {
  let fill = slice::fill(bytes, false, signed);
  for part in bytes.chunks(8) {
    let mut word = [fill; 8];
    word[..part.len()].copy_from_slice(part);
    state.write_u64(u64::from_le_bytes(word));
  }
}

macro_rules! integers {
  ($int:ident, $repr:ident, $core:ident, $nz:ident, $nz_repr:ident, $signed:literal) => {
    impl<B: FitsBits<R> + ByteLen, R: $repr> Codec for $int<B, R> {
      type Len = B::Count;
      type Comparison = Ordering;

      fn write_field(&self, out: Place<Bytes<Self>>, _: Token) {
        write_bytes::<Self>(out, |i| self.repr.byte_at(i, Token::new()));
      }

      fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
        check(bytes, B::U32, $signed)
      }

      fn read_field(bytes: &[u8], _: Token) -> Result<Self, ArchiveError> {
        R::checked_read_bytes(bytes, false, B::U32, Token::new())
          .map(Self::wrap)
          .ok_or(ArchiveError::HighBits)
      }

      fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
        compare(a, |i| b[i], $signed)
      }

      fn compare_value(a: &[u8], b: &Self, _: Token) -> Ordering {
        compare(a, |i| b.repr.byte_at(i, Token::new()), $signed)
      }

      fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
        hash_words(bytes, $signed, state);
      }

      fn fmt_field(bytes: &[u8], _: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
        let inline = <R::Inline as $core>::checked_read_bytes(bytes, false, B::U32, Token::new())
          .ok_or(fmt::Error)?;
        inline.fmt_decimal(f, Token::new())
      }
    }

    impl<B: FitsBits<R::Integer> + ByteLen, R: $nz_repr> Codec for $nz<B, R> {
      type Len = B::Count;
      type Comparison = Ordering;

      fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
        self.integer().write_field(out, token);
      }

      fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
        check(bytes, B::U32, $signed)?;
        if bytes.iter().all(|&byte| byte == 0) {
          return Err(ArchiveError::Zero);
        }
        Ok(())
      }

      fn read_field(bytes: &[u8], _: Token) -> Result<Self, ArchiveError> {
        type Inline<R> = <<R as $nz_repr>::Integer as $core>::Inline;
        let inline = <Inline<R> as $core>::checked_read_bytes(bytes, false, B::U32, Token::new())
          .ok_or(ArchiveError::HighBits)?;
        if inline.is_zero(Token::new()) {
          return Err(ArchiveError::Zero);
        }
        Ok(Self::known($int::wrap(R::Integer::from_inline(
          &inline,
          Token::new(),
        ))))
      }

      fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
        compare(a, |i| b[i], $signed)
      }

      fn compare_value(a: &[u8], b: &Self, token: Token) -> Ordering {
        $int::<B, R::Integer>::compare_value(a, &b.integer(), token)
      }

      fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
        hash_words(bytes, $signed, state);
      }

      fn fmt_field(
        bytes: &[u8],
        debug: bool,
        f: &mut fmt::Formatter<'_>,
        token: Token,
      ) -> fmt::Result {
        $int::<B, R::Integer>::fmt_field(bytes, debug, f, token)
      }
    }
  };
}

integers!(
  Uint,
  UintRepr,
  UintCore,
  NonZeroUint,
  NonZeroUintRepr,
  false
);
integers!(Int, IntRepr, IntCore, NonZeroInt, NonZeroIntRepr, true);

impl<B: FitsBits<R> + ByteLen, R: UintRepr> Codec for FixedBits<B, R> {
  type Len = B::Count;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
    self.as_uint().write_field(out, token);
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    check(bytes, B::U32, false)
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    Uint::<B, R>::read_field(bytes, token).map(Self::from_uint)
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    compare(a, |i| b[i], false)
  }

  fn compare_value(a: &[u8], b: &Self, token: Token) -> Ordering {
    Uint::<B, R>::compare_value(a, b.as_uint(), token)
  }

  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
    hash_words(bytes, false, state);
  }

  fn fmt_field(bytes: &[u8], _: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    hex(bytes, B::U32, false, f)
  }
}

pub(super) fn hex(
  bytes: &[u8],
  bits: u32,
  big_endian: bool,
  f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
  format::write_fixed_hex(
    bits,
    true,
    false,
    |i| {
      u64::from_le_bytes(core::array::from_fn(|j| {
        slice::byte(bytes, 8 * i + j, big_endian, 0)
      }))
    },
    f,
  )
}
