//! karat's types on SQLite, through `sqlx`, in a database in memory.
#![cfg(feature = "sqlx-sqlite")]

use karat::{
  Decimal, Int, Rounded, Scaled, Uint, Up,
  db::{CanonicalText, Coefficient, OrderedBytes},
  typenum::{U8, U11, U64, U65},
  u256,
};
use karat_db_tests::{
  Form, Price,
  client::{
    assert_unexpected_null,
    sqlite::{
      Bind, Client, Parameters, all, assert_comes_back, assert_finds_and_sorts, assert_tells_apart,
      assert_type_refused, connect, insert, one, raw, refusal, session,
    },
    unread,
  },
  sqlite_code as code,
};
use sqlx::{Decode, Encode, Sqlite, Type};
use static_assertions::{assert_impl_all, assert_not_impl_any};

#[path = "rows/sqlite.rs"]
mod rows;

#[test]
fn raw_sql_reads_bytes() {
  let one = "SELECT x'0008800000000005F5E100'";
  let read: OrderedBytes<Price> = raw(&mut connect(), one).unwrap();
  assert_eq!(read.text(), "1");
}

// SQLite has no type for a decimal, nor for an integer that an `i64` does not hold.
assert_not_impl_any!(Price: Type<Sqlite>, Encode<'static, Sqlite>, Decode<'static, Sqlite>);
assert_not_impl_any!(Scaled<Price>: Type<Sqlite>);
assert_not_impl_any!(Rounded<Price, Up>: Encode<'static, Sqlite>);
assert_impl_all!(Rounded<Price, Up>: Type<Sqlite>, Decode<'static, Sqlite>);
assert_not_impl_any!(Uint<U64>: Type<Sqlite>, Encode<'static, Sqlite>);
assert_not_impl_any!(Int<U65>: Type<Sqlite>, Encode<'static, Sqlite>);
assert_not_impl_any!(u256: Type<Sqlite>);
// 19 digits are read, as a sum can have them, and never written.
type Longer = Coefficient<Decimal<U11, U8>>;
assert_not_impl_any!(Longer: Encode<'static, Sqlite>);
assert_impl_all!(Longer: Type<Sqlite>, Decode<'static, Sqlite>);
// Neither a scale of its own nor an integer has a coefficient.
assert_not_impl_any!(Coefficient<Scaled<Price>>: Type<Sqlite>);
assert_not_impl_any!(Coefficient<Uint<U64>>: Type<Sqlite>);
assert_not_impl_any!(OrderedBytes<Scaled<Price>>: Type<Sqlite>);
assert_not_impl_any!(CanonicalText<Scaled<Price>>: Type<Sqlite>);
