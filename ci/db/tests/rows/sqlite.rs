//! What SQLite does with karat's types, the same through every driver. The file of a driver takes
//! these tests in as a module, and gives them its client and the codes of its errors.

use karat::{
  Ceiling, Decimal, Down, FixedBits, Floor, H256, HalfDown, HalfEven, HalfUp, Int, NonZeroUint,
  Rounded, Saturating, Uint, Up, Up05, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  traits::RoundingPolicy,
  typenum::{U8, U10, U12, U16, U30, U63, U64},
  u31, u63, u256,
};
use karat_db_tests::{
  BY_CHARACTERS, Cents, Fine, Form, Price, Small, ask, sqlite_column, tables, texts,
};

use super::{
  Bind, Client, Parameters, all, assert_comes_back, assert_finds_and_sorts, assert_tells_apart,
  assert_type_refused, assert_unexpected_null, code, connect, insert, one, refusal, session,
  unread,
};

/// The table `t`, by an index that the statement cannot do without.
const INDEXED: &str = "FROM t INDEXED BY i";

/// The number of rows that `sql` counts.
#[track_caller]
fn count(client: &mut Client, sql: &str, parameters: Parameters<'_>) -> i64 {
  one(client, sql, parameters).unwrap()
}

#[test]
fn an_integer_column_computes_with_integers() {
  type Id = Int<U64>;

  let client = &mut connect();
  client
    .batch_execute(&tables(|name| format!("{name} INTEGER NOT NULL")))
    .unwrap();
  for value in [9, 10, 100, -5, 2] {
    insert(client, "t", &Id::new(value)).unwrap();
  }
  assert_eq!(count(client, ask::EQUAL, &[&Id::new(10)]), 1);
  let above: Vec<Id> = all(client, ask::ABOVE, &[&Id::new(9)]).unwrap();
  assert_eq!(above, [10, 100].map(Id::new));
  let sum: Id = one(client, ask::SUM, &[]).unwrap();
  assert_eq!(sum, Id::new(116));

  assert_comes_back(client, "INTEGER", u31::MAX);
  assert_comes_back(client, "INTEGER", u63::MAX);
  assert_comes_back(client, "INTEGER", Int::<U16>::MIN);
  assert_comes_back(client, "INTEGER", Id::MIN);
  assert_comes_back(client, "INTEGER", NonZeroUint::<U63>::MIN);
  assert_comes_back(client, "INTEGER", Wrapping(u63::MAX));

  // Beyond 64 bits an expression is a float, and a sum an error.
  insert(client, "b", &Id::MAX).unwrap();
  assert_type_refused::<Id>(client, "SELECT a + 1 FROM b");
  insert(client, "b", &Id::new(1)).unwrap();
  let sum = one::<Id>(client, "SELECT sum(a) FROM b", &[]);
  assert_eq!(refusal(sum), code::ERROR);

  // Below the smallest integer the difference is a float too. From SQLite 3.55 on a column that is
  // declared `INTEGER` makes the smallest integer of that float again, without an error.
  client.batch_execute("DELETE FROM b").unwrap();
  insert(client, "b", &Id::MIN).unwrap();
  assert_type_refused::<Id>(client, "SELECT a - 1 FROM b");
  client.batch_execute("UPDATE b SET a = a - 1").unwrap();
  let from_55 = "SELECT CAST(substr(sqlite_version(), 3) AS REAL) >= 55";
  if count(client, from_55, &[]) == 1 {
    assert_eq!(one::<Id>(client, "SELECT a FROM b", &[]).unwrap(), Id::MIN);
  } else {
    assert_type_refused::<Id>(client, "SELECT a FROM b");
  }
}

