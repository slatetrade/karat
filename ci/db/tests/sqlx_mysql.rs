//! karat's types on MySQL and MariaDB, through `sqlx`, which has one driver for both.
#![cfg(feature = "sqlx-mysql")]

use core::fmt::Debug;

use karat::{
  Ceiling, Decimal, Down, FixedBits, Floor, H256, HalfDown, HalfEven, HalfUp, Int, NonZeroUint,
  Rounded, RoundingPolicy, Scaled, Uint, Up, Up05, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{
    U8, U10, U11, U12, U16, U18, U20, U21, U24, U26, U30, U31, U32, U35, U40, U64, U128, U215, U216,
  },
  u256,
};
use karat_db_tests::{
  BY_CHARACTERS, Cents, Fine, Form, Price, Small, ask,
  client::{
    assert_unexpected_null,
    mysql::{
      Bind, Client, Parameters, Storable, all, assert_comes_back, assert_finds_and_sorts,
      assert_tells_apart, assert_type_refused, connect, insert, one, raw, refusal, session,
    },
    unread,
  },
  mysql_code as code, mysql_column, tables, texts,
};
use sqlx::{Decode, Encode, Error, MySql, Row, Type, types::BigDecimal};
use static_assertions::{assert_impl_all, assert_not_impl_any};

/// Whether the server is MariaDB.
fn is_mariadb(client: &mut Client) -> bool {
  let version: String = one(client, "SELECT VERSION()", &[]).unwrap();
  version.contains("MariaDB")
}

/// Leaves the strict mode, in which both servers start.
fn leave_strict_mode(client: &mut Client) {
  client.batch_execute("SET SESSION sql_mode = ''").unwrap();
}

/// Asserts that the `CHECK` of the column refused a value.
#[track_caller]
fn assert_check_refuses<T: Debug>(result: Result<T, Error>) {
  let refused = refusal(result);
  assert!(
    code::CHECK_VIOLATION.contains(&refused.as_str()),
    "{refused}"
  );
}

/// [`assert_finds_and_sorts`] with an index that the server has to use.
#[track_caller]
fn assert_sorts_by_index<T: Storable>(client: &mut Client) {
  assert_finds_and_sorts::<T>(client, "FROM t FORCE INDEX (i)");
  let plan = "EXPLAIN FORMAT=TRADITIONAL SELECT a FROM t FORCE INDEX (i) ORDER BY a";
  let key: Option<String> = client.rows(plan, &[]).unwrap()[0].try_get("key").unwrap();
  assert_eq!(key.as_deref(), Some("i"));
}

#[test]
fn a_decimal_column_computes_with_decimals() {
  let client = &mut session::<Price>(|name| format!("{name} DECIMAL(20, 8) NOT NULL"));
  assert_sorts_by_index::<Price>(client);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5"), (ask::SUM, "116.5")] {
    assert_eq!(one::<Price>(client, sql, &[]).unwrap().text(), answer);
  }
  let product: i64 = one(client, ask::PRODUCT, &[&Price::of("10")]).unwrap();
  assert_eq!(product, 3);
  assert_tells_apart::<Price>(client, code::DUPLICATE_ENTRY);

  // More digits than a float has.
  client
    .batch_execute("DROP TEMPORARY TABLE b; CREATE TEMPORARY TABLE b (a DECIMAL(20, 2) NOT NULL)")
    .unwrap();
  insert(client, "b", &Cents::of("12345678901234567.89")).unwrap();
  client.execute(ask::ADD, &[&Cents::of("0.01")]).unwrap();
  let sum: Cents = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(sum.text(), "12345678901234567.9");
}

