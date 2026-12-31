//! karat's types on PostgreSQL, through `diesel`: what the server does with them through every
//! driver, and what only this driver does.
#![cfg(feature = "diesel-postgres")]

use core::ops::Bound;

use diesel::{
  deserialize::FromSql,
  dsl::{max, sql},
  expression::AsExpression,
  pg::Pg,
  prelude::*,
  serialize::ToSql,
  sql_types::{
    Array, BigInt, Binary, Bool, Double, Float, Integer, Nullable, Numeric, Range, SmallInt,
    SqlOrd, Text,
  },
};
use karat::{
  B256, Decimal, DynamicDecimal, FixedBits, GrowingDecimal, H256, HalfEven, Int, NonZeroInt,
  NonZeroUint, Rounded, Saturating, Scaled, Uint, Up, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  traits::VariableScale,
  typenum::{U2, U8, U10, U11, U12, U15, U16, U18, U32, U64, U65, U76, U256, U4096},
  u15, u31, u63, u256,
};
use karat_db_tests::{
  Form, Price, Small, VALUES,
  diesel_client::{
    assert_unexpected_null,
    postgres::{
      Bind, Client, Parameters, Read, Storable, all, assert_type_refused, connect, insert, one,
      refusal,
    },
    unread,
  },
  postgres_code as code, postgres_column, texts,
};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/postgres.rs"]
mod rows;
#[path = "rows/diesel_sum.rs"]
mod sum;

diesel::table! {
  /// A column for each form.
  ledger (id) {
    id -> BigInt,
    price -> Numeric,
    balance -> Binary,
    amount_e8 -> BigInt,
    shown -> Text,
    reserve -> Nullable<Binary>,
  }
}

diesel::table! {
  /// The table `x` of one test, whose integer column this schema calls a `Numeric`.
  x (i) {
    i -> Nullable<Numeric>,
  }
}

/// A row, whose fields hold the forms, or the decimal itself with its form in the two attributes.
#[derive(Clone, Copy, Debug, PartialEq, Queryable, Selectable, Insertable)]
#[diesel(table_name = ledger, check_for_backend(Pg))]
struct Entry {
  id: u63,
  price: Price,
  #[diesel(serialize_as = OrderedBytes<Price>, deserialize_as = OrderedBytes<Price>)]
  balance: Price,
  #[diesel(serialize_as = Coefficient<Small>, deserialize_as = Coefficient<Small>)]
  amount_e8: Small,
  shown: CanonicalText<Price>,
  reserve: Option<OrderedBytes<Price>>,
}

/// Each type that has a form here, to and from each type of `diesel` that it has, alone and in an
/// array.
#[test]
fn every_type_and_its_array_come_back() {
  let connection = &mut connect().connection;
  macro_rules! check {
    ($($value:expr => $($sql:ident),+;)+) => {$(
      let value = $value;
      let list = vec![Some($value), None];
      $(
        let query = diesel::select((&value).into_sql::<$sql>());
        let read = query.get_result(connection);
        assert_eq!(read.as_ref(), Ok(&value), "{}", stringify!($sql));
        let query = diesel::select((&list).into_sql::<Array<Nullable<$sql>>>());
        let read = query.get_result(connection);
        assert_eq!(read.as_ref(), Ok(&list), "{}", stringify!($sql));
      )+
    )+};
  }

  let shown: Scaled<Price> = "-1.500".parse().unwrap();
  check! {
    Price::MIN => Numeric;
    shown => Numeric;
    Rounded::<Price, HalfEven>::new(Price::MIN) => Numeric;
    Rounded::<Scaled<Price>, HalfEven>::new(shown) => Numeric;
    u15::MAX => SmallInt, Integer, BigInt, Numeric;
    Int::<U16>::MIN => SmallInt, Integer, BigInt, Numeric;
    u31::MAX => Integer, BigInt, Numeric;
    Int::<U32>::MIN => Integer, BigInt, Numeric;
    u63::MAX => BigInt, Numeric;
    Int::<U64>::MIN => BigInt, Numeric;
    Uint::<U64>::MAX => Numeric;
    Int::<U65>::MIN => Numeric;
    u256::MAX => Numeric;
    NonZeroUint::<U15>::MAX => SmallInt, Integer, BigInt, Numeric;
    NonZeroInt::<U64>::MIN => BigInt, Numeric;
    Wrapping(u31::MAX) => Integer;
    Saturating(Int::<U64>::MIN) => BigInt;
    B256::repeat_byte(0x5a) => Binary;
    H256::repeat_byte(0xa5) => Binary;
    FixedBits::from_uint(Uint::<U12>::MAX) => Binary;
    OrderedBytes(Price::MIN) => Binary;
    CanonicalText(Price::MIN) => Text;
    Coefficient(Small::MIN) => BigInt;
  }

  // Storages on the heap.
  type Boxed = Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>;
  type BoxedUint = Uint<U256, Box<[u64; 4]>>;
  let largest = u256::MAX.to_string();
  check! {
    "-2.5".parse::<Boxed>().unwrap() => Numeric;
    largest.parse::<BoxedUint>().unwrap() => Numeric;
  }
}

