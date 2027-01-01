//! One reader of the numbers that a server sends, for every driver.
//!
//! A driver looks at the type of a value and hands the value over as a [`Number`]. What each type
//! makes of each kind of number stands here alone, so that no driver reads what another refuses:
//!
//! | | `Int`, `Uint` | `Numeric`, `Text` | `Real`, `Double` |
//! |---|---|---|---|
//! | `Decimal`, `Scaled` | refused | the number itself | refused |
//! | `DynamicDecimal`, `GrowableDecimal` | refused | the number itself | refused |
//! | `Rounded` | refused | the number, rounded once | the shortest text of the float, rounded once |
//! | `Uint`, `Int`, `NonZeroUint`, `NonZeroInt` | the number itself | the number itself | refused |
//! | `Coefficient` | the coefficient | the coefficient, if the number shows no scale; else refused | refused |
//! | `Float` | the number, rounded once | refused | the number, rounded once |
//!
//! "Refused" is [`DbError::UnexpectedType`]. An integer is no decimal, because nothing tells
//! whether 1250 counts units or cents, and a float is not the number that somebody wrote. A number
//! with a scale, such as 12.00, is an amount and no coefficient, whatever its digits.
//!
//! A `Float` has no unit that an integer could be mistaken in. Which driver hands one over is the
//! driver's rule: only one of a server that keeps whole floats as integers does.

use core::{num::ParseIntError, str::FromStr};

use typenum::{Sum, U64, U128, U1024};

use super::{
  Coefficient, CoefficientValue, DbError,
  pg_numeric::{
    self, decode_decimal, decode_int_numeric, decode_uint_numeric,
    dynamic::{MAX_FIXED_DIGITS, decode_dynamic, map_dynamic_err, map_dynamic_text_err},
  },
  text::{check_integer, decimal_error},
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::Growable;
use crate::{
  CheckedCastFrom, Decimal, DynamicDecimal, DynamicDecimalError, Float, FloatLayout, FloatRepr,
  FromFloatError, Int, NonZeroInt, NonZeroUint, Rounded, RoundingMode, RoundingPolicy, Scaled,
  Uint, VariableScale,
  decimal::parse::{self, Reading},
  int::unsigned::b64,
  integer::Parts,
  layout::{Layout, Storage, Token},
  width::{FitsBits, IntRepr, NonZeroIntRepr, NonZeroUintRepr, UintRepr},
};

/// A number as a server sent it, by the type that it has there.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Number<'a> {
  /// A signed integer of at most 64 bits.
  Int(i64),
  /// An unsigned integer of at most 64 bits.
  Uint(u64),
  /// PostgreSQL's binary `NUMERIC`.
  Numeric(&'a [u8]),
  /// A decimal number as a text.
  Text(&'a str),
  /// A float of 32 bits.
  Real(f32),
  /// A float of 64 bits.
  Double(f64),
}

/// Implements `From` for the numbers that have a native type.
macro_rules! number_from {
  ($($native:ident => $kind:ident),+ $(,)?) => {$(
    impl From<$native> for Number<'_> {
      #[inline]
      fn from(value: $native) -> Self {
        Self::$kind(value)
      }
    }
  )+};
}

number_from!(i64 => Int, u64 => Uint, f32 => Real, f64 => Double);

impl<'a> From<&'a str> for Number<'a> {
  #[inline]
  fn from(text: &'a str) -> Self {
    Self::Text(text)
  }
}

impl<'a> From<&'a [u8]> for Number<'a> {
  /// The binary `NUMERIC` in `raw`.
  #[inline]
  fn from(raw: &'a [u8]) -> Self {
    Self::Numeric(raw)
  }
}

/// A type that reads the numbers of a server.
pub(crate) trait FromNumber: Sized {
  /// The value that `number` gives by the table above, or why it gives none.
  fn from_number(number: Number<'_>) -> Result<Self, DbError>;
}

/// The decimal of `number`, the scale of `number`, if a `u16` holds it, and whether the decimal is
/// `number` itself, as it always is without a `mode`.
fn read_decimal<I, F, R>(
  number: Number<'_>,
  mode: Option<RoundingMode>,
) -> Result<Reading<I, F, R>, DbError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  match number {
    Number::Numeric(raw) => {
      let read = decode_decimal(raw, mode)?;
      Ok((read.value, Some(read.dscale), read.exact))
    }
    Number::Text(text) => {
      parse::read(text.as_bytes(), mode).map_err(|error| decimal_error(error, text))
    }
    Number::Int(_) | Number::Uint(_) | Number::Real(_) | Number::Double(_) => {
      Err(DbError::UnexpectedType)
    }
  }
}