#[test]
fn an_integer_column_computes_with_integers() {
  type Id = Int<U64>;

  let client = &mut connect();
  client
    .batch_execute(&tables(|name| format!("{name} BIGINT NOT NULL")))
    .unwrap();
  for value in [9, 10, 100, -5, 2] {
    insert(client, "t", &Id::new(value)).unwrap();
  }
  let equal: i64 = one(client, ask::EQUAL, &[&Id::new(10)]).unwrap();
  assert_eq!(equal, 1);
  let above: Vec<Id> = all(client, ask::ABOVE, &[&Id::new(9)]).unwrap();
  assert_eq!(above, [10, 100].map(Id::new));
  let sum: Id = one(client, ask::SUM, &[]).unwrap();
  assert_eq!(sum, Id::new(116));

  // The sum of integers is a `DECIMAL`, past the range of the column too.
  let sum = "SELECT sum(a) FROM b";
  for _ in 0..2 {
    insert(client, "b", &Id::MAX).unwrap();
  }
  let wide: Int<U128> = one(client, sum, &[]).unwrap();
  assert_eq!(wide, Int::<U128>::new(2 * i128::from(i64::MAX)));
  assert_eq!(unread(one::<Id>(client, sum, &[])), DbError::OutOfRange);

  client
    .batch_execute("DROP TEMPORARY TABLE b; CREATE TEMPORARY TABLE b (a BIGINT UNSIGNED NOT NULL)")
    .unwrap();
  for _ in 0..2 {
    insert(client, "b", &Uint::<U64>::MAX).unwrap();
  }
  let wide: Uint<U128> = one(client, sum, &[]).unwrap();
  assert_eq!(wide, Uint::<U128>::new(2 * u128::from(u64::MAX)));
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
    assert_comes_back(client, "DECIMAL(38, 18)", value);
  }
  assert_comes_back(client, "DECIMAL(65, 30)", Decimal::<U35, U30>::MIN);
  let rounded = Rounded::<Price, HalfEven>::of("1.5");
  assert_comes_back(client, "DECIMAL(20, 8)", rounded);
  assert_comes_back(client, "TINYINT UNSIGNED", Uint::<U8>::MAX);
  assert_comes_back(client, "TINYINT", Int::<U8>::MIN);
  assert_comes_back(client, "SMALLINT UNSIGNED", Uint::<U16>::MAX);
  assert_comes_back(client, "SMALLINT", Int::<U16>::MIN);
  assert_comes_back(client, "MEDIUMINT UNSIGNED", Uint::<U24>::MAX);
  assert_comes_back(client, "MEDIUMINT", Int::<U24>::MIN);
  assert_comes_back(client, "INT UNSIGNED", Uint::<U32>::MAX);
  assert_comes_back(client, "INT", Int::<U32>::MIN);
  assert_comes_back(client, "BIGINT UNSIGNED", Uint::<U64>::MAX);
  assert_comes_back(client, "BIGINT", Int::<U64>::MIN);
  assert_comes_back(client, "DECIMAL(65, 0)", Uint::<U215>::MAX);
  assert_comes_back(client, "DECIMAL(65, 0)", Int::<U216>::MIN);
  assert_comes_back(client, "BIGINT UNSIGNED", NonZeroUint::<U64>::MAX);
  assert_comes_back(client, "BIGINT UNSIGNED", Wrapping(Uint::<U64>::MAX));
  assert_comes_back(client, "BINARY(32)", H256::repeat_byte(0xa5));
  let bits = FixedBits::from_uint(Uint::<U12>::MAX);
  assert_comes_back(client, "BINARY(2)", bits);
  assert_comes_back(client, "VARBINARY(12)", OrderedBytes(Price::MIN));
  assert_comes_back(client, "VARCHAR(23)", CanonicalText(Price::MIN));
  assert_comes_back(client, "BIGINT", Coefficient(Small::MIN));

  // A `Scaled` comes back with the scale of the column.
  let shown: Scaled<Price> = "1.500".parse().unwrap();
  assert_comes_back(client, "DECIMAL(20, 8)", shown);
  let shown: Scaled<Price> = one(client, "SELECT a FROM x", &[]).unwrap();
  assert_eq!(shown.to_string(), "1.50000000");

  // A filter compares every digit.
  let balance = "SELECT count(*) FROM \
                 (SELECT CAST('1234.567890123456789013' AS DECIMAL(38, 18)) AS a) AS x \
                 WHERE a = ?";
  for (text, count) in [
    ("1234.567890123456789012", 0),
    ("1234.567890123456789013", 1),
  ] {
    let found: i64 = one(client, balance, &[&Fine::of(text)]).unwrap();
    assert_eq!(found, count, "{text}");
  }
}

