//! Integration tests for exact multiplication, single-rounded multiplication, nonnegative integer
//! powers, and rounding on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use core::num::NonZeroU32;

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  traits::VariableScale,
  typenum::{U1, U2, U18, U38, U76, U308, U309, U4096, U1048576},
};
use num_bigint::{BigInt, BigUint};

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

/// Returns a pseudo-random number of `len` words, and moves `state` on.
fn pseudo_random(state: &mut u64, len: usize) -> BigUint {
  (0..len).fold(BigUint::ZERO, |number, _| {
    *state = state
      .wrapping_mul(0x5851_f42d_4c95_7f2d)
      .wrapping_add(0x1405_7b7e_f767_814f);
    (number << 64_u32) + *state
  })
}

fn value_of<T: VariableScale>(magnitude: &BigUint, negative: bool, scale: i32) -> T {
  T::from_le_words(&magnitude.to_u64_digits(), negative, scale).unwrap()
}

fn parts_of<T: VariableScale>(value: &T) -> (bool, BigUint, i32) {
  let mut words = vec![0_u64; value.magnitude_len()];
  value.copy_magnitude_to(&mut words).unwrap();
  let magnitude = words
    .iter()
    .rev()
    .fold(BigUint::ZERO, |number, &word| (number << 64_u32) + word);
  (value.is_negative(), magnitude, value.scale())
}

/// Returns the parts of a result, or the refusal of one that has more than `digits` digits.
fn expected_parts(
  negative: bool,
  magnitude: &BigUint,
  scale: i32,
  digits: u32,
) -> Result<(bool, BigUint, i32), DynamicDecimalError> {
  if *magnitude >= BigUint::from(10_u32).pow(digits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((negative && magnitude.bits() != 0, magnitude.clone(), scale))
}

/// Cuts the last `cut` digits of `magnitude` and rounds by what they read.
fn round_digits(negative: bool, magnitude: &BigUint, cut: usize, mode: RoundingMode) -> BigUint {
  let width = cut + 1;
  let text = format!("{magnitude:0width$}");
  let (kept, rest) = text.split_at(text.len() - cut);
  let half = format!("5{}", "0".repeat(cut - 1));
  let last = kept.as_bytes()[kept.len() - 1] - b'0';
  let up = match mode {
    _ if rest.bytes().all(|digit| digit == b'0') => false,
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::HalfUp => rest >= half.as_str(),
    RoundingMode::HalfDown => rest > half.as_str(),
    RoundingMode::HalfEven => rest > half.as_str() || (rest == half && last % 2 == 1),
    RoundingMode::Up05 => last % 5 == 0,
  };
  kept.parse::<BigUint>().unwrap() + u32::from(up)
}

/// Checks `a * b` in both orders and with both signs.
#[inline(never)]
fn check_product<T: VariableScale>(a: &BigUint, b: &BigUint) {
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, negative, 3), value_of(b, false, -2));
    let expected = expected_parts(negative, &(a * b), 1, T::DIGITS);
    let got = x.try_mul(&y).map(|product| parts_of(&product));
    assert_eq!(got, expected, "{x:?} * {y:?}");
    let got = y.try_mul(&x).map(|product| parts_of(&product));
    assert_eq!(got, expected, "{y:?} * {x:?}");
  }
}

/// Checks `a * b` without its last `cut` digits in every mode, or with zeros where `cut` is
/// negative, with both signs.
#[inline(never)]
fn check_rounded_product<T: VariableScale>(a: &BigUint, b: &BigUint, cut: i32) {
  let (product, scale) = (a * b, 1 - cut);
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, negative, 3), value_of(b, false, -2));
    for mode in ALL_MODES {
      let magnitude = if cut > 0 {
        round_digits(negative, &product, cut as usize, mode)
      } else {
        &product * BigUint::from(10_u32).pow(cut.unsigned_abs())
      };
      let expected = expected_parts(negative, &magnitude, scale, T::DIGITS);
      let got = x
        .mul_round(&y, scale, mode)
        .map(|product| parts_of(&product));
      assert_eq!(got, expected, "{x:?} * {y:?} at {scale}, {mode}");
    }
  }
}

/// Checks `base^exponent` with both signs.
#[inline(never)]
fn check_power<T: VariableScale>(base: &BigUint, exponent: u32) {
  let power = base.pow(exponent);
  for negative in [false, true] {
    let x: T = value_of(base, negative, 2);
    let negative = negative && exponent % 2 == 1;
    let expected = expected_parts(negative, &power, 2 * exponent as i32, T::DIGITS);
    let got = x.try_pow(exponent).map(|power| parts_of(&power));
    assert_eq!(got, expected, "{x:?}^{exponent}");
  }
}

