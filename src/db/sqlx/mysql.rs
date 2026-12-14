//! `sqlx` MySQL (`MySql`) `Type`, `Encode`, and `Decode` bindings.
//!
//! - [`Decimal`], [`Scaled`], and [`Rounded`]: exact ASCII decimal text encoding compatible with
//!   MySQL `DECIMAL` / `NEWDECIMAL` and character columns (decoding strictly on `Decimal` /
//!   `Scaled` and rounding once under `P::MODE` on `Rounded`).
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: lossless native signed and unsigned
//!   MySQL integer types up to 64 bits (`TINYINT`/`SMALLINT`/`INT`/`BIGINT`, signed or unsigned)
//!   and ASCII decimal text above 64 bits, with polymorphic decoding across integer and `DECIMAL`
//!   columns.

use ::sqlx::{
  Decode, Encode, Type, TypeInfo, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  mysql::{MySql, MySqlTypeInfo, MySqlValueRef},
};

use super::{
  alloc::vec::Vec, box_err, encode_decimal_text, encode_display_text, encode_scaled_text,
};
use crate::{
  Decimal, FitsBits, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, RoundingPolicy, Scaled, Storage, Uint, UintRepr,
  db::text::{
    DbDecodeError, decode_decimal_str, decode_int_i64, decode_int_str, decode_int_u64,
    decode_scaled_str, decode_uint_i64, decode_uint_str, decode_uint_u64,
  },
  integer::Parts,
  layout::Token,
};

#[inline]
fn mysql_decimal_compatible(ty: &MySqlTypeInfo) -> bool {
  ty.name() == "DECIMAL" || <str as Type<MySql>>::compatible(ty)
}

#[inline]
fn mysql_integer_compatible(ty: &MySqlTypeInfo) -> bool {
  <u64 as Type<MySql>>::compatible(ty)
    || <i64 as Type<MySql>>::compatible(ty)
    || mysql_decimal_compatible(ty)
}

#[derive(Clone, Copy)]
enum MySqlIntKind {
  Unsigned,
  Signed,
  Text,
  Other,
}

#[inline]
fn classify_mysql_int(ty: &MySqlTypeInfo) -> MySqlIntKind {
  if <u64 as Type<MySql>>::compatible(ty) {
    MySqlIntKind::Unsigned
  } else if <i64 as Type<MySql>>::compatible(ty) {
    MySqlIntKind::Signed
  } else if mysql_decimal_compatible(ty) {
    MySqlIntKind::Text
  } else {
    MySqlIntKind::Other
  }
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Type<MySql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    <str as Type<MySql>>::type_info()
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_decimal_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Encode<'_, MySql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    encode_decimal_text::<I, F, R, MySql>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, I, F, R> Decode<'r, MySql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
    decode_decimal_str::<I, F, R>(s, None)
      .map(|(dec, _, _)| dec)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Type<MySql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    <str as Type<MySql>>::type_info()
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_decimal_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Encode<'_, MySql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    encode_scaled_text::<I, F, R, MySql>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, I, F, R> Decode<'r, MySql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
    decode_scaled_str::<I, F, R>(s, None).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R, P> Type<MySql> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    <str as Type<MySql>>::type_info()
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_decimal_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R, P> Encode<'_, MySql> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, I, F, R, P> Decode<'r, MySql> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
    decode_decimal_str::<I, F, R>(s, Some(P::MODE))
      .map(|(dec, _, _)| Self::new(dec))
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R, P> Type<MySql> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    <str as Type<MySql>>::type_info()
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_decimal_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R, P> Encode<'_, MySql> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, I, F, R, P> Decode<'r, MySql> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
    decode_scaled_str::<I, F, R>(s, Some(P::MODE))
      .map(Self::new)
      .map_err(box_err)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt`
// ============================================================================

#[inline]
fn mysql_uint_type_info(bits: u32) -> MySqlTypeInfo {
  if bits <= 8 {
    <u8 as Type<MySql>>::type_info()
  } else if bits <= 16 {
    <u16 as Type<MySql>>::type_info()
  } else if bits <= 32 {
    <u32 as Type<MySql>>::type_info()
  } else if bits <= 64 {
    <u64 as Type<MySql>>::type_info()
  } else {
    <str as Type<MySql>>::type_info()
  }
}

#[inline]
fn mysql_int_type_info(bits: u32) -> MySqlTypeInfo {
  if bits <= 8 {
    <i8 as Type<MySql>>::type_info()
  } else if bits <= 16 {
    <i16 as Type<MySql>>::type_info()
  } else if bits <= 32 {
    <i32 as Type<MySql>>::type_info()
  } else if bits <= 64 {
    <i64 as Type<MySql>>::type_info()
  } else {
    <str as Type<MySql>>::type_info()
  }
}

#[inline]
fn decode_mysql_uint<'r, B, R>(
  value: MySqlValueRef<'r>,
  reject_zero: bool,
) -> Result<Uint<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let kind = classify_mysql_int(value.type_info().as_ref());
  match kind {
    MySqlIntKind::Unsigned => {
      let v = <u64 as Decode<'r, MySql>>::decode(value)?;
      decode_uint_u64(v, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Signed => {
      let v = <i64 as Decode<'r, MySql>>::decode(value)?;
      decode_uint_i64(v, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Text => {
      let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
      decode_uint_str(s, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_mysql_int<'r, B, R>(
  value: MySqlValueRef<'r>,
  reject_zero: bool,
) -> Result<Int<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let kind = classify_mysql_int(value.type_info().as_ref());
  match kind {
    MySqlIntKind::Unsigned => {
      let v = <u64 as Decode<'r, MySql>>::decode(value)?;
      decode_int_u64(v, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Signed => {
      let v = <i64 as Decode<'r, MySql>>::decode(value)?;
      decode_int_i64(v, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Text => {
      let s = <&'r str as Decode<'r, MySql>>::decode(value)?;
      decode_int_str(s, reject_zero).map_err(box_err)
    }
    MySqlIntKind::Other => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Type<MySql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    mysql_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 8 {
      (self.repr.word(0, Token::new()) as u8).encode_by_ref(buf)
    } else if bits <= 16 {
      (self.repr.word(0, Token::new()) as u16).encode_by_ref(buf)
    } else if bits <= 32 {
      (self.repr.word(0, Token::new()) as u32).encode_by_ref(buf)
    } else if bits <= 64 {
      self.repr.word(0, Token::new()).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, MySql>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, B, R> Decode<'r, MySql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_mysql_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Type<MySql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    mysql_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 8 {
      (self.repr.word(0, Token::new()) as i8).encode_by_ref(buf)
    } else if bits <= 16 {
      (self.repr.word(0, Token::new()) as i16).encode_by_ref(buf)
    } else if bits <= 32 {
      (self.repr.word(0, Token::new()) as i32).encode_by_ref(buf)
    } else if bits <= 64 {
      (self.repr.word(0, Token::new()) as i64).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, MySql>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, B, R> Decode<'r, MySql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_mysql_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Type<MySql> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    mysql_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, B, R> Decode<'r, MySql> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_mysql_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Type<MySql> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn type_info() -> MySqlTypeInfo {
    mysql_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &MySqlTypeInfo) -> bool {
    mysql_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<'r, B, R> Decode<'r, MySql> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn decode(value: MySqlValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_mysql_int::<B, R::Integer>(value, true).map(Self::known)
  }
}
