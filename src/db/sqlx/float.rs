//! The floats of at most 16 bits, in every driver: the column of an `f32`, which holds each of
//! their values. The table at the end of this file says how the drivers differ.

#[cfg(feature = "sqlx-any")]
use ::sqlx::Any;
#[cfg(feature = "sqlx-mysql")]
use ::sqlx::MySql;
#[cfg(feature = "sqlx-postgres")]
use ::sqlx::Postgres;
#[cfg(feature = "sqlx-sqlite")]
use ::sqlx::Sqlite;
use ::sqlx::{Database, Decode, Encode, Type, ValueRef, encode::IsNull, error::BoxDynError};

#[cfg(feature = "sqlx-any")]
use super::any;
#[cfg(feature = "sqlx-mysql")]
use super::mysql;
#[cfg(feature = "sqlx-postgres")]
use super::postgres;
use super::refuse_null;
#[cfg(feature = "sqlx-sqlite")]
use super::sqlite;
use crate::{
  BinaryFloat, Float, FloatLayout, FloatRepr,
  db::{DbError, float::FitsReal, number::FromNumber},
};

/// Implements the three traits for the driver `$db`. Its module `$driver` has `number`, the reader
/// of a value, and in `$reads` the functions that know the types which a float reads. If one of the
/// methods `$is` is true of a value, the server has no place for it, and writing it is `$error`.
macro_rules! floats {
  (
    $db:ident, $feature:literal, $driver:ident: $($reads:ident)|+;
    $($is:ident => $error:ident),*
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<E, M, C, R> Type<$db> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R> + FitsReal,
      R: FloatRepr,
    {
      fn type_info() -> <$db as Database>::TypeInfo {
        <f32 as Type<$db>>::type_info()
      }

      fn compatible(ty: &<$db as Database>::TypeInfo) -> bool {
        $($driver::$reads(ty))||+
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<E, M, C, R> Encode<'_, $db> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R> + FitsReal,
      R: FloatRepr,
    {
      /// Writes the `f32` of the same value.
      fn encode_by_ref(
        &self,
        buf: &mut <$db as Database>::ArgumentBuffer,
      ) -> Result<IsNull, BoxDynError> {
        let value = BinaryFloat::to_f32(self);
        $(
          if value.$is() {
            return Err(DbError::$error.into());
          }
        )*
        <f32 as Encode<'_, $db>>::encode(value, buf)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<E, M, C, R> Decode<'_, $db> for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R> + FitsReal,
      R: FloatRepr,
    {
      /// Rounds the number of the column once. One beyond the range of the format is a
      /// [`DbError`].
      fn decode(value: <$db as Database>::ValueRef<'_>) -> Result<Self, BoxDynError> {
        refuse_null(&value)?;
        // `number` knows more types than a float reads.
        if !<Self as Type<$db>>::compatible(&value.type_info()) {
          return Err(DbError::UnexpectedType.into());
        }
        Ok(Self::from_number($driver::number(value)?)?)
      }
    }
  };
}

// - SQLite keeps a whole float as an integer in a column that is declared `NUMERIC`, and `Any` can
//   be SQLite. The integer is the same number, since a float has no unit to mistake.
// - SQLite, MySQL and MariaDB have `NULL` in place of a NaN, and the last two their largest `FLOAT`
//   in place of an infinity.
#[cfg(feature = "sqlx-any")]
floats! {
  Any, "sqlx-any", any: is_float | is_integer;
  is_nan => NotANumber, is_infinite => Infinity
}
#[cfg(feature = "sqlx-mysql")]
floats! {
  MySql, "sqlx-mysql", mysql: is_float;
  is_nan => NotANumber, is_infinite => Infinity
}
#[cfg(feature = "sqlx-postgres")]
floats! {
  Postgres, "sqlx-postgres", postgres: is_float;
}
#[cfg(feature = "sqlx-sqlite")]
floats! {
  Sqlite, "sqlx-sqlite", sqlite: is_float | is_integer;
  is_nan => NotANumber
}