/// Products of up to seventeen words are computed on the stack, and longer ones in the block of
/// the result.
#[test]
fn products_of_every_length_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let lens: &[usize] = if cfg!(miri) {
    &[1, 16]
  } else {
    &[1, 2, 8, 9, 16, 17, 36]
  };
  let mut state = 1_u64;
  for &a_len in lens {
    for &b_len in lens {
      let a = pseudo_random(&mut state, a_len);
      let b = pseudo_random(&mut state, b_len);
      check_product::<G4096>(&a, &b);
      // Zeros, some of the digits, all of them, and more.
      let digits = (&a * &b).to_string().len() as i32;
      for cut in [-20, -1, 0, 1, 19, 20, 38, 39] {
        check_rounded_product::<G4096>(&a, &b, cut);
      }
      for cut in digits - 1..=digits + 3 {
        check_rounded_product::<G4096>(&a, &b, cut);
      }
    }
  }

  let one = BigUint::from(1_u32);
  // One word less than the factors have together.
  for bits in [0_u32, 64, 1024] {
    let power = &one << bits;
    for cut in [-1, 0] {
      check_rounded_product::<G4096>(&power, &power, cut);
    }
  }
  // Nearly one unit. All numbers of 93 bits have 28 digits, and all of 485 bits have 146.
  for (bits, digits) in [(93_u32, 28), (485, 146)] {
    let most = (&one << bits) - 1_u32;
    check_rounded_product::<G4096>(&most, &most, 2 * digits);
  }
  // As many bits as a tenth of a unit, and one more.
  for digits in [0_u32, 1, 18, 19, 38, 200] {
    let power = &one << BigUint::from(10_u32).pow(digits).bits();
    check_rounded_product::<G4096>(&(&power - 1_u32), &one, digits as i32 + 1);
    check_rounded_product::<G4096>(&power, &one, digits as i32 + 1);
  }
}

/// Halves, and products one unit to either side of them, far below the last digit that stays.
#[test]
fn halves_of_products_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let cuts: &[u32] = if cfg!(miri) {
    &[1, 39]
  } else {
    &[1, 2, 19, 20, 38, 39, 400]
  };
  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let long = pseudo_random(&mut 2, 17);
  for &cut in cuts {
    let half = ten.pow(cut - 1) * 5_u32;
    for whole in [0_u32, 1, 4, 5, 10]
      .map(BigUint::from)
      .iter()
      .chain([&long])
    {
      // An odd multiple of a half.
      let odd = whole * 2_u32 + 1_u32;
      check_rounded_product::<G4096>(&half, &odd, cut as i32);
      let product = &half * odd;
      check_rounded_product::<G4096>(&(&product - 1_u32), &one, cut as i32);
      check_rounded_product::<G4096>(&one, &(product + 1_u32), cut as i32);
    }
  }
}

/// A short power is computed on the stack, and one of more than about seventeen words in a block.
/// Here the powers, or the squares before the last product, have about as many.
#[test]
fn powers_of_every_length_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let one = BigUint::from(1_u32);
  let (lens, exponents): (&[u32], &[u32]) = if cfg!(miri) {
    (&[18], &[3, 8])
  } else {
    (&[16, 17, 18, 19], &[2, 3, 4, 7, 8, 15, 16, 31, 32])
  };
  for &len in lens {
    for &exponent in exponents {
      for bits in [64 * len / exponent, 64 * len / (exponent - 1)] {
        check_power::<G4096>(&((&one << bits) - 1_u32), exponent);
        check_power::<G4096>(&((&one << (bits - 1)) + 1_u32), exponent);
      }
    }
  }
  check_power::<G4096>(&BigUint::from(2_u32), 1000);
  check_power::<G4096>(&BigUint::from(105_u32), 20);
}

/// Checks `magnitude` without its last `cut` digits in every mode and exactly, or with zeros where
/// `cut` is negative, with both signs.
#[inline(never)]
fn check_rescaled<T: VariableScale>(magnitude: &BigUint, cut: i32) {
  let (unit, scale) = (BigUint::from(10_u32).pow(cut.unsigned_abs()), 3 - cut);
  for negative in [false, true] {
    let x: T = value_of(magnitude, negative, 3);
    for mode in ALL_MODES {
      let rounded = if cut > 0 {
        round_digits(negative, magnitude, cut as usize, mode)
      } else {
        magnitude * &unit
      };
      let expected = expected_parts(negative, &rounded, scale, T::DIGITS);
      let got = x.rescale(scale, mode).map(|value| parts_of(&value));
      assert_eq!(got, expected, "{x:?} at {scale}, {mode}");
    }
    let expected = if cut <= 0 {
      expected_parts(negative, &(magnitude * &unit), scale, T::DIGITS)
    } else if (magnitude % &unit).bits() == 0 {
      expected_parts(negative, &(magnitude / &unit), scale, T::DIGITS)
    } else {
      Err(DynamicDecimalError::Inexact)
    };
    let got = x.rescale_exact(scale).map(|value| parts_of(&value));
    assert_eq!(got, expected, "{x:?} at {scale}");
  }
}