#[test]
fn bytes_come_back_and_sort() {
  let client = &mut connect();
  assert_comes_back(client, "BLOB", H256::repeat_byte(0xa5));
  let bits = FixedBits::from_uint(Uint::<U12>::MAX);
  assert_comes_back(client, "BLOB", bits);
  assert_comes_back(client, "BLOB", OrderedBytes(Price::MIN));
  assert_comes_back(client, "BLOB", OrderedBytes(Uint::<U64>::MAX));
  assert_comes_back(client, "BLOB", OrderedBytes(u256::MAX));
  assert_comes_back(client, "", CanonicalText(Price::MIN));
  assert_comes_back(client, "", CanonicalText(u256::MAX));
  assert_comes_back(client, "", Coefficient(Small::MIN));

  client
    .batch_execute("CREATE TEMPORARY TABLE h (a BLOB)")
    .unwrap();
  for byte in [0x80, 0x01, 0xff] {
    insert(client, "h", &H256::repeat_byte(byte)).unwrap();
  }
  let order: Vec<H256> = all(client, "SELECT a FROM h ORDER BY a", &[]).unwrap();
  assert_eq!(order, [0x01, 0x80, 0xff].map(H256::repeat_byte));
}

#[test]
fn ordered_bytes_sort_and_are_never_added() {
  type Bytes = OrderedBytes<Price>;

  let client = &mut session::<Bytes>(sqlite_column::ordered_bytes);
  assert_finds_and_sorts::<Bytes>(client, INDEXED);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5")] {
    assert_eq!(one::<Bytes>(client, sql, &[]).unwrap().text(), answer);
  }

  // To the server the bytes are the number 0 in arithmetic, and above every number elsewhere.
  assert_eq!(one::<f64>(client, ask::SUM, &[]).unwrap(), 0.0);
  assert_eq!(count(client, ask::PRODUCT, &[&Bytes::of("10")]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a > 5", &[]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a = 10", &[]), 0);
  insert(client, "b", &Bytes::of("1")).unwrap();
  let added = client.execute(ask::ADD, &[&Bytes::of("0.01")]);
  assert_eq!(refusal(added), code::CHECK_VIOLATION);

  // The bytes of a number of another type compare as another number: one row is at most 1.
  let at_most = "SELECT count(*) FROM t WHERE a <= ?";
  assert_eq!(count(client, at_most, &[&Bytes::of("1")]), 1);
  let scale = OrderedBytes::<Decimal<U10, U10>>::of("1");
  assert_eq!(count(client, at_most, &[&scale]), 5);
  let length = OrderedBytes::<Small>::of("1");
  assert_eq!(count(client, at_most, &[&length]), 5);
  assert_tells_apart::<Bytes>(client, code::UNIQUE_VIOLATION);

  // Bytes that spell digits are the number of these digits.
  let digits = "SELECT sum(a) FROM (SELECT x'3132333435363738' AS a)";
  assert_eq!(one::<f64>(client, digits, &[]).unwrap(), 12_345_678.0);
}

