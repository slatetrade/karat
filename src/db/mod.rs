//! karat's types in the columns of databases, and three forms of a value for a column that has no
//! type for it, for a key or for a file: bytes that sort as the values do, the one canonical text
//! of a value, and the coefficient of a decimal as an integer.
//!
//! [`OrderedBytes<T>`](OrderedBytes) and [`CanonicalText<T>`](CanonicalText) hold a
//! [`Decimal`](crate::Decimal), a [`Uint`](crate::Uint), an [`Int`](crate::Int), a
//! [`NonZeroUint`](crate::NonZeroUint) or a [`NonZeroInt`](crate::NonZeroInt), in any storage,
//! alone or in a [`Rounded`](crate::Rounded), a [`Wrapping`](crate::Wrapping) or a
//! [`Saturating`](crate::Saturating). The form depends on the type and the value, and never on the
//! storage. Within one type, equal values have equal forms and different values different ones, so
//! a store that compares bytes finds a value without knowing the type.
//!
//! `CanonicalText<T>` also holds a [`Float`](crate::Float) of every format. There 0 and -0 are
//! equal and have two texts, and a NaN has none.
//!
//! [`Coefficient<T>`](Coefficient) holds a `Decimal`, alone or in a `Rounded`, of at most 18
//! digits, and reads one of any number of digits.
//!
//! | | [`OrderedBytes`] | [`CanonicalText`] | [`Coefficient`] |
//! |---|---|---|---|
//! | The column holds | bytes | text | integers of 64 bits |
//! | Length | always [`BYTES`](OrderedBytes::BYTES) | at most [`MAX_LEN`](CanonicalText::MAX_LEN) | 8 bytes |
//! | Order | that of the values | that of the characters: `10` before `9` | that of the values |
//! | SQL adds it | never | never | yes |
//! | Read by a person | no | yes | as a number of the smallest units |
//!
//! The bytes are for a column that is sorted or compared with `<`, the text is for one that a
//! person reads, and the coefficient is for one that SQL adds. The docs of each type say what a
//! server does with the column, and which column to declare.
//!
//! ```
//! use karat::{
//!   Decimal,
//!   db::{CanonicalText, DbError, OrderedBytes},
//!   typenum::{U8, U12},
//! };
//!
//! type Price = Decimal<U12, U8>;
//!
//! let price: Price = "64250.5".parse()?;
//!
//! let mut bytes = [0; OrderedBytes::<Price>::BYTES];
//! OrderedBytes(price).copy_bytes_to(&mut bytes);
//! assert_eq!(bytes, [0x00, 0x08, 0x80, 0x00, 0x00, 0x05, 0xd7, 0xf2, 0xd2, 0xaa, 0x80]);
//! assert_eq!(OrderedBytes::try_from_slice(&bytes), Ok(OrderedBytes(price)));
//!
//! let text = CanonicalText(price).to_string();
//! assert_eq!(text, "64250.5");
//! assert_eq!(text.parse(), Ok(CanonicalText(price)));
//! assert_eq!("64250.50".parse::<CanonicalText<Price>>(), Err(DbError::NotCanonical));
//! # Ok::<(), karat::ParseError>(())
//! ```
//!
//! # PostgreSQL
//!
//! The crates `postgres` and `tokio-postgres`, with the feature `postgres-types`, and the crate
//! `sqlx`, with the feature `sqlx-postgres`, write and read these types, in every storage:
//!
//! | Type | Writes | Reads |
//! |---|---|---|
//! | [`Decimal`](crate::Decimal), [`Scaled`](crate::Scaled) | `NUMERIC` | `NUMERIC` |
//! | [`DynamicDecimal`](crate::DynamicDecimal), `GrowableDecimal` | `NUMERIC` (scale `0..=16383`, at most 131,072 integral digits) | `NUMERIC` |
//! | [`Rounded`](crate::Rounded) | `NUMERIC` | `NUMERIC`, `REAL` and `DOUBLE PRECISION`, rounded once |
//! | [`Uint`](crate::Uint) to 63 bits, [`Int`](crate::Int) to 64 | `NUMERIC`, `BIGINT`, `INTEGER` to 31 bits (signed 32), `SMALLINT` to 15 (signed 16) | the same four, a `NUMERIC` without a fraction |
//! | wider integers | `NUMERIC` | the same four |
//! | [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt) | as the integer | as the integer; zero is an error |
//! | [`FixedBytes`](crate::FixedBytes), [`FixedHash`](crate::FixedHash), [`FixedBits`](crate::FixedBits) | `BYTEA` | `BYTEA` of exactly their bytes |
//! | [`Wrapping`](crate::Wrapping), [`Saturating`](crate::Saturating) | as the value | as the value |
//! | [`OrderedBytes`] | `BYTEA` | `BYTEA` |
//! | [`CanonicalText`] | `TEXT`, `VARCHAR` | `TEXT`, `VARCHAR` |
//! | [`Coefficient`] | `BIGINT` | `BIGINT`, `INTEGER`, `SMALLINT`, and a `NUMERIC` without a scale |
//!
//! `Vec<T>` and `Vec<Option<T>>` are the arrays of these types. On a `NUMERIC` column SQL compares,
//! sorts and adds as the values do, so there the type itself is the right form of a decimal.
//!
//! The crate `diesel`, with the feature `diesel-postgres`, writes and reads them by the types of
//! its schema: the section on `diesel` has those types, and says where its errors are.
//!
//! `postgres` asks the server for the type of a parameter, and writes one that the table has for
//! the value or nothing: every other column is an error. `sqlx` names the type itself, for an
//! integer the narrowest that holds the whole type, and the server then converts the value to the
//! type of the column. So through `sqlx`
//!
//! - a decimal that is written to an integer column is rounded to a whole number, and a decimal or
//!   an integer that is written to a float column to the nearest float, without an error: 1.5
//!   becomes 2, and 16777217 becomes 16777216 in a `REAL` column. In a `TEXT` column a decimal is
//!   `1.50000000`, which a `CanonicalText` refuses;
//! - a `Coefficient` that is written to a `NUMERIC` column is an amount `10^Fraction` times too
//!   large, without an error;
//! - **the first values of a statement decide the types of its parameters,** as long as the
//!   connection keeps it, and `sqlx` finds it by its text alone. An `i64` 1250 is stored as 0,
//!   without an error, where a `Decimal` was bound before. Bind values of one type to one text.
//!
//! With every driver:
//!
//! - In `COPY … (FORMAT binary)` the server converts nothing: the column must have exactly the type
//!   that the table above names. Through `diesel` such a statement is written only, and not read.
//! - A value of the server that a type does not hold is a [`DbError`], which
//!   [`DbError::find`] finds in the error of the driver. A column of another type is the driver's
//!   own error, `WrongType` in `postgres` and "mismatched types" in `sqlx`, and so is a `NULL` for
//!   a type that is no `Option`, `WasNull` and `UnexpectedNullError`.
//! - `bind` of `sqlx` makes a text of the error of a value that it cannot write, in which `find`
//!   finds nothing. `try_bind` returns the error.
//! - `raw_sql` of `sqlx` reads the numbers, the texts and their arrays, and no bytes.
//! - A `Decimal` and a `Scaled` read a number that they hold exactly, and nothing else. A `Decimal`
//!   writes every fraction digit of its type, and a `Scaled` keeps its scale, to 16383, in a column
//!   without one. A scale below the number of the value's own fraction digits is written as that
//!   number, so 1.25 at the scale 0 reads back at the scale 2.
//! - Through `postgres-types`, `sqlx-postgres`, and `diesel-postgres`, both fixed-width
//!   [`DynamicDecimal`](crate::DynamicDecimal) and `GrowableDecimal` write and read their exact
//!   `(coefficient, scale)` pair in `NUMERIC` (and `NUMERIC[]` / `Option`). They write what a
//!   `NUMERIC` holds, scales in `0..=16383` and at most 131,072 digits before the decimal point: a
//!   negative scale fails with [`DbError::Scale`], one above `16383` with
//!   [`DbError::ScaleTooLarge`], and more digits with [`DbError::OutOfRange`]. The client codec
//!   preserves trailing zeros verbatim, so an unscaled `NUMERIC` column round-trips `12.3400` and
//!   `0.00` with identical parts; a column declared with a scale, such as `NUMERIC(10, 2)`, still
//!   imposes that scale on the server when written, rounding finer values without error and padding
//!   coarser ones on read.
//! - PostgreSQL rounds a value to the scale of the column when it is written, without an error:
//!   1.005 becomes 1.01 in `NUMERIC(10, 2)`. Give the column the scale of the type.
//! - A quotient, `avg` included, is rounded by the server and reads without an error where the type
//!   has room: 10 divided by 3 is 3.3333333333333333. Divide in Rust.
//! - An integer column is never read as a decimal, because 1250 may be cents.
//! - A float is read by its shortest text, so that 0.01 stays 0.01 in every rounding mode, and only
//!   by a `Rounded`, because a float is seldom the number that was meant.
//! - A `Uint<U64>` is a `NUMERIC`, so `WHERE id = $1` on a `BIGINT` column is an error in
//!   `postgres`, and does not use the index of the column in `sqlx`. Declare the column
//!   `NUMERIC(20, 0)`, or use [`u63`](crate::u63).
//!
//! # MySQL and MariaDB
//!
//! The crate `sqlx`, with the feature `sqlx-mysql`, and the crate `diesel`, with the feature
//! `diesel-mysql` or `diesel-mariadb`, write and read these types, in every storage:
//!
//! | Type | The column | Reads |
//! |---|---|---|
//! | [`Decimal`](crate::Decimal), [`Scaled`](crate::Scaled) of at most 65 digits, 30 of them after the point | `DECIMAL(Integral + Fraction, Fraction)` | `DECIMAL` |
//! | [`DynamicDecimal`](crate::DynamicDecimal) of at most 65 digits, and `GrowableDecimal` (checked at run time) | `DECIMAL(M, D)` (`M <= 65`, `0 <= D <= 30`) | `DECIMAL` |
//! | [`Rounded`](crate::Rounded) | the same | `DECIMAL`, `FLOAT` and `DOUBLE`, rounded once |
//! | [`Uint`](crate::Uint) and [`Int`](crate::Int) to 64 bits | `TINYINT`, `SMALLINT`, `INT` or `BIGINT`, for a `Uint` with `UNSIGNED` | every integer type, and a `DECIMAL` without a fraction |
//! | `Uint` to 215 bits, `Int` to 216 | `DECIMAL(65, 0)` | the same |
//! | [`NonZeroUint`](crate::NonZeroUint), [`NonZeroInt`](crate::NonZeroInt) | as the integer | as the integer; zero is an error |
//! | [`FixedBytes`](crate::FixedBytes), [`FixedHash`](crate::FixedHash), [`FixedBits`](crate::FixedBits) | `BINARY(n)` of their length | bytes of exactly their length |
//! | [`Wrapping`](crate::Wrapping), [`Saturating`](crate::Saturating) | as the value | as the value |
//! | [`OrderedBytes`] | `VARBINARY` | bytes |
//! | [`CanonicalText`] | `VARCHAR` | texts |
//! | [`Coefficient`] | `BIGINT` | every integer type, and a `DECIMAL` without a scale |
//!
//! A decimal of more digits and an integer of more bits do not compile there: store them as
//! `OrderedBytes` or as `CanonicalText`. For [`DynamicDecimal`](crate::DynamicDecimal), fixed
//! storages above 65 digits do not compile; `GrowableDecimal` compiles and checks the 65-digit
//! ceiling when it is written. Writing a negative scale fails with [`DbError::Scale`], and one
//! above 30 with [`DbError::ScaleTooLarge`]. Reading takes every scale that the server sends, up to
//! 38 from MariaDB, where the digits fit the type. These servers have no `DECIMAL` column without
//! a scale: every value takes the scale of its column on read, and a finer value is rounded on
//! write without an error, so write no value whose scale is above that of the column. On a
//! `DECIMAL` column SQL compares, sorts and adds as the values do.
//!
//! - The server converts every value to the type of its column, in strict mode too. A decimal that
//!   is written to an integer column is rounded to a whole number, and one that is written to a
//!   float column to the nearest float, without an error: 1.5 becomes 2.
//! - It rounds a value to the scale of the column, without an error: 1.005 becomes 1.01 in
//!   `DECIMAL(10, 2)`. Give the column the scale of the type.
//! - Outside strict mode, and with `IGNORE`, it stores the nearest value that the column holds for
//!   one that is out of its range: 99.99 for 100 in a `DECIMAL(4, 2)`.
//! - Where nothing beside a parameter gives it a type, as between two parameters, MySQL computes in
//!   `DOUBLE`. Write `CAST(? AS DECIMAL(20, 8))`,
//!   with the digits and the fraction digits of the type. A smaller scale rounds the parameter
//!   without an error.
//! - MySQL keeps 30 fraction digits of a product and MariaDB 38, and rounds the rest away without
//!   an error.
//! - A quotient, `avg` included, is rounded by the server and reads without an error: 10 divided by
//!   3 is 3.3333. Divide in Rust.
//! - In the text protocol, that of `raw_sql`, a `FLOAT` has six digits: 16777216 arrives as
//!   16777200.
//! - The errors are those of PostgreSQL through the same crate: in `sqlx` "mismatched types",
//!   `UnexpectedNullError` and [`DbError`].
//! - `diesel` converts a column that the schema calls by another type: the section on `diesel`.
//!
//! The feature `sqlx-mysql` turns on the feature `bigdecimal` of `sqlx`'s MySQL driver, for the
//! type of a `DECIMAL` parameter. With it, `sqlx`'s own `BigDecimal` can be written and read on
//! MySQL and MariaDB too. The macros of `sqlx` do not see it: a `DECIMAL` column without a type in
//! `query!` is still a compile error. Its message names the feature `bigdecimal`; give the column
//! its type instead, ``SELECT price AS `price: Price` ``. In two builds the macros do see it, and
//! such a column is a `bigdecimal::BigDecimal`, the right value in a type that is not this crate's:
//! with Cargo's resolver 1, which a workspace without a root package has unless it names another,
//! and a root package of edition 2018 or older; and where a build script or a procedural macro
//! depends on this feature. Set `resolver = "2"` or later. With `sqlx`'s own feature
//! `rust_decimal`, which this crate never turns on, such a column is a `rust_decimal::Decimal`,
//! which rounds beyond about 28 digits without an error.
//!
//! # SQLite
//!
//! SQLite has no decimal type: a column declared `DECIMAL` turns a text into a float or an integer.
//! So a decimal has no form of its own there, and writing one does not compile. For fixed decimals
//! choose [`OrderedBytes`] to compare and sort, [`CanonicalText`] to read by eye, and
//! [`Coefficient`] to add in SQL. For [`DynamicDecimal`](crate::DynamicDecimal) and
//! `GrowableDecimal`, store the exact string returned by `to_string()` in a text column and read it
//! back with `parse`. The crate `sqlx`, with the feature `sqlx-sqlite`, and the crate `diesel`,
//! with the feature `diesel-sqlite`, write and read these types:
//!
//! | Type | Writes | Reads |
//! |---|---|---|
//! | [`Uint`](crate::Uint) to 63 bits, [`Int`](crate::Int) to 64, and their non-zero integers | `INTEGER` | `INTEGER` |
//! | [`Rounded`](crate::Rounded) | nothing | `REAL`, rounded once |
//! | [`FixedBytes`](crate::FixedBytes), [`FixedHash`](crate::FixedHash), [`FixedBits`](crate::FixedBits), [`OrderedBytes`] | `BLOB` | `BLOB` |
//! | [`CanonicalText`] | `TEXT` | `TEXT` |
//! | [`Coefficient`] | `INTEGER` | `INTEGER` |
//! | [`Wrapping`](crate::Wrapping), [`Saturating`](crate::Saturating) | as the value | as the value |
//!
//! An integer of more bits does not compile there either: a `Uint<U64>` is an `OrderedBytes`, or a
//! [`u63`](crate::u63).
//!
//! - An integer that passes 2^63 in an expression becomes a float, which an integer type refuses to
//!   read, and a `sum` that passes it is an error.
//! - A `DECIMAL` column of an old table holds floats and integers. `SELECT CAST(price AS REAL)`
//!   reads into a `Rounded`, up to 2^53.
//! - An `UPDATE` that adds in SQL on a column declared `TEXT` stores a rounded amount that reads
//!   back without an error. So the columns that the docs of `CanonicalText` and `Coefficient` ask
//!   for have no declared type.
//! - A `NULL` is an error for a type that is no `Option`, `UnexpectedNullError` of both crates,
//!   although `sqlx` itself reads one as 0 and as an empty text. The other errors are those of
//!   PostgreSQL through the same crate.
//!
//! # `Any`
//!
//! `Any` of `sqlx` is one of its other drivers at run time. With the feature `sqlx-any` it writes
//! and reads what every server has: integers to 63 bits (signed 64) as `SMALLINT`, `INTEGER` or
//! `BIGINT`, bytes, and the three forms of this module in the columns that their docs ask for. A
//! `Rounded` reads `REAL` and `DOUBLE`. A decimal has no type there, since the server may be
//! SQLite.
//!
//! - A `sum` of integers is a decimal on PostgreSQL, MySQL and MariaDB, and reading it is an error
//!   of `sqlx`, whose `Any` has none.
//! - `sqlx` reads MySQL's unsigned integer columns as signed through `Any`: a `SMALLINT UNSIGNED`
//!   from 32768, an `INT UNSIGNED` from 2^31 and a `BIGINT UNSIGNED` from 2^63 arrive as negative
//!   numbers. Use signed columns there, from `SMALLINT` up.
//! - What the sections above say of a server holds through `Any` on that server: PostgreSQL
//!   converts an integer or a `Coefficient` to the type of its column, a `NUMERIC` and a float
//!   among them, and a statement that the connection keeps has the types of its first values;
//!   MySQL and MariaDB convert every value to the type of its column.
//!
//! # Floats
//!
//! With the features `postgres-types`, `sqlx-postgres`, `sqlx-mysql`, `sqlx-sqlite` and `sqlx-any`
//! a [`Float`](crate::Float) of at most 16 bits is a number in a column of floats. Such a column
//! holds each of its values exactly, and SQL compares, sorts and adds them as numbers:
//!
//! | Server | The column | Reads | NaN and infinity |
//! |---|---|---|---|
//! | PostgreSQL | `REAL`, `DOUBLE PRECISION`, and arrays of them | the same | values; a NaN is equal to a NaN, and above every number |
//! | MySQL and MariaDB | `FLOAT`, `DOUBLE` | the same | writing one is an error |
//! | SQLite | `REAL` | `REAL`, `INTEGER` | writing a NaN is an error, and an infinity is a value |
//! | `Any` | `REAL`, `DOUBLE PRECISION` | the same, and integers | writing one is an error |
//!
//! - Reading rounds the number of the column once, to nearest, ties to even: `avg(w)` reads as the
//!   value nearest to it. A number beyond the range of the format is
//!   [`OutOfRange`](DbError::OutOfRange), never an infinity, a NaN or the largest value, and a NaN
//!   or an infinity that the format does not have is an error too.
//! - SQLite keeps a whole float as an integer in a column that is declared `NUMERIC`, `DECIMAL` or
//!   `INTEGER`. So there, and through [`Any`](#any), a float reads an integer, which is the same
//!   number: a float has no unit to mistake. But SQL divides such an integer as an integer, and
//!   `w / 8` is 0 for 2 there: declare the column `REAL`. The integers of a [`Coefficient`] have a
//!   unit, and read as floats all the same: 2.5 as 250000000.
//! - Compare a column with a value of its type. `w = 0.1` does not find the `f16` nearest to 0.1,
//!   which is 0.0999755859375, and `w = $1` with that `f16` finds it. -0 is equal to 0, and every
//!   server but PostgreSQL can lose its sign.
//! - Through `sqlx`, PostgreSQL, MySQL and MariaDB convert a float to the type of its column
//!   without an error. An integer column rounds it to a whole number, a `NUMERIC` of PostgreSQL
//!   keeps six digits, 0.100098 of 0.10009765625, and a `DECIMAL` or a `FLOAT(6, 2)` of the other
//!   two keeps those of the column. `postgres` refuses every column but the two of the table.
//! - A `sum` over a `REAL` column of PostgreSQL adds in 32 bits: 16777216 and 1 are 16777216.
//!   Declare the column `DOUBLE PRECISION` to add many rows.
//! - **The first values of a statement decide the types of its parameters,** as
//!   [PostgreSQL](#postgresql) has it, for a float too: its four bytes are taken for an `INTEGER`
//!   where an `i32` was bound before, and 1.5 is stored as 1069547520, without an error. The four
//!   bytes of an `i32` are taken for a float in the same way.
//! - In the text protocol of MySQL and MariaDB a `FLOAT` has six digits, which are enough for every
//!   value of these formats. Another number in such a column is rounded twice there: 1.000487 reads
//!   into an `f16` as 1.001, and from a prepared statement as 1.
//! - `raw_sql` on PostgreSQL gives each element of an array the type that was asked for, a `REAL`.
//!   So it reads an array of `DOUBLE PRECISION` through an `f32`, rounded twice: 1.0004882812509095
//!   reads as 1, and as 1.001 from a prepared statement. Read such an array with a prepared
//!   statement.
//! - A column of SQLite that is declared `TEXT` makes a text of a float, which sorts by its
//!   characters and does not read.
//!
//! [`f80`](crate::f80) and [`f128`](crate::aliases::f128) have values that no column of floats
//! holds, so writing or reading one there does not compile. Store its [`CanonicalText`], of at most
//! 29 and 44 characters. To compute with it in SQL, store the `f64` of `to_f64`, which is rounded.
#![cfg_attr(all(feature = "sqlx", not(doctest)), doc = include_str!("sqlx.md"))]
#![cfg_attr(all(feature = "diesel", not(doctest)), doc = include_str!("diesel.md"))]

