//! Tests for `hypot` and `recip_sqrt`: against integers in every format and mode, every pair of the
//! 16-bit formats, and the expected results.

use core::cmp::Ordering;

use num_bigint::BigInt;
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F80_SPECIAL_PATTERNS, F128, Kind, MINI, Mini, Model,
    StoragePattern,
    arithmetic::{Line, parity_pairs, searched, two_sum},
    division::{next_canonical, prev_canonical, single_value},
    exact,
  },
  Second, calls, check_encodings, check_pairs, check_rows, check_steps, check_streams,
  golden::{Stream, algebraic as data},
  rounded,
};
use crate::{
  BinaryFloat, Float, FloatMaths, Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{MODES, Tier, floats::Words, tier},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{
      self,
      algebraic::{
        hypot, hypot_at, hypot_cutoff, hypot_exact, recip_sqrt, recip_sqrt_at, recip_sqrt_exact,
      },
    },
    round,
  },
};

type E4m3 = (U4, U3, NanOnly);
type E5m2 = (U5, U2, Ieee);
type Brain = (U8, U7, Ieee);
type Half = (U5, U10, Ieee);
type Extended = (U15, U64, X87);

/// `hypot` of two operands in every mode, by integers.
fn check_hypot<F: Spec>(model: Model, x: u128, y: u128) {
  let exact = exact::hypot(model, x, y);
  assert_eq!(
    rounded::<F>(hypot::<F>(x, y)),
    MODES.map(|mode| exact.round(model, mode).bits),
    "{model:?} {x:#x} {y:#x}"
  );
}

/// `recip_sqrt` in every mode, by integers.
fn check_recip_sqrt<F: Spec>(model: Model, x: u128) {
  let exact = exact::recip_sqrt(model, x);
  assert_eq!(
    rounded::<F>(recip_sqrt::<F>(x)),
    MODES.map(|mode| exact.round(model, mode).bits),
    "{model:?} {x:#x}"
  );
}

/// The bits of `significand * 2^exponent`.
fn number(model: Model, significand: u128, exponent: i32) -> u128 {
  exact::encode(model, false, &BigInt::from(significand), exponent)
}

/// The ends of the subnormal and of the normal numbers, one, and every kind of zero, infinity, NaN
/// and x87 encoding, without the sign.
fn special_operands(model: Model) -> Vec<u128> {
  let lead = 1u128 << (model.precision() - 1);
  let quantum = model.quantum();
  let mut operands = Vec::from([
    0,
    number(model, 1, quantum),
    number(model, lead - 1, quantum),
    number(model, lead, quantum),
    number(model, 1, 0),
    number(model, 3, -1),
    model.max_bits(),
  ]);
  let nan = model.nan_bits().expect("the format has a NaN");
  operands.push(nan);
  if let Some(infinity) = model.infinity_bits() {
    // The last two are a quiet and a signaling NaN with a payload.
    operands.extend([infinity, nan | 1, infinity | 1]);
  }
  if model.kind == Kind::X87 && model.bits() == 80 {
    operands.extend(F80_SPECIAL_PATTERNS.map(|bits| bits & (u128::MAX >> 49)));
  }
  operands
}

/// The special operands of a format: every one and, for `hypot`, every pair, with every sign.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let operands = special_operands(model);
  // A few operands under Miri: the squares of the ends of a wide format fill thousands of bits.
  let step = if tier().is_miri() { 5 } else { 1 };
  for &x in operands.iter().step_by(step) {
    for x in [x, sign | x] {
      check_recip_sqrt::<F>(model, x);
      for (index, &y) in operands.iter().step_by(step).enumerate() {
        check_hypot::<F>(model, x, if index % 2 == 0 { y } else { sign | y });
      }
    }
  }
}

/// Operands with `x^2 + y^2 = z^2 + 1`, for `x` a multiple of `2^j`, `y = k * 2^(2 j - 3) + 1` and
/// `k = 1` modulo 4. `z / 2^(j - 1)` has at most `PRECISION + 1` bits, so the root lies above a
/// breakpoint by less than `1 / (2 z)`: the larger `j`, the nearer, down to `2^-(3 PRECISION - 7)`
/// of it.
fn beside_a_square(model: Model, j: u32, k: u128) -> (u128, u128) {
  let x = (1 + k * ((1 << (2 * j - 4)) - 1)) / 4;
  let y = (k << (2 * j - 3)) + 1;
  (number(model, x, j as i32), number(model, y, 0))
}

