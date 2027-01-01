//! Integration tests for exact alignment, addition, subtraction, negation, summation, rescaling,
//! and explicit rounding on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use core::num::NonZeroU32;

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  traits::VariableScale,
  typenum::{U1, U2, U18, U19, U38, U76, U309, U400, U4096, U8192, U16384},
};
use num_bigint::{BigInt, BigUint, Sign};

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

fn growable_to_bigint<D>(v: &DynamicDecimal<D, Growable>) -> (BigInt, i32)
where
  DynamicDecimal<D, Growable>: core::fmt::Display,
{
  let s = v.to_string();
  let mut parts = s.split('e');
  let mant = parts.next().unwrap();
  let exp: i32 = parts.next().map_or(0, |e| e.parse().unwrap());
  let (int_part, frac_part) = match mant.split_once('.') {
    Some((i, f)) => (i, f),
    None => (mant, ""),
  };
  let coeff: BigInt = format!("{int_part}{frac_part}").parse().unwrap();
  let scale = frac_part.len() as i32 - exp;
  (coeff, scale)
}

#[test]
fn word_boundary_carry_and_d4096_gap_cancellation() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Cross a 64-bit word boundary: (2^64 - 1) + 1 = 2^64.
  let max_u64 = G4096::from_le_words(&[u64::MAX], false, 0).unwrap();
  let one = G4096::one();
  let sum = max_u64.try_add(&one).unwrap();
  assert_eq!(sum.magnitude_len(), 2);
  let mut words = [0_u64; 2];
  assert_eq!(sum.copy_magnitude_to(&mut words), Ok(2));
  assert_eq!(words, [0, 1]);
  assert_eq!(sum.to_string(), "18446744073709551616");

  // Carry across multiple all-ones words.
  let all_ones = G4096::from_le_words(&[u64::MAX; 5], false, 3).unwrap();
  let carried = all_ones
    .try_add(&G4096::from_le_words(&[1], false, 3).unwrap())
    .unwrap();
  assert_eq!(carried.magnitude_len(), 6);
  let mut w6 = [0_u64; 6];
  assert_eq!(carried.copy_magnitude_to(&mut w6), Ok(6));
  assert_eq!(w6, [0, 0, 0, 0, 0, 1]);

  // Borrow back across all 5 words restores [u64::MAX; 5].
  let back = carried
    .try_sub(&G4096::from_le_words(&[1], false, 3).unwrap())
    .unwrap();
  assert_eq!(back, all_ones);
  assert_eq!(back.magnitude_len(), 5);

  // At D = 4096, add 1 @ -4096 to -(10^4096 - 1) @ 0 to get 1 @ 0, and reject gap 4097.
  let a = G4096::parse("1e4096").unwrap();
  let neg_m = G4096::parse(&format!("-{}", "9".repeat(4096))).unwrap();
  let cancelled = a.try_add(&neg_m).unwrap();
  assert_eq!(cancelled.scale(), 0);
  assert_eq!(cancelled.to_string(), "1");
  assert_eq!(
    a.try_sub(&neg_m.try_neg().unwrap()).unwrap().to_string(),
    "1"
  );

  let gap_4097 = G4096::parse("1e4097").unwrap();
  assert_eq!(
    gap_4097.try_add(&neg_m),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(gap_4097.checked_add(&neg_m), None);
}

