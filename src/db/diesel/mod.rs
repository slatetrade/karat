//! `diesel` (`2`), for every backend at once: the types of `diesel` that a value has, which most
//! types of this crate name themselves where they derive `AsExpression`, and the wrappers.
//!
//! What a backend writes and reads stands in `backend`, once for all of them, and what its values
//! are in a module of its own. The crate is `::diesel` here, since `diesel` is this module.

use ::diesel::{
  backend::Backend,
  deserialize::{self, FromSql, Queryable},
  expression::{AsExpression, TypedExpressionType},
  serialize::{self, Output, ToSql},
  sql_types::{Numeric, SingleValue, SqlType},
};

use crate::{Rounded, Saturating, Wrapping};

#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres",
  feature = "diesel-sqlite"
))]
#[macro_use]
mod backend;
#[cfg(any(
  feature = "diesel-mariadb",
  feature = "diesel-mysql",
  feature = "diesel-postgres"
))]
mod buffer;
#[cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))]
pub(super) mod mysql;
#[cfg(feature = "diesel-postgres")]
pub(super) mod postgres;
#[cfg(feature = "diesel-sqlite")]
mod sqlite;

/// A `Rounded` is written as the decimal in it, where a backend writes that.
#[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
impl<D, P, DB> ToSql<Numeric, DB> for Rounded<D, P>
where
  DB: Backend,
  D: ToSql<Numeric, DB>,
{
  #[inline]
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
    <D as ToSql<Numeric, DB>>::to_sql(self.as_inner(), out)
  }
}

/// Implements the traits of `diesel` for a wrapper, which is in every column what the value in it
/// is.
macro_rules! wrappers {
  ($($wrapper:ident),+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, ST> AsExpression<ST> for $wrapper<T>
    where
      T: AsExpression<ST>,
      ST: SqlType + TypedExpressionType,
    {
      type Expression = <T as AsExpression<ST>>::Expression;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        <T as AsExpression<ST>>::as_expression(self.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<'a, T, ST> AsExpression<ST> for &'a $wrapper<T>
    where
      &'a T: AsExpression<ST>,
      ST: SqlType + TypedExpressionType,
    {
      type Expression = <&'a T as AsExpression<ST>>::Expression;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        <&'a T as AsExpression<ST>>::as_expression(&self.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, ST, DB> ToSql<ST, DB> for $wrapper<T>
    where
      DB: Backend,
      T: ToSql<ST, DB>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        <T as ToSql<ST, DB>>::to_sql(&self.0, out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, ST, DB> FromSql<ST, DB> for $wrapper<T>
    where
      DB: Backend,
      T: FromSql<ST, DB>,
    {
      #[inline]
      fn from_sql(value: DB::RawValue<'_>) -> deserialize::Result<Self> {
        <T as FromSql<ST, DB>>::from_sql(value).map($wrapper)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, ST, DB> Queryable<ST, DB> for $wrapper<T>
    where
      DB: Backend,
      ST: SingleValue,
      Self: FromSql<ST, DB>,
    {
      type Row = Self;

      #[inline]
      fn build(row: Self) -> deserialize::Result<Self> {
        Ok(row)
      }
    }
  )+};
}

wrappers!(Wrapping, Saturating);
