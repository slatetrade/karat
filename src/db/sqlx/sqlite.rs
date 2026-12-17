//! `sqlx` SQLite (`Sqlite`) `Type`, `Encode`, and `Decode` bindings.
//!
//! - [`Decimal`] and [`Scaled`]: encode as canonical `TEXT`; decode from `TEXT` (exact) and
//!   lossless `INTEGER` (`i64`), rejecting `REAL` (`f64`) to prevent silent floating-point drift.
//! - [`Rounded`]: encodes as canonical `TEXT`; decodes from `TEXT` (single-rounded under
//!   `P::MODE`), lossless `INTEGER`, and `REAL` (`f64`, single-rounded via `round_from_f64` under
//!   `P::MODE`).
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: encode as `INTEGER` (`i64`) where
//!   lossless (`<= 63` bits unsigned, `<= 64` bits signed) and `TEXT` above; decode polymorphically
//!   from both `INTEGER` and `TEXT`.
//!
//! Note: SQLite columns declared with `NUMERIC` affinity coerce non-`i64` decimal strings to lossy
//! 64-bit `REAL` (`f64`) on insert. Declare SQLite DDL columns storing exact decimals or
//! `> 63`/`64`-bit integers with `TEXT` affinity so SQLite preserves the bound text verbatim.

use ::sqlx::{
  Decode, Encode, Type, TypeInfo, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  sqlite::{Sqlite, SqliteArgumentsBuffer, SqliteTypeInfo, SqliteValueRef},
};

use super::{box_err, encode_decimal_text, encode_display_text, encode_scaled_text};
use crate::{
  Decimal, FitsBits, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, RoundingPolicy, Scaled, Storage, Uint, UintRepr,
  db::text::{
    DbDecodeError, decode_decimal_i64, decode_decimal_str, decode_int_i64, decode_int_str,
    decode_scaled_str, decode_uint_i64, decode_uint_str,
  },
  decimal::round_from_f64_generic,
  integer::Parts,
  layout::Token,
};

#[derive(Clone, Copy)]
enum SqliteKind {
  Text,
  Integer,
  Real,
  Other,
}

#[inline]
fn classify_sqlite(ty: &SqliteTypeInfo) -> SqliteKind {
  match ty.name() {
    "TEXT" | "NUMERIC" => SqliteKind::Text,
    "INTEGER" => SqliteKind::Integer,
    "REAL" => SqliteKind::Real,
    _ => SqliteKind::Other,
  }
}

#[inline]
fn sqlite_decimal_compatible(ty: &SqliteTypeInfo, allow_real: bool) -> bool {
  matches!(ty.name(), "TEXT" | "INTEGER" | "NUMERIC") || (allow_real && ty.name() == "REAL")
}

