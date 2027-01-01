//! Checks and representations shared by the JavaScript readers and writers.

use core::{fmt::LowerHex, str::FromStr};

use super::{
  MAX_BITS, WasmError,
  buffer::{render, scratch},
};
use crate::{
  BinaryFloat, DynamicDecimalError, FixedDecimal, Float, FloatLayout, FloatRepr, FromFloatError,
  IntegerBytes, ParseBytesError, ParseError, ParseErrorKind, Scaled, TryFromSliceError,
  VariableScale,
  bytes::repr::{decode_hex_nibble, sets_unused_bits},
  layout::Token,
};

pub(super) const fn width(bits: u32) -> Result<(), WasmError> {
  if bits > MAX_BITS {
    Err(WasmError::Width)
  } else {
    Ok(())
  }
}

pub(super) fn dynamic_decimal<T: VariableScale>(text: &str) -> Result<T, WasmError> {
  T::parse(text).map_err(|e| match e {
    DynamicDecimalError::NotFinite => WasmError::NonFinite,
    DynamicDecimalError::OutOfRange => WasmError::OutOfRange,
    DynamicDecimalError::Negative => WasmError::Negative,
    DynamicDecimalError::Inexact => WasmError::Inexact,
    DynamicDecimalError::ScaleOutOfRange => WasmError::ScaleTooLarge,
    DynamicDecimalError::LimitExceeded => WasmError::TooLong,
    _ => WasmError::InvalidDecimal,
  })
}

// A JS length can be larger than a wasm32 usize. A comparison after narrowing could
// accept a prefix and silently discard the rest.
pub(super) const fn bounded_len(n: f64, cap: u32, exact: bool) -> Result<usize, WasmError> {
  if exact && n != cap as f64 {
    return Err(WasmError::Length);
  }
  if n > cap as f64 {
    return Err(WasmError::TooLong);
  }
  let len = n as u32;
  if len as f64 != n {
    return Err(WasmError::Conversion);
  }
  Ok(len as usize)
}

/// Checks the entire UTF-16 spelling before passing ASCII to the parser. A non-ASCII
/// character can precede a broken pair, which takes precedence.
pub(super) fn text<T>(
  n: f64,
  cap: u32,
  exact: bool,
  mut unit: impl FnMut(u32) -> Result<u16, WasmError>,
  parse: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  let len = bounded_len(n, cap, exact)?;
  scratch(len, |dst| {
    let mut high = false;
    let mut non_ascii = false;
    for (i, byte) in dst.iter_mut().enumerate() {
      let c = unit(i as u32)?;
      if high {
        if !(0xdc00..=0xdfff).contains(&c) {
          return Err(WasmError::InvalidUtf16);
        }
        high = false;
      } else {
        match c {
          0..=127 => *byte = c as u8,
          0xd800..=0xdbff => {
            high = true;
            non_ascii = true;
          }
          0xdc00..=0xdfff => return Err(WasmError::InvalidUtf16),
          _ => non_ascii = true,
        }
      }
    }
    if high {
      return Err(WasmError::InvalidUtf16);
    }
    if non_ascii {
      return Err(WasmError::NonAscii);
    }
    parse(core::str::from_utf8(dst).map_err(|_| WasmError::Conversion)?)
  })
}

/// The input pattern already has its sign extended to a whole number of bytes.
/// Pack from the right so an odd leading digit occupies the low half of its byte.
pub(super) fn integer<T: IntegerBytes>(
  mut len: u32,
  mut digit: impl FnMut(u32) -> Result<u8, WasmError>,
) -> Result<T, WasmError> {
  if len == 0 || len as u64 > 2 * T::BYTES as u64 {
    return Err(WasmError::Conversion);
  }
  scratch(T::BYTES, |dst| {
    for out in dst.iter_mut().rev() {
      for shift in [0, 4] {
        if len == 0 {
          break;
        }
        len -= 1;
        let nibble = decode_hex_nibble(digit(len)?).ok_or(WasmError::Conversion)?;
        *out |= nibble << shift;
      }
    }
    T::checked_from_be_slice(dst).ok_or(WasmError::OutOfRange)
  })
}

/// `LowerHex` of a signed karat integer writes its width's two's complement.
pub(super) fn pattern<T: LowerHex, U>(
  value: &T,
  bits: u32,
  finish: impl FnOnce(&str) -> Result<U, WasmError>,
) -> Result<U, WasmError> {
  width(bits)?;
  render(
    2 + bits.div_ceil(4).max(1) as usize,
    format_args!("0x{value:x}"),
    finish,
  )
}

