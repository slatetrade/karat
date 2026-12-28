//! Exact conversions between karat's integers and the sign and magnitude of `num-bigint`.

use core::num::TryFromIntError;

use ::num_bigint::{BigInt, BigUint, Sign};

use crate::{
  FitsBits, Int, IntRepr, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Uint, UintRepr,
  integer::{Parts, neg_overflow, pos_overflow},
  layout::Token,
  width::UintCore,
};

// Negation modulo the byte width converts either way between the magnitude and the sign-extended
// two's complement of a negative integer. The minimum signed value needs no special case.
const fn negate(bytes: &mut [u8]) {
  let mut carry = true;
  let mut i = 0;
  while i < bytes.len() {
    (bytes[i], carry) = (!bytes[i]).overflowing_add(carry as u8);
    i += 1;
  }
}

fn magnitude(bytes: &[u8]) -> BigUint {
  let len = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
  BigUint::from_bytes_le(&bytes[..len])
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R>, R: UintRepr> From<&Uint<B, R>> for BigUint {
  fn from(value: &Uint<B, R>) -> Self {
    R::with_byte_buffer(
      B::U32,
      |bytes| {
        value.repr.write_bytes(bytes, false, Token::new());
        magnitude(bytes)
      },
      Token::new(),
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R>, R: UintRepr> From<&Uint<B, R>> for BigInt {
  fn from(value: &Uint<B, R>) -> Self {
    Self::from(BigUint::from(value))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R>, R: IntRepr> From<&Int<B, R>> for BigInt {
  fn from(value: &Int<B, R>) -> Self {
    R::Unsigned::with_byte_buffer(
      B::U32,
      |bytes| {
        value.repr.write_bytes(bytes, false, Token::new());
        let sign = if value.repr.is_negative(Token::new()) {
          negate(bytes);
          Sign::Minus
        } else {
          Sign::Plus
        };
        Self::from_biguint(sign, magnitude(bytes))
      },
      Token::new(),
    )
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R>, R: IntRepr> TryFrom<&Int<B, R>> for BigUint {
  type Error = TryFromIntError;

  fn try_from(value: &Int<B, R>) -> Result<Self, Self::Error> {
    if value.repr.is_negative(Token::new()) {
      return Err(neg_overflow());
    }
    Ok(R::Unsigned::with_byte_buffer(
      B::U32,
      |bytes| {
        value.repr.write_bytes(bytes, false, Token::new());
        magnitude(bytes)
      },
      Token::new(),
    ))
  }
}

macro_rules! export {
  ($int:ident, $repr:ident, $nz:ident, $nz_repr:ident => $big:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R>, R: $repr> From<$int<B, R>> for $big {
      fn from(value: $int<B, R>) -> Self {
        Self::from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R::Integer>, R: $nz_repr> From<&$nz<B, R>> for $big {
      fn from(value: &$nz<B, R>) -> Self {
        Self::from(&*value.integer())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R::Integer>, R: $nz_repr> From<$nz<B, R>> for $big {
      fn from(value: $nz<B, R>) -> Self {
        Self::from(&value)
      }
    }
  };
}

export!(Uint, UintRepr, NonZeroUint, NonZeroUintRepr => BigUint);
export!(Uint, UintRepr, NonZeroUint, NonZeroUintRepr => BigInt);
export!(Int, IntRepr, NonZeroInt, NonZeroIntRepr => BigInt);

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R>, R: IntRepr> TryFrom<Int<B, R>> for BigUint {
  type Error = TryFromIntError;

  fn try_from(value: Int<B, R>) -> Result<Self, Self::Error> {
    Self::try_from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<&NonZeroInt<B, R>> for BigUint {
  type Error = TryFromIntError;

  fn try_from(value: &NonZeroInt<B, R>) -> Result<Self, Self::Error> {
    Self::try_from(&*value.integer())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<NonZeroInt<B, R>> for BigUint {
  type Error = TryFromIntError;

  fn try_from(value: NonZeroInt<B, R>) -> Result<Self, Self::Error> {
    Self::try_from(&value)
  }
}

// The bit count is available from the last digit. Even on a narrow target compare in u64
// before taking a buffer or visiting the rest of an oversized input.
fn read<U: UintCore, T>(
  value: &BigUint,
  negative: bool,
  signed: bool,
  bits: u32,
  convert: impl FnOnce(&[u8]) -> Option<T>,
) -> Result<T, TryFromIntError> {
  let width = u64::from(bits);
  let len = value.bits();
  if negative {
    // The only negative magnitude using the sign bit that fits is exactly 2^(bits - 1).
    if !signed
      || width == 0
      || len > width
      || (len == width && value.trailing_zeros() != Some(width - 1))
    {
      return Err(neg_overflow());
    }
  } else if len > width.saturating_sub(u64::from(signed)) {
    return Err(pos_overflow());
  }
  U::with_byte_buffer(
    bits,
    |bytes| {
      for (chunk, word) in bytes.chunks_mut(8).zip(value.iter_u64_digits()) {
        chunk.copy_from_slice(&word.to_le_bytes()[..chunk.len()]);
      }
      if negative {
        negate(bytes);
      }
      convert(bytes)
    },
    Token::new(),
  )
  .ok_or_else(|| {
    if negative {
      neg_overflow()
    } else {
      pos_overflow()
    }
  })
}

macro_rules! import {
  ($int:ident, $repr:ident, $buffer:ty, $signed:literal) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R>, R: $repr> TryFrom<&BigUint> for $int<B, R> {
      type Error = TryFromIntError;

      fn try_from(value: &BigUint) -> Result<Self, Self::Error> {
        read::<$buffer, _>(value, false, $signed, B::U32, |bytes| {
          R::checked_read_bytes(bytes, false, B::U32, Token::new()).map(Self::wrap)
        })
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R>, R: $repr> TryFrom<&BigInt> for $int<B, R> {
      type Error = TryFromIntError;

      fn try_from(value: &BigInt) -> Result<Self, Self::Error> {
        read::<$buffer, _>(
          value.magnitude(),
          value.sign() == Sign::Minus,
          $signed,
          B::U32,
          |bytes| R::checked_read_bytes(bytes, false, B::U32, Token::new()).map(Self::wrap),
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R>, R: $repr> TryFrom<BigUint> for $int<B, R> {
      type Error = TryFromIntError;

      fn try_from(value: BigUint) -> Result<Self, Self::Error> {
        Self::try_from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
    impl<B: FitsBits<R>, R: $repr> TryFrom<BigInt> for $int<B, R> {
      type Error = TryFromIntError;

      fn try_from(value: BigInt) -> Result<Self, Self::Error> {
        Self::try_from(&value)
      }
    }
  };
}

import!(Uint, UintRepr, R, false);
import!(Int, IntRepr, R::Unsigned, true);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
