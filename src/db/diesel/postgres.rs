//! `diesel` on PostgreSQL: a value is what the OID says that comes with it, whatever the schema
//! calls the column, and a decimal is a binary `NUMERIC`.

// `Output` implements `std::io::Write`, and `diesel/postgres_backend` links the standard library,
// so every build of this module has it, whatever the features of this crate.
#[cfg(not(feature = "std"))]
extern crate std;

use core::{array::TryFromSliceError, str::FromStr};
use std::io::Write as _;

use ::diesel::{
  deserialize,
  pg::{Pg, PgValue},
  serialize::{self, IsNull, Output, ToSql},
  sql_types::Numeric,
};

use super::{
  backend::{HasNumeric, Parameter, SupportedBackend},
  buffer,
};
use crate::{
  Decimal, DynamicDecimal, FitsBits, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Scaled, Storage, Uint, UintRepr, VariableScale,
  db::{
    DbError,
    number::{FromNumber, Number},
    pg_numeric::dynamic::with_dynamic_wire,
    pg_wire::{PgNumeric, encode_decimal, encode_integer, encode_scaled, encode_signed},
  },
  integer::Parts,
  layout::Token,
};

/// The number in `raw`, in the binary format of the type `oid`.
///
/// An element of an array or of a range has its own OID, and not every version of `diesel` 2 hands
/// that one over: beside each type stand its array and its range. A whole array is no number by its
/// length.
pub(in crate::db) fn number(oid: u32, raw: &[u8]) -> Result<Number<'_>, DbError> {
  let malformed = |_: TryFromSliceError| DbError::Malformed;
  Ok(match oid {
    // `int2`, `int4` and `int8`.
    21 | 1005 => i64::from(i16::from_be_bytes(raw.try_into().map_err(malformed)?)).into(),
    23 | 1007 | 3904 => i64::from(i32::from_be_bytes(raw.try_into().map_err(malformed)?)).into(),
    20 | 1016 | 3926 => i64::from_be_bytes(raw.try_into().map_err(malformed)?).into(),
    // `numeric`.
    1700 | 1231 | 3906 => Number::Numeric(raw),
    // `float4` and `float8`.
    700 | 1021 => f32::from_be_bytes(raw.try_into().map_err(malformed)?).into(),
    701 | 1022 => f64::from_be_bytes(raw.try_into().map_err(malformed)?).into(),
    _ => return Err(DbError::UnexpectedType),
  })
}

/// Whether `oid` is `bytea`, or its array.
pub(in crate::db) const fn is_bytes(oid: u32) -> bool {
  matches!(oid, 17 | 1001)
}

/// Whether `oid` is `text` or `varchar`, or the array of one. A `char(n)` is none, since it pads
/// what it holds.
pub(in crate::db) const fn is_text(oid: u32) -> bool {
  matches!(oid, 25 | 1009 | 1043 | 1015)
}

impl SupportedBackend for Pg {
  fn read_number<T: FromNumber>(value: PgValue<'_>) -> deserialize::Result<T> {
    let number = number(value.get_oid().get(), value.as_bytes())?;
    Ok(T::from_number(number)?)
  }

  fn read_bytes<T>(
    value: PgValue<'_>,
    read: fn(&[u8]) -> Result<T, DbError>,
  ) -> deserialize::Result<T> {
    if !is_bytes(value.get_oid().get()) {
      return Err(DbError::UnexpectedType.into());
    }
    Ok(read(value.as_bytes())?)
  }

  fn read_text<T: FromStr<Err = DbError>>(value: PgValue<'_>) -> deserialize::Result<T> {
    if !is_text(value.get_oid().get()) {
      return Err(DbError::UnexpectedType.into());
    }
    let text = str::from_utf8(value.as_bytes()).map_err(|_| DbError::Malformed)?;
    Ok(text.parse::<T>()?)
  }

  fn write_bytes(
    len: usize,
    fill: impl FnOnce(&mut [u8]),
    out: &mut Output<'_, '_, Self>,
  ) -> serialize::Result {
    buffer::write_bytes(len, fill, out)
  }

  fn write(parameter: Parameter<'_>, out: &mut Output<'_, '_, Self>) -> serialize::Result {
    buffer::write(parameter, out)
  }
}

impl HasNumeric for Pg {}

/// Writes the wire form of `numeric`.
fn write_numeric(numeric: &PgNumeric<'_>, out: &mut Output<'_, '_, Pg>) -> serialize::Result {
  numeric.try_write_wire(|piece| out.write_all(piece))?;
  Ok(IsNull::No)
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> ToSql<Numeric, Pg> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes every fraction digit of the type.
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    encode_decimal(self, |numeric| write_numeric(numeric, out))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<I, F, R> ToSql<Numeric, Pg> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes the value with its scale. One above 16383 is [`DbError::ScaleTooLarge`].
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    encode_scaled(self, |numeric| write_numeric(numeric, out))?
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<D, R> ToSql<Numeric, Pg> for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Writes the value with its scale (`0..=16383`). A negative scale is [`DbError::Scale`], one
  /// above 16383 is [`DbError::ScaleTooLarge`], and more than 131,072 integral digits is
  /// [`DbError::OutOfRange`].
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    with_dynamic_wire(self, |numeric| write_numeric(numeric, out))?
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// An integer of more than 131072 digits is [`DbError::OutOfRange`].
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    let value = self.repr.inline(Token::new());
    encode_integer(value, B::U32, |numeric| write_numeric(numeric, out))?
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// An integer of more than 131072 digits is [`DbError::OutOfRange`].
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    let value = self.repr.inline(Token::new());
    encode_signed(value, B::U32, |numeric| write_numeric(numeric, out))?
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    <Uint<B, R::Integer> as ToSql<Numeric, Pg>>::to_sql(&self.integer(), &mut out.reborrow())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel-postgres")))]
impl<B, R> ToSql<Numeric, Pg> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
    <Int<B, R::Integer> as ToSql<Numeric, Pg>>::to_sql(&self.integer(), &mut out.reborrow())
  }
}
