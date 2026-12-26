//! karat's types on SQLite, through `diesel`, in a database in memory.
#![cfg(feature = "diesel-sqlite")]

use diesel::{
  deserialize::FromSql,
  dsl::{max, sql},
  prelude::*,
  serialize::ToSql,
  sql_types::{BigInt, Binary, Double, Float, Nullable, Numeric, Text},
  sqlite::Sqlite,
};
use karat::{
  Decimal, H256, HalfEven, Int, Rounded, Scaled, Uint, Up,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{U8, U11, U16, U64, U65},
  u31, u63, u256,
};
use karat_db_tests::{
  Cents, Form, Price, Small, VALUES,
  diesel_client::{
    assert_unexpected_null,
    sqlite::{
      Bind, Client, Parameters, all, assert_comes_back, assert_finds_and_sorts, assert_tells_apart,
      assert_type_refused, connect, insert, one, refusal, session,
    },
    unread,
  },
  sqlite_column, texts,
};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/sqlite.rs"]
mod rows;

/// The codes of SQLite's errors, as `kind_or_state` gives them.
mod code {
  pub const CHECK_VIOLATION: &str = "check";
  pub const ERROR: &str = "integer overflow";
  pub const UNIQUE_VIOLATION: &str = "unique";
}

diesel::table! {
  /// A column for each form. Two of them are declared without a type, so this is written by hand.
  ledger (id) {
    id -> BigInt,
    small -> SmallInt,
    medium -> Integer,
    balance -> Binary,
    amount_e8 -> BigInt,
    shown -> Text,
    reserve -> Nullable<Binary>,
  }
}

/// A row, whose fields hold the forms, or the decimal itself with its form in the two attributes.
#[derive(Clone, Copy, Debug, PartialEq, Queryable, Selectable, Insertable)]
#[diesel(table_name = ledger, check_for_backend(Sqlite))]
struct Entry {
  id: u63,
  small: Int<U16>,
  medium: u31,
  #[diesel(serialize_as = OrderedBytes<Price>, deserialize_as = OrderedBytes<Price>)]
  balance: Price,
  #[diesel(serialize_as = Coefficient<Small>, deserialize_as = Coefficient<Small>)]
  amount_e8: Small,
  shown: CanonicalText<Price>,
  reserve: Option<OrderedBytes<Price>>,
}

#[test]
fn a_row_is_written_and_read_by_the_query_builder() {
  type Units = Coefficient<Small>;

  let client = &mut connect();
  let table = format!(
    "CREATE TEMPORARY TABLE ledger (id INTEGER PRIMARY KEY, small SMALLINT NOT NULL, \
     medium INTEGER NOT NULL, {}, {}, {}, reserve BLOB)",
    sqlite_column::ordered_bytes("balance"),
    sqlite_column::coefficient("amount_e8"),
    sqlite_column::canonical_text("shown"),
  );
  client.batch_execute(&table).unwrap();
  let connection = &mut client.connection;

  // The rows 1 to 5 hold 9, 10, 100, -5 and 2.5.
  let entries: Vec<Entry> = (1..)
    .zip(VALUES)
    .map(|(id, text)| Entry {
      id: u63::new(id),
      small: Int::<U16>::MIN,
      medium: u31::MAX,
      balance: Price::of(text),
      amount_e8: Small::of(text),
      shown: CanonicalText::of(text),
      reserve: (id > 2).then(|| OrderedBytes::of(text)),
    })
    .collect();
  for entry in &entries {
    let written = diesel::insert_into(ledger::table)
      .values(*entry)
      .execute(connection);
    assert_eq!(written, Ok(1));
  }
  let read = ledger::table
    .select(Entry::as_select())
    .order(ledger::balance)
    .load(connection);
  let ascending = [3, 4, 0, 1, 2].map(|index| entries[index]).to_vec();
  assert_eq!(read, Ok(ascending));

  let above: Vec<OrderedBytes<Price>> = ledger::table
    .filter(ledger::amount_e8.gt(Units::of("9")))
    .filter(ledger::balance.gt(OrderedBytes::<Price>::of("9")))
    .select(ledger::balance)
    .order(ledger::balance)
    .load(connection)
    .unwrap();
  assert_eq!(texts(&above), ["10", "100"]);
  let largest: Option<CanonicalText<Price>> = ledger::table
    .select(max(ledger::shown))
    .get_result(connection)
    .unwrap();
  assert_eq!(largest, Some(CanonicalText::of("9")));

  // An addition in SQL.
  diesel::update(ledger::table.find(u63::new(1)))
    .set(ledger::amount_e8.eq(ledger::amount_e8 + Units::of("0.00000001")))
    .execute(connection)
    .unwrap();
  let sum: Units = ledger::table
    .find(u63::new(1))
    .select(ledger::amount_e8)
    .get_result(connection)
    .unwrap();
  assert_eq!(sum.text(), "9.00000001");

  // A `sum` of integers is an integer, and an `avg` a float, which is 10^8 times too large.
  let sum: Option<Units> = ledger::table
    .select(sql::<Nullable<BigInt>>("sum(amount_e8)"))
    .get_result(connection)
    .unwrap();
  assert_eq!(sum, Some(Units::of("116.50000001")));
  let mean: Option<Rounded<Small, HalfEven>> = ledger::table
    .filter(ledger::id.gt(u63::new(1)))
    .select(sql::<Nullable<Double>>("avg(amount_e8)"))
    .get_result(connection)
    .unwrap();
  assert_eq!(mean.unwrap().text(), "2687500000");
  // A typed cast reads without an error too: the coefficient of 2.5 as a float is an amount, and
  // SQLite cuts the text of 2.5 to the integer 2.
  let cast: Rounded<Small, HalfEven> = ledger::table
    .find(u63::new(5))
    .select(ledger::amount_e8.cast::<Double>())
    .get_result(connection)
    .unwrap();
  assert_eq!(cast.text(), "250000000");
  let cast: Units = ledger::table
    .find(u63::new(5))
    .select(ledger::shown.fallible_cast::<BigInt>())
    .get_result(connection)
    .unwrap();
  assert_eq!(cast.text(), "0.00000002");
}

