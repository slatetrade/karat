use core::cmp::Ordering;

use karat::{
  DynamicDecimal, DynamicDecimalError, Int, RoundingMode, Uint,
  aliases::{D18, D28, D38, D76, D307, f16, f128},
  bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  traits::{BinaryFloat, VariableScale},
  typenum::{U2, U18, U28, U38, U76, U96, U160, U256, U308},
  u1024,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decoded {
  Zero,
  Finite { negative: bool, sig: u128, exp: i32 },
  NotFinite,
}

#[derive(Clone, Copy)]
enum Kind {
  FiniteOnly,
  NanOnly,
  Ieee,
}

fn decode_bits(bits: u128, exp_bits: u32, sig_bits: u32, bias: i32, kind: Kind) -> Decoded {
  let sig_mask = (1_u128 << sig_bits) - 1;
  let exp_mask = (1_u128 << exp_bits) - 1;
  let frac = bits & sig_mask;
  let raw_exp = (bits >> sig_bits) & exp_mask;
  let negative = ((bits >> (exp_bits + sig_bits)) & 1) != 0;

  match kind {
    Kind::Ieee if raw_exp == exp_mask => return Decoded::NotFinite,
    Kind::NanOnly if raw_exp == exp_mask && frac == sig_mask => return Decoded::NotFinite,
    _ => {}
  }

  if raw_exp == 0 {
    if frac == 0 {
      Decoded::Zero
    } else {
      Decoded::Finite {
        negative,
        sig: frac,
        exp: 1 - bias - sig_bits as i32,
      }
    }
  } else {
    Decoded::Finite {
      negative,
      sig: (1_u128 << sig_bits) | frac,
      exp: raw_exp as i32 - bias - sig_bits as i32,
    }
  }
}

fn decode_x87(bits: u128) -> Decoded {
  let f = bits & ((1_u128 << 63) - 1);
  let j = ((bits >> 63) & 1) != 0;
  let raw_exp = ((bits >> 64) & 0x7fff) as i32;
  let negative = ((bits >> 79) & 1) != 0;

  if raw_exp == 0x7fff {
    return Decoded::NotFinite;
  }
  if raw_exp == 0 {
    if !j && f == 0 {
      Decoded::Zero
    } else {
      let sig = if j { (1_u128 << 63) | f } else { f };
      Decoded::Finite {
        negative,
        sig,
        exp: 1 - 16383 - 63,
      }
    }
  } else if !j {
    // Unnormal encoding is unsupported in X87 and acts as a signaling NaN.
    Decoded::NotFinite
  } else {
    Decoded::Finite {
      negative,
      sig: (1_u128 << 63) | f,
      exp: raw_exp - 16383 - 63,
    }
  }
}

fn exact_decimal_pair(sig: u128, exp: i32) -> (BigUint, i32) {
  let tz = sig.trailing_zeros() as i32;
  let odd = sig >> tz;
  let eff = exp + tz;
  if eff >= 0 {
    (BigUint::from(odd) << (eff as usize), 0)
  } else {
    let scale = (-eff) as u32;
    let mag = BigUint::from(odd) * BigUint::from(5_u32).pow(scale);
    (mag, scale as i32)
  }
}

fn oracle_round(
  decoded: Decoded,
  target_scale: i32,
  mode: RoundingMode,
  max_digits: u32,
  signed: bool,
) -> Result<(bool, BigUint, i32), DynamicDecimalError> {
  let (negative, sig, exp) = match decoded {
    Decoded::NotFinite => return Err(DynamicDecimalError::NotFinite),
    Decoded::Zero => return Ok((false, BigUint::from(0_u32), target_scale)),
    Decoded::Finite { negative, sig, exp } => (negative, sig, exp),
  };

  let (exact_mag, exact_scale) = exact_decimal_pair(sig, exp);
  let limit = BigUint::from(10_u32).pow(max_digits);

  let (q, lost, half) = if target_scale >= exact_scale {
    let shift = (target_scale as i64 - exact_scale as i64) as u32;
    let shifted = exact_mag * BigUint::from(10_u32).pow(shift);
    (shifted, false, Ordering::Less)
  } else {
    let drop = (exact_scale as i64 - target_scale as i64) as u64;
    let approx_digits = exact_mag.to_str_radix(10).len() as u64;
    if drop > approx_digits + 1 {
      (BigUint::from(0_u32), true, Ordering::Less)
    } else {
      let den = BigUint::from(10_u32).pow(drop as u32);
      let q = &exact_mag / &den;
      let r = &exact_mag % &den;
      let lost = r != BigUint::from(0_u32);
      let half = (&r * 2_u32).cmp(&den);
      (q, lost, half)
    }
  };

  let is_odd = (&q % 2_u32) != BigUint::from(0_u32);
  let ends_05 = (&q % 5_u32) == BigUint::from(0_u32);
  let inc = if !lost {
    false
  } else {
    match mode {
      RoundingMode::Up => true,
      RoundingMode::Down => false,
      RoundingMode::Ceiling => !negative,
      RoundingMode::Floor => negative,
      RoundingMode::HalfUp => half != Ordering::Less,
      RoundingMode::HalfDown => half == Ordering::Greater,
      RoundingMode::HalfEven => half == Ordering::Greater || (half == Ordering::Equal && is_odd),
      RoundingMode::Up05 => ends_05,
    }
  };

  let mag = if inc { q + 1_u32 } else { q };
  if mag == BigUint::from(0_u32) {
    return Ok((false, mag, target_scale));
  }
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }
  if mag >= limit {
    return Err(DynamicDecimalError::OutOfRange);
  }
  Ok((negative, mag, target_scale))
}

