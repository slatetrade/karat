//! JSON Schema tests for [`DynamicDecimal`] and `GrowingDecimal`.

use ::schemars::JsonSchema;
use karat::{
  DynamicDecimal, Int, Uint,
  typenum::{U9, U18, U19, U28, U64, U76, U96, U256},
};
use regex::Regex;
use serde_json::json;

use super::raw_schema;

#[test]
fn dynamic_decimal_schemas() {
  type Signed9 = DynamicDecimal<U9, i32>;
  type Signed18 = DynamicDecimal<U18, i64>;
  type Signed18Arr = DynamicDecimal<U18, Int<U64, [u64; 1]>>;
  type Unsigned19 = DynamicDecimal<U19, u64>;
  type Signed28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Unsigned28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
  type Signed76 = DynamicDecimal<U76, Int<U256, [u64; 4]>>;

  assert_eq!(Signed9::schema_name(), "DynamicDecimal_9");
  assert_eq!(Signed9::schema_id(), "karat::DynamicDecimal<9, signed>");
  let s9 = raw_schema::<Signed9>();
  assert_eq!(s9.get("type"), Some(&json!("string")));
  assert_eq!(
    s9.get("pattern"),
    Some(&json!(r"^-?[0-9]+(\.[0-9]+)?(e-?[0-9]+)?$"))
  );
  assert!(
    s9.get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(s9.get("x-rust-type"), Some(&json!("karat::DynamicDecimal")));
  assert_eq!(
    s9.get("x-karat-digits"),
    Some(&json!({ "digits": 9, "signed": true }))
  );

  // Storage choice does not alter schema name, ID, or body.
  assert_eq!(Signed18::schema_name(), "DynamicDecimal_18");
  assert_eq!(Signed18Arr::schema_name(), Signed18::schema_name());
  assert_eq!(Signed18Arr::schema_id(), Signed18::schema_id());
  assert_eq!(raw_schema::<Signed18Arr>(), raw_schema::<Signed18>());

  assert_eq!(Unsigned19::schema_name(), "UnsignedDynamicDecimal_19");
  assert_eq!(
    Unsigned19::schema_id(),
    "karat::DynamicDecimal<19, unsigned>"
  );
  let u19 = raw_schema::<Unsigned19>();
  assert_eq!(
    u19.get("pattern"),
    Some(&json!(r"^[0-9]+(\.[0-9]+)?(e-?[0-9]+)?$"))
  );
  assert!(
    u19
      .get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(
    u19.get("x-karat-digits"),
    Some(&json!({ "digits": 19, "signed": false }))
  );

  assert_eq!(Signed28::schema_name(), "DynamicDecimal_28");
  assert_eq!(Unsigned28::schema_name(), "UnsignedDynamicDecimal_28");
  assert_eq!(Signed76::schema_name(), "DynamicDecimal_76");

  // Pattern validates Display outputs (plain and exponent) and rejects invalid strings.
  let signed_re = Regex::new(s9.get("pattern").unwrap().as_str().unwrap()).unwrap();
  for v in [
    Signed9::from_parts(0, 0).unwrap(),
    Signed9::from_parts(0, 5).unwrap(),
    Signed9::from_parts(0, -3).unwrap(),
    Signed9::from_parts(0, 50).unwrap(),
    Signed9::from_parts(-12_345, 2).unwrap(),
    Signed9::from_parts(12, -3).unwrap(),
    Signed9::from_parts(-1, i32::MIN).unwrap(),
    Signed9::from_parts(1, i32::MAX).unwrap(),
    Signed9::from_parts(999_999_999, 0).unwrap(),
    Signed9::from_parts(-999_999_999, 9).unwrap(),
  ] {
    let text = v.to_string();
    assert!(
      signed_re.is_match(&text),
      "signed pattern rejected {text:?}"
    );
  }
  for bad in [
    "", "NaN", "inf", "-inf", "1.", ".5", "1e", "1e-", "+1", "1.2.3",
  ] {
    assert!(!signed_re.is_match(bad), "signed pattern accepted {bad:?}");
  }

  let unsigned_re = Regex::new(u19.get("pattern").unwrap().as_str().unwrap()).unwrap();
  for v in [
    Unsigned19::from_parts(0, 0).unwrap(),
    Unsigned19::from_parts(12_345, 2).unwrap(),
    Unsigned19::from_parts(12, -3).unwrap(),
    Unsigned19::from_parts(1, i32::MAX).unwrap(),
    Unsigned19::from_parts(1, i32::MIN).unwrap(),
  ] {
    let text = v.to_string();
    assert!(
      unsigned_re.is_match(&text),
      "unsigned pattern rejected {text:?}"
    );
  }
  for bad in ["", "-0", "-1", "-1.5", "NaN", "inf", "1.", ".5", "1e"] {
    assert!(
      !unsigned_re.is_match(bad),
      "unsigned pattern accepted {bad:?}"
    );
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_heap_and_growing_schemas() {
  use std::rc::Rc;

  use ::schemars::SchemaGenerator;
  use karat::{GrowingDecimal, typenum::U4096};

  type Inline76 = DynamicDecimal<U76, Int<U256, [u64; 4]>>;
  type Box76 = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type Rc76 = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  assert_eq!(Box76::schema_name(), Inline76::schema_name());
  assert_eq!(Box76::schema_id(), Inline76::schema_id());
  assert_eq!(raw_schema::<Box76>(), raw_schema::<Inline76>());
  assert_eq!(raw_schema::<Rc76>(), raw_schema::<Inline76>());

  #[cfg(target_has_atomic = "ptr")]
  {
    type Arc76 = DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>;
    assert_eq!(raw_schema::<Arc76>(), raw_schema::<Inline76>());
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    type Tri76 = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
    assert_eq!(raw_schema::<Tri76>(), raw_schema::<Inline76>());
  }

  assert_eq!(GrowingDecimal::<U18>::schema_name(), "GrowableDecimal_18");
  assert_eq!(
    GrowingDecimal::<U18>::schema_id(),
    "karat::GrowableDecimal<18>"
  );
  assert_eq!(
    GrowingDecimal::<U4096>::schema_name(),
    "GrowableDecimal_4096"
  );
  assert_eq!(
    GrowingDecimal::<U4096>::schema_id(),
    "karat::GrowableDecimal<4096>"
  );
  let g4096 = raw_schema::<GrowingDecimal<U4096>>();
  assert_eq!(g4096.get("type"), Some(&json!("string")));
  assert_eq!(
    g4096.get("pattern"),
    Some(&json!(r"^-?[0-9]+(\.[0-9]+)?(e-?[0-9]+)?$"))
  );
  assert!(
    g4096
      .get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(
    g4096.get("x-rust-type"),
    Some(&json!("karat::GrowableDecimal"))
  );
  assert_eq!(
    g4096.get("x-karat-digits"),
    Some(&json!({ "digits": 4096, "signed": true }))
  );

  // Signed, unsigned, and growing with identical `D = U18` coexist in `$defs` with zero
  // definition collisions, while equivalent storage representations deduplicate cleanly.
  let mut generator = SchemaGenerator::default();
  let ref_signed = generator.subschema_for::<DynamicDecimal<U18, i64>>();
  let ref_signed_arr = generator.subschema_for::<DynamicDecimal<U18, Int<U64, [u64; 1]>>>();
  let ref_unsigned = generator.subschema_for::<DynamicDecimal<U18, u64>>();
  let ref_growing = generator.subschema_for::<GrowingDecimal<U18>>();
  assert_eq!(
    ref_signed.as_value(),
    &json!({"$ref": "#/$defs/DynamicDecimal_18"})
  );
  assert_eq!(ref_signed_arr, ref_signed);
  assert_eq!(
    ref_unsigned.as_value(),
    &json!({"$ref": "#/$defs/UnsignedDynamicDecimal_18"})
  );
  assert_eq!(
    ref_growing.as_value(),
    &json!({"$ref": "#/$defs/GrowableDecimal_18"})
  );
  assert_eq!(generator.definitions().len(), 3);
}

#[cfg(feature = "serde")]
#[test]
fn dynamic_serde_outputs_match_schema_pattern() {
  use ::serde_full::{Serialize, de::DeserializeOwned};
  use karat::traits::VariableScale;

  fn check<T>(values: &[T])
  where
    T: VariableScale + JsonSchema + Serialize + DeserializeOwned,
    T::Repr: PartialEq + core::fmt::Debug,
  {
    let schema = raw_schema::<T>();
    assert_eq!(schema.get("type"), Some(&json!("string")));
    let re = Regex::new(schema.get("pattern").unwrap().as_str().unwrap()).unwrap();
    for v in values {
      let json = serde_json::to_string(v).expect("serde_json serialize");
      let text: String = serde_json::from_str(&json).expect("JSON string");
      assert!(re.is_match(&text), "pattern rejected serde text {text:?}");
      let back: T = serde_json::from_str(&json).expect("serde_json deserialize");
      assert_eq!(back.into_parts(), v.clone().into_parts());
    }
  }

  check(&[
    DynamicDecimal::<U9, i32>::from_parts(0, 0).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(0, 5).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(0, -3).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(150, 2).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(12, -3).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(1, 50).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(-1, i32::MIN).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(1, i32::MAX).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(999_999_999, 0).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(-999_999_999, 9).unwrap(),
  ]);

  check(&[
    DynamicDecimal::<U19, u64>::from_parts(0, 0).unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(0, 40).unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(12_345, 2).unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(12, -3).unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(1, i32::MIN).unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(1, i32::MAX).unwrap(),
  ]);

  check(&[
    DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-12345678901234567890.12345000").unwrap(),
    DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("42e100").unwrap(),
  ]);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::{GrowingDecimal, typenum::U4096};

    check(&[
      DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("-123.4500").unwrap(),
      DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("9e-100").unwrap(),
    ]);

    check(&[
      GrowingDecimal::<U4096>::from_le_words(&[], false, 0).unwrap(),
      GrowingDecimal::<U4096>::from_le_words(&[], false, -3).unwrap(),
      GrowingDecimal::<U4096>::from_le_words(&[], false, 50).unwrap(),
      GrowingDecimal::<U4096>::parse("-123.450").unwrap(),
      GrowingDecimal::<U4096>::parse("12e3").unwrap(),
      GrowingDecimal::<U4096>::from_le_words(&[1], true, i32::MIN).unwrap(),
      GrowingDecimal::<U4096>::from_le_words(&[1], false, i32::MAX).unwrap(),
      GrowingDecimal::<U4096>::parse(&format!("-{}", "9".repeat(120))).unwrap(),
    ]);
  }
}
