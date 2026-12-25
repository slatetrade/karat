//! `async-graphql` (`7`) collision-free scalar implementations across all `Send + Sync` storages
//! (inline, `Box`, `Arc`, and `triomphe::Arc`).
//!
//! Every family implements `TypeName`, `ScalarType`, `InputType`, and `OutputType`
//! unconditionally via `#[async_graphql::Scalar]` so downstream crates enabling
//! `async-graphql/boxed-trait` remain compatible automatically:
//!
//! - [`FixedHash`] (`H{BITS}`), [`FixedBytes`] (`B{BITS}`), and [`FixedBits`] (`Bits{BITS}`):
//!   accept both `Value::String` (`0x`-prefixed or bare fixed-width hexadecimal) and
//!   `Value::Binary` (exact `BYTES` big-endian wire bytes), and always emit
//!   `Value::String("0x...")` (`"0x"` at zero bits).
//! - [`Uint`] (`U{BITS}`), [`Int`] (`I{BITS}`), [`NonZeroUint`] (`NonZeroU{BITS}`), and
//!   [`NonZeroInt`] (`NonZeroI{BITS}`): accept decimal or `0x`-prefixed hexadecimal
//!   `Value::String` and exact integer `Value::Number` (rejecting floats); emit `Value::Number`
//!   when the type fits signed 32-bit GraphQL `Int` (`Uint`/`NonZeroUint` `<= 31` bits,
//!   `Int`/`NonZeroInt` `<= 32` bits) and decimal `Value::String` for wider types.
//! - [`Decimal`] (`Decimal_{I}_{F}` / `UnsignedDecimal_{I}_{F}`) and [`Scaled`]
//!   (`ScaledDecimal_{I}_{F}` / `UnsignedScaledDecimal_{I}_{F}`): accept exact `Value::String`
//!   and exact integer `Value::Number` (rejecting floats), and always emit exact `Value::String`.
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: delegate transparently to their inner type,
//!   with its name and its `Description`.

use core::{
  fmt::{self, NumBuffer},
  num::ParseIntError,
  str::FromStr,
};
use std::{
  borrow::Cow,
  format,
  string::{String, ToString},
};

use ::async_graphql::{
  Description, InputType, InputValueError, InputValueResult, Number, Scalar, ScalarType, TypeName,
  Value,
};

use crate::{
  BytesRepr, CheckedCastFrom, Decimal, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes,
  FixedHash, FixedNonZero, Int, IntRepr, Layout, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, ParseBytesError, ParseError, Rounded, Saturating, Scaled, Storage,
  TryFromSliceError, Uint, UintRepr, Wrapping, bytes::repr::check_hex_str, int::parse_errors,
  integer::Parts, layout::Token,
};

// With `async-graphql/boxed-trait`, the expansion of `#[Scalar]` writes a bare `Box`, which a build
// without `std` has in no prelude. This crate cannot see that feature of its dependency, so the
// import is in every build: `allow` and not `expect`, since only some of them use it.
#[allow(unused_imports)]
use std::boxed::Box;

/// Why a value is not one of a scalar. An error of `async-graphql` names its scalar, and this one
/// knows none: each `parse` turns it into the error of its own scalar, with [`of`](Self::of).
enum ScalarError<E> {
  /// A text that does not parse, with the error of its parser.
  Text(E),
  /// An integer literal outside the range of the type.
  OutOfRange,
  /// Zero for a non-zero integer.
  Zero,
  /// A value of a kind that the scalar does not read.
  Kind(Value),
}

impl<E: fmt::Display> ScalarError<E> {
  /// The error of the scalar `T`.
  fn of<T: InputType>(self) -> InputValueError<T> {
    match self {
      Self::Text(error) => InputValueError::custom(error),
      Self::OutOfRange => InputValueError::custom("number out of range"),
      Self::Zero => InputValueError::custom("zero is not a value of a non-zero integer"),
      Self::Kind(value) => InputValueError::expected_type(value),
    }
  }
}

#[inline]
fn is_valid_hex_or_binary(value: &Value) -> bool {
  matches!(value, Value::String(_) | Value::Binary(_))
}

#[inline]
fn is_valid_integer_or_string(value: &Value) -> bool {
  match value {
    Value::String(_) => true,
    Value::Number(number) => is_integer(number),
    _ => false,
  }
}

