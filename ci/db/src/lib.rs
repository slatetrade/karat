//! What the tests of karat's types in databases share: the types, the values, the statements with
//! their right answers, and the columns that the docs of `karat::db` ask for. Each file of `tests`
//! puts them to one server through one driver.
//!
//! A test that asserts a wrong answer holds a sentence of the docs that warns of it. Where a server
//! answers otherwise, the docs and the test change together.

use core::fmt::{Debug, Display};
use std::str::FromStr;

use karat::{
  Decimal, Float, Rounded,
  db::{CanonicalText, Coefficient, OrderedBytes},
  typenum::{U2, U8, U10, U12, U18, U20},
};

#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite",
  feature = "rusqlite",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
#[macro_use]
mod checks;

/// The clients that `sqlx` has.
#[cfg(any(
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
pub mod client;

/// The clients that `diesel` has.
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite"
))]
pub mod diesel_client;

/// The client that `rusqlite` has.
#[cfg(feature = "rusqlite")]
pub mod rusqlite_client;

// The examples of karat's docs, which need derives that karat does not turn on.
#[cfg(all(doctest, feature = "sqlx-postgres"))]
#[doc = include_str!("../../../src/db/sqlx.md")]
struct SqlxExamples;

// The examples of karat's docs, which need derives that karat does not turn on.
#[cfg(all(doctest, feature = "diesel-postgres"))]
#[doc = include_str!("../../../src/db/diesel.md")]
struct DieselExamples;

// The example of karat's docs, which needs a SQLite, and karat links none for it.
#[cfg(all(doctest, feature = "rusqlite"))]
#[doc = include_str!("../../../src/db/rusqlite.md")]
struct RusqliteExamples;

/// 20 digits, 8 of them after the point.
pub type Price = Decimal<U12, U8>;

/// 18 digits, 8 of them after the point: the most of which an integer column holds a coefficient.
pub type Small = Decimal<U10, U8>;

/// 38 digits, 18 of them after the point.
pub type Fine = Decimal<U20, U18>;

/// 20 digits, 2 of them after the point.
pub type Cents = Decimal<U18, U2>;

/// What the column `balance` holds, for the macros of `sqlx`.
pub type Balance = OrderedBytes<Price>;

/// The rows of the table `t`.
pub const VALUES: [&str; 5] = ["9", "10", "100", "-5", "2.5"];

/// The rows of `t` in the order of the numbers.
pub const ASCENDING: [&str; 5] = ["-5", "2.5", "9", "10", "100"];

/// The rows of `t` in the order of the characters of their texts.
pub const BY_CHARACTERS: [&str; 5] = ["-5", "10", "100", "2.5", "9"];

/// The rows of the table `o`, a price and a quantity. The products are 10, 12, 1, 3000000 and 4.
pub const ORDERS: [(&str, &str); 5] = [
  ("2.5", "4"),
  ("3", "4"),
  ("1", "1"),
  ("1000000", "3"),
  ("2", "2"),
];

/// The questions that each column answers, with a `?` for a parameter.
pub mod ask {
  /// The rows equal to a value.
  pub const EQUAL: &str = "SELECT count(*) FROM t WHERE a = ?";
  /// The rows above a value, in order.
  pub const ABOVE: &str = "SELECT a FROM t WHERE a > ? ORDER BY a";
  /// Every row, in order.
  pub const ORDER: &str = "SELECT a FROM t ORDER BY a";
  /// The largest row.
  pub const MAX: &str = "SELECT max(a) FROM t";
  /// The smallest row.
  pub const MIN: &str = "SELECT min(a) FROM t";
  /// The sum of the rows, 116.5.
  pub const SUM: &str = "SELECT sum(a) FROM t";
  /// The orders whose product is at most a value: 3 for 10.
  pub const PRODUCT: &str = "SELECT count(*) FROM o WHERE price * qty <= ?";
  /// An amount added in SQL.
  pub const ADD: &str = "UPDATE b SET a = a + ?";
}

/// `sql` with `$1`, `$2` and so on in place of each `?`.
pub fn numbered(sql: &str) -> String {
  let mut parts = sql.split('?');
  let mut numbered = String::from(parts.next().unwrap_or_default());
  for (index, part) in parts.enumerate() {
    numbered.push_str(&format!("${}{part}", index + 1));
  }
  numbered
}

/// The statements that make the empty tables `t`, `o` and `b` for one session, whose columns
/// `column` declares from their name.
pub fn tables(column: impl Fn(&str) -> String) -> String {
  let (a, price, qty) = (column("a"), column("price"), column("qty"));
  format!(
    "CREATE TEMPORARY TABLE t ({a}); CREATE TEMPORARY TABLE o ({price}, {qty}); \
     CREATE TEMPORARY TABLE b ({a})"
  )
}

/// The columns that the docs of `karat::db` ask for on PostgreSQL, from their name.
pub mod postgres_column {
  /// For an `OrderedBytes<Price>`.
  pub fn ordered_bytes(name: &str) -> String {
    format!(
      "{name} bytea NOT NULL CHECK \
       (octet_length({name}) = 11 AND substring({name} FROM 1 FOR 2) = '\\x0008')"
    )
  }

  /// For a `CanonicalText`.
  pub fn canonical_text(name: &str) -> String {
    format!("{name} text NOT NULL")
  }

