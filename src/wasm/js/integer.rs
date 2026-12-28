//! Integers cross as primitive bigints at every width.

use core::fmt::LowerHex;

use js_sys::BigInt;
use wasm_bindgen::{JsCast, JsValue};

use super::{WasmError, WasmValue, codec, sealed};
use crate::{
  FitsBits, FixedNonZero, Int, IntRepr, IntegerBytes, NonZeroInt, NonZeroIntRepr, NonZeroUint,
  NonZeroUintRepr, Uint, UintRepr,
};

fn read<T: IntegerBytes>(
  value: &JsValue,
  bits: u32,
  signed: bool,
  nonzero: bool,
) -> Result<T, WasmError> {
  codec::width(bits)?;
  let x = value.dyn_ref::<BigInt>().ok_or(WasmError::ExpectedBigInt)?;
  // Only the bounds may be shifted or negated before checking the range. Even taking
  // the high half of an input can create a bigint as large as the input.
  let zero = JsValue::from(0u64);
  let k = if signed { bits.saturating_sub(1) } else { bits };
  let hi = &JsValue::from(1u64) << &JsValue::from(u64::from(k));
  if signed && bits != 0 {
    if value.lt(&(-&hi)) {
      return Err(WasmError::OutOfRange);
    }
  } else if value.lt(&zero) {
    return Err(if signed {
      WasmError::OutOfRange
    } else {
      WasmError::Negative
    });
  }
  if value.ge(&hi) {
    return Err(WasmError::OutOfRange);
  }
  if nonzero && value == &zero {
    return Err(WasmError::Zero);
  }
  if bits == 0 {
    return T::checked_from_be_slice(&[]).ok_or(WasmError::Conversion);
  }

  // A signed slice takes its sign from the top bit of the first byte. For seven bits,
  // -1 therefore needs ff here, although LowerHex of the integer writes 7f.
  let byte_bits = 8 * bits.div_ceil(8);
  let pattern = BigInt::as_uint_n(f64::from(byte_bits), x);
  let digits = pattern.to_string(16).map_err(|_| WasmError::Conversion)?;
  codec::integer(digits.length(), |i| {
    let c = digits.char_code_at(i);
    let byte = c as u8;
    if f64::from(byte) != c {
      return Err(WasmError::Conversion);
    }
    Ok(byte)
  })
}

fn write<T: LowerHex>(value: &T, bits: u32, signed: bool) -> Result<JsValue, WasmError> {
  if bits == 0 {
    return Ok(JsValue::from(0u64));
  }
  codec::pattern(value, bits, |s| {
    let pattern = BigInt::new(&JsValue::from_str(s)).map_err(|_| WasmError::Conversion)?;
    // The sign here is the sign bit of the declared width, even in a wider storage.
    let x = if signed {
      BigInt::as_int_n(f64::from(bits), &pattern)
    } else {
      pattern
    };
    Ok(x.into())
  })
}

macro_rules! integer {
  ($ty:ident, $repr:ident, $nonzero:ident, $nz_repr:ident, $signed:literal) => {
    impl<B: FitsBits<R>, R: $repr> sealed::Sealed for $ty<B, R> {}

    impl<B: FitsBits<R>, R: $repr> WasmValue for $ty<B, R> {
      fn from_js(value: &JsValue) -> Result<Self, WasmError> {
        read(value, B::U32, $signed, false)
      }

      fn to_js(&self) -> Result<JsValue, WasmError> {
        write(self, B::U32, $signed)
      }
    }

    impl<B: FitsBits<R::Integer>, R: $nz_repr> sealed::Sealed for $nonzero<B, R> {}

    impl<B: FitsBits<R::Integer>, R: $nz_repr> WasmValue for $nonzero<B, R> {
      fn from_js(value: &JsValue) -> Result<Self, WasmError> {
        let inner = read::<$ty<B, R::Integer>>(value, B::U32, $signed, true)?;
        <Self as FixedNonZero>::new(inner).ok_or(WasmError::Zero)
      }

      fn to_js(&self) -> Result<JsValue, WasmError> {
        write(self, B::U32, $signed)
      }
    }
  };
}

integer!(Uint, UintRepr, NonZeroUint, NonZeroUintRepr, false);
integer!(Int, IntRepr, NonZeroInt, NonZeroIntRepr, true);
