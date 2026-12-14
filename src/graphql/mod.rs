//! `async-graphql` (`7.2`, requires Rust 1.89+) collision-free scalar implementations across all
//! `Send + Sync` storages (inline, `Box`, `Arc`, and `triomphe::Arc`).
//!
//! Every family implements `TypeName`, `ScalarType`, `InputType`, and `OutputType`
//! unconditionally via `#[async_graphql::Scalar(name_type)]` so downstream crates enabling
//! `async-graphql/boxed-trait` remain compatible automatically:
//!
//! - [`FixedHash`] (`H{BITS}`), [`FixedBytes`] (`B{BITS}`), and [`FixedBits`] (`Bits{BITS}`):
//!   accept both `Value::String` (`0x`-prefixed or bare fixed-width hexadecimal) and
//!   `Value::Binary` (exact `BYTES` big-endian wire bytes), and always emit `Value::String("0x...")`
//!   (`"0x"` at zero bits).
//! - [`Uint`] (`U{BITS}`), [`Int`] (`I{BITS}`), [`NonZeroUint`] (`NonZeroU{BITS}`), and
//!   [`NonZeroInt`] (`NonZeroI{BITS}`): accept decimal or `0x`-prefixed hexadecimal
//!   `Value::String` and exact integer `Value::Number` (rejecting floats); emit `Value::Number`
//!   when the type fits signed 32-bit GraphQL `Int` (`Uint`/`NonZeroUint` `<= 31` bits,
//!   `Int`/`NonZeroInt` `<= 32` bits) and decimal `Value::String` for wider types.
//! - [`Decimal`] (`Decimal_{I}_{F}` / `UnsignedDecimal_{I}_{F}`) and [`Scaled`]
//!   (`ScaledDecimal_{I}_{F}` / `UnsignedScaledDecimal_{I}_{F}`): accept exact `Value::String`
//!   and exact integer `Value::Number` (rejecting floats), and always emit exact `Value::String`.
//! - [`Rounded`], [`Wrapping`], and [`Saturating`]: delegate transparently to their inner type.

use std::{
  borrow::Cow,
  format,
  string::{String, ToString},
};

use ::async_graphql::{
  InputType, InputValueError, InputValueResult, Number, Scalar, ScalarType, TypeName, Value,
};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, ParseBytesError, Rounded, Saturating,
  Scaled, Storage, Uint, UintRepr, Wrapping,
  bytes::repr::{BytesCore, check_hex_str},
  db::{
    decode_fixed_bits_slice,
    text::{
      DbDecodeError, decode_decimal_i64, decode_decimal_str, decode_decimal_u64, decode_int_i64,
      decode_int_u64, decode_scaled_str, decode_uint_u64,
    },
  },
  integer::Parts,
  layout::Token,
  width::{IntCore, UintCore},
};

#[inline]
fn is_valid_hex_or_binary(value: &Value) -> bool {
  matches!(value, Value::String(_) | Value::Binary(_))
}

#[inline]
fn is_valid_integer_or_string(value: &Value) -> bool {
  matches!(value, Value::String(_)) || matches!(value, Value::Number(n) if n.is_i64() || n.is_u64())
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

fn parse_uint_str<B, R>(s: &str, reject_zero: bool) -> InputValueResult<Uint<B, R>>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let repr = if let Some(hex) = s
    .strip_prefix("0x")
    .or_else(|| s.strip_prefix("0X"))
    .or_else(|| s.strip_prefix("+0x"))
    .or_else(|| s.strip_prefix("+0X"))
  {
    if !hex.as_bytes().first().is_some_and(u8::is_ascii_hexdigit) {
      return Err(InputValueError::custom(
        "invalid hexadecimal integer syntax",
      ));
    }
    R::from_str_radix_bits(hex.as_bytes(), 16, B::U32, Token::new())
      .map_err(InputValueError::custom)?
  } else {
    R::from_str_radix_bits(s.as_bytes(), 10, B::U32, Token::new())
      .map_err(InputValueError::custom)?
  };
  if reject_zero && repr.is_zero(Token::new()) {
    return Err(InputValueError::custom(DbDecodeError::ZeroForNonZero));
  }
  Ok(Uint::wrap(repr))
}

