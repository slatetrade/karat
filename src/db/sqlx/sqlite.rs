//! What a number is on SQLite: an `INTEGER` of 64 bits, or a `REAL`. The value has the type, and
//! not the column.

use ::sqlx::{
  Decode, Encode, Sqlite, Type, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  sqlite::{SqliteArgumentsBuffer, SqliteTypeInfo, SqliteValueRef},
};

use super::refuse_null;
use crate::db::{DbError, number::Number};

/// The type of an integer.
pub(super) fn integer(_: u32) -> SqliteTypeInfo {
  <i64 as Type<Sqlite>>::type_info()
}

/// The type of a float.
pub(super) fn float() -> SqliteTypeInfo {
  <f64 as Type<Sqlite>>::type_info()
}

pub(super) fn is_integer(ty: &SqliteTypeInfo) -> bool {
  <i64 as Type<Sqlite>>::compatible(ty)
}

pub(super) fn is_float(ty: &SqliteTypeInfo) -> bool {
  <f64 as Type<Sqlite>>::compatible(ty)
}

/// The number in `value`. The driver reads a `NULL` as 0, and gives it the type of its column, so
/// that comes first.
pub(super) fn number<'r>(value: SqliteValueRef<'r>) -> Result<Number<'r>, BoxDynError> {
  refuse_null(&value)?;
  let ty = value.type_info().into_owned();
  if is_integer(&ty) {
    Ok(<i64 as Decode<'r, Sqlite>>::decode(value)?.into())
  } else if is_float(&ty) {
    Ok(<f64 as Decode<'r, Sqlite>>::decode(value)?.into())
  } else {
    Err(DbError::UnexpectedType.into())
  }
}

/// Writes an integer.
pub(super) fn write(
  word: i64,
  _: u32,
  buf: &mut SqliteArgumentsBuffer,
) -> Result<IsNull, BoxDynError> {
  <i64 as Encode<'_, Sqlite>>::encode(word, buf)
}