#[test]
fn hashes_sort_by_their_bytes() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a BINARY(32))")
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
fn a_decimal_column_rounds_to_its_scale() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (a DECIMAL(10, 2)); CREATE TEMPORARY TABLE y (a DECIMAL(4, 2)); \
       CREATE TEMPORARY TABLE z (a TINYINT)",
    )
    .unwrap();
  insert(client, "x", &Price::of("1.005")).unwrap();
  insert(client, "x", &Price::of("-1.005")).unwrap();
  let stored: Vec<Price> = all(client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(texts(&stored), ["-1.01", "1.01"]);

  // A value out of range is an error, and with `IGNORE` or outside strict mode the nearest value.
  let hundred = Price::of("100");
  assert_eq!(refusal(insert(client, "y", &hundred)), code::OUT_OF_RANGE);
  client
    .execute("INSERT IGNORE INTO y VALUES (?)", &[&hundred])
    .unwrap();
  leave_strict_mode(client);
  insert(client, "y", &hundred).unwrap();
  let stored: Vec<Price> = all(client, "SELECT a FROM y", &[]).unwrap();
  assert_eq!(texts(&stored), ["99.99", "99.99"]);
  insert(client, "z", &Int::<U16>::new(300)).unwrap();
  let stored: Int<U16> = one(client, "SELECT a FROM z", &[]).unwrap();
  assert_eq!(stored, Int::<U16>::new(127));
}

/// The server converts a value to the type of its column, in strict mode too.
#[test]
fn a_parameter_becomes_the_type_of_its_column() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (i INT, b BIGINT, f FLOAT, d DOUBLE, n DECIMAL(18, 8))",
    )
    .unwrap();
  let converted: [(&dyn Bind, &str, &str); 9] = [
    (&Price::of("1.5"), "i", "2"),
    (&Price::of("1.5"), "f", "1.5"),
    (&Price::of("1.5"), "d", "1.5"),
    // As coefficients these are 0.00000003 and 0.00000012.
    (&Small::of("2.5"), "b", "3"),
    (&Small::of("12"), "b", "12"),
    (&CanonicalText::<Small>::of("2.5"), "b", "3"),
    (&CanonicalText::<Small>::of("12"), "b", "12"),
    (&Coefficient::<Small>::of("2.5"), "b", "250000000"),
    // An amount that is `10^8` times too large.
    (&Coefficient::<Small>::of("2.5"), "n", "250000000.00000000"),
  ];
  for (value, column, stored) in converted {
    client.batch_execute("DELETE FROM x").unwrap();
    let sql = format!("INSERT INTO x ({column}) VALUES (?)");
    client.execute(&sql, &[value]).unwrap();
    let text = format!("SELECT CAST({column} AS CHAR) FROM x");
    let text: String = one(client, &text, &[]).unwrap();
    assert_eq!(text, stored, "{value:?} in {column}");
  }
}

/// MySQL gives a parameter the type of what stands beside it, and `DOUBLE` to one beside another.
#[test]
fn parameters_alone_are_floats_on_mysql() {
  let client = &mut connect();
  let two: Parameters<'_> = &[&Price::of("0.1"), &Price::of("0.2")];
  let sum = "SELECT ? + ?";
  if is_mariadb(client) {
    assert_eq!(one::<Price>(client, sum, two).unwrap().text(), "0.3");
  } else {
    assert_eq!(one::<f64>(client, sum, two).unwrap(), 0.1 + 0.2);
    assert!(one::<Price>(client, sum, two).is_err());
  }

  let sum = "SELECT CAST(? AS DECIMAL(20, 8)) + CAST(? AS DECIMAL(20, 8))";
  assert_eq!(one::<Price>(client, sum, two).unwrap().text(), "0.3");
  // Another scale than that of the type rounds the value.
  let cast = "SELECT CAST(? AS DECIMAL(20, 2))";
  let cast: Price = one(client, cast, &[&Price::of("1.005")]).unwrap();
  assert_eq!(cast.text(), "1.01");
}

