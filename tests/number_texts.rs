//! Integration tests for `QuantityText`, `FixedHexText`, `ParseNumberError`, and
//! `FixedDecimal::{checked_copy_coefficient_le, checked_from_coefficient_le}`.

use core::{
  fmt::{Debug, LowerHex},
  num::NonZero,
};

use karat::{
  B2048, Decimal, FixedBits, FixedBytes, FixedHash, Int, NonZeroInt, NonZeroUint, ParseNumberError,
  ParseNumberErrorKind, Scaled, Uint, i256,
  traits::{FixedDecimal, FixedHexText, FixedInteger, IntegerBytes, QuantityText},
  typenum::{
    U0, U1, U7, U8, U9, U10, U12, U18, U20, U58, U63, U64, U65, U128, U160, U200, U256, U512, U4096,
  },
  u7, u256,
};
use num_bigint::BigUint;

const ONE_MB: usize = 1024 * 1024;

fn hex_val(byte: u8) -> Option<u32> {
  match byte {
    b'0'..=b'9' => Some(u32::from(byte - b'0')),
    b'a'..=b'f' => Some(u32::from(byte - b'a') + 10),
    b'A'..=b'F' => Some(u32::from(byte - b'A') + 10),
    _ => None,
  }
}

/// Byte-by-byte reference reader for `QuantityText::from_quantity`.
/// Returns canonical lowercase `0x...` hex digits on success, or `(kind, index)`.
fn ref_quantity(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) -> Result<String, (ParseNumberErrorKind, usize)> {
  if text.is_empty() {
    return Err((ParseNumberErrorKind::Empty, 0));
  }
  if text.len() < 2 || text[0] != b'0' || !matches!(text[1], b'x' | b'X') {
    return Err((ParseNumberErrorKind::Prefix, 0));
  }
  let digits = &text[2..];
  if digits.is_empty() {
    return Err((ParseNumberErrorKind::NoDigits, 2));
  }
  if digits[0] == b'0' && digits.len() > 1 {
    return Err((ParseNumberErrorKind::LeadingZero, 2));
  }
  for (i, &b) in digits.iter().enumerate() {
    if hex_val(b).is_none() {
      return Err((ParseNumberErrorKind::InvalidDigit, 2 + i));
    }
  }
  let bit_len: u64 = if digits == b"0" {
    0
  } else {
    let first = hex_val(digits[0]).unwrap();
    let first_bits = u64::from(32 - first.leading_zeros());
    first_bits + 4 * (digits.len() - 1) as u64
  };
  if bit_len > u64::from(bits) {
    return Err((ParseNumberErrorKind::Overflow, 2));
  }
  if non_zero && digits == b"0" {
    return Err((ParseNumberErrorKind::Zero, 2));
  }
  let lower = core::str::from_utf8(digits).unwrap().to_ascii_lowercase();
  Ok(format!("0x{lower}"))
}

/// Byte-by-byte reference reader for `QuantityText::from_prefixed`.
/// Returns canonical lowercase `0x...` hex digits on success, or `(kind, index)`.
fn ref_prefixed(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) -> Result<String, (ParseNumberErrorKind, usize)> {
  let (digits, radix, start) = match text {
    [b'0', b'x' | b'X', rest @ ..] => (rest, 16u32, 2usize),
    [b'0', b'o' | b'O', rest @ ..] => (rest, 8u32, 2usize),
    [b'0', b'b' | b'B', rest @ ..] => (rest, 2u32, 2usize),
    rest => (rest, 10u32, 0usize),
  };
  for (i, &b) in digits.iter().enumerate() {
    if b == b'_' {
      continue;
    }
    if (b as char).to_digit(radix).is_none() {
      return Err((ParseNumberErrorKind::InvalidDigit, start + i));
    }
  }
  let mut val = BigUint::from(0u8);
  let base = BigUint::from(radix);
  for &b in digits {
    if b == b'_' {
      continue;
    }
    let d = (b as char).to_digit(radix).unwrap();
    val = val * &base + BigUint::from(d);
  }
  if val.bits() > u64::from(bits) {
    return Err((ParseNumberErrorKind::Overflow, start));
  }
  if non_zero && val.bits() == 0 {
    return Err((ParseNumberErrorKind::Zero, start));
  }
  Ok(format!("0x{}", val.to_str_radix(16)))
}

/// Byte-by-byte reference reader for `FixedHexText::from_fixed_hex`.
/// Returns canonical lowercase `0x...` fixed-width hex digits on success, or `(kind, index)`.
fn ref_fixed_hex(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) -> Result<String, (ParseNumberErrorKind, usize)> {
  if text.is_empty() {
    return Err((ParseNumberErrorKind::Empty, 0));
  }
  if text.len() < 2 || text[0] != b'0' || !matches!(text[1], b'x' | b'X') {
    return Err((ParseNumberErrorKind::Prefix, 0));
  }
  let digits = &text[2..];
  let expected_digits = 2 * bits.div_ceil(8) as usize;
  if digits.len() != expected_digits {
    return Err((
      ParseNumberErrorKind::Length,
      text.len().min(2 + expected_digits),
    ));
  }
  for (i, &b) in digits.iter().enumerate() {
    if hex_val(b).is_none() {
      return Err((ParseNumberErrorKind::InvalidDigit, 2 + i));
    }
  }
  if bits > 0 {
    let first_byte = (hex_val(digits[0]).unwrap() << 4) | hex_val(digits[1]).unwrap();
    let valid_bits = (bits - 1) % 8 + 1;
    if (first_byte >> valid_bits) != 0 {
      return Err((ParseNumberErrorKind::Overflow, 2));
    }
  }
  if non_zero && digits.iter().all(|&b| b == b'0') {
    return Err((ParseNumberErrorKind::Zero, 2));
  }
  let lower = core::str::from_utf8(digits).unwrap().to_ascii_lowercase();
  Ok(format!("0x{lower}"))
}

fn check_quantity_against_ref<T: QuantityText + LowerHex + Eq + Debug>(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) {
  let expected = ref_quantity(text, bits, non_zero);
  let actual = T::from_quantity(text);
  match (actual, expected) {
    (Ok(value), Ok(canonical)) => {
      assert_eq!(format!("{value:#x}"), canonical, "input={text:?}");
      check_write_quantity(&value, &canonical);
    }
    (Err(err), Err((kind, index))) => {
      assert_eq!(
        (err.kind(), err.index()),
        (kind, index),
        "input={text:?} bits={bits} non_zero={non_zero}"
      );
    }
    (actual, expected) => panic!(
      "mismatch for input={text:?} bits={bits} non_zero={non_zero}: actual={actual:?} expected={expected:?}"
    ),
  }
}

