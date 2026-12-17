//! WebAssembly and JavaScript interoperability via `wasm-bindgen` and `js-sys`.
//!
//! This module provides lossless conversions between karat's types and JavaScript values without
//! ever coercing through IEEE-754 `Number`:
//!
//! - **Strict UTF-16 validation:** [`validate_utf16`], [`decode_utf16_strict`], and
//!   [`js_string_to_string`] scan UTF-16 code units and reject unpaired surrogates
//!   (`0xD800..=0xDFFF`) with [`InvalidUtf16`] / [`WasmError`] (convertible to `JsError` and
//!   `JsValue`) instead of silently substituting `U+FFFD`.
//! - **`Decimal`, `Scaled`, and `Rounded` <-> `js_sys::JsString`:** exact decimal text on write
//!   (preserving trailing zeros on [`Scaled`]) and strict UTF-16 validation plus exact parsing on
//!   read across all inline and heap storages.
//! - **`Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` <-> `js_sys::BigInt`:** exact
//!   arbitrary-precision integer conversion across all widths (including 0 to 65536 bits and wider
//!   explicit storages), with fast ABI paths up to 128 bits and radix-16 conversion above.
//! - **`FixedBytes` and `FixedBits` <-> `js_sys::Uint8Array`:** exact `BYTES` big-endian wire
//!   bytes, avoiding intermediate Rust heap allocation for byte-slice storages and widths up to
//!   4096 bits, and validating exact length and zero unused high bits on read.
//! - **`FixedHash` <-> `js_sys::JsString` + `Uint8Array` helpers:** `"0x..."` fixed-width
//!   lowercase hex (`"0x"` at zero bits) via `From`/`TryFrom`, plus inherent
//!   [`FixedHash::to_uint8_array`] and [`FixedHash::try_from_uint8_array`] methods.
//! - **`Wrapping` and `Saturating`:** transparent delegation to their inner types.
//!
//! # Examples
//!
//! Pure-Rust UTF-16 validation runs on both native and WebAssembly targets:
//!
//! ```
//! use karat::wasm::{InvalidUtf16, decode_utf16_strict, validate_utf16};
//!
//! // "12.5" in UTF-16: 4 ASCII code units -> 4 UTF-8 bytes.
//! assert_eq!(validate_utf16(&[0x0031, 0x0032, 0x002E, 0x0035]), Ok(4));
//! assert_eq!(decode_utf16_strict(&[0x0031, 0x0032, 0x002E, 0x0035]), Ok(String::from("12.5")));
//!
//! // An isolated high surrogate is rejected with its exact code-unit index.
//! assert_eq!(validate_utf16(&[0x0031, 0xD800]), Err(InvalidUtf16::new(1, 0xD800)));
//! ```
//!
//! Converting between karat types and JavaScript values on WebAssembly targets:
//!
//! ```
//! use js_sys::{BigInt, JsString, Uint8Array};
//! use karat::{
//!   Decimal, H160, WasmError, b256,
//!   typenum::{U8, U10},
//!   u256,
//! };
//!
//! fn decimal_roundtrip(input: &JsString) -> Result<JsString, WasmError> {
//!   let value = Decimal::<U10, U8>::try_from(input)?;
//!   Ok(JsString::from(&value))
//! }
//!
//! fn uint_roundtrip(input: &BigInt) -> Result<BigInt, WasmError> {
//!   let value = u256::try_from(input)?;
//!   Ok(BigInt::from(&value))
//! }
//!
//! fn bytes_roundtrip(input: &Uint8Array) -> Result<Uint8Array, WasmError> {
//!   let value = b256::try_from(input)?;
//!   Ok(Uint8Array::from(&value))
//! }
//!
//! fn hash_roundtrip(input: &JsString) -> Result<Uint8Array, WasmError> {
//!   let hash = H160::try_from(input)?;
//!   Ok(hash.to_uint8_array())
//! }
//! # let _ = (decimal_roundtrip, uint_roundtrip, bytes_roundtrip, hash_roundtrip);
//! ```

// `wasm-bindgen` and `js-sys` link `alloc` in every build regardless of whether karat's `alloc`
// or `std` feature is enabled.
extern crate alloc;

use self::alloc::{format, string::String, vec};
use core::{
  fmt::{self, Write as _},
  num::IntErrorKind,
};

use js_sys::{BigInt, JsString, Uint8Array};
use wasm_bindgen::{JsCast, JsError, JsValue};

use crate::{
  BytesRepr, Decimal, FitsBits, FitsBytes, FixedBits, FixedBytes, FixedHash, Int, IntRepr, Layout,
  NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, ParseBytesError, ParseError,
  ParseErrorKind, Rounded, Saturating, Scaled, Storage, TryFromSliceError, Uint, UintRepr,
  Wrapping,
  bytes::repr::BytesCore,
  decimal::parse_exact_generic,
  integer::{Parts, byte_count},
  layout::Token,
  width::{IntCore, UintCore},
};

#[cfg(test)]
mod tests;

/// An unpaired UTF-16 surrogate code unit encountered while validating a UTF-16 code-unit slice or
/// JavaScript `JsString`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidUtf16 {
  index: usize,
  code_unit: u16,
}

impl InvalidUtf16 {
  /// Creates an error recording an unpaired UTF-16 surrogate `code_unit` at UTF-16 code-unit
  /// `index`.
  #[must_use]
  #[inline]
  pub const fn new(index: usize, code_unit: u16) -> Self {
    Self { index, code_unit }
  }

  /// Returns the zero-based UTF-16 code-unit index of the unpaired surrogate.
  #[must_use]
  #[inline]
  pub const fn index(&self) -> usize {
    self.index
  }

  /// Returns the unpaired UTF-16 surrogate code unit (`0xD800..=0xDFFF`).
  #[must_use]
  #[inline]
  pub const fn code_unit(&self) -> u16 {
    self.code_unit
  }
}

impl fmt::Display for InvalidUtf16 {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "strings must not contain isolated UTF-16 surrogates: unpaired surrogate 0x{:04X} at UTF-16 \
       code unit index {}",
      self.code_unit, self.index
    )
  }
}

impl core::error::Error for InvalidUtf16 {}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl From<InvalidUtf16> for JsValue {
  #[inline]
  fn from(error: InvalidUtf16) -> Self {
    JsError::from(error).into()
  }
}

