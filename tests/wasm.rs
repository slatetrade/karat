//! WebAssembly integration tests executing against a JavaScript runtime via `wasm-bindgen-test`.

#![cfg(all(feature = "wasm", target_arch = "wasm32"))]

#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;

use js_sys::{BigInt, Error as JsRuntimeError, JsString, Uint8Array};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use karat::typenum::{U160, U320};
use karat::{
  B32, B160, B256, B520, B2048, Decimal, FixedBits, FixedBytes, FixedHash, H1, H160, H256, H512,
  H520, H2048, HalfEven, HalfUp, Int, InvalidUtf16, NonZeroI7, NonZeroInt, NonZeroU7, NonZeroUint,
  ParseBytesError, ParseErrorKind, Rounded, Saturating, Scaled, TryFromSliceError, Uint, WasmError,
  Wrapping, b0, b1, b32, b256, b4096, h, i0, i1, i7, i200, i256, i512, i4096,
  typenum::{U0, U1, U8, U9, U10, U12, U18, U60, U64, U65, U128, U256, U308, U4096, U8192},
  u0, u1, u7, u200, u256, u320, u512, u1024, u4096,
  wasm::js_string_to_string,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use karat::{FixedInteger, typenum::U65536, web3::BoxedBloom};
use wasm_bindgen::{JsCast, JsError, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn js_string_utf16_strict_validation() {
  assert_eq!(js_string_to_string(&JsString::from("")), Ok(String::new()));
  assert_eq!(
    js_string_to_string(&JsString::from("123.45")),
    Ok(String::from("123.45"))
  );

  // Valid surrogate pair: "1🚀" = [0x0031, 0xD83D, 0xDE80].
  let valid_pair = JsString::from_char_code(&[0x0031, 0xD83D, 0xDE80]);
  assert_eq!(js_string_to_string(&valid_pair), Ok(String::from("1🚀")));

  // Long well-formed string (> 520 code units).
  let long = "a".repeat(600);
  assert_eq!(
    js_string_to_string(&JsString::from(long.as_str())),
    Ok(long)
  );

  // Lone high surrogate.
  let lone_high = JsString::from_char_code(&[0x0031, 0xD800]);
  assert_eq!(
    js_string_to_string(&lone_high),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(1, 0xD800)))
  );

  // Lone low surrogate.
  let lone_low = JsString::from_char_code(&[0xDC00]);
  assert_eq!(
    js_string_to_string(&lone_low),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(0, 0xDC00)))
  );

  // Swapped surrogate pair.
  let swapped = JsString::from_char_code(&[0xDE80, 0xD83D]);
  assert_eq!(
    js_string_to_string(&swapped),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(0, 0xDE80)))
  );

  // Trailing lone surrogate after a valid pair.
  let trailing = JsString::from_char_code(&[0xD83D, 0xDE80, 0xD801]);
  assert_eq!(
    js_string_to_string(&trailing),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(2, 0xD801)))
  );

  // Non-string JsValue cast via unchecked_ref returns InvalidJsString instead of throwing.
  let num_val = JsValue::from_f64(12.5);
  let fake_str: &JsString = num_val.unchecked_ref();
  assert_eq!(
    js_string_to_string(fake_str),
    Err(WasmError::InvalidJsString)
  );
}