fn check_prefixed_against_ref<T: QuantityText + LowerHex + Eq + Debug>(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) {
  let expected = ref_prefixed(text, bits, non_zero);
  let actual = T::from_prefixed(text);
  match (actual, expected) {
    (Ok(value), Ok(canonical)) => {
      assert_eq!(format!("{value:#x}"), canonical, "input={text:?}");
      check_write_quantity(&value, &canonical);
    }
    (Err(err), Err((kind, index))) => {
      assert_eq!(
        (err.kind(), err.index()),
        (kind, index),
        "input={text:?} bits={bits} non_zero={non_zero}"
      );
    }
    (actual, expected) => panic!(
      "mismatch for input={text:?} bits={bits} non_zero={non_zero}: actual={actual:?} expected={expected:?}"
    ),
  }
}

fn check_fixed_hex_against_ref<T: FixedHexText + Eq + Debug>(
  text: &[u8],
  bits: u32,
  non_zero: bool,
) {
  let expected = ref_fixed_hex(text, bits, non_zero);
  let actual = T::from_fixed_hex(text);
  match (actual, expected) {
    (Ok(value), Ok(canonical)) => {
      check_write_fixed_hex(&value, &canonical);
    }
    (Err(err), Err((kind, index))) => {
      assert_eq!(
        (err.kind(), err.index()),
        (kind, index),
        "input={text:?} bits={bits} non_zero={non_zero}"
      );
    }
    (actual, expected) => panic!(
      "mismatch for input={text:?} bits={bits} non_zero={non_zero}: actual={actual:?} expected={expected:?}"
    ),
  }
}

fn check_write_quantity<T: QuantityText + LowerHex + Eq + Debug>(value: &T, expected: &str) {
  let len = value.quantity_len();
  assert_eq!(len, expected.len());
  assert!(len <= T::MAX_QUANTITY_LEN);
  assert_eq!(format!("{value:#x}"), expected);

  // Exact-length buffer succeeds and round-trips.
  let mut exact = vec![0xa5u8; len];
  let written = value.write_quantity(&mut exact).unwrap();
  assert_eq!(written, expected);
  assert_eq!(T::from_quantity(written.as_bytes()).as_ref(), Ok(value));
  assert_eq!(T::from_prefixed(written.as_bytes()).as_ref(), Ok(value));

  // One byte too short returns None and leaves every byte untouched.
  let mut short = vec![0xa5u8; len - 1];
  assert_eq!(value.write_quantity(&mut short), None);
  assert!(short.iter().all(|&b| b == 0xa5));

  // One byte extra succeeds and leaves the trailing byte untouched.
  let mut extra = vec![0xa5u8; len + 1];
  assert_eq!(value.write_quantity(&mut extra), Some(expected));
  assert_eq!(extra[len], 0xa5);
}

fn check_write_fixed_hex<T: FixedHexText + Eq + Debug>(value: &T, expected: &str) {
  let len = T::FIXED_HEX_LEN;
  assert_eq!(len, expected.len());

  // Exact-length buffer succeeds and round-trips.
  let mut exact = vec![0xa5u8; len];
  let written = value.write_fixed_hex(&mut exact).unwrap();
  assert_eq!(written, expected);
  assert_eq!(T::from_fixed_hex(written.as_bytes()).as_ref(), Ok(value));

  // One byte too short returns None and leaves every byte untouched.
  let mut short = vec![0xa5u8; len - 1];
  assert_eq!(value.write_fixed_hex(&mut short), None);
  assert!(short.iter().all(|&b| b == 0xa5));

  // One byte extra succeeds and leaves the trailing byte untouched.
  let mut extra = vec![0xa5u8; len + 1];
  assert_eq!(value.write_fixed_hex(&mut extra), Some(expected));
  assert_eq!(extra[len], 0xa5);
}

#[cfg(feature = "serde")]
fn check_matches_serde_fixed_hex<T: FixedHexText + karat::serde::fixed_hex::FixedHex>(value: &T) {
  struct Wrap<'a, U>(&'a U);
  impl<U: karat::serde::fixed_hex::FixedHex> serde_full::Serialize for Wrap<'_, U> {
    fn serialize<S: serde_full::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      karat::serde::fixed_hex::required::serialize(self.0, serializer)
    }
  }
  let json = serde_json::to_string(&Wrap(value)).unwrap();
  let expected = &json[1..json.len() - 1];
  let mut buf = vec![0u8; T::FIXED_HEX_LEN];
  assert_eq!(value.write_fixed_hex(&mut buf), Some(expected));
}

fn exercise_quantity_rules<T: QuantityText + LowerHex + Eq + Debug>(bits: u32, non_zero: bool) {
  let max_digits = bits.div_ceil(4).max(1) as usize;
  assert_eq!(T::MAX_QUANTITY_LEN, 2 + max_digits);

  let max_hex = if bits == 0 {
    "0".to_string()
  } else {
    ((BigUint::from(1u8) << (bits as usize)) - BigUint::from(1u8)).to_str_radix(16)
  };
  let over_hex = (BigUint::from(1u8) << (bits as usize)).to_str_radix(16);

  let cases: Vec<Vec<u8>> = vec![
    b"".to_vec(),
    b"0".to_vec(),
    b"1".to_vec(),
    b"ff".to_vec(),
    b"0y1".to_vec(),
    b"0x".to_vec(),
    b"0X".to_vec(),
    b"0x0".to_vec(),
    b"0X0".to_vec(),
    b"0x00".to_vec(),
    b"0x01".to_vec(),
    b"0x0g".to_vec(),
    b"0x0_".to_vec(),
    b"0x1".to_vec(),
    b"0X1".to_vec(),
    b"0x+1".to_vec(),
    b"0x-1".to_vec(),
    b"0x1_0".to_vec(),
    b"0x1g".to_vec(),
    b"0xg1".to_vec(),
    b"0x ".to_vec(),
    format!("0x{max_hex}").into_bytes(),
    format!("0X{}", max_hex.to_ascii_uppercase()).into_bytes(),
    format!("0x{over_hex}").into_bytes(),
    format!("0x{over_hex}g").into_bytes(),
    format!("0x{max_hex}0").into_bytes(),
    format!("0x{max_hex}g").into_bytes(),
  ];
  for case in &cases {
    check_quantity_against_ref::<T>(case, bits, non_zero);
  }

  let prefixed_cases: Vec<Vec<u8>> = vec![
    b"".to_vec(),
    b"_".to_vec(),
    b"___".to_vec(),
    b"0".to_vec(),
    b"000".to_vec(),
    b"0_0_0".to_vec(),
    b"0x".to_vec(),
    b"0X".to_vec(),
    b"0x_".to_vec(),
    b"0x0".to_vec(),
    b"0x00_00".to_vec(),
    b"0o".to_vec(),
    b"0O".to_vec(),
    b"0o0_0".to_vec(),
    b"0b".to_vec(),
    b"0B".to_vec(),
    b"0b0_0".to_vec(),
    b"1".to_vec(),
    b"0x1".to_vec(),
    b"0o1".to_vec(),
    b"0b1".to_vec(),
    b"+1".to_vec(),
    b"-1".to_vec(),
    b"0x+1".to_vec(),
    b"0o8".to_vec(),
    b"0b2".to_vec(),
    b"12a".to_vec(),
    format!("0x00_{max_hex}").into_bytes(),
    format!("0x{over_hex}").into_bytes(),
    format!("0x{over_hex}_z").into_bytes(),
    format!("0x{over_hex}0z").into_bytes(),
    format!("{}", BigUint::from(1u8) << (bits as usize)).into_bytes(),
    format!("{}z", BigUint::from(1u8) << (bits as usize)).into_bytes(),
  ];
  for case in &prefixed_cases {
    check_prefixed_against_ref::<T>(case, bits, non_zero);
  }
}

