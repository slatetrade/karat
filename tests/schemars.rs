//! Integration tests for the `schemars` (`1`, `no_std` + `alloc`, `target_has_atomic = "ptr"`)
//! feature.
#![cfg(all(feature = "schemars", target_has_atomic = "ptr"))]

use ::schemars::{
  JsonSchema, Schema, SchemaGenerator,
  generate::{Contract, SchemaSettings},
  schema_for,
};
use karat::{
  B160, B256, Decimal, FixedBits, FixedBytes, FixedHash, H1, H160, H256, HalfEven, Int, NonZeroI1,
  NonZeroI7, NonZeroI65, NonZeroI129, NonZeroI256, NonZeroInt, NonZeroU1, NonZeroU7, NonZeroU65,
  NonZeroU129, NonZeroU256, NonZeroUint, Rounded, RoundingMode, Saturating, Scaled, Uint, Wrapping,
  b0, b1, b160, b256, i0, i1, i7, i65, i100, i129, i256, i4096,
  typenum::{U0, U1, U4, U6, U8, U10, U12, U16, U18, U60, U64, U128, U160, U308, U4096},
  u0, u1, u7, u65, u100, u129, u256, u320, u1024, u4096,
};
use serde_json::json;

fn raw_schema<T: JsonSchema>() -> Schema {
  let mut generator = SchemaGenerator::default();
  T::json_schema(&mut generator)
}

#[test]
fn decimal_schemas() {
  type SignedPrice = Decimal<U10, U8>;
  type UnsignedPrice = Decimal<U10, U8, u64>;
  type FracOnlySigned = Decimal<U0, U4>;
  type FracOnlyUnsigned = Decimal<U0, U4, u16>;
  type IntOnlySigned = Decimal<U6, U0>;
  type IntOnlyUnsigned = Decimal<U6, U0, u32>;
  type WideUnsigned = Decimal<U60, U18, u320>;
  type MaxUnsigned = Decimal<U308, U0, u1024>;

  assert_eq!(SignedPrice::schema_name(), "Decimal_10_8");
  assert_eq!(SignedPrice::schema_id(), "karat::Decimal<10, 8, signed>");
  assert_eq!(
    raw_schema::<SignedPrice>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^-?[0-9]{1,10}(\.[0-9]{1,8})?$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 10,
        "fraction": 8,
        "digits": 18,
        "signed": true,
      },
    })
  );

  assert_eq!(UnsignedPrice::schema_name(), "UnsignedDecimal_10_8");
  assert_eq!(
    UnsignedPrice::schema_id(),
    "karat::Decimal<10, 8, unsigned>"
  );
  assert_eq!(
    raw_schema::<UnsignedPrice>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^[0-9]{1,10}(\.[0-9]{1,8})?$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 10,
        "fraction": 8,
        "digits": 18,
        "signed": false,
      },
    })
  );

  assert_eq!(
    raw_schema::<FracOnlySigned>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^-?0(\.[0-9]{1,4})?$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 0,
        "fraction": 4,
        "digits": 4,
        "signed": true,
      },
    })
  );

  assert_eq!(
    raw_schema::<FracOnlyUnsigned>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^0(\.[0-9]{1,4})?$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 0,
        "fraction": 4,
        "digits": 4,
        "signed": false,
      },
    })
  );

  assert_eq!(
    raw_schema::<IntOnlySigned>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^-?[0-9]{1,6}$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 6,
        "fraction": 0,
        "digits": 6,
        "signed": true,
      },
    })
  );

  assert_eq!(
    raw_schema::<IntOnlyUnsigned>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^[0-9]{1,6}$",
      "x-rust-type": "karat::Decimal",
      "x-karat-digits": {
        "integral": 6,
        "fraction": 0,
        "digits": 6,
        "signed": false,
      },
    })
  );

  assert_eq!(WideUnsigned::schema_name(), "UnsignedDecimal_60_18");
  assert_eq!(
    raw_schema::<WideUnsigned>().get("pattern"),
    Some(&json!(r"^[0-9]{1,60}(\.[0-9]{1,18})?$"))
  );
  assert_eq!(MaxUnsigned::schema_name(), "UnsignedDecimal_308_0");
  assert_eq!(
    raw_schema::<MaxUnsigned>().get("pattern"),
    Some(&json!(r"^[0-9]{1,308}$"))
  );
}

