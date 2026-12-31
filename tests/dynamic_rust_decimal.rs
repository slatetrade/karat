#![cfg(feature = "rust-decimal")]

use ::rust_decimal::Decimal as Rd;
use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D28, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U28, U38, U76, U96, U128, U160, U256, U308},
  u1024,
};

fn round_trip_generic<D, R>(input: &Rd) -> Rd
where
  DynamicDecimal<D, R>: VariableScale,
{
  let imported = DynamicDecimal::<D, R>::try_from(input).unwrap();
  assert_eq!(imported.scale(), input.scale() as i32);
  let exported = Rd::try_from(&imported).unwrap();
  assert_eq!(exported.mantissa(), input.mantissa());
  assert_eq!(exported.scale(), input.scale());
  assert_eq!(exported.unpack(), input.unpack());
  exported
}

#[test]
fn max_96_bit_bounds_succeed_at_d38_and_fail_at_d28() {
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type CompactU28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
  type U38Dec = DynamicDecimal<U38, u128>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Wide64 = DynamicDecimal<U76, Int<U256, [u64; 4]>>;
  type MaxUnsigned = DynamicDecimal<U308, u1024>;

  const MAX_96: i128 = 79_228_162_514_264_337_593_543_950_335;
  assert_eq!(MAX_96, (1_i128 << 96) - 1);

  for scale in [0_u32, Rd::MAX_SCALE] {
    let pos = Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, false, scale);
    let neg = Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, true, scale);
    assert_eq!(pos.mantissa(), MAX_96);
    assert_eq!(neg.mantissa(), -MAX_96);

    // D38 and wider accept ±(2^96 - 1) and round-trip raw parts.
    let d38_pos = D38::try_from(&pos).unwrap();
    assert_eq!(d38_pos.into_parts(), (MAX_96, scale as i32));
    assert_eq!(Rd::try_from(&d38_pos).unwrap().unpack(), pos.unpack());

    let d38_neg = D38::try_from(&neg).unwrap();
    assert_eq!(d38_neg.into_parts(), (-MAX_96, scale as i32));
    assert_eq!(Rd::try_from(&d38_neg).unwrap().unpack(), neg.unpack());

    let u38_pos = U38Dec::try_from(&pos).unwrap();
    assert_eq!(u38_pos.into_parts(), (MAX_96 as u128, scale as i32));
    assert_eq!(Rd::try_from(&u38_pos).unwrap().unpack(), pos.unpack());
    assert_eq!(U38Dec::try_from(&neg), Err(DynamicDecimalError::Negative));

    let _ = round_trip_generic::<U38, Int<U160, [u32; 5]>>(&pos);
    let _ = round_trip_generic::<U38, Int<U160, [u32; 5]>>(&neg);
    let _ = round_trip_generic::<U76, Int<U256, [u64; 4]>>(&pos);
    let _ = round_trip_generic::<U76, Int<U256, [u64; 4]>>(&neg);
    let _ = round_trip_generic::<U308, u1024>(&pos);
    assert_eq!(
      MaxUnsigned::try_from(&neg),
      Err(DynamicDecimalError::Negative)
    );

    // Silence unused alias checks across configs while verifying direct types.
    assert_eq!(Wide32::try_from(&pos).unwrap().scale(), scale as i32);
    assert_eq!(Wide64::try_from(&neg).unwrap().scale(), scale as i32);

    // 2^96 - 1 has 29 digits, so every 28-digit storage rejects it.
    assert_eq!(D28::try_from(&pos), Err(DynamicDecimalError::OutOfRange));
    assert_eq!(D28::try_from(&neg), Err(DynamicDecimalError::OutOfRange));
    assert_eq!(
      Compact28::try_from(&pos),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      Compact28::try_from(&neg),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      CompactU28::try_from(&pos),
      Err(DynamicDecimalError::OutOfRange)
    );
    assert_eq!(
      CompactU28::try_from(&neg),
      Err(DynamicDecimalError::Negative)
    );

    // Largest 28-digit value fits both D28 and rust_decimal::Decimal.
    let max28 = Rd::from_i128_with_scale(9_999_999_999_999_999_999_999_999_999, scale);
    let _ = round_trip_generic::<U28, i128>(&max28);
    let _ = round_trip_generic::<U28, Int<U96, [u32; 3]>>(&max28);
    let _ = round_trip_generic::<U28, Uint<U96, [u32; 3]>>(&max28);
  }
}