#[test]
fn products_and_quotients_are_rounded_by_the_server() {
  type Finer = Decimal<U18, U20>;

  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a DECIMAL(38, 18), b DECIMAL(38, 20))")
    .unwrap();
  let row: Parameters<'_> = &[
    &Fine::of("1.000000000000000001"),
    &Finer::of("1.00000000000000000001"),
  ];
  client.execute("INSERT INTO x VALUES (?, ?)", row).unwrap();

  // The square has 36 fraction digits, of which MySQL keeps 30, and MariaDB all.
  let square = one::<Fine>(client, "SELECT a * a FROM x", &[]);
  if is_mariadb(client) {
    assert_eq!(unread(square), DbError::Inexact);
  } else {
    assert_eq!(square.unwrap().text(), "1.000000000000000002");
  }
  // And of these 40 MariaDB keeps 38.
  let square: Finer = one(client, "SELECT b * b FROM x", &[]).unwrap();
  assert_eq!(square.text(), "1.00000000000000000002");

  let third: Small = one(client, "SELECT 10 / 3", &[]).unwrap();
  assert_eq!(third.text(), "3.3333");
  let mean = "SELECT avg(n) FROM (SELECT 10 AS n UNION ALL SELECT 0 UNION ALL SELECT 0) AS x";
  let mean: Small = one(client, mean, &[]).unwrap();
  assert_eq!(mean.text(), "3.3333");
}

#[test]
fn rounded_reads_the_shortest_text_of_a_float() {
  fn check<P: RoundingPolicy>(client: &mut Client) {
    for sql in ["SELECT f FROM x", "SELECT d FROM x"] {
      let read: Rounded<Cents, P> = one(client, sql, &[]).unwrap();
      assert_eq!(read.text(), "0.01", "{sql}, {:?}", P::MODE);
    }
  }
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (f FLOAT, d DOUBLE); INSERT INTO x VALUES (0.01, 0.01)",
    )
    .unwrap();
  check::<Up>(client);
  check::<Down>(client);
  check::<Ceiling>(client);
  check::<Floor>(client);
  check::<HalfUp>(client);
  check::<HalfDown>(client);
  check::<HalfEven>(client);
  check::<Up05>(client);

  // In the text protocol a `FLOAT` has six digits.
  client.batch_execute("UPDATE x SET f = 16777216").unwrap();
  let float = "SELECT f FROM x";
  let read: Rounded<Cents, HalfEven> = one(client, float, &[]).unwrap();
  assert_eq!(read.text(), "16777216");
  let read: Rounded<Cents, HalfEven> = raw(client, float).unwrap();
  assert_eq!(read.text(), "16777200");
}

#[test]
fn the_text_protocol_reads_every_form() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $value:literal => $text:literal;)+) => {$(
      let read: $ty = raw(client, concat!("SELECT ", $value)).unwrap();
      assert_eq!(read.text(), $text);
    )+};
  }
  check! {
    Price: "CAST(-1.5 AS DECIMAL(20, 8))" => "-1.5";
    Rounded<Cents, Up>: "1e-2" => "0.01";
    OrderedBytes<Price>: "x'0008800000000005F5E100'" => "1";
    CanonicalText<Price>: "'1.5'" => "1.5";
    Coefficient<Small>: "250000000" => "2.5";
  }
  let id: Int<U64> = raw(client, "SELECT -5").unwrap();
  assert_eq!(id, Int::<U64>::new(-5));
}

#[test]
fn ordered_bytes_sort_and_are_never_added() {
  type Bytes = OrderedBytes<Price>;

  let client = &mut session::<Bytes>(mysql_column::ordered_bytes);
  assert_sorts_by_index::<Bytes>(client);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5")] {
    assert_eq!(one::<Bytes>(client, sql, &[]).unwrap().text(), answer);
  }

  // To the server the bytes are the number 0, in a filter too.
  assert_eq!(one::<f64>(client, ask::SUM, &[]).unwrap(), 0.0);
  let count = |client: &mut Client, sql: &str, parameters: Parameters<'_>| {
    one::<i64>(client, sql, parameters).unwrap()
  };
  assert_eq!(count(client, ask::PRODUCT, &[&Bytes::of("10")]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a = 0", &[]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a > 5", &[]), 0);
  // In a statement that writes, strict mode makes that an error.
  insert(client, "b", &Bytes::of("1")).unwrap();
  let added = client.execute(ask::ADD, &[&Bytes::of("0.01")]);
  assert_eq!(refusal(added), code::TRUNCATED_WRONG_VALUE);
  for sql in [
    "DELETE FROM t WHERE a > 5",
    "UPDATE t SET a = a WHERE a = 0",
  ] {
    let typed = client.batch_execute(sql);
    assert_eq!(refusal(typed), code::TRUNCATED_WRONG_VALUE, "{sql}");
  }

  // The bytes of a number of another type compare as another number: one row is at most 1.
  let at_most = "SELECT count(*) FROM t WHERE a <= ?";
  assert_eq!(count(client, at_most, &[&Bytes::of("1")]), 1);
  let scale = OrderedBytes::<Decimal<U10, U10>>::of("1");
  assert_eq!(count(client, at_most, &[&scale]), 5);
  let length = OrderedBytes::<Small>::of("1");
  assert_eq!(count(client, at_most, &[&length]), 5);
  assert_tells_apart::<Bytes>(client, code::DUPLICATE_ENTRY);

  // Bytes that spell digits are the number of these digits.
  let digits = "SELECT sum(a) FROM (SELECT x'3132333435363738' AS a) AS x";
  assert_eq!(one::<f64>(client, digits, &[]).unwrap(), 12_345_678.0);
}

