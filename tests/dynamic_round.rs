use core::{cmp::Ordering, num::NonZeroU32};

use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D38, D76},
  traits::VariableScale,
  typenum::{U2, U18, U28, U38, U96, U160, U308, U1024},
  u1024,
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

/// Independent BigInt floor/ceil distance oracle for rounding `coeff / 10^drop` (with `drop > 0`).
fn reference_round_div_pow10(coeff: &BigInt, drop: u32, mode: RoundingMode) -> BigInt {
  let neg = coeff.sign() == Sign::Minus;
  let mag = coeff.magnitude().clone();
  let denom = BigUint::from(10_u32).pow(drop);
  let zero = BigUint::from(0_u32);
  let q = &mag / &denom;
  let r = &mag % &denom;
  if r == zero {
    return if neg {
      -BigInt::from(q)
    } else {
      BigInt::from(q)
    };
  }
  let two_r = &r * 2_u32;
  let half_ord = two_r.cmp(&denom);
  let is_odd = (&q % 2_u32) == BigUint::from(1_u32);
  let ends_05 = (&q % 5_u32) == zero;
  let away = match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !neg,
    RoundingMode::Floor => neg,
    RoundingMode::HalfUp => half_ord != Ordering::Less,
    RoundingMode::HalfDown => half_ord == Ordering::Greater,
    RoundingMode::HalfEven => match half_ord {
      Ordering::Less => false,
      Ordering::Equal => is_odd,
      Ordering::Greater => true,
    },
    RoundingMode::Up05 => ends_05,
  };
  let rounded_mag = if away { q + 1_u32 } else { q };
  if rounded_mag == zero {
    BigInt::from(0_u32)
  } else if neg {
    -BigInt::from(rounded_mag)
  } else {
    BigInt::from(rounded_mag)
  }
}

