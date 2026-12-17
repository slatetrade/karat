//! `diesel` (`2.2`) `AsExpression`, `ToSql`, `FromSql`, and `Queryable` implementations.
//!
//! - [`Decimal`], [`Scaled`], and [`Rounded`]: `Numeric` (`Pg`, `Mysql`, `Sqlite`) and `Text`
//!   (`Sqlite`), with zero-`unsafe` codecs reusing `PgNumericBuf` on PostgreSQL and enforcing
//!   exactness / single-rounding across every backend.
//! - [`FixedBytes`], [`FixedHash`], and [`FixedBits`]: `Binary` across `Pg`, `Mysql`, and `Sqlite`
//!   as exact `BYTES` big-endian wire bytes with zero `unsafe`.
//! - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`]: `Numeric` at every width, `Text` on
//!   `Sqlite`, lossless `SmallInt` / `Integer` / `BigInt` where the width fits, and lossless
//!   `TinyInt` / `Unsigned<...>` on `Mysql`, with polymorphic `FromSql` at every width.
//! - [`Wrapping`] and [`Saturating`]: transparent delegation.

#[cfg(any(
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
extern crate alloc;
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
extern crate std as host_std;

use ::diesel::{
  Queryable,
  backend::Backend,
  deserialize::{self, FromSql},
  expression::AsExpression,
  internal::derives::as_expression::Bound,
  serialize::{self, Output, ToSql},
  sql_types::{BigInt, Binary, Integer, Nullable, Numeric, SingleValue, SmallInt, Text},
};
use typenum::{B1, IsLessOrEqual, U15, U16, U31, U32, U63, U64};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, Saturating, Scaled, Storage,
  Uint, UintRepr, Wrapping,
};

#[cfg(feature = "diesel-mysql")]
mod mysql;
#[cfg(feature = "diesel-postgres")]
mod postgres;
#[cfg(feature = "diesel-sqlite")]
mod sqlite;

/// Stack chunk size used when streaming binary wire bytes into `std::io::Write` sinks.
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
const BINARY_STACK_BUF: usize = 256;

#[cfg(any(
  feature = "diesel-postgres",
  feature = "diesel-mysql",
  feature = "diesel-sqlite"
))]
#[inline]
pub(super) fn box_err<E: core::error::Error + Sync + Send + 'static>(
  err: E,
) -> self::alloc::boxed::Box<dyn core::error::Error + Sync + Send> {
  self::alloc::boxed::Box::new(err)
}

/// Streams exact big-endian bytes of [`FixedBytes`] into a `std::io::Write` sink without `unsafe`.
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
#[inline]
pub(super) fn write_fixed_bytes_io<B, R, W>(
  value: &FixedBytes<B, R>,
  out: &mut W,
) -> host_std::io::Result<()>
where
  B: FitsBytes<R>,
  R: BytesRepr,
  W: host_std::io::Write,
{
  use crate::layout::Token;

  let bytes = FixedBytes::<B, R>::BYTES;
  if bytes == 0 {
    return Ok(());
  }
  if let Some(slice) = value.repr.as_be_slice(B::U32, Token::new()) {
    return out.write_all(slice);
  }
  if bytes <= BINARY_STACK_BUF {
    let mut stack = [0u8; BINARY_STACK_BUF];
    let slice = &mut stack[..bytes];
    value.repr.write_be_bytes(slice, Token::new());
    out.write_all(slice)
  } else {
    write_streamed_io(out, bytes, |index| {
      value.repr.be_byte_at(index, B::U32, Token::new())
    })
  }
}

/// Streams exact big-endian bytes of [`FixedBits`] into a `std::io::Write` sink without `unsafe`.
#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
#[inline]
pub(super) fn write_fixed_bits_io<B, R, W>(
  value: &FixedBits<B, R>,
  out: &mut W,
) -> host_std::io::Result<()>
where
  B: FitsBits<R>,
  R: UintRepr,
  W: host_std::io::Write,
{
  use crate::{integer::byte_count, layout::Token};

  let bytes = byte_count(B::U32);
  if bytes == 0 {
    return Ok(());
  }
  let repr = &value.as_uint().repr;
  if bytes <= BINARY_STACK_BUF {
    let mut stack = [0u8; BINARY_STACK_BUF];
    let slice = &mut stack[..bytes];
    repr.write_bytes(slice, true, Token::new());
    out.write_all(slice)
  } else {
    write_streamed_io(out, bytes, |index| {
      repr.byte_at(bytes - 1 - index, Token::new())
    })
  }
}

