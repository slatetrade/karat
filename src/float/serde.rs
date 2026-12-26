//! `Serialize` and `Deserialize` of the floats, and the work of the helper modules `float_text`
//! and `float_bits` of `karat::serde`.
//!
//! The form of a float depends only on its format. A format whose values an `f32` holds is written
//! as that `f32`, and read from the number that a data format gives, rounded once, or from a
//! string. `f80` and `f128` are written as their shortest text and read from a string alone: a
//! number would arrive as an `f64`, which holds fewer digits than they do.
//!
//! A number whose rounded value is beyond the finite range is an error, and never an infinity, a
//! NaN or the largest value, which the unchecked conversions give for it. So is an infinity or a
//! NaN that the format does not have.

use core::{fmt, marker::PhantomData};

use serde_core::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, EnumAccess, MapAccess, SeqAccess, Visitor},
};
use typenum::{U32, U44, U64, Unsigned};

use super::{
  Float, ParseFloatError,
  convert::{FloatSource, holds},
  format::{Binary32, BinaryFormat, FloatLayout, FloatRepr},
  text::{EXPONENT_LEN, MAX_DIGITS},
  traits::BinaryFloat,
};
use crate::{
  BitWidth, BoundedCastFrom, FromFloatError, RoundingMode, Uint,
  layout::Token,
  serde::{
    Expected, FloatBitsCore, FloatTextCore, TypedCore, float_bits::FloatBits,
    float_text::FloatText, read, read_number_token, read_str, read_str_option, reject_inputs,
    serialize_text,
  },
};

/// What the default of a format whose values an `f32` holds reads, whose fixed message is
/// `expected a floating-point number`.
const FLOAT: &str = "a floating-point number";

/// What `float_text` and the defaults of `f80` and `f128` read, whose fixed message, `expected` and
/// this text, tells the writer of a number what to do.
const FLOAT_TEXT: &str =
  "a floating-point number as a string, such as \"0.1\": a number can lose digits on the way";

/// The length of the buffer in which a text is written: a sign, the digits, a point and the
/// exponent.
type TextLen = U44;

const _: () = assert!(
  TextLen::USIZE == 1 + MAX_DIGITS + 1 + EXPONENT_LEN,
  "the buffer holds the longest text of a float"
);

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<E, M, C, R> Serialize for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Writes the value as the `f32` that holds it, in a format of 16 bits or fewer, and otherwise as
  /// its shortest text, a string, in every data format and every storage.
  #[inline]
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    if const { holds::<(E, M, C), Binary32>() } {
      serializer.serialize_f32(BinaryFloat::to_f32(self))
    } else {
      FloatTextCore::write(self, serializer, Token::new())
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, E, M, C, R> Deserialize<'de> for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Reads a value in a format of 16 bits or fewer from the number that the data format gives,
  /// rounded to the nearest value, ties to even, or from a string in the syntax of `parse`:
  /// through `deserialize_any` in a human-readable data format, and through `deserialize_f32` in
  /// another. Every other input is rejected with the fixed message
  /// `expected a floating-point number`. [`f80`](crate::f80) and [`f128`](crate::aliases::f128)
  /// read from a string alone, in every data format, `1` as well as `0.1`: a number arrives as an
  /// `f64`, which holds fewer digits than they do. Every other input gets a fixed message that asks
  /// for a string. In every format, a number whose rounded value is beyond the finite range is an
  /// error, and so is an infinity or a NaN that the format does not have.
  #[inline]
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    if const { holds::<(E, M, C), Binary32>() } {
      read(deserializer, FLOAT, |deserializer, expected| {
        let visitor = FloatVisitor {
          expected,
          marker: PhantomData,
        };
        // A human-readable data format gives a number or a string, as it describes its values.
        if deserializer.is_human_readable() {
          deserializer.deserialize_any(visitor)
        } else {
          deserializer.deserialize_f32(visitor)
        }
      })
    } else {
      FloatTextCore::read(deserializer, Token::new())
    }
  }
}

/// A value of the right kind that a format does not take, which prints the text of its error.
enum Rejection {
  /// A number beyond the finite range, or an infinity or a NaN that the format does not have, with
  /// the error of the conversions.
  Number(FromFloatError),
  /// A string, or the text of a number token, with the error of the parser.
  Text(ParseFloatError),
}

impl fmt::Display for Rejection {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Number(error) => fmt::Display::fmt(error, f),
      Self::Text(error) => fmt::Display::fmt(error, f),
    }
  }
}

/// The value of `T` nearest to `number`, ties to even, or the error of a number whose rounded value
/// is beyond the finite range, and of an infinity or a NaN that the format of `T` does not have.
fn checked_number<T, S>(number: S) -> Result<T, Rejection>
where
  T: BinaryFloat,
  S: FloatSource + Copy,
{
  match T::checked_from(number, RoundingMode::HalfEven) {
    Some(value) => Ok(value),
    // `exact_from` refuses whatever `checked_from` refuses, and says why.
    None => T::exact_from(number).map_err(Rejection::Number),
  }
}

/// The value of `T` that `text` names, rounded and checked as [`checked_number`] does it, or the
/// error of the parser.
fn checked_text<T: BinaryFloat>(text: &str) -> Result<T, ParseFloatError> {
  T::checked_from_str(text, RoundingMode::HalfEven)
}

/// Reads a float of type `T`: a float or an integer that the data format gives, with
/// [`checked_number`]; a string in the syntax of `parse`, with [`checked_text`]; and serde_json's
/// number token, whose text reads as a string does. Every other input gets the fixed message.
struct FloatVisitor<'a, T> {
  expected: Expected<'a>,
  marker: PhantomData<T>,
}