#[test]
fn canonical_texts_are_found_and_sort_by_their_characters() {
  type Text = CanonicalText<Price>;

  let client = &mut session::<Text>(mysql_column::canonical_text);
  let equal: i64 = one(client, ask::EQUAL, &[&Text::of("10")]).unwrap();
  assert_eq!(equal, 1);
  // 10 and 100 are above 9, and no text is.
  let above: Vec<Text> = all(client, ask::ABOVE, &[&Text::of("9")]).unwrap();
  assert!(above.is_empty(), "{above:?}");
  let order: Vec<Text> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(texts(&order), BY_CHARACTERS);
  for (sql, answer) in [(ask::MAX, "9"), (ask::MIN, "-5")] {
    assert_eq!(one::<Text>(client, sql, &[]).unwrap().text(), answer);
  }

  // The server computes and compares with floats.
  assert_eq!(one::<f64>(client, ask::SUM, &[]).unwrap(), 116.5);
  let product: i64 = one(client, ask::PRODUCT, &[&Text::of("10")]).unwrap();
  assert_eq!(product, 3);
  let typed: i64 = one(client, "SELECT count(*) FROM t WHERE a > 5", &[]).unwrap();
  assert_eq!(typed, 3);
  assert_tells_apart::<Text>(client, code::DUPLICATE_ENTRY);

  // The amount that ends in 22 is stored as another one, and reads without an error.
  insert(client, "b", &Text::of("83495913.46989421")).unwrap();
  let step = Text::of("0.00000001");
  client.execute(ask::ADD, &[&step]).unwrap();
  let stored: Text = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(stored.text(), "83495913.46989423");
  client.batch_execute("DELETE FROM b").unwrap();
  insert(
    client,
    "b",
    &CanonicalText::<Cents>::of("12345678901234567.89"),
  )
  .unwrap();
  client.execute(ask::ADD, &[&step]).unwrap();
  let stored = one::<CanonicalText<Cents>>(client, "SELECT a FROM b", &[]);
  assert_eq!(unread(stored), DbError::NotCanonical);

  // Written by another program.
  for (text, error) in [
    ("1.50", DbError::NotCanonical),
    ("1,5", DbError::Malformed),
    ("1.000000001", DbError::Inexact),
  ] {
    let sql = format!("SELECT '{text}'");
    assert_eq!(unread(one::<Text>(client, &sql, &[])), error, "{text}");
  }
}

#[test]
fn the_stored_forms_are_the_documented_ones() {
  let client = &mut session::<OrderedBytes<Price>>(mysql_column::ordered_bytes);
  let stored: Vec<String> = all(client, "SELECT HEX(a) FROM t ORDER BY a", &[]).unwrap();
  assert_eq!(
    stored,
    [
      "00087FFFFFFFFFE2329B00",
      "000880000000000EE6B280",
      "0008800000000035A4E900",
      "000880000000003B9ACA00",
      "00088000000002540BE400",
    ]
  );
  let one_by_hand = "INSERT INTO b VALUES (x'0008800000000005F5E100')";
  client.batch_execute(one_by_hand).unwrap();
  let read: OrderedBytes<Price> = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(read.text(), "1");

  let client = &mut session::<CanonicalText<Price>>(mysql_column::canonical_text);
  let stored: Vec<String> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(stored, BY_CHARACTERS);
}

