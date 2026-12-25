//! karat's floats on SQLite, through `sqlx`, in a database in memory.
#![cfg(feature = "sqlx-sqlite")]

use karat::{aliases::f128, f80};
use karat_db_tests::client::{
  assert_unexpected_null,
  sqlite::{Bind, Client, Read, all, assert_type_refused, connect, insert, one},
  unread,
};
use sqlx::{Decode, Encode, Sqlite, Type};
use static_assertions::assert_not_impl_any;

#[path = "rows/floats.rs"]
mod rows;
#[path = "rows/sqlite_floats.rs"]
mod server;

// `f80` and `f128` have values that no column of floats holds. Their text has a column.
assert_not_impl_any!(f80: Type<Sqlite>, Encode<'static, Sqlite>, Decode<'static, Sqlite>);
assert_not_impl_any!(f128: Type<Sqlite>, Encode<'static, Sqlite>, Decode<'static, Sqlite>);