fn decimal_to_parts<T: VariableScale>(value: &T) -> (bool, BigUint, i32) {
  let len = value.magnitude_len();
  let mut words = vec![0_u64; len];
  let copied = value.copy_magnitude_to(&mut words).unwrap();
  assert_eq!(copied, len);
  let mut mag = BigUint::from(0_u32);
  for &w in words.iter().rev() {
    mag = (mag << 64_usize) | BigUint::from(w);
  }
  (value.is_negative(), mag, value.scale())
}

fn check_exact_and_round<B: BinaryFloat>(x: B, decoded: Decoded, scales: &[i32])
where
  B::Repr: core::fmt::Debug + PartialEq,
{
  type U18Dec = DynamicDecimal<U18, u64>;

  match decoded {
    Decoded::NotFinite => {
      assert_eq!(
        D38::exact_from_float(x),
        Err(DynamicDecimalError::NotFinite)
      );
      assert_eq!(
        D38::shortest_from_float(x),
        Err(DynamicDecimalError::NotFinite)
      );
      assert_eq!(
        U18Dec::exact_from_float(x),
        Err(DynamicDecimalError::NotFinite)
      );
      for &s in scales {
        assert_eq!(
          D38::round_from_float(x, s, RoundingMode::HalfEven),
          Err(DynamicDecimalError::NotFinite)
        );
      }
    }
    Decoded::Zero => {
      assert_eq!(D38::exact_from_float(x).unwrap().into_parts(), (0, 0));
      assert_eq!(D38::shortest_from_float(x).unwrap().into_parts(), (0, 0));
      assert_eq!(U18Dec::exact_from_float(x).unwrap().into_parts(), (0, 0));
      assert_eq!(U18Dec::shortest_from_float(x).unwrap().into_parts(), (0, 0));
      for &s in scales {
        for mode in ALL_MODES {
          assert_eq!(
            D38::round_from_float(x, s, mode).unwrap().into_parts(),
            (0, s)
          );
          assert_eq!(
            U18Dec::round_from_float(x, s, mode).unwrap().into_parts(),
            (0, s)
          );
        }
      }
    }
    Decoded::Finite { negative, sig, exp } => {
      let (exact_mag, exact_scale) = exact_decimal_pair(sig, exp);
      let limit307 = BigUint::from(10_u32).pow(307);
      if exact_mag < limit307 {
        let got = D307::exact_from_float(x).unwrap();
        assert_eq!(
          decimal_to_parts(&got),
          (negative, exact_mag.clone(), exact_scale)
        );
      } else {
        assert_eq!(
          D307::exact_from_float(x),
          Err(DynamicDecimalError::OutOfRange)
        );
      }

      // Shortest decimal parses back to the exact same bit pattern in format B.
      let shortest = D38::shortest_from_float(x).unwrap();
      let reparsed = B::parse(&shortest.to_string()).unwrap();
      assert_eq!(reparsed.to_bits(), x.to_bits());
      assert_eq!(shortest.is_negative(), negative);

      for &s in scales {
        for mode in ALL_MODES {
          let expected_s = oracle_round(decoded, s, mode, 18, true);
          let actual_s = D18::round_from_float(x, s, mode).map(|v| decimal_to_parts(&v));
          assert_eq!(actual_s, expected_s, "signed scale={s} mode={mode:?}");

          let expected_u = oracle_round(decoded, s, mode, 18, false);
          let actual_u = U18Dec::round_from_float(x, s, mode).map(|v| decimal_to_parts(&v));
          assert_eq!(actual_u, expected_u, "unsigned scale={s} mode={mode:?}");
        }
      }
    }
  }
}

