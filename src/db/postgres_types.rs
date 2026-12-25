//! PostgreSQL `postgres-types` (`0.2`) `ToSql` and `FromSql` implementations for karat's types.
//!
//! Covers both `postgres` and `tokio-postgres` across all inline and heap storages (`Box`, `Rc`,
//! `Arc`, and `triomphe::Arc`):
//!
//! - [`Decimal`], [`Scaled`], and [`Rounded`]: binary PostgreSQL `NUMERIC` (and `NUMERIC[]` via
//!   `postgres-types`'s blanket `Vec` / slice support).
//! - [`FixedBytes`], [`FixedHash`], and [`FixedBits`]: binary PostgreSQL `BYTEA` (and `BYTEA[]`),
//!   encoded as exact `BYTES` big-endian wire bytes with strict length and unused high-bit
//!   validation on decode.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: `INT2` / `INT4` / `INT8`
//!   where the bit width fits (`<= 15`/`31`/`63` unsigned, `<= 16`/`32`/`64` signed) plus binary
//!   `NUMERIC` at every width; `FromSql` accepts `INT2`, `INT4`, `INT8`, and `NUMERIC`
//!   polymorphically at every width.
//! - [`Wrapping`] and [`Saturating`]: transparent delegation to the inner type.

extern crate alloc;

use self::alloc::boxed::Box;
use ::postgres_types::{Format, FromSql, IsNull, ToSql, Type, WrongType, private::BytesMut};

use super::{
  DbError,
  pg_numeric::{
    PgNumeric, decode_decimal, decode_int_i64, decode_int_numeric, decode_uint_i64,
    decode_uint_numeric, encode_decimal, encode_scaled,
  },
  pg_wire::encode_integer,
};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes, FixedHash, Int,
  IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded,
  RoundingPolicy, Saturating, Scaled, Storage, TryFromSliceError, Uint, UintRepr, Wrapping,
  integer::{Parts, byte_count},
  layout::Token,
  width::{IntCore, UintCore},
};

/// Stack chunk size used when streaming `BYTEA` payloads wider than one chunk into `BytesMut`.
const BYTEA_STACK_BUF: usize = 256;

type BoxError = Box<dyn core::error::Error + Sync + Send>;
type SqlResult<T> = core::result::Result<T, BoxError>;

#[inline]
fn box_err<E: core::error::Error + Sync + Send + 'static>(err: E) -> BoxError {
  Box::new(err)
}

/// Implements `ToSql::to_sql_checked` without invoking `postgres_types::to_sql_checked!()`, whose
/// expansion references `::std::result::Result` and `::std::error::Error` and therefore fails to
/// compile under `--no-default-features --features postgres-types` (no crate-root `std`) and
/// `--no-default-features --features alloc,postgres-types` (where crate-root `std` is `alloc`).
macro_rules! impl_to_sql_checked {
  () => {
    #[inline]
    fn to_sql_checked(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
      if !<Self as ToSql>::accepts(ty) {
        return Err(Box::new(WrongType::new::<Self>(ty.clone())));
      }
      self.to_sql(ty, out)
    }
  };
}

/// Appends the wire form of `numeric` to `out`.
#[inline]
fn write_numeric(numeric: &PgNumeric<'_>, out: &mut BytesMut) -> IsNull {
  out.reserve(numeric.wire_len());
  numeric.write_wire(|piece| out.extend_from_slice(piece));
  IsNull::No
}

#[inline]
fn uint_accepts_to_sql(bits: u32, ty: &Type) -> bool {
  match *ty {
    Type::NUMERIC => true,
    Type::INT2 => bits <= 15,
    Type::INT4 => bits <= 31,
    Type::INT8 => bits <= 63,
    _ => false,
  }
}

#[inline]
fn int_accepts_to_sql(bits: u32, ty: &Type) -> bool {
  match *ty {
    Type::NUMERIC => true,
    Type::INT2 => bits <= 16,
    Type::INT4 => bits <= 32,
    Type::INT8 => bits <= 64,
    _ => false,
  }
}

/// The error of bytes that are not those of a value of their type.
fn bytes_err(error: TryFromSliceError) -> BoxError {
  box_err(match error {
    TryFromSliceError::Length => DbError::Length,
    TryFromSliceError::Overflow => DbError::OutOfRange,
  })
}

#[inline]
fn integer_accepts_from_sql(ty: &Type) -> bool {
  matches!(*ty, Type::INT2 | Type::INT4 | Type::INT8 | Type::NUMERIC)
}

