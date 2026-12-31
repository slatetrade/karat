//! `diesel` on MySQL and MariaDB: a value is what the code of its type says, in the byte order of
//! the machine, and a decimal is a text, to which the server gives the scale of its column.
//!
//! The code is that of the column wherever `diesel` hands a value over as it came. For some pairs
//! of a column and a schema the client library of the database converts it first, and then the code
//! is that of the schema.

use core::str::FromStr;

use ::diesel::{
  deserialize::{self, FromSql},
  mysql_like::{MysqlLikeBackend, MysqlType, MysqlValue},
  serialize::{self, Output, ToSql},
  sql_types::{BigInt, Integer, Numeric, SmallInt, TinyInt, Unsigned},
};
use typenum::{IsLessOrEqual, LeEq, U7, U8, U16, U30, U32, U64, U65, U215, U216};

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
    pg_numeric::dynamic::format_mysql_dynamic,
    sealed::{FitsIntegerColumn, FitsMysqlDecimal, FitsMysqlDynamic, FitsMysqlInteger},
  },
  integer::Parts,
  layout::{LayoutDigits, Token},
  width::{IntCore, UintCore},
};

/// MySQL or MariaDB, for the types that only these two have, and for their `DECIMAL`.
pub(super) trait MysqlLike: HasNumeric + MysqlLikeBackend {}

/// The number in `raw`, a value whose type has the code `code`.
pub(in crate::db) fn number(code: MysqlType, raw: &[u8]) -> Result<Number<'_>, DbError> {
  Ok(match code {
    MysqlType::Tiny => i64::from(i8::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::Short => i64::from(i16::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::Long => i64::from(i32::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::LongLong => i64::from_ne_bytes(leading(raw)?).into(),
    MysqlType::UnsignedTiny => u64::from(u8::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::UnsignedShort => u64::from(u16::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::UnsignedLong => u64::from(u32::from_ne_bytes(leading(raw)?)).into(),
    MysqlType::UnsignedLongLong => u64::from_ne_bytes(leading(raw)?).into(),
    MysqlType::Float => f32::from_ne_bytes(leading(raw)?).into(),
    MysqlType::Double => f64::from_ne_bytes(leading(raw)?).into(),
    MysqlType::Numeric => text(raw)?.into(),
    _ => return Err(DbError::UnexpectedType),
  })
}

/// The first `N` bytes of `raw`.
fn leading<const N: usize>(raw: &[u8]) -> Result<[u8; N], DbError> {
  raw.first_chunk().copied().ok_or(DbError::Malformed)
}

/// The text in `raw`.
fn text(raw: &[u8]) -> Result<&str, DbError> {
  str::from_utf8(raw).map_err(|_| DbError::Malformed)
}

/// Implements the traits of `backend` for both, written `feature: backend`. One impl for every
/// `MysqlLikeBackend` would overlap with those of the other backends (E0119).
macro_rules! backends {
  ($($feature:tt: $backend:ty;)+) => {$(
    #[cfg(feature = $feature)]
    impl SupportedBackend for $backend {
      fn read_number<T: FromNumber>(value: MysqlValue<'_>) -> deserialize::Result<T> {
        let number = number(value.value_type(), value.as_bytes())?;
        Ok(T::from_number(number)?)
      }

      /// A value that the client library hands over as `Binary` is a `String` to `diesel`, which
      /// leaves out the flag of bytes then, and through a schema that is every `VARBINARY` and
      /// every `BINARY` column. So bytes come under both codes, as a text does.
      fn read_bytes<T>(
        value: MysqlValue<'_>,
        read: fn(&[u8]) -> Result<T, DbError>,
      ) -> deserialize::Result<T> {
        if !matches!(value.value_type(), MysqlType::String | MysqlType::Blob) {
          return Err(DbError::UnexpectedType.into());
        }
        Ok(read(value.as_bytes())?)
      }

      /// A text with a binary collation is a `Blob` to `diesel`, as bytes are, and the docs of
      /// `CanonicalText` ask for such a column.
      fn read_text<T: FromStr<Err = DbError>>(value: MysqlValue<'_>) -> deserialize::Result<T> {
        if !matches!(value.value_type(), MysqlType::String | MysqlType::Blob) {
          return Err(DbError::UnexpectedType.into());
        }
        Ok(text(value.as_bytes())?.parse::<T>()?)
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

    #[cfg(feature = $feature)]
    impl HasNumeric for $backend {}

    #[cfg(feature = $feature)]
    impl MysqlLike for $backend {}
  )+};
}

backends! {
  "diesel-mariadb": ::diesel::mariadb::Mariadb;
  "diesel-mysql": ::diesel::mysql::Mysql;
}

/// Writes a native integer by `diesel`'s own impl for the column `ST`.
fn write_as<ST, DB: MysqlLike>(
  native: impl ToSql<ST, DB>,
  out: &mut Output<'_, '_, DB>,
) -> serialize::Result {
  native.to_sql(&mut out.reborrow())
}

integers! {
  MysqlLike;
  TinyInt: i8, write_as::<TinyInt, _>, U7, U8;
  Unsigned<TinyInt>: u8, write_as::<Unsigned<TinyInt>, _>, U8;
  Unsigned<SmallInt>: u16, write_as::<Unsigned<SmallInt>, _>, U16;
  Unsigned<Integer>: u32, write_as::<Unsigned<Integer>, _>, U32;
  Unsigned<BigInt>: u64, write_as::<Unsigned<BigInt>, _>, U64;
}

whole_numbers!(
  MysqlLike:
  TinyInt, Unsigned<TinyInt>, Unsigned<SmallInt>, Unsigned<Integer>, Unsigned<BigInt>
);

/// The digits of a layout, as a type.
type Digits<I, F, R> = <(I, F) as LayoutDigits<R>>::Digits;

/// Implements `ToSql` for the decimals that fit a `DECIMAL`, written `type: the decimal in it`. A
/// longer one does not compile.
macro_rules! decimals {
  ($($decimal:ty: $value:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))))]
    impl<I, F, R, DB> ToSql<Numeric, DB> for $decimal
    where
      DB: MysqlLike,
      R: Storage,
      (I, F): Layout<R>,
      F: IsLessOrEqual<U30>,
      LeEq<F, U30>: FitsMysqlDecimal,
      Digits<I, F, R>: IsLessOrEqual<U65>,
      LeEq<Digits<I, F, R>, U65>: FitsMysqlDecimal,
    {
      /// Writes the shortest text of the value, since a `DECIMAL` has the scale of its column.
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        DB::write(Parameter::Text($value(self)), out)
      }
    }
  )+};
}

