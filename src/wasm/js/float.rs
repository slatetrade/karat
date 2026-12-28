//! Exact numerical conversions and the complete bit patterns of binary floats.

use js_sys::Uint8Array;
use wasm_bindgen::JsValue;

use super::{WasmError, WasmValue, bytes, codec, sealed};
use crate::{BinaryFloat, Float, FloatLayout, FloatRepr};

impl<X, M, C, R> sealed::Sealed for Float<X, M, C, R>
where
  (X, M, C): FloatLayout<R>,
  R: FloatRepr,
{
}

impl<X, M, C, R> WasmValue for Float<X, M, C, R>
where
  (X, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    match <Self as BinaryFloat>::BITS {
      4 | 6 | 8 | 16 => codec::read_number(value.as_f64().ok_or(WasmError::ExpectedNumber)?),
      80 | 128 => Self::from_js_bits(value),
      _ => Err(WasmError::Width),
    }
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    match <Self as BinaryFloat>::BITS {
      4 | 6 | 8 | 16 => codec::write_number(self).map(JsValue::from_f64),
      80 | 128 => Ok(self.to_js_bits()),
      _ => Err(WasmError::Width),
    }
  }
}

#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")))
)]
impl<X, M, C, R> Float<X, M, C, R>
where
  (X, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  /// Reads the big-endian format bits without evaluating the float. This keeps even a
  /// signaling NaN and a noncanonical x87 encoding.
  ///
  /// # Errors
  ///
  /// Returns [`WasmError`] unless the input is a valid unshared `Uint8Array` outside
  /// this module's memory with exactly `ceil(BITS / 8)` bytes and zero unused high bits.
  pub fn from_js_bits(value: &JsValue) -> Result<Self, WasmError> {
    bytes::read(value, <Self as BinaryFloat>::BITS, codec::read_float)
  }

  /// Copies all format bits, including the payload of a NaN, to a fresh `Uint8Array`
  /// of `ceil(BITS / 8)` bytes, most significant first. Unused high bits are zero.
  #[must_use]
  pub fn to_js_bits(&self) -> JsValue {
    codec::write_float(self, |raw| Uint8Array::from(raw).into())
  }
}