#[test]
fn canonical_texts_are_found_and_sort_by_their_characters() {
  type Text = CanonicalText<Price>;

  let client = &mut session::<Text>(sqlite_column::canonical_text);
  assert_eq!(count(client, ask::EQUAL, &[&Text::of("10")]), 1);
  // 10 and 100 are above 9, and no text is.
  let above: Vec<Text> = all(client, ask::ABOVE, &[&Text::of("9")]).unwrap();
  assert!(above.is_empty(), "{above:?}");
  let order: Vec<Text> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(texts(&order), BY_CHARACTERS);
  for (sql, answer) in [(ask::MAX, "9"), (ask::MIN, "-5")] {
    assert_eq!(one::<Text>(client, sql, &[]).unwrap().text(), answer);
  }

  // The server adds floats, and a text is above every number.
  assert_eq!(one::<f64>(client, ask::SUM, &[]).unwrap(), 116.5);
  assert_eq!(count(client, ask::PRODUCT, &[&Text::of("10")]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a > 5", &[]), 5);
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a = 10", &[]), 0);
  insert(client, "b", &Text::of("83495913.46989421")).unwrap();
  let step = Text::of("0.00000001");
  let added = client.execute(ask::ADD, &[&step]);
  assert_eq!(refusal(added), code::CHECK_VIOLATION);
  assert_tells_apart::<Text>(client, code::UNIQUE_VIOLATION);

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

/// Why the documented column of a text has no type: one declared `TEXT` makes a text of the float
/// that the server computed, before the `CHECK` can see it.
#[test]
fn a_text_column_stores_a_rounded_amount() {
  type Text = CanonicalText<Price>;

  let client = &mut session::<Text>(|name| format!("{name} TEXT NOT NULL"));
  insert(client, "b", &Text::of("83495913.46989421")).unwrap();
  let step = Text::of("0.00000001");
  client.execute(ask::ADD, &[&step]).unwrap();
  let stored: Text = one(client, "SELECT a FROM b", &[]).unwrap();
  // The amount that is right ends in 22.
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

  // An integer is a text there, and sorts as one.
  client.batch_execute("DELETE FROM t").unwrap();
  for value in [9, 10] {
    insert(client, "t", &Int::<U64>::new(value)).unwrap();
  }
  let order: Vec<String> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(order, ["10", "9"]);
  assert_type_refused::<Int<U64>>(client, ask::ORDER);
}

/// A column that is declared `DECIMAL` keeps an integer or a float of what is written to it.
#[test]
fn a_decimal_column_holds_floats_and_integers() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (a DECIMAL(38, 18)); \
       CREATE TEMPORARY TABLE y (a DECIMAL(38, 18) CHECK (typeof(a) = 'text')); \
       CREATE TEMPORARY TABLE old (price DECIMAL(10, 2)); INSERT INTO old VALUES (0.01), (12.00)",
    )
    .unwrap();
  let value = CanonicalText::<Fine>::of("1.000000000000000001");
  insert(client, "x", &value).unwrap();
  assert_eq!(count(client, "SELECT a FROM x", &[]), 1);
  assert_type_refused::<CanonicalText<Fine>>(client, "SELECT a FROM x");
  assert_eq!(refusal(insert(client, "y", &value)), code::CHECK_VIOLATION);

  // 0.01 is a float, and 12.00 the integer 12, which may be cents.
  type Read = Rounded<Cents, HalfEven>;
  let read: Read = one(client, "SELECT price FROM old", &[]).unwrap();
  assert_eq!(read.text(), "0.01");
  assert_type_refused::<Read>(client, "SELECT price FROM old WHERE price > 1");
  let read: Vec<Read> = all(client, "SELECT CAST(price AS REAL) FROM old", &[]).unwrap();
  assert_eq!(texts(&read), ["0.01", "12"]);
  let large: Read = one(client, "SELECT CAST(9007199254740993 AS REAL)", &[]).unwrap();
  assert_eq!(large.text(), "9007199254740992");
}

#[test]
fn rounded_reads_the_shortest_text_of_a_float() {
  fn check<P: RoundingPolicy + 'static>(client: &mut Client) {
    let read: Rounded<Cents, P> = one(client, "SELECT 0.01", &[]).unwrap();
    assert_eq!(read.text(), "0.01", "{:?}", P::MODE);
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
fn the_stored_forms_are_the_documented_ones() {
  let client = &mut session::<OrderedBytes<Price>>(sqlite_column::ordered_bytes);
  let stored: Vec<String> = all(client, "SELECT hex(a) FROM t ORDER BY a", &[]).unwrap();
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

  let client = &mut session::<CanonicalText<Price>>(sqlite_column::canonical_text);
  let stored: Vec<String> = all(client, ask::ORDER, &[]).unwrap();
  assert_eq!(stored, BY_CHARACTERS);
}

#[test]
fn the_documented_columns_refuse_other_values() {
  let bytes = OrderedBytes::<Price>::of("1");
  let twelve = CanonicalText::<Small>::of("12");
  let part = CanonicalText::<Small>::of("2.5");
  let limit = 10i64.pow(18);
  let refused = |client: &mut Client, values: &[&dyn Bind]| {
    for &value in values {
      assert_eq!(
        refusal(insert(client, "t", value)),
        code::CHECK_VIOLATION,
        "{value:?}"
      );
    }
  };

  let client = &mut session::<OrderedBytes<Price>>(sqlite_column::ordered_bytes);
  let scale = OrderedBytes::<Decimal<U10, U10>>::of("1");
  let length = OrderedBytes::<Small>::of("1");
  let long = OrderedBytes::<Decimal<U30, U8>>::of("1");
  refused(client, &[&scale, &length, &long, &5i64, &twelve]);
  let added = client.batch_execute("UPDATE t SET a = a + 1");
  assert_eq!(refusal(added), code::CHECK_VIOLATION);

  let client = &mut session::<CanonicalText<Price>>(sqlite_column::canonical_text);
  refused(client, &[&bytes, &5i64, &2.5f64]);

  let client = &mut session::<Coefficient<Small>>(sqlite_column::coefficient);
  refused(
    client,
    &[&twelve, &part, &2.5f64, &2.0f64, &bytes, &limit, &-limit],
  );

  // The same in a `STRICT` table, whose columns need a type.
  let strict = [
    (sqlite_column::canonical_text("a"), "'1.5'", "a + '1'"),
    (sqlite_column::coefficient("a"), "250000000", "a * 1.0"),
  ];
  for (column, value, sum) in strict {
    let column = column.replacen("a ", "a ANY ", 1);
    let table = format!(
      "DROP TABLE IF EXISTS x; CREATE TEMPORARY TABLE x ({column}) STRICT; \
       INSERT INTO x VALUES ({value})"
    );
    client.batch_execute(&table).unwrap();
    let added = client.batch_execute(&format!("UPDATE x SET a = {sum}"));
    assert_eq!(refusal(added), code::CHECK_VIOLATION, "{column}");
  }
}

#[test]
fn a_value_of_another_type_is_refused() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $($value:literal)+;)+) => {$($(
      assert_type_refused::<$ty>(client, concat!("SELECT ", $value));
    )+)+};
  }
  check! {
    Int<U64>: "1.0" "'12'" "x'3132'";
    u63: "9223372036854775808";
    Rounded<Price, HalfEven>: "1250" "'1.5'" "x'312e35'";
    H256: "'0123456789abcdef0123456789abcdef'" "12";
    OrderedBytes<Price>: "'01234567890'" "12" "1.5";
    CanonicalText<Price>: "x'312e35'" "12" "1.5";
    Coefficient<Small>: "1.0" "'12'" "x'3132'";
  }
}

