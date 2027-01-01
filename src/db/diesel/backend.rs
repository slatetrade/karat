//! What a value is in a column, once for every backend. The module of a backend implements
//! [`SupportedBackend`], which says what the values of a server are and how one is written.
//!
//! Each impl is for every `DB` with that trait, which is this crate's own, so there is no other one
//! to overlap with. An impl for the backends of a trait of `diesel`'s would overlap with one for
//! another backend, to which `diesel` could give its trait too (E0119).

use core::{fmt, str::FromStr};

use ::diesel::{
  backend::Backend,
  deserialize::{self, FromSql},
  serialize::{self, Output, ToSql},
  sql_types::{BigInt, Binary, Double, Float, Integer, Numeric, SmallInt, Text},
};
use typenum::{IsLessOrEqual, LeEq, U15, U16, U18, U31, U32, U63, U64};

use crate::{
  BytesRepr, Decimal, DynamicDecimal, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes,
  FixedHash, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr,
  Rounded, RoundingPolicy, Scaled, Storage, Uint, UintRepr, VariableScale,
  db::{
    CanonicalText, Coefficient, CoefficientValue, DbError, OrderedBytes, OrderedValue, TextValue,
    bytes::{read_bits, read_seq},
    number::FromNumber,
    sealed::{FitsCoefficient, FitsIntegerColumn},
  },
  integer::Parts,
  layout::Token,
  width::{IntCore, UintCore},
};

/// A parameter that is no bytes.
pub(super) enum Parameter<'a> {
  /// The text of a value.
  Text(&'a dyn fmt::Display),
  /// An integer for a column of 16 bits.
  I16(i16),
  /// An integer for a column of 32 bits.
  I32(i32),
  /// An integer for a column of 64 bits.
  I64(i64),
}

/// Implements `From` for the integers.
macro_rules! parameter_from {
  ($($native:ident => $kind:ident),+) => {$(
    impl From<$native> for Parameter<'_> {
      #[inline]
      fn from(native: $native) -> Self {
        Self::$kind(native)
      }
    }
  )+};
}

parameter_from!(i16 => I16, i32 => I32, i64 => I64);

