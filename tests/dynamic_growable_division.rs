//! Integration tests for division (`div_round`, `checked_div_round`, `div_exact_at`, `div_exact`,
//! `div_significant`), for `quantize`, and for the adversarial paths of the multi-word unsigned
//! division, on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use core::{cmp::Ordering, num::NonZeroU32};

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  traits::VariableScale,
  typenum::{Sum, U1, U18, U38, U39, U76, U110, U111, U309, U871, U872, U4096},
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

fn biguint_from_words(words: &[u64]) -> BigUint {
  let mut bytes = Vec::with_capacity(words.len() * 8);
  for &w in words {
    bytes.extend_from_slice(&w.to_le_bytes());
  }
  BigUint::from_bytes_le(&bytes)
}

fn words_of<T: karat::traits::VariableScale>(v: &T) -> Vec<u64> {
  let mut buf = vec![0_u64; v.magnitude_len()];
  let n = v.copy_magnitude_to(&mut buf).unwrap();
  assert_eq!(n, buf.len());
  buf
}

fn round_bigint_ratio(
  neg: bool,
  num: &BigUint,
  den: &BigUint,
  mode: RoundingMode,
) -> (bool, BigUint) {
  let q = num / den;
  let r = num % den;
  if r.bits() == 0 {
    return (q.bits() != 0 && neg, q);
  }
  let rest = den - &r;
  let half = r.cmp(&rest);
  let q_odd = (&q % 2_u32) == BigUint::from(1_u32);
  let q_05 = (&q % 5_u32).bits() == 0;
  let inc = match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !neg,
    RoundingMode::Floor => neg,
    RoundingMode::HalfUp => matches!(half, Ordering::Equal | Ordering::Greater),
    RoundingMode::HalfDown => matches!(half, Ordering::Greater),
    RoundingMode::HalfEven => {
      matches!(half, Ordering::Greater) || (matches!(half, Ordering::Equal) && q_odd)
    }
    RoundingMode::Up05 => q_05,
  };
  let mag = if inc { q + 1_u32 } else { q };
  (mag.bits() != 0 && neg, mag)
}

#[test]
fn adversarial_add_back_equal_top_pair_and_shift_boundaries() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  // V = W^3 / 2 + 1 = [1, 0, 1 << 63] (shift = 0):
  //   U = 2V - 1 = [1, 0, 0, 1] forces trial add-back (Q = 1, R = V - 1).
  //   U = W*V - 1 = [u64::MAX, 0, 0, 1 << 63] hits equal-top-pair cap (Q = W - 1, R = V - 1).
  let v_words = [1_u64, 0, 1_u64 << 63];
  let u_addback_words = [1_u64, 0, 0, 1];
  let u_cap_words = [u64::MAX, 0, 0, 1_u64 << 63];

  let v = G4096::from_le_words(&v_words, false, 0).unwrap();
  let u_addback = G4096::from_le_words(&u_addback_words, false, 0).unwrap();
  let u_cap = G4096::from_le_words(&u_cap_words, false, 0).unwrap();

  let q_ab_down = u_addback.div_round(&v, 0, RoundingMode::Down).unwrap();
  let q_ab_up = u_addback.div_round(&v, 0, RoundingMode::Up).unwrap();
  assert_eq!(words_of(&q_ab_down), vec![1]);
  assert_eq!(words_of(&q_ab_up), vec![2]);
  assert_eq!(
    u_addback.div_exact_at(&v, 0),
    Err(DynamicDecimalError::Inexact)
  );
  // Verify exact U = Q * V + R with R = V - 1 via subtraction.
  let r_ab = u_addback.try_sub(&q_ab_down.try_mul(&v).unwrap()).unwrap();
  assert_eq!(words_of(&r_ab), vec![0, 0, 1_u64 << 63]);
  assert!(r_ab < v);

  let q_cap_down = u_cap.div_round(&v, 0, RoundingMode::Down).unwrap();
  let q_cap_up = u_cap.div_round(&v, 0, RoundingMode::Up).unwrap();
  assert_eq!(words_of(&q_cap_down), vec![u64::MAX]);
  assert_eq!(words_of(&q_cap_up), vec![0, 1]);
  let r_cap = u_cap.try_sub(&q_cap_down.try_mul(&v).unwrap()).unwrap();
  assert_eq!(words_of(&r_cap), vec![0, 0, 1_u64 << 63]);
  assert!(r_cap < v);

  // Shifts 0, 1, 63; 1-limb and 2-limb divisors; n == m; exact and inexact cases.
  let cases: &[(&[u64], &[u64])] = &[
    // shift = 0, m = 2, n = 2 (n == m)
    (&[u64::MAX, u64::MAX], &[1, 1_u64 << 63]),
    // shift = 1, m = 2, n = 4
    (
      &[0xdead_beef, 0xcafe_babe, 0x1111_2222, 0x3333_4444],
      &[7, 1_u64 << 62],
    ),
    // shift = 63, m = 2, n = 4 (top divisor word == 1)
    (&[u64::MAX, 0, u64::MAX, 5], &[u64::MAX, 1]),
    // shift = 63, m = 3, n = 3 (n == m, exact equality, +1 and -1)
    (&[10, 20, 1], &[10, 20, 1]),
    (&[11, 20, 1], &[10, 20, 1]),
    (&[10, 20, 1], &[11, 20, 1]),
    // 1-limb divisor (div_rem_chunk_assign path)
    (&[0, 0, 0, 1], &[1]),
    (&[u64::MAX, u64::MAX, u64::MAX, u64::MAX], &[u64::MAX]),
    (&[1, 2, 3, 4, 5], &[97]),
  ];
  for &(uw, vw) in cases {
    let bu = biguint_from_words(uw);
    let bv = biguint_from_words(vw);
    for (u_neg, v_neg) in [(false, false), (true, false), (false, true), (true, true)] {
      let du = G4096::from_le_words(uw, u_neg, 0).unwrap();
      let dv = G4096::from_le_words(vw, v_neg, 0).unwrap();
      let q_neg = u_neg ^ v_neg;
      for mode in ALL_MODES {
        let got = du.div_round(&dv, 0, mode).unwrap();
        let (exp_neg, exp_mag) = round_bigint_ratio(q_neg, &bu, &bv, mode);
        assert_eq!(got.is_negative(), exp_neg, "sign {uw:?}/{vw:?} {mode}");
        assert_eq!(
          biguint_from_words(&words_of(&got)),
          exp_mag,
          "mag {uw:?}/{vw:?} {mode}"
        );
      }
      if (&bu % &bv).bits() == 0 {
        let exact = du.div_exact_at(&dv, 0).unwrap();
        assert_eq!(biguint_from_words(&words_of(&exact)), &bu / &bv);
      } else {
        assert_eq!(du.div_exact_at(&dv, 0), Err(DynamicDecimalError::Inexact));
      }
    }
  }
}

