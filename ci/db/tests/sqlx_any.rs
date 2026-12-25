//! karat's types through `Any` of `sqlx`, on the server that `DATABASE_URL` names, or on SQLite.
#![cfg(feature = "sqlx-any")]

use karat::{
  Decimal, Down, FixedBits, H256, Int, NonZeroUint, Rounded, Scaled, Uint, Up, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{U8, U11, U12, U16, U32, U63, U64},
  u15, u31, u63, u256,
};
use karat_db_tests::{
  Cents, Form, Price, Small, ask,
  client::{
    any::{
      Client, assert_comes_back, assert_finds_and_sorts, assert_tells_apart, assert_type_refused,
      connect, insert, one, session,
    },
    any_url, assert_unexpected_null, unread,
  },
  mysql_column, postgres_code, postgres_column, sqlite_code, sqlite_column,
};
use sqlx::{Any, Decode, Encode, Type};
use static_assertions::{assert_impl_all, assert_not_impl_any};

/// What differs from server to server.
struct Server {
  /// A column for bytes, one for a text, and one for a float of 32 bits, where there is one.
  bytes: &'static str,
  text: &'static str,
  float: &'static str,
  /// The columns that the docs of `karat::db` ask for.
  ordered_bytes: fn(&str) -> String,
  canonical_text: fn(&str) -> String,
  coefficient: fn(&str) -> String,
  /// The code of the error for a value that is there already.
  duplicate: &'static str,
}

const POSTGRES: Server = Server {
  bytes: "bytea",
  text: "text",
  float: "real",
  ordered_bytes: postgres_column::ordered_bytes,
  canonical_text: postgres_column::canonical_text,
  coefficient: postgres_column::coefficient,
  duplicate: postgres_code::UNIQUE_VIOLATION,
};

const MYSQL: Server = Server {
  bytes: "VARBINARY(40)",
  text: "VARCHAR(40)",
  float: "FLOAT",
  ordered_bytes: mysql_column::ordered_bytes,
  canonical_text: mysql_column::canonical_text,
  coefficient: mysql_column::coefficient,
  duplicate: "23000",
};

const SQLITE: Server = Server {
  bytes: "BLOB",
  text: "",
  float: "REAL",
  ordered_bytes: sqlite_column::ordered_bytes,
  canonical_text: sqlite_column::canonical_text,
  coefficient: sqlite_column::coefficient,
  duplicate: sqlite_code::UNIQUE_VIOLATION,
};

fn server() -> Server {
  match any_url().split(':').next() {
    Some("postgres") => POSTGRES,
    Some("mysql") => MYSQL,
    _ => SQLITE,
  }
}

/// A session whose table `x` has a column of each kind, and one row, which holds `values`.
fn one_row(values: &str) -> Client {
  let Server {
    bytes, text, float, ..
  } = server();
  let mut client = connect();
  let table = format!(
    "CREATE TEMPORARY TABLE x (b BIGINT, f {float}, d DOUBLE PRECISION, t {text}, y {bytes}); \
     INSERT INTO x VALUES ({values})"
  );
  client.batch_execute(&table).unwrap();
  client
}

#[test]
fn integers_and_bytes_come_back() {
  let client = &mut connect();
  let server = server();
  assert_comes_back(client, "SMALLINT", u15::MAX);
  assert_comes_back(client, "SMALLINT", Int::<U16>::MIN);
  assert_comes_back(client, "INTEGER", u31::MAX);
  assert_comes_back(client, "INTEGER", Int::<U32>::MIN);
  assert_comes_back(client, "BIGINT", u63::MAX);
  assert_comes_back(client, "BIGINT", Int::<U64>::MIN);
  assert_comes_back(client, "BIGINT", NonZeroUint::<U63>::MIN);
  assert_comes_back(client, "BIGINT", Wrapping(u63::MAX));
  assert_comes_back(client, server.bytes, H256::repeat_byte(0xa5));
  let bits = FixedBits::from_uint(Uint::<U12>::MAX);
  assert_comes_back(client, server.bytes, bits);
  assert_comes_back(client, server.bytes, OrderedBytes(Price::MIN));
  assert_comes_back(client, server.bytes, OrderedBytes(u256::MAX));
  assert_comes_back(client, server.text, CanonicalText(Price::MIN));
}

/// A float of 32 bits is not made one of 64 first, which `Down` would make 0 here.
#[test]
fn rounded_reads_the_shortest_text_of_a_float() {
  let client = &mut one_row("NULL, 0.01, 0.01, NULL, NULL");
  for sql in ["SELECT f FROM x", "SELECT d FROM x"] {
    let read: Rounded<Cents, Down> = one(client, sql, &[]).unwrap();
    assert_eq!(read.text(), "0.01", "{sql}");
  }
}