/// A value of the right type is never cut, filled up, wrapped or taken for one of another scale.
#[test]
fn a_value_that_the_type_does_not_hold_is_refused() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $value:literal => $error:ident;)+) => {$(
      let sql = concat!("SELECT ", $value);
      assert_eq!(unread(one::<$ty>(client, sql, &[])), DbError::$error, "{sql}");
    )+};
  }
  check! {
    u31: "2147483648" => OutOfRange;
    u31: "-1" => Negative;
    Int<U16>: "-32769" => OutOfRange;
    Coefficient<Small>: "1000000000000000000" => OutOfRange;
    H256: "x'a5'" => Length;
    H256: "zeroblob(33)" => Length;
    FixedBits<U12>: "x'f000'" => OutOfRange;
    OrderedBytes<Price>: "x'0008800000000005F5E1'" => Length;
    OrderedBytes<Price>: "x'0009800000000005F5E100'" => Scale;
    OrderedBytes<Price>: "x'0008FFFFFFFFFFFFFFFFFF'" => OutOfRange;
  }
}

/// A `NULL` has the type of its column to one driver, and none to the others.
#[test]
fn a_null_is_none_or_an_error() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (i INTEGER, r REAL, t TEXT, y BLOB, n); \
       INSERT INTO x (n) VALUES (NULL)",
    )
    .unwrap();
  macro_rules! check {
    ($($ty:ty: $column:literal;)+) => {$(
      for sql in [concat!("SELECT ", $column, " FROM x"), "SELECT n FROM x", "SELECT NULL"] {
        assert_unexpected_null(one::<$ty>(client, sql, &[]));
        assert_eq!(one::<Option<$ty>>(client, sql, &[]).unwrap(), None);
      }
    )+};
  }
  check! {
    Int<U64>: "i";
    u63: "i";
    NonZeroUint<U63>: "i";
    Wrapping<i64>: "i";
    Saturating<i64>: "i";
    Wrapping<f64>: "r";
    Rounded<Price, HalfEven>: "r";
    H256: "y";
    FixedBits<U12>: "y";
    OrderedBytes<Price>: "y";
    CanonicalText<Price>: "t";
    Coefficient<Small>: "i";
  }
  for value in [None, Some(OrderedBytes::<Price>::of("1.5"))] {
    client.batch_execute("DELETE FROM x").unwrap();
    client
      .execute("INSERT INTO x (y) VALUES (?)", &[&value])
      .unwrap();
    let read: Option<OrderedBytes<Price>> = one(client, "SELECT y FROM x", &[]).unwrap();
    assert_eq!(read, value);
  }
  // The `CHECK` of a column that can be `NULL`.
  client
    .batch_execute("CREATE TEMPORARY TABLE y (a CHECK (a IS NULL OR typeof(a) = 'text'))")
    .unwrap();
  insert(client, "y", &None::<CanonicalText<Price>>).unwrap();
  assert_eq!(refusal(insert(client, "y", &5i64)), code::CHECK_VIOLATION);
  let zero = one::<NonZeroUint<U63>>(client, "SELECT 0", &[]);
  assert_eq!(unread(zero), DbError::Zero);
}