fn parse_int_str<B, R>(s: &str, reject_zero: bool) -> InputValueResult<Int<B, R>>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  let (negative, body) = match s.as_bytes().first() {
    Some(b'-') => (true, &s[1..]),
    Some(b'+') => (false, &s[1..]),
    _ => (false, s),
  };
  let repr = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
    if !hex.as_bytes().first().is_some_and(u8::is_ascii_hexdigit) {
      return Err(InputValueError::custom(
        "invalid hexadecimal integer syntax",
      ));
    }
    if negative {
      let mut signed_hex = String::with_capacity(1 + hex.len());
      signed_hex.push('-');
      signed_hex.push_str(hex);
      R::from_str_radix_bits(signed_hex.as_bytes(), 16, B::U32, Token::new())
        .map_err(InputValueError::custom)?
    } else {
      R::from_str_radix_bits(hex.as_bytes(), 16, B::U32, Token::new())
        .map_err(InputValueError::custom)?
    }
  } else {
    R::from_str_radix_bits(s.as_bytes(), 10, B::U32, Token::new())
      .map_err(InputValueError::custom)?
  };
  if reject_zero && repr.is_zero(Token::new()) {
    return Err(InputValueError::custom(DbDecodeError::ZeroForNonZero));
  }
  Ok(Int::wrap(repr))
}

#[inline]
fn parse_uint_value<B, R>(value: Value, reject_zero: bool) -> InputValueResult<Uint<B, R>>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  match value {
    Value::String(s) => parse_uint_str::<B, R>(&s, reject_zero),
    Value::Number(n) => {
      if let Some(u) = n.as_u64() {
        decode_uint_u64::<B, R>(u, reject_zero).map_err(InputValueError::custom)
      } else if n.as_i64().is_some() {
        Err(InputValueError::custom(DbDecodeError::NegativeUnsigned))
      } else {
        Err(InputValueError::expected_type(Value::Number(n)))
      }
    }
    other => Err(InputValueError::expected_type(other)),
  }
}

