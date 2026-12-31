//! What only `diesel` does on MySQL and MariaDB: a column of each type that a schema names, and
//! what the client library of the database makes of a column that the schema calls by another type.

use diesel::{
  deserialize::FromSql,
  dsl::sql,
  expression::AsExpression,
  prelude::*,
  serialize::ToSql,
  sql_query,
  sql_types::{
    BigInt, Binary, Double, Float, Integer, Nullable, Numeric, SmallInt, Text, TinyInt, Unsigned,
  },
};
use karat::{
  Decimal, DynamicDecimal, GrowingDecimal, H256, HalfEven, Int, NonZeroUint, Rounded, Scaled,
  Uint, Up,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  traits::VariableScale,
  typenum::{U7, U8, U16, U18, U26, U30, U31, U32, U40, U63, U64, U65, U66, U215, U216, U256, U4096},
  u256,
};
use karat_db_tests::{Cents, Form, Price, Small, mysql_column};
use static_assertions::{assert_impl_all, assert_not_impl_any};

use super::{Client, Db, connect, one, unread};

diesel::table! {
  /// A column of each type.
  every (id) {
    id -> Unsigned<BigInt>,
    tiny -> TinyInt,
    small -> SmallInt,
    int -> Integer,
    big -> BigInt,
    tiny_unsigned -> Unsigned<TinyInt>,
    small_unsigned -> Unsigned<SmallInt>,
    int_unsigned -> Unsigned<Integer>,
    price -> Numeric,
    whole -> Numeric,
    balance -> Binary,
    amount_e8 -> BigInt,
    shown -> Text,
    hash -> Nullable<Binary>,
  }
}

/// A row, whose fields hold the forms, or the decimal itself with its form in the two attributes.
#[derive(Clone, Copy, Debug, PartialEq, Queryable, Selectable, Insertable)]
#[diesel(table_name = every, check_for_backend(Db))]
struct Every {
  id: Uint<U64>,
  tiny: Int<U8>,
  small: Int<U16>,
  int: Int<U32>,
  big: Int<U64>,
  tiny_unsigned: Uint<U8>,
  small_unsigned: Uint<U16>,
  int_unsigned: Uint<U32>,
  price: Price,
  whole: Uint<U215>,
  #[diesel(serialize_as = OrderedBytes<Price>, deserialize_as = OrderedBytes<Price>)]
  balance: Price,
  #[diesel(serialize_as = Coefficient<Small>, deserialize_as = Coefficient<Small>)]
  amount_e8: Small,
  shown: CanonicalText<Price>,
  hash: Option<H256>,
}

/// The line of a plan that says which index is used.
#[derive(QueryableByName)]
struct Plan {
  #[diesel(sql_type = Nullable<Text>)]
  key: Option<String>,
}

/// The index that a plan names.
pub fn index_of(client: &mut Client, plan: &str) -> Option<String> {
  let plan: Plan = sql_query(plan)
    .get_result(&mut client.connection)
    .expect("a plan");
  plan.key
}