fn exercise_fixed_hex_rules<T: FixedHexText + Eq + Debug>(bits: u32, non_zero: bool) {
  let digits = 2 * bits.div_ceil(8) as usize;
  assert_eq!(T::FIXED_HEX_LEN, 2 + digits);

  let zeros = "0".repeat(digits);
  let max_digits = if bits == 0 {
    String::new()
  } else {
    let raw = ((BigUint::from(1u8) << (bits as usize)) - BigUint::from(1u8)).to_str_radix(16);
    format!("{raw:0>digits$}")
  };

  let mut cases: Vec<Vec<u8>> = vec![
    b"".to_vec(),
    b"0".to_vec(),
    zeros.as_bytes().to_vec(),
    format!("0y{zeros}").into_bytes(),
    b"0x".to_vec(),
    b"0X".to_vec(),
    format!("0x{zeros}").into_bytes(),
    format!("0X{zeros}").into_bytes(),
    format!("0x{max_digits}").into_bytes(),
    format!("0X{}", max_digits.to_ascii_uppercase()).into_bytes(),
    format!("0x{zeros}0").into_bytes(),
    format!("0x{zeros}00").into_bytes(),
    format!("0x{zeros}g").into_bytes(),
  ];
  if digits >= 1 {
    cases.push(format!("0x{}", &zeros[..digits - 1]).into_bytes());
    cases.push(format!("0x{}g", &zeros[..digits - 1]).into_bytes());
    cases.push(format!("0x_{}", &zeros[1..]).into_bytes());
    cases.push(format!("0x+{}", &zeros[1..]).into_bytes());
  }
  if bits > 0 && !bits.is_multiple_of(8) {
    let over_bit = 1u32 << ((bits - 1) % 8 + 1);
    let rest = "0".repeat(digits - 2);
    cases.push(format!("0x{over_bit:02x}{rest}").into_bytes());
    cases.push(format!("0xff{}", "f".repeat(digits - 2)).into_bytes());
    if digits >= 4 {
      cases.push(format!("0x{over_bit:02x}g{}", "0".repeat(digits - 3)).into_bytes());
    }
  }
  for case in &cases {
    check_fixed_hex_against_ref::<T>(case, bits, non_zero);
  }
}

#[test]
fn error_kind_predicates_and_display() {
  let all = [
    (
      ParseNumberErrorKind::Empty,
      [true, false, false, false, false, false, false, false],
    ),
    (
      ParseNumberErrorKind::Prefix,
      [false, true, false, false, false, false, false, false],
    ),
    (
      ParseNumberErrorKind::NoDigits,
      [false, false, true, false, false, false, false, false],
    ),
    (
      ParseNumberErrorKind::InvalidDigit,
      [false, false, false, true, false, false, false, false],
    ),
    (
      ParseNumberErrorKind::LeadingZero,
      [false, false, false, false, true, false, false, false],
    ),
    (
      ParseNumberErrorKind::Length,
      [false, false, false, false, false, true, false, false],
    ),
    (
      ParseNumberErrorKind::Overflow,
      [false, false, false, false, false, false, true, false],
    ),
    (
      ParseNumberErrorKind::Zero,
      [false, false, false, false, false, false, false, true],
    ),
  ];
  for (kind, flags) in all {
    assert_eq!(
      [
        kind.is_empty(),
        kind.is_prefix(),
        kind.is_no_digits(),
        kind.is_invalid_digit(),
        kind.is_leading_zero(),
        kind.is_length(),
        kind.is_overflow(),
        kind.is_zero(),
      ],
      flags
    );
  }

  let err: ParseNumberError = u8::from_quantity(b"0x12345g").unwrap_err();
  assert_eq!(err.kind(), ParseNumberErrorKind::InvalidDigit);
  assert_eq!(err.index(), 7);
  assert!(err.to_string().contains('7'));
  let _: &dyn core::error::Error = &err;
}