#[test]
fn scaled_schemas() {
  type SignedScaled = Scaled<Decimal<U10, U8>>;
  type UnsignedScaled = Scaled<Decimal<U10, U8, u64>>;
  type FracOnlyScaled = Scaled<Decimal<U0, U4>>;
  type FracOnlyUnsignedScaled = Scaled<Decimal<U0, U4, u16>>;
  type IntOnlyScaled = Scaled<Decimal<U10, U0>>;

  assert_eq!(SignedScaled::schema_name(), "ScaledDecimal_10_8");
  assert_eq!(SignedScaled::schema_id(), "karat::Scaled<10, 8, signed>");
  assert_eq!(
    raw_schema::<SignedScaled>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^-?[0-9]{1,10}(\.[0-9]+)?$",
      "x-rust-type": "karat::Scaled",
      "x-karat-digits": {
        "integral": 10,
        "fraction": 8,
        "digits": 18,
        "signed": true,
      },
    })
  );

  assert_eq!(UnsignedScaled::schema_name(), "UnsignedScaledDecimal_10_8");
  assert_eq!(
    UnsignedScaled::schema_id(),
    "karat::Scaled<10, 8, unsigned>"
  );
  assert_eq!(
    raw_schema::<UnsignedScaled>().as_value(),
    &json!({
      "type": "string",
      "pattern": r"^[0-9]{1,10}(\.[0-9]+)?$",
      "x-rust-type": "karat::Scaled",
      "x-karat-digits": {
        "integral": 10,
        "fraction": 8,
        "digits": 18,
        "signed": false,
      },
    })
  );

  assert_eq!(
    raw_schema::<FracOnlyScaled>().get("pattern"),
    Some(&json!(r"^-?0(\.[0-9]+)?$"))
  );
  assert_eq!(
    raw_schema::<FracOnlyUnsignedScaled>().get("pattern"),
    Some(&json!(r"^0(\.[0-9]+)?$"))
  );
  // Even when `F == 0`, `Scaled` can format trailing fractional zeros (e.g., `"42.000"`).
  assert_eq!(
    raw_schema::<IntOnlyScaled>().get("pattern"),
    Some(&json!(r"^-?[0-9]{1,10}(\.[0-9]+)?$"))
  );
}

#[test]
fn fixed_hex_schemas() {
  let zero_hex = json!({
    "type": "string",
    "pattern": "^0x$",
    "minLength": 2,
    "maxLength": 2,
  });
  assert_eq!(raw_schema::<b0>().as_value(), &zero_hex);
  assert_eq!(raw_schema::<FixedBytes<U0>>().as_value(), &zero_hex);
  assert_eq!(raw_schema::<FixedHash<U0>>().as_value(), &zero_hex);
  assert_eq!(b0::schema_name(), "FixedBits_0");
  assert_eq!(FixedBytes::<U0>::schema_name(), "FixedBytes_0");
  assert_eq!(FixedHash::<U0>::schema_name(), "FixedHash_0");

  let one_byte_hex = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]{2}$",
    "minLength": 4,
    "maxLength": 4,
  });
  assert_eq!(raw_schema::<b1>().as_value(), &one_byte_hex);
  assert_eq!(raw_schema::<FixedBytes<U1>>().as_value(), &one_byte_hex);
  assert_eq!(raw_schema::<H1>().as_value(), &one_byte_hex);

  let twelve_bit_hex = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]{4}$",
    "minLength": 6,
    "maxLength": 6,
  });
  assert_eq!(raw_schema::<FixedBits<U12>>().as_value(), &twelve_bit_hex);
  assert_eq!(raw_schema::<FixedBytes<U12>>().as_value(), &twelve_bit_hex);
  assert_eq!(raw_schema::<FixedHash<U12>>().as_value(), &twelve_bit_hex);

  let hex_160 = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]{40}$",
    "minLength": 42,
    "maxLength": 42,
  });
  assert_eq!(raw_schema::<b160>().as_value(), &hex_160);
  assert_eq!(raw_schema::<B160>().as_value(), &hex_160);
  assert_eq!(raw_schema::<H160>().as_value(), &hex_160);

  let hex_256 = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]{64}$",
    "minLength": 66,
    "maxLength": 66,
  });
  assert_eq!(raw_schema::<b256>().as_value(), &hex_256);
  assert_eq!(raw_schema::<B256>().as_value(), &hex_256);
  assert_eq!(raw_schema::<H256>().as_value(), &hex_256);

  assert_eq!(
    raw_schema::<FixedBytes<U4096>>().as_value(),
    &json!({
      "type": "string",
      "pattern": "^0x[0-9a-fA-F]{1024}$",
      "minLength": 1026,
      "maxLength": 1026,
    })
  );
}

