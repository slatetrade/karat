//! karat's types on PostgreSQL, through the crate `postgres`, which reads and writes them by the
//! traits of `postgres-types`.
#![cfg(feature = "postgres-types")]

use core::fmt::Debug;

use karat::{
  Ceiling, Decimal, Down, Floor, H256, HalfDown, HalfEven, HalfUp, Int, NonZeroUint, Rounded,
  RoundingPolicy, Scaled, Uint, Up, Up05,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{U8, U10, U11, U63, U64, U128},
  u15, u31, u63, u256,
};
use karat_db_tests::{
  ASCENDING, BY_CHARACTERS, Cents, Fine, Form, ORDERS, Price, Small, VALUES, ask, numbered,
  postgres_column, tables,
};
use postgres::{
  Client, Error, NoTls,
  error::SqlState,
  types::{FromSqlOwned, ToSql, WasNull, WrongType},
};
use static_assertions::{assert_impl_all, assert_not_impl_any};

type Parameters<'a> = &'a [&'a (dyn ToSql + Sync)];

/// A session of its own on the server that `DATABASE_URL` names. Its temporary tables are its own.
fn connect() -> Client {
  let url = std::env::var("DATABASE_URL").expect("DATABASE_URL names the server");
  Client::connect(&url, NoTls).expect("the server answers")
}

/// A session whose tables `t`, `o` and `b` have the columns that `column` declares, with every value
/// in the form `T`.
fn session<T: Form + ToSql + Sync>(column: impl Fn(&str) -> String) -> Client {
  let mut client = connect();
  client.batch_execute(&tables(column)).expect("the tables");
  for value in VALUES {
    insert(&mut client, "t", &T::of(value)).expect("a row of t");
  }
  for (price, qty) in ORDERS {
    client
      .execute(
        "INSERT INTO o VALUES ($1, $2)",
        &[&T::of(price), &T::of(qty)],
      )
      .expect("a row of o");
  }
  client
}

/// Adds a row to a table of one column.
fn insert(client: &mut Client, table: &str, value: &(dyn ToSql + Sync)) -> Result<u64, Error> {
  client.execute(&format!("INSERT INTO {table} VALUES ($1)"), &[value])
}

/// The one value that `sql` gives.
fn one<T: FromSqlOwned>(
  client: &mut Client,
  sql: &str,
  parameters: Parameters<'_>,
) -> Result<T, Error> {
  client.query_one(&numbered(sql), parameters)?.try_get(0)
}

/// The rows of one column that `sql` gives.
fn all<T: FromSqlOwned>(
  client: &mut Client,
  sql: &str,
  parameters: Parameters<'_>,
) -> Result<Vec<T>, Error> {
  let rows = client.query(&numbered(sql), parameters)?;
  rows.iter().map(|row| row.try_get(0)).collect()
}

/// The decimals of `values` as texts.
fn texts<T: Form>(values: &[T]) -> Vec<String> {
  values.iter().map(Form::text).collect()
}

/// The code with which the server refused a statement.
#[track_caller]
fn refusal<T: Debug>(result: Result<T, Error>) -> SqlState {
  let error = result.expect_err("the server refuses the statement");
  match error.code() {
    Some(code) => code.clone(),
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

/// Asserts that a value is found by `=`, and that `<` and `ORDER BY` follow the numbers, with an
/// index too.
#[track_caller]
fn assert_finds_and_sorts<T>(client: &mut Client)
where
  T: Form + ToSql + FromSqlOwned + Sync + Debug,
{
  for index in [
    "SELECT 1",
    "CREATE INDEX ON t (a); SET enable_seqscan = off",
  ] {
    client.batch_execute(index).unwrap();
    let equal: i64 = one(client, ask::EQUAL, &[&T::of("10")]).unwrap();
    assert_eq!(equal, 1);
    let above: Vec<T> = all(client, ask::ABOVE, &[&T::of("9")]).unwrap();
    assert_eq!(texts(&above), ["10", "100"]);
    let order: Vec<T> = all(client, ask::ORDER, &[]).unwrap();
    assert_eq!(texts(&order), ASCENDING);
    let between = "SELECT count(*) FROM t WHERE a BETWEEN ? AND ?";
    let between: i64 = one(client, between, &[&T::of("0"), &T::of("10")]).unwrap();
    assert_eq!(between, 3);
  }
  let plan: Vec<String> = all(client, &format!("EXPLAIN {}", ask::ORDER), &[]).unwrap();
  assert!(plan.join("\n").contains("Index"), "{plan:?}");
  client.batch_execute("SET enable_seqscan = on").unwrap();
}

/// Asserts that equal values are one value for the server, and different ones two.
#[track_caller]
fn assert_tells_apart<T>(client: &mut Client)
where
  T: Form + ToSql + FromSqlOwned + Sync + Debug,
{
  insert(client, "t", &T::of("2.50")).unwrap();
  let two: Parameters<'_> = &[&T::of("2.5"), &T::of("9")];
  let questions: [(&str, Parameters<'_>, i64); 6] = [
    ("SELECT count(a) FROM t", &[], 6),
    ("SELECT count(DISTINCT a) FROM t", &[], 5),
    (
      "SELECT count(*) FROM (SELECT a FROM t GROUP BY a) AS g",
      &[],
      5,
    ),
    ("SELECT count(*) FROM t WHERE a IN (?, ?)", two, 3),
    ("SELECT count(*) FROM t WHERE a <> ?", &two[..1], 4),
    ("SELECT count(*) FROM t JOIN o ON t.a = o.price", &[], 2),
  ];
  for (sql, parameters, count) in questions {
    assert_eq!(one::<i64>(client, sql, parameters).unwrap(), count, "{sql}");
  }
  let unique = client.batch_execute("CREATE UNIQUE INDEX ON t (a)");
  assert_eq!(refusal(unique), SqlState::UNIQUE_VIOLATION);
}

/// Asserts that a value written into a column of the type `column` comes back.
#[track_caller]
fn assert_comes_back<T>(client: &mut Client, column: &str, value: T)
where
  T: ToSql + FromSqlOwned + Sync + PartialEq + Debug,
{
  let table = format!("DROP TABLE IF EXISTS x; CREATE TEMPORARY TABLE x (a {column} NOT NULL)");
  client.batch_execute(&table).unwrap();
  insert(client, "x", &value).unwrap();
  assert_eq!(one::<T>(client, "SELECT a FROM x", &[]).unwrap(), value);
}

#[test]
fn a_numeric_column_computes_with_decimals() {
  let client = &mut session::<Price>(|name| format!("{name} numeric(20, 8) NOT NULL"));
  assert_finds_and_sorts::<Price>(client);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5"), (ask::SUM, "116.5")] {
    assert_eq!(one::<Price>(client, sql, &[]).unwrap().text(), answer);
  }
  let product: i64 = one(client, ask::PRODUCT, &[&Price::of("10")]).unwrap();
  assert_eq!(product, 3);
  assert_tells_apart::<Price>(client);

  // More digits than a float has.
  client
    .batch_execute("DROP TABLE b; CREATE TEMPORARY TABLE b (a numeric(20, 2) NOT NULL)")
    .unwrap();
  insert(client, "b", &Cents::of("12345678901234567.89")).unwrap();
  client
    .execute(&numbered(ask::ADD), &[&Cents::of("0.01")])
    .unwrap();
  let sum: Cents = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(sum.text(), "12345678901234567.9");
}

#[test]
fn an_integer_column_computes_with_integers() {
  type Id = Int<U64>;

  let client = &mut connect();
  client
    .batch_execute(&tables(|name| format!("{name} bigint NOT NULL")))
    .unwrap();
  for value in [9, 10, 100, -5, 2] {
    insert(client, "t", &Id::new(value)).unwrap();
  }
  for (price, qty) in [(2, 4), (3, 4), (1, 1), (1_000_000, 3), (2, 2)] {
    client
      .execute(
        "INSERT INTO o VALUES ($1, $2)",
        &[&Id::new(price), &Id::new(qty)],
      )
      .unwrap();
  }
  let equal: i64 = one(client, ask::EQUAL, &[&Id::new(10)]).unwrap();
  assert_eq!(equal, 1);
  let above: Vec<Id> = all(client, ask::ABOVE, &[&Id::new(9)]).unwrap();
  assert_eq!(above, [10, 100].map(Id::new));
  let order: Vec<Id> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(order, [-5, 2, 9, 10, 100].map(Id::new));
  for (sql, answer) in [(ask::MAX, 100), (ask::MIN, -5), (ask::SUM, 116)] {
    assert_eq!(
      one::<Id>(client, sql, &[]).unwrap(),
      Id::new(answer),
      "{sql}"
    );
  }
  let product: i64 = one(client, ask::PRODUCT, &[&Id::new(10)]).unwrap();
  assert_eq!(product, 3);

  // The sum of a `bigint` is a `numeric`, past the range of the column too.
  insert(client, "b", &Id::MAX).unwrap();
  insert(client, "b", &Id::MAX).unwrap();
  let sum = "SELECT sum(a) FROM b";
  let wide: Int<U128> = one(client, sum, &[]).unwrap();
  assert_eq!(wide, Int::<U128>::new(2 * i128::from(i64::MAX)));
  assert_eq!(unread(one::<Id>(client, sum, &[])), DbError::OutOfRange);
}

#[test]
fn values_come_back_from_the_column_of_their_type() {
  let client = &mut connect();
  for value in [
    Fine::MIN,
    Fine::MAX,
    Fine::ZERO,
    Fine::of("1.000000000000000001"),
  ] {
    assert_comes_back(client, "numeric(38, 18)", value);
  }
  assert_comes_back(client, "numeric", Rounded::<Price, HalfEven>::of("1.5"));
  assert_comes_back(client, "smallint", u15::MAX);
  assert_comes_back(client, "integer", u31::MAX);
  assert_comes_back(client, "bigint", u63::MAX);
  assert_comes_back(client, "bigint", Int::<U64>::MIN);
  assert_comes_back(client, "numeric(20, 0)", Uint::<U64>::MAX);
  assert_comes_back(client, "numeric(78, 0)", u256::MAX);
  assert_comes_back(client, "bigint", NonZeroUint::<U63>::MIN);
  assert_comes_back(client, "bytea", H256::repeat_byte(0xa5));

  // A `Scaled` keeps the zeros of its text in a column without a scale.
  let shown: Scaled<Price> = "1.500".parse().unwrap();
  assert_comes_back(client, "numeric", shown);
  let shown: Scaled<Price> = one(client, "SELECT a FROM x", &[]).unwrap();
  assert_eq!(shown.to_string(), "1.500");

  // A filter compares every digit.
  let balance = "SELECT count(*) FROM (VALUES (1234.567890123456789013)) AS x (a) WHERE a = ?";
  for (text, count) in [
    ("1234.567890123456789012", 0),
    ("1234.567890123456789013", 1),
  ] {
    let found: i64 = one(client, balance, &[&Fine::of(text)]).unwrap();
    assert_eq!(found, count, "{text}");
  }
}

#[test]
fn a_numeric_column_rounds_to_its_scale() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (a numeric(10, 2)); CREATE TEMPORARY TABLE y (a numeric(4, 2))",
    )
    .unwrap();
  insert(client, "x", &Price::of("1.005")).unwrap();
  insert(client, "x", &Price::of("-1.005")).unwrap();
  let stored: Vec<Price> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(texts(&stored), ["-1.01", "1.01"]);

  let beyond = insert(client, "y", &Price::of("100"));
  assert_eq!(refusal(beyond), SqlState::NUMERIC_VALUE_OUT_OF_RANGE);
}

#[test]
fn a_quotient_is_rounded_by_the_server() {
  let client = &mut connect();
  let third = "SELECT 10::numeric / 3";
  assert_eq!(unread(one::<Small>(client, third, &[])), DbError::Inexact);
  let rounded: Rounded<Small, HalfEven> = one(client, third, &[]).unwrap();
  assert_eq!(rounded.text(), "3.33333333");
  let fine: Fine = one(client, third, &[]).unwrap();
  assert_eq!(fine.text(), "3.3333333333333333");
  let mean = "SELECT avg(a) FROM (VALUES (10::numeric), (0), (0)) AS x (a)";
  let mean: Fine = one(client, mean, &[]).unwrap();
  assert_eq!(mean.text(), "3.3333333333333333");

  // `/` on `numeric` is no integer division.
  let half = "SELECT 7::numeric / 2";
  assert_eq!(unread(one::<u256>(client, half, &[])), DbError::Inexact);
}

#[test]
fn special_values_are_refused() {
  let client = &mut connect();
  for (sql, error) in [
    ("SELECT 'NaN'::numeric", DbError::NotANumber),
    ("SELECT 'Infinity'::numeric", DbError::Infinity),
    ("SELECT '-Infinity'::numeric", DbError::Infinity),
  ] {
    assert_eq!(unread(one::<Price>(client, sql, &[])), error);
    assert_eq!(unread(one::<Scaled<Price>>(client, sql, &[])), error);
    assert_eq!(unread(one::<Rounded<Price, Up>>(client, sql, &[])), error);
    assert_eq!(unread(one::<u256>(client, sql, &[])), error);
    assert_eq!(unread(one::<Coefficient<Small>>(client, sql, &[])), error);
  }
  for (sql, error) in [
    ("SELECT 'NaN'::double precision", DbError::NotANumber),
    ("SELECT 'Infinity'::real", DbError::Infinity),
  ] {
    assert_eq!(unread(one::<Rounded<Price, Up>>(client, sql, &[])), error);
  }
  let zero = "SELECT 0::bigint";
  assert_eq!(
    unread(one::<NonZeroUint<U63>>(client, zero, &[])),
    DbError::Zero
  );
}

#[test]
fn rounded_reads_the_shortest_text_of_a_float() {
  fn check<P: RoundingPolicy>(client: &mut Client) {
    for sql in ["SELECT 0.01::real", "SELECT 0.01::double precision"] {
      let read: Rounded<Cents, P> = one(client, sql, &[]).unwrap();
      assert_eq!(read.text(), "0.01", "{sql}, {:?}", P::MODE);
    }
  }
  let client = &mut connect();
  check::<Up>(client);
  check::<Down>(client);
  check::<Ceiling>(client);
  check::<Floor>(client);
  check::<HalfUp>(client);
  check::<HalfDown>(client);
  check::<HalfEven>(client);
  check::<Up05>(client);
}

#[test]
fn ordered_bytes_sort_and_are_never_added() {
  type Bytes = OrderedBytes<Price>;

  let client = &mut session::<Bytes>(postgres_column::ordered_bytes);
  assert_finds_and_sorts::<Bytes>(client);
  // `max` and `min` over `bytea` come with version 18.
  let version = "SELECT current_setting('server_version_num')::integer";
  let version: i32 = one(client, version, &[]).unwrap();
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5")] {
    let limit = one::<Bytes>(client, sql, &[]);
    if version >= 180_000 {
      assert_eq!(limit.unwrap().text(), answer);
    } else {
      assert_eq!(refusal(limit), SqlState::UNDEFINED_FUNCTION);
    }
  }
  let largest = "SELECT a FROM t ORDER BY a DESC LIMIT 1";
  assert_eq!(one::<Bytes>(client, largest, &[]).unwrap().text(), "100");
  assert_is_never_a_number::<Bytes>(client);

  // The bytes of a number of another type compare as another number: one row is at most 1.
  let at_most = "SELECT count(*) FROM t WHERE a <= ?";
  let scale = OrderedBytes::<Decimal<U10, U10>>::of("1");
  let digits = OrderedBytes::<Small>::of("1");
  let ones: [(&(dyn ToSql + Sync), i64); 3] = [(&Bytes::of("1"), 1), (&scale, 5), (&digits, 5)];
  for (parameter, count) in ones {
    let found: i64 = one(client, at_most, &[parameter]).unwrap();
    assert_eq!(found, count, "{parameter:?}");
  }
  assert_tells_apart::<Bytes>(client);
}

