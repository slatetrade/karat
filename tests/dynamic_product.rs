use core::{any::TypeId, cmp::Ordering};

use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D28, D38, D76, D307},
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

/// Independent BigInt oracle for `mul_round(a * b, target, mode)`.
fn reference_mul_round(
  a_coeff: &BigInt,
  a_scale: i32,
  b_coeff: &BigInt,
  b_scale: i32,
  target: i32,
  mode: RoundingMode,
  digits: u32,
) -> Result<BigInt, DynamicDecimalError> {
  let zero_u = BigUint::from(0_u32);
  let max_mag = BigUint::from(10_u32).pow(digits) - 1_u32;
  let prod = a_coeff * b_coeff;
  if *prod.magnitude() == zero_u {
    return Ok(BigInt::from(0_u32));
  }
  let neg = prod.sign() == Sign::Minus;
  let shift = i64::from(target) - i64::from(a_scale) - i64::from(b_scale);
  if shift >= 0 {
    if shift >= i64::from(digits) {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let scaled = prod.magnitude() * BigUint::from(10_u32).pow(shift as u32);
    if scaled > max_mag {
      return Err(DynamicDecimalError::OutOfRange);
    }
    return Ok(if neg {
      -BigInt::from(scaled)
    } else {
      BigInt::from(scaled)
    });
  }
  let drop = (-shift) as u64;
  let (q, r, denom) = if drop > u64::from(2 * digits) {
    (zero_u.clone(), BigUint::from(1_u32), BigUint::from(10_u32))
  } else {
    let d = BigUint::from(10_u32).pow(drop as u32);
    let m = prod.magnitude();
    (m / &d, m % &d, d)
  };
  let rounded_mag = if r == zero_u {
    q
  } else {
    let half_ord = (&r * 2_u32).cmp(&denom);
    let odd = (&q % 2_u32) == BigUint::from(1_u32);
    let ends05 = (&q % 5_u32) == zero_u;
    let away = match mode {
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
    };
    if away { q + 1_u32 } else { q }
  };
  if rounded_mag > max_mag {
    return Err(DynamicDecimalError::OutOfRange);
  }
  if rounded_mag == zero_u {
    Ok(BigInt::from(0_u32))
  } else if neg {
    Ok(-BigInt::from(rounded_mag))
  } else {
    Ok(BigInt::from(rounded_mag))
  }
}

#[test]
fn const_mul_mul_round_and_pow() {
  const A: D18 = match D18::parse("-12.5") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const B: D18 = match D18::parse("0.40") {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const PROD: D18 = match A.try_mul(&B) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const CHECKED: Option<D18> = A.checked_mul(&B);
  const ROUNDED: D18 = match A.mul_round(&B, 1, RoundingMode::HalfEven) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const CUBE: D18 = match A.try_pow(3) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const ZERO_POW: D18 = match D18::ZERO.checked_pow(0) {
    Some(v) => v,
    None => panic!("valid"),
  };

  assert_eq!(PROD.into_parts(), (-5_000, 3));
  assert_eq!(CHECKED.unwrap().into_parts(), (-5_000, 3));
  assert_eq!(ROUNDED.into_parts(), (-50, 1));
  assert_eq!(CUBE.into_parts(), (-1_953_125, 3));
  assert_eq!(ZERO_POW.into_parts(), (1, 0));
}

#[test]
fn d2_and_d38_strict_product_and_single_round_vectors() {
  type D2 = DynamicDecimal<U2, i8>;

  // D=2 rejects 5.0 * 2 (strict rule: 100 @ 1 exceeds 99, never strips zero).
  let five_zero = D2::parse("5.0").unwrap();
  let two = D2::parse("2").unwrap();
  assert_eq!(
    five_zero.try_mul(&two).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(five_zero.checked_mul(&two), None);
  // mul_round to scale 0 fits cleanly!
  assert_eq!(
    five_zero
      .mul_round(&two, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (10, 0)
  );

  // D=2, 9.9 * 9.9 rounded to scale 0 HalfEven -> 98 (despite 9801 > 99).
  let nine_nine = D2::parse("9.9").unwrap();
  assert_eq!(
    nine_nine.try_mul(&nine_nine).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    nine_nine
      .mul_round(&nine_nine, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (98, 0)
  );
  assert_eq!(
    nine_nine
      .mul_round(&nine_nine, 0, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (99, 0)
  );

  // Rounding carry past M: 8.3 * 12 = 99.6; Down -> 99 @ 0 fits, HalfEven -> 100 > 99 overflows.
  let a83 = D2::parse("8.3").unwrap();
  let b12 = D2::parse("12").unwrap();
  assert_eq!(
    a83
      .mul_round(&b12, 0, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (99, 0)
  );
  assert_eq!(
    a83.mul_round(&b12, 0, RoundingMode::HalfEven).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // D=38, square (10^38 - 1) @ 38 to scale 0 HalfEven -> 1 despite native overflow.
  let max_frac_38 = D38::parse(&format!("0.{}", "9".repeat(38))).unwrap();
  assert_eq!(
    max_frac_38.try_mul(&max_frac_38).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    max_frac_38
      .mul_round(&max_frac_38, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    max_frac_38
      .mul_round(&max_frac_38, 0, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  // Negative version: -((10^38 - 1) @ 38) * ((10^38 - 1) @ 38) -> -1 @ 0 under HalfEven and Floor.
  let neg_max_frac_38 = max_frac_38.try_neg().unwrap();
  assert_eq!(
    neg_max_frac_38
      .mul_round(&max_frac_38, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-1, 0)
  );
  assert_eq!(
    neg_max_frac_38
      .mul_round(&max_frac_38, 0, RoundingMode::Ceiling)
      .unwrap()
      .into_parts(),
    (0, 0)
  );

  // mul_round succeeds even when `s + t` alone overflows i32!
  let hi_a = D18::from_parts(10, i32::MAX).unwrap();
  let hi_b = D18::from_parts(1, 1).unwrap();
  assert_eq!(
    hi_a.try_mul(&hi_b).err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(
    hi_a
      .mul_round(&hi_b, i32::MAX, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (1, i32::MAX)
  );
  // Zero in try_mul checks s + t overflow; zero in mul_round always gets target scale.
  let z_hi = D18::from_parts(0, i32::MAX).unwrap();
  assert_eq!(
    z_hi.try_mul(&hi_b).err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(
    z_hi
      .mul_round(&hi_b, -5, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (0, -5)
  );
}

#[test]
fn mul_round_bigint_oracle_d2_and_wide() {
  type D2 = DynamicDecimal<U2, i8>;
  let samples: &[(i8, i32)] = &[
    (0, 2),
    (1, 0),
    (-1, 1),
    (5, 1),
    (-5, 1),
    (25, 2),
    (-25, 2),
    (83, 1),
    (99, 1),
    (-99, 2),
  ];
  for &(ac, asc) in samples {
    let a = D2::from_parts(ac, asc).unwrap();
    for &(bc, bsc) in samples {
      let b = D2::from_parts(bc, bsc).unwrap();
      for target in [-1, 0, 1, 2, 4] {
        for mode in ALL_MODES {
          let got = a.mul_round(&b, target, mode);
          let expected = reference_mul_round(
            &BigInt::from(ac),
            asc,
            &BigInt::from(bc),
            bsc,
            target,
            mode,
            2,
          );
          match (got, expected) {
            (Ok(v), Ok(ec)) => {
              assert_eq!(BigInt::from(v.into_parts().0), ec);
              assert_eq!(v.scale(), target);
            }
            (Err(ge), Err(ee)) => assert_eq!(ge, ee),
            (g, e) => panic!(
              "mul_round mismatch ({ac},{asc})*({bc},{bsc}) target={target} mode={mode:?}: got={g:?} exp={e:?}"
            ),
          }
        }
      }
    }
  }

  // Wide [u32; 5], D76 [u64; 4], D307 [u64; 16], u1024 (U308), and Uint<U1024, [u32; 32]>:
  // squaring `(10^D - 1) @ D` rounded to scale 0 HalfEven -> `1 @ 0` despite 2N product!
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;

  let w32 = Wide32::parse(&format!("-0.{}", "9".repeat(38))).unwrap();
  assert_eq!(
    w32.try_mul(&w32).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    w32
      .mul_round(&w32, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );

  let d76 = D76::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  assert_eq!(
    d76.try_mul(&d76).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    d76
      .mul_round(&d76, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );

  let d307 = D307::parse(&format!("-0.{}", "9".repeat(307))).unwrap();
  assert_eq!(
    d307
      .mul_round(&d307, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );

  let max_str = format!("0.{}", "9".repeat(308));
  let m64 = Max64::parse(&max_str).unwrap();
  let m32 = Max32::parse(&max_str).unwrap();
  assert_eq!(
    m64.try_mul(&m64).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    m32.try_mul(&m32).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    m64
      .mul_round(&m64, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(
    m32
      .mul_round(&m32, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(
    m64
      .mul_round(&m64, 0, RoundingMode::Down)
      .unwrap()
      .to_string(),
    "0"
  );
}

#[test]
fn power_edge_cases_and_wide_powers() {
  type D2 = DynamicDecimal<U2, i8>;

  // 0^0 is 1 @ 0, even at extreme scales.
  assert_eq!(
    D18::from_parts(0, i32::MAX)
      .unwrap()
      .try_pow(0)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    D18::from_parts(-999, i32::MIN)
      .unwrap()
      .try_pow(0)
      .unwrap()
      .into_parts(),
    (1, 0)
  );

  // (-1)^u32::MAX -> -1 @ 0; (-1)^(u32::MAX - 1) -> 1 @ 0.
  let neg_one = D18::from_parts(-1, 0).unwrap();
  assert_eq!(neg_one.try_pow(u32::MAX).unwrap().into_parts(), (-1, 0));
  assert_eq!(neg_one.try_pow(u32::MAX - 1).unwrap().into_parts(), (1, 0));

  // n = 1 at M does not square M and succeeds.
  let max_d2 = D2::from_parts(99, 5).unwrap();
  assert_eq!(max_d2.try_pow(1).unwrap().into_parts(), (99, 5));
  assert_eq!(
    max_d2.try_pow(2).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D2::from_parts(-9, 1)
      .unwrap()
      .try_pow(2)
      .unwrap()
      .into_parts(),
    (81, 2)
  );
  assert_eq!(
    D2::from_parts(2, 1)
      .unwrap()
      .try_pow(6)
      .unwrap()
      .into_parts(),
    (64, 6)
  );
  assert_eq!(
    D2::from_parts(2, 1).unwrap().try_pow(7).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Zero scale overflow reports ScaleOutOfRange.
  let z_scaled = D18::from_parts(0, 1000).unwrap();
  assert_eq!(
    z_scaled.try_pow(u32::MAX).err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  assert_eq!(z_scaled.checked_pow(u32::MAX), None);
  let z_neg_scaled = D18::from_parts(0, -1000).unwrap();
  assert_eq!(
    z_neg_scaled.try_pow(u32::MAX).err(),
    Some(DynamicDecimalError::ScaleOutOfRange)
  );
  // Zero within i32 scale bounds scales zero cleanly.
  assert_eq!(
    D18::from_parts(0, 5)
      .unwrap()
      .try_pow(4)
      .unwrap()
      .into_parts(),
    (0, 20)
  );

  // Wide powers: 3^100 in D76 and 2^1023 in u1024 (U308) and Uint<U1024, [u32; 32]>.
  let three_76 = D76::parse("0.3").unwrap();
  let p100 = three_76.try_pow(100).unwrap();
  assert_eq!(p100.scale(), 100);
  assert_eq!(
    p100.as_repr().to_string(),
    BigInt::from(3_u32).pow(100).to_string()
  );

  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  let two_64 = Max64::parse("2").unwrap();
  let two_32 = Max32::parse("2").unwrap();
  let pow1023 = BigUint::from(2_u32).pow(1023).to_string();
  assert_eq!(two_64.try_pow(1023).unwrap().to_string(), pow1023);
  assert_eq!(two_32.try_pow(1023).unwrap().to_string(), pow1023);
  assert_eq!(
    two_64.try_pow(1024).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    two_32.try_pow(1024).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn d28_alias_layout_and_generic_product() {
  // D28 is DynamicDecimal<U28> over i128 (32 bytes where i128 has 16-byte alignment);
  // DynamicDecimal<U28, Int<U96, [u32; 3]>> is the 16-byte compact alternative.
  assert_eq!(
    TypeId::of::<DynamicDecimal<U28>>(),
    TypeId::of::<DynamicDecimal<U28, i128>>()
  );
  assert_eq!(TypeId::of::<D28>(), TypeId::of::<DynamicDecimal<U28>>());
  assert_eq!(size_of::<D28>(), size_of::<DynamicDecimal<U28, i128>>());
  if align_of::<i128>() == 16 {
    assert_eq!(size_of::<D28>(), 32);
    assert_eq!(align_of::<D28>(), 16);
  }
  assert_eq!(D28::DIGITS, 28);

  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  if align_of::<u32>() == 4 && align_of::<i32>() == 4 {
    assert_eq!(size_of::<Compact28>(), 16);
    assert_eq!(align_of::<Compact28>(), 4);
  }

  fn mul_and_pow_generic<T: VariableScale>(a: &str, b: &str) -> (T, T, T) {
    let x = T::parse(a).unwrap();
    let y = T::parse(b).unwrap();
    let exact = x.try_mul(&y).unwrap();
    let rounded = x.mul_round(&y, 2, RoundingMode::HalfEven).unwrap();
    let sq = x.try_pow(2).unwrap();
    (exact, rounded, sq)
  }

  let (exact, rounded, sq) = mul_and_pow_generic::<D28>("-12.345", "2.00");
  assert_eq!(exact.to_string(), "-24.69000");
  assert_eq!(rounded.to_string(), "-24.69");
  assert_eq!(sq.to_string(), "152.399025");

  let (u_exact, u_rounded, u_sq) =
    mul_and_pow_generic::<DynamicDecimal<U18, u64>>("12.345", "2.00");
  assert_eq!(u_exact.to_string(), "24.69000");
  assert_eq!(u_rounded.to_string(), "24.69");
  assert_eq!(u_sq.to_string(), "152.399025");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_mul_mul_round_and_pow() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b = BoxedSmall::parse("-3.5").unwrap();
  assert_eq!(b.try_mul(&b).unwrap().to_string(), "12.25");
  assert_eq!(
    b.mul_round(&b, 1, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "12.2"
  );
  assert_eq!(b.try_pow(3).unwrap().to_string(), "-42.875");

  let r = RcWide::parse(&format!("0.{}", "9".repeat(76))).unwrap();
  assert_eq!(r.try_mul(&r).err(), Some(DynamicDecimalError::OutOfRange));
  assert_eq!(
    r.mul_round(&r, 0, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "1"
  );
  assert_eq!(r.try_pow(0).unwrap().to_string(), "1");
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_mul_and_pow() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Uint<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::parse("1.5").unwrap();
  assert_eq!(a.try_pow(4).unwrap().to_string(), "5.0625");
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_mul_and_pow() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t = TriWide::parse("-2.5").unwrap();
  assert_eq!(
    t.mul_round(&t, 1, RoundingMode::HalfEven)
      .unwrap()
      .to_string(),
    "6.2"
  );
}