#[test]
fn integer_and_nonzero_schemas() {
  // Unsigned integers.
  assert_eq!(
    raw_schema::<u0>().as_value(),
    &json!({"type": "integer", "minimum": 0, "maximum": 0})
  );
  assert_eq!(
    raw_schema::<u1>().as_value(),
    &json!({"type": "integer", "minimum": 0, "maximum": 1})
  );
  assert_eq!(
    raw_schema::<u7>().as_value(),
    &json!({"type": "integer", "minimum": 0, "maximum": 127})
  );
  assert_eq!(
    raw_schema::<Uint<U64>>().as_value(),
    &json!({"type": "integer", "minimum": 0, "maximum": u64::MAX})
  );
  assert_eq!(
    raw_schema::<u65>().as_value(),
    &json!({"type": "integer", "format": "uint128", "minimum": 0})
  );
  assert_eq!(
    raw_schema::<u100>().as_value(),
    &json!({"type": "integer", "format": "uint128", "minimum": 0})
  );
  assert_eq!(
    raw_schema::<Uint<U128>>().as_value(),
    &json!({"type": "integer", "format": "uint128", "minimum": 0})
  );
  assert_eq!(
    raw_schema::<u129>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]+$"})
  );
  assert_eq!(
    raw_schema::<u256>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]+$"})
  );
  assert_eq!(
    raw_schema::<u4096>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]+$"})
  );

  // Signed integers.
  assert_eq!(
    raw_schema::<i0>().as_value(),
    &json!({"type": "integer", "minimum": 0, "maximum": 0})
  );
  assert_eq!(
    raw_schema::<i1>().as_value(),
    &json!({"type": "integer", "minimum": -1, "maximum": 0})
  );
  assert_eq!(
    raw_schema::<i7>().as_value(),
    &json!({"type": "integer", "minimum": -64, "maximum": 63})
  );
  assert_eq!(
    raw_schema::<Int<U64>>().as_value(),
    &json!({"type": "integer", "minimum": i64::MIN, "maximum": i64::MAX})
  );
  assert_eq!(
    raw_schema::<i65>().as_value(),
    &json!({"type": "integer", "format": "int128"})
  );
  assert_eq!(
    raw_schema::<i100>().as_value(),
    &json!({"type": "integer", "format": "int128"})
  );
  assert_eq!(
    raw_schema::<Int<U128>>().as_value(),
    &json!({"type": "integer", "format": "int128"})
  );
  assert_eq!(
    raw_schema::<i129>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]+$"})
  );
  assert_eq!(
    raw_schema::<i256>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]+$"})
  );
  assert_eq!(
    raw_schema::<i4096>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]+$"})
  );

  // Non-zero unsigned integers.
  assert_eq!(raw_schema::<NonZeroUint<U0>>().as_bool(), Some(false));
  assert_eq!(
    raw_schema::<NonZeroU1>().as_value(),
    &json!({"type": "integer", "minimum": 1, "maximum": 1})
  );
  assert_eq!(
    raw_schema::<NonZeroU7>().as_value(),
    &json!({"type": "integer", "minimum": 1, "maximum": 127})
  );
  assert_eq!(
    raw_schema::<NonZeroUint<U64>>().as_value(),
    &json!({"type": "integer", "minimum": 1, "maximum": u64::MAX})
  );
  assert_eq!(
    raw_schema::<NonZeroU65>().as_value(),
    &json!({"type": "integer", "format": "uint128", "minimum": 1})
  );
  assert_eq!(
    raw_schema::<NonZeroUint<U128>>().as_value(),
    &json!({"type": "integer", "format": "uint128", "minimum": 1})
  );
  assert_eq!(
    raw_schema::<NonZeroU129>().as_value(),
    &json!({"type": "string", "pattern": "^[1-9][0-9]*$"})
  );
  assert_eq!(
    raw_schema::<NonZeroU256>().as_value(),
    &json!({"type": "string", "pattern": "^[1-9][0-9]*$"})
  );

  // Non-zero signed integers.
  assert_eq!(raw_schema::<NonZeroInt<U0>>().as_bool(), Some(false));
  assert_eq!(
    raw_schema::<NonZeroI1>().as_value(),
    &json!({"type": "integer", "minimum": -1, "maximum": -1})
  );
  assert_eq!(
    raw_schema::<NonZeroI7>().as_value(),
    &json!({
      "type": "integer",
      "minimum": -64,
      "maximum": 63,
      "not": { "const": 0 },
    })
  );
  assert_eq!(
    raw_schema::<NonZeroInt<U64>>().as_value(),
    &json!({
      "type": "integer",
      "minimum": i64::MIN,
      "maximum": i64::MAX,
      "not": { "const": 0 },
    })
  );
  assert_eq!(
    raw_schema::<NonZeroI65>().as_value(),
    &json!({
      "type": "integer",
      "format": "int128",
      "not": { "const": 0 },
    })
  );
  assert_eq!(
    raw_schema::<NonZeroInt<U128>>().as_value(),
    &json!({
      "type": "integer",
      "format": "int128",
      "not": { "const": 0 },
    })
  );
  assert_eq!(
    raw_schema::<NonZeroI129>().as_value(),
    &json!({"type": "string", "pattern": "^-?[1-9][0-9]*$"})
  );
  assert_eq!(
    raw_schema::<NonZeroI256>().as_value(),
    &json!({"type": "string", "pattern": "^-?[1-9][0-9]*$"})
  );
}