#[test]
fn every_type_comes_back_from_the_column_of_its_schema() {
  let client = &mut connect();
  let table = format!(
    "CREATE TEMPORARY TABLE every (id BIGINT UNSIGNED PRIMARY KEY, tiny TINYINT NOT NULL, \
     small SMALLINT NOT NULL, `int` INT NOT NULL, big BIGINT NOT NULL, \
     tiny_unsigned TINYINT UNSIGNED NOT NULL, small_unsigned SMALLINT UNSIGNED NOT NULL, \
     int_unsigned INT UNSIGNED NOT NULL, price DECIMAL(20, 8) NOT NULL, \
     whole DECIMAL(65, 0) NOT NULL, {}, {}, {}, hash BINARY(32))",
    mysql_column::ordered_bytes("balance"),
    mysql_column::coefficient("amount_e8"),
    mysql_column::canonical_text("shown"),
  );
  client.batch_execute(&table).unwrap();
  let connection = &mut client.connection;

  let smallest = Every {
    id: Uint::<U64>::MIN,
    tiny: Int::<U8>::MIN,
    small: Int::<U16>::MIN,
    int: Int::<U32>::MIN,
    big: Int::<U64>::MIN,
    tiny_unsigned: Uint::<U8>::MIN,
    small_unsigned: Uint::<U16>::MIN,
    int_unsigned: Uint::<U32>::MIN,
    price: Price::MIN,
    whole: Uint::<U215>::MIN,
    balance: Price::MIN,
    amount_e8: Small::MIN,
    shown: CanonicalText(Price::MIN),
    hash: None,
  };
  let largest = Every {
    id: Uint::<U64>::MAX,
    tiny: Int::<U8>::MAX,
    small: Int::<U16>::MAX,
    int: Int::<U32>::MAX,
    big: Int::<U64>::MAX,
    tiny_unsigned: Uint::<U8>::MAX,
    small_unsigned: Uint::<U16>::MAX,
    int_unsigned: Uint::<U32>::MAX,
    price: Price::MAX,
    whole: Uint::<U215>::MAX,
    balance: Price::MAX,
    amount_e8: Small::MAX,
    shown: CanonicalText(Price::MAX),
    hash: Some(H256::repeat_byte(0xa5)),
  };
  let rows = vec![smallest, largest];
  let written = diesel::insert_into(every::table)
    .values(rows.clone())
    .execute(connection);
  assert_eq!(written, Ok(2));
  let read = every::table
    .select(Every::as_select())
    .order(every::id)
    .load(connection);
  assert_eq!(read, Ok(rows));

  // A filter on a column of each kind finds the second row.
  macro_rules! above {
    ($($column:ident: $limit:expr;)+) => {$(
      let above: Vec<Price> = every::table
        .filter(every::$column.gt($limit))
        .select(every::price)
        .load(connection)
        .unwrap();
      assert_eq!(above, [Price::MAX], "{}", stringify!($column));
    )+};
  }
  above! {
    id: Uint::<U64>::MIN;
    tiny: Int::<U8>::ZERO;
    small_unsigned: Uint::<U16>::MIN;
    price: Price::ZERO;
    balance: OrderedBytes(Price::ZERO);
    amount_e8: Coefficient(Small::ZERO);
    shown: CanonicalText(Price::ZERO);
    hash: H256::repeat_byte(0);
  }

  // An addition in SQL.
  let step = Coefficient::<Small>::of("0.00000001");
  diesel::update(every::table.find(Uint::<U64>::MIN))
    .set(every::amount_e8.eq(every::amount_e8 + step))
    .execute(connection)
    .unwrap();
  let sum: Coefficient<Small> = every::table
    .find(Uint::<U64>::MIN)
    .select(every::amount_e8)
    .get_result(connection)
    .unwrap();
  assert_eq!(sum.text(), "-9999999999.99999998");
  // A typed cast to `Numeric` is `CAST(… AS decimal)` here, a `DECIMAL(10, 0)`: the server cuts the
  // coefficient of the largest amount to ten digits, with a warning that `diesel` does not show.
  let cut: Coefficient<Small> = every::table
    .find(Uint::<U64>::MAX)
    .select(every::amount_e8.cast::<Numeric>())
    .get_result(connection)
    .unwrap();
  assert_eq!(cut.text(), "99.99999999");
}