/// A backend whose feature is on. No `NULL` gets here: `diesel` has an error of its own for one.
#[diagnostic::on_unimplemented(
  message = "karat neither reads nor writes values of the backend `{Self}` in this build",
  note = "turn on the feature of its database: `diesel-mariadb`, `diesel-mysql`, `diesel-postgres` or `diesel-sqlite`"
)]
pub(super) trait SupportedBackend: Backend {
  /// Reads the number in `value`, by the type that it has on the server.
  fn read_number<T: FromNumber>(value: Self::RawValue<'_>) -> deserialize::Result<T>;

  /// Hands the bytes of `value` to `read`, if it has a type of bytes.
  fn read_bytes<T>(
    value: Self::RawValue<'_>,
    read: fn(&[u8]) -> Result<T, DbError>,
  ) -> deserialize::Result<T>;

  /// Reads the text of `value`, if it has a type of text.
  fn read_text<T: FromStr<Err = DbError>>(value: Self::RawValue<'_>) -> deserialize::Result<T>;

  /// Writes the `len` bytes that `fill` puts in the place of zeros.
  fn write_bytes(
    len: usize,
    fill: impl FnOnce(&mut [u8]),
    out: &mut Output<'_, '_, Self>,
  ) -> serialize::Result;

  /// Writes a parameter that is no bytes.
  fn write(parameter: Parameter<'_>, out: &mut Output<'_, '_, Self>) -> serialize::Result;
}

/// A backend that has a type for a decimal.
#[diagnostic::on_unimplemented(
  message = "the backend `{Self}` has no type for a decimal",
  note = "store the value as `OrderedBytes`, `CanonicalText` or `Coefficient`"
)]
pub(super) trait HasNumeric: SupportedBackend {}

/// Implements `ToSql` and `FromSql` for types whose column holds the `BYTES` bytes of a value,
/// written `[parameters] [type] [bounds]: writer, reader`.
macro_rules! bytes {
  ($([$($generics:tt)*] [$($held:tt)*] [$($bounds:tt)*]: $write:expr, $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<$($generics)*, DB> ToSql<Binary, DB> for $($held)*
    where
      DB: SupportedBackend,
      Self: fmt::Debug,
      $($bounds)*
    {
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        let fill = |bytes: &mut [u8]| {
          $write(self, bytes);
        };
        DB::write_bytes(Self::BYTES, fill, out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<$($generics)*, DB> FromSql<Binary, DB> for $($held)*
    where
      DB: SupportedBackend,
      $($bounds)*
    {
      fn from_sql(value: DB::RawValue<'_>) -> deserialize::Result<Self> {
        DB::read_bytes(value, $read)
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

#[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
impl<T, DB> ToSql<Text, DB> for CanonicalText<T>
where
  DB: SupportedBackend,
  Self: fmt::Debug,
  T: TextValue,
{
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
    self.0.check(Token::new())?;
    DB::write(Parameter::Text(self), out)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
impl<T, DB> FromSql<Text, DB> for CanonicalText<T>
where
  DB: SupportedBackend,
  T: TextValue,
{
  fn from_sql(value: DB::RawValue<'_>) -> deserialize::Result<Self> {
    DB::read_text(value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
impl<T, DB> ToSql<BigInt, DB> for Coefficient<T>
where
  DB: SupportedBackend,
  Self: fmt::Debug,
  T: CoefficientValue,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
    DB::write(self.to_i64().into(), out)
  }
}

/// Writes a native integer.
fn write_native<DB: SupportedBackend>(
  native: impl Into<Parameter<'static>>,
  out: &mut Output<'_, '_, DB>,
) -> serialize::Result {
  DB::write(native.into(), out)
}

/// Implements `ToSql` for an integer and for its non-zero one, for every backend that has the trait
/// `$backend`, into its column `$sql` of a native integer, which holds every integer of `$most`
/// bits. An integer of more bits does not compile. `$write` writes the native one.
macro_rules! integer {
  (
    $backend:ident, $sql:ty, $native:ident, $write:expr;
    $integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident, $core:ident, $most:ty
  ) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<B, R, DB> ToSql<$sql, DB> for $integer<B, R>
    where
      DB: $backend,
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsIntegerColumn,
      R: $repr,
    {
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        $write($core::word(&self.repr, 0, Token::new()) as $native, out)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<B, R, DB> ToSql<$sql, DB> for $nonzero<B, R>
    where
      DB: $backend,
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsIntegerColumn,
      R: $nonzero_repr,
    {
      fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, DB>) -> serialize::Result {
        $write(
          $core::word(&self.integer().repr, 0, Token::new()) as $native,
          out,
        )
      }
    }
  };
}

/// Calls `integer!` for columns of every backend that has the trait `$backend`, written `column:
/// native integer, what writes it, the most bits of a Uint, those of an Int`. A column without a
/// sign has no last one.
macro_rules! integers {
  ($backend:ident; $($sql:ty: $native:ident, $write:expr, $unsigned:ty $(, $signed:ty)?;)+) => {$(
    integer! {
      $backend, $sql, $native, $write;
      Uint: UintRepr, NonZeroUint: NonZeroUintRepr, UintCore, $unsigned
    }
    $(integer! {
      $backend, $sql, $native, $write;
      Int: IntRepr, NonZeroInt: NonZeroIntRepr, IntCore, $signed
    })?
  )+};
}

integers! {
  SupportedBackend;
  SmallInt: i16, write_native, U15, U16;
  Integer: i32, write_native, U31, U32;
  BigInt: i64, write_native, U63, U64;
}

/// Implements `FromSql` for types that read a number, from the column `$sql` of every backend that
/// has the trait `$backend`, written `[parameters] [type] [bounds]`. What the number is, the server
/// says, and not the column.
macro_rules! numbers {
  ($backend:ident, $sql:ty; $([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*];)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "diesel")))]
    impl<$($generics)*, DB> FromSql<$sql, DB> for $($number)*
    where
      DB: $backend,
      $($bounds)*
    {
      fn from_sql(value: DB::RawValue<'_>) -> deserialize::Result<Self> {
        DB::read_number(value)
      }
    }
  )+};
}

/// [`numbers!`] for the integers, from each of the columns.
macro_rules! whole_numbers {
  ($backend:ident: $($sql:ty),+) => {$(
    numbers! { $backend, $sql;
      [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr];
      [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr];
      [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr];
      [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr];
    }
  )+};
}

/// [`numbers!`] for a decimal that is rounded once, from each of the columns.
macro_rules! rounded_numbers {
  ($backend:ident: $($sql:ty),+) => {$(
    numbers! { $backend, $sql;
      [I, F, R, P] [Rounded<Decimal<I, F, R>, P>]
        [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
      [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
        [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
    }
  )+};
}

numbers! { HasNumeric, Numeric;
  [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>];
  [I, F, R] [Scaled<Decimal<I, F, R>>] [R: Storage, (I, F): Layout<R>];
  [D, R] [DynamicDecimal<D, R>] [DynamicDecimal<D, R>: VariableScale];
  [T] [Coefficient<T>] [T: CoefficientValue];
}
numbers! { SupportedBackend, BigInt; [T] [Coefficient<T>] [T: CoefficientValue]; }
rounded_numbers!(HasNumeric: Numeric);
rounded_numbers!(SupportedBackend: Float, Double);
whole_numbers!(HasNumeric: Numeric);
whole_numbers!(SupportedBackend: SmallInt, Integer, BigInt);
