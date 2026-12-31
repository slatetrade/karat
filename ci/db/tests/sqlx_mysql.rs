//! karat's types on MySQL and MariaDB, through `sqlx`, which has one driver for both.
#![cfg(feature = "sqlx-mysql")]

use karat::{
  Decimal, DynamicDecimal, GrowingDecimal, H256, HalfEven, Int, Rounded, Scaled, Uint, Up,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  traits::VariableScale,
  typenum::{U8, U11, U18, U26, U30, U31, U40, U64, U65, U66, U216, U256, U4096},
  u256,
};
use karat_db_tests::{
  Cents, Form, Price, Small,
  client::{
    assert_unexpected_null,
    mysql::{
      Bind, Client, Parameters, Storable, all, assert_comes_back, assert_finds_and_sorts,
      assert_tells_apart, assert_type_refused, connect, insert, one, raw, refusal, session,
    },
    unread,
  },
  mysql_code as code,
};
use sqlx::{Decode, Encode, Error, MySql, Row, Type, types::BigDecimal};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/mysql.rs"]
mod rows;

/// The index that a plan names.
fn index_of(client: &mut Client, plan: &str) -> Option<String> {
  client.rows(plan, &[]).unwrap()[0].try_get("key").unwrap()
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
  // A `FLOAT` has six digits here.
  client
    .batch_execute("CREATE TEMPORARY TABLE x (f FLOAT); INSERT INTO x VALUES (16777216)")
    .unwrap();
  let float: Rounded<Cents, HalfEven> = raw(client, "SELECT f FROM x").unwrap();
  assert_eq!(float.text(), "16777200");
  let id: Int<U64> = raw(client, "SELECT -5").unwrap();
  assert_eq!(id, Int::<U64>::new(-5));
}

/// Bytes are no text to `sqlx`, which looks at the character set of the column.
#[test]
fn a_blob_is_no_text() {
  assert_type_refused::<CanonicalText<Price>>(&mut connect(), "SELECT CAST('1.5' AS BINARY)");
}

/// Nor is a text bytes.
#[test]
fn a_text_is_no_bytes() {
  let client = &mut connect();
  client
    .batch_execute(
      "CREATE TEMPORARY TABLE x (t TEXT); \
       INSERT INTO x VALUES ('0123456789abcdef0123456789abcdef')",
    )
    .unwrap();
  assert_type_refused::<H256>(client, "SELECT t FROM x");
  assert_type_refused::<OrderedBytes<Price>>(client, "SELECT t FROM x");
}

/// `YEAR` is no number to `sqlx`, although its `u64` is compatible with it.
#[test]
fn a_year_is_no_number() {
  let client = &mut connect();
  client
    .batch_execute("CREATE TEMPORARY TABLE x (yr YEAR); INSERT INTO x VALUES (2024)")
    .unwrap();
  assert_type_refused::<Price>(client, "SELECT yr FROM x");
  assert_type_refused::<Rounded<Price, HalfEven>>(client, "SELECT yr FROM x");
  assert_type_refused::<Int<U64>>(client, "SELECT yr FROM x");
  assert_type_refused::<Uint<U64>>(client, "SELECT yr FROM x");
  assert_type_refused::<Coefficient<Small>>(client, "SELECT yr FROM x");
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

  assert_eq!(
    one::<Option<D18>>(client, "SELECT CAST(NULL AS DECIMAL(10, 2))", &[]).unwrap(),
    None
  );

  // Refusals: negative into unsigned, negative scale, scale > 30, > 65 digits on GrowingDecimal.
  assert_eq!(
    unread(one::<U18Dec>(client, "SELECT CAST(-1.25 AS DECIMAL(10, 2))", &[])),
    DbError::Negative
  );
  let mut q = sqlx::query::<MySql>("SELECT ?");
  let err = q.try_bind(D18::from_parts(1, -1).unwrap()).unwrap_err();
  assert_eq!(DbError::find(&*err), Some(DbError::Scale));
  let mut q = sqlx::query::<MySql>("SELECT ?");
  let err = q.try_bind(D18::from_parts(1, 31).unwrap()).unwrap_err();
  assert_eq!(DbError::find(&*err), Some(DbError::ScaleTooLarge));
  let mut q = sqlx::query::<MySql>("SELECT ?");
  let err = q
    .try_bind(DynGrow::parse(&"9".repeat(66)).unwrap())
    .unwrap_err();
  assert_eq!(DbError::find(&*err), Some(DbError::OutOfRange));
}

// 31 fraction digits, 66 digits, and an integer of 78 digits: no `DECIMAL` holds them.
assert_not_impl_any!(DynamicDecimal<U66, Int<U256>>: Type<MySql>);
assert_impl_all!(GrowingDecimal<U4096>: Type<MySql>, Encode<'static, MySql>, Decode<'static, MySql>);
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
