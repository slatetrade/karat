//! [`Coefficient`], a decimal as the integer that an integer column holds.

use typenum::{IsLessOrEqual, LeEq, U18};

use super::{
  DbError,
  sealed::{CoefficientCore, FitsCoefficient},
};
use crate::{
  Decimal, Rounded, int,
  layout::{InlineCore, Layout, LayoutDigits, Storage, Token},
};

/// A decimal as its coefficient, for an integer column: 2.5 with eight fraction digits is
/// 250000000.
///
/// SQL compares and sorts the coefficients of one type as the values, and a sum of them is the
/// coefficient of the sum. But the integer says neither that it is a coefficient nor what its scale
/// is, and nothing can check that:
///
/// 1. Never read with it a column that held whole amounts: 12 becomes 0.00000012. On SQLite a
///    column declared `DECIMAL` is one, since it keeps 12.00 as the integer 12.
/// 2. When the `Fraction` of the type changes, write the column anew: 116.5 with eight fraction
///    digits reads as 1.165 with ten. More integral digits need no rewrite.
/// 3. Let the name of the column say the scale: `amount_e8`.
/// 4. Bind this adapter and nothing else, in a filter too. A `Coefficient` of another `Fraction`
///    compares as another amount: 1 with ten fraction digits is 100 with eight.
/// 5. What SQL computes from the column is a coefficient too, so read it as a `Coefficient`. Read
///    as the plain decimal, a `sum` is an amount `10^Fraction` times too large, without an error,
///    and so is an `avg` on SQLite, which a [`Rounded`] reads.
/// 6. In SQL, add and subtract a `Coefficient` of the same `Fraction`, and multiply by a whole
///    number. Everything else is the integer arithmetic of the server: the table below.
///
/// A plain [`Decimal`] refuses to read every integer column. It cannot refuse what a server does
/// with a value on its way in, nor a sum on its way out.
///
/// ```
/// use karat::{
///   Decimal,
///   db::{Coefficient, DbError},
///   typenum::{U8, U10},
/// };
///
/// type Amount = Decimal<U10, U8>;
///
/// let amount: Amount = "2.5".parse()?;
/// assert_eq!(Coefficient(amount).to_i64(), 250_000_000);
/// assert_eq!(Coefficient::try_from_i64(250_000_000), Ok(Coefficient(amount)));
///
/// // One more than the coefficient of the largest amount.
/// let read = Coefficient::<Amount>::try_from_i64(1_000_000_000_000_000_000);
/// assert_eq!(read, Err(DbError::OutOfRange));
/// # Ok::<(), karat::ParseError>(())
/// ```
///
/// # Digits
///
/// An `i64` holds every coefficient of 18 digits, and not every one of 19. So
/// [`to_i64`](Self::to_i64) and the drivers write a type of at most 18 digits, `Integral` and
/// `Fraction` together, and a longer one does not compile. Reading takes every type, because a sum
/// can have more digits than its rows: `Coefficient<Decimal<U20, U8>>`.
///
/// # In a column
///
/// | SQL on the column | PostgreSQL, `bigint` | MySQL and MariaDB, `BIGINT` | SQLite, no type |
/// |---|---|---|---|
/// | `=`, `<>`, `IN`, joins, `UNIQUE`, `GROUP BY`, `DISTINCT`, `count`, `<`, `BETWEEN`, `ORDER BY`, range scans of an index, `max`, `min` | right | right | right |
/// | `sum` | exact, a `NUMERIC`, past `i64` too | exact, a `DECIMAL`, past `i64` too | exact; past `i64` the error `integer overflow` |
/// | `a + $1`, `a - $1` with a `Coefficient` of the same `Fraction`; `a * 3` | exact; past `i64` error 22003 | exact; past `i64` error 1690 | exact; past `i64` a `REAL`, which the `CHECK` refuses in an `UPDATE` and the reader in a `SELECT` |
/// | the same in an `UPDATE`, past the range of the type | the `CHECK` refuses it | the `CHECK` refuses it | the `CHECK` refuses it |
/// | `a * b` of two such columns | **wrong by the scale, without an error:** 2.5 times 4 is 10^17, which reads as 1000000000; past `i64` error 22003 | the same; error 1690 | the same; past `i64` a `REAL` |
/// | `a / 3` | **cut toward zero, without an error** | in an `UPDATE` **rounded and stored, without an error**; in a `SELECT` a `DECIMAL` with a scale: [`UnexpectedType`](DbError::UnexpectedType) | **cut toward zero, without an error** |
/// | `avg` | [`UnexpectedType`](DbError::UnexpectedType): a `NUMERIC` with a scale. From about 10^16 on the server gives it none, and it reads **rounded to a whole coefficient, without an error** | `UnexpectedType`: a `DECIMAL` with a scale | "mismatched types" in `sqlx`, `UnexpectedType` in `diesel` and `rusqlite`: a `REAL` |
/// | a float or a decimal beside the column, `a * 1.05`, written back | **rounded and stored, without an error** | the same | the `CHECK` refuses it |
/// | a typed number, `a > 5` | **wrong, without an error:** 5 is 0.00000005 | the same | the same |
///
/// The `CHECK` of the column holds the range of the type, `10^(Integral + Fraction) - 1` on both
/// sides. Without it `a + $1` can store an amount that the type then refuses to read:
///
/// ```sql
/// -- PostgreSQL, MySQL and MariaDB
/// amount_e8 bigint NOT NULL CHECK (amount_e8 BETWEEN -999999999999999999 AND 999999999999999999)
/// -- SQLite, without a type, or `ANY` in a `STRICT` table
/// amount_e8 NOT NULL CHECK (typeof(amount_e8) = 'integer'
///   AND amount_e8 BETWEEN -999999999999999999 AND 999999999999999999)
/// ```
///
/// A column that is declared `INTEGER` on SQLite turns the text `12` and a whole float into an
/// integer before the `CHECK` can see them: 1234567890.12345679 times 1.0 is stored as
/// 1234567890.1234568.
///
/// `postgres` writes a `Coefficient` to a `BIGINT` alone. Beside a `sum`, which is a `NUMERIC`,
/// cast the parameter: `sum(amount_e8) > $1::bigint`. `sqlx` needs no cast there. But it also
/// writes the coefficient into a `NUMERIC` column, as an amount `10^Fraction` times too large,
/// without an error.
///
/// On MySQL and MariaDB the server converts what is written to the column, so there a plain
/// decimal and a text are stored too, without an error: 2.5 as 3, which is 0.00000003. Beside a
/// `sum` MySQL gives the parameter thirty fraction digits, and the result is no coefficient:
/// `sum(amount_e8) + CAST(? AS SIGNED)`.
///
/// `diesel` gives a `sum` of the column the type `Numeric`, which the plain decimal has too. Load
/// it as an `Option<Coefficient<_>>`, and never compare it with an amount.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::BigInt)
)]
#[repr(transparent)]
pub struct Coefficient<T>(
  /// The value.
  pub T,
);

