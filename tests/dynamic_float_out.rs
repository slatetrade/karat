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

#[derive(Clone, Copy)]
enum Kind {
  FiniteOnly,
  NanOnly,
  Ieee,
}

fn decode_positive(
  bits: u16,
  exp_bits: u32,
  sig_bits: u32,
  bias: i32,
  kind: Kind,
) -> Option<(u128, i32)> {
  let sig_mask = (1_u128 << sig_bits) - 1;
  let exp_mask = (1_u128 << exp_bits) - 1;
  let b = u128::from(bits);
  let frac = b & sig_mask;
  let raw_exp = (b >> sig_bits) & exp_mask;
  match kind {
    Kind::Ieee if raw_exp == exp_mask => return None,
    Kind::NanOnly if raw_exp == exp_mask && frac == sig_mask => return None,
    _ => {}
  }
  if raw_exp == 0 {
    Some((frac, 1 - bias - sig_bits as i32))
  } else {
    Some((
      (1_u128 << sig_bits) | frac,
      raw_exp as i32 - bias - sig_bits as i32,
    ))
  }
}

fn dyadic_to_d76(negative: bool, num: u128, shift_right: u32) -> D76 {
  if num == 0 {
    return D76::ZERO;
  }
  let tz = num.trailing_zeros();
  let reduce = tz.min(shift_right);
  let odd = num >> reduce;
  let scale = shift_right - reduce;
  let mag = BigUint::from(odd) * BigUint::from(5_u32).pow(scale);
  let words = mag.to_u64_digits();
  D76::from_words_le(negative, &words, scale as i32).unwrap()
}

fn expected_rounded_neighbor(
  lo_bits: u8,
  hi_bits: u8,
  negative: bool,
  sign_bit: u8,
  pos: u8, // 1 = quarter above lo, 2 = exact midpoint, 3 = three-quarters above lo
  mode: RoundingMode,
) -> u8 {
  let lo_odd = (lo_bits & 1) != 0;
  let pick_hi = match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::HalfUp => pos >= 2,
    RoundingMode::HalfDown => pos > 2,
    RoundingMode::HalfEven => pos > 2 || (pos == 2 && lo_odd),
    // In binary, Up05 rounds away from zero iff the lower-magnitude neighbor's LSB is 0.
    RoundingMode::Up05 => !lo_odd,
  };
  let chosen = if pick_hi { hi_bits } else { lo_bits };
  if negative { chosen | sign_bit } else { chosen }
}

fn check_small_format<B>(exp_bits: u32, sig_bits: u32, bias: i32, kind: Kind)
where
  B: BinaryFloat<Repr = u8>,
{
  let total_bits = 1 + exp_bits + sig_bits;
  let sign_bit = 1_u8 << (total_bits - 1);
  let min_exp = 1 - bias - sig_bits as i32;
  let common_shift = (-min_exp) as u32;

  // Collect all finite nonnegative patterns in increasing bit (= value) order.
  let mut finite_pos: Vec<(u8, u128)> = Vec::new();
  for raw in 0_u8..sign_bit {
    if let Some((sig, exp)) = decode_positive(u16::from(raw), exp_bits, sig_bits, bias, kind) {
      let scaled = sig << ((exp - min_exp) as u32);
      finite_pos.push((raw, scaled));
    }
  }

  // Every finite representable value round-trips through exact, shortest, and all 8 modes.
  for &(raw, scaled) in &finite_pos {
    for negative in [false, true] {
      let d = dyadic_to_d76(negative, scaled, common_shift);
      let expected_bits = if scaled == 0 {
        0_u8 // Decimal zero always maps to +0.
      } else if negative {
        raw | sign_bit
      } else {
        raw
      };
      assert_eq!(d.exact_to_float::<B>().unwrap().to_bits(), expected_bits);
      let orig = B::from_bits(expected_bits);
      let shortest = D38::shortest_from_float(orig).unwrap();
      if d == shortest.to_precision::<D76>().unwrap() {
        assert_eq!(d.shortest_to_float::<B>().unwrap().to_bits(), expected_bits);
      } else {
        assert_eq!(
          d.shortest_to_float::<B>(),
          Err(DynamicDecimalError::Inexact)
        );
      }
      for mode in ALL_MODES {
        assert_eq!(
          d.round_to_float::<B>(mode).unwrap().to_bits(),
          expected_bits
        );
      }

      // Shortest round-trip ignores trailing zeros on the decimal.
      if scaled != 0 {
        assert_eq!(
          shortest.shortest_to_float::<B>().unwrap().to_bits(),
          expected_bits
        );
        let padded = shortest.rescale_exact(shortest.scale() + 2).unwrap();
        assert_eq!(
          padded.shortest_to_float::<B>().unwrap().to_bits(),
          expected_bits
        );
      }
    }
  }

  // Test interior quarters and midpoints between every pair of consecutive representable values.
  for pair in finite_pos.windows(2) {
    let (lo_bits, lo_val) = pair[0];
    let (hi_bits, hi_val) = pair[1];
    let quarter_samples = [
      (1_u8, 3 * lo_val + hi_val),
      (2_u8, 2 * lo_val + 2 * hi_val),
      (3_u8, lo_val + 3 * hi_val),
    ];
    for (pos, num) in quarter_samples {
      for negative in [false, true] {
        let d = dyadic_to_d76(negative, num, common_shift + 2);
        // Interior non-representable dyadic must fail exact export as Inexact.
        assert_eq!(d.exact_to_float::<B>(), Err(DynamicDecimalError::Inexact));
        for mode in ALL_MODES {
          let expected = expected_rounded_neighbor(lo_bits, hi_bits, negative, sign_bit, pos, mode);
          let actual = d.round_to_float::<B>(mode).unwrap().to_bits();
          assert_eq!(
            actual, expected,
            "lo={lo_bits:#x} hi={hi_bits:#x} neg={negative} pos={pos} mode={mode:?}"
          );
        }
      }
    }
  }
}