#[test]
fn the_documented_columns_refuse_other_values() {
  type Bytes = OrderedBytes<Price>;
  type Text = CanonicalText<Price>;

  // Another scale, another length, a number, and a number added.
  let client = &mut session::<Bytes>(mysql_column::ordered_bytes);
  assert_check_refuses(insert(
    client,
    "t",
    &OrderedBytes::<Decimal<U10, U10>>::of("1"),
  ));
  assert_check_refuses(insert(client, "t", &OrderedBytes::<Small>::of("1")));
  assert_check_refuses(client.batch_execute("INSERT INTO t VALUES (5)"));
  let added = client.batch_execute("UPDATE t SET a = a + 1");
  assert_eq!(refusal(added), code::TRUNCATED_WRONG_VALUE);
  // Outside strict mode the server cuts 18 bytes to the 12 of the column, before the `CHECK`.
  let long = OrderedBytes::<Decimal<U30, U8>>::of("1");
  assert_eq!(refusal(insert(client, "t", &long)), code::DATA_TOO_LONG);
  leave_strict_mode(client);
  assert_check_refuses(insert(client, "t", &long));
  assert_check_refuses(client.batch_execute("UPDATE t SET a = a + 1"));
  // Cut to 11, they are the bytes of another number.
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (a VARBINARY(11)); CREATE TEMPORARY TABLE y (a BINARY(11))",
    )
    .unwrap();
  insert(client, "x", &long).unwrap();
  let cut: Bytes = one(client, "SELECT a FROM x", &[]).unwrap();
  assert_eq!(cut.text(), "0");
  // A `BINARY(n)` fills the 10 bytes of 1 up with a zero.
  insert(client, "y", &OrderedBytes::<Small>::of("1")).unwrap();
  let filled: Bytes = one(client, "SELECT a FROM y", &[]).unwrap();
  assert_eq!(filled.text(), "256");

  // Bytes, and a text of 30 characters, which the server cuts to 23.
  let client = &mut session::<Text>(mysql_column::canonical_text);
  let bytes = insert(client, "t", &Bytes::of("1"));
  assert_eq!(refusal(bytes), code::WRONG_VALUE_FOR_FIELD);
  let long = CanonicalText::<Decimal<U21, U8>>::of("123456789012345678901.23456789");
  assert_eq!(refusal(insert(client, "t", &long)), code::DATA_TOO_LONG);
  leave_strict_mode(client);
  assert_check_refuses(insert(client, "t", &long));
  // In a column that is too short, it can be the text of another number.
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a VARCHAR(6))")
    .unwrap();
  insert(client, "x", &Text::of("123.456")).unwrap();
  let cut: Text = one(client, "SELECT a FROM x", &[]).unwrap();
  assert_eq!(cut.text(), "123.45");

  // The first coefficients beyond 18 digits.
  let client = &mut session::<Coefficient<Small>>(mysql_column::coefficient);
  for beyond in [10i64.pow(18), -(10i64.pow(18))] {
    assert_check_refuses(insert(client, "t", &beyond));
  }
}

#[test]
fn a_column_of_another_type_is_refused() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (s SMALLINT, b BIGINT, f FLOAT, d DOUBLE, n DECIMAL(20, 8), t TEXT, y BLOB, \
        yr YEAR, bt BIT(8)); \
       INSERT INTO x VALUES \
       (12345, 1250, 1.5, 1.5, 1.5, '0123456789abcdef0123456789abcdef', '1.5', 2024, b'1010')",
    )
    .unwrap();
  macro_rules! check {
    ($($ty:ty: $($column:literal)+;)+) => {$($(
      assert_type_refused::<$ty>(client, concat!("SELECT ", $column, " FROM x"));
    )+)+};
  }
  check! {
    Price: "s" "b" "f" "d" "t" "y" "yr" "bt";
    Scaled<Price>: "b" "f" "t";
    Rounded<Price, HalfEven>: "s" "b" "t" "y" "yr" "bt";
    Int<U64>: "f" "d" "t" "y" "yr" "bt";
    Uint<U64>: "f" "d" "t" "y" "yr" "bt";
    H256: "t" "b" "n";
    OrderedBytes<Price>: "t" "b" "n";
    CanonicalText<Price>: "y" "b" "n";
    Coefficient<Small>: "f" "d" "t" "y" "yr" "bt";
  }
}

