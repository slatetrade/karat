//! karat's types on PostgreSQL, through `sqlx`: what the server does with them through every
//! driver, and what only this driver does.
#![cfg(feature = "sqlx-postgres")]

use core::fmt::Debug;

use karat::{
  B256, Decimal, Down, DynamicDecimal, FixedBits, GrowableDecimal, H256, HalfEven, Int, NonZeroInt,
  NonZeroUint, Rounded, Saturating, Scaled, Uint, Up, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{U2, U8, U10, U11, U12, U16, U18, U32, U63, U64, U65, U76, U256, U4096},
  u15, u31, u63, u256,
};
use karat_db_tests::{
  Cents, Form, Price, Small,
  client::{
    assert_unexpected_null,
    postgres::{
      Bind, Client, Parameters, Read, Storable, all, assert_type_refused, connect, insert, one,
      raw, refusal, unchecked,
    },
    unread,
  },
  postgres_code as code, texts,
};
use sqlx::{Decode, Encode, Postgres, Row as _, Type, types::Text};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/postgres.rs"]
mod rows;

/// Each type that has a form here, alone and in an array, by a parameter of the type that `sqlx`
/// names for it.
#[test]
fn every_type_and_its_array_come_back() {
  fn check<T>(client: &mut Client, value: T)
  where
    T: Bind + Read + PartialEq + Debug,
    Vec<Option<T>>: Bind + Read,
  {
    let read: T = one(client, "SELECT ?", &[&value]).unwrap();
    assert_eq!(read, value);
    let list = vec![Some(value), None];
    let read: Vec<Option<T>> = one(client, "SELECT ?", &[&list]).unwrap();
    assert_eq!(read, list);
  }

  let client = &mut connect();
  let shown: Scaled<Price> = "-1.500".parse().unwrap();
  check(client, Price::MIN);
  check(client, shown);
  check(client, Rounded::<Price, HalfEven>::new(Price::MIN));
  check(client, Rounded::<Scaled<Price>, HalfEven>::new(shown));
  check(client, u15::MAX);
  check(client, u31::MAX);
  check(client, u63::MAX);
  check(client, Uint::<U64>::MAX);
  check(client, u256::MAX);
  check(client, Int::<U16>::MIN);
  check(client, Int::<U32>::MIN);
  check(client, Int::<U64>::MIN);
  check(client, Int::<U65>::MIN);
  check(client, NonZeroUint::<U63>::MAX);
  check(client, NonZeroInt::<U64>::MIN);
  check(client, B256::repeat_byte(0x5a));
  check(client, H256::repeat_byte(0xa5));
  check(client, FixedBits::from_uint(Uint::<U12>::MAX));
  check(client, Wrapping(u31::MAX));
  check(client, Saturating(Int::<U64>::MIN));
  check(client, OrderedBytes(Price::MIN));
  check(client, CanonicalText(Price::MIN));
  check(client, Coefficient(Small::MIN));

  // Storages on the heap.
  type Boxed = Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>;
  type BoxedUint = Uint<U256, Box<[u64; 4]>>;
  check(client, "-2.5".parse::<Boxed>().unwrap());
  let largest = u256::MAX.to_string();
  check(client, largest.parse::<BoxedUint>().unwrap());
}