/// [`read_decimal`] under the policy `P`, which reads a float too: by its shortest text, such as
/// `0.01`, and not by the binary value beside it, which a directed mode would move by a whole step.
fn read_rounded<I, F, R, P>(number: Number<'_>) -> Result<Reading<I, F, R>, DbError>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  let read = match number {
    Number::Real(float) => Decimal::<I, F, R>::shortest_from_f32(float, P::MODE),
    Number::Double(float) => Decimal::<I, F, R>::shortest_from_f64(float, P::MODE),
    _ => return read_decimal(number, Some(P::MODE)),
  };
  match read {
    // A float shows no scale.
    Ok(value) => Ok((value, None, false)),
    Err(FromFloatError::Nan) => Err(DbError::NotANumber),
    Err(FromFloatError::Infinite) => Err(DbError::Infinity),
    Err(FromFloatError::NegOverflow) if !R::SIGNED => Err(DbError::Negative),
    Err(FromFloatError::PosOverflow | FromFloatError::NegOverflow) => Err(DbError::OutOfRange),
    // Only the conversions into an integer report it.
    Err(FromFloatError::Inexact) => Err(DbError::Inexact),
  }
}

impl<I, F, R> FromNumber for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    read_decimal(number, None).map(|(value, ..)| value)
  }
}

impl<I, F, R> FromNumber for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  /// Keeps the scale of the number.
  #[inline]
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    let (value, scale, _) = read_decimal(number, None)?;
    Ok(Self::new(value, scale.ok_or(DbError::ScaleTooLarge)?))
  }
}

/// Reads a plain decimal text longer than [`VariableScale::parse`]'s byte ceiling.
///
/// PostgreSQL's text form (`raw_sql`) writes small values such as `1 @ 5000` as `0.` followed by
/// thousands of zeros, which exceeds `parse`'s default byte limit while fitting the type.
fn read_long_dynamic_text<T: VariableScale>(text: &str) -> Result<T, DbError> {
  let (negative, rest) = match text.strip_prefix('-') {
    Some(rest) => (true, rest),
    None => (false, text.strip_prefix('+').unwrap_or(text)),
  };
  let Some(frac) = rest.strip_prefix("0.") else {
    return Err(DbError::OutOfRange);
  };
  let scale = i32::try_from(frac.len()).map_err(|_| DbError::OutOfRange)?;
  let digits = frac.trim_start_matches('0');
  if !digits.bytes().all(|b| b.is_ascii_digit()) {
    return Err(DbError::Malformed);
  }
  if negative && !T::SIGNED {
    return Err(DbError::Negative);
  }
  // No fixed storage holds more digits.
  if digits.len() <= MAX_FIXED_DIGITS as usize {
    let words = b64::push_digits(&[0_u64; 16], digits.as_bytes(), 0, digits.len());
    return T::from_le_words(&words, negative, scale).map_err(map_dynamic_err);
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  if digits.len() <= T::DIGITS as usize {
    return Growable::from_digits(negative, digits.as_bytes())
      .and_then(|coefficient| T::from_growable(coefficient, scale, Token::new()))
      .map_err(map_dynamic_err);
  }
  Err(DbError::OutOfRange)
}

impl<D, R> FromNumber for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  /// Preserves both coefficient and scale from binary `NUMERIC` or text; refuses integers and
  /// binary floats.
  #[inline]
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    match number {
      Number::Numeric(raw) => decode_dynamic(raw),
      Number::Text(text) => match Self::parse(text) {
        Ok(value) => Ok(value),
        Err(DynamicDecimalError::LimitExceeded) => read_long_dynamic_text(text),
        Err(err) => Err(map_dynamic_text_err(err, text)),
      },
      Number::Int(_) | Number::Uint(_) | Number::Real(_) | Number::Double(_) => {
        Err(DbError::UnexpectedType)
      }
    }
  }
}

impl<I, F, R, P> FromNumber for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  #[inline]
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    read_rounded::<I, F, R, P>(number).map(|(value, ..)| Self::new(value))
  }
}

impl<I, F, R, P> FromNumber for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  /// Keeps the scale of a number that is not rounded. A rounded one, and one from a float, shows
  /// the fraction digits of its type.
  #[inline]
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    let (value, scale, exact) = read_rounded::<I, F, R, P>(number)?;
    let scale = if exact {
      scale.ok_or(DbError::ScaleTooLarge)?
    } else {
      Decimal::<I, F, R>::FRACTION as u16
    };
    Ok(Self::new(Scaled::new(value, scale)))
  }
}

/// Implements [`FromNumber`] for the integer `$integer`, signed if `$signed`, and for its non-zero
/// integer, which refuses zero. `$numeric` reads a `NUMERIC` into the integer, and refuses zero if
/// its second argument is `true`.
macro_rules! integers {
  (
    $integer:ident: $repr:ident, $nonzero:ident: $nonzero_repr:ident;
    $signed:literal, $numeric:ident
  ) => {
    impl<B: FitsBits<R>, R: $repr> FromNumber for $integer<B, R> {
      #[inline]
      fn from_number(number: Number<'_>) -> Result<Self, DbError> {
        read_whole(number, $signed, |raw| $numeric(raw, false))
      }
    }

    impl<B: FitsBits<R::Integer>, R: $nonzero_repr> FromNumber for $nonzero<B, R> {
      #[inline]
      fn from_number(number: Number<'_>) -> Result<Self, DbError> {
        read_whole(number, $signed, |raw| $numeric(raw, true).map(Self::known))
      }
    }
  };
}