#[test]
fn every_rule_and_index_across_types_and_storages() {
  // QuantityText and FixedHexText on native, narrow, zero-bit, and multi-storage 256-bit types.
  exercise_quantity_rules::<u8>(8, false);
  exercise_quantity_rules::<NonZero<u8>>(8, true);
  exercise_quantity_rules::<u64>(64, false);
  exercise_quantity_rules::<NonZero<u64>>(64, true);
  exercise_quantity_rules::<u7>(7, false);
  exercise_quantity_rules::<NonZeroUint<U7>>(7, true);
  exercise_quantity_rules::<Uint<U0>>(0, false);
  exercise_quantity_rules::<NonZeroUint<U0>>(0, true);
  exercise_quantity_rules::<Uint<U256, [u64; 4]>>(256, false);
  exercise_quantity_rules::<NonZeroUint<U256, [u64; 4]>>(256, true);
  exercise_quantity_rules::<Uint<U256, [u8; 32]>>(256, false);
  exercise_quantity_rules::<NonZeroUint<U256, [u8; 32]>>(256, true);
  exercise_quantity_rules::<Uint<U256, [u128; 2]>>(256, false);
  exercise_quantity_rules::<NonZeroUint<U256, [u128; 2]>>(256, true);

  exercise_fixed_hex_rules::<u8>(8, false);
  exercise_fixed_hex_rules::<NonZero<u8>>(8, true);
  exercise_fixed_hex_rules::<u64>(64, false);
  exercise_fixed_hex_rules::<NonZero<u64>>(64, true);
  exercise_fixed_hex_rules::<i8>(8, false);
  exercise_fixed_hex_rules::<NonZero<i8>>(8, true);
  exercise_fixed_hex_rules::<i64>(64, false);
  exercise_fixed_hex_rules::<NonZero<i64>>(64, true);
  exercise_fixed_hex_rules::<u7>(7, false);
  exercise_fixed_hex_rules::<NonZeroUint<U7>>(7, true);
  exercise_fixed_hex_rules::<Uint<U0>>(0, false);
  exercise_fixed_hex_rules::<NonZeroUint<U0>>(0, true);
  exercise_fixed_hex_rules::<Int<U0>>(0, false);
  exercise_fixed_hex_rules::<NonZeroInt<U0>>(0, true);
  exercise_fixed_hex_rules::<Uint<U256, [u64; 4]>>(256, false);
  exercise_fixed_hex_rules::<NonZeroUint<U256, [u64; 4]>>(256, true);
  exercise_fixed_hex_rules::<Uint<U256, [u8; 32]>>(256, false);
  exercise_fixed_hex_rules::<NonZeroUint<U256, [u8; 32]>>(256, true);
  exercise_fixed_hex_rules::<Uint<U256, [u128; 2]>>(256, false);
  exercise_fixed_hex_rules::<NonZeroUint<U256, [u128; 2]>>(256, true);
  exercise_fixed_hex_rules::<Int<U12>>(12, false);
  exercise_fixed_hex_rules::<NonZeroInt<U12>>(12, true);
  exercise_fixed_hex_rules::<Int<U256>>(256, false);
  exercise_fixed_hex_rules::<NonZeroInt<U256>>(256, true);
  exercise_fixed_hex_rules::<FixedBits<U12>>(12, false);
  exercise_fixed_hex_rules::<FixedBytes<U160>>(160, false);
  exercise_fixed_hex_rules::<FixedHash<U256>>(256, false);
  exercise_fixed_hex_rules::<B2048>(2048, false);

  // Two's complement check on signed partial widths.
  let neg_one = Int::<U12>::from_fixed_hex(b"0x0fff").unwrap();
  assert_eq!(neg_one, Int::<U12>::new(-1));
  check_write_fixed_hex(&neg_one, "0x0fff");
  let min_12 = Int::<U12>::from_fixed_hex(b"0x0800").unwrap();
  assert_eq!(min_12, Int::<U12>::MIN);
  check_write_fixed_hex(&min_12, "0x0800");
  let neg_256 = i256::from_fixed_hex(format!("0x{}", "f".repeat(64)).as_bytes()).unwrap();
  assert_eq!(neg_256, i256::from(-1i8));
  check_write_fixed_hex(&neg_256, &format!("0x{}", "f".repeat(64)));

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::rc::Rc;

    use karat::typenum::U2048;

    exercise_quantity_rules::<Uint<U256, Box<[u64; 4]>>>(256, false);
    exercise_quantity_rules::<NonZeroUint<U256, Box<[u64; 4]>>>(256, true);
    exercise_quantity_rules::<Uint<U256, Rc<[u64; 4]>>>(256, false);
    exercise_quantity_rules::<NonZeroUint<U256, Rc<[u64; 4]>>>(256, true);

    exercise_fixed_hex_rules::<Uint<U256, Box<[u64; 4]>>>(256, false);
    exercise_fixed_hex_rules::<NonZeroUint<U256, Box<[u64; 4]>>>(256, true);
    exercise_fixed_hex_rules::<Uint<U256, Rc<[u64; 4]>>>(256, false);
    exercise_fixed_hex_rules::<NonZeroUint<U256, Rc<[u64; 4]>>>(256, true);
    exercise_fixed_hex_rules::<Int<U256, Box<[u64; 4]>>>(256, false);
    exercise_fixed_hex_rules::<NonZeroInt<U256, Box<[u64; 4]>>>(256, true);
    exercise_fixed_hex_rules::<FixedBits<U256, Box<[u64; 4]>>>(256, false);
    exercise_fixed_hex_rules::<FixedBytes<U160, Box<[u8; 20]>>>(160, false);
    exercise_fixed_hex_rules::<FixedHash<U256, Rc<[u64; 4]>>>(256, false);
    exercise_fixed_hex_rules::<FixedBytes<U2048, Box<[u64; 32]>>>(2048, false);
  }
}

#[test]
fn each_byte_replaced_on_256_bit_texts() {
  // Quantity: 256-bit good text, plus short good texts.
  for good in [
    b"0x0".as_slice(),
    b"0x1".as_slice(),
    b"0x123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0".as_slice(),
  ] {
    let mut buf = good.to_vec();
    for pos in 0..buf.len() {
      let orig = buf[pos];
      for byte in 0u8..=255 {
        buf[pos] = byte;
        check_quantity_against_ref::<u256>(&buf, 256, false);
        check_quantity_against_ref::<NonZeroUint<U256>>(&buf, 256, true);
      }
      buf[pos] = orig;
    }
  }

  // Prefixed: 256-bit good texts across all 4 radixes (hex, octal, binary, decimal).
  let max_256 = (BigUint::from(1u8) << 256usize) - BigUint::from(1u8);
  let prefixed_goods = [
    format!("0x{}", max_256.to_str_radix(16)),
    format!("0o{}", max_256.to_str_radix(8)),
    format!("0b{}", max_256.to_str_radix(2)),
    max_256.to_str_radix(10),
    "0x01_23_45_67_89_ab_cd_ef".to_string(),
  ];
  for good in &prefixed_goods {
    let mut buf = good.as_bytes().to_vec();
    for pos in 0..buf.len() {
      let orig = buf[pos];
      for byte in 0u8..=255 {
        buf[pos] = byte;
        check_prefixed_against_ref::<u256>(&buf, 256, false);
        check_prefixed_against_ref::<NonZeroUint<U256>>(&buf, 256, true);
      }
      buf[pos] = orig;
    }
  }

  // Fixed hex: 256-bit good text for Uint, Int, and FixedHash.
  let fixed_good = b"0x0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
  let mut buf = fixed_good.to_vec();
  for pos in 0..buf.len() {
    let orig = buf[pos];
    for byte in 0u8..=255 {
      buf[pos] = byte;
      check_fixed_hex_against_ref::<u256>(&buf, 256, false);
      check_fixed_hex_against_ref::<i256>(&buf, 256, false);
      check_fixed_hex_against_ref::<NonZeroUint<U256>>(&buf, 256, true);
      check_fixed_hex_against_ref::<FixedHash<U256>>(&buf, 256, false);
    }
    buf[pos] = orig;
  }
}