/// Asserts that the server refuses to compute with the column of the form `T`, or to compare it with
/// a number.
#[track_caller]
fn assert_is_never_a_number<T: Form + ToSql + Sync>(client: &mut Client) {
  let sum = one::<Price>(client, ask::SUM, &[]);
  assert_eq!(refusal(sum), SqlState::UNDEFINED_FUNCTION);
  let mean = one::<Price>(client, "SELECT avg(a) FROM t", &[]);
  assert_eq!(refusal(mean), SqlState::UNDEFINED_FUNCTION);
  let product = one::<i64>(client, ask::PRODUCT, &[&T::of("10")]);
  assert_eq!(refusal(product), SqlState::UNDEFINED_FUNCTION);
  let added = client.execute(&numbered(ask::ADD), &[&T::of("0.01")]);
  assert_eq!(refusal(added), SqlState::UNDEFINED_FUNCTION);
  let typed = one::<i64>(client, "SELECT count(*) FROM t WHERE a > 5", &[]);
  assert_eq!(refusal(typed), SqlState::UNDEFINED_FUNCTION);
}

#[test]
fn canonical_texts_are_found_and_sort_by_their_characters() {
  type Text = CanonicalText<Price>;

  let client = &mut session::<Text>(postgres_column::canonical_text);
  let equal: i64 = one(client, ask::EQUAL, &[&Text::of("10")]).unwrap();
  assert_eq!(equal, 1);
  assert_is_never_a_number::<Text>(client);
  assert_tells_apart::<Text>(client);

  // The order is that of the collation, in this one byte by byte.
  let client = &mut session::<Text>(|name| format!("{name} text COLLATE \"C\" NOT NULL"));
  // 10 and 100 are above 9, and no text is.
  let above: Vec<Text> = all(client, ask::ABOVE, &[&Text::of("9")]).unwrap();
  assert!(above.is_empty(), "{above:?}");
  let order: Vec<Text> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(texts(&order), BY_CHARACTERS);
  for (sql, answer) in [(ask::MAX, "9"), (ask::MIN, "-5")] {
    assert_eq!(one::<Text>(client, sql, &[]).unwrap().text(), answer);
  }

  // Written by another program.
  for (text, error) in [
    ("1.50", DbError::NotCanonical),
    ("1,5", DbError::Malformed),
    ("1.000000001", DbError::Inexact),
  ] {
    let sql = format!("SELECT '{text}'::text");
    assert_eq!(unread(one::<Text>(client, &sql, &[])), error, "{text}");
  }
  let short: Text = one(client, "SELECT '1.5'::varchar(3)", &[]).unwrap();
  assert_eq!(short.text(), "1.5");
}