#[test]
fn a_coefficient_column_is_added_exactly() {
  type Units = Coefficient<Small>;

  let client = &mut session::<Units>(sqlite_column::coefficient);
  assert_finds_and_sorts::<Units>(client, INDEXED);
  for (sql, answer) in [(ask::MAX, "100"), (ask::MIN, "-5"), (ask::SUM, "116.5")] {
    assert_eq!(one::<Units>(client, sql, &[]).unwrap().text(), answer);
  }
  let none = "SELECT sum(a) FROM t WHERE a > ?";
  let none: Option<Units> = one(client, none, &[&Units::of("1000")]).unwrap();
  assert_eq!(none, None);
  let step = Units::of("0.00000001");
  let sum: Units = one(client, "SELECT sum(a) + ? FROM t", &[&step]).unwrap();
  assert_eq!(sum.text(), "116.50000001");

  insert(client, "b", &Units::of("1234567890.12345678")).unwrap();
  client.execute(ask::ADD, &[&step]).unwrap();
  let read = "SELECT a FROM b";
  let sum: Units = one(client, read, &[]).unwrap();
  assert_eq!(sum.text(), "1234567890.12345679");
  // A float beside the column is refused, whole or not.
  for sql in ["UPDATE b SET a = a * 1.0", "UPDATE b SET a = a * 1.05"] {
    assert_eq!(
      refusal(client.batch_execute(sql)),
      code::CHECK_VIOLATION,
      "{sql}"
    );
  }
  client
    .batch_execute("UPDATE b SET a = 250000000; UPDATE b SET a = a * 3")
    .unwrap();
  let product: Units = one(client, read, &[]).unwrap();
  assert_eq!(product.text(), "7.5");

  // Beyond the range of the type the column refuses the sum.
  client.batch_execute("DELETE FROM b").unwrap();
  insert(client, "b", &Coefficient(Small::MAX)).unwrap();
  let beyond = client.execute(ask::ADD, &[&step]);
  assert_eq!(refusal(beyond), code::CHECK_VIOLATION);
  assert_tells_apart::<Units>(client, code::UNIQUE_VIOLATION);
}

