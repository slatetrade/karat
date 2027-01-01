//! `sqlx` on PostgreSQL: the numbers, in the binary format of a prepared statement and in the text
//! format of `raw_sql`, and the arrays of every type.
//!
//! In the text format an element of an array has the type that was asked for and not its own. There
//! the type of the array is the only guard, which `try_get` looks at and `try_get_unchecked` does
//! not.

use ::sqlx::{
  Decode, Encode, Postgres, Type, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef, types::Oid},
};
use typenum::{IsLessOrEqual, LeEq, U18};

use super::refuse_null;
use crate::{
  Decimal, DynamicDecimal, FitsBits, FixedBits, FixedBytes, FixedHash, Float, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Rounded, RoundingPolicy, Saturating,
  Scaled, Storage, Uint, UintRepr, VariableScale, Wrapping,
  db::{
    CanonicalText, Coefficient, CoefficientValue, DbError, OrderedBytes,
    float::FitsReal,
    number::{FromNumber, Number},
    pg_numeric::dynamic::with_dynamic_wire,
    pg_wire::{
      PgNumeric, binary_number, encode_decimal, encode_integer, encode_scaled, encode_signed,
    },
    sealed::FitsCoefficient,
  },
  integer::Parts,
  layout::Token,
};

/// A built-in type of PostgreSQL, by its OID and by that of its array. Neither ever changes, and
/// `sqlx` looks a type up on the server only if it is given by its name.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Kind {
  oid: u32,
  array: u32,
}

const INT2: Kind = Kind::new(21, 1005);
const INT4: Kind = Kind::new(23, 1007);
const INT8: Kind = Kind::new(20, 1016);
const NUMERIC: Kind = Kind::new(1700, 1231);
const FLOAT4: Kind = Kind::new(700, 1021);
const FLOAT8: Kind = Kind::new(701, 1022);
const BYTEA: Kind = Kind::new(17, 1001);
const TEXT: Kind = Kind::new(25, 1009);
const VARCHAR: Kind = Kind::new(1043, 1015);

/// The types that an integer reads.
const WHOLE: &[Kind] = &[INT8, INT4, INT2, NUMERIC];
/// The types that a `Rounded` reads.
const ROUNDED: &[Kind] = &[NUMERIC, FLOAT8, FLOAT4];

impl Kind {
  const fn new(oid: u32, array: u32) -> Self {
    Self { oid, array }
  }

  /// The narrowest type for every signed integer of `bits` bits.
  const fn of_integer(bits: u32) -> Self {
    match bits {
      0..=16 => INT2,
      17..=32 => INT4,
      33..=64 => INT8,
      _ => NUMERIC,
    }
  }

  fn info(self) -> PgTypeInfo {
    match self {
      INT2 => <i16 as Type<Postgres>>::type_info(),
      INT4 => <i32 as Type<Postgres>>::type_info(),
      INT8 => <i64 as Type<Postgres>>::type_info(),
      // `sqlx` has a name for it only with its own decimals. Its messages call this one `?`.
      _ => PgTypeInfo::with_oid(Oid(self.oid)),
    }
  }

  /// Whether `ty` is this type, or a domain over it, whose own OID an element of an array has.
  /// `==` would be true too where one of the two is known by its name alone.
  fn is(&self, ty: &PgTypeInfo) -> bool {
    ty.type_eq(&PgTypeInfo::with_oid(Oid(self.oid)))
  }

  /// Whether `ty` is the array of this type.
  fn is_array(&self, ty: &PgTypeInfo) -> bool {
    ty.type_eq(&PgTypeInfo::with_oid(Oid(self.array)))
  }
}

/// Whether `ty` is a type of floats.
pub(super) fn is_float(ty: &PgTypeInfo) -> bool {
  FLOAT4.is(ty) || FLOAT8.is(ty)
}