/// Returns `true` for an integer literal, and `false` for a float, also for one like `1.0`.
#[inline]
fn is_integer(number: &Number) -> bool {
  number.is_i64() || number.is_u64()
}

fn parse_fixed_bits_hex<B, R>(src: &str) -> Result<FixedBits<B, R>, ParseBytesError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let digits = check_hex_str(src, B::U32)?;
  if digits.is_empty() {
    return Ok(FixedBits::from_uint(Uint::wrap(R::zero(Token::new()))));
  }
  match R::from_str_radix_bits(digits, 16, B::U32, Token::new()) {
    Ok(repr) => Ok(FixedBits::from_uint(Uint::wrap(repr))),
    Err(_) => Err(ParseBytesError::Overflow),
  }
}

/// The bit array of exactly `BYTES` bytes, most significant first.
fn fixed_bits_of_bytes<B, R>(bytes: &[u8]) -> Result<FixedBits<B, R>, TryFromSliceError>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  if bytes.len() != FixedBits::<B, R>::BYTES {
    return Err(TryFromSliceError::Length);
  }
  FixedBits::checked_from_be_slice(bytes).ok_or(TryFromSliceError::Overflow)
}

/// Leaves the digits of an integer in its text, after the sign, and returns their radix: 16 after
/// `0x` or `0X`, which goes, and 10 otherwise. The parser of the type reads the sign or refuses it.
fn take_radix(text: &mut String) -> Result<u32, ParseIntError> {
  let sign = usize::from(text.starts_with(['+', '-']));
  let Some(digits) = text[sign..]
    .strip_prefix('0')
    .and_then(|rest| rest.strip_prefix(['x', 'X']))
  else {
    return Ok(10);
  };
  // The parser would read a second sign, after the prefix.
  if !digits.starts_with(|first: char| first.is_ascii_hexdigit()) {
    return Err(parse_errors::INVALID_DIGIT);
  }
  text.replace_range(sign..sign + 2, "");
  Ok(16)
}

/// Reads an integer: the digits of a text and their radix with `parse`, and an integer literal
/// through the checked cast.
fn read_integer<T>(
  value: Value,
  parse: impl FnOnce(&[u8], u32) -> Result<T, ParseIntError>,
) -> Result<T, ScalarError<ParseIntError>>
where
  T: CheckedCastFrom<u64> + CheckedCastFrom<i64>,
{
  let cast = match value {
    Value::String(mut text) => {
      return take_radix(&mut text)
        .and_then(|radix| parse(text.as_bytes(), radix))
        .map_err(ScalarError::Text);
    }
    Value::Number(number) => {
      if let Some(literal) = number.as_u64() {
        <T as CheckedCastFrom<u64>>::checked_cast_from(literal)
      } else if let Some(literal) = number.as_i64() {
        <T as CheckedCastFrom<i64>>::checked_cast_from(literal)
      } else {
        return Err(ScalarError::Kind(Value::Number(number)));
      }
    }
    other => return Err(ScalarError::Kind(other)),
  };
  cast.ok_or(ScalarError::OutOfRange)
}

fn read_uint<B, R>(value: Value) -> Result<Uint<B, R>, ScalarError<ParseIntError>>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  read_integer(value, |digits, radix| {
    R::from_str_radix_bits(digits, radix, B::U32, Token::new()).map(Uint::wrap)
  })
}

fn read_int<B, R>(value: Value) -> Result<Int<B, R>, ScalarError<ParseIntError>>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  read_integer(value, |digits, radix| {
    R::from_str_radix_bits(digits, radix, B::U32, Token::new()).map(Int::wrap)
  })
}

/// Reads a decimal with its `FromStr`: a text, or the digits of an integer literal. A float is not
/// the decimal that was written, so it is of a kind that no decimal reads.
fn read_decimal<T>(value: Value) -> Result<T, ScalarError<ParseError>>
where
  T: FromStr<Err = ParseError>,
{
  let parsed: Result<T, ParseError> = match value {
    Value::String(text) => text.parse(),
    Value::Number(number) => {
      if let Some(literal) = number.as_u64() {
        literal.format_into(&mut NumBuffer::new()).parse()
      } else if let Some(literal) = number.as_i64() {
        literal.format_into(&mut NumBuffer::new()).parse()
      } else {
        return Err(ScalarError::Kind(Value::Number(number)));
      }
    }
    other => return Err(ScalarError::Kind(other)),
  };
  parsed.map_err(ScalarError::Text)
}