#[test]
fn what_a_coefficient_column_cannot_tell() {
  type Units = Coefficient<Small>;

  let client = &mut session::<Units>(sqlite_column::coefficient);
  // Three rows are above 5, and 5 is the coefficient of 0.00000005.
  assert_eq!(count(client, "SELECT count(*) FROM t WHERE a > 5", &[]), 4);
  // One row is at most 1, whose coefficient has ten zeros here.
  let other = Coefficient::<Decimal<U8, U10>>::of("1");
  assert_eq!(
    count(client, "SELECT count(*) FROM t WHERE a <= ?", &[&other]),
    5
  );
  // 2.5 times 4 is 10. Three of the products are at most 10, and no coefficient of one is.
  let product = "SELECT price * qty FROM o WHERE qty = ? AND price < ?";
  let few: Parameters<'_> = &[&Units::of("4"), &Units::of("3")];
  let product: Coefficient<Price> = one(client, product, few).unwrap();
  assert_eq!(product.text(), "1000000000");
  assert_eq!(count(client, ask::PRODUCT, &[&Units::of("10")]), 0);

  // A quotient is cut toward zero.
  for (value, third) in [("2.5", "0.83333333"), ("-5", "-1.66666666")] {
    client.batch_execute("DELETE FROM b").unwrap();
    insert(client, "b", &Units::of(value)).unwrap();
    client.batch_execute("UPDATE b SET a = a / 3").unwrap();
    let stored: Units = one(client, "SELECT a FROM b", &[]).unwrap();
    assert_eq!(stored.text(), third);
  }

  // A mean is a float, which only a `Rounded` reads, as an amount that is 10^8 times too large.
  let mean = "SELECT avg(a) FROM t";
  assert_type_refused::<Units>(client, mean);
  let mean: Rounded<Small, HalfEven> = one(client, mean, &[]).unwrap();
  assert_eq!(mean.text(), "2330000000");
}

/// The column without the range takes more than 18 digits, and one that is declared `INTEGER` turns
/// texts and floats into integers.
#[test]
fn why_the_column_of_a_coefficient_is_as_it_is() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (a NOT NULL CHECK (typeof(a) = 'integer')); \
       CREATE TEMPORARY TABLE y (a INTEGER NOT NULL); CREATE TEMPORARY TABLE z (a DECIMAL)",
    )
    .unwrap();
  let read = "SELECT a FROM x";
  insert(client, "x", &Coefficient(Small::MAX)).unwrap();
  let step = Coefficient::<Small>::of("0.00000001");
  client.execute("UPDATE x SET a = a + ?", &[&step]).unwrap();
  let short = one::<Coefficient<Small>>(client, read, &[]);
  assert_eq!(unread(short), DbError::OutOfRange);
  let long: Coefficient<Price> = one(client, read, &[]).unwrap();
  assert_eq!(long.text(), "10000000000");
  // Past 64 bits `+` gives a float, and a sum an error.
  client.batch_execute("DELETE FROM x").unwrap();
  insert(client, "x", &i64::MAX).unwrap();
  let more = client.batch_execute("UPDATE x SET a = a + 1");
  assert_eq!(refusal(more), code::CHECK_VIOLATION);
  assert_type_refused::<Coefficient<Price>>(client, "SELECT a + 1 FROM x");
  insert(client, "x", &1i64).unwrap();
  let sum = one::<Coefficient<Price>>(client, "SELECT sum(a) FROM x", &[]);
  assert_eq!(refusal(sum), code::ERROR);

  insert(client, "y", &CanonicalText::<Small>::of("12")).unwrap();
  let twelve: Coefficient<Small> = one(client, "SELECT a FROM y", &[]).unwrap();
  assert_eq!(twelve.text(), "0.00000012");
  client.batch_execute("DELETE FROM y").unwrap();
  insert(
    client,
    "y",
    &Coefficient::<Small>::of("1234567890.12345679"),
  )
  .unwrap();
  client.batch_execute("UPDATE y SET a = a * 1.0").unwrap();
  let moved: Coefficient<Small> = one(client, "SELECT a FROM y", &[]).unwrap();
  assert_eq!(moved.text(), "1234567890.1234568");
  // The amount 12.00 of an old column is the integer 12.
  client
    .batch_execute("INSERT INTO z VALUES ('12.00')")
    .unwrap();
  let twelve: Coefficient<Small> = one(client, "SELECT a FROM z", &[]).unwrap();
  assert_eq!(twelve.text(), "0.00000012");
}