/// A type that [`Coefficient`] holds: a [`Decimal`], alone or in a [`Rounded`], in every storage.
///
/// A [`Scaled`](crate::Scaled) is none, since the integer has no place for the scale of its text:
/// store its `value()` and its `scale()` in two columns. Nor is an integer, which an integer column
/// holds as it is. This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`Coefficient` does not hold this type",
  note = "it holds a `Decimal`, alone or in a `Rounded`",
  note = "store a `Scaled` in two columns, its `value()` and its `scale()`, and an integer as itself"
)]
pub trait CoefficientValue: CoefficientCore {}

impl<T: CoefficientValue> Coefficient<T> {
  /// The coefficient of the value, the value times `10^Fraction`. It takes a type of at most 18
  /// digits.
  #[must_use]
  #[inline]
  pub fn to_i64(&self) -> i64
  where
    T::Digits: IsLessOrEqual<U18>,
    LeEq<T::Digits, U18>: FitsCoefficient,
  {
    match self.0.coefficient(Token::new()) {
      Some(coefficient) => coefficient,
      None => unreachable!("an `i64` holds 18 digits"),
    }
  }

  /// Reads the value whose coefficient is `coefficient`, for a type of any number of digits.
  ///
  /// # Errors
  ///
  /// - [`DbError::OutOfRange`] for a coefficient beyond `10^(Integral + Fraction) - 1` on either
  ///   side;
  /// - [`DbError::Negative`] for one below zero, if the type is unsigned.
  #[inline]
  pub fn try_from_i64(coefficient: i64) -> Result<Self, DbError> {
    Self::from_native(i128::from(coefficient))
  }

  /// The value of a coefficient that a native integer holds.
  pub(super) fn from_native(coefficient: i128) -> Result<Self, DbError> {
    T::from_coefficient(&int::i128::to_limbs(coefficient), Token::new()).map(Self)
  }
}

impl<T> Coefficient<T> {
  /// Returns the value.
  #[must_use]
  #[inline]
  pub fn into_inner(self) -> T {
    self.0
  }
}

impl<T> From<T> for Coefficient<T> {
  #[inline]
  fn from(value: T) -> Self {
    Self(value)
  }
}

impl<I, F, R> CoefficientValue for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
}

impl<I, F, R> CoefficientCore for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Digits = <(I, F) as LayoutDigits<R>>::Digits;

  const COEFFICIENT_DIGITS: u32 = Self::DIGITS;

  const COEFFICIENT_SIGNED: bool = R::SIGNED;

  #[inline]
  fn coefficient(&self, _: Token) -> Option<i64> {
    self.repr.twin(Token::new()).checked_convert(Token::new())
  }

  fn from_coefficient<const N: usize>(limbs: &[u64; N], _: Token) -> Result<Self, DbError> {
    if !R::SIGNED && limbs[N - 1] >> 63 == 1 {
      return Err(DbError::Negative);
    }
    <R::Inline as InlineCore>::checked_read_limbs(limbs, true, Token::new())
      .filter(|coefficient| coefficient.within_layout::<(I, F), R>(Token::new()))
      .map(|coefficient| Self::from_coeff(R::from_twin(coefficient, Token::new())))
      .ok_or(DbError::OutOfRange)
  }
}

impl<D: CoefficientValue, P> CoefficientValue for Rounded<D, P> {}

impl<D: CoefficientCore, P> CoefficientCore for Rounded<D, P> {
  type Digits = D::Digits;

  const COEFFICIENT_DIGITS: u32 = D::COEFFICIENT_DIGITS;

  const COEFFICIENT_SIGNED: bool = D::COEFFICIENT_SIGNED;

  #[inline]
  fn coefficient(&self, token: Token) -> Option<i64> {
    self.as_inner().coefficient(token)
  }

  #[inline]
  fn from_coefficient<const N: usize>(limbs: &[u64; N], token: Token) -> Result<Self, DbError> {
    D::from_coefficient(limbs, token).map(Self::new)
  }
}

// One impl for every type breaks the orphan rule (E0210).
impl<I, F, R> From<Coefficient<Decimal<I, F, R>>> for Decimal<I, F, R> {
  #[inline]
  fn from(stored: Coefficient<Self>) -> Self {
    stored.0
  }
}

impl<D, P> From<Coefficient<Rounded<D, P>>> for Rounded<D, P> {
  #[inline]
  fn from(stored: Coefficient<Self>) -> Self {
    stored.0
  }
}
