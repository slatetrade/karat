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