#[test]
fn outbound_overflow_third_word_zero_scales_and_refusal_order() {
  let pos_2_96 = D38::from_parts(1_i128 << 96, 0).unwrap();
  let neg_2_96 = D38::from_parts(-(1_i128 << 96), 28).unwrap();
  assert_eq!(
    Rd::try_from(&pos_2_96),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Rd::try_from(&neg_2_96),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Upper 64-bit word one above u32::MAX with nonzero low word.
  let high_word_overflow = D38::from_le_words(&[1, u64::from(u32::MAX) + 1], false, 4).unwrap();
  assert_eq!(
    Rd::try_from(&high_word_overflow),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Nonzero third 64-bit word (magnitude_len() == 3) must report OutOfRange, never BufferTooSmall.
  let third_word_pos = D76::from_le_words(&[0, 0, 1], false, 0).unwrap();
  let third_word_neg = D76::from_le_words(&[7, 0, 1], true, 28).unwrap();
  let wide_third = D307::from_le_words(&[0, 0, 0, 1], false, 5).unwrap();
  assert_eq!(
    Rd::try_from(&third_word_pos),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Rd::try_from(&third_word_neg),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Rd::try_from(&wide_third),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Zero accepts scales 0..=28 and refuses scales outside 0..=28.
  for good_scale in [0_i32, 1, 14, 28] {
    let z = D38::from_parts(0, good_scale).unwrap();
    let exported = Rd::try_from(&z).unwrap();
    assert_eq!(exported.mantissa(), 0);
    assert_eq!(exported.scale(), good_scale as u32);
    assert!(exported.is_sign_positive());
  }
  for bad_scale in [-1_i32, 29, i32::MIN, i32::MAX] {
    let z = D38::from_parts(0, bad_scale).unwrap();
    assert_eq!(Rd::try_from(&z), Err(DynamicDecimalError::ScaleOutOfRange));
  }

  // Simultaneous invalid scale and invalid magnitude must report ScaleOutOfRange first.
  for bad_scale in [-1_i32, 29, i32::MIN, i32::MAX] {
    let big_2_96 = D38::from_parts(1_i128 << 96, bad_scale).unwrap();
    let big_3_words = D76::from_le_words(&[0, 0, 1], true, bad_scale).unwrap();
    assert_eq!(
      Rd::try_from(&big_2_96),
      Err(DynamicDecimalError::ScaleOutOfRange)
    );
    assert_eq!(
      Rd::try_from(&big_3_words),
      Err(DynamicDecimalError::ScaleOutOfRange)
    );
  }
}

#[test]
fn swapped_words_negative_zero_and_terminal_zeros() {
  type U18Dec = DynamicDecimal<U18, u64>;
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type Array128 = DynamicDecimal<U38, Int<U128, [u32; 4]>>;

  // Distinct lo/mid/hi 32-bit words and their permutations catch any word-order swap or truncation.
  let a = 0x1122_3344_u32;
  let b = 0x5566_7788_u32;
  let c = 0x99AA_BBCC_u32;
  let patterns = [
    (a, b, c),
    (a, c, b),
    (b, a, c),
    (b, c, a),
    (c, a, b),
    (c, b, a),
    (0, b, 0),
    (0, 0, c),
    (a, 0, c),
  ];

  for (lo, mid, hi) in patterns {
    let mag = u128::from(lo) | (u128::from(mid) << 32) | (u128::from(hi) << 64);
    for (neg, scale) in [(false, 0_u32), (true, 7_u32), (false, 28_u32)] {
      let rd = Rd::from_parts(lo, mid, hi, neg, scale);
      let expected_coeff = if neg { -(mag as i128) } else { mag as i128 };
      assert_eq!(rd.mantissa(), expected_coeff);

      let d38 = D38::try_from(&rd).unwrap();
      assert_eq!(d38.into_parts(), (expected_coeff, scale as i32));
      let back = Rd::try_from(&d38).unwrap();
      assert_eq!(back.unpack(), rd.unpack());

      let arr = Array128::try_from(&rd).unwrap();
      let back_arr = Rd::try_from(&arr).unwrap();
      assert_eq!(back_arr.unpack(), rd.unpack());
    }
  }

  // Negative zero in rust_decimal imports as positive zero keeping its scale on signed & unsigned.
  let mut neg_zero = Rd::new(0, 5);
  neg_zero.set_sign_negative(true);
  assert!(neg_zero.is_sign_negative());
  assert_eq!(neg_zero.mantissa(), 0);

  let s_zero = D18::try_from(&neg_zero).unwrap();
  assert_eq!(s_zero.into_parts(), (0, 5));
  assert!(!s_zero.is_negative());
  let back_s_zero = Rd::try_from(&s_zero).unwrap();
  assert_eq!((back_s_zero.mantissa(), back_s_zero.scale()), (0, 5));
  assert!(back_s_zero.is_sign_positive());

  let u_zero = U18Dec::try_from(&neg_zero).unwrap();
  assert_eq!(u_zero.into_parts(), (0, 5));
  let back_u_zero = Rd::try_from(&u_zero).unwrap();
  assert_eq!((back_u_zero.mantissa(), back_u_zero.scale()), (0, 5));
  assert!(back_u_zero.is_sign_positive());

  // Terminal zeros are preserved even when stripping would fit within DIGITS.
  let trailing = Rd::new(1000, 3);
  assert_eq!(
    D2::try_from(&trailing),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    U2Dec::try_from(&trailing),
    Err(DynamicDecimalError::OutOfRange)
  );
  // Negative nonzero fails with Negative before range check on unsigned targets.
  let neg_wide = Rd::new(-1000, 3);
  assert_eq!(
    U2Dec::try_from(&neg_wide),
    Err(DynamicDecimalError::Negative)
  );
}

#[test]
fn migration_invoice_matches_exact_pairs() {
  fn invoice(net: Rd, tax_percent: Rd, installments: u32) -> Result<(Rd, Rd), DynamicDecimalError> {
    let net = D38::try_from(&net)?;
    let percent = D38::try_from(&tax_percent)?;
    let count = D38::from_integer(&installments)?;
    let hundred = D38::from_parts(100, 0)?;
    let rule = RoundingMode::HalfEven;

    let tax = net.try_mul(&percent)?.div_round(&hundred, 2, rule)?;
    let due = net.try_add(&tax)?.rescale(2, rule)?;
    let part = due.div_round(&count, 2, RoundingMode::Down)?;
    let paid = part.try_mul(&count)?;
    let last = part.try_add(&due.try_sub(&paid)?)?;

    Ok((Rd::try_from(&part)?, Rd::try_from(&last)?))
  }

  let (part, last) = invoice(Rd::new(1000, 2), Rd::new(5, 0), 4).unwrap();
  assert_eq!((part.mantissa(), part.scale()), (262, 2));
  assert_eq!((last.mantissa(), last.scale()), (264, 2));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_and_rc_storages_round_trip() {
  use std::rc::Rc;

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
  type BoxU28 = DynamicDecimal<U28, Uint<U96, Box<[u32; 3]>>>;

  let sample = Rd::from_parts(0xDEAD_BEEF, 0x1234_5678, 0xCAFE_BABE, true, 19);
  let _ = round_trip_generic::<U76, Int<U256, Box<[u64; 4]>>>(&sample);
  let _ = round_trip_generic::<U76, Int<U256, Rc<[u64; 4]>>>(&sample);

  let pos_max = Rd::from_parts(u32::MAX, u32::MAX, u32::MAX, false, 28);
  let _ = BoxWide::try_from(&pos_max).unwrap();
  let _ = RcWide::try_from(&pos_max).unwrap();
  assert_eq!(
    BoxU28::try_from(&pos_max),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    BoxU28::try_from(&sample),
    Err(DynamicDecimalError::Negative)
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn heap_arc_storage_round_trips() {
  use std::sync::Arc;

  let sample = Rd::from_parts(0x0102_0304, 0x0506_0708, 0x090A_0B0C, true, 12);
  let _ = round_trip_generic::<U76, Int<U256, Arc<[u64; 4]>>>(&sample);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn heap_triomphe_arc_storage_round_trips() {
  use triomphe::Arc as TriompheArc;

  let sample = Rd::from_parts(0x0102_0304, 0x0506_0708, 0x090A_0B0C, false, 28);
  let _ = round_trip_generic::<U76, Int<U256, TriompheArc<[u64; 4]>>>(&sample);
}
