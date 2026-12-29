//! PostgreSQL `postgres-types` (`0.2`) `ToSql` and `FromSql` implementations for karat's types.
//!
//! Covers both `postgres` and `tokio-postgres` across all inline and heap storages (`Box`, `Rc`,
//! `Arc`, and `triomphe::Arc`):
//!
//! - [`Decimal`], [`Scaled`], [`Rounded`], and fixed-width [`DynamicDecimal`]: binary PostgreSQL
//!   `NUMERIC` (and `NUMERIC[]` via `postgres-types`'s blanket `Vec` / slice support). [`Rounded`]
//!   also reads `REAL` and `DOUBLE PRECISION`, by the shortest text of the float.
//! - [`FixedBytes`], [`FixedHash`], and [`FixedBits`]: binary PostgreSQL `BYTEA` (and `BYTEA[]`),
//!   encoded as exact `BYTES` big-endian wire bytes with strict length and unused high-bit
//!   validation on decode.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: `INT2` / `INT4` / `INT8` where the bit
//!   width fits (`<= 15`/`31`/`63` unsigned, `<= 16`/`32`/`64` signed) plus binary `NUMERIC` at
//!   every width; `FromSql` accepts `INT2`, `INT4`, `INT8`, and `NUMERIC` at every width.
//! - [`Wrapping`] and [`Saturating`]: transparent delegation to the inner type.

extern crate alloc;

use core::{
  fmt::{self, Write as _},
  str,
};

use ::postgres_types::{Format, FromSql, IsNull, ToSql, Type, WrongType, private::BytesMut};
use typenum::{IsLessOrEqual, LeEq, U18};

use self::alloc::boxed::Box;
use super::{
  CanonicalText, Coefficient, CoefficientValue, DbError, OrderedBytes, OrderedValue, TextValue,
  bytes::{read_bits, read_seq},
  float::FitsReal,
  number::FromNumber,
  pg_numeric::dynamic::{decode_dynamic, with_dynamic_wire},
  pg_wire::{
    PgNumeric, binary_number, encode_decimal, encode_integer, encode_scaled, encode_signed,
  },
  sealed::FitsCoefficient,
};
use crate::{
  BinaryFloat, BytesRepr, Decimal, DynamicDecimal, FitsBits, FitsBytes, FixedBits, FixedBytes,
  FixedHash, Float, FloatLayout, FloatRepr, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Saturating, Scaled, Storage, Uint,
  UintRepr, VariableScale, Wrapping,
  decimal::FixedRow,
  integer::{Parts, byte_count},
  layout::Token,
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
// Reading a number
// ============================================================================

/// Implements `FromSql` for types that read a number, each with the PostgreSQL types that it reads.
macro_rules! read_numbers {
  ($([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*]: $($ty:ident)|+;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
    impl<'a, $($generics)*> FromSql<'a> for $($number)*
    where
      $($bounds)*
    {
      /// Reads the number, or says with a [`DbError`] why this type does not hold it.
      #[inline]
      fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
        if !<Self as FromSql<'a>>::accepts(ty) {
          return Err(Box::new(WrongType::new::<Self>(ty.clone())));
        }
        Ok(Self::from_number(binary_number(ty.oid(), raw)?)?)
      }

      #[inline]
      fn accepts(ty: &Type) -> bool {
        matches!(*ty, $(Type::$ty)|+)
      }
    }
  )+};
}