#[test]
fn const_rescale_and_rounding() {
  const V: D18 = match D18::parse("12.345") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const EXACT_UP: D18 = match V.rescale_exact(5) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const EXACT_DOWN_ERR: bool = matches!(V.rescale_exact(2), Err(DynamicDecimalError::Inexact));
  const RESCALED: D18 = match V.rescale(2, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const INT_ROUNDED: D18 = match V.round_integer(RoundingMode::Up) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const DP_ROUNDED: D18 = match V.round_dp(1, RoundingMode::HalfUp) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const TWO: NonZeroU32 = match NonZeroU32::new(2) {
    Some(n) => n,
    None => panic!("nonzero"),
  };
  const SIG_ROUNDED: D18 = match V.round_significant(TWO, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };

  assert_eq!(EXACT_UP.into_parts(), (1_234_500, 5));
  const { assert!(EXACT_DOWN_ERR) };
  assert_eq!(RESCALED.into_parts(), (1234, 2));
  assert_eq!(INT_ROUNDED.into_parts(), (13, 0));
  assert_eq!(DP_ROUNDED.into_parts(), (123, 1));
  assert_eq!(SIG_ROUNDED.into_parts(), (12, 0));
}

#[test]
fn canonical_rounding_vectors_and_all_eight_modes() {
  // HalfEven ties and tiny sticky above half across a 19-digit chunk boundary.
  assert_eq!(
    D18::parse("2.5")
      .unwrap()
      .rescale(0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (2, 0)
  );
  assert_eq!(
    D18::parse("3.5")
      .unwrap()
      .rescale(0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (4, 0)
  );
  assert_eq!(
    D38::parse("2.50000000000000000001")
      .unwrap()
      .rescale(0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (3, 0)
  );
  assert_eq!(
    D38::parse("-2.50000000000000000001")
      .unwrap()
      .rescale(0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-3, 0)
  );

  // Pre-round sign preserved when truncated quotient is zero.
  let neg_tenth = D18::parse("-0.1").unwrap();
  assert_eq!(
    neg_tenth
      .rescale(0, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (-1, 0)
  );
  assert_eq!(
    neg_tenth
      .rescale(0, RoundingMode::Ceiling)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  assert!(
    !neg_tenth
      .rescale(0, RoundingMode::Ceiling)
      .unwrap()
      .is_negative()
  );

  // Up05 checks divisibility of truncated quotient by 5 (including zero).
  assert_eq!(
    D18::parse("5.1")
      .unwrap()
      .rescale(0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (6, 0)
  );
  assert_eq!(
    D18::parse("6.1")
      .unwrap()
      .rescale(0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (6, 0)
  );
  assert_eq!(
    D18::parse("0.1")
      .unwrap()
      .rescale(0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    D18::parse("-0.1")
      .unwrap()
      .rescale(0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (-1, 0)
  );
  assert_eq!(
    D18::parse("5.0")
      .unwrap()
      .rescale(0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (5, 0)
  );

  // Sweep exact, below-half, tie, and above-half values across both signs and all 8 modes.
  let samples: &[(&str, i32)] = &[
    ("0.000", 0),
    ("0.1", 0),
    ("0.5", 0),
    ("0.500", 0),
    ("0.501", 0),
    ("0.499", 0),
    ("1.0", 0),
    ("1.1", 0),
    ("1.5", 0),
    ("1.6", 0),
    ("2.5", 0),
    ("3.5", 0),
    ("4.5", 0),
    ("5.0", 0),
    ("5.1", 0),
    ("5.5", 0),
    ("6.1", 0),
    ("9.9", 0),
    // drop == len vs drop > len
    ("500e-3", 0),
    ("499e-3", 0),
    ("501e-3", 0),
    ("999e-4", 0),
  ];

  for &(text, target) in samples {
    for sign in ["", "-"] {
      let signed_text = format!("{sign}{text}");
      let v = D18::parse(&signed_text).unwrap();
      let (c, s) = v.into_parts();
      let drop = u32::try_from(i64::from(s) - i64::from(target)).unwrap();
      for mode in ALL_MODES {
        let got = v.rescale(target, mode).unwrap();
        let expected = if drop == 0 {
          BigInt::from(c)
        } else {
          reference_round_div_pow10(&BigInt::from(c), drop, mode)
        };
        assert_eq!(
          BigInt::from(got.into_parts().0),
          expected,
          "text={signed_text} mode={mode:?}"
        );
        assert_eq!(got.scale(), target);
      }
    }
  }
}

#[test]
fn chunk_boundary_ties_across_u32_u64_and_u128() {
  // Test drop = 9, 10, 18, 19, 20, 37, 38, 39 around exact ties and +/- 1 ulp.
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;

  for drop in [9_u32, 10, 18, 19, 20, 37, 38, 39] {
    let ten_drop = BigInt::from(10_u32).pow(drop);
    let half = &ten_drop / 2_u32;
    let base_q = if drop <= 36 {
      BigInt::from(2_u32) * &ten_drop
    } else {
      BigInt::from(0_u32)
    };
    let candidates = [
      &base_q + &half - 1_u32,
      &base_q + &half,
      &base_q + &half + 1_u32,
    ];
    for mag in candidates {
      let digits_str = mag.to_string();
      if digits_str.len() > 38 {
        continue;
      }
      for neg in [false, true] {
        let signed = if neg { -mag.clone() } else { mag.clone() };
        let text = format!("{signed}e-{drop}");
        let d38 = D38::parse(&text).unwrap();
        let w32 = Wide32::parse(&text).unwrap();
        let d76 = D76::parse(&text).unwrap();
        for mode in ALL_MODES {
          let expected = reference_round_div_pow10(&signed, drop, mode).to_string();
          assert_eq!(
            d38.rescale(0, mode).unwrap().as_repr().to_string(),
            expected,
            "D38 drop={drop} text={text} mode={mode:?}"
          );
          assert_eq!(
            w32.rescale(0, mode).unwrap().as_repr().to_string(),
            expected,
            "Wide32 drop={drop} text={text} mode={mode:?}"
          );
          assert_eq!(
            d76.rescale(0, mode).unwrap().as_repr().to_string(),
            expected,
            "D76 drop={drop} text={text} mode={mode:?}"
          );
        }
      }
    }
  }

  // `drop = 39 > D = 38`: tiny-cut branch gives q = 0, lost = true, half = Less.
  let tiny39 = D38::parse(&format!("{}e-39", "9".repeat(38))).unwrap();
  assert_eq!(
    tiny39
      .rescale(0, RoundingMode::HalfUp)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  assert_eq!(
    tiny39.rescale(0, RoundingMode::Up).unwrap().into_parts(),
    (1, 0)
  );
  assert_eq!(
    tiny39.rescale(0, RoundingMode::Up05).unwrap().into_parts(),
    (1, 0)
  );

  // 308-digit unsigned u1024 and Uint<U1024, [u32; 32]> multi-chunk exact ties.
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let tie_text = format!("25{}e-307", "0".repeat(306));
  let above_text = format!("25{}1e-307", "0".repeat(305));
  for (text, expected_even) in [(&tie_text, "2"), (&above_text, "3")] {
    let m64 = Max64::parse(text).unwrap();
    let m32 = Max32::parse(text).unwrap();
    assert_eq!(
      m64
        .rescale(0, RoundingMode::HalfEven)
        .unwrap()
        .as_repr()
        .to_string(),
      expected_even
    );
    assert_eq!(
      m32
        .rescale(0, RoundingMode::HalfEven)
        .unwrap()
        .as_repr()
        .to_string(),
      expected_even
    );
  }
}

#[test]
fn rescale_exact_round_integer_and_round_dp() {
  // rescale_exact pads or strips trailing zeros, rejects nonzero loss and expansion overflow.
  let v = D18::parse("12.3400").unwrap();
  assert_eq!(v.rescale_exact(2).unwrap().into_parts(), (1234, 2));
  assert_eq!(v.rescale_exact(6).unwrap().into_parts(), (12_340_000, 6));
  assert_eq!(v.rescale_exact(1).err(), Some(DynamicDecimalError::Inexact));

  type D2 = DynamicDecimal<U2, i8>;
  let d2_one = D2::parse("1").unwrap();
  assert_eq!(d2_one.rescale_exact(1).unwrap().into_parts(), (10, 1));
  assert_eq!(
    d2_one.rescale_exact(2).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    d2_one.rescale(2, RoundingMode::Down).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Zero rescales to any i32 scale immediately.
  let z = D2::from_parts(0, i32::MAX).unwrap();
  assert_eq!(
    z.rescale_exact(i32::MIN).unwrap().into_parts(),
    (0, i32::MIN)
  );
  assert_eq!(
    z.rescale(i32::MIN, RoundingMode::Up).unwrap().into_parts(),
    (0, i32::MIN)
  );

  // round_integer targets scale 0 and may expand from negative scale (or fail OutOfRange).
  assert_eq!(
    D18::from_parts(12, -2)
      .unwrap()
      .round_integer(RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (1200, 0)
  );
  assert_eq!(
    D2::from_parts(12, -1)
      .unwrap()
      .round_integer(RoundingMode::Down)
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // round_dp caps places without padding and handles places == u32::MAX cleanly.
  assert_eq!(
    D18::parse("1.235")
      .unwrap()
      .round_dp(2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (124, 2)
  );
  assert_eq!(
    D18::parse("1.2")
      .unwrap()
      .round_dp(4, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (12, 1)
  );
  assert_eq!(
    D18::from_parts(12, -3)
      .unwrap()
      .round_dp(0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (12, -3)
  );
  let max_scale = D18::from_parts(7, i32::MAX).unwrap();
  assert_eq!(
    max_scale
      .round_dp(u32::MAX, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (7, i32::MAX)
  );
  assert_eq!(
    max_scale
      .round_dp(0, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
}

#[test]
fn round_significant_carry_and_scale_bounds() {
  let p2 = NonZeroU32::new(2).unwrap();
  let p1 = NonZeroU32::new(1).unwrap();

  // 1.200 -> 12 @ 1; 999 -> 10 @ -2.
  assert_eq!(
    D18::parse("1.200")
      .unwrap()
      .round_significant(p2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (12, 1)
  );
  assert_eq!(
    D18::parse("999")
      .unwrap()
      .round_significant(p2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (10, -2)
  );
  assert_eq!(
    D18::parse("-999")
      .unwrap()
      .round_significant(p2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-10, -2)
  );
  // Single-digit carry: 99 -> 1 @ -2 under HalfUp, 9 @ -1 under Down.
  assert_eq!(
    D18::parse("99")
      .unwrap()
      .round_significant(p1, RoundingMode::HalfUp)
      .unwrap()
      .into_parts(),
    (1, -2)
  );
  assert_eq!(
    D18::parse("99")
      .unwrap()
      .round_significant(p1, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (9, -1)
  );

  // Carry below i32::MIN fails with ScaleOutOfRange; non-carrying succeeds at i32::MIN.
  assert_eq!(
    D18::from_parts(999, i32::MIN + 1)
      .unwrap()
      .round_significant(p2, RoundingMode::HalfEven)
      .err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(
    D18::from_parts(994, i32::MIN + 1)
      .unwrap()
      .round_significant(p2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (99, i32::MIN)
  );
  assert_eq!(
    D18::from_parts(123, i32::MIN)
      .unwrap()
      .round_significant(p2, RoundingMode::Down)
      .err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );

  // Zero and p >= L are left unchanged, including p = NonZeroU32::MAX (never materializes 10^p).
  assert_eq!(
    D18::from_parts(0, 7)
      .unwrap()
      .round_significant(p1, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (0, 7)
  );
  assert_eq!(
    D18::from_parts(123, i32::MIN)
      .unwrap()
      .round_significant(NonZeroU32::MAX, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (123, i32::MIN)
  );

  // Wide b32 and b64 carry to 10^p.
  let wide_nines = D76::parse(&"9".repeat(50)).unwrap();
  let p40 = NonZeroU32::new(40).unwrap();
  let wide_carried = wide_nines
    .round_significant(p40, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(wide_carried.scale(), -11);
  assert_eq!(
    wide_carried.as_repr().to_string(),
    format!("1{}", "0".repeat(39))
  );
}

fn round_generic<T: VariableScale>(text: &str) -> T {
  let v = T::parse(text).unwrap();
  let p2 = NonZeroU32::new(2).unwrap();
  let _ = v.rescale_exact(v.scale()).unwrap();
  let _ = v.round_integer(RoundingMode::HalfEven).unwrap();
  let _ = v.round_dp(2, RoundingMode::HalfEven).unwrap();
  v.round_significant(p2, RoundingMode::HalfEven).unwrap()
}

#[test]
fn generic_variable_scale_and_compact_rounding() {
  type Compact = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  assert_eq!(
    round_generic::<Compact>("1.200").as_repr().to_string(),
    "12"
  );
  assert_eq!(round_generic::<Compact>("1.200").scale(), 1);
  assert_eq!(
    round_generic::<DynamicDecimal<U18, u64>>("999").into_parts(),
    (10, -2)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_rounding() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b = BoxedSmall::parse("-2.5").unwrap();
  assert_eq!(
    b.rescale(0, RoundingMode::HalfEven).unwrap().to_string(),
    "-2"
  );
  assert_eq!(b.rescale_exact(0).err(), Some(DynamicDecimalError::Inexact));
  assert_eq!(round_generic::<BoxedSmall>("999").scale(), -2);

  let r = RcWide::parse("2.50000000000000000001").unwrap();
  assert_eq!(
    r.rescale(0, RoundingMode::HalfEven).unwrap().to_string(),
    "3"
  );
  assert_eq!(
    r.round_significant(NonZeroU32::new(2).unwrap(), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "2.5"
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_rounding() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("5.1").unwrap();
  assert_eq!(a.rescale(0, RoundingMode::Up05).unwrap().to_string(), "6");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_rounding() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t = TriWide::parse("-0.1").unwrap();
  assert_eq!(t.rescale(0, RoundingMode::Floor).unwrap().to_string(), "-1");
  assert_eq!(
    t.rescale(0, RoundingMode::Ceiling).unwrap().to_string(),
    "0"
  );
}
