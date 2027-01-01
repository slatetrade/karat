use core::error::Error;
use std::{
  format,
  string::{String, ToString},
};

use super::{MAX_BITS, WasmError as E, buffer, codec};

#[cfg(feature = "bs58")]
mod base58;
mod floats;
mod integers;
mod text;

#[test]
fn messages_and_predicates() {
  type Case = (E, fn(&E) -> bool, &'static str);
  let cases: &[Case] = &[
    (
      E::ExpectedBigInt,
      E::is_expected_bigint,
      "expected a JavaScript BigInt",
    ),
    (
      E::ExpectedString,
      E::is_expected_string,
      "expected a JavaScript string",
    ),
    (
      E::ExpectedNumber,
      E::is_expected_number,
      "expected a JavaScript Number",
    ),
    (
      E::ExpectedUint8Array,
      E::is_expected_uint8_array,
      "expected a Uint8Array",
    ),
    (
      E::Width,
      E::is_width,
      "the bit width exceeds the JavaScript limit",
    ),
    (
      E::TooLong,
      E::is_too_long,
      "the string exceeds the limit for this type",
    ),
    (
      E::InvalidUtf16,
      E::is_invalid_utf16,
      "the string contains an unpaired UTF-16 surrogate",
    ),
    (
      E::NonAscii,
      E::is_non_ascii,
      "the string must contain only ASCII characters",
    ),
    (
      E::InvalidDecimal,
      E::is_invalid_decimal,
      "invalid decimal syntax",
    ),
    (
      E::NonFinite,
      E::is_non_finite,
      "a decimal cannot hold infinity or NaN",
    ),
    (
      E::Negative,
      E::is_negative,
      "an unsigned value cannot be negative",
    ),
    (
      E::OutOfRange,
      E::is_out_of_range,
      "the value is outside the range of the type",
    ),
    (
      E::Inexact,
      E::is_inexact,
      "the type cannot hold the value exactly",
    ),
    (E::Zero, E::is_zero, "a nonzero integer is required"),
    (
      E::ScaleTooLarge,
      E::is_scale_too_large,
      "the decimal scale is out of range",
    ),
    (
      E::Length,
      E::is_length,
      "the length does not match the type",
    ),
    (
      E::HighBits,
      E::is_high_bits,
      "bits above the width must be zero",
    ),
    (
      E::InvalidHex,
      E::is_invalid_hex,
      "invalid hexadecimal prefix, digits or case",
    ),
    (
      E::InvalidBase58,
      E::is_invalid_base58,
      "invalid character in a Base58 string",
    ),
    (
      E::Checksum,
      E::is_checksum,
      "invalid EIP-55 address checksum",
    ),
    (
      E::SharedBuffer,
      E::is_shared_buffer,
      "a shared buffer cannot be read as a value",
    ),
    (
      E::InvalidView,
      E::is_invalid_view,
      "the byte view is detached or out of bounds",
    ),
    (
      E::WasmMemory,
      E::is_wasm_memory,
      "copy the view out of this module's memory first",
    ),
    (E::Nan, E::is_nan, "NaN requires the raw float bits"),
    (
      E::Infinity,
      E::is_infinity,
      "this float format has no infinity",
    ),
    (
      E::Allocation,
      E::is_allocation,
      "cannot reserve conversion space",
    ),
    (
      E::Conversion,
      E::is_conversion,
      "the JavaScript conversion failed",
    ),
  ];
  for &(value, predicate, message) in cases {
    assert_eq!(value.to_string(), message);
    assert!(value.source().is_none());
    let debug = format!("{value:?}");
    assert!(debug.bytes().all(|c| c.is_ascii_alphanumeric()));
    for &(other, ..) in cases {
      assert_eq!(predicate(&other), other == value);
    }
  }
}

#[test]
fn length_precedes_read() {
  assert_eq!(MAX_BITS, 131_072);
  assert_eq!(codec::width(0), Ok(()));
  assert_eq!(codec::width(131_072), Ok(()));
  for bits in [131_073, u32::MAX] {
    assert_eq!(codec::width(bits), Err(E::Width));
  }
  for n in [
    33.0,
    1_073_741_824.0,
    4_294_967_328.0,
    9_007_199_254_740_991.0,
  ] {
    for exact in [false, true] {
      let result = codec::text(n, 32, exact, |_| panic!("read a unit"), |_| Ok(()));
      assert_eq!(result, Err(if exact { E::Length } else { E::TooLong }));
    }
  }
  assert_eq!(codec::bounded_len(31.0, 32, true), Err(E::Length));
  assert_eq!(codec::bounded_len(31.0, 32, false), Ok(31));
  assert_eq!(codec::bounded_len(32.0, 32, true), Ok(32));
  for n in [-1.0, 3.5, f64::NAN, f64::NEG_INFINITY] {
    assert_eq!(codec::bounded_len(n, 32, false), Err(E::Conversion));
  }
  assert_eq!(
    codec::bounded_len(f64::INFINITY, 32, false),
    Err(E::TooLong)
  );
  let mut visits = 0;
  let result = codec::text(
    32.0,
    32,
    true,
    |i| {
      assert_eq!(i, visits);
      visits += 1;
      Ok(0x30)
    },
    |s| Ok(s.len()),
  );
  assert_eq!(result, Ok(32));
  assert_eq!(visits, 32);
}

#[test]
fn buffer_edges() {
  for len in [
    0, 1, 511, 512, 513, 4095, 4096, 4097, 16383, 16384, 16385, 32769, 32770, 32771, 65851, 65852,
  ] {
    let result = buffer::scratch(len, |bytes| {
      assert_eq!(bytes.len(), len);
      assert!(bytes.iter().all(|&b| b == 0));
      bytes[..len / 2].fill(0xa5);
      Err::<(), _>(E::InvalidDecimal)
    });
    assert_eq!(result, Err(E::InvalidDecimal));
    assert_eq!(buffer::scratch(len, |bytes| Ok(bytes.len())), Ok(len));
  }
  // With an allocator, the longest text of a growable decimal fits.
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    for len in [65853, 1_048_608] {
      assert_eq!(buffer::scratch(len, |bytes| Ok(bytes.len())), Ok(len));
    }
    assert_eq!(buffer::scratch(1_048_609, |_| Ok(())), Err(E::TooLong));
  }
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  assert_eq!(buffer::scratch(65853, |_| Ok(())), Err(E::TooLong));
  assert_eq!(
    buffer::render(3, format_args!("{}{}", 12, 34), |_| Ok(())),
    Err(E::Conversion)
  );
  assert_eq!(
    buffer::render(4, format_args!("{}{}", 12, 34), |s| Ok(String::from(s))),
    Ok(String::from("1234"))
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  assert!(matches!(buffer::reserve(usize::MAX), Err(E::Allocation)));
}