  /// For a `Coefficient<Small>`.
  pub fn coefficient(name: &str) -> String {
    format!(
      "{name} bigint NOT NULL CHECK \
       ({name} BETWEEN -999999999999999999 AND 999999999999999999)"
    )
  }
}

/// The codes of PostgreSQL's errors.
pub mod postgres_code {
  /// The column refuses the value by its `CHECK`.
  pub const CHECK_VIOLATION: &str = "23514";
  /// The server does not convert the value to the type of the column.
  pub const DATATYPE_MISMATCH: &str = "42804";
  /// The number is beyond the range of the type.
  pub const NUMERIC_VALUE_OUT_OF_RANGE: &str = "22003";
  /// The text is longer than the column.
  pub const STRING_DATA_RIGHT_TRUNCATION: &str = "22001";
  /// The server has no such function or operator for these types.
  pub const UNDEFINED_FUNCTION: &str = "42883";
  /// The value is there already.
  pub const UNIQUE_VIOLATION: &str = "23505";
}

/// The columns that the docs of `karat::db` ask for on MySQL and MariaDB, from their name.
pub mod mysql_column {
  pub use super::postgres_column::coefficient;

  /// For an `OrderedBytes<Price>`, one byte longer than its bytes.
  pub fn ordered_bytes(name: &str) -> String {
    format!(
      "{name} VARBINARY(12) NOT NULL CHECK \
       (LENGTH({name}) = 11 AND SUBSTRING({name}, 1, 2) = x'0008')"
    )
  }

  /// For a `CanonicalText<Price>`, one character longer than its longest text.
  pub fn canonical_text(name: &str) -> String {
    format!(
      "{name} VARCHAR(23) CHARACTER SET ascii COLLATE ascii_bin NOT NULL CHECK \
       (CHAR_LENGTH({name}) <= 22)"
    )
  }
}

/// The numbers of the errors of MySQL and MariaDB.
pub mod mysql_code {
  /// The column refuses the value by its `CHECK`: MySQL's number, and MariaDB's.
  pub const CHECK_VIOLATION: [&str; 2] = ["3819", "4025"];
  /// The value is longer than the column.
  pub const DATA_TOO_LONG: &str = "1406";
  /// The result is beyond the range of its type.
  pub const DATA_OUT_OF_RANGE: &str = "1690";
  /// The value is there already.
  pub const DUPLICATE_ENTRY: &str = "1062";
  /// The value is beyond the range of the column.
  pub const OUT_OF_RANGE: &str = "1264";
  /// Bytes or a text that are no number, where the server needs one.
  pub const TRUNCATED_WRONG_VALUE: &str = "1292";
  /// Bytes that are no text of the column.
  pub const WRONG_VALUE_FOR_FIELD: &str = "1366";
}

/// The columns that the docs of `karat::db` ask for on SQLite, from their name.
pub mod sqlite_column {
  /// For an `OrderedBytes<Price>`.
  pub fn ordered_bytes(name: &str) -> String {
    format!(
      "{name} BLOB NOT NULL CHECK \
       (typeof({name}) = 'blob' AND length({name}) = 11 AND substr({name}, 1, 2) = x'0008')"
    )
  }

  /// For a `CanonicalText`: a column without a type.
  pub fn canonical_text(name: &str) -> String {
    format!("{name} NOT NULL CHECK (typeof({name}) = 'text')")
  }

  /// For a `Coefficient<Small>`: a column without a type.
  pub fn coefficient(name: &str) -> String {
    format!(
      "{name} NOT NULL CHECK (typeof({name}) = 'integer' AND \
       {name} BETWEEN -999999999999999999 AND 999999999999999999)"
    )
  }
}

/// The codes of SQLite's errors.
pub mod sqlite_code {
  /// The column refuses the value by its `CHECK`.
  pub const CHECK_VIOLATION: &str = "275";
  /// An error of its own, such as `integer overflow`.
  pub const ERROR: &str = "1";
  /// The value is there already.
  pub const UNIQUE_VIOLATION: &str = "2067";
}

/// The decimals of `values` as texts.
pub fn texts<T: Form>(values: &[T]) -> Vec<String> {
  values.iter().map(Form::text).collect()
}

/// A form in which a column holds a decimal or a float.
pub trait Form {
  /// The form of the value that `text` writes.
  fn of(text: &str) -> Self;

  /// The value as a text.
  fn text(&self) -> String;
}

impl<I, F, R> Form for Decimal<I, F, R>
where
  Self: FromStr<Err: Debug> + Display,
{
  fn of(text: &str) -> Self {
    text.parse().expect("a value of the type")
  }

  fn text(&self) -> String {
    self.to_string()
  }
}

impl<E, M, C, R> Form for Float<E, M, C, R>
where
  Self: FromStr<Err: Debug> + Display,
{
  fn of(text: &str) -> Self {
    text.parse().expect("a value of the type")
  }

  fn text(&self) -> String {
    self.to_string()
  }
}

impl<D: Form, P> Form for Rounded<D, P> {
  fn of(text: &str) -> Self {
    Self::new(D::of(text))
  }

  fn text(&self) -> String {
    self.as_inner().text()
  }
}

macro_rules! adapter {
  ($($adapter:ident),+) => {$(
    impl<T: Form> Form for $adapter<T> {
      fn of(text: &str) -> Self {
        Self(T::of(text))
      }

      fn text(&self) -> String {
        self.0.text()
      }
    }
  )+};
}

adapter!(OrderedBytes, CanonicalText, Coefficient);
