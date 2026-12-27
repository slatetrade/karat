//! Exact strings for amounts, hashes and checksummed addresses.

use core::str::FromStr;

use js_sys::{JsString, Object};
#[cfg(feature = "eip55")]
use typenum::U160;
use wasm_bindgen::{JsCast, JsValue};

use super::{WasmError, WasmValue, buffer::render, codec, field, sealed};
use crate::{
  BytesRepr, Decimal, FitsBytes, FixedDecimal, FixedHash, Layout, ParseError, Scaled, Storage,
};

fn read<T>(
  value: &JsValue,
  limit: u32,
  exact: bool,
  parse: impl FnOnce(&str) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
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
  codec::text(
    n,
    limit,
    exact,
    |i| {
      let unit = s.char_code_at(i);
      let code = unit as u16;
      if f64::from(code) != unit {
        return Err(WasmError::Conversion);
      }
      Ok(code)
    },
    parse,
  )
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
