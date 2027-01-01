//! Integration tests for precision, fixed-decimal, integer, and binary floating-point bridges
//! on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  Decimal, DynamicDecimal, DynamicDecimalError, Growable, Int, RoundingMode, Scaled, Uint,
  aliases::{D18, D76, f128},
  i127, i255, i4096,
  traits::{DecimalInteger, FixedInteger},
  typenum::{U1, U2, U4, U6, U8, U18, U300, U309, U750, U751, U4096},
  u127, u255, u1024, u4096,
};
use num_bigint::{BigInt, BigUint, Sign};

#[test]
fn to_precision_fixed_decimal_and_scaled_refusal_order() {
  type G4 = DynamicDecimal<U4, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;
  type U18Dec = DynamicDecimal<U18, u64>;

  // to_precision preserves scale and rejects unsigned negative / overflow cleanly.
  let neg = G4096::parse("-12.3400").unwrap();
  assert_eq!(
    neg.to_precision::<U18Dec>(),
    Err(DynamicDecimalError::Negative)
  );
  let as_d18 = neg.to_precision::<D18>().unwrap();
  assert_eq!(as_d18.into_parts(), (-123_400, 4));
  let wide = G4096::parse(&"9".repeat(500)).unwrap();
  assert_eq!(
    wide.to_precision::<D76>(),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Fixed Decimal import/export including >16-word value with trailing fractional zeros.
  let fixed = Decimal::<U6, U2>::parse("-1234.50").unwrap();
  let imported = G4096::from_decimal(&fixed).unwrap();
  assert_eq!(imported.scale(), 2);
  assert_eq!(imported.to_string(), "-1234.50");
  assert_eq!(imported.to_decimal::<U6, U2, _>().unwrap(), fixed);

  // 1000-digit value equal to 12.34 with 996 trailing fractional zeros exports cleanly to
  // Decimal<U4, U2> without premature 16-word narrowing.
  let padded = G4096::parse(&format!("12.34{}", "0".repeat(996))).unwrap();
  assert!(padded.magnitude_len() > 16);
  assert_eq!(
    padded.to_decimal::<U4, U2, i32>().unwrap(),
    Decimal::<U4, U2, i32>::parse("12.34").unwrap()
  );

  // Refusal order on to_scaled: ScaleOutOfRange -> Negative -> OutOfRange -> Inexact.
  let bad_scale = G4096::from_le_words(&[999_999], true, -1).unwrap();
  assert_eq!(
    bad_scale.to_scaled::<U4, U2, u32>(),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  let neg_over_inexact = G4096::parse("-99999.123").unwrap();
  assert_eq!(
    neg_over_inexact.to_scaled::<U4, U2, u32>(),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    neg_over_inexact.to_scaled::<U4, U2, i32>(),
    Err(DynamicDecimalError::OutOfRange)
  );
  let inexact_fit = G4096::parse("-12.345").unwrap();
  assert_eq!(
    inexact_fit.to_scaled::<U4, U2, i32>(),
    Err(DynamicDecimalError::Inexact)
  );

  // from_scaled refusal order: OutOfRange before Inexact.
  let big_fixed = Decimal::<U4, U4, i64>::parse("1234.5678").unwrap();
  let scaled_narrow = Scaled::new(big_fixed, 2);
  assert_eq!(
    G4::from_scaled(&scaled_narrow),
    Err(DynamicDecimalError::OutOfRange)
  );
  let small_fixed = Decimal::<U4, U4, i64>::parse("12.3456").unwrap();
  let scaled_inexact = Scaled::new(small_fixed, 2);
  assert_eq!(
    G4::from_scaled(&scaled_inexact),
    Err(DynamicDecimalError::Inexact)
  );
  let exact_fixed = Decimal::<U4, U4, i64>::parse("12.3400").unwrap();
  let scaled_exact = Scaled::new(exact_fixed, 2);
  let g4 = G4::from_scaled(&scaled_exact).unwrap();
  assert_eq!(g4.scale(), 2);
  assert_eq!(g4.to_string(), "12.34");
}

/// Checks `magnitude` at `scale` as a number of 300 digits before the point and eight behind it.
#[inline(never)]
fn check_fixed(magnitude: &BigUint, scale: i32) {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let unit = BigUint::from(10_u32).pow(scale.abs_diff(8));
  let (value, rest) = if scale > 8 {
    (magnitude / &unit, magnitude % &unit)
  } else {
    (magnitude * &unit, BigUint::ZERO)
  };
  let expected = if value >= BigUint::from(10_u32).pow(308) {
    Err(DynamicDecimalError::OutOfRange)
  } else if rest != BigUint::ZERO {
    Err(DynamicDecimalError::Inexact)
  } else {
    Ok(value.to_string())
  };
  let words = magnitude.to_u64_digits();
  let x = G4096::from_le_words(&words, false, scale).unwrap();
  let got = x
    .to_decimal::<U300, U8, u1024>()
    .map(|fixed| fixed.as_repr().to_string());
  assert_eq!(got, expected, "{x:?}");
  let x = G4096::from_le_words(&words, true, scale).unwrap();
  let got = x.to_decimal::<U300, U8, u1024>();
  assert_eq!(got, Err(DynamicDecimalError::Negative), "{x:?}");
}

#[test]
fn fixed_decimals_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let limit = ten.pow(308);
  // Zeros up to the last digit that fits, and to the next one.
  for zeros in [0, 1, 20, 300] {
    let most = &limit / ten.pow(zeros);
    check_fixed(&(&most - 1_u32), 8 - zeros as i32);
    check_fixed(&most, 8 - zeros as i32);
  }
  check_fixed(&one, 8 - 308);
  // Cuts that leave a number next to the limit or to sixteen words, and one that leaves nothing.
  for cut in [1, 20, 400] {
    let (unit, scale) = (ten.pow(cut), 8 + cut as i32);
    for whole in [
      &limit - 1_u32,
      limit.clone(),
      (&one << 1024_u32) - 1_u32,
      &one << 1024_u32,
    ] {
      let padded = whole * &unit;
      check_fixed(&padded, scale);
      check_fixed(&(padded + 1_u32), scale);
    }
    check_fixed(&one, scale);
  }

  // Sixteen words, and more with the zeros.
  let most = Decimal::<U300, U8, u1024>::MAX;
  let padded = G4096::from_scaled(&Scaled::new(most, 60)).unwrap();
  assert_eq!(padded.scale(), 60);
  assert_eq!(padded, G4096::from_decimal(&most).unwrap());
  assert_eq!(padded.to_decimal::<U300, U8, u1024>().unwrap(), most);
}

/// Checks `coefficient * 10^-scale` as an integer.
#[inline(never)]
fn check_integer<U: DecimalInteger + FixedInteger>(coefficient: &BigInt, scale: i32) {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let limit = BigInt::from(1_u32) << (U::BITS - u32::from(U::SIGNED));
  let unit = BigInt::from(10_u32).pow(scale.unsigned_abs());
  // The quotient is cut toward zero.
  let (value, rest) = if scale > 0 {
    (coefficient / &unit, coefficient % &unit)
  } else {
    (coefficient * &unit, BigInt::ZERO)
  };
  let negative = coefficient.sign() == Sign::Minus;
  let expected = if negative && !U::SIGNED {
    Err(DynamicDecimalError::Negative)
  } else if value >= limit || value < -limit {
    Err(DynamicDecimalError::OutOfRange)
  } else if rest != BigInt::ZERO {
    Err(DynamicDecimalError::Inexact)
  } else {
    Ok(value.to_string())
  };
  let words = coefficient.magnitude().to_u64_digits();
  let x = G4096::from_le_words(&words, negative, scale).unwrap();
  let got = x.to_integer::<U>().map(|integer| integer.to_string());
  assert_eq!(got, expected, "{x:?} in {} bits", U::BITS);
}

/// Checks the numbers next to both ends of `U`: with zeros that the scale adds, with zeros that it
/// takes, and with a digit that is lost.
#[inline(never)]
fn check_ends<U: DecimalInteger + FixedInteger>() {
  let end = BigInt::from(1_u32) << (U::BITS - u32::from(U::SIGNED));
  let counts: &[u32] = if cfg!(miri) {
    &[1, 20]
  } else {
    &[0, 1, 19, 20, 38, 39]
  };
  for end in [-&end, end] {
    for &zeros in counts {
      let (unit, scale) = (BigInt::from(10_u32).pow(zeros), zeros as i32);
      for step in -2_i32..=2 {
        check_integer::<U>(&(&end / &unit + step), -scale);
        let padded = (&end + step) * &unit;
        check_integer::<U>(&padded, scale);
        check_integer::<U>(&(padded + 1_i32), scale);
      }
    }
  }
}

#[test]
fn ends_of_integers_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  check_ends::<u64>();
  check_ends::<i64>();
  check_ends::<u127>();
  check_ends::<i127>();
  check_ends::<u128>();
  check_ends::<i128>();
  check_ends::<u255>();
  check_ends::<i255>();
  check_ends::<u4096>();
  check_ends::<i4096>();
  check_ends::<Uint<U4096, Box<[u64; 64]>>>();
  check_ends::<Int<U4096, Box<[u64; 64]>>>();

  // The ends of the scales, whose powers of ten no memory holds.
  let [huge, tiny] =
    [i32::MIN, i32::MAX].map(|scale| G4096::from_le_words(&[1], true, scale).unwrap());
  assert_eq!(
    huge.to_integer::<u128>(),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    huge.to_integer::<i4096>(),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    tiny.to_integer::<u4096>(),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(tiny.to_integer::<i128>(), Err(DynamicDecimalError::Inexact));
}

#[test]
fn wide_and_native_integer_bridges_without_truncation() {
  type G18 = DynamicDecimal<U18, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;
  type WideU4096 = Uint<U4096, Box<[u64; 64]>>;
  type WideI4096 = Int<U4096, Box<[u64; 64]>>;

  // Native MIN / MAX round-trip.
  let i128_min = G4096::from_integer(&i128::MIN).unwrap();
  assert_eq!(i128_min.scale(), 0);
  assert_eq!(i128_min.to_integer::<i128>().unwrap(), i128::MIN);
  assert_eq!(
    i128_min.to_integer::<u128>(),
    Err(DynamicDecimalError::Negative)
  );

  // Wide >1024-bit integer import and export (both unsigned MAX and signed MIN).
  let max_u4096 = WideU4096::max_value();
  let g_max_u4096 = G4096::from_integer(&max_u4096).unwrap();
  assert_eq!(g_max_u4096.magnitude_len(), 64);
  assert_eq!(g_max_u4096.to_integer::<WideU4096>().unwrap(), max_u4096);
  assert_eq!(
    G309::from_integer(&max_u4096),
    Err(DynamicDecimalError::OutOfRange)
  );

  let min_i4096 = WideI4096::min_value();
  let g_min_i4096 = G4096::from_integer(&min_i4096).unwrap();
  assert!(g_min_i4096.is_negative());
  assert_eq!(g_min_i4096.to_integer::<WideI4096>().unwrap(), min_i4096);
  assert_eq!(
    g_min_i4096.to_integer::<WideU4096>(),
    Err(DynamicDecimalError::Negative)
  );

  // Small negative value in a 4096-bit signed integer imports into 1 growable word.
  let neg_small: WideI4096 = "-42".parse().unwrap();
  let g_neg_small = G4096::from_integer(&neg_small).unwrap();
  assert_eq!(g_neg_small.magnitude_len(), 1);
  assert_eq!(g_neg_small.to_string(), "-42");

  // Negative scale expands into wide 4096-bit integer without truncation: 1e1200 fits u4096.
  let big_exp = G4096::parse("1e1200").unwrap();
  let u4096_exp = big_exp.to_integer::<WideU4096>().unwrap();
  let back = G4096::from_integer(&u4096_exp).unwrap();
  assert_eq!(back, big_exp);
  assert_eq!(back.scale(), 0);
  assert_eq!(back.coefficient_digits(), 1201);

  // Positive scale with 500 trailing zeros exports cleanly; nonzero tail fails Inexact AFTER
  // checking Negative and OutOfRange.
  let exact_int = G4096::parse(&format!("-42.{}", "0".repeat(500))).unwrap();
  assert_eq!(exact_int.to_integer::<i64>().unwrap(), -42);

  let neg_half = G18::parse("-0.5").unwrap();
  assert_eq!(
    neg_half.to_integer::<u64>(),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    neg_half.to_integer::<i64>(),
    Err(DynamicDecimalError::Inexact)
  );
  let over_inexact = G18::parse("300.5").unwrap();
  assert_eq!(
    over_inexact.to_integer::<u8>(),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn binary_float_and_f64_exact_shortest_and_rounded_bridges() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G750 = DynamicDecimal<U750, Growable>;
  type G751 = DynamicDecimal<U751, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Smallest positive f64 (2^-1074) imports exactly as 5^1074 @ 1074 (751 digits).
  let min_sub = f64::from_bits(1);
  let exact_sub = G4096::exact_from_f64(min_sub).unwrap();
  assert_eq!(exact_sub.scale(), 1074);
  let five_1074 = BigUint::from(5_u32).pow(1074);
  assert_eq!(exact_sub.to_string(), format!("{five_1074}e-1074"));
  assert_eq!(
    exact_sub.exact_to_f64().unwrap().to_bits(),
    min_sub.to_bits()
  );
  assert_eq!(
    exact_sub.shortest_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );

  // Tight capacity boundary: U751 succeeds, U750 rejects before allocating digits.
  assert!(G751::exact_from_f64(min_sub).is_ok());
  assert_eq!(
    G750::exact_from_f64(min_sub),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Shortest f64 round-trip including trailing zeros ignored on shortest_to_f64.
  let short_01 = G4096::shortest_from_f64(0.1_f64).unwrap();
  assert_eq!(short_01.to_string(), "0.1");
  assert_eq!(
    short_01.shortest_to_f64().unwrap().to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(short_01.exact_to_f64(), Err(DynamicDecimalError::Inexact));
  let padded_01 = G4096::parse(&format!("0.1{}", "0".repeat(500))).unwrap();
  assert_eq!(
    padded_01.shortest_to_f64().unwrap().to_bits(),
    0.1_f64.to_bits()
  );

  // Non-finite rejected; -0.0 becomes unsigned zero preserving requested scale on round_from.
  for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
    assert_eq!(
      G4096::exact_from_f64(bad),
      Err(DynamicDecimalError::NotFinite)
    );
    assert_eq!(
      G4096::shortest_from_f64(bad),
      Err(DynamicDecimalError::NotFinite)
    );
    assert_eq!(
      G4096::round_from_f64(bad, 2, RoundingMode::HalfEven),
      Err(DynamicDecimalError::NotFinite)
    );
  }
  let nz_exact = G4096::exact_from_f64(-0.0_f64).unwrap();
  assert!(nz_exact.is_zero() && !nz_exact.is_negative() && nz_exact.scale() == 0);
  let nz_round = G4096::round_from_f64(-0.0_f64, 6, RoundingMode::HalfEven).unwrap();
  assert!(nz_round.is_zero() && nz_round.scale() == 6);
  assert_eq!(
    nz_exact.exact_to_f64().unwrap().to_bits(),
    0.0_f64.to_bits()
  );

  // BinaryFloat generic bridge with f128 (exact, shortest, and rounded).
  let q_val: f128 = "0.125".parse().unwrap();
  let g_q = G4096::exact_from_float(q_val).unwrap();
  assert_eq!(g_q.to_string(), "0.125");
  assert_eq!(g_q.exact_to_float::<f128>().unwrap(), q_val);
  assert_eq!(g_q.shortest_to_float::<f128>().unwrap(), q_val);
  assert_eq!(
    g_q.round_to_float::<f128>(RoundingMode::HalfEven).unwrap(),
    q_val
  );
  let q_tenth: f128 = "0.1".parse().unwrap();
  let q_short = G4096::shortest_from_float(q_tenth).unwrap();
  assert_eq!(q_short.shortest_to_float::<f128>().unwrap(), q_tenth);
  let q_neg_half: f128 = "-0.5".parse().unwrap();
  assert_eq!(
    G4096::round_from_float(q_neg_half, 0, RoundingMode::HalfUp)
      .unwrap()
      .to_string(),
    "-1"
  );
  // f128::MIN_POSITIVE_SUBNORMAL (2^-16494) needs 11,530 digits -> OutOfRange in G4096,
  // Ok in DynamicDecimal<U16384, Growable> and round-trips exactly.
  assert_eq!(
    G4096::exact_from_float(f128::MIN_POSITIVE_SUBNORMAL),
    Err(DynamicDecimalError::OutOfRange)
  );
  type G16384 = DynamicDecimal<karat::typenum::U16384, Growable>;
  let sub128 = G16384::exact_from_float(f128::MIN_POSITIVE_SUBNORMAL).unwrap();
  assert_eq!(sub128.scale(), 16_494);
  assert_eq!(
    sub128.exact_to_float::<f128>().unwrap().to_bits(),
    f128::MIN_POSITIVE_SUBNORMAL.to_bits()
  );

  // Differential parity against fixed D18 on round_from_f64 and round_to_f64.
  for &(x, scale) in &[(0.1_f64, 4), (-2.5, 0), (1e-20, 2), (12345.6789, 2)] {
    for mode in [
      RoundingMode::Up,
      RoundingMode::Down,
      RoundingMode::HalfEven,
      RoundingMode::HalfUp,
    ] {
      assert_eq!(
        G18::round_from_f64(x, scale, mode).map(|v| (v.to_string(), v.scale())),
        D18::round_from_f64(x, scale, mode).map(|v| (v.to_string(), v.scale())),
      );
    }
  }
  // Overflow on export to f64.
  let huge = G4096::parse("1e500").unwrap();
  assert_eq!(
    huge.round_to_f64(RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(huge.exact_to_f64(), Err(DynamicDecimalError::OutOfRange));
  assert_eq!(huge.shortest_to_f64(), Err(DynamicDecimalError::OutOfRange));

  // D = 1 float overflow boundary.
  assert_eq!(
    G1::exact_from_f64(10.0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(G1::exact_from_f64(9.0).unwrap().to_string(), "9");
}
