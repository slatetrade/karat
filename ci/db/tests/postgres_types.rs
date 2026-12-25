//! karat's types on PostgreSQL, through the crate `postgres`, which reads and writes them by the
//! traits of `postgres-types`: what the server does with them through every driver, and what only
//! this driver does.
#![cfg(feature = "postgres-types")]

use core::fmt::Debug;

use karat::{
  Decimal, HalfEven, Rounded, Scaled, Uint,
  aliases::{f16, f128},
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  f80,
  typenum::{U8, U11, U64},
  u63,
};
use karat_db_tests::{Form, Price, Small, numbered, postgres_column, tables};
use postgres::{
  Client, Error, NoTls,
  types::{FromSqlOwned, ToSql, WasNull, WrongType},
};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/floats.rs"]
mod floats;
#[path = "rows/postgres_floats.rs"]
mod floats_of_the_server;
#[path = "rows/postgres.rs"]
mod rows;

type Parameters<'a> = &'a [&'a (dyn ToSql + Sync)];

/// A value that a statement binds.
trait Bind: ToSql + Sync {}

impl<T: ToSql + Sync> Bind for T {}

/// A type that the driver reads.
trait Read: FromSqlOwned {}

impl<T: FromSqlOwned> Read for T {}

/// A form of a decimal that the driver writes and reads.
trait Storable: Form + Bind + Read {}

impl<T: Form + Bind + Read> Storable for T {}

/// A session of its own on the server that `DATABASE_URL` names. Its temporary tables are its own.
fn connect() -> Client {
  let url = std::env::var("DATABASE_URL").expect("DATABASE_URL names the server");
  Client::connect(&url, NoTls).expect("the server answers")
}

/// Adds a row to a table of one column.
fn insert(client: &mut Client, table: &str, value: &(dyn ToSql + Sync)) -> Result<u64, Error> {
  client.execute(&format!("INSERT INTO {table} VALUES ($1)"), &[value])
}

/// The one value that `sql` gives.
fn one<T: Read>(client: &mut Client, sql: &str, parameters: Parameters<'_>) -> Result<T, Error> {
  client.query_one(&numbered(sql), parameters)?.try_get(0)
}

/// The rows of one column that `sql` gives.
fn all<T: Read>(
  client: &mut Client,
  sql: &str,
  parameters: Parameters<'_>,
) -> Result<Vec<T>, Error> {
  let rows = client.query(&numbered(sql), parameters)?;
  rows.iter().map(|row| row.try_get(0)).collect()
}

/// The code with which the server refused a statement.
#[track_caller]
fn refusal<T: Debug>(result: Result<T, Error>) -> String {
  let error = result.expect_err("the server refuses the statement");
  match error.code() {
    Some(code) => code.code().to_owned(),
    None => panic!("not an error of the server: {error:?}"),
  }
}

/// Asserts that the driver refused the type of a column or of a parameter.
#[track_caller]
fn assert_wrong_type<T: Debug>(result: Result<T, Error>) {
  let error = result.expect_err("the driver refuses the type");
  let source = error.into_source().expect("the error has a source");
  assert!(source.is::<WrongType>(), "{source:?}");
}

/// Why karat did not read what the server sent.
#[track_caller]
fn unread<T: Debug>(result: Result<T, Error>) -> DbError {
  let error = result.expect_err("karat refuses the value");
  match DbError::find(&error) {
    Some(found) => found,
    None => panic!("not an error of karat's: {error:?}"),
  }
}

/// Asserts that a `T` does not read the value of another type that `sql` gives.
#[track_caller]
fn assert_type_refused<T: Read + Debug>(client: &mut Client, sql: &str) {
  assert_wrong_type(one::<T>(client, sql, &[]));
}

/// Asserts that a `NULL` is the driver's own error.
#[track_caller]
fn assert_unexpected_null<T: Debug>(result: Result<T, Error>) {
  let error = result.expect_err("a NULL is no value");
  let source = error.into_source().expect("the error has a source");
  assert!(source.is::<WasNull>(), "{source:?}");
}

#[test]
fn a_parameter_of_another_type_is_refused() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (i integer, b bigint, r real, d double precision, n numeric, t text, y bytea)",
    )
    .unwrap();
  let mut check = |value: &(dyn ToSql + Sync), columns: &[&str]| {
    for column in columns {
      let sql = format!("INSERT INTO x ({column}) VALUES ($1)");
      assert_wrong_type(client.execute(&sql, &[value]));
    }
  };
  check(&Price::of("1.5"), &["i", "b", "r", "d", "t", "y"]);
  check(
    &Rounded::<Price, HalfEven>::of("1.5"),
    &["i", "b", "r", "d", "t", "y"],
  );
  check(&Uint::<U64>::MAX, &["i", "b", "r", "d", "t", "y"]);
  check(&f16::of("1.5"), &["i", "b", "n", "t", "y"]);
  check(
    &OrderedBytes::<Price>::of("1.5"),
    &["i", "b", "r", "d", "n", "t"],
  );
  check(
    &CanonicalText::<Small>::of("12"),
    &["i", "b", "r", "d", "n", "y"],
  );
  check(
    &Coefficient::<Small>::of("12"),
    &["i", "r", "d", "n", "t", "y"],
  );

  // An identifier of 63 bits is a `bigint`, and one of 64 bits is not.
  let id = "SELECT count(*) FROM x WHERE b = ?";
  assert_eq!(one::<i64>(client, id, &[&u63::MAX]).unwrap(), 0);
  assert_wrong_type(one::<i64>(client, id, &[&Uint::<U64>::MAX]));
}

/// Beside a `sum`, which is a `numeric`, the server asks for one, and a `Coefficient` is none.
#[test]
fn a_coefficient_beside_a_sum_needs_a_cast() {
  let client = &mut connect();
  client
    .batch_execute(&tables(postgres_column::coefficient))
    .unwrap();
  let hundred = Coefficient::<Small>::of("100");
  let above = "SELECT sum(a) > ? FROM t";
  assert_wrong_type(one::<Option<bool>>(client, above, &[&hundred]));
}

// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: ToSql);
assert_impl_all!(Longer: FromSqlOwned);
// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: ToSql, FromSqlOwned);
assert_not_impl_any!(f128: ToSql, FromSqlOwned);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: ToSql, FromSqlOwned);
assert_not_impl_any!(Coefficient<Uint<U64>>: ToSql, FromSqlOwned);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: ToSql, FromSqlOwned);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: ToSql, FromSqlOwned);
