//! `rusqlite` (`0.43`): SQLite, where an integer has 64 bits and no number is a decimal.
//!
//! The driver hands over every value, a `NULL` too, without a look at its type. A value has a type
//! of its own, whatever its column is declared, and the `match` in each reader here is all that
//! decides.

extern crate alloc;

use core::{error::Error, fmt::Write as _};

use self::alloc::{string::String, vec};
use ::rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use typenum::{IsLessOrEqual, LeEq, U18, U63, U64};

use super::{
  CanonicalText, Coefficient, CoefficientValue, DbError, OrderedBytes, OrderedValue, TextValue,
  bytes::{read_bits, read_seq},
  float::FitsReal,
  number::{FromNumber, Number},
  sealed::{FitsCoefficient, FitsSqlInteger},
};
use crate::{
  BinaryFloat, BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes,
  FixedHash, Float, FloatLayout, FloatRepr, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr,
  NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Saturating, Scaled, Storage, Uint,
  UintRepr, Wrapping,
  integer::Parts,
  layout::Token,
  width::{IntCore, UintCore},
};

/// The driver's error for a value that is not written, with `error` as its source.
fn unwritten(error: impl Error + Send + Sync + 'static) -> ::rusqlite::Error {
  ::rusqlite::Error::ToSqlConversionFailure(error.into())
}

/// Why a type does not read `value`. A `NULL` is the driver's own error, which names the column.
fn refused(value: ValueRef<'_>) -> FromSqlError {
  match value {
    ValueRef::Null => FromSqlError::InvalidType,
    _ => FromSqlError::other(DbError::UnexpectedType),
  }
}

/// The number in `value`.
fn number(value: ValueRef<'_>) -> FromSqlResult<Number<'_>> {
  match value {
    ValueRef::Integer(integer) => Ok(integer.into()),
    ValueRef::Real(float) => Ok(float.into()),
    _ => Err(refused(value)),
  }
}

/// Implements `FromSql` for types that read a number, written `[parameters] [type] [bounds];`.
macro_rules! read_numbers {
  ($([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*];)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<$($generics)*> FromSql for $($number)*
    where
      $($bounds)*
    {
      fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Self::from_number(number(value)?).map_err(FromSqlError::other)
      }
    }
  )+};
}

/// Implements both traits for an integer and for its non-zero one, written `integer: storage,
/// non-zero integer: storage, core, most bits`. A wider one does not compile.
macro_rules! integers {
  (
    $integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident, $core:ident, $most:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<B, R> ToSql for $integer<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $repr,
    {
      fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
        Ok(($core::word(&self.repr, 0, Token::new()) as i64).into())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<B, R> ToSql for $nonzero<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $nonzero_repr,
    {
      fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
        Ok(($core::word(&self.integer().repr, 0, Token::new()) as i64).into())
      }
    }

    read_numbers! {
      [B, R] [$integer<B, R>]
        [B: FitsBits<R> + IsLessOrEqual<$most>, LeEq<B, $most>: FitsSqlInteger, R: $repr];
      [B, R] [$nonzero<B, R>] [
        B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
        LeEq<B, $most>: FitsSqlInteger,
        R: $nonzero_repr
      ];
    }
  };
}

integers!(Uint: UintRepr, NonZeroUint: NonZeroUintRepr, UintCore, U63);
integers!(Int: IntRepr, NonZeroInt: NonZeroIntRepr, IntCore, U64);

// A `Rounded` is read from a float, and written by nothing here, as the decimal in it is not.
read_numbers! {
  [I, F, R, P] [Rounded<Decimal<I, F, R>, P>] [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
  [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
  [T] [Coefficient<T>] [T: CoefficientValue];
}

#[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
impl<T> ToSql for Coefficient<T>
where
  T: CoefficientValue,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
    Ok(self.to_i64().into())
  }
}

// SQLite keeps a whole float as an integer in a column that is declared `NUMERIC`, and a float has
// no unit that the integer could be mistaken in. So both kinds of number are read.
read_numbers! {
  [E, M, C, R] [Float<E, M, C, R>] [(E, M, C): FloatLayout<R> + FitsReal, R: FloatRepr];
}

#[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
impl<E, M, C, R> ToSql for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R> + FitsReal,
  R: FloatRepr,
{
  /// Writes the `f64` of the same value. SQLite stores a `NULL` for a NaN, so that is an error.
  fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
    if BinaryFloat::is_nan(self) {
      return Err(unwritten(DbError::NotANumber));
    }
    Ok(BinaryFloat::to_f64(self).into())
  }
}

/// Implements both traits for types whose column holds the `BYTES` bytes of a value, written
/// `[parameters] [type] [bounds]: writer, reader`.
macro_rules! bytes {
  ($([$($generics:tt)*] [$($held:tt)*] [$($bounds:tt)*]: $write:expr, $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<$($generics)*> ToSql for $($held)*
    where
      $($bounds)*
    {
      /// Writes the bytes into one block, which SQLite copies.
      fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
        let mut bytes = vec![0u8; Self::BYTES];
        $write(self, &mut bytes);
        Ok(bytes.into())
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<$($generics)*> FromSql for $($held)*
    where
      $($bounds)*
    {
      fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value {
          ValueRef::Blob(bytes) => $read(bytes).map_err(FromSqlError::other),
          _ => Err(refused(value)),
        }
      }
    }
  )+};
}

bytes! {
  [T] [OrderedBytes<T>] [T: OrderedValue]: Self::copy_bytes_to, Self::try_from_slice;
  [B, R] [FixedBytes<B, R>] [B: FitsBytes<R>, R: BytesRepr]:
    FixedByteSeq::copy_be_bytes_to, read_seq::<Self>;
  [B, R] [FixedHash<B, R>] [B: FitsBytes<R>, R: BytesRepr]:
    FixedByteSeq::copy_be_bytes_to, read_seq::<Self>;
  [B, R] [FixedBits<B, R>] [B: FitsBits<R>, R: UintRepr]:
    Self::copy_be_bytes_to, read_bits::<B, R>;
}

#[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
impl<T: TextValue> ToSql for CanonicalText<T> {
  /// Writes the text into one block, which SQLite copies.
  fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
    self.0.check(Token::new()).map_err(unwritten)?;
    let mut text = String::with_capacity(Self::MAX_LEN);
    write!(text, "{self}").map_err(unwritten)?;
    Ok(text.into())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
impl<T: TextValue> FromSql for CanonicalText<T> {
  fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
    let ValueRef::Text(bytes) = value else {
      return Err(refused(value));
    };
    // SQLite does not look whether a text is UTF-8.
    let text = str::from_utf8(bytes).map_err(|_| FromSqlError::other(DbError::Malformed))?;
    text.parse::<Self>().map_err(FromSqlError::other)
  }
}

/// Implements both traits for a wrapper, which is in a column what the value in it is.
macro_rules! wrappers {
  ($($wrapper:ident),+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<T: ToSql> ToSql for $wrapper<T> {
      #[inline]
      fn to_sql(&self) -> ::rusqlite::Result<ToSqlOutput<'_>> {
        self.0.to_sql()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "rusqlite")))]
    impl<T: FromSql> FromSql for $wrapper<T> {
      #[inline]
      fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        T::column_result(value).map($wrapper)
      }
    }
  )+};
}

wrappers!(Wrapping, Saturating);