/// Implements the visit methods of the numbers, written `method(type)`.
macro_rules! visit_numbers {
  ($($method:ident($number:ty)),+ $(,)?) => {$(
    fn $method<E: de::Error>(self, value: $number) -> Result<Self::Value, E> {
      Ok(checked_number(value))
    }
  )+};
}

impl<'de, T: BinaryFloat> Visitor<'de> for FloatVisitor<'_, T> {
  type Value = Result<T, Rejection>;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.expected.describe(f)
  }

  // The narrower integers read through these, which serde forwards them to. `f32` has a method of
  // its own: serde would widen it with `as`, which leaves the bits of a NaN open.
  visit_numbers! {
    visit_i64(i64),
    visit_i128(i128),
    visit_u64(u64),
    visit_u128(u128),
    visit_f32(f32),
    visit_f64(f64),
  }

  // The other forms of a string read through this.
  fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
    Ok(checked_text(text).map_err(Rejection::Text))
  }

  fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
    read_number_token(map, self.expected, |text| {
      Some(checked_text(text).map_err(Rejection::Text))
    })
  }

  reject_inputs! {
    visit_bool(bool),
    visit_char(char),
    visit_bytes(&[u8]),
    visit_borrowed_bytes(&'de [u8]),
  }

  fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_some<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
    Err(self.expected.reject())
  }

  fn visit_newtype_struct<D: Deserializer<'de>>(self, _: D) -> Result<Self::Value, D::Error> {
    Err(self.expected.reject())
  }

  fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }

  fn visit_enum<A: EnumAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
    Err(self.expected.reject())
  }
}

/// Lends a value to the writer of `float_text`, as the `Some` of an `Option` field.
struct TextSome<'a, T>(&'a T);

impl<T: FloatTextCore> Serialize for TextSome<'_, T> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    self.0.write(serializer, Token::new())
  }
}

impl<T: BinaryFloat> FloatTextCore for T {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, _: Token) -> Result<S::Ok, S::Error> {
    serialize_text::<TextLen, _, _>(&format_args!("{self:?}"), serializer)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    _: Token,
  ) -> Result<S::Ok, S::Error> {
    match value {
      Some(value) => serializer.serialize_some(&TextSome(value)),
      None => serializer.serialize_none(),
    }
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, _: Token) -> Result<Self, D::Error> {
    read_str(deserializer, FLOAT_TEXT, checked_text)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    _: Token,
  ) -> Result<Option<Self>, D::Error> {
    read_str_option(deserializer, FLOAT_TEXT, checked_text)
  }
}

/// A float as the integer of its bits, at the width of its format, which `typed` writes and reads.
trait Pattern: Sized {
  /// The width of the format.
  type Bits: BitWidth;

  /// The bits of the float.
  fn pattern(&self) -> Uint<Self::Bits>;

  /// The float whose bits are `pattern`.
  fn of_pattern(pattern: Uint<Self::Bits>) -> Self;
}

impl<E, M, C, R> Pattern for Float<E, M, C, R>
where
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  type Bits = <(E, M, C) as BinaryFormat>::Bits;

  // Neither cast cuts a bit: a float has zeros above its width, and at most 128 bits.
  fn pattern(&self) -> Uint<Self::Bits> {
    Uint::wrapping_cast_from(self.repr.word(Token::new()))
  }

  fn of_pattern(pattern: Uint<Self::Bits>) -> Self {
    let word = <u128 as BoundedCastFrom<_>>::wrapping_cast_from(pattern);
    Self::wrap(R::from_word(word, Token::new()))
  }
}

impl Pattern for f32 {
  type Bits = U32;

  fn pattern(&self) -> Uint<U32> {
    Uint::wrapping_cast_from(f32::to_bits(*self))
  }

  fn of_pattern(pattern: Uint<U32>) -> Self {
    f32::from_bits(BoundedCastFrom::wrapping_cast_from(pattern))
  }
}

impl Pattern for f64 {
  type Bits = U64;

  fn pattern(&self) -> Uint<U64> {
    Uint::wrapping_cast_from(f64::to_bits(*self))
  }

  fn of_pattern(pattern: Uint<U64>) -> Self {
    f64::from_bits(BoundedCastFrom::wrapping_cast_from(pattern))
  }
}

impl<T: Pattern> FloatBitsCore for T {
  #[inline]
  fn write<S: Serializer>(&self, serializer: S, token: Token) -> Result<S::Ok, S::Error> {
    TypedCore::write(&self.pattern(), serializer, token)
  }

  #[inline]
  fn write_option<S: Serializer>(
    value: &Option<Self>,
    serializer: S,
    token: Token,
  ) -> Result<S::Ok, S::Error> {
    TypedCore::write_option(&value.as_ref().map(Pattern::pattern), serializer, token)
  }

  #[inline]
  fn read<'de, D: Deserializer<'de>>(deserializer: D, token: Token) -> Result<Self, D::Error> {
    <Uint<T::Bits> as TypedCore>::read(deserializer, token).map(T::of_pattern)
  }

  #[inline]
  fn read_option<'de, D: Deserializer<'de>>(
    deserializer: D,
    token: Token,
  ) -> Result<Option<Self>, D::Error> {
    let pattern = <Uint<T::Bits> as TypedCore>::read_option(deserializer, token)?;
    Ok(pattern.map(T::of_pattern))
  }
}

/// Implements the public trait of a helper module for every `Float`, `f32` and `f64`.
macro_rules! helper_floats {
  ($trait:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    impl<E, M, C, R> $trait for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    impl $trait for f32 {}

    #[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
    impl $trait for f64 {}
  };
}

helper_floats!(FloatText);
helper_floats!(FloatBits);