read_numbers! {
  [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>]: NUMERIC;
  [I, F, R] [Scaled<Decimal<I, F, R>>] [R: Storage, (I, F): Layout<R>]: NUMERIC;
  [I, F, R, P] [Rounded<Decimal<I, F, R>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy]: NUMERIC | FLOAT4 | FLOAT8;
  [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy]: NUMERIC | FLOAT4 | FLOAT8;
  [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr]: INT2 | INT4 | INT8 | NUMERIC;
  [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr]: INT2 | INT4 | INT8 | NUMERIC;
  [B, R] [NonZeroUint<B, R>]
    [B: FitsBits<R::Integer>, R: NonZeroUintRepr]: INT2 | INT4 | INT8 | NUMERIC;
  [B, R] [NonZeroInt<B, R>]
    [B: FitsBits<R::Integer>, R: NonZeroIntRepr]: INT2 | INT4 | INT8 | NUMERIC;
  [T] [Coefficient<T>] [T: CoefficientValue]: INT2 | INT4 | INT8 | NUMERIC;
  [E, M, C, R] [Float<E, M, C, R>]
    [(E, M, C): FloatLayout<R> + FitsReal, R: FloatRepr]: FLOAT4 | FLOAT8;
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` to `NUMERIC`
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
impl<I, F, R> ToSql for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Encodes this scaled decimal as a canonical PostgreSQL binary `NUMERIC` value preserving its
  /// display scale (up to `16383`). A scale below the number of the value's own fraction digits is
  /// written as that number, so 1.25 at the scale 0 reads back at the scale 2.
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

// ============================================================================
// Fixed-width `DynamicDecimal<D, R>` (`Type::NUMERIC`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, D, R> FromSql<'a> for DynamicDecimal<D, R>
where
  Self: VariableScale + FixedRow,
{
  /// Decodes a PostgreSQL binary `NUMERIC` payload into a fixed-width dynamic decimal, preserving
  /// both the exact coefficient and display scale without rounding.
  ///
  /// Rejects any column type other than `NUMERIC` with [`WrongType`] before inspecting the
  /// payload, and reports framing, sign, special-value, or capacity failures as [`DbError`].
  #[inline]
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    decode_dynamic(raw).map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<D, R> ToSql for DynamicDecimal<D, R>
where
  Self: VariableScale + FixedRow,
{
  /// Encodes this dynamic decimal as a canonical PostgreSQL binary `NUMERIC` value, preserving its
  /// exact coefficient and scale (`0..=16383`) without rounding.
  ///
  /// Rejects any column type other than `NUMERIC` with [`WrongType`], negative scales with
  /// [`DbError::Scale`], and scales above `16383` with [`DbError::ScaleTooLarge`] before reserving
  /// or writing to `out`.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if *ty != Type::NUMERIC {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    with_dynamic_wire(self, |numeric| write_numeric(numeric, out)).map_err(box_err)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::NUMERIC
  }

  impl_to_sql_checked!();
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
    Ok(read_seq(raw)?)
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
    Ok(read_seq(raw)?)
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
    Ok(read_bits(raw)?)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` to `INT2`, `INT4`, `INT8` and `NUMERIC`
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
        encode_integer(inline, B::U32, |numeric| write_numeric(numeric, out)).map_err(box_err)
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
        encode_signed(inline, B::U32, |numeric| write_numeric(numeric, out)).map_err(box_err)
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

// ============================================================================
// `OrderedBytes`, `CanonicalText`, and `Coefficient`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<T: OrderedValue + fmt::Debug> ToSql for OrderedBytes<T> {
  /// Writes the bytes of the value as a `BYTEA`.
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if !<Self as ToSql>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    let start = out.len();
    out.resize(start + Self::BYTES, 0);
    self.copy_bytes_to(&mut out[start..]);
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, T: OrderedValue> FromSql<'a> for OrderedBytes<T> {
  /// Reads the bytes of a value, with the errors of
  /// [`try_from_slice`](OrderedBytes::try_from_slice).
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if !<Self as FromSql<'a>>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    Ok(Self::try_from_slice(raw)?)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::BYTEA
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<T: TextValue + fmt::Debug> ToSql for CanonicalText<T> {
  /// Writes the canonical text of the value as a `TEXT` or a `VARCHAR`.
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if !<Self as ToSql>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    self.0.check(Token::new())?;
    write!(out, "{self}")?;
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    matches!(*ty, Type::TEXT | Type::VARCHAR)
  }

  impl_to_sql_checked!();
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<'a, T: TextValue> FromSql<'a> for CanonicalText<T> {
  /// Reads the canonical text of a value, and refuses every other spelling, as
  /// [`FromStr`](str::FromStr) does.
  fn from_sql(ty: &Type, raw: &'a [u8]) -> SqlResult<Self> {
    if !<Self as FromSql<'a>>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    let text = str::from_utf8(raw).map_err(|_| DbError::Malformed)?;
    Ok(text.parse::<Self>()?)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    matches!(*ty, Type::TEXT | Type::VARCHAR)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<T> ToSql for Coefficient<T>
where
  T: CoefficientValue + fmt::Debug,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  /// Writes the coefficient as an `INT8`, and as nothing else.
  #[inline]
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    if !<Self as ToSql>::accepts(ty) {
      return Err(Box::new(WrongType::new::<Self>(ty.clone())));
    }
    out.extend_from_slice(&self.to_i64().to_be_bytes());
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    *ty == Type::INT8
  }

  impl_to_sql_checked!();
}

// ============================================================================
// `Float` of at most 16 bits to `FLOAT4` and `FLOAT8`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "postgres-types")))]
impl<E, M, C, R> ToSql for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R> + FitsReal,
  R: FloatRepr,
{
  /// Writes the value as a `FLOAT4` or a `FLOAT8`, each of which holds it.
  fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> SqlResult<IsNull> {
    match *ty {
      Type::FLOAT4 => out.extend_from_slice(&BinaryFloat::to_f32(self).to_be_bytes()),
      Type::FLOAT8 => out.extend_from_slice(&BinaryFloat::to_f64(self).to_be_bytes()),
      _ => return Err(Box::new(WrongType::new::<Self>(ty.clone()))),
    }
    Ok(IsNull::No)
  }

  #[inline]
  fn accepts(ty: &Type) -> bool {
    matches!(*ty, Type::FLOAT4 | Type::FLOAT8)
  }

  impl_to_sql_checked!();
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
