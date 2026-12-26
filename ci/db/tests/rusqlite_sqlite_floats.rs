//! karat's floats on SQLite, through `rusqlite`, in a database in memory.
#![cfg(feature = "rusqlite")]

use std::rc::Rc;

use karat::{
  aliases::{f16, f128},
  db::DbError,
  f80,
};
use karat_db_tests::{
  Form,
  rusqlite_client::{
    Bind, Client, Read, all, assert_type_refused, assert_unexpected_null, connect, insert, one,
    unread,
  },
};
use rusqlite::{
  Result,
  functions::FunctionFlags,
  types::{FromSql, ToSql, Value},
  vtab::array,
};
use static_assertions::assert_not_impl_any;

#[path = "rows/floats.rs"]
mod rows;
#[path = "rows/sqlite_floats.rs"]
mod server;

/// What a function of the program returns is written as a parameter is. SQLite would make a `NULL`
/// of a NaN here too.
#[test]
fn a_function_reads_and_writes_floats() -> Result<()> {
  let client = &mut connect();
  let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
  client
    .connection
    .create_scalar_function("nearest", 1, flags, |context| context.get::<f16>(0))?;
  let read: f64 = one(client, "SELECT nearest(0.1)", &[])?;
  assert_eq!(read, 0.0999755859375);

  client
    .connection
    .create_scalar_function("not_a_number", 0, flags, |_| Ok(f16::NAN))?;
  let error = one::<Option<f16>>(client, "SELECT not_a_number()", &[]).unwrap_err();
  let reason = DbError::NotANumber.to_string();
  assert!(error.to_string().contains(&reason), "{error}");
  Ok(())
}

/// The program makes the values of an array itself, so nothing refuses a NaN there.
#[test]
fn an_array_holds_the_numbers_of_floats() -> Result<()> {
  let connection = connect().connection;
  array::load_module(&connection)?;
  let values = ["0.1", "2", "7"].map(|text| Value::Real(f16::of(text).into()));
  let values = Rc::new(Vec::from(values));
  let sql = "WITH x (a) AS (VALUES (0.0999755859375), (2), (3)) \
             SELECT count(*) FROM x WHERE a IN rarray(?)";
  let found: i64 = connection.query_row(sql, [values], |row| row.get(0))?;
  assert_eq!(found, 2);

  let values = Rc::new(vec![Value::Real(f16::NAN.into())]);
  let sql = "SELECT typeof(value) FROM rarray(?)";
  let kind: String = connection.query_row(sql, [values], |row| row.get(0))?;
  assert_eq!(kind, "null");
  Ok(())
}

// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: ToSql, FromSql);
assert_not_impl_any!(f128: ToSql, FromSql);
