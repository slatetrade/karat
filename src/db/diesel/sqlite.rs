//! `diesel` on SQLite: a value has a type of its own, whatever its column is declared, and none is
//! a decimal.

extern crate alloc;

use core::str::FromStr;

use self::alloc::{string::ToString, vec};
use ::diesel::{
  deserialize,
  serialize::{self, IsNull, Output},
  sqlite::{Sqlite, SqliteType, SqliteValue},
};

use super::backend::{Parameter, SupportedBackend};
use crate::db::{
  DbError,
  number::{FromNumber, Number},
};

impl SupportedBackend for Sqlite {
  /// An integer has 64 bits there, and a float is an `f64`.
  fn read_number<T: FromNumber>(mut value: SqliteValue<'_, '_, '_>) -> deserialize::Result<T> {
    let number: Number<'_> = match value.value_type() {
      Some(SqliteType::Long) => value.read_long().into(),
      Some(SqliteType::Double) => value.read_double().into(),
      _ => return Err(DbError::UnexpectedType.into()),
    };
    Ok(T::from_number(number)?)
  }

  fn read_bytes<T>(
    mut value: SqliteValue<'_, '_, '_>,
    read: fn(&[u8]) -> Result<T, DbError>,
  ) -> deserialize::Result<T> {
    // Asked for bytes, SQLite makes some of a text and of a number.
    if value.value_type() != Some(SqliteType::Binary) {
      return Err(DbError::UnexpectedType.into());
    }
    Ok(read(value.read_blob())?)
  }

  fn read_text<T: FromStr<Err = DbError>>(
    mut value: SqliteValue<'_, '_, '_>,
  ) -> deserialize::Result<T> {
    if value.value_type() != Some(SqliteType::Text) {
      return Err(DbError::UnexpectedType.into());
    }
    Ok(value.read_text().parse::<T>()?)
  }

  /// The block is `diesel`'s from here on.
  fn write_bytes(
    len: usize,
    fill: impl FnOnce(&mut [u8]),
    out: &mut Output<'_, '_, Self>,
  ) -> serialize::Result {
    let mut bytes = vec![0u8; len];
    fill(&mut bytes);
    out.set_value(bytes);
    Ok(IsNull::No)
  }

  fn write(parameter: Parameter<'_>, out: &mut Output<'_, '_, Self>) -> serialize::Result {
    match parameter {
      Parameter::Text(text) => out.set_value(text.to_string()),
      // `diesel` binds a `SmallInt` as an `i32` too, and refuses every other type for one.
      Parameter::I16(native) => out.set_value(i32::from(native)),
      Parameter::I32(native) => out.set_value(native),
      Parameter::I64(native) => out.set_value(native),
    }
    Ok(IsNull::No)
  }
}
