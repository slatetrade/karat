//! `sqlx` (`0.9`) `Type`, `Encode`, `Decode`, and `PgHasArrayType` implementations.
//!
//! - [`FixedBytes`], [`FixedHash`], and [`FixedBits`]: driver-generic binary codecs covering
//!   `Any`, `Postgres`, `MySql`, and `Sqlite` (and any other `sqlx::Database` supporting `[u8]`).
//! - [`Wrapping`] and [`Saturating`]: driver-generic transparent delegation.
//! - [`Decimal`], [`Scaled`], [`Rounded`], [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]:
//!   `sqlx::Any` support under `feature = "sqlx"`, plus native backend codecs under
//!   `sqlx-postgres`, `sqlx-mysql`, and `sqlx-sqlite`.

extern crate alloc;

use core::fmt::{self, Write as _};

use self::alloc::{boxed::Box, string::String, vec::Vec};
use ::sqlx::{
  Database, Decode, Encode, Type, ValueRef,
  any::{Any, AnyTypeInfo, AnyTypeInfoKind, AnyValueRef},
  encode::IsNull,
  error::BoxDynError,
};

use super::{
  decode_fixed_bits_slice,
  text::{
    DbDecodeError, decode_decimal_i64, decode_decimal_str, decode_int_i64, decode_int_str,
    decode_scaled_str, decode_uint_i64, decode_uint_str,
  },
};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Saturating,
  Scaled, Storage, Uint, UintRepr, Wrapping,
  decimal::round_from_f64_generic,
  integer::{Parts, byte_count},
  layout::Token,
};

#[cfg(feature = "sqlx-mysql")]
mod mysql;
#[cfg(feature = "sqlx-postgres")]
mod postgres;
#[cfg(feature = "sqlx-sqlite")]
mod sqlite;

/// Stack chunk size for encoding `FixedBytes` / `FixedHash` / `FixedBits` without heap allocation.
const STACK_BYTES_BUF: usize = 256;

#[inline]
pub(super) fn box_err<E: core::error::Error + Sync + Send + 'static>(err: E) -> BoxDynError {
  Box::new(err)
}

/// Stack-allocated UTF-8 text buffer avoiding heap allocation when formatted values fit inline.
pub(super) struct StackText<const N: usize> {
  buf: [u8; N],
  len: usize,
}

impl<const N: usize> StackText<N> {
  #[inline]
  pub(super) const fn new() -> Self {
    Self {
      buf: [0u8; N],
      len: 0,
    }
  }

  #[inline]
  pub(super) fn as_str(&self) -> &str {
    match core::str::from_utf8(&self.buf[..self.len]) {
      Ok(s) => s,
      Err(_) => unreachable!("StackText only accepts valid UTF-8"),
    }
  }
}

impl<const N: usize> fmt::Write for StackText<N> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let end = self.len.checked_add(s.len()).ok_or(fmt::Error)?;
    if end > N {
      return Err(fmt::Error);
    }
    self.buf[self.len..end].copy_from_slice(s.as_bytes());
    self.len = end;
    Ok(())
  }
}

/// Encodes a [`Decimal`] as canonical ASCII decimal text into any `sqlx` driver supporting `&str`.
#[inline]
pub(super) fn encode_decimal_text<I, F, R, DB>(
  value: &Decimal<I, F, R>,
  buf: &mut DB::ArgumentBuffer,
) -> Result<IsNull, BoxDynError>
where
  R: Storage,
  (I, F): Layout<R>,
  DB: Database,
  for<'a> &'a str: Encode<'a, DB>,
{
  let mut text = StackText::<320>::new();
  let _ = write!(text, "{value}");
  <&str as Encode<'_, DB>>::encode(text.as_str(), buf)
}

