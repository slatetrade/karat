//! A client of each database that `sqlx` reaches, all with the same functions, so that a test reads
//! the same whichever server it asks.
//!
//! A statement has a `?` for each parameter. Each one is prepared anew: `sqlx` keeps a statement by
//! its text alone, and on PostgreSQL that is the statement with the types of its first parameters.

use core::fmt::Debug;

use karat::db::DbError;
use sqlx::{
  Arguments, AssertSqlSafe, Connection, Database, Decode, Encode, Error, Row, Type,
  error::{BoxDynError, DatabaseError, UnexpectedNullError},
  query::Query,
  raw_sql,
};
use tokio::runtime::{Builder, Runtime};

use crate::{ASCENDING, Form, ORDERS, VALUES, ask, tables, texts};

/// Why karat did not read what the server sent.
#[track_caller]
pub fn unread<T: Debug>(result: Result<T, Error>) -> DbError {
  let error = result.expect_err("karat refuses the value");
  match DbError::find(&error) {
    Some(found) => found,
    None => panic!("not an error of karat's: {error:?}"),
  }
}

/// Asserts that a `NULL` is the driver's own error.
#[track_caller]
pub fn assert_unexpected_null<T: Debug>(result: Result<T, Error>) {
  let source = undecoded(result);
  assert!(source.is::<UnexpectedNullError>(), "{source:?}");
}

/// The error in a column that was not read.
#[track_caller]
fn undecoded<T: Debug>(result: Result<T, Error>) -> BoxDynError {
  match result.expect_err("the column is not read") {
    Error::ColumnDecode { source, .. } => source,
    error => panic!("not an error of reading: {error:?}"),
  }
}

/// The server that `DATABASE_URL` names.
pub fn database_url() -> String {
  std::env::var("DATABASE_URL").expect("DATABASE_URL names the server")
}

/// A database of SQLite in memory, a new one for each connection.
#[cfg(any(feature = "sqlx-any", feature = "sqlx-sqlite"))]
pub fn in_memory() -> String {
  "sqlite::memory:".to_owned()
}

/// The server that `DATABASE_URL` names, or SQLite in memory where it names none, for `Any`.
#[cfg(feature = "sqlx-any")]
pub fn any_url() -> String {
  sqlx::any::install_default_drivers();
  std::env::var("DATABASE_URL").unwrap_or_else(|_| in_memory())
}

/// The statement `sql` in the words of the server of [`any_url`]: `Any` translates nothing.
#[cfg(feature = "sqlx-any")]
pub fn any_statement(sql: &str) -> String {
  if any_url().starts_with("postgres") {
    crate::numbered(sql)
  } else {
    sql.to_owned()
  }
}