#[inline]
fn parse_int_value<B, R>(value: Value, reject_zero: bool) -> InputValueResult<Int<B, R>>
where
  B: FitsBits<R>,
  R: IntRepr,
{
  match value {
    Value::String(s) => parse_int_str::<B, R>(&s, reject_zero),
    Value::Number(n) => {
      if let Some(i) = n.as_i64() {
        decode_int_i64::<B, R>(i, reject_zero).map_err(InputValueError::custom)
      } else if let Some(u) = n.as_u64() {
        decode_int_u64::<B, R>(u, reject_zero).map_err(InputValueError::custom)
      } else {
        Err(InputValueError::expected_type(Value::Number(n)))
      }
    }
    other => Err(InputValueError::expected_type(other)),
  }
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

/// Fixed-width hexadecimal hash scalar (`0x`-prefixed hex output; accepts hex string or binary).
#[Scalar(name_type)]
impl<B, R> ScalarType for FixedHash<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(s) => R::try_from_hex_str(&s, Self::BITS, Token::new())
        .map(FixedBytes::wrap)
        .map(Self::from_fixed_bytes)
        .map_err(InputValueError::custom),
      Value::Binary(bytes) => Self::try_from_slice(&bytes).map_err(InputValueError::custom),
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

/// Fixed-width hexadecimal byte sequence scalar (`0x`-prefixed hex output; accepts hex string or
/// binary).
#[Scalar(name_type)]
impl<B, R> ScalarType for FixedBytes<B, R>
where
  B: FitsBytes<R> + Send + Sync,
  R: BytesRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(s) => R::try_from_hex_str(&s, Self::BITS, Token::new())
        .map(Self::wrap)
        .map_err(InputValueError::custom),
      Value::Binary(bytes) => Self::try_from_slice(&bytes).map_err(InputValueError::custom),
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

/// Fixed-width hexadecimal bit array scalar (`0x`-prefixed hex output; accepts hex string or
/// binary).
#[Scalar(name_type)]
impl<B, R> ScalarType for FixedBits<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync + 'static,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(s) => parse_fixed_bits_hex::<B, R>(&s).map_err(InputValueError::custom),
      Value::Binary(bytes) => {
        decode_fixed_bits_slice::<B, R>(&bytes).map_err(InputValueError::custom)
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

/// Fixed-width unsigned integer scalar.
#[Scalar(name_type)]
impl<B, R> ScalarType for Uint<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: UintRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    parse_uint_value::<B, R>(value, false)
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

/// Fixed-width signed two's-complement integer scalar.
#[Scalar(name_type)]
impl<B, R> ScalarType for Int<B, R>
where
  B: FitsBits<R> + Send + Sync,
  R: IntRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    parse_int_value::<B, R>(value, false)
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

/// Non-zero fixed-width unsigned integer scalar.
#[Scalar(name_type)]
impl<B, R> ScalarType for NonZeroUint<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroUintRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    parse_uint_value::<B, R::Integer>(value, true).map(Self::known)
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

/// Non-zero fixed-width signed two's-complement integer scalar.
#[Scalar(name_type)]
impl<B, R> ScalarType for NonZeroInt<B, R>
where
  B: FitsBits<R::Integer> + Send + Sync,
  R: NonZeroIntRepr + Send + Sync + 'static,
{
  #[inline]
  fn parse(value: Value) -> InputValueResult<Self> {
    parse_int_value::<B, R::Integer>(value, true).map(Self::known)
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

/// Exact fixed-point decimal scalar (emits canonical decimal string; rejects float inputs).
#[Scalar(name_type)]
impl<I, F, R> ScalarType for Decimal<I, F, R>
where
  I: Send + Sync + 'static,
  F: Send + Sync + 'static,
  R: Storage + Send + Sync + 'static,
  (I, F): Layout<R>,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(s) => decode_decimal_str::<I, F, R>(&s, None)
        .map(|(dec, _, _)| dec)
        .map_err(InputValueError::custom),
      Value::Number(n) => {
        if let Some(u) = n.as_u64() {
          decode_decimal_u64::<I, F, R>(u).map_err(InputValueError::custom)
        } else if let Some(i) = n.as_i64() {
          decode_decimal_i64::<I, F, R>(i).map_err(InputValueError::custom)
        } else {
          Err(InputValueError::expected_type(Value::Number(n)))
        }
      }
      other => Err(InputValueError::expected_type(other)),
    }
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

/// Exact fixed-point decimal scalar preserving presentation scale (emits canonical decimal string;
/// rejects float inputs).
#[Scalar(name_type)]
impl<I, F, R> ScalarType for Scaled<Decimal<I, F, R>>
where
  I: Send + Sync + 'static,
  F: Send + Sync + 'static,
  R: Storage + Send + Sync + 'static,
  (I, F): Layout<R>,
{
  fn parse(value: Value) -> InputValueResult<Self> {
    match value {
      Value::String(s) => decode_scaled_str::<I, F, R>(&s, None).map_err(InputValueError::custom),
      Value::Number(n) => {
        if let Some(u) = n.as_u64() {
          decode_decimal_u64::<I, F, R>(u)
            .map(|dec| Self::new(dec, 0))
            .map_err(InputValueError::custom)
        } else if let Some(i) = n.as_i64() {
          decode_decimal_i64::<I, F, R>(i)
            .map(|dec| Self::new(dec, 0))
            .map_err(InputValueError::custom)
        } else {
          Err(InputValueError::expected_type(Value::Number(n)))
        }
      }
      other => Err(InputValueError::expected_type(other)),
    }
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

#[Scalar(name_type)]
impl<D, P> ScalarType for Rounded<D, P>
where
  D: ScalarType + InputType + 'static,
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

    #[Scalar(name_type)]
    impl<T> ScalarType for $wrapper<T>
    where
      T: ScalarType + InputType + 'static,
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
