//! Tests for `Serialize` and `Deserialize` of [`Float`](crate::Float) and for the float helper
//! modules of `karat::serde`.

use core::{any::type_name, fmt::Debug};

use num_bigint::BigInt;
use serde_core::{
  Deserialize, Deserializer, Serialize,
  de::{self, DeserializeOwned, IntoDeserializer, Visitor},
  forward_to_deserialize_any,
};
use serde_test::{Compact, Configure, Readable, Token, assert_de_tokens, assert_de_tokens_error};
use std::{
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
  StoragePattern,
  convert::random_source,
  exact::{self, Exact},
  small_encodings, wide_patterns,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, Ieee, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, tier},
  serde::{
    float_bits::{self, FloatBits},
    float_text::{self, FloatText},
  },
};

const FIXED_FLOAT: &str = "expected a floating-point number";
const FIXED_TEXT: &str = "expected a floating-point number as a string, such as \"0.1\": a number can lose digits on the way";
const FIXED_BITS: &str = "expected an integer";

const ERR_POS_OVERFLOW: &str = "number too large to fit in target type";
const ERR_NEG_OVERFLOW: &str = "number too small to fit in target type";
const ERR_INFINITE: &str = "infinity cannot be converted to the target type";
const ERR_NAN: &str = "NaN cannot be converted to the target type";
const ERR_TEXT_OVERFLOW: &str = "float out of range of the target format";
const ERR_TEXT_UNREPRESENTABLE: &str = "the target format has no such infinity or NaN";
const NUMBER_TOKEN: &str = "$serde_json::private::Number";

/// Strips the line and column suffix that serde_json appends to its error messages.
fn json_message(error: &serde_json::Error) -> String {
  let message = error.to_string();
  let position = format!(" at line {} column {}", error.line(), error.column());
  message
    .strip_suffix(&position)
    .unwrap_or(&message)
    .to_string()
}

/// The fixed text of `FromFloatError` for a refused numeric input.
fn number_error_text(negative: bool, class: Class) -> &'static str {
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => ERR_NAN,
    Class::Infinity => ERR_INFINITE,
    _ if negative => ERR_NEG_OVERFLOW,
    _ => ERR_POS_OVERFLOW,
  }
}

/// Compares a numeric deserialization result against the exact model's `checked_bits`.
#[inline(never)]
fn assert_checked_number<T>(
  got: Result<T, String>,
  expected: Option<u128>,
  negative: bool,
  class: Class,
  context: &str,
) where
  T: BinaryFloat,
  T::Repr: StoragePattern,
{
  match expected {
    Some(bits) => {
      let value = got.unwrap_or_else(|err| panic!("{context}: expected {bits:#x}, got err {err}"));
      assert_eq!(
        T::to_bits(&value).to_u128(),
        bits,
        "{context}: bit mismatch"
      );
    }
    None => {
      let err = got
        .err()
        .unwrap_or_else(|| panic!("{context}: expected error, got Ok"));
      assert_eq!(err, number_error_text(negative, class), "{context}");
    }
  }
}

/// Returns the encodings of a small format to sweep for the current tier.
fn small_sweep(bits: u32) -> Vec<u128> {
  match tier() {
    Tier::Full => (0..1u128 << bits).collect(),
    Tier::Debug if bits <= 8 => (0..1u128 << bits).collect(),
    Tier::Debug => (0..1u128 << bits).step_by(61).collect(),
    Tier::Miri => small_encodings(bits),
  }
}

/// Returns the patterns of a wide format (80 or 128 bits) thinned for the current tier.
fn wide_sweep(bits: u32) -> Vec<u128> {
  let patterns = wide_patterns(bits);
  match tier() {
    Tier::Full => patterns,
    Tier::Debug => patterns.into_iter().step_by(16).collect(),
    Tier::Miri => patterns.into_iter().take(8).collect(),
  }
}

/// Wrapper calling `float_text::required::deserialize` directly without a newtype token.
#[derive(Debug)]
struct DirectText<T>(T);

impl<'de, T: FloatText> Deserialize<'de> for DirectText<T> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    float_text::required::deserialize(deserializer).map(Self)
  }
}

/// Wrapper calling `float_bits::required::deserialize` directly without a newtype token.
#[derive(Debug)]
struct DirectBits<T>(T);

impl<'de, T: FloatBits> Deserialize<'de> for DirectBits<T> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    float_bits::required::deserialize(deserializer).map(Self)
  }
}

mod with_float_bits {
  use super::FloatBits;

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Required<T: FloatBits>(
    #[serde(with = "crate::serde::float_bits::required")] pub(super) T,
  );

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Optional<T: FloatBits>(
    #[serde(with = "crate::serde::float_bits::optional")] pub(super) Option<T>,
  );

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Field<T: FloatBits> {
    #[serde(with = "crate::serde::float_bits::required")]
    pub(super) value: T,
  }

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Defaulted<T: FloatBits> {
    #[serde(default, with = "crate::serde::float_bits::optional")]
    pub(super) value: Option<T>,
  }

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Present<T: FloatBits> {
    #[serde(with = "crate::serde::float_bits::optional")]
    pub(super) value: Option<T>,
  }
}

mod with_float_text {
  use super::FloatText;

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Required<T: FloatText>(
    #[serde(with = "crate::serde::float_text::required")] pub(super) T,
  );

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Optional<T: FloatText>(
    #[serde(with = "crate::serde::float_text::optional")] pub(super) Option<T>,
  );

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Field<T: FloatText> {
    #[serde(with = "crate::serde::float_text::required")]
    pub(super) value: T,
  }

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Defaulted<T: FloatText> {
    #[serde(default, with = "crate::serde::float_text::optional")]
    pub(super) value: Option<T>,
  }

  #[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
  #[serde(crate = "serde_full", bound = "")]
  pub(super) struct Present<T: FloatText> {
    #[serde(with = "crate::serde::float_text::optional")]
    pub(super) value: Option<T>,
  }
}

#[derive(Debug, serde_full::Serialize, serde_full::Deserialize)]
#[serde(crate = "serde_full")]
struct PlainField<T> {
  value: T,
}

#[derive(Debug, serde_full::Deserialize)]
#[serde(crate = "serde_full", untagged)]
enum Untagged<C> {
  Held(C),
}

#[derive(Debug, serde_full::Deserialize)]
#[serde(crate = "serde_full")]
struct Flattened<C> {
  #[serde(flatten)]
  held: C,
}

// ============================================================================
// Small formats: written and read back, plus golden rows
// ============================================================================

#[inline(never)]
fn check_small_round_trip<T>(model: Model)
where
  T: BinaryFloat + Serialize + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  for b in small_sweep(model.bits()) {
    let x = T::from_bits(T::Repr::from_u128(b));
    let y = f32::from_bits(
      exact::convert_pattern(model, F32, b, RoundingMode::HalfEven).round_bits as u32,
    );
    let expected_json = serde_json::to_string(&y).unwrap();
    let expected_bytes = postcard::to_stdvec(&y).unwrap();

    let json = serde_json::to_string(&x).unwrap();
    let bytes = postcard::to_stdvec(&x).unwrap();
    assert_eq!(json, expected_json, "{name} bits={b:#x} json");
    assert_eq!(bytes, expected_bytes, "{name} bits={b:#x} postcard");

    let back_bits =
      exact::convert_pattern(F32, model, u128::from(y.to_bits()), RoundingMode::HalfEven)
        .checked_bits
        .expect("f32 of small float always reads back");
    let from_postcard: T = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(
      T::to_bits(&from_postcard).to_u128(),
      back_bits,
      "{name} bits={b:#x} postcard round-trip"
    );

    let (class, _) = model.decode(b);
    match class {
      Class::Zero | Class::Subnormal | Class::Normal => {
        let from_json: T = serde_json::from_str(&json).unwrap();
        assert_eq!(
          T::to_bits(&from_json).to_u128(),
          b,
          "{name} bits={b:#x} json round-trip"
        );
      }
      Class::Infinity | Class::QuietNan | Class::SignalingNan => {
        assert_eq!(json, "null", "{name} bits={b:#x}");
        let err = serde_json::from_str::<T>(&json).unwrap_err();
        assert_eq!(json_message(&err), FIXED_FLOAT, "{name} bits={b:#x} null");
      }
      Class::PseudoDenormal | Class::Unsupported => unreachable!(),
    }
  }
}

#[test]
fn small_formats_round_trip() {
  check_small_round_trip::<aliases::f16>(F16);
  check_small_round_trip::<bf16>(BF16);
  check_small_round_trip::<f8e4m3>(F8E4M3);
  check_small_round_trip::<f8e5m2>(F8E5M2);
  check_small_round_trip::<f6e2m3>(F6E2M3);
  check_small_round_trip::<f6e3m2>(F6E3M2);
  check_small_round_trip::<f4e2m1>(F4E2M1);
}

#[inline(never)]
fn check_small_golden_row<T>(
  bits: u128,
  expected_json: Option<&str>,
  expected_postcard: [u8; 4],
  expected_text_json: &str,
  expected_bits_json: &str,
) where
  T: BinaryFloat + Serialize + DeserializeOwned + FloatText + FloatBits,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let x = T::from_bits(T::Repr::from_u128(bits));
  let json = serde_json::to_string(&x).unwrap();
  if let Some(exp) = expected_json {
    assert_eq!(json, exp, "{name} {bits:#x} json");
  } else {
    let f = f32::from_le_bytes(expected_postcard);
    assert_eq!(
      json,
      serde_json::to_string(&f).unwrap(),
      "{name} {bits:#x} json"
    );
  }
  assert_eq!(
    postcard::to_stdvec(&x).unwrap(),
    expected_postcard,
    "{name} {bits:#x} postcard"
  );
  assert_eq!(
    serde_json::to_string(&with_float_text::Required(x)).unwrap(),
    expected_text_json,
    "{name} {bits:#x} float_text"
  );
  let bits_json = serde_json::to_string(&with_float_bits::Required(x)).unwrap();
  assert_eq!(bits_json, expected_bits_json, "{name} {bits:#x} float_bits");
  let bits_back: with_float_bits::Required<T> = serde_json::from_str(&bits_json).unwrap();
  assert_eq!(
    T::to_bits(&bits_back.0).to_u128(),
    bits,
    "{name} {bits:#x} float_bits read"
  );
}