/// Encodes a [`Scaled`] decimal as canonical ASCII decimal text preserving its display scale.
#[inline]
pub(super) fn encode_scaled_text<I, F, R, DB>(
  scaled: &Scaled<Decimal<I, F, R>>,
  buf: &mut DB::ArgumentBuffer,
) -> Result<IsNull, BoxDynError>
where
  R: Storage,
  (I, F): Layout<R>,
  DB: Database,
  for<'a> &'a str: Encode<'a, DB>,
{
  let prec = usize::from(scaled.scale());
  if prec <= Decimal::<I, F, R>::FRACTION as usize {
    let mut text = StackText::<320>::new();
    let _ = write!(text, "{:.prec$}", scaled.value());
    <&str as Encode<'_, DB>>::encode(text.as_str(), buf)
  } else {
    let mut text = String::new();
    let _ = write!(text, "{:.prec$}", scaled.value());
    <&str as Encode<'_, DB>>::encode(text.as_str(), buf)
  }
}

/// Encodes any `Display` integer into ASCII decimal text using a 128-byte stack buffer for
/// widths up to ~420 bits and a `String` fallback above.
#[inline]
pub(super) fn encode_display_text<T, DB>(
  value: &T,
  buf: &mut DB::ArgumentBuffer,
) -> Result<IsNull, BoxDynError>
where
  T: fmt::Display,
  DB: Database,
  for<'a> &'a str: Encode<'a, DB>,
{
  let mut text = StackText::<128>::new();
  if write!(text, "{value}").is_ok() {
    <&str as Encode<'_, DB>>::encode(text.as_str(), buf)
  } else {
    let mut owned = String::new();
    let _ = write!(owned, "{value}");
    <&str as Encode<'_, DB>>::encode(owned.as_str(), buf)
  }
}

// ============================================================================
// Driver-generic `FixedBytes`, `FixedHash`, and `FixedBits`
// ============================================================================