/// The number in `value`, by the type that it has on the server.
pub(super) fn number<'r>(value: PgValueRef<'r>) -> Result<Number<'r>, BoxDynError> {
  refuse_null(&value)?;
  let mut kinds = [NUMERIC, INT8, INT4, INT2, FLOAT8, FLOAT4].into_iter();
  let Some(kind) = kinds.find(|kind| kind.is(&value.type_info())) else {
    return Err(DbError::UnexpectedType.into());
  };
  if value.format() == PgValueFormat::Binary {
    return Ok(binary_number(kind.oid, value.as_bytes()?)?);
  }
  Ok(match kind {
    NUMERIC => Number::Text(value.as_str()?),
    FLOAT4 => <f32 as Decode<'r, Postgres>>::decode(value)?.into(),
    FLOAT8 => <f64 as Decode<'r, Postgres>>::decode(value)?.into(),
    // An `i64` reads the integers of every width.
    _ => <i64 as Decode<'r, Postgres>>::decode(value)?.into(),
  })
}

/// Implements `PgHasArrayType` for types whose arrays are written as those of a kind and read from
/// those of several, written `[parameters] [type] [bounds]: written, read`.
macro_rules! arrays {
  ($([$($generics:tt)*] [$($element:tt)*] [$($bounds:tt)*]: $written:expr, $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
    impl<$($generics)*> PgHasArrayType for $($element)*
    where
      $($bounds)*
    {
      fn array_type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(Oid($written.array))
      }

      fn array_compatible(ty: &PgTypeInfo) -> bool {
        $read.iter().any(|kind| kind.is_array(ty))
      }
    }
  )+};
}

arrays! {
  [T] [OrderedBytes<T>] []: BYTEA, [BYTEA];
  [B, R] [FixedBytes<B, R>] []: BYTEA, [BYTEA];
  [B, R] [FixedHash<B, R>] []: BYTEA, [BYTEA];
  [B, R] [FixedBits<B, R>] []: BYTEA, [BYTEA];
  [T] [CanonicalText<T>] []: TEXT, [TEXT, VARCHAR];
  [E, M, C, R] [Float<E, M, C, R>] [(E, M, C): FitsReal]: FLOAT4, [FLOAT4, FLOAT8];
}