#[test]
fn dynamic_decimal_round_trip_and_errors() {
  type D18 = DynamicDecimal<U18, i64>;
  type D2 = DynamicDecimal<U2, i8>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type DynBoxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type DynGrow = GrowableDecimal<U4096>;

  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE dyn_num (v numeric, fixed_col numeric(10, 2))")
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

  let list = vec![Some(p1234), None, Some(z00)];
  let list_back: Vec<Option<D18>> = one(client, "SELECT ?", &[&list]).unwrap();
  assert_eq!(list_back[0].unwrap().into_parts(), (123_400, 4));
  assert_eq!(list_back[1], None);
  assert_eq!(list_back[2].unwrap().into_parts(), (0, 2));

  assert_eq!(
    one::<Option<D18>>(client, "SELECT NULL::numeric", &[]).unwrap(),
    None
  );

  // Box-backed and GrowableDecimal (including > 308 digits).
  let boxed = DynBoxed::parse("-12.3400").unwrap();
  let boxed_back: DynBoxed = one(client, "SELECT ?", &[&boxed]).unwrap();
  assert_eq!(boxed_back.to_string(), "-12.3400");
  assert_eq!(boxed_back.scale(), 4);

  let wide_text = format!("{}.{}", "9".repeat(350), "0".repeat(50));
  let wide = DynGrow::parse(&wide_text).unwrap();
  let wide_back: DynGrow = one(client, "SELECT ?", &[&wide]).unwrap();
  assert_eq!(wide_back.to_string(), wide_text);
  assert_eq!(wide_back.scale(), 50);

  let raw_val: D18 = raw(client, "SELECT 12.3400::numeric").unwrap();
  assert_eq!(raw_val.into_parts(), (123_400, 4));
  let raw_tiny: D18 = raw(client, &format!("SELECT 0.{}1::numeric", "0".repeat(4_999))).unwrap();
  assert_eq!(raw_tiny.into_parts(), (1, 5_000));

  // Refusals.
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
  let mut q = sqlx::query::<Postgres>("SELECT $1");
  let err = q.try_bind(D18::from_parts(1, -1).unwrap()).unwrap_err();
  assert_eq!(DbError::find(&*err), Some(DbError::Scale));
  let mut q = sqlx::query::<Postgres>("SELECT $1");
  let err = q.try_bind(D18::from_parts(1, 16_384).unwrap()).unwrap_err();
  assert_eq!(DbError::find(&*err), Some(DbError::ScaleTooLarge));
}

/// `sqlx` says which type a parameter has: for an integer the narrowest that holds the whole type.
#[test]
fn a_parameter_names_its_type() {
  let client = &mut connect();
  let named: [(&dyn Bind, &str); 12] = [
    (&u15::MAX, "smallint"),
    (&Int::<U16>::MAX, "smallint"),
    (&u31::MAX, "integer"),
    (&Int::<U32>::MAX, "integer"),
    (&u63::MAX, "bigint"),
    (&Int::<U64>::MAX, "bigint"),
    (&Uint::<U64>::MAX, "numeric"),
    (&Price::MAX, "numeric"),
    (&Coefficient(Small::MAX), "bigint"),
    (&OrderedBytes(Price::MAX), "bytea"),
    (&CanonicalText(Price::MAX), "text"),
    (&H256::repeat_byte(1), "bytea"),
  ];
  for (value, name) in named {
    let ty: String = one(client, "SELECT pg_typeof(?)::text", &[value]).unwrap();
    assert_eq!(ty, name, "{value:?}");
  }
}

/// And the server converts the value to the type of the column.
#[test]
fn a_parameter_becomes_the_type_of_its_column() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x \
       (i integer, b bigint, r real, d double precision, n numeric(18, 8), t text, y bytea)",
    )
    .unwrap();
  let converted: [(&dyn Bind, &str, &str); 9] = [
    (&Price::of("1.5"), "i", "2"),
    (&Price::of("1.5"), "r", "1.5"),
    (&Price::of("1.5"), "d", "1.5"),
    // One more than the largest integer that a `real` counts to without a gap.
    (&u31::new(16_777_217), "r", "1.6777216e+07"),
    (&Price::of("1.5"), "t", "1.50000000"),
    // As coefficients these are 0.00000003 and 0.00000012.
    (&Small::of("2.5"), "b", "3"),
    (&Small::of("12"), "b", "12"),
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
  let refused: [(&dyn Bind, &str); 6] = [
    (&Price::of("1.5"), "y"),
    (&OrderedBytes::<Price>::of("1"), "b"),
    (&OrderedBytes::<Price>::of("1"), "n"),
    (&CanonicalText::<Small>::of("12"), "b"),
    (&CanonicalText::<Small>::of("12"), "n"),
    (&CanonicalText::<Small>::of("12"), "y"),
  ];
  for (value, column) in refused {
    let sql = format!("INSERT INTO x ({column}) VALUES (?)");
    let result = client.execute(&sql, &[value]);
    assert_eq!(
      refusal(result),
      code::DATATYPE_MISMATCH,
      "{value:?} in {column}"
    );
  }

  // What a plain decimal leaves in the column of a text or of a coefficient.
  let text = one::<CanonicalText<Price>>(client, "SELECT '1.50000000'::text", &[]);
  assert_eq!(unread(text), DbError::NotCanonical);
  let wholes = "SELECT * FROM (VALUES (3::bigint), (12)) AS x (a) ORDER BY a";
  let wholes: Vec<Coefficient<Small>> = all(client, wholes, &[]).unwrap();
  assert_eq!(texts(&wholes), ["0.00000003", "0.00000012"]);
}

