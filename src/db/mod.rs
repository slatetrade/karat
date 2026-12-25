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
//!   that the table above names.
//! - A value of the server that a type does not hold is a [`DbError`], which
//!   [`DbError::find`] finds in the error of the driver. A column of another type is the driver's
//!   own error, `WrongType` in `postgres` and "mismatched types" in `sqlx`, and so is a `NULL` for
//!   a type that is no `Option`, `WasNull` and `UnexpectedNullError`.
//! - `bind` of `sqlx` makes a text of the error of a value that it cannot write, in which `find`
//!   finds nothing. `try_bind` returns the error.
//! - `raw_sql` of `sqlx` reads the numbers, the texts and their arrays, and no bytes.
//! - A `Decimal` and a `Scaled` read a number that they hold exactly, and nothing else. A `Decimal`
//!   writes every fraction digit of its type, and a `Scaled` keeps its scale, to 16383, in a column
//!   without one.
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
//! The crate `sqlx`, with the feature `sqlx-mysql`, writes and reads these types, in every storage:
//!
//! | Type | The column | Reads |
//! |---|---|---|
//! | [`Decimal`](crate::Decimal), [`Scaled`](crate::Scaled) of at most 65 digits, 30 of them after the point | `DECIMAL(Integral + Fraction, Fraction)` | `DECIMAL` |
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
//! `OrderedBytes` or as `CanonicalText`. On a `DECIMAL` column SQL compares, sorts and adds as the
//! values do.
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
//! - The errors are those of `sqlx` above: "mismatched types", `UnexpectedNullError` and
//!   [`DbError`].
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
#![cfg_attr(all(feature = "sqlx", not(doctest)), doc = include_str!("sqlx.md"))]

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
#[cfg(any(feature = "postgres-types", feature = "sqlx"))]
mod bytes;
#[cfg(any(
  feature = "postgres-types",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod number;
#[cfg(any(
  feature = "postgres-types",
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod pg_numeric;
#[cfg(any(feature = "postgres-types", feature = "sqlx-postgres"))]
mod pg_wire;
#[cfg(feature = "postgres-types")]
mod postgres_types;
#[cfg(feature = "sqlx")]
mod sqlx;
mod text;

#[cfg(test)]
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

    /// The value that `text` writes, in any spelling that the type parses.
    fn read_text(text: &str, token: Token) -> Result<Self, DbError>;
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

  /// Implemented only for `B1`, the result of `Digits <= 65` and of `Fraction <= 30`, the digits
  /// that a `DECIMAL` of MySQL holds.
  #[cfg(feature = "sqlx-mysql")]
  #[diagnostic::on_unimplemented(
    message = "MySQL's DECIMAL holds 65 digits, 30 of them after the point",
    label = "this decimal has more digits",
    note = "`OrderedBytes` and `CanonicalText` hold a decimal of any number of digits"
  )]
  pub trait FitsMysqlDecimal {}

  #[cfg(feature = "sqlx-mysql")]
  impl FitsMysqlDecimal for typenum::B1 {}

  /// Implemented only for `B1`, the result of `Bits <= 215` for an unsigned integer and of
  /// `Bits <= 216` for a signed one, whose values have at most 65 digits.
  #[cfg(feature = "sqlx-mysql")]
  #[diagnostic::on_unimplemented(
    message = "MySQL's DECIMAL holds an integer of at most 215 bits, or 216 with a sign",
    label = "this integer has more bits",
    note = "`OrderedBytes` and `CanonicalText` hold an integer of any width"
  )]
  pub trait FitsMysqlInteger {}

  #[cfg(feature = "sqlx-mysql")]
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
