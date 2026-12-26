//! The client of SQLite that `rusqlite` has, with the functions that the clients of the other
//! drivers have, so that a test reads the same through each of them.

use core::fmt::Debug;

use karat::db::DbError;
use rusqlite::{
  Connection, Error, Result, params_from_iter,
  types::{FromSql, ToSql, Type},
};

use crate::Form;

/// Why karat did not read what SQLite has, or did not write a value.
#[track_caller]
pub fn unread<T: Debug>(result: Result<T>) -> DbError {
  let error = result.expect_err("karat refuses the value");
  match DbError::find(&error) {
    Some(found) => found,
    None => panic!("not an error of karat's: {error:?}"),
  }
}

/// Asserts that a `NULL` is the driver's own error.
#[track_caller]
pub fn assert_unexpected_null<T: Debug>(result: Result<T>) {
  let error = result.expect_err("a NULL is no value");
  let is_null = matches!(error, Error::InvalidColumnType(_, _, Type::Null));
  assert!(is_null, "{error:?}");
}

/// A database of its own, in memory.
pub struct Client {
  /// The connection.
  pub connection: Connection,
}

/// Opens a database in memory.
pub fn connect() -> Client {
  let connection = Connection::open_in_memory();
  Client {
    connection: connection.expect("a database in memory"),
  }
}

/// A value that a statement binds.
pub trait Bind: ToSql + Debug {}

impl<T: ToSql + Debug> Bind for T {}

/// The values that a statement binds, in the order of its parameters.
pub type Parameters<'a> = &'a [&'a dyn Bind];

/// A type that the driver reads.
pub trait Read: FromSql {}

impl<T: FromSql> Read for T {}

/// A form of a decimal that the driver writes and reads.
pub trait Storable: Form + Bind + Read {}

impl<T: Form + Bind + Read> Storable for T {}

impl Client {
  /// Runs the statements in `sql`, which have no parameter.
  pub fn batch_execute(&mut self, sql: &str) -> Result<()> {
    self.connection.execute_batch(sql)
  }

  /// Runs a statement, and gives the number of rows that it changed.
  pub fn execute(&mut self, sql: &str, parameters: Parameters<'_>) -> Result<usize> {
    self.connection.execute(sql, params_from_iter(parameters))
  }
}

/// Adds a row to a table of one column.
pub fn insert(client: &mut Client, table: &str, value: &dyn Bind) -> Result<usize> {
  client.execute(&format!("INSERT INTO {table} VALUES (?)"), &[value])
}

/// The one value that `sql` gives.
pub fn one<T: Read>(client: &mut Client, sql: &str, parameters: Parameters<'_>) -> Result<T> {
  let parameters = params_from_iter(parameters);
  client
    .connection
    .query_row(sql, parameters, |row| row.get(0))
}

/// The rows of one column that `sql` gives.
pub fn all<T: Read>(client: &mut Client, sql: &str, parameters: Parameters<'_>) -> Result<Vec<T>> {
  let mut statement = client.connection.prepare(sql)?;
  let rows = statement.query_map(params_from_iter(parameters), |row| row.get(0))?;
  rows.collect()
}

/// The code with which SQLite refused a statement.
#[track_caller]
pub fn refusal<T: Debug>(result: Result<T>) -> String {
  let error = result.expect_err("SQLite refuses the statement");
  match error.sqlite_extended_error_code() {
    Some(code) => code.to_string(),
    None => panic!("not an error of SQLite: {error:?}"),
  }
}

/// Asserts that a `T` does not read the value of another type that `sql` gives. The driver has no
/// check of its own.
#[track_caller]
pub fn assert_type_refused<T: Read + Debug>(client: &mut Client, sql: &str) {
  let refused = one::<T>(client, sql, &[]);
  assert_eq!(unread(refused), DbError::UnexpectedType, "{sql}");
}

checks! {}