/// Error returned when converting a JavaScript value (`JsString`, `BigInt`, or `Uint8Array`) into
/// a karat type.
///
/// Implements [`core::error::Error`], so `wasm_bindgen::JsError::from(err)` and
/// `wasm_bindgen::JsValue::from(err)` convert it cleanly into a JavaScript `Error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::IsVariant)]
#[non_exhaustive]
pub enum WasmError {
  /// The JavaScript value was not a string.
  InvalidJsString,
  /// The JavaScript value was not a `BigInt`.
  #[is_variant(ignore)]
  InvalidBigInt,
  /// The JavaScript value was not a `Uint8Array`.
  #[is_variant(ignore)]
  InvalidUint8Array,
  /// The JavaScript string contained an isolated UTF-16 surrogate code unit.
  #[is_variant(ignore)]
  InvalidUtf16(InvalidUtf16),
  /// Parsing a [`Decimal`] or [`Scaled`] from a validated JavaScript string failed.
  ParseDecimal(ParseError),
  /// Parsing a [`FixedHash`] from a validated JavaScript hexadecimal string failed.
  ParseBytes(ParseBytesError),
  /// Converting a `Uint8Array` into [`FixedBytes`] or [`FixedBits`] failed due to a length
  /// mismatch or non-zero unused high bits.
  Slice(TryFromSliceError),
  /// A negative `BigInt` cannot be converted into an unsigned integer type.
  Negative,
  /// A `BigInt` value lies outside the representable range of the target integer width.
  Overflow,
  /// Zero (`0n`) cannot be converted into a [`NonZeroUint`] or [`NonZeroInt`].
  Zero,
}

impl WasmError {
  /// Returns `true` if the JavaScript value was not a `BigInt`.
  #[must_use]
  #[inline]
  pub const fn is_invalid_bigint(&self) -> bool {
    matches!(self, Self::InvalidBigInt)
  }

  /// Returns `true` if the JavaScript value was not a `Uint8Array`.
  #[must_use]
  #[inline]
  pub const fn is_invalid_uint8_array(&self) -> bool {
    matches!(self, Self::InvalidUint8Array)
  }

  /// Returns `true` if the JavaScript string contained an unpaired UTF-16 surrogate.
  #[must_use]
  #[inline]
  pub const fn is_invalid_utf16(&self) -> bool {
    matches!(self, Self::InvalidUtf16(_))
  }

  /// Returns the underlying [`InvalidUtf16`] error when conversion failed on an isolated
  /// surrogate.
  #[must_use]
  #[inline]
  pub const fn invalid_utf16(&self) -> Option<InvalidUtf16> {
    match self {
      Self::InvalidUtf16(error) => Some(*error),
      _ => None,
    }
  }

  /// Returns the underlying [`ParseError`] when decimal parsing failed.
  #[must_use]
  #[inline]
  pub const fn parse_decimal_error(&self) -> Option<ParseError> {
    match self {
      Self::ParseDecimal(error) => Some(*error),
      _ => None,
    }
  }

  /// Returns the underlying [`ParseBytesError`] when hexadecimal hash parsing failed.
  #[must_use]
  #[inline]
  pub const fn parse_bytes_error(&self) -> Option<ParseBytesError> {
    match self {
      Self::ParseBytes(error) => Some(*error),
      _ => None,
    }
  }

  /// Returns the underlying [`TryFromSliceError`] when byte-array validation failed.
  #[must_use]
  #[inline]
  pub const fn slice_error(&self) -> Option<TryFromSliceError> {
    match self {
      Self::Slice(error) => Some(*error),
      _ => None,
    }
  }
}

impl fmt::Display for WasmError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::InvalidJsString => f.write_str("expected a JavaScript string"),
      Self::InvalidBigInt => f.write_str("expected a JavaScript BigInt"),
      Self::InvalidUint8Array => f.write_str("expected a JavaScript Uint8Array"),
      Self::InvalidUtf16(error) => fmt::Display::fmt(error, f),
      Self::ParseDecimal(error) => fmt::Display::fmt(error, f),
      Self::ParseBytes(error) => fmt::Display::fmt(error, f),
      Self::Slice(error) => fmt::Display::fmt(error, f),
      Self::Negative => f.write_str("negative BigInt cannot be converted to an unsigned integer"),
      Self::Overflow => f.write_str("BigInt value is out of range for the target integer width"),
      Self::Zero => f.write_str("zero BigInt cannot be converted to a non-zero integer"),
    }
  }
}

impl core::error::Error for WasmError {
  fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
    match self {
      Self::InvalidUtf16(error) => Some(error),
      Self::ParseDecimal(error) => Some(error),
      Self::ParseBytes(error) => Some(error),
      Self::Slice(error) => Some(error),
      Self::InvalidJsString
      | Self::InvalidBigInt
      | Self::InvalidUint8Array
      | Self::Negative
      | Self::Overflow
      | Self::Zero => None,
    }
  }
}

impl From<InvalidUtf16> for WasmError {
  #[inline]
  fn from(error: InvalidUtf16) -> Self {
    Self::InvalidUtf16(error)
  }
}

impl From<ParseError> for WasmError {
  #[inline]
  fn from(error: ParseError) -> Self {
    Self::ParseDecimal(error)
  }
}

impl From<ParseBytesError> for WasmError {
  #[inline]
  fn from(error: ParseBytesError) -> Self {
    Self::ParseBytes(error)
  }
}