#[inline]
fn uint_to_value<B, R>(value: &Uint<B, R>) -> Value
where
  B: FitsBits<R>,
  R: UintRepr,
{
  if B::U32 <= 31 {
    let v = value.repr.word(0, Token::new()) as i32;
    Value::Number(Number::from(v))
  } else {
    Value::String(value.to_string())
  }
}

#[inline]
fn int_to_value<B, R>(value: &Int<B, R>) -> Value
where
  B: FitsBits<R>,
  R: IntRepr,
{
  if B::U32 <= 32 {
    let v = value.repr.word(0, Token::new()) as i32;
    Value::Number(Number::from(v))
  } else {
    Value::String(value.to_string())
  }
}

/// Implements `Description` for the scalars, with the text that a schema shows for each. A schema
/// takes it from the type that it registers first under a name, and a wrapper has the name of its
/// inner scalar, so it has the text of that scalar too.
macro_rules! descriptions {
  ($($scalar:ident<$($param:ident),+>: $text:expr;)+) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
    impl<$($param),+> Description for $scalar<$($param),+> {
      #[inline]
      fn description() -> &'static str {
        $text
      }
    }
  )+};
}

descriptions! {
  FixedHash<B, R>: "Fixed-width hexadecimal hash scalar (`0x`-prefixed hex output; accepts hex \
    string or binary).";
  FixedBytes<B, R>: "Fixed-width hexadecimal byte sequence scalar (`0x`-prefixed hex output; \
    accepts hex string or binary).";
  FixedBits<B, R>: "Fixed-width hexadecimal bit array scalar (`0x`-prefixed hex output; accepts \
    hex string or binary).";
  Uint<B, R>: "Fixed-width unsigned integer scalar.";
  Int<B, R>: "Fixed-width signed two's-complement integer scalar.";
  NonZeroUint<B, R>: "Non-zero fixed-width unsigned integer scalar.";
  NonZeroInt<B, R>: "Non-zero fixed-width signed two's-complement integer scalar.";
  Decimal<I, F, R>: "Exact fixed-point decimal scalar (emits canonical decimal string; rejects \
    float inputs).";
  Scaled<D>: "Exact fixed-point decimal scalar preserving presentation scale (emits canonical \
    decimal string; rejects float inputs).";
}

// ============================================================================
// `FixedHash`, `FixedBytes`, and `FixedBits`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for FixedHash<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("H{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for FixedHash<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(text) => {
        <Self as FixedByteSeq>::try_from_hex_str(&text).map_err(InputValueError::custom)
      }
      Value::Binary(bytes) => {
        <Self as FixedByteSeq>::try_from_slice(&bytes).map_err(InputValueError::custom)
      }
      other => Err(InputValueError::expected_type(other)),
    }
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_hex_or_binary(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    Value::String(self.to_string())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for FixedBytes<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("B{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for FixedBytes<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(text) => {
        <Self as FixedByteSeq>::try_from_hex_str(&text).map_err(InputValueError::custom)
      }
      Value::Binary(bytes) => {
        <Self as FixedByteSeq>::try_from_slice(&bytes).map_err(InputValueError::custom)
      }
      other => Err(InputValueError::expected_type(other)),
    }
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_hex_or_binary(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    Value::String(self.to_string())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for FixedBits<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("Bits{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for FixedBits<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(text) => parse_fixed_bits_hex(&text).map_err(InputValueError::custom),
      Value::Binary(bytes) => fixed_bits_of_bytes(&bytes).map_err(InputValueError::custom),
      other => Err(InputValueError::expected_type(other)),
    }
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_hex_or_binary(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    Value::String(self.to_string())
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for Uint<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("U{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for Uint<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_uint(value).map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    uint_to_value(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for Int<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: IntRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("I{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for Int<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: IntRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_int(value).map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    int_to_value(self)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroUintRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("NonZeroU{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroUintRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_uint(value)
      .and_then(|integer| <Self as FixedNonZero>::new(integer).ok_or(ScalarError::Zero))
      .map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    uint_to_value(&self.integer())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<B, R> TypeName for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroIntRepr + Send + Sync,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    Cow::Owned(format!("NonZeroI{}", B::U32))
  }
}

#[Scalar(name_type, use_type_description)]
impl<B, R> ScalarType for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroIntRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_int(value)
      .and_then(|integer| <Self as FixedNonZero>::new(integer).ok_or(ScalarError::Zero))
      .map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    int_to_value(&self.integer())
  }
}

// ============================================================================
// `Decimal` and `Scaled`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<I, F, R> TypeName for Decimal<I, F, R>
where
  I: Send + Sync,
  F: Send + Sync,
  R: Storage + Send + Sync,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    let prefix = if R::SIGNED {
      "Decimal"
    } else {
      "UnsignedDecimal"
    };
    Cow::Owned(format!("{prefix}_{}_{}", Self::INTEGRAL, Self::FRACTION))
  }
}