#[test]
fn dynamic_decimal_round_trip_and_errors() {
  type D18 = DynamicDecimal<U18, i64>;
  type D2 = DynamicDecimal<U2, i8>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type DynBoxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type DynGrow = GrowingDecimal<U4096>;

  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE dyn_num (v numeric, fixed_col numeric(10, 2))",
    )
    .unwrap();

  let p1234 = D18::from_parts(123_400, 4).unwrap();
  let z00 = D18::from_parts(0, 2).unwrap();
  client
    .execute("INSERT INTO dyn_num VALUES (?, ?)", &[&p1234, &p1234])
    .unwrap();
  let read_v: D18 = one(client, "SELECT v FROM dyn_num", &[]).unwrap();
  let read_fixed: D18 = one(client, "SELECT fixed_col FROM dyn_num", &[]).unwrap();
  assert_eq!(read_v.into_parts(), (123_400, 4));
  assert_eq!(read_fixed.into_parts(), (1234, 2));

  let conn = &mut client.connection;
  let list = vec![Some(p1234), None, Some(z00)];
  let list_back: Vec<Option<D18>> = diesel::select((&list).into_sql::<Array<Nullable<Numeric>>>())
    .get_result(conn)
    .unwrap();
  assert_eq!(list_back[0].unwrap().into_parts(), (123_400, 4));
  assert_eq!(list_back[1], None);
  assert_eq!(list_back[2].unwrap().into_parts(), (0, 2));

  let boxed = DynBoxed::parse("-12.3400").unwrap();
  let boxed_back: DynBoxed = diesel::select((&boxed).into_sql::<Numeric>())
    .get_result(conn)
    .unwrap();
  assert_eq!(boxed_back.to_string(), "-12.3400");
  assert_eq!(boxed_back.scale(), 4);

  let wide_text = format!("{}.{}", "9".repeat(350), "0".repeat(50));
  let wide = DynGrow::parse(&wide_text).unwrap();
  let wide_back: DynGrow = diesel::select((&wide).into_sql::<Numeric>())
    .get_result(conn)
    .unwrap();
  assert_eq!(wide_back.to_string(), wide_text);
  assert_eq!(wide_back.scale(), 50);

  let null_back: Option<D18> = sql::<Nullable<Numeric>>("SELECT NULL::numeric")
    .get_result(conn)
    .unwrap();
  assert_eq!(null_back, None);

  assert_eq!(
    unread(one::<D18>(client, "SELECT 'NaN'::numeric", &[])),
    DbError::NotANumber
  );
  assert_eq!(
    unread(one::<D18>(client, "SELECT 'Infinity'::numeric", &[])),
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
      &[&D18::from_parts(1, 16_384).unwrap()]
    )),
    DbError::ScaleTooLarge
  );
}