pub use coefficient::{Coefficient, CoefficientValue};
pub use error::DbError;
pub use ordered::{OrderedBytes, OrderedValue};
pub use text::{CanonicalText, TextValue};

/// Hands each type that the adapters hold to the macro `$each`, as three groups of tokens: its
/// generic parameters, the type and its bounds.
macro_rules! held_types {
  ($each:ident) => {
    $each! { [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>] }
    $each! { [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr] }
    $each! { [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr] }
    $each! { [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr] }
    $each! { [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr] }
  };
}

mod coefficient;
mod error;
mod ordered;
// What the drivers share, in a build that has one of those that need it.
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite",
  feature = "postgres-types",
  feature = "sqlx"
))]
mod bytes;
#[cfg(feature = "diesel")]
mod diesel;
#[cfg(any(
  feature = "postgres-types",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod float;
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite",
  feature = "postgres-types",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod number;
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite",
  feature = "postgres-types",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod pg_numeric;
#[cfg(any(
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
mod pg_wire;
#[cfg(feature = "postgres-types")]
mod postgres_types;
#[cfg(feature = "sqlx")]
mod sqlx;
mod text;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

mod sealed {
  use core::fmt;

  use super::DbError;
  use crate::layout::Token;

  /// Seals [`OrderedValue`](super::OrderedValue) and carries the work of
  /// [`OrderedBytes`](super::OrderedBytes). The methods take a [`Token`], which only this crate can
  /// make, so that no other crate can call them, and each requires a slice of `ORDERED_LEN` bytes.
  pub trait OrderedCore: Sized {
    /// The number of bytes of every value.
    const ORDERED_LEN: usize;

