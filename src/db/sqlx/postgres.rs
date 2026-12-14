//! `sqlx` PostgreSQL (`Postgres`) `Type`, `PgHasArrayType`, `Encode`, and `Decode` bindings.
//!
//! - [`Decimal`], [`Scaled`], and [`Rounded`]: PostgreSQL `NUMERIC` and `NUMERIC[]`, encoding via
//!   the shared stack [`PgNumericBuf`] codec and decoding both binary and text wire formats.
//! - [`FixedBytes`], [`FixedHash`], and [`FixedBits`]: `PgHasArrayType` (`BYTEA[]`), complementing
//!   the driver-generic `Type` / `Encode` / `Decode` implementations in the parent module.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: lossless `INT2` / `INT4` / `INT8`
//!   where the width fits (`<= 15`/`31`/`63` unsigned, `<= 16`/`32`/`64` signed) or binary
//!   `NUMERIC` (`dscale = 0`) for wider types, with polymorphic `INT2`/`INT4`/`INT8`/`NUMERIC`
//!   decoding in both binary and text formats plus matching `PgHasArrayType`.
//! - [`Wrapping`] and [`Saturating`]: transparent `PgHasArrayType` delegation.

use core::convert::Infallible;

use ::sqlx::{
  Decode, Encode, Type, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  postgres::{
    PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef, Postgres, types::Oid,
  },
};

use super::{alloc::vec::Vec, box_err};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Saturating,
  Scaled, Storage, Uint, UintRepr, Wrapping,
  db::{
    pg_numeric::{
      PgNumericBuf, PgNumericError, decode_decimal, decode_int_i64, decode_int_numeric,
      decode_uint_i64, decode_uint_numeric,
    },
    pg_wire::encode_uint_numeric_with,
    text::{decode_decimal_str, decode_int_str, decode_scaled_str, decode_uint_str},
  },
  integer::Parts,
  layout::Token,
  width::IntCore,
};

/// PostgreSQL catalog OID for `NUMERIC`.
const PG_NUMERIC_OID: Oid = Oid(1700);
/// PostgreSQL catalog OID for `NUMERIC[]` (`_numeric`).
const PG_NUMERIC_ARRAY_OID: Oid = Oid(1231);

#[inline]
const fn pg_numeric_type_info() -> PgTypeInfo {
  PgTypeInfo::with_name("numeric")
}

#[inline]
fn pg_numeric_array_type_info() -> PgTypeInfo {
  PgTypeInfo::array_of("numeric")
}

#[inline]
fn pg_numeric_compatible(ty: &PgTypeInfo) -> bool {
  ty.type_eq(&PgTypeInfo::with_oid(PG_NUMERIC_OID)) || ty.type_eq(&PgTypeInfo::with_name("numeric"))
}

#[inline]
fn pg_numeric_array_compatible(ty: &PgTypeInfo) -> bool {
  ty.type_eq(&PgTypeInfo::with_oid(PG_NUMERIC_ARRAY_OID))
    || ty.type_eq(&PgTypeInfo::array_of("numeric"))
    || ty.type_eq(&PgTypeInfo::with_name("_numeric"))
}

#[inline]
fn pg_int2_compatible(ty: &PgTypeInfo) -> bool {
  ty.type_eq(&<i16 as Type<Postgres>>::type_info())
}

#[inline]
fn pg_int4_compatible(ty: &PgTypeInfo) -> bool {
  ty.type_eq(&<i32 as Type<Postgres>>::type_info())
}

#[inline]
fn pg_int8_compatible(ty: &PgTypeInfo) -> bool {
  ty.type_eq(&<i64 as Type<Postgres>>::type_info())
}

#[inline]
fn pg_integer_compatible(ty: &PgTypeInfo) -> bool {
  pg_int2_compatible(ty)
    || pg_int4_compatible(ty)
    || pg_int8_compatible(ty)
    || pg_numeric_compatible(ty)
}