/// Checks products, powers and zeros next to `10^DIGITS`, and others with its bit length. `DIGITS`
/// is even.
#[inline(never)]
fn check_results_at_the_limit<T: VariableScale>() {
  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let (limit, root) = (ten.pow(T::DIGITS), ten.pow(T::DIGITS / 2));

  // `10^DIGITS - 1`, `10^DIGITS`, and a hundredth of it to either side.
  check_product::<T>(&(&root - 1_u32), &(&root + 1_u32));
  check_product::<T>(&root, &root);
  for near in [99_u32, 101] {
    check_product::<T>(&(&root / 100_u32 * near), &root);
  }
  let factor = pseudo_random(&mut 3, 1);
  let other = &limit / &factor;
  check_product::<T>(&factor, &other);
  check_product::<T>(&factor, &(other + 1_u32));

  check_power::<T>(&ten, T::DIGITS - 1);
  check_power::<T>(&ten, T::DIGITS);
  for exponent in [2, 3, 5, 8, 37] {
    let root = limit.nth_root(exponent);
    check_power::<T>(&(&root - 1_u32), exponent);
    check_power::<T>(&root, exponent);
    check_power::<T>(&(root + 1_u32), exponent);
  }

  // `10^DIGITS` and one unit less, without a cut and with a zero that is cut. Like 4 and 25, the
  // factors of the first have no more digits together than their product.
  for cut in [0, 1] {
    let (four, zeros) = (&root / 5_u32 * 2_u32, ten.pow(cut));
    check_rounded_product::<T>(&four, &(&root / 2_u32 * 5_u32 * &zeros), cut as i32);
    check_rounded_product::<T>(&(&limit - 1_u32), &zeros, cut as i32);
  }
  // Nines alone, which rounding carries to `10^DIGITS`.
  for cut in [2, T::DIGITS - 2] {
    let root = ten.pow((T::DIGITS + cut) / 2);
    check_rounded_product::<T>(&(&root - 1_u32), &(&root + 1_u32), cut as i32);
  }
  // Zeros up to the last digit that fits, and to the next one.
  let zeros = T::DIGITS as i32 - 7;
  check_rounded_product::<T>(&(ten.pow(7) - 1_u32), &one, -zeros);
  check_rounded_product::<T>(&ten.pow(7), &one, -zeros);
  check_rounded_product::<T>(&ten.pow(3), &ten.pow(4), -zeros);
  // The product of two factors of four digits has seven, which fit above the zeros, or eight.
  for factor in [3162_u32, 3163] {
    let factor = BigUint::from(factor);
    check_rounded_product::<T>(&factor, &factor, -zeros);
  }
  check_rescaled::<T>(&(ten.pow(7) - 1_u32), -zeros);
  check_rescaled::<T>(&ten.pow(7), -zeros);
  check_rescaled::<T>(&one, -zeros - 7);
}

#[test]
fn results_at_the_limit_agree_with_exact_integers() {
  check_results_at_the_limit::<DynamicDecimal<U38, Growable>>();
  if !cfg!(miri) {
    check_results_at_the_limit::<DynamicDecimal<U308, Growable>>();
    check_results_at_the_limit::<DynamicDecimal<U4096, Growable>>();
  }
}

/// A product that is too long for its zeros does not get them. Here these are more than a million.
#[test]
fn a_product_with_too_many_zeros_is_refused() {
  let nine = DynamicDecimal::<U1048576, Growable>::parse("9").unwrap();
  let refused = nine.mul_round(&nine, 1_048_575, RoundingMode::HalfEven);
  assert_eq!(refused, Err(DynamicDecimalError::OutOfRange));
}

/// Checks the first `digits` digits of `magnitude` in every mode, with both signs.
#[inline(never)]
fn check_significant<T: VariableScale>(magnitude: &BigUint, digits: u32) {
  let limit = BigUint::from(10_u32).pow(digits);
  let cut = (magnitude.to_string().len() as u32).saturating_sub(digits);
  for negative in [false, true] {
    let x: T = value_of(magnitude, negative, 3);
    for mode in ALL_MODES {
      let (mut rounded, mut scale) = (magnitude.clone(), 3);
      if cut > 0 {
        rounded = round_digits(negative, magnitude, cut as usize, mode);
        scale -= cut as i32;
      }
      if rounded == limit {
        rounded /= 10_u32;
        scale -= 1;
      }
      let expected = expected_parts(negative, &rounded, scale, T::DIGITS);
      let got = x
        .round_significant(NonZeroU32::new(digits).unwrap(), mode)
        .map(|value| parts_of(&value));
      assert_eq!(got, expected, "{digits} digits of {x:?}, {mode}");
    }
  }
}