/// The number of an error of MySQL or MariaDB.
#[cfg(feature = "sqlx-mysql")]
pub fn mysql_number(error: &(dyn DatabaseError + 'static)) -> String {
  let error: &sqlx::mysql::MySqlDatabaseError = error.downcast_ref();
  error.number().to_string()
}

/// The code of an error as the driver gives it: the five characters of the standard, and on SQLite
/// a number.
#[cfg(any(
  feature = "sqlx-any",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
pub fn sql_state(error: &dyn DatabaseError) -> String {
  error.code().expect("the error has a code").into_owned()
}

/// Makes the module of a client, written `name: database, URL, statement, code`: the function that
/// gives the URL of the server, the one that makes a statement of the server's from one with a `?`
/// for each parameter, and the one that gives the code of an error.
macro_rules! client {
  (
    $(#[$attributes:meta])*
    $module:ident: $database:ty, $url:expr, $statement:expr, $code:expr
  ) => {
    $(#[$attributes])*
    pub mod $module {
      use super::*;

      type Db = $database;
      type Link = <Db as Database>::Connection;

      /// A session of its own. Its temporary tables are its own.
      pub struct Client {
        /// The connection, before the runtime, so that it is dropped first.
        pub connection: Link,
        /// What runs the futures of the connection.
        pub runtime: Runtime,
      }

      /// Opens a session.
      pub fn connect() -> Client {
        let mut runtime = Builder::new_current_thread();
        let runtime = runtime.enable_all().build().expect("a runtime");
        let connection = runtime.block_on(Link::connect(&$url()));
        Client {
          connection: connection.expect("the server answers"),
          runtime,
        }
      }

      /// A value that a statement binds.
      pub trait Bind: Debug {
        /// Adds the value to those of a statement.
        fn bind_to(&self, arguments: &mut <Db as Database>::Arguments) -> Result<(), BoxDynError>;
      }

      impl<T> Bind for T
      where
        T: for<'q> Encode<'q, Db> + Type<Db> + Debug,
      {
        fn bind_to(&self, arguments: &mut <Db as Database>::Arguments) -> Result<(), BoxDynError> {
          Arguments::add(arguments, self)
        }
      }

      /// The values that a statement binds, in the order of its parameters.
      pub type Parameters<'a> = &'a [&'a dyn Bind];

      /// A type that the driver reads.
      pub trait Read: for<'r> Decode<'r, Db> + Type<Db> {}

      impl<T> Read for T where T: for<'r> Decode<'r, Db> + Type<Db> {}

      /// A form of a decimal that the driver writes and reads.
      pub trait Storable: Form + Bind + Read {}

      impl<T: Form + Bind + Read> Storable for T {}

      fn statement(
        sql: &str,
        parameters: Parameters<'_>,
      ) -> Result<Query<'static, Db, <Db as Database>::Arguments>, Error> {
        let mut arguments = <Db as Database>::Arguments::default();
        for parameter in parameters {
          parameter.bind_to(&mut arguments).map_err(Error::Encode)?;
        }
        let sql = AssertSqlSafe($statement(sql));
        Ok(sqlx::query_with::<Db, _>(sql, arguments).persistent(false))
      }

      impl Client {
        /// Runs the statements in `sql`, which have no parameter, through the text protocol.
        pub fn batch_execute(&mut self, sql: &str) -> Result<(), Error> {
          let statements = raw_sql(AssertSqlSafe(sql.to_owned())).execute(&mut self.connection);
          self.runtime.block_on(statements).map(drop)
        }

        /// Runs a statement, and gives the number of rows that it changed.
        pub fn execute(&mut self, sql: &str, parameters: Parameters<'_>) -> Result<u64, Error> {
          let statement = statement(sql, parameters)?.execute(&mut self.connection);
          Ok(self.runtime.block_on(statement)?.rows_affected())
        }

        /// Runs a statement, and gives its rows.
        pub fn rows(
          &mut self,
          sql: &str,
          parameters: Parameters<'_>,
        ) -> Result<Vec<<Db as Database>::Row>, Error> {
          let statement = statement(sql, parameters)?.fetch_all(&mut self.connection);
          self.runtime.block_on(statement)
        }
      }

      /// Adds a row to a table of one column.
      pub fn insert(client: &mut Client, table: &str, value: &dyn Bind) -> Result<u64, Error> {
        client.execute(&format!("INSERT INTO {table} VALUES (?)"), &[value])
      }

      /// The one value that `sql` gives.
      pub fn one<T: Read>(
        client: &mut Client,
        sql: &str,
        parameters: Parameters<'_>,
      ) -> Result<T, Error> {
        client.rows(sql, parameters)?[0].try_get(0)
      }

      /// The rows of one column that `sql` gives.
      pub fn all<T: Read>(
        client: &mut Client,
        sql: &str,
        parameters: Parameters<'_>,
      ) -> Result<Vec<T>, Error> {
        let rows = client.rows(sql, parameters)?;
        rows.iter().map(|row| row.try_get(0)).collect()
      }

      /// The one value that `sql` gives, past the driver's own check of its type.
      pub fn unchecked<T: Read>(client: &mut Client, sql: &str) -> Result<T, Error> {
        client.rows(sql, &[])?[0].try_get_unchecked(0)
      }

      /// The one value that `sql` gives through the text protocol.
      pub fn raw<T: Read>(client: &mut Client, sql: &str) -> Result<T, Error> {
        let row = raw_sql(AssertSqlSafe(sql.to_owned())).fetch_one(&mut client.connection);
        client.runtime.block_on(row)?.try_get(0)
      }

      /// The code with which the server refused a statement.
      #[track_caller]
      pub fn refusal<T: Debug>(result: Result<T, Error>) -> String {
        let error = result.expect_err("the server refuses the statement");
        match error.as_database_error() {
          Some(error) => $code(error),
          None => panic!("not an error of the server: {error:?}"),
        }
      }

      /// Asserts that a `T` does not read the value of another type that `sql` gives: the driver
      /// refuses it by its own check, and karat past that check.
      #[track_caller]
      pub fn assert_type_refused<T: Read + Debug>(client: &mut Client, sql: &str) {
        let source = undecoded(one::<T>(client, sql, &[]));
        assert!(source.to_string().starts_with("mismatched types"), "{sql}: {source}");
        assert_eq!(unread(unchecked::<T>(client, sql)), DbError::UnexpectedType, "{sql}");
      }

      /// A session whose tables `t`, `o` and `b` have the columns that `column` declares, with
      /// every value in the form `T`.
      pub fn session<T: Storable>(column: impl Fn(&str) -> String) -> Client {
        let mut client = connect();
        client.batch_execute(&tables(column)).expect("the tables");
        for value in VALUES {
          insert(&mut client, "t", &T::of(value)).expect("a row of t");
        }
        for (price, qty) in ORDERS {
          let row: Parameters<'_> = &[&T::of(price), &T::of(qty)];
          client.execute("INSERT INTO o VALUES (?, ?)", row).expect("a row of o");
        }
        client
      }

      /// Asserts that a value written into a column that `column` declares comes back.
      #[track_caller]
      pub fn assert_comes_back<T>(client: &mut Client, column: &str, value: T)
      where
        T: Bind + Read + PartialEq,
      {
        let table = format!("DROP TABLE IF EXISTS x; CREATE TEMPORARY TABLE x (a {column})");
        client.batch_execute(&table).unwrap();
        insert(client, "x", &value).unwrap();
        assert_eq!(one::<T>(client, "SELECT a FROM x", &[]).unwrap(), value, "{column}");
      }

      /// Asserts that a value is found by `=`, and that `<` and `ORDER BY` follow the numbers, and
      /// then the same with an index `i`, which a statement names that has `indexed` in place of
      /// `FROM t`.
      #[track_caller]
      pub fn assert_finds_and_sorts<T: Storable>(client: &mut Client, indexed: &str) {
        for table in ["FROM t", indexed] {
          let equal = ask::EQUAL.replace("FROM t", table);
          assert_eq!(one::<i64>(client, &equal, &[&T::of("10")]).unwrap(), 1);
          let above = ask::ABOVE.replace("FROM t", table);
          let above: Vec<T> = all(client, &above, &[&T::of("9")]).unwrap();
          assert_eq!(texts(&above), ["10", "100"]);
          let order = ask::ORDER.replace("FROM t", table);
          assert_eq!(texts(&all::<T>(client, &order, &[]).unwrap()), ASCENDING);
          let between = format!("SELECT count(*) {table} WHERE a BETWEEN ? AND ?");
          let ends: Parameters<'_> = &[&T::of("0"), &T::of("10")];
          assert_eq!(one::<i64>(client, &between, ends).unwrap(), 3);
          if table != indexed {
            client.batch_execute("CREATE INDEX i ON t (a)").unwrap();
          }
        }
      }

      /// Asserts that equal values are one value for the server, and different ones two. The error
      /// for a value that is there already has the code `duplicate`.
      #[track_caller]
      pub fn assert_tells_apart<T: Storable>(client: &mut Client, duplicate: &str) {
        insert(client, "t", &T::of("2.50")).unwrap();
        let two: Parameters<'_> = &[&T::of("2.5"), &T::of("9")];
        let questions: [(&str, Parameters<'_>, i64); 6] = [
          ("SELECT count(a) FROM t", &[], 6),
          ("SELECT count(DISTINCT a) FROM t", &[], 5),
          ("SELECT count(*) FROM (SELECT a FROM t GROUP BY a) AS g", &[], 5),
          ("SELECT count(*) FROM t WHERE a IN (?, ?)", two, 3),
          ("SELECT count(*) FROM t WHERE a <> ?", &two[..1], 4),
          ("SELECT count(*) FROM t JOIN o ON t.a = o.price", &[], 2),
        ];
        for (sql, parameters, count) in questions {
          assert_eq!(one::<i64>(client, sql, parameters).unwrap(), count, "{sql}");
        }
        let unique = client.batch_execute("CREATE UNIQUE INDEX u ON t (a)");
        assert_eq!(refusal(unique), duplicate);
      }
    }
  };
}

client! {
  /// PostgreSQL.
  #[cfg(feature = "sqlx-postgres")]
  postgres: sqlx::Postgres, database_url, crate::numbered, sql_state
}

client! {
  /// MySQL and MariaDB.
  #[cfg(feature = "sqlx-mysql")]
  mysql: sqlx::MySql, database_url, str::to_owned, mysql_number
}

client! {
  /// SQLite, in memory.
  #[cfg(feature = "sqlx-sqlite")]
  sqlite: sqlx::Sqlite, in_memory, str::to_owned, sql_state
}

client! {
  /// The server of `any_url`, through `Any`.
  #[cfg(feature = "sqlx-any")]
  any: sqlx::Any, any_url, any_statement, sql_state
}