#[cfg(any(feature = "diesel-postgres", feature = "diesel-mysql"))]
#[cold]
fn write_streamed_io<W: host_std::io::Write>(
  out: &mut W,
  len: usize,
  mut byte_at: impl FnMut(usize) -> u8,
) -> host_std::io::Result<()> {
  let mut buf = [0u8; BINARY_STACK_BUF];
  let mut offset = 0usize;
  while offset < len {
    let chunk = (len - offset).min(BINARY_STACK_BUF);
    for (i, slot) in buf[..chunk].iter_mut().enumerate() {
      *slot = byte_at(offset + i);
    }
    out.write_all(&buf[..chunk])?;
    offset += chunk;
  }
  Ok(())
}

/// Generates `AsExpression<ST>`, `AsExpression<Nullable<ST>>` (for `Self`, `&Self`, and `&&Self`),
/// and `ToSql<Nullable<ST>, Db>` for a generic type.
macro_rules! impl_diesel_as_expression {
  (
    feature = $feat:literal;
    generics = [$($gen:tt)*];
    ty = $ty:ty;
    where = [$($wh:tt)*];
    sql_types = [$($st:ty),+ $(,)?];
  ) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<$st> for $ty
    where
      $($wh)*
    {
      type Expression = Bound<$st, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<Nullable<$st>> for $ty
    where
      $($wh)*
    {
      type Expression = Bound<Nullable<$st>, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<$st> for &$ty
    where
      $($wh)*
    {
      type Expression = Bound<$st, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<Nullable<$st>> for &$ty
    where
      $($wh)*
    {
      type Expression = Bound<Nullable<$st>, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<$st> for &&$ty
    where
      $($wh)*
    {
      type Expression = Bound<$st, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*> AsExpression<Nullable<$st>> for &&$ty
    where
      $($wh)*
    {
      type Expression = Bound<Nullable<$st>, Self>;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        Bound::new(self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feat)))]
    impl<$($gen)*, Db> ToSql<Nullable<$st>, Db> for $ty
    where
      $($wh)*
      Db: Backend,
      Self: ToSql<$st, Db>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Db>) -> serialize::Result {
        ToSql::<$st, Db>::to_sql(self, out)
      }
    }
  )+};
}

#[cfg(feature = "diesel-mysql")]
pub(super) use impl_diesel_as_expression;

/// Generates `Queryable<St, Db>` (which also unlocks Diesel's blanket `FromSqlRow`) for a generic
/// type.
macro_rules! impl_diesel_queryable {
  (
    generics = [$($gen:tt)*];
    ty = $ty:ty;
    where = [$($wh:tt)*];
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<$($gen)*, Db, St> Queryable<St, Db> for $ty
    where
      $($wh)*
      Db: Backend,
      St: SingleValue,
      Self: FromSql<St, Db>,
    {
      type Row = Self;

      #[inline]
      fn build(row: Self::Row) -> deserialize::Result<Self> {
        Ok(row)
      }
    }
  };
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` (`Numeric` and `Text`)
// ============================================================================

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [I, F, R];
  ty = Decimal<I, F, R>;
  where = [R: Storage, (I, F): Layout<R>,];
  sql_types = [Numeric, Text];
);
impl_diesel_queryable!(
  generics = [I, F, R];
  ty = Decimal<I, F, R>;
  where = [R: Storage, (I, F): Layout<R>,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [I, F, R];
  ty = Scaled<Decimal<I, F, R>>;
  where = [R: Storage, (I, F): Layout<R>,];
  sql_types = [Numeric, Text];
);
impl_diesel_queryable!(
  generics = [I, F, R];
  ty = Scaled<Decimal<I, F, R>>;
  where = [R: Storage, (I, F): Layout<R>,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [I, F, R, P];
  ty = Rounded<Decimal<I, F, R>, P>;
  where = [R: Storage, (I, F): Layout<R>,];
  sql_types = [Numeric, Text];
);
impl_diesel_queryable!(
  generics = [I, F, R, P];
  ty = Rounded<Decimal<I, F, R>, P>;
  where = [R: Storage, (I, F): Layout<R>,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [I, F, R, P];
  ty = Rounded<Scaled<Decimal<I, F, R>>, P>;
  where = [R: Storage, (I, F): Layout<R>,];
  sql_types = [Numeric, Text];
);
impl_diesel_queryable!(
  generics = [I, F, R, P];
  ty = Rounded<Scaled<Decimal<I, F, R>>, P>;
  where = [R: Storage, (I, F): Layout<R>,];
);

// ============================================================================
// `FixedBytes`, `FixedHash`, and `FixedBits` (`Binary`)
// ============================================================================

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = FixedBytes<B, R>;
  where = [B: FitsBytes<R>, R: BytesRepr,];
  sql_types = [Binary];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = FixedBytes<B, R>;
  where = [B: FitsBytes<R>, R: BytesRepr,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = FixedHash<B, R>;
  where = [B: FitsBytes<R>, R: BytesRepr,];
  sql_types = [Binary];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = FixedHash<B, R>;
  where = [B: FitsBytes<R>, R: BytesRepr,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = FixedBits<B, R>;
  where = [B: FitsBits<R>, R: UintRepr,];
  sql_types = [Binary];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = FixedBits<B, R>;
  where = [B: FitsBits<R>, R: UintRepr,];
);

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt`
// ============================================================================

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R>, R: UintRepr,];
  sql_types = [Numeric, Text];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U15, Output = B1>, R: UintRepr,];
  sql_types = [SmallInt];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U31, Output = B1>, R: UintRepr,];
  sql_types = [Integer];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U63, Output = B1>, R: UintRepr,];
  sql_types = [BigInt];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = Uint<B, R>;
  where = [B: FitsBits<R>, R: UintRepr,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R>, R: IntRepr,];
  sql_types = [Numeric, Text];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U16, Output = B1>, R: IntRepr,];
  sql_types = [SmallInt];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U32, Output = B1>, R: IntRepr,];
  sql_types = [Integer];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R> + IsLessOrEqual<U64, Output = B1>, R: IntRepr,];
  sql_types = [BigInt];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = Int<B, R>;
  where = [B: FitsBits<R>, R: IntRepr,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer>, R: NonZeroUintRepr,];
  sql_types = [Numeric, Text];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U15, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [SmallInt];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U31, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [Integer];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U63, Output = B1>, R: NonZeroUintRepr,];
  sql_types = [BigInt];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = NonZeroUint<B, R>;
  where = [B: FitsBits<R::Integer>, R: NonZeroUintRepr,];
);

impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer>, R: NonZeroIntRepr,];
  sql_types = [Numeric, Text];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U16, Output = B1>, R: NonZeroIntRepr,];
  sql_types = [SmallInt];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U32, Output = B1>, R: NonZeroIntRepr,];
  sql_types = [Integer];
);
impl_diesel_as_expression!(
  feature = "diesel";
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer> + IsLessOrEqual<U64, Output = B1>, R: NonZeroIntRepr,];
  sql_types = [BigInt];
);
impl_diesel_queryable!(
  generics = [B, R];
  ty = NonZeroInt<B, R>;
  where = [B: FitsBits<R::Integer>, R: NonZeroIntRepr,];
);

// ============================================================================
// `Wrapping` and `Saturating` (transparent delegation)
// ============================================================================

macro_rules! wrapper_diesel {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, St> AsExpression<St> for $wrapper<T>
    where
      T: AsExpression<St>,
    {
      type Expression = T::Expression;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        self.0.as_expression()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<'a, T, St> AsExpression<St> for &'a $wrapper<T>
    where
      &'a T: AsExpression<St>,
    {
      type Expression = <&'a T as AsExpression<St>>::Expression;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        <&'a T as AsExpression<St>>::as_expression(&self.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<'b, T, St> AsExpression<St> for &&'b $wrapper<T>
    where
      &'b T: AsExpression<St>,
    {
      type Expression = <&'b T as AsExpression<St>>::Expression;

      #[inline]
      fn as_expression(self) -> Self::Expression {
        let inner: &'b $wrapper<T> = *self;
        <&'b T as AsExpression<St>>::as_expression(&inner.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, St, Db> ToSql<St, Db> for $wrapper<T>
    where
      Db: Backend,
      T: ToSql<St, Db>,
    {
      #[inline]
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Db>) -> serialize::Result {
        self.0.to_sql(out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, St, Db> FromSql<St, Db> for $wrapper<T>
    where
      Db: Backend,
      T: FromSql<St, Db>,
    {
      #[inline]
      fn from_sql(bytes: Db::RawValue<'_>) -> deserialize::Result<Self> {
        T::from_sql(bytes).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<T, St, Db> Queryable<St, Db> for $wrapper<T>
    where
      Db: Backend,
      St: SingleValue,
      Self: FromSql<St, Db>,
    {
      type Row = Self;

      #[inline]
      fn build(row: Self::Row) -> deserialize::Result<Self> {
        Ok(row)
      }
    }
  )+};
}

wrapper_diesel!(Wrapping, Saturating);
