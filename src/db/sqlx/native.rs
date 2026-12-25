//! The numbers in the drivers that have the native integers and floats alone: SQLite, and `Any`,
//! which can be SQLite. A decimal has no type there, and neither has an integer that an `i64` does
//! not hold.

#[cfg(feature = "sqlx-any")]
use ::sqlx::Any;
#[cfg(feature = "sqlx-sqlite")]
use ::sqlx::Sqlite;
use ::sqlx::{Database, Decode, Encode, Type, encode::IsNull, error::BoxDynError};
use typenum::{IsLessOrEqual, LeEq, U18, U63, U64};

#[cfg(feature = "sqlx-any")]
use super::any;
#[cfg(feature = "sqlx-sqlite")]
use super::sqlite;
use crate::{
  Decimal, FitsBits, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, RoundingPolicy, Scaled, Storage, Uint, UintRepr,
  db::{
    Coefficient, CoefficientValue,
    number::FromNumber,
    sealed::{FitsCoefficient, FitsSqlInteger},
  },
  integer::Parts,
  layout::Token,
};

/// Implements `Type` and `Encode` for an integer and for its non-zero one, written `integer:
/// storage, non-zero integer: storage, 1 if it needs a bit more for a sign, most bits`. A wider one
/// does not compile.
macro_rules! integers {
  (
    $db:ident, $feature:literal, $driver:ident;
    $integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident, $sign:literal, $most:ty
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<B, R> Type<$db> for $integer<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $repr,
    {
      fn type_info() -> <$db as Database>::TypeInfo {
        $driver::integer(B::U32.saturating_add($sign))
      }

      fn compatible(ty: &<$db as Database>::TypeInfo) -> bool {
        $driver::is_integer(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<B, R> Encode<'_, $db> for $integer<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $repr,
    {
      fn encode_by_ref(
        &self,
        buf: &mut <$db as Database>::ArgumentBuffer,
      ) -> Result<IsNull, BoxDynError> {
        let word = self.repr.word(0, Token::new()) as i64;
        $driver::write(word, B::U32.saturating_add($sign), buf)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<B, R> Type<$db> for $nonzero<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $nonzero_repr,
    {
      fn type_info() -> <$db as Database>::TypeInfo {
        $driver::integer(B::U32.saturating_add($sign))
      }

      fn compatible(ty: &<$db as Database>::TypeInfo) -> bool {
        $driver::is_integer(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<B, R> Encode<'_, $db> for $nonzero<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsSqlInteger,
      R: $nonzero_repr,
    {
      fn encode_by_ref(
        &self,
        buf: &mut <$db as Database>::ArgumentBuffer,
      ) -> Result<IsNull, BoxDynError> {
        <$integer<B, R::Integer> as Encode<'_, $db>>::encode_by_ref(&self.integer(), buf)
      }
    }
  };
}

/// Implements `Type` for a `Rounded` of the decimal, which reads a float and writes nothing.
macro_rules! rounded {
  ($db:ident, $feature:literal, $driver:ident; $decimal:ty) => {
    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<I, F, R, P> Type<$db> for Rounded<$decimal, P>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      fn type_info() -> <$db as Database>::TypeInfo {
        $driver::float()
      }

      fn compatible(ty: &<$db as Database>::TypeInfo) -> bool {
        $driver::is_float(ty)
      }
    }
  };
}

/// Implements `Decode` for types that read a number, written `[parameters] [type] [bounds]`.
macro_rules! decode {
  (
    $db:ident, $feature:literal, $driver:ident;
    $([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*];)+
  ) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<$($generics)*> Decode<'_, $db> for $($number)*
    where
      $($bounds)*
    {
      fn decode(value: <$db as Database>::ValueRef<'_>) -> Result<Self, BoxDynError> {
        Ok(Self::from_number($driver::number(value)?)?)
      }
    }
  )+};
}

/// Implements the numbers for the driver `$db`. Its module `$driver` says what they are there:
/// `integer(bits)` and `float()` are types, `is_integer` and `is_float` ask for them, `number`
/// reads a value, and `write` writes an integer of `bits` bits.
macro_rules! numbers {
  ($db:ident, $feature:literal, $driver:ident) => {
    integers! { $db, $feature, $driver; Uint: UintRepr, NonZeroUint: NonZeroUintRepr, 1, U63 }
    integers! { $db, $feature, $driver; Int: IntRepr, NonZeroInt: NonZeroIntRepr, 0, U64 }
    rounded! { $db, $feature, $driver; Decimal<I, F, R> }
    rounded! { $db, $feature, $driver; Scaled<Decimal<I, F, R>> }
    decode! { $db, $feature, $driver;
      [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr];
      [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr];
      [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr];
      [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr];
      [I, F, R, P] [Rounded<Decimal<I, F, R>, P>]
        [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
      [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
        [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
      [T] [Coefficient<T>] [T: CoefficientValue];
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<T: CoefficientValue> Type<$db> for Coefficient<T> {
      fn type_info() -> <$db as Database>::TypeInfo {
        $driver::integer(64)
      }

      fn compatible(ty: &<$db as Database>::TypeInfo) -> bool {
        $driver::is_integer(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = $feature)))]
    impl<T> Encode<'_, $db> for Coefficient<T>
    where
      T: CoefficientValue,
      T::Digits: IsLessOrEqual<U18>,
      LeEq<T::Digits, U18>: FitsCoefficient,
    {
      fn encode_by_ref(
        &self,
        buf: &mut <$db as Database>::ArgumentBuffer,
      ) -> Result<IsNull, BoxDynError> {
        $driver::write(self.to_i64(), 64, buf)
      }
    }
  };
}

#[cfg(feature = "sqlx-any")]
numbers!(Any, "sqlx-any", any);
#[cfg(feature = "sqlx-sqlite")]
numbers!(Sqlite, "sqlx-sqlite", sqlite);