#[inline]
fn sqlite_integer_compatible(ty: &SqliteTypeInfo) -> bool {
  matches!(ty.name(), "INTEGER" | "TEXT" | "NUMERIC")
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R> Type<Sqlite> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    <str as Type<Sqlite>>::type_info()
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_decimal_compatible(ty, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R> Encode<'_, Sqlite> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    encode_decimal_text::<I, F, R, Sqlite>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, I, F, R> Decode<'r, Sqlite> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = classify_sqlite(value.type_info().as_ref());
    match kind {
      SqliteKind::Text => {
        let s = <&'r str as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_str::<I, F, R>(s, None)
          .map(|(dec, _, _)| dec)
          .map_err(box_err)
      }
      SqliteKind::Integer => {
        let v = <i64 as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v).map_err(box_err)
      }
      SqliteKind::Real => Err(box_err(DbDecodeError::LossyFloat)),
      SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R> Type<Sqlite> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    <str as Type<Sqlite>>::type_info()
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_decimal_compatible(ty, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R> Encode<'_, Sqlite> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    encode_scaled_text::<I, F, R, Sqlite>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, I, F, R> Decode<'r, Sqlite> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = classify_sqlite(value.type_info().as_ref());
    match kind {
      SqliteKind::Text => {
        let s = <&'r str as Decode<'r, Sqlite>>::decode(value)?;
        decode_scaled_str::<I, F, R>(s, None).map_err(box_err)
      }
      SqliteKind::Integer => {
        let v = <i64 as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(|dec| Self::new(dec, 0))
          .map_err(box_err)
      }
      SqliteKind::Real => Err(box_err(DbDecodeError::LossyFloat)),
      SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R, P> Type<Sqlite> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    <str as Type<Sqlite>>::type_info()
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_decimal_compatible(ty, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R, P> Encode<'_, Sqlite> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, I, F, R, P> Decode<'r, Sqlite> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = classify_sqlite(value.type_info().as_ref());
    match kind {
      SqliteKind::Text => {
        let s = <&'r str as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_str::<I, F, R>(s, Some(P::MODE))
          .map(|(dec, _, _)| Self::new(dec))
          .map_err(box_err)
      }
      SqliteKind::Integer => {
        let v = <i64 as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(Self::new)
          .map_err(box_err)
      }
      SqliteKind::Real => {
        let v = <f64 as Decode<'r, Sqlite>>::decode(value)?;
        round_from_f64_generic::<I, F, R>(v, P::MODE)
          .map(Self::new)
          .map_err(box_err)
      }
      SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R, P> Type<Sqlite> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    <str as Type<Sqlite>>::type_info()
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_decimal_compatible(ty, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<I, F, R, P> Encode<'_, Sqlite> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, I, F, R, P> Decode<'r, Sqlite> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = classify_sqlite(value.type_info().as_ref());
    match kind {
      SqliteKind::Text => {
        let s = <&'r str as Decode<'r, Sqlite>>::decode(value)?;
        decode_scaled_str::<I, F, R>(s, Some(P::MODE))
          .map(Self::new)
          .map_err(box_err)
      }
      SqliteKind::Integer => {
        let v = <i64 as Decode<'r, Sqlite>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(|dec| Self::new(Scaled::new(dec, 0)))
          .map_err(box_err)
      }
      SqliteKind::Real => {
        let v = <f64 as Decode<'r, Sqlite>>::decode(value)?;
        round_from_f64_generic::<I, F, R>(v, P::MODE)
          .map(|dec| Self::new(Scaled::new(dec, Decimal::<I, F, R>::FRACTION as u16)))
          .map_err(box_err)
      }
      SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt`
// ============================================================================

#[inline]
fn sqlite_uint_type_info(bits: u32) -> SqliteTypeInfo {
  if bits <= 63 {
    <i64 as Type<Sqlite>>::type_info()
  } else {
    <str as Type<Sqlite>>::type_info()
  }
}

#[inline]
fn sqlite_int_type_info(bits: u32) -> SqliteTypeInfo {
  if bits <= 64 {
    <i64 as Type<Sqlite>>::type_info()
  } else {
    <str as Type<Sqlite>>::type_info()
  }
}

#[inline]
fn decode_sqlite_uint<B, R>(
  value: SqliteValueRef<'_>,
  reject_zero: bool,
) -> Result<Uint<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let kind = classify_sqlite(value.type_info().as_ref());
  match kind {
    SqliteKind::Integer => {
      let v = <i64 as Decode<'_, Sqlite>>::decode(value)?;
      decode_uint_i64(v, reject_zero).map_err(box_err)
    }
    SqliteKind::Text => {
      let s = <&str as Decode<'_, Sqlite>>::decode(value)?;
      decode_uint_str(s, reject_zero).map_err(box_err)
    }
    SqliteKind::Real | SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_sqlite_int<B, R>(
  value: SqliteValueRef<'_>,
  reject_zero: bool,
) -> Result<Int<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let kind = classify_sqlite(value.type_info().as_ref());
  match kind {
    SqliteKind::Integer => {
      let v = <i64 as Decode<'_, Sqlite>>::decode(value)?;
      decode_int_i64(v, reject_zero).map_err(box_err)
    }
    SqliteKind::Text => {
      let s = <&str as Decode<'_, Sqlite>>::decode(value)?;
      decode_int_str(s, reject_zero).map_err(box_err)
    }
    SqliteKind::Real | SqliteKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Type<Sqlite> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    sqlite_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Encode<'_, Sqlite> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    if B::U32 <= 63 {
      (self.repr.word(0, Token::new()) as i64).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, Sqlite>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, B, R> Decode<'r, Sqlite> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_sqlite_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Type<Sqlite> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    sqlite_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Encode<'_, Sqlite> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    if B::U32 <= 64 {
      (self.repr.word(0, Token::new()) as i64).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, Sqlite>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, B, R> Decode<'r, Sqlite> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_sqlite_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Type<Sqlite> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    sqlite_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Encode<'_, Sqlite> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, B, R> Decode<'r, Sqlite> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_sqlite_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Type<Sqlite> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn type_info() -> SqliteTypeInfo {
    sqlite_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &SqliteTypeInfo) -> bool {
    sqlite_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<B, R> Encode<'_, Sqlite> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut SqliteArgumentsBuffer) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-sqlite")))]
impl<'r, B, R> Decode<'r, Sqlite> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_sqlite_int::<B, R::Integer>(value, true).map(Self::known)
  }
}