/// The operands of `hypot` that need the most precision.
fn check_beside_squares<F: Spec>(model: Model) {
  let precision = model.precision();
  for j in 3..=precision / 2 + 1 {
    let most = ((1u128 << precision) - 2) >> (2 * j - 3);
    for k in [1, most - (most + 3) % 4] {
      let (x, y) = beside_a_square(model, j, k);
      check_hypot::<F>(model, x, y);
      check_hypot::<F>(model, y, x);
    }
  }
}

/// Powers of four and the numbers next to them. With `u = 2^-PRECISION`, the result for
/// `1 + 2 i u` is above the breakpoint `1 - i u` by about `1.5 i^2 u^2`.
fn check_beside_powers_of_four<F: Spec>(model: Model) {
  let ends = [model.quantum() / 2 + 1, model.emax() / 2];
  for exponent in (-3..=3).chain(ends) {
    if 2 * exponent < model.quantum() || 2 * exponent > model.emax() {
      continue;
    }
    let power = number(model, 1, 2 * exponent);
    check_recip_sqrt::<F>(model, power);
    let (mut below, mut above) = (power, power);
    for _ in 0..4 {
      if below > 1 && above < model.max_bits() {
        below = prev_canonical(model, below);
        above = next_canonical(model, above);
        check_recip_sqrt::<F>(model, below);
        check_recip_sqrt::<F>(model, above);
      }
    }
  }
}

/// Random operands of every kind, and pairs whose exponents are near enough for both to count, or
/// nearly.
fn check_random_operands<F: Spec>(model: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let reach = model.precision() / 2 + 4;
  let exponents = (1u128 << model.exp_bits) - 1;
  let mut words = Words::new(seed);
  for index in 0..count {
    let x = single_value(&mut words, model, index, true);
    check_recip_sqrt::<F>(model, x);
    let y = single_value(&mut words, model, index, false);
    let near = x >> model.sig_bits & exponents;
    let away = u128::from(words.next()) % u128::from(2 * reach + 1);
    // Below the exponent of the infinities.
    let field = (near + away)
      .saturating_sub(u128::from(reach))
      .min(exponents - 1);
    let mut y = y & !(exponents << model.sig_bits) | field << model.sig_bits;
    if model.kind == Kind::X87 && field != 0 {
      y |= 1 << (model.sig_bits - 1);
    }
    check_hypot::<F>(model, x, y);
    check_hypot::<F>(model, y, x);
  }
}

/// The checks against integers, for one format.
fn check_format<F: Spec>(model: Model, seed: u64) {
  check_special_operands::<F>(model);
  check_beside_squares::<F>(model);
  check_beside_powers_of_four::<F>(model);
  check_random_operands::<F>(model, seed);
}

#[test]
fn integers_agree_in_the_formats_of_8_bits() {
  check_format::<E4m3>(F8E4M3, 41);
  check_format::<E5m2>(F8E5M2, 42);
  check_format::<Mini>(MINI, 43);
  if tier().is_full() {
    for index in 0..1u128 << 16 {
      check_hypot::<Mini>(MINI, index >> 8, index & 255);
    }
    for x in 0..256 {
      check_recip_sqrt::<Mini>(MINI, x);
    }
  }
}

#[test]
fn integers_agree_in_f16_and_bf16() {
  check_format::<Half>(F16, 44);
  check_format::<Brain>(BF16, 45);
}

#[test]
fn integers_agree_in_f32() {
  check_format::<Binary32>(F32, 46);
}

#[test]
fn integers_agree_in_f64() {
  check_format::<Binary64>(F64, 47);
}

#[test]
fn integers_agree_in_f80() {
  check_format::<Extended>(F80, 48);
}

#[test]
fn integers_agree_in_f128() {
  check_format::<Binary128>(F128, 49);
}