    /// Writes the bytes of the value to `out`. Requires `out.len() == ORDERED_LEN`.
    fn write_ordered(&self, out: &mut [u8], token: Token);

    /// The value whose bytes are `bytes`. Requires `bytes.len() == ORDERED_LEN`.
    fn read_ordered(bytes: &[u8], token: Token) -> Result<Self, DbError>;
  }

  /// Seals [`TextValue`](super::TextValue) and carries the work of
  /// [`CanonicalText`](super::CanonicalText). The methods take a [`Token`], as those of
  /// [`OrderedCore`] do.
  pub trait TextCore: Sized {
    /// The length of the longest text of a value.
    const MAX_LEN: usize;

    /// Writes the one text of the value, whatever the flags of `f`.
    fn fmt_text(&self, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result;

    /// Read exactly the spelling that `fmt_text` writes.
    fn read_text(text: &str, token: Token) -> Result<Self, DbError>;

    /// The error of a value that has no text of its own, as the NaN of a float has none. A driver
    /// asks before it writes the text.
    #[inline]
    fn check(&self, _: Token) -> Result<(), DbError> {
      Ok(())
    }
  }

  /// Seals [`CoefficientValue`](super::CoefficientValue) and carries the work of
  /// [`Coefficient`](super::Coefficient). The methods take a [`Token`], as those of
  /// [`OrderedCore`] do.
  pub trait CoefficientCore: Sized {
    /// The number of digits of the coefficient, as a type.
    type Digits;

