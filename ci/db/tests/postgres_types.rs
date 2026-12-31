//! karat's types on PostgreSQL, through the crate `postgres`, which reads and writes them by the
//! traits of `postgres-types`: what the server does with them through every driver, and what only
//! this driver does.
#![cfg(feature = "postgres-types")]

use core::fmt::Debug;

use karat::{
  Decimal, DynamicDecimal, GrowingDecimal, HalfEven, Int, Rounded, Scaled, Uint,
  aliases::{D18, f16, f128},
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  f80,
  traits::VariableScale,
  typenum::{U2, U8, U11, U18, U64, U76, U256, U4096},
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

#[test]
fn dynamic_decimal_round_trip_and_errors() {
  type D2 = DynamicDecimal<U2, i8>;
  type U18Dec = DynamicDecimal<U18, u64>;

  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE dyn_num \
       (id integer, v numeric, arr numeric[], fixed_col numeric(10, 2), \
        i integer, r real, d double precision, t text, y bytea)",
    )
    .unwrap();

  let p1234 = D18::from_parts(123_400, 4).unwrap();
  let z00 = D18::from_parts(0, 2).unwrap();
  let neg = D18::from_parts(-500, 4).unwrap();
  let k10000 = D18::from_parts(1_000_000, 2).unwrap();
  let list = vec![Some(p1234), None, Some(z00), Some(neg)];

  client
    .execute(
      "INSERT INTO dyn_num (id, v, arr, fixed_col) VALUES ($1, $2, $3, $4)",
      &[&1_i32, &p1234, &list, &p1234],
    )
    .unwrap();
  client
    .execute(
      "INSERT INTO dyn_num (id, v, arr, fixed_col) VALUES ($1, $2, $3, $4)",
      &[&2_i32, &z00, &Option::<Vec<Option<D18>>>::None, &z00],
    )
    .unwrap();
  client
    .execute(
      "INSERT INTO dyn_num (id, v, arr, fixed_col) VALUES ($1, $2, $3, $4)",
      &[&3_i32, &k10000, &vec![Some(k10000)], &k10000],
    )
    .unwrap();

  // Unscaled NUMERIC preserves exact coefficient and display scale (including trailing zeros).
  let v1: D18 = one(client, "SELECT v FROM dyn_num WHERE id = 1", &[]).unwrap();
  let v2: D18 = one(client, "SELECT v FROM dyn_num WHERE id = 2", &[]).unwrap();
  let v3: D18 = one(client, "SELECT v FROM dyn_num WHERE id = 3", &[]).unwrap();
  assert_eq!(v1.into_parts(), (123_400, 4));
  assert_eq!(v2.into_parts(), (0, 2));
  assert_eq!(v3.into_parts(), (1_000_000, 2));

  // Nullable NUMERIC[] preserves each element's exact pair and NULL entries.
  let arr1: Vec<Option<D18>> = one(client, "SELECT arr FROM dyn_num WHERE id = 1", &[]).unwrap();
  assert_eq!(arr1.len(), 4);
  assert_eq!(arr1[0].unwrap().into_parts(), (123_400, 4));
  assert_eq!(arr1[1], None);
  assert_eq!(arr1[2].unwrap().into_parts(), (0, 2));
  assert_eq!(arr1[3].unwrap().into_parts(), (-500, 4));

  // A column declared NUMERIC(10, 2) imposes scale 2 on the server.
  let f1: D18 = one(client, "SELECT fixed_col FROM dyn_num WHERE id = 1", &[]).unwrap();
  assert_eq!(f1.into_parts(), (1234, 2));

  // NULL into bare D18 yields driver WasNull; Option reads None.
  assert_unexpected_null(one::<D18>(client, "SELECT NULL::numeric", &[]));
  assert_eq!(
    one::<Option<D18>>(client, "SELECT NULL::numeric", &[]).unwrap(),
    None
  );

  // Type mismatches on read and write are refused with WrongType.
  for sql in [
    "SELECT 1::integer",
    "SELECT 1::bigint",
    "SELECT 1.5::real",
    "SELECT 1.5::double precision",
    "SELECT '12.3400'::text",
    "SELECT '\\x00'::bytea",
  ] {
    assert_type_refused::<D18>(client, sql);
  }
  for col in ["i", "r", "d", "t", "y"] {
    let sql = format!("INSERT INTO dyn_num ({col}) VALUES ($1)");
    assert_wrong_type(client.execute(&sql, &[&p1234]));
  }

  // Server values that fail codec checks surface DbError through DbError::find.
  assert_eq!(
    unread(one::<D18>(client, "SELECT 'NaN'::numeric", &[])),
    DbError::NotANumber
  );
  assert_eq!(
    unread(one::<D18>(client, "SELECT 'Infinity'::numeric", &[])),
    DbError::Infinity
  );
  assert_eq!(
    unread(one::<D18>(client, "SELECT '-Infinity'::numeric", &[])),
    DbError::Infinity
  );
  assert_eq!(
    unread(one::<D2>(client, "SELECT 100::numeric", &[])),
    DbError::OutOfRange
  );
  assert_eq!(
    unread(one::<U18Dec>(client, "SELECT -1.25::numeric", &[])),
    DbError::Negative
  );
  assert_eq!(
    unread(client.execute(
      "INSERT INTO dyn_num (v) VALUES ($1)",
      &[&D18::from_parts(1, -1).unwrap()],
    )),
    DbError::Scale
  );
  assert_eq!(
    unread(client.execute(
      "INSERT INTO dyn_num (v) VALUES ($1)",
      &[&D18::from_parts(1, 16_384).unwrap()],
    )),
    DbError::ScaleTooLarge
  );

  // Box-backed and GrowingDecimal round-trips, including > 308 digits and arrays.
  type DynBoxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type DynGrow = GrowingDecimal<U4096>;
  let boxed: DynBoxed = DynBoxed::parse("-12.3400").unwrap();
  let boxed_back: DynBoxed = one(client, "SELECT $1::numeric", &[&boxed]).unwrap();
  assert_eq!(boxed_back.to_string(), "-12.3400");
  assert_eq!(boxed_back.scale(), 4);

  let wide_text = format!("{}.{}", "9".repeat(350), "0".repeat(50));
  let wide = DynGrow::parse(&wide_text).unwrap();
  let wide_back: DynGrow = one(client, "SELECT $1::numeric", &[&wide]).unwrap();
  assert_eq!(wide_back.to_string(), wide_text);
  assert_eq!(wide_back.scale(), 50);

  let grow_list = vec![Some(wide.clone()), None, Some(DynGrow::parse("0.00").unwrap())];
  let grow_list_back: Vec<Option<DynGrow>> =
    one(client, "SELECT $1::numeric[]", &[&grow_list]).unwrap();
  assert_eq!(grow_list_back.len(), 3);
  assert_eq!(grow_list_back[0].as_ref().unwrap().to_string(), wide_text);
  assert_eq!(grow_list_back[1], None);
  assert_eq!(grow_list_back[2].as_ref().unwrap().to_string(), "0.00");

  assert_eq!(
    unread(one::<DynGrow>(
      client,
      "SELECT $1::numeric",
      &[&DynGrow::parse("1e3").unwrap()]
    )),
    DbError::Scale
  );
  assert_eq!(
    unread(one::<DynGrow>(
      client,
      "SELECT $1::numeric",
      &[&DynGrow::parse("1e-16384").unwrap()]
    )),
    DbError::ScaleTooLarge
  );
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
