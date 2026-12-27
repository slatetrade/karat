//! Errors of the JavaScript conversions.

use core::fmt;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use wasm_bindgen::{JsError, JsValue};

/// Why a JavaScript value could not be read or a karat value could not be written.
///
/// The error retains neither the value nor an exception from JavaScript. When several
/// checks would fail, the choice of error is unspecified. On `wasm32-unknown-unknown`,
/// returning this error from a `#[wasm_bindgen]` export throws a JavaScript `Error`
/// with its `Display` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WasmError {
  /// Expected a JavaScript BigInt.
  ExpectedBigInt,
  /// Expected a JavaScript string.
  ExpectedString,
  /// Expected a JavaScript Number.
  ExpectedNumber,
  /// Expected a Uint8Array.
  ExpectedUint8Array,
  /// The bit width exceeds the JavaScript limit.
  Width,
  /// The string exceeds the limit for this type.
  TooLong,
  /// The string contains an unpaired UTF-16 surrogate.
  InvalidUtf16,
  /// The string must contain only ASCII characters.
  NonAscii,
  /// Invalid decimal syntax.
  InvalidDecimal,
  /// A decimal cannot hold infinity or NaN.
  NonFinite,
  /// An unsigned value cannot be negative.
  Negative,
  /// The value is outside the range of the type.
  OutOfRange,
  /// The type cannot hold the value exactly.
  Inexact,
  /// A nonzero integer is required.
  Zero,
  /// The decimal scale exceeds 65535.
  ScaleTooLarge,
  /// Too few scale digits to preserve the value.
  ScaleTooSmall,
  /// The length does not match the type.
  Length,
  /// Bits above the width must be zero.
  HighBits,
  /// Invalid hexadecimal prefix, digits or case.
  InvalidHex,
  /// A character is outside the Bitcoin/Solana Base58 alphabet.
  InvalidBase58,
  /// Invalid EIP-55 address checksum.
  Checksum,
  /// A shared buffer cannot be read as a value.
  SharedBuffer,
  /// The byte view is detached or out of bounds.
  InvalidView,
  /// Copy the view out of this module's memory first.
  WasmMemory,
  /// NaN requires the raw float bits.
  Nan,
  /// This float format has no infinity.
  Infinity,
  /// Cannot reserve conversion space.
  Allocation,
  /// The JavaScript conversion failed.
  Conversion,
}