#[wasm_bindgen_test]
fn decimal_scaled_and_rounded_js_string_roundtrips_and_errors() {
  type Price = Decimal<U10, U8>;
  type UnsignedPrice = Decimal<U10, U9, u64>;
  type TokenAmount = Decimal<U60, U18, u320>;
  type WideMax = Decimal<U308, U0, u1024>;

  for text in [
    "0",
    "64250.5",
    "-1234567890.12345678",
    "9999999999.99999999",
    "-9999999999.99999999",
  ] {
    let val: Price = text.parse().unwrap();
    let js_ref = JsString::from(&val);
    let js_owned = JsString::from(val);
    assert_eq!(js_ref, text);
    assert_eq!(js_owned, text);
    assert_eq!(Price::try_from(&js_ref), Ok(val));
    assert_eq!(Price::try_from(js_owned), Ok(val));
  }

  // Unsigned storage accepts non-negative and rejects `-0` and `-1`.
  let u_val: UnsignedPrice = "9999999999.999999999".parse().unwrap();
  let u_js = JsString::from(&u_val);
  assert_eq!(u_js, "9999999999.999999999");
  assert_eq!(UnsignedPrice::try_from(&u_js), Ok(u_val));
  assert_eq!(
    UnsignedPrice::try_from(&JsString::from("-0"))
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::Negative
  );

  // Wide 78-digit and 308-digit decimals preserve full precision (no IEEE-754 loss).
  let token: TokenAmount = "18446744073709551621.123456789012345678".parse().unwrap();
  let token_js = JsString::from(&token);
  assert_eq!(token_js, "18446744073709551621.123456789012345678");
  assert_eq!(TokenAmount::try_from(&token_js), Ok(token));

  let max308 = WideMax::MAX;
  let max308_js = JsString::from(&max308);
  assert_eq!(max308_js, "9".repeat(308).as_str());
  assert_eq!(WideMax::try_from(&max308_js), Ok(max308));

  // `Scaled` preserves trailing zeros, including scales > FRACTION and > 64 and inputs > 520 chars.
  type ScaledPrice = Scaled<Price>;
  let scaled: ScaledPrice = "64250.50000".parse().unwrap();
  let scaled_js = JsString::from(&scaled);
  assert_eq!(scaled_js, "64250.50000");
  let back = ScaledPrice::try_from(&scaled_js).unwrap();
  assert_eq!(back, scaled);
  assert_eq!(back.scale(), 5);

  let long_zeros = format!("0.{}", "0".repeat(100));
  let long_scaled = ScaledPrice::try_from(&JsString::from(long_zeros.as_str())).unwrap();
  assert_eq!(long_scaled.scale(), 100);
  assert_eq!(JsString::from(&long_scaled), long_zeros.as_str());

  let very_long_zeros = format!("0.{}", "0".repeat(600));
  let very_long = ScaledPrice::try_from(&JsString::from(very_long_zeros.as_str())).unwrap();
  assert_eq!(very_long.scale(), 600);
  assert_eq!(JsString::from(very_long), very_long_zeros.as_str());

  assert_eq!(
    ScaledPrice::try_from(&JsString::from("0e-65536"))
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::ScaleTooLarge
  );

  // `Rounded` delegates transparently.
  type RDec = Rounded<Price, HalfEven>;
  type RScaled = Rounded<ScaledPrice, HalfUp>;
  let rdec = RDec::new("12.34".parse().unwrap());
  assert_eq!(JsString::from(&rdec), "12.34");
  assert_eq!(RDec::try_from(&JsString::from("12.34")), Ok(rdec));
  assert_eq!(RDec::try_from(JsString::from("12.34")), Ok(rdec));
  let rscaled = RScaled::new("12.3400".parse().unwrap());
  assert_eq!(JsString::from(&rscaled), "12.3400");
  let rscaled_back = RScaled::try_from(&JsString::from("12.3400")).unwrap();
  assert_eq!(rscaled_back, rscaled);
  assert_eq!(rscaled_back.as_inner().scale(), 4);

  // Strict UTF-16 & parse errors on `Decimal`.
  let bad_utf16 = JsString::from_char_code(&[0x0031, 0x0032, 0xD800]);
  assert_eq!(
    Price::try_from(&bad_utf16),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(2, 0xD800)))
  );
  // Lone surrogate even after valid non-ASCII characters still reports InvalidUtf16.
  let non_ascii_bad_utf16 = JsString::from_char_code(&[0xD83D, 0xDE80, 0xDC00]);
  assert_eq!(
    Price::try_from(&non_ascii_bad_utf16),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(2, 0xDC00)))
  );
  // Valid non-ASCII Unicode fails with InvalidSyntax (not InvalidUtf16).
  let valid_emoji = JsString::from_char_code(&[0x0031, 0xD83D, 0xDE80]);
  assert_eq!(
    Price::try_from(&valid_emoji)
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::InvalidSyntax
  );

  // Non-string JS Number rejected cleanly (zero lossy coercion).
  let num = JsValue::from_f64(0.1);
  assert_eq!(
    Price::try_from(num.unchecked_ref::<JsString>()),
    Err(WasmError::InvalidJsString)
  );
  assert_eq!(
    Price::try_from(&JsString::from(""))
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::Empty
  );
  for nf in ["NaN", "Infinity", "-inf"] {
    assert_eq!(
      Price::try_from(&JsString::from(nf))
        .unwrap_err()
        .parse_decimal_error()
        .unwrap()
        .kind(),
      ParseErrorKind::NotFinite
    );
  }
  assert_eq!(
    Price::try_from(&JsString::from("1.000000001"))
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::Inexact
  );
  assert_eq!(
    Price::try_from(&JsString::from("10000000000"))
      .unwrap_err()
      .parse_decimal_error()
      .unwrap()
      .kind(),
    ParseErrorKind::OutOfRange
  );
}

