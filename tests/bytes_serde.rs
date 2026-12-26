//! Integration tests for deterministic `serde` support on `FixedBytes`, `FixedHash`, and
//! `FixedBits` (default impls, `fixed_hex`, `raw_bytes`, and `hex_no_prefix`).

#![cfg(feature = "serde")]

use core::{
  fmt::{Debug, Display},
  str::FromStr,
};
use std::io;

use karat::{
  B8, B32, B128, B160, B256, B512, B520, B768, B1024, B2048, FixedBits, FixedBytes,
  FixedBytesArray, FixedHash, H1, H8, H20, H128, H160, H256, H768, H2048, HashBytesArray, b0, b1,
  b16, b256, b2048, b4096,
  serde::{fixed_hex, hex_no_prefix, raw_bytes},
  traits::FixedByteSeq,
  web3::{Address, BlockNonce, Bloom, CompressedPubkey, EthSignature, Selector, Signature, TxHash},
};
use serde_core::{Serialize, de::DeserializeOwned};
use serde_json::error::Category;
use serde_test::{
  Compact, Configure, Readable, Token, assert_de_tokens, assert_de_tokens_error, assert_tokens,
};
use typenum::{Add1, Sum, U0, U1, U8, U12, U20, U64, U130, U160, U256, U8192, U65536, U131072};

const HEX_EXPECTED: &str = "expected a hexadecimal string";
const BYTES_EXPECTED: &str = "expected an array of bytes";

/// Encodes every ASCII character in `text` as a JSON `\u00XX` escape sequence.
fn escape_json_str(text: &str) -> String {
  let mut out = String::from("\"");
  for byte in text.bytes() {
    out.push_str(&format!("\\u{byte:04x}"));
  }
  out.push('"');
  out
}

/// Reader that yields its bytes and then fails with `ConnectionReset`.
struct FailingReader(&'static [u8]);

impl io::Read for FailingReader {
  fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
    if self.0.is_empty() {
      return Err(io::Error::new(io::ErrorKind::ConnectionReset, "dropped"));
    }
    let len = buf.len().min(self.0.len());
    let (head, rest) = self.0.split_at(len);
    buf[..len].copy_from_slice(head);
    self.0 = rest;
    Ok(len)
  }
}

/// Wrapper struct exercising `karat::serde::fixed_hex::{required, optional}`.
#[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
#[serde(crate = "serde_full", bound = "")]
struct FixedHexWrap<T: fixed_hex::FixedHex> {
  #[serde(with = "karat::serde::fixed_hex::required")]
  req: T,
  #[serde(default, with = "karat::serde::fixed_hex::optional")]
  opt: Option<T>,
}

/// Wrapper struct exercising `karat::serde::raw_bytes::{required, optional}`.
#[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
#[serde(crate = "serde_full", bound = "")]
struct RawBytesWrap<T: raw_bytes::RawBytes> {
  #[serde(with = "karat::serde::raw_bytes::required")]
  req: T,
  #[serde(default, with = "karat::serde::raw_bytes::optional")]
  opt: Option<T>,
}

/// Wrapper struct exercising `karat::serde::hex_no_prefix::{required, optional}`.
#[derive(Clone, Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
#[serde(crate = "serde_full", bound = "")]
struct HexNoPrefixWrap<T: hex_no_prefix::HexNoPrefix> {
  #[serde(with = "karat::serde::hex_no_prefix::required")]
  req: T,
  #[serde(default, with = "karat::serde::hex_no_prefix::optional")]
  opt: Option<T>,
}

/// Checks default `Serialize` / `Deserialize` across `serde_json` (borrowed, `\uXXXX` escaped,
/// `from_reader`, `Value`), uppercase `0X` input, and `postcard`.
#[inline(never)]
fn check_default_round_trip<T>(value: &T)
where
  T: Serialize + DeserializeOwned + Display + Debug + PartialEq + Eq,
{
  let text = value.to_string();
  let json = serde_json::to_string(value).unwrap();
  assert_eq!(json, format!("\"{text}\""));
  assert_eq!(serde_json::from_str::<T>(&json).unwrap(), *value);

  // `\uXXXX`-escaped JSON string exercises non-borrowed `visit_str` / `visit_string`.
  let escaped = escape_json_str(&text);
  assert_eq!(serde_json::from_str::<T>(&escaped).unwrap(), *value);

  // `serde_json::from_reader` streams through its scratch buffer.
  assert_eq!(
    serde_json::from_reader::<_, T>(json.as_bytes()).unwrap(),
    *value
  );

  // `serde_json::Value` round-trip.
  let val = serde_json::to_value(value).unwrap();
  assert_eq!(val, serde_json::Value::String(text.clone()));
  assert_eq!(serde_json::from_value::<T>(val).unwrap(), *value);

  // Uppercase prefix and digits deserialize identically.
  let upper = text.to_ascii_uppercase();
  assert_eq!(
    serde_json::from_str::<T>(&format!("\"{upper}\"")).unwrap(),
    *value
  );

  // `postcard` writes the exact same `0x...` string (no `is_human_readable()` branching).
  let wire = postcard::to_stdvec(value).unwrap();
  assert_eq!(wire, postcard::to_stdvec(&text).unwrap());
  assert_eq!(postcard::from_bytes::<T>(&wire).unwrap(), *value);
}