#[test]
fn the_stored_forms_are_the_documented_ones() {
  let client = &mut session::<OrderedBytes<Price>>(postgres_column::ordered_bytes);
  let stored: Vec<String> = all(client, "SELECT encode(a, 'hex') FROM t ORDER BY a", &[]).unwrap();
  assert_eq!(
    stored,
    [
      "00087fffffffffe2329b00",
      "000880000000000ee6b280",
      "0008800000000035a4e900",
      "000880000000003b9aca00",
      "00088000000002540be400",
    ]
  );
  let one_by_hand = "INSERT INTO b VALUES ('\\x0008800000000005F5E100')";
  client.batch_execute(one_by_hand).unwrap();
  let read: OrderedBytes<Price> = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(read.text(), "1");

  let client = &mut session::<CanonicalText<Price>>(postgres_column::canonical_text);
  let by_characters = "SELECT a FROM t ORDER BY a COLLATE \"C\"";
  let stored: Vec<String> = all(client, by_characters, &[]).unwrap();
  assert_eq!(stored, BY_CHARACTERS);
}

#[test]
fn the_documented_columns_refuse_other_values() {
  // Another scale, another length, a number, and a number added.
  let client = &mut session::<OrderedBytes<Price>>(postgres_column::ordered_bytes);
  let scale = insert(client, "t", &OrderedBytes::<Decimal<U10, U10>>::of("1"));
  assert_eq!(refusal(scale), SqlState::CHECK_VIOLATION);
  let length = insert(client, "t", &OrderedBytes::<Small>::of("1"));
  assert_eq!(refusal(length), SqlState::CHECK_VIOLATION);
  let number = client.batch_execute("INSERT INTO t VALUES (5)");
  assert_eq!(refusal(number), SqlState::DATATYPE_MISMATCH);
  let added = client.batch_execute("UPDATE t SET a = a + 1");
  assert_eq!(refusal(added), SqlState::UNDEFINED_FUNCTION);

  // The first coefficients beyond 18 digits.
  let client = &mut session::<Coefficient<Small>>(postgres_column::coefficient);
  for beyond in [10i64.pow(18), -(10i64.pow(18))] {
    let beyond = insert(client, "t", &beyond);
    assert_eq!(refusal(beyond), SqlState::CHECK_VIOLATION);
  }

  // A `varchar(n)` cuts nothing.
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a varchar(5))")
    .unwrap();
  let long = insert(client, "x", &CanonicalText::<Price>::of("123.456"));
  assert_eq!(refusal(long), SqlState::STRING_DATA_RIGHT_TRUNCATION);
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