/// A value has a type of its own, and none is read as what the schema calls its column. An integer
/// in a column that is declared `REAL` is a float.
#[test]
fn a_value_of_another_type_than_the_schema_is_refused() {
  let client = &mut connect();
  let large = Int::<U64>::new(9_007_199_254_740_993);
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a REAL)")
    .unwrap();
  insert(client, "x", &large).unwrap();
  let connection = &mut client.connection;
  macro_rules! read {
    ($sql:literal, $column:ty => $ty:ty) => {
      sql::<$column>(concat!("SELECT ", $sql)).get_result::<$ty>(connection)
    };
  }

  let text = read!("'0123456789abcdef0123456789abcdef'", Binary => H256);
  assert_eq!(unread(text), DbError::UnexpectedType);
  let digits = read!("12345678", Binary => OrderedBytes<Uint<U64>>);
  assert_eq!(unread(digits), DbError::UnexpectedType);
  let coefficient = read!("250000000", Text => CanonicalText<Price>);
  assert_eq!(unread(coefficient), DbError::UnexpectedType);
  let float = read!("1.5", BigInt => Coefficient<Small>);
  assert_eq!(unread(float), DbError::UnexpectedType);
  let whole = read!("12", Double => Rounded<Cents, HalfEven>);
  assert_eq!(unread(whole), DbError::UnexpectedType);

  let stored = read!("a FROM x", Double => Rounded<Cents, HalfEven>);
  assert_eq!(stored.unwrap().text(), "9007199254740992");
}

// SQLite has no type for a decimal, so a query with one does not compile, nor does a typed `sum` or
// `avg` over a `BigInt`, which is a `Numeric` to `diesel`.
assert_not_impl_any!(Price: ToSql<Numeric, Sqlite>, FromSql<Numeric, Sqlite>);
assert_not_impl_any!(Scaled<Price>: ToSql<Numeric, Sqlite>, FromSql<Numeric, Sqlite>);
assert_not_impl_any!(Rounded<Price, Up>: ToSql<Numeric, Sqlite>, FromSql<Numeric, Sqlite>);
assert_impl_all!(Rounded<Price, Up>: FromSql<Double, Sqlite>, FromSql<Float, Sqlite>);
assert_not_impl_any!(Coefficient<Small>: FromSql<Numeric, Sqlite>);
// Nor for an integer that an `i64` does not hold.
assert_not_impl_any!(Uint<U64>: ToSql<BigInt, Sqlite>, ToSql<Numeric, Sqlite>);
assert_not_impl_any!(Int<U65>: ToSql<BigInt, Sqlite>, ToSql<Numeric, Sqlite>);
assert_not_impl_any!(u256: ToSql<BigInt, Sqlite>, ToSql<Numeric, Sqlite>);
// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: ToSql<BigInt, Sqlite>);
assert_impl_all!(Longer: FromSql<BigInt, Sqlite>);