#[test]
fn exhaustive_small_formats_through_8_bits() {
  for bits in 0_u8..16 {
    let x = f4e2m1::from_bits(bits);
    let dec = decode_bits(u128::from(bits), 2, 1, 1, Kind::FiniteOnly);
    check_exact_and_round(x, dec, &[-1, 0, 1, 2]);
  }
  for bits in 0_u8..64 {
    let x = f6e2m3::from_bits(bits);
    let dec = decode_bits(u128::from(bits), 2, 3, 1, Kind::FiniteOnly);
    check_exact_and_round(x, dec, &[-1, 0, 1, 3]);
  }
  for bits in 0_u8..64 {
    let x = f6e3m2::from_bits(bits);
    let dec = decode_bits(u128::from(bits), 3, 2, 3, Kind::FiniteOnly);
    check_exact_and_round(x, dec, &[-2, 0, 2, 4]);
  }
  for bits in 0_u8..=u8::MAX {
    let x = f8e4m3::from_bits(bits);
    let dec = decode_bits(u128::from(bits), 4, 3, 7, Kind::NanOnly);
    check_exact_and_round(x, dec, &[-2, 0, 2, 5]);
  }
  for bits in 0_u8..=u8::MAX {
    let x = f8e5m2::from_bits(bits);
    let dec = decode_bits(u128::from(bits), 5, 2, 15, Kind::Ieee);
    check_exact_and_round(x, dec, &[-3, 0, 2, 8]);
  }
}

#[test]
fn exhaustive_16_bit_formats() {
  let step: usize = if cfg!(miri) { 257 } else { 1 };

  let mut bits = 0_usize;
  while bits <= usize::from(u16::MAX) {
    let raw = bits as u16;
    let x = f16::from_bits(raw);
    let dec = decode_bits(u128::from(raw), 5, 10, 15, Kind::Ieee);
    match dec {
      Decoded::NotFinite => {
        assert_eq!(
          D38::exact_from_float(x),
          Err(DynamicDecimalError::NotFinite)
        );
        assert_eq!(
          D38::shortest_from_float(x),
          Err(DynamicDecimalError::NotFinite)
        );
      }
      Decoded::Zero => {
        assert_eq!(D38::exact_from_float(x).unwrap().into_parts(), (0, 0));
        assert_eq!(D38::shortest_from_float(x).unwrap().into_parts(), (0, 0));
      }
      Decoded::Finite { negative, sig, exp } => {
        let (mag, scale) = exact_decimal_pair(sig, exp);
        let got = D38::exact_from_float(x).unwrap();
        assert_eq!(decimal_to_parts(&got), (negative, mag, scale));
        let sh = D38::shortest_from_float(x).unwrap();
        assert_eq!(f16::parse(&sh.to_string()).unwrap().to_bits(), raw);
        let r0 = D18::round_from_float(x, 0, RoundingMode::HalfEven).map(|v| decimal_to_parts(&v));
        assert_eq!(r0, oracle_round(dec, 0, RoundingMode::HalfEven, 18, true));
      }
    }

    let b = bf16::from_bits(raw);
    let bdec = decode_bits(u128::from(raw), 8, 7, 127, Kind::Ieee);
    match bdec {
      Decoded::NotFinite => {
        assert_eq!(
          D38::exact_from_float(b),
          Err(DynamicDecimalError::NotFinite)
        );
        assert_eq!(
          D38::shortest_from_float(b),
          Err(DynamicDecimalError::NotFinite)
        );
      }
      Decoded::Zero => {
        assert_eq!(D38::exact_from_float(b).unwrap().into_parts(), (0, 0));
        assert_eq!(D38::shortest_from_float(b).unwrap().into_parts(), (0, 0));
      }
      Decoded::Finite { negative, sig, exp } => {
        let (mag, scale) = exact_decimal_pair(sig, exp);
        let got = D307::exact_from_float(b).unwrap();
        assert_eq!(decimal_to_parts(&got), (negative, mag, scale));
        let sh = D38::shortest_from_float(b).unwrap();
        assert_eq!(bf16::parse(&sh.to_string()).unwrap().to_bits(), raw);
        if raw <= 4 || raw >= 0x7f7c {
          let r0 = D18::round_from_float(b, 0, RoundingMode::Up).map(|v| decimal_to_parts(&v));
          assert_eq!(r0, oracle_round(bdec, 0, RoundingMode::Up, 18, true));
        }
      }
    }

    bits += step;
  }
}

