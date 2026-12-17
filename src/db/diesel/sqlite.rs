//! `diesel` SQLite (`Sqlite`) `ToSql` and `FromSql` implementations (zero `unsafe`).
//!
//! Note: SQLite columns declared with `NUMERIC` affinity coerce non-`i64` decimal strings to lossy
//! 64-bit `REAL` (`f64`) on insert. Declare SQLite DDL columns storing exact decimals or
//! `> 63`/`64`-bit integers with `TEXT` affinity (even when mapped to Diesel `Numeric`) so SQLite
//! preserves the bound text verbatim.

use core::fmt::{self, Write as _};

use ::diesel::{
  deserialize::{self, FromSql},
  serialize::{self, IsNull, Output, ToSql},
  sql_types::{BigInt, Binary, Double, Integer, Numeric, SmallInt, Text},
  sqlite::{Sqlite, SqliteType, SqliteValue},
};
use typenum::{B1, IsLessOrEqual, U15, U16, U31, U32, U63, U64};

use super::{
  alloc::{string::String, vec::Vec},
  box_err,
};
use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingMode, RoundingPolicy,
  Scaled, Storage, Uint, UintRepr,
  db::{
    decode_fixed_bits_slice,
    text::{
      DbDecodeError, decode_decimal_i64, decode_decimal_str, decode_int_i64, decode_int_str,
      decode_scaled_str, decode_uint_i64, decode_uint_str,
    },
  },
  decimal::round_from_f64_generic,
  integer::{Parts, byte_count},
  layout::Token,
};

#[inline]
fn format_display_string<T: fmt::Display>(value: &T) -> String {
  let mut s = String::new();
  let _ = write!(s, "{value}");
  s
}

#[inline]
fn format_scaled_string<I, F, R>(scaled: &Scaled<Decimal<I, F, R>>) -> String
where
  R: Storage,
  (I, F): Layout<R>,
{
  let prec = usize::from(scaled.scale());
  let mut s = String::new();
  let _ = write!(s, "{:.prec$}", scaled.value());
  s
}

#[inline]
fn encode_fixed_bytes_vec<B, R>(value: &FixedBytes<B, R>) -> Vec<u8>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  let bytes = FixedBytes::<B, R>::BYTES;
  if bytes == 0 {
    return Vec::new();
  }
  if let Some(slice) = value.repr.as_be_slice(B::U32, Token::new()) {
    return slice.to_vec();
  }
  let mut vec = Vec::new();
  vec.resize(bytes, 0);
  value.repr.write_be_bytes(&mut vec, Token::new());
  vec
}

#[inline]
fn decode_sqlite_decimal<I, F, R>(
  value: SqliteValue<'_, '_, '_>,
  mode: Option<RoundingMode>,
) -> deserialize::Result<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let kind = value.value_type();
  match kind {
    Some(SqliteType::Text) => {
      let s = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
      decode_decimal_str::<I, F, R>(&s, mode)
        .map(|(dec, _, _)| dec)
        .map_err(box_err)
    }
    Some(SqliteType::SmallInt | SqliteType::Integer | SqliteType::Long) => {
      let v = <i64 as FromSql<BigInt, Sqlite>>::from_sql(value)?;
      decode_decimal_i64::<I, F, R>(v).map_err(box_err)
    }
    Some(SqliteType::Float | SqliteType::Double) => match mode {
      Some(m) => {
        let v = <f64 as FromSql<Double, Sqlite>>::from_sql(value)?;
        round_from_f64_generic::<I, F, R>(v, m).map_err(box_err)
      }
      None => Err(box_err(DbDecodeError::LossyFloat)),
    },
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_sqlite_scaled<I, F, R>(
  value: SqliteValue<'_, '_, '_>,
  mode: Option<RoundingMode>,
) -> deserialize::Result<Scaled<Decimal<I, F, R>>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let kind = value.value_type();
  match kind {
    Some(SqliteType::Text) => {
      let s = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
      decode_scaled_str::<I, F, R>(&s, mode).map_err(box_err)
    }
    Some(SqliteType::SmallInt | SqliteType::Integer | SqliteType::Long) => {
      let v = <i64 as FromSql<BigInt, Sqlite>>::from_sql(value)?;
      decode_decimal_i64::<I, F, R>(v)
        .map(|dec| Scaled::new(dec, 0))
        .map_err(box_err)
    }
    Some(SqliteType::Float | SqliteType::Double) => match mode {
      Some(m) => {
        let v = <f64 as FromSql<Double, Sqlite>>::from_sql(value)?;
        round_from_f64_generic::<I, F, R>(v, m)
          .map(|dec| Scaled::new(dec, Decimal::<I, F, R>::FRACTION as u16))
          .map_err(box_err)
      }
      None => Err(box_err(DbDecodeError::LossyFloat)),
    },
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_sqlite_uint<B, R>(
  value: SqliteValue<'_, '_, '_>,
  reject_zero: bool,
) -> deserialize::Result<Uint<B, R>>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let kind = value.value_type();
  match kind {
    Some(SqliteType::SmallInt | SqliteType::Integer | SqliteType::Long) => {
      let v = <i64 as FromSql<BigInt, Sqlite>>::from_sql(value)?;
      decode_uint_i64(v, reject_zero).map_err(box_err)
    }
    Some(SqliteType::Text) => {
      let s = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
      decode_uint_str(&s, reject_zero).map_err(box_err)
    }
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

#[inline]
fn decode_sqlite_int<B, R>(
  value: SqliteValue<'_, '_, '_>,
  reject_zero: bool,
) -> deserialize::Result<Int<B, R>>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let kind = value.value_type();
  match kind {
    Some(SqliteType::SmallInt | SqliteType::Integer | SqliteType::Long) => {
      let v = <i64 as FromSql<BigInt, Sqlite>>::from_sql(value)?;
      decode_int_i64(v, reject_zero).map_err(box_err)
    }
    Some(SqliteType::Text) => {
      let s = <String as FromSql<Text, Sqlite>>::from_sql(value)?;
      decode_int_str(&s, reject_zero).map_err(box_err)
    }
    _ => Err(box_err(DbDecodeError::UnsupportedType)),
  }
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`Text` and `Numeric`)
// ============================================================================

macro_rules! impl_sqlite_decimal_types {
  ($($sql_ty:ty),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R> ToSql<$sql_ty, Sqlite> for Decimal<I, F, R>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_display_string(self));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R> FromSql<$sql_ty, Sqlite> for Decimal<I, F, R>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_decimal(value, None)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R> ToSql<$sql_ty, Sqlite> for Scaled<Decimal<I, F, R>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_scaled_string(self));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R> FromSql<$sql_ty, Sqlite> for Scaled<Decimal<I, F, R>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_scaled(value, None)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R, P> ToSql<$sql_ty, Sqlite> for Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        self.as_inner().to_sql(out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R, P> FromSql<$sql_ty, Sqlite> for Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      (I, F): Layout<R>,
      P: RoundingPolicy,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_decimal(value, Some(P::MODE)).map(Self::new)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R, P> ToSql<$sql_ty, Sqlite> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        self.as_inner().to_sql(out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<I, F, R, P> FromSql<$sql_ty, Sqlite> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      (I, F): Layout<R>,
      P: RoundingPolicy,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_scaled(value, Some(P::MODE)).map(Self::new)
      }
    }
  )+};
}