#[derive(Clone, Copy)]
enum PgIntKind {
  Int2,
  Int4,
  Int8,
  Numeric,
  Other,
}

#[inline]
fn classify_pg_int(ty: &PgTypeInfo) -> PgIntKind {
  if pg_int2_compatible(ty) {
    PgIntKind::Int2
  } else if pg_int4_compatible(ty) {
    PgIntKind::Int4
  } else if pg_int8_compatible(ty) {
    PgIntKind::Int8
  } else if pg_numeric_compatible(ty) {
    PgIntKind::Numeric
  } else {
    PgIntKind::Other
  }
}

#[inline]
fn write_pg_numeric_buf<const N: usize>(buf: &PgNumericBuf<N>, out: &mut PgArgumentBuffer) {
  out.reserve(buf.wire_len());
  buf.write_wire(|chunk| out.extend_from_slice(chunk));
}

#[inline]
fn read_be_i16(raw: &[u8]) -> Result<i64, BoxDynError> {
  let bytes: [u8; 2] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from(i16::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i32(raw: &[u8]) -> Result<i64, BoxDynError> {
  let bytes: [u8; 4] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from(i32::from_be_bytes(bytes)))
}

#[inline]
fn read_be_i64(raw: &[u8]) -> Result<i64, BoxDynError> {
  let bytes: [u8; 8] = raw
    .try_into()
    .map_err(|_| box_err(PgNumericError::InvalidWireFormat))?;
  Ok(i64::from_be_bytes(bytes))
}

// ============================================================================
// `PgHasArrayType` for `FixedBytes`, `FixedHash`, `FixedBits`, and wrappers
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    <Vec<u8> as PgHasArrayType>::array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    <Vec<u8> as PgHasArrayType>::array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    <Vec<u8> as PgHasArrayType>::array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    <Vec<u8> as PgHasArrayType>::array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    <Vec<u8> as PgHasArrayType>::array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    <Vec<u8> as PgHasArrayType>::array_compatible(ty)
  }
}

macro_rules! wrapper_pg_array {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
    impl<T> PgHasArrayType for $wrapper<T>
    where
      T: PgHasArrayType,
    {
      #[inline]
      fn array_type_info() -> PgTypeInfo {
        T::array_type_info()
      }

      #[inline]
      fn array_compatible(ty: &PgTypeInfo) -> bool {
        T::array_compatible(ty)
      }
    }
  )+};
}