#[Scalar(name_type, use_type_description)]
impl<I, F, R> ScalarType for Decimal<I, F, R>
where
  I: Send + Sync + 'static,
  F: Send + Sync + 'static,
  R: Storage + Send + Sync + 'static,
  (I, F): Layout<R>,
  Self: FromStr<Err = ParseError>,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_decimal(value).map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    Value::String(self.to_string())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<I, F, R> TypeName for Scaled<Decimal<I, F, R>>
where
  I: Send + Sync,
  F: Send + Sync,
  R: Storage + Send + Sync,
  (I, F): Layout<R>,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    let prefix = if R::SIGNED {
      "ScaledDecimal"
    } else {
      "UnsignedScaledDecimal"
    };
    Cow::Owned(format!(
      "{prefix}_{}_{}",
      Decimal::<I, F, R>::INTEGRAL,
      Decimal::<I, F, R>::FRACTION
    ))
  }
}

#[Scalar(name_type, use_type_description)]
impl<I, F, R> ScalarType for Scaled<Decimal<I, F, R>>
where
  I: Send + Sync + 'static,
  F: Send + Sync + 'static,
  R: Storage + Send + Sync + 'static,
  (I, F): Layout<R>,
  Self: FromStr<Err = ParseError>,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    read_decimal(value).map_err(ScalarError::of)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    is_valid_integer_or_string(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    let prec = usize::from(self.scale());
    Value::String(format!("{:.prec$}", self.value()))
  }
}

// ============================================================================
// Transparent wrappers (`Rounded`, `Wrapping`, and `Saturating`)
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<D, P> TypeName for Rounded<D, P>
where
  D: InputType,
{
  #[inline]
  fn type_name() -> Cow<'static, str> {
    <D as InputType>::type_name()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
impl<D: Description, P> Description for Rounded<D, P> {
  #[inline]
  fn description() -> &'static str {
    D::description()
  }
}

#[Scalar(name_type, use_type_description)]
impl<D, P> ScalarType for Rounded<D, P>
where
  D: ScalarType + InputType + Description + 'static,
  P: 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    <D as ScalarType>::parse(value)
      .map(Self::new)
      .map_err(InputValueError::propagate)
  }

  #[inline]
  fn is_valid(value: &Value) -> bool {
    <D as ScalarType>::is_valid(value)
  }

  #[inline]
  fn to_value(&self) -> Value {
    <D as ScalarType>::to_value(self.as_inner())
  }
}

macro_rules! wrapper_graphql {
  ($($wrapper:ident),+ $(,)?) => {$(
    #[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
    impl<T> TypeName for $wrapper<T>
    where
      T: InputType,
    {
      #[inline]
      fn type_name() -> Cow<'static, str> {
        <T as InputType>::type_name()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
    impl<T: Description> Description for $wrapper<T> {
      #[inline]
      fn description() -> &'static str {
        T::description()
      }
    }

    #[Scalar(name_type, use_type_description)]
    impl<T> ScalarType for $wrapper<T>
    where
      T: ScalarType + InputType + Description + 'static,
    {
      #[inline]
      fn parse(value: Value) -> InputValueResult<Self> {
        <T as ScalarType>::parse(value)
          .map(Self)
          .map_err(InputValueError::propagate)
      }

      #[inline]
      fn is_valid(value: &Value) -> bool {
        <T as ScalarType>::is_valid(value)
      }

      #[inline]
      fn to_value(&self) -> Value {
        <T as ScalarType>::to_value(&self.0)
      }
    }
  )+};
}

wrapper_graphql!(Wrapping, Saturating);