/// Checks that the first evaluation of `hypot` leaves its hardest operands open, so that the tests
/// above run the longer ones.
#[test]
fn hard_operands_reach_the_longer_evaluations() {
  fn sides<F: Spec>(model: Model) -> (round::Unpacked, round::Unpacked) {
    let (x, y) = beside_a_square(model, model.precision() / 2 + 1, 1);
    let sides = (round::unpack::<F>(x), round::unpack::<F>(y));
    assert!(hypot_cutoff::<F>(sides.0, sides.1).is_none());
    assert!(hypot_exact::<F>(sides.0, sides.1).is_none());
    sides
  }
  let (x, y) = sides::<Binary32>(F32);
  assert!(hypot_at::<1>(x, y).unrounded(24).is_none());
  assert!(hypot_at::<2>(x, y).unrounded(24).is_some());
  let (x, y) = sides::<Binary64>(F64);
  assert!(hypot_at::<2>(x, y).unrounded(53).is_none());
  let (x, y) = sides::<Extended>(F80);
  assert!(hypot_at::<2>(x, y).unrounded(64).is_none());
  let (x, y) = sides::<Binary128>(F128);
  assert!(hypot_at::<3>(x, y).unrounded(113).is_none());

  let x = round::unpack::<Extended>(prev_canonical(F80, prev_canonical(F80, number(F80, 1, 0))));
  assert!(recip_sqrt_at::<2>(x).unrounded(64).is_none());
  let x = round::unpack::<Binary128>(number(F128, 1, 0) - 2);
  assert!(recip_sqrt_at::<3>(x).unrounded(113).is_none());
}

/// Checks `hypot` of the magnitudes of a 16-bit format to nearest, by the squares of the numbers
/// and of the middles between them, which an `f64` holds exactly, as it does the squares of the
/// operands: every pair in the full tier.
fn check_every_pair<F: Spec>(model: Model, seed: u64) {
  let line = Line::new(model);
  let squares: Vec<f64> = line.value.iter().map(|value| value * value).collect();
  let edges: Vec<f64> = line.edge.iter().map(|edge| edge * edge).collect();
  let infinity = squares.len() - 1;
  let check = |x: usize, y: usize| {
    let value = hypot::<F>(x as u128, y as u128);
    let bits = maths::finish::<F>(value, RoundingMode::HalfEven) as usize;
    let (sum, rest) = two_sum(squares[y], squares[x]);
    let order = |edge: f64| {
      let order = sum.partial_cmp(&edge).expect("no NaN");
      order.then(rest.partial_cmp(&0.0).expect("no NaN"))
    };
    let even = bits % 2 == 0;
    let above = bits == 0
      || match order(edges[bits - 1]) {
        Ordering::Greater => true,
        Ordering::Equal => even,
        Ordering::Less => false,
      };
    let below = bits == infinity
      || match order(edges[bits]) {
        Ordering::Less => true,
        Ordering::Equal => even,
        Ordering::Greater => false,
      };
    assert!(above && below, "{model:?} {x:#x} {y:#x}: {bits:#x}");
  };
  if tier().is_full() {
    for x in 0..infinity {
      for y in x..infinity {
        check(x, y);
      }
    }
  } else {
    let mut words = Words::new(seed);
    let count = if tier().is_miri() { 8 } else { 1 << 12 };
    for _ in 0..count {
      let x = words.next() as usize % infinity;
      let y = words.next() as usize % infinity;
      check(x, y);
    }
  }
}

#[test]
fn every_pair_of_f16() {
  check_every_pair::<Half>(F16, 51);
}

#[test]
fn every_pair_of_bf16() {
  check_every_pair::<Brain>(BF16, 52);
}

/// Checks `hypot` of random numbers of a 16-bit format in every mode, by a search among the squares.
fn check_search<F: Spec>(model: Model, seed: u64) {
  let line = Line::new(model);
  let squares = Line {
    value: line.value.iter().map(|value| value * value).collect(),
    edge: line.edge.iter().map(|edge| edge * edge).collect(),
  };
  let infinity = line.value.len() - 1;
  let count = match tier() {
    Tier::Full => 1usize << 21,
    Tier::Debug => 1 << 11,
    Tier::Miri => 4,
  };
  let mut words = Words::new(seed);
  for _ in 0..count {
    let word = words.next();
    let (x, y) = (word as usize & 0xffff, (word >> 16) as usize & 0xffff);
    let (a, b) = (x & 0x7fff, y & 0x7fff);
    if a >= infinity || b >= infinity || (a, b) == (0, 0) {
      continue;
    }
    let (sum, rest) = two_sum(squares.value[a], squares.value[b]);
    assert_eq!(
      rounded::<F>(hypot::<F>(x as u128, y as u128)),
      MODES.map(|mode| searched(model, &squares, sum, rest, mode)),
      "{model:?} {x:#x} {y:#x}"
    );
  }
}