decimals! {
  Decimal<I, F, R>: core::convert::identity;
  Scaled<Decimal<I, F, R>>: Self::value;
}

#[cfg_attr(
  docsrs,
  doc(cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql")))
)]
impl<D, R, DB> ToSql<Numeric, DB> for DynamicDecimal<D, R>
where
  DB: MysqlLike,
  Self: VariableScale,
  (D, R): FitsMysqlDynamic,
{
  /// Writes plain fixed-point `DECIMAL` text with no exponent, rejecting negative scales
  /// (`DbError::Scale`), scales above 30 (`DbError::ScaleTooLarge`), and coefficients above 65
  /// digits (`DbError::OutOfRange`).
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
    let mut text = [0_u8; 68];
    let s = format_mysql_dynamic(self, &mut text)?;
    DB::write(Parameter::Text(&s), out)
  }
}

/// Implements `ToSql` for the integers that fit a `DECIMAL`, those of at most `$most` bits.
macro_rules! whole_decimals {
  ($($integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident, $most:ty;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))))]
    impl<B, R, DB> ToSql<Numeric, DB> for $integer<B, R>
    where
      DB: MysqlLike,
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsMysqlInteger,
      R: $repr,
    {
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        DB::write(Parameter::Text(self), out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))))]
    impl<B, R, DB> ToSql<Numeric, DB> for $nonzero<B, R>
    where
      DB: MysqlLike,
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsMysqlInteger,
      R: $nonzero_repr,
    {
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        DB::write(Parameter::Text(self), out)
      }
    }
  )+};
}

whole_decimals! {
  Uint: UintRepr, NonZeroUint: NonZeroUintRepr, U215;
  // The smallest value of 216 bits is that of 215 bits and a sign.
  Int: IntRepr, NonZeroInt: NonZeroIntRepr, U216;
}