integers!(Uint: UintRepr, NonZeroUint: NonZeroUintRepr; false, decode_uint_numeric);
integers!(Int: IntRepr, NonZeroInt: NonZeroIntRepr; true, decode_int_numeric);

/// The integer of `number`, of a type that is signed if `signed` and reads a `NUMERIC` by
/// `numeric`.
fn read_whole<'a, T>(
  number: Number<'a>,
  signed: bool,
  numeric: impl FnOnce(&'a [u8]) -> Result<T, DbError>,
) -> Result<T, DbError>
where
  T: CheckedCastFrom<i128> + FromStr<Err = ParseIntError>,
{
  let native = match number {
    Number::Int(value) => i128::from(value),
    Number::Uint(value) => i128::from(value),
    Number::Numeric(raw) => return numeric(raw),
    Number::Text(text) => return read_whole_text(text, signed),
    Number::Real(_) | Number::Double(_) => return Err(DbError::UnexpectedType),
  };
  T::checked_cast_from(native).ok_or(match native {
    // Only a non-zero integer refuses zero.
    0 => DbError::Zero,
    ..0 if !signed => DbError::Negative,
    _ => DbError::OutOfRange,
  })
}

/// The integer that `text` writes, whose fraction digits, if it has any, are all zero.
fn read_whole_text<T>(text: &str, signed: bool) -> Result<T, DbError>
where
  T: FromStr<Err = ParseIntError>,
{
  let (integer, fraction) = match text {
    // The names that PostgreSQL writes.
    "NaN" => return Err(DbError::NotANumber),
    "Infinity" | "-Infinity" => return Err(DbError::Infinity),
    _ => text.split_once('.').unwrap_or((text, "")),
  };
  let mut inexact = false;
  for digit in fraction.bytes() {
    if !digit.is_ascii_digit() {
      return Err(DbError::Malformed);
    }
    inexact |= digit != b'0';
  }
  if inexact {
    return Err(DbError::Inexact);
  }
  check_integer(integer, signed)?;
  integer.parse().map_err(|error: ParseIntError| {
    if *error.kind() == core::num::IntErrorKind::Zero {
      DbError::Zero
    } else {
      DbError::OutOfRange
    }
  })
}

/// An integer that holds the 308 digits of the longest coefficient, and a sign.
type WideCoefficient = Int<Sum<U1024, U64>, [u64; 17]>;

impl<T: CoefficientValue> FromNumber for Coefficient<T> {
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    // A `sum` over integers is a number that shows no scale.
    let has_scale = match number {
      Number::Numeric(raw) => pg_numeric::has_scale(raw)?,
      Number::Text(text) => text.contains('.'),
      Number::Int(_) | Number::Uint(_) | Number::Real(_) | Number::Double(_) => false,
    };
    if has_scale {
      return Err(DbError::UnexpectedType);
    }
    // An `i128` holds 38 digits.
    let read = if T::COEFFICIENT_DIGITS <= 38 {
      Self::from_native(Int::<U128>::from_number(number)?.value())?
    } else {
      let coefficient = WideCoefficient::from_number(number)?;
      T::from_coefficient(coefficient.as_limbs(), Token::new()).map(Self)?
    };
    // The text is read into a signed integer, which has no negative zero: the minus of `-0` is
    // lost there.
    match number {
      Number::Text(text) if !T::COEFFICIENT_SIGNED && text.starts_with('-') => {
        Err(DbError::Negative)
      }
      _ => Ok(read),
    }
  }
}

impl<E, M, C, R> FromNumber for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// The value nearest to the number, ties to even, rounded once from what the server has. An
  /// infinity or a NaN never stands for a number, and neither does the largest value.
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    let mode = RoundingMode::HalfEven;
    let read = match number {
      Number::Int(integer) => Self::checked_from(integer, mode),
      Number::Uint(integer) => Self::checked_from(integer, mode),
      Number::Real(float) => Self::checked_from(float, mode),
      Number::Double(float) => Self::checked_from(float, mode),
      Number::Numeric(_) | Number::Text(_) => return Err(DbError::UnexpectedType),
    };
    read.ok_or_else(|| match number {
      Number::Real(float) => not_held(float.into()),
      Number::Double(float) => not_held(float),
      _ => DbError::OutOfRange,
    })
  }
}

/// Why a format does not hold `float`, not even rounded.
fn not_held(float: f64) -> DbError {
  if float.is_nan() {
    DbError::NotANumber
  } else if float.is_infinite() {
    DbError::Infinity
  } else {
    DbError::OutOfRange
  }
}