#[test]
fn a_row_is_written_and_read_by_the_query_builder() {
  let client = &mut connect();
  let table = format!(
    "CREATE TEMPORARY TABLE ledger (id bigint PRIMARY KEY, price numeric(20, 8) NOT NULL, {}, {}, \
     shown text NOT NULL, reserve bytea)",
    postgres_column::ordered_bytes("balance"),
    postgres_column::coefficient("amount_e8"),
  );
  client.batch_execute(&table).unwrap();
  let connection = &mut client.connection;

  // The rows 1 to 5 hold 9, 10, 100, -5 and 2.5.
  let entries: Vec<Entry> = (1..)
    .zip(VALUES)
    .map(|(id, text)| Entry {
      id: u63::new(id),
      price: Price::of(text),
      balance: Price::of(text),
      amount_e8: Small::of(text),
      shown: CanonicalText::of(text),
      reserve: (id > 2).then(|| OrderedBytes::of(text)),
    })
    .collect();
  let written = diesel::insert_into(ledger::table)
    .values(entries.clone())
    .execute(connection);
  assert_eq!(written, Ok(5));
  let read = ledger::table
    .select(Entry::as_select())
    .order(ledger::balance)
    .load(connection);
  let ascending = [3, 4, 0, 1, 2].map(|index| entries[index]).to_vec();
  assert_eq!(read, Ok(ascending));

  // A filter on each column finds the amounts above 9, but on the text, where none is above it.
  macro_rules! above_nine {
    ($column:ident: $nine:expr) => {{
      let above: Vec<Price> = ledger::table
        .filter(ledger::$column.gt($nine))
        .select(ledger::price)
        .order(ledger::price)
        .load(connection)
        .unwrap();
      texts(&above)
    }};
  }
  assert_eq!(above_nine!(price: Price::of("9")), ["10", "100"]);
  assert_eq!(
    above_nine!(balance: OrderedBytes::<Price>::of("9")),
    ["10", "100"]
  );
  assert_eq!(
    above_nine!(amount_e8: Coefficient::<Small>::of("9")),
    ["10", "100"]
  );
  assert!(above_nine!(shown: CanonicalText::<Price>::of("9")).is_empty());
  let two = ledger::price.eq_any([Price::of("9"), Price::of("2.5")]);
  let found: i64 = ledger::table
    .filter(two)
    .count()
    .get_result(connection)
    .unwrap();
  assert_eq!(found, 2);

  // `max` is there for a `Text`, by its characters, and for a `Numeric` only in SQL.
  let largest: Option<CanonicalText<Price>> = ledger::table
    .select(max(ledger::shown))
    .get_result(connection)
    .unwrap();
  assert_eq!(largest, Some(CanonicalText::of("9")));
  let largest: Option<Price> = ledger::table
    .select(sql::<Nullable<Numeric>>("max(price)"))
    .get_result(connection)
    .unwrap();
  assert_eq!(largest, Some(Price::of("100")));

  // A typed cast of a coefficient is a `Numeric` as the typed `sum` is, and the cast of an amount
  // to an integer is rounded by the server. Both read without an error. The row 5 holds 2.5.
  let cast: Price = ledger::table
    .find(u63::new(5))
    .select(ledger::amount_e8.cast::<Numeric>())
    .get_result(connection)
    .unwrap();
  assert_eq!(cast, Price::of("250000000"));
  let cast: Coefficient<Small> = ledger::table
    .find(u63::new(5))
    .select(ledger::price.fallible_cast::<BigInt>())
    .get_result(connection)
    .unwrap();
  assert_eq!(cast.text(), "0.00000003");

  // A write that asks for the balance it has read.
  let old = OrderedBytes::<Price>::of("9");
  let new = OrderedBytes::<Price>::of("8.5");
  for changed in [1, 0] {
    let row = ledger::table
      .filter(ledger::id.eq(u63::new(1)))
      .filter(ledger::balance.eq(old));
    let written = diesel::update(row)
      .set(ledger::balance.eq(new))
      .execute(connection);
    assert_eq!(written, Ok(changed));
  }
  // An addition in SQL.
  let step = Coefficient::<Small>::of("0.00000001");
  diesel::update(ledger::table.find(u63::new(1)))
    .set(ledger::amount_e8.eq(ledger::amount_e8 + step))
    .execute(connection)
    .unwrap();
  let sum: Coefficient<Small> = ledger::table
    .find(u63::new(1))
    .select(ledger::amount_e8)
    .get_result(connection)
    .unwrap();
  assert_eq!(sum.text(), "9.00000001");
}

