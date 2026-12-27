//! Checks on the numerical value and the canonical spelling, independent of Python.

use core::{fmt, str::FromStr};

use crate::{
  BinaryFloat, FromFloatError, IntegerBytes, ParseBytesError, ParseError, ParseErrorKind,
};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
  Range,
  Negative,
  Inexact,
  NonFinite,
  Scale,
  Nan,
  Infinity,
  Hex,
  HighBits,
  Invalid,
}

// 3322/1000 bounds log2(10) from above. The parser checks the exact decimal limit.
pub(super) const fn integer_bits(integral: u32) -> u32 {
  (integral * 3322).div_ceil(1000)
}

pub(super) fn decimal<T: FromStr<Err = ParseError>>(bytes: &[u8]) -> Result<T, Error> {
  let text = core::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
  text.parse::<T>().map_err(|e| match e.kind() {
    ParseErrorKind::NotFinite => Error::NonFinite,
    ParseErrorKind::OutOfRange => Error::Range,
    ParseErrorKind::Negative => Error::Negative,
    ParseErrorKind::Inexact => Error::Inexact,
    ParseErrorKind::ScaleTooLarge => Error::Scale,
    ParseErrorKind::InvalidSyntax | ParseErrorKind::Empty => Error::Invalid,
  })
}

pub(super) fn hash<T: FromStr<Err = ParseBytesError>>(bytes: &[u8]) -> Result<T, Error> {
  // The ordinary parser also takes an uppercase prefix and digits.
  if bytes.iter().any(u8::is_ascii_uppercase) {
    return Err(Error::Hex);
  }
  let text = core::str::from_utf8(bytes).map_err(|_| Error::Hex)?;
  text.parse::<T>().map_err(|e| match e {
    ParseBytesError::Overflow => Error::HighBits,
    ParseBytesError::Prefix | ParseBytesError::Length | ParseBytesError::InvalidDigit => Error::Hex,
  })
}

// The top byte of a signed integer is sign-extended, even at a partial byte width.
pub(super) fn native<N: IntegerBytes>(value: &impl IntegerBytes) -> Result<N, Error> {
  let mut buf = [0; 16];
  let n = value
    .checked_copy_le_bytes_to(&mut buf)
    .ok_or(Error::Range)?;
  N::checked_from_le_slice(&buf[..n]).ok_or(Error::Range)
}

pub(super) fn read_number<T: BinaryFloat>(number: f64) -> Result<T, Error> {
  if number.is_nan() {
    return Err(Error::Nan);
  }
  let value = T::exact_from(number).map_err(|e| match e {
    FromFloatError::Nan => Error::Nan,
    FromFloatError::Infinite => Error::Infinity,
    FromFloatError::PosOverflow | FromFloatError::NegOverflow => Error::Range,
    FromFloatError::Inexact => Error::Inexact,
  })?;
  if value.to_f64().to_bits() != number.to_bits() {
    return Err(Error::Inexact);
  }
  Ok(value)
}

pub(super) fn write_number(value: &impl BinaryFloat) -> Result<f64, Error> {
  if value.is_nan() {
    return Err(Error::Nan);
  }
  Ok(value.to_f64())
}

struct Output<'a> {
  dst: &'a mut [u8],
  used: usize,
}

impl fmt::Write for Output<'_> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let end = self.used.checked_add(s.len()).ok_or(fmt::Error)?;
    let dst = self.dst.get_mut(self.used..end).ok_or(fmt::Error)?;
    dst.copy_from_slice(s.as_bytes());
    self.used = end;
    Ok(())
  }
}

pub(super) fn format<'a>(dst: &'a mut [u8], value: &impl fmt::Display) -> Result<&'a [u8], Error> {
  let mut out = Output { dst, used: 0 };
  fmt::write(&mut out, format_args!("{value}")).map_err(|_| Error::Invalid)?;
  Ok(&out.dst[..out.used])
}
