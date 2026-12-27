//! Copies of unshared JavaScript byte views.

use js_sys::{ArrayBuffer, Function, Object, Symbol, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};

use super::{WasmError, WasmValue, buffer::scratch, codec, field, sealed};
use crate::{
  BytesRepr, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes, IntegerBytes, UintRepr,
};

#[wasm_bindgen]
extern "C" {
  #[wasm_bindgen(thread_local_v2, js_namespace = ["WebAssembly", "Memory"], js_name = prototype)]
  static MEMORY_PROTOTYPE: Object;
}

fn intrinsic(proto: &Object, key: &JsValue, slot: &str) -> Result<Function, WasmError> {
  let descriptor = Object::get_own_property_descriptor(proto, key);
  field(&descriptor, slot)?
    .dyn_into::<Function>()
    .map_err(|_| WasmError::Conversion)
}

/// Obtain getters from private objects in this realm. A view from another realm has
/// the same internal slots. Its own properties, iterators and prototypes may run arbitrary
/// code, and a proxy or an object with the right prototype has no typed-array slots.
fn snapshot(value: &JsValue, n: u32) -> Result<Uint8Array, WasmError> {
  let empty = Uint8Array::new_with_length(0);
  let u8_proto = Object::get_prototype_of(empty.as_ref());
  let ta = Object::get_prototype_of(u8_proto.as_ref());
  let ab = Object::get_prototype_of(ArrayBuffer::new(0).as_ref());

  let tag = intrinsic(&ta, Symbol::to_string_tag().as_ref(), "get")?;
  let actual = tag
    .call0(value)
    .map_err(|_| WasmError::ExpectedUint8Array)?;
  if actual != JsValue::from_str("Uint8Array") {
    return Err(WasmError::ExpectedUint8Array);
  }
  let buffer_key = JsValue::from_str("buffer");
  let buffer = intrinsic(&ta, &buffer_key, "get")?
    .call0(value)
    .map_err(|_| WasmError::InvalidView)?;
  // The ArrayBuffer getter rejects shared stores even where the SharedArrayBuffer
  // constructor is hidden. No bytes may be read before that check.
  let ordinary = intrinsic(&ab, &JsValue::from_str("byteLength"), "get")?;
  ordinary
    .call0(&buffer)
    .map_err(|_| WasmError::SharedBuffer)?;

  // The exported memory can shadow its buffer. Read the current one from the built-in
  // getter on each call, since growth can replace it and detach views of the old one.
  let here = MEMORY_PROTOTYPE
    .with(|proto| intrinsic(proto, &buffer_key, "get"))?
    .call0(&wasm_bindgen::memory())
    .map_err(|_| WasmError::Conversion)?;
  if buffer == here {
    return Err(WasmError::WasmMemory);
  }

  let length = intrinsic(&ta, &JsValue::from_str("length"), "get")?
    .call0(value)
    .map_err(|_| WasmError::InvalidView)?;
  codec::bounded_len(length.as_f64().ok_or(WasmError::Conversion)?, n, true)?;

  // No user code runs between checking this unshared view and copying its slots.
  // TypedArray.prototype.set validates detached and out-of-bounds views even when
  // their reported length and the requested length are both zero.
  let set = intrinsic(&ta, &JsValue::from_str("set"), "value")?;
  let copy = Uint8Array::new_with_length(n);
  set
    .call1(copy.as_ref(), value)
    .map_err(|_| WasmError::InvalidView)?;
  Ok(copy)
}

pub(super) fn read<T>(
  value: &JsValue,
  bits: u32,
  parse: impl FnOnce(&[u8]) -> Result<T, WasmError>,
) -> Result<T, WasmError> {
  codec::width(bits)?;
  let n = bits.div_ceil(8);
  let owned = snapshot(value, n)?;
  scratch(n as usize, |dst| {
    // Only the private, fixed-length copy reaches copy_to's length assertion.
    if owned.length() != n {
      return Err(WasmError::Conversion);
    }
    owned.copy_to(dst);
    parse(dst)
  })
}

fn write(
  bits: u32,
  fill: impl FnOnce(&mut [u8]) -> Result<(), WasmError>,
) -> Result<JsValue, WasmError> {
  codec::width(bits)?;
  scratch(bits.div_ceil(8) as usize, |dst| {
    fill(dst)?;
    let bytes: &[u8] = dst;
    Ok(Uint8Array::from(bytes).into())
  })
}

impl<B: FitsBytes<R>, R: BytesRepr> sealed::Sealed for FixedBytes<B, R> {}

impl<B: FitsBytes<R>, R: BytesRepr> WasmValue for FixedBytes<B, R> {
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    read(value, B::U32, |src| {
      <Self as FixedByteSeq>::try_from_slice(src).map_err(codec::slice_error)
    })
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    write(B::U32, |dst| {
      self.try_copy_be_bytes_to(dst).map_err(codec::slice_error)
    })
  }
}

impl<B: FitsBits<R>, R: UintRepr> sealed::Sealed for FixedBits<B, R> {}

impl<B: FitsBits<R>, R: UintRepr> WasmValue for FixedBits<B, R> {
  fn from_js(value: &JsValue) -> Result<Self, WasmError> {
    read(value, B::U32, |src| {
      // checked_from_be_slice alone would also accept a longer, zero-padded slice.
      codec::check_bytes(src, B::U32)?;
      Self::checked_from_be_slice(src).ok_or(WasmError::HighBits)
    })
  }

  fn to_js(&self) -> Result<JsValue, WasmError> {
    write(B::U32, |dst| {
      if self.as_uint().checked_copy_be_bytes_to(dst) == Some(dst.len()) {
        Ok(())
      } else {
        Err(WasmError::Length)
      }
    })
  }
}
