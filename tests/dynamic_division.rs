use core::cmp::Ordering;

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
  const CHECKED: Option<D18> = ONE.checked_div(&THREE, 6, RoundingMode::HalfEven);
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
  assert!(INEXACT);
  assert!(DIV_ZERO);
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
      x.checked_div(&y, scale, RoundingMode::HalfEven),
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