/// A `Uint` of 64 bits is a `numeric`, for which the server casts every identifier of a `bigint`.
#[test]
fn an_index_of_a_bigint_serves_63_bits() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (id bigint PRIMARY KEY); \
       INSERT INTO x SELECT generate_series(1, 1000); ANALYZE x; SET enable_seqscan = off",
    )
    .unwrap();
  let found = "SELECT count(*) FROM x WHERE id = ?";
  let identifiers: [(&dyn Bind, bool); 2] = [(&u63::new(5), true), (&Uint::<U64>::new(5), false)];
  for (id, has_index) in identifiers {
    assert_eq!(one::<i64>(client, found, &[id]).unwrap(), 1);
    let plan: Vec<String> = all(client, &format!("EXPLAIN {found}"), &[id]).unwrap();
    let by_index = plan.iter().any(|line| line.contains("Index Cond"));
    assert_eq!(by_index, has_index, "{plan:?}");
  }
}

/// `sqlx` names the parameter a `bigint`, so it needs no cast beside a `sum`, which is a `numeric`.
#[test]
fn a_coefficient_beside_a_sum_needs_no_cast() {
  let client = &mut connect();
  let cents = "(VALUES (250000000::bigint), (11400000000)) AS x (a)";
  let step = Coefficient::<Small>::of("0.00000001");
  let sum = format!("SELECT sum(a) + ? FROM {cents}");
  let sum: Coefficient<Small> = one(client, &sum, &[&step]).unwrap();
  assert_eq!(sum.text(), "116.50000001");
  let above = format!("SELECT sum(a) > ? FROM {cents}");
  assert!(one::<bool>(client, &above, &[&step]).unwrap());
}

/// A kept statement has the types that its parameters had first, and `sqlx` does not compare them.
/// The eight bytes of the `bigint` 1250 are a zero with 1250 fraction digits, as a `numeric`.
#[test]
fn a_kept_statement_keeps_the_types_of_its_parameters() {
  let mut client = connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (a numeric)")
    .unwrap();
  let Client {
    connection,
    runtime,
  } = &mut client;
  let sql = "INSERT INTO x VALUES ($1)";
  let first = sqlx::query(sql)
    .bind(Price::of("1.5"))
    .execute(&mut *connection);
  runtime.block_on(first).unwrap();
  let second = sqlx::query(sql).bind(1250_i64).execute(&mut *connection);
  runtime.block_on(second).unwrap();
  let stored: Vec<Price> = all(&mut client, "SELECT a FROM x ORDER BY a", &[]).unwrap();
  assert_eq!(texts(&stored), ["0", "1.5"]);
}

