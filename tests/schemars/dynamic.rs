//! JSON Schema tests for [`DynamicDecimal`] and `GrowableDecimal`.

use ::schemars::JsonSchema;
use karat::{
  DynamicDecimal, Int, Uint,
  traits::VariableScale,
  typenum::{U1, U9, U18, U19, U28, U29, U64, U76, U96, U256},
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
    Some(&json!(
      r"^-?(0\.0*[0-9]{1,9}|[0-9]{1,9}(\.[0-9]{1,8}|e-?[0-9]{1,10})?)$"
    ))
  );
  assert!(
    s9.get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(s9.get("x-rust-type"), Some(&json!("karat::DynamicDecimal")));
  assert_eq!(s9.get("maxLength"), Some(&json!(41)));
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
    Some(&json!(
      r"^(0\.0*[0-9]{1,19}|[0-9]{1,19}(\.[0-9]{1,18}|e-?[0-9]{1,10})?)$"
    ))
  );
  assert!(
    u19
      .get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(u19.get("maxLength"), Some(&json!(40)));
  assert_eq!(
    u19.get("x-karat-digits"),
    Some(&json!({ "digits": 19, "signed": false }))
  );

  assert_eq!(Signed28::schema_name(), "DynamicDecimal_28");
  assert_eq!(Unsigned28::schema_name(), "UnsignedDynamicDecimal_28");
  assert_eq!(Signed76::schema_name(), "DynamicDecimal_76");

  // `maxLength` equals `longest_text(D)` for signed rows (and one less for unsigned): both
  // `-(10^D - 1) @ i32::MAX` and `-1 @ 38` fit within `maxLength`, and one of them attains it.
  fn check_max_length<T: VariableScale + JsonSchema>(expected: usize) {
    let schema = raw_schema::<T>();
    let max_len = schema
      .get("maxLength")
      .and_then(|v| v.as_u64())
      .expect("maxLength") as usize;
    assert_eq!(max_len, expected);

    let nines = "9".repeat(T::DIGITS as usize);
    let exp_base = if T::SIGNED {
      T::parse(&format!("-{nines}")).unwrap()
    } else {
      T::parse(&nines).unwrap()
    };
    let extreme_exp = T::from_parts(exp_base.into_parts().0, i32::MAX).unwrap();
    let plain_base = if T::SIGNED {
      T::parse("-1").unwrap()
    } else {
      T::parse("1").unwrap()
    };
    let extreme_plain = T::from_parts(plain_base.into_parts().0, 38).unwrap();

    let len_exp = extreme_exp.to_string().len();
    let len_plain = extreme_plain.to_string().len();
    assert!(len_exp <= max_len, "exp text len {len_exp} > {max_len}");
    assert!(
      len_plain <= max_len,
      "plain text len {len_plain} > {max_len}"
    );
    assert_eq!(
      len_exp.max(len_plain),
      max_len,
      "neither extreme attained maxLength {max_len} (exp={len_exp}, plain={len_plain})"
    );
  }

  check_max_length::<Signed9>(41);
  check_max_length::<Signed28>(41);
  check_max_length::<DynamicDecimal<U29, i128>>(42);
  check_max_length::<Signed76>(89);
  check_max_length::<Unsigned19>(40);
  check_max_length::<Unsigned28>(40);
  check_max_length::<DynamicDecimal<U29, u128>>(41);
  check_max_length::<DynamicDecimal<U76, Uint<U256, [u64; 4]>>>(88);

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
    "",
    "NaN",
    "inf",
    "-inf",
    "1.",
    ".5",
    "1e",
    "1e-",
    "+1",
    "1.2.3",
    "1234567890",
    "1.234567890",
    "1.5e3",
    "1e12345678901",
  ] {
    assert!(!signed_re.is_match(bad), "signed pattern accepted {bad:?}");
  }

  // One digit stands behind a point only after zeros.
  let single = raw_schema::<DynamicDecimal<U1, i8>>();
  let pattern = single.get("pattern").unwrap().as_str().unwrap();
  assert_eq!(
    pattern,
    r"^-?(0\.0*[0-9]{1,1}|[0-9]{1,1}(e-?[0-9]{1,10})?)$"
  );
  let single_re = Regex::new(pattern).unwrap();
  for (text, passes) in [
    ("0.005", true),
    ("-5e1", true),
    ("1.0", false),
    ("10", false),
  ] {
    assert_eq!(single_re.is_match(text), passes, "{text:?}");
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
fn dynamic_heap_and_growable_schemas() {
  use std::rc::Rc;

  use ::schemars::SchemaGenerator;
  use karat::{
    GrowableDecimal,
    typenum::{U1000, U1001, U4096},
  };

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

  assert_eq!(GrowableDecimal::<U18>::schema_name(), "DynamicDecimal_18");
  assert_eq!(
    GrowableDecimal::<U18>::schema_id(),
    "karat::DynamicDecimal<18, signed>"
  );
  assert_eq!(
    raw_schema::<GrowableDecimal<U18>>(),
    raw_schema::<DynamicDecimal<U18, i64>>()
  );
  assert_eq!(
    GrowableDecimal::<U4096>::schema_name(),
    "DynamicDecimal_4096"
  );
  assert_eq!(
    GrowableDecimal::<U4096>::schema_id(),
    "karat::DynamicDecimal<4096, signed>"
  );
  let g4096 = raw_schema::<GrowableDecimal<U4096>>();
  assert_eq!(g4096.get("type"), Some(&json!("string")));
  // Above 1000 digits the pattern does not count them.
  let uncounted = json!(r"^-?[0-9]+(\.[0-9]+|e-?[0-9]{1,10})?$");
  assert_eq!(g4096.get("pattern"), Some(&uncounted));
  let g1001 = raw_schema::<GrowableDecimal<U1001>>();
  assert_eq!(g1001.get("pattern"), Some(&uncounted));
  let g1000 = raw_schema::<GrowableDecimal<U1000>>();
  assert_eq!(
    g1000.get("pattern"),
    Some(&json!(
      r"^-?(0\.0*[0-9]{1,1000}|[0-9]{1,1000}(\.[0-9]{1,999}|e-?[0-9]{1,10})?)$"
    ))
  );
  assert_eq!(g4096.get("maxLength"), Some(&json!(4096 + 13)));
  assert!(
    g4096
      .get("description")
      .and_then(|v| v.as_str())
      .is_some_and(|d| !d.is_empty())
  );
  assert_eq!(
    g4096.get("x-rust-type"),
    Some(&json!("karat::DynamicDecimal"))
  );
  assert_eq!(
    g4096.get("x-karat-digits"),
    Some(&json!({ "digits": 4096, "signed": true }))
  );

  // Signed storages (including `GrowableDecimal<U18>`) deduplicate to a single `DynamicDecimal_18`
  // definition in `$defs`, while unsigned stays distinct as `UnsignedDynamicDecimal_18`.
  let mut generator = SchemaGenerator::default();
  let ref_signed = generator.subschema_for::<DynamicDecimal<U18, i64>>();
  let ref_signed_arr = generator.subschema_for::<DynamicDecimal<U18, Int<U64, [u64; 1]>>>();
  let ref_unsigned = generator.subschema_for::<DynamicDecimal<U18, u64>>();
  let ref_growable = generator.subschema_for::<GrowableDecimal<U18>>();
  assert_eq!(
    ref_signed.as_value(),
    &json!({"$ref": "#/$defs/DynamicDecimal_18"})
  );
  assert_eq!(ref_signed_arr, ref_signed);
  assert_eq!(ref_growable, ref_signed);
  assert_eq!(
    ref_unsigned.as_value(),
    &json!({"$ref": "#/$defs/UnsignedDynamicDecimal_18"})
  );
  assert_eq!(generator.definitions().len(), 2);
}

#[cfg(feature = "serde")]
#[test]
fn dynamic_serde_outputs_match_schema_pattern() {
  use ::serde_full::{Serialize, de::DeserializeOwned};

  fn check<T>(values: &[T])
  where
    T: VariableScale + JsonSchema + Serialize + DeserializeOwned,
    T::Repr: PartialEq + core::fmt::Debug,
  {
    let schema = raw_schema::<T>();
    assert_eq!(schema.get("type"), Some(&json!("string")));
    let max_len = schema
      .get("maxLength")
      .and_then(|v| v.as_u64())
      .expect("maxLength") as usize;
    let re = Regex::new(schema.get("pattern").unwrap().as_str().unwrap()).unwrap();
    for v in values {
      let json = serde_json::to_string(v).expect("serde_json serialize");
      let text: String = serde_json::from_str(&json).expect("JSON string");
      assert!(re.is_match(&text), "pattern rejected serde text {text:?}");
      assert!(
        text.len() <= max_len,
        "serde text {text:?} exceeds maxLength {max_len}"
      );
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
    use karat::{GrowableDecimal, typenum::U4096};

    check(&[
      DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("-123.4500").unwrap(),
      DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("9e-100").unwrap(),
    ]);

    check(&[
      GrowableDecimal::<U4096>::from_le_words(&[], false, 0).unwrap(),
      GrowableDecimal::<U4096>::from_le_words(&[], false, -3).unwrap(),
      GrowableDecimal::<U4096>::from_le_words(&[], false, 50).unwrap(),
      GrowableDecimal::<U4096>::parse("-123.450").unwrap(),
      GrowableDecimal::<U4096>::parse("12e3").unwrap(),
      GrowableDecimal::<U4096>::from_le_words(&[1], true, i32::MIN).unwrap(),
      GrowableDecimal::<U4096>::from_le_words(&[1], false, i32::MAX).unwrap(),
      GrowableDecimal::<U4096>::parse(&format!("-{}", "9".repeat(120))).unwrap(),
    ]);
  }
}
