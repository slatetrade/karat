//! Exact strings for amounts, hashes and checksummed addresses.

#[cfg(any(feature = "std", feature = "alloc"))]
extern crate alloc;

#[cfg(any(feature = "std", feature = "alloc"))]
use alloc::string::ToString;
use core::str::FromStr;

use js_sys::{JsString, Object};
#[cfg(feature = "eip55")]
use typenum::U160;
use wasm_bindgen::{JsCast, JsValue};

use super::{WasmError, WasmValue, buffer::render, codec, field, sealed};
use crate::{
  BytesRepr, Decimal, DynamicDecimal, FitsBytes, FixedDecimal, FixedHash, Layout, ParseError,
  Scaled, Storage, VariableScale,
};
#[cfg(feature = "bs58")]
use crate::{FixedBytes, wasm::base58};

fn string(value: &JsValue) -> Result<(&JsString, f64), WasmError> {
  let s = value
    .dyn_ref::<JsString>()
    .ok_or(WasmError::ExpectedString)?;
  // JsString::length narrows to u32. The descriptor on this primitive gives the full
  // length before either a code unit or a byte of the text has been copied.
  let object: &Object = s.as_ref();
  let descriptor = Object::get_own_property_descriptor(object, &JsValue::from_str("length"));
  let n = field(&descriptor, "value")?
    .as_f64()
    .ok_or(WasmError::Conversion)?;
  Ok((s, n))
}

fn code_unit(s: &JsString, i: u32) -> Result<u16, WasmError> {
  let unit = s.char_code_at(i);
  let code = unit as u16;
  if f64::from(code) != unit {
    return Err(WasmError::Conversion);
  }
  Ok(code)
}

fn read<T>(
  value: &JsValue,
  limit: u32,
  exact: bool,
  parse: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  let (s, n) = string(value)?;
  codec::text(n, limit, exact, |i| code_unit(s, i), parse)
}

impl<I, F, R> sealed::Sealed for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: FixedDecimal,
{
}

impl<I, F, R> WasmValue for Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
  Self: FixedDecimal,
{
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    let limit = codec::decimal_limit(Self::INTEGRAL, Self::FRACTION);
    read(value, limit, false, codec::decimal)
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    let cap = Self::INTEGRAL.max(1) + Self::FRACTION + 2;
    render(cap as usize, format_args!("{self}"), |s| {
      Ok(JsValue::from_str(s))
    })
  }
}

impl<I, F, R> sealed::Sealed for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R>: FixedDecimal,
  Self: FromStr<Err = ParseError>,
{
}

impl<I, F, R> WasmValue for Scaled<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R>: FixedDecimal,
  Self: FromStr<Err = ParseError>,
{
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    let limit = codec::decimal_limit(Decimal::<I, F, R>::INTEGRAL, u32::from(u16::MAX));
    read(value, limit, false, codec::decimal)
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    codec::scaled(self, |s| Ok(JsValue::from_str(s)))
  }
}

impl<D, R> sealed::Sealed for DynamicDecimal<D, R> where Self: VariableScale {}

impl<D, R> WasmValue for DynamicDecimal<D, R>
where
  Self: VariableScale,
{
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    let limit = Self::DIGITS.saturating_add(32).max(4096);
    read(value, limit, false, codec::dynamic_decimal)
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    // Fixed-width storages (<= 308 digits) always format in at most 321 bytes.
    if Self::DIGITS <= 308 {
      render(512, format_args!("{self}"), |s| Ok(JsValue::from_str(s)))
    } else {
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        Ok(JsValue::from_str(&self.to_string()))
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      {
        Err(WasmError::TooLong)
      }
    }
  }
}

impl<B: FitsBytes<R>, R: BytesRepr> sealed::Sealed for FixedHash<B, R> {}

impl<B: FitsBytes<R>, R: BytesRepr> WasmValue for FixedHash<B, R> {
  /// Reads `0x` or `0X` and two hexadecimal digits per byte in either case. This does
  /// not check the EIP-55 checksum. With `eip55`, use `from_js_eip55` to require it or
  /// `from_js_eip55_lenient` to check mixed-case addresses only.
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    codec::width(B::U32)?;
    read(value, 2 + 2 * B::U32.div_ceil(8), true, codec::hash)
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    codec::width(B::U32)?;
    render(2 + 2 * Self::BYTES, format_args!("{self}"), |s| {
      Ok(JsValue::from_str(s))
    })
  }
}