#[test]
fn wrappers_and_rounding_mode_schemas() {
  type Price = Decimal<U10, U8>;
  type RPrice = Rounded<Price, HalfEven>;

  assert_eq!(RPrice::inline_schema(), Price::inline_schema());
  assert_eq!(RPrice::schema_name(), Price::schema_name());
  assert_eq!(RPrice::schema_id(), Price::schema_id());
  assert_eq!(raw_schema::<RPrice>(), raw_schema::<Price>());

  assert_eq!(Wrapping::<u256>::inline_schema(), u256::inline_schema());
  assert_eq!(Wrapping::<u256>::schema_name(), u256::schema_name());
  assert_eq!(Wrapping::<u256>::schema_id(), u256::schema_id());
  assert_eq!(raw_schema::<Wrapping<u256>>(), raw_schema::<u256>());

  assert_eq!(Saturating::<i7>::inline_schema(), i7::inline_schema());
  assert_eq!(Saturating::<i7>::schema_name(), i7::schema_name());
  assert_eq!(Saturating::<i7>::schema_id(), i7::schema_id());
  assert_eq!(raw_schema::<Saturating<i7>>(), raw_schema::<i7>());

  assert_eq!(RoundingMode::schema_name(), "RoundingMode");
  assert_eq!(RoundingMode::schema_id(), "karat::RoundingMode");
  assert_eq!(
    raw_schema::<RoundingMode>().as_value(),
    &json!({
      "type": "string",
      "enum": [
        "up",
        "down",
        "ceiling",
        "floor",
        "halfup",
        "halfdown",
        "halfeven",
        "up05",
      ],
    })
  );

  // `schema_for!` root schema includes title and `$schema`.
  let root = schema_for!(RoundingMode);
  assert_eq!(root.get("title"), Some(&json!("RoundingMode")));
  assert!(root.get("$schema").is_some());
}