#[test]
fn add_sub_neg_abs_sum_edges_and_fixed_parity() {
  type G2 = DynamicDecimal<U2, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;

  // D = 2 contract: 9.9 + 0.1 fails, 1e2 - 99 succeeds, zero participates in scale.
  assert_eq!(
    G2::parse("9.9")
      .unwrap()
      .try_add(&G2::parse("0.1").unwrap()),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    G2::parse("1e2")
      .unwrap()
      .try_sub(&G2::parse("99").unwrap())
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(
    G2::parse("1e2").unwrap().try_add(&G2::zero()),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Negation, abs, and zero scaling.
  let neg = G18::parse("-12.3400").unwrap();
  assert_eq!(neg.try_neg().unwrap().to_string(), "12.3400");
  assert_eq!(neg.checked_neg().unwrap().to_string(), "12.3400");
  assert_eq!(neg.abs().to_string(), "12.3400");
  let z_ext = G18::parse("0e-2147483647").unwrap();
  assert_eq!(z_ext.try_neg().unwrap().scale(), i32::MAX);
  assert_eq!(z_ext.abs().scale(), i32::MAX);
  assert!(!z_ext.try_neg().unwrap().is_negative());

  // Empty sum is 0 @ 0; prefix failure stops at first bad prefix.
  let empty = G2::try_sum(core::iter::empty::<G2>()).unwrap();
  assert!(empty.is_zero());
  assert_eq!(empty.scale(), 0);
  assert_eq!(
    G2::try_sum([
      G2::parse("50").unwrap(),
      G2::parse("50").unwrap(),
      G2::parse("-10").unwrap(),
    ]),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Differential check against D76 across signed mixed-scale inputs.
  let inputs = [
    "0",
    "0.000",
    "123456789012345678901234567890.1234",
    "-98765432109876543210987654321.5",
    "0.00000000000000000001",
    "-0.00000000000000000001",
  ];
  for &a in &inputs {
    for &b in &inputs {
      let fa = D76::parse(a).unwrap();
      let fb = D76::parse(b).unwrap();
      let ga = G76::parse(a).unwrap();
      let gb = G76::parse(b).unwrap();
      assert_eq!(
        ga.try_add(&gb).map(|v| (v.to_string(), v.scale())),
        fa.try_add(&fb).map(|v| (v.to_string(), v.scale())),
        "{a} + {b}"
      );
      assert_eq!(
        ga.try_sub(&gb).map(|v| (v.to_string(), v.scale())),
        fa.try_sub(&fb).map(|v| (v.to_string(), v.scale())),
        "{a} - {b}"
      );
    }
  }
  let f_sum = D76::try_sum(inputs.iter().map(|s| D76::parse(s).unwrap())).unwrap();
  let g_sum = G76::try_sum(inputs.iter().map(|s| G76::parse(s).unwrap())).unwrap();
  assert_eq!(g_sum.to_string(), f_sum.to_string());
  assert_eq!(g_sum.scale(), f_sum.scale());
}

/// Sums, differences and comparisons at two scales give what exact integers give, on both sides of
/// sixteen words and of the budget.
#[test]
fn sums_and_comparisons_agree_with_exact_integers() {
  macro_rules! check {
    ($digits:ty) => {{
      type G = DynamicDecimal<$digits, Growable>;
      let build = |value: &BigInt, scale: i32| {
        let words = value.magnitude().to_u64_digits();
        G::from_le_words(&words, value.sign() == Sign::Minus, scale)
      };
      let limit = BigInt::from(10_u32).pow(G::DIGITS);
      let exponents: &[u32] = if cfg!(miri) {
        &[64, 1024]
      } else {
        &[64, 128, 960, 1024, 1025, 1088, 1152]
      };
      let gaps: &[u32] = if cfg!(miri) {
        &[0, 19]
      } else {
        &[0, 1, 2, 19, 20, 38, 39, 300]
      };
      let mut values = vec![BigInt::from(0_u32), BigInt::from(1_u32), &limit - 1_u32];
      for &exponent in exponents {
        let power = BigInt::from(1_u32) << exponent;
        values.extend(
          [&power - 1_u32, power]
            .into_iter()
            .filter(|value| *value < limit),
        );
      }
      let signed: Vec<BigInt> = values
        .iter()
        .flat_map(|value| [value.clone(), -value])
        .collect();
      for left in &signed {
        for right in &signed {
          for &gap in gaps {
            let scale = 3 + gap as i32;
            let (a, b) = (build(left, 3).unwrap(), build(right, scale).unwrap());
            let exact = left * BigInt::from(10_u32).pow(gap);
            assert_eq!(a.cmp(&b), exact.cmp(right), "{left} and {right}, {gap}");
            assert_eq!(b.cmp(&a), right.cmp(&exact), "{right} and {left}, {gap}");
            for (result, sum) in [
              (a.try_add(&b), &exact + right),
              (b.try_add(&a), &exact + right),
              (a.try_sub(&b), &exact - right),
              (b.try_sub(&a), right - &exact),
            ] {
              let expected = build(&sum, scale);
              assert_eq!(expected.is_ok(), sum.magnitude() < limit.magnitude());
              assert_eq!(
                result.map(G::into_parts),
                expected.map(G::into_parts),
                "{left} and {right}, {gap}"
              );
            }
            if let Ok(expected) = build(&(&exact + right), scale) {
              let mut assigned = a.clone();
              assigned += &b;
              assert_eq!(
                assigned.into_parts(),
                expected.into_parts(),
                "{left} += {right}, {gap}"
              );
            }
          }
        }
      }
    }};
  }

  check!(U309);
  #[cfg(not(miri))]
  check!(U4096);
}

fn value_of<T: VariableScale>(value: &BigInt, scale: i32) -> T {
  let words = value.magnitude().to_u64_digits();
  T::from_le_words(&words, value.sign() == Sign::Minus, scale).unwrap()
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

/// Checks the sums and the differences of `coarse * 10^gap` and `fine`, in both orders and with
/// both signs of `fine`.
#[inline(never)]
fn check_sums<T: VariableScale>(coarse: &BigInt, fine: &BigInt, gap: u32) {
  let scale = 3 + gap as i32;
  let scaled = coarse * BigInt::from(10_u32).pow(gap);
  let limit = BigUint::from(10_u32).pow(T::DIGITS);
  let x: T = value_of(coarse, 3);
  for fine in [fine.clone(), -fine] {
    let y: T = value_of(&fine, scale);
    for (result, exact) in [
      (x.try_add(&y), &scaled + &fine),
      (y.try_add(&x), &scaled + &fine),
      (x.try_sub(&y), &scaled - &fine),
      (y.try_sub(&x), &fine - &scaled),
    ] {
      let (sign, magnitude) = exact.into_parts();
      let expected = if magnitude < limit {
        Ok((sign == Sign::Minus, magnitude, scale))
      } else {
        Err(DynamicDecimalError::OutOfRange)
      };
      let result = result.map(|sum| parts_of(&sum));
      assert_eq!(result, expected, "{x:?} and {y:?}");
    }
  }
}

/// Checks sums next to `10^DIGITS`. The coarser operand is next to `10^digits` and gets zeros up
/// to that limit, and the finer one is zero, one, or about as long as these zeros.
#[inline(never)]
fn check_sums_at_the_limit<T: VariableScale>(digits: &[u32]) {
  let (one, ten) = (BigInt::from(1_u32), BigInt::from(10_u32));
  let limit = ten.pow(T::DIGITS);
  for &digits in digits {
    let gap = T::DIGITS - digits;
    let (power, zeros) = (ten.pow(digits), ten.pow(gap));
    // The last one of the leading 256 bits.
    let bit = &one << power.bits().saturating_sub(256);
    for coarse in [
      &power - &bit,
      &power - 1_u32,
      power.clone(),
      &power + 1_u32,
      &power + &bit,
    ] {
      for fine in [
        BigInt::ZERO,
        one.clone(),
        &zeros - 1_u32,
        zeros.clone(),
        &zeros + 1_u32,
      ] {
        if coarse < limit && fine < limit {
          check_sums::<T>(&coarse, &fine, gap);
        }
      }
    }
  }
}

#[test]
fn sums_at_the_limit_agree_with_exact_integers() {
  // Sums of more than seventeen words are decided before they are computed, where that is possible.
  let long: &[u32] = if cfg!(miri) {
    &[39]
  } else {
    &[0, 1, 38, 39, 78, 110, 111, 399, 400]
  };
  check_sums_at_the_limit::<DynamicDecimal<U2, Growable>>(&[0, 1, 2]);
  check_sums_at_the_limit::<DynamicDecimal<U400, Growable>>(long);
  if !cfg!(miri) {
    check_sums_at_the_limit::<DynamicDecimal<U19, Growable>>(&[0, 1, 9, 18, 19]);
    check_sums_at_the_limit::<DynamicDecimal<U38, Growable>>(&[0, 1, 18, 19, 20, 37, 38]);
    check_sums_at_the_limit::<DynamicDecimal<U8192, Growable>>(&[78, 4967, 4968]);
    check_sums_at_the_limit::<DynamicDecimal<U16384, Growable>>(&[78]);
  }
}

/// A difference of two values of eighty words can have any length.
#[test]
fn differences_of_long_neighbours_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let one = BigInt::from(1_u32);
  let long = (&one << 5120_u32) / 7_u32;
  let lens: &[u32] = if cfg!(miri) {
    &[64, 1217]
  } else {
    &[1, 64, 1024, 1025, 1216, 1217, 1280, 1281, 2560]
  };
  for &bits in lens {
    check_sums::<G4096>(&(&long + (&one << bits) - 1_u32), &long, 0);
  }
  check_sums::<G4096>(&long, &long, 0);
}

/// The words that a sum lends to its next step can hold the longer sum of the step before.
#[test]
fn a_step_of_a_sum_reads_no_word_of_the_step_before() {
  type G = DynamicDecimal<U4096, Growable>;

  let power = BigInt::from(1_u32) << 600_u32;
  let most = (&power - 1_u32).magnitude().to_u64_digits();
  let sum = G::try_sum([
    G::from_le_words(&most, false, 5).unwrap(),
    G::from_le_words(&[1], false, 5).unwrap(),
    G::from_le_words(&[3], false, 2).unwrap(),
  ]);
  assert_eq!(growable_to_bigint(&sum.unwrap()), (power + 3000_u32, 5));
}

#[test]
fn rescale_rounding_ties_sticky_up05_and_significant_carry() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Exact parity with fixed D18 across all 8 modes on canonical rounding ties and sticky tails.
  let values = [
    "5.5",
    "2.5",
    "1.6",
    "1.1",
    "1.0",
    "0.1",
    "-0.1",
    "-1.0",
    "-1.1",
    "-1.6",
    "-2.5",
    "-5.5",
    "2.5000000000000001",
    "-2.5000000000000001",
    "5.1",
    "-5.1",
    "0.05",
    "-0.05",
  ];
  for &s in &values {
    let f = D18::parse(s).unwrap();
    let g = G18::parse(s).unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        g.round_integer(mode).map(|v| (v.to_string(), v.scale())),
        f.round_integer(mode).map(|v| (v.to_string(), v.scale())),
        "{s} {mode}"
      );
      assert_eq!(
        g.round_dp(1, mode).map(|v| (v.to_string(), v.scale())),
        f.round_dp(1, mode).map(|v| (v.to_string(), v.scale())),
        "dp1 {s} {mode}"
      );
      assert_eq!(
        g.rescale(-1, mode).map(|v| (v.to_string(), v.scale())),
        f.rescale(-1, mode).map(|v| (v.to_string(), v.scale())),
        "s-1 {s} {mode}"
      );
    }
  }

  // Up05: 5.1 -> 6 (catches parity-only rounding).
  assert_eq!(
    G18::parse("5.1")
      .unwrap()
      .round_integer(RoundingMode::Up05)
      .unwrap()
      .to_string(),
    "6"
  );

  // Tie plus deep sticky across >19 dropped digits (chunk boundary 19/20/38).
  for drop_zeros in [18_usize, 19, 20, 38] {
    let exact_tie = format!("2.5{}", "0".repeat(drop_zeros));
    let tie_plus_sticky = format!("2.5{}1", "0".repeat(drop_zeros));
    let v_tie = G4096::parse(&exact_tie).unwrap();
    let v_sticky = G4096::parse(&tie_plus_sticky).unwrap();
    assert_eq!(
      v_tie
        .round_integer(RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      "2"
    );
    assert_eq!(
      v_tie
        .round_integer(RoundingMode::HalfDown)
        .unwrap()
        .to_string(),
      "2"
    );
    assert_eq!(
      v_tie
        .round_integer(RoundingMode::HalfUp)
        .unwrap()
        .to_string(),
      "3"
    );
    assert_eq!(
      v_sticky
        .round_integer(RoundingMode::HalfEven)
        .unwrap()
        .to_string(),
      "3"
    );
    assert_eq!(
      v_sticky
        .round_integer(RoundingMode::HalfDown)
        .unwrap()
        .to_string(),
      "3"
    );
  }

  // Exact rescale: padding and trimming trailing zeros succeed, nonzero loss returns Inexact.
  let x = G309::parse("12.3400").unwrap();
  assert_eq!(x.rescale_exact(2).unwrap().to_string(), "12.34");
  assert_eq!(x.rescale_exact(6).unwrap().to_string(), "12.340000");
  assert_eq!(x.rescale_exact(1), Err(DynamicDecimalError::Inexact));

  // D = 1 carry past 9 overflows on rescale, and drop == len still tests half (0.5 -> 1).
  let nine = G1::parse("9").unwrap();
  assert_eq!(
    nine.rescale(1, RoundingMode::Down),
    Err(DynamicDecimalError::OutOfRange)
  );
  let half = G1::parse("0.5").unwrap();
  assert_eq!(
    half
      .round_integer(RoundingMode::HalfUp)
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(
    half
      .round_integer(RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0"
  );
  let tiny = G1::parse("0.0001").unwrap();
  assert_eq!(
    tiny.round_integer(RoundingMode::Up).unwrap().to_string(),
    "1"
  );
  assert_eq!(
    tiny.round_integer(RoundingMode::Down).unwrap().to_string(),
    "0"
  );

  // round_significant carry to 10^p and i32::MIN scale underflow.
  let nines = G4096::parse("999.9").unwrap();
  let r = nines
    .round_significant(NonZeroU32::new(3).unwrap(), RoundingMode::HalfUp)
    .unwrap();
  assert_eq!(r.to_string(), "100e1");
  assert_eq!(r.scale(), -1);
  assert_eq!(growable_to_bigint(&r), (BigInt::from(100), -1));

  // Scale underflow at i32::MIN when dropping digits or carrying to 10^p.
  let at_min = G4096::parse("99e2147483648").unwrap();
  assert_eq!(at_min.scale(), i32::MIN);
  assert_eq!(
    at_min.round_significant(NonZeroU32::new(1).unwrap(), RoundingMode::Down),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  let near_min = G4096::parse("99e2147483647").unwrap(); // scale = i32::MIN + 1
  // Dropping 1 digit brings scale to i32::MIN, then carry 9 -> 10 pushes below i32::MIN.
  assert_eq!(
    near_min.round_significant(NonZeroU32::new(1).unwrap(), RoundingMode::HalfUp),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  // Down avoids carry and lands cleanly at scale i32::MIN.
  let ok_min = near_min
    .round_significant(NonZeroU32::new(1).unwrap(), RoundingMode::Down)
    .unwrap();
  assert_eq!(ok_min.scale(), i32::MIN);
  assert_eq!(ok_min.to_string(), "9e2147483648");

  // Carry across all live words on 10^20 - 1 rounded up.
  let carry_20 = G4096::parse(&format!("{}.9", "9".repeat(20))).unwrap();
  let rounded_20 = carry_20.round_integer(RoundingMode::Up).unwrap();
  assert_eq!(rounded_20.to_string(), format!("1{}", "0".repeat(20)));
}