#[test]
fn wide_sparse_dense_above_16_words_against_bigint_and_fixed_parity() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // Sparse and dense multi-word divisions well past the 16-word (1024-bit) fixed cap.
  let mut sparse_u = vec![0_u64; 36];
  sparse_u[0] = 1;
  sparse_u[17] = 1_u64 << 63;
  sparse_u[35] = 0x0001_0000_0000_0001;
  let mut sparse_v = vec![0_u64; 20];
  sparse_v[0] = 3;
  sparse_v[19] = 1_u64 << 31;

  let dense_u: Vec<u64> = (0_u64..42)
    .map(|i| u64::MAX ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    .collect();
  let dense_v: Vec<u64> = (0_u64..21).map(|i| (u64::MAX - i * 17) | 1).collect();

  for (uw, vw, target) in [
    (&sparse_u, &sparse_v, 0_i32),
    (&sparse_u, &sparse_v, 40_i32),
    (&dense_u, &dense_v, 0_i32),
    (&dense_u, &dense_v, -30_i32),
    (&dense_u, &dense_v, 100_i32),
  ] {
    let du = G4096::from_le_words(uw, true, 10).unwrap();
    let dv = G4096::from_le_words(vw, false, 5).unwrap();
    let bu = biguint_from_words(uw);
    let bv = biguint_from_words(vw);
    let shift = target + 5 - 10;
    let (num, den) = if shift >= 0 {
      (bu * BigUint::from(10_u32).pow(shift as u32), bv)
    } else {
      (bu, bv * BigUint::from(10_u32).pow((-shift) as u32))
    };
    for mode in ALL_MODES {
      let got = du.div_round(&dv, target, mode).unwrap();
      let (exp_neg, exp_mag) = round_bigint_ratio(true, &num, &den, mode);
      assert_eq!(got.scale(), target);
      assert_eq!(got.is_negative(), exp_neg);
      assert_eq!(biguint_from_words(&words_of(&got)), exp_mag);
    }
    // Check U_scaled = Q * V_scaled + R identity on Down quotient when shift == 0.
    if shift == 0 {
      let q_down = du.div_round(&dv, target, RoundingMode::Down).unwrap();
      let bq = biguint_from_words(&words_of(&q_down));
      let br = &num - &bq * &den;
      assert!(br < den);
    }
  }

  // Exact quotient at 4096 digits: 1 / 3 rounded to 4095 fractional places has 4095 threes.
  let one = G4096::one();
  let three = G4096::parse("3").unwrap();
  let q_third = one.div_round(&three, 4095, RoundingMode::HalfEven).unwrap();
  assert_eq!(q_third.to_string(), format!("0.{}", "3".repeat(4095)));
  assert_eq!(
    one
      .div_round(&three, 4095, RoundingMode::Up)
      .unwrap()
      .to_string(),
    format!("0.{}4", "3".repeat(4094))
  );
  // 10^4095 / 3 has 4095 digits (fits), 10^4096 / 3 has 4096 digits (fits: 333...3, plain
  // because scale 4096 <= max(38, 4096 + 6)), 10^4097 / 3 has 4097 digits (OutOfRange).
  assert_eq!(
    one
      .div_round(&three, 4096, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    format!("0.{}", "3".repeat(4096))
  );
  assert_eq!(
    one.div_round(&three, 4097, RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Differential parity against fixed D18 and D76.
  for &(a, b, target) in &[
    ("1", "3", 10),
    ("-5", "2", 0),
    ("123456.789", "-0.0045", 6),
    ("1e-100", "3", 2),
  ] {
    let fa = D18::parse(a).unwrap();
    let fb = D18::parse(b).unwrap();
    let ga = G18::parse(a).unwrap();
    let gb = G18::parse(b).unwrap();
    for mode in ALL_MODES {
      assert_eq!(
        ga.div_round(&gb, target, mode)
          .map(|v| (v.to_string(), v.scale())),
        fa.div_round(&fb, target, mode)
          .map(|v| (v.to_string(), v.scale())),
        "D18 {a}/{b}@{target} {mode}"
      );
    }
    assert_eq!(
      ga.div_exact_at(&gb, target)
        .map(|v| (v.to_string(), v.scale())),
      fa.div_exact_at(&fb, target)
        .map(|v| (v.to_string(), v.scale())),
    );
  }
  let fa76 = D76::parse("987654321098765432109876543210987654321.125").unwrap();
  let fb76 = D76::parse("7.5").unwrap();
  let ga76 = G76::parse("987654321098765432109876543210987654321.125").unwrap();
  let gb76 = G76::parse("7.5").unwrap();
  for mode in ALL_MODES {
    assert_eq!(
      ga76
        .div_round(&gb76, 12, mode)
        .map(|v| (v.to_string(), v.scale())),
      fa76
        .div_round(&fb76, 12, mode)
        .map(|v| (v.to_string(), v.scale())),
    );
  }

  // Error precedence & boundary cases: D=1, D=309, zero dividend/divisor, extreme i32 scales.
  let z = G1::zero();
  assert_eq!(
    z.div_round(&z, 0, RoundingMode::HalfEven),
    Err(DynamicDecimalError::DivisionByZero)
  );
  assert_eq!(z.checked_div_round(&z, 0, RoundingMode::HalfEven), None);
  assert_eq!(
    z.div_exact_at(&z, 0),
    Err(DynamicDecimalError::DivisionByZero)
  );
  // Zero dividend returns 0 @ target even when target is extreme.
  let one1 = G1::one();
  assert_eq!(
    z.div_round(&one1, i32::MIN, RoundingMode::HalfEven)
      .unwrap()
      .scale(),
    i32::MIN
  );
  // div_exact_at checks truncated OutOfRange BEFORE Inexact:
  // - 900 / 7 at scale 0 overflows via h > D;
  // - 9 / 0.8 at scale 0 has h = 1 <= D, q = 11 > 9, rem = 2 -> OutOfRange, not Inexact.
  let g1_9 = G1::parse("9e2").unwrap();
  let g1_3 = G1::parse("3").unwrap();
  let g1_7 = G1::parse("7").unwrap();
  assert_eq!(
    g1_9.div_exact_at(&g1_7, 0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    G1::parse("9")
      .unwrap()
      .div_exact_at(&G1::parse("0.8").unwrap(), 0),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(g1_9.div_exact_at(&g1_3, -2).unwrap().to_string(), "3e2");
  // Carry across 9 -> 10 overflows D=1.
  let g1_max = G1::parse("9").unwrap();
  assert_eq!(
    G1::parse("9.6").err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  let g1_carry = G1::parse("1e1").unwrap();
  assert_eq!(
    g1_carry.div_round(&G1::parse("1").unwrap(), 0, RoundingMode::Down),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    g1_max.div_round(&G1::parse("0.9").unwrap(), 0, RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );

  // D = 309 extreme i32 scales: huge negative shift triggers h < -1 fast path cleanly.
  let big_scale_a = G309::parse("-1e-2147483647").unwrap();
  let big_scale_b = G309::parse("3e2147483648").unwrap();
  assert_eq!(
    big_scale_a
      .div_round(&big_scale_b, 0, RoundingMode::Floor)
      .unwrap()
      .to_string(),
    "-1"
  );
  assert_eq!(
    big_scale_a
      .div_round(&big_scale_b, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0"
  );
  assert_eq!(
    big_scale_a.div_exact_at(&big_scale_b, 0),
    Err(DynamicDecimalError::Inexact)
  );
  // Huge positive shift triggers h > D immediately without allocating.
  assert_eq!(
    big_scale_b.div_round(&big_scale_a, 0, RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn exact_terminating_and_significant_division_across_widths() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G18 = DynamicDecimal<U18, Growable>;
  type G76 = DynamicDecimal<U76, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  let one = G4096::one();
  let three = G4096::parse("3").unwrap();
  let zero = G4096::zero();

  // 1 / 3 exact refusal and 4096 significant digits.
  assert_eq!(
    one.div_exact(&three),
    Err(DynamicDecimalError::NonTerminating)
  );
  assert_eq!(one.checked_div_exact(&three), None);
  assert_eq!(
    one.div_exact(&zero),
    Err(DynamicDecimalError::DivisionByZero)
  );
  let p4096 = NonZeroU32::new(4096).unwrap();
  let q_sig = one
    .div_significant(&three, p4096, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(q_sig.scale(), 4096);
  assert_eq!(q_sig.coefficient_digits(), 4096);
  assert_eq!(q_sig.to_string(), format!("0.{}", "3".repeat(4096)));
  assert_eq!(
    one.div_significant(
      &three,
      NonZeroU32::new(4097).unwrap(),
      RoundingMode::HalfEven
    ),
    Err(DynamicDecimalError::OutOfRange)
  );
  // DivisionByZero precedes p > D in div_significant.
  assert_eq!(
    one.div_significant(
      &zero,
      NonZeroU32::new(4097).unwrap(),
      RoundingMode::HalfEven
    ),
    Err(DynamicDecimalError::DivisionByZero)
  );
  // Zero dividend returns 0 @ 0 in div_significant (after checking p <= D).
  let z_s5 = G4096::parse("0.00000").unwrap();
  let z_sig = z_s5
    .div_significant(&three, NonZeroU32::new(10).unwrap(), RoundingMode::HalfEven)
    .unwrap();
  assert!(z_sig.is_zero());
  assert_eq!(z_sig.scale(), 0);

  // NonTerminating precedes ScaleOutOfRange in div_exact.
  let one_max = G4096::from_le_words(&[1], false, i32::MAX).unwrap();
  let three_min = G4096::from_le_words(&[3], false, i32::MIN).unwrap();
  assert_eq!(
    one_max.div_exact(&three_min),
    Err(DynamicDecimalError::NonTerminating)
  );
  // Zero dividend checks s - t in i32.
  let z_max = G4096::from_le_words(&[], false, i32::MAX).unwrap();
  assert_eq!(
    z_max.div_exact(&three_min),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Wide GCD cancellation (>16 words): (common * 100) / (common * 8) == 12.5 exactly,
  // and 1 / 2^1074 == 5^1074 @ 1074 (751 digits, >16 words!).
  let common = G4096::parse("7").unwrap().try_pow(500).unwrap(); // 423 digits (> 22 words)
  let num = common.try_mul(&G4096::parse("100").unwrap()).unwrap();
  let den = common.try_mul(&G4096::parse("8").unwrap()).unwrap();
  let exact_q = num.div_exact(&den).unwrap();
  assert_eq!(exact_q.to_string(), "12.5");
  assert_eq!(exact_q.scale(), 1);

  let two_1074 = G4096::parse("2").unwrap().try_pow(1074).unwrap();
  let inv_2_1074 = one.div_exact(&two_1074).unwrap();
  assert_eq!(inv_2_1074.scale(), 1074);
  let five_1074 = BigUint::from(5_u32).pow(1074);
  assert_eq!(inv_2_1074.to_string(), format!("{five_1074}e-1074"));

  let five_500 = G4096::parse("5").unwrap().try_pow(500).unwrap();
  let inv_5_500 = one.div_exact(&five_500).unwrap();
  assert_eq!(inv_5_500.scale(), 500);
  let two_500 = BigUint::from(2_u32).pow(500);
  assert_eq!(inv_5_500.to_string(), format!("{two_500}e-500"));

  // No trailing-zero trimming in div_exact: 1.00 / 2 == 0.50 @ 2.
  let one_s2 = G4096::parse("1.00").unwrap();
  let two = G4096::parse("2").unwrap();
  let half_s2 = one_s2.div_exact(&two).unwrap();
  assert_eq!(half_s2.to_string(), "0.50");
  assert_eq!(half_s2.scale(), 2);

  // div_significant carry at p = 3: 9999 @ (MIN + 1) / 1 @ 0 -> Down succeeds at MIN, HalfEven
  // carries 999 -> 1000 -> 100 @ (MIN - 1) -> ScaleOutOfRange.
  let c9999 = G4096::from_le_words(&[9999], false, i32::MIN + 1).unwrap();
  let p3 = NonZeroU32::new(3).unwrap();
  assert_eq!(
    c9999
      .div_significant(&one, p3, RoundingMode::Down)
      .unwrap()
      .scale(),
    i32::MIN
  );
  assert_eq!(
    c9999.div_significant(&one, p3, RoundingMode::HalfEven),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );
  // Carry in range drops one zero and lowers scale by 1: 999.9 / 1 at p = 3 -> 100e1 (scale -1).
  let carry_ok = G4096::parse("999.9")
    .unwrap()
    .div_significant(&one, p3, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(carry_ok.scale(), -1);
  assert_eq!(carry_ok.to_string(), "100e1");

  // D = 1 scale boundary in div_significant.
  let g1_min = G1::from_le_words(&[9], false, i32::MIN).unwrap();
  let g1_8 = G1::parse("8").unwrap();
  assert_eq!(
    g1_min.div_significant(&g1_8, NonZeroU32::new(1).unwrap(), RoundingMode::Up),
    Ok(G1::from_le_words(&[2], false, i32::MIN).unwrap())
  );
  assert_eq!(
    g1_min.div_significant(
      &G1::parse("0.9").unwrap(),
      NonZeroU32::new(1).unwrap(),
      RoundingMode::HalfEven
    ),
    Err(DynamicDecimalError::ScaleOutOfRange)
  );

  // Differential parity against fixed D18 and D76 for div_exact and div_significant.
  for &(a, b) in &[
    ("1.00", "2"),
    ("-7.5", "0.125"),
    ("1", "3"),
    ("999.9", "1"),
    ("0.00123", "45.6"),
  ] {
    let fa = D18::parse(a).unwrap();
    let fb = D18::parse(b).unwrap();
    let ga = G18::parse(a).unwrap();
    let gb = G18::parse(b).unwrap();
    assert_eq!(
      ga.div_exact(&gb).map(|v| (v.to_string(), v.scale())),
      fa.div_exact(&fb).map(|v| (v.to_string(), v.scale())),
      "div_exact {a}/{b}"
    );
    for p in [1_u32, 3, 6, 18] {
      let nz = NonZeroU32::new(p).unwrap();
      for mode in ALL_MODES {
        assert_eq!(
          ga.div_significant(&gb, nz, mode)
            .map(|v| (v.to_string(), v.scale())),
          fa.div_significant(&fb, nz, mode)
            .map(|v| (v.to_string(), v.scale())),
          "div_sig {a}/{b} p={p} {mode}"
        );
      }
    }
  }
  let fa76 = D76::parse("1234567890123456789012345678901234567890").unwrap();
  let fb76 = D76::parse("32").unwrap();
  let ga76 = G76::parse("1234567890123456789012345678901234567890").unwrap();
  let gb76 = G76::parse("32").unwrap();
  assert_eq!(
    ga76.div_exact(&gb76).map(|v| (v.to_string(), v.scale())),
    fa76.div_exact(&fb76).map(|v| (v.to_string(), v.scale())),
  );
}

/// A long product divided by one of its factors is the other factor, without a decimal place more.
#[test]
fn long_products_divide_exactly_by_their_factors() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let mut state = 1_u64;
  let mut number = |len: usize| -> Vec<u64> {
    let words = (0..len).map(|_| {
      state = state
        .wrapping_mul(0x5851_f42d_4c95_7f2d)
        .wrapping_add(0x1405_7b7e_f767_814f);
      state
    });
    words.collect()
  };

  // Products of up to 212 words, which 4096 digits just hold.
  let lengths: &[usize] = if cfg!(miri) {
    &[1, 4]
  } else {
    &[1, 2, 16, 17, 40, 106]
  };
  for &a_len in lengths {
    for &b_len in lengths {
      let (a, b) = (number(a_len), number(b_len));
      let product = biguint_from_words(&a) * biguint_from_words(&b);
      let dividend = G4096::from_le_words(&product.to_u64_digits(), true, 7).unwrap();
      let divisor = G4096::from_le_words(&b, false, 9).unwrap();
      let quotient = dividend.div_exact(&divisor).unwrap();
      assert!(quotient.is_negative());
      assert_eq!(quotient.scale(), -2);
      assert_eq!(words_of(&quotient), a);
    }
  }
}

/// Returns a pseudo-random number of `len` words, and moves `state` on.
fn pseudo_random(state: &mut u64, len: usize) -> BigUint {
  let words: Vec<u64> = (0..len)
    .map(|_| {
      *state = state
        .wrapping_mul(0x5851_f42d_4c95_7f2d)
        .wrapping_add(0x1405_7b7e_f767_814f);
      *state
    })
    .collect();
  biguint_from_words(&words)
}

fn value_of<T: VariableScale>(magnitude: &BigUint, negative: bool, scale: i32) -> T {
  T::from_le_words(&magnitude.to_u64_digits(), negative, scale).unwrap()
}

fn parts_of<T: VariableScale>(value: &T) -> (bool, BigUint, i32) {
  let magnitude = biguint_from_words(&words_of(value));
  (value.is_negative(), magnitude, value.scale())
}

/// Returns two integers whose quotient is `a / b * 10^shift`.
fn shifted_ratio(a: &BigUint, b: &BigUint, shift: i32) -> (BigUint, BigUint) {
  let power = BigUint::from(10_u32).pow(shift.unsigned_abs());
  if shift < 0 {
    (a.clone(), b * power)
  } else {
    (a * power, b.clone())
  }
}

/// Checks `a / b * 10^shift`, rounded to an integer in every mode and refused where it is not one,
/// with both signs.
#[inline(never)]
fn check_quotient<T: VariableScale>(a: &BigUint, b: &BigUint, shift: i32) {
  let limit = BigUint::from(10_u32).pow(T::DIGITS);
  let (num, den) = shifted_ratio(a, b, shift);
  let scale = shift + 5;
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, negative, 3), value_of(b, false, -2));
    for mode in ALL_MODES {
      let (sign, magnitude) = round_bigint_ratio(negative, &num, &den, mode);
      let expected = if magnitude < limit {
        Ok((sign, magnitude, scale))
      } else {
        Err(DynamicDecimalError::OutOfRange)
      };
      let got = x.div_round(&y, scale, mode).map(|q| parts_of(&q));
      assert_eq!(got, expected, "{x:?} / {y:?} at {scale}, {mode}");
    }
    let cut = &num / &den;
    let expected = if cut >= limit {
      Err(DynamicDecimalError::OutOfRange)
    } else if (&num % &den).bits() != 0 {
      Err(DynamicDecimalError::Inexact)
    } else {
      Ok((negative, cut, scale))
    };
    let got = x.div_exact_at(&y, scale).map(|q| parts_of(&q));
    assert_eq!(got, expected, "{x:?} / {y:?} at {scale}");
  }
}

/// Returns `a / b` with the fewest decimal places that it needs, or `None` if it has no end. `b`
/// has at most `most` factors of two and at most `most` of five.
fn terminating_ratio(a: &BigUint, b: &BigUint, most: u32) -> Option<(BigUint, i32)> {
  if (a * BigUint::from(10_u32).pow(most) % b).bits() != 0 {
    return None;
  }
  let (mut num, mut places) = (a.clone(), 0);
  while (&num % b).bits() != 0 {
    num *= 10_u32;
    places += 1;
  }
  Some((num / b, places))
}

/// Checks the exact quotient `a / b` with both signs, for a `b` as in [`terminating_ratio`].
#[inline(never)]
fn check_exact_quotient<T: VariableScale>(a: &BigUint, b: &BigUint, most: u32) {
  let limit = BigUint::from(10_u32).pow(T::DIGITS);
  let quotient = terminating_ratio(a, b, most);
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, !negative, 3), value_of(b, true, -2));
    let expected = match &quotient {
      None => Err(DynamicDecimalError::NonTerminating),
      Some((magnitude, _)) if *magnitude >= limit => Err(DynamicDecimalError::OutOfRange),
      Some((magnitude, places)) => Ok((negative, magnitude.clone(), places + 5)),
    };
    let got = x.div_exact(&y).map(|q| parts_of(&q));
    assert_eq!(got, expected, "{x:?} / {y:?}");
  }
}

/// Checks `a / b` rounded to `digits` digits in every mode, with both signs.
#[inline(never)]
fn check_significant_quotient<T: VariableScale>(a: &BigUint, b: &BigUint, digits: u32) {
  let ten = BigUint::from(10_u32);
  let digits_of = |x: &BigUint| x.to_string().len() as i32;
  // The quotient has as many digits before the point as `digits` says, or one less.
  let mut shift = digits as i32 - 1 - digits_of(a) + digits_of(b);
  let (num, den) = shifted_ratio(a, b, shift);
  if num < den * ten.pow(digits - 1) {
    shift += 1;
  }
  let (num, den) = shifted_ratio(a, b, shift);
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, negative, 3), value_of(b, false, -2));
    for mode in ALL_MODES {
      let (sign, mut magnitude) = round_bigint_ratio(negative, &num, &den, mode);
      let mut scale = shift + 5;
      if magnitude == ten.pow(digits) {
        magnitude /= 10_u32;
        scale -= 1;
      }
      let got = x
        .div_significant(&y, NonZeroU32::new(digits).unwrap(), mode)
        .map(|q| parts_of(&q));
      assert_eq!(
        got,
        Ok((sign, magnitude, scale)),
        "{x:?} / {y:?} to {digits} digits, {mode}"
      );
    }
  }
}

/// Checks `a` rounded to a multiple of `step / 10^shift` in every mode, with both signs.
#[inline(never)]
fn check_quantized<T: VariableScale>(a: &BigUint, step: &BigUint, shift: i32) {
  let limit = BigUint::from(10_u32).pow(T::DIGITS);
  let (num, den) = shifted_ratio(a, step, shift);
  let scale = shift + 3;
  for negative in [false, true] {
    let (x, y): (T, T) = (value_of(a, negative, 3), value_of(step, false, scale));
    for mode in ALL_MODES {
      let (sign, steps) = round_bigint_ratio(negative, &num, &den, mode);
      let magnitude = steps * step;
      let expected = if magnitude < limit {
        Ok((sign, magnitude, scale))
      } else {
        Err(DynamicDecimalError::OutOfRange)
      };
      let got = x.quantize(&y, mode).map(|q| parts_of(&q));
      assert_eq!(got, expected, "{x:?} to a multiple of {y:?}, {mode}");
    }
  }
}

/// Lengths on both sides of what the stack holds, by divisors whose top word has 63 zeros at its
/// start, some and none.
#[test]
fn quotients_of_every_length_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (num_lens, den_lens): (&[usize], &[usize]) = if cfg!(miri) {
    (&[17], &[1, 17])
  } else {
    (&[16, 17, 18, 19], &[1, 2, 16, 17, 18])
  };
  let (one, ten) = (BigUint::from(1_u32), BigUint::from(10_u32));
  let mut state = 1_u64;
  for &den_len in den_lens {
    for top in [1_u64, 0x0123_4567_89ab_cdef, u64::MAX] {
      let low = pseudo_random(&mut state, den_len - 1);
      let den = low + (BigUint::from(top) << (64 * (den_len - 1)));
      for &num_len in num_lens {
        let num = pseudo_random(&mut state, num_len);
        check_quotient::<G4096>(&num, &den, 0);
        // One side has its length only after the scaling.
        check_quotient::<G4096>(&(&num / ten.pow(25)), &den, 25);
        check_quotient::<G4096>(&num, &(&den / ten.pow(7) + 1_u32), -7);
      }
      // A quotient with every bit set, which rounding carries into a new word.
      for len in [1_u32, 2, 17] {
        let ones = (&one << (64 * len)) - 1_u32;
        check_quotient::<G4096>(&(ones * &den + (&den - 1_u32)), &den, 0);
      }
    }
  }
}

/// Halves, and quotients one unit of the numerator to either side of them.
#[test]
fn halves_of_every_length_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let lens: &[usize] = if cfg!(miri) { &[1, 2] } else { &[1, 2, 17, 18] };
  let mut state = 2_u64;
  for &len in lens {
    let half = pseudo_random(&mut state, len);
    let den = &half * 2_u32;
    for whole in [0_u64, 1, 4, 5, 10, u64::MAX] {
      let num = &den * whole + &half;
      check_quotient::<G4096>(&(&num - 1_u32), &den, 0);
      check_quotient::<G4096>(&num, &den, 0);
      check_quotient::<G4096>(&(&num + 1_u32), &den, 0);
    }
  }
}

/// An odd factor without a five, and the twos and the fives that are multiplied with it: around
/// those that one word holds, and two.
fn divisors() -> Vec<(BigUint, u32, u32)> {
  let powers: &[u32] = if cfg!(miri) {
    &[0, 28]
  } else {
    &[0, 1, 26, 27, 28, 54, 63, 64, 65]
  };
  let mut odds = Vec::from([1_u32, 3, 7].map(BigUint::from));
  // Its last digit is a three.
  odds.push(pseudo_random(&mut 3, 17) * 10_u32 + 3_u32);
  let mut divisors = Vec::new();
  for odd in odds {
    for &twos in powers {
      for &fives in powers {
        divisors.push((odd.clone(), twos, fives));
      }
    }
  }
  divisors
}

#[test]
fn exact_quotients_have_the_fewest_places() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (one, two, five) = (
    BigUint::from(1_u32),
    BigUint::from(2_u32),
    BigUint::from(5_u32),
  );
  for (odd, twos, fives) in divisors() {
    let b = &odd * two.pow(twos) * five.pow(fives);
    let most = twos.max(fives);
    // Fewer twos and fives than the divisor has, as many, and more.
    for (i, j) in [
      (0, 0),
      (twos / 2, fives + 1),
      (twos, fives),
      (twos + 1, fives / 2),
      (twos + 70, fives + 30),
    ] {
      let a = &odd * 1_000_003_u32 * two.pow(i) * five.pow(j);
      check_exact_quotient::<G4096>(&a, &b, most);
      // No multiple of an odd factor above one.
      check_exact_quotient::<G4096>(&(a + 1_u32), &b, most);
    }
    // Below an odd factor above one.
    check_exact_quotient::<G4096>(&one, &b, most);
  }

  // A quotient that has a word less without the twos of the divisor.
  for len in [1_u32, 2, 17] {
    let a = (&one << (64 * len + 1)) * 3_u32;
    for twos in [1, 63, 64, 65] {
      check_exact_quotient::<G4096>(&a, &(two.pow(twos) * 3_u32), twos);
    }
  }
}