/// Implements `Type`, `Decode` and `PgHasArrayType` for types that read a number, written as for
/// `arrays!`.
macro_rules! numbers {
  ($([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*]: $written:expr, $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
    impl<$($generics)*> Type<Postgres> for $($number)*
    where
      $($bounds)*
    {
      fn type_info() -> PgTypeInfo {
        $written.info()
      }

      fn compatible(ty: &PgTypeInfo) -> bool {
        $read.iter().any(|kind| kind.is(ty))
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
    impl<$($generics)*> Decode<'_, Postgres> for $($number)*
    where
      $($bounds)*
    {
      fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        Ok(Self::from_number(number(value)?)?)
      }
    }

    arrays! { [$($generics)*] [$($number)*] [$($bounds)*]: $written, $read; }
  )+};
}

numbers! {
  [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>]: NUMERIC, [NUMERIC];
  [I, F, R] [Scaled<Decimal<I, F, R>>] [R: Storage, (I, F): Layout<R>]: NUMERIC, [NUMERIC];
  [D, R] [DynamicDecimal<D, R>] [DynamicDecimal<D, R>: VariableScale]: NUMERIC, [NUMERIC];
  [I, F, R, P] [Rounded<Decimal<I, F, R>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy]: NUMERIC, ROUNDED;
  [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy]: NUMERIC, ROUNDED;
  // An unsigned integer needs one more bit for a sign.
  [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr]:
    Kind::of_integer(B::U32.saturating_add(1)), WHOLE;
  [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr]: Kind::of_integer(B::U32), WHOLE;
  [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr]:
    Kind::of_integer(B::U32.saturating_add(1)), WHOLE;
  [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr]:
    Kind::of_integer(B::U32), WHOLE;
  [T] [Coefficient<T>] [T: CoefficientValue]: INT8, WHOLE;
}

/// Appends the wire form of `numeric` to `buf`.
fn write_numeric(numeric: &PgNumeric<'_>, buf: &mut PgArgumentBuffer) {
  buf.reserve(numeric.wire_len());
  numeric.write_wire(|piece| buf.extend_from_slice(piece));
}

/// Appends an integer of the type `kind` to `buf`, the low bytes of `word`, which has copies of the
/// sign above them.
fn write_word(kind: Kind, word: u64, buf: &mut PgArgumentBuffer) {
  let len = match kind {
    INT2 => 2,
    INT4 => 4,
    _ => 8,
  };
  buf.extend_from_slice(&word.to_be_bytes()[8 - len..]);
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Encode<'_, Postgres> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes every fraction digit of the type.
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    encode_decimal(self, |numeric| write_numeric(numeric, buf));
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<I, F, R> Encode<'_, Postgres> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes the value with its scale. One above 16383 is [`DbError::ScaleTooLarge`].
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    encode_scaled(self, |numeric| write_numeric(numeric, buf))?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<D, R> Encode<'_, Postgres> for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Writes the value with its scale (`0..=16383`). A negative scale is [`DbError::Scale`], one
  /// above 16383 is [`DbError::ScaleTooLarge`], and more than 131,072 integral digits is
  /// [`DbError::OutOfRange`].
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    with_dynamic_wire(self, |numeric| write_numeric(numeric, buf))?;
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  /// An integer of more than 131072 digits is [`DbError::OutOfRange`].
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    match Kind::of_integer(B::U32.saturating_add(1)) {
      NUMERIC => {
        let value = self.repr.inline(Token::new());
        encode_integer(value, B::U32, |numeric| write_numeric(numeric, buf))?;
      }
      kind => write_word(kind, self.repr.word(0, Token::new()), buf),
    }
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  /// An integer of more than 131072 digits is [`DbError::OutOfRange`].
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    match Kind::of_integer(B::U32) {
      NUMERIC => {
        let value = self.repr.inline(Token::new());
        encode_signed(value, B::U32, |numeric| write_numeric(numeric, buf))?;
      }
      kind => write_word(kind, self.repr.word(0, Token::new()), buf),
    }
    Ok(IsNull::No)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroUintRepr,
{
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    <Uint<B, R::Integer> as Encode<'_, Postgres>>::encode_by_ref(&self.integer(), buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<B, R> Encode<'_, Postgres> for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer>,
  R: NonZeroIntRepr,
{
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    <Int<B, R::Integer> as Encode<'_, Postgres>>::encode_by_ref(&self.integer(), buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
impl<T> Encode<'_, Postgres> for Coefficient<T>
where
  T: CoefficientValue,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
    <i64 as Encode<'_, Postgres>>::encode_by_ref(&self.to_i64(), buf)
  }
}

/// Implements `PgHasArrayType` for a wrapper, whose array is that of the value in it.
macro_rules! wrappers {
  ($($wrapper:ident),+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-postgres")))]
    impl<T: PgHasArrayType> PgHasArrayType for $wrapper<T> {
      fn array_type_info() -> PgTypeInfo {
        T::array_type_info()
      }

      fn array_compatible(ty: &PgTypeInfo) -> bool {
        T::array_compatible(ty)
      }
    }
  )+};
}

wrappers!(Wrapping, Saturating);

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests {
  use super::{DbError, FLOAT4, FLOAT8, INT2, INT4, INT8, Kind, Number, binary_number};

  #[test]
  fn binary_number_rejects_wrong_lengths_for_each_kind() {
    let zeros = [0u8; 16];
    let cases: [(Kind, usize); 5] = [(INT2, 2), (INT4, 4), (INT8, 8), (FLOAT4, 4), (FLOAT8, 8)];
    for (kind, len) in cases {
      for bad_len in [0, len - 1, len + 1, 2 * len] {
        assert_eq!(
          binary_number(kind.oid, &zeros[..bad_len]).err(),
          Some(DbError::Malformed),
          "oid {}, len {bad_len}",
          kind.oid
        );
      }
    }
    assert!(matches!(
      binary_number(INT2.oid, &(-42_i16).to_be_bytes()),
      Ok(Number::Int(-42))
    ));
    assert!(matches!(
      binary_number(INT4.oid, &(-42_000_i32).to_be_bytes()),
      Ok(Number::Int(-42_000))
    ));
    assert!(matches!(
      binary_number(INT8.oid, &(-42_000_000_000_i64).to_be_bytes()),
      Ok(Number::Int(-42_000_000_000))
    ));
    assert!(matches!(
      binary_number(FLOAT4.oid, &1.5_f32.to_be_bytes()),
      Ok(Number::Real(v)) if v.to_bits() == 1.5_f32.to_bits()
    ));
    assert!(matches!(
      binary_number(FLOAT8.oid, &(-2.5_f64).to_be_bytes()),
      Ok(Number::Double(v)) if v.to_bits() == (-2.5_f64).to_bits()
    ));
  }
}