#[test]
fn contract_invariance_and_defs_collision_freedom() {
  // Serialize and Deserialize contracts must emit identical schemas for all karat types.
  fn check_contract_invariant<T: JsonSchema>() {
    let mut ser_gen = SchemaSettings::default().for_serialize().into_generator();
    let mut de_gen = SchemaSettings::default().for_deserialize().into_generator();
    assert_eq!(ser_gen.settings().contract, Contract::Serialize);
    assert_eq!(de_gen.settings().contract, Contract::Deserialize);
    assert_eq!(T::json_schema(&mut ser_gen), T::json_schema(&mut de_gen));
  }

  check_contract_invariant::<Decimal<U10, U8>>();
  check_contract_invariant::<Decimal<U10, U8, u64>>();
  check_contract_invariant::<Scaled<Decimal<U10, U8>>>();
  check_contract_invariant::<Rounded<Decimal<U10, U8>, HalfEven>>();
  check_contract_invariant::<FixedBits<U160>>();
  check_contract_invariant::<FixedBytes<U160>>();
  check_contract_invariant::<FixedHash<U160>>();
  check_contract_invariant::<u7>();
  check_contract_invariant::<i7>();
  check_contract_invariant::<u100>();
  check_contract_invariant::<i100>();
  check_contract_invariant::<u256>();
  check_contract_invariant::<i256>();
  check_contract_invariant::<NonZeroU7>();
  check_contract_invariant::<NonZeroI7>();
  check_contract_invariant::<NonZeroUint<U0>>();
  check_contract_invariant::<NonZeroInt<U0>>();
  check_contract_invariant::<RoundingMode>();

  // All distinct types enter `$defs` under distinct keys with zero numeric-suffix collisions;
  // equivalent representations (different storages or transparent wrappers) deduplicate cleanly.
  let mut generator = SchemaGenerator::default();
  let ref_signed_dec = generator.subschema_for::<Decimal<U10, U8>>();
  let ref_wide_signed_dec = generator.subschema_for::<Decimal<U10, U8, i128>>();
  let ref_rounded_dec = generator.subschema_for::<Rounded<Decimal<U10, U8>, HalfEven>>();
  let ref_unsigned_dec = generator.subschema_for::<Decimal<U10, U8, u64>>();
  let ref_signed_scaled = generator.subschema_for::<Scaled<Decimal<U10, U8>>>();
  let ref_unsigned_scaled = generator.subschema_for::<Scaled<Decimal<U10, U8, u64>>>();
  let ref_fb160 = generator.subschema_for::<FixedBits<U160>>();
  let ref_fby160 = generator.subschema_for::<FixedBytes<U160>>();
  let ref_fh160 = generator.subschema_for::<FixedHash<U160>>();
  let ref_fby12 = generator.subschema_for::<FixedBytes<U12>>();
  let ref_fby16 = generator.subschema_for::<FixedBytes<U16>>();
  let ref_u7 = generator.subschema_for::<u7>();
  let ref_wrap_u7 = generator.subschema_for::<Wrapping<u7>>();
  let ref_i7 = generator.subschema_for::<i7>();
  let ref_nzu7 = generator.subschema_for::<NonZeroU7>();
  let ref_nzi7 = generator.subschema_for::<NonZeroI7>();
  let ref_mode = generator.subschema_for::<RoundingMode>();

  assert_eq!(
    ref_signed_dec.as_value(),
    &json!({"$ref": "#/$defs/Decimal_10_8"})
  );
  assert_eq!(ref_wide_signed_dec, ref_signed_dec);
  assert_eq!(ref_rounded_dec, ref_signed_dec);
  assert_eq!(
    ref_unsigned_dec.as_value(),
    &json!({"$ref": "#/$defs/UnsignedDecimal_10_8"})
  );
  assert_eq!(
    ref_signed_scaled.as_value(),
    &json!({"$ref": "#/$defs/ScaledDecimal_10_8"})
  );
  assert_eq!(
    ref_unsigned_scaled.as_value(),
    &json!({"$ref": "#/$defs/UnsignedScaledDecimal_10_8"})
  );
  assert_eq!(
    ref_fb160.as_value(),
    &json!({"$ref": "#/$defs/FixedBits_160"})
  );
  assert_eq!(
    ref_fby160.as_value(),
    &json!({"$ref": "#/$defs/FixedBytes_160"})
  );
  assert_eq!(
    ref_fh160.as_value(),
    &json!({"$ref": "#/$defs/FixedHash_160"})
  );
  assert_eq!(
    ref_fby12.as_value(),
    &json!({"$ref": "#/$defs/FixedBytes_12"})
  );
  assert_eq!(
    ref_fby16.as_value(),
    &json!({"$ref": "#/$defs/FixedBytes_16"})
  );
  assert_eq!(ref_u7.as_value(), &json!({"$ref": "#/$defs/Uint_7"}));
  assert_eq!(ref_wrap_u7, ref_u7);
  assert_eq!(ref_i7.as_value(), &json!({"$ref": "#/$defs/Int_7"}));
  assert_eq!(
    ref_nzu7.as_value(),
    &json!({"$ref": "#/$defs/NonZeroUint_7"})
  );
  assert_eq!(
    ref_nzi7.as_value(),
    &json!({"$ref": "#/$defs/NonZeroInt_7"})
  );
  assert_eq!(
    ref_mode.as_value(),
    &json!({"$ref": "#/$defs/RoundingMode"})
  );
  assert_eq!(generator.definitions().len(), 14);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_schemars() {
  use std::{rc::Rc, sync::Arc};

  use karat::typenum::{U256, U320};

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;
  type ArcNzU256 = NonZeroUint<U256, Arc<[u64; 4]>>;
  type BoxNzI256 = NonZeroInt<U256, Box<[u64; 4]>>;
  type RcFb256 = FixedBits<U256, Rc<[u64; 4]>>;
  type ArcFby160 = FixedBytes<U160, Arc<[u8; 20]>>;
  type BoxFh256 = FixedHash<U256, Box<[u64; 4]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type ArcScaled = Scaled<Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>>;

  assert_eq!(BoxU256::schema_id(), u256::schema_id());
  assert_eq!(raw_schema::<BoxU256>(), raw_schema::<u256>());
  assert_eq!(RcI256::schema_id(), i256::schema_id());
  assert_eq!(raw_schema::<RcI256>(), raw_schema::<i256>());
  assert_eq!(ArcNzU256::schema_id(), NonZeroU256::schema_id());
  assert_eq!(raw_schema::<ArcNzU256>(), raw_schema::<NonZeroU256>());
  assert_eq!(BoxNzI256::schema_id(), NonZeroI256::schema_id());
  assert_eq!(raw_schema::<BoxNzI256>(), raw_schema::<NonZeroI256>());
  assert_eq!(RcFb256::schema_id(), b256::schema_id());
  assert_eq!(raw_schema::<RcFb256>(), raw_schema::<b256>());
  assert_eq!(ArcFby160::schema_id(), B160::schema_id());
  assert_eq!(raw_schema::<ArcFby160>(), raw_schema::<B160>());
  assert_eq!(BoxFh256::schema_id(), H256::schema_id());
  assert_eq!(raw_schema::<BoxFh256>(), raw_schema::<H256>());
  assert_eq!(BoxDec::schema_id(), Decimal::<U60, U18, u320>::schema_id());
  assert_eq!(
    raw_schema::<BoxDec>(),
    raw_schema::<Decimal<U60, U18, u320>>()
  );
  assert_eq!(
    ArcScaled::schema_id(),
    Scaled::<Decimal<U60, U18, u320>>::schema_id()
  );
  assert_eq!(
    raw_schema::<ArcScaled>(),
    raw_schema::<Scaled<Decimal<U60, U18, u320>>>()
  );
}

#[cfg(feature = "triomphe")]
#[test]
fn triomphe_storages_schemars() {
  use karat::typenum::{U256, U320};
  type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
  type TriFh160 = FixedHash<U160, triomphe::Arc<[u8; 20]>>;
  type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;

  assert_eq!(TriU256::schema_id(), u256::schema_id());
  assert_eq!(raw_schema::<TriU256>(), raw_schema::<u256>());
  assert_eq!(TriFh160::schema_id(), H160::schema_id());
  assert_eq!(raw_schema::<TriFh160>(), raw_schema::<H160>());
  assert_eq!(TriDec::schema_id(), Decimal::<U60, U18, u320>::schema_id());
  assert_eq!(
    raw_schema::<TriDec>(),
    raw_schema::<Decimal<U60, U18, u320>>()
  );
}

/// Pure-Rust verifier checking that a JSON string produced by `serde_json::to_string` satisfies
/// every constraint emitted by karat's `JsonSchema` implementations (including 128-bit integers).
#[cfg(feature = "serde")]
fn assert_matches_schema_json(json_text: &str, schema: &Schema) {
  use serde_json::Value;

  let obj = schema.as_object().expect("expected object schema");
  let expected_type = obj
    .get("type")
    .and_then(Value::as_str)
    .expect("schema type");
  match expected_type {
    "integer" => {
      // Must be an unquoted canonical JSON integer literal.
      let digits = json_text.strip_prefix('-').unwrap_or(json_text);
      let negative = json_text.starts_with('-');
      assert!(
        !digits.is_empty()
          && digits.bytes().all(|b| b.is_ascii_digit())
          && (digits == "0" || !digits.starts_with('0')),
        "expected JSON integer literal, got {json_text:?}"
      );
      if let Some(min) = obj.get("minimum") {
        match (min.as_i64(), min.as_u64()) {
          (Some(m), _) => {
            if let Ok(v) = json_text.parse::<i128>() {
              assert!(v >= i128::from(m), "{v} < minimum {m}");
            } else {
              assert!(!negative, "{json_text} < minimum {m}");
            }
          }
          (None, Some(m)) => {
            assert!(!negative, "{json_text} < unsigned minimum {m}");
            let v = json_text.parse::<u128>().expect("u128 integer");
            assert!(v >= u128::from(m), "{v} < minimum {m}");
          }
          (None, None) => {}
        }
      }
      if let Some(max) = obj.get("maximum") {
        match (max.as_i64(), max.as_u64()) {
          (Some(m), _) => {
            let v = json_text.parse::<i128>().expect("i128 integer");
            assert!(v <= i128::from(m), "{v} > maximum {m}");
          }
          (None, Some(m)) if !negative => {
            let v = json_text.parse::<u128>().expect("u128 integer");
            assert!(v <= u128::from(m), "{v} > maximum {m}");
          }
          _ => {}
        }
      }
      if let Some(forbidden) = obj
        .get("not")
        .and_then(Value::as_object)
        .and_then(|o| o.get("const"))
      {
        assert_ne!(
          json_text,
          forbidden.to_string(),
          "value matched forbidden const {forbidden}"
        );
      }
    }
    "string" => {
      let text: String = serde_json::from_str(json_text).expect("expected JSON string");
      if let Some(min_len) = obj.get("minLength").and_then(Value::as_u64) {
        assert!(
          text.len() as u64 >= min_len,
          "{text:?} shorter than {min_len}"
        );
      }
      if let Some(max_len) = obj.get("maxLength").and_then(Value::as_u64) {
        assert!(
          text.len() as u64 <= max_len,
          "{text:?} longer than {max_len}"
        );
      }
      if let Some(variants) = obj.get("enum").and_then(Value::as_array) {
        assert!(
          variants.iter().any(|v| v.as_str() == Some(text.as_str())),
          "{text:?} not in enum {variants:?}"
        );
      }
      if let Some(pattern) = obj.get("pattern").and_then(Value::as_str) {
        assert!(
          matches_karat_pattern(pattern, &text),
          "serialized {text:?} did not match pattern {pattern:?}"
        );
      }
    }
    other => panic!("unexpected schema type {other:?}"),
  }
}

/// Exact matcher for the closed set of regexes emitted by karat's `schemars` module.
#[cfg(feature = "serde")]
fn matches_karat_pattern(pattern: &str, text: &str) -> bool {
  if pattern == "^0x$" {
    return text == "0x";
  }
  if let Some(rest) = pattern
    .strip_prefix("^0x[0-9a-fA-F]{")
    .and_then(|s| s.strip_suffix("}$"))
  {
    let digits: usize = rest.parse().unwrap();
    let Some(hex) = text.strip_prefix("0x") else {
      return false;
    };
    return hex.len() == digits && hex.bytes().all(|b| b.is_ascii_hexdigit());
  }
  if pattern == "^[0-9]+$" {
    return !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
  }
  if pattern == "^-?[0-9]+$" {
    let body = text.strip_prefix('-').unwrap_or(text);
    return !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit());
  }
  if pattern == "^[1-9][0-9]*$" {
    let bytes = text.as_bytes();
    return !bytes.is_empty()
      && matches!(bytes[0], b'1'..=b'9')
      && bytes[1..].iter().all(u8::is_ascii_digit);
  }
  if pattern == "^-?[1-9][0-9]*$" {
    let body = text.strip_prefix('-').unwrap_or(text);
    let bytes = body.as_bytes();
    return !bytes.is_empty()
      && matches!(bytes[0], b'1'..=b'9')
      && bytes[1..].iter().all(u8::is_ascii_digit);
  }

  // Decimal and Scaled decimal patterns.
  let body = if pattern.starts_with("^-?") {
    text.strip_prefix('-').unwrap_or(text)
  } else if pattern.starts_with('^') {
    text
  } else {
    panic!("unrecognized pattern {pattern:?}");
  };
  let pat_body = pattern
    .strip_prefix("^-?")
    .or_else(|| pattern.strip_prefix('^'))
    .unwrap()
    .strip_suffix('$')
    .unwrap();

  let (int_part, frac_part) = match body.split_once('.') {
    Some((i, f)) => (i, Some(f)),
    None => (body, None),
  };

  let (int_pat, frac_pat) = match pat_body.split_once(r"(\.") {
    Some((i, f)) => (i, Some(f.strip_suffix(")?").unwrap())),
    None => (pat_body, None),
  };

  let int_ok = if int_pat == "0" {
    int_part == "0"
  } else if let Some(max_i) = int_pat
    .strip_prefix("[0-9]{1,")
    .and_then(|s| s.strip_suffix('}'))
  {
    let max_i: usize = max_i.parse().unwrap();
    !int_part.is_empty() && int_part.len() <= max_i && int_part.bytes().all(|b| b.is_ascii_digit())
  } else {
    panic!("unrecognized integral pattern {int_pat:?}");
  };

  let frac_ok = match (frac_pat, frac_part) {
    (None, None) => true,
    (None, Some(_)) => false,
    (Some(_), None) => true,
    (Some("[0-9]+"), Some(f)) => !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()),
    (Some(fp), Some(f)) => {
      let max_f: usize = fp
        .strip_prefix("[0-9]{1,")
        .and_then(|s| s.strip_suffix('}'))
        .unwrap()
        .parse()
        .unwrap();
      !f.is_empty() && f.len() <= max_f && f.bytes().all(|b| b.is_ascii_digit())
    }
  };

  int_ok && frac_ok
}

