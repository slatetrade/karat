#![cfg(feature = "bigdecimal")]

use core::num::NonZeroU32;

use ::bigdecimal::{
  BigDecimal as Bd,
  num_bigint::{BigInt, BigUint, Sign},
};
use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D38, D76, D100, D307},
  traits::VariableScale,
  typenum::{U2, U18, U76, U256, U308, U1024},
  u1024,
};

fn bd_pair(int: BigInt, scale: i64) -> Bd {
  Bd::new(int, scale)
}

fn pow10_biguint(exp: u32) -> BigUint {
  BigUint::from(10_u32).pow(exp)
}

fn assert_raw_pair(actual: &Bd, expected_int: &BigInt, expected_scale: i64) {
  let (got_int, got_scale) = actual.as_bigint_and_scale();
  assert_eq!(got_int.as_ref(), expected_int);
  assert_eq!(got_scale, expected_scale);
  assert_eq!(got_int.sign(), expected_int.sign());
}

fn round_trip_generic<D, R>(input: &Bd) -> Bd
where
  DynamicDecimal<D, R>: VariableScale,
{
  let (expected_int, expected_scale) = input.as_bigint_and_scale();
  let imported = DynamicDecimal::<D, R>::try_from(input).unwrap();
  assert_eq!(imported.scale(), expected_scale as i32);
  let exported = Bd::try_from(&imported).unwrap();
  assert_raw_pair(&exported, expected_int.as_ref(), expected_scale);
  exported
}

#[test]
fn exact_pairs_extreme_scales_and_refusal_order() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type U18Dec = DynamicDecimal<U18, u64>;

  // 123400 @ 4 preserves trailing zeros in both directions.
  let trailing = bd_pair(BigInt::from(123_400_i64), 4);
  let d18 = D18::try_from(&trailing).unwrap();
  assert_eq!(d18.into_parts(), (123_400, 4));
  assert_raw_pair(&Bd::try_from(&d18).unwrap(), &BigInt::from(123_400_i64), 4);
  let u18 = U18Dec::try_from(&trailing).unwrap();
  assert_eq!(u18.into_parts(), (123_400, 4));
  assert_raw_pair(&Bd::try_from(&u18).unwrap(), &BigInt::from(123_400_i64), 4);

  // -7 @ -3 preserves negative coefficient and negative scale.
  let neg_scaled = bd_pair(BigInt::from(-7_i64), -3);
  let d18_neg = D18::try_from(&neg_scaled).unwrap();
  assert_eq!(d18_neg.into_parts(), (-7, -3));
  assert_raw_pair(&Bd::try_from(&d18_neg).unwrap(), &BigInt::from(-7_i64), -3);
  assert_eq!(
    U18Dec::try_from(&neg_scaled),
    Err(DynamicDecimalError::Negative)
  );

  // 0 at both i32 scale endpoints round-trips via raw pairs without formatting.
  for end_scale in [i32::MIN, i32::MAX] {
    let z = bd_pair(BigInt::from(0_i64), i64::from(end_scale));
    let ds = D18::try_from(&z).unwrap();
    assert_eq!(ds.into_parts(), (0, end_scale));
    assert_raw_pair(
      &Bd::try_from(&ds).unwrap(),
      &BigInt::from(0_i64),
      i64::from(end_scale),
    );
    let du = U18Dec::try_from(&z).unwrap();
    assert_eq!(du.into_parts(), (0, end_scale));
    assert_raw_pair(
      &Bd::try_from(&du).unwrap(),
      &BigInt::from(0_i64),
      i64::from(end_scale),
    );
  }

  // Scales outside i32 fail with ScaleOutOfRange even for zero and before sign checks.
  for bad_scale in [
    i64::MIN,
    i64::from(i32::MIN) - 1,
    i64::from(i32::MAX) + 1,
    i64::MAX,
  ] {
    let z = bd_pair(BigInt::from(0_i64), bad_scale);
    let one = bd_pair(BigInt::from(1_i64), bad_scale);
    let neg = bd_pair(BigInt::from(-1_i64), bad_scale);
    assert_eq!(D38::try_from(&z), Err(DynamicDecimalError::ScaleOutOfRange));
    assert_eq!(
      D38::try_from(&one),
      Err(DynamicDecimalError::ScaleOutOfRange)
    );
    assert_eq!(
      U2Dec::try_from(&neg),
      Err(DynamicDecimalError::ScaleOutOfRange)
    );
  }

  // D = 2: 99 @ 2 accepted, 100 @ 2 rejected, -100 @ 2 fails Negative before OutOfRange on unsigned.
  let ninety_nine = bd_pair(BigInt::from(99_i64), 2);
  let hundred = bd_pair(BigInt::from(100_i64), 2);
  let neg_hundred = bd_pair(BigInt::from(-100_i64), 2);

  let ok_s = D2::try_from(&ninety_nine).unwrap();
  assert_eq!(ok_s.into_parts(), (99, 2));
  assert_raw_pair(&Bd::try_from(&ok_s).unwrap(), &BigInt::from(99_i64), 2);
  let ok_u = U2Dec::try_from(&ninety_nine).unwrap();
  assert_eq!(ok_u.into_parts(), (99, 2));
  assert_raw_pair(&Bd::try_from(&ok_u).unwrap(), &BigInt::from(99_i64), 2);

  assert_eq!(D2::try_from(&hundred), Err(DynamicDecimalError::OutOfRange));
  assert_eq!(
    U2Dec::try_from(&hundred),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D2::try_from(&neg_hundred),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    U2Dec::try_from(&neg_hundred),
    Err(DynamicDecimalError::Negative)
  );
}