/// Checks `karat::serde::fixed_hex::{required, optional}` across JSON and postcard.
#[inline(never)]
fn check_fixed_hex_helper<T>(value: T)
where
  T: fixed_hex::FixedHex + Display + Debug + PartialEq + Eq + Clone,
{
  let text = value.to_string();
  let some_wrap = FixedHexWrap {
    req: value.clone(),
    opt: Some(value.clone()),
  };
  let none_wrap = FixedHexWrap {
    req: value,
    opt: None,
  };

  let json_some = serde_json::to_string(&some_wrap).unwrap();
  assert_eq!(json_some, format!(r#"{{"req":"{text}","opt":"{text}"}}"#));
  assert_eq!(
    serde_json::from_str::<FixedHexWrap<T>>(&json_some).unwrap(),
    some_wrap
  );
  assert_eq!(
    serde_json::from_reader::<_, FixedHexWrap<T>>(json_some.as_bytes()).unwrap(),
    some_wrap
  );
  let escaped = format!(
    r#"{{"req":{},"opt":{}}}"#,
    escape_json_str(&text),
    escape_json_str(&text.to_ascii_uppercase())
  );
  assert_eq!(
    serde_json::from_str::<FixedHexWrap<T>>(&escaped).unwrap(),
    some_wrap
  );
  let val = serde_json::to_value(&some_wrap).unwrap();
  assert_eq!(
    serde_json::from_value::<FixedHexWrap<T>>(val).unwrap(),
    some_wrap
  );

  let json_none = serde_json::to_string(&none_wrap).unwrap();
  assert_eq!(json_none, format!(r#"{{"req":"{text}","opt":null}}"#));
  assert_eq!(
    serde_json::from_str::<FixedHexWrap<T>>(&json_none).unwrap(),
    none_wrap
  );
  let json_missing = format!(r#"{{"req":"{text}"}}"#);
  assert_eq!(
    serde_json::from_str::<FixedHexWrap<T>>(&json_missing).unwrap(),
    none_wrap
  );

  let wire_some = postcard::to_stdvec(&some_wrap).unwrap();
  assert_eq!(
    postcard::from_bytes::<FixedHexWrap<T>>(&wire_some).unwrap(),
    some_wrap
  );
  let wire_none = postcard::to_stdvec(&none_wrap).unwrap();
  assert_eq!(
    postcard::from_bytes::<FixedHexWrap<T>>(&wire_none).unwrap(),
    none_wrap
  );
}

/// Checks `karat::serde::hex_no_prefix::{required, optional}` across JSON and postcard.
#[inline(never)]
fn check_hex_no_prefix_helper<T>(value: T, expected_bare: &str)
where
  T: hex_no_prefix::HexNoPrefix + Debug + PartialEq + Eq + Clone,
{
  let some_wrap = HexNoPrefixWrap {
    req: value.clone(),
    opt: Some(value.clone()),
  };
  let none_wrap = HexNoPrefixWrap {
    req: value,
    opt: None,
  };

  let json_some = serde_json::to_string(&some_wrap).unwrap();
  assert_eq!(
    json_some,
    format!(r#"{{"req":"{expected_bare}","opt":"{expected_bare}"}}"#)
  );
  assert_eq!(
    serde_json::from_str::<HexNoPrefixWrap<T>>(&json_some).unwrap(),
    some_wrap
  );
  assert_eq!(
    serde_json::from_reader::<_, HexNoPrefixWrap<T>>(json_some.as_bytes()).unwrap(),
    some_wrap
  );

  let upper = expected_bare.to_ascii_uppercase();
  let prefixed_json = format!(r#"{{"req":"0x{expected_bare}","opt":"0X{upper}"}}"#);
  assert_eq!(
    serde_json::from_str::<HexNoPrefixWrap<T>>(&prefixed_json).unwrap(),
    some_wrap
  );
  let escaped_json = format!(
    r#"{{"req":{},"opt":{}}}"#,
    escape_json_str(expected_bare),
    escape_json_str(&format!("0x{upper}"))
  );
  assert_eq!(
    serde_json::from_str::<HexNoPrefixWrap<T>>(&escaped_json).unwrap(),
    some_wrap
  );

  let val = serde_json::to_value(&some_wrap).unwrap();
  assert_eq!(
    serde_json::from_value::<HexNoPrefixWrap<T>>(val).unwrap(),
    some_wrap
  );

  let json_none = serde_json::to_string(&none_wrap).unwrap();
  assert_eq!(
    json_none,
    format!(r#"{{"req":"{expected_bare}","opt":null}}"#)
  );
  assert_eq!(
    serde_json::from_str::<HexNoPrefixWrap<T>>(&json_none).unwrap(),
    none_wrap
  );
  assert_eq!(
    serde_json::from_str::<HexNoPrefixWrap<T>>(&format!(r#"{{"req":"{expected_bare}"}}"#)).unwrap(),
    none_wrap
  );

  let wire_some = postcard::to_stdvec(&some_wrap).unwrap();
  assert_eq!(
    wire_some,
    postcard::to_stdvec(&(expected_bare, Some(expected_bare))).unwrap()
  );
  assert_eq!(
    postcard::from_bytes::<HexNoPrefixWrap<T>>(&wire_some).unwrap(),
    some_wrap
  );
  let wire_none = postcard::to_stdvec(&none_wrap).unwrap();
  assert_eq!(
    postcard::from_bytes::<HexNoPrefixWrap<T>>(&wire_none).unwrap(),
    none_wrap
  );
}

/// Checks `karat::serde::raw_bytes::{required, optional}` across JSON (`[u8, ...]`), `Value`,
/// and `postcard`.
#[inline(never)]
fn check_raw_bytes_helper<T>(value: T, expected_bytes: &[u8])
where
  T: raw_bytes::RawBytes + Debug + PartialEq + Eq + Clone,
{
  let some_wrap = RawBytesWrap {
    req: value.clone(),
    opt: Some(value.clone()),
  };
  let none_wrap = RawBytesWrap {
    req: value,
    opt: None,
  };

  let arr_json = serde_json::to_string(expected_bytes).unwrap();
  let json_some = serde_json::to_string(&some_wrap).unwrap();
  assert_eq!(
    json_some,
    format!(r#"{{"req":{arr_json},"opt":{arr_json}}}"#)
  );
  assert_eq!(
    serde_json::from_str::<RawBytesWrap<T>>(&json_some).unwrap(),
    some_wrap
  );
  assert_eq!(
    serde_json::from_reader::<_, RawBytesWrap<T>>(json_some.as_bytes()).unwrap(),
    some_wrap
  );
  let val = serde_json::to_value(&some_wrap).unwrap();
  assert_eq!(
    serde_json::from_value::<RawBytesWrap<T>>(val).unwrap(),
    some_wrap
  );

  let json_none = serde_json::to_string(&none_wrap).unwrap();
  assert_eq!(json_none, format!(r#"{{"req":{arr_json},"opt":null}}"#));
  assert_eq!(
    serde_json::from_str::<RawBytesWrap<T>>(&json_none).unwrap(),
    none_wrap
  );
  assert_eq!(
    serde_json::from_str::<RawBytesWrap<T>>(&format!(r#"{{"req":{arr_json}}}"#)).unwrap(),
    none_wrap
  );

  let wire_some = postcard::to_stdvec(&some_wrap).unwrap();
  assert_eq!(
    postcard::from_bytes::<RawBytesWrap<T>>(&wire_some).unwrap(),
    some_wrap
  );
  let wire_none = postcard::to_stdvec(&none_wrap).unwrap();
  assert_eq!(
    postcard::from_bytes::<RawBytesWrap<T>>(&wire_none).unwrap(),
    none_wrap
  );
}

/// Builds deterministic big-endian bytes of length `ceil(bits / 8)`, masking bits above `bits`.
fn pattern_bytes(bits: u32) -> Vec<u8> {
  let len = bits.div_ceil(8) as usize;
  let mut out: Vec<u8> = (0..len)
    .map(|i| ((i.wrapping_mul(37)).wrapping_add(0xa5)) as u8)
    .collect();
  if let Some(first) = out.first_mut() {
    let rem = bits % 8;
    if rem != 0 {
      *first &= (1u8 << rem) - 1;
    }
  }
  out
}

/// Tests all four serde surfaces (`default`, `fixed_hex`, `hex_no_prefix`, `raw_bytes`) on a
/// `FixedByteSeq` value.
#[inline(never)]
fn check_all_surfaces<T>(value: T, expected_bytes: &[u8])
where
  T: FixedByteSeq
    + Serialize
    + DeserializeOwned
    + fixed_hex::FixedHex
    + hex_no_prefix::HexNoPrefix
    + raw_bytes::RawBytes,
{
  let display = value.to_string();
  let bare = display.strip_prefix("0x").unwrap();
  check_default_round_trip(&value);
  check_fixed_hex_helper(value.clone());
  check_hex_no_prefix_helper(value.clone(), bare);
  check_raw_bytes_helper(value, expected_bytes);
}

/// Checks `serde_test` tokens (bare, `Readable`, `Compact`, `BorrowedStr`, `String`, `Bytes`,
/// `BorrowedBytes`, `ByteBuf`, `Seq`, `Some`, `None`, `Unit`) with zero leaked allocations.
#[test]
fn serde_test_tokens_across_modes_and_helpers() {
  // Zero bits (`U0`).
  assert_tokens(&FixedBytes::<U0>::ZERO, &[Token::Str("0x")]);
  assert_tokens(&FixedHash::<U0>::ZERO.readable(), &[Token::Str("0x")]);
  assert_tokens(&FixedHash::<U0>::ZERO.compact(), &[Token::Str("0x")]);
  assert_de_tokens(&FixedBytes::<U0>::ZERO, &[Token::BorrowedStr("0X")]);
  assert_de_tokens(&FixedHash::<U0>::ZERO, &[Token::String("0x")]);

  // Partial width (`H20`) and whole-byte widths (`B32`, `H160`, `H256`, `H520`, `B2048`).
  let h20 = H20::try_from_slice(&[0x0a, 0xbc, 0xde]).unwrap();
  assert_tokens(&h20, &[Token::Str("0x0abcde")]);
  assert_tokens(&h20.readable(), &[Token::Str("0x0abcde")]);
  assert_tokens(&h20.compact(), &[Token::Str("0x0abcde")]);
  assert_de_tokens(&h20, &[Token::String("0X0ABCDE")]);

  let sel = B32::from_be_bytes([0xa9, 0x05, 0x9c, 0xbb]);
  assert_tokens(&sel, &[Token::Str("0xa9059cbb")]);
  assert_tokens(&sel.readable(), &[Token::Str("0xa9059cbb")]);
  assert_tokens(&sel.compact(), &[Token::Str("0xa9059cbb")]);

  let addr = Address::repeat_byte(0x12);
  const ADDR_HEX: &str = "0x1212121212121212121212121212121212121212";
  const ADDR_BARE: &str = "1212121212121212121212121212121212121212";
  assert_tokens(&addr, &[Token::Str(ADDR_HEX)]);
  assert_tokens(&addr.compact(), &[Token::Str(ADDR_HEX)]);

  let h256 = H256::repeat_byte(0xab);
  const H256_HEX: &str = "0xabababababababababababababababababababababababababababababababab";
  assert_tokens(&h256, &[Token::Str(H256_HEX)]);
  assert_tokens(&h256.compact(), &[Token::Str(H256_HEX)]);

  let sig65 = EthSignature::repeat_byte(0x5a);
  const SIG65_HEX: &str = concat!(
    "0x",
    "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
    "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a"
  );
  assert_tokens(&sig65, &[Token::Str(SIG65_HEX)]);
  assert_tokens(&sig65.compact(), &[Token::Str(SIG65_HEX)]);

  // `fixed_hex` helper (`Some`, `None`, `Unit`).
  let fh_some = FixedHexWrap {
    req: addr,
    opt: Some(addr),
  };
  let fh_none = FixedHexWrap {
    req: addr,
    opt: None,
  };
  assert_tokens(
    &fh_some,
    &[
      Token::Struct {
        name: "FixedHexWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str(ADDR_HEX),
      Token::Str("opt"),
      Token::Some,
      Token::Str(ADDR_HEX),
      Token::StructEnd,
    ],
  );
  assert_tokens(
    &fh_none,
    &[
      Token::Struct {
        name: "FixedHexWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str(ADDR_HEX),
      Token::Str("opt"),
      Token::None,
      Token::StructEnd,
    ],
  );
  assert_de_tokens(
    &fh_none,
    &[
      Token::Struct {
        name: "FixedHexWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str(ADDR_HEX),
      Token::Str("opt"),
      Token::Unit,
      Token::StructEnd,
    ],
  );

  // `hex_no_prefix` helper (`Str`, `BorrowedStr`, `String`, `Some`, `None`, `Unit`).
  let np_some = HexNoPrefixWrap {
    req: addr,
    opt: Some(addr),
  };
  let np_none = HexNoPrefixWrap {
    req: addr,
    opt: None,
  };
  assert_tokens(
    &np_some,
    &[
      Token::Struct {
        name: "HexNoPrefixWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str(ADDR_BARE),
      Token::Str("opt"),
      Token::Some,
      Token::Str(ADDR_BARE),
      Token::StructEnd,
    ],
  );
  assert_de_tokens(
    &np_some,
    &[
      Token::Struct {
        name: "HexNoPrefixWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::BorrowedStr(ADDR_HEX),
      Token::Str("opt"),
      Token::Some,
      Token::String(ADDR_BARE),
      Token::StructEnd,
    ],
  );
  assert_de_tokens(
    &np_none,
    &[
      Token::Struct {
        name: "HexNoPrefixWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str(ADDR_BARE),
      Token::Str("opt"),
      Token::Unit,
      Token::StructEnd,
    ],
  );

  // `raw_bytes` helper (`Bytes`, `BorrowedBytes`, `ByteBuf`, `Seq`, `Some`, `None`, `Unit`).
  const SEL_BYTES: &[u8] = &[0xa9, 0x05, 0x9c, 0xbb];
  let rb_some = RawBytesWrap {
    req: sel,
    opt: Some(sel),
  };
  let rb_none = RawBytesWrap {
    req: sel,
    opt: None,
  };
  let rb_tokens = [
    Token::Struct {
      name: "RawBytesWrap",
      len: 2,
    },
    Token::Str("req"),
    Token::Bytes(SEL_BYTES),
    Token::Str("opt"),
    Token::Some,
    Token::Bytes(SEL_BYTES),
    Token::StructEnd,
  ];
  assert_tokens(&rb_some, &rb_tokens);
  assert_tokens(&rb_some.clone().readable(), &rb_tokens);
  assert_tokens(&rb_some.clone().compact(), &rb_tokens);
  assert_de_tokens(
    &rb_some,
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::BorrowedBytes(SEL_BYTES),
      Token::Str("opt"),
      Token::Some,
      Token::ByteBuf(SEL_BYTES),
      Token::StructEnd,
    ],
  );
  assert_de_tokens(
    &rb_none,
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Seq { len: Some(4) },
      Token::U8(0xa9),
      Token::U8(0x05),
      Token::U8(0x9c),
      Token::U8(0xbb),
      Token::SeqEnd,
      Token::Str("opt"),
      Token::Unit,
      Token::StructEnd,
    ],
  );

  // `raw_bytes` and `hex_no_prefix` on `FixedBits`.
  let bits = b16::from_be_bytes([0xde, 0xad]);
  assert_tokens(
    &RawBytesWrap {
      req: bits,
      opt: None,
    },
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Bytes(&[0xde, 0xad]),
      Token::Str("opt"),
      Token::None,
      Token::StructEnd,
    ],
  );
  assert_tokens(
    &HexNoPrefixWrap {
      req: bits,
      opt: Some(bits),
    },
    &[
      Token::Struct {
        name: "HexNoPrefixWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Str("dead"),
      Token::Str("opt"),
      Token::Some,
      Token::Str("dead"),
      Token::StructEnd,
    ],
  );
}

#[test]
fn round_trip_zero_partial_native_and_array_widths() {
  // Zero bits (`U0`).
  check_all_surfaces(FixedBytes::<U0>::ZERO, &[]);
  check_all_surfaces(FixedHash::<U0>::ZERO, &[]);

  // Partial-byte widths (`U1`, `U12`, `U20`, `U130`).
  check_all_surfaces(FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap(), &[0x01]);
  check_all_surfaces(H1::try_from_slice(&[0x01]).unwrap(), &[0x01]);
  check_all_surfaces(H1::ZERO, &[0x00]);
  check_all_surfaces(
    FixedBytes::<U12>::try_from_slice(&[0x0a, 0xbc]).unwrap(),
    &[0x0a, 0xbc],
  );
  check_all_surfaces(
    H20::try_from_slice(&[0x0a, 0xbc, 0xde]).unwrap(),
    &[0x0a, 0xbc, 0xde],
  );
  let p130 = pattern_bytes(130);
  check_all_surfaces(FixedBytes::<U130>::try_from_slice(&p130).unwrap(), &p130);
  check_all_surfaces(FixedHash::<U130>::try_from_slice(&p130).unwrap(), &p130);

  // Native whole-byte widths.
  check_all_surfaces(B8::from_be_bytes([0xab]), &[0xab]);
  check_all_surfaces(H8::from_be_bytes([0xcd]), &[0xcd]);
  check_all_surfaces(
    Selector::from_be_bytes([0xa9, 0x05, 0x9c, 0xbb]),
    &[0xa9, 0x05, 0x9c, 0xbb],
  );
  check_all_surfaces(
    BlockNonce::from_be_bytes([1, 2, 3, 4, 5, 6, 7, 8]),
    &[1, 2, 3, 4, 5, 6, 7, 8],
  );
  let p128 = pattern_bytes(128);
  check_all_surfaces(B128::try_from_slice(&p128).unwrap(), &p128);
  check_all_surfaces(H128::try_from_slice(&p128).unwrap(), &p128);

  // Wire-order `[u8; N]` and word-order `[u64; N]` up to `65` B stack fast-path boundary (`H520`).
  let p160 = pattern_bytes(160);
  check_all_surfaces(B160::try_from_slice(&p160).unwrap(), &p160);
  check_all_surfaces(Address::try_from_slice(&p160).unwrap(), &p160);
  check_all_surfaces(
    FixedBytes::<U160, [u64; 3]>::try_from_slice(&p160).unwrap(),
    &p160,
  );

  let p256 = pattern_bytes(256);
  check_all_surfaces(B256::try_from_slice(&p256).unwrap(), &p256);
  check_all_surfaces(TxHash::try_from_slice(&p256).unwrap(), &p256);
  check_all_surfaces(FixedBytesArray::<32>::try_from_slice(&p256).unwrap(), &p256);
  check_all_surfaces(HashBytesArray::<32>::try_from_slice(&p256).unwrap(), &p256);
  check_all_surfaces(
    FixedBytes::<U256, [u128; 2]>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  check_all_surfaces(
    FixedHash::<U64, [u16; 4]>::try_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]).unwrap(),
    &[1, 2, 3, 4, 5, 6, 7, 8],
  );

  let p264 = pattern_bytes(264);
  check_all_surfaces(CompressedPubkey::try_from_slice(&p264).unwrap(), &p264);

  let p512 = pattern_bytes(512);
  check_all_surfaces(B512::try_from_slice(&p512).unwrap(), &p512);
  check_all_surfaces(Signature::try_from_slice(&p512).unwrap(), &p512);

  let p520 = pattern_bytes(520);
  check_all_surfaces(B520::try_from_slice(&p520).unwrap(), &p520);
  check_all_surfaces(EthSignature::try_from_slice(&p520).unwrap(), &p520);
}

#[test]
fn round_trip_wide_collect_str_and_raw_bytes() {
  // Above `65` B (`collect_str` path for hex).
  let p768 = pattern_bytes(768);
  check_all_surfaces(B768::try_from_slice(&p768).unwrap(), &p768);
  check_all_surfaces(H768::try_from_slice(&p768).unwrap(), &p768);

  let p1024 = pattern_bytes(1024);
  check_all_surfaces(B1024::try_from_slice(&p1024).unwrap(), &p1024);

  let p2048 = pattern_bytes(2048);
  check_all_surfaces(Bloom::try_from_slice(&p2048).unwrap(), &p2048);
  check_all_surfaces(H2048::try_from_slice(&p2048).unwrap(), &p2048);

  // `1025` bytes (`8193` bits), over the default `[u64; 129]`.
  let p8193 = pattern_bytes(8193);
  let v8193 = FixedBytes::<Add1<U8192>>::try_from_slice(&p8193).unwrap();
  check_all_surfaces(v8193, &p8193);

  // `8192` bytes (`65536` bits): full `ByteWidth` ceiling in `no_std`.
  let p65536 = pattern_bytes(65536);
  let v65536 = FixedBytes::<U65536>::try_from_slice(&p65536).unwrap();
  let wire = postcard::to_stdvec(&RawBytesWrap {
    req: v65536,
    opt: None,
  })
  .unwrap();
  let back: RawBytesWrap<FixedBytes<U65536>> = postcard::from_bytes(&wire).unwrap();
  assert_eq!(back.req, v65536);
  let json_hex = serde_json::to_string(&v65536).unwrap();
  assert_eq!(
    serde_json::from_str::<FixedBytes<U65536>>(&json_hex).unwrap(),
    v65536
  );
}

/// Above 65 bytes the writer passes the text on in pieces: the digits are pinned as a literal.
#[test]
fn text_above_65_bytes_is_the_literal() {
  const DIGITS: &str = concat!(
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    "202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f",
    "404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f",
  );

  fn check<T>(value: T)
  where
    T: fixed_hex::FixedHex
      + hex_no_prefix::HexNoPrefix
      + Serialize
      + DeserializeOwned
      + Copy
      + Debug
      + Display
      + PartialEq,
  {
    assert_eq!(value.to_string(), format!("0x{DIGITS}"));
    let json = format!(r#""0x{DIGITS}""#);
    assert_eq!(serde_json::to_string(&value).unwrap(), json);
    assert_eq!(serde_json::from_str::<T>(&json).unwrap(), value);

    let wrap = FixedHexWrap {
      req: value,
      opt: Some(value),
    };
    let json = format!(r#"{{"req":"0x{DIGITS}","opt":"0x{DIGITS}"}}"#);
    assert_eq!(serde_json::to_string(&wrap).unwrap(), json);
    assert_eq!(
      serde_json::from_str::<FixedHexWrap<T>>(&json).unwrap(),
      wrap
    );

    let wrap = HexNoPrefixWrap {
      req: value,
      opt: Some(value),
    };
    let json = format!(r#"{{"req":"{DIGITS}","opt":"{DIGITS}"}}"#);
    assert_eq!(serde_json::to_string(&wrap).unwrap(), json);
    assert_eq!(
      serde_json::from_str::<HexNoPrefixWrap<T>>(&json).unwrap(),
      wrap
    );
  }

  let bytes: [u8; 96] = core::array::from_fn(|i| i as u8);
  check(B768::from_be_bytes(bytes));
  check(H768::from_be_bytes(bytes));
  check(FixedBytesArray::<96>::from_be_bytes(bytes));
}

/// Above 8192 bytes, and above 16384, every inline storage writes the same `raw_bytes`, and reads
/// them from a byte string and from a sequence, in a build without a heap as in one with it.
#[test]
fn raw_bytes_above_16_kib_in_every_storage() {
  type Wide = Sum<U131072, U8>;

  #[inline(never)]
  fn check<T: raw_bytes::RawBytes + Debug + PartialEq>(value: T, raw: &[u8]) {
    let wrap = RawBytesWrap {
      req: value,
      opt: None,
    };
    let array = serde_json::to_string(raw).unwrap();
    let json = serde_json::to_string(&wrap).unwrap();
    assert_eq!(json, format!(r#"{{"req":{array},"opt":null}}"#));
    assert_eq!(
      serde_json::from_str::<RawBytesWrap<T>>(&json).unwrap(),
      wrap
    );

    // `None` follows the bytes as one byte.
    let wire = postcard::to_stdvec(&wrap).unwrap();
    assert_eq!(wire[wire.len() - 1 - raw.len()..wire.len() - 1], *raw);
    assert_eq!(
      postcard::from_bytes::<RawBytesWrap<T>>(&wire).unwrap(),
      wrap
    );

    let longer = json.replace("],", ",0],");
    let err = serde_json::from_str::<RawBytesWrap<T>>(&longer).unwrap_err();
    let expected = format!("expected {} bytes", raw.len());
    assert!(err.to_string().starts_with(&expected), "{err}");
  }

  // An unoptimized build copies the values, of 32 KiB each, many times.
  let checks = || {
    let raw = pattern_bytes(65_537);
    check(
      FixedBytes::<Add1<U65536>, [u64; 2048]>::try_from_slice(&raw).unwrap(),
      &raw,
    );
    let raw = pattern_bytes(131_080);
    check(
      FixedBytes::<Wide, [u64; 4096]>::try_from_slice(&raw).unwrap(),
      &raw,
    );
    check(
      FixedHash::<Wide, [u8; 32_768]>::try_from_slice(&raw).unwrap(),
      &raw,
    );
    check(
      FixedBits::<Wide, [u64; 4096]>::checked_from_be_slice(&raw).unwrap(),
      &raw,
    );
  };
  std::thread::Builder::new()
    .stack_size(64 << 20)
    .spawn(checks)
    .unwrap()
    .join()
    .unwrap();
}

#[test]
fn fixed_bits_raw_bytes_and_hex_no_prefix_match_fixed_bytes() {
  // Zero bits (`b0`).
  check_hex_no_prefix_helper(b0::ZERO, "");
  check_raw_bytes_helper(b0::ZERO, &[]);

  // Partial widths (`b1`, `FixedBits<U12>`, `FixedBits<U20>`).
  let one = b1::from_str("0x01").unwrap();
  check_hex_no_prefix_helper(one, "01");
  check_raw_bytes_helper(one, &[0x01]);

  let twelve = FixedBits::<U12>::from_str("0x0abc").unwrap();
  check_hex_no_prefix_helper(twelve, "0abc");
  check_raw_bytes_helper(twelve, &[0x0a, 0xbc]);

  let twenty = FixedBits::<U20>::from_str("0x0abcde").unwrap();
  check_hex_no_prefix_helper(twenty, "0abcde");
  check_raw_bytes_helper(twenty, &[0x0a, 0xbc, 0xde]);

  // Whole-byte widths including wide (`b16`, `b256`, `b2048`, `b4096`).
  let sixteen = b16::from_be_bytes([0xde, 0xad]);
  check_hex_no_prefix_helper(sixteen, "dead");
  check_raw_bytes_helper(sixteen, &[0xde, 0xad]);

  let p256 = pattern_bytes(256);
  let bits256: b256 = FixedBytes::<U256>::try_from_slice(&p256)
    .unwrap()
    .to_fixed_bits_be();
  let bare256 = bits256.to_string();
  let bare256 = bare256.strip_prefix("0x").unwrap();
  check_hex_no_prefix_helper(bits256, bare256);
  check_raw_bytes_helper(bits256, &p256);

  // Cross-family wire compatibility: `FixedBytes`, `FixedHash`, and `FixedBits` emit identical
  // `raw_bytes` and `hex_no_prefix` representations.
  let fb = B256::try_from_slice(&p256).unwrap();
  let fh = H256::try_from_slice(&p256).unwrap();
  assert_eq!(
    postcard::to_stdvec(&RawBytesWrap { req: fb, opt: None }).unwrap(),
    postcard::to_stdvec(&RawBytesWrap {
      req: bits256,
      opt: None
    })
    .unwrap()
  );
  assert_eq!(
    postcard::to_stdvec(&RawBytesWrap { req: fh, opt: None }).unwrap(),
    postcard::to_stdvec(&RawBytesWrap {
      req: bits256,
      opt: None
    })
    .unwrap()
  );
  assert_eq!(
    serde_json::to_string(&HexNoPrefixWrap { req: fb, opt: None }).unwrap(),
    serde_json::to_string(&HexNoPrefixWrap {
      req: bits256,
      opt: None
    })
    .unwrap()
  );

  // Every limb type at a partial width, filled and with limbs to spare.
  let p130 = pattern_bytes(130);
  macro_rules! check_limbs {
    ($($repr:ty),+ $(,)?) => {$(
      let bits = FixedBits::<U130, $repr>::checked_from_be_slice(&p130).unwrap();
      let bare = bits.to_string();
      check_hex_no_prefix_helper(bits, bare.strip_prefix("0x").unwrap());
      check_raw_bytes_helper(bits, &p130);
    )+};
  }
  check_limbs!([u8; 17], [u8; 20], [u16; 9], [u32; 5], [u64; 3], [u128; 2]);

  // Wide `FixedBits` (`b2048`, `b4096`).
  let p2048 = pattern_bytes(2048);
  let bits2048: b2048 = B2048::try_from_slice(&p2048).unwrap().to_fixed_bits_be();
  let bare2048 = bits2048.to_string();
  check_hex_no_prefix_helper(bits2048, bare2048.strip_prefix("0x").unwrap());
  check_raw_bytes_helper(bits2048, &p2048);

  let p4096 = pattern_bytes(4096);
  let bits4096 = b4096::checked_from_be_slice(&p4096).unwrap();
  let bare4096 = bits4096.to_string();
  check_hex_no_prefix_helper(bits4096, bare4096.strip_prefix("0x").unwrap());
  check_raw_bytes_helper(bits4096, &p4096);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn round_trip_heap_storages() {
  use std::rc::Rc;

  use karat::web3::BoxedBloom;

  let p2048 = pattern_bytes(2048);
  check_all_surfaces(BoxedBloom::try_from_slice(&p2048).unwrap(), &p2048);

  let p256 = pattern_bytes(256);
  check_all_surfaces(
    FixedBytes::<U256, Box<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  check_all_surfaces(
    FixedHash::<U256, Box<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  check_all_surfaces(
    FixedBytes::<U256, Rc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  check_all_surfaces(
    FixedHash::<U256, Rc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    check_all_surfaces(
      FixedBytes::<U256, Arc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
      &p256,
    );
    check_all_surfaces(
      FixedHash::<U256, Arc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
      &p256,
    );
  }

  let p160 = pattern_bytes(160);
  check_all_surfaces(
    FixedBytes::<U160, Box<[u8; 20]>>::try_from_slice(&p160).unwrap(),
    &p160,
  );
  let p130 = pattern_bytes(130);
  check_all_surfaces(
    FixedHash::<U130, Box<[u8; 17]>>::try_from_slice(&p130).unwrap(),
    &p130,
  );
  check_all_surfaces(FixedBytes::<U0, Box<[u8; 0]>>::zero(), &[]);
  check_all_surfaces(FixedHash::<U0, Box<[u8; 0]>>::zero(), &[]);

  // Heap-backed `FixedBits` in `raw_bytes` and `hex_no_prefix`.
  let bits_box = FixedBits::<U256, Box<[u64; 4]>>::checked_from_be_slice(&p256).unwrap();
  let bare = bits_box.to_string();
  check_hex_no_prefix_helper(bits_box.clone(), bare.strip_prefix("0x").unwrap());
  check_raw_bytes_helper(bits_box, &p256);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn round_trip_triomphe_arc_storage() {
  use triomphe::Arc as TriompheArc;
  use typenum::U2048;

  let p256 = pattern_bytes(256);
  check_all_surfaces(
    FixedBytes::<U256, TriompheArc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  check_all_surfaces(
    FixedHash::<U256, TriompheArc<[u64; 4]>>::try_from_slice(&p256).unwrap(),
    &p256,
  );
  let p2048 = pattern_bytes(2048);
  check_all_surfaces(
    FixedBytes::<U2048, TriompheArc<[u64; 32]>>::try_from_slice(&p2048).unwrap(),
    &p2048,
  );
}

#[test]
fn untagged_enum_and_flattened_struct_round_trip() {
  #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", untagged)]
  enum Payload {
    Hash(H256),
    Selector(B32),
    Raw {
      #[serde(with = "karat::serde::raw_bytes::required")]
      data: H160,
      #[serde(default, with = "karat::serde::raw_bytes::optional")]
      extra: Option<B32>,
    },
    Text(String),
  }

  let h: H256 = H256::repeat_byte(0xab);
  let s: B32 = B32::from_be_bytes([0xde, 0xad, 0xbe, 0xef]);
  let a: H160 = H160::repeat_byte(0x42);

  for item in [
    Payload::Hash(h),
    Payload::Selector(s),
    Payload::Raw {
      data: a,
      extra: Some(s),
    },
    Payload::Raw {
      data: a,
      extra: None,
    },
    // Bare hex without `0x` must NOT accidentally match `H256` or `B32`.
    Payload::Text(String::from("deadbeef")),
    Payload::Text(String::from("hello world")),
  ] {
    let json = serde_json::to_string(&item).unwrap();
    assert_eq!(serde_json::from_str::<Payload>(&json).unwrap(), item);
  }

  // `serde(flatten)` routes through serde's internal `Content` buffer.
  #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full")]
  struct Inner {
    hash: H256,
    #[serde(with = "karat::serde::raw_bytes::required")]
    raw: B32,
    #[serde(with = "karat::serde::hex_no_prefix::optional")]
    bare: Option<H160>,
  }

  #[derive(Debug, PartialEq, Eq, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full")]
  struct Outer {
    tag: u32,
    #[serde(flatten)]
    inner: Inner,
  }

  for bare in [Some(a), None] {
    let outer = Outer {
      tag: 7,
      inner: Inner {
        hash: h,
        raw: s,
        bare,
      },
    };
    let json = serde_json::to_string(&outer).unwrap();
    assert_eq!(serde_json::from_str::<Outer>(&json).unwrap(), outer);
  }
}

#[test]
fn default_and_fixed_hex_negative_cases_and_redaction() {
  // Missing prefix (`Prefix`).
  assert_de_tokens_error::<B32>(
    &[Token::Str("deadbeef")],
    "hexadecimal string without the 0x prefix",
  );
  assert_de_tokens_error::<FixedBytes<U0>>(
    &[Token::Str("")],
    "hexadecimal string without the 0x prefix",
  );
  assert_de_tokens_error::<H256>(
    &[Token::Str(
      "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )],
    "hexadecimal string without the 0x prefix",
  );

  // Wrong length (`Length`).
  assert_de_tokens_error::<B32>(
    &[Token::Str("0xdead")],
    "hexadecimal string does not match the width",
  );
  assert_de_tokens_error::<B32>(
    &[Token::Str("0xdeadbee")],
    "hexadecimal string does not match the width",
  );
  assert_de_tokens_error::<B32>(
    &[Token::Str("0xdeadbeef00")],
    "hexadecimal string does not match the width",
  );
  assert_de_tokens_error::<FixedBytes<U0>>(
    &[Token::Str("0x00")],
    "hexadecimal string does not match the width",
  );

  // Invalid digit (`InvalidDigit`), including `_`, space, and non-ASCII.
  for bad in ["0xdeadbeeg", "0xdead_eef", "0xdead bee", "0xdeadbeé"] {
    assert_de_tokens_error::<B32>(&[Token::Str(bad)], "invalid digit found in string");
  }

  // High-bit overflow (`Overflow`) on partial widths.
  assert_de_tokens_error::<FixedBytes<U1>>(
    &[Token::Str("0x02")],
    "hexadecimal string sets bits above the bit width",
  );
  assert_de_tokens_error::<H1>(
    &[Token::Str("0xff")],
    "hexadecimal string sets bits above the bit width",
  );
  assert_de_tokens_error::<FixedBytes<U12>>(
    &[Token::Str("0x1000")],
    "hexadecimal string sets bits above the bit width",
  );
  assert_de_tokens_error::<H20>(
    &[Token::Str("0x100000")],
    "hexadecimal string sets bits above the bit width",
  );
  assert_de_tokens_error::<FixedHash<U130>>(
    &[Token::Str("0x0400000000000000000000000000000000")],
    "hexadecimal string sets bits above the bit width",
  );

  // Non-string inputs receive exact fixed message with zero input leakage.
  for tokens in [
    &[Token::Bool(true)][..],
    &[Token::I8(-1)],
    &[Token::I64(-7_351_946)],
    &[Token::U8(7)],
    &[Token::U64(7_351_946)],
    &[Token::F32(1.5)],
    &[Token::F64(1.5)],
    &[Token::Char('a')],
    &[Token::Bytes(&[1, 2, 3, 4])],
    &[Token::BorrowedBytes(&[1, 2, 3, 4])],
    &[Token::ByteBuf(&[1, 2, 3, 4])],
    &[Token::None],
    &[Token::Some],
    &[Token::Unit],
    &[Token::Seq { len: Some(0) }],
    &[Token::Map { len: Some(0) }],
  ] {
    assert_de_tokens_error::<Readable<B32>>(tokens, HEX_EXPECTED);
    assert_de_tokens_error::<Compact<B32>>(tokens, HEX_EXPECTED);
    assert_de_tokens_error::<Readable<H160>>(tokens, HEX_EXPECTED);
    assert_de_tokens_error::<Compact<H160>>(tokens, HEX_EXPECTED);
  }

  for json in ["123456", "true", "null", "[1,2,3,4]", r#"{"a":1}"#] {
    let err = serde_json::from_str::<B32>(json).unwrap_err();
    assert_eq!(err.to_string(), HEX_EXPECTED, "{json}");
    assert_eq!(err.classify(), Category::Data, "{json}");
  }

  // Format errors (EOF, IO, postcard truncated / bad UTF-8) pass through with original category.
  let eof = serde_json::from_str::<B32>("\"0xdead").unwrap_err();
  assert_eq!(eof.classify(), Category::Eof);
  let io_err = serde_json::from_reader::<_, B32>(FailingReader(b"\"0xde")).unwrap_err();
  assert_eq!(io_err.classify(), Category::Io);
  assert_eq!(io_err.io_error_kind(), Some(io::ErrorKind::ConnectionReset));

  let wire = postcard::to_stdvec(&B32::from_be_bytes([1, 2, 3, 4])).unwrap();
  assert_eq!(
    postcard::from_bytes::<B32>(&wire[..wire.len() - 1]).unwrap_err(),
    postcard::Error::DeserializeUnexpectedEnd
  );
  let mut bad_utf8 = wire;
  bad_utf8[3] = 0xff;
  assert_eq!(
    postcard::from_bytes::<B32>(&bad_utf8).unwrap_err(),
    postcard::Error::DeserializeBadUtf8
  );
}

#[test]
fn raw_bytes_negative_cases_and_redaction() {
  // Wrong byte length via `Bytes` and `Seq` (`FixedBytes`, `FixedHash`, `FixedBits`).
  assert_de_tokens_error::<RawBytesWrap<B32>>(
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Bytes(&[1, 2, 3]),
    ],
    "expected 4 bytes",
  );
  assert_de_tokens_error::<RawBytesWrap<B8>>(
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Bytes(&[1, 2]),
    ],
    "expected 1 byte",
  );
  assert_de_tokens_error::<RawBytesWrap<FixedBytes<U0>>>(
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Seq { len: Some(1) },
      Token::U8(0),
      Token::SeqEnd,
    ],
    "expected 0 bytes",
  );
  assert_de_tokens_error::<RawBytesWrap<b0>>(
    &[
      Token::Struct {
        name: "RawBytesWrap",
        len: 2,
      },
      Token::Str("req"),
      Token::Bytes(&[0]),
    ],
    "expected 0 bytes",
  );

  // Surplus elements in JSON arrays report length error and drain cleanly.
  let err =
    serde_json::from_str::<RawBytesWrap<B32>>(r#"{"req":[1,2,3,4,5],"opt":null}"#).unwrap_err();
  assert!(err.to_string().starts_with("expected 4 bytes"), "{err}");

  // High-bit overflow on `FixedBytes`, `FixedHash`, and `FixedBits`.
  let err =
    serde_json::from_str::<RawBytesWrap<FixedBytes<U1>>>(r#"{"req":[2],"opt":null}"#).unwrap_err();
  assert!(
    err
      .to_string()
      .starts_with("byte slice sets bits above the bit width"),
    "{err}"
  );
  let err =
    serde_json::from_str::<RawBytesWrap<H20>>(r#"{"req":[16,0,0],"opt":null}"#).unwrap_err();
  assert!(
    err
      .to_string()
      .starts_with("byte slice sets bits above the bit width"),
    "{err}"
  );
  let err = serde_json::from_str::<RawBytesWrap<FixedBits<U12>>>(r#"{"req":[16,0],"opt":null}"#)
    .unwrap_err();
  assert!(
    err
      .to_string()
      .starts_with("byte slice sets bits above the bit width"),
    "{err}"
  );

  // Out-of-range sequence elements and non-byte inputs produce fixed input-redacting message.
  for bad_json in [
    r#"{"req":[256,0,0,0],"opt":null}"#,
    r#"{"req":[-1,0,0,0],"opt":null}"#,
    r#"{"req":["a",0,0,0],"opt":null}"#,
    r#"{"req":true,"opt":null}"#,
    r#"{"req":12345,"opt":null}"#,
    r#"{"req":{},"opt":null}"#,
  ] {
    let err = serde_json::from_str::<RawBytesWrap<B32>>(bad_json).unwrap_err();
    let msg = err.to_string();
    assert!(msg.starts_with(BYTES_EXPECTED), "{bad_json}: {msg}");
    assert!(!msg.contains("12345"), "{bad_json}: {msg}");
  }

  // serde_json gives a string that it reads directly as the bytes of its text, digits or not.
  let wrap: RawBytesWrap<B32> = serde_json::from_str(r#"{"req":"abcd"}"#).unwrap();
  assert_eq!(wrap.req, B32::from_be_bytes(*b"abcd"));
  let wrap: RawBytesWrap<B32> = serde_json::from_str(r#"{"req":"beef","opt":"0xab"}"#).unwrap();
  assert_eq!(wrap.req, B32::from_be_bytes([0x62, 0x65, 0x65, 0x66]));
  assert_eq!(wrap.opt, Some(B32::from_be_bytes(*b"0xab")));
  let err = serde_json::from_str::<RawBytesWrap<B32>>(r#"{"req":"0xa9059cbb"}"#).unwrap_err();
  assert!(err.to_string().starts_with("expected 4 bytes"), "{err}");

  // Through `serde_json::Value` / `Content` buffer, a string is rejected by `raw_bytes`.
  let str_val = serde_json::json!({"req": "abcd", "opt": null});
  let err = serde_json::from_value::<RawBytesWrap<B32>>(str_val).unwrap_err();
  assert_eq!(err.to_string(), BYTES_EXPECTED);
}

#[test]
fn hex_no_prefix_negative_cases_and_redaction() {
  // Wrong length (bare and prefixed, including `0x` alone for non-zero and `00`/`0x00` for `U0`).
  for bad in ["", "0x", "0X", "dead", "0xdead", "deadbeef00", "0xdeadbee"] {
    let json = format!(r#"{{"req":"{bad}","opt":null}}"#);
    let err = serde_json::from_str::<HexNoPrefixWrap<B32>>(&json).unwrap_err();
    assert!(
      err
        .to_string()
        .starts_with("hexadecimal string does not match the width"),
      "{bad}: {err}"
    );
  }
  for bad in ["0", "00", "0x00", "0X0"] {
    let json = format!(r#"{{"req":"{bad}","opt":null}}"#);
    let err = serde_json::from_str::<HexNoPrefixWrap<FixedBytes<U0>>>(&json).unwrap_err();
    assert!(
      err
        .to_string()
        .starts_with("hexadecimal string does not match the width"),
      "{bad}: {err}"
    );
    let err = serde_json::from_str::<HexNoPrefixWrap<b0>>(&json).unwrap_err();
    assert!(
      err
        .to_string()
        .starts_with("hexadecimal string does not match the width"),
      "{bad}: {err}"
    );
  }

  // Invalid digits.
  for bad in ["deadbeeg", "0xdeadbeeg", "dead_eef", "dead bee"] {
    let json = format!(r#"{{"req":"{bad}","opt":null}}"#);
    let err = serde_json::from_str::<HexNoPrefixWrap<B32>>(&json).unwrap_err();
    assert!(
      err.to_string().starts_with("invalid digit found in string"),
      "{bad}: {err}"
    );
  }

  // High-bit overflow (both bare and prefixed) across `FixedBytes`, `FixedHash`, `FixedBits`.
  for bad in ["1000", "0x1000", "0X1000"] {
    let json = format!(r#"{{"req":"{bad}","opt":null}}"#);
    let err = serde_json::from_str::<HexNoPrefixWrap<FixedBytes<U12>>>(&json).unwrap_err();
    assert!(
      err
        .to_string()
        .starts_with("hexadecimal string sets bits above the bit width"),
      "{bad}: {err}"
    );
    let err = serde_json::from_str::<HexNoPrefixWrap<FixedBits<U12>>>(&json).unwrap_err();
    assert!(
      err
        .to_string()
        .starts_with("hexadecimal string sets bits above the bit width"),
      "{bad}: {err}"
    );
  }
  let err =
    serde_json::from_str::<HexNoPrefixWrap<H20>>(r#"{"req":"100000","opt":null}"#).unwrap_err();
  assert!(
    err
      .to_string()
      .starts_with("hexadecimal string sets bits above the bit width"),
    "{err}"
  );

  // Non-string inputs produce fixed input-redacting message.
  for bad_json in [
    r#"{"req":123456,"opt":null}"#,
    r#"{"req":[1,2,3,4],"opt":null}"#,
    r#"{"req":true,"opt":null}"#,
  ] {
    let err = serde_json::from_str::<HexNoPrefixWrap<B32>>(bad_json).unwrap_err();
    let msg = err.to_string();
    assert!(msg.starts_with(HEX_EXPECTED), "{bad_json}: {msg}");
    assert!(!msg.contains("123456"), "{bad_json}: {msg}");
  }
}