#[cfg(feature = "serde")]
#[test]
fn serde_json_alignment() {
  use karat::{dec, h};

  fn check<T: ::serde_full::Serialize + JsonSchema>(value: &T) {
    let json_text = serde_json::to_string(value).expect("serde_json serialize");
    let schema = raw_schema::<T>();
    assert_matches_schema_json(&json_text, &schema);
  }

  // `Decimal` across `I == 0`, `F == 0`, general, signed, unsigned, wide.
  check(&Decimal::<U10, U8>::ZERO);
  check(&dec!(-64250.5 as Decimal<U10, U8>));
  check(&Decimal::<U10, U8>::MIN);
  check(&Decimal::<U10, U8>::MAX);
  check(&Decimal::<U10, U8, u64>::ZERO);
  check(&Decimal::<U10, U8, u64>::MAX);
  check(&Decimal::<U0, U4>::ZERO);
  check(&dec!(-0.0001 as Decimal<U0, U4>));
  check(&dec!(0.9999 as Decimal<U0, U4, u16>));
  check(&Decimal::<U6, U0>::ZERO);
  check(&dec!(-999999 as Decimal<U6, U0>));
  check(&Decimal::<U6, U0, u32>::MAX);
  check(&Decimal::<U60, U18, u320>::MAX);
  check(&Decimal::<U308, U0, u1024>::MAX);

  // `Scaled` including `scale > F` and `F == 0` with fractional trailing zeros.
  check(&Scaled::new(dec!(-64250.5 as Decimal<U10, U8>), 0));
  check(&Scaled::new(dec!(-64250.5 as Decimal<U10, U8>), 16));
  check(&Scaled::new(dec!(0.5 as Decimal<U10, U8, u64>), 12));
  check(&Scaled::new(dec!(-0.12 as Decimal<U0, U4>), 8));
  check(&Scaled::new(Decimal::<U0, U4, u16>::ZERO, 6));
  check(&Scaled::new(dec!(42 as Decimal<U10, U0>), 0));
  check(&Scaled::new(dec!(42 as Decimal<U10, U0>), 5));

  // `FixedBits`, `FixedBytes`, `FixedHash`.
  check(&b0::ZERO);
  check(&FixedBytes::<U0>::ZERO);
  check(&FixedHash::<U0>::ZERO);
  check(&b1::from_uint(u1::ONE));
  check(&FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap());
  check(&H1::from_fixed_bytes(
    FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap(),
  ));
  check(&FixedBits::<U12>::from_uint(Uint::<U12>::MAX));
  check(&"0x0abc".parse::<FixedBytes<U12>>().unwrap());
  check(&"0x0abc".parse::<FixedHash<U12>>().unwrap());
  check(&b160::from_uint(Uint::<U160>::MAX));
  check(&B160::repeat_byte(0xab));
  check(&h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045" as H160));
  check(&H256::repeat_byte(0xff));

  // `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`.
  check(&u0::ZERO);
  check(&i0::ZERO);
  check(&u1::ZERO);
  check(&u1::ONE);
  check(&i1::MIN);
  check(&i1::ZERO);
  check(&u7::ZERO);
  check(&u7::MAX);
  check(&i7::MIN);
  check(&i7::MAX);
  check(&Uint::<U64>::ZERO);
  check(&Uint::<U64>::MAX);
  check(&Int::<U64>::MIN);
  check(&Int::<U64>::MAX);
  check(&u65::ZERO);
  check(&u65::MAX);
  check(&i65::MIN);
  check(&i65::MAX);
  check(&Uint::<U128>::MAX);
  check(&Int::<U128>::MIN);
  check(&u129::ZERO);
  check(&u129::MAX);
  check(&i129::MIN);
  check(&i129::MAX);
  check(&u256::ZERO);
  check(&u256::MAX);
  check(&i256::MIN);
  check(&i256::MAX);
  check(&NonZeroU1::MIN);
  check(&NonZeroI1::MIN);
  check(&NonZeroU7::MIN);
  check(&NonZeroU7::MAX);
  check(&NonZeroI7::MIN);
  check(&NonZeroI7::MAX);
  check(&NonZeroUint::<U64>::MAX);
  check(&NonZeroInt::<U64>::MIN);
  check(&NonZeroU65::MAX);
  check(&NonZeroI65::MIN);
  check(&NonZeroU256::MAX);
  check(&NonZeroI256::MIN);

  // Wrappers and `RoundingMode`.
  check(&Rounded::<Decimal<U10, U8>, HalfEven>::new(dec!(12.34)));
  check(&Wrapping(u256::MAX));
  check(&Saturating(i7::MIN));
  for mode in [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
    RoundingMode::Up05,
  ] {
    check(&mode);
  }
}
