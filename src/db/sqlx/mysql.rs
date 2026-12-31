//! `sqlx` on MySQL and MariaDB, which share a driver: the numbers. A `DECIMAL` is a text on its way
//! in both directions and in both protocols, and the server gives it the scale of the column.

extern crate alloc;

use core::fmt::{self, Display, Write};

use self::alloc::vec::Vec;
use ::sqlx::{
  Decode, Encode, MySql, Type, TypeInfo, ValueRef,
  encode::IsNull,
  error::BoxDynError,
  mysql::{MySqlTypeInfo, MySqlValueRef},
  types::BigDecimal,
};
use typenum::{IsLessOrEqual, LeEq, U18, U30, U65, U215, U216};

use super::refuse_null;
use crate::{
  Decimal, DynamicDecimal, FitsBits, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Rounded, RoundingPolicy, Scaled, Storage, Uint, UintRepr, VariableScale,
  db::{
    Coefficient, CoefficientValue, DbError,
    number::{FromNumber, Number},
    pg_numeric::dynamic::format_mysql_dynamic,
    sealed::{FitsCoefficient, FitsMysqlDecimal, FitsMysqlDynamic, FitsMysqlInteger},
  },
  integer::Parts,
  layout::{LayoutDigits, Token},
};

/// The kinds of number that the driver tells apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
  Signed,
  Unsigned,
  Decimal,
  Float,
  Double,
}

/// The kinds that an integer reads.
const WHOLE: &[Kind] = &[Kind::Signed, Kind::Unsigned, Kind::Decimal];
/// The kinds that a `Rounded` reads.
const ROUNDED: &[Kind] = &[Kind::Decimal, Kind::Float, Kind::Double];

impl Kind {
  fn of(ty: &MySqlTypeInfo) -> Option<Self> {
    // `u64` is also compatible with `YEAR` and `BIT`, neither of which is an integer amount.
    if matches!(ty.name(), "YEAR" | "BIT") {
      return None;
    }
    if <i64 as Type<MySql>>::compatible(ty) {
      return Some(Self::Signed);
    }
    if <u64 as Type<MySql>>::compatible(ty) {
      return Some(Self::Unsigned);
    }
    // `f32` and `f64` are each compatible with both floats, so the name has to tell them apart.
    match ty.name() {
      "DECIMAL" => Some(Self::Decimal),
      "FLOAT" => Some(Self::Float),
      "DOUBLE" => Some(Self::Double),
      _ => None,
    }
  }
}

/// The type of a `DECIMAL`, which `sqlx` gives to its own decimals alone.
fn decimal() -> MySqlTypeInfo {
  <BigDecimal as Type<MySql>>::type_info()
}

/// The type of an unsigned integer of `bits` bits, or of a signed one if `signed`.
fn integer(bits: u32, signed: bool) -> MySqlTypeInfo {
  match (bits, signed) {
    (..=8, false) => <u8 as Type<MySql>>::type_info(),
    (..=8, true) => <i8 as Type<MySql>>::type_info(),
    (..=16, false) => <u16 as Type<MySql>>::type_info(),
    (..=16, true) => <i16 as Type<MySql>>::type_info(),
    (..=32, false) => <u32 as Type<MySql>>::type_info(),
    (..=32, true) => <i32 as Type<MySql>>::type_info(),
    (..=64, false) => <u64 as Type<MySql>>::type_info(),
    (..=64, true) => <i64 as Type<MySql>>::type_info(),
    _ => decimal(),
  }
}

/// Whether `ty` is a type of floats.
pub(super) fn is_float(ty: &MySqlTypeInfo) -> bool {
  matches!(Kind::of(ty), Some(Kind::Float | Kind::Double))
}

/// The number in `value`, by the type that it has on the server.
pub(super) fn number<'r>(value: MySqlValueRef<'r>) -> Result<Number<'r>, BoxDynError> {
  refuse_null(&value)?;
  let Some(kind) = Kind::of(&value.type_info()) else {
    return Err(DbError::UnexpectedType.into());
  };
  Ok(match kind {
    Kind::Signed => <i64 as Decode<'r, MySql>>::decode(value)?.into(),
    Kind::Unsigned => <u64 as Decode<'r, MySql>>::decode(value)?.into(),
    Kind::Decimal => <&'r str as Decode<'r, MySql>>::decode(value)?.into(),
    Kind::Float => <f32 as Decode<'r, MySql>>::decode(value)?.into(),
    Kind::Double => <f64 as Decode<'r, MySql>>::decode(value)?.into(),
  })
}