fn check_width_bounds<B>()
where
  B: karat::traits::BitWidth,
  Uint<B>: QuantityText + FixedHexText + FixedInteger + LowerHex + Eq + Debug,
  Int<B>: FixedHexText + FixedInteger + Eq + Debug,
{
  let bits = <Uint<B> as FixedInteger>::BITS;
  assert_eq!(
    <Uint<B> as QuantityText>::MAX_QUANTITY_LEN,
    2 + bits.div_ceil(4).max(1) as usize
  );
  assert_eq!(
    <Uint<B> as FixedHexText>::FIXED_HEX_LEN,
    2 + 2 * bits.div_ceil(8) as usize
  );

  let greatest = (BigUint::from(1u8) << (bits as usize)) - BigUint::from(1u8);
  let one_more = BigUint::from(1u8) << (bits as usize);

  // Quantity bounds: greatest, one more, and greatest with one extra digit.
  let g_hex = greatest.to_str_radix(16);
  let o_hex = one_more.to_str_radix(16);
  let g_q = format!("0x{g_hex}");
  assert_eq!(
    Uint::<B>::from_quantity(g_q.as_bytes()),
    Ok(Uint::<B>::max_value())
  );
  check_write_quantity(&Uint::<B>::max_value(), &g_q);
  for bad in [format!("0x{o_hex}"), format!("0x{g_hex}0")] {
    let err = Uint::<B>::from_quantity(bad.as_bytes()).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::Overflow, 2)
    );
  }

  // Fixed hex bounds: greatest, overflow bit if partial byte, and extra digit.
  let fixed_digits = 2 * bits.div_ceil(8) as usize;
  let g_fixed = format!("0x{g_hex:0>fixed_digits$}");
  assert_eq!(
    Uint::<B>::from_fixed_hex(g_fixed.as_bytes()),
    Ok(Uint::<B>::max_value())
  );
  check_write_fixed_hex(&Uint::<B>::max_value(), &g_fixed);
  let signed_all_ones = Int::<B>::from_fixed_hex(g_fixed.as_bytes()).unwrap();
  check_write_fixed_hex(&signed_all_ones, &g_fixed);
  let extra_digit = format!("{g_fixed}0");
  let err = Uint::<B>::from_fixed_hex(extra_digit.as_bytes()).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::Length, Uint::<B>::FIXED_HEX_LEN)
  );
  if !bits.is_multiple_of(8) {
    let over_byte = 1u32 << ((bits - 1) % 8 + 1);
    let over_fixed = format!("0x{over_byte:02x}{}", "0".repeat(fixed_digits - 2));
    let u_err = Uint::<B>::from_fixed_hex(over_fixed.as_bytes()).unwrap_err();
    assert_eq!(
      (u_err.kind(), u_err.index()),
      (ParseNumberErrorKind::Overflow, 2)
    );
    let i_err = Int::<B>::from_fixed_hex(over_fixed.as_bytes()).unwrap_err();
    assert_eq!(
      (i_err.kind(), i_err.index()),
      (ParseNumberErrorKind::Overflow, 2)
    );
  }

  // Prefixed bounds in all 4 radixes, plain, with leading zeros and `_` separators.
  for (prefix, radix, start) in [
    ("0x", 16u32, 2usize),
    ("0o", 8, 2),
    ("0b", 2, 2),
    ("", 10, 0),
  ] {
    let g_str = greatest.to_str_radix(radix);
    let o_str = one_more.to_str_radix(radix);
    let d_str = format!("{g_str}0");

    for variant in [
      format!("{prefix}{g_str}"),
      format!("{prefix}0000{g_str}"),
      format!("{prefix}_00_{g_str}_"),
    ] {
      assert_eq!(
        Uint::<B>::from_prefixed(variant.as_bytes()),
        Ok(Uint::<B>::max_value()),
        "bits={bits} variant={variant}"
      );
    }

    for bad in [
      format!("{prefix}{o_str}"),
      format!("{prefix}0000_{o_str}_"),
      format!("{prefix}{d_str}"),
      format!("{prefix}_00_{d_str}"),
    ] {
      let err = Uint::<B>::from_prefixed(bad.as_bytes()).unwrap_err();
      assert_eq!(
        (err.kind(), err.index()),
        (ParseNumberErrorKind::Overflow, start),
        "bits={bits} bad={bad}"
      );
    }
  }
}

#[test]
fn bounds_for_all_thirteen_widths() {
  check_width_bounds::<U1>();
  check_width_bounds::<U7>();
  check_width_bounds::<U8>();
  check_width_bounds::<U12>();
  check_width_bounds::<U63>();
  check_width_bounds::<U64>();
  check_width_bounds::<U65>();
  check_width_bounds::<U128>();
  check_width_bounds::<U160>();
  check_width_bounds::<U200>();
  check_width_bounds::<U256>();
  check_width_bounds::<U512>();
  check_width_bounds::<U4096>();
}