#[test]
fn a_column_of_another_type_is_refused() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $($value:literal),+;)+) => {$($(
      let value = one::<$ty>(client, concat!("SELECT ", $value), &[]);
      assert_wrong_type(value);
    )+)+};
  }
  check! {
    Price: "1250::bigint", "12345::smallint", "12::integer", "1.5::real", "'1.5'::text",
      "'\\x01'::bytea";
    Scaled<Price>: "1250::bigint", "1.5::real", "'1.5'::text";
    Rounded<Price, HalfEven>: "1250::bigint", "12345::smallint", "'1.5'::text";
    Int<U64>: "12::real", "12::double precision", "'12'::text", "'\\x01'::bytea";
    H256: "'0123456789abcdef0123456789abcdef'::text", "12::bigint", "1.5::numeric";
    OrderedBytes<Price>: "'01234567890'::text", "1.5::numeric", "12::bigint";
    CanonicalText<Price>: "'\\x312e35'::bytea", "1.5::numeric", "12::bigint";
    Coefficient<Small>: "12::real", "12::double precision", "'12'::text", "'\\x01'::bytea";
  }
}

#[test]
fn a_null_is_none_or_an_error() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $column:literal;)+) => {$(
      let sql = concat!("SELECT NULL::", $column);
      let error = one::<$ty>(client, sql, &[]).expect_err("a NULL is no value");
      let source = error.into_source().expect("the error has a source");
      assert!(source.is::<WasNull>(), "{source:?}");
      assert_eq!(one::<Option<$ty>>(client, sql, &[]).unwrap(), None);
    )+};
  }
  check! {
    Price: "numeric";
    Scaled<Price>: "numeric";
    Rounded<Price, HalfEven>: "double precision";
    Int<U64>: "bigint";
    u256: "numeric";
    NonZeroUint<U63>: "bigint";
    H256: "bytea";
    OrderedBytes<Price>: "bytea";
    CanonicalText<Price>: "text";
    Coefficient<Small>: "bigint";
  }
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a bytea)")
    .unwrap();
  for value in [None, Some(OrderedBytes::<Price>::of("1.5"))] {
    client.batch_execute("DELETE FROM x").unwrap();
    insert(client, "x", &value).unwrap();
    let read: Option<OrderedBytes<Price>> = one(client, "SELECT a FROM x", &[]).unwrap();
    assert_eq!(read, value);
  }
}