/// A `COPY` sends no type with a value, and `diesel` panics where one of karat's types asks for
/// its OID.
#[test]
#[should_panic(expected = "zero oid")]
fn rows_of_a_copy_are_not_read() {
  let client = &mut connect();
  let table = format!(
    "CREATE TEMPORARY TABLE ledger (id bigint PRIMARY KEY, price numeric(20, 8) NOT NULL, {}, {}, \
     shown text NOT NULL, reserve bytea)",
    postgres_column::ordered_bytes("balance"),
    postgres_column::coefficient("amount_e8"),
  );
  client.batch_execute(&table).unwrap();
  let connection = &mut client.connection;
  let row = Entry {
    id: u63::new(1),
    price: Price::of("2.5"),
    balance: Price::of("2.5"),
    amount_e8: Small::of("2.5"),
    shown: CanonicalText::of("2.5"),
    reserve: None,
  };
  diesel::insert_into(ledger::table)
    .values(row)
    .execute(connection)
    .unwrap();
  let rows = diesel::copy_to(ledger::table)
    .load::<Entry, _>(connection)
    .unwrap();
  for entry in rows {
    let _ = entry;
  }
}

/// A statement in SQL has no schema: `bind` names the type of the value, and the server converts it
/// to that of the column.
#[test]
fn a_parameter_of_sql_query_becomes_the_type_of_its_column() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (i integer, b bigint, r real, d double precision, n numeric(18, 8), y bytea)",
    )
    .unwrap();
  let amount = Price::of("123456789012.12345678");
  let converted: [(&dyn Bind, &str, &str); 7] = [
    (&Price::of("1.5"), "i", "2"),
    // The nearest floats.
    (&u31::new(16_777_217), "r", "1.6777216e+07"),
    (&amount, "d", "123456789012.12346"),
    (&Price::of("1.5"), "d", "1.5"),
    // As a coefficient this is 0.00000003.
    (&Small::of("2.5"), "b", "3"),
    (&Coefficient::<Small>::of("2.5"), "b", "250000000"),
    // An amount that is `10^8` times too large.
    (&Coefficient::<Small>::of("2.5"), "n", "250000000.00000000"),
  ];
  for (value, column, stored) in converted {
    client.batch_execute("DELETE FROM x").unwrap();
    let sql = format!("INSERT INTO x ({column}) VALUES (?)");
    client.execute(&sql, &[value]).unwrap();
    let text: String = one(client, &format!("SELECT {column}::text FROM x"), &[]).unwrap();
    assert_eq!(text, stored, "{value:?} in {column}");
  }
  let refused = client.execute("INSERT INTO x (y) VALUES (?)", &[&Price::of("1.5")]);
  assert_eq!(refusal(refused), code::DATATYPE_MISMATCH);
  // The query builder converts no less where its schema names another type than the column has.
  client.batch_execute("DELETE FROM x").unwrap();
  let written = diesel::insert_into(x::table)
    .values(x::i.eq(Price::of("1.5")))
    .execute(&mut client.connection);
  assert_eq!(written, Ok(1));
  let text: String = one(client, "SELECT i::text FROM x", &[]).unwrap();
  assert_eq!(text, "2");
}

/// `diesel` keeps no statement in SQL, so the values that one text binds can have two types.
#[test]
fn a_statement_in_sql_has_the_types_of_its_own_values() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (n numeric)")
    .unwrap();
  let values: [&dyn Bind; 3] = [&Price::of("1.5"), &1250i64, &Int::<U16>::new(-5)];
  for value in values {
    client
      .execute("INSERT INTO x VALUES (?)", &[value])
      .unwrap();
  }
  let stored: Vec<String> = all(client, "SELECT n::text FROM x ORDER BY x.n", &[]).unwrap();
  assert_eq!(stored, ["-5", "1.50000000", "1250"]);
}

/// An element of an array has the OID of its domain, which does not say what the type under it is.
/// A value of a column has that of the type itself.
#[test]
fn an_array_over_a_domain_needs_a_cast() {
  let client = &mut connect();
  client
    .batch_execute("CREATE DOMAIN pg_temp.price AS numeric(20, 8)")
    .unwrap();
  let read: Price = one(client, "SELECT 1.5::pg_temp.price", &[]).unwrap();
  assert_eq!(read.text(), "1.5");
  let list = "SELECT ARRAY[1.5, -5]::pg_temp.price[]";
  assert_type_refused::<Vec<Price>>(client, list);
  let list: Vec<Price> = one(client, &format!("{list}::numeric[]"), &[]).unwrap();
  assert_eq!(texts(&list), ["1.5", "-5"]);
}