#[test]
fn every_mode_of_f16_and_bf16() {
  check_search::<Half>(F16, 53);
  check_search::<Brain>(BF16, 54);
}

#[test]
fn every_encoding_of_the_small_formats() {
  check_encodings::<E4m3>(data::ONE_F8E4M3);
  check_encodings::<E5m2>(data::ONE_F8E5M2);
  check_encodings::<Brain>(data::ONE_BF16);
  check_encodings::<Half>(data::ONE_F16);
}

#[test]
fn every_pair_of_the_formats_of_8_bits() {
  check_pairs::<E4m3>(data::PAIRS_F8E4M3);
  check_pairs::<E5m2>(data::PAIRS_F8E5M2);
}

#[test]
fn streams() {
  check_streams::<Half>(F16, data::STREAMS_F16);
  check_streams::<Brain>(BF16, data::STREAMS_BF16);
  check_streams::<Binary32>(F32, data::STREAMS_F32);
  check_streams::<Binary64>(F64, data::STREAMS_F64);
  check_streams::<Extended>(F80, data::STREAMS_F80);
  check_streams::<Binary128>(F128, data::STREAMS_F128);
}

#[test]
fn rows() {
  check_rows::<Half>(F16, data::ROWS_F16);
  check_rows::<Brain>(BF16, data::ROWS_BF16);
  check_rows::<Binary32>(F32, data::ROWS_F32);
  check_rows::<Binary64>(F64, data::ROWS_F64);
  check_rows::<Extended>(F80, data::ROWS_F80);
  check_rows::<Binary128>(F128, data::ROWS_F128);
}

/// Every evaluation by itself, for the operands of the streams that reach one.
fn check_evaluations<F: Spec>(model: Model, data: &[Stream]) {
  for stream in data {
    for (x, y) in calls(model, stream) {
      let a = round::unpack::<F>(x);
      match y {
        Second::Float(y) => {
          let b = round::unpack::<F>(y);
          if hypot_cutoff::<F>(a, b).is_none() && hypot_exact::<F>(a, b).is_none() {
            check_steps!(F, hypot_at, 2, (a, b), rounded::<F>(hypot::<F>(x, y)));
          }
        }
        Second::None => {
          if !a.negative && recip_sqrt_exact::<F>(a).is_none() {
            check_steps!(F, recip_sqrt_at, 1, (a), rounded::<F>(recip_sqrt::<F>(x)));
          }
        }
      }
    }
  }
}

#[test]
fn every_evaluation_by_itself() {
  check_evaluations::<Half>(F16, data::STREAMS_F16);
  check_evaluations::<Brain>(BF16, data::STREAMS_BF16);
  check_evaluations::<Binary32>(F32, data::STREAMS_F32);
  check_evaluations::<Binary64>(F64, data::STREAMS_F64);
  check_evaluations::<Extended>(F80, data::STREAMS_F80);
  check_evaluations::<Binary128>(F128, data::STREAMS_F128);
}