impl WasmError {
  const fn message(&self) -> &'static str {
    match self {
      Self::ExpectedBigInt => "expected a JavaScript BigInt",
      Self::ExpectedString => "expected a JavaScript string",
      Self::ExpectedNumber => "expected a JavaScript Number",
      Self::ExpectedUint8Array => "expected a Uint8Array",
      Self::Width => "the bit width exceeds the JavaScript limit",
      Self::TooLong => "the string exceeds the limit for this type",
      Self::InvalidUtf16 => "the string contains an unpaired UTF-16 surrogate",
      Self::NonAscii => "the string must contain only ASCII characters",
      Self::InvalidDecimal => "invalid decimal syntax",
      Self::NonFinite => "a decimal cannot hold infinity or NaN",
      Self::Negative => "an unsigned value cannot be negative",
      Self::OutOfRange => "the value is outside the range of the type",
      Self::Inexact => "the type cannot hold the value exactly",
      Self::Zero => "a nonzero integer is required",
      Self::ScaleTooLarge => "the decimal scale exceeds 65535",
      Self::ScaleTooSmall => "too few scale digits to preserve the value",
      Self::Length => "the length does not match the type",
      Self::HighBits => "bits above the width must be zero",
      Self::InvalidHex => "invalid hexadecimal prefix, digits or case",
      Self::InvalidBase58 => "invalid character in a Base58 string",
      Self::Checksum => "invalid EIP-55 address checksum",
      Self::SharedBuffer => "a shared buffer cannot be read as a value",
      Self::InvalidView => "the byte view is detached or out of bounds",
      Self::WasmMemory => "copy the view out of this module's memory first",
      Self::Nan => "NaN requires the raw float bits",
      Self::Infinity => "this float format has no infinity",
      Self::Allocation => "cannot reserve conversion space",
      Self::Conversion => "the JavaScript conversion failed",
    }
  }

  /// Returns `true` for [`ExpectedBigInt`](Self::ExpectedBigInt).
  #[must_use]
  #[inline]
  pub const fn is_expected_bigint(&self) -> bool {
    matches!(self, Self::ExpectedBigInt)
  }

  /// Returns `true` for [`ExpectedString`](Self::ExpectedString).
  #[must_use]
  #[inline]
  pub const fn is_expected_string(&self) -> bool {
    matches!(self, Self::ExpectedString)
  }

  /// Returns `true` for [`ExpectedNumber`](Self::ExpectedNumber).
  #[must_use]
  #[inline]
  pub const fn is_expected_number(&self) -> bool {
    matches!(self, Self::ExpectedNumber)
  }

  /// Returns `true` for [`ExpectedUint8Array`](Self::ExpectedUint8Array).
  #[must_use]
  #[inline]
  pub const fn is_expected_uint8_array(&self) -> bool {
    matches!(self, Self::ExpectedUint8Array)
  }

  /// Returns `true` for [`Width`](Self::Width).
  #[must_use]
  #[inline]
  pub const fn is_width(&self) -> bool {
    matches!(self, Self::Width)
  }

  /// Returns `true` for [`TooLong`](Self::TooLong).
  #[must_use]
  #[inline]
  pub const fn is_too_long(&self) -> bool {
    matches!(self, Self::TooLong)
  }

  /// Returns `true` for [`InvalidUtf16`](Self::InvalidUtf16).
  #[must_use]
  #[inline]
  pub const fn is_invalid_utf16(&self) -> bool {
    matches!(self, Self::InvalidUtf16)
  }

  /// Returns `true` for [`NonAscii`](Self::NonAscii).
  #[must_use]
  #[inline]
  pub const fn is_non_ascii(&self) -> bool {
    matches!(self, Self::NonAscii)
  }

  /// Returns `true` for [`InvalidDecimal`](Self::InvalidDecimal).
  #[must_use]
  #[inline]
  pub const fn is_invalid_decimal(&self) -> bool {
    matches!(self, Self::InvalidDecimal)
  }

  /// Returns `true` for [`NonFinite`](Self::NonFinite).
  #[must_use]
  #[inline]
  pub const fn is_non_finite(&self) -> bool {
    matches!(self, Self::NonFinite)
  }

  /// Returns `true` for [`Negative`](Self::Negative).
  #[must_use]
  #[inline]
  pub const fn is_negative(&self) -> bool {
    matches!(self, Self::Negative)
  }

  /// Returns `true` for [`OutOfRange`](Self::OutOfRange).
  #[must_use]
  #[inline]
  pub const fn is_out_of_range(&self) -> bool {
    matches!(self, Self::OutOfRange)
  }

  /// Returns `true` for [`Inexact`](Self::Inexact).
  #[must_use]
  #[inline]
  pub const fn is_inexact(&self) -> bool {
    matches!(self, Self::Inexact)
  }

  /// Returns `true` for [`Zero`](Self::Zero).
  #[must_use]
  #[inline]
  pub const fn is_zero(&self) -> bool {
    matches!(self, Self::Zero)
  }

  /// Returns `true` for [`ScaleTooLarge`](Self::ScaleTooLarge).
  #[must_use]
  #[inline]
  pub const fn is_scale_too_large(&self) -> bool {
    matches!(self, Self::ScaleTooLarge)
  }

  /// Returns `true` for [`ScaleTooSmall`](Self::ScaleTooSmall).
  #[must_use]
  #[inline]
  pub const fn is_scale_too_small(&self) -> bool {
    matches!(self, Self::ScaleTooSmall)
  }

  /// Returns `true` for [`Length`](Self::Length).
  #[must_use]
  #[inline]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Returns `true` for [`HighBits`](Self::HighBits).
  #[must_use]
  #[inline]
  pub const fn is_high_bits(&self) -> bool {
    matches!(self, Self::HighBits)
  }

  /// Returns `true` for [`InvalidHex`](Self::InvalidHex).
  #[must_use]
  #[inline]
  pub const fn is_invalid_hex(&self) -> bool {
    matches!(self, Self::InvalidHex)
  }

  /// Returns `true` for [`InvalidBase58`](Self::InvalidBase58).
  #[must_use]
  #[inline]
  pub const fn is_invalid_base58(&self) -> bool {
    matches!(self, Self::InvalidBase58)
  }

  /// Returns `true` for [`Checksum`](Self::Checksum).
  #[must_use]
  #[inline]
  pub const fn is_checksum(&self) -> bool {
    matches!(self, Self::Checksum)
  }

  /// Returns `true` for [`SharedBuffer`](Self::SharedBuffer).
  #[must_use]
  #[inline]
  pub const fn is_shared_buffer(&self) -> bool {
    matches!(self, Self::SharedBuffer)
  }

  /// Returns `true` for [`InvalidView`](Self::InvalidView).
  #[must_use]
  #[inline]
  pub const fn is_invalid_view(&self) -> bool {
    matches!(self, Self::InvalidView)
  }

  /// Returns `true` for [`WasmMemory`](Self::WasmMemory).
  #[must_use]
  #[inline]
  pub const fn is_wasm_memory(&self) -> bool {
    matches!(self, Self::WasmMemory)
  }

  /// Returns `true` for [`Nan`](Self::Nan).
  #[must_use]
  #[inline]
  pub const fn is_nan(&self) -> bool {
    matches!(self, Self::Nan)
  }

  /// Returns `true` for [`Infinity`](Self::Infinity).
  #[must_use]
  #[inline]
  pub const fn is_infinity(&self) -> bool {
    matches!(self, Self::Infinity)
  }

  /// Returns `true` for [`Allocation`](Self::Allocation).
  #[must_use]
  #[inline]
  pub const fn is_allocation(&self) -> bool {
    matches!(self, Self::Allocation)
  }

  /// Returns `true` for [`Conversion`](Self::Conversion).
  #[must_use]
  #[inline]
  pub const fn is_conversion(&self) -> bool {
    matches!(self, Self::Conversion)
  }
}

impl fmt::Display for WasmError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.message())
  }
}

impl core::error::Error for WasmError {}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
impl From<WasmError> for JsValue {
  fn from(error: WasmError) -> Self {
    JsError::new(error.message()).into()
  }
}
