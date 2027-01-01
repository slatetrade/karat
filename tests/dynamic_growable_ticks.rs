//! Integration tests for exact truncating remainders (`try_rem`, `checked_rem`), single-round
//! tick quantization (`quantize`), and tick divisibility (`is_multiple_of`) on
//! [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  typenum::{U1, U18, U76, U309, U4096, U1048576},
};
use num_bigint::BigUint;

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
fn extreme_scale_remainder_and_wide_modular_reduction() {
  type G18 = DynamicDecimal<U18, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // -1 @ i32::MIN % 97 @ i32::MAX -> -52 @ i32::MAX via 32-step modular squaring.
  let a = G4096::from_le_words(&[1], true, i32::MIN).unwrap();
  let b = G4096::from_le_words(&[97], false, i32::MAX).unwrap();
  let r = a.try_rem(&b).unwrap();
  assert_eq!(r.scale(), i32::MAX);
  assert_eq!(r.to_string(), "-52e-2147483647");
  assert_eq!(a.checked_rem(&b), Some(r));

  // Remainder keeps dividend sign and max(s, t), even for zero dividend.
  let z = G4096::from_le_words(&[], false, -10).unwrap();
  let d = G4096::parse("0.25").unwrap();
  let zr = z.try_rem(&d).unwrap();
  assert!(zr.is_zero());
  assert_eq!(zr.scale(), 2);

  // Zero divisor fails DivisionByZero.
  assert_eq!(a.try_rem(&z), Err(DynamicDecimalError::DivisionByZero));
  assert_eq!(a.checked_rem(&z), None);

  // s >= t with scaled divisor exceeding a's digit count returns a directly at s.
  let fine = G4096::parse("-123.456").unwrap();
  let coarse = G4096::parse("5e1000").unwrap();
  let rem_direct = fine.try_rem(&coarse).unwrap();
  assert_eq!(rem_direct.to_string(), "-123.456");
  assert_eq!(rem_direct.scale(), 3);

  // Wide >16-word remainder verified against BigUint.
  let a_text = format!("-{}", "73".repeat(200)); // 400 digits, scale 0
  let b_text = "19".repeat(120); // 240 digits, scale 0
  let ga = G4096::parse(&a_text).unwrap();
  let gb = G4096::parse(&b_text).unwrap();
  let gr = ga.try_rem(&gb).unwrap();
  let ba: BigUint = "73".repeat(200).parse().unwrap();
  let bb: BigUint = "19".repeat(120).parse().unwrap();
  let expected = ba % bb;
  assert_eq!(gr.to_string(), format!("-{expected}"));

  // Differential parity against fixed D18.
  for &(lhs, rhs) in &[
    ("10.5", "0.3"),
    ("-10.5", "0.3"),
    ("10.5", "-0.3"),
    ("-10.5", "-0.3"),
    ("1e10", "7"),
    ("1e-10", "7"),
    ("0.00", "0.5"),
  ] {
    let fa = D18::parse(lhs).unwrap();
    let fb = D18::parse(rhs).unwrap();
    let ga18 = G18::parse(lhs).unwrap();
    let gb18 = G18::parse(rhs).unwrap();
    assert_eq!(
      ga18.try_rem(&gb18).map(|v| (v.to_string(), v.scale())),
      fa.try_rem(&fb).map(|v| (v.to_string(), v.scale())),
      "{lhs} % {rhs}"
    );
  }

  // Exact divisibility at extreme gap: 2^1000 @ i32::MIN is divisible by 5^0 * 2^1000 @ i32::MAX.
  let p2 = G309::parse("2").unwrap().try_pow(1000).unwrap();
  let p2_min = G309::from_parts(p2.into_parts().0, i32::MIN).unwrap();
  let one_max = G309::from_le_words(&[1], false, i32::MAX).unwrap();
  assert!(p2_min.is_multiple_of(&one_max));
  assert!(p2_min.try_rem(&one_max).unwrap().is_zero());

  // Large negative-scale remainder reduces modulo the divisor alone across budgets:
  // 1 @ -100000 by 2 @ 0 -> 0 @ 0 and is_multiple_of == true; by 3 @ 0 -> same nonzero remainder.
  type GMax = DynamicDecimal<U1048576, Growable>;

  let a_4096 = G4096::from_le_words(&[1], false, -100_000).unwrap();
  let two_4096 = G4096::from_le_words(&[2], false, 0).unwrap();
  let three_4096 = G4096::from_le_words(&[3], false, 0).unwrap();
  let r2_4096 = a_4096.try_rem(&two_4096).unwrap();
  assert!(r2_4096.is_zero());
  assert_eq!(r2_4096.scale(), 0);
  assert!(a_4096.is_multiple_of(&two_4096));
  let r3_4096 = a_4096.try_rem(&three_4096).unwrap();
  assert!(!r3_4096.is_zero());
  assert_eq!(r3_4096.scale(), 0);
  assert_eq!(r3_4096.to_string(), "1");
  assert!(!a_4096.is_multiple_of(&three_4096));

  let a_max = GMax::from_le_words(&[1], false, -100_000).unwrap();
  let two_max = GMax::from_le_words(&[2], false, 0).unwrap();
  let three_max = GMax::from_le_words(&[3], false, 0).unwrap();
  let r2_max = a_max.try_rem(&two_max).unwrap();
  assert!(r2_max.is_zero());
  assert_eq!(r2_max.scale(), 0);
  assert!(a_max.is_multiple_of(&two_max));
  let r3_max = a_max.try_rem(&three_max).unwrap();
  assert!(!r3_max.is_zero());
  assert_eq!(r3_max.scale(), 0);
  assert_eq!(r3_max.to_string(), r3_4096.to_string());
  assert!(!a_max.is_multiple_of(&three_max));
}

