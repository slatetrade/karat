//! karat's floats through `Any` of `sqlx`, on the server that `DATABASE_URL` names, or on SQLite.
#![cfg(feature = "sqlx-any")]

use karat::{
  aliases::{f16, f128},
  db::DbError,
  f80,
};
use karat_db_tests::{
  Form,
  client::{
    any::{Bind, Client, Read, all, assert_type_refused, connect, insert, one},
    assert_unexpected_null, unread,
  },
};
use sqlx::{Any, Decode, Encode, Type};
use static_assertions::assert_not_impl_any;

#[path = "rows/floats.rs"]
mod rows;

/// The server may have no value for them, so nothing is sent.
#[test]
fn nan_and_infinity_are_not_written() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (r FLOAT4)")
    .unwrap();
  for (value, error) in [
    (f16::NAN, DbError::NotANumber),
    (f16::INFINITY, DbError::Infinity),
    (f16::NEG_INFINITY, DbError::Infinity),
  ] {
    assert_eq!(unread(insert(client, "x", &value)), error, "{value}");
  }
  let rows: i64 = one(client, "SELECT count(*) FROM x", &[]).unwrap();
  assert_eq!(rows, 0);
}

/// SQLite can hand over a whole float as an integer, so an integer is read here, on every server.
#[test]
fn an_integer_is_the_number_that_it_is() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (s SMALLINT, i INTEGER, b BIGINT, t VARCHAR(45)); \
       INSERT INTO x VALUES (-2, 2049, 65520, '1.5')",
    )
    .unwrap();
  for (column, text) in [("s", "-2"), ("i", "2048")] {
    let read: f16 = one(client, &format!("SELECT {column} FROM x"), &[]).unwrap();
    assert_eq!(read.text(), text);
  }
  let beyond = one::<f16>(client, "SELECT b FROM x", &[]);
  assert_eq!(unread(beyond), DbError::OutOfRange);
  assert_type_refused::<f16>(client, "SELECT t FROM x");
}

// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: Type<Any>, Encode<'static, Any>, Decode<'static, Any>);
assert_not_impl_any!(f128: Type<Any>, Encode<'static, Any>, Decode<'static, Any>);
