//! Integration tests for explicit-scale division (`div_round`, `checked_div_round`, `div_exact_at`)
//! and adversarial multi-word unsigned division paths on [`DynamicDecimal<D, Growable>`].
#![cfg(any(feature = "std", feature = "alloc"))]

use core::{cmp::Ordering, num::NonZeroU32};

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable, RoundingMode,
  aliases::{D18, D76},
  typenum::{U1, U18, U76, U309, U4096},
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
    // shift = 63, m = 3, n = 3 (n == m, exact equality and +1)
    (&[10, 20, 1], &[10, 20, 1]),
    (&[11, 20, 1], &[10, 20, 1]),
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