#[cfg(feature = "eip55")]
#[cfg_attr(
  docsrs,
  doc(cfg(all(
    feature = "wasm",
    feature = "eip55",
    target_arch = "wasm32",
    target_os = "unknown"
  )))
)]
impl<R: BytesRepr> FixedHash<U160, R>
where
  U160: FitsBytes<R>,
{
  /// Reads a JavaScript string with a strict EIP-55 checksum.
  ///
  /// # Errors
  ///
  /// Requires a lowercase `0x` prefix and exactly 40 digits with their checksummed case.
  pub fn from_js_eip55(value: &JsValue) -> Result<Self, WasmError> {
    read(value, 42, true, |s| {
      Self::from_eip55_str(s).map_err(codec::address_error)
    })
  }

  /// Reads a checksummed address or an unchecksummed single-case one.
  ///
  /// # Errors
  ///
  /// Requires a string, `0x` or `0X` and 40 hex digits. Mixed case must pass EIP-55.
  pub fn from_js_eip55_lenient(value: &JsValue) -> Result<Self, WasmError> {
    read(value, 42, true, |s| {
      Self::from_eip55_str_lenient(s).map_err(codec::address_error)
    })
  }

  /// Writes the checksummed 42-character address, with lowercase `0x`.
  #[must_use]
  pub fn to_js_eip55(&self) -> JsValue {
    JsValue::from_str(self.to_eip55().as_str())
  }
}

#[cfg(feature = "bs58")]
#[cfg_attr(
  docsrs,
  doc(cfg(all(
    feature = "wasm",
    feature = "bs58",
    target_arch = "wasm32",
    target_os = "unknown"
  )))
)]
impl<B: FitsBytes<R>, R: BytesRepr> FixedBytes<B, R> {
  /// Reads a primitive JavaScript string as plain Bitcoin/Solana Base58, without a checksum.
  /// Each leading `1` gives one zero byte. Zero bits take only the empty string.
  ///
  /// The length in UTF-16 units is checked before any character is read. A 32-byte address
  /// takes 32 to 44 units and a 64-byte signature takes 64 to 88. In addition to the text
  /// buffer described in [`karat::wasm`](crate::wasm), [`from_base58_str`](Self::from_base58_str)
  /// decodes into inline storage on the stack. Word storages use a byte buffer of the same
  /// size. Only a successful result in a heap storage requires a decoder allocation.
  ///
  /// # Errors
  ///
  /// A string shorter than [`BYTES`](Self::BYTES) gives [`Length`](WasmError::Length), one
  /// longer than any encoding of this type [`TooLong`](WasmError::TooLong). Other errors
  /// include a width above [`MAX_BITS`](crate::wasm::MAX_BITS), a wrong type, invalid text,
  /// the wrong decoded length, nonzero unused high bits or failure to obtain working space.
  pub fn from_js_base58(value: &JsValue) -> Result<Self, WasmError> {
    let (s, n) = string(value)?;
    base58::decode(n, |i| code_unit(s, i))
  }

  /// Writes the exact big-endian bytes as a plain Base58 string, empty at zero bits.
  /// In addition to the bounded output buffer, [`fmt_base58`](Self::fmt_base58) uses twice
  /// the inline storage size on the stack for text and, over words, once more for the bytes.
  ///
  /// # Errors
  ///
  /// Returns [`WasmError`] if the width exceeds [`MAX_BITS`](crate::wasm::MAX_BITS),
  /// working space is unavailable or formatting fails.
  pub fn to_js_base58(&self) -> Result<JsValue, WasmError> {
    base58::encode(self, |s| Ok(JsValue::from_str(s)))
  }
}

#[cfg(feature = "bs58")]
#[cfg_attr(
  docsrs,
  doc(cfg(all(
    feature = "wasm",
    feature = "bs58",
    target_arch = "wasm32",
    target_os = "unknown"
  )))
)]
impl<B: FitsBytes<R>, R: BytesRepr> FixedHash<B, R> {
  /// Reads a plain Base58 string, without a checksum, as [`FixedBytes::from_js_base58`]
  /// does. The decoder uses inline storage on the stack, with a buffer of that size over
  /// words, and allocates only for a successful heap-backed result.
  ///
  /// # Errors
  ///
  /// Returns the errors of [`FixedBytes::from_js_base58`], including a length or width error.
  pub fn from_js_base58(value: &JsValue) -> Result<Self, WasmError> {
    FixedBytes::<B, R>::from_js_base58(value).map(Self::from_fixed_bytes)
  }

  /// Writes the hash's big-endian bytes as a plain Base58 string, empty at zero bits,
  /// with the working space of [`FixedBytes::to_js_base58`].
  ///
  /// # Errors
  ///
  /// Returns the errors of [`FixedBytes::to_js_base58`].
  pub fn to_js_base58(&self) -> Result<JsValue, WasmError> {
    self.as_fixed_bytes().to_js_base58()
  }
}