#[test]
fn a_null_is_none_or_an_error() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (b BIGINT, d DOUBLE, n DECIMAL(20, 8), t VARCHAR(23), y VARBINARY(32)); \
       INSERT INTO x VALUES (NULL, NULL, NULL, NULL, NULL)",
    )
    .unwrap();
  macro_rules! check {
    ($($ty:ty: $column:literal;)+) => {$(
      for sql in [concat!("SELECT ", $column, " FROM x"), "SELECT NULL"] {
        assert_unexpected_null(one::<$ty>(client, sql, &[]));
        assert_eq!(one::<Option<$ty>>(client, sql, &[]).unwrap(), None);
      }
    )+};
  }
  check! {
    Price: "n";
    Scaled<Price>: "n";
    Rounded<Price, HalfEven>: "d";
    Int<U64>: "b";
    Uint<U128>: "n";
    NonZeroUint<U64>: "b";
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
  let zero = one::<NonZeroUint<U64>>(client, "SELECT 0", &[]);
  assert_eq!(unread(zero), DbError::Zero);
}

#[test]
fn a_coefficient_column_is_added_exactly() {
  type Units = Coefficient<Small>;

  let client = &mut session::<Units>(mysql_column::coefficient);
  assert_sorts_by_index::<Units>(client);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5"), (ask::SUM, "116.5")] {
    assert_eq!(one::<Units>(client, sql, &[]).unwrap().text(), answer);
  }
  let none = "SELECT sum(a) FROM t WHERE a > ?";
  let none: Option<Units> = one(client, none, &[&Units::of("1000")]).unwrap();
  assert_eq!(none, None);

  // Beside a sum MySQL makes the parameter a `DECIMAL(65, 30)`, and the sum shows that scale.
  let step = Units::of("0.00000001");
  let sum = one::<Units>(client, "SELECT sum(a) + ? FROM t", &[&step]);
  if is_mariadb(client) {
    assert_eq!(sum.unwrap().text(), "116.50000001");
  } else {
    assert_eq!(unread(sum), DbError::UnexpectedType);
  }
  let sum = "SELECT sum(a) + CAST(? AS SIGNED) FROM t";
  let sum: Units = one(client, sum, &[&step]).unwrap();
  assert_eq!(sum.text(), "116.50000001");

  insert(client, "b", &Units::of("1234567890.12345678")).unwrap();
  client.execute(ask::ADD, &[&step]).unwrap();
  let sum: Units = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(sum.text(), "1234567890.12345679");
  let difference: Units = one(client, "SELECT a - ? FROM b", &[&step]).unwrap();
  assert_eq!(difference.text(), "1234567890.12345678");
  client
    .batch_execute("UPDATE b SET a = 250000000; UPDATE b SET a = a * 3")
    .unwrap();
  let product: Units = one(client, "SELECT a FROM b", &[]).unwrap();
  assert_eq!(product.text(), "7.5");

  // Beyond the range of the type the column refuses the sum.
  client.batch_execute("DELETE FROM b").unwrap();
  insert(client, "b", &Coefficient(Small::MAX)).unwrap();
  assert_check_refuses(client.execute(ask::ADD, &[&step]));
  assert_tells_apart::<Units>(client, code::DUPLICATE_ENTRY);
}

