use core::{cmp::Ordering, num::NonZeroU32};

use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D28, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U38, U160, U308, U1024},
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

/// Independent BigInt rational oracle for `div_round` / `div_exact_at`.
fn reference_div_at(
  a_coeff: &BigInt,
  a_scale: i32,
  b_coeff: &BigInt,
  b_scale: i32,
  target: i32,
  mode: Option<RoundingMode>,
  digits: u32,
) -> Result<BigInt, DynamicDecimalError> {
  let zero = BigUint::from(0_u32);
  if *b_coeff.magnitude() == zero {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if *a_coeff.magnitude() == zero {
    return Ok(BigInt::from(0_u32));
  }
  let max_mag = BigUint::from(10_u32).pow(digits) - 1_u32;
  let neg = (a_coeff.sign() == Sign::Minus) ^ (b_coeff.sign() == Sign::Minus);
  let shift = i64::from(target) + i64::from(b_scale) - i64::from(a_scale);
  let a_mag = a_coeff.magnitude();
  let b_mag = b_coeff.magnitude();
  let len_a = a_mag.to_string().len() as i64;
  let len_b = b_mag.to_string().len() as i64;
  let h = len_a + shift - len_b;
  if h > i64::from(digits) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let (q, r, denom) = if h < -1 {
    (zero.clone(), BigUint::from(1_u32), BigUint::from(10_u32))
  } else if shift >= 0 {
    let num = a_mag * BigUint::from(10_u32).pow(shift as u32);
    (&num / b_mag, &num % b_mag, b_mag.clone())
  } else {
    let den = b_mag * BigUint::from(10_u32).pow((-shift) as u32);
    (a_mag / &den, a_mag % &den, den)
  };
  let rounded_mag = match mode {
    None => {
      if q > max_mag {
        return Err(DynamicDecimalError::OutOfRange);
      }
      if r != zero {
        return Err(DynamicDecimalError::Inexact);
      }
      q
    }
    Some(m) => {
      let away = if r == zero {
        false
      } else {
        let half_ord = (&r * 2_u32).cmp(&denom);
        let odd = (&q % 2_u32) == BigUint::from(1_u32);
        let ends05 = (&q % 5_u32) == zero;
        match m {
          RoundingMode::Up => true,
          RoundingMode::Down => false,
          RoundingMode::Ceiling => !neg,
          RoundingMode::Floor => neg,
          RoundingMode::HalfUp => half_ord != Ordering::Less,
          RoundingMode::HalfDown => half_ord == Ordering::Greater,
          RoundingMode::HalfEven => match half_ord {
            Ordering::Less => false,
            Ordering::Equal => odd,
            Ordering::Greater => true,
          },
          RoundingMode::Up05 => ends05,
        }
      };
      let out = if away { q + 1_u32 } else { q };
      if out > max_mag {
        return Err(DynamicDecimalError::OutOfRange);
      }
      out
    }
  };
  if rounded_mag == zero {
    Ok(BigInt::from(0_u32))
  } else if neg {
    Ok(-BigInt::from(rounded_mag))
  } else {
    Ok(BigInt::from(rounded_mag))
  }
}

#[test]
fn const_div_round_and_exact_at() {
  const ONE: D18 = D18::ONE;
  const THREE: D18 = match D18::from_parts(3, 0) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const FOUR: D18 = match D18::from_parts(4, 0) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const THIRD: D18 = match ONE.div_round(&THREE, 6, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const CHECKED: Option<D18> = ONE.checked_div_round(&THREE, 6, RoundingMode::HalfEven);
  const QUARTER: D18 = match ONE.div_exact_at(&FOUR, 2) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const INEXACT: bool = matches!(
    ONE.div_exact_at(&THREE, 6),
    Err(DynamicDecimalError::Inexact)
  );
  const DIV_ZERO: bool = matches!(
    D18::ZERO.div_round(&D18::ZERO, 0, RoundingMode::HalfEven),
    Err(DynamicDecimalError::DivisionByZero)
  );

  assert_eq!(THIRD.into_parts(), (333_333, 6));
  assert_eq!(CHECKED.unwrap().into_parts(), (333_333, 6));
  assert_eq!(QUARTER.into_parts(), (25, 2));
  const { assert!(INEXACT) };
  const { assert!(DIV_ZERO) };
}

#[test]
fn explicit_scale_division_vectors_and_boundaries() {
  type D2 = DynamicDecimal<U2, i8>;

  // 1/3 at scale 6: exact-at is Inexact, HalfEven is 333333 @ 6.
  let one = D18::ONE;
  let three = D18::from_parts(3, 0).unwrap();
  assert_eq!(
    one.div_exact_at(&three, 6).err(),
    Some(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    one
      .div_round(&three, 6, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (333_333, 6)
  );

  // D=2: 99/1 at 0 works, 99/1 at 1 fails OutOfRange.
  let d2_99 = D2::from_parts(99, 0).unwrap();
  let d2_1 = D2::from_parts(1, 0).unwrap();
  assert_eq!(
    d2_99
      .div_round(&d2_1, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (99, 0)
  );
  assert_eq!(
    d2_99.div_round(&d2_1, 1, RoundingMode::Down).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // Exact-at: OutOfRange wins over Inexact when truncated quotient exceeds M.
  let d2_98 = D2::from_parts(98, 0).unwrap();
  let d2_3 = D2::from_parts(3, 0).unwrap();
  assert_eq!(
    d2_98.div_exact_at(&d2_3, 1).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Ties, pre-round sign when q == 0, and Up05.
  let d2_5 = D2::from_parts(5, 0).unwrap();
  let d2_6 = D2::from_parts(6, 0).unwrap();
  let d2_10 = D2::from_parts(10, 0).unwrap();
  assert_eq!(
    d2_5
      .div_round(&d2_10, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  assert_eq!(
    d2_6
      .div_round(&d2_10, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (1, 0)
  );

  let neg_one = D2::from_parts(-1, 0).unwrap();
  let twenty = D2::from_parts(20, 0).unwrap();
  assert_eq!(
    neg_one
      .div_round(&twenty, 0, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (-1, 0)
  );
  let ceil_zero = neg_one
    .div_round(&twenty, 0, RoundingMode::Ceiling)
    .unwrap();
  assert_eq!(ceil_zero.into_parts(), (0, 0));
  assert!(!ceil_zero.is_negative());

  // Positive dividend divided by negative divisor preserves negative pre-round sign.
  let neg_twenty = D2::from_parts(-20, 0).unwrap();
  assert_eq!(
    d2_1
      .div_round(&neg_twenty, 0, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (-1, 0)
  );

  // Up05: 51/10 -> 6, 61/10 -> 6.
  assert_eq!(
    D2::from_parts(51, 0)
      .unwrap()
      .div_round(&d2_10, 0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (6, 0)
  );
  assert_eq!(
    D2::from_parts(61, 0)
      .unwrap()
      .div_round(&d2_10, 0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (6, 0)
  );

  // h boundaries: h = -2 (tiny), h = -1 (can reach half: 5 / 10 at scale 0), h = D, h = D + 1.
  // h = -2: 99 / 10 at scale -3 => len_a=2, len_b=2, shift=-3, h=-3; 9 / 10 at scale -1 => h=-1;
  // 9 / 99 at scale -1 => len_a=1, len_b=2, shift=-1, h=-2 (9/990 < 0.01).
  let d2_9 = D2::from_parts(9, 0).unwrap();
  assert_eq!(
    d2_9
      .div_round(&d2_99, -1, RoundingMode::HalfUp)
      .unwrap()
      .into_parts(),
    (0, -1)
  );
  assert_eq!(
    d2_9
      .div_round(&d2_99, -1, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, -1)
  );
  // h = -1 reaching exact half: 5 / 10 at scale 0 => len_a=1, len_b=2, shift=0, h=-1, ratio=0.5.
  assert_eq!(
    d2_5
      .div_round(&d2_10, 0, RoundingMode::HalfUp)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  // h = D fitting: 1 / 2 at scale 2 on D=2 => len_a=1, len_b=1, shift=2, h=2 == D, ratio=50.
  let d2_2 = D2::from_parts(2, 0).unwrap();
  assert_eq!(
    d2_1
      .div_round(&d2_2, 2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (50, 2)
  );
  // h = D + 1 fails OutOfRange: 1 / 2 at scale 3 on D=2 => h = 3 > 2.
  assert_eq!(
    d2_1.div_round(&d2_2, 3, RoundingMode::Down).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Extreme scale endpoints: 1 @ MAX / 1 @ MIN at scale 0 -> shift = 0 + MIN - MAX (h << -1).
  let tiny_div = D18::from_parts(1, i32::MAX)
    .unwrap()
    .div_round(&D18::from_parts(1, i32::MIN).unwrap(), 0, RoundingMode::Up)
    .unwrap();
  assert_eq!(tiny_div.into_parts(), (1, 0));
  assert_eq!(
    D18::from_parts(1, i32::MIN)
      .unwrap()
      .div_round(
        &D18::from_parts(1, i32::MAX).unwrap(),
        0,
        RoundingMode::Down
      )
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // Zero dividend returns 0 @ target even when s - t overflows i32.
  assert_eq!(
    D18::from_parts(0, i32::MIN)
      .unwrap()
      .div_round(
        &D18::from_parts(1, i32::MAX).unwrap(),
        i32::MAX,
        RoundingMode::Up
      )
      .unwrap()
      .into_parts(),
    (0, i32::MAX)
  );

  // D=38: M / M at scale 37 gives 10^37 @ 37 (exercises [u64; 4] scaling beyond u128!).
  let m38 = D38::parse(&"9".repeat(38)).unwrap();
  let m_over_m = m38.div_round(&m38, 37, RoundingMode::HalfEven).unwrap();
  assert_eq!(m_over_m.into_parts(), (10_i128.pow(37), 37));
  assert_eq!(
    m38.div_exact_at(&m38, 37).unwrap().into_parts(),
    (10_i128.pow(37), 37)
  );
  assert_eq!(
    m38.div_round(&m38, 38, RoundingMode::Down).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn div_at_bigint_oracle_and_wide_storages() {
  type D2 = DynamicDecimal<U2, i8>;
  let samples: &[(i8, i32)] = &[
    (0, 1),
    (1, 0),
    (-1, 1),
    (3, 0),
    (-5, 1),
    (7, -1),
    (10, 0),
    (25, 2),
    (-50, 1),
    (99, 0),
    (-99, 2),
  ];
  for &(ac, asc) in samples {
    let a = D2::from_parts(ac, asc).unwrap();
    for &(bc, bsc) in samples {
      let b = D2::from_parts(bc, bsc).unwrap();
      for target in [-2, 0, 1, 2] {
        // Exact-at oracle.
        let got_ex = a.div_exact_at(&b, target);
        let exp_ex = reference_div_at(
          &BigInt::from(ac),
          asc,
          &BigInt::from(bc),
          bsc,
          target,
          None,
          2,
        );
        match (got_ex, exp_ex) {
          (Ok(v), Ok(ec)) => {
            assert_eq!(BigInt::from(v.into_parts().0), ec);
            assert_eq!(v.scale(), target);
          }
          (Err(ge), Err(ee)) => assert_eq!(ge, ee),
          (g, e) => panic!(
            "exact_at mismatch ({ac},{asc})/({bc},{bsc}) target={target}: got={g:?} exp={e:?}"
          ),
        }

        // All 8 rounding modes.
        for mode in ALL_MODES {
          let got = a.div_round(&b, target, mode);
          let exp = reference_div_at(
            &BigInt::from(ac),
            asc,
            &BigInt::from(bc),
            bsc,
            target,
            Some(mode),
            2,
          );
          match (got, exp) {
            (Ok(v), Ok(ec)) => {
              assert_eq!(BigInt::from(v.into_parts().0), ec);
              assert_eq!(v.scale(), target);
            }
            (Err(ge), Err(ee)) => assert_eq!(ge, ee),
            (g, e) => panic!(
              "div_round mismatch ({ac},{asc})/({bc},{bsc}) target={target} mode={mode:?}: got={g:?} exp={e:?}"
            ),
          }
        }
      }
    }
  }

  // Wide storages: [u32; 5], D76 [u64; 4], D307 [u64; 16], u1024 (U308), Uint<U1024, [u32; 32]>.
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  let w32_m = Wide32::parse(&"9".repeat(38)).unwrap();
  assert_eq!(
    w32_m
      .div_exact_at(&w32_m, 37)
      .unwrap()
      .as_repr()
      .to_string(),
    format!("1{}", "0".repeat(37))
  );

  let d76_m = D76::parse(&"9".repeat(76)).unwrap();
  assert_eq!(
    d76_m
      .div_exact_at(&d76_m, 75)
      .unwrap()
      .as_repr()
      .to_string(),
    format!("1{}", "0".repeat(75))
  );
  // Positive and negative multi-word shifts on D76 (`2N` limb fallback in both directions).
  let d76_one = D76::ONE;
  assert_eq!(
    d76_one
      .div_round(&d76_m, 76, RoundingMode::HalfEven)
      .unwrap()
      .as_repr()
      .to_string(),
    "1"
  );
  let d76_frac = D76::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  assert_eq!(
    d76_frac
      .div_round(&d76_one, 0, RoundingMode::HalfEven)
      .unwrap()
      .as_repr()
      .to_string(),
    "1"
  );

  let d307_m = D307::parse(&"9".repeat(307)).unwrap();
  assert_eq!(
    d307_m
      .div_exact_at(&d307_m, 306)
      .unwrap()
      .as_repr()
      .to_string(),
    format!("1{}", "0".repeat(306))
  );

  let max308_str = "9".repeat(308);
  let m64 = Max64::parse(&max308_str).unwrap();
  let m32 = Max32::parse(&max308_str).unwrap();
  let expected_307 = format!("1{}", "0".repeat(307));
  assert_eq!(
    m64.div_exact_at(&m64, 307).unwrap().as_repr().to_string(),
    expected_307
  );
  assert_eq!(
    m32.div_exact_at(&m32, 307).unwrap().as_repr().to_string(),
    expected_307
  );
}

#[test]
fn generic_variable_scale_and_d28_division() {
  fn div_generic<T: VariableScale>(a: &str, b: &str, scale: i32) -> T {
    let x = T::parse(a).unwrap();
    let y = T::parse(b).unwrap();
    let r = x.div_round(&y, scale, RoundingMode::HalfEven).unwrap();
    assert_eq!(
      x.checked_div_round(&y, scale, RoundingMode::HalfEven),
      Some(r.clone())
    );
    r
  }

  assert_eq!(
    div_generic::<D28>("1", "3", 27).to_string(),
    format!("0.{}", "3".repeat(27))
  );
  assert_eq!(
    div_generic::<DynamicDecimal<U18, u64>>("2", "3", 6).to_string(),
    "0.666667"
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_division_at_scale() {
  use std::rc::Rc;

  use karat::typenum::{U28, U76, U96, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b1 = BoxedSmall::one();
  let b3 = BoxedSmall::parse("3").unwrap();
  assert_eq!(
    b1.div_round(&b3, 6, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.333333"
  );
  assert_eq!(
    b1.div_exact_at(&b3, 6).err(),
    Some(DynamicDecimalError::Inexact)
  );

  let r1 = RcWide::one();
  let r8 = RcWide::parse("8").unwrap();
  assert_eq!(r1.div_exact_at(&r8, 3).unwrap().to_string(), "0.125");
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_division_at_scale() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("1").unwrap();
  let b = ArcWide::parse("3").unwrap();
  assert_eq!(
    a.div_round(&b, 4, RoundingMode::Up).unwrap().to_string(),
    "0.3334"
  );
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_division_at_scale() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let a = TriWide::parse("-1").unwrap();
  let b = TriWide::parse("20").unwrap();
  assert_eq!(
    a.div_round(&b, 0, RoundingMode::Floor).unwrap().to_string(),
    "-1"
  );
}

/// Independent long-division termination oracle on small unsigned pairs: multiply numerator by ten
/// until divisible or a remainder repeats.
fn reference_div_exact_small(
  a: i64,
  a_scale: i32,
  b: i64,
  b_scale: i32,
  digits: u32,
) -> Result<(i128, i32), DynamicDecimalError> {
  if b == 0 {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  if a == 0 {
    let s = i64::from(a_scale) - i64::from(b_scale);
    return i32::try_from(s)
      .map(|sc| (0, sc))
      .map_err(|_| DynamicDecimalError::ScaleOutOfRange);
  }
  let neg = (a < 0) ^ (b < 0);
  let am = a.unsigned_abs() as u128;
  let bm = b.unsigned_abs() as u128;
  let mut q = am / bm;
  let mut r = am % bm;
  let mut extra = 0_i64;
  let mut seen = std::collections::HashSet::new();
  while r != 0 {
    if !seen.insert(r) {
      return Err(DynamicDecimalError::NonTerminating);
    }
    let next = r * 10;
    q = q
      .checked_mul(10)
      .and_then(|v| v.checked_add(next / bm))
      .unwrap_or(u128::MAX);
    r = next % bm;
    extra += 1;
  }
  let final_scale = i64::from(a_scale) - i64::from(b_scale) + extra;
  let out_scale = i32::try_from(final_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
  let max_mag = 10_u128.pow(digits) - 1;
  if q > max_mag {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let signed_q = if neg { -(q as i128) } else { q as i128 };
  Ok((signed_q, out_scale))
}

#[test]
fn const_and_canonical_exact_and_significant_division() {
  const P2: NonZeroU32 = match NonZeroU32::new(2) {
    Some(n) => n,
    None => panic!("nonzero"),
  };
  const P4: NonZeroU32 = match NonZeroU32::new(4) {
    Some(n) => n,
    None => panic!("nonzero"),
  };
  const EXACT_HALF: D18 = match D18::parse("1.00") {
    Ok(a) => match D18::parse("2") {
      Ok(b) => match a.div_exact(&b) {
        Ok(v) => v,
        Err(_) => panic!("exact"),
      },
      Err(_) => panic!("valid"),
    },
    Err(_) => panic!("valid"),
  };
  const SIG_HALF: D18 = match D18::ONE.div_significant(
    &match D18::from_parts(2, 0) {
      Ok(v) => v,
      Err(_) => panic!("valid"),
    },
    P4,
    RoundingMode::HalfEven,
  ) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  assert_eq!(EXACT_HALF.into_parts(), (50, 2));
  assert_eq!(SIG_HALF.into_parts(), (5000, 4));

  type D2 = DynamicDecimal<U2, i8>;
  let p3 = NonZeroU32::new(3).unwrap();

  // Failure priority: 0/0 with p > D fails DivisionByZero; 0/1 with p > D fails OutOfRange.
  assert_eq!(
    D2::ZERO
      .div_significant(&D2::ZERO, p3, RoundingMode::HalfEven)
      .err(),
    Some(DynamicDecimalError::DivisionByZero)
  );
  assert_eq!(
    D2::ZERO
      .div_significant(&D2::ONE, p3, RoundingMode::HalfEven)
      .err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // 0/1 with valid p gives 0 @ 0 regardless of operand scales.
  assert_eq!(
    D18::from_parts(0, i32::MIN)
      .unwrap()
      .div_significant(&D18::from_parts(7, i32::MAX).unwrap(), P4, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (0, 0)
  );

  // Exact division canonical vectors: 1/3 -> NonTerminating, 1.00/2 -> 50 @ 2, 6/12 -> 5 @ 1,
  // 1/8 -> 125 @ 3 (and fails OutOfRange at D=2).
  assert_eq!(
    D18::ONE.div_exact(&D18::from_parts(3, 0).unwrap()).err(),
    Some(DynamicDecimalError::NonTerminating)
  );
  assert_eq!(
    D18::ONE.checked_div_exact(&D18::from_parts(3, 0).unwrap()),
    None
  );
  // NonTerminating beats scale overflow.
  assert_eq!(
    D18::from_parts(1, i32::MAX)
      .unwrap()
      .div_exact(&D18::from_parts(3, i32::MIN).unwrap())
      .err(),
    Some(DynamicDecimalError::NonTerminating)
  );
  assert_eq!(
    D18::parse("1.00")
      .unwrap()
      .div_exact(&D18::parse("2").unwrap())
      .unwrap()
      .into_parts(),
    (50, 2)
  );
  assert_eq!(
    D18::from_parts(6, 0)
      .unwrap()
      .div_exact(&D18::from_parts(12, 0).unwrap())
      .unwrap()
      .into_parts(),
    (5, 1)
  );
  assert_eq!(
    D18::ONE
      .div_exact(&D18::from_parts(8, 0).unwrap())
      .unwrap()
      .into_parts(),
    (125, 3)
  );
  assert_eq!(
    D2::ONE.div_exact(&D2::from_parts(8, 0).unwrap()).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  // Exact zero at s = MIN, t = 1 fails ScaleOutOfRange.
  assert_eq!(
    D18::from_parts(0, i32::MIN)
      .unwrap()
      .div_exact(&D18::from_parts(1, 1).unwrap())
      .err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );

  // Significant division carry across scale boundary:
  // 999 @ MAX divided by 1 @ -2 at p = 2 HalfEven -> 10 @ MAX after carry.
  assert_eq!(
    D18::from_parts(999, i32::MAX)
      .unwrap()
      .div_significant(&D18::from_parts(1, -2).unwrap(), P2, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (10, i32::MAX)
  );
  // Non-carrying 994 @ MAX / 1 @ -2 at p = 2 needs scale MAX + 1 -> ScaleOutOfRange.
  assert_eq!(
    D18::from_parts(994, i32::MAX)
      .unwrap()
      .div_significant(&D18::from_parts(1, -2).unwrap(), P2, RoundingMode::HalfEven)
      .err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  // Carry pushing below i32::MIN fails ScaleOutOfRange.
  assert_eq!(
    D18::from_parts(999, i32::MIN + 1)
      .unwrap()
      .div_significant(&D18::ONE, P2, RoundingMode::HalfEven)
      .err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
}

#[test]
fn div_exact_small_oracle_and_wide_exact_significant() {
  type D2 = DynamicDecimal<U2, i8>;

  // Sweep small signed pairs against independent long-division remainder-cycle oracle.
  for a in [-25_i8, -12, -6, -1, 0, 1, 5, 6, 10, 12, 25, 99] {
    for b in [-12_i8, -8, -5, -3, -2, 0, 1, 2, 3, 4, 5, 6, 8, 12, 25] {
      for (sa, sb) in [(0, 0), (2, 0), (0, 2), (-1, 1)] {
        let da = D2::from_parts(a, sa).unwrap();
        let db = D2::from_parts(b, sb).unwrap();
        let got = da.div_exact(&db);
        let exp = reference_div_exact_small(i64::from(a), sa, i64::from(b), sb, 2);
        match (got, exp) {
          (Ok(v), Ok((ec, es))) => assert_eq!((i128::from(v.into_parts().0), v.scale()), (ec, es)),
          (Err(ge), Err(ee)) => assert_eq!(ge, ee),
          (g, e) => panic!("div_exact ({a},{sa})/({b},{sb}): got={g:?} exp={e:?}"),
        }
      }
    }
  }

  // Wide exact and significant division across [u32; 5], D76, D307, u1024, Uint<U1024, [u32; 32]>.
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  // 1 / 2^16 = 1 / 65536 = 0.0000152587890625 (16 decimal places, 5^16 = 152587890625).
  let w32_one = Wide32::ONE;
  let w32_65536 = Wide32::parse("65536").unwrap();
  assert_eq!(
    w32_one.div_exact(&w32_65536).unwrap().to_string(),
    "0.0000152587890625"
  );
  assert_eq!(
    w32_one.div_exact(&Wide32::parse("7").unwrap()).err(),
    Some(DynamicDecimalError::NonTerminating)
  );

  // 1 / 5^30 in D76 -> 2^30 = 1073741824 at scale 30.
  let five30 = BigInt::from(5_u32).pow(30).to_string();
  let d76_res = D76::ONE.div_exact(&D76::parse(&five30).unwrap()).unwrap();
  assert_eq!(d76_res.as_repr().to_string(), (1_u64 << 30).to_string());
  assert_eq!(d76_res.scale(), 30);

  // Significant division at full p = D = 308 on u1024 and Uint<U1024, [u32; 32]>.
  let p308 = NonZeroU32::new(308).unwrap();
  let max308 = "9".repeat(308);
  let m64 = Max64::parse(&max308).unwrap();
  let m32 = Max32::parse(&max308).unwrap();
  let m64_sig = m64
    .div_significant(&Max64::ONE, p308, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(m64_sig.coefficient_digits(), 308);
  assert_eq!(m64_sig.as_repr().to_string(), max308);
  let m32_sig = m32
    .div_significant(&Max32::ONE, p308, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(m32_sig.coefficient_digits(), 308);

  // Carry to 10^p at p = 75 on D76: (10^76 - 1) / 1 -> 10^74 @ -2.
  let d76_max = D76::parse(&"9".repeat(76)).unwrap();
  let p75 = NonZeroU32::new(75).unwrap();
  let d76_carried = d76_max
    .div_significant(&D76::ONE, p75, RoundingMode::HalfEven)
    .unwrap();
  assert_eq!(d76_carried.coefficient_digits(), 75);
  assert_eq!(d76_carried.scale(), -2);
  assert_eq!(
    d76_carried.as_repr().to_string(),
    format!("1{}", "0".repeat(74))
  );
  assert_eq!(
    D307::ONE
      .div_exact(&D307::parse("8").unwrap())
      .unwrap()
      .to_string(),
    "0.125"
  );

  // Generic VariableScale + D28 exact & significant.
  fn exact_and_sig_generic<T: VariableScale>(a: &str, b: &str) -> (T, T) {
    let x = T::parse(a).unwrap();
    let y = T::parse(b).unwrap();
    let ex = x.div_exact(&y).unwrap();
    assert_eq!(x.checked_div_exact(&y), Some(ex.clone()));
    let sg = x
      .div_significant(&y, NonZeroU32::new(4).unwrap(), RoundingMode::HalfEven)
      .unwrap();
    (ex, sg)
  }

  let (d28_ex, d28_sg) = exact_and_sig_generic::<D28>("1", "2");
  assert_eq!(d28_ex.to_string(), "0.5");
  assert_eq!(d28_sg.to_string(), "0.5000");

  let (u_ex, u_sg) = exact_and_sig_generic::<DynamicDecimal<U18, u64>>("6", "12");
  assert_eq!(u_ex.to_string(), "0.5");
  assert_eq!(u_sg.to_string(), "0.5000");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_exact_and_significant_division() {
  use std::rc::Rc;

  use karat::typenum::{U28, U76, U96, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b1 = BoxedSmall::one();
  let b8 = BoxedSmall::parse("8").unwrap();
  assert_eq!(b1.div_exact(&b8).unwrap().to_string(), "0.125");
  assert_eq!(
    b1.div_significant(&b8, NonZeroU32::new(5).unwrap(), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.12500"
  );

  let r1 = RcWide::one();
  let r3 = RcWide::parse("3").unwrap();
  assert_eq!(
    r1.div_exact(&r3).err(),
    Some(DynamicDecimalError::NonTerminating)
  );
  assert_eq!(
    r1.div_significant(&r3, NonZeroU32::new(6).unwrap(), RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "0.333333"
  );
}
