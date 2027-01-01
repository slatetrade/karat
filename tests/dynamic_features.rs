//! Integration tests for `serde` and `num-traits` on `DynamicDecimal`.

#[cfg(feature = "serde")]
mod serde_tests {
  use core::fmt::Debug;

  use karat::{
    DynamicDecimal, DynamicDecimalError, Int,
    aliases::{D18, D28, D38, D307},
    traits::VariableScale,
    typenum::{U2, U18, U28, U96, U308},
    u1024,
  };
  use serde_core::{
    Serialize,
    de::{self, DeserializeOwned, IntoDeserializer},
  };
  use serde_json::error::Category;
  use serde_test::{Compact, Configure, Readable, Token, assert_de_tokens_error, assert_tokens};

  const EXPECTED: &str = "expected a decimal value as a string";

  fn round_trip_parts<T>(value: &T, expected_text: &'static str)
  where
    T: VariableScale + Serialize + DeserializeOwned + PartialEq + Debug,
    T::Repr: PartialEq + Debug,
  {
    assert_eq!(value.to_string(), expected_text);

    // Identical string token in bare, readable, and compact serde_test configurations.
    assert_tokens(value, &[Token::Str(expected_text)]);
    assert_tokens(&value.clone().readable(), &[Token::Str(expected_text)]);
    assert_tokens(&value.clone().compact(), &[Token::Str(expected_text)]);

    // JSON round-trip preserves exact (coefficient, scale) parts.
    let json = serde_json::to_string(value).unwrap();
    assert_eq!(json, format!("\"{expected_text}\""));
    let from_json: T = serde_json::from_str(&json).unwrap();
    assert_eq!(from_json.as_parts(), value.as_parts());

    // Postcard binary round-trip writes the exact same string and preserves parts.
    let bytes = postcard::to_stdvec(value).unwrap();
    assert_eq!(bytes, postcard::to_stdvec(expected_text).unwrap());
    let from_bytes: T = postcard::from_bytes(&bytes).unwrap();
    assert_eq!(from_bytes.as_parts(), value.as_parts());
  }

  fn assert_rejects_non_strings<T>()
  where
    T: DeserializeOwned + Debug,
  {
    for tokens in [
      &[Token::Bool(true)][..],
      &[Token::I8(-7)],
      &[Token::I64(-7_351_946)],
      &[Token::U8(7)],
      &[Token::U64(7_351_946)],
      &[Token::F32(16.7)],
      &[Token::F64(16.7)],
      &[Token::Char('7')],
      &[Token::Bytes(b"7351946")],
      &[Token::BorrowedBytes(b"7351946")],
      &[Token::ByteBuf(b"7351946")],
      &[Token::None],
      &[Token::Some, Token::Str("1.50")],
      &[Token::Unit],
      &[Token::UnitStruct { name: "Price" }],
      &[Token::NewtypeStruct { name: "Price" }, Token::Str("1.50")],
      &[Token::Seq { len: Some(1) }],
      &[Token::Map { len: Some(0) }],
    ] {
      assert_de_tokens_error::<Readable<T>>(tokens, EXPECTED);
      assert_de_tokens_error::<Compact<T>>(tokens, EXPECTED);
    }

    for json in [
      "1.50",
      "42",
      "-7351946",
      "18446744073709551616",
      "1e30",
      "true",
      "null",
      "[1]",
      "{\"secret_key_98765\":1}",
      "{\"$serde_json::private::Number\":\"1.50\"}",
    ] {
      let err = serde_json::from_str::<T>(json).unwrap_err();
      let msg = err.to_string();
      assert_eq!(msg, EXPECTED, "{json}");
      assert!(!msg.contains("7351946"));
      assert!(!msg.contains("secret_key_98765"));
      assert_eq!(err.classify(), Category::Data, "{json}");
    }

    // Raw postcard integer or byte slice is rejected without echoing bytes.
    let raw_int = postcard::to_stdvec(&7_351_946_i64).unwrap();
    let _ = postcard::from_bytes::<T>(&raw_int).unwrap_err();
    let raw_bytes = postcard::to_stdvec(b"secret_payload_42".as_slice()).unwrap();
    let raw_err = postcard::from_bytes::<T>(&raw_bytes).unwrap_err();
    assert!(!raw_err.to_string().contains("secret_payload_42"));
    let bad_utf8 = postcard::to_stdvec(&[0xff_u8, 0xfe, 0xfd][..]).unwrap();
    let _ = postcard::from_bytes::<T>(&bad_utf8).unwrap_err();

    let number: de::value::U64Deserializer<de::value::Error> = 7_351_946_u64.into_deserializer();
    assert_eq!(T::deserialize(number).unwrap_err().to_string(), EXPECTED);
  }

  #[test]
  fn serde_preserves_exact_parts_across_formats_and_storages() {
    type U18Dec = DynamicDecimal<U18, u64>;
    type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
    type MaxU308 = DynamicDecimal<U308, u1024>;

    round_trip_parts(&D18::from_parts(150, 2).unwrap(), "1.50");
    round_trip_parts(&D18::from_parts(0, 2).unwrap(), "0.00");
    round_trip_parts(&D18::from_parts(-12, -3).unwrap(), "-12e3");
    round_trip_parts(&D18::from_parts(1, i32::MAX).unwrap(), "1e-2147483647");
    round_trip_parts(&D18::from_parts(-1, i32::MIN).unwrap(), "-1e2147483648");
    round_trip_parts(&D18::from_parts(0, i32::MAX).unwrap(), "0e-2147483647");
    round_trip_parts(&D18::from_parts(0, i32::MIN).unwrap(), "0e2147483648");

    round_trip_parts(&U18Dec::from_parts(150, 2).unwrap(), "1.50");
    round_trip_parts(&U18Dec::from_parts(0, 2).unwrap(), "0.00");
    round_trip_parts(
      &D28::parse("123456789012345678901234.5600").unwrap(),
      "123456789012345678901234.5600",
    );
    round_trip_parts(&D38::from_parts(-12, -3).unwrap(), "-12e3");

    let compact = Compact28::from_parts(Int::<U96, [u32; 3]>::from_limbs([150, 0, 0]), 2).unwrap();
    round_trip_parts(&compact, "1.50");

    let wide = D307::parse("-987654321000.0000").unwrap();
    round_trip_parts(&wide, "-987654321000.0000");

    let max308 = MaxU308::parse("0.00").unwrap();
    round_trip_parts(&max308, "0.00");
  }

  #[test]
  fn serde_rejects_invalid_inputs_and_redacts_errors() {
    type D2 = DynamicDecimal<U2, i8>;
    type U18Dec = DynamicDecimal<U18, u64>;
    type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;

    assert_rejects_non_strings::<D2>();
    assert_rejects_non_strings::<D18>();
    assert_rejects_non_strings::<U18Dec>();
    assert_rejects_non_strings::<Compact28>();

    let cases: [(&str, DynamicDecimalError); 8] = [
      ("", DynamicDecimalError::Empty),
      ("secret_token_12345", DynamicDecimalError::InvalidSyntax),
      ("1.2.3", DynamicDecimalError::InvalidSyntax),
      ("--1", DynamicDecimalError::InvalidSyntax),
      ("NaN", DynamicDecimalError::NotFinite),
      ("Infinity", DynamicDecimalError::NotFinite),
      ("-inf", DynamicDecimalError::NotFinite),
      ("1e99999999999", DynamicDecimalError::ScaleOutOfRange),
    ];

    for (input, expected_err) in cases {
      let expected_msg = expected_err.to_string();
      assert_de_tokens_error::<D18>(&[Token::Str(input)], &expected_msg);

      let json = serde_json::to_string(input).unwrap();
      let json_err = serde_json::from_str::<D18>(&json).unwrap_err();
      let msg = json_err.to_string();
      assert_eq!(msg, expected_msg);
      assert!(!msg.contains("secret_token_12345"));
      assert!(!msg.contains("99999999999"));

      let wire = postcard::to_stdvec(input).unwrap();
      let post_err = postcard::from_bytes::<D18>(&wire).unwrap_err();
      assert!(!post_err.to_string().contains("secret_token_12345"));
    }

    // Unsigned rejects leading minus including -0.
    let neg_msg = DynamicDecimalError::Negative.to_string();
    assert_de_tokens_error::<U18Dec>(&[Token::Str("-0")], &neg_msg);
    assert_de_tokens_error::<U18Dec>(&[Token::Str("-1.50")], &neg_msg);

    // Coefficient capacity overflow.
    let ovf_msg = DynamicDecimalError::OutOfRange.to_string();
    assert_de_tokens_error::<D2>(&[Token::Str("100")], &ovf_msg);
    assert_de_tokens_error::<D2>(&[Token::Str("1.00")], &ovf_msg);

    // Oversized text hits the default byte ceiling before accepting digits.
    let oversized = format!("0.{}1", "0".repeat(5_000));
    let limit_msg = DynamicDecimalError::LimitExceeded.to_string();
    let json = serde_json::to_string(&oversized).unwrap();
    let err = serde_json::from_str::<D18>(&json).unwrap_err();
    assert_eq!(err.to_string(), limit_msg);
    let wire = postcard::to_stdvec(&oversized).unwrap();
    assert!(postcard::from_bytes::<D18>(&wire).is_err());
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn serde_heap_box_and_rc() {
    use std::rc::Rc;

    use karat::typenum::{U76, U256};

    type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

    round_trip_parts(&BoxWide::parse("1.50").unwrap(), "1.50");
    round_trip_parts(&RcWide::parse("-12e3").unwrap(), "-12e3");
    assert_rejects_non_strings::<BoxWide>();
    assert_rejects_non_strings::<RcWide>();
  }

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  #[test]
  fn serde_heap_arc() {
    use std::sync::Arc;

    use karat::typenum::{U76, U256};

    type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
    round_trip_parts(&ArcWide::parse("0.00").unwrap(), "0.00");
    assert_rejects_non_strings::<ArcWide>();
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  #[test]
  fn serde_heap_triomphe_arc() {
    use karat::typenum::{U76, U256};
    use triomphe::Arc as TriompheArc;

    type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
    round_trip_parts(&TriWide::parse("1.50").unwrap(), "1.50");
    assert_rejects_non_strings::<TriWide>();
  }
}

#[cfg(feature = "num-traits")]
mod num_traits_tests {
  use ::num_traits::{CheckedAdd, CheckedMul, CheckedNeg, CheckedRem, CheckedSub, ConstOne, One};
  use karat::{
    DynamicDecimal, Int, Uint,
    aliases::{D18, D28, D38, D307},
    traits::VariableScale,
    typenum::{U2, U18, U28, U96, U308},
    u1024,
  };
  use num_bigint::BigInt;

  fn parts_to_bigint<T: VariableScale>(value: &T) -> (BigInt, i32) {
    let len = value.magnitude_len();
    let mut words = vec![0_u64; len];
    let copied = value.copy_magnitude_to(&mut words).unwrap();
    assert_eq!(copied, len);
    let mut mag = BigInt::from(0_u32);
    for &w in words.iter().rev() {
      mag = (mag << 64_usize) | BigInt::from(w);
    }
    let coeff = if value.is_negative() { -mag } else { mag };
    (coeff, value.scale())
  }

  const fn const_unit<T: ConstOne>() -> T {
    T::ONE
  }

  fn check_generic_checked<T>(a: &T, b: &T, zero: &T)
  where
    T: VariableScale + One + CheckedAdd + CheckedSub + CheckedMul + CheckedRem,
  {
    let one = <T as One>::one();
    assert_eq!(parts_to_bigint(&one), (BigInt::from(1), 0));
    assert!(One::is_one(&one));
    assert!(!One::is_one(zero));
    for (text, expected) in [
      ("1.0", true),
      ("1.1", false),
      ("0.1", false),
      ("1e1", false),
    ] {
      assert_eq!(One::is_one(&T::parse(text).unwrap()), expected, "{text}");
    }

    let (ca, sa) = parts_to_bigint(a);
    let (cb, sb) = parts_to_bigint(b);
    let max_s = sa.max(sb);
    let ea = &ca * BigInt::from(10_u32).pow((max_s - sa) as u32);
    let eb = &cb * BigInt::from(10_u32).pow((max_s - sb) as u32);

    let sum = CheckedAdd::checked_add(a, b).unwrap();
    assert_eq!(parts_to_bigint(&sum), (&ea + &eb, max_s));

    let diff = CheckedSub::checked_sub(a, b).unwrap();
    assert_eq!(parts_to_bigint(&diff), (&ea - &eb, max_s));

    let prod = CheckedMul::checked_mul(a, b).unwrap();
    assert_eq!(parts_to_bigint(&prod), (&ca * &cb, sa + sb));

    let rem = CheckedRem::checked_rem(a, b).unwrap();
    assert_eq!(parts_to_bigint(&rem), (&ea % &eb, max_s));

    assert_eq!(CheckedRem::checked_rem(a, zero), None);
  }

  fn check_generic_signed_neg<T>(value: &T)
  where
    T: VariableScale + CheckedNeg,
  {
    let (c, s) = parts_to_bigint(value);
    let neg = CheckedNeg::checked_neg(value).unwrap();
    assert_eq!(parts_to_bigint(&neg), (-c, s));
  }

  #[test]
  fn num_traits_inline_native_and_array_rows() {
    type D2 = DynamicDecimal<U2, i8>;
    type U18Dec = DynamicDecimal<U18, u64>;
    type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
    type CompactU28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
    type MaxU308 = DynamicDecimal<U308, u1024>;

    // ConstOne in const context for native and array rows.
    const C_D18: D18 = const_unit::<D18>();
    const C_U18: U18Dec = const_unit::<U18Dec>();
    const C_COMPACT: Compact28 = const_unit::<Compact28>();
    const C_COMPACT_U: CompactU28 = const_unit::<CompactU28>();
    const C_D307: D307 = const_unit::<D307>();
    assert_eq!(C_D18.into_parts(), (1, 0));
    assert_eq!(C_U18.into_parts(), (1, 0));
    assert_eq!(parts_to_bigint(&C_COMPACT), (BigInt::from(1), 0));
    assert_eq!(parts_to_bigint(&C_COMPACT_U), (BigInt::from(1), 0));
    assert_eq!(parts_to_bigint(&C_D307), (BigInt::from(1), 0));

    // One::is_one compares numerically across scales.
    assert!(One::is_one(&D18::from_parts(1, 0).unwrap()));
    assert!(One::is_one(&D18::from_parts(100, 2).unwrap()));
    assert!(!One::is_one(&D18::from_parts(101, 2).unwrap()));
    assert!(!One::is_one(&D18::from_parts(-1, 0).unwrap()));

    // Generic qualified calls across signed/unsigned native and array rows.
    let a18 = D18::from_parts(750, 2).unwrap();
    let b18 = D18::from_parts(20, 1).unwrap();
    let z18 = D18::from_parts(0, 5).unwrap();
    check_generic_checked(&a18, &b18, &z18);
    check_generic_signed_neg(&a18);
    check_generic_signed_neg(&z18);

    let au = U18Dec::from_parts(750, 2).unwrap();
    let bu = U18Dec::from_parts(20, 1).unwrap();
    let zu = U18Dec::from_parts(0, 3).unwrap();
    check_generic_checked(&au, &bu, &zu);

    let ad28 = D28::parse("123456.78").unwrap();
    let bd28 = D28::parse("12.5").unwrap();
    check_generic_checked(&ad28, &bd28, &D28::ZERO);
    check_generic_signed_neg(&ad28);

    let ac = Compact28::parse("9876.54").unwrap();
    let bc = Compact28::parse("25.0").unwrap();
    check_generic_checked(&ac, &bc, &Compact28::ZERO);
    check_generic_signed_neg(&ac);

    let a38 = D38::parse("-7.50").unwrap();
    let b38 = D38::parse("2.0").unwrap();
    check_generic_checked(&a38, &b38, &D38::ZERO);
    check_generic_signed_neg(&a38);

    let a308 = MaxU308::parse("100.50").unwrap();
    let b308 = MaxU308::parse("25.0").unwrap();
    check_generic_checked(&a308, &b308, &MaxU308::ZERO);

    // Explicit failure checks: capacity overflow, unsigned negative diff, scale overflow on mul,
    // and zero-divisor remainder.
    let ninety = D2::from_parts(90, 0).unwrap();
    let twenty = D2::from_parts(20, 0).unwrap();
    assert_eq!(CheckedAdd::checked_add(&ninety, &twenty), None);
    assert_eq!(CheckedMul::checked_mul(&ninety, &twenty), None);

    let one_neg3 = D2::from_parts(1, -3).unwrap();
    assert_eq!(CheckedAdd::checked_add(&one_neg3, &D2::ZERO), None);

    assert_eq!(CheckedSub::checked_sub(&bu, &au), None);

    let max_scale_zero = D18::from_parts(0, i32::MAX).unwrap();
    let scale_one = D18::from_parts(1, 1).unwrap();
    assert_eq!(CheckedMul::checked_mul(&max_scale_zero, &scale_one), None);

    let min_scale_val = D18::from_parts(1, i32::MIN).unwrap();
    let scale_neg_one = D18::from_parts(1, -1).unwrap();
    assert_eq!(
      CheckedMul::checked_mul(&min_scale_val, &scale_neg_one),
      None
    );

    assert_eq!(CheckedRem::checked_rem(&a18, &D18::ZERO), None);
    assert_eq!(CheckedRem::checked_rem(&a18, &z18), None);
    assert_eq!(CheckedRem::checked_rem(&au, &zu), None);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn num_traits_heap_box_and_rc() {
    use std::rc::Rc;

    use karat::typenum::{U76, U256};

    type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

    let ab = BoxWide::parse("750.25").unwrap();
    let bb = BoxWide::parse("12.5").unwrap();
    check_generic_checked(&ab, &bb, &BoxWide::zero());
    check_generic_signed_neg(&ab);

    let ar = RcWide::parse("-750.25").unwrap();
    let br = RcWide::parse("12.5").unwrap();
    check_generic_checked(&ar, &br, &RcWide::zero());
    check_generic_signed_neg(&ar);
  }

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  #[test]
  fn num_traits_heap_arc() {
    use std::sync::Arc;

    use karat::typenum::{U76, U256};

    type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
    let a = ArcWide::parse("123.45").unwrap();
    let b = ArcWide::parse("10.0").unwrap();
    check_generic_checked(&a, &b, &ArcWide::zero());
    check_generic_signed_neg(&a);
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  #[test]
  fn num_traits_heap_triomphe_arc() {
    use karat::typenum::{U76, U256};
    use triomphe::Arc as TriompheArc;

    type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
    let a = TriWide::parse("123.45").unwrap();
    let b = TriWide::parse("10.0").unwrap();
    check_generic_checked(&a, &b, &TriWide::zero());
    check_generic_signed_neg(&a);
  }
}