/// `raw_sql` asks for the text format, in which `sqlx` gives a number and a text, and no bytes.
#[test]
fn the_text_format_is_read_but_for_bytes() {
  let client = &mut connect();
  macro_rules! check {
    ($($ty:ty: $value:literal => $text:literal;)+) => {$(
      let read: $ty = raw(client, concat!("SELECT ", $value)).unwrap();
      assert_eq!(read.text(), $text);
    )+};
  }
  check! {
    Price: "(-1.5)::numeric(20, 8)" => "-1.5";
    Rounded<Cents, Up>: "0.01::real" => "0.01";
    Rounded<Cents, Down>: "0.01::double precision" => "0.01";
    CanonicalText<Price>: "'1.5'::text" => "1.5";
    Coefficient<Small>: "250000000::bigint" => "2.5";
    Coefficient<Small>: "sum(a) FROM (VALUES (250000000::bigint), (11400000000)) AS x (a)"
      => "116.5";
  }
  let id: Int<U64> = raw(client, "SELECT (-5)::bigint").unwrap();
  assert_eq!(id, Int::<U64>::new(-5));
  let shown: Scaled<Price> = raw(client, "SELECT 1.500").unwrap();
  assert_eq!(shown.to_string(), "1.500");
  let list = "SELECT ARRAY[1.5, NULL, -5]::numeric[]";
  let list: Vec<Option<Price>> = raw(client, list).unwrap();
  assert_eq!(list, [Some(Price::of("1.5")), None, Some(Price::of("-5"))]);
  let list: Vec<CanonicalText<Price>> = raw(client, "SELECT ARRAY['1.5', '-5']").unwrap();
  assert_eq!(texts(&list), ["1.5", "-5"]);

  let amount = raw::<Coefficient<Small>>(client, "SELECT 12::numeric(18, 8)");
  assert_eq!(unread(amount), DbError::UnexpectedType);
  let special = raw::<Price>(client, "SELECT 'NaN'::numeric");
  assert_eq!(unread(special), DbError::NotANumber);
  let special = raw::<Price>(client, "SELECT '-Infinity'::numeric");
  assert_eq!(unread(special), DbError::Infinity);

  let bytes = raw::<H256>(client, "SELECT '\\x01'::bytea").expect_err("no bytes in this format");
  assert!(bytes.to_string().contains("simple query"), "{bytes}");
}

/// An element of an array has the OID of its domain, and is still the number under it.
#[test]
fn a_domain_is_the_type_under_it() {
  let client = &mut connect();
  client
    .batch_execute("CREATE DOMAIN pg_temp.price AS numeric(20, 8)")
    .unwrap();
  let read: Price = one(client, "SELECT 1.5::pg_temp.price", &[]).unwrap();
  assert_eq!(read.text(), "1.5");
  let list = "SELECT ARRAY[1.5, -5]::pg_temp.price[]";
  let list: Vec<Price> = unchecked(client, list).unwrap();
  assert_eq!(texts(&list), ["1.5", "-5"]);
}

/// A `NULL` is asked for before its type. And a value that cannot be written is a `DbError`, which
/// `try_bind` hands over, while `bind` keeps only its sentence.
#[test]
fn the_errors_of_the_driver() {
  let mut client = connect();
  assert_unexpected_null(one::<Price>(&mut client, "SELECT NULL::bigint", &[]));

  let shown = Scaled::new(Price::of("1.5"), 16_384);
  let mut query = sqlx::query::<Postgres>("SELECT $1");
  let error = query.try_bind(shown).expect_err("a scale above 16383");
  assert_eq!(DbError::find(&*error), Some(DbError::ScaleTooLarge));

  let query = sqlx::query("SELECT $1").bind(shown);
  let sent = client
    .runtime
    .block_on(query.execute(&mut client.connection));
  let error = sent.expect_err("a scale above 16383");
  assert_eq!(DbError::find(&error), None);
  let sentence = DbError::ScaleTooLarge.to_string();
  assert!(error.to_string().contains(&sentence), "{error}");
}

/// `sqlx`'s own `Text` reads each spelling of a decimal, of which `=` finds one.
#[test]
fn a_text_of_the_driver_takes_every_spelling() {
  let client = &mut connect();
  let read: Text<Price> = one(client, "SELECT '1.50'::text", &[]).unwrap();
  assert_eq!(read.0.text(), "1.5");
  let equal = "SELECT '1.50'::text = ?";
  assert!(!one::<bool>(client, equal, &[&Text(Price::of("1.5"))]).unwrap());
}

/// A name reads the last of the columns that have it, without an error.
#[test]
fn a_name_reads_the_last_column_that_has_it() {
  let client = &mut connect();
  let (first, last) = (
    OrderedBytes(Price::of("2.5")),
    OrderedBytes(Price::of("1.5")),
  );
  let rows = client
    .rows("SELECT ? AS balance, ? AS balance", &[&first, &last])
    .unwrap();
  let read: OrderedBytes<Price> = rows[0].try_get("balance").unwrap();
  assert_eq!(read, last);
}

// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: Encode<'static, Postgres>);
assert_impl_all!(Longer: Type<Postgres>, Decode<'static, Postgres>);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: Type<Postgres>);
assert_not_impl_any!(Coefficient<Uint<U64>>: Type<Postgres>);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: Type<Postgres>);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: Type<Postgres>);
