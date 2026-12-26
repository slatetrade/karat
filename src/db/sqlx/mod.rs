//! `sqlx` (`0.9`), for every driver at once: the types whose column holds bytes or a text, and the
//! wrappers. What a number is on a server stands in the module of its driver.
//!
//! - Every call of a trait of `sqlx` names the trait and the driver: with two drivers on, a method
//!   call is ambiguous (E0283).
//! - A `NULL` is looked for first. SQLite reads one as 0, as 0.0, as no bytes and as an empty text,
//!   and gives it the type of the column.

extern crate alloc;

use core::fmt::Write as _;

use self::alloc::{string::String, vec, vec::Vec};
use ::sqlx::{
  Database, Decode, Encode, Type, ValueRef,
  encode::IsNull,
  error::{BoxDynError, UnexpectedNullError},
};

use super::{
  CanonicalText, DbError, OrderedBytes, OrderedValue, TextValue,
  bytes::{read_bits, read_seq},
};
use crate::{
  BytesRepr, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes, FixedHash, Rounded,
  Saturating, UintRepr, Wrapping, layout::Token,
};

#[cfg(feature = "sqlx-any")]
mod any;
#[cfg(any(
  feature = "sqlx-any",
  feature = "sqlx-mysql",
  feature = "sqlx-postgres",
  feature = "sqlx-sqlite"
))]
mod float;
#[cfg(feature = "sqlx-mysql")]
mod mysql;
#[cfg(any(feature = "sqlx-any", feature = "sqlx-sqlite"))]
mod native;
#[cfg(feature = "sqlx-postgres")]
mod postgres;
#[cfg(feature = "sqlx-sqlite")]
mod sqlite;

/// The driver's own error for a `NULL`, if `value` is one.
fn refuse_null<'r, V: ValueRef<'r>>(value: &V) -> Result<(), BoxDynError> {
  if value.is_null() {
    return Err(UnexpectedNullError.into());
  }
  Ok(())
}

/// Whether `ty` is a type of bytes. `[u8]` alone also takes the texts of MySQL and of SQLite.
fn is_bytes<DB: Database>(ty: &DB::TypeInfo) -> bool
where
  [u8]: Type<DB>,
  str: Type<DB>,
{
  <[u8] as Type<DB>>::compatible(ty) && !<str as Type<DB>>::compatible(ty)
}

/// The bytes of `value`, and of a value that has a type of bytes alone.
fn bytes_of<'r, DB: Database>(value: DB::ValueRef<'r>) -> Result<&'r [u8], BoxDynError>
where
  [u8]: Type<DB>,
  str: Type<DB>,
  &'r [u8]: Decode<'r, DB>,
{
  refuse_null(&value)?;
  if !is_bytes::<DB>(&value.type_info()) {
    return Err(DbError::UnexpectedType.into());
  }
  <&'r [u8] as Decode<'r, DB>>::decode(value)
}

/// The text of `value`, and of a value that has a type of text alone.
fn text_of<'r, DB: Database>(value: DB::ValueRef<'r>) -> Result<&'r str, BoxDynError>
where
  str: Type<DB>,
  &'r str: Decode<'r, DB>,
{
  refuse_null(&value)?;
  if !<str as Type<DB>>::compatible(&value.type_info()) {
    return Err(DbError::UnexpectedType.into());
  }
  <&'r str as Decode<'r, DB>>::decode(value)
}

