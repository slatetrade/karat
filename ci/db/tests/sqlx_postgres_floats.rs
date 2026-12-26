//! karat's floats on PostgreSQL, through `sqlx`: the rows of every server and of this one, and what
//! only this driver does.
#![cfg(feature = "sqlx-postgres")]

use karat::{
  aliases::{f16, f128},
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  f80,
};
use karat_db_tests::{
  Form,
  client::{
    assert_unexpected_null,
    postgres::{Bind, Client, Read, all, assert_type_refused, connect, insert, one, raw, refusal},
    unread,
  },
  postgres_code as code,
};
use sqlx::{Decode, Encode, FromRow, Postgres, Type, postgres::PgHasArrayType};
use static_assertions::assert_not_impl_any;

#[path = "rows/floats.rs"]
mod rows;
#[path = "rows/postgres_floats.rs"]
mod server;

/// A row, with a float in a column of floats and one as its text.
#[derive(Debug, PartialEq, FromRow)]
struct Sample {
  weight: f16,
  #[sqlx(try_from = "CanonicalText<f128>")]
  exact: f128,
}

/// The `f16` 0.10009765625, whose text is `0.1001`.
fn tenth() -> f16 {
  f16::from_bits(0x2e68)
}

/// `sqlx` says that a float is a `real`, and the server converts it to the type of the column.
#[test]
fn a_parameter_becomes_the_type_of_its_column() {
  let client = &mut connect();
  let ty: String = one(client, "SELECT pg_typeof(?)::text", &[&tenth()]).unwrap();
  assert_eq!(ty, "real");
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (r real, d double precision, n numeric, i integer, t text, y bytea)",
    )
    .unwrap();
  for (value, column, stored) in [
    (tenth(), "r", "0.100097656"),
    (tenth(), "d", "0.10009765625"),
    // Six digits.
    (tenth(), "n", "0.100098"),
    // In the middle between two whole numbers the server takes the even one.
    (f16::of("2.5"), "i", "2"),
    (tenth(), "t", "0.100097656"),
  ] {
    client.batch_execute("DELETE FROM x").unwrap();
    insert(client, &format!("x ({column})"), &value).unwrap();
    let text: String = one(client, &format!("SELECT {column}::text FROM x"), &[]).unwrap();
    assert_eq!(text, stored, "{value} in {column}");
  }
  let bytes = insert(client, "x (y)", &tenth());
  assert_eq!(refusal(bytes), code::DATATYPE_MISMATCH);
  // The text that the server makes of a float is not karat's.
  let text = one::<CanonicalText<f16>>(client, "SELECT t FROM x", &[]);
  assert_eq!(unread(text), DbError::NotCanonical);
}

/// A kept statement has the types that its parameters had first, and `sqlx` does not compare them.
/// A float and an `integer` have four bytes each, so the server takes one for the other.
#[test]
fn a_kept_statement_takes_a_float_for_an_integer() {
  let mut client = connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (r real, d double precision)")
    .unwrap();
  let Client {
    connection,
    runtime,
  } = &mut client;
  let float = f16::of("1.5");
  let into_d = "INSERT INTO x (d) VALUES ($1)";
  let first = sqlx::query(into_d).bind(7_i32).execute(&mut *connection);
  runtime.block_on(first).unwrap();
  let second = sqlx::query(into_d).bind(float).execute(&mut *connection);
  runtime.block_on(second).unwrap();
  let into_r = "INSERT INTO x (r) VALUES ($1)";
  let first = sqlx::query(into_r).bind(float).execute(&mut *connection);
  runtime.block_on(first).unwrap();
  let second = sqlx::query(into_r).bind(1250_i32).execute(&mut *connection);
  runtime.block_on(second).unwrap();

  let floats = "SELECT d::text FROM x WHERE d IS NOT NULL ORDER BY x.d";
  let floats: Vec<String> = all(&mut client, floats, &[]).unwrap();
  assert_eq!(floats, ["7", "1069547520"]);
  let integers = "SELECT r::text FROM x WHERE r IS NOT NULL ORDER BY x.r";
  let integers: Vec<String> = all(&mut client, integers, &[]).unwrap();
  assert_eq!(integers, ["1.752e-42", "1.5"]);
}

/// In the text format, that of `raw_sql`.
#[test]
fn the_text_format_is_read() {
  let client = &mut connect();
  for (value, bits) in [
    ("0.10009765625::real", 0x2e68),
    ("1.0004882812509095::double precision", 0x3c01),
    ("'-0'::real", 0x8000),
    ("'NaN'::real", 0x7e00),
    ("'Infinity'::real", 0x7c00),
    ("'-Infinity'::double precision", 0xfc00),
  ] {
    let read: f16 = raw(client, &format!("SELECT {value}")).unwrap();
    assert_eq!(read.to_bits(), bits, "{value}");
  }
  let list: Vec<Option<f16>> = raw(client, "SELECT ARRAY[2.5, NULL]::real[]").unwrap();
  assert_eq!(list, [Some(f16::of("2.5")), None]);
  // An element of an array has the type that was asked for in the text format, a `real`: there a
  // `double precision` is read through an `f32`, and so rounded twice.
  let numbers = "SELECT ARRAY[1.0004882812509095]::double precision[]";
  let twice: Vec<f16> = raw(client, numbers).unwrap();
  assert_eq!(twice[0].to_bits(), 0x3c00);
  let once: Vec<f16> = one(client, numbers, &[]).unwrap();
  assert_eq!(once[0].to_bits(), 0x3c01);
}

#[test]
fn a_struct_holds_floats() {
  let Client {
    connection,
    runtime,
  } = &mut connect();
  let sample = "SELECT 2.5::real AS weight, '1e-1'::text AS exact";
  let sample = sqlx::query_as::<Postgres, Sample>(sample).fetch_one(&mut *connection);
  let sample = runtime.block_on(sample).unwrap();
  let expected = Sample {
    weight: f16::of("2.5"),
    exact: f128::of("0.1"),
  };
  assert_eq!(sample, expected);
}

// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: Type<Postgres>, Encode<'static, Postgres>, Decode<'static, Postgres>);
assert_not_impl_any!(f128: Type<Postgres>, Encode<'static, Postgres>, Decode<'static, Postgres>);
assert_not_impl_any!(f128: PgHasArrayType);
// SQL sorts a column of floats by itself, and a float has no coefficient.
assert_not_impl_any!(OrderedBytes<f16>: Type<Postgres>);
assert_not_impl_any!(Coefficient<f16>: Type<Postgres>);