impl_sqlite_decimal_types!(Text, Numeric);

// ============================================================================
// `FixedBytes`, `FixedHash`, and `FixedBits` (`Binary`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> ToSql<Binary, Sqlite> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
    out.set_value(encode_fixed_bytes_vec(self));
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> FromSql<Binary, Sqlite> for FixedBytes<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
    let raw = <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value)?;
    Self::try_from_slice(&raw).map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> ToSql<Binary, Sqlite> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
    out.set_value(encode_fixed_bytes_vec(&self.bytes));
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> FromSql<Binary, Sqlite> for FixedHash<B, R>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  #[inline]
  fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
    let raw = <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value)?;
    FixedBytes::<B, R>::try_from_slice(&raw)
      .map(Self::from_fixed_bytes)
      .map_err(box_err)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> ToSql<Binary, Sqlite> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
    let bytes = byte_count(B::U32);
    let mut vec = Vec::new();
    if bytes > 0 {
      vec.resize(bytes, 0);
      self
        .as_uint()
        .repr
        .write_bytes(&mut vec, true, Token::new());
    }
    out.set_value(vec);
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
impl<B, R> FromSql<Binary, Sqlite> for FixedBits<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  #[inline]
  fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
    let raw = <Vec<u8> as FromSql<Binary, Sqlite>>::from_sql(value)?;
    decode_fixed_bits_slice(&raw).map_err(box_err)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` (`Text`, `Numeric`, `SmallInt`/`Integer`/`BigInt`)
// ============================================================================

macro_rules! impl_sqlite_int_text_types {
  ($($sql_ty:ty),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for Uint<B, R>
    where
      B: FitsBits<R>,
      R: UintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_display_string(self));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for Uint<B, R>
    where
      B: FitsBits<R>,
      R: UintRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_uint(value, false)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for Int<B, R>
    where
      B: FitsBits<R>,
      R: IntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_display_string(self));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for Int<B, R>
    where
      B: FitsBits<R>,
      R: IntRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_int(value, false)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_display_string(&*self.integer()));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_uint::<B, R::Integer>(value, true).map(Self::known)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(format_display_string(&*self.integer()));
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_int::<B, R::Integer>(value, true).map(Self::known)
      }
    }
  )+};
}

impl_sqlite_int_text_types!(Text, Numeric);

macro_rules! impl_sqlite_native_int_types {
  ($($sql_ty:ty, $u_bound:ty, $i_bound:ty, $bind_ty:ty);+ $(;)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for Uint<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$u_bound, Output = B1>,
      R: UintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.repr.word(0, Token::new()) as $bind_ty);
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for Uint<B, R>
    where
      B: FitsBits<R>,
      R: UintRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_uint(value, false)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for Int<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$i_bound, Output = B1>,
      R: IntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.repr.word(0, Token::new()) as $bind_ty);
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for Int<B, R>
    where
      B: FitsBits<R>,
      R: IntRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_int(value, false)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$u_bound, Output = B1>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.integer().repr.word(0, Token::new()) as $bind_ty);
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for NonZeroUint<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroUintRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_uint::<B, R::Integer>(value, true).map(Self::known)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> ToSql<$sql_ty, Sqlite> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$i_bound, Output = B1>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Sqlite>) -> serialize::Result {
        out.set_value(self.integer().repr.word(0, Token::new()) as $bind_ty);
        Ok(IsNull::No)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel-sqlite")))]
    impl<B, R> FromSql<$sql_ty, Sqlite> for NonZeroInt<B, R>
    where
      B: FitsBits<R::Integer>,
      R: NonZeroIntRepr,
    {
      #[inline]
      fn from_sql(value: SqliteValue<'_, '_, '_>) -> deserialize::Result<Self> {
        decode_sqlite_int::<B, R::Integer>(value, true).map(Self::known)
      }
    }
  )+};
}

impl_sqlite_native_int_types!(
  SmallInt, U15, U16, i32;
  Integer, U31, U32, i32;
  BigInt, U63, U64, i64;
);
