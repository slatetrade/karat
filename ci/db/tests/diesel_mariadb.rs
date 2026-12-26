//! karat's types on MariaDB, through `diesel`, which has a backend of its own for it.
#![cfg(feature = "diesel-mariadb")]

use diesel::{mariadb::Mariadb as Db, result::Error};
use karat_db_tests::diesel_client::{
  assert_unexpected_null,
  mariadb::{
    Bind, Client, Parameters, Storable, all, assert_comes_back, assert_finds_and_sorts,
    assert_tells_apart, assert_type_refused, connect, insert, one, refusal, session,
  },
  unread,
};

#[path = "rows/mysql.rs"]
mod rows;
#[path = "rows/diesel_mysql.rs"]
mod schema;
#[path = "rows/diesel_sum.rs"]
mod sum;

use schema::index_of;

/// The codes of MariaDB's errors, as `kind_or_state` gives them.
mod code {
  pub const CHECK_VIOLATION: [&str; 1] = ["check"];
  pub const DATA_OUT_OF_RANGE: &str = "22003";
  pub const DATA_TOO_LONG: &str = "22001";
  // `diesel`'s `batch_execute` reports `DatabaseErrorKind::Unknown` and only sets the SQLSTATE.
  pub const DUPLICATE_ENTRY: &str = "23000";
  pub const OUT_OF_RANGE: &str = "22003";
  pub const TRUNCATED_WRONG_VALUE: &str = "22007";
  pub const WRONG_VALUE_FOR_FIELD: &str = "22007";
}
