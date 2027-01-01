//! A client of each database that `diesel` reaches, with the functions that the clients of the
//! other drivers have, so that a test reads the same through each of them.
//!
//! A statement is a text with a `?` for each parameter, and goes through `sql_query`. A value has
//! one type of `diesel`'s there, which [`Typed`] names. What the query builder does stands in the
//! files of the tests.

use core::{fmt::Debug, num::NonZero};

use diesel::{
  Connection, QueryableByName, RunQueryDsl,
  connection::SimpleConnection,
  deserialize::{self, FromSql},
  query_builder::{BoxedSqlQuery, SqlQuery},
  result::{DatabaseErrorInformation, DatabaseErrorKind, Error, UnexpectedNullError},
  row::NamedRow,
  serialize::ToSql,
  sql_query,
  sql_types::{BigInt, Binary, Bool, Double, HasSqlType, Integer, Nullable, SmallInt, Text},
};
use karat::{
  FixedBits, FixedBytes, FixedHash, Int, NonZeroUint, Saturating, Uint, Wrapping,
  db::{CanonicalText, Coefficient, DbError, OrderedBytes},
  typenum::{U15, U16, U31, U32, U63, U64},
};

use crate::Form;

/// Why karat did not read what the server sent, or did not write a value. `diesel` hands that error
/// over in a box.
#[track_caller]
pub fn unread<T: Debug>(result: Result<T, Error>) -> DbError {
  let error = result.expect_err("karat refuses the value");
  let found = match &error {
    Error::DeserializationError(inner) | Error::SerializationError(inner) => {
      DbError::find(&**inner)
    }
    _ => None,
  };
  match found {
    Some(found) => found,
    None => panic!("not an error of karat's: {error:?}"),
  }
}

/// Asserts that a `NULL` is the driver's own error.
#[track_caller]
pub fn assert_unexpected_null<T: Debug>(result: Result<T, Error>) {
  match result.expect_err("a NULL is no value") {
    Error::DeserializationError(inner) => {
      assert!(inner.is::<UnexpectedNullError>(), "{inner:?}");
    }
    error => panic!("not an error of reading: {error:?}"),
  }
}

/// The server that `DATABASE_URL` names.
pub fn database_url() -> String {
  std::env::var("DATABASE_URL").expect("DATABASE_URL names the server")
}

/// What an error of a server says beside its kind.
type Information = dyn DatabaseErrorInformation + Send + Sync;

/// The code of an error as the standard has it, of five characters.
pub fn sql_state(_: DatabaseErrorKind, information: &Information) -> String {
  let code = information.sqlstate().expect("the error has a code");
  code.as_str().to_owned()
}

/// The server that `DATABASE_URL` names, by the word that `diesel` has for MariaDB.
#[cfg(feature = "diesel-mariadb")]
pub fn mariadb_url() -> String {
  database_url().replacen("mysql:", "mariadb:", 1)
}

/// A database of SQLite in memory, a new one for each connection.
#[cfg(feature = "diesel-sqlite")]
pub fn in_memory() -> String {
  ":memory:".to_owned()
}

/// The code of an error of MySQL, MariaDB or SQLite: a word where `diesel` knows the kind, since
/// the code of the standard says less there, and else that code. SQLite has none, and says itself
/// what it is.
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
pub fn kind_or_state(kind: DatabaseErrorKind, information: &Information) -> String {
  match kind {
    DatabaseErrorKind::CheckViolation => "check".to_owned(),
    DatabaseErrorKind::UniqueViolation => "unique".to_owned(),
    _ if information.sqlstate().is_none() => information.message().to_owned(),
    _ => sql_state(kind, information),
  }
}

/// The type of `diesel`'s that a value has in a statement on the backend `DB`.
pub trait Typed<DB> {
  /// The type.
  type Sql: Send + 'static;
}

/// Implements [`Typed`] for every backend, written `[parameters] type => type of diesel's`.
// Integer impls name their `typenum` width and storage explicitly rather than through aliases or
// defaulted associated types, because coherence cannot look through foreign associated types to
// prove the impls disjoint.
macro_rules! typed {
  ($([$($generics:tt)*] $ty:ty => $sql:ty;)+) => {$(
    impl<DB, $($generics)*> Typed<DB> for $ty {
      type Sql = $sql;
    }
  )+};
}

typed! {
  [] bool => Bool;
  [] i32 => Integer;
  [] i64 => BigInt;
  [] f64 => Double;
  [] String => Text;
  [T: Typed<DB>] Option<T> => Nullable<T::Sql>;
  [] Uint<U15, u16> => SmallInt;
  [] Uint<U31, u32> => Integer;
  [] Uint<U63, u64> => BigInt;
  [] Int<U16, i16> => SmallInt;
  [] Int<U32, i32> => Integer;
  [] Int<U64, i64> => BigInt;
  [] NonZeroUint<U63, NonZero<u64>> => BigInt;
  [T: Typed<DB>] Wrapping<T> => T::Sql;
  [T: Typed<DB>] Saturating<T> => T::Sql;
  [B, R] FixedBytes<B, R> => Binary;
  [B, R] FixedHash<B, R> => Binary;
  [B, R] FixedBits<B, R> => Binary;
  [T] OrderedBytes<T> => Binary;
  [T] CanonicalText<T> => Text;
  [T] Coefficient<T> => BigInt;
}