/// Operands that share a power of five or of ten, where one of them has `2^twos * 5^fives` more
/// than the other. `5^27` is the largest power of five in a word.
#[test]
fn exact_quotients_of_operands_that_share_a_power() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let exponents: &[u32] = if cfg!(miri) { &[60] } else { &[60, 300, 4000] };
  for &exponent in exponents {
    for base in [5_u32, 10] {
      let shared = BigUint::from(base).pow(exponent);
      for (twos, fives) in [
        (0_u32, 0_u32),
        (1, 0),
        (0, 1),
        (0, 28),
        (26, 27),
        (26, 28),
        (27, 54),
        (27, 55),
      ] {
        let longer = &shared * (BigUint::from(5_u32).pow(fives) << twos);
        let most = exponent + twos.max(fives);
        check_exact_quotient::<G4096>(&shared, &longer, most);
        check_exact_quotient::<G4096>(&(&shared * 3_u32), &longer, most);
        check_exact_quotient::<G4096>(&shared, &(&longer * 3_u32), most);
        check_exact_quotient::<G4096>(&longer, &shared, most);
      }
    }
  }
}

#[test]
fn significant_quotients_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let lens: &[u32] = if cfg!(miri) {
    &[1, 39]
  } else {
    &[1, 19, 20, 38, 39, 110, 111, 308, 309, 1000]
  };
  let mut state = 4_u64;
  for &digits in lens {
    // Rounding carries these to a power of ten.
    let nines = BigUint::from(10_u32).pow(digits + 5) - 1_u32;
    for len in [1, 2, 17] {
      let (a, b) = (
        pseudo_random(&mut state, 18),
        pseudo_random(&mut state, len),
      );
      check_significant_quotient::<G4096>(&a, &b, digits);
      check_significant_quotient::<G4096>(&b, &a, digits);
      check_significant_quotient::<G4096>(&(&nines * &b), &b, digits);
    }
  }
}