#[test]
fn hostile_megabyte_lengths() {
  let zeros = vec![b'0'; ONE_MB];
  let underscores = vec![b'_'; ONE_MB];
  let nines = vec![b'9'; ONE_MB];

  let mut zeros_bad = zeros.clone();
  zeros_bad.push(b'z');
  let mut underscores_bad = underscores.clone();
  underscores_bad.push(b'z');
  let mut nines_bad = nines.clone();
  nines_bad.push(b'z');

  // Decimal prefixed on u64, u256, NonZeroUint<U256>, and Uint<U4096>.
  assert_eq!(u64::from_prefixed(&zeros), Ok(0));
  assert_eq!(u64::from_prefixed(&underscores), Ok(0));
  assert_eq!(
    u64::from_prefixed(&nines).unwrap_err().kind(),
    ParseNumberErrorKind::Overflow
  );
  assert_eq!(u64::from_prefixed(&nines).unwrap_err().index(), 0);

  assert_eq!(u256::from_prefixed(&zeros), Ok(u256::ZERO));
  assert_eq!(u256::from_prefixed(&underscores), Ok(u256::ZERO));
  let err = u256::from_prefixed(&nines).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::Overflow, 0)
  );

  let err = NonZeroUint::<U256>::from_prefixed(&zeros).unwrap_err();
  assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::Zero, 0));
  let err = NonZeroUint::<U256>::from_prefixed(&underscores).unwrap_err();
  assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::Zero, 0));

  assert_eq!(
    Uint::<U4096>::from_prefixed(&zeros),
    Ok(Uint::<U4096>::ZERO)
  );
  let err = Uint::<U4096>::from_prefixed(&nines).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::Overflow, 0)
  );

  // Invalid last byte takes priority over overflow and zero, at index ONE_MB.
  for bad in [&zeros_bad, &underscores_bad, &nines_bad] {
    let err = u64::from_prefixed(bad).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, ONE_MB)
    );
    let err = u256::from_prefixed(bad).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, ONE_MB)
    );
    let err = NonZeroUint::<U256>::from_prefixed(bad).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, ONE_MB)
    );
    let err = Uint::<U4096>::from_prefixed(bad).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, ONE_MB)
    );
  }

  // Prefixed 0x / 0o / 0b and quantity / fixed_hex with 1 MB payloads.
  for (prefix, valid_digit, bad_digit) in [
    (b"0x", b'9', b'g'),
    (b"0o", b'7', b'8'),
    (b"0b", b'1', b'2'),
  ] {
    let mut z = prefix.to_vec();
    z.resize(2 + ONE_MB, b'0');
    assert_eq!(u256::from_prefixed(&z), Ok(u256::ZERO));
    let err = NonZeroUint::<U256>::from_prefixed(&z).unwrap_err();
    assert_eq!((err.kind(), err.index()), (ParseNumberErrorKind::Zero, 2));
    z.push(bad_digit);
    let err = u256::from_prefixed(&z).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, 2 + ONE_MB)
    );

    let mut u = prefix.to_vec();
    u.resize(2 + ONE_MB, b'_');
    assert_eq!(u256::from_prefixed(&u), Ok(u256::ZERO));
    u.push(bad_digit);
    let err = u256::from_prefixed(&u).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, 2 + ONE_MB)
    );

    let mut hi = prefix.to_vec();
    hi.resize(2 + ONE_MB, valid_digit);
    let err = u256::from_prefixed(&hi).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::Overflow, 2)
    );
    hi.push(bad_digit);
    let err = u256::from_prefixed(&hi).unwrap_err();
    assert_eq!(
      (err.kind(), err.index()),
      (ParseNumberErrorKind::InvalidDigit, 2 + ONE_MB)
    );
  }

  let mut q_nines = b"0x".to_vec();
  q_nines.resize(2 + ONE_MB, b'9');
  let err = u256::from_quantity(&q_nines).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::Overflow, 2)
  );
  let err = u256::from_fixed_hex(&q_nines).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::Length, u256::FIXED_HEX_LEN)
  );
  q_nines.push(b'z');
  let err = u256::from_quantity(&q_nines).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::InvalidDigit, 2 + ONE_MB)
  );

  let mut q_zeros = b"0x".to_vec();
  q_zeros.resize(2 + ONE_MB, b'0');
  let err = u256::from_quantity(&q_zeros).unwrap_err();
  assert_eq!(
    (err.kind(), err.index()),
    (ParseNumberErrorKind::LeadingZero, 2)
  );
}

#[test]
fn writing_matches_format_and_serde() {
  check_write_quantity(&0u8, "0x0");
  check_write_quantity(&255u8, "0xff");
  check_write_quantity(&NonZero::new(1u8).unwrap(), "0x1");
  check_write_quantity(&u7::ZERO, "0x0");
  check_write_quantity(&u7::MAX, "0x7f");
  check_write_quantity(&Uint::<U0>::ZERO, "0x0");
  check_write_quantity(&u256::ZERO, "0x0");
  check_write_quantity(&u256::from(0x1_0000_0000_u64), "0x100000000");
  check_write_quantity(&u256::MAX, &format!("0x{}", "f".repeat(64)));

  check_write_fixed_hex(&0u8, "0x00");
  check_write_fixed_hex(&(-1i8), "0xff");
  check_write_fixed_hex(&Int::<U12>::new(-1), "0x0fff");
  check_write_fixed_hex(&Uint::<U0>::ZERO, "0x");
  check_write_fixed_hex(&FixedBits::<U12>::from_uint(Uint::<U12>::MAX), "0x0fff");
  check_write_fixed_hex(
    &FixedBytes::<U160>::repeat_byte(0xab),
    &format!("0x{}", "ab".repeat(20)),
  );
  check_write_fixed_hex(
    &FixedHash::<U256>::repeat_byte(0xcd),
    &format!("0x{}", "cd".repeat(32)),
  );
  check_write_fixed_hex(
    &B2048::repeat_byte(0xef),
    &format!("0x{}", "ef".repeat(256)),
  );

  #[cfg(feature = "serde")]
  {
    check_matches_serde_fixed_hex(&0u8);
    check_matches_serde_fixed_hex(&255u8);
    check_matches_serde_fixed_hex(&(-1i8));
    check_matches_serde_fixed_hex(&i64::MIN);
    check_matches_serde_fixed_hex(&NonZero::new(-1i128).unwrap());
    check_matches_serde_fixed_hex(&NonZero::new(42u64).unwrap());
    check_matches_serde_fixed_hex(&u7::MAX);
    check_matches_serde_fixed_hex(&Uint::<U0>::ZERO);
    check_matches_serde_fixed_hex(&Int::<U12>::new(-1));
    check_matches_serde_fixed_hex(&Int::<U12>::MIN);
    check_matches_serde_fixed_hex(&Int::<U256>::MIN);
    check_matches_serde_fixed_hex(&u256::from(0xdead_beef_u64));
    check_matches_serde_fixed_hex(&FixedBits::<U12>::from_uint(Uint::<U12>::new(0xabc)));
    check_matches_serde_fixed_hex(&FixedBytes::<U160>::repeat_byte(0x12));
    check_matches_serde_fixed_hex(&FixedHash::<U256>::repeat_byte(0x34));
    check_matches_serde_fixed_hex(&B2048::repeat_byte(0x56));
    let nz = NonZeroUint::<U256>::new(u256::from(7u64)).unwrap();
    check_matches_serde_fixed_hex(&nz);
  }
}

/// Hand-extended reference for `checked_copy_coefficient_le`, derived purely from
/// `IntegerBytes::copy_le_bytes_to`.
fn expected_coeff_le<D>(value: &D, len: usize) -> Option<Vec<u8>>
where
  D: FixedDecimal,
  D::Repr: IntegerBytes,
{
  let repr = value.as_repr();
  let mut base = vec![0u8; <D::Repr as IntegerBytes>::BYTES];
  repr.copy_le_bytes_to(&mut base);
  let negative = D::SIGNED && !base.is_empty() && base[base.len() - 1] >= 0x80;
  let fill = if negative { 0xffu8 } else { 0x00u8 };
  if len == 0 {
    return base.iter().all(|&b| b == 0).then(Vec::new);
  }
  let mut out = vec![fill; len];
  let copy = len.min(base.len());
  out[..copy].copy_from_slice(&base[..copy]);
  if base[copy..].iter().any(|&b| b != fill) {
    return None;
  }
  if D::SIGNED && (out[len - 1] >= 0x80) != negative {
    return None;
  }
  Some(out)
}