#[wasm_bindgen_test]
fn integers_and_nonzero_bigint_roundtrips_and_errors() {
  // Zero-bit integers.
  assert_eq!(BigInt::from(&u0::ZERO), BigInt::from(0u64));
  assert_eq!(BigInt::from(&i0::ZERO), BigInt::from(0i64));
  assert_eq!(u0::try_from(&BigInt::from(0u64)), Ok(u0::ZERO));
  assert_eq!(i0::try_from(&BigInt::from(0i64)), Ok(i0::ZERO));
  assert_eq!(u0::try_from(&BigInt::from(1u64)), Err(WasmError::Overflow));
  assert_eq!(u0::try_from(&BigInt::from(-1i64)), Err(WasmError::Negative));
  assert_eq!(i0::try_from(&BigInt::from(1i64)), Err(WasmError::Overflow));
  assert_eq!(i0::try_from(&BigInt::from(-1i64)), Err(WasmError::Overflow));

  // Sub-byte & 1-bit integers and NonZero types.
  assert_eq!(BigInt::from(&u1::ONE), BigInt::from(1u64));
  assert_eq!(u1::try_from(BigInt::from(1u64)), Ok(u1::ONE));
  assert_eq!(u1::try_from(BigInt::from(2u64)), Err(WasmError::Overflow));
  assert_eq!(BigInt::from(&i1::MIN), BigInt::from(-1i64));
  assert_eq!(i1::try_from(&BigInt::from(-1i64)), Ok(i1::MIN));
  assert_eq!(i1::try_from(&BigInt::from(1i64)), Err(WasmError::Overflow));
  assert_eq!(i1::try_from(&BigInt::from(-2i64)), Err(WasmError::Overflow));

  assert_eq!(u7::try_from(&BigInt::from(127u64)), Ok(u7::MAX));
  assert_eq!(
    u7::try_from(&BigInt::from(128u64)),
    Err(WasmError::Overflow)
  );
  assert_eq!(u7::try_from(&BigInt::from(-1i64)), Err(WasmError::Negative));
  assert_eq!(i7::try_from(&BigInt::from(-64i64)), Ok(i7::MIN));
  assert_eq!(i7::try_from(&BigInt::from(63i64)), Ok(i7::MAX));
  assert_eq!(
    i7::try_from(&BigInt::from(-65i64)),
    Err(WasmError::Overflow)
  );
  assert_eq!(i7::try_from(&BigInt::from(64i64)), Err(WasmError::Overflow));

  let nzu7 = NonZeroU7::new(u7::new(42)).unwrap();
  assert_eq!(BigInt::from(&nzu7), BigInt::from(42u64));
  assert_eq!(NonZeroU7::try_from(&BigInt::from(42u64)), Ok(nzu7));
  assert_eq!(
    NonZeroU7::try_from(&BigInt::from(0u64)),
    Err(WasmError::Zero)
  );
  assert_eq!(
    NonZeroU7::try_from(&BigInt::from(-1i64)),
    Err(WasmError::Negative)
  );
  let nzi7 = NonZeroI7::new(i7::MIN).unwrap();
  assert_eq!(BigInt::from(nzi7), BigInt::from(-64i64));
  assert_eq!(NonZeroI7::try_from(BigInt::from(-64i64)), Ok(nzi7));
  assert_eq!(
    NonZeroI7::try_from(BigInt::from(0i64)),
    Err(WasmError::Zero)
  );

  // 64-bit, 65-bit, and 128-bit boundaries.
  assert_eq!(BigInt::from(&Uint::<U64>::MAX), BigInt::from(u64::MAX));
  assert_eq!(
    Uint::<U64>::try_from(&BigInt::from(u64::MAX)),
    Ok(Uint::<U64>::MAX)
  );
  assert_eq!(
    Uint::<U64>::try_from(&(BigInt::from(u64::MAX) + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );
  assert_eq!(BigInt::from(&Int::<U64>::MIN), BigInt::from(i64::MIN));
  assert_eq!(
    Int::<U64>::try_from(&BigInt::from(i64::MIN)),
    Ok(Int::<U64>::MIN)
  );
  assert_eq!(
    Int::<U64>::try_from(&(BigInt::from(i64::MIN) - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  let u65_max = Uint::<U65>::MAX;
  let u65_bi = BigInt::from(&u65_max);
  assert_eq!(Uint::<U65>::try_from(&u65_bi), Ok(u65_max));
  assert_eq!(
    Uint::<U65>::try_from(&(u65_bi + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );
  let i65_min = Int::<U65>::MIN;
  let i65_bi = BigInt::from(&i65_min);
  assert_eq!(Int::<U65>::try_from(&i65_bi), Ok(i65_min));
  assert_eq!(
    Int::<U65>::try_from(&(i65_bi - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  assert_eq!(BigInt::from(&Uint::<U128>::MAX), BigInt::from(u128::MAX));
  assert_eq!(
    Uint::<U128>::try_from(&BigInt::from(u128::MAX)),
    Ok(Uint::<U128>::MAX)
  );
  assert_eq!(
    Uint::<U128>::try_from(&(BigInt::from(u128::MAX) + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );
  assert_eq!(BigInt::from(&Int::<U128>::MIN), BigInt::from(i128::MIN));
  assert_eq!(
    Int::<U128>::try_from(&BigInt::from(i128::MIN)),
    Ok(Int::<U128>::MIN)
  );
  assert_eq!(
    Int::<U128>::try_from(&(BigInt::from(i128::MIN) - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  // Wide integers: small values (fast paths), 2^63/2^64/2^127/2^128 boundaries, and MIN/MAX
  // across 200/256/512/4096 bits.
  for small in [0i64, 1, -1, 42, -42, i64::MAX, i64::MIN] {
    let val = i256::from(small);
    let bi = BigInt::from(&val);
    assert_eq!(bi, BigInt::from(small));
    assert_eq!(i256::try_from(&bi), Ok(val));
  }
  for small128 in [i128::MIN, i128::MAX, -(1i128 << 63), 1i128 << 63] {
    let val = i256::from(small128);
    let bi = BigInt::from(&val);
    assert_eq!(bi, BigInt::from(small128));
    assert_eq!(i256::try_from(&bi), Ok(val));
  }
  for small_u in [0u128, 1, u128::from(u64::MAX), 1u128 << 64, u128::MAX] {
    let val = u256::from(small_u);
    let bi = BigInt::from(&val);
    assert_eq!(bi, BigInt::from(small_u));
    assert_eq!(u256::try_from(&bi), Ok(val));
  }

  // `u200`, `i200`, `u256`, `i256`, `u512`, `i512`, `u4096`, `i4096` exact MIN/MAX roundtrips.
  let u200_bi = BigInt::from(&u200::MAX);
  assert_eq!(u200::try_from(&u200_bi), Ok(u200::MAX));
  assert_eq!(
    u200::try_from(&(u200_bi + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );

  let i200_bi = BigInt::from(&i200::MIN);
  assert_eq!(i200::try_from(&i200_bi), Ok(i200::MIN));
  assert_eq!(
    i200::try_from(&(i200_bi - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  let u256_max_bi = BigInt::from(&u256::MAX);
  assert_eq!(u256_max_bi.to_string(16).unwrap(), "f".repeat(64).as_str());
  assert_eq!(u256::try_from(&u256_max_bi), Ok(u256::MAX));
  assert_eq!(
    u256::try_from(&(u256_max_bi + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );
  assert_eq!(
    u256::try_from(&BigInt::from(-1i64)),
    Err(WasmError::Negative)
  );

  let i256_min_bi = BigInt::from(&i256::MIN);
  assert_eq!(
    i256_min_bi.to_string(16).unwrap(),
    format!("-8{}", "0".repeat(63)).as_str()
  );
  assert_eq!(i256::try_from(&i256_min_bi), Ok(i256::MIN));
  assert_eq!(
    i256::try_from(&(i256_min_bi - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );
  let i256_max_bi = BigInt::from(&i256::MAX);
  assert_eq!(i256::try_from(&i256_max_bi), Ok(i256::MAX));
  assert_eq!(
    i256::try_from(&(i256_max_bi + BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  // `NonZeroUint<U256>` & `NonZeroInt<U256>`.
  let nzu256 = NonZeroUint::<U256>::new(u256::MAX).unwrap();
  let nzu256_bi = BigInt::from(&nzu256);
  assert_eq!(NonZeroUint::<U256>::try_from(&nzu256_bi), Ok(nzu256));
  assert_eq!(
    NonZeroUint::<U256>::try_from(&BigInt::from(0u64)),
    Err(WasmError::Zero)
  );
  assert_eq!(
    NonZeroUint::<U256>::try_from(&BigInt::from(-5i64)),
    Err(WasmError::Negative)
  );

  let nzi256 = NonZeroInt::<U256>::new(i256::MIN).unwrap();
  let nzi256_bi = BigInt::from(&nzi256);
  assert_eq!(NonZeroInt::<U256>::try_from(&nzi256_bi), Ok(nzi256));
  assert_eq!(
    NonZeroInt::<U256>::try_from(&BigInt::from(0i64)),
    Err(WasmError::Zero)
  );

  // 512-bit and 4096-bit wide roundtrips (4096 bits exercises the String heap hex path).
  assert_eq!(u512::try_from(BigInt::from(u512::MAX)), Ok(u512::MAX));
  assert_eq!(i512::try_from(BigInt::from(i512::MIN)), Ok(i512::MIN));
  assert_eq!(u4096::try_from(BigInt::from(&u4096::MAX)), Ok(u4096::MAX));
  assert_eq!(i4096::try_from(BigInt::from(&i4096::MIN)), Ok(i4096::MIN));

  // Huge BigInt (1n << 100_000n) rejected by early length guard.
  let huge = BigInt::from(1u64) << BigInt::from(100_000u32);
  assert_eq!(u256::try_from(&huge), Err(WasmError::Overflow));
  assert_eq!(i256::try_from(&huge), Err(WasmError::Overflow));
  let neg_huge = -huge;
  assert_eq!(u256::try_from(&neg_huge), Err(WasmError::Negative));
  assert_eq!(i256::try_from(&neg_huge), Err(WasmError::Overflow));

  // Non-BigInt JS Number rejected cleanly (zero lossy coercion).
  let num = JsValue::from_f64(42.0);
  let fake_bi: &BigInt = num.unchecked_ref();
  assert_eq!(u256::try_from(fake_bi), Err(WasmError::InvalidBigInt));
  assert_eq!(i256::try_from(fake_bi), Err(WasmError::InvalidBigInt));
  assert_eq!(u7::try_from(fake_bi), Err(WasmError::InvalidBigInt));
  assert_eq!(i7::try_from(fake_bi), Err(WasmError::InvalidBigInt));
}

#[wasm_bindgen_test]
fn fixed_bytes_and_fixed_bits_uint8_array_roundtrips_and_errors() {
  // Zero-bit `FixedBytes` and `FixedBits`.
  let z_bytes = FixedBytes::<U0>::ZERO;
  let z_arr = Uint8Array::from(&z_bytes);
  assert_eq!(z_arr.length(), 0);
  assert_eq!(FixedBytes::<U0>::try_from(&z_arr), Ok(z_bytes));
  assert_eq!(
    FixedBytes::<U0>::try_from(&Uint8Array::new_from_slice(&[0])),
    Err(WasmError::Slice(TryFromSliceError::Length))
  );

  let z_bits = b0::ZERO;
  let zb_arr = Uint8Array::from(&z_bits);
  assert_eq!(zb_arr.length(), 0);
  assert_eq!(b0::try_from(&zb_arr), Ok(z_bits));
  assert_eq!(
    b0::try_from(&Uint8Array::new_from_slice(&[0])),
    Err(WasmError::Slice(TryFromSliceError::Length))
  );

  // Partial-byte widths (`U1`, `U12`) reject non-zero unused top bits.
  let one_byte = FixedBytes::<U1>::try_from_slice(&[1]).unwrap();
  assert_eq!(Uint8Array::from(&one_byte).to_vec(), vec![1]);
  assert_eq!(
    FixedBytes::<U1>::try_from(&Uint8Array::new_from_slice(&[2])),
    Err(WasmError::Slice(TryFromSliceError::Overflow))
  );

  let fb12 = FixedBytes::<U12>::try_from_slice(&[0x0f, 0xaa]).unwrap();
  assert_eq!(
    FixedBytes::<U12>::try_from(&Uint8Array::from(&fb12)),
    Ok(fb12)
  );
  assert_eq!(
    FixedBytes::<U12>::try_from(&Uint8Array::new_from_slice(&[0x10, 0x00])),
    Err(WasmError::Slice(TryFromSliceError::Overflow))
  );
  assert_eq!(
    FixedBytes::<U12>::try_from(&Uint8Array::new_from_slice(&[0x0f])),
    Err(WasmError::Slice(TryFromSliceError::Length))
  );

  let bits12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0x0faa));
  assert_eq!(
    FixedBits::<U12>::try_from(&Uint8Array::from(&bits12)),
    Ok(bits12)
  );
  assert_eq!(
    FixedBits::<U12>::try_from(&Uint8Array::new_from_slice(&[0x10, 0x00])),
    Err(WasmError::Slice(TryFromSliceError::Overflow))
  );
  assert_eq!(
    b1::try_from(&Uint8Array::new_from_slice(&[2])),
    Err(WasmError::Slice(TryFromSliceError::Overflow))
  );

  // Native (`B32`/`b32`), `[u8; N]` (`B160`/`B520`), `[u64; N]` (`B256`/`b256`/`B2048`/`b4096`),
  // and `> 512`-byte fallback (`U8192` = 1024 bytes).
  let sel = B32::from_be_bytes([0xa9, 0x05, 0x9c, 0xbb]);
  let sel_arr = Uint8Array::from(&sel);
  assert_eq!(sel_arr.to_vec(), vec![0xa9, 0x05, 0x9c, 0xbb]);
  assert_eq!(B32::try_from(sel_arr), Ok(sel));

  let addr = B160::repeat_byte(0x42);
  let addr_arr = Uint8Array::from(&addr);
  assert_eq!(addr_arr.to_vec(), vec![0x42; 20]);
  assert_eq!(B160::try_from(&addr_arr), Ok(addr));

  let hash = B256::repeat_byte(0xde);
  assert_eq!(B256::try_from(&Uint8Array::from(&hash)), Ok(hash));

  let sig = B520::repeat_byte(0x1b);
  assert_eq!(B520::try_from(&Uint8Array::from(&sig)), Ok(sig));

  let bloom = B2048::repeat_byte(0xa5);
  assert_eq!(B2048::try_from(&Uint8Array::from(&bloom)), Ok(bloom));

  let raw_1024 = vec![0x3c; 1024];
  let fb8192 = FixedBytes::<U8192, [u64; 128]>::try_from_slice(&raw_1024).unwrap();
  let fb8192_arr = Uint8Array::from(&fb8192);
  assert_eq!(fb8192_arr.to_vec(), raw_1024);
  assert_eq!(
    FixedBytes::<U8192, [u64; 128]>::try_from(&fb8192_arr),
    Ok(fb8192)
  );

  let b32_val: b32 = "0xdeadbeef".parse().unwrap();
  assert_eq!(b32::try_from(&Uint8Array::from(&b32_val)), Ok(b32_val));

  let b256_arr = Uint8Array::new_from_slice(&[0x77; 32]);
  let b256_val = b256::try_from(&b256_arr).unwrap();
  assert_eq!(Uint8Array::from(&b256_val).to_vec(), vec![0x77; 32]);

  let b4096_arr = Uint8Array::new_from_slice(&[0x55; 512]);
  let b4096_val = b4096::try_from(&b4096_arr).unwrap();
  assert_eq!(Uint8Array::from(&b4096_val).to_vec(), vec![0x55; 512]);

  let b8192_arr = Uint8Array::new_from_slice(&raw_1024);
  let b8192_val = FixedBits::<U8192, [u64; 128]>::try_from(&b8192_arr).unwrap();
  assert_eq!(Uint8Array::from(&b8192_val).to_vec(), raw_1024);

  // Non-Uint8Array value rejected cleanly.
  let str_val = JsValue::from_str("0xdeadbeef");
  let fake_arr: &Uint8Array = str_val.unchecked_ref();
  assert_eq!(B32::try_from(fake_arr), Err(WasmError::InvalidUint8Array));
  assert_eq!(b32::try_from(fake_arr), Err(WasmError::InvalidUint8Array));
}

#[wasm_bindgen_test]
fn fixed_hash_js_string_and_uint8_array_helpers() {
  // Zero-bit hash formats as `"0x"` and empty `Uint8Array`.
  let h0 = FixedHash::<U0>::ZERO;
  assert_eq!(JsString::from(&h0), "0x");
  assert_eq!(FixedHash::<U0>::try_from(&JsString::from("0x")), Ok(h0));
  assert_eq!(FixedHash::<U0>::try_from(&JsString::from("0X")), Ok(h0));
  assert_eq!(h0.to_uint8_array().length(), 0);
  assert_eq!(
    FixedHash::<U0>::try_from_uint8_array(&h0.to_uint8_array()),
    Ok(h0)
  );

  // `H1`, `H160`, `H256`, `H512`, `H520`, `H2048`, and `U4096` (> 256 B heap hex).
  let h1 = H1::try_from_slice(&[1]).unwrap();
  assert_eq!(JsString::from(&h1), "0x01");
  assert_eq!(H1::try_from(&JsString::from("0x01")), Ok(h1));
  assert_eq!(
    H1::try_from(&JsString::from("0x02")),
    Err(WasmError::ParseBytes(ParseBytesError::Overflow))
  );
  assert_eq!(
    H1::try_from_uint8_array(&Uint8Array::new_from_slice(&[2])),
    Err(TryFromSliceError::Overflow)
  );

  let addr: H160 = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let addr_js = JsString::from(&addr);
  assert_eq!(addr_js, "0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
  assert_eq!(H160::try_from(&addr_js), Ok(addr));
  // Mixed-case & `0X` prefix accepted.
  assert_eq!(
    H160::try_from(JsString::from("0Xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045")),
    Ok(addr)
  );

  // `to_uint8_array` / `try_from_uint8_array`.
  let addr_arr = addr.to_uint8_array();
  assert_eq!(addr_arr.length(), 20);
  assert_eq!(H160::try_from_uint8_array(&addr_arr), Ok(addr));
  assert_eq!(
    H160::try_from_uint8_array(&Uint8Array::new_from_slice(&[0u8; 19])),
    Err(TryFromSliceError::Length)
  );
  // Non-Uint8Array passed to `try_from_uint8_array` returns `Err(TryFromSliceError::Length)`.
  let fake = JsValue::from_str("not-bytes");
  assert_eq!(
    H160::try_from_uint8_array(fake.unchecked_ref()),
    Err(TryFromSliceError::Length)
  );

  let h256 = H256::repeat_byte(0xab);
  assert_eq!(H256::try_from(&JsString::from(&h256)), Ok(h256));
  assert_eq!(H256::try_from_uint8_array(&h256.to_uint8_array()), Ok(h256));

  let h512 = H512::repeat_byte(0xcd);
  assert_eq!(H512::try_from(&JsString::from(&h512)), Ok(h512));

  let h520 = H520::repeat_byte(0xef);
  assert_eq!(H520::try_from(&JsString::from(&h520)), Ok(h520));

  let h2048 = H2048::repeat_byte(0x12);
  assert_eq!(H2048::try_from(&JsString::from(&h2048)), Ok(h2048));

  let h4096 = FixedHash::<U4096, [u64; 64]>::try_from_slice(&[0x9a; 512]).unwrap();
  let h4096_js = JsString::from(&h4096);
  assert_eq!(h4096_js.length(), 2 + 1024);
  assert_eq!(
    FixedHash::<U4096, [u64; 64]>::try_from(&h4096_js),
    Ok(h4096)
  );
  assert_eq!(
    FixedHash::<U4096, [u64; 64]>::try_from_uint8_array(&h4096.to_uint8_array()),
    Ok(h4096)
  );

  // Strict UTF-16 & hex parsing errors.
  let lone_surrogate = JsString::from_char_code(&[0x0030, 0x0078, 0xD800]);
  assert_eq!(
    H160::try_from(&lone_surrogate),
    Err(WasmError::InvalidUtf16(InvalidUtf16::new(2, 0xD800)))
  );
  let num = JsValue::from_f64(0.0);
  assert_eq!(
    H160::try_from(num.unchecked_ref::<JsString>()),
    Err(WasmError::InvalidJsString)
  );
  assert_eq!(
    H160::try_from(&JsString::from("d8da6bf26964af9d7eed9e03e53415d37aa96045")),
    Err(WasmError::ParseBytes(ParseBytesError::Prefix))
  );
  assert_eq!(
    H160::try_from(&JsString::from("0xdead")),
    Err(WasmError::ParseBytes(ParseBytesError::Length))
  );
  assert_eq!(
    H160::try_from(&JsString::from(
      "0xd8da6bf26964af9d7eed9e03e53415d37aa9604g"
    )),
    Err(WasmError::ParseBytes(ParseBytesError::InvalidDigit))
  );
}

#[wasm_bindgen_test]
fn wrapping_and_saturating_transparent_roundtrips() {
  type Price = Decimal<U10, U8>;

  let w_dec = Wrapping("12.34".parse::<Price>().unwrap());
  assert_eq!(JsString::from(&w_dec), "12.34");
  assert_eq!(
    Wrapping::<Price>::try_from(&JsString::from("12.34")),
    Ok(w_dec)
  );

  let s_scaled = Saturating("12.3400".parse::<Scaled<Price>>().unwrap());
  assert_eq!(JsString::from(&s_scaled), "12.3400");
  let s_scaled_back = Saturating::<Scaled<Price>>::try_from(JsString::from("12.3400")).unwrap();
  assert_eq!(s_scaled_back.0.scale(), 4);

  let w_rounded = Wrapping(Rounded::<Price, HalfEven>::new("9.5".parse().unwrap()));
  assert_eq!(JsString::from(&w_rounded), "9.5");
  assert_eq!(
    Wrapping::<Rounded<Price, HalfEven>>::try_from(&JsString::from("9.5")),
    Ok(w_rounded)
  );

  let w_u256 = Wrapping(u256::MAX);
  assert_eq!(
    Wrapping::<u256>::try_from(BigInt::from(&w_u256)),
    Ok(w_u256)
  );
  assert_eq!(
    Wrapping::<u256>::try_from(&BigInt::from(-1i64)),
    Err(WasmError::Negative)
  );

  let s_i256 = Saturating(i256::MIN);
  assert_eq!(
    Saturating::<i256>::try_from(&BigInt::from(&s_i256)),
    Ok(s_i256)
  );

  let w_nz = Wrapping(NonZeroUint::<U256>::new(u256::ONE).unwrap());
  assert_eq!(
    Wrapping::<NonZeroUint<U256>>::try_from(&BigInt::from(&w_nz)),
    Ok(w_nz)
  );
  assert_eq!(
    Wrapping::<NonZeroUint<U256>>::try_from(&BigInt::from(0u64)),
    Err(WasmError::Zero)
  );

  let s_bytes = Saturating(B256::repeat_byte(0x11));
  assert_eq!(
    Saturating::<B256>::try_from(&Uint8Array::from(&s_bytes)),
    Ok(s_bytes)
  );

  let w_bits = Wrapping(b256::try_from(&Uint8Array::new_from_slice(&[0x22; 32])).unwrap());
  assert_eq!(
    Wrapping::<b256>::try_from(&Uint8Array::from(&w_bits)),
    Ok(w_bits)
  );

  let s_hash = Saturating(H160::repeat_byte(0x33));
  assert_eq!(
    Saturating::<H160>::try_from(&JsString::from(&s_hash)),
    Ok(s_hash)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[wasm_bindgen_test]
fn heap_storages_roundtrips_and_errors() {
  // 65536-bit boxed `Uint` and `Int` live V8 `BigInt` roundtrip.
  type U65536Box = Uint<U65536, Box<[u64; 1024]>>;
  type I65536Box = Int<U65536, Box<[u64; 1024]>>;

  let max_u = U65536Box::max_value();
  let max_u_bi = BigInt::from(&max_u);
  assert_eq!(U65536Box::try_from(&max_u_bi), Ok(max_u));
  assert_eq!(
    U65536Box::try_from(&(max_u_bi + BigInt::from(1u64))),
    Err(WasmError::Overflow)
  );

  let min_i = I65536Box::min_value();
  let min_i_bi = BigInt::from(&min_i);
  assert_eq!(I65536Box::try_from(&min_i_bi), Ok(min_i));
  assert_eq!(
    I65536Box::try_from(&(min_i_bi - BigInt::from(1i64))),
    Err(WasmError::Overflow)
  );

  // `Decimal` and `Scaled` over `Box` and `Rc`.
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type RcScaled = Scaled<Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>>;

  let bdec = BoxDec::try_from(&JsString::from("18.446744073709551621")).unwrap();
  assert_eq!(JsString::from(&bdec), "18.446744073709551621");

  let rscaled = RcScaled::try_from(&JsString::from("123.450000")).unwrap();
  assert_eq!(rscaled.scale(), 6);
  assert_eq!(JsString::from(&rscaled), "123.450000");

  // `BoxedBloom` (`FixedBytes<U2048, Box<[u64; 32]>>`), boxed `FixedBits`, boxed `FixedHash`.
  let bloom = BoxedBloom::try_from(&Uint8Array::new_from_slice(&[0xaa; 256])).unwrap();
  assert_eq!(Uint8Array::from(&bloom).to_vec(), vec![0xaa; 256]);

  let rc_bits =
    FixedBits::<U256, Rc<[u64; 4]>>::try_from(&Uint8Array::new_from_slice(&[0xbb; 32])).unwrap();
  assert_eq!(Uint8Array::from(&rc_bits).to_vec(), vec![0xbb; 32]);

  let box_hash = FixedHash::<U160, Box<[u8; 20]>>::try_from(&JsString::from(
    "0xd8da6bf26964af9d7eed9e03e53415d37aa96045",
  ))
  .unwrap();
  assert_eq!(
    JsString::from(&box_hash),
    "0xd8da6bf26964af9d7eed9e03e53415d37aa96045"
  );
  assert_eq!(
    FixedHash::<U160, Box<[u8; 20]>>::try_from_uint8_array(&box_hash.to_uint8_array()),
    Ok(box_hash)
  );

  #[cfg(target_has_atomic = "ptr")]
  {
    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
    let adec = ArcDec::try_from(&JsString::from("999.001")).unwrap();
    assert_eq!(JsString::from(&adec), "999.001");

    let arc_u = Uint::<U256, Arc<[u64; 4]>>::try_from(&BigInt::from(123456u64)).unwrap();
    assert_eq!(BigInt::from(&arc_u), BigInt::from(123456u64));
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[wasm_bindgen_test]
fn triomphe_storage_roundtrips() {
  type TriompheDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
  let tdec = TriompheDec::try_from(&JsString::from("42.5")).unwrap();
  assert_eq!(JsString::from(&tdec), "42.5");

  let triomphe_u =
    Uint::<U256, triomphe::Arc<[u64; 4]>>::try_from(&BigInt::from(987654u64)).unwrap();
  assert_eq!(BigInt::from(&triomphe_u), BigInt::from(987654u64));

  let triomphe_hash = FixedHash::<U160, triomphe::Arc<[u8; 20]>>::try_from_uint8_array(
    &Uint8Array::new_from_slice(&[0x7f; 20]),
  )
  .unwrap();
  assert_eq!(triomphe_hash.to_uint8_array().to_vec(), vec![0x7f; 20]);
}

#[wasm_bindgen_test]
fn errors_convert_to_js_error_and_js_value() {
  let utf16 = InvalidUtf16::new(4, 0xD800);
  let utf16_val: JsValue = utf16.into();
  assert!(utf16_val.is_instance_of::<JsRuntimeError>());
  let utf16_err_val: JsValue = JsError::from(utf16).into();
  assert!(utf16_err_val.is_instance_of::<JsRuntimeError>());

  let errors = [
    WasmError::InvalidJsString,
    WasmError::InvalidBigInt,
    WasmError::InvalidUint8Array,
    WasmError::from(utf16),
    WasmError::from(ParseBytesError::Prefix),
    WasmError::from(TryFromSliceError::Length),
    WasmError::Negative,
    WasmError::Overflow,
    WasmError::Zero,
  ];
  for err in errors {
    let val: JsValue = err.into();
    assert!(val.is_instance_of::<JsRuntimeError>());
    let via_js_error: JsValue = JsError::from(err).into();
    assert!(via_js_error.is_instance_of::<JsRuntimeError>());
  }
}