impl From<TryFromSliceError> for WasmError {
  #[inline]
  fn from(error: TryFromSliceError) -> Self {
    Self::Slice(error)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl From<WasmError> for JsValue {
  #[inline]
  fn from(error: WasmError) -> Self {
    JsError::from(error).into()
  }
}

// ============================================================================
// Pure-Rust UTF-16 validation and strict decoding
// ============================================================================

#[inline]
fn validate_utf16_units(
  len: usize,
  mut code_unit: impl FnMut(usize) -> u16,
) -> Result<usize, InvalidUtf16> {
  let mut index = 0usize;
  let mut utf8_len = 0usize;

  while index < len {
    let unit = code_unit(index);
    match unit {
      0x0000..=0x007F => {
        utf8_len = utf8_len.saturating_add(1);
        index += 1;
      }
      0x0080..=0x07FF => {
        utf8_len = utf8_len.saturating_add(2);
        index += 1;
      }
      0xD800..=0xDBFF => {
        if index + 1 >= len {
          return Err(InvalidUtf16::new(index, unit));
        }
        let low = code_unit(index + 1);
        if !(0xDC00..=0xDFFF).contains(&low) {
          return Err(InvalidUtf16::new(index, unit));
        }
        utf8_len = utf8_len.saturating_add(4);
        index += 2;
      }
      0xDC00..=0xDFFF => {
        return Err(InvalidUtf16::new(index, unit));
      }
      0x0800..=0xD7FF | 0xE000..=0xFFFF => {
        utf8_len = utf8_len.saturating_add(3);
        index += 1;
      }
    }
  }

  Ok(utf8_len)
}

#[inline]
fn decode_validated_utf16_units(
  len: usize,
  mut code_unit: impl FnMut(usize) -> u16,
  mut on_char: impl FnMut(char),
) {
  let mut index = 0usize;
  while index < len {
    let unit = code_unit(index);
    if (0xD800..=0xDBFF).contains(&unit) {
      let low = code_unit(index + 1);
      let scalar = 0x1_0000 + (((u32::from(unit) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
      let ch = char::from_u32(scalar).expect("validated UTF-16 surrogate pair is a valid scalar");
      on_char(ch);
      index += 2;
    } else {
      let ch =
        char::from_u32(u32::from(unit)).expect("validated UTF-16 BMP unit is a valid scalar");
      on_char(ch);
      index += 1;
    }
  }
}

/// Validates a UTF-16 code-unit slice, rejecting any unpaired high or low surrogate and returning
/// the exact UTF-8 byte length (saturating at `usize::MAX`).
///
/// # Errors
///
/// Returns [`InvalidUtf16`] carrying the zero-based code-unit index and raw surrogate value of the
/// first unpaired surrogate.
#[inline]
pub fn validate_utf16(units: &[u16]) -> Result<usize, InvalidUtf16> {
  validate_utf16_units(units.len(), |index| units[index])
}

/// Decodes a UTF-16 code-unit slice into a Rust `String`, rejecting any unpaired surrogate instead
/// of replacing it with `U+FFFD`.
///
/// # Errors
///
/// Returns [`InvalidUtf16`] carrying the zero-based code-unit index and raw surrogate value of the
/// first unpaired surrogate.
pub fn decode_utf16_strict(units: &[u16]) -> Result<String, InvalidUtf16> {
  let utf8_len = validate_utf16(units)?;
  if utf8_len == 0 {
    return Ok(String::new());
  }
  let mut out = String::with_capacity(utf8_len);
  decode_validated_utf16_units(units.len(), |index| units[index], |ch| out.push(ch));
  debug_assert_eq!(out.len(), utf8_len);
  Ok(out)
}

/// Converts a well-formed JavaScript `JsString` into an owned Rust `String` without `U+FFFD`
/// replacement.
///
/// JavaScript strings permit isolated UTF-16 surrogates, which `JsValue::as_string` and
/// `String::from(&JsString)` silently replace with `U+FFFD`. This function scans all code units
/// first and rejects any unpaired surrogate.
///
/// # Errors
///
/// Returns [`WasmError::InvalidJsString`] if `value` is not a JavaScript string, or
/// [`WasmError::InvalidUtf16`] if `value` contains an unpaired UTF-16 surrogate.
pub fn js_string_to_string(value: &JsString) -> Result<String, WasmError> {
  if !JsValue::as_ref(value).is_string() {
    return Err(WasmError::InvalidJsString);
  }
  let len = value.length() as usize;
  let code_unit = |index: usize| value.char_code_at(index as u32) as u16;
  let utf8_len = validate_utf16_units(len, code_unit)?;
  if utf8_len == 0 {
    return Ok(String::new());
  }
  if let Some(text) = JsValue::as_ref(value).as_string() {
    debug_assert_eq!(text.len(), utf8_len);
    return Ok(text);
  }
  let mut out = String::with_capacity(utf8_len);
  decode_validated_utf16_units(len, code_unit, |ch| out.push(ch));
  debug_assert_eq!(out.len(), utf8_len);
  Ok(out)
}

// ============================================================================
// Internal stack formatting & validated string / BigInt / byte helpers
// ============================================================================

/// Fixed-capacity UTF-8 stack buffer avoiding intermediate heap allocations on common widths.
struct StackStr<const N: usize> {
  buf: [u8; N],
  len: usize,
}

impl<const N: usize> StackStr<N> {
  #[inline]
  const fn new() -> Self {
    Self {
      buf: [0u8; N],
      len: 0,
    }
  }

  #[inline]
  fn as_str(&self) -> &str {
    core::str::from_utf8(&self.buf[..self.len]).expect("formatted output is valid UTF-8")
  }
}

impl<const N: usize> fmt::Write for StackStr<N> {
  #[inline]
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let bytes = s.as_bytes();
    let end = self.len.checked_add(bytes.len()).ok_or(fmt::Error)?;
    if end > N {
      return Err(fmt::Error);
    }
    self.buf[self.len..end].copy_from_slice(bytes);
    self.len = end;
    Ok(())
  }
}

/// Validates a `JsString` against isolated UTF-16 surrogates and passes the resulting `&str` to
/// `parse`, avoiding any Rust heap allocation for ASCII strings up to 520 bytes.
fn with_validated_js_string<T>(
  value: &JsString,
  parse: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  if !JsValue::as_ref(value).is_string() {
    return Err(WasmError::InvalidJsString);
  }
  let len = value.length() as usize;
  if len == 0 {
    return parse("");
  }
  if len <= 520 {
    let mut ascii_buf = [0u8; 520];
    let mut ascii_only = true;
    let mut index = 0usize;
    let mut utf8_len = 0usize;
    while index < len {
      let unit = value.char_code_at(index as u32) as u16;
      match unit {
        0x0000..=0x007F => {
          ascii_buf[index] = unit as u8;
          utf8_len += 1;
          index += 1;
        }
        0x0080..=0x07FF => {
          ascii_only = false;
          utf8_len += 2;
          index += 1;
        }
        0xD800..=0xDBFF => {
          if index + 1 >= len {
            return Err(WasmError::InvalidUtf16(InvalidUtf16::new(index, unit)));
          }
          let low = value.char_code_at((index + 1) as u32) as u16;
          if !(0xDC00..=0xDFFF).contains(&low) {
            return Err(WasmError::InvalidUtf16(InvalidUtf16::new(index, unit)));
          }
          ascii_only = false;
          utf8_len += 4;
          index += 2;
        }
        0xDC00..=0xDFFF => {
          return Err(WasmError::InvalidUtf16(InvalidUtf16::new(index, unit)));
        }
        0x0800..=0xD7FF | 0xE000..=0xFFFF => {
          ascii_only = false;
          utf8_len += 3;
          index += 1;
        }
      }
    }
    if ascii_only {
      let text =
        core::str::from_utf8(&ascii_buf[..len]).expect("validated ASCII bytes are valid UTF-8");
      return parse(text);
    }
    if let Some(text) = JsValue::as_ref(value).as_string() {
      debug_assert_eq!(text.len(), utf8_len);
      return parse(&text);
    }
    let mut out = String::with_capacity(utf8_len);
    decode_validated_utf16_units(
      len,
      |i| value.char_code_at(i as u32) as u16,
      |ch| out.push(ch),
    );
    return parse(&out);
  }
  let text = js_string_to_string(value)?;
  parse(&text)
}

/// Formats an unsigned integer magnitude in `"0x..."` lowercase hexadecimal without leading zeros
/// (`"0x0"` for zero) for `BigInt("0x...")` construction.
fn format_uint_core_hex_into<U: UintCore, W: fmt::Write>(
  value: &U,
  bits: u32,
  out: &mut W,
) -> fmt::Result {
  let Some(highest) = value.highest_one_bits(bits, Token::new()) else {
    return out.write_str("0x0");
  };
  let top_word = (highest / 64) as usize;
  write!(out, "0x{:x}", value.word(top_word, Token::new()))?;
  let mut idx = top_word;
  while idx > 0 {
    idx -= 1;
    write!(out, "{:016x}", value.word(idx, Token::new()))?;
  }
  Ok(())
}

/// Converts an unsigned magnitude into a JavaScript `BigInt`, using native 64/128-bit ABI paths
/// whenever the value fits and `"0x..."` hex parsing above 128 bits.
fn uint_core_to_bigint<U: UintCore>(value: &U, bits: u32) -> BigInt {
  let Some(highest) = value.highest_one_bits(bits, Token::new()) else {
    return BigInt::from(0u64);
  };
  if highest < 64 {
    return BigInt::from(value.word(0, Token::new()));
  }
  if highest < 128 {
    let lo = u128::from(value.word(0, Token::new()));
    let hi = u128::from(value.word(1, Token::new()));
    return BigInt::from(lo | (hi << 64));
  }
  if highest < 1024 {
    let mut buf = StackStr::<264>::new();
    format_uint_core_hex_into(value, bits, &mut buf)
      .expect("1024-bit hex fits in 264-byte stack buffer");
    return JsValue::bigint_from_str(buf.as_str()).unchecked_into();
  }
  let hex_digits = (highest as usize / 4) + 1;
  let mut out = String::with_capacity(2 + hex_digits);
  format_uint_core_hex_into(value, bits, &mut out).expect("writing to String is infallible");
  JsValue::bigint_from_str(out.as_str()).unchecked_into()
}

/// Converts a signed integer into a JavaScript `BigInt`, using native 64/128-bit ABI paths
/// whenever the value fits and negating the `"0x..."` magnitude `BigInt` for wide negative values.
fn int_to_bigint<B: FitsBits<R>, R: IntRepr>(value: &Int<B, R>) -> BigInt {
  let bits = B::U32;
  if bits == 0 {
    return BigInt::from(0i64);
  }
  let inline = value.repr.inline(Token::new());
  if bits <= 64 {
    return BigInt::from(inline.word(0, Token::new()) as i64);
  }
  if bits <= 128 {
    let lo = u128::from(inline.word(0, Token::new()));
    let hi = u128::from(inline.word(1, Token::new()));
    return BigInt::from((lo | (hi << 64)) as i128);
  }
  let negative = inline.is_negative(Token::new());
  let mag = inline.unsigned_abs(Token::new());
  let Some(highest) = mag.highest_one_bits(bits, Token::new()) else {
    return BigInt::from(0i64);
  };
  if highest < 63 {
    let w0 = mag.word(0, Token::new());
    let signed = if negative {
      w0.wrapping_neg() as i64
    } else {
      w0 as i64
    };
    return BigInt::from(signed);
  }
  if highest < 127 {
    let lo = u128::from(mag.word(0, Token::new()));
    let hi = u128::from(mag.word(1, Token::new()));
    let combined = lo | (hi << 64);
    let signed = if negative {
      combined.wrapping_neg() as i128
    } else {
      combined as i128
    };
    return BigInt::from(signed);
  }
  let bi = uint_core_to_bigint(&mag, bits);
  if negative { -bi } else { bi }
}

fn uint_from_u64<B: FitsBits<R>, R: UintRepr>(
  value: u64,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  if value == 0 {
    if reject_zero {
      return Err(WasmError::Zero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 || (bits < 64 && value >= (1u64 << bits)) {
    return Err(WasmError::Overflow);
  }
  let inline =
    <R::Inline as UintCore>::from_words(|i| if i == 0 { value } else { 0 }, bits, Token::new());
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

fn uint_from_u128<B: FitsBits<R>, R: UintRepr>(
  value: u128,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  if value == 0 {
    if reject_zero {
      return Err(WasmError::Zero);
    }
    return Ok(Uint::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 || (bits < 128 && value >= (1u128 << bits)) {
    return Err(WasmError::Overflow);
  }
  let lo = value as u64;
  let hi = (value >> 64) as u64;
  let inline = <R::Inline as UintCore>::from_words(
    |i| match i {
      0 => lo,
      1 => hi,
      _ => 0,
    },
    bits,
    Token::new(),
  );
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

fn int_from_i64<B: FitsBits<R>, R: IntRepr>(
  value: i64,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  if value == 0 {
    if reject_zero {
      return Err(WasmError::Zero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    return Err(WasmError::Overflow);
  }
  if bits < 64 {
    let min = -(1i64 << (bits - 1));
    let max = (1i64 << (bits - 1)) - 1;
    if !(min..=max).contains(&value) {
      return Err(WasmError::Overflow);
    }
  }
  let low = value as u64;
  let sign_ext = if value < 0 { u64::MAX } else { 0 };
  let inline =
    <R::Inline as IntCore>::from_words(|i| if i == 0 { low } else { sign_ext }, bits, Token::new());
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

fn int_from_i128<B: FitsBits<R>, R: IntRepr>(
  value: i128,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  if value == 0 {
    if reject_zero {
      return Err(WasmError::Zero);
    }
    return Ok(Int::wrap(R::zero(Token::new())));
  }
  let bits = B::U32;
  if bits == 0 {
    return Err(WasmError::Overflow);
  }
  if bits < 128 {
    let min = -(1i128 << (bits - 1));
    let max = (1i128 << (bits - 1)) - 1;
    if !(min..=max).contains(&value) {
      return Err(WasmError::Overflow);
    }
  }
  let lo = value as u64;
  let hi = (value >> 64) as u64;
  let sign_ext = if value < 0 { u64::MAX } else { 0 };
  let inline = <R::Inline as IntCore>::from_words(
    |i| match i {
      0 => lo,
      1 => hi,
      _ => sign_ext,
    },
    bits,
    Token::new(),
  );
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

/// Parses radix-16 `BigInt::toString(16)` text into `Uint<B, R>` with exact width and non-zero
/// checks and zero heap allocation on error.
fn parse_bigint_hex_uint<B: FitsBits<R>, R: UintRepr>(
  hex: &str,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  if hex.is_empty() || hex.starts_with('+') {
    return Err(WasmError::InvalidBigInt);
  }
  if let Some(rest) = hex.strip_prefix('-') {
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_hexdigit()) {
      return Err(WasmError::InvalidBigInt);
    }
    if rest.bytes().all(|b| b == b'0') {
      if reject_zero {
        return Err(WasmError::Zero);
      }
      return Ok(Uint::wrap(R::zero(Token::new())));
    }
    return Err(WasmError::Negative);
  }
  let inline =
    <R::Inline as UintCore>::from_str_radix_bits(hex.as_bytes(), 16, B::U32, Token::new())
      .map_err(|err| match err.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => WasmError::Overflow,
        _ => WasmError::InvalidBigInt,
      })?;
  if reject_zero && inline.is_zero(Token::new()) {
    return Err(WasmError::Zero);
  }
  Ok(Uint::wrap(R::from_inline(inline, Token::new())))
}

/// Parses radix-16 `BigInt::toString(16)` text into `Int<B, R>` with exact width and non-zero
/// checks and zero heap allocation on error.
fn parse_bigint_hex_int<B: FitsBits<R>, R: IntRepr>(
  hex: &str,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  if hex.is_empty() || hex.starts_with('+') {
    return Err(WasmError::InvalidBigInt);
  }
  let inline =
    <R::Inline as IntCore>::from_str_radix_bits(hex.as_bytes(), 16, B::U32, Token::new()).map_err(
      |err| match err.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => WasmError::Overflow,
        _ => WasmError::InvalidBigInt,
      },
    )?;
  if reject_zero && inline.is_zero(Token::new()) {
    return Err(WasmError::Zero);
  }
  Ok(Int::wrap(R::from_inline(inline, Token::new())))
}

fn bigint_wide_to_uint<B: FitsBits<R>, R: UintRepr>(
  value: &BigInt,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  let hex_js = value.to_string(16).map_err(|_| WasmError::InvalidBigInt)?;
  let len = hex_js.length();
  if len == 0 {
    return Err(WasmError::InvalidBigInt);
  }
  if hex_js.char_code_at(0) as u16 == u16::from(b'-') {
    return Err(WasmError::Negative);
  }
  let max_hex = B::U32.div_ceil(4);
  if len > max_hex {
    return Err(WasmError::Overflow);
  }
  let hex = JsValue::as_ref(&hex_js)
    .as_string()
    .ok_or(WasmError::InvalidBigInt)?;
  parse_bigint_hex_uint(&hex, reject_zero)
}

fn bigint_wide_to_int<B: FitsBits<R>, R: IntRepr>(
  value: &BigInt,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  let hex_js = value.to_string(16).map_err(|_| WasmError::InvalidBigInt)?;
  let len = hex_js.length();
  if len == 0 {
    return Err(WasmError::InvalidBigInt);
  }
  let negative = hex_js.char_code_at(0) as u16 == u16::from(b'-');
  let digit_len = len - u32::from(negative);
  let max_hex = B::U32.div_ceil(4);
  if digit_len > max_hex {
    return Err(WasmError::Overflow);
  }
  let hex = JsValue::as_ref(&hex_js)
    .as_string()
    .ok_or(WasmError::InvalidBigInt)?;
  parse_bigint_hex_int(&hex, reject_zero)
}

fn bigint_owned_to_uint<B: FitsBits<R>, R: UintRepr>(
  value: BigInt,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  if !JsValue::as_ref(&value).is_bigint() {
    return Err(WasmError::InvalidBigInt);
  }
  let bits = B::U32;
  if bits <= 64 {
    return match u64::try_from(value) {
      Ok(n) => uint_from_u64(n, reject_zero),
      Err(orig) => {
        if orig < BigInt::from(0u32) {
          Err(WasmError::Negative)
        } else {
          Err(WasmError::Overflow)
        }
      }
    };
  }
  if bits <= 128 {
    return match u128::try_from(value) {
      Ok(n) => uint_from_u128(n, reject_zero),
      Err(orig) => {
        if orig < BigInt::from(0u32) {
          Err(WasmError::Negative)
        } else {
          Err(WasmError::Overflow)
        }
      }
    };
  }
  bigint_wide_to_uint(&value, reject_zero)
}

fn bigint_ref_to_uint<B: FitsBits<R>, R: UintRepr>(
  value: &BigInt,
  reject_zero: bool,
) -> Result<Uint<B, R>, WasmError> {
  if !JsValue::as_ref(value).is_bigint() {
    return Err(WasmError::InvalidBigInt);
  }
  if B::U32 <= 128 {
    return bigint_owned_to_uint(value.clone(), reject_zero);
  }
  bigint_wide_to_uint(value, reject_zero)
}

fn bigint_owned_to_int<B: FitsBits<R>, R: IntRepr>(
  value: BigInt,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  if !JsValue::as_ref(&value).is_bigint() {
    return Err(WasmError::InvalidBigInt);
  }
  let bits = B::U32;
  if bits <= 64 {
    return match i64::try_from(value) {
      Ok(n) => int_from_i64(n, reject_zero),
      Err(_) => Err(WasmError::Overflow),
    };
  }
  if bits <= 128 {
    return match i128::try_from(value) {
      Ok(n) => int_from_i128(n, reject_zero),
      Err(_) => Err(WasmError::Overflow),
    };
  }
  bigint_wide_to_int(&value, reject_zero)
}

fn bigint_ref_to_int<B: FitsBits<R>, R: IntRepr>(
  value: &BigInt,
  reject_zero: bool,
) -> Result<Int<B, R>, WasmError> {
  if !JsValue::as_ref(value).is_bigint() {
    return Err(WasmError::InvalidBigInt);
  }
  if B::U32 <= 128 {
    return bigint_owned_to_int(value.clone(), reject_zero);
  }
  bigint_wide_to_int(value, reject_zero)
}

fn fixed_bytes_to_uint8_array<B: FitsBytes<R>, R: BytesRepr>(
  value: &FixedBytes<B, R>,
) -> Uint8Array {
  let bytes = FixedBytes::<B, R>::BYTES;
  if bytes == 0 {
    return Uint8Array::new_with_length(0);
  }
  if let Some(slice) = value.repr.as_be_slice(B::U32, Token::new()) {
    return Uint8Array::new_from_slice(slice);
  }
  if bytes <= 512 {
    let mut buf = [0u8; 512];
    value.repr.write_be_bytes(&mut buf[..bytes], Token::new());
    return Uint8Array::new_from_slice(&buf[..bytes]);
  }
  let mut buf = vec![0u8; bytes];
  value.repr.write_be_bytes(&mut buf, Token::new());
  Uint8Array::new_from_slice(&buf)
}

fn fixed_bytes_from_checked_uint8_array<B: FitsBytes<R>, R: BytesRepr>(
  array: &Uint8Array,
) -> Result<FixedBytes<B, R>, TryFromSliceError> {
  let bytes = FixedBytes::<B, R>::BYTES;
  if u64::from(array.length()) != bytes as u64 {
    return Err(TryFromSliceError::Length);
  }
  if bytes == 0 {
    return FixedBytes::try_from_slice(&[]);
  }
  if bytes <= 512 {
    let mut buf = [0u8; 512];
    array.copy_to(&mut buf[..bytes]);
    return FixedBytes::try_from_slice(&buf[..bytes]);
  }
  let mut buf = vec![0u8; bytes];
  array.copy_to(&mut buf);
  FixedBytes::try_from_slice(&buf)
}

fn fixed_bits_to_uint8_array<B: FitsBits<R>, R: UintRepr>(value: &FixedBits<B, R>) -> Uint8Array {
  let bytes = byte_count(B::U32);
  if bytes == 0 {
    return Uint8Array::new_with_length(0);
  }
  if bytes <= 512 {
    let mut buf = [0u8; 512];
    value
      .as_uint()
      .repr
      .write_bytes(&mut buf[..bytes], true, Token::new());
    return Uint8Array::new_from_slice(&buf[..bytes]);
  }
  let mut buf = vec![0u8; bytes];
  value
    .as_uint()
    .repr
    .write_bytes(&mut buf, true, Token::new());
  Uint8Array::new_from_slice(&buf)
}

fn fixed_bits_from_be_slice<B: FitsBits<R>, R: UintRepr>(
  slice: &[u8],
) -> Result<FixedBits<B, R>, TryFromSliceError> {
  let bytes = byte_count(B::U32);
  if slice.len() != bytes {
    return Err(TryFromSliceError::Length);
  }
  let inline = <R::Inline as UintCore>::checked_read_bytes(slice, true, B::U32, Token::new())
    .ok_or(TryFromSliceError::Overflow)?;
  Ok(FixedBits::from_uint(Uint::wrap(R::from_inline(
    inline,
    Token::new(),
  ))))
}

fn fixed_bits_from_checked_uint8_array<B: FitsBits<R>, R: UintRepr>(
  array: &Uint8Array,
) -> Result<FixedBits<B, R>, TryFromSliceError> {
  let bytes = byte_count(B::U32);
  if u64::from(array.length()) != bytes as u64 {
    return Err(TryFromSliceError::Length);
  }
  if bytes == 0 {
    return Ok(FixedBits::from_uint(Uint::wrap(R::zero(Token::new()))));
  }
  if bytes <= 512 {
    let mut buf = [0u8; 512];
    array.copy_to(&mut buf[..bytes]);
    return fixed_bits_from_be_slice(&buf[..bytes]);
  }
  let mut buf = vec![0u8; bytes];
  array.copy_to(&mut buf);
  fixed_bits_from_be_slice(&buf)
}

// ============================================================================
// `Decimal`, `Scaled`, and `Rounded` <-> `js_sys::JsString`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> From<&Decimal<I, F, R>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: &Decimal<I, F, R>) -> Self {
    let mut buf = StackStr::<320>::new();
    write!(buf, "{value}").expect("decimal text fits in 320-byte stack buffer");
    Self::from(buf.as_str())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> From<Decimal<I, F, R>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: Decimal<I, F, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> TryFrom<&JsString> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: &JsString) -> Result<Self, WasmError> {
    with_validated_js_string(value, |s| {
      parse_exact_generic::<I, F, R>(s)
        .map(|(dec, _)| dec)
        .map_err(WasmError::ParseDecimal)
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> TryFrom<JsString> for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: JsString) -> Result<Self, WasmError> {
    Self::try_from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> From<&Scaled<Decimal<I, F, R>>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: &Scaled<Decimal<I, F, R>>) -> Self {
    let prec = usize::from(value.scale());
    if prec <= 64 {
      let mut buf = StackStr::<384>::new();
      write!(buf, "{:.prec$}", value.value())
        .expect("scaled decimal text fits in 384-byte stack buffer");
      return Self::from(buf.as_str());
    }
    let text = format!("{:.prec$}", value.value());
    Self::from(text.as_str())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> From<Scaled<Decimal<I, F, R>>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: Scaled<Decimal<I, F, R>>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> TryFrom<&JsString> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: &JsString) -> Result<Self, WasmError> {
    with_validated_js_string(value, |s| {
      let (dec, text_scale) = parse_exact_generic::<I, F, R>(s).map_err(WasmError::ParseDecimal)?;
      let scale = text_scale
        .ok_or_else(|| WasmError::ParseDecimal(ParseError::new(ParseErrorKind::ScaleTooLarge)))?;
      Ok(Self::new(dec, scale))
    })
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R> TryFrom<JsString> for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: JsString) -> Result<Self, WasmError> {
    Self::try_from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> From<&Rounded<Decimal<I, F, R>, P>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: &Rounded<Decimal<I, F, R>, P>) -> Self {
    Self::from(value.as_inner())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> From<Rounded<Decimal<I, F, R>, P>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: Rounded<Decimal<I, F, R>, P>) -> Self {
    Self::from(value.as_inner())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> TryFrom<&JsString> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: &JsString) -> Result<Self, WasmError> {
    Decimal::<I, F, R>::try_from(value).map(Self::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> TryFrom<JsString> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: JsString) -> Result<Self, WasmError> {
    Self::try_from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> From<&Rounded<Scaled<Decimal<I, F, R>>, P>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: &Rounded<Scaled<Decimal<I, F, R>>, P>) -> Self {
    Self::from(value.as_inner())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> From<Rounded<Scaled<Decimal<I, F, R>>, P>> for JsString
where
  R: Storage,
  (I, F): Layout<R>,
{
  #[inline]
  fn from(value: Rounded<Scaled<Decimal<I, F, R>>, P>) -> Self {
    Self::from(value.as_inner())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> TryFrom<&JsString> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: &JsString) -> Result<Self, WasmError> {
    Scaled::<Decimal<I, F, R>>::try_from(value).map(Self::new)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<I, F, R, P> TryFrom<JsString> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
{
  type Error = WasmError;

  #[inline]
  fn try_from(value: JsString) -> Result<Self, WasmError> {
    Self::try_from(&value)
  }
}

// ============================================================================
// `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` <-> `js_sys::BigInt`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> From<&Uint<B, R>> for BigInt {
  #[inline]
  fn from(value: &Uint<B, R>) -> Self {
    uint_core_to_bigint(value.repr.inline(Token::new()), B::U32)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> From<Uint<B, R>> for BigInt {
  #[inline]
  fn from(value: Uint<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> TryFrom<&BigInt> for Uint<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: &BigInt) -> Result<Self, WasmError> {
    bigint_ref_to_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> TryFrom<BigInt> for Uint<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: BigInt) -> Result<Self, WasmError> {
    bigint_owned_to_uint(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: IntRepr> From<&Int<B, R>> for BigInt {
  #[inline]
  fn from(value: &Int<B, R>) -> Self {
    int_to_bigint(value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: IntRepr> From<Int<B, R>> for BigInt {
  #[inline]
  fn from(value: Int<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: IntRepr> TryFrom<&BigInt> for Int<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: &BigInt) -> Result<Self, WasmError> {
    bigint_ref_to_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: IntRepr> TryFrom<BigInt> for Int<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: BigInt) -> Result<Self, WasmError> {
    bigint_owned_to_int(value, false)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> From<&NonZeroUint<B, R>> for BigInt {
  #[inline]
  fn from(value: &NonZeroUint<B, R>) -> Self {
    Self::from(&*value.integer())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> From<NonZeroUint<B, R>> for BigInt {
  #[inline]
  fn from(value: NonZeroUint<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> TryFrom<&BigInt> for NonZeroUint<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: &BigInt) -> Result<Self, WasmError> {
    bigint_ref_to_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> TryFrom<BigInt> for NonZeroUint<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: BigInt) -> Result<Self, WasmError> {
    bigint_owned_to_uint::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> From<&NonZeroInt<B, R>> for BigInt {
  #[inline]
  fn from(value: &NonZeroInt<B, R>) -> Self {
    Self::from(&*value.integer())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> From<NonZeroInt<B, R>> for BigInt {
  #[inline]
  fn from(value: NonZeroInt<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<&BigInt> for NonZeroInt<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: &BigInt) -> Result<Self, WasmError> {
    bigint_ref_to_int::<B, R::Integer>(value, true).map(Self::known)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<BigInt> for NonZeroInt<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: BigInt) -> Result<Self, WasmError> {
    bigint_owned_to_int::<B, R::Integer>(value, true).map(Self::known)
  }
}

// ============================================================================
// `FixedBytes` and `FixedBits` <-> `js_sys::Uint8Array`
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> From<&FixedBytes<B, R>> for Uint8Array {
  #[inline]
  fn from(value: &FixedBytes<B, R>) -> Self {
    fixed_bytes_to_uint8_array(value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> From<FixedBytes<B, R>> for Uint8Array {
  #[inline]
  fn from(value: FixedBytes<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&Uint8Array> for FixedBytes<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(array: &Uint8Array) -> Result<Self, WasmError> {
    if !array.is_instance_of::<Uint8Array>() {
      return Err(WasmError::InvalidUint8Array);
    }
    fixed_bytes_from_checked_uint8_array(array).map_err(WasmError::Slice)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<Uint8Array> for FixedBytes<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(array: Uint8Array) -> Result<Self, WasmError> {
    Self::try_from(&array)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> From<&FixedBits<B, R>> for Uint8Array {
  #[inline]
  fn from(value: &FixedBits<B, R>) -> Self {
    fixed_bits_to_uint8_array(value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> From<FixedBits<B, R>> for Uint8Array {
  #[inline]
  fn from(value: FixedBits<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> TryFrom<&Uint8Array> for FixedBits<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(array: &Uint8Array) -> Result<Self, WasmError> {
    if !array.is_instance_of::<Uint8Array>() {
      return Err(WasmError::InvalidUint8Array);
    }
    fixed_bits_from_checked_uint8_array(array).map_err(WasmError::Slice)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBits<R>, R: UintRepr> TryFrom<Uint8Array> for FixedBits<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(array: Uint8Array) -> Result<Self, WasmError> {
    Self::try_from(&array)
  }
}

// ============================================================================
// `FixedHash` <-> `js_sys::JsString` + `Uint8Array` helpers
// ============================================================================

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> From<&FixedHash<B, R>> for JsString {
  #[inline]
  fn from(value: &FixedHash<B, R>) -> Self {
    let bytes = FixedHash::<B, R>::BYTES;
    if bytes <= 256 {
      let mut buf = StackStr::<520>::new();
      write!(buf, "{value}").expect("fixed-width hex fits in 520-byte stack buffer");
      return Self::from(buf.as_str());
    }
    let mut out = String::with_capacity(2 + 2 * bytes);
    write!(out, "{value}").expect("writing to String is infallible");
    Self::from(out.as_str())
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> From<FixedHash<B, R>> for JsString {
  #[inline]
  fn from(value: FixedHash<B, R>) -> Self {
    Self::from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&JsString> for FixedHash<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: &JsString) -> Result<Self, WasmError> {
    with_validated_js_string(value, |s| s.parse::<Self>().map_err(WasmError::ParseBytes))
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<JsString> for FixedHash<B, R> {
  type Error = WasmError;

  #[inline]
  fn try_from(value: JsString) -> Result<Self, WasmError> {
    Self::try_from(&value)
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
impl<B: FitsBytes<R>, R: BytesRepr> FixedHash<B, R> {
  /// Copies this hash's [`BYTES`](Self::BYTES) canonical big-endian wire bytes into a new
  /// JavaScript `Uint8Array`.
  ///
  /// For `[u8; N]` storages (and their heap wrappers) and widths up to 4096 bits, this copies
  /// without an intermediate Rust heap allocation.
  #[must_use]
  #[inline]
  pub fn to_uint8_array(&self) -> Uint8Array {
    fixed_bytes_to_uint8_array(&self.bytes)
  }

  /// Constructs a hash from a JavaScript `Uint8Array` holding exact [`BYTES`](Self::BYTES)
  /// big-endian wire bytes.
  ///
  /// # Errors
  ///
  /// Returns [`TryFromSliceError::Length`] if `array` is not a `Uint8Array` or its byte length
  /// does not equal [`BYTES`](Self::BYTES), or [`TryFromSliceError::Overflow`] if any bit above
  /// `Bits` is non-zero. On error, heap storages perform zero allocations.
  #[inline]
  pub fn try_from_uint8_array(array: &Uint8Array) -> Result<Self, TryFromSliceError> {
    if !array.is_instance_of::<Uint8Array>() {
      return Err(TryFromSliceError::Length);
    }
    fixed_bytes_from_checked_uint8_array(array).map(Self::from_fixed_bytes)
  }
}

// ============================================================================
// Transparent wrappers (`Wrapping` and `Saturating`)
// ============================================================================

macro_rules! impl_wasm_wrapper {
  ($wrapper:ident) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> From<&$wrapper<Decimal<I, F, R>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: &$wrapper<Decimal<I, F, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> From<$wrapper<Decimal<I, F, R>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: $wrapper<Decimal<I, F, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> TryFrom<&JsString> for $wrapper<Decimal<I, F, R>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &JsString) -> Result<Self, WasmError> {
        Decimal::<I, F, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> TryFrom<JsString> for $wrapper<Decimal<I, F, R>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: JsString) -> Result<Self, WasmError> {
        Self::try_from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> From<&$wrapper<Scaled<Decimal<I, F, R>>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: &$wrapper<Scaled<Decimal<I, F, R>>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> From<$wrapper<Scaled<Decimal<I, F, R>>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: $wrapper<Scaled<Decimal<I, F, R>>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> TryFrom<&JsString> for $wrapper<Scaled<Decimal<I, F, R>>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &JsString) -> Result<Self, WasmError> {
        Scaled::<Decimal<I, F, R>>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R> TryFrom<JsString> for $wrapper<Scaled<Decimal<I, F, R>>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: JsString) -> Result<Self, WasmError> {
        Self::try_from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> From<&$wrapper<Rounded<Decimal<I, F, R>, P>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: &$wrapper<Rounded<Decimal<I, F, R>, P>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> From<$wrapper<Rounded<Decimal<I, F, R>, P>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: $wrapper<Rounded<Decimal<I, F, R>, P>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> TryFrom<&JsString> for $wrapper<Rounded<Decimal<I, F, R>, P>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &JsString) -> Result<Self, WasmError> {
        Rounded::<Decimal<I, F, R>, P>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> TryFrom<JsString> for $wrapper<Rounded<Decimal<I, F, R>, P>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: JsString) -> Result<Self, WasmError> {
        Self::try_from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> From<&$wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: &$wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> From<$wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>> for JsString
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      #[inline]
      fn from(value: $wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> TryFrom<&JsString> for $wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &JsString) -> Result<Self, WasmError> {
        Rounded::<Scaled<Decimal<I, F, R>>, P>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<I, F, R, P> TryFrom<JsString> for $wrapper<Rounded<Scaled<Decimal<I, F, R>>, P>>
    where
      R: Storage,
      (I, F): Layout<R>,
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: JsString) -> Result<Self, WasmError> {
        Self::try_from(&value)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> From<&$wrapper<Uint<B, R>>> for BigInt {
      #[inline]
      fn from(value: &$wrapper<Uint<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> From<$wrapper<Uint<B, R>>> for BigInt {
      #[inline]
      fn from(value: $wrapper<Uint<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> TryFrom<&BigInt> for $wrapper<Uint<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &BigInt) -> Result<Self, WasmError> {
        Uint::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> TryFrom<BigInt> for $wrapper<Uint<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: BigInt) -> Result<Self, WasmError> {
        Uint::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: IntRepr> From<&$wrapper<Int<B, R>>> for BigInt {
      #[inline]
      fn from(value: &$wrapper<Int<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: IntRepr> From<$wrapper<Int<B, R>>> for BigInt {
      #[inline]
      fn from(value: $wrapper<Int<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: IntRepr> TryFrom<&BigInt> for $wrapper<Int<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &BigInt) -> Result<Self, WasmError> {
        Int::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: IntRepr> TryFrom<BigInt> for $wrapper<Int<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: BigInt) -> Result<Self, WasmError> {
        Int::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> From<&$wrapper<NonZeroUint<B, R>>>
      for BigInt
    {
      #[inline]
      fn from(value: &$wrapper<NonZeroUint<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> From<$wrapper<NonZeroUint<B, R>>> for BigInt {
      #[inline]
      fn from(value: $wrapper<NonZeroUint<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> TryFrom<&BigInt>
      for $wrapper<NonZeroUint<B, R>>
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &BigInt) -> Result<Self, WasmError> {
        NonZeroUint::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroUintRepr> TryFrom<BigInt>
      for $wrapper<NonZeroUint<B, R>>
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: BigInt) -> Result<Self, WasmError> {
        NonZeroUint::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> From<&$wrapper<NonZeroInt<B, R>>> for BigInt {
      #[inline]
      fn from(value: &$wrapper<NonZeroInt<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> From<$wrapper<NonZeroInt<B, R>>> for BigInt {
      #[inline]
      fn from(value: $wrapper<NonZeroInt<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<&BigInt>
      for $wrapper<NonZeroInt<B, R>>
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &BigInt) -> Result<Self, WasmError> {
        NonZeroInt::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R::Integer>, R: NonZeroIntRepr> TryFrom<BigInt>
      for $wrapper<NonZeroInt<B, R>>
    {
      type Error = WasmError;

      #[inline]
      fn try_from(value: BigInt) -> Result<Self, WasmError> {
        NonZeroInt::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> From<&$wrapper<FixedBytes<B, R>>> for Uint8Array {
      #[inline]
      fn from(value: &$wrapper<FixedBytes<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> From<$wrapper<FixedBytes<B, R>>> for Uint8Array {
      #[inline]
      fn from(value: $wrapper<FixedBytes<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&Uint8Array> for $wrapper<FixedBytes<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(array: &Uint8Array) -> Result<Self, WasmError> {
        FixedBytes::<B, R>::try_from(array).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<Uint8Array> for $wrapper<FixedBytes<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(array: Uint8Array) -> Result<Self, WasmError> {
        Self::try_from(&array)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> From<&$wrapper<FixedBits<B, R>>> for Uint8Array {
      #[inline]
      fn from(value: &$wrapper<FixedBits<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> From<$wrapper<FixedBits<B, R>>> for Uint8Array {
      #[inline]
      fn from(value: $wrapper<FixedBits<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> TryFrom<&Uint8Array> for $wrapper<FixedBits<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(array: &Uint8Array) -> Result<Self, WasmError> {
        FixedBits::<B, R>::try_from(array).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBits<R>, R: UintRepr> TryFrom<Uint8Array> for $wrapper<FixedBits<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(array: Uint8Array) -> Result<Self, WasmError> {
        Self::try_from(&array)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> From<&$wrapper<FixedHash<B, R>>> for JsString {
      #[inline]
      fn from(value: &$wrapper<FixedHash<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> From<$wrapper<FixedHash<B, R>>> for JsString {
      #[inline]
      fn from(value: $wrapper<FixedHash<B, R>>) -> Self {
        Self::from(&value.0)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<&JsString> for $wrapper<FixedHash<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: &JsString) -> Result<Self, WasmError> {
        FixedHash::<B, R>::try_from(value).map(Self)
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
    impl<B: FitsBytes<R>, R: BytesRepr> TryFrom<JsString> for $wrapper<FixedHash<B, R>> {
      type Error = WasmError;

      #[inline]
      fn try_from(value: JsString) -> Result<Self, WasmError> {
        Self::try_from(&value)
      }
    }
  };
}

impl_wasm_wrapper!(Wrapping);
impl_wasm_wrapper!(Saturating);