fn check_decimal_value_all_lengths<D>(value: &D)
where
  D: FixedDecimal,
  D::Repr: IntegerBytes,
{
  for len in 0..=40 {
    let expected = expected_coeff_le(value, len);
    let mut buf = vec![0x5au8; len];
    let res = value.checked_copy_coefficient_le(&mut buf);
    match expected {
      Some(bytes) => {
        assert_eq!(res, Some(()), "len={len} value={value}");
        assert_eq!(buf, bytes, "len={len} value={value}");
        assert_eq!(
          D::checked_from_coefficient_le(&buf).as_ref(),
          Some(value),
          "round-trip len={len} value={value}"
        );
      }
      None => {
        assert_eq!(res, None, "len={len} value={value}");
        assert!(
          buf.iter().all(|&b| b == 0x5a),
          "buf modified on None len={len} value={value}"
        );
      }
    }
  }
}

/// Positive big integer in minimal signed/unsigned little-endian bytes.
fn pos_le_bytes(n: &BigUint, signed: bool) -> Vec<u8> {
  if n.bits() == 0 {
    return vec![];
  }
  let mut bytes = n.to_bytes_le();
  if signed && bytes[bytes.len() - 1] >= 0x80 {
    bytes.push(0x00);
  }
  bytes
}

/// Two's-complement negation of a positive little-endian integer.
fn neg_le_bytes(n: &BigUint) -> Vec<u8> {
  assert!(n.bits() > 0);
  let mut bytes = n.to_bytes_le();
  let mut carry = 1u16;
  for slot in &mut bytes {
    let sum = u16::from(!*slot) + carry;
    *slot = sum as u8;
    carry = sum >> 8;
  }
  if bytes[bytes.len() - 1] < 0x80 {
    bytes.push(0xff);
  }
  bytes
}

fn check_signed_decimal_coefficients<D>()
where
  D: FixedDecimal,
  D::Repr: IntegerBytes,
{
  // Core values: zero, one (coeff 1), -1 (coeff -1), MIN, MAX.
  let core_bytes: &[&[u8]] = &[&[], &[1], &[0xff]];
  for &raw in core_bytes {
    let val = D::checked_from_coefficient_le(raw).unwrap();
    check_decimal_value_all_lengths(&val);
  }
  check_decimal_value_all_lengths(&D::min_value());
  check_decimal_value_all_lengths(&D::max_value());

  // Boundary values 127, 128, -128, -129, 200: accepted if DIGITS >= 3, rejected if DIGITS < 3.
  let boundaries: &[&[u8]] = &[&[127], &[128, 0], &[0x80], &[0x7f, 0xff], &[200, 0]];
  for &raw in boundaries {
    let parsed = D::checked_from_coefficient_le(raw);
    if D::DIGITS >= 3 {
      let val = parsed.unwrap();
      check_decimal_value_all_lengths(&val);
    } else {
      assert_eq!(parsed, None);
    }
  }

  // One digit too many: +10^DIGITS and -10^DIGITS must both return None.
  let too_big = BigUint::from(10u8).pow(D::DIGITS);
  assert_eq!(
    D::checked_from_coefficient_le(&pos_le_bytes(&too_big, true)),
    None
  );
  assert_eq!(
    D::checked_from_coefficient_le(&neg_le_bytes(&too_big)),
    None
  );

  // Long run of sign bytes that changes nothing.
  let mut long_zero = vec![0u8; 200];
  assert_eq!(D::checked_from_coefficient_le(&long_zero), Some(D::zero()));
  long_zero[0] = 1;
  assert_eq!(
    D::checked_from_coefficient_le(&long_zero),
    D::checked_from_coefficient_le(&[1])
  );
  let long_neg_one = vec![0xffu8; 200];
  assert_eq!(
    D::checked_from_coefficient_le(&long_neg_one),
    D::checked_from_coefficient_le(&[0xff])
  );
  if D::DIGITS >= 3 {
    let mut long_neg_128 = vec![0xffu8; 200];
    long_neg_128[0] = 0x80;
    assert_eq!(
      D::checked_from_coefficient_le(&long_neg_128),
      D::checked_from_coefficient_le(&[0x80])
    );
    let mut long_neg_129 = vec![0xffu8; 200];
    long_neg_129[0] = 0x7f;
    assert_eq!(
      D::checked_from_coefficient_le(&long_neg_129),
      D::checked_from_coefficient_le(&[0x7f, 0xff])
    );
    let mut long_pos_128 = vec![0u8; 200];
    long_pos_128[0] = 0x80;
    assert_eq!(
      D::checked_from_coefficient_le(&long_pos_128),
      D::checked_from_coefficient_le(&[0x80, 0x00])
    );
  }
}

#[test]
fn decimal_coefficients_all_storages_and_scaled() {
  // Signed: i8 (2 digits), i128 (38 digits), i256 (76 digits).
  check_signed_decimal_coefficients::<Decimal<U1, U1, i8>>();
  check_signed_decimal_coefficients::<Decimal<U20, U18, i128>>();
  check_signed_decimal_coefficients::<Decimal<U58, U18, i256>>();

  // Unsigned: u64 (19 digits).
  type UnsignedDec = Decimal<U10, U9, u64>;
  for coeff in [0u64, 1, 127, 128, 200, 255, 256] {
    let val = UnsignedDec::from_repr(coeff).unwrap();
    check_decimal_value_all_lengths(&val);
  }
  check_decimal_value_all_lengths(&UnsignedDec::min_value());
  check_decimal_value_all_lengths(&UnsignedDec::max_value());
  // Unsigned coefficient 200 fits in 1 byte (`[200]`), whereas signed 200 needs 2 bytes.
  let u200 = UnsignedDec::from_repr(200).unwrap();
  let mut one_byte = [0u8; 1];
  assert_eq!(u200.checked_copy_coefficient_le(&mut one_byte), Some(()));
  assert_eq!(one_byte, [200]);
  let s200 = Decimal::<U20, U18, i128>::from_repr(200).unwrap();
  let mut sentinel = [0x5au8; 1];
  assert_eq!(s200.checked_copy_coefficient_le(&mut sentinel), None);
  assert_eq!(sentinel, [0x5a]);
  // One digit too many for u64 decimal (10^19 fits u64, rejected by DIGITS = 19).
  let over_u64 = 10_000_000_000_000_000_000u64.to_le_bytes();
  assert_eq!(UnsignedDec::checked_from_coefficient_le(&over_u64), None);
  // Long runs of sign bytes for unsigned.
  let long_zero = vec![0u8; 200];
  assert_eq!(
    UnsignedDec::checked_from_coefficient_le(&long_zero),
    Some(UnsignedDec::ZERO)
  );
  let long_ff = vec![0xffu8; 200];
  assert_eq!(UnsignedDec::checked_from_coefficient_le(&long_ff), None);

  // Scaled: writing ignores scale, reading produces scale 0.
  type ScaledDec = Scaled<Decimal<U20, U18, i128>>;
  check_signed_decimal_coefficients::<ScaledDec>();
  let with_scale: ScaledDec = "-1.2500".parse().unwrap();
  assert_eq!(with_scale.scale(), 4);
  let mut buf = [0u8; 16];
  assert_eq!(with_scale.checked_copy_coefficient_le(&mut buf), Some(()));
  let read_back = ScaledDec::checked_from_coefficient_le(&buf).unwrap();
  assert_eq!(read_back, with_scale);
  assert_eq!(read_back.scale(), 0);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type BoxedDec = Decimal<U58, U18, Int<U256, Box<[u64; 4]>>>;
    check_signed_decimal_coefficients::<BoxedDec>();

    // Coefficient 5 of a 256-bit boxed decimal fits in 1 byte; 0 fits in 0 bytes.
    let five = BoxedDec::checked_from_coefficient_le(&[5]).unwrap();
    let mut b1 = [0u8; 1];
    assert_eq!(five.checked_copy_coefficient_le(&mut b1), Some(()));
    assert_eq!(b1, [5]);
    assert_eq!(
      BoxedDec::zero().checked_copy_coefficient_le(&mut []),
      Some(())
    );

    type BoxedScaled = Scaled<BoxedDec>;
    check_signed_decimal_coefficients::<BoxedScaled>();
    let bs: BoxedScaled = "42.50000".parse().unwrap();
    assert_eq!(bs.scale(), 5);
    let mut b32 = [0u8; 32];
    assert_eq!(bs.checked_copy_coefficient_le(&mut b32), Some(()));
    let bs_back = BoxedScaled::checked_from_coefficient_le(&b32).unwrap();
    assert_eq!(bs_back, bs);
    assert_eq!(bs_back.scale(), 0);
  }
}

