//! Integration tests for exact multiplication, single-rounded multiplication, and nonnegative
//! integer powers on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  typenum::{U1, U18, U76, U309, U4096},
};
use num_bigint::BigInt;

const ALL_MODES: [RoundingMode; 8] = [
  RoundingMode::Up,
  RoundingMode::Down,
  RoundingMode::Ceiling,
  RoundingMode::Floor,
  RoundingMode::HalfUp,
  RoundingMode::HalfDown,
  RoundingMode::HalfEven,
  RoundingMode::Up05,
];

#[test]
fn wide_4096_digit_product_and_cap_boundaries() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // 2048-digit * 2048-digit product fitting exactly inside 4096 digits.
  let a_str = format!("2{}.1", "3".repeat(2046)); // 2048 digits, scale 1
  let b_str = format!("-3{}.7", "4".repeat(2046)); // 2048 digits, scale 1
  let a = G4096::parse(&a_str).unwrap();
  let b = G4096::parse(&b_str).unwrap();
  let prod = a.try_mul(&b).unwrap();
  assert_eq!(prod.scale(), 2);
  assert!(prod.is_negative());

  let a_big: BigInt = a_str.replace('.', "").parse().unwrap();
  let b_big: BigInt = b_str.replace('.', "").parse().unwrap();
  let expected_big = a_big * b_big;
  let expected_digits = expected_big.to_string();
  let (sign, mag) = match expected_digits.strip_prefix('-') {
    Some(rest) => ("-", rest),
    None => ("", expected_digits.as_str()),
  };
  let (int_part, frac_part) = mag.split_at(mag.len() - 2);
  let expected_text = format!("{sign}{int_part}.{frac_part}");
  assert_eq!(prod.to_string(), expected_text);

  // Overflow past 4096 digits is refused cleanly.
  let big_a = G4096::parse(&"9".repeat(2049)).unwrap();
  let big_b = G4096::parse(&"9".repeat(2049)).unwrap();
  assert_eq!(big_a.try_mul(&big_b), Err(DynamicDecimalError::OutOfRange));
  assert_eq!(big_a.checked_mul(&big_b), None);

  // Exact D = 1 boundaries: 3 * 3 = 9 ok, 3 * 4 = 12 OutOfRange.
  assert_eq!(
    G1::parse("3")
      .unwrap()
      .try_mul(&G1::parse("3").unwrap())
      .unwrap()
      .to_string(),
    "9"
  );
  assert_eq!(
    G1::parse("3").unwrap().try_mul(&G1::parse("4").unwrap()),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Scale overflow checked even when multiplying by zero.
  let z_max = G309::parse("0e-2147483647").unwrap();
  let one_fine = G309::parse("0.1").unwrap();
  assert_eq!(
    z_max.try_mul(&one_fine),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  let z_min = G309::parse("0e2147483648").unwrap();
  let ten = G309::parse("1e1").unwrap();
  assert_eq!(
    z_min.try_mul(&ten),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
}

#[test]
fn mul_round_matches_fixed_and_survives_exact_scale_overflow() {
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Differential parity against fixed D18 and D76 across all 8 rounding modes.
  let pairs = [
    ("123456789012.345", "98765432109.875", 2),
    ("-2.5", "0.5", 1),
    ("5.1", "1.0", 0),
    ("0.0001", "0.0001", 2),
    ("-0.0001", "0.0001", 2),
  ];
  for &(a, b, target) in &pairs {
    let fa = D18::parse(a).unwrap();
    let fb = D18::parse(b).unwrap();
    let ga = G18::parse(a).unwrap();
    let gb = G18::parse(b).unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        ga.mul_round(&gb, target, mode)
          .map(|v| (v.to_string(), v.scale())),
        fa.mul_round(&fb, target, mode)
          .map(|v| (v.to_string(), v.scale())),
        "{a} * {b} -> {target} {mode}"
      );
    }
  }

  // Exact product exceeds D76 (two 60-digit factors -> 120-digit product) yet mul_round succeeds.
  let a60 = format!("1{}.5", "2".repeat(58));
  let b60 = format!("3{}.5", "4".repeat(58));
  let fa76 = D76::parse(&a60).unwrap();
  let fb76 = D76::parse(&b60).unwrap();
  let ga76 = G76::parse(&a60).unwrap();
  let gb76 = G76::parse(&b60).unwrap();
  for mode in ALL_MODES {
    assert_eq!(
      ga76
        .mul_round(&gb76, -50, mode)
        .map(|v| (v.to_string(), v.scale())),
      fa76
        .mul_round(&fb76, -50, mode)
        .map(|v| (v.to_string(), v.scale())),
      "wide mul_round {mode}"
    );
  }

  // Exact scale s + t overflows i32 (i32::MAX + i32::MAX), but rounding to 0 succeeds via tiny path.
  let tiny_a = G4096::parse("1e-2147483647").unwrap();
  let tiny_b = G4096::parse("-1e-2147483647").unwrap();
  assert_eq!(
    tiny_a.try_mul(&tiny_b),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(
    tiny_a
      .mul_round(&tiny_b, 0, RoundingMode::Floor)
      .unwrap()
      .to_string(),
    "-1"
  );
  assert_eq!(
    tiny_a
      .mul_round(&tiny_b, 0, RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0"
  );
  assert_eq!(
    tiny_a
      .mul_round(&tiny_b, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0"
  );
}

#[test]
fn powers_shortcuts_extremes_and_bigint_oracle() {
  type G76 = DynamicDecimal<U76, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // 0^0 == 1 @ 0, even at extreme scales.
  let z_max = G4096::parse("0e-2147483647").unwrap();
  let z0 = z_max.try_pow(0).unwrap();
  assert_eq!(z0.scale(), 0);
  assert_eq!(z0.to_string(), "1");

  // Zero preserves n * scale and rejects scale overflow.
  let z3 = G4096::parse("0.000").unwrap();
  assert_eq!(z3.try_pow(5).unwrap().scale(), 15);
  assert_eq!(z_max.try_pow(2), Err(DynamicDecimalError::ScaleOutOfRange));

  // ±1 shortcuts handle u32::MAX exponent without iterating, preserving sign parity and scale.
  let neg_one = G4096::parse("-1").unwrap();
  assert_eq!(neg_one.try_pow(u32::MAX).unwrap().to_string(), "-1");
  assert_eq!(neg_one.try_pow(u32::MAX - 1).unwrap().to_string(), "1");
  let one_s1 = G4096::parse("0.1").unwrap();
  assert_eq!(one_s1.try_pow(i32::MAX as u32).unwrap().scale(), i32::MAX);
  assert_eq!(
    one_s1.try_pow(i32::MAX as u32 + 1),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Huge unchecked exponent on |c| >= 2 fails OutOfRange immediately.
  let two = G4096::parse("2").unwrap();
  assert_eq!(two.try_pow(u32::MAX), Err(DynamicDecimalError::OutOfRange));
  assert_eq!(two.checked_pow(u32::MAX), None);

  // Exact power crossing 309+ digits verified against BigInt: (-7)^500 has 423 digits at scale
  // 1000 (> max(38, 423 + 6)), so Display formats it in compact exponent notation.
  let base = G4096::parse("-0.07").unwrap();
  let p500 = base.try_pow(500).unwrap();
  assert_eq!(p500.scale(), 1000);
  assert!(!p500.is_negative());
  let expected = BigInt::from(-7_i32).pow(500);
  let exp_str = expected.to_string();
  let expected_dec = format!("{exp_str}e-1000");
  assert_eq!(p500.to_string(), expected_dec);

  // Exact parity against fixed D76.
  let f_base = D76::parse("-1.25").unwrap();
  let g_base = G76::parse("-1.25").unwrap();
  for exp in [0_u32, 1, 2, 3, 7, 15, 30, 35] {
    assert_eq!(
      g_base.try_pow(exp).map(|v| (v.to_string(), v.scale())),
      f_base.try_pow(exp).map(|v| (v.to_string(), v.scale())),
      "exp={exp}"
    );
  }

  // Exact cap boundary at D = 309: 10^308 fits (309 digits), 10^309 overflows (310 digits).
  let ten = G309::parse("10").unwrap();
  let p308 = ten.try_pow(308).unwrap();
  assert_eq!(p308.coefficient_digits(), 309);
  assert_eq!(ten.try_pow(309), Err(DynamicDecimalError::OutOfRange));
}