/// The columns that hold more than 18 digits, or whole amounts, in place of the documented one.
#[test]
fn a_bigint_without_the_check_takes_more() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a BIGINT NOT NULL)")
    .unwrap();
  let read = "SELECT a FROM x";

  // One more than the largest amount of 18 digits is stored, and is an amount of 19.
  insert(client, "x", &Coefficient(Small::MAX)).unwrap();
  let step = Coefficient::<Small>::of("0.00000001");
  client.execute("UPDATE x SET a = a + ?", &[&step]).unwrap();
  let short = one::<Coefficient<Small>>(client, read, &[]);
  assert_eq!(unread(short), DbError::OutOfRange);
  let long: Coefficient<Price> = one(client, read, &[]).unwrap();
  assert_eq!(long.text(), "10000000000");

  // A sum has no such limit, and `+` has that of the column.
  client.batch_execute("DELETE FROM x").unwrap();
  insert(client, "x", &i64::MAX).unwrap();
  let more = one::<i64>(client, "SELECT a + 1 FROM x", &[]);
  assert_eq!(refusal(more), code::DATA_OUT_OF_RANGE);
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
  type Units = Coefficient<Small>;

  let client = &mut session::<Units>(mysql_column::coefficient);
  // Three rows are above 5, and 5 is the coefficient of 0.00000005.
  let typed: i64 = one(client, "SELECT count(*) FROM t WHERE a > 5", &[]).unwrap();
  assert_eq!(typed, 4);
  // One row is at most 1, whose coefficient has ten zeros here.
  let other = Coefficient::<Decimal<U8, U10>>::of("1");
  let other: i64 = one(client, "SELECT count(*) FROM t WHERE a <= ?", &[&other]).unwrap();
  assert_eq!(other, 5);
  // 2.5 times 4 is 10, and 3000000 of the products passes the range of the column.
  let product = "SELECT price * qty FROM o WHERE qty = ? AND price < ?";
  let few: Parameters<'_> = &[&Units::of("4"), &Units::of("3")];
  let product: Coefficient<Price> = one(client, product, few).unwrap();
  assert_eq!(product.text(), "1000000000");
  let product = one::<i64>(client, ask::PRODUCT, &[&Units::of("10")]);
  assert_eq!(refusal(product), code::DATA_OUT_OF_RANGE);

  // A quotient has four fraction digits, and is rounded into the column. So is what a float or a
  // decimal beside the column gives.
  for (value, sql, stored) in [
    ("2.5", "UPDATE b SET a = a / 3", "0.83333333"),
    ("-5", "UPDATE b SET a = a / 3", "-1.66666667"),
    (
      "1234567890.12345679",
      "UPDATE b SET a = a * 1e0",
      "1234567890.1234568",
    ),
    ("1.00000001", "UPDATE b SET a = a * 1.05", "1.05000001"),
  ] {
    client.batch_execute("DELETE FROM b").unwrap();
    insert(client, "b", &Units::of(value)).unwrap();
    client.batch_execute(sql).unwrap();
    let read: Units = one(client, "SELECT a FROM b", &[]).unwrap();
    assert_eq!(read.text(), stored, "{sql} at {value}");
  }
  for sql in [
    "SELECT a / 3 FROM b",
    "SELECT avg(a) FROM t",
    "SELECT CAST(12 AS DECIMAL(18, 8))",
    "SELECT CAST(2.5 AS DECIMAL(18, 8))",
  ] {
    let read = one::<Units>(client, sql, &[]);
    assert_eq!(unread(read), DbError::UnexpectedType, "{sql}");
  }

  // A sum read as the plain decimal is an amount that is 10^8 times too large.
  let plain = "SELECT sum(a) FROM t WHERE a = 250000000";
  let plain: Price = one(client, plain, &[]).unwrap();
  assert_eq!(plain.text(), "250000000");
}

// 31 fraction digits, 66 digits, and an integer of 78 digits: no `DECIMAL` holds them.
assert_not_impl_any!(Decimal<U30, U31>: Type<MySql>);
assert_not_impl_any!(Decimal<U40, U26>: Type<MySql>);
assert_not_impl_any!(Scaled<Decimal<U30, U31>>: Type<MySql>);
assert_not_impl_any!(Rounded<Decimal<U40, U26>, Up>: Type<MySql>);
assert_not_impl_any!(Uint<U216>: Type<MySql>);
assert_not_impl_any!(u256: Type<MySql>);
// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: Encode<'static, MySql>);
assert_impl_all!(Longer: Type<MySql>, Decode<'static, MySql>);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: Type<MySql>);
assert_not_impl_any!(Coefficient<Uint<U64>>: Type<MySql>);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: Type<MySql>);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: Type<MySql>);
// What the feature turns on beside karat's types.
assert_impl_all!(BigDecimal: Type<MySql>, Encode<'static, MySql>, Decode<'static, MySql>);