/// The digits of a layout, as a type.
type Digits<I, F, R> = <(I, F) as LayoutDigits<R>>::Digits;

/// Implements `Type` for the decimals that fit a `DECIMAL`, alone or in a wrapper, written
/// `[policy] [type]: read`. A longer one does not compile.
macro_rules! decimals {
  ($([$($policy:ident)?] [$($decimal:tt)*]: $read:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
    impl<I, F, R $(, $policy)?> Type<MySql> for $($decimal)*
    where
      R: Storage,
      (I, F): Layout<R>,
      F: IsLessOrEqual<U30>,
      LeEq<F, U30>: FitsMysqlDecimal,
      Digits<I, F, R>: IsLessOrEqual<U65>,
      LeEq<Digits<I, F, R>, U65>: FitsMysqlDecimal,
    {
      fn type_info() -> MySqlTypeInfo {
        decimal()
      }

      fn compatible(ty: &MySqlTypeInfo) -> bool {
        Kind::of(ty).is_some_and(|kind| $read.contains(&kind))
      }
    }
  )+};
}

decimals! {
  [] [Decimal<I, F, R>]: [Kind::Decimal];
  [] [Scaled<Decimal<I, F, R>>]: [Kind::Decimal];
  [P] [Rounded<Decimal<I, F, R>, P>]: ROUNDED;
  [P] [Rounded<Scaled<Decimal<I, F, R>>, P>]: ROUNDED;
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<D, R> Type<MySql> for DynamicDecimal<D, R>
where
  Self: VariableScale,
  (D, R): FitsMysqlDynamic,
{
  fn type_info() -> MySqlTypeInfo {
    decimal()
  }

  fn compatible(ty: &MySqlTypeInfo) -> bool {
    matches!(Kind::of(ty), Some(Kind::Decimal))
  }
}

/// Implements `Type` for the integers that fit an integer type or a `DECIMAL`, written
/// `type: storage, signed, most bits`, and for the non-zero ones after them. A wider one does not
/// compile.
macro_rules! integers {
  ($(
    $integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident, $signed:literal, $most:ty;
  )+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
    impl<B, R> Type<MySql> for $integer<B, R>
    where
      B: FitsBits<R> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsMysqlInteger,
      R: $repr,
    {
      fn type_info() -> MySqlTypeInfo {
        integer(B::U32, $signed)
      }

      fn compatible(ty: &MySqlTypeInfo) -> bool {
        Kind::of(ty).is_some_and(|kind| WHOLE.contains(&kind))
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
    impl<B, R> Type<MySql> for $nonzero<B, R>
    where
      B: FitsBits<R::Integer> + IsLessOrEqual<$most>,
      LeEq<B, $most>: FitsMysqlInteger,
      R: $nonzero_repr,
    {
      fn type_info() -> MySqlTypeInfo {
        integer(B::U32, $signed)
      }

      fn compatible(ty: &MySqlTypeInfo) -> bool {
        Kind::of(ty).is_some_and(|kind| WHOLE.contains(&kind))
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
    impl<B, R> Encode<'_, MySql> for $nonzero<B, R>
    where
      B: FitsBits<R::Integer>,
      R: $nonzero_repr,
    {
      fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
        <$integer<B, R::Integer> as Encode<'_, MySql>>::encode_by_ref(&self.integer(), buf)
      }
    }
  )+};
}

integers! {
  Uint: UintRepr, NonZeroUint: NonZeroUintRepr, false, U215;
  // The smallest value of 216 bits is that of 215 bits and a sign.
  Int: IntRepr, NonZeroInt: NonZeroIntRepr, true, U216;
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<T: CoefficientValue> Type<MySql> for Coefficient<T> {
  fn type_info() -> MySqlTypeInfo {
    <i64 as Type<MySql>>::type_info()
  }

  fn compatible(ty: &MySqlTypeInfo) -> bool {
    Kind::of(ty).is_some_and(|kind| WHOLE.contains(&kind))
  }
}

/// Implements `Decode` for types that read a number, written `[parameters] [type] [bounds]`.
macro_rules! decode {
  ($([$($generics:tt)*] [$($number:tt)*] [$($bounds:tt)*];)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
    impl<$($generics)*> Decode<'_, MySql> for $($number)*
    where
      $($bounds)*
    {
      fn decode(value: MySqlValueRef<'_>) -> Result<Self, BoxDynError> {
        Ok(Self::from_number(number(value)?)?)
      }
    }
  )+};
}

decode! {
  [I, F, R] [Decimal<I, F, R>] [R: Storage, (I, F): Layout<R>];
  [I, F, R] [Scaled<Decimal<I, F, R>>] [R: Storage, (I, F): Layout<R>];
  [D, R] [DynamicDecimal<D, R>] [DynamicDecimal<D, R>: VariableScale];
  [I, F, R, P] [Rounded<Decimal<I, F, R>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
  [I, F, R, P] [Rounded<Scaled<Decimal<I, F, R>>, P>]
    [R: Storage, (I, F): Layout<R>, P: RoundingPolicy];
  [B, R] [Uint<B, R>] [B: FitsBits<R>, R: UintRepr];
  [B, R] [Int<B, R>] [B: FitsBits<R>, R: IntRepr];
  [B, R] [NonZeroUint<B, R>] [B: FitsBits<R::Integer>, R: NonZeroUintRepr];
  [B, R] [NonZeroInt<B, R>] [B: FitsBits<R::Integer>, R: NonZeroIntRepr];
  [T] [Coefficient<T>] [T: CoefficientValue];
}

/// The longest text of a `DECIMAL`: a sign, 65 digits and the point.
const DECIMAL_LEN: usize = 67;

/// A stack buffer for the text of a `DECIMAL`.
struct DecimalText {
  bytes: [u8; DECIMAL_LEN],
  len: usize,
}

impl Write for DecimalText {
  fn write_str(&mut self, part: &str) -> fmt::Result {
    let end = match self.len.checked_add(part.len()) {
      Some(end) if end <= self.bytes.len() => end,
      _ => return Err(fmt::Error),
    };
    self.bytes[self.len..end].copy_from_slice(part.as_bytes());
    self.len = end;
    Ok(())
  }
}

/// Writes `number` as a `DECIMAL`.
fn write_decimal(number: &impl Display, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
  let mut text = DecimalText {
    bytes: [0; DECIMAL_LEN],
    len: 0,
  };
  write!(text, "{number}")?;
  let text = core::str::from_utf8(&text.bytes[..text.len])?;
  <&str as Encode<'_, MySql>>::encode(text, buf)
}

/// Writes an integer of `bits` bits, the low bytes of `word`, which has copies of the sign above
/// them.
fn write_word(bits: u32, word: u64, buf: &mut Vec<u8>) -> IsNull {
  let len = bits.div_ceil(8).next_power_of_two() as usize;
  buf.extend_from_slice(&word.to_le_bytes()[..len]);
  IsNull::No
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Encode<'_, MySql> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    write_decimal(self, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<I, F, R> Encode<'_, MySql> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Writes the value alone: a `DECIMAL` has the scale of its column.
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    write_decimal(self.value(), buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<D, R> Encode<'_, MySql> for DynamicDecimal<D, R>
where
  Self: VariableScale,
  (D, R): FitsMysqlDynamic,
{
  /// Writes the value as plain fixed-point `DECIMAL` text with no exponent. Rejects negative
  /// scales (`DbError::Scale`), scales above 30 (`DbError::ScaleTooLarge`), and coefficients above
  /// 65 digits (`DbError::OutOfRange`).
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    let mut text = [0_u8; 68];
    let s = format_mysql_dynamic(self, &mut text)?;
    <&str as Encode<'_, MySql>>::encode(s, buf)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for Uint<B, R>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    if B::U32 > 64 {
      return write_decimal(self, buf);
    }
    Ok(write_word(B::U32, self.repr.word(0, Token::new()), buf))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<B, R> Encode<'_, MySql> for Int<B, R>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    if B::U32 > 64 {
      return write_decimal(self, buf);
    }
    Ok(write_word(B::U32, self.repr.word(0, Token::new()), buf))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "sqlx-mysql")))]
impl<T> Encode<'_, MySql> for Coefficient<T>
where
  T: CoefficientValue,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  fn encode_by_ref(&self, buf: &mut Vec<u8>) -> Result<IsNull, BoxDynError> {
    <i64 as Encode<'_, MySql>>::encode_by_ref(&self.to_i64(), buf)
  }
}