#[test]
fn limb_boundaries_max_fixed_widths_and_hostile_input() {
  type Wide32 = DynamicDecimal<U76, Int<U256, [u32; 8]>>;
  type MaxU308 = DynamicDecimal<U308, u1024>;
  type MaxU308Limbs32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  // Exercise odd/even u32 limb counts on export (1, 2, 3, 4 u32 limbs) and 2^64 ± 1, 2^128 + 3.
  let two32 = BigUint::from(1_u64 << 32);
  let two64 = BigUint::from(1_u128 << 64);
  let two128 = BigUint::from(1_u32) << 128_u32;

  let magnitudes = [
    &two32 - 1_u32,
    two32.clone(),
    &two64 - 1_u32,
    two64.clone(),
    &two64 + 1_u32,
    &two128 + 3_u32,
  ];

  for (idx, mag) in magnitudes.iter().enumerate() {
    let scale = (idx as i64) * 3 - 5;
    let pos = bd_pair(BigInt::from_biguint(Sign::Plus, mag.clone()), scale);
    let neg = bd_pair(BigInt::from_biguint(Sign::Minus, mag.clone()), scale);

    let _ = round_trip_generic::<U76, Int<U256, [u32; 8]>>(&pos);
    let _ = round_trip_generic::<U76, Int<U256, [u32; 8]>>(&neg);
    let _ = round_trip_generic::<U76, karat::i256>(&pos);
    let _ = round_trip_generic::<U76, karat::i256>(&neg);
    let _ = round_trip_generic::<U308, u1024>(&pos);

    assert_eq!(Wide32::try_from(&pos).unwrap().scale(), scale as i32);
    assert_eq!(MaxU308::try_from(&neg), Err(DynamicDecimalError::Negative));
  }

  // Exact 10^308 - 1 succeeds and 10^308 fails on unsigned 1024-bit storages.
  let ten308 = pow10_biguint(308);
  let max308_int = BigInt::from_biguint(Sign::Plus, &ten308 - 1_u32);
  let over308_int = BigInt::from_biguint(Sign::Plus, ten308);
  let max308_bd = bd_pair(max308_int.clone(), -17);
  let over308_bd = bd_pair(over308_int, -17);

  let u1024_max = MaxU308::try_from(&max308_bd).unwrap();
  assert_raw_pair(&Bd::try_from(&u1024_max).unwrap(), &max308_int, -17);
  assert_eq!(
    MaxU308::try_from(&over308_bd),
    Err(DynamicDecimalError::OutOfRange)
  );

  let u1024_32_max = MaxU308Limbs32::try_from(&max308_bd).unwrap();
  assert_raw_pair(&Bd::try_from(&u1024_32_max).unwrap(), &max308_int, -17);
  assert_eq!(
    MaxU308Limbs32::try_from(&over308_bd),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Exact ±(10^307 - 1) succeeds and ±10^307 fails on signed D307.
  let ten307 = pow10_biguint(307);
  let max307_pos = bd_pair(BigInt::from_biguint(Sign::Plus, &ten307 - 1_u32), 42);
  let max307_neg = bd_pair(BigInt::from_biguint(Sign::Minus, &ten307 - 1_u32), 42);
  let over307_pos = bd_pair(BigInt::from_biguint(Sign::Plus, ten307.clone()), 42);
  let over307_neg = bd_pair(BigInt::from_biguint(Sign::Minus, ten307), 42);

  let d307_pos = D307::try_from(&max307_pos).unwrap();
  let d307_neg = D307::try_from(&max307_neg).unwrap();
  assert_eq!(
    Bd::try_from(&d307_pos).unwrap().as_bigint_and_scale(),
    max307_pos.as_bigint_and_scale()
  );
  assert_eq!(
    Bd::try_from(&d307_neg).unwrap().as_bigint_and_scale(),
    max307_neg.as_bigint_and_scale()
  );
  assert_eq!(
    D307::try_from(&over307_pos),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D307::try_from(&over307_neg),
    Err(DynamicDecimalError::OutOfRange)
  );

  // 4097-bit hostile input with valid scale, negative-before-capacity, and scale-before-sign.
  let hostile_mag = BigUint::from(1_u32) << 4096_u32;
  assert_eq!(hostile_mag.bits(), 4097);
  let hostile_pos = bd_pair(BigInt::from_biguint(Sign::Plus, hostile_mag.clone()), 0);
  let hostile_neg = bd_pair(BigInt::from_biguint(Sign::Minus, hostile_mag.clone()), 0);
  let hostile_bad_scale = bd_pair(BigInt::from_biguint(Sign::Minus, hostile_mag), i64::MAX);

  assert_eq!(
    D18::try_from(&hostile_pos),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D76::try_from(&hostile_neg),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D307::try_from(&hostile_pos),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    MaxU308::try_from(&hostile_pos),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    MaxU308::try_from(&hostile_neg),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    MaxU308::try_from(&hostile_bad_scale),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
}

#[test]
fn migration_ratio_and_explicit_rescale() {
  fn ratio(revenue: &Bd, units: &Bd, digits: NonZeroU32) -> Result<Bd, DynamicDecimalError> {
    let revenue = D100::try_from(revenue)?;
    let units = D100::try_from(units)?;
    let price = revenue.div_significant(&units, digits, RoundingMode::HalfEven)?;
    Bd::try_from(&price)
  }

  let revenue = bd_pair(BigInt::from(123_400_i64), 4);
  let units = bd_pair(BigInt::from(3_i64), 0);
  let avg = ratio(&revenue, &units, NonZeroU32::new(6).unwrap()).unwrap();
  assert_eq!(avg.fractional_digit_count(), 5);
  assert_raw_pair(&avg, &BigInt::from(411_333_i64), 5);

  let original = D100::try_from(&revenue).unwrap();
  let cents = original.rescale_exact(2).unwrap();
  assert_eq!(original.scale(), 4);
  assert_eq!(cents.scale(), 2);
  assert_eq!(cents, original);
  let exported = Bd::try_from(&cents).unwrap();
  assert_raw_pair(&exported, &BigInt::from(1_234_i64), 2);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_and_rc_storages_round_trip() {
  use std::rc::Rc;

  type BoxU308 = DynamicDecimal<U308, Uint<U1024, Box<[u64; 16]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let max308 = bd_pair(
    BigInt::from_biguint(Sign::Plus, pow10_biguint(308) - 1_u32),
    7,
  );
  let neg_wide = bd_pair(
    BigInt::from_biguint(Sign::Minus, (BigUint::from(1_u32) << 128_u32) + 3_u32),
    -9,
  );
  let hostile = bd_pair(
    BigInt::from_biguint(Sign::Plus, BigUint::from(1_u32) << 4096_u32),
    0,
  );

  let _ = round_trip_generic::<U308, Uint<U1024, Box<[u64; 16]>>>(&max308);
  let _ = round_trip_generic::<U76, Int<U256, Rc<[u64; 4]>>>(&neg_wide);
  assert_eq!(
    BoxU308::try_from(&hostile),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    BoxU308::try_from(&neg_wide),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    RcWide::try_from(&hostile),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn heap_arc_storage_round_trips() {
  use std::sync::Arc;

  let sample = bd_pair(
    BigInt::from_biguint(Sign::Minus, (BigUint::from(1_u32) << 128_u32) + 3_u32),
    15,
  );
  let _ = round_trip_generic::<U76, Int<U256, Arc<[u64; 4]>>>(&sample);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn heap_triomphe_arc_storage_round_trips() {
  use triomphe::Arc as TriompheArc;

  let sample = bd_pair(
    BigInt::from_biguint(Sign::Plus, (BigUint::from(1_u32) << 128_u32) + 3_u32),
    -15,
  );
  let _ = round_trip_generic::<U76, Int<U256, TriompheArc<[u64; 4]>>>(&sample);
}

#[cfg(feature = "num-bigint")]
#[test]
fn coexists_with_num_bigint_0_5() {
  let bd = bd_pair(BigInt::from(-987_654_321_i64), 3);
  let d = D38::try_from(&bd).unwrap();
  assert_raw_pair(
    &Bd::try_from(&d).unwrap(),
    &BigInt::from(-987_654_321_i64),
    3,
  );

  let nb5 = ::num_bigint::BigInt::from(-987_654_321_i64);
  let wide = karat::i256::try_from(&nb5).unwrap();
  assert_eq!(::num_bigint::BigInt::from(&wide), nb5);
}

#[cfg(feature = "rust-decimal")]
#[test]
fn coexists_with_rust_decimal_adapter() {
  let rd = ::rust_decimal::Decimal::new(-123_450, 4);
  let d = D38::try_from(&rd).unwrap();
  let bd = Bd::try_from(&d).unwrap();
  assert_raw_pair(&bd, &BigInt::from(-123_450_i64), 4);
  let d2 = D38::try_from(&bd).unwrap();
  let rd2 = ::rust_decimal::Decimal::try_from(&d2).unwrap();
  assert_eq!(rd2.unpack(), rd.unpack());
}