#[test]
fn arrays_hold_every_form() {
  fn three<T: Form>() -> Vec<T> {
    ["9", "-5", "2.5"].map(T::of).into()
  }

  let client = &mut session::<Price>(|name| format!("{name} numeric(20, 8) NOT NULL"));
  assert_comes_back(client, "numeric(20, 8)[]", three::<Price>());
  assert_comes_back(client, "bytea[]", three::<OrderedBytes<Price>>());
  assert_comes_back(client, "text[]", three::<CanonicalText<Price>>());
  assert_comes_back(client, "varchar(22)[]", three::<CanonicalText<Price>>());
  assert_comes_back(client, "bigint[]", three::<Coefficient<Small>>());
  let holes = vec![Some(Price::of("9")), None, Some(Price::of("2.5"))];
  assert_comes_back(client, "numeric[]", holes);
  let any = "SELECT count(*) FROM t WHERE a = ANY(?)";
  let found: i64 = one(client, any, &[&three::<Price>()]).unwrap();
  assert_eq!(found, 3);

  // An array of each type that its element reads.
  for ty in ["smallint", "integer", "bigint", "numeric"] {
    let sql = format!("SELECT '{{12, 0, 300}}'::{ty}[]");
    let read: Vec<u31> = one(client, &sql, &[]).unwrap();
    assert_eq!(read, [12, 0, 300].map(u31::new), "{ty}");
    let read: Vec<Coefficient<Small>> = one(client, &sql, &[]).unwrap();
    assert_eq!(texts(&read), ["0.00000012", "0", "0.000003"], "{ty}");
  }
}