/// Implements the three traits for types whose column holds the `BYTES` bytes of a value, written
/// `[parameters] [type] [bounds]: writer, reader`.
macro_rules! bytes {
  ($([$($generics:tt)*] [$($held:tt)*] [$($bounds:tt)*]: $write:expr, $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<DB, $($generics)*> Type<DB> for $($held)*
    where
      DB: Database,
      [u8]: Type<DB>,
      str: Type<DB>,
      $($bounds)*
    {
      #[inline]
      fn type_info() -> DB::TypeInfo {
        <[u8] as Type<DB>>::type_info()
      }

      #[inline]
      fn compatible(ty: &DB::TypeInfo) -> bool {
        is_bytes::<DB>(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'q, DB, $($generics)*> Encode<'q, DB> for $($held)*
    where
      DB: Database,
      Vec<u8>: Encode<'q, DB>,
      $($bounds)*
    {
      /// Writes the bytes into one block, which SQLite keeps, and the others copy.
      fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let mut bytes = vec![0; Self::BYTES];
        $write(self, &mut bytes);
        <Vec<u8> as Encode<'q, DB>>::encode(bytes, buf)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'r, DB, $($generics)*> Decode<'r, DB> for $($held)*
    where
      DB: Database,
      [u8]: Type<DB>,
      str: Type<DB>,
      &'r [u8]: Decode<'r, DB>,
      $($bounds)*
    {
      fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
        Ok($read(bytes_of::<DB>(value)?)?)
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

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<DB, T> Type<DB> for CanonicalText<T>
where
  DB: Database,
  T: TextValue,
  str: Type<DB>,
{
  #[inline]
  fn type_info() -> DB::TypeInfo {
    <str as Type<DB>>::type_info()
  }

  #[inline]
  fn compatible(ty: &DB::TypeInfo) -> bool {
    <str as Type<DB>>::compatible(ty)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'q, DB, T> Encode<'q, DB> for CanonicalText<T>
where
  DB: Database,
  T: TextValue,
  String: Encode<'q, DB>,
{
  /// Writes the text into one block, which SQLite keeps, and the others copy.
  fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
    self.0.check(Token::new())?;
    let mut text = String::with_capacity(Self::MAX_LEN);
    write!(text, "{self}")?;
    <String as Encode<'q, DB>>::encode(text, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'r, DB, T> Decode<'r, DB> for CanonicalText<T>
where
  DB: Database,
  T: TextValue,
  str: Type<DB>,
  &'r str: Decode<'r, DB>,
{
  fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
    Ok(text_of::<DB>(value)?.parse::<Self>()?)
  }
}

/// A `Rounded` is written as the decimal in it, where a driver writes that. What it reads differs
/// from driver to driver.
#[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
impl<'q, DB, D, P> Encode<'q, DB> for Rounded<D, P>
where
  DB: Database,
  D: Encode<'q, DB>,
{
  #[inline]
  fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
    <D as Encode<'q, DB>>::encode_by_ref(self.as_inner(), buf)
  }

  #[inline]
  fn produces(&self) -> Option<DB::TypeInfo> {
    <D as Encode<'q, DB>>::produces(self.as_inner())
  }
}

/// Implements the three traits for a wrapper, which is on the server what the value in it is.
macro_rules! wrappers {
  ($($wrapper:ident),+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<DB: Database, T: Type<DB>> Type<DB> for $wrapper<T> {
      #[inline]
      fn type_info() -> DB::TypeInfo {
        <T as Type<DB>>::type_info()
      }

      #[inline]
      fn compatible(ty: &DB::TypeInfo) -> bool {
        <T as Type<DB>>::compatible(ty)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'q, DB: Database, T: Encode<'q, DB>> Encode<'q, DB> for $wrapper<T> {
      #[inline]
      fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
        <T as Encode<'q, DB>>::encode_by_ref(&self.0, buf)
      }

      #[inline]
      fn produces(&self) -> Option<DB::TypeInfo> {
        <T as Encode<'q, DB>>::produces(&self.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx")))]
    impl<'r, DB: Database, T: Decode<'r, DB>> Decode<'r, DB> for $wrapper<T> {
      #[inline]
      fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
        refuse_null(&value)?;
        <T as Decode<'r, DB>>::decode(value).map($wrapper)
      }
    }
  )+};
}

wrappers!(Wrapping, Saturating);