#[test]
fn canonical_f64_vectors_exact_shortest_and_rounded() {
  type U2Dec = DynamicDecimal<U2, u8>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type CompactU28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Wide76 = DynamicDecimal<U76, Int<U256, [u32; 8]>>;
  type MaxU308 = DynamicDecimal<U308, u1024>;

  // 0.1_f64 = 3602879701896397 / 2^55: refuses D38, succeeds D76 with 3602879701896397 * 5^55 @ 55.
  assert_eq!(
    D38::exact_from_f64(0.1),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Wide32::exact_from_f64(0.1),
    Err(DynamicDecimalError::OutOfRange)
  );
  let exact_point_one = D76::exact_from_f64(0.1).unwrap();
  let exact_wide76 = Wide76::exact_from_f64(0.1).unwrap();
  let expected_coeff = BigUint::from(3_602_879_701_896_397_u64) * BigUint::from(5_u32).pow(55);
  assert_eq!(
    decimal_to_parts(&exact_point_one),
    (false, expected_coeff.clone(), 55)
  );
  assert_eq!(decimal_to_parts(&exact_wide76), (false, expected_coeff, 55));
  assert_eq!(D38::shortest_from_f64(0.1).unwrap().into_parts(), (1, 1));
  assert_eq!(CompactU28::shortest_from_f64(0.1).unwrap().scale(), 1);
  assert_eq!(
    CompactU28::shortest_from_f64(-0.1),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(D18::exact_from_f64(0.5).unwrap().into_parts(), (5, 1));
  assert_eq!(D18::shortest_from_f64(0.5).unwrap().into_parts(), (5, 1));

  // 1.005_f64 binary value is slightly below 1.005: direct HalfUp gives 1.00, shortest+rescale 1.01.
  let direct = D18::round_from_f64(1.005, 2, RoundingMode::HalfUp).unwrap();
  assert_eq!(direct.into_parts(), (100, 2));
  let via_shortest = D18::shortest_from_f64(1.005)
    .unwrap()
    .rescale(2, RoundingMode::HalfUp)
    .unwrap();
  assert_eq!(via_shortest.into_parts(), (101, 2));

  // At t = 0, -0.25 Ceiling gives unsigned zero and Floor fails Negative.
  assert_eq!(
    U18Dec::round_from_f64(-0.25, 0, RoundingMode::Ceiling)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  assert_eq!(
    U18Dec::round_from_f64(-0.25, 0, RoundingMode::Floor),
    Err(DynamicDecimalError::Negative)
  );

  // HalfEven on ±2.5 and ±3.5, and Up05 on 5.125.
  assert_eq!(
    D18::round_from_f64(2.5, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (2, 0)
  );
  assert_eq!(
    D18::round_from_f64(-2.5, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-2, 0)
  );
  assert_eq!(
    D18::round_from_f64(3.5, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (4, 0)
  );
  assert_eq!(
    D18::round_from_f64(-3.5, 0, RoundingMode::HalfEven)
      .unwrap()
      .into_parts(),
    (-4, 0)
  );
  assert_eq!(
    D18::round_from_f64(5.125, 0, RoundingMode::Up05)
      .unwrap()
      .into_parts(),
    (6, 0)
  );

  // n == 0 (exact half and neighbors) vs n < 0.
  let half_up = f64::from_bits(0.5_f64.to_bits() + 1);
  let half_down = f64::from_bits(0.5_f64.to_bits() - 1);
  for mode in ALL_MODES {
    for &x in &[
      0.5_f64, -0.5, half_up, -half_up, half_down, -half_down, 0.0625, -0.0625,
    ] {
      let dec = decode_bits(u128::from(x.to_bits()), 11, 52, 1023, Kind::Ieee);
      let got_s = D18::round_from_f64(x, 0, mode).map(|v| decimal_to_parts(&v));
      assert_eq!(got_s, oracle_round(dec, 0, mode, 18, true));
      let got_u = U18Dec::round_from_f64(x, 0, mode).map(|v| decimal_to_parts(&v));
      assert_eq!(got_u, oracle_round(dec, 0, mode, 18, false));
    }
  }

  // Smallest positive f64 (2^-1074) needs 751 digits at scale 1074.
  let min_sub = f64::from_bits(1);
  assert_eq!(
    D307::exact_from_f64(min_sub),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    MaxU308::exact_from_f64(min_sub),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::round_from_f64(min_sub, 0, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    D18::round_from_f64(min_sub, 0, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  assert_eq!(
    D18::round_from_f64(min_sub, 324, RoundingMode::HalfUp)
      .unwrap()
      .into_parts(),
    (5, 324)
  );
  assert_eq!(
    D18::shortest_from_f64(min_sub).unwrap().into_parts(),
    (5, 324)
  );

  // Exact 1000.0 gives (1000, 0), shortest gives (1, -3), and exact-at-negative-scale stays exact.
  assert_eq!(D18::exact_from_f64(1000.0).unwrap().into_parts(), (1000, 0));
  assert_eq!(
    D18::shortest_from_f64(1000.0).unwrap().into_parts(),
    (1, -3)
  );
  for mode in ALL_MODES {
    assert_eq!(
      D18::round_from_f64(1000.0, -3, mode).unwrap().into_parts(),
      (1, -3)
    );
    assert_eq!(
      D18::round_from_f64(1000.0, 2, mode).unwrap().into_parts(),
      (100_000, 2)
    );
  }

  // Extreme i32 scales: zeros keep scale; nonzero overflows at i32::MAX and underflows at i32::MIN.
  assert_eq!(
    D18::round_from_f64(-0.0, i32::MIN, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (0, i32::MIN)
  );
  assert_eq!(
    U18Dec::round_from_f64(-0.0, i32::MAX, RoundingMode::Floor)
      .unwrap()
      .into_parts(),
    (0, i32::MAX)
  );
  assert_eq!(
    D18::round_from_f64(1.0, i32::MAX, RoundingMode::Down),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    U2Dec::round_from_f64(-1.0, i32::MAX, RoundingMode::Down),
    Err(DynamicDecimalError::Negative)
  );
  assert_eq!(
    D18::round_from_f64(1.0, i32::MIN, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (0, i32::MIN)
  );
  assert_eq!(
    D18::round_from_f64(1.0, i32::MIN, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, i32::MIN)
  );

  // Const evaluation agrees with runtime generic calls across native and array storages.
  const C_EXACT: D18 = match D18::exact_from_f64(0.5) {
    Ok(v) => v,
    Err(_) => panic!("exact"),
  };
  const C_SHORT: D18 = match D18::shortest_from_f64(1000.0) {
    Ok(v) => v,
    Err(_) => panic!("short"),
  };
  const C_ROUND: Compact28 = match Compact28::round_from_f64(1.005, 2, RoundingMode::HalfUp) {
    Ok(v) => v,
    Err(_) => panic!("round"),
  };
  const C_NAN: Result<D18, DynamicDecimalError> = D18::exact_from_f64(f64::NAN);
  assert_eq!(
    C_EXACT,
    <D18 as VariableScale>::exact_from_float(0.5_f64).unwrap()
  );
  assert_eq!(
    C_SHORT,
    <D18 as VariableScale>::shortest_from_float(1000.0_f64).unwrap()
  );
  assert_eq!(
    C_ROUND,
    <Compact28 as VariableScale>::round_from_float(1.005_f64, 2, RoundingMode::HalfUp).unwrap()
  );
  assert_eq!(C_NAN, Err(DynamicDecimalError::NotFinite));
  assert_eq!(
    D28::exact_from_f64(f64::INFINITY),
    Err(DynamicDecimalError::NotFinite)
  );
  assert_eq!(
    D28::shortest_from_f64(f64::NEG_INFINITY),
    Err(DynamicDecimalError::NotFinite)
  );
}

#[test]
fn f32_f80_and_f128_long_scratch_and_x87_encodings() {
  // f32 samples including subnormal and max.
  for x in [
    0.0_f32,
    -0.0_f32,
    0.1_f32,
    -1.5_f32,
    f32::MIN_POSITIVE,
    f32::from_bits(1),
    f32::MAX,
    f32::NAN,
    f32::INFINITY,
  ] {
    let dec = decode_bits(u128::from(x.to_bits()), 8, 23, 127, Kind::Ieee);
    check_exact_and_round(x, dec, &[-3, 0, 2, 10]);
  }

  // X87 unsupported encodings must be rejected as NotFinite.
  let unnormal = f80::from_bits((1_u128 << 64) | 1);
  let pseudo_inf = f80::from_bits(0x7fff_u128 << 64);
  let pseudo_nan = f80::from_bits((0x7fff_u128 << 64) | 1);
  let pseudo_denormal = f80::from_bits(1_u128 << 63); // 2^-16382, finite!
  assert_eq!(decode_x87(unnormal.to_bits()), Decoded::NotFinite);
  assert_eq!(decode_x87(pseudo_inf.to_bits()), Decoded::NotFinite);
  assert_eq!(decode_x87(pseudo_nan.to_bits()), Decoded::NotFinite);

  for bad in [
    unnormal,
    pseudo_inf,
    pseudo_nan,
    f80::NAN,
    f80::INFINITY,
    f80::NEG_INFINITY,
  ] {
    assert_eq!(
      D38::exact_from_float(bad),
      Err(DynamicDecimalError::NotFinite)
    );
    assert_eq!(
      D38::shortest_from_float(bad),
      Err(DynamicDecimalError::NotFinite)
    );
    assert_eq!(
      D38::round_from_float(bad, 0, RoundingMode::HalfEven),
      Err(DynamicDecimalError::NotFinite)
    );
  }

  assert_eq!(
    D18::round_from_float(pseudo_denormal, 0, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    D18::round_from_float(pseudo_denormal, 0, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (0, 0)
  );

  // f128 long-scratch (LONG_LIMBS = 264) boundaries and 113-bit exact value.
  let one_plus_eps = f128::from_bits(f128::ONE.to_bits() + 1); // 1 + 2^-112
  let expected_113 = ((BigUint::from(1_u32) << 112_usize) + 1_u32) * BigUint::from(5_u32).pow(112);
  assert_eq!(
    D76::exact_from_float(one_plus_eps),
    Err(DynamicDecimalError::OutOfRange)
  );
  let got_113 = D307::exact_from_float(one_plus_eps).unwrap();
  assert_eq!(decimal_to_parts(&got_113), (false, expected_113, 112));

  // f128 extreme exponents exercise LONG_LIMBS = 264.
  assert_eq!(
    D307::exact_from_float(f128::MIN_POSITIVE_SUBNORMAL),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    D18::round_from_float(f128::MIN_POSITIVE_SUBNORMAL, 0, RoundingMode::Up)
      .unwrap()
      .into_parts(),
    (1, 0)
  );
  assert_eq!(
    D18::round_from_float(f128::MIN_POSITIVE_SUBNORMAL, 0, RoundingMode::Down)
      .unwrap()
      .into_parts(),
    (0, 0)
  );
  let min_f128_short = D38::shortest_from_float(f128::MIN_POSITIVE_SUBNORMAL).unwrap();
  assert_eq!(
    f128::parse(&min_f128_short.to_string()).unwrap().to_bits(),
    f128::MIN_POSITIVE_SUBNORMAL.to_bits()
  );

  assert_eq!(
    D307::exact_from_float(f128::MAX),
    Err(DynamicDecimalError::OutOfRange)
  );
  let max_f128_short = D38::shortest_from_float(f128::MAX).unwrap();
  assert_eq!(
    f128::parse(&max_f128_short.to_string()).unwrap().to_bits(),
    f128::MAX.to_bits()
  );
  // Top 4 digits of f128::MAX (1.1897314953...e4932) at scale -4929 -> 1190 @ -4929.
  let top_max = D18::round_from_float(f128::MAX, -4929, RoundingMode::HalfEven).unwrap();
  assert_eq!(top_max.into_parts(), (1190, -4929));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_and_rc_float_inputs() {
  use std::rc::Rc;

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b = <BoxWide as VariableScale>::exact_from_float(0.1_f64).unwrap();
  let r = <RcWide as VariableScale>::exact_from_f64(0.1_f64).unwrap();
  assert_eq!(decimal_to_parts(&b), decimal_to_parts(&r));
  assert_eq!(b.scale(), 55);
  assert_eq!(
    BoxWide::round_from_f64(1.005, 2, RoundingMode::HalfUp)
      .unwrap()
      .to_string(),
    "1.00"
  );
  assert_eq!(RcWide::shortest_from_f64(1000.0).unwrap().scale(), -3);
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn heap_arc_float_inputs() {
  use std::sync::Arc;

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  let a = <ArcWide as VariableScale>::exact_from_float(0.1_f64).unwrap();
  assert_eq!(a.scale(), 55);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn heap_triomphe_arc_float_inputs() {
  use triomphe::Arc as TriompheArc;

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
  let t = <TriWide as VariableScale>::exact_from_float(0.1_f64).unwrap();
  assert_eq!(t.scale(), 55);
}