#[test]
fn hashes_sort_by_their_bytes() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a bytea)")
    .unwrap();
  for byte in [0x80, 0x01, 0xff] {
    insert(client, "x", &H256::repeat_byte(byte)).unwrap();
  }
  let order: Vec<H256> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(order, [0x01, 0x80, 0xff].map(H256::repeat_byte));
  let equal = "SELECT count(*) FROM x WHERE a = ?";
  let equal: i64 = one(client, equal, &[&H256::repeat_byte(0x80)]).unwrap();
  assert_eq!(equal, 1);
}

#[test]
fn a_coefficient_column_is_added_exactly() {
  type Stored = Coefficient<Small>;

  let client = &mut session::<Stored>(postgres_column::coefficient);
  assert_finds_and_sorts::<Stored>(client);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5"), (ask::SUM, "116.5")] {
    assert_eq!(one::<Stored>(client, sql, &[]).unwrap().text(), answer);
  }
  let none = "SELECT sum(a) FROM t WHERE a > ?";
  let none: Option<Stored> = one(client, none, &[&Stored::of("1000")]).unwrap();
  assert_eq!(none, None);

  // Beside a sum, which is a `numeric`, the parameter needs its type.
  let sum: Stored = one(
    client,
    "SELECT sum(a) + ?::bigint FROM t",
    &[&Stored::of("0.00000001")],
  )
  .unwrap();
  assert_eq!(sum.text(), "116.50000001");
  let above = "SELECT sum(a) > ? FROM t";
  assert_wrong_type(one::<bool>(client, above, &[&Stored::of("100")]));
  let above = "SELECT sum(a) > ?::bigint FROM t";
  assert!(one::<bool>(client, above, &[&Stored::of("100")]).unwrap());

  insert(client, "b", &Stored::of("1234567890.12345678")).unwrap();
  let step = Stored::of("0.00000001");
  client.execute(&numbered(ask::ADD), &[&step]).unwrap();
  let sum: Stored = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(sum.text(), "1234567890.12345679");
  let difference: Stored = one(client, "SELECT a - ? FROM b", &[&step]).unwrap();
  assert_eq!(difference.text(), "1234567890.12345678");
  client
    .batch_execute("UPDATE b SET a = 250000000; UPDATE b SET a = a * 3")
    .unwrap();
  let product: Stored = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(product.text(), "7.5");

  // Beyond the range of the type the column refuses the sum.
  client.batch_execute("DELETE FROM b").unwrap();
  insert(client, "b", &Coefficient(Small::MAX)).unwrap();
  let beyond = client.execute(&numbered(ask::ADD), &[&step]);
  assert_eq!(refusal(beyond), SqlState::CHECK_VIOLATION);
  assert_tells_apart::<Stored>(client);
}

