use core::error::Error as _;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};
use std::{string::String, string::ToString, vec};

use js_sys::{BigInt, JsString, Uint8Array};
use wasm_bindgen::{JsError, JsValue};

use super::{
  InvalidUtf16, WasmError, decode_utf16_strict, fixed_bits_from_be_slice,
  format_uint_core_hex_into, int_from_i64, int_from_i128, parse_bigint_hex_int,
  parse_bigint_hex_uint, uint_from_u64, uint_from_u128, validate_utf16,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::FixedInteger;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::typenum::U65536;
use crate::{
  B32, B160, B256, Decimal, FixedBits, FixedBytes, FixedHash, H160, H256, HalfEven, HalfUp, Int,
  NonZeroI7, NonZeroInt, NonZeroU7, NonZeroUint, ParseBytesError, ParseError, ParseErrorKind,
  Rounded, Saturating, Scaled, TryFromSliceError, Uint, Wrapping, b0, b1, b32, b256, b4096,
  decimal::parse_exact_generic,
  i0, i1, i7, i200, i256, i512, i4096,
  layout::Token,
  typenum::{U0, U2, U4, U8, U10, U12, U18, U60, U64, U128, U160, U256, U320, U4096},
  u0, u1, u7, u200, u256, u320, u512, u4096,
  width::UintCore,
};

#[test]
fn utf16_single_unit_exhaustive_oracle() {
  #[cfg(not(miri))]
  let ranges: &[(u16, u16)] = &[(0x0000, 0xFFFF)];
  #[cfg(miri)]
  let ranges: &[(u16, u16)] = &[
    (0x0000, 0x00FF),
    (0x07F0, 0x0810),
    (0xD7F0, 0xE010),
    (0xFFF0, 0xFFFF),
  ];

  for &(start, end) in ranges {
    for unit in start..=end {
      let slice = [unit];
      match char::from_u32(u32::from(unit)) {
        Some(ch) => {
          assert_eq!(validate_utf16(&slice), Ok(ch.len_utf8()));
          let mut expected = String::new();
          expected.push(ch);
          assert_eq!(decode_utf16_strict(&slice), Ok(expected));
        }
        None => {
          let expected = InvalidUtf16::new(0, unit);
          assert_eq!(validate_utf16(&slice), Err(expected));
          assert_eq!(decode_utf16_strict(&slice), Err(expected));
        }
      }
    }
  }
}

#[test]
fn utf16_surrogate_pairs_and_malformed_sequences() {
  assert_eq!(validate_utf16(&[]), Ok(0));
  assert_eq!(decode_utf16_strict(&[]), Ok(String::new()));

  // ASCII, 2-byte BMP, 3-byte BMP, and 4-byte surrogate pairs.
  let valid_text = "12.50_é€\u{10000}🚀\u{10FFFF}";
  let units: std::vec::Vec<u16> = valid_text.encode_utf16().collect();
  assert_eq!(validate_utf16(&units), Ok(valid_text.len()));
  assert_eq!(decode_utf16_strict(&units).as_deref(), Ok(valid_text));

  // Lone high surrogate at start, middle, and end.
  assert_eq!(validate_utf16(&[0xD800]), Err(InvalidUtf16::new(0, 0xD800)));
  assert_eq!(
    validate_utf16(&[0x0031, 0xD83D]),
    Err(InvalidUtf16::new(1, 0xD83D))
  );
  assert_eq!(
    validate_utf16(&[0x0031, 0xDBFF, 0x0032]),
    Err(InvalidUtf16::new(1, 0xDBFF))
  );
  // High surrogate followed by another high surrogate reports the first unpaired unit.
  assert_eq!(
    validate_utf16(&[0xD800, 0xD83D, 0xDE80]),
    Err(InvalidUtf16::new(0, 0xD800))
  );

  // Lone low surrogate at start, middle, and after a valid pair.
  assert_eq!(validate_utf16(&[0xDC00]), Err(InvalidUtf16::new(0, 0xDC00)));
  assert_eq!(
    validate_utf16(&[0x0030, 0x0078, 0xDFFF]),
    Err(InvalidUtf16::new(2, 0xDFFF))
  );
  assert_eq!(
    validate_utf16(&[0xD83D, 0xDE80, 0xDC00]),
    Err(InvalidUtf16::new(2, 0xDC00))
  );

  // Swapped surrogate pair.
  assert_eq!(
    validate_utf16(&[0xDE80, 0xD83D]),
    Err(InvalidUtf16::new(0, 0xDE80))
  );
  assert_eq!(
    decode_utf16_strict(&[0x0031, 0xD800, 0x0032]),
    Err(InvalidUtf16::new(1, 0xD800))
  );
}

#[test]
fn error_predicates_accessors_display_and_source() {
  let utf16 = InvalidUtf16::new(3, 0xD800);
  assert_eq!(utf16.index(), 3);
  assert_eq!(utf16.code_unit(), 0xD800);
  assert!(utf16.to_string().contains("0xD800"));
  assert!(utf16.to_string().contains('3'));
  assert!(utf16.source().is_none());

  let dec_err = ParseError::new(ParseErrorKind::Inexact);
  let cases = [
    WasmError::InvalidJsString,
    WasmError::InvalidBigInt,
    WasmError::InvalidUint8Array,
    WasmError::from(utf16),
    WasmError::from(dec_err),
    WasmError::from(ParseBytesError::Overflow),
    WasmError::from(TryFromSliceError::Length),
    WasmError::Negative,
    WasmError::Overflow,
    WasmError::Zero,
  ];

  for (idx, err) in cases.iter().enumerate() {
    assert!(!err.to_string().is_empty());
    assert_eq!(err.is_invalid_js_string(), idx == 0);
    assert_eq!(err.is_invalid_bigint(), idx == 1);
    assert_eq!(err.is_invalid_uint8_array(), idx == 2);
    assert_eq!(err.is_invalid_utf16(), idx == 3);
    assert_eq!(err.is_parse_decimal(), idx == 4);
    assert_eq!(err.is_parse_bytes(), idx == 5);
    assert_eq!(err.is_slice(), idx == 6);
    assert_eq!(err.is_negative(), idx == 7);
    assert_eq!(err.is_overflow(), idx == 8);
    assert_eq!(err.is_zero(), idx == 9);

    assert_eq!(err.invalid_utf16(), (idx == 3).then_some(utf16));
    assert_eq!(err.parse_decimal_error(), (idx == 4).then_some(dec_err));
    assert_eq!(
      err.parse_bytes_error(),
      (idx == 5).then_some(ParseBytesError::Overflow)
    );
    assert_eq!(
      err.slice_error(),
      (idx == 6).then_some(TryFromSliceError::Length)
    );
    assert_eq!(err.source().is_some(), (3..=6).contains(&idx));
  }
}

#[test]
fn bigint_hex_and_native_helpers_roundtrip_and_errors() {
  fn fmt_uint<B: crate::FitsBits<R>, R: crate::UintRepr>(value: &Uint<B, R>) -> String {
    let mut out = String::new();
    format_uint_core_hex_into(value.repr.inline(Token::new()), B::U32, &mut out).unwrap();
    out
  }

  assert_eq!(fmt_uint(&u0::ZERO), "0x0");
  assert_eq!(fmt_uint(&u1::ONE), "0x1");
  assert_eq!(fmt_uint(&u7::MAX), "0x7f");
  assert_eq!(fmt_uint(&Uint::<U64>::MAX), "0xffffffffffffffff");
  assert_eq!(
    fmt_uint(&Uint::<U128>::MAX),
    "0xffffffffffffffffffffffffffffffff"
  );
  assert_eq!(fmt_uint(&u200::ONE), "0x1");
  assert_eq!(
    fmt_uint(&(u256::from(1u64) << 64u32)),
    "0x10000000000000000"
  );
  assert_eq!(fmt_uint(&u256::MAX), "0x".to_string() + &"f".repeat(64));
  assert_eq!(fmt_uint(&u512::MAX), "0x".to_string() + &"f".repeat(128));
  assert_eq!(fmt_uint(&u4096::MAX), "0x".to_string() + &"f".repeat(1024));

  // Fast-path integer range checks (`<= 64` and `<= 128` bits).
  assert_eq!(uint_from_u64::<U0, [u64; 0]>(0, false), Ok(u0::ZERO));
  assert_eq!(uint_from_u64::<U0, [u64; 0]>(0, true), Err(WasmError::Zero));
  assert_eq!(
    uint_from_u64::<U0, [u64; 0]>(1, false),
    Err(WasmError::Overflow)
  );
  assert_eq!(uint_from_u64::<U12, u16>(4095, false), Ok(Uint::<U12>::MAX));
  assert_eq!(
    uint_from_u64::<U12, u16>(4096, false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    uint_from_u128::<U128, u128>(u128::MAX, true),
    Ok(Uint::<U128>::MAX)
  );
  assert_eq!(uint_from_u128::<U128, u128>(0, true), Err(WasmError::Zero));

  assert_eq!(int_from_i64::<U0, [u64; 0]>(0, false), Ok(i0::ZERO));
  assert_eq!(int_from_i64::<U0, [u64; 0]>(0, true), Err(WasmError::Zero));
  assert_eq!(
    int_from_i64::<U0, [u64; 0]>(-1, false),
    Err(WasmError::Overflow)
  );
  assert_eq!(int_from_i64::<U12, i16>(-2048, true), Ok(Int::<U12>::MIN));
  assert_eq!(int_from_i64::<U12, i16>(2047, true), Ok(Int::<U12>::MAX));
  assert_eq!(
    int_from_i64::<U12, i16>(-2049, false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    int_from_i64::<U12, i16>(2048, false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    int_from_i128::<U128, i128>(i128::MIN, true),
    Ok(Int::<U128>::MIN)
  );
  assert_eq!(
    int_from_i128::<U128, i128>(i128::MAX, true),
    Ok(Int::<U128>::MAX)
  );

  // Radix-16 `BigInt::toString(16)` parsing for unsigned and signed widths.
  assert_eq!(
    parse_bigint_hex_uint::<U0, [u64; 0]>("0", false),
    Ok(u0::ZERO)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U0, [u64; 0]>("0", true),
    Err(WasmError::Zero)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U0, [u64; 0]>("1", false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U0, [u64; 0]>("-1", false),
    Err(WasmError::Negative)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U256, [u64; 4]>(&"f".repeat(64), true),
    Ok(u256::MAX)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U256, [u64; 4]>(&("1".to_string() + &"0".repeat(64)), false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U256, [u64; 4]>("-1", false),
    Err(WasmError::Negative)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U256, [u64; 4]>("-0", false),
    Ok(u256::ZERO)
  );
  assert_eq!(
    parse_bigint_hex_uint::<U256, [u64; 4]>("-0", true),
    Err(WasmError::Zero)
  );
  for bad in ["", "+1", "-", "-0g", "xyz"] {
    assert_eq!(
      parse_bigint_hex_uint::<U256, [u64; 4]>(bad, false),
      Err(WasmError::InvalidBigInt),
      "input {bad:?}"
    );
  }

  let i256_min_hex = "-8".to_string() + &"0".repeat(63);
  let i256_max_hex = "7".to_string() + &"f".repeat(63);
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>(&i256_min_hex, true),
    Ok(i256::MIN)
  );
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>(&i256_max_hex, true),
    Ok(i256::MAX)
  );
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>(&("-8".to_string() + &"0".repeat(62) + "1"), false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>(&("8".to_string() + &"0".repeat(63)), false),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>("0", true),
    Err(WasmError::Zero)
  );
  assert_eq!(
    parse_bigint_hex_int::<U256, [u64; 4]>("+1", false),
    Err(WasmError::InvalidBigInt)
  );

  // 4096-bit and 200-bit non-power-of-two widths.
  assert_eq!(
    parse_bigint_hex_int::<crate::typenum::U200, [u64; 4]>(
      &("-8".to_string() + &"0".repeat(49)),
      true
    ),
    Ok(i200::MIN)
  );
  assert_eq!(
    parse_bigint_hex_int::<crate::typenum::U512, [u64; 8]>(
      &("-8".to_string() + &"0".repeat(127)),
      true
    ),
    Ok(i512::MIN)
  );
  assert_eq!(
    parse_bigint_hex_int::<U4096, [u64; 64]>(&("-8".to_string() + &"0".repeat(1023)), true),
    Ok(i4096::MIN)
  );

  // 65536-bit boxed integer roundtrip via heap storage.
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type U65536Box = Uint<U65536, Box<[u64; 1024]>>;
    type I65536Box = Int<U65536, Box<[u64; 1024]>>;

    let max_u = U65536Box::max_value();
    let hex_u = fmt_uint(&max_u);
    assert_eq!(hex_u.len(), 2 + 16_384);
    assert_eq!(
      parse_bigint_hex_uint::<U65536, Box<[u64; 1024]>>(&hex_u[2..], true),
      Ok(max_u)
    );

    let min_i = I65536Box::min_value();
    let min_i_hex = "-8".to_string() + &"0".repeat(16_383);
    assert_eq!(
      parse_bigint_hex_int::<U65536, Box<[u64; 1024]>>(&min_i_hex, true),
      Ok(min_i)
    );
  }
}

#[test]
fn fixed_bits_be_slice_roundtrips_and_errors() {
  assert_eq!(fixed_bits_from_be_slice::<U0, [u64; 0]>(&[]), Ok(b0::ZERO));
  assert_eq!(
    fixed_bits_from_be_slice::<U0, [u64; 0]>(&[0]),
    Err(TryFromSliceError::Length)
  );

  assert_eq!(
    fixed_bits_from_be_slice::<crate::typenum::U1, u8>(&[1]),
    Ok(b1::from_uint(u1::ONE))
  );
  assert_eq!(
    fixed_bits_from_be_slice::<crate::typenum::U1, u8>(&[2]),
    Err(TryFromSliceError::Overflow)
  );

  assert_eq!(
    fixed_bits_from_be_slice::<U12, u16>(&[0x0f, 0xff]),
    Ok(FixedBits::<U12>::from_uint(Uint::<U12>::MAX))
  );
  assert_eq!(
    fixed_bits_from_be_slice::<U12, u16>(&[0x10, 0x00]),
    Err(TryFromSliceError::Overflow)
  );
  assert_eq!(
    fixed_bits_from_be_slice::<U12, u16>(&[0x0f]),
    Err(TryFromSliceError::Length)
  );

  let raw32 = [0xde, 0xad, 0xbe, 0xef];
  assert_eq!(
    fixed_bits_from_be_slice::<crate::typenum::U32, u32>(&raw32),
    Ok("0xdeadbeef".parse::<b32>().unwrap())
  );

  let raw256 = [0xaa; 32];
  assert_eq!(
    fixed_bits_from_be_slice::<U256, [u64; 4]>(&raw256)
      .unwrap()
      .to_be_bytes(),
    raw256
  );

  let raw4096 = vec![0x5a; 512];
  assert_eq!(
    fixed_bits_from_be_slice::<U4096, [u64; 64]>(&raw4096)
      .unwrap()
      .to_be_bytes()
      .as_slice(),
    raw4096.as_slice()
  );
}

#[test]
fn parse_exact_generic_covers_inline_and_heap_storages() {
  type Price = Decimal<U10, U8>;
  type UnsignedPrice = Decimal<U10, U8, u64>;

  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("64250.50000"),
    Ok(("64250.5".parse::<Price>().unwrap(), Some(5)))
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("-0.00"),
    Ok((Price::ZERO, Some(2)))
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("0e-65536"),
    Ok((Price::ZERO, None))
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, u64>("-0.0")
      .unwrap_err()
      .kind(),
    ParseErrorKind::Negative
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, u64>("12.34").unwrap().0,
    "12.34".parse::<UnsignedPrice>().unwrap()
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("NaN")
      .unwrap_err()
      .kind(),
    ParseErrorKind::NotFinite
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("1.000000001")
      .unwrap_err()
      .kind(),
    ParseErrorKind::Inexact
  );
  assert_eq!(
    parse_exact_generic::<U10, U8, i64>("10000000000")
      .unwrap_err()
      .kind(),
    ParseErrorKind::OutOfRange
  );

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
    type RcDec = Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>;

    let (boxed, scale) =
      parse_exact_generic::<U60, U18, Uint<U320, Box<[u64; 5]>>>("18.44674407370955162100")
        .unwrap();
    assert_eq!(scale, Some(20));
    assert_eq!(boxed.to_string(), "18.446744073709551621");
    let _typed: BoxDec = boxed;

    let (rced, rc_scale) =
      parse_exact_generic::<U60, U18, Uint<U320, Rc<[u64; 5]>>>("0.0000").unwrap();
    assert_eq!(rc_scale, Some(4));
    assert_eq!(rced.to_string(), "0");
    let _typed: RcDec = rced;
  }

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  {
    let (arced, _) =
      parse_exact_generic::<U60, U18, Uint<U320, Arc<[u64; 5]>>>("123456789.0123456789").unwrap();
    assert_eq!(arced.to_string(), "123456789.0123456789");
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    let (tarced, _) =
      parse_exact_generic::<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>("42.5").unwrap();
    assert_eq!(tarced.to_string(), "42.5");
  }
}

#[test]
fn trait_conversions_compile_across_types_wrappers_and_storages() {
  fn assert_from<Src, Dst: From<Src>>() {}
  fn assert_roundtrip<T, Js>()
  where
    Js: for<'a> From<&'a T> + From<T>,
    T: for<'a> TryFrom<&'a Js, Error = WasmError> + TryFrom<Js, Error = WasmError>,
  {
  }

  // Errors convert into `JsError` and `JsValue`.
  assert_from::<InvalidUtf16, JsError>();
  assert_from::<InvalidUtf16, JsValue>();
  assert_from::<WasmError, JsError>();
  assert_from::<WasmError, JsValue>();

  // Decimals, Scaled, Rounded.
  assert_roundtrip::<Decimal<U10, U8>, JsString>();
  assert_roundtrip::<Decimal<U4, U2, u32>, JsString>();
  assert_roundtrip::<Decimal<U60, U18, u320>, JsString>();
  assert_roundtrip::<Decimal<U60, U18, Uint<U320, [u64; 5]>>, JsString>();
  assert_roundtrip::<Scaled<Decimal<U10, U8>>, JsString>();
  assert_roundtrip::<Rounded<Decimal<U10, U8>, HalfEven>, JsString>();
  assert_roundtrip::<Rounded<Scaled<Decimal<U10, U8>>, HalfUp>, JsString>();

  // Integers & NonZero integers.
  assert_roundtrip::<u0, BigInt>();
  assert_roundtrip::<i0, BigInt>();
  assert_roundtrip::<u1, BigInt>();
  assert_roundtrip::<i1, BigInt>();
  assert_roundtrip::<u7, BigInt>();
  assert_roundtrip::<i7, BigInt>();
  assert_roundtrip::<Uint<U64>, BigInt>();
  assert_roundtrip::<Int<U64>, BigInt>();
  assert_roundtrip::<Uint<U128>, BigInt>();
  assert_roundtrip::<Int<U128>, BigInt>();
  assert_roundtrip::<u256, BigInt>();
  assert_roundtrip::<i256, BigInt>();
  assert_roundtrip::<NonZeroU7, BigInt>();
  assert_roundtrip::<NonZeroI7, BigInt>();
  assert_roundtrip::<NonZeroUint<U256>, BigInt>();
  assert_roundtrip::<NonZeroInt<U256>, BigInt>();

  // FixedBytes, FixedBits, FixedHash.
  assert_roundtrip::<FixedBytes<U0>, Uint8Array>();
  assert_roundtrip::<FixedBytes<U12>, Uint8Array>();
  assert_roundtrip::<B32, Uint8Array>();
  assert_roundtrip::<B160, Uint8Array>();
  assert_roundtrip::<B256, Uint8Array>();
  assert_roundtrip::<b0, Uint8Array>();
  assert_roundtrip::<b32, Uint8Array>();
  assert_roundtrip::<b256, Uint8Array>();
  assert_roundtrip::<b4096, Uint8Array>();
  assert_roundtrip::<FixedHash<U0>, JsString>();
  assert_roundtrip::<FixedHash<U160, [u8; 20]>, JsString>();
  assert_roundtrip::<H160, JsString>();
  assert_roundtrip::<H256, JsString>();

  // Wrapping & Saturating transparent delegation.
  assert_roundtrip::<Wrapping<Decimal<U10, U8>>, JsString>();
  assert_roundtrip::<Saturating<Scaled<Decimal<U10, U8>>>, JsString>();
  assert_roundtrip::<Wrapping<Rounded<Decimal<U10, U8>, HalfEven>>, JsString>();
  assert_roundtrip::<Saturating<Rounded<Scaled<Decimal<U10, U8>>, HalfUp>>, JsString>();
  assert_roundtrip::<Wrapping<u256>, BigInt>();
  assert_roundtrip::<Saturating<i256>, BigInt>();
  assert_roundtrip::<Wrapping<NonZeroUint<U256>>, BigInt>();
  assert_roundtrip::<Saturating<NonZeroInt<U256>>, BigInt>();
  assert_roundtrip::<Wrapping<B256>, Uint8Array>();
  assert_roundtrip::<Saturating<b256>, Uint8Array>();
  assert_roundtrip::<Wrapping<H160>, JsString>();
  assert_roundtrip::<Saturating<H256>, JsString>();

  // Inherent `FixedHash` `Uint8Array` helpers exist with the expected signatures.
  let _: fn(&H160) -> Uint8Array = H160::to_uint8_array;
  let _: fn(&Uint8Array) -> Result<H160, TryFromSliceError> = H160::try_from_uint8_array;

  // Heap storages under `std` / `alloc`.
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    assert_roundtrip::<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>, JsString>();
    assert_roundtrip::<Scaled<Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>>, JsString>();
    assert_roundtrip::<Uint<U256, Box<[u64; 4]>>, BigInt>();
    assert_roundtrip::<Int<U256, Rc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<NonZeroUint<U256, Box<[u64; 4]>>, BigInt>();
    assert_roundtrip::<NonZeroInt<U256, Rc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<FixedBytes<U256, Box<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedBits<U256, Rc<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedHash<U160, Box<[u8; 20]>>, JsString>();
    assert_roundtrip::<FixedHash<U160, Rc<[u8; 20]>>, JsString>();
  }

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  {
    assert_roundtrip::<Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>, JsString>();
    assert_roundtrip::<Uint<U256, Arc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<Int<U256, Arc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<FixedBytes<U256, Arc<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedBits<U256, Arc<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedHash<U160, Arc<[u8; 20]>>, JsString>();
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    assert_roundtrip::<Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>, JsString>();
    assert_roundtrip::<Uint<U256, triomphe::Arc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<Int<U256, triomphe::Arc<[u64; 4]>>, BigInt>();
    assert_roundtrip::<FixedBytes<U256, triomphe::Arc<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedBits<U256, triomphe::Arc<[u64; 4]>>, Uint8Array>();
    assert_roundtrip::<FixedHash<U160, triomphe::Arc<[u8; 20]>>, JsString>();
  }
}