// The grammar permits redundant digits and separators. Bound their total cost by the
// type's longest output plus a seven-character exponent, such as e-65535.
pub(super) const fn decimal_limit(integral: u32, places: u32) -> u32 {
  let whole = if integral == 0 { 1 } else { integral };
  whole + places + 9
}

pub(super) fn decimal<T: FromStr<Err = ParseError>>(s: &str) -> Result<T, WasmError> {
  s.parse::<T>().map_err(|e| match e.kind() {
    ParseErrorKind::Empty | ParseErrorKind::InvalidSyntax => WasmError::InvalidDecimal,
    ParseErrorKind::NotFinite => WasmError::NonFinite,
    ParseErrorKind::Negative => WasmError::Negative,
    ParseErrorKind::OutOfRange => WasmError::OutOfRange,
    ParseErrorKind::Inexact => WasmError::Inexact,
    ParseErrorKind::ScaleTooLarge => WasmError::ScaleTooLarge,
  })
}

pub(super) fn scaled<D: FixedDecimal, T>(
  x: &Scaled<D>,
  finish: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  let places = D::FRACTION.max(u32::from(x.scale()));
  let cap = D::INTEGRAL.max(1) + places + 2;
  render(cap as usize, format_args!("{x}"), finish)
}

pub(super) fn hash<T: FromStr<Err = ParseBytesError>>(s: &str) -> Result<T, WasmError> {
  s.parse::<T>().map_err(|e| match e {
    ParseBytesError::Overflow => WasmError::HighBits,
    ParseBytesError::Length => WasmError::Length,
    ParseBytesError::Prefix | ParseBytesError::InvalidDigit => WasmError::InvalidHex,
  })
}

#[cfg(feature = "eip55")]
pub(super) const fn address_error(error: crate::ParseEip55Error) -> WasmError {
  use crate::ParseEip55Error;
  match error {
    ParseEip55Error::Checksum => WasmError::Checksum,
    ParseEip55Error::Length => WasmError::Length,
    ParseEip55Error::Prefix | ParseEip55Error::InvalidDigit => WasmError::InvalidHex,
  }
}

pub(super) const fn slice_error(error: TryFromSliceError) -> WasmError {
  match error {
    TryFromSliceError::Length => WasmError::Length,
    TryFromSliceError::Overflow => WasmError::HighBits,
  }
}

pub(super) const fn check_bytes(bytes: &[u8], bits: u32) -> Result<(), WasmError> {
  if bytes.len() != bits.div_ceil(8) as usize {
    return Err(WasmError::Length);
  }
  if sets_unused_bits(bytes, bits) {
    return Err(WasmError::HighBits);
  }
  Ok(())
}

pub(super) fn read_number<T: BinaryFloat>(n: f64) -> Result<T, WasmError> {
  // Even an exact numerical conversion can quiet a signaling NaN.
  if n.is_nan() {
    return Err(WasmError::Nan);
  }
  let x = T::exact_from(n).map_err(|err| match err {
    FromFloatError::Nan => WasmError::Nan,
    FromFloatError::Infinite => WasmError::Infinity,
    FromFloatError::PosOverflow | FromFloatError::NegOverflow => WasmError::OutOfRange,
    FromFloatError::Inexact => WasmError::Inexact,
  })?;
  if x.to_f64().to_bits() != n.to_bits() {
    return Err(WasmError::Inexact);
  }
  Ok(x)
}

pub(super) fn write_number<T: BinaryFloat>(value: &T) -> Result<f64, WasmError> {
  if value.is_nan() {
    Err(WasmError::Nan)
  } else {
    Ok(value.to_f64())
  }
}

pub(super) fn read_float<X, M, C, R>(src: &[u8]) -> Result<Float<X, M, C, R>, WasmError>
where
  (X, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  check_bytes(src, <Float<X, M, C, R> as BinaryFloat>::BITS)?;
  let mut raw = [0u8; 16];
  let start = raw.len().checked_sub(src.len()).ok_or(WasmError::Width)?;
  raw[start..].copy_from_slice(src);
  Ok(Float::wrap(R::from_word(
    u128::from_be_bytes(raw),
    Token::new(),
  )))
}

pub(super) fn write_float<X, M, C, R, T>(
  value: &Float<X, M, C, R>,
  finish: impl FnOnce(&[u8]) -> T,
) -> T
where
  (X, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  // The sealed formats have at most 128 bits, including x87's explicit integer bit.
  let n = <Float<X, M, C, R> as BinaryFloat>::BITS.div_ceil(8) as usize;
  let raw = value.repr.word(Token::new()).to_be_bytes();
  finish(&raw[16 - n..])
}