/// The columns that hold more than 18 digits, or whole amounts, in place of the documented one.
#[test]
fn a_bigint_without_the_check_takes_more() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a bigint NOT NULL)")
    .unwrap();
  let read = "SELECT a FROM x";

  // One more than the largest amount of 18 digits is stored, and is an amount of 19.
  insert(client, "x", &Coefficient(Small::MAX)).unwrap();
  let step = Coefficient::<Small>::of("0.00000001");
  client.execute("UPDATE x SET a = a + $1", &[&step]).unwrap();
  let short = one::<Coefficient<Small>>(client, read, &[]);
  assert_eq!(unread(short), DbError::OutOfRange);
  let long: Coefficient<Price> = one(client, read, &[]).unwrap();
  assert_eq!(long.text(), "10000000000");

  // A sum has no such limit, and `+` has that of the column.
  client.batch_execute("DELETE FROM x").unwrap();
  insert(client, "x", &i64::MAX).unwrap();
  let more = one::<i64>(client, "SELECT a + 1 FROM x", &[]);
  assert_eq!(refusal(more), SqlState::NUMERIC_VALUE_OUT_OF_RANGE);
  insert(client, "x", &1i64).unwrap();
  let sum = "SELECT sum(a) FROM x";
  let long: Coefficient<Price> = one(client, sum, &[]).unwrap();
  assert_eq!(long.text(), "92233720368.54775808");
  let short = one::<Coefficient<Small>>(client, sum, &[]);
  assert_eq!(unread(short), DbError::OutOfRange);

  // Nothing tells whole amounts from coefficients.
  client
    .batch_execute("DELETE FROM x; INSERT INTO x VALUES (12)")
    .unwrap();
  let twelve: Coefficient<Small> = one(client, read, &[]).unwrap();
  assert_eq!(twelve.text(), "0.00000012");
}