/// The decimals, on a backend that has a type for one.
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres"
))]
mod typed_decimals {
  use diesel::sql_types::Numeric;
  use karat::{Decimal, DynamicDecimal, Rounded, Scaled};

  use super::Typed;

  macro_rules! typed_decimals {
    ($backend:ty) => {
      impl<I, F, R> Typed<$backend> for Decimal<I, F, R> {
        type Sql = Numeric;
      }

      impl<D, R> Typed<$backend> for DynamicDecimal<D, R> {
        type Sql = Numeric;
      }

      impl<D> Typed<$backend> for Scaled<D> {
        type Sql = Numeric;
      }

      impl<D, P> Typed<$backend> for Rounded<D, P> {
        type Sql = Numeric;
      }
    };
  }

  #[cfg(feature = "diesel-mariadb")]
  typed_decimals!(diesel::mariadb::Mariadb);
  #[cfg(feature = "diesel-mysql")]
  typed_decimals!(diesel::mysql::Mysql);
  #[cfg(feature = "diesel-postgres")]
  typed_decimals!(diesel::pg::Pg);
}

/// What only PostgreSQL has: arrays, and a `NUMERIC` for every integer above 64 bits.
#[cfg(feature = "diesel-postgres")]
mod typed_postgres {
  use diesel::{
    pg::Pg,
    sql_types::{Array, Numeric},
  };
  use karat::{
    Int, Uint,
    typenum::{U64, U128, U256},
  };

  use super::Typed;

  impl<T: Typed<Pg>> Typed<Pg> for Vec<T> {
    type Sql = Array<T::Sql>;
  }

  impl Typed<Pg> for Uint<U64, u64> {
    type Sql = Numeric;
  }

  impl Typed<Pg> for Int<U128, i128> {
    type Sql = Numeric;
  }

  impl Typed<Pg> for Uint<U256, [u64; 4]> {
    type Sql = Numeric;
  }
}

/// What only MySQL and MariaDB have: integers of eight bits and those without a sign, and a
/// `DECIMAL` for an integer above 64 bits.
#[cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))]
mod typed_mysql {
  use core::num::NonZero;

  use diesel::sql_types::{BigInt, Integer, Numeric, SmallInt, TinyInt, Unsigned};
  use karat::{
    Int, NonZeroUint, Uint,
    typenum::{U8, U16, U24, U32, U64, U128, U215, U216},
  };

  use super::Typed;

  macro_rules! typed_on {
    ($backend:ty) => {
      typed_on! { $backend:
        Uint<U8, u8> => Unsigned<TinyInt>;
        Int<U8, i8> => TinyInt;
        Uint<U16, u16> => Unsigned<SmallInt>;
        Uint<U24, u32> => Unsigned<Integer>;
        Int<U24, i32> => Integer;
        Uint<U32, u32> => Unsigned<Integer>;
        Uint<U64, u64> => Unsigned<BigInt>;
        NonZeroUint<U64, NonZero<u64>> => Unsigned<BigInt>;
        Uint<U128, u128> => Numeric;
        Int<U128, i128> => Numeric;
        Uint<U215, [u64; 4]> => Numeric;
        Int<U216, [u64; 4]> => Numeric;
      }
    };
    ($backend:ty: $($ty:ty => $sql:ty;)+) => {$(
      impl Typed<$backend> for $ty {
        type Sql = $sql;
      }
    )+};
  }

  #[cfg(feature = "diesel-mariadb")]
  typed_on!(diesel::mariadb::Mariadb);
  #[cfg(feature = "diesel-mysql")]
  typed_on!(diesel::mysql::Mysql);
}

/// SQLite has no decimal. What a `Rounded` reads there is a float.
#[cfg(feature = "diesel-sqlite")]
impl<D, P> Typed<diesel::sqlite::Sqlite> for karat::Rounded<D, P> {
  type Sql = Double;
}