#[test]
fn tick_quantization_and_multiples_across_modes_and_widths() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // 1.0251 quantized to 0.05 under HalfEven rounds to 1.05.
  let price = G4096::parse("1.0251").unwrap();
  let tick = G4096::parse("0.05").unwrap();
  let q = price.quantize(&tick, RoundingMode::HalfEven).unwrap();
  assert_eq!(q.to_string(), "1.05");
  assert_eq!(q.scale(), 2);
  assert!(q.is_multiple_of(&tick));
  assert!(!price.is_multiple_of(&tick));

  // Invalid step (zero or negative) -> InvalidStep / false, even on zero value.
  let zero = G4096::zero();
  let neg_step = G4096::parse("-0.05").unwrap();
  assert_eq!(
    zero.quantize(&zero, RoundingMode::HalfEven),
    Err(DynamicDecimalError::InvalidStep)
  );
  assert_eq!(
    zero.quantize(&neg_step, RoundingMode::HalfEven),
    Err(DynamicDecimalError::InvalidStep)
  );
  assert!(!zero.is_multiple_of(&zero));
  assert!(!zero.is_multiple_of(&neg_step));
  assert!(zero.is_multiple_of(&tick));
  let zq = zero.quantize(&tick, RoundingMode::HalfEven).unwrap();
  assert!(zq.is_zero());
  assert_eq!(zq.scale(), 2);

  // Quantization overflow when q * step > M or q > M (D = 1).
  let g1_9 = G1::parse("9").unwrap();
  let g1_step = G1::parse("2").unwrap();
  assert_eq!(
    g1_9.quantize(&g1_step, RoundingMode::HalfUp),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    g1_9
      .quantize(&g1_step, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "8"
  );

  // Differential parity with fixed D18 and D76 across all 8 rounding modes.
  for &(val, step) in &[
    ("1.025", "0.05"),
    ("-1.025", "0.05"),
    ("1.0251", "0.05"),
    ("1.075", "0.05"),
    ("100.00", "25"),
    ("0.001", "0.50"),
  ] {
    let fv = D18::parse(val).unwrap();
    let fs = D18::parse(step).unwrap();
    let gv = G18::parse(val).unwrap();
    let gs = G18::parse(step).unwrap();
    assert_eq!(gv.is_multiple_of(&gs), fv.is_multiple_of(&fs));
    for mode in ALL_MODES {
      assert_eq!(
        gv.quantize(&gs, mode).map(|v| (v.to_string(), v.scale())),
        fv.quantize(&fs, mode).map(|v| (v.to_string(), v.scale())),
        "quantize({val}, {step}, {mode})"
      );
    }
  }

  let fv76 = D76::parse("1234567890123456789012345678901234567890.125").unwrap();
  let fs76 = D76::parse("0.25").unwrap();
  let gv76 = G76::parse("1234567890123456789012345678901234567890.125").unwrap();
  let gs76 = G76::parse("0.25").unwrap();
  assert!(!gv76.is_multiple_of(&gs76));
  for mode in ALL_MODES {
    assert_eq!(
      gv76
        .quantize(&gs76, mode)
        .map(|v| (v.to_string(), v.scale())),
      fv76
        .quantize(&fs76, mode)
        .map(|v| (v.to_string(), v.scale())),
    );
  }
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

fn parts_of(value: &DynamicDecimal<U4096, Growable>) -> (bool, BigUint, i32) {
  let mut words = vec![0_u64; value.magnitude_len()];
  value.copy_magnitude_to(&mut words).unwrap();
  let magnitude = words
    .iter()
    .rev()
    .fold(BigUint::ZERO, |number, &word| (number << 64_u32) + word);
  (value.is_negative(), magnitude, value.scale())
}

/// Checks the remainder of `a` at `a_scale` by `b` at `b_scale` with all signs, and whether the
/// first is a multiple of the second.
#[inline(never)]
fn check_remainder(a: &BigUint, a_scale: i32, b: &BigUint, b_scale: i32) {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (ten, gap) = (BigUint::from(10_u32), a_scale.abs_diff(b_scale));
  let magnitude = if a_scale < b_scale {
    a * ten.modpow(&BigUint::from(gap), b) % b
  } else if gap > G4096::DIGITS {
    // The divisor is longer than every dividend.
    a.clone()
  } else {
    a % (b * ten.pow(gap))
  };
  let (exact, scale) = (magnitude.bits() == 0, a_scale.max(b_scale));
  let (a_words, b_words) = (a.to_u64_digits(), b.to_u64_digits());
  for (a_negative, b_negative) in [(false, false), (false, true), (true, false), (true, true)] {
    let x = G4096::from_le_words(&a_words, a_negative, a_scale).unwrap();
    let y = G4096::from_le_words(&b_words, b_negative, b_scale).unwrap();
    let expected = (a_negative && !exact, magnitude.clone(), scale);
    let rem = x.try_rem(&y).unwrap();
    assert_eq!(parts_of(&rem), expected, "{x:?} % {y:?}");
    let mut assigned = x.clone();
    assigned %= &y;
    assert_eq!(parts_of(&assigned), expected, "{x:?} %= {y:?}");
    let multiple = exact && !b_negative;
    assert_eq!(x.is_multiple_of(&y), multiple, "{x:?} and {y:?}");
  }
}

/// Divisors of one word, and longer ones whose top word has 63 zeros at its start, and none.
fn divisors() -> Vec<BigUint> {
  let lens: &[usize] = if cfg!(miri) { &[2] } else { &[2, 16, 17, 18] };
  let mut divisors = Vec::from([1, 2, 5, 7, 10, 10_u64.pow(19), u64::MAX].map(BigUint::from));
  let mut state = 1_u64;
  for &len in lens {
    for top in [1_u64, 1 << 63] {
      let low = pseudo_random(&mut state, len - 1);
      divisors.push(low + (BigUint::from(top) << (64 * (len - 1))));
    }
  }
  divisors
}

const GAPS: &[u32] = if cfg!(miri) {
  &[0, 20]
} else {
  &[0, 1, 19, 20, 57, 58, 1000]
};

/// The dividend has the scale of the divisor, a finer one or a coarser one.
#[test]
fn remainders_of_every_length_agree_with_exact_integers() {
  let lens: &[usize] = if cfg!(miri) {
    &[1, 18]
  } else {
    &[1, 2, 17, 18, 80]
  };
  let mut state = 2_u64;
  for divisor in divisors() {
    let multiple = &divisor * pseudo_random(&mut state, 3);
    let mut dividends = vec![BigUint::ZERO, &multiple + 1_u32, multiple];
    dividends.extend(lens.iter().map(|&len| pseudo_random(&mut state, len)));
    for dividend in &dividends {
      for &gap in GAPS {
        check_remainder(dividend, 3 + gap as i32, &divisor, 3);
        check_remainder(dividend, 3, &divisor, 3 + gap as i32);
      }
      // `2^32 - 1` places apart.
      check_remainder(dividend, i32::MAX, &divisor, i32::MIN);
      check_remainder(dividend, i32::MIN, &divisor, i32::MAX);
    }
  }
}

/// A dividend of fewer bits than the aligned divisor is the remainder itself. Here it has as many,
/// or up to two more or fewer.
#[test]
fn remainders_by_a_divisor_of_about_the_same_length() {
  let one = BigUint::from(1_u32);
  for divisor in divisors() {
    for &gap in GAPS {
      let aligned = &divisor * BigUint::from(10_u32).pow(gap);
      let mut dividends = vec![&aligned - 1_u32, &aligned + 1_u32, &aligned * 3_u32];
      let bits = aligned.bits();
      for bits in bits.saturating_sub(2).max(1)..=bits + 2 {
        dividends.push(&one << (bits - 1));
        dividends.push((&one << bits) - 1_u32);
      }
      dividends.push(aligned);
      for dividend in &dividends {
        check_remainder(dividend, 3 + gap as i32, &divisor, 3);
      }
    }
  }
}

/// A coarser dividend gets its zeros where these take no more space than the power of ten modulo
/// the divisor does. The gaps here are on both sides of the widest one where it gets them.
#[test]
fn remainders_of_coarser_dividends_agree_on_both_ways() {
  let lens: &[(usize, usize)] = if cfg!(miri) {
    &[(1, 1), (17, 2)]
  } else {
    &[
      (1, 1),
      (2, 1),
      (9, 1),
      (1, 2),
      (17, 2),
      (16, 17),
      (18, 17),
      (50, 17),
      (1, 18),
      (18, 18),
    ]
  };
  let mut state = 3_u64;
  for &(a_len, b_len) in lens {
    let a = pseudo_random(&mut state, a_len);
    let b = pseudo_random(&mut state, b_len);
    let multiple = &a / &b * &b;
    let longest = a_len.max(2 * b_len + 1) + 2 * b_len - 1;
    for len in longest - 1..=longest + 1 {
      // With its zeros `a` has about `len` words: `10^1233` is just below `2^4096`.
      let gap = (64 * len as u64 - a.bits()) * 1233 / 4096;
      for gap in [gap as i32, gap as i32 + 1] {
        check_remainder(&a, 3, &b, 3 + gap);
        check_remainder(&multiple, 3, &b, 3 + gap);
      }
    }
  }
}

/// The dividend is a multiple of the divisor, or a power of ten is one on the way to its zeros.
#[test]
fn remainders_of_zero_agree_with_exact_integers() {
  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let odd = ten.pow(99) + 7_u32;
  for divisor in [odd.clone(), ten.pow(50), one << 200_u32] {
    // On the way to `10^300` are `10^75`, which `10^50` divides, and `10^150`, which `2^200` does
    // not.
    for scale in [i32::MIN + 300, i32::MAX] {
      check_remainder(&odd, i32::MIN, &divisor, scale);
    }
  }
}