/// Checks the methods and the trait in one storage against the functions themselves.
macro_rules! check_storage {
  ($name:ident, $e:ty, $m:ty, $c:ty, $storage:ty, $pairs:expr) => {
    #[inline(never)]
    fn $name(pairs: &[(u128, u128)]) {
      type F = Float<$e, $m, $c, $storage>;
      type S = ($e, $m, $c);
      let float = |bits: u128| <F as BinaryFloat>::from_bits(StoragePattern::from_u128(bits));
      let bits = |value: F| BinaryFloat::to_bits(&value).to_u128();
      for &(x, y) in pairs {
        let (a, b) = (float(x), float(y));
        let hypots = rounded::<S>(hypot::<S>(x, y));
        let recip_sqrts = rounded::<S>(recip_sqrt::<S>(x));
        for (index, mode) in MODES.into_iter().enumerate() {
          assert_eq!(bits(F::hypot_round(&a, &b, mode)), hypots[index]);
          assert_eq!(bits(FloatMaths::hypot_round(&a, &b, mode)), hypots[index]);
          assert_eq!(bits(F::recip_sqrt_round(&a, mode)), recip_sqrts[index]);
          assert_eq!(
            bits(FloatMaths::recip_sqrt_round(&a, mode)),
            recip_sqrts[index]
          );
          if matches!(mode, RoundingMode::HalfEven) {
            assert_eq!(bits(F::hypot(&a, &b)), hypots[index]);
            assert_eq!(bits(FloatMaths::hypot(&a, &b)), hypots[index]);
            assert_eq!(bits(F::recip_sqrt(&a)), recip_sqrts[index]);
            assert_eq!(bits(FloatMaths::recip_sqrt(&a)), recip_sqrts[index]);
          }
        }
      }
    }
    $name($pairs);
  };
}

#[test]
fn every_storage_and_the_trait() {
  let pairs = parity_pairs(F8E4M3, 61);
  check_storage!(e4m3_u8, U4, U3, NanOnly, u8, &pairs);
  check_storage!(e4m3_u8_1, U4, U3, NanOnly, [u8; 1], &pairs);
  let pairs = parity_pairs(F8E5M2, 62);
  check_storage!(e5m2_u8, U5, U2, Ieee, u8, &pairs);
  let pairs = parity_pairs(BF16, 63);
  check_storage!(bf16_u16, U8, U7, Ieee, u16, &pairs);
  let pairs = parity_pairs(F16, 64);
  check_storage!(f16_u16, U5, U10, Ieee, u16, &pairs);
  check_storage!(f16_u32, U5, U10, Ieee, u32, &pairs);
  check_storage!(f16_u64, U5, U10, Ieee, u64, &pairs);
  check_storage!(f16_u8_3, U5, U10, Ieee, [u8; 3], &pairs);
  let pairs = parity_pairs(F80, 65);
  check_storage!(f80_u128, U15, U64, X87, u128, &pairs);
  check_storage!(f80_u8_10, U15, U64, X87, [u8; 10], &pairs);
  check_storage!(f80_u16_5, U15, U64, X87, [u16; 5], &pairs);
  let pairs = parity_pairs(F128, 66);
  check_storage!(f128_u128, U15, U112, Ieee, u128, &pairs);
  check_storage!(f128_u32_4, U15, U112, Ieee, [u32; 4], &pairs);
  check_storage!(f128_u64_2, U15, U112, Ieee, [u64; 2], &pairs);
  check_storage!(f128_u128_1, U15, U112, Ieee, [u128; 1], &pairs);
}

/// Every evaluation in a constant, and in an array of limbs.
#[test]
fn constants() {
  const DIAGONAL: f16 = f16::ONE.hypot(&f16::ONE);
  assert_eq!(DIAGONAL.to_bits(), 0x3da8);
  const POLE: f8e4m3 = f8e4m3::NEG_ZERO.recip_sqrt();
  assert_eq!(POLE.to_bits(), 0xff);
  const HALF: f80 = f80::from_bits(0x4001_8000_0000_0000_0000).recip_sqrt();
  assert_eq!(HALF.to_bits(), 0x3ffe_8000_0000_0000_0000);
  type Limbs = Float<U15, U112, Ieee, [u64; 2]>;
  const ROOT: Limbs = Limbs::ONE.hypot(&Limbs::ONE);
  assert_eq!(
    ROOT.to_bits(),
    [0xc908_b2fb_1366_ea95, 0x3fff_6a09_e667_f3bc]
  );
  // `2^165` and `2^111 + 1`: the root is above `2^165 + 2^56` by less than `2^-166`, which takes
  // ten limbs.
  const LONG: f128 = f128::from_bits(0x40a4 << 112)
    .hypot_round(&f128::from_bits(0x406e << 112 | 2), RoundingMode::Up);
  assert_eq!(LONG.to_bits(), 0x40a4 << 112 | 9);
}
