//! Integration tests for the `schemars` (`1`, `no_std` + `alloc`, `target_has_atomic = "ptr"`)
//! feature.
#![cfg(all(feature = "schemars", target_has_atomic = "ptr"))]

use ::schemars::{
  JsonSchema, Schema, SchemaGenerator,
  generate::{Contract, SchemaSettings},
  schema_for,
};
use karat::{
  Atomic, B160, B256, Decimal, FixedBits, FixedBytes, FixedHash, H1, H160, H256, HalfEven, Int,
  NonZeroI1, NonZeroI7, NonZeroI65, NonZeroI129, NonZeroI256, NonZeroInt, NonZeroU1, NonZeroU7,
  NonZeroU65, NonZeroU129, NonZeroU256, NonZeroUint, Rounded, RoundingMode, Saturating, Scaled,
  Uint, Wrapping, b0, b1, b160, b256, i0, i1, i7, i48, i65, i100, i129, i256, i4096,
  traits::AtomicValue,
  typenum::{U0, U1, U4, U6, U8, U10, U12, U16, U18, U60, U64, U128, U160, U308, U4096},
  u0, u1, u7, u65, u100, u129, u256, u320, u1024, u4096,
};
use serde_json::json;

#[path = "schemars/dynamic.rs"]
mod dynamic;
#[path = "schemars/floats.rs"]
mod floats;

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
      "pattern": r"^-?[0-9]{1,10}(\.[0-9]{1,8}0*)?$",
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
      "pattern": r"^[0-9]{1,10}(\.[0-9]{1,8}0*)?$",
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
    Some(&json!(r"^-?0(\.[0-9]{1,4}0*)?$"))
  );
  assert_eq!(
    raw_schema::<FracOnlyUnsignedScaled>().get("pattern"),
    Some(&json!(r"^0(\.[0-9]{1,4}0*)?$"))
  );
  // Even when `F == 0`, `Scaled` can format trailing fractional zeros (e.g., `"42.000"`).
  assert_eq!(
    raw_schema::<IntOnlyScaled>().get("pattern"),
    Some(&json!(r"^-?[0-9]{1,10}(\.0+)?$"))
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

  // The unused bits of a partial width bound its first digits.
  let one_bit_hex = json!({
    "type": "string",
    "pattern": "^0x0[01][0-9a-fA-F]*$",
    "minLength": 4,
    "maxLength": 4,
  });
  assert_eq!(raw_schema::<b1>().as_value(), &one_bit_hex);
  assert_eq!(raw_schema::<FixedBytes<U1>>().as_value(), &one_bit_hex);
  assert_eq!(raw_schema::<H1>().as_value(), &one_bit_hex);

  let twelve_bit_hex = json!({
    "type": "string",
    "pattern": "^0x0[0-9a-fA-F]*$",
    "minLength": 6,
    "maxLength": 6,
  });
  assert_eq!(raw_schema::<FixedBits<U12>>().as_value(), &twelve_bit_hex);
  assert_eq!(raw_schema::<FixedBytes<U12>>().as_value(), &twelve_bit_hex);
  assert_eq!(raw_schema::<FixedHash<U12>>().as_value(), &twelve_bit_hex);

  let hex_160 = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]*$",
    "minLength": 42,
    "maxLength": 42,
  });
  assert_eq!(raw_schema::<b160>().as_value(), &hex_160);
  assert_eq!(raw_schema::<B160>().as_value(), &hex_160);
  assert_eq!(raw_schema::<H160>().as_value(), &hex_160);

  let hex_256 = json!({
    "type": "string",
    "pattern": "^0x[0-9a-fA-F]*$",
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
      "pattern": "^0x[0-9a-fA-F]*$",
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
  // Above 64 bits, the digits of the largest value: 20, 31 and 39 as a number, and 39, 78 and 1234
  // as a string, whose pattern counts up to 1000.
  for (schema, limit) in [
    (raw_schema::<u65>(), 1e20),
    (raw_schema::<u100>(), 1e31),
    (raw_schema::<Uint<U128>>(), 1e39),
  ] {
    assert_eq!(
      schema.as_value(),
      &json!({
        "type": "integer",
        "format": "uint128",
        "minimum": 0,
        "exclusiveMaximum": limit,
      })
    );
  }
  assert_eq!(
    raw_schema::<u129>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]{1,39}$", "maxLength": 39})
  );
  assert_eq!(
    raw_schema::<u256>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]{1,78}$", "maxLength": 78})
  );
  assert_eq!(
    raw_schema::<u4096>().as_value(),
    &json!({"type": "string", "pattern": "^[0-9]+$", "maxLength": 1234})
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
  for (schema, limit) in [
    (raw_schema::<i65>(), 1e20),
    (raw_schema::<i100>(), 1e30),
    (raw_schema::<Int<U128>>(), 1e39),
  ] {
    assert_eq!(
      schema.as_value(),
      &json!({
        "type": "integer",
        "format": "int128",
        "exclusiveMinimum": -limit,
        "exclusiveMaximum": limit,
      })
    );
  }
  assert_eq!(
    raw_schema::<i129>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]{1,39}$", "maxLength": 40})
  );
  assert_eq!(
    raw_schema::<i256>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]{1,77}$", "maxLength": 78})
  );
  assert_eq!(
    raw_schema::<i4096>().as_value(),
    &json!({"type": "string", "pattern": "^-?[0-9]+$", "maxLength": 1234})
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
  for (schema, limit) in [
    (raw_schema::<NonZeroU65>(), 1e20),
    (raw_schema::<NonZeroUint<U128>>(), 1e39),
  ] {
    assert_eq!(
      schema.as_value(),
      &json!({
        "type": "integer",
        "format": "uint128",
        "minimum": 1,
        "exclusiveMaximum": limit,
      })
    );
  }
  assert_eq!(
    raw_schema::<NonZeroU129>().as_value(),
    &json!({"type": "string", "pattern": "^[1-9][0-9]{0,38}$", "maxLength": 39})
  );
  assert_eq!(
    raw_schema::<NonZeroU256>().as_value(),
    &json!({"type": "string", "pattern": "^[1-9][0-9]{0,77}$", "maxLength": 78})
  );
  assert_eq!(
    raw_schema::<NonZeroUint<U4096>>().as_value(),
    &json!({"type": "string", "pattern": "^[1-9][0-9]*$", "maxLength": 1234})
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
  for (schema, limit) in [
    (raw_schema::<NonZeroI65>(), 1e20),
    (raw_schema::<NonZeroInt<U128>>(), 1e39),
  ] {
    assert_eq!(
      schema.as_value(),
      &json!({
        "type": "integer",
        "format": "int128",
        "exclusiveMinimum": -limit,
        "exclusiveMaximum": limit,
        "not": { "const": 0 },
      })
    );
  }
  assert_eq!(
    raw_schema::<NonZeroI129>().as_value(),
    &json!({"type": "string", "pattern": "^-?[1-9][0-9]{0,38}$", "maxLength": 40})
  );
  assert_eq!(
    raw_schema::<NonZeroI256>().as_value(),
    &json!({"type": "string", "pattern": "^-?[1-9][0-9]{0,76}$", "maxLength": 78})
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
fn an_atomic_has_the_schema_of_its_value() {
  fn check<T: AtomicValue + JsonSchema>() {
    assert_eq!(Atomic::<T>::inline_schema(), T::inline_schema());
    assert_eq!(Atomic::<T>::schema_name(), T::schema_name());
    assert_eq!(Atomic::<T>::schema_id(), T::schema_id());
    assert_eq!(raw_schema::<Atomic<T>>(), raw_schema::<T>());
  }
  check::<u7>();
  check::<i48>();
  check::<Decimal<U10, U8>>();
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

/// The schemas against the reader and the writer of `serde`.
#[cfg(feature = "serde")]
mod with_serde {
  use ::serde_full::{Serialize, de::DeserializeOwned};
  use karat::{
    dec, h,
    typenum::{U2, U3, U5, U7, U9, U11, U13, U14, U15},
  };
  use num_bigint::BigInt;
  use regex::Regex;
  use serde_json::{Map, Value};

  use super::*;

  /// A validator for the keywords that the schemas of karat use.
  struct Validator {
    schema: Map<String, Value>,
    pattern: Option<Regex>,
  }

  impl Validator {
    fn of<T: JsonSchema>() -> Self {
      const KEYWORDS: [&str; 13] = [
        "type",
        "format",
        "enum",
        "pattern",
        "minLength",
        "maxLength",
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "not",
        "x-rust-type",
        "x-karat-digits",
      ];

      let schema = raw_schema::<T>();
      let schema = schema.as_object().expect("an object").clone();
      for keyword in schema.keys() {
        assert!(KEYWORDS.contains(&keyword.as_str()), "keyword {keyword}");
      }
      let pattern = schema.get("pattern").map(|pattern| {
        let pattern = pattern.as_str().expect("a string");
        Regex::new(pattern).expect("a regular expression")
      });
      Self { schema, pattern }
    }

    /// Whether the schema accepts the JSON string `text`.
    fn accepts_text(&self, text: &str) -> bool {
      let len = |keyword: &str| self.schema.get(keyword).and_then(Value::as_u64);
      self.schema["type"] == "string"
        && self.pattern.as_ref().is_none_or(|it| it.is_match(text))
        && len("minLength").is_none_or(|min| text.len() as u64 >= min)
        && len("maxLength").is_none_or(|max| text.len() as u64 <= max)
        && self
          .schema
          .get("enum")
          .and_then(Value::as_array)
          .is_none_or(|names| names.iter().any(|name| name == text))
    }

    /// Whether the schema accepts the JSON number `value`.
    fn accepts_integer(&self, value: &BigInt) -> bool {
      let bound = |keyword: &str| self.schema.get(keyword).map(integer);
      let forbidden = self.schema.get("not").map(|not| integer(&not["const"]));
      self.schema["type"] == "integer"
        && bound("minimum").is_none_or(|min| *value >= min)
        && bound("maximum").is_none_or(|max| *value <= max)
        && bound("exclusiveMinimum").is_none_or(|min| *value > min)
        && bound("exclusiveMaximum").is_none_or(|max| *value < max)
        && forbidden.is_none_or(|zero| *value != zero)
    }

    /// Whether the schema accepts the JSON text `json`, a string without escapes or an integer.
    fn accepts(&self, json: &str) -> bool {
      match json.strip_prefix('"').and_then(|it| it.strip_suffix('"')) {
        Some(text) => self.accepts_text(text),
        None => self.accepts_integer(&json.parse().expect("an integer")),
      }
    }
  }

  /// The integer that a JSON number writes, `127` or `1e20`. A number of `serde_json` itself holds
  /// none above 64 bits.
  fn integer(number: &Value) -> BigInt {
    let text = number.to_string();
    let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let digits: BigInt = digits.parse().expect("an integer");
    digits * BigInt::from(10).pow(exponent.parse().expect("an exponent"))
  }

  /// Every text of up to `len` characters of `alphabet`.
  pub(super) fn texts(alphabet: &str, len: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut longest = all.clone();
    for _ in 0..len {
      longest = longest
        .iter()
        .flat_map(|text| alphabet.chars().map(move |next| format!("{text}{next}")))
        .collect();
      all.extend_from_slice(&longest);
    }
    all
  }

  /// What a schema accepts reads, and what it reads as is written as a text that it accepts too.
  #[test]
  fn every_text_that_a_decimal_schema_accepts_reads() {
    fn check<T: JsonSchema + Serialize + DeserializeOwned>(texts: &[String]) {
      let validator = Validator::of::<T>();
      let mut accepted = 0;
      for text in texts {
        if validator.accepts_text(text) {
          let value: T = serde_json::from_str(&format!("\"{text}\""))
            .unwrap_or_else(|error| panic!("{text:?} does not read: {error}"));
          let written = serde_json::to_string(&value).unwrap();
          assert!(
            validator.accepts(&written),
            "{text:?} is written as {written}"
          );
          accepted += 1;
        }
      }
      assert!(accepted > 0);
    }

    let texts = texts("0129.-", 5);
    check::<Decimal<U1, U1>>(&texts);
    check::<Decimal<U1, U1, u8>>(&texts);
    check::<Decimal<U1, U2>>(&texts);
    check::<Decimal<U2, U1, u16>>(&texts);
    check::<Decimal<U0, U2>>(&texts);
    check::<Decimal<U0, U2, u8>>(&texts);
    check::<Decimal<U2, U0>>(&texts);
    check::<Decimal<U2, U0, u8>>(&texts);
    check::<Scaled<Decimal<U1, U1>>>(&texts);
    check::<Scaled<Decimal<U1, U1, u8>>>(&texts);
    check::<Scaled<Decimal<U1, U2>>>(&texts);
    check::<Scaled<Decimal<U2, U1, u16>>>(&texts);
    check::<Scaled<Decimal<U0, U2>>>(&texts);
    check::<Scaled<Decimal<U0, U2, u8>>>(&texts);
    check::<Scaled<Decimal<U2, U0>>>(&texts);
    check::<Scaled<Decimal<U2, U0, u8>>>(&texts);

    // Zeros beyond the digits of the type are part of a `Scaled`, and another digit is not.
    let scaled = Validator::of::<Scaled<Decimal<U2, U2>>>();
    assert!(scaled.accepts_text("1.2300000"));
    assert!(!scaled.accepts_text("1.239"));
  }

  /// A hexadecimal text of the right length is accepted where it reads, and only there: each first
  /// byte, before the same bytes, at each number of unused bits.
  #[test]
  fn a_hexadecimal_schema_accepts_what_reads() {
    fn check<T: JsonSchema + DeserializeOwned>(bytes: usize) {
      let validator = Validator::of::<T>();
      let rest = "5a".repeat(bytes - 1);
      for first in 0..=0xff_u8 {
        for text in [
          format!("0x{first:02x}{rest}"),
          format!("0x{first:02X}{rest}"),
          format!("0x{first:02x}{rest}0"),
          format!("0x{first:x}{rest}"),
        ] {
          let reads = serde_json::from_str::<T>(&format!("\"{text}\"")).is_ok();
          assert_eq!(validator.accepts_text(&text), reads, "{text}");
        }
      }
    }

    macro_rules! check {
      ($($bits:ident: $bytes:literal),+ $(,)?) => {$(
        check::<FixedBits<$bits>>($bytes);
        check::<FixedBytes<$bits>>($bytes);
        check::<FixedHash<$bits>>($bytes);
      )+};
    }
    check!(U1: 1, U2: 1, U3: 1, U4: 1, U5: 1, U6: 1, U7: 1, U8: 1);
    check!(U9: 2, U10: 2, U11: 2, U12: 2, U13: 2, U14: 2, U15: 2, U16: 2, U160: 20);
  }

  /// Up to 64 bits a schema gives the range, so it accepts the integers that read. Above, it gives
  /// the digits of the largest one.
  #[test]
  fn an_integer_schema_accepts_what_reads() {
    fn check<T: JsonSchema + DeserializeOwned>(values: impl Iterator<Item = i128>) {
      let validator = Validator::of::<T>();
      for value in values {
        let reads = serde_json::from_str::<T>(&value.to_string()).is_ok();
        assert_eq!(validator.accepts_integer(&value.into()), reads, "{value}");
      }
    }

    check::<u0>(-300..300);
    check::<i0>(-300..300);
    check::<u1>(-300..300);
    check::<i1>(-300..300);
    check::<u7>(-300..300);
    check::<i7>(-300..300);
    check::<NonZeroU1>(-300..300);
    check::<NonZeroI1>(-300..300);
    check::<NonZeroU7>(-300..300);
    check::<NonZeroI7>(-300..300);
    for limit in [
      0,
      i128::from(i64::MIN),
      i128::from(i64::MAX),
      i128::from(u64::MAX),
    ] {
      check::<Uint<U64>>(limit - 2..limit + 3);
      check::<Int<U64>>(limit - 2..limit + 3);
      check::<NonZeroUint<U64>>(limit - 2..limit + 3);
      check::<NonZeroInt<U64>>(limit - 2..limit + 3);
    }

    /// Whether the schema accepts the integers `limits`, and refuses them with a digit more.
    fn check_digits<T: JsonSchema>(limits: &[String]) {
      let validator = Validator::of::<T>();
      let quote = if validator.schema["type"] == "string" {
        "\""
      } else {
        ""
      };
      for limit in limits {
        assert!(
          validator.accepts(&format!("{quote}{limit}{quote}")),
          "{limit}"
        );
        assert!(
          !validator.accepts(&format!("{quote}{limit}0{quote}")),
          "{limit}0"
        );
      }
    }

    check_digits::<u65>(&[u65::MAX.to_string()]);
    check_digits::<i65>(&[i65::MIN.to_string(), i65::MAX.to_string()]);
    check_digits::<Uint<U128>>(&[u128::MAX.to_string()]);
    check_digits::<Int<U128>>(&[i128::MIN.to_string(), i128::MAX.to_string()]);
    check_digits::<u256>(&[u256::MAX.to_string()]);
    check_digits::<i256>(&[i256::MIN.to_string(), i256::MAX.to_string()]);
    check_digits::<NonZeroU256>(&[u256::MAX.to_string()]);
    check_digits::<NonZeroI256>(&[i256::MIN.to_string(), i256::MAX.to_string()]);
    check_digits::<u4096>(&[u4096::MAX.to_string()]);
    check_digits::<i4096>(&[i4096::MIN.to_string()]);
  }

  #[test]
  fn a_schema_accepts_what_is_written() {
    fn check<T: Serialize + JsonSchema>(value: &T) {
      let json = serde_json::to_string(value).expect("serde_json serialize");
      assert!(Validator::of::<T>().accepts(&json), "{json}");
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
}