#[test]
fn quantized_values_agree_with_exact_integers() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let (two, five) = (BigUint::from(2_u32), BigUint::from(5_u32));
  let mut state = 5_u64;
  for (odd, twos, fives) in divisors() {
    let step = odd * two.pow(twos) * five.pow(fives);
    let a = pseudo_random(&mut state, 18);
    check_quantized::<G4096>(&a, &step, 0);
    check_quantized::<G4096>(&a, &step, -3);
    check_quantized::<G4096>(&a, &step, 25);
  }
}

/// Checks results next to `10^DIGITS`, and others with its bit length.
#[inline(never)]
fn check_results_at_the_limit<T: VariableScale>() {
  let digits = T::DIGITS as i32;
  let ten = BigUint::from(10_u32);
  let limit = ten.pow(T::DIGITS);
  let most = &limit - 1_u32;
  let less = &most - 1_u32;

  // `10^DIGITS - 1`, just below it, `10^DIGITS`, just above `10^DIGITS + 1`, and a hundredth of it
  // to either side.
  check_quotient::<T>(&most, &BigUint::from(1_u32), 0);
  check_quotient::<T>(&less, &most, digits);
  check_quotient::<T>(&most, &most, digits);
  check_quotient::<T>(&most, &less, digits);
  for num in [99_u32, 101] {
    check_quotient::<T>(&BigUint::from(num), &BigUint::from(100_u32), digits);
  }
  // Without an end, `0.89` and `1.02` times the power.
  for num in [98_u32, 112] {
    check_quotient::<T>(&BigUint::from(num), &BigUint::from(11_u32), digits - 1);
  }
  // Around the shifts at which the digits of the operands alone tell that a quotient is too long,
  // or below a tenth of a unit. `8` and `9` have as many bits as numbers of two digits.
  let tenth = &limit / 10_u32;
  let [one, eight, nine] = [1_u32, 8, 9].map(BigUint::from);
  for (num, den, shift) in [
    (&one, &nine, digits),
    (&one, &nine, digits + 1),
    (&one, &tenth, 2 * digits - 1),
    (&one, &tenth, 2 * digits),
    (&one, &tenth, digits - 2),
    (&one, &tenth, digits - 3),
    (&eight, &most, digits - 2),
    (&eight, &most, digits - 3),
  ] {
    check_quotient::<T>(num, den, shift);
    check_quantized::<T>(num, den, shift);
  }

  check_exact_quotient::<T>(&most, &ten.pow(7), 7);
  // The coefficient is the dividend times two or five, at one place.
  for divisor in [5_u32, 2] {
    let near = &limit / (10 / divisor);
    let divisor = BigUint::from(divisor);
    check_exact_quotient::<T>(&(&near - 1_u32), &divisor, 1);
    check_exact_quotient::<T>(&(&near + 1_u32), &divisor, 1);
  }
  // Ten places more make the coefficient too long, and a scale that they make too large is told
  // first.
  let divisor = BigUint::from(1024_u32);
  check_exact_quotient::<T>(&most, &divisor, 10);
  let (x, y): (T, T) = (
    value_of(&most, false, i32::MAX),
    value_of(&divisor, false, 0),
  );
  assert_eq!(x.div_exact(&y), Err(DynamicDecimalError::ScaleOutOfRange));

  check_significant_quotient::<T>(&less, &most, T::DIGITS);
  check_significant_quotient::<T>(&most, &less, T::DIGITS);

  // Among the multiples are `10^DIGITS - 1`, `10^DIGITS` and `10^DIGITS + 2`.
  for step in [1_u32, 2, 3, 5, 7] {
    let step = BigUint::from(step);
    check_quantized::<T>(&most, &step, 0);
    check_quantized::<T>(&tenth, &step, 1);
  }
  check_quantized::<T>(&(&tenth * 7_u32), &(&tenth * 6_u32), 0);
}

/// The widths are the ends of the ranges in which a magnitude is compared with a power of ten in
/// the same way.
#[test]
fn results_at_the_limit_agree_with_exact_integers() {
  check_results_at_the_limit::<DynamicDecimal<U39, Growable>>();
  check_results_at_the_limit::<DynamicDecimal<U111, Growable>>();
  if !cfg!(miri) {
    check_results_at_the_limit::<DynamicDecimal<U38, Growable>>();
    check_results_at_the_limit::<DynamicDecimal<U110, Growable>>();
    check_results_at_the_limit::<DynamicDecimal<Sum<U4096, U871>, Growable>>();
    check_results_at_the_limit::<DynamicDecimal<Sum<U4096, U872>, Growable>>();
  }
}