#[test]
fn rounded_digits_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let (lens, cuts): (&[usize], &[u32]) = if cfg!(miri) {
    (&[1, 17], &[1, 20])
  } else {
    (&[1, 2, 16, 17, 40], &[1, 18, 19, 20, 38, 39])
  };
  let mut state = 4_u64;
  for &len in lens {
    let value = pseudo_random(&mut state, len);
    let digits = value.to_string().len() as u32;
    // Some of the digits, all of them, and more.
    for cut in cuts.iter().copied().chain(digits - 1..=digits + 2) {
      check_rescaled::<G4096>(&value, cut as i32);
      check_significant::<G4096>(&value, cut);
    }
    // Whole numbers of ones in binary, which a carry makes a word longer.
    let whole = (&one << (64 * len)) - 1_u32;
    for &cut in cuts {
      let unit = ten.pow(cut);
      let half = &unit / 2_u32;
      for rest in [
        BigUint::ZERO,
        one.clone(),
        &half - 1_u32,
        half.clone(),
        &half + 1_u32,
        &unit - 1_u32,
      ] {
        check_rescaled::<G4096>(&(&whole * &unit + rest), cut as i32);
      }
    }
  }
}

/// Nines carry to a power of ten. `10^693` is the last one that is compared on the stack.
#[test]
fn rounded_nines_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let lens: &[u32] = if cfg!(miri) {
    &[2, 40]
  } else {
    &[2, 19, 20, 39, 309, 693, 694, 695, 2000, 4096]
  };
  for &len in lens {
    let nines = BigUint::from(10_u32).pow(len) - 1_u32;
    for digits in [1, 2, 19, 20, 38, 693, 694, len - 1, len, len + 1] {
      check_significant::<G4096>(&nines, digits);
    }
    for cut in [1, len - 1, len, len + 1] {
      check_rescaled::<G4096>(&nines, cut as i32);
    }
  }
}

/// Checks `x` and `-x` in every mode at the scale at which `digits` digits stay. `exact` is
/// `x * 10^1074`.
#[inline(never)]
fn check_rounded_float<T: VariableScale>(x: f64, exact: &BigUint, digits: i32) {
  let cut = exact.to_string().len() as i32 - digits;
  let scale = 1074 - cut;
  for (x, negative) in [(x, false), (-x, true)] {
    for mode in ALL_MODES {
      let rounded = if cut > 0 {
        round_digits(negative, exact, cut as usize, mode)
      } else {
        exact * BigUint::from(10_u32).pow(cut.unsigned_abs())
      };
      let expected = expected_parts(negative, &rounded, scale, T::DIGITS);
      let got = T::round_from_f64(x, scale, mode).map(|value| parts_of(&value));
      assert_eq!(got, expected, "{x:e} at {scale}, {mode}");
    }
  }
}

/// Floats with zeros behind their digits, with digits that are cut, and with nines, which carry to
/// a number of three digits where two fit.
#[test]
fn rounded_floats_agree_with_exact_integers() {
  type G2 = DynamicDecimal<U2, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  let floats: &[f64] = if cfg!(miri) {
    &[99.96, 5e-324]
  } else {
    &[
      0.25,
      0.5,
      1.0,
      2.5,
      99.5,
      99.96,
      1e22,
      1e23,
      123_456_789.125,
      f64::EPSILON,
      f64::MAX,
      f64::MIN_POSITIVE,
      5e-324,
    ]
  };
  for &x in floats {
    // No `f64` has more digits behind the point.
    let text = format!("{x:.1074}");
    let exact: BigUint = text.replace('.', "").parse().unwrap();
    for digits in [-1, 0, 1, 2, 3, 20, 400, 800] {
      check_rounded_float::<G2>(x, &exact, digits);
      check_rounded_float::<G4096>(x, &exact, digits);
    }
    let value = G4096::exact_from_f64(x).unwrap();
    let (_, places) = text.trim_end_matches('0').split_once('.').unwrap();
    assert_eq!(value.scale(), places.len() as i32, "{x:e}");
    assert_eq!(value, value_of::<G4096>(&exact, false, 1074), "{x:e}");
  }

  // The ends of the scales.
  let least = G4096::round_from_f64(f64::MAX, i32::MIN, RoundingMode::Up).unwrap();
  assert_eq!(parts_of(&least), (false, BigUint::from(1_u32), i32::MIN));
  assert_eq!(
    G4096::round_from_f64(5e-324, i32::MAX, RoundingMode::Down),
    Err(DynamicDecimalError::OutOfRange)
  );
}