/// Makes the module of a client, written `name: connection, backend, URL, statement, code`: the
/// function that gives the URL of the server, the one that makes a statement of the server's from
/// one with a `?` for each parameter, and the one that gives the code of an error.
macro_rules! client {
  (
    $(#[$attributes:meta])*
    $module:ident: $connection:ty, $backend:ty, $url:expr, $statement:expr, $code:expr
  ) => {
    $(#[$attributes])*
    pub mod $module {
      use super::*;

      type Db = $backend;

      /// A statement with its parameters.
      type Statement<'a> = BoxedSqlQuery<'a, Db, SqlQuery>;

      /// A session of its own. Its temporary tables are its own.
      pub struct Client {
        /// The connection, for the query builder.
        pub connection: $connection,
      }

      /// Opens a session.
      pub fn connect() -> Client {
        let connection = <$connection>::establish(&$url());
        Client {
          connection: connection.expect("the server answers"),
        }
      }

      /// A value that a statement binds.
      pub trait Bind: Debug + Sync {
        /// Adds the value to those of a statement.
        fn bind_to<'a>(&'a self, statement: Statement<'a>) -> Statement<'a>;
      }

      impl<T> Bind for T
      where
        T: Typed<Db> + ToSql<<T as Typed<Db>>::Sql, Db> + Sync,
        Db: HasSqlType<<T as Typed<Db>>::Sql>,
      {
        fn bind_to<'a>(&'a self, statement: Statement<'a>) -> Statement<'a> {
          statement.bind::<<T as Typed<Db>>::Sql, _>(self)
        }
      }

      /// The values that a statement binds, in the order of its parameters.
      pub type Parameters<'a> = &'a [&'a dyn Bind];

      /// A type that the driver reads.
      pub trait Read: Typed<Db> + FromSql<<Self as Typed<Db>>::Sql, Db> + 'static {}

      impl<T> Read for T where T: Typed<Db> + FromSql<<T as Typed<Db>>::Sql, Db> + 'static {}

      /// A form of a decimal that the driver writes and reads.
      pub trait Storable: Form + Bind + Read {}

      impl<T: Form + Bind + Read> Storable for T {}

      /// The first column of a row.
      struct First<T>(T);

      impl<T: Read> QueryableByName<Db> for First<T> {
        fn build<'a>(row: &impl NamedRow<'a, Db>) -> deserialize::Result<Self> {
          row
            .get_value::<<T as Typed<Db>>::Sql, T, usize>(0)
            .map(First)
        }
      }

      fn statement<'a>(sql: &str, parameters: Parameters<'a>) -> Statement<'a> {
        let mut statement = sql_query($statement(sql)).into_boxed::<Db>();
        for parameter in parameters {
          statement = parameter.bind_to(statement);
        }
        statement
      }

      impl Client {
        /// Runs the statements in `sql`, which have no parameter.
        pub fn batch_execute(&mut self, sql: &str) -> Result<(), Error> {
          self.connection.batch_execute(sql)
        }

        /// Runs a statement, and gives the number of rows that it changed.
        pub fn execute(&mut self, sql: &str, parameters: Parameters<'_>) -> Result<usize, Error> {
          statement(sql, parameters).execute(&mut self.connection)
        }
      }

      /// Adds a row to a table of one column.
      pub fn insert(client: &mut Client, table: &str, value: &dyn Bind) -> Result<usize, Error> {
        client.execute(&format!("INSERT INTO {table} VALUES (?)"), &[value])
      }

      /// The one value that `sql` gives.
      pub fn one<T: Read>(
        client: &mut Client,
        sql: &str,
        parameters: Parameters<'_>,
      ) -> Result<T, Error> {
        let First(value) = statement(sql, parameters).get_result(&mut client.connection)?;
        Ok(value)
      }

      /// The rows of one column that `sql` gives.
      pub fn all<T: Read>(
        client: &mut Client,
        sql: &str,
        parameters: Parameters<'_>,
      ) -> Result<Vec<T>, Error> {
        let rows: Vec<First<T>> = statement(sql, parameters).load(&mut client.connection)?;
        Ok(rows.into_iter().map(|First(value)| value).collect())
      }

      /// The code with which the server refused a statement.
      #[track_caller]
      pub fn refusal<T: Debug>(result: Result<T, Error>) -> String {
        match result.expect_err("the server refuses the statement") {
          Error::DatabaseError(kind, information) => $code(kind, &*information),
          error => panic!("not an error of the server: {error:?}"),
        }
      }

      /// Asserts that a `T` does not read the value of another type that `sql` gives. The driver
      /// has no check of its own.
      #[track_caller]
      pub fn assert_type_refused<T: Read + Debug>(client: &mut Client, sql: &str) {
        assert_eq!(
          unread(one::<T>(client, sql, &[])),
          DbError::UnexpectedType,
          "{sql}"
        );
      }

      checks! {}
    }
  };
}

client! {
  /// MariaDB.
  #[cfg(feature = "diesel-mariadb")]
  mariadb: diesel::MariadbConnection, diesel::mariadb::Mariadb, mariadb_url, str::to_owned,
    kind_or_state
}

client! {
  /// MySQL.
  #[cfg(feature = "diesel-mysql")]
  mysql: diesel::MysqlConnection, diesel::mysql::Mysql, database_url, str::to_owned, kind_or_state
}

client! {
  /// PostgreSQL.
  #[cfg(feature = "diesel-postgres")]
  postgres: diesel::PgConnection, diesel::pg::Pg, database_url, crate::numbered, sql_state
}

client! {
  /// SQLite, in memory.
  #[cfg(feature = "diesel-sqlite")]
  sqlite: diesel::SqliteConnection, diesel::sqlite::Sqlite, in_memory, str::to_owned, kind_or_state
}