#[test]
fn the_forms_work_as_on_their_server() {
  type Bytes = OrderedBytes<Price>;
  type Text = CanonicalText<Price>;
  type Units = Coefficient<Small>;

  let server = server();
  let client = &mut session::<Bytes>(server.ordered_bytes);
  assert_finds_and_sorts::<Bytes>(client, "FROM t");
  assert_tells_apart::<Bytes>(client, server.duplicate);

  let client = &mut session::<Text>(server.canonical_text);
  let equal: i64 = one(client, ask::EQUAL, &[&Text::of("10")]).unwrap();
  assert_eq!(equal, 1);
  assert_tells_apart::<Text>(client, server.duplicate);

  let client = &mut session::<Units>(server.coefficient);
  assert_finds_and_sorts::<Units>(client, "FROM t");
  insert(client, "b", &Units::of("1234567890.12345678")).unwrap();
  let step = Units::of("0.00000001");
  client.execute(ask::ADD, &[&step]).unwrap();
  let sum: Units = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(sum.text(), "1234567890.12345679");
  // A `sum` of integers is a decimal on a server that has them, and `Any` has none.
  let sum = one::<Units>(client, ask::SUM, &[]);
  if any_url().starts_with("sqlite") {
    assert_eq!(sum.unwrap().text(), "116.5");
  } else {
    let error = sum.expect_err("`Any` has no decimal").to_string();
    assert!(error.contains("Any driver"), "{error}");
  }
}

/// `sqlx` gives an unsigned integer the sign of its highest bit.
#[test]
fn unsigned_columns_of_mysql_lose_their_sign() {
  if !any_url().starts_with("mysql") {
    return;
  }
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (s SMALLINT UNSIGNED, i INT UNSIGNED, b BIGINT UNSIGNED); \
       INSERT INTO x VALUES (65535, 4294967295, 18446744073709551615)",
    )
    .unwrap();
  for sql in ["SELECT s FROM x", "SELECT i FROM x", "SELECT b FROM x"] {
    let read: Int<U64> = one(client, sql, &[]).unwrap();
    assert_eq!(read, Int::<U64>::new(-1), "{sql}");
    assert_eq!(
      unread(one::<u63>(client, sql, &[])),
      DbError::Negative,
      "{sql}"
    );
  }
}

#[test]
fn a_value_of_another_type_is_refused() {
  let bytes = if any_url().starts_with("postgres") {
    "'\\x312e35'"
  } else {
    "x'312e35'"
  };
  let client = &mut one_row(&format!("1250, 0.5, 1.5, '1.5', {bytes}"));
  macro_rules! check {
    ($($ty:ty: $($column:literal)+;)+) => {$($(
      assert_type_refused::<$ty>(client, concat!("SELECT ", $column, " FROM x"));
    )+)+};
  }
  check! {
    Int<U64>: "f" "d" "t" "y";
    Rounded<Price, Up>: "b" "t" "y";
    H256: "b" "t";
    OrderedBytes<Price>: "b" "d" "t";
    CanonicalText<Price>: "b" "d" "y";
    Coefficient<Small>: "f" "d" "t" "y";
  }
}

#[test]
fn a_null_is_none_or_an_error() {
  let client = &mut one_row("NULL, NULL, NULL, NULL, NULL");
  macro_rules! check {
    ($($ty:ty: $column:literal;)+) => {$(
      let sql = concat!("SELECT ", $column, " FROM x");
      assert_unexpected_null(one::<$ty>(client, sql, &[]));
      assert_eq!(one::<Option<$ty>>(client, sql, &[]).unwrap(), None);
    )+};
  }
  check! {
    Int<U64>: "b";
    Rounded<Price, Up>: "d";
    H256: "y";
    OrderedBytes<Price>: "y";
    CanonicalText<Price>: "t";
    Coefficient<Small>: "b";
  }
  for value in [None, Some(OrderedBytes::<Price>::of("1.5"))] {
    client.batch_execute("DELETE FROM x").unwrap();
    client
      .execute("INSERT INTO x (y) VALUES (?)", &[&value])
      .unwrap();
    let read: Option<OrderedBytes<Price>> = one(client, "SELECT y FROM x", &[]).unwrap();
    assert_eq!(read, value);
  }
}

// What SQLite has no type for, `Any` has none for.
assert_not_impl_any!(Price: Type<Any>, Encode<'static, Any>, Decode<'static, Any>);
assert_not_impl_any!(Scaled<Price>: Type<Any>);
assert_not_impl_any!(Rounded<Price, Up>: Encode<'static, Any>);
assert_impl_all!(Rounded<Price, Up>: Type<Any>, Decode<'static, Any>);
assert_not_impl_any!(Uint<U64>: Type<Any>, Encode<'static, Any>);
assert_not_impl_any!(u256: Type<Any>);
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: Encode<'static, Any>);
assert_impl_all!(Longer: Type<Any>, Decode<'static, Any>);