    /// The number of digits of the coefficient. The name is its own, so that `T::DIGITS` stays that
    /// of `FixedDecimal` where both are bounds of `T`.
    const COEFFICIENT_DIGITS: u32;

    /// Whether the type is signed. The name is its own for the same reason.
    const COEFFICIENT_SIGNED: bool;

    /// The coefficient, if an `i64` holds it, as it does up to 18 digits.
    fn coefficient(&self, token: Token) -> Option<i64>;

    /// The value whose coefficient is the integer in `limbs`, least significant first, in two's
    /// complement. Requires a limb.
    fn from_coefficient<const N: usize>(limbs: &[u64; N], token: Token) -> Result<Self, DbError>;
  }

  /// Implemented only for `B1`, the result of `Digits <= 18`, the digits of which an `i64` holds
  /// every coefficient.
  #[diagnostic::on_unimplemented(
    message = "an integer column holds a coefficient of at most 18 digits",
    label = "this decimal has more than 18 digits",
    note = "`OrderedBytes` holds a decimal of any number of digits, and sorts as the values do"
  )]
  pub trait FitsCoefficient {}

  impl FitsCoefficient for typenum::B1 {}

  /// Implemented only for `B1`, the result of `Bits <= n`, the bits of every integer that a column
  /// of native integers holds.
  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "diesel-postgres",
    feature = "diesel-sqlite"
  ))]
  #[diagnostic::on_unimplemented(
    message = "the type of this column does not hold every value of this integer",
    label = "this integer has more bits",
    note = "`SmallInt`, `Integer` and `BigInt` hold a `Uint` of 15, 31 and 63 bits, and an `Int` of one bit more; `Unsigned<BigInt>` of MySQL holds a `Uint` of 64"
  )]
  pub trait FitsIntegerColumn {}

  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "diesel-postgres",
    feature = "diesel-sqlite"
  ))]
  impl FitsIntegerColumn for typenum::B1 {}

  /// Implemented only for `B1`, the result of `Digits <= 65` and of `Fraction <= 30`, the digits
  /// that a `DECIMAL` of MySQL holds.
  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  #[diagnostic::on_unimplemented(
    message = "MySQL's DECIMAL holds 65 digits, 30 of them after the point",
    label = "this decimal has more digits",
    note = "`OrderedBytes` and `CanonicalText` hold a decimal of any number of digits"
  )]
  pub trait FitsMysqlDecimal {}

  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  impl FitsMysqlDecimal for typenum::B1 {}

  /// Implemented for `(Digits, Repr)` pairs whose `DynamicDecimal<Digits, Repr>` fits MySQL's
  /// `DECIMAL` column: fixed storages of at most 65 digits (compile-time bound) and `Growable`
  /// (whose 65-digit limit is checked at run time).
  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  #[diagnostic::on_unimplemented(
    message = "MySQL's DECIMAL holds at most 65 digits",
    label = "this fixed-width dynamic decimal has more than 65 digits"
  )]
  pub trait FitsMysqlDynamic {}

  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  mod mysql_dynamic {
    #[cfg(any(feature = "std", feature = "alloc"))]
    extern crate alloc;

    #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
    use alloc::sync::Arc;
    #[cfg(any(feature = "std", feature = "alloc"))]
    use alloc::{boxed::Box, rc::Rc};

    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    use triomphe::Arc as TriompheArc;
    use typenum::{IsLessOrEqual, LeEq, U65};

    use super::{FitsMysqlDecimal, FitsMysqlDynamic};
    use crate::{Int, Uint};

    macro_rules! mysql_dynamic_natives {
      ($($repr:ty),+ $(,)?) => {$(
        impl<D> FitsMysqlDynamic for (D, $repr)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}
      )+};
    }

    mysql_dynamic_natives!(i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);

    macro_rules! mysql_dynamic_arrays {
      ($($int:ident: $limb:ty),+ $(,)?) => {$(
        impl<D, B, const N: usize> FitsMysqlDynamic for (D, $int<B, [$limb; N]>)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}

        #[cfg(any(feature = "std", feature = "alloc"))]
        impl<D, B, const N: usize> FitsMysqlDynamic for (D, $int<B, Box<[$limb; N]>>)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}

        #[cfg(any(feature = "std", feature = "alloc"))]
        impl<D, B, const N: usize> FitsMysqlDynamic for (D, $int<B, Rc<[$limb; N]>>)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}

        #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
        impl<D, B, const N: usize> FitsMysqlDynamic for (D, $int<B, Arc<[$limb; N]>>)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}

        #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
        impl<D, B, const N: usize> FitsMysqlDynamic for (D, $int<B, TriompheArc<[$limb; N]>>)
        where
          D: IsLessOrEqual<U65>,
          LeEq<D, U65>: FitsMysqlDecimal,
        {}
      )+};
    }

    mysql_dynamic_arrays!(Int: u32, Uint: u32, Int: u64, Uint: u64);

    #[cfg(any(feature = "std", feature = "alloc"))]
    impl<D> FitsMysqlDynamic for (D, crate::Growable) {}
  }

  /// Implemented only for `B1`, the result of `Bits <= 215` for an unsigned integer and of
  /// `Bits <= 216` for a signed one, whose values have at most 65 digits.
  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  #[diagnostic::on_unimplemented(
    message = "MySQL's DECIMAL holds an integer of at most 215 bits, or 216 with a sign",
    label = "this integer has more bits",
    note = "`OrderedBytes` and `CanonicalText` hold an integer of any width"
  )]
  pub trait FitsMysqlInteger {}

  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  impl FitsMysqlInteger for typenum::B1 {}

  /// Implemented only for `B1`, the result of `Bits <= 63` for an unsigned integer and of
  /// `Bits <= 64` for a signed one, whose values an `i64` holds.
  #[cfg(any(feature = "sqlx-any", feature = "sqlx-sqlite"))]
  #[diagnostic::on_unimplemented(
    message = "SQLite's INTEGER holds an integer of at most 63 bits, or 64 with a sign",
    label = "this integer has more bits",
    note = "`OrderedBytes` and `CanonicalText` hold an integer of any width"
  )]
  pub trait FitsSqlInteger {}

  #[cfg(any(feature = "sqlx-any", feature = "sqlx-sqlite"))]
  impl FitsSqlInteger for typenum::B1 {}
}
