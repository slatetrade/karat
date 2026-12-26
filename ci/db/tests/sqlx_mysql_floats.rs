//! karat's floats on MySQL and MariaDB, through `sqlx`: the rows of every server, and what these
//! two do.
#![cfg(feature = "sqlx-mysql")]

use karat::{
  aliases::{f16, f128},
  bf16,
  db::DbError,
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
};
use karat_db_tests::{
  Form,
  client::{
    assert_unexpected_null,
    mysql::{Bind, Client, Read, all, assert_type_refused, connect, insert, one, raw, refusal},
    unread,
  },
  mysql_code as code,
};
use sqlx::{Decode, Encode, MySql, Type};
use static_assertions::assert_not_impl_any;

#[path = "rows/floats.rs"]
mod rows;

/// Neither server has a value for them, so nothing is sent.
#[test]
fn nan_and_infinity_are_not_written() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (r FLOAT, d DOUBLE)")
    .unwrap();
  for column in ["x (r)", "x (d)"] {
    for (value, error) in [
      (f16::NAN, DbError::NotANumber),
      (f16::INFINITY, DbError::Infinity),
      (f16::NEG_INFINITY, DbError::Infinity),
    ] {
      assert_eq!(unread(insert(client, column, &value)), error, "{value}");
    }
  }
  let rows: i64 = one(client, "SELECT count(*) FROM x", &[]).unwrap();
  assert_eq!(rows, 0);
}

/// The server converts a float to the type of its column, in strict mode too.
#[test]
fn a_parameter_becomes_the_type_of_its_column() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (n DECIMAL(10, 4), i INT, s FLOAT(6, 2), u FLOAT UNSIGNED)",
    )
    .unwrap();
  // This `f16` is 0.10009765625.
  let tenth = f16::from_bits(0x2e68);
  for (value, column, stored) in [
    (tenth, "n", "0.1001"),
    (f16::of("1.5"), "i", "2"),
    (tenth, "s", "0.10"),
  ] {
    client.batch_execute("DELETE FROM x").unwrap();
    insert(client, &format!("x ({column})"), &value).unwrap();
    let text = format!("SELECT CAST({column} AS CHAR) FROM x");
    let text: String = one(client, &text, &[]).unwrap();
    assert_eq!(text, stored, "{value} in {column}");
  }
  let negative = insert(client, "x (u)", &f16::NEG_ONE);
  assert_eq!(refusal(negative), code::OUT_OF_RANGE);
}

/// In the text protocol a `FLOAT` has six digits, which are enough for these formats.
#[test]
fn six_digits_tell_the_values_apart() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (r FLOAT)")
    .unwrap();
  // Every number from zero to the largest has its bits in this order.
  macro_rules! check {
    ($($float:ident, every $step:literal;)+) => {$(
      for bits in (0..=$float::MAX.to_bits()).step_by($step) {
        let value = $float::from_bits(bits);
        client.batch_execute("DELETE FROM x").unwrap();
        insert(client, "x", &value).unwrap();
        let read: $float = raw(client, "SELECT r FROM x").unwrap();
        assert_eq!(read.to_bits(), bits, "{value}");
      }
    )+};
  }
  check! {
    f16, every 257;
    bf16, every 257;
    f8e4m3, every 3;
    f8e5m2, every 3;
    f6e2m3, every 1;
    f6e3m2, every 1;
    f4e2m1, every 1;
  }
}

/// An integer is no float here: the server has a type for each.
#[test]
fn a_column_of_another_type_is_no_float() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (b BIGINT, u BIGINT UNSIGNED, n DECIMAL(10, 4), t TEXT, y BLOB); \
       INSERT INTO x VALUES (1, 1, 1.5, '1.5', '1.5')",
    )
    .unwrap();
  for column in ["b", "u", "n", "t", "y"] {
    assert_type_refused::<f16>(client, &format!("SELECT {column} FROM x"));
  }
}

// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: Type<MySql>, Encode<'static, MySql>, Decode<'static, MySql>);
assert_not_impl_any!(f128: Type<MySql>, Encode<'static, MySql>, Decode<'static, MySql>);
