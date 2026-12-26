//! The schemas of floats: as literals, and with `serde` against what it writes and what it reads.

use ::schemars::JsonSchema;
use karat::{
  Float, X87,
  aliases::{f16, f128},
  bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  typenum::{U15, U64},
};
use serde_json::json;

use super::raw_schema;

#[test]
fn schemas_of_floats() {
  macro_rules! check {
    ($($format:ident $name:literal: $schema:expr;)+) => {$(
      assert_eq!($format::schema_name(), $name);
      assert_eq!($format::schema_id(), concat!("karat::", $name));
      assert_eq!(raw_schema::<$format>().as_value(), &$schema, $name);
    )+};
  }
  let number =
    |max: f64| json!({"type": "number", "format": "float", "minimum": -max, "maximum": max});
  let text = json!({
    "type": "string",
    "pattern": concat!(
      r"^(NaN|-?(inf|[0-9]+(\.[0-9]+)?(e-[0-9]+)?|[0-9](\.[0-9]+)?",
      r"e([0-9]{1,3}|[1-3][0-9]{3}|4[0-8][0-9]{2}|49[0-2][0-9]|493[0-2])))$",
    ),
  });
  check! {
    f16 "F16": number(65504.0);
    // The largest value is 3.3895313892515355e38, and its text as an `f32` a little more.
    bf16 "Bf16": number(3.3895314e38);
    f8e4m3 "F8E4M3": number(448.0);
    f8e5m2 "F8E5M2": number(57344.0);
    f6e2m3 "F6E2M3": number(7.5);
    f6e3m2 "F6E3M2": number(28.0);
    f4e2m1 "F4E2M1": number(6.0);
    f80 "F80": text;
    f128 "F128": text;
  }
  // The storage plays no part.
  type Packed = Float<U15, U64, X87, [u8; 10]>;
  assert_eq!(Packed::schema_id(), f80::schema_id());
  assert_eq!(raw_schema::<Packed>(), raw_schema::<f80>());
}

#[cfg(feature = "serde")]
mod with_serde {
  use ::serde_full::{Serialize, de::DeserializeOwned};
  use regex::Regex;
  use serde_json::{Value, from_str, to_string};

  use super::super::with_serde::texts;
  use super::*;

  /// Whether the schema of `T` accepts a JSON text, a number or a string without escapes.
  fn acceptor<T: JsonSchema>() -> impl Fn(&str) -> bool {
    let schema = raw_schema::<T>();
    let bound = |keyword: &str| schema.get(keyword).and_then(Value::as_f64);
    let bounds = bound("minimum").zip(bound("maximum"));
    let pattern = schema.get("pattern").and_then(Value::as_str);
    let pattern = pattern.map(|pattern| Regex::new(pattern).expect("a regular expression"));
    move |json| match json.strip_prefix('"').and_then(|it| it.strip_suffix('"')) {
      Some(text) => pattern.as_ref().is_some_and(|it| it.is_match(text)),
      None => {
        let number = json.parse::<f64>().ok();
        number
          .zip(bounds)
          .is_some_and(|(it, (min, max))| min <= it && it <= max)
      }
    }
  }

  /// A number is written within the bounds, and an infinity and a NaN as the `null` of JSON. The
  /// bounds read as the largest value and its opposite, and a number beyond them is not accepted.
  #[test]
  fn small_formats_in_both_directions() {
    macro_rules! check {
      ($($format:ident $repr:ident $max:literal $beyond:literal;)+) => {$(
        let accepts = acceptor::<$format>();
        for bits in 0..1u32 << $format::BITS {
          let x = $format::from_bits(bits as $repr);
          let json = to_string(&x).unwrap();
          assert_eq!(accepts(&json), x.is_finite(), "{json}");
        }
        for (json, value) in [($max, $format::MAX), (concat!("-", $max), $format::MIN)] {
          assert!(accepts(json), "{json}");
          assert_eq!(from_str::<$format>(json).unwrap().to_bits(), value.to_bits(), "{json}");
        }
        assert!(!accepts($beyond) && !accepts(concat!("-", $beyond)), $beyond);
      )+};
    }
    check! {
      f16 u16 "65504.0" "65504.01";
      bf16 u16 "3.3895314e38" "3.3895315e38";
      f8e4m3 u8 "448.0" "448.01";
      f8e5m2 u8 "57344.0" "57344.01";
      f6e2m3 u8 "7.5" "7.51";
      f6e3m2 u8 "28.0" "28.01";
      f4e2m1 u8 "6.0" "6.01";
    }
  }

  /// Whatever the pattern accepts reads, and it accepts every text that is written.
  #[test]
  fn wide_formats_in_both_directions() {
    fn check<T: JsonSchema + Serialize + DeserializeOwned>(values: &[T]) {
      let accepts = acceptor::<T>();
      let both = |json: &str| (accepts(json), from_str::<T>(json).is_ok());
      for value in values {
        let json = to_string(value).unwrap();
        assert_eq!(both(&json), (true, true), "{json}");
      }
      // Every exponent of the range, and those beyond it.
      for exponent in 0..10_000 {
        let json = format!("\"-1e{exponent}\"");
        assert_eq!(both(&json), (exponent <= 4932, exponent <= 4932), "{json}");
      }
      let mut accepted = 0;
      for text in texts("19.-e", 6) {
        let (accepts, reads) = both(&format!("\"{text}\""));
        assert!(reads || !accepts, "{text}");
        accepted += usize::from(accepts);
      }
      assert_eq!(accepted, 668);
      for text in ["NaN", "inf", "-inf", "0.10", "1e-99999"] {
        assert_eq!(both(&format!("\"{text}\"")), (true, true), "{text}");
      }
      for json in [
        r#""""#, r#""e5""#, r#""1e""#, r#""0x1""#, r#""1 ""#, "1.5", "null",
      ] {
        assert_eq!(both(json), (false, false), "{json}");
      }
    }

    macro_rules! values {
      ($format:ident) => {
        [
          $format::ZERO,
          $format::NEG_ZERO,
          $format::MAX,
          $format::MIN,
          $format::MIN_POSITIVE_SUBNORMAL,
          $format::INFINITY,
          $format::NEG_INFINITY,
          $format::NAN,
          -$format::NAN,
          $format::from_f64(0.1),
          // On both sides of the ends of the positional texts.
          $format::from_f64(9007199254740992.0),
          $format::from_f64(1e16),
          $format::from_f64(1.5e-4),
          $format::from_f64(9e-5),
        ]
      };
    }
    check(&values!(f80));
    check(&values!(f128));
  }
}
