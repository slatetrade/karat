//! The conversions on a target with JavaScript bindings.

use js_sys::Reflect;
use wasm_bindgen::JsValue;

use super::{WasmError, buffer, codec};
use crate::{Rounded, Saturating, Wrapping};

mod bytes;
mod float;
mod integer;
mod text;

mod sealed {
  pub trait Sealed {}
}

/// A karat value with an exact JavaScript representation.
///
/// Each type reads just the JavaScript kind that it writes. See [`karat::wasm`](crate::wasm)
/// for the representations, size limits and address checksum methods. This trait is sealed.
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")))
)]
pub trait WasmValue: sealed::Sealed + Sized {
  /// Reads a JavaScript value without coercion or rounding.
  ///
  /// # Errors
  ///
  /// Returns [`WasmError`] on a wrong type, an invalid encoding, a value the type cannot
  /// hold exactly, an unsupported width or a failure to obtain working space.
  fn from_js(value: &JsValue) -> Result<Self, WasmError>;

  /// Writes the value. A returned byte array owns a fresh copy.
  ///
  /// # Errors
  ///
  /// Returns [`WasmError`] if the representation would lose a scale or a NaN encoding,
  /// the width is unsupported or the conversion fails.
  fn to_js(&self) -> Result<JsValue, WasmError>;
}

// Only read descriptors obtained from a built-in prototype or a primitive string.
fn field(descriptor: &JsValue, name: &str) -> Result<JsValue, WasmError> {
  Reflect::get(descriptor, &JsValue::from_str(name)).map_err(|_| WasmError::Conversion)
}

impl<D: WasmValue, P> sealed::Sealed for Rounded<D, P> {}

impl<D: WasmValue, P> WasmValue for Rounded<D, P> {
  #[inline]
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    D::from_js(value).map(Self::new)
  }

  #[inline]
  fn to_js(&self) -> Result<JsValue, WasmError> {
    self.as_inner().to_js()
  }
}

macro_rules! transparent {
  ($wrapper:ident) => {
    impl<T: WasmValue> sealed::Sealed for $wrapper<T> {}

    impl<T: WasmValue> WasmValue for $wrapper<T> {
      #[inline]
      fn from_js(value: &JsValue) -> Result<Self, WasmError> {
        T::from_js(value).map(Self)
      }

      #[inline]
      fn to_js(&self) -> Result<JsValue, WasmError> {
        self.0.to_js()
      }
    }
  };
}

transparent!(Wrapping);
transparent!(Saturating);