#[test]
fn what_a_coefficient_column_cannot_tell() {
  type Stored = Coefficient<Small>;

  let client = &mut session::<Stored>(postgres_column::coefficient);
  let stored = |client: &mut Client| {
    let stored: Stored = one(client, "SELECT a FROM b", &[]).unwrap();
    stored.text()
  };

  // Three rows are above 5, and 5 is the coefficient of 0.00000005.
  let typed: i64 = one(client, "SELECT count(*) FROM t WHERE a > 5", &[]).unwrap();
  assert_eq!(typed, 4);
  // One row is at most 1, whose coefficient has ten zeros here.
  let other = Coefficient::<Decimal<U8, U10>>::of("1");
  let other: i64 = one(client, "SELECT count(*) FROM t WHERE a <= ?", &[&other]).unwrap();
  assert_eq!(other, 5);
  // 2.5 times 4 is 10, and 3000000 of the products passes the range of the column.
  let product = "SELECT price * qty FROM o WHERE qty = ? AND price < ?";
  let product: Coefficient<Price> =
    one(client, product, &[&Stored::of("4"), &Stored::of("3")]).unwrap();
  assert_eq!(product.text(), "1000000000");
  let product = one::<i64>(client, ask::PRODUCT, &[&Stored::of("10")]);
  assert_eq!(refusal(product), SqlState::NUMERIC_VALUE_OUT_OF_RANGE);

  // A quotient is cut toward zero.
  for (value, third) in [("2.5", "0.83333333"), ("-5", "-1.66666666")] {
    client.batch_execute("DELETE FROM b").unwrap();
    insert(client, "b", &Stored::of(value)).unwrap();
    client.batch_execute("UPDATE b SET a = a / 3").unwrap();
    assert_eq!(stored(client), third);
  }
  // A float or a decimal beside the column is rounded to a whole coefficient.
  for (value, sql, product) in [
    (
      "1234567890.12345679",
      "UPDATE b SET a = a * 1.0::double precision",
      "1234567890.1234568",
    ),
    ("1.00000001", "UPDATE b SET a = a * 1.05", "1.05000001"),
  ] {
    client.batch_execute("DELETE FROM b").unwrap();
    insert(client, "b", &Stored::of(value)).unwrap();
    client.batch_execute(sql).unwrap();
    assert_eq!(stored(client), product);
  }

  // Below about 10^16 a mean shows a scale, and is no coefficient. Above, the server rounds it to a
  // whole number.
  let mean = "SELECT avg(a) FROM t";
  assert_eq!(
    unread(one::<Stored>(client, mean, &[])),
    DbError::UnexpectedType
  );
  let mean = "SELECT avg(a) FROM (VALUES (123456789012345678), (123456789012345679)) AS x (a)";
  let mean: Stored = one(client, mean, &[]).unwrap();
  assert_eq!(mean.text(), "1234567890.12345679");

  // A sum read as the plain decimal is an amount that is 10^8 times too large.
  let plain: Price = one(client, "SELECT sum(a) FROM t WHERE a = 250000000", &[]).unwrap();
  assert_eq!(plain.text(), "250000000");
  // An amount in a decimal column is no coefficient, whole or not.
  for sql in ["SELECT 12::numeric(18, 8)", "SELECT 2.5::numeric(18, 8)"] {
    assert_eq!(
      unread(one::<Stored>(client, sql, &[])),
      DbError::UnexpectedType
    );
  }
}

// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: ToSql);
assert_impl_all!(Longer: FromSqlOwned);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: ToSql, FromSqlOwned);
assert_not_impl_any!(Coefficient<Uint<U64>>: ToSql, FromSqlOwned);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: ToSql, FromSqlOwned);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: ToSql, FromSqlOwned);