#[inline]
fn encode_fixed_bytes<B, R, DB>(
  value: &FixedBytes<B, R>,
  buf: &mut DB::ArgumentBuffer,
) -> Result<IsNull, BoxDynError>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  for<'a> &'a [u8]: Encode<'a, DB>,
{
  let bytes = FixedBytes::<B, R>::BYTES;
  if bytes == 0 {
    return <&[u8] as Encode<'_, DB>>::encode(&[], buf);
  }
  if let Some(slice) = value.repr.as_be_slice(B::U32, Token::new()) {
    return <&[u8] as Encode<'_, DB>>::encode(slice, buf);
  }
  if bytes <= STACK_BYTES_BUF {
    let mut stack = [0u8; STACK_BYTES_BUF];
    let slice = &mut stack[..bytes];
    value.repr.write_be_bytes(slice, Token::new());
    <&[u8] as Encode<'_, DB>>::encode(slice, buf)
  } else {
    let mut vec = Vec::new();
    vec.resize(bytes, 0);
    value.repr.write_be_bytes(&mut vec, Token::new());
    <&[u8] as Encode<'_, DB>>::encode(&vec, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Type<DB> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  [u8]: Type<DB>,
{
  #[inline]
  fn type_info() -> DB::TypeInfo {
    <&[u8] as Type<DB>>::type_info()
  }

  #[inline]
  fn compatible(ty: &DB::TypeInfo) -> bool {
    <&[u8] as Type<DB>>::compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Encode<'_, DB> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  for<'a> &'a [u8]: Encode<'a, DB>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
    encode_fixed_bytes::<B, R, DB>(self, buf)
  }

  #[inline]
  fn size_hint(&self) -> usize {
    Self::BYTES
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R, DB> Decode<'r, DB> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  &'r [u8]: Decode<'r, DB>,
{
  #[inline]
  fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
    let raw = <&'r [u8] as Decode<'r, DB>>::decode(value)?;
    Self::try_from_slice(raw).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Type<DB> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  [u8]: Type<DB>,
{
  #[inline]
  fn type_info() -> DB::TypeInfo {
    <&[u8] as Type<DB>>::type_info()
  }

  #[inline]
  fn compatible(ty: &DB::TypeInfo) -> bool {
    <&[u8] as Type<DB>>::compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Encode<'_, DB> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  for<'a> &'a [u8]: Encode<'a, DB>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
    encode_fixed_bytes::<B, R, DB>(&self.bytes, buf)
  }

  #[inline]
  fn size_hint(&self) -> usize {
    Self::BYTES
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R, DB> Decode<'r, DB> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  DB: Database,
  &'r [u8]: Decode<'r, DB>,
{
  #[inline]
  fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
    let raw = <&'r [u8] as Decode<'r, DB>>::decode(value)?;
    FixedBytes::<B, R>::try_from_slice(raw)
      .map(Self::from_fixed_bytes)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Type<DB> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
  DB: Database,
  [u8]: Type<DB>,
{
  #[inline]
  fn type_info() -> DB::TypeInfo {
    <&[u8] as Type<DB>>::type_info()
  }

  #[inline]
  fn compatible(ty: &DB::TypeInfo) -> bool {
    <&[u8] as Type<DB>>::compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R, DB> Encode<'_, DB> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
  DB: Database,
  for<'a> &'a [u8]: Encode<'a, DB>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
    let bytes = byte_count(B::U32);
    if bytes == 0 {
      return <&[u8] as Encode<'_, DB>>::encode(&[], buf);
    }
    let repr = &self.as_uint().repr;
    if bytes <= STACK_BYTES_BUF {
      let mut stack = [0u8; STACK_BYTES_BUF];
      let slice = &mut stack[..bytes];
      repr.write_bytes(slice, true, Token::new());
      <&[u8] as Encode<'_, DB>>::encode(slice, buf)
    } else {
      let mut vec = Vec::new();
      vec.resize(bytes, 0);
      repr.write_bytes(&mut vec, true, Token::new());
      <&[u8] as Encode<'_, DB>>::encode(&vec, buf)
    }
  }

  #[inline]
  fn size_hint(&self) -> usize {
    byte_count(B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R, DB> Decode<'r, DB> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
  DB: Database,
  &'r [u8]: Decode<'r, DB>,
{
  #[inline]
  fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
    let raw = <&'r [u8] as Decode<'r, DB>>::decode(value)?;
    decode_fixed_bits_slice(raw).map_err(box_err)
  }
}

// ============================================================================
// Driver-generic `Wrapping` and `Saturating` (transparent delegation)
// ============================================================================

macro_rules! wrapper_sqlx {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<T, DB> Type<DB> for $wrapper<T>
    where
      DB: Database,
      T: Type<DB>,
    {
      #[inline]
      fn type_info() -> DB::TypeInfo {
        T::type_info()
      }

      #[inline]
      fn compatible(ty: &DB::TypeInfo) -> bool {
        T::compatible(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'q, T, DB> Encode<'q, DB> for $wrapper<T>
    where
      DB: Database,
      T: Encode<'q, DB>,
    {
      #[inline]
      fn encode(self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
        self.0.encode(buf)
      }

      #[inline]
      fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
        self.0.encode_by_ref(buf)
      }

      #[inline]
      fn produces(&self) -> Option<DB::TypeInfo> {
        self.0.produces()
      }

      #[inline]
      fn size_hint(&self) -> usize {
        self.0.size_hint()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'r, T, DB> Decode<'r, DB> for $wrapper<T>
    where
      DB: Database,
      T: Decode<'r, DB>,
    {
      #[inline]
      fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
        T::decode(value).map($wrapper)
      }
    }
  )+};
}

wrapper_sqlx!(Wrapping, Saturating);

// ============================================================================
// `sqlx::Any` for `Decimal`, `Scaled`, `Rounded`, `Uint`, `Int`, `NonZero*`
// ============================================================================

#[inline]
fn any_decimal_compatible(ty: &AnyTypeInfo, allow_float: bool) -> bool {
  matches!(
    ty.kind(),
    AnyTypeInfoKind::Text
      | AnyTypeInfoKind::SmallInt
      | AnyTypeInfoKind::Integer
      | AnyTypeInfoKind::BigInt
  ) || (allow_float && matches!(ty.kind(), AnyTypeInfoKind::Real | AnyTypeInfoKind::Double))
}

#[inline]
fn any_integer_compatible(ty: &AnyTypeInfo) -> bool {
  ty.kind().is_integer() || ty.kind() == AnyTypeInfoKind::Text
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R> Type<Any> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    <str as Type<Any>>::type_info()
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_decimal_compatible(ty, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R> Encode<'_, Any> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    encode_decimal_text::<I, F, R, Any>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, I, F, R> Decode<'r, Any> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = value.type_info().kind();
    match kind {
      AnyTypeInfoKind::Text => {
        let s = <&'r str as Decode<'r, Any>>::decode(value)?;
        decode_decimal_str::<I, F, R>(s, None)
          .map(|(dec, _, _)| dec)
          .map_err(box_err)
      }
      AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
        let v = <i64 as Decode<'r, Any>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v).map_err(box_err)
      }
      AnyTypeInfoKind::Real | AnyTypeInfoKind::Double => Err(box_err(DbDecodeError::LossyFloat)),
      _ => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R> Type<Any> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    <str as Type<Any>>::type_info()
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_decimal_compatible(ty, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R> Encode<'_, Any> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    encode_scaled_text::<I, F, R, Any>(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, I, F, R> Decode<'r, Any> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = value.type_info().kind();
    match kind {
      AnyTypeInfoKind::Text => {
        let s = <&'r str as Decode<'r, Any>>::decode(value)?;
        decode_scaled_str::<I, F, R>(s, None).map_err(box_err)
      }
      AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
        let v = <i64 as Decode<'r, Any>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(|dec| Self::new(dec, 0))
          .map_err(box_err)
      }
      AnyTypeInfoKind::Real | AnyTypeInfoKind::Double => Err(box_err(DbDecodeError::LossyFloat)),
      _ => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R, P> Type<Any> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    <str as Type<Any>>::type_info()
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_decimal_compatible(ty, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R, P> Encode<'_, Any> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, I, F, R, P> Decode<'r, Any> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = value.type_info().kind();
    match kind {
      AnyTypeInfoKind::Text => {
        let s = <&'r str as Decode<'r, Any>>::decode(value)?;
        decode_decimal_str::<I, F, R>(s, Some(P::MODE))
          .map(|(dec, _, _)| Self::new(dec))
          .map_err(box_err)
      }
      AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
        let v = <i64 as Decode<'r, Any>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(Self::new)
          .map_err(box_err)
      }
      AnyTypeInfoKind::Real | AnyTypeInfoKind::Double => {
        let v = <f64 as Decode<'r, Any>>::decode(value)?;
        round_from_f64_generic::<I, F, R>(v, P::MODE)
          .map(Self::new)
          .map_err(box_err)
      }
      _ => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R, P> Type<Any> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    <str as Type<Any>>::type_info()
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_decimal_compatible(ty, true)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<I, F, R, P> Encode<'_, Any> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    self.as_inner().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, I, F, R, P> Decode<'r, Any> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    let kind = value.type_info().kind();
    match kind {
      AnyTypeInfoKind::Text => {
        let s = <&'r str as Decode<'r, Any>>::decode(value)?;
        decode_scaled_str::<I, F, R>(s, Some(P::MODE))
          .map(Self::new)
          .map_err(box_err)
      }
      AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
        let v = <i64 as Decode<'r, Any>>::decode(value)?;
        decode_decimal_i64::<I, F, R>(v)
          .map(|dec| Self::new(Scaled::new(dec, 0)))
          .map_err(box_err)
      }
      AnyTypeInfoKind::Real | AnyTypeInfoKind::Double => {
        let v = <f64 as Decode<'r, Any>>::decode(value)?;
        round_from_f64_generic::<I, F, R>(v, P::MODE)
          .map(|dec| Self::new(Scaled::new(dec, Decimal::<I, F, R>::FRACTION as u16)))
          .map_err(box_err)
      }
      _ => Err(box_err(DbDecodeError::UnsupportedType)),
    }
  }
}

#[inline]
fn any_uint_type_info(bits: u32) -> AnyTypeInfo {
  if bits <= 15 {
    <i16 as Type<Any>>::type_info()
  } else if bits <= 31 {
    <i32 as Type<Any>>::type_info()
  } else if bits <= 63 {
    <i64 as Type<Any>>::type_info()
  } else {
    <str as Type<Any>>::type_info()
  }
}

#[inline]
fn any_int_type_info(bits: u32) -> AnyTypeInfo {
  if bits <= 16 {
    <i16 as Type<Any>>::type_info()
  } else if bits <= 32 {
    <i32 as Type<Any>>::type_info()
  } else if bits <= 64 {
    <i64 as Type<Any>>::type_info()
  } else {
    <str as Type<Any>>::type_info()
  }
}

#[inline]
fn decode_any_uint<'r, B, R>(
  value: AnyValueRef<'r>,
  reject_zero: bool,
) -> Result<Uint<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let kind = value.type_info().kind();
  match kind {
    AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
      let v = <i64 as Decode<'r, Any>>::decode(value)?;
      decode_uint_i64(v, reject_zero).map_err(box_err)
    }
    AnyTypeInfoKind::Text => {
      let s = <&'r str as Decode<'r, Any>>::decode(value)?;
      decode_uint_str(s, reject_zero).map_err(box_err)
    }
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_any_int<'r, B, R>(
  value: AnyValueRef<'r>,
  reject_zero: bool,
) -> Result<Int<B, R>, BoxDynError>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let kind = value.type_info().kind();
  match kind {
    AnyTypeInfoKind::SmallInt | AnyTypeInfoKind::Integer | AnyTypeInfoKind::BigInt => {
      let v = <i64 as Decode<'r, Any>>::decode(value)?;
      decode_int_i64(v, reject_zero).map_err(box_err)
    }
    AnyTypeInfoKind::Text => {
      let s = <&'r str as Decode<'r, Any>>::decode(value)?;
      decode_int_str(s, reject_zero).map_err(box_err)
    }
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Type<Any> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    any_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Encode<'_, Any> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 15 {
      (self.repr.word(0, Token::new()) as i16).encode_by_ref(buf)
    } else if bits <= 31 {
      (self.repr.word(0, Token::new()) as i32).encode_by_ref(buf)
    } else if bits <= 63 {
      (self.repr.word(0, Token::new()) as i64).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, Any>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R> Decode<'r, Any> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_any_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Type<Any> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    any_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Encode<'_, Any> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    let bits = B::U32;
    if bits <= 16 {
      (self.repr.word(0, Token::new()) as i16).encode_by_ref(buf)
    } else if bits <= 32 {
      (self.repr.word(0, Token::new()) as i32).encode_by_ref(buf)
    } else if bits <= 64 {
      (self.repr.word(0, Token::new()) as i64).encode_by_ref(buf)
    } else {
      encode_display_text::<Self, Any>(self, buf)
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R> Decode<'r, Any> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_any_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Type<Any> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    any_uint_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Encode<'_, Any> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R> Decode<'r, Any> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_any_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Type<Any> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn type_info() -> AnyTypeInfo {
    any_int_type_info(B::U32)
  }

  #[inline]
  fn compatible(ty: &AnyTypeInfo) -> bool {
    any_integer_compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<B, R> Encode<'_, Any> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn encode_by_ref(
    &self,
    buf: &mut <Any as Database>::ArgumentBuffer,
  ) -> Result<IsNull, BoxDynError> {
    self.integer().encode_by_ref(buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, B, R> Decode<'r, Any> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  #[inline]
  fn decode(value: AnyValueRef<'r>) -> Result<Self, BoxDynError> {
    decode_any_int::<B, R::Integer>(value, true).map(Self::known)
  }
}