#[inline]
fn read_be_i16(raw: &[u8]) -> SqlResult<i64> {
  let bytes: [u8; 2] = raw.try_into().map_err(|_| box_err(DbError::Malformed))?;
  Ok(i64::from(i16::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i32(raw: &[u8]) -> SqlResult<i64> {
  let bytes: [u8; 4] = raw.try_into().map_err(|_| box_err(DbError::Malformed))?;
  Ok(i64::from(i32::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i64(raw: &[u8]) -> SqlResult<i64> {
  let bytes: [u8; 8] = raw.try_into().map_err(|_| box_err(DbError::Malformed))?;
  Ok(i64::from_be_bytes(bytes))
}

/// Streams `len` big-endian bytes produced by `byte_at(index)` into `out` in
/// [`BYTEA_STACK_BUF`]-byte stack chunks without allocating an intermediate buffer.
#[cold]
fn extend_streamed_bytes(out: &mut BytesMut, len: usize, mut byte_at: impl FnMut(usize) -> u8) {
  out.reserve(len);
  let mut buf = [0u8; BYTEA_STACK_BUF];
  let mut offset = 0usize;
  while offset < len {
    let chunk = (len - offset).min(BYTEA_STACK_BUF);
    for (i, slot) in buf[..chunk].iter_mut().enumerate() {
      *slot = byte_at(offset + i);
    }
    out.extend_from_slice(&buf[..chunk]);
    offset += chunk;
  }
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`Type::NUMERIC`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<I, F, R> ToSql for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Encodes this decimal as a canonical PostgreSQL binary `NUMERIC` value with
  /// `dscale = Fraction`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    Ok(encode_decimal(self, |numeric| write_numeric(numeric, out)))
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, I, F, R> FromSql<'a> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Decodes a PostgreSQL binary `NUMERIC` value strictly, returning [`DbError`] on
  /// `NaN`, `±Infinity`, negative values for unsigned storages, overflow, or non-zero digits
  /// below `10^-Fraction`.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    decode_decimal::<I, F, R>(raw, None)
      .map(|decoded| decoded.value)
      .map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<I, F, R> ToSql for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Encodes this scaled decimal as a canonical PostgreSQL binary `NUMERIC` value preserving its
  /// display scale (up to `16383`).
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    encode_scaled(self, |numeric| write_numeric(numeric, out)).map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, I, F, R> FromSql<'a> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Decodes a PostgreSQL binary `NUMERIC` value strictly and preserves PostgreSQL's wire
  /// `dscale`.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    decode_decimal::<I, F, R>(raw, None)
      .map(|decoded| Self::new(decoded.value, decoded.dscale))
      .map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<I, F, R, P> ToSql for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Encodes the wrapped decimal as a canonical PostgreSQL binary `NUMERIC` value.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.as_inner().to_sql(ty, out)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, I, F, R, P> FromSql<'a> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  /// Decodes a PostgreSQL binary `NUMERIC` value, rounding any excess fractional digits below
  /// `10^-Fraction` once under `P::MODE`.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    decode_decimal::<I, F, R>(raw, Some(P::MODE))
      .map(|decoded| Self::new(decoded.value))
      .map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<I, F, R, P> ToSql for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Encodes the wrapped scaled decimal as a canonical PostgreSQL binary `NUMERIC` value.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.as_inner().to_sql(ty, out)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, I, F, R, P> FromSql<'a> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  /// Decodes a PostgreSQL binary `NUMERIC` value, rounding any excess fractional digits below
  /// `10^-Fraction` once under `P::MODE`. Preserves PostgreSQL's `dscale` when exact, or uses
  /// `Fraction` when rounding occurred.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    decode_decimal::<I, F, R>(raw, Some(P::MODE))
      .map(|decoded| {
        let scale = if decoded.exact {
          decoded.dscale
        } else {
          Decimal::<I, F, R>::FRACTION as u16
        };
        Self::new(Scaled::new(decoded.value, scale))
      })
      .map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }
}

// ============================================================================
// `FixedBytes`, `FixedHash`, and `FixedBits` (`Type::BYTEA`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Writes the exact `BYTES` canonical big-endian wire bytes as PostgreSQL `BYTEA`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self
      .repr
      .with_be_bytes(B::U32, |bytes| out.extend_from_slice(bytes), Token::new());
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Decodes exact `BYTES` big-endian `BYTEA` bytes. Another length is [`DbError::Length`], and an
  /// unused high bit that is not zero [`DbError::OutOfRange`].
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    <Self as FixedByteSeq>::try_from_slice(raw).map_err(bytes_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Writes the exact `BYTES` canonical big-endian wire bytes as PostgreSQL `BYTEA`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.bytes.to_sql(ty, out)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  /// Decodes exact `BYTES` big-endian `BYTEA` bytes. Another length is [`DbError::Length`], and an
  /// unused high bit that is not zero [`DbError::OutOfRange`].
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    <Self as FixedByteSeq>::try_from_slice(raw).map_err(bytes_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Writes the exact `BYTES` big-endian wire bytes of this bit array as PostgreSQL `BYTEA`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    let bytes = byte_count(B::U32);
    if bytes == 0 {
      return Ok(IsNull::No);
    }
    let repr = &self.as_uint().repr;
    if bytes <= BYTEA_STACK_BUF {
      let mut buf = [0u8; BYTEA_STACK_BUF];
      let slice = &mut buf[..bytes];
      repr.write_bytes(slice, true, Token::new());
      out.extend_from_slice(slice);
    } else {
      extend_streamed_bytes(out, bytes, |index| {
        repr.byte_at(bytes - 1 - index, Token::new())
      });
    }
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Decodes exact `BYTES` big-endian `BYTEA` bytes. Another length is [`DbError::Length`], and an
  /// unused high bit that is not zero [`DbError::OutOfRange`].
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::BYTEA {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    let bytes = byte_count(B::U32);
    if raw.len() != bytes {
      return Err(box_err(DbError::Length));
    }
    let inline = <R::Inline as UintCore>::checked_read_bytes(raw, true, B::U32, Token::new())
      .ok_or(DbError::OutOfRange)?;
    Ok(Self::from_uint(Uint::wrap(R::from_inline(
      inline,
      Token::new(),
    ))))
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` (`INT2`/`INT4`/`INT8`/`NUMERIC`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Encodes this unsigned integer as `INT2`/`INT4`/`INT8` when the width fits
  /// (`<= 15`/`31`/`63` bits) or as binary `NUMERIC` (`dscale = 0`) at any width.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    match *ty {
      Type::INT2 if B::U32 <= 15 => {
        let val = self.repr.word(0, Token::new()) as i16;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::INT4 if B::U32 <= 31 => {
        let val = self.repr.word(0, Token::new()) as i32;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::INT8 if B::U32 <= 63 => {
        let val = self.repr.word(0, Token::new()) as i64;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::NUMERIC => {
        let inline = self.repr.inline(Token::new());
        encode_integer(inline, B::U32, false, |numeric| write_numeric(numeric, out))
          .map_err(box_err)
      }
      _ => Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    }
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    uint_accepts_to_sql(B::U32, ty)
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// Polymorphically decodes `INT2`, `INT4`, `INT8`, or `NUMERIC` into `Uint<B, R>`, enforcing
  /// non-negativity, integrality, and range `[0, 2^Bits - 1]`.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    match *ty {
      Type::INT2 => decode_uint_i64(read_be_i16(raw)?, false).map_err(box_err),
      Type::INT4 => decode_uint_i64(read_be_i32(raw)?, false).map_err(box_err),
      Type::INT8 => decode_uint_i64(read_be_i64(raw)?, false).map_err(box_err),
      Type::NUMERIC => decode_uint_numeric(raw, false).map_err(box_err),
      _ => Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    }
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    integer_accepts_from_sql(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// Encodes this signed integer as `INT2`/`INT4`/`INT8` when the width fits
  /// (`<= 16`/`32`/`64` bits) or as binary `NUMERIC` (`dscale = 0`) at any width.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    match *ty {
      Type::INT2 if B::U32 <= 16 => {
        let val = self.repr.word(0, Token::new()) as i16;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::INT4 if B::U32 <= 32 => {
        let val = self.repr.word(0, Token::new()) as i32;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::INT8 if B::U32 <= 64 => {
        let val = self.repr.word(0, Token::new()) as i64;
        out.extend_from_slice(&val.to_be_bytes());
        Ok(IsNull::No)
      }
      Type::NUMERIC => {
        let inline = self.repr.inline(Token::new());
        let negative = inline.is_negative(Token::new());
        let mag = inline.unsigned_abs(Token::new());
        encode_integer(&mag, B::U32, negative, |numeric| {
          write_numeric(numeric, out)
        })
        .map_err(box_err)
      }
      _ => Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    }
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    int_accepts_to_sql(B::U32, ty)
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// Polymorphically decodes `INT2`, `INT4`, `INT8`, or `NUMERIC` into `Int<B, R>`, enforcing
  /// integrality and two's-complement range `[-2^(Bits - 1), 2^(Bits - 1) - 1]`.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    match *ty {
      Type::INT2 => decode_int_i64(read_be_i16(raw)?, false).map_err(box_err),
      Type::INT4 => decode_int_i64(read_be_i32(raw)?, false).map_err(box_err),
      Type::INT8 => decode_int_i64(read_be_i64(raw)?, false).map_err(box_err),
      Type::NUMERIC => decode_int_numeric(raw, false).map_err(box_err),
      _ => Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    }
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    integer_accepts_from_sql(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  /// Encodes the underlying unsigned integer as `INT2`/`INT4`/`INT8` or binary
  /// `NUMERIC`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if !<Self as ToSql>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.integer().to_sql(ty, out)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    uint_accepts_to_sql(B::U32, ty)
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  /// Polymorphically decodes `INT2`, `INT4`, `INT8`, or `NUMERIC` into `NonZeroUint<B, R>`,
  /// rejecting zero with [`DbError::Zero`] before allocating any heap storage.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    let val = match *ty {
      Type::INT2 => decode_uint_i64::<B, R::Integer>(read_be_i16(raw)?, true).map_err(box_err)?,
      Type::INT4 => decode_uint_i64::<B, R::Integer>(read_be_i32(raw)?, true).map_err(box_err)?,
      Type::INT8 => decode_uint_i64::<B, R::Integer>(read_be_i64(raw)?, true).map_err(box_err)?,
      Type::NUMERIC => decode_uint_numeric::<B, R::Integer>(raw, true).map_err(box_err)?,
      _ => return Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    };
    Ok(Self::known(val))
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    integer_accepts_from_sql(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<B, R> ToSql for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  /// Encodes the underlying signed integer as `INT2`/`INT4`/`INT8` or binary `NUMERIC`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if !<Self as ToSql>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.integer().to_sql(ty, out)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    int_accepts_to_sql(B::U32, ty)
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, B, R> FromSql<'a> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  /// Polymorphically decodes `INT2`, `INT4`, `INT8`, or `NUMERIC` into `NonZeroInt<B, R>`,
  /// rejecting zero with [`DbError::Zero`] before allocating any heap storage.
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    let val = match *ty {
      Type::INT2 => decode_int_i64::<B, R::Integer>(read_be_i16(raw)?, true).map_err(box_err)?,
      Type::INT4 => decode_int_i64::<B, R::Integer>(read_be_i32(raw)?, true).map_err(box_err)?,
      Type::INT8 => decode_int_i64::<B, R::Integer>(read_be_i64(raw)?, true).map_err(box_err)?,
      Type::NUMERIC => decode_int_numeric::<B, R::Integer>(raw, true).map_err(box_err)?,
      _ => return Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    };
    Ok(Self::known(val))
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    integer_accepts_from_sql(ty)
  }
}

// ============================================================================
// `Wrapping` and `Saturating` (transparent delegation)
// ============================================================================

macro_rules! wrapper_postgres_types {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
    impl<T> ToSql for $wrapper<T>
    where
      T: ToSql,
    {
      /// Transparently encodes the wrapped value.
      #[inline]
      fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
        if !<Self as ToSql>::accepts(ty) {
          return Err(Box::new(WrongType::new::<Self>(ty.clone())));
        }
        self.0.to_sql(ty, out)
      }

      #[inline]
      fn accepts(ty: &Type) -> bool {
        <T as ToSql>::accepts(ty)
      }

      #[inline]
      fn encode_format(&self, ty: &Type) -> Format {
        self.0.encode_format(ty)
      }

      impl_to_sql_checked!();
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
    impl<'a, T> FromSql<'a> for $wrapper<T>
    where
      T: FromSql<'a>,
    {
      /// Transparently decodes the wrapped value.
      #[inline]
      fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
        if !<Self as FromSql<'a>>::accepts(ty) {
          return Err(Box::new(WrongType::new::<Self>(ty.clone())));
        }
        T::from_sql(ty, raw).map($wrapper)
      }

      #[inline]
      fn from_sql_null(ty: &Type) -> SqlResult<Self> {
        T::from_sql_null(ty).map($wrapper)
      }

      #[inline]
      fn accepts(ty: &Type) -> bool {
        <T as FromSql<'a>>::accepts(ty)
      }
    }
  )+};
}

wrapper_postgres_types!(Wrapping, Saturating);