/// `diesel` hands a number over by the type of its column. For the other pairs of a column and a
/// schema the client library converts the value, and karat sees the type of the schema.
#[test]
fn a_column_that_the_schema_calls_by_another_type_is_converted() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (n DECIMAL(20, 8), b BIGINT, digits BIGINT, f FLOAT, \
       v VARCHAR(32), eleven VARCHAR(32), hash VARCHAR(32)); \
       INSERT INTO x VALUES (1234567890.12345678, 250000000, 12345678, 0.1, '12.50', \
       'abcdefghijk', REPEAT('a', 32))",
    )
    .unwrap();
  let connection = &mut client.connection;
  macro_rules! read {
    ($column:literal, $sql:ty => $ty:ty) => {
      sql::<$sql>(concat!("SELECT ", $column, " FROM x")).get_result::<$ty>(connection)
    };
  }

  // A number over a number is the value itself.
  let whole = read!("n", BigInt => Int<U64>);
  assert_eq!(unread(whole), DbError::Inexact);
  let coefficient = read!("b", Numeric => Coefficient<Small>);
  assert_eq!(coefficient.unwrap().text(), "2.5");
  assert_eq!(
    unread(read!("b", Numeric => Price)),
    DbError::UnexpectedType
  );
  let short = read!("f", Float => Rounded<Cents, Up>);
  assert_eq!(short.unwrap().text(), "0.1");
  // But for a `Double`: this is 0.10000000149011612, and a `DECIMAL` loses digits.
  let long = read!("f", Double => Rounded<Cents, Up>);
  assert_eq!(long.unwrap().text(), "0.11");
  let float = read!("n", Double => Rounded<Small, HalfEven>);
  assert_eq!(float.unwrap().text(), "1234567890.1234567");
  // An integer is a float first under a `Double`, and then no integer to karat.
  let whole = read!("b", Double => Rounded<Cents, Up>);
  assert_eq!(whole.unwrap().text(), "250000000");

  // The characters of a text or of a number as bytes, and a number as a text.
  let hash = read!("hash", Binary => H256);
  assert_eq!(hash.unwrap(), H256::repeat_byte(b'a'));
  let digits = read!("digits", Binary => OrderedBytes<Uint<U64>>);
  let characters = Uint::<U64>::new(3_544_952_156_018_063_160);
  assert_eq!(digits.unwrap(), OrderedBytes(characters));
  let length = read!("digits", Binary => OrderedBytes<Price>);
  assert_eq!(unread(length), DbError::Length);
  let scale = read!("eleven", Binary => OrderedBytes<Price>);
  assert_eq!(unread(scale), DbError::Scale);
  // The coefficient of 2.5.
  let text = read!("b", Text => CanonicalText<Price>);
  assert_eq!(text.unwrap().text(), "250000000");
  let price = read!("v", Numeric => Price);
  assert_eq!(price.unwrap().text(), "12.5");
  // Under an integer type the client library of MySQL reads the digits of a text up to the first
  // other character.
  let cut = read!("v", BigInt => Int<U64>);
  assert_eq!(cut.unwrap(), Int::<U64>::new(12));
  let cut = read!("v", BigInt => Coefficient<Small>);
  assert_eq!(cut.unwrap().text(), "0.00000012");
}

/// `diesel` does not tell bytes from a text with a binary collation.
#[test]
fn a_blob_is_read_as_a_text() {
  let client = &mut connect();
  let blob = "SELECT CAST('1.5' AS BINARY)";
  let read: CanonicalText<Price> = one(client, blob, &[]).unwrap();
  assert_eq!(read.text(), "1.5");
}

/// Nor a text from bytes: through a schema the bytes of a `VARBINARY` have the code of a text.
#[test]
fn a_text_is_read_as_bytes() {
  let client = &mut connect();
  let text = "SELECT REPEAT('a', 32)";
  let read: H256 = one(client, text, &[]).unwrap();
  assert_eq!(read, H256::repeat_byte(b'a'));
  // A decimal refuses them by their length.
  assert_eq!(
    unread(one::<OrderedBytes<Price>>(client, text, &[])),
    DbError::Length
  );
}