#[test]
fn golden_rows_small_formats() {
  check_small_golden_row::<aliases::f16>(
    0x3c00,
    Some("1.0"),
    [0x00, 0x00, 0x80, 0x3f],
    r#""1.0""#,
    "15360",
  );
  check_small_golden_row::<aliases::f16>(
    0x2e66,
    Some("0.099975586"),
    [0x00, 0xc0, 0xcc, 0x3d],
    r#""0.1""#,
    "11878",
  );
  check_small_golden_row::<aliases::f16>(
    0x8000,
    Some("-0.0"),
    [0x00, 0x00, 0x00, 0x80],
    r#""-0.0""#,
    "32768",
  );
  check_small_golden_row::<aliases::f16>(
    0x7bff,
    Some("65504.0"),
    [0x00, 0xe0, 0x7f, 0x47],
    r#""65500.0""#,
    "31743",
  );
  check_small_golden_row::<aliases::f16>(0x0001, None, [0x00, 0x00, 0x80, 0x33], r#""6e-8""#, "1");
  check_small_golden_row::<aliases::f16>(
    0x7c00,
    Some("null"),
    [0x00, 0x00, 0x80, 0x7f],
    r#""inf""#,
    "31744",
  );
  check_small_golden_row::<aliases::f16>(
    0xfc00,
    Some("null"),
    [0x00, 0x00, 0x80, 0xff],
    r#""-inf""#,
    "64512",
  );
  check_small_golden_row::<aliases::f16>(
    0x7e01,
    Some("null"),
    [0x00, 0x20, 0xc0, 0x7f],
    r#""NaN""#,
    "32257",
  );
  check_small_golden_row::<aliases::f16>(
    0x7c01,
    Some("null"),
    [0x00, 0x20, 0xc0, 0x7f],
    r#""NaN""#,
    "31745",
  );
  check_small_golden_row::<aliases::f16>(
    0xfe00,
    Some("null"),
    [0x00, 0x00, 0xc0, 0xff],
    r#""NaN""#,
    "65024",
  );

  check_small_golden_row::<bf16>(
    0x3dcd,
    Some("0.100097656"),
    [0x00, 0x00, 0xcd, 0x3d],
    r#""0.1""#,
    "15821",
  );
  check_small_golden_row::<bf16>(
    0x4049,
    Some("3.140625"),
    [0x00, 0x00, 0x49, 0x40],
    r#""3.14""#,
    "16457",
  );
  check_small_golden_row::<bf16>(
    0xc2c8,
    Some("-100.0"),
    [0x00, 0x00, 0xc8, 0xc2],
    r#""-100.0""#,
    "49864",
  );
  check_small_golden_row::<bf16>(
    0xff80,
    Some("null"),
    [0x00, 0x00, 0x80, 0xff],
    r#""-inf""#,
    "65408",
  );
  check_small_golden_row::<bf16>(
    0x7fc0,
    Some("null"),
    [0x00, 0x00, 0xc0, 0x7f],
    r#""NaN""#,
    "32704",
  );
  check_small_golden_row::<bf16>(
    0xffa1,
    Some("null"),
    [0x00, 0x00, 0xe1, 0xff],
    r#""NaN""#,
    "65441",
  );

  check_small_golden_row::<f8e4m3>(
    0x7e,
    Some("448.0"),
    [0x00, 0x00, 0xe0, 0x43],
    r#""450.0""#,
    "126",
  );
  check_small_golden_row::<f8e4m3>(
    0xfe,
    Some("-448.0"),
    [0x00, 0x00, 0xe0, 0xc3],
    r#""-450.0""#,
    "254",
  );
  check_small_golden_row::<f8e4m3>(
    0x01,
    Some("0.001953125"),
    [0x00, 0x00, 0x00, 0x3b],
    r#""0.002""#,
    "1",
  );
  check_small_golden_row::<f8e4m3>(
    0x7f,
    Some("null"),
    [0x00, 0x00, 0xc0, 0x7f],
    r#""NaN""#,
    "127",
  );
  check_small_golden_row::<f8e4m3>(
    0xff,
    Some("null"),
    [0x00, 0x00, 0xc0, 0xff],
    r#""NaN""#,
    "255",
  );

  check_small_golden_row::<f8e5m2>(
    0x7b,
    Some("57344.0"),
    [0x00, 0x00, 0x60, 0x47],
    r#""60000.0""#,
    "123",
  );
  check_small_golden_row::<f8e5m2>(
    0x2e,
    Some("0.09375"),
    [0x00, 0x00, 0xc0, 0x3d],
    r#""0.09""#,
    "46",
  );
  check_small_golden_row::<f8e5m2>(
    0x7c,
    Some("null"),
    [0x00, 0x00, 0x80, 0x7f],
    r#""inf""#,
    "124",
  );
  check_small_golden_row::<f8e5m2>(
    0x7d,
    Some("null"),
    [0x00, 0x00, 0xe0, 0x7f],
    r#""NaN""#,
    "125",
  );
  check_small_golden_row::<f8e5m2>(
    0xfe,
    Some("null"),
    [0x00, 0x00, 0xc0, 0xff],
    r#""NaN""#,
    "254",
  );

  check_small_golden_row::<f6e2m3>(
    0x1f,
    Some("7.5"),
    [0x00, 0x00, 0xf0, 0x40],
    r#""7.5""#,
    "31",
  );
  check_small_golden_row::<f6e2m3>(
    0x3f,
    Some("-7.5"),
    [0x00, 0x00, 0xf0, 0xc0],
    r#""-7.5""#,
    "63",
  );
  check_small_golden_row::<f6e2m3>(
    0x20,
    Some("-0.0"),
    [0x00, 0x00, 0x00, 0x80],
    r#""-0.0""#,
    "32",
  );
  check_small_golden_row::<f6e2m3>(
    0x01,
    Some("0.125"),
    [0x00, 0x00, 0x00, 0x3e],
    r#""0.1""#,
    "1",
  );

  check_small_golden_row::<f6e3m2>(
    0x1f,
    Some("28.0"),
    [0x00, 0x00, 0xe0, 0x41],
    r#""28.0""#,
    "31",
  );
  check_small_golden_row::<f6e3m2>(
    0x21,
    Some("-0.0625"),
    [0x00, 0x00, 0x80, 0xbd],
    r#""-0.06""#,
    "33",
  );

  check_small_golden_row::<f4e2m1>(0x7, Some("6.0"), [0x00, 0x00, 0xc0, 0x40], r#""6.0""#, "7");
  check_small_golden_row::<f4e2m1>(
    0x9,
    Some("-0.5"),
    [0x00, 0x00, 0x00, 0xbf],
    r#""-0.5""#,
    "9",
  );
}

// ============================================================================
// Small formats: JSON table, random f64s, integers, native floats, number token, range ends
// ============================================================================

#[inline(never)]
fn check_json_cell<T>(json: &str, expected: Result<u128, &str>)
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  match expected {
    Ok(bits) => {
      let value: T = serde_json::from_str(json)
        .unwrap_or_else(|e| panic!("{json} -> {name}: expected {bits:#x}, got {e}"));
      assert_eq!(T::to_bits(&value).to_u128(), bits, "{json} -> {name}");
    }
    Err(err_text) => {
      let err = serde_json::from_str::<T>(json)
        .err()
        .unwrap_or_else(|| panic!("{json} -> {name}: expected err {err_text:?}, got Ok"));
      assert_eq!(json_message(&err), err_text, "{json} -> {name}");
    }
  }
}

#[inline(never)]
fn check_json_table_for_storages<F16T, Bf16T, E4M3T, E5M2T, E2M3T, E3M2T, E2M1T>()
where
  F16T: BinaryFloat + DeserializeOwned,
  F16T::Repr: StoragePattern,
  Bf16T: BinaryFloat + DeserializeOwned,
  Bf16T::Repr: StoragePattern,
  E4M3T: BinaryFloat + DeserializeOwned,
  E4M3T::Repr: StoragePattern,
  E5M2T: BinaryFloat + DeserializeOwned,
  E5M2T::Repr: StoragePattern,
  E2M3T: BinaryFloat + DeserializeOwned,
  E2M3T::Repr: StoragePattern,
  E3M2T: BinaryFloat + DeserializeOwned,
  E3M2T::Repr: StoragePattern,
  E2M1T: BinaryFloat + DeserializeOwned,
  E2M1T::Repr: StoragePattern,
{
  type Row = (&'static str, [Result<u128, &'static str>; 7]);
  let pos = Err(ERR_POS_OVERFLOW);
  let neg = Err(ERR_NEG_OVERFLOW);
  let ovf = Err(ERR_TEXT_OVERFLOW);
  let unr = Err(ERR_TEXT_UNREPRESENTABLE);

  let rows: &[Row] = &[
    (
      "0",
      [
        Ok(0x0000),
        Ok(0x0000),
        Ok(0x00),
        Ok(0x00),
        Ok(0x00),
        Ok(0x00),
        Ok(0x0),
      ],
    ),
    (
      "-0",
      [
        Ok(0x8000),
        Ok(0x8000),
        Ok(0x80),
        Ok(0x80),
        Ok(0x20),
        Ok(0x20),
        Ok(0x8),
      ],
    ),
    (
      "-0.0",
      [
        Ok(0x8000),
        Ok(0x8000),
        Ok(0x80),
        Ok(0x80),
        Ok(0x20),
        Ok(0x20),
        Ok(0x8),
      ],
    ),
    (
      "5",
      [
        Ok(0x4500),
        Ok(0x40a0),
        Ok(0x4a),
        Ok(0x45),
        Ok(0x1a),
        Ok(0x15),
        Ok(0x6),
      ],
    ),
    (
      "0.1",
      [
        Ok(0x2e66),
        Ok(0x3dcd),
        Ok(0x1d),
        Ok(0x2e),
        Ok(0x01),
        Ok(0x02),
        Ok(0x0),
      ],
    ),
    (
      "-2.5",
      [
        Ok(0xc100),
        Ok(0xc020),
        Ok(0xc2),
        Ok(0xc1),
        Ok(0x32),
        Ok(0x31),
        Ok(0xc),
      ],
    ),
    (
      "7",
      [
        Ok(0x4700),
        Ok(0x40e0),
        Ok(0x4e),
        Ok(0x47),
        Ok(0x1e),
        Ok(0x17),
        pos,
      ],
    ),
    (
      "7.75",
      [
        Ok(0x47c0),
        Ok(0x40f8),
        Ok(0x50),
        Ok(0x48),
        pos,
        Ok(0x18),
        pos,
      ],
    ),
    (
      "30",
      [Ok(0x4f80), Ok(0x41f0), Ok(0x5f), Ok(0x50), pos, pos, pos],
    ),
    (
      "464",
      [Ok(0x5f40), Ok(0x43e8), Ok(0x7e), Ok(0x5f), pos, pos, pos],
    ),
    (
      "465",
      [Ok(0x5f44), Ok(0x43e8), pos, Ok(0x5f), pos, pos, pos],
    ),
    (
      "1000",
      [Ok(0x63d0), Ok(0x447a), pos, Ok(0x64), pos, pos, pos],
    ),
    ("61440", [Ok(0x7b80), Ok(0x4770), pos, pos, pos, pos, pos]),
    ("65519", [Ok(0x7bff), Ok(0x4780), pos, pos, pos, pos, pos]),
    ("65520", [pos, Ok(0x4780), pos, pos, pos, pos, pos]),
    ("1e6", [pos, Ok(0x4974), pos, pos, pos, pos, pos]),
    ("-1e300", [neg, neg, neg, neg, neg, neg, neg]),
    (
      "18446744073709551616",
      [pos, Ok(0x5f80), pos, pos, pos, pos, pos],
    ),
    (
      "65519.999999999999",
      [pos, Ok(0x4780), pos, pos, pos, pos, pos],
    ),
    (
      "464.00000000000001",
      [Ok(0x5f40), Ok(0x43e8), Ok(0x7e), Ok(0x5f), pos, pos, pos],
    ),
    (
      "1.000488281250000001",
      [
        Ok(0x3c00),
        Ok(0x3f80),
        Ok(0x38),
        Ok(0x3c),
        Ok(0x08),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (
      "1.003906250000000001",
      [
        Ok(0x3c04),
        Ok(0x3f80),
        Ok(0x38),
        Ok(0x3c),
        Ok(0x08),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (
      "1.062500000000000001",
      [
        Ok(0x3c40),
        Ok(0x3f88),
        Ok(0x38),
        Ok(0x3c),
        Ok(0x08),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (
      r#""0.1""#,
      [
        Ok(0x2e66),
        Ok(0x3dcd),
        Ok(0x1d),
        Ok(0x2e),
        Ok(0x01),
        Ok(0x02),
        Ok(0x0),
      ],
    ),
    (
      r#""65519.999999999999""#,
      [Ok(0x7bff), Ok(0x4780), ovf, ovf, ovf, ovf, ovf],
    ),
    (
      r#""464.00000000000001""#,
      [Ok(0x5f40), Ok(0x43e8), ovf, Ok(0x5f), ovf, ovf, ovf],
    ),
    (
      r#""1.000488281250000001""#,
      [
        Ok(0x3c01),
        Ok(0x3f80),
        Ok(0x38),
        Ok(0x3c),
        Ok(0x08),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (
      r#""1.003906250000000001""#,
      [
        Ok(0x3c04),
        Ok(0x3f81),
        Ok(0x38),
        Ok(0x3c),
        Ok(0x08),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (
      r#""1.062500000000000001""#,
      [
        Ok(0x3c40),
        Ok(0x3f88),
        Ok(0x39),
        Ok(0x3c),
        Ok(0x09),
        Ok(0x0c),
        Ok(0x2),
      ],
    ),
    (r#""65520""#, [ovf, Ok(0x4780), ovf, ovf, ovf, ovf, ovf]),
    (r#""1e400""#, [ovf, ovf, ovf, ovf, ovf, ovf, ovf]),
    (
      r#""-0""#,
      [
        Ok(0x8000),
        Ok(0x8000),
        Ok(0x80),
        Ok(0x80),
        Ok(0x20),
        Ok(0x20),
        Ok(0x8),
      ],
    ),
    (
      r#""inf""#,
      [Ok(0x7c00), Ok(0x7f80), unr, Ok(0x7c), unr, unr, unr],
    ),
    (
      r#""-Infinity""#,
      [Ok(0xfc00), Ok(0xff80), unr, Ok(0xfc), unr, unr, unr],
    ),
    (
      r#""NaN""#,
      [Ok(0x7e00), Ok(0x7fc0), Ok(0x7f), Ok(0x7e), unr, unr, unr],
    ),
  ];

  for &(json, expected) in rows {
    check_json_cell::<F16T>(json, expected[0]);
    check_json_cell::<Bf16T>(json, expected[1]);
    check_json_cell::<E4M3T>(json, expected[2]);
    check_json_cell::<E5M2T>(json, expected[3]);
    check_json_cell::<E2M3T>(json, expected[4]);
    check_json_cell::<E3M2T>(json, expected[5]);
    check_json_cell::<E2M1T>(json, expected[6]);
  }
}

#[test]
fn small_formats_json_table() {
  check_json_table_for_storages::<aliases::f16, bf16, f8e4m3, f8e5m2, f6e2m3, f6e3m2, f4e2m1>();
  check_json_table_for_storages::<
    Float<U5, U10, Ieee, [u8; 2]>,
    Float<U8, U7, Ieee, [u8; 2]>,
    Float<U4, U3, NanOnly, [u8; 1]>,
    Float<U5, U2, Ieee, [u8; 1]>,
    Float<U2, U3, FiniteOnly, [u8; 1]>,
    Float<U3, U2, FiniteOnly, [u8; 1]>,
    Float<U2, U1, FiniteOnly, [u8; 1]>,
  >();
}

#[inline(never)]
fn check_random_json_numbers<T>(model: Model, seed: u64)
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let count = match tier() {
    Tier::Full => 1 << 16,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let mut words = Words::new(seed);
  let mut tested = 0usize;
  let mut refused = 0usize;
  for i in 0..count {
    let bits = random_source(&mut words, F64, model, i) as u64;
    let y = f64::from_bits(bits);
    if !y.is_finite() {
      continue;
    }
    tested += 1;
    let text = format!("{y:?}");
    let z: f64 = serde_json::from_str(&text).unwrap();
    let z_bits = u128::from(z.to_bits());
    let (class, negative) = F64.decode(z_bits);
    let expected = exact::convert_pattern(F64, model, z_bits, RoundingMode::HalfEven).checked_bits;
    if expected.is_none() {
      refused += 1;
    }
    let got = serde_json::from_str::<T>(&text).map_err(|e| json_message(&e));
    assert_checked_number(got, expected, negative, class, &format!("{name} {text}"));
  }
  if !tier().is_miri() {
    assert!(
      refused > 0 && refused < tested,
      "{name}: refused {refused} of {tested}"
    );
  }
}

#[test]
fn small_formats_random_json_numbers() {
  check_random_json_numbers::<aliases::f16>(F16, 4101);
  check_random_json_numbers::<bf16>(BF16, 4102);
  check_random_json_numbers::<f8e4m3>(F8E4M3, 4103);
  check_random_json_numbers::<f8e5m2>(F8E5M2, 4104);
  check_random_json_numbers::<f6e2m3>(F6E2M3, 4105);
  check_random_json_numbers::<f6e3m2>(F6E3M2, 4106);
  check_random_json_numbers::<f4e2m1>(F4E2M1, 4107);
}

#[inline(never)]
fn check_small_from_integers<T>(model: Model)
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  const ABOVE_A_TIE: u64 = (1 << 60) + (1 << 52) + 1; // 1157425104234217473

  let name = type_name::<T>();
  for v in [
    i64::MIN,
    i64::MAX,
    0,
    -1,
    1,
    257,
    -257,
    2049,
    -2049,
    65_519,
    -65_519,
    65_520,
    -65_520,
    ABOVE_A_TIE as i64,
    -(ABOVE_A_TIE as i64),
  ] {
    let negative = v < 0;
    let exact = Exact {
      negative,
      significand: BigInt::from(v.unsigned_abs()),
      exponent: 0,
    };
    let expected = exact::convert_number(model, &exact, RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(v.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      negative,
      Class::Normal,
      &format!("{name} {v}i64"),
    );
  }
  for v in [0u64, 1, 257, 2049, 65_519, 65_520, ABOVE_A_TIE, u64::MAX] {
    let exact = Exact {
      negative: false,
      significand: BigInt::from(v),
      exponent: 0,
    };
    let expected = exact::convert_number(model, &exact, RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(v.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      false,
      Class::Normal,
      &format!("{name} {v}u64"),
    );
  }
  for v in [
    i128::MIN,
    i128::MAX,
    0,
    -1,
    1,
    257,
    -257,
    2049,
    -2049,
    65_519,
    -65_519,
    65_520,
    -65_520,
    i128::from(ABOVE_A_TIE),
    -i128::from(ABOVE_A_TIE),
  ] {
    let negative = v < 0;
    let exact = Exact {
      negative,
      significand: BigInt::from(v.unsigned_abs()),
      exponent: 0,
    };
    let expected = exact::convert_number(model, &exact, RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(v.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      negative,
      Class::Normal,
      &format!("{name} {v}i128"),
    );
  }
  for v in [
    0u128,
    1,
    257,
    2049,
    65_519,
    65_520,
    u128::from(ABOVE_A_TIE),
    u128::MAX,
  ] {
    let exact = Exact {
      negative: false,
      significand: BigInt::from(v),
      exponent: 0,
    };
    let expected = exact::convert_number(model, &exact, RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(v.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      false,
      Class::Normal,
      &format!("{name} {v}u128"),
    );
  }
}

#[test]
fn small_formats_from_integers() {
  check_small_from_integers::<aliases::f16>(F16);
  check_small_from_integers::<bf16>(BF16);
  check_small_from_integers::<f8e4m3>(F8E4M3);
  check_small_from_integers::<f8e5m2>(F8E5M2);
  check_small_from_integers::<f6e2m3>(F6E2M3);
  check_small_from_integers::<f6e3m2>(F6E3M2);
  check_small_from_integers::<f4e2m1>(F4E2M1);

  let read = |json: &str| serde_json::from_str::<bf16>(json).unwrap().to_bits();
  assert_eq!(read("1157425104234217473"), 0x5d81);
  assert_eq!(read("-1157425104234217473"), 0xdd81);
}

#[inline(never)]
fn check_small_from_native_floats<T>(model: Model)
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  for bits in [
    0x0000_0000u32,
    0x8000_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0001,
    0xffc0_2000,
    0x7f80_0001,
  ] {
    let f = f32::from_bits(bits);
    let (class, negative) = F32.decode(u128::from(bits));
    let expected =
      exact::convert_pattern(F32, model, u128::from(bits), RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(f.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      negative,
      class,
      &format!("{name} f32 {bits:#x}"),
    );
  }
  for bits in [
    0x0000_0000_0000_0000u64,
    0x8000_0000_0000_0000,
    0x7ff0_0000_0000_0000,
    0xfff0_0000_0000_0000,
    0x7ff8_0000_0000_0001,
    0xfff8_0400_0000_0000,
    0x7ff0_0000_0000_0001,
  ] {
    let f = f64::from_bits(bits);
    let (class, negative) = F64.decode(u128::from(bits));
    let expected =
      exact::convert_pattern(F64, model, u128::from(bits), RoundingMode::HalfEven).checked_bits;
    let got = T::deserialize(f.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
    assert_checked_number(
      got,
      expected,
      negative,
      class,
      &format!("{name} f64 {bits:#x}"),
    );
  }
}

#[test]
fn small_formats_from_native_floats() {
  check_small_from_native_floats::<aliases::f16>(F16);
  check_small_from_native_floats::<bf16>(BF16);
  check_small_from_native_floats::<f8e4m3>(F8E4M3);
  check_small_from_native_floats::<f8e5m2>(F8E5M2);
  check_small_from_native_floats::<f6e2m3>(F6E2M3);
  check_small_from_native_floats::<f6e3m2>(F6E3M2);
  check_small_from_native_floats::<f4e2m1>(F4E2M1);
}

#[inline(never)]
fn read_map<T: DeserializeOwned>(entries: &[(&'static str, &'static str)]) -> Result<T, String> {
  let map = de::value::MapDeserializer::new(entries.iter().copied());
  T::deserialize(map).map_err(|error: de::value::Error| error.to_string())
}

#[inline(never)]
fn check_number_token<T>()
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  for text in ["0.5", "-0", "1e400", "1.000488281250000001", "5"] {
    let str_json = format!(r#""{text}""#);
    let expected: Result<u128, String> = serde_json::from_str::<T>(&str_json)
      .map(|v| T::to_bits(&v).to_u128())
      .map_err(|e| json_message(&e));

    let tok_json = format!(r#"{{"{NUMBER_TOKEN}":"{text}"}}"#);
    let from_json: Result<u128, String> = serde_json::from_str::<T>(&tok_json)
      .map(|v| T::to_bits(&v).to_u128())
      .map_err(|e| json_message(&e));
    assert_eq!(from_json, expected, "{name} json token {text}");

    let from_map: Result<u128, String> =
      read_map::<T>(&[(NUMBER_TOKEN, text)]).map(|v| T::to_bits(&v).to_u128());
    assert_eq!(from_map, expected, "{name} map token {text}");
  }

  // Bad maps get the fixed message; bad token text gets the parser error.
  for bad_json in [
    format!(r#"{{"{NUMBER_TOKEN}":"1","{NUMBER_TOKEN}":"2"}}"#),
    r#"{"other":"1"}"#.to_string(),
    "{}".to_string(),
    format!(r#"{{"{NUMBER_TOKEN}":1}}"#),
  ] {
    let err = serde_json::from_str::<T>(&bad_json).err().unwrap();
    assert_eq!(json_message(&err), FIXED_FLOAT, "{name} {bad_json}");
  }
  assert_eq!(
    read_map::<T>(&[(NUMBER_TOKEN, "1"), (NUMBER_TOKEN, "2")])
      .err()
      .unwrap(),
    FIXED_FLOAT,
    "{name} two entries"
  );
  assert_eq!(
    read_map::<T>(&[("other", "1")]).err().unwrap(),
    FIXED_FLOAT,
    "{name} other key"
  );
  assert_eq!(
    read_map::<T>(&[][..]).err().unwrap(),
    FIXED_FLOAT,
    "{name} empty map"
  );

  let bad_text_json = format!(r#"{{"{NUMBER_TOKEN}":"x"}}"#);
  let err = serde_json::from_str::<T>(&bad_text_json).err().unwrap();
  assert_eq!(json_message(&err), "invalid float literal", "{name} x");
  assert_eq!(
    read_map::<T>(&[(NUMBER_TOKEN, "x")]).err().unwrap(),
    "invalid float literal",
    "{name} map x"
  );
}

#[test]
fn small_formats_number_token() {
  check_number_token::<aliases::f16>();
  check_number_token::<bf16>();
  check_number_token::<f8e4m3>();
  check_number_token::<f8e5m2>();
  check_number_token::<f6e2m3>();
  check_number_token::<f6e3m2>();
  check_number_token::<f4e2m1>();
}

#[inline(never)]
fn check_small_range_ends<T>(
  max_bits: u128,
  end_ok: bool,
  f32_triple: [u32; 3],
  f64_triple: [u64; 3],
  ok_texts: &[&str],
  err_texts: &[&str],
) where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let sign_bit = 1u128 << (T::BITS - 1);
  let min_bits = max_bits | sign_bit;

  for negative in [false, true] {
    let limit = if negative { min_bits } else { max_bits };
    let num_err = if negative {
      ERR_NEG_OVERFLOW
    } else {
      ERR_POS_OVERFLOW
    };
    let sign_f32 = if negative { 0x8000_0000u32 } else { 0 };
    let sign_f64 = if negative {
      0x8000_0000_0000_0000u64
    } else {
      0
    };

    for (idx, (&b32, &b64)) in f32_triple.iter().zip(f64_triple.iter()).enumerate() {
      let ok = idx == 0 || (idx == 1 && end_ok);
      let y32 = f32::from_bits(b32 | sign_f32);
      let y64 = f64::from_bits(b64 | sign_f64);
      let res32 =
        T::deserialize(y32.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
      let res64 =
        T::deserialize(y64.into_deserializer()).map_err(|e: de::value::Error| e.to_string());
      let bytes = y32.to_bits().to_le_bytes();
      let res_pc = postcard::from_bytes::<T>(&bytes);
      if ok {
        assert_eq!(
          T::to_bits(&res32.unwrap()).to_u128(),
          limit,
          "{name} f32 idx={idx} neg={negative}"
        );
        assert_eq!(
          T::to_bits(&res64.unwrap()).to_u128(),
          limit,
          "{name} f64 idx={idx} neg={negative}"
        );
        assert_eq!(
          T::to_bits(&res_pc.unwrap()).to_u128(),
          limit,
          "{name} pc idx={idx} neg={negative}"
        );
      } else {
        assert_eq!(
          res32.err().unwrap(),
          num_err,
          "{name} f32 idx={idx} neg={negative}"
        );
        assert_eq!(
          res64.err().unwrap(),
          num_err,
          "{name} f64 idx={idx} neg={negative}"
        );
        assert!(res_pc.is_err(), "{name} pc idx={idx} neg={negative}");
      }
    }

    let prefix = if negative { "-" } else { "" };
    for &t in ok_texts {
      let json_str = format!(r#""{prefix}{t}""#);
      let json_tok = format!(r#"{{"{NUMBER_TOKEN}":"{prefix}{t}"}}"#);
      assert_eq!(
        T::to_bits(&serde_json::from_str::<T>(&json_str).unwrap()).to_u128(),
        limit,
        "{name} str {prefix}{t}"
      );
      assert_eq!(
        T::to_bits(&serde_json::from_str::<T>(&json_tok).unwrap()).to_u128(),
        limit,
        "{name} tok {prefix}{t}"
      );
    }
    for &t in err_texts {
      let json_str = format!(r#""{prefix}{t}""#);
      let json_tok = format!(r#"{{"{NUMBER_TOKEN}":"{prefix}{t}"}}"#);
      assert_eq!(
        json_message(&serde_json::from_str::<T>(&json_str).err().unwrap()),
        ERR_TEXT_OVERFLOW,
        "{name} str {prefix}{t}"
      );
      assert_eq!(
        json_message(&serde_json::from_str::<T>(&json_tok).err().unwrap()),
        ERR_TEXT_OVERFLOW,
        "{name} tok {prefix}{t}"
      );
    }
  }
}

#[test]
fn small_formats_range_ends() {
  check_small_range_ends::<aliases::f16>(
    0x7bff,
    false,
    [0x477fefff, 0x477ff000, 0x477ff001],
    [0x40effdffffffffff, 0x40effe0000000000, 0x40effe0000000001],
    &["65519.9999999999999999999999999999999999999999"],
    &["65520", "65520.0000000000000000000000000000000000000001"],
  );
  check_small_range_ends::<bf16>(
    0x7f7f,
    false,
    [0x7f7f7fff, 0x7f7f8000, 0x7f7f8001],
    [0x47efefffffffffff, 0x47eff00000000000, 0x47eff00000000001],
    &["339617752923046005526922703901628039167"],
    &["339617752923046005526922703901628039168"],
  );
  check_small_range_ends::<f8e4m3>(
    0x7e,
    true,
    [0x43e7ffff, 0x43e80000, 0x43e80001],
    [0x407cffffffffffff, 0x407d000000000000, 0x407d000000000001],
    &["463.9999999999999999999999999999999999999999", "464"],
    &["464.0000000000000000000000000000000000000001"],
  );
  check_small_range_ends::<f8e5m2>(
    0x7b,
    false,
    [0x476fffff, 0x47700000, 0x47700001],
    [0x40edffffffffffff, 0x40ee000000000000, 0x40ee000000000001],
    &["61439.9999999999999999999999999999999999999999"],
    &["61440", "61440.0000000000000000000000000000000000000001"],
  );
  check_small_range_ends::<f6e2m3>(
    0x1f,
    false,
    [0x40f7ffff, 0x40f80000, 0x40f80001],
    [0x401effffffffffff, 0x401f000000000000, 0x401f000000000001],
    &["7.7499999999999999999999999999999999999999"],
    &["7.75", "7.7500000000000000000000000000000000000001"],
  );
  check_small_range_ends::<f6e3m2>(
    0x1f,
    false,
    [0x41efffff, 0x41f00000, 0x41f00001],
    [0x403dffffffffffff, 0x403e000000000000, 0x403e000000000001],
    &["29.9999999999999999999999999999999999999999"],
    &["30", "30.0000000000000000000000000000000000000001"],
  );
  check_small_range_ends::<f4e2m1>(
    0x7,
    false,
    [0x40dfffff, 0x40e00000, 0x40e00001],
    [0x401bffffffffffff, 0x401c000000000000, 0x401c000000000001],
    &["6.9999999999999999999999999999999999999999"],
    &["7", "7.0000000000000000000000000000000000000001"],
  );

  // `2^128 - 2^119 - 1` and `2^128 - 2^119` as `u128`s into `bf16`.
  let below = 339_617_752_923_046_005_526_922_703_901_628_039_167u128;
  let at = 339_617_752_923_046_005_526_922_703_901_628_039_168u128;
  let ok_bf16: Result<bf16, de::value::Error> = bf16::deserialize(below.into_deserializer());
  assert_eq!(ok_bf16.unwrap().to_bits(), 0x7f7f);
  let err_bf16: Result<bf16, de::value::Error> = bf16::deserialize(at.into_deserializer());
  assert_eq!(err_bf16.err().unwrap().to_string(), ERR_POS_OVERFLOW);
}

// ============================================================================
// Wide formats: f80 and f128
// ============================================================================

#[inline(never)]
fn check_wide_golden_row<T>(
  bits: u128,
  expected_text: &str,
  read_back_bits: u128,
  expected_bits_json: &str,
) where
  T: BinaryFloat + Serialize + DeserializeOwned + FloatText + FloatBits,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let x = T::from_bits(T::Repr::from_u128(bits));
  let expected_json = format!(r#""{expected_text}""#);
  let expected_bytes = postcard::to_stdvec(expected_text).unwrap();

  let json = serde_json::to_string(&x).unwrap();
  let bytes = postcard::to_stdvec(&x).unwrap();
  assert_eq!(json, expected_json, "{name} {bits:#x} json");
  assert_eq!(bytes, expected_bytes, "{name} {bits:#x} postcard");

  let from_json: T = serde_json::from_str(&json).unwrap();
  let from_bytes: T = postcard::from_bytes(&bytes).unwrap();
  assert_eq!(
    T::to_bits(&from_json).to_u128(),
    read_back_bits,
    "{name} {bits:#x} json read"
  );
  assert_eq!(
    T::to_bits(&from_bytes).to_u128(),
    read_back_bits,
    "{name} {bits:#x} pc read"
  );

  let helper_json = serde_json::to_string(&with_float_text::Required(x)).unwrap();
  assert_eq!(helper_json, expected_json, "{name} {bits:#x} helper json");
  let helper_back: with_float_text::Required<T> = serde_json::from_str(&helper_json).unwrap();
  assert_eq!(
    T::to_bits(&helper_back.0).to_u128(),
    read_back_bits,
    "{name} {bits:#x} helper read"
  );

  let bits_json = serde_json::to_string(&with_float_bits::Required(x)).unwrap();
  assert_eq!(bits_json, expected_bits_json, "{name} {bits:#x} float_bits");
  let bits_back: with_float_bits::Required<T> = serde_json::from_str(&bits_json).unwrap();
  assert_eq!(
    T::to_bits(&bits_back.0).to_u128(),
    bits,
    "{name} {bits:#x} float_bits read"
  );
}

#[test]
fn golden_rows_wide_formats() {
  check_wide_golden_row::<f80>(
    0x3fff_8000_0000_0000_0000,
    "1.0",
    0x3fff_8000_0000_0000_0000,
    "302222231531620438900736",
  );
  check_wide_golden_row::<f80>(
    0x3ffb_cccc_cccc_cccc_cccd,
    "0.1",
    0x3ffb_cccc_cccc_cccc_cccd,
    "302153978578547713559757",
  );
  check_wide_golden_row::<f80>(
    0x8000_0000_0000_0000_0000,
    "-0.0",
    0x8000_0000_0000_0000_0000,
    "604462909807314587353088",
  );
  check_wide_golden_row::<f80>(
    0x7ffe_ffff_ffff_ffff_ffff,
    "1.189731495357231765e4932",
    0x7ffe_ffff_ffff_ffff_ffff,
    "604444463063240877801471",
  );
  check_wide_golden_row::<f80>(
    0x8000_0000_0000_0000_0001,
    "-4e-4951",
    0x8000_0000_0000_0000_0001,
    "604462909807314587353089",
  );
  check_wide_golden_row::<f80>(
    0x7fff_8000_0000_0000_0000,
    "inf",
    0x7fff_8000_0000_0000_0000,
    "604453686435277732577280",
  );
  check_wide_golden_row::<f80>(
    0xffff_c000_0000_0000_0001,
    "NaN",
    0x7fff_c000_0000_0000_0000,
    "1208921207928610747318273",
  );
  check_wide_golden_row::<f80>(
    0x0000_8000_0000_0000_0000,
    "3.3621031431120935063e-4932",
    0x0001_8000_0000_0000_0000,
    "9223372036854775808",
  );
  check_wide_golden_row::<f80>(
    0x3fff_0000_0000_0000_0000,
    "NaN",
    0x7fff_c000_0000_0000_0000,
    "302213008159583584124928",
  );

  check_wide_golden_row::<aliases::f128>(
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    "1.0",
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    "85065399433376081038215121361612832768",
  );
  check_wide_golden_row::<aliases::f128>(
    0x3ffb_9999_9999_9999_9999_9999_9999_999a,
    "0.1",
    0x3ffb_9999_9999_9999_9999_9999_9999_999a,
    "85047745624057062624278117674093484442",
  );
  check_wide_golden_row::<aliases::f128>(
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    "-0.0",
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    "170141183460469231731687303715884105728",
  );
  check_wide_golden_row::<aliases::f128>(
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    "-1.189731495357231765085759326628007e4932",
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    "340277174624079928635746076935438991359",
  );
  check_wide_golden_row::<aliases::f128>(
    0x0000_0000_0000_0000_0000_0000_0000_0001,
    "6e-4966",
    0x0000_0000_0000_0000_0000_0000_0000_0001,
    "1",
  );
  check_wide_golden_row::<aliases::f128>(
    0x7fff_0000_0000_0000_0000_0000_0000_0000,
    "inf",
    0x7fff_0000_0000_0000_0000_0000_0000_0000,
    "170135991163610696904058773219554885632",
  );
  check_wide_golden_row::<aliases::f128>(
    0xffff_0000_0000_0000_0000_0000_0000_0000,
    "-inf",
    0xffff_0000_0000_0000_0000_0000_0000_0000,
    "340277174624079928635746076935438991360",
  );
  check_wide_golden_row::<aliases::f128>(
    0xffff_8000_0000_0000_0000_0000_0000_0001,
    "NaN",
    0x7fff_8000_0000_0000_0000_0000_0000_0000,
    "340279770772509196049560342183603601409",
  );
  check_wide_golden_row::<aliases::f128>(
    0x7fff_0000_0000_0000_0000_0000_0000_0001,
    "NaN",
    0x7fff_8000_0000_0000_0000_0000_0000_0000,
    "170135991163610696904058773219554885633",
  );
}

#[inline(never)]
fn check_wide_round_trip<T>(model: Model)
where
  T: BinaryFloat + Serialize + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  for b in wide_sweep(model.bits()) {
    let x = T::from_bits(T::Repr::from_u128(b));
    let expected_json = serde_json::to_string(&format!("{x:?}")).unwrap();
    let json = serde_json::to_string(&x).unwrap();
    assert_eq!(json, expected_json, "{name} {b:#x}");

    let (class, _) = model.decode(b);
    let expected_bits = match class {
      Class::Zero | Class::Subnormal | Class::Normal | Class::Infinity => b,
      Class::PseudoDenormal => b | (1u128 << model.sig_bits),
      Class::QuietNan | Class::SignalingNan | Class::Unsupported => model.nan_bits().unwrap(),
    };
    let back: T = serde_json::from_str(&json).unwrap();
    assert_eq!(T::to_bits(&back).to_u128(), expected_bits, "{name} {b:#x}");
  }
}

#[test]
fn wide_formats_round_trip_and_limits() {
  check_wide_round_trip::<f80>(F80);
  check_wide_round_trip::<aliases::f128>(F128);

  // Longest text of f128: 44 bytes inside quotes (46 bytes as JSON).
  let longest_bits = 0x804e_fdfd_5c76_37f8_fc9c_5883_de09_c1e3u128;
  let longest = aliases::f128::from_bits(longest_bits);
  let json = serde_json::to_string(&longest).unwrap();
  assert_eq!(json, r#""-1.01214359626681964666747751103773335e-4908""#);
  assert_eq!(json.len(), 46);
  let round: aliases::f128 = serde_json::from_str(&json).unwrap();
  assert_eq!(round.to_bits(), longest_bits);

  // Numbers, integers, null, and number tokens are refused with the fixed text message.
  let token_json = format!(r#"{{"{NUMBER_TOKEN}":"0.5"}}"#);
  for bad in ["0.5", "5", "-0", "1e6", "null", token_json.as_str()] {
    let err80 = serde_json::from_str::<f80>(bad).err().unwrap();
    assert_eq!(json_message(&err80), FIXED_TEXT, "f80 {bad}");
    let err128 = serde_json::from_str::<aliases::f128>(bad).err().unwrap();
    assert_eq!(json_message(&err128), FIXED_TEXT, "f128 {bad}");
  }

  // Range ends for f80 and f128, both signs, JSON and postcard.
  let check_wide_ends = |ok_text: &str, err_text: &str, is_f128: bool| {
    for negative in [false, true] {
      let prefix = if negative { "-" } else { "" };
      let ok_s = format!("{prefix}{ok_text}");
      let err_s = format!("{prefix}{err_text}");
      let ok_json = format!(r#""{ok_s}""#);
      let err_json = format!(r#""{err_s}""#);
      let ok_pc = postcard::to_stdvec(&ok_s).unwrap();
      let err_pc = postcard::to_stdvec(&err_s).unwrap();
      if is_f128 {
        let limit = if negative {
          aliases::f128::MIN.to_bits()
        } else {
          aliases::f128::MAX.to_bits()
        };
        assert_eq!(
          serde_json::from_str::<aliases::f128>(&ok_json)
            .unwrap()
            .to_bits(),
          limit
        );
        assert_eq!(
          postcard::from_bytes::<aliases::f128>(&ok_pc)
            .unwrap()
            .to_bits(),
          limit
        );
        assert_eq!(
          json_message(
            &serde_json::from_str::<aliases::f128>(&err_json)
              .err()
              .unwrap()
          ),
          ERR_TEXT_OVERFLOW
        );
        assert!(postcard::from_bytes::<aliases::f128>(&err_pc).is_err());
      } else {
        let limit = if negative {
          f80::MIN.to_bits()
        } else {
          f80::MAX.to_bits()
        };
        assert_eq!(
          serde_json::from_str::<f80>(&ok_json).unwrap().to_bits(),
          limit
        );
        assert_eq!(
          postcard::from_bytes::<f80>(&ok_pc).unwrap().to_bits(),
          limit
        );
        assert_eq!(
          json_message(&serde_json::from_str::<f80>(&err_json).err().unwrap()),
          ERR_TEXT_OVERFLOW
        );
        assert!(postcard::from_bytes::<f80>(&err_pc).is_err());
      }
    }
  };
  check_wide_ends(
    "1.189731495357231765053511e4932",
    "1.189731495357231765053512e4932",
    false,
  );
  check_wide_ends(
    "1.189731495357231765085759326628007073479e4932",
    "1.189731495357231765085759326628007073480e4932",
    true,
  );

  for ovf in [r#""1e5000""#, r#""-1e5000""#] {
    assert_eq!(
      json_message(&serde_json::from_str::<f80>(ovf).err().unwrap()),
      ERR_TEXT_OVERFLOW
    );
    assert_eq!(
      json_message(&serde_json::from_str::<aliases::f128>(ovf).err().unwrap()),
      ERR_TEXT_OVERFLOW
    );
  }
  let f128_max_json = serde_json::to_string(&aliases::f128::MAX).unwrap();
  assert_eq!(
    json_message(&serde_json::from_str::<f80>(&f128_max_json).err().unwrap()),
    ERR_TEXT_OVERFLOW
  );

  assert_eq!(
    serde_json::from_str::<f80>(r#""inf""#).unwrap().to_bits(),
    f80::INFINITY.to_bits()
  );
  assert_eq!(
    serde_json::from_str::<f80>(r#""-Infinity""#)
      .unwrap()
      .to_bits(),
    f80::NEG_INFINITY.to_bits()
  );
  assert_eq!(
    serde_json::from_str::<aliases::f128>(r#""inf""#)
      .unwrap()
      .to_bits(),
    aliases::f128::INFINITY.to_bits()
  );
  assert_eq!(
    serde_json::from_str::<aliases::f128>(r#""-Infinity""#)
      .unwrap()
      .to_bits(),
    aliases::f128::NEG_INFINITY.to_bits()
  );
}

// ============================================================================
// What is asked (Probe), and CsvField
// ============================================================================

#[derive(Clone, Copy)]
struct Probe(bool);

macro_rules! probe_methods {
  ($($method:ident($($input:ty),*)),+ $(,)?) => {$(
    fn $method<V: Visitor<'de>>(self, $(_: $input,)* _: V) -> Result<V::Value, Self::Error> {
      Err(de::Error::custom(stringify!($method)))
    }
  )+};
}

impl<'de> Deserializer<'de> for Probe {
  type Error = de::value::Error;

  probe_methods! {
    deserialize_any(),
    deserialize_bool(),
    deserialize_i8(),
    deserialize_i16(),
    deserialize_i32(),
    deserialize_i64(),
    deserialize_i128(),
    deserialize_u8(),
    deserialize_u16(),
    deserialize_u32(),
    deserialize_u64(),
    deserialize_u128(),
    deserialize_f32(),
    deserialize_f64(),
    deserialize_char(),
    deserialize_str(),
    deserialize_string(),
    deserialize_bytes(),
    deserialize_byte_buf(),
    deserialize_option(),
    deserialize_unit(),
    deserialize_unit_struct(&'static str),
    deserialize_newtype_struct(&'static str),
    deserialize_seq(),
    deserialize_tuple(usize),
    deserialize_tuple_struct(&'static str, usize),
    deserialize_map(),
    deserialize_struct(&'static str, &'static [&'static str]),
    deserialize_enum(&'static str, &'static [&'static str]),
    deserialize_identifier(),
    deserialize_ignored_any(),
  }

  fn is_human_readable(&self) -> bool {
    self.0
  }
}

#[inline(never)]
fn assert_probe_default<T: DeserializeOwned>(readable_method: &str, compact_method: &str) {
  let name = type_name::<T>();
  assert_eq!(
    T::deserialize(Probe(true)).err().unwrap().to_string(),
    readable_method,
    "{name} readable"
  );
  assert_eq!(
    T::deserialize(Probe(false)).err().unwrap().to_string(),
    compact_method,
    "{name} compact"
  );
}

#[inline(never)]
fn assert_probe_float_text<T: FloatText>() {
  let name = type_name::<T>();
  for readable in [true, false] {
    assert_eq!(
      float_text::required::deserialize::<T, _>(Probe(readable))
        .err()
        .unwrap()
        .to_string(),
      "deserialize_str",
      "{name} float_text::required readable={readable}"
    );
    assert_eq!(
      float_text::optional::deserialize::<T, _>(Probe(readable))
        .err()
        .unwrap()
        .to_string(),
      "deserialize_option",
      "{name} float_text::optional readable={readable}"
    );
  }
}

#[inline(never)]
fn assert_probe_float_bits<T: FloatBits>(method: &str) {
  let name = type_name::<T>();
  for readable in [true, false] {
    assert_eq!(
      float_bits::required::deserialize::<T, _>(Probe(readable))
        .err()
        .unwrap()
        .to_string(),
      method,
      "{name} float_bits::required readable={readable}"
    );
    assert_eq!(
      float_bits::optional::deserialize::<T, _>(Probe(readable))
        .err()
        .unwrap()
        .to_string(),
      "deserialize_option",
      "{name} float_bits::optional readable={readable}"
    );
  }
}

#[test]
fn what_deserializer_method_is_asked() {
  assert_probe_default::<aliases::f16>("deserialize_any", "deserialize_f32");
  assert_probe_default::<bf16>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f8e4m3>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f8e5m2>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f6e2m3>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f6e3m2>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f4e2m1>("deserialize_any", "deserialize_f32");
  assert_probe_default::<f80>("deserialize_str", "deserialize_str");
  assert_probe_default::<aliases::f128>("deserialize_str", "deserialize_str");

  assert_probe_float_text::<aliases::f16>();
  assert_probe_float_text::<bf16>();
  assert_probe_float_text::<f8e4m3>();
  assert_probe_float_text::<f8e5m2>();
  assert_probe_float_text::<f6e2m3>();
  assert_probe_float_text::<f6e3m2>();
  assert_probe_float_text::<f4e2m1>();
  assert_probe_float_text::<f80>();
  assert_probe_float_text::<aliases::f128>();
  assert_probe_float_text::<f32>();
  assert_probe_float_text::<f64>();

  assert_probe_float_bits::<aliases::f16>("deserialize_u16");
  assert_probe_float_bits::<bf16>("deserialize_u16");
  assert_probe_float_bits::<f8e4m3>("deserialize_u8");
  assert_probe_float_bits::<f8e5m2>("deserialize_u8");
  assert_probe_float_bits::<f6e2m3>("deserialize_u8");
  assert_probe_float_bits::<f6e3m2>("deserialize_u8");
  assert_probe_float_bits::<f4e2m1>("deserialize_u8");
  assert_probe_float_bits::<f32>("deserialize_u32");
  assert_probe_float_bits::<f64>("deserialize_u64");
  assert_probe_float_bits::<f80>("deserialize_u128");
  assert_probe_float_bits::<aliases::f128>("deserialize_u128");
}

struct CsvField<'de>(&'de str);

impl<'de> Deserializer<'de> for CsvField<'de> {
  type Error = de::value::Error;

  fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    let text = self.0;
    if let Ok(value) = text.parse() {
      visitor.visit_bool(value)
    } else if let Ok(number) = text.parse() {
      visitor.visit_u64(number)
    } else if let Ok(number) = text.parse() {
      visitor.visit_i64(number)
    } else if let Ok(number) = text.parse() {
      visitor.visit_u128(number)
    } else if let Ok(number) = text.parse() {
      visitor.visit_i128(number)
    } else if let Ok(number) = text.parse() {
      visitor.visit_f64(number)
    } else {
      visitor.visit_borrowed_str(text)
    }
  }

  fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    visitor.visit_borrowed_str(self.0)
  }

  fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    if self.0.is_empty() {
      visitor.visit_none()
    } else {
      visitor.visit_some(self)
    }
  }

  forward_to_deserialize_any! {
    bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char string bytes byte_buf unit
    unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
  }
}

#[inline(never)]
fn check_csv_small_row<T>(model: Model, bits: u128, f32_bytes: [u8; 4])
where
  T: BinaryFloat + DeserializeOwned,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let y = f32::from_le_bytes(f32_bytes);
  let field = format!("{y:?}");
  let (class, _) = model.decode(bits);
  let expected_bits = match class {
    Class::QuietNan | Class::SignalingNan => model.nan_bits().unwrap(),
    _ => bits,
  };
  let got = T::deserialize(CsvField(&field)).unwrap();
  assert_eq!(
    T::to_bits(&got).to_u128(),
    expected_bits,
    "{name} csv field={field:?} bits={bits:#x}"
  );
}

#[test]
fn csv_fields_round_trip() {
  for &(bits, f32_bytes) in &[
    (0x3c00u128, [0x00, 0x00, 0x80, 0x3f]),
    (0x2e66, [0x00, 0xc0, 0xcc, 0x3d]),
    (0x8000, [0x00, 0x00, 0x00, 0x80]),
    (0x7bff, [0x00, 0xe0, 0x7f, 0x47]),
    (0x0001, [0x00, 0x00, 0x80, 0x33]),
    (0x7c00, [0x00, 0x00, 0x80, 0x7f]),
    (0xfc00, [0x00, 0x00, 0x80, 0xff]),
    (0x7e01, [0x00, 0x20, 0xc0, 0x7f]),
    (0x7c01, [0x00, 0x20, 0xc0, 0x7f]),
    (0xfe00, [0x00, 0x00, 0xc0, 0xff]),
  ] {
    check_csv_small_row::<aliases::f16>(F16, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x3dcdu128, [0x00, 0x00, 0xcd, 0x3d]),
    (0x4049, [0x00, 0x00, 0x49, 0x40]),
    (0xc2c8, [0x00, 0x00, 0xc8, 0xc2]),
    (0xff80, [0x00, 0x00, 0x80, 0xff]),
    (0x7fc0, [0x00, 0x00, 0xc0, 0x7f]),
    (0xffa1, [0x00, 0x00, 0xe1, 0xff]),
  ] {
    check_csv_small_row::<bf16>(BF16, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x7eu128, [0x00, 0x00, 0xe0, 0x43]),
    (0xfe, [0x00, 0x00, 0xe0, 0xc3]),
    (0x01, [0x00, 0x00, 0x00, 0x3b]),
    (0x7f, [0x00, 0x00, 0xc0, 0x7f]),
    (0xff, [0x00, 0x00, 0xc0, 0xff]),
  ] {
    check_csv_small_row::<f8e4m3>(F8E4M3, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x7bu128, [0x00, 0x00, 0x60, 0x47]),
    (0x2e, [0x00, 0x00, 0xc0, 0x3d]),
    (0x7c, [0x00, 0x00, 0x80, 0x7f]),
    (0x7d, [0x00, 0x00, 0xe0, 0x7f]),
    (0xfe, [0x00, 0x00, 0xc0, 0xff]),
  ] {
    check_csv_small_row::<f8e5m2>(F8E5M2, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x1fu128, [0x00, 0x00, 0xf0, 0x40]),
    (0x3f, [0x00, 0x00, 0xf0, 0xc0]),
    (0x20, [0x00, 0x00, 0x00, 0x80]),
    (0x01, [0x00, 0x00, 0x00, 0x3e]),
  ] {
    check_csv_small_row::<f6e2m3>(F6E2M3, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x1fu128, [0x00, 0x00, 0xe0, 0x41]),
    (0x21, [0x00, 0x00, 0x80, 0xbd]),
  ] {
    check_csv_small_row::<f6e3m2>(F6E3M2, bits, f32_bytes);
  }
  for &(bits, f32_bytes) in &[
    (0x7u128, [0x00, 0x00, 0xc0, 0x40]),
    (0x9, [0x00, 0x00, 0x00, 0xbf]),
  ] {
    check_csv_small_row::<f4e2m1>(F4E2M1, bits, f32_bytes);
  }

  for &(text, expected) in &[
    ("1.0", 0x3fff_8000_0000_0000_0000u128),
    ("0.1", 0x3ffb_cccc_cccc_cccc_cccd),
    ("-0.0", 0x8000_0000_0000_0000_0000),
    ("1.189731495357231765e4932", 0x7ffe_ffff_ffff_ffff_ffff),
    ("-4e-4951", 0x8000_0000_0000_0000_0001),
    ("inf", 0x7fff_8000_0000_0000_0000),
    ("NaN", 0x7fff_c000_0000_0000_0000),
    ("3.3621031431120935063e-4932", 0x0001_8000_0000_0000_0000),
  ] {
    assert_eq!(
      f80::deserialize(CsvField(text)).unwrap().to_bits(),
      expected
    );
  }
  for &(text, expected) in &[
    ("1.0", 0x3fff_0000_0000_0000_0000_0000_0000_0000u128),
    ("0.1", 0x3ffb_9999_9999_9999_9999_9999_9999_999a),
    ("-0.0", 0x8000_0000_0000_0000_0000_0000_0000_0000),
    (
      "-1.189731495357231765085759326628007e4932",
      0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    ),
    ("6e-4966", 0x0000_0000_0000_0000_0000_0000_0000_0001),
    ("inf", 0x7fff_0000_0000_0000_0000_0000_0000_0000),
    ("-inf", 0xffff_0000_0000_0000_0000_0000_0000_0000),
    ("NaN", 0x7fff_8000_0000_0000_0000_0000_0000_0000),
  ] {
    assert_eq!(
      aliases::f128::deserialize(CsvField(text))
        .unwrap()
        .to_bits(),
      expected
    );
  }
}

// ============================================================================
// Rejections
// ============================================================================

#[inline(never)]
fn check_token_rejections<D, T>(fixed: &str, string_only: bool, extra_bad_strings: &[&'static str])
where
  D: DeserializeOwned + Debug,
  T: BinaryFloat,
{
  for tokens in [
    &[Token::Bool(true)][..],
    &[Token::Char('a')],
    &[Token::Bytes(b"1")],
    &[Token::BorrowedBytes(b"1")],
    &[Token::ByteBuf(b"1")],
    &[Token::None],
    &[Token::Some, Token::F32(1.0)],
    &[Token::Unit],
    &[Token::UnitStruct { name: "Unit" }],
    &[Token::NewtypeStruct { name: "Newtype" }, Token::F32(1.0)],
    &[Token::Seq { len: Some(0) }, Token::SeqEnd],
    &[Token::Tuple { len: 0 }, Token::TupleEnd],
    &[Token::Map { len: Some(0) }, Token::MapEnd],
  ] {
    assert_de_tokens_error::<Readable<D>>(tokens, fixed);
    assert_de_tokens_error::<Compact<D>>(tokens, fixed);
  }
  if string_only {
    for tokens in [
      &[Token::F32(1.0)][..],
      &[Token::F64(1.0)],
      &[Token::I64(1)],
      &[Token::U64(1)],
    ] {
      assert_de_tokens_error::<Readable<D>>(tokens, fixed);
      assert_de_tokens_error::<Compact<D>>(tokens, fixed);
    }
  }
  for &text in [
    "",
    " 1",
    "0x1",
    "1_000",
    "1e",
    "abc",
    "1e999999",
    "-1e999999",
  ]
  .iter()
  .chain(extra_bad_strings.iter())
  {
    let expected = T::checked_from_str(text, RoundingMode::HalfEven)
      .err()
      .unwrap()
      .to_string();
    let bare = text.strip_prefix(['+', '-']).unwrap_or(text);
    let is_special_word = bare.eq_ignore_ascii_case("inf")
      || bare.eq_ignore_ascii_case("infinity")
      || bare.eq_ignore_ascii_case("nan");
    if !text.is_empty() && !is_special_word {
      assert!(
        !expected.contains(text),
        "error {expected:?} leaked {text:?}"
      );
    }
    assert_de_tokens_error::<Readable<D>>(&[Token::Str(text)], &expected);
    assert_de_tokens_error::<Compact<D>>(&[Token::Str(text)], &expected);
  }
}

#[test]
fn rejections_and_passthrough_errors() {
  check_token_rejections::<aliases::f16, aliases::f16>(FIXED_FLOAT, false, &[][..]);
  check_token_rejections::<f8e4m3, f8e4m3>(FIXED_FLOAT, false, &["inf"]);
  check_token_rejections::<f6e2m3, f6e2m3>(FIXED_FLOAT, false, &["inf", "nan"]);
  check_token_rejections::<f80, f80>(FIXED_TEXT, true, &[][..]);
  check_token_rejections::<aliases::f128, aliases::f128>(FIXED_TEXT, true, &[][..]);
  check_token_rejections::<DirectText<aliases::f16>, aliases::f16>(FIXED_TEXT, true, &[][..]);
  check_token_rejections::<DirectText<f64>, f64>(FIXED_TEXT, true, &[][..]);

  // Refused numeric tokens in both configurations.
  for (token, expected) in [
    (Token::F64(1e6), ERR_POS_OVERFLOW),
    (Token::F32(-1e6), ERR_NEG_OVERFLOW),
    (Token::U64(65_520), ERR_POS_OVERFLOW),
    (Token::I64(-65_520), ERR_NEG_OVERFLOW),
  ] {
    assert_de_tokens_error::<Readable<aliases::f16>>(&[token], expected);
    assert_de_tokens_error::<Compact<aliases::f16>>(&[token], expected);
  }
  for token in [Token::F32(f32::INFINITY), Token::F64(f64::INFINITY)] {
    assert_de_tokens_error::<Readable<f8e4m3>>(&[token], ERR_INFINITE);
    assert_de_tokens_error::<Compact<f8e4m3>>(&[token], ERR_INFINITE);
    assert_de_tokens_error::<Readable<f6e2m3>>(&[token], ERR_INFINITE);
    assert_de_tokens_error::<Compact<f6e2m3>>(&[token], ERR_INFINITE);
  }
  for token in [Token::F32(f32::NAN), Token::F64(f64::NAN)] {
    assert_de_tokens_error::<Readable<f6e2m3>>(&[token], ERR_NAN);
    assert_de_tokens_error::<Compact<f6e2m3>>(&[token], ERR_NAN);
  }
  assert_de_tokens(
    &aliases::f16::INFINITY.readable(),
    &[Token::F32(f32::INFINITY)],
  );
  assert_de_tokens(
    &aliases::f16::INFINITY.compact(),
    &[Token::F32(f32::INFINITY)],
  );
  assert_de_tokens(
    &aliases::f16::NEG_INFINITY.readable(),
    &[Token::F64(f64::NEG_INFINITY)],
  );

  // Format errors pass through unchanged.
  let bytes_16 = postcard::to_stdvec(&aliases::f16::MAX).unwrap();
  assert_eq!(
    postcard::from_bytes::<aliases::f16>(&bytes_16[..bytes_16.len() - 1])
      .err()
      .unwrap(),
    postcard::Error::DeserializeUnexpectedEnd
  );
  let bytes_128 = postcard::to_stdvec(&aliases::f128::MAX).unwrap();
  assert_eq!(
    postcard::from_bytes::<aliases::f128>(&bytes_128[..bytes_128.len() - 1])
      .err()
      .unwrap(),
    postcard::Error::DeserializeUnexpectedEnd
  );

  let missing = serde_json::from_str::<PlainField<aliases::f16>>("{}")
    .err()
    .unwrap();
  assert_eq!(json_message(&missing), "missing field `value`");

  let oor = serde_json::from_str::<aliases::f16>("1e400").err().unwrap();
  assert_eq!(json_message(&oor), "number out of range");
}

// ============================================================================
// Helpers: float_text, optional, and Option<f16> NaN trap
// ============================================================================

#[inline(never)]
fn check_float_text_small<T>(model: Model)
where
  T: BinaryFloat + FloatText,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  for b in small_sweep(model.bits()) {
    let x = T::from_bits(T::Repr::from_u128(b));
    let expected_json = serde_json::to_string(&format!("{x:?}")).unwrap();
    let json = serde_json::to_string(&with_float_text::Required(x)).unwrap();
    assert_eq!(json, expected_json, "{name} {b:#x} json");

    let bytes = postcard::to_stdvec(&with_float_text::Required(x)).unwrap();
    let (class, _) = model.decode(b);
    let expected_bits = match class {
      Class::QuietNan | Class::SignalingNan => model.nan_bits().unwrap(),
      _ => b,
    };
    let from_json: with_float_text::Required<T> = serde_json::from_str(&json).unwrap();
    let from_bytes: with_float_text::Required<T> = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(
      T::to_bits(&from_json.0).to_u128(),
      expected_bits,
      "{name} {b:#x} json read"
    );
    assert_eq!(
      T::to_bits(&from_bytes.0).to_u128(),
      expected_bits,
      "{name} {b:#x} pc read"
    );
  }
}

#[inline(never)]
fn check_float_text_range<T>(max_bits: u128, ok_texts: &[&str], err_texts: &[&str])
where
  T: BinaryFloat + FloatText,
  T::Repr: StoragePattern,
{
  let name = type_name::<T>();
  let sign_bit = 1u128 << (T::BITS - 1);
  for negative in [false, true] {
    let limit = if negative {
      max_bits | sign_bit
    } else {
      max_bits
    };
    let prefix = if negative { "-" } else { "" };
    for &t in ok_texts {
      let json = format!(r#""{prefix}{t}""#);
      let back: with_float_text::Required<T> = serde_json::from_str(&json).unwrap();
      assert_eq!(T::to_bits(&back.0).to_u128(), limit, "{name} {prefix}{t}");
    }
    for &t in err_texts {
      let json = format!(r#""{prefix}{t}""#);
      let err = serde_json::from_str::<with_float_text::Required<T>>(&json)
        .err()
        .unwrap();
      assert_eq!(json_message(&err), ERR_TEXT_OVERFLOW, "{name} {prefix}{t}");
    }
  }
}

#[test]
fn helper_float_text() {
  check_float_text_small::<aliases::f16>(F16);
  check_float_text_small::<bf16>(BF16);
  check_float_text_small::<f8e4m3>(F8E4M3);
  check_float_text_small::<f8e5m2>(F8E5M2);
  check_float_text_small::<f6e2m3>(F6E2M3);
  check_float_text_small::<f6e3m2>(F6E3M2);
  check_float_text_small::<f4e2m1>(F4E2M1);

  // Native f32 and f64.
  for y in [
    0.1f32,
    -0.0,
    f32::MAX,
    f32::from_bits(1),
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::from_bits(0xffc0_1234),
  ] {
    let json = serde_json::to_string(&with_float_text::Required(y)).unwrap();
    assert_eq!(json, serde_json::to_string(&format!("{y:?}")).unwrap());
    let back: with_float_text::Required<f32> = serde_json::from_str(&json).unwrap();
    let expected = if y.is_nan() { 0x7fc0_0000 } else { y.to_bits() };
    assert_eq!(back.0.to_bits(), expected);
  }
  for y in [
    0.1f64,
    -0.0,
    f64::MAX,
    f64::from_bits(1),
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::from_bits(0xfff8_0000_0000_1234),
  ] {
    let json = serde_json::to_string(&with_float_text::Required(y)).unwrap();
    assert_eq!(json, serde_json::to_string(&format!("{y:?}")).unwrap());
    let back: with_float_text::Required<f64> = serde_json::from_str(&json).unwrap();
    let expected = if y.is_nan() {
      0x7ff8_0000_0000_0000
    } else {
      y.to_bits()
    };
    assert_eq!(back.0.to_bits(), expected);
  }

  // Range table for every float, f32 and f64 included.
  check_float_text_range::<aliases::f16>(
    0x7bff,
    &["65519.9999999999999999999999999999999999999999"],
    &["65520", "65520.0000000000000000000000000000000000000001"],
  );
  check_float_text_range::<bf16>(
    0x7f7f,
    &["339617752923046005526922703901628039167"],
    &["339617752923046005526922703901628039168"],
  );
  check_float_text_range::<f8e4m3>(
    0x7e,
    &["463.9999999999999999999999999999999999999999", "464"],
    &["464.0000000000000000000000000000000000000001"],
  );
  check_float_text_range::<f8e5m2>(
    0x7b,
    &["61439.9999999999999999999999999999999999999999"],
    &["61440", "61440.0000000000000000000000000000000000000001"],
  );
  check_float_text_range::<f6e2m3>(
    0x1f,
    &["7.7499999999999999999999999999999999999999"],
    &["7.75", "7.7500000000000000000000000000000000000001"],
  );
  check_float_text_range::<f6e3m2>(
    0x1f,
    &["29.9999999999999999999999999999999999999999"],
    &["30", "30.0000000000000000000000000000000000000001"],
  );
  check_float_text_range::<f4e2m1>(
    0x7,
    &["6.9999999999999999999999999999999999999999"],
    &["7", "7.0000000000000000000000000000000000000001"],
  );
  check_float_text_range::<f80>(
    0x7ffe_ffff_ffff_ffff_ffff,
    &["1.189731495357231765053511e4932"],
    &["1.189731495357231765053512e4932"],
  );
  check_float_text_range::<aliases::f128>(
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    &["1.189731495357231765085759326628007073479e4932"],
    &["1.189731495357231765085759326628007073480e4932"],
  );
  check_float_text_range::<f32>(
    u128::from(f32::MAX.to_bits()),
    &[
      "340282356779733661637539395458142568447",
      "3.4028235677973366e38",
    ],
    &["340282356779733661637539395458142568448", "1e39", "1e400"],
  );
  check_float_text_range::<f64>(
    u128::from(f64::MAX.to_bits()),
    &["1.7976931348623158e308"],
    &["1.7976931348623159e308", "1e400"],
  );

  let inf32: with_float_text::Required<f32> = serde_json::from_str(r#""inf""#).unwrap();
  assert_eq!(inf32.0.to_bits(), f32::INFINITY.to_bits());
  let inf64: with_float_text::Required<f64> = serde_json::from_str(r#""inf""#).unwrap();
  assert_eq!(inf64.0.to_bits(), f64::INFINITY.to_bits());
}

#[inline(never)]
fn check_float_text_optional<T>(value: T)
where
  T: BinaryFloat + FloatText,
  T::Repr: StoragePattern,
{
  let expected_bits = T::to_bits(&value).to_u128();
  let req_json = serde_json::to_string(&with_float_text::Required(value)).unwrap();
  let req_bytes = postcard::to_stdvec(&with_float_text::Required(value)).unwrap();

  let none = with_float_text::Optional::<T>(None);
  let some = with_float_text::Optional(Some(value));
  assert_eq!(serde_json::to_string(&none).unwrap(), "null");
  assert_eq!(postcard::to_stdvec(&none).unwrap(), [0]);
  assert_eq!(serde_json::to_string(&some).unwrap(), req_json);
  let expected_some_bytes = [&[1u8][..], &req_bytes].concat();
  assert_eq!(postcard::to_stdvec(&some).unwrap(), expected_some_bytes);

  assert!(
    serde_json::from_str::<with_float_text::Optional<T>>("null")
      .unwrap()
      .0
      .is_none()
  );
  assert!(
    postcard::from_bytes::<with_float_text::Optional<T>>(&[0])
      .unwrap()
      .0
      .is_none()
  );
  assert_eq!(
    T::to_bits(
      &serde_json::from_str::<with_float_text::Optional<T>>(&req_json)
        .unwrap()
        .0
        .unwrap()
    )
    .to_u128(),
    expected_bits
  );
  assert_eq!(
    T::to_bits(
      &postcard::from_bytes::<with_float_text::Optional<T>>(&expected_some_bytes)
        .unwrap()
        .0
        .unwrap()
    )
    .to_u128(),
    expected_bits
  );

  assert!(
    serde_json::from_str::<with_float_text::Defaulted<T>>("{}")
      .unwrap()
      .value
      .is_none()
  );
  assert!(
    serde_json::from_str::<with_float_text::Defaulted<T>>(r#"{"value":null}"#)
      .unwrap()
      .value
      .is_none()
  );
  let flat_null: Flattened<with_float_text::Defaulted<T>> =
    serde_json::from_str(r#"{"value":null}"#).unwrap();
  assert!(flat_null.held.value.is_none());

  let missing = serde_json::from_str::<with_float_text::Present<T>>("{}")
    .err()
    .unwrap();
  assert_eq!(json_message(&missing), "missing field `value`");
  assert!(
    serde_json::from_str::<with_float_text::Present<T>>(r#"{"value":null}"#)
      .unwrap()
      .value
      .is_none()
  );
}

#[test]
fn helper_float_text_optional_and_nan_trap() {
  check_float_text_optional(aliases::f16::from_bits(0x2e66));
  check_float_text_optional(aliases::f128::from_bits(
    0x3ffb_9999_9999_9999_9999_9999_9999_999a,
  ));

  // Plain Option<f16> writes Some(NAN) as null and reads it back as None.
  let plain = PlainField {
    value: Some(aliases::f16::NAN),
  };
  let json = serde_json::to_string(&plain).unwrap();
  assert_eq!(json, r#"{"value":null}"#);
  let back: PlainField<Option<aliases::f16>> = serde_json::from_str(&json).unwrap();
  assert!(back.value.is_none());

  // With float_text::optional, Some(NAN) round-trips as Some(NAN).
  let wrapped = with_float_text::Present {
    value: Some(aliases::f16::NAN),
  };
  let json = serde_json::to_string(&wrapped).unwrap();
  assert_eq!(json, r#"{"value":"NaN"}"#);
  let back: with_float_text::Present<aliases::f16> = serde_json::from_str(&json).unwrap();
  assert_eq!(back.value.unwrap().to_bits(), aliases::f16::NAN.to_bits());
}

#[inline(never)]
fn check_float_bits_patterns<T, N>(patterns: &[u128], to_native: fn(u128) -> N)
where
  T: BinaryFloat + FloatBits,
  T::Repr: StoragePattern,
  N: Serialize,
{
  let name = type_name::<T>();
  for &b in patterns {
    let x = T::from_bits(T::Repr::from_u128(b));
    let json = serde_json::to_string(&with_float_bits::Required(x)).unwrap();
    assert_eq!(json, b.to_string(), "{name} {b:#x} json");
    let bytes = postcard::to_stdvec(&with_float_bits::Required(x)).unwrap();
    let expected_bytes = postcard::to_stdvec(&to_native(b)).unwrap();
    assert_eq!(bytes, expected_bytes, "{name} {b:#x} postcard");

    let from_json: with_float_bits::Required<T> = serde_json::from_str(&json).unwrap();
    let from_bytes: with_float_bits::Required<T> = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(
      T::to_bits(&from_json.0).to_u128(),
      b,
      "{name} {b:#x} json read"
    );
    assert_eq!(
      T::to_bits(&from_bytes.0).to_u128(),
      b,
      "{name} {b:#x} postcard read"
    );
  }
}

#[inline(never)]
fn check_float_bits_token_rejections<T: FloatBits + Debug>() {
  for tokens in [
    &[Token::F32(1.0)][..],
    &[Token::F64(1.0)],
    &[Token::Str("1")],
    &[Token::None],
    &[Token::Unit],
    &[Token::Map { len: Some(0) }, Token::MapEnd],
  ] {
    assert_de_tokens_error::<Readable<DirectBits<T>>>(tokens, FIXED_BITS);
    assert_de_tokens_error::<Compact<DirectBits<T>>>(tokens, FIXED_BITS);
  }
}

#[inline(never)]
fn check_float_bits_optional<T>(value: T)
where
  T: BinaryFloat + FloatBits,
  T::Repr: StoragePattern,
{
  let expected_bits = T::to_bits(&value).to_u128();
  let req_json = serde_json::to_string(&with_float_bits::Required(value)).unwrap();
  let req_bytes = postcard::to_stdvec(&with_float_bits::Required(value)).unwrap();

  let none = with_float_bits::Optional::<T>(None);
  let some = with_float_bits::Optional(Some(value));
  assert_eq!(serde_json::to_string(&none).unwrap(), "null");
  assert_eq!(postcard::to_stdvec(&none).unwrap(), [0]);
  assert_eq!(serde_json::to_string(&some).unwrap(), req_json);
  let expected_some_bytes = [&[1u8][..], &req_bytes].concat();
  assert_eq!(postcard::to_stdvec(&some).unwrap(), expected_some_bytes);

  assert!(
    serde_json::from_str::<with_float_bits::Optional<T>>("null")
      .unwrap()
      .0
      .is_none()
  );
  assert!(
    postcard::from_bytes::<with_float_bits::Optional<T>>(&[0])
      .unwrap()
      .0
      .is_none()
  );
  assert_eq!(
    T::to_bits(
      &serde_json::from_str::<with_float_bits::Optional<T>>(&req_json)
        .unwrap()
        .0
        .unwrap()
    )
    .to_u128(),
    expected_bits
  );
  assert_eq!(
    T::to_bits(
      &postcard::from_bytes::<with_float_bits::Optional<T>>(&expected_some_bytes)
        .unwrap()
        .0
        .unwrap()
    )
    .to_u128(),
    expected_bits
  );

  assert!(
    serde_json::from_str::<with_float_bits::Defaulted<T>>("{}")
      .unwrap()
      .value
      .is_none()
  );
  assert!(
    serde_json::from_str::<with_float_bits::Defaulted<T>>(r#"{"value":null}"#)
      .unwrap()
      .value
      .is_none()
  );
  let flat_null: Flattened<with_float_bits::Defaulted<T>> =
    serde_json::from_str(r#"{"value":null}"#).unwrap();
  assert!(flat_null.held.value.is_none());

  let missing = serde_json::from_str::<with_float_bits::Present<T>>("{}")
    .err()
    .unwrap();
  assert_eq!(json_message(&missing), "missing field `value`");
  assert!(
    serde_json::from_str::<with_float_bits::Present<T>>(r#"{"value":null}"#)
      .unwrap()
      .value
      .is_none()
  );
}

#[test]
fn helper_float_bits() {
  check_float_bits_patterns::<aliases::f16, u16>(&small_sweep(16), |b| b as u16);
  check_float_bits_patterns::<bf16, u16>(&small_sweep(16), |b| b as u16);
  check_float_bits_patterns::<f8e4m3, u8>(&small_sweep(8), |b| b as u8);
  check_float_bits_patterns::<f8e5m2, u8>(&small_sweep(8), |b| b as u8);
  check_float_bits_patterns::<f6e2m3, u8>(&small_sweep(6), |b| b as u8);
  check_float_bits_patterns::<f6e3m2, u8>(&small_sweep(6), |b| b as u8);
  check_float_bits_patterns::<f4e2m1, u8>(&small_sweep(4), |b| b as u8);
  check_float_bits_patterns::<f80, u128>(&wide_sweep(80), |b| b);
  check_float_bits_patterns::<aliases::f128, u128>(&wide_sweep(128), |b| b);
  check_float_bits_patterns::<f32, u32>(
    &[
      0x0000_0000,
      0x8000_0000,
      0x0000_0001,
      0x3f80_0000,
      0x7f7f_ffff,
      0x7f80_0000,
      0xff80_0000,
      0x7f80_0001,
      0xffc0_1234,
    ],
    |b| b as u32,
  );
  check_float_bits_patterns::<f64, u64>(
    &[
      0x0000_0000_0000_0000,
      0x8000_0000_0000_0000,
      0x0000_0000_0000_0001,
      0x3ff0_0000_0000_0000,
      0x7fef_ffff_ffff_ffff,
      0x7ff0_0000_0000_0000,
      0xfff0_0000_0000_0000,
      0x7ff0_0000_0000_0001,
      0xfff8_0000_0000_1234,
    ],
    |b| b as u64,
  );

  // Width checks: bits above the width and negative integers are refused with TryFromIntError.
  let too_large = u8::try_from(256u16).unwrap_err().to_string();
  let too_small = u8::try_from(-1i8).unwrap_err().to_string();

  assert_eq!(
    serde_json::from_str::<with_float_bits::Required<f6e2m3>>("63")
      .unwrap()
      .0
      .to_bits(),
    63
  );
  assert_eq!(
    serde_json::from_str::<with_float_bits::Required<f6e3m2>>("63")
      .unwrap()
      .0
      .to_bits(),
    63
  );
  assert_eq!(
    serde_json::from_str::<with_float_bits::Required<f4e2m1>>("15")
      .unwrap()
      .0
      .to_bits(),
    15
  );

  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<f6e2m3>>("64")
        .err()
        .unwrap()
    ),
    too_large
  );
  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<f6e3m2>>("64")
        .err()
        .unwrap()
    ),
    too_large
  );
  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<f4e2m1>>("16")
        .err()
        .unwrap()
    ),
    too_large
  );
  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<f8e4m3>>("256")
        .err()
        .unwrap()
    ),
    too_large
  );
  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<aliases::f16>>("65536")
        .err()
        .unwrap()
    ),
    too_large
  );
  let over_80 = (1u128 << 80).to_string();
  assert_eq!(
    json_message(
      &serde_json::from_str::<with_float_bits::Required<f80>>(&over_80)
        .err()
        .unwrap()
    ),
    too_large
  );

  for (name, got) in [
    (
      "f16",
      float_bits::required::deserialize::<aliases::f16, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "bf16",
      float_bits::required::deserialize::<bf16, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "f8e4m3",
      float_bits::required::deserialize::<f8e4m3, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "f8e5m2",
      float_bits::required::deserialize::<f8e5m2, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "f6e2m3",
      float_bits::required::deserialize::<f6e2m3, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "f6e3m2",
      float_bits::required::deserialize::<f6e3m2, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
    (
      "f4e2m1",
      float_bits::required::deserialize::<f4e2m1, _>((-1i8).into_deserializer())
        .map_err(|e: de::value::Error| e.to_string())
        .err()
        .unwrap(),
    ),
  ] {
    assert_eq!(got, too_small, "{name} -1");
  }

  check_float_bits_token_rejections::<aliases::f16>();
  check_float_bits_token_rejections::<f8e4m3>();
  check_float_bits_token_rejections::<f6e2m3>();
  check_float_bits_token_rejections::<f80>();
  check_float_bits_token_rejections::<aliases::f128>();
  check_float_bits_token_rejections::<f32>();
  check_float_bits_token_rejections::<f64>();

  check_float_bits_optional(aliases::f16::from_bits(0x7c01));
  check_float_bits_optional(aliases::f128::from_bits(
    0xffff_8000_0000_0000_0000_0000_0000_0001,
  ));
}

// ============================================================================
// Containers (serde's buffer) and storages parity
// ============================================================================

#[test]
fn containers_untagged_and_flattened() {
  let x16 = aliases::f16::from_bits(0x2e66);
  let j16 = serde_json::to_string(&PlainField { value: x16 }).unwrap();
  let Untagged::Held(untagged_16) =
    serde_json::from_str::<Untagged<PlainField<aliases::f16>>>(&j16).unwrap();
  let flat_16: Flattened<PlainField<aliases::f16>> = serde_json::from_str(&j16).unwrap();
  assert_eq!(untagged_16.value.to_bits(), x16.to_bits());
  assert_eq!(flat_16.held.value.to_bits(), x16.to_bits());

  let x128 = aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a);
  let j128 = serde_json::to_string(&PlainField { value: x128 }).unwrap();
  let Untagged::Held(untagged_128) =
    serde_json::from_str::<Untagged<PlainField<aliases::f128>>>(&j128).unwrap();
  let flat_128: Flattened<PlainField<aliases::f128>> = serde_json::from_str(&j128).unwrap();
  assert_eq!(untagged_128.value.to_bits(), x128.to_bits());
  assert_eq!(flat_128.held.value.to_bits(), x128.to_bits());

  let jt = serde_json::to_string(&with_float_text::Field { value: x16 }).unwrap();
  let Untagged::Held(ut) =
    serde_json::from_str::<Untagged<with_float_text::Field<aliases::f16>>>(&jt).unwrap();
  let ft: Flattened<with_float_text::Field<aliases::f16>> = serde_json::from_str(&jt).unwrap();
  assert_eq!(ut.value.to_bits(), x16.to_bits());
  assert_eq!(ft.held.value.to_bits(), x16.to_bits());

  let jb = serde_json::to_string(&with_float_bits::Field { value: x16 }).unwrap();
  let Untagged::Held(ub) =
    serde_json::from_str::<Untagged<with_float_bits::Field<aliases::f16>>>(&jb).unwrap();
  let fb: Flattened<with_float_bits::Field<aliases::f16>> = serde_json::from_str(&jb).unwrap();
  assert_eq!(ub.value.to_bits(), x16.to_bits());
  assert_eq!(fb.held.value.to_bits(), x16.to_bits());
}

fn storage_samples(model: Model) -> Vec<u128> {
  if model.bits() <= 4 {
    return (0..1u128 << model.bits()).collect();
  }
  let sign = 1u128 << (model.bits() - 1);
  let max = model.max_bits();
  let mut out = vec![
    0,
    sign,
    1,
    sign | 1,
    max,
    sign | max,
    max - 1,
    sign | (max - 1),
  ];
  if let Some(inf) = model.infinity_bits() {
    out.push(inf);
    out.push(sign | inf);
  }
  if let Some(nan) = model.nan_bits() {
    out.push(nan);
    out.push(sign | nan);
  }
  let mask = u128::MAX >> (128 - model.bits());
  let mut words = Words::new(u64::from(model.bits()) ^ 0x5e2d_e001);
  while out.len() < 16 {
    let p = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    if !out.contains(&p) {
      out.push(p);
    }
  }
  out.truncate(16);
  out
}

#[inline(never)]
fn check_storage_parity<E, M, C, R>(patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  Float<E, M, C>: BinaryFloat + Serialize + DeserializeOwned + FloatText + FloatBits,
  <Float<E, M, C> as BinaryFloat>::Repr: StoragePattern,
{
  type Def<E, M, C> = Float<E, M, C>;
  type Alt<E, M, C, R> = Float<E, M, C, R>;

  for &b in patterns {
    let def =
      <Def<E, M, C> as BinaryFloat>::from_bits(<Def<E, M, C> as BinaryFloat>::Repr::from_u128(b));
    let alt = <Alt<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(b));

    let def_json = serde_json::to_string(&def).unwrap();
    let alt_json = serde_json::to_string(&alt).unwrap();
    assert_eq!(alt_json, def_json);

    let def_pc = postcard::to_stdvec(&def).unwrap();
    let alt_pc = postcard::to_stdvec(&alt).unwrap();
    assert_eq!(alt_pc, def_pc);

    let def_r_json = serde_json::from_str::<Def<E, M, C>>(&def_json)
      .map(|v| BinaryFloat::to_bits(&v).to_u128())
      .map_err(|e| json_message(&e));
    let alt_r_json = serde_json::from_str::<Alt<E, M, C, R>>(&alt_json)
      .map(|v| BinaryFloat::to_bits(&v).to_u128())
      .map_err(|e| json_message(&e));
    assert_eq!(alt_r_json, def_r_json);

    let def_r_pc = postcard::from_bytes::<Def<E, M, C>>(&def_pc)
      .map(|v| BinaryFloat::to_bits(&v).to_u128())
      .map_err(|e| format!("{e:?}"));
    let alt_r_pc = postcard::from_bytes::<Alt<E, M, C, R>>(&alt_pc)
      .map(|v| BinaryFloat::to_bits(&v).to_u128())
      .map_err(|e| format!("{e:?}"));
    assert_eq!(alt_r_pc, def_r_pc);

    // float_text
    let def_t_json = serde_json::to_string(&with_float_text::Required(def)).unwrap();
    let alt_t_json = serde_json::to_string(&with_float_text::Required(alt)).unwrap();
    assert_eq!(alt_t_json, def_t_json);
    let def_t_pc = postcard::to_stdvec(&with_float_text::Required(def)).unwrap();
    let alt_t_pc = postcard::to_stdvec(&with_float_text::Required(alt)).unwrap();
    assert_eq!(alt_t_pc, def_t_pc);

    let def_tr = serde_json::from_str::<with_float_text::Required<Def<E, M, C>>>(&def_t_json)
      .map(|v| BinaryFloat::to_bits(&v.0).to_u128())
      .map_err(|e| json_message(&e));
    let alt_tr = serde_json::from_str::<with_float_text::Required<Alt<E, M, C, R>>>(&alt_t_json)
      .map(|v| BinaryFloat::to_bits(&v.0).to_u128())
      .map_err(|e| json_message(&e));
    assert_eq!(alt_tr, def_tr);

    // float_bits
    let def_b_json = serde_json::to_string(&with_float_bits::Required(def)).unwrap();
    let alt_b_json = serde_json::to_string(&with_float_bits::Required(alt)).unwrap();
    assert_eq!(alt_b_json, def_b_json);
    let def_b_pc = postcard::to_stdvec(&with_float_bits::Required(def)).unwrap();
    let alt_b_pc = postcard::to_stdvec(&with_float_bits::Required(alt)).unwrap();
    assert_eq!(alt_b_pc, def_b_pc);

    let def_br = serde_json::from_str::<with_float_bits::Required<Def<E, M, C>>>(&def_b_json)
      .map(|v| BinaryFloat::to_bits(&v.0).to_u128())
      .map_err(|e| json_message(&e));
    let alt_br = serde_json::from_str::<with_float_bits::Required<Alt<E, M, C, R>>>(&alt_b_json)
      .map(|v| BinaryFloat::to_bits(&v.0).to_u128())
      .map_err(|e| json_message(&e));
    assert_eq!(alt_br, def_br);
  }
}

macro_rules! storage_parity_suite {
  ($test_name:ident, $model:expr, $e:ty, $m:ty, $c:ty; $($fn_name:ident: $r:ty),+ $(,)?) => {
    #[test]
    fn $test_name() {
      let patterns = storage_samples($model);
      $(
        #[inline(never)]
        fn $fn_name(patterns: &[u128]) {
          check_storage_parity::<$e, $m, $c, $r>(patterns);
        }
        $fn_name(&patterns);
      )+
    }
  };
}

storage_parity_suite!(
  storage_parity_f16, F16, U5, U10, Ieee;
  s_u16: u16, s_u32: u32, s_u128: u128, s_u8_2: [u8; 2], s_u8_3: [u8; 3],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_bf16, BF16, U8, U7, Ieee;
  s_u16: u16, s_u32: u32, s_u8_2: [u8; 2], s_u8_3: [u8; 3],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f8e4m3, F8E4M3, U4, U3, NanOnly;
  s_u8: u8, s_u32: u32, s_u8_1: [u8; 1], s_u8_2: [u8; 2],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f8e5m2, F8E5M2, U5, U2, Ieee;
  s_u8: u8, s_u32: u32, s_u8_1: [u8; 1], s_u8_2: [u8; 2],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f6e2m3, F6E2M3, U2, U3, FiniteOnly;
  s_u8: u8, s_u32: u32, s_u8_1: [u8; 1], s_u8_2: [u8; 2],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f6e3m2, F6E3M2, U3, U2, FiniteOnly;
  s_u8: u8, s_u32: u32, s_u8_1: [u8; 1], s_u8_2: [u8; 2],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f4e2m1, F4E2M1, U2, U1, FiniteOnly;
  s_u8: u8, s_u32: u32, s_u8_1: [u8; 1], s_u8_2: [u8; 2],
  s_u16_1: [u16; 1], s_u64_1: [u64; 1], s_u128_1: [u128; 1],
);
storage_parity_suite!(
  storage_parity_f80, F80, U15, U64, X87;
  s_u128: u128, s_u8_10: [u8; 10], s_u16_5: [u16; 5], s_u32_3: [u32; 3],
  s_u64_2: [u64; 2], s_u128_1: [u128; 1], s_u64_3: [u64; 3],
);
storage_parity_suite!(
  storage_parity_f128, F128, U15, U112, Ieee;
  s_u128: u128, s_u8_16: [u8; 16], s_u16_8: [u16; 8], s_u32_4: [u32; 4],
  s_u64_2: [u64; 2], s_u128_1: [u128; 1], s_u64_3: [u64; 3],
);