wrapper_pg_array!(Wrapping, Saturating);

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`NUMERIC` / `NUMERIC[]`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Type<Postgres> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_numeric_type_info()
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> PgHasArrayType for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_numeric_array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Encode<'_, Postgres> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    let pg = PgNumericBuf::encode_decimal(self);
    write_pg_numeric_buf(&pg, buf);
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, I, F, R> Decode<'r, Postgres> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    match value.format() {
      PgValueFormat::Binary => decode_decimal::<I, F, R>(value.as_bytes()?, None)
        .map(|(dec, _, _)| dec)
        .map_err(box_err),
      PgValueFormat::Text => decode_decimal_str::<I, F, R>(value.as_str()?, None)
        .map(|(dec, _, _)| dec)
        .map_err(box_err),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Type<Postgres> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_numeric_type_info()
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> PgHasArrayType for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_numeric_array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Encode<'_, Postgres> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    let pg = PgNumericBuf::encode_scaled(self).map_err(box_err)?;
    write_pg_numeric_buf(&pg, buf);
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, I, F, R> Decode<'r, Postgres> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    match value.format() {
      PgValueFormat::Binary => decode_decimal::<I, F, R>(value.as_bytes()?, None)
        .map(|(dec, dscale, _)| Self::new(dec, dscale))
        .map_err(box_err),
      PgValueFormat::Text => decode_scaled_str::<I, F, R>(value.as_str()?, None).map_err(box_err),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> Type<Postgres> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_numeric_type_info()
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> PgHasArrayType for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_numeric_array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> Encode<'_, Postgres> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, I, F, R, P> Decode<'r, Postgres> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    match value.format() {
      PgValueFormat::Binary => decode_decimal::<I, F, R>(value.as_bytes()?, Some(P::MODE))
        .map(|(dec, _, _)| Self::new(dec))
        .map_err(box_err),
      PgValueFormat::Text => decode_decimal_str::<I, F, R>(value.as_str()?, Some(P::MODE))
        .map(|(dec, _, _)| Self::new(dec))
        .map_err(box_err),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> Type<Postgres> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_numeric_type_info()
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> PgHasArrayType for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_numeric_array_type_info()
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_numeric_array_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R, P> Encode<'_, Postgres> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, I, F, R, P> Decode<'r, Postgres> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    match value.format() {
      PgValueFormat::Binary => decode_decimal::<I, F, R>(value.as_bytes()?, Some(P::MODE))
        .map(|(dec, dscale, exact)| {
          let scale = if exact {
            dscale
          } else {
            Decimal::<I, F, R>::FRACTION as u16
          };
          Self::new(Scaled::new(dec, scale))
        })
        .map_err(box_err),
      PgValueFormat::Text => decode_scaled_str::<I, F, R>(value.as_str()?, Some(P::MODE))
        .map(Self::new)
        .map_err(box_err),
    }
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` (`INT2`/`INT4`/`INT8`/`NUMERIC`)
// ============================================================================

#[inline]
fn pg_uint_type_info(bits: u32) -> PgTypeInfo {
  if bits <= 15 {
    <i16 as Type<Postgres>>::type_info()
  } else if bits <= 31 {
    <i32 as Type<Postgres>>::type_info()
  } else if bits <= 63 {
    <i64 as Type<Postgres>>::type_info()
  } else {
    pg_numeric_type_info()
  }
}

#[inline]
fn pg_uint_array_type_info(bits: u32) -> PgTypeInfo {
  if bits <= 15 {
    <i16 as PgHasArrayType>::array_type_info()
  } else if bits <= 31 {
    <i32 as PgHasArrayType>::array_type_info()
  } else if bits <= 63 {
    <i64 as PgHasArrayType>::array_type_info()
  } else {
    pg_numeric_array_type_info()
  }
}

#[inline]
fn pg_uint_array_compatible(bits: u32, ty: &PgTypeInfo) -> bool {
  if bits <= 15 {
    <i16 as PgHasArrayType>::array_compatible(ty)
  } else if bits <= 31 {
    <i32 as PgHasArrayType>::array_compatible(ty)
  } else if bits <= 63 {
    <i64 as PgHasArrayType>::array_compatible(ty)
  } else {
    pg_numeric_array_compatible(ty)
  }
}

#[inline]
fn pg_int_type_info(bits: u32) -> PgTypeInfo {
  if bits <= 16 {
    <i16 as Type<Postgres>>::type_info()
  } else if bits <= 32 {
    <i32 as Type<Postgres>>::type_info()
  } else if bits <= 64 {
    <i64 as Type<Postgres>>::type_info()
  } else {
    pg_numeric_type_info()
  }
}

#[inline]
fn pg_int_array_type_info(bits: u32) -> PgTypeInfo {
  if bits <= 16 {
    <i16 as PgHasArrayType>::array_type_info()
  } else if bits <= 32 {
    <i32 as PgHasArrayType>::array_type_info()
  } else if bits <= 64 {
    <i64 as PgHasArrayType>::array_type_info()
  } else {
    pg_numeric_array_type_info()
  }
}

#[inline]
fn pg_int_array_compatible(bits: u32, ty: &PgTypeInfo) -> bool {
  if bits <= 16 {
    <i16 as PgHasArrayType>::array_compatible(ty)
  } else if bits <= 32 {
    <i32 as PgHasArrayType>::array_compatible(ty)
  } else if bits <= 64 {
    <i64 as PgHasArrayType>::array_compatible(ty)
  } else {
    pg_numeric_array_compatible(ty)
  }
}

#[inline]
fn decode_pg_uint<'r, B, R>(
  value: PgValueRef<'r>,
  reject_zero: bool,
) -> Result<Uint<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  match value.format() {
    PgValueFormat::Text => decode_uint_str(value.as_str()?, reject_zero).map_err(box_err),
    PgValueFormat::Binary => {
      let kind = classify_pg_int(value.type_info().as_ref());
      let raw = value.as_bytes()?;
      match kind {
        PgIntKind::Int2 => decode_uint_i64(read_be_i16(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Int4 => decode_uint_i64(read_be_i32(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Int8 => decode_uint_i64(read_be_i64(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Numeric => decode_uint_numeric(raw, reject_zero).map_err(box_err),
        PgIntKind::Other => Err(box_err(PgNumericError::InvalidWireFormat)),
      }
    }
  }
}

#[inline]
fn decode_pg_int<'r, B, R>(
  value: PgValueRef<'r>,
  reject_zero: bool,
) -> Result<Int<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  match value.format() {
    PgValueFormat::Text => decode_int_str(value.as_str()?, reject_zero).map_err(box_err),
    PgValueFormat::Binary => {
      let kind = classify_pg_int(value.type_info().as_ref());
      let raw = value.as_bytes()?;
      match kind {
        PgIntKind::Int2 => decode_int_i64(read_be_i16(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Int4 => decode_int_i64(read_be_i32(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Int8 => decode_int_i64(read_be_i64(raw)?, reject_zero).map_err(box_err),
        PgIntKind::Numeric => decode_int_numeric(raw, reject_zero).map_err(box_err),
        PgIntKind::Other => Err(box_err(PgNumericError::InvalidWireFormat)),
      }
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Type<Postgres> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_uint_array_type_info(B::U32)
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_uint_array_compatible(B::U32, ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 15 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i16).to_be_bytes());
    } else if bits <= 31 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i32).to_be_bytes());
    } else if bits <= 63 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i64).to_be_bytes());
    } else {
      let Ok(()) = encode_uint_numeric_with(self.repr.inline(Token::new()), false, |chunk| {
        buf.extend_from_slice(chunk);
        Ok::<(), Infallible>(())
      })
      .map_err(box_err)?;
    }
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, B, R> Decode<'r, Postgres> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_pg_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Type<Postgres> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_int_array_type_info(B::U32)
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_int_array_compatible(B::U32, ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 16 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i16).to_be_bytes());
    } else if bits <= 32 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i32).to_be_bytes());
    } else if bits <= 64 {
      buf.extend_from_slice(&(self.repr.word(0, Token::new()) as i64).to_be_bytes());
    } else {
      let inline = self.repr.inline(Token::new());
      let negative = inline.is_negative(Token::new());
      let mag = inline.unsigned_abs(Token::new());
      let Ok(()) = encode_uint_numeric_with(&mag, negative, |chunk| {
        buf.extend_from_slice(chunk);
        Ok::<(), Infallible>(())
      })
      .map_err(box_err)?;
    }
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, B, R> Decode<'r, Postgres> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_pg_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Type<Postgres> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_uint_array_type_info(B::U32)
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_uint_array_compatible(B::U32, ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, B, R> Decode<'r, Postgres> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_pg_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Type<Postgres> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn type_info() -> PgTypeInfo {
    pg_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &PgTypeInfo) -> bool {
    pg_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> PgHasArrayType for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn array_type_info() -> PgTypeInfo {
    pg_int_array_type_info(B::U32)
  }

  #[inline]
  fn array_compatible(ty: &PgTypeInfo) -> bool {
    pg_int_array_compatible(B::U32, ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<'r, B, R> Decode<'r, Postgres> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_pg_int::<B, R::Integer>(value, true).map(Self::known)
  }
}