#[test]
fn non_default_limb_and_nonzero_round_trips() {
  let u = Uint::<U256, [u8; 32]>::from_limbs([0x11; 32]);
  let mut q_buf = [0u8; Uint::<U256, [u8; 32]>::MAX_QUANTITY_LEN];
  let q_text = u.write_quantity(&mut q_buf).unwrap();
  assert_eq!(
    Uint::<U256, [u8; 32]>::from_quantity(q_text.as_bytes()),
    Ok(u)
  );
  let mut f_buf = [0u8; Uint::<U256, [u8; 32]>::FIXED_HEX_LEN];
  let f_text = u.write_fixed_hex(&mut f_buf).unwrap();
  assert_eq!(
    Uint::<U256, [u8; 32]>::from_fixed_hex(f_text.as_bytes()),
    Ok(u)
  );

  let nz =
    NonZeroUint::<U256, [u128; 2]>::new(Uint::<U256, [u128; 2]>::from_limbs([1, 2])).unwrap();
  let mut nz_buf = [0u8; NonZeroUint::<U256, [u128; 2]>::MAX_QUANTITY_LEN];
  let nz_text = nz.write_quantity(&mut nz_buf).unwrap();
  assert_eq!(
    NonZeroUint::<U256, [u128; 2]>::from_quantity(nz_text.as_bytes()),
    Ok(nz)
  );
  assert_eq!(
    NonZeroUint::<U256, [u128; 2]>::from_prefixed(nz_text.as_bytes()),
    Ok(nz)
  );
  let mut nzf_buf = [0u8; NonZeroUint::<U256, [u128; 2]>::FIXED_HEX_LEN];
  let nzf_text = nz.write_fixed_hex(&mut nzf_buf).unwrap();
  assert_eq!(
    NonZeroUint::<U256, [u128; 2]>::from_fixed_hex(nzf_text.as_bytes()),
    Ok(nz)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn boxed_nonzero_quantity_and_prefixed_match_uint() {
  use karat::{traits::FixedNonZero, typenum::U65536};

  macro_rules! check_width {
    ($bits_ty:ty, $limbs:expr, $bits:expr) => {{
      type BoxU = Uint<$bits_ty, Box<[u64; $limbs]>>;
      type BoxNz = NonZeroUint<$bits_ty, Box<[u64; $limbs]>>;

      let hex_len = $bits / 4;
      let max_hex = format!("0x{}", "f".repeat(hex_len));
      let over_hex = format!("0x1{}", "0".repeat(hex_len));
      let over_bad_hex = format!("0x{}g", "f".repeat(hex_len));

      // Quantity: zero is refused with Zero; every other input matches Uint.
      assert!(FixedInteger::is_zero(&BoxU::from_quantity(b"0x0").unwrap()));
      let q_zero = BoxNz::from_quantity(b"0x0").unwrap_err();
      assert_eq!(
        (q_zero.kind(), q_zero.index()),
        (ParseNumberErrorKind::Zero, 2)
      );

      for good in [b"0x1".as_slice(), max_hex.as_bytes()] {
        let expected = BoxU::from_quantity(good).unwrap();
        let actual = BoxNz::from_quantity(good).unwrap();
        assert_eq!(FixedNonZero::get(actual), expected);
      }

      for bad in [over_hex.as_bytes(), b"0x1g".as_slice(), b"".as_slice()] {
        assert_eq!(
          BoxNz::from_quantity(bad).unwrap_err(),
          BoxU::from_quantity(bad).unwrap_err()
        );
      }

      // Prefixed: zero and empty are refused with Zero; every other input matches Uint.
      for (zero_text, index) in [
        (b"0x0".as_slice(), 2usize),
        (b"0o0".as_slice(), 2),
        (b"0b0".as_slice(), 2),
        (b"0".as_slice(), 0),
        (b"00_00".as_slice(), 0),
        (b"_".as_slice(), 0),
        (b"".as_slice(), 0),
      ] {
        assert!(FixedInteger::is_zero(
          &BoxU::from_prefixed(zero_text).unwrap()
        ));
        let err = BoxNz::from_prefixed(zero_text).unwrap_err();
        assert_eq!(
          (err.kind(), err.index()),
          (ParseNumberErrorKind::Zero, index)
        );
      }

      for good in [
        b"0x1".as_slice(),
        b"0x00_01".as_slice(),
        b"1".as_slice(),
        b"0o1".as_slice(),
        b"0b1".as_slice(),
        max_hex.as_bytes(),
      ] {
        let expected = BoxU::from_prefixed(good).unwrap();
        let actual = BoxNz::from_prefixed(good).unwrap();
        assert_eq!(FixedNonZero::get(actual), expected);
      }

      for bad in [
        over_hex.as_bytes(),
        b"0x1g".as_slice(),
        b"123z".as_slice(),
        over_bad_hex.as_bytes(),
      ] {
        assert_eq!(
          BoxNz::from_prefixed(bad).unwrap_err(),
          BoxU::from_prefixed(bad).unwrap_err()
        );
      }
    }};
  }

  check_width!(U256, 4, 256);
  check_width!(U65536, 1024, 65536);
}