#[test]
fn a_range_is_written() {
  let connection = &mut connect().connection;
  for (end, inside) in [("2.5", false), ("2.50000001", true)] {
    let range = (
      Bound::Included(Price::of("1")),
      Bound::Excluded(Price::of(end)),
    );
    let query = sql::<Bool>("SELECT 2.5 <@ ").bind::<Range<Numeric>, _>(range);
    assert_eq!(query.get_result(connection), Ok(inside), "{end}");
  }
}

/// The error of a value lies in the box of `diesel`'s own, whether that one names it as its source
/// or not.
#[test]
fn an_error_lies_in_the_box() {
  let client = &mut connect();
  let shown = Scaled::new(Price::of("1.5"), 16_384);
  let written = one::<Scaled<Price>>(client, "SELECT ?", &[&shown]);
  let read = one::<Price>(client, "SELECT 1250::bigint", &[]);
  let typed = sql::<Numeric>("SELECT 1250::bigint").get_result::<Price>(&mut client.connection);
  // `diesel` names no source for the first two.
  assert_eq!(DbError::find(written.as_ref().unwrap_err()), None);
  assert_eq!(DbError::find(read.as_ref().unwrap_err()), None);
  assert!(DbError::find(typed.as_ref().unwrap_err()).is_some());
  assert_eq!(unread(written), DbError::ScaleTooLarge);
  assert_eq!(unread(read), DbError::UnexpectedType);
  assert_eq!(unread(typed), DbError::UnexpectedType);
}

// The schema decides: a value in a column of another type does not compile.
assert_not_impl_any!(Price: AsExpression<BigInt>, AsExpression<Double>, AsExpression<Text>);
assert_not_impl_any!(Price: FromSql<BigInt, Pg>, FromSql<Double, Pg>, FromSql<Text, Pg>);
assert_not_impl_any!(Rounded<Price, Up>: AsExpression<Double>, FromSql<BigInt, Pg>);
assert_impl_all!(Rounded<Price, Up>: FromSql<Float, Pg>, FromSql<Double, Pg>);
assert_not_impl_any!(u31: AsExpression<Float>, AsExpression<Double>, AsExpression<Text>);
assert_not_impl_any!(Coefficient<Small>: AsExpression<Integer>, AsExpression<Numeric>);
// So a typed `sum`, which can be `NULL`, is not compared with one.
assert_not_impl_any!(Coefficient<Small>: AsExpression<Nullable<Numeric>>);
// Nor does an integer that the column does not hold. Reading takes every width.
assert_not_impl_any!(Uint<U16>: ToSql<SmallInt, Pg>);
assert_not_impl_any!(Uint<U32>: ToSql<Integer, Pg>);
assert_not_impl_any!(Uint<U64>: ToSql<BigInt, Pg>);
assert_not_impl_any!(Int<U65>: ToSql<BigInt, Pg>);
assert_not_impl_any!(NonZeroUint<U64>: ToSql<BigInt, Pg>);
assert_impl_all!(Uint<U64>: FromSql<SmallInt, Pg>, FromSql<BigInt, Pg>, FromSql<Numeric, Pg>);
// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: ToSql<BigInt, Pg>);
assert_impl_all!(Longer: FromSql<BigInt, Pg>, FromSql<Numeric, Pg>);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: ToSql<BigInt, Pg>, FromSql<BigInt, Pg>);
assert_not_impl_any!(Coefficient<Uint<U64>>: ToSql<BigInt, Pg>, FromSql<BigInt, Pg>);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: ToSql<Binary, Pg>, FromSql<Binary, Pg>);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: ToSql<Text, Pg>, FromSql<Text, Pg>);
// `diesel` has no `max` and no `min` for these.
assert_not_impl_any!(Numeric: SqlOrd);
assert_not_impl_any!(Binary: SqlOrd);
// A range is not read: `diesel` asks for a trait that only its own types have.
assert_not_impl_any!((Bound<Price>, Bound<Price>): FromSql<Range<Numeric>, Pg>);