#[test]
fn dynamic_decimal_round_trip_and_errors() {
  type D18 = DynamicDecimal<U18, i64>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type D65 = DynamicDecimal<U65, Int<U256>>;
  type DynGrow = GrowingDecimal<U4096>;

  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE dyn_num (v DECIMAL(20, 4), wide DECIMAL(65, 10))",
    )
    .unwrap();

  let p1234 = D18::from_parts(123_400, 4).unwrap();
  let big_text = format!("{}.{}", "9".repeat(55), "0".repeat(10));
  let big = D65::parse(&big_text).unwrap();
  client
    .execute("INSERT INTO dyn_num VALUES (?, ?)", &[&p1234, &big])
    .unwrap();

  let read_v: D18 = one(client, "SELECT v FROM dyn_num", &[]).unwrap();
  let read_wide: D65 = one(client, "SELECT wide FROM dyn_num", &[]).unwrap();
  let read_grow: DynGrow = one(client, "SELECT wide FROM dyn_num", &[]).unwrap();
  assert_eq!(read_v.into_parts(), (123_400, 4));
  assert_eq!(read_wide.to_string(), big_text);
  assert_eq!(read_grow.to_string(), big_text);

  let null_back: Option<D18> = sql::<Nullable<Numeric>>("SELECT CAST(NULL AS DECIMAL(10, 2))")
    .get_result(&mut client.connection)
    .unwrap();
  assert_eq!(null_back, None);

  assert_eq!(
    unread(one::<U18Dec>(client, "SELECT CAST(-1.25 AS DECIMAL(10, 2))", &[])),
    DbError::Negative
  );
  assert_eq!(
    unread(one::<D18>(
      client,
      "SELECT ?",
      &[&D18::from_parts(1, -1).unwrap()]
    )),
    DbError::Scale
  );
  assert_eq!(
    unread(one::<D18>(
      client,
      "SELECT ?",
      &[&D18::from_parts(1, 31).unwrap()]
    )),
    DbError::ScaleTooLarge
  );
  assert_eq!(
    unread(one::<DynGrow>(
      client,
      "SELECT ?",
      &[&DynGrow::parse(&"9".repeat(66)).unwrap()]
    )),
    DbError::OutOfRange
  );
}

// The type of a column holds every value of the integer, or the query does not compile.
assert_not_impl_any!(DynamicDecimal<U66, Int<U256>>: ToSql<Numeric, Db>);
assert_impl_all!(GrowingDecimal<U4096>: ToSql<Numeric, Db>, FromSql<Numeric, Db>);
assert_impl_all!(Uint<U7>: ToSql<TinyInt, Db>, ToSql<Unsigned<TinyInt>, Db>);
assert_not_impl_any!(Uint<U8>: ToSql<TinyInt, Db>);
assert_not_impl_any!(Uint<U16>: ToSql<SmallInt, Db>, ToSql<Unsigned<TinyInt>, Db>);
assert_not_impl_any!(Uint<U32>: ToSql<Integer, Db>, ToSql<Unsigned<SmallInt>, Db>);
assert_not_impl_any!(Uint<U64>: ToSql<BigInt, Db>, ToSql<Unsigned<Integer>, Db>);
assert_impl_all!(Uint<U63>: ToSql<BigInt, Db>, ToSql<Unsigned<BigInt>, Db>, ToSql<Numeric, Db>);
assert_impl_all!(NonZeroUint<U64>: ToSql<Unsigned<BigInt>, Db>, ToSql<Numeric, Db>);
assert_not_impl_any!(Int<U7>: AsExpression<Unsigned<TinyInt>>, AsExpression<Unsigned<BigInt>>);
assert_not_impl_any!(Price: AsExpression<Unsigned<BigInt>>, AsExpression<TinyInt>);
assert_not_impl_any!(Coefficient<Small>: AsExpression<Unsigned<BigInt>>);
// 31 fraction digits, 66 digits, and an integer of 78 digits: no `DECIMAL` holds them.
assert_not_impl_any!(Decimal<U30, U31>: ToSql<Numeric, Db>);
assert_not_impl_any!(Decimal<U40, U26>: ToSql<Numeric, Db>);
assert_not_impl_any!(Scaled<Decimal<U30, U31>>: ToSql<Numeric, Db>);
assert_not_impl_any!(Rounded<Decimal<U40, U26>, Up>: ToSql<Numeric, Db>);
assert_not_impl_any!(Uint<U216>: ToSql<Numeric, Db>);
assert_not_impl_any!(u256: ToSql<Numeric, Db>);