#[test]
fn exhaustive_small_formats_through_8_bits_out() {
  check_small_format::<f4e2m1>(2, 1, 1, Kind::FiniteOnly);
  check_small_format::<f6e2m3>(2, 3, 1, Kind::FiniteOnly);
  check_small_format::<f6e3m2>(3, 2, 3, Kind::FiniteOnly);
  check_small_format::<f8e4m3>(4, 3, 7, Kind::NanOnly);
  check_small_format::<f8e5m2>(5, 2, 15, Kind::Ieee);

  // Even-MAX midpoint in NanOnly f8e4m3 (MAX = 448 = 0x7e even, ulp = 32, midpoint = 464):
  // HalfEven ties to MAX (448), while HalfUp/Up/Ceiling/Up05 overflow.
  let f8_mid = D18::from_parts(464, 0).unwrap();
  assert_eq!(
    f8_mid
      .round_to_float::<f8e4m3>(RoundingMode::HalfEven)
      .unwrap()
      .to_bits(),
    f8e4m3::MAX.to_bits()
  );
  assert_eq!(
    f8_mid
      .round_to_float::<f8e4m3>(RoundingMode::Down)
      .unwrap()
      .to_bits(),
    f8e4m3::MAX.to_bits()
  );
  assert_eq!(
    f8_mid.round_to_float::<f8e4m3>(RoundingMode::HalfUp),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    f8_mid.round_to_float::<f8e4m3>(RoundingMode::Up05),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    f8_mid.exact_to_float::<f8e4m3>(),
    Err(DynamicDecimalError::OutOfRange)
  );
  let f8_over = D18::from_parts(4645, 1).unwrap();
  assert_eq!(
    f8_over.round_to_float::<f8e4m3>(RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    f8_over.shortest_to_float::<f8e4m3>(),
    Err(DynamicDecimalError::OutOfRange)
  );

  // Odd-MAX midpoint in FiniteOnly f4e2m1 (MAX = 6 = 0x7 odd, ulp = 2, midpoint = 7):
  // HalfEven overflows, Down stays at MAX.
  let f4_mid = D18::from_parts(7, 0).unwrap();
  assert_eq!(
    f4_mid.round_to_float::<f4e2m1>(RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    f4_mid
      .round_to_float::<f4e2m1>(RoundingMode::Down)
      .unwrap()
      .to_bits(),
    f4e2m1::MAX.to_bits()
  );
  assert_eq!(
    f4_mid.shortest_to_float::<f4e2m1>(),
    Err(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn exhaustive_16_bit_formats_out() {
  let step: usize = if cfg!(miri) { 257 } else { 1 };
  let mut bits = 0_usize;
  while bits <= usize::from(u16::MAX) {
    let raw = bits as u16;

    let h = f16::from_bits(raw);
    if h.is_finite() {
      let expected = if h.is_zero() { 0_u16 } else { raw };
      let exact = D38::exact_from_float(h).unwrap();
      assert_eq!(exact.exact_to_float::<f16>().unwrap().to_bits(), expected);
      let short = D38::shortest_from_float(h).unwrap();
      assert_eq!(
        short.shortest_to_float::<f16>().unwrap().to_bits(),
        expected
      );
      if !h.is_zero() {
        let padded = short.rescale_exact(short.scale() + 1).unwrap();
        assert_eq!(
          padded.shortest_to_float::<f16>().unwrap().to_bits(),
          expected
        );
      }
    }

    let b = bf16::from_bits(raw);
    if b.is_finite() {
      let expected = if b.is_zero() { 0_u16 } else { raw };
      let exact = D307::exact_from_float(b).unwrap();
      assert_eq!(exact.exact_to_float::<bf16>().unwrap().to_bits(), expected);
      let short = D38::shortest_from_float(b).unwrap();
      assert_eq!(
        short.shortest_to_float::<bf16>().unwrap().to_bits(),
        expected
      );
    }

    bits += step;
  }
}

#[test]
fn canonical_f64_f32_f80_and_f128_outputs() {
  type D2 = DynamicDecimal<U2, i8>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type CompactU28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type Wide76 = DynamicDecimal<U76, Int<U256, [u32; 8]>>;
  type MaxU308 = DynamicDecimal<U308, u1024>;

  // 0.10 fails exact binary64 export, succeeds shortest binary64 export.
  let point_one_padded = D2::from_parts(10, 2).unwrap();
  assert_eq!(
    point_one_padded.exact_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    point_one_padded.shortest_to_f64().unwrap().to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    point_one_padded.exact_to_float::<f64>(),
    Err(DynamicDecimalError::Inexact)
  );
  assert_eq!(
    point_one_padded
      .shortest_to_float::<f64>()
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );

  // Shortest magnitude exceeding D fails shortest export as Inexact (0.33 in D2 vs f8e4m3 0.34375).
  let d2_33 = D2::from_parts(33, 2).unwrap();
  assert_eq!(
    d2_33.shortest_to_float::<f8e4m3>(),
    Err(DynamicDecimalError::Inexact)
  );

  // Exact 0.1_f64 in D76 succeeds exact export, fails shortest export (shortest is 0.1).
  let exact_01 = D76::exact_from_f64(0.1).unwrap();
  assert_eq!(
    exact_01.exact_to_f64().unwrap().to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    exact_01.shortest_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );

  let exact_01_wide = Wide76::exact_from_f64(0.1).unwrap();
  assert_eq!(
    exact_01_wide.exact_to_f64().unwrap().to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    exact_01_wide.shortest_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );

  // 0.5 is exact both ways; 1000.00 / 1000 / 1e3 agree across scale zero.
  for (coeff, scale) in [(5_i64, 1_i32), (500, 3)] {
    let half = D18::from_parts(coeff, scale).unwrap();
    assert_eq!(half.exact_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
    assert_eq!(half.shortest_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
  }
  for (coeff, scale) in [(1000_i64, 0_i32), (100_000, 2), (1, -3)] {
    let k = D18::from_parts(coeff, scale).unwrap();
    assert_eq!(k.exact_to_f64().unwrap().to_bits(), 1000.0_f64.to_bits());
    assert_eq!(k.shortest_to_f64().unwrap().to_bits(), 1000.0_f64.to_bits());
  }

  // Decimal zero at any scale (including extremes) always maps to +0.0 in every mode.
  for s in [i32::MIN, -1000, 0, 1000, i32::MAX] {
    let z = D18::from_parts(0, s).unwrap();
    let zu = U18Dec::from_parts(0, s).unwrap();
    assert_eq!(z.exact_to_f64().unwrap().to_bits(), 0_u64);
    assert_eq!(z.shortest_to_f64().unwrap().to_bits(), 0_u64);
    assert_eq!(zu.exact_to_f64().unwrap().to_bits(), 0_u64);
    assert_eq!(zu.shortest_to_f64().unwrap().to_bits(), 0_u64);
    for mode in ALL_MODES {
      assert_eq!(z.round_to_f64(mode).unwrap().to_bits(), 0_u64);
      assert_eq!(z.round_to_float::<f32>(mode).unwrap().to_bits(), 0_u32);
      assert_eq!(z.round_to_float::<f128>(mode).unwrap().to_bits(), 0_u128);
    }
  }

  // Opposite i32 endpoints and signed underflow for tiny nonzeros.
  let tiny_pos = D18::from_parts(1, i32::MAX).unwrap();
  let tiny_neg = D18::from_parts(-1, i32::MAX).unwrap();
  let huge_pos = D18::from_parts(1, i32::MIN).unwrap();
  let huge_neg = D18::from_parts(-1, i32::MIN).unwrap();

  assert_eq!(tiny_pos.exact_to_f64(), Err(DynamicDecimalError::Inexact));
  assert_eq!(
    tiny_pos.shortest_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );
  assert_eq!(tiny_neg.exact_to_f64(), Err(DynamicDecimalError::Inexact));
  assert_eq!(
    tiny_neg.shortest_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );

  // Signed underflow preserves negative zero when rounding toward zero, and reaches -min_sub away.
  let neg_zero_bits = (-0.0_f64).to_bits();
  let pos_min_sub_bits = 1_u64;
  let neg_min_sub_bits = neg_zero_bits | 1_u64;
  assert_eq!(
    tiny_pos.round_to_f64(RoundingMode::Down).unwrap().to_bits(),
    0_u64
  );
  assert_eq!(
    tiny_pos.round_to_f64(RoundingMode::Up).unwrap().to_bits(),
    pos_min_sub_bits
  );
  assert_eq!(
    tiny_neg.round_to_f64(RoundingMode::Down).unwrap().to_bits(),
    neg_zero_bits
  );
  assert_eq!(
    tiny_neg
      .round_to_f64(RoundingMode::HalfEven)
      .unwrap()
      .to_bits(),
    neg_zero_bits
  );
  assert_eq!(
    tiny_neg
      .round_to_f64(RoundingMode::Ceiling)
      .unwrap()
      .to_bits(),
    neg_zero_bits
  );
  assert_eq!(
    tiny_neg
      .round_to_f64(RoundingMode::Floor)
      .unwrap()
      .to_bits(),
    neg_min_sub_bits
  );
  assert_eq!(
    tiny_neg.round_to_f64(RoundingMode::Up).unwrap().to_bits(),
    neg_min_sub_bits
  );
  assert_eq!(
    tiny_neg.round_to_f64(RoundingMode::Up05).unwrap().to_bits(),
    neg_min_sub_bits
  );

  // Huge values overflow in every direction including shortest (stays OutOfRange).
  for huge in [&huge_pos, &huge_neg] {
    assert_eq!(huge.exact_to_f64(), Err(DynamicDecimalError::OutOfRange));
    assert_eq!(huge.shortest_to_f64(), Err(DynamicDecimalError::OutOfRange));
    for mode in ALL_MODES {
      assert_eq!(
        huge.round_to_f64(mode),
        Err(DynamicDecimalError::OutOfRange)
      );
    }
  }

  // f64::MAX has 309 exact decimal digits (exceeding D307 and u1024), while f64::MAX / 2.0 has
  // 308 exact digits (fits MaxU308, exceeds D307) and f64::MAX / 32.0 has 307 exact digits.
  assert_eq!(
    D307::exact_from_f64(f64::MAX),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    MaxU308::exact_from_f64(f64::MAX),
    Err(DynamicDecimalError::OutOfRange)
  );
  let half_max = f64::MAX / 2.0;
  assert_eq!(
    D307::exact_from_f64(half_max),
    Err(DynamicDecimalError::OutOfRange)
  );
  let u1024_half_max = MaxU308::exact_from_f64(half_max).unwrap();
  assert_eq!(
    u1024_half_max.exact_to_f64().unwrap().to_bits(),
    half_max.to_bits()
  );
  let f64_307 = f64::MAX / 32.0;
  let d307_exact = D307::exact_from_f64(f64_307).unwrap();
  assert_eq!(
    d307_exact.exact_to_f64().unwrap().to_bits(),
    f64_307.to_bits()
  );

  // f64::MAX shortest (17 digits) round-trips through shortest and tests the overflow threshold.
  let f64_max_short = D18::shortest_from_f64(f64::MAX).unwrap();
  assert_eq!(
    f64_max_short.shortest_to_f64().unwrap().to_bits(),
    f64::MAX.to_bits()
  );
  assert_eq!(
    f64_max_short.exact_to_f64(),
    Err(DynamicDecimalError::Inexact)
  );
  // Below overflow midpoint (1.7976931348623158079...e308): HalfEven stays at f64::MAX, Up overflows.
  let below_mid = D18::from_parts(17_976_931_348_623_158, -292).unwrap();
  assert_eq!(
    below_mid
      .round_to_f64(RoundingMode::HalfEven)
      .unwrap()
      .to_bits(),
    f64::MAX.to_bits()
  );
  assert_eq!(
    below_mid.round_to_f64(RoundingMode::Up),
    Err(DynamicDecimalError::OutOfRange)
  );
  // Above overflow midpoint: HalfEven and shortest overflow, while Down stays at f64::MAX.
  let above_mid = D18::from_parts(17_976_931_348_623_159, -292).unwrap();
  assert_eq!(
    above_mid.round_to_f64(RoundingMode::HalfEven),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    above_mid.shortest_to_f64(),
    Err(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    above_mid
      .round_to_f64(RoundingMode::Down)
      .unwrap()
      .to_bits(),
    f64::MAX.to_bits()
  );

  // f80 and f128 round trips on exact and shortest values.
  let one_plus_eps = f128::from_bits(f128::ONE.to_bits() + 1);
  let d307_113 = D307::exact_from_float(one_plus_eps).unwrap();
  assert_eq!(
    d307_113.exact_to_float::<f128>().unwrap().to_bits(),
    one_plus_eps.to_bits()
  );
  assert_eq!(
    d307_113.shortest_to_float::<f128>(),
    Err(DynamicDecimalError::Inexact)
  );
  let d38_113_short = D38::shortest_from_float(one_plus_eps).unwrap();
  assert_eq!(
    d38_113_short.shortest_to_float::<f128>().unwrap().to_bits(),
    one_plus_eps.to_bits()
  );

  let f80_val = f80::parse("123.4567890123456789").unwrap();
  let f80_short = D38::shortest_from_float(f80_val).unwrap();
  assert_eq!(
    f80_short.shortest_to_float::<f80>().unwrap().to_bits(),
    f80_val.to_bits()
  );

  // Const f64 output matches generic runtime calls on native and array rows.
  const C_HALF: D18 = match D18::from_parts(5, 1) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const C_POINT_ONE: Compact28 =
    match Compact28::from_parts(Int::<U96, [u32; 3]>::from_limbs([10, 0, 0]), 2) {
      Ok(v) => v,
      Err(_) => panic!("valid"),
    };
  const C_EXACT_OUT: Result<f64, DynamicDecimalError> = C_HALF.exact_to_f64();
  const C_SHORT_OUT: Result<f64, DynamicDecimalError> = C_POINT_ONE.shortest_to_f64();
  const C_EXACT_FAIL: Result<f64, DynamicDecimalError> = C_POINT_ONE.exact_to_f64();
  const C_ROUND_OUT: Result<f64, DynamicDecimalError> =
    C_POINT_ONE.round_to_f64(RoundingMode::HalfEven);

  assert_eq!(C_EXACT_OUT.unwrap().to_bits(), 0.5_f64.to_bits());
  assert_eq!(C_SHORT_OUT.unwrap().to_bits(), 0.1_f64.to_bits());
  assert_eq!(C_EXACT_FAIL, Err(DynamicDecimalError::Inexact));
  assert_eq!(C_ROUND_OUT.unwrap().to_bits(), 0.1_f64.to_bits());

  // Cross-check array storages (unsigned [u32; 3], wide [u32; 5], default D28).
  let u28 = CompactU28::shortest_from_f64(0.1).unwrap();
  assert_eq!(u28.shortest_to_f64().unwrap().to_bits(), 0.1_f64.to_bits());
  let w32 = Wide32::shortest_from_f64(0.1).unwrap();
  assert_eq!(w32.shortest_to_f64().unwrap().to_bits(), 0.1_f64.to_bits());
  let d28 = D28::shortest_from_f64(0.1).unwrap();
  assert_eq!(
    <D28 as VariableScale>::shortest_to_f64(&d28)
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_box_and_rc_float_outputs() {
  use std::rc::Rc;

  type BoxWide = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;

  let b_exact = BoxWide::exact_from_f64(0.1).unwrap();
  assert_eq!(
    <BoxWide as VariableScale>::exact_to_f64(&b_exact)
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(b_exact.shortest_to_f64(), Err(DynamicDecimalError::Inexact));

  let r_short = RcWide::shortest_from_f64(0.1).unwrap();
  assert_eq!(
    <RcWide as VariableScale>::shortest_to_float::<f64>(&r_short)
      .unwrap()
      .to_bits(),
    0.1_f64.to_bits()
  );
  assert_eq!(
    r_short
      .round_to_float::<f32>(RoundingMode::HalfEven)
      .unwrap()
      .to_bits(),
    0.1_f32.to_bits()
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn heap_arc_float_outputs() {
  use std::sync::Arc;

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::exact_from_f64(0.5).unwrap();
  assert_eq!(a.exact_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
  assert_eq!(a.shortest_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn heap_triomphe_arc_float_outputs() {
  use triomphe::Arc as TriompheArc;

  type TriWide = DynamicDecimal<U76, Int<U256, TriompheArc<[u64; 4]>>>;
  let t = TriWide::exact_from_f64(0.5).unwrap();
  assert_eq!(t.exact_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
  assert_eq!(t.shortest_to_f64().unwrap().to_bits(), 0.5_f64.to_bits());
}
