//! Tests for the logarithms: the expected results, special operands, the tables and constants, the
//! first evaluations next to each of their steps, neighbors, and the logarithm to any base against
//! that of `f64`.

use num_bigint::BigInt;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    arithmetic::Line,
    division::{next_canonical, single_value},
    exact,
  },
  Evaluated, Second, calls, check_encodings, check_nan_pairs, check_nans, check_pairs, check_rows,
  check_steps, check_streams, check_unary_steps,
  golden::{Stream, logarithm as data, logarithm_edges as edges},
  moved, results, rounded,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{Tier, floats::Words, from_limbs, tier},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{self, logarithm::*, table::Tables},
    round,
  },
  maths::{Approx, BigFloat, consts},
};

type Extended = (U15, U64, X87);
type Half = (U5, U10, Ieee);
type Brain = (U8, U7, Ieee);

/// The names of the logarithms of a number, and of one and a number.
const LOGS: [&str; 3] = ["ln", "log2", "log10"];
const ONE_PLUS: [&str; 3] = ["ln_1p", "log2_1p", "log10_1p"];

#[test]
fn every_encoding_of_the_small_formats() {
  check_encodings::<(U4, U3, NanOnly)>(data::ONE_F8E4M3);
  check_encodings::<(U5, U2, Ieee)>(data::ONE_F8E5M2);
  check_encodings::<Brain>(data::ONE_BF16);
  check_encodings::<Half>(data::ONE_F16);
}

#[test]
fn every_pair_of_the_formats_of_8_bits() {
  check_pairs::<(U4, U3, NanOnly)>(data::PAIRS_F8E4M3);
  check_pairs::<(U5, U2, Ieee)>(data::PAIRS_F8E5M2);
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
  for rows in [data::ROWS_F16, edges::EDGES_F16] {
    check_rows::<Half>(F16, rows);
  }
  for rows in [data::ROWS_BF16, edges::EDGES_BF16] {
    check_rows::<Brain>(BF16, rows);
  }
  for rows in [data::ROWS_F32, edges::EDGES_F32] {
    check_rows::<Binary32>(F32, rows);
  }
  for rows in [data::ROWS_F64, edges::EDGES_F64] {
    check_rows::<Binary64>(F64, rows);
  }
  for rows in [data::ROWS_F80, edges::EDGES_F80] {
    check_rows::<Extended>(F80, rows);
  }
  for rows in [data::ROWS_F128, edges::EDGES_F128] {
    check_rows::<Binary128>(F128, rows);
  }
}

const fn no_cutoff<F: Spec>(_: round::Unpacked) -> Option<round::Unpacked> {
  None
}

fn check_evaluations<F: Spec>(model: Model, data: &[Stream]) {
  for stream in data {
    match stream.0 {
      "ln" => check_unary_steps!(F, model, stream, ln, no_cutoff, ln_at),
      "log2" => check_unary_steps!(F, model, stream, log2, no_cutoff, log2_at, log2_exact),
      "log10" => check_unary_steps!(F, model, stream, log10, no_cutoff, log10_at, log10_exact),
      "ln_1p" => check_unary_steps!(F, model, stream, ln_1p, ln_1p_cutoff, ln_1p_at),
      "log2_1p" => {
        check_unary_steps!(
          F,
          model,
          stream,
          log2_1p,
          log2_1p_cutoff,
          log2_1p_at,
          log2_1p_exact
        )
      }
      "log10_1p" => {
        check_unary_steps!(
          F,
          model,
          stream,
          log10_1p,
          no_cutoff,
          log10_1p_at,
          log10_1p_exact
        )
      }
      "log" => {
        let step = if tier().is_full() { 1 } else { 101 };
        for (x, base) in calls::<F>(model, stream).into_iter().step_by(step) {
          let Second::Float(base) = base else {
            panic!("a logarithm without a base");
          };
          let (a, b) = (round::unpack::<F>(x), round::unpack::<F>(base));
          if !a.negative && !b.negative && log_exact::<F>(a, b).is_none() {
            check_steps!(F, log_at, 2, (a, b), rounded::<F>(log::<F>(x, base)));
          }
        }
      }
      name => panic!("no function is called {name}"),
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

/// Zeros, infinities, NaNs, one, and what has no logarithm. That to any base is what `f64` divides,
/// for operands of which one has an infinite logarithm or none, or is one.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let number =
    |significand: u8, exponent| exact::encode(model, false, &BigInt::from(significand), exponent);
  let (one, nan) = (
    number(1, 0),
    model.nan_bits().expect("the format has a NaN"),
  );
  let pole = exact::overflow_bits(model, true, RoundingMode::Up);
  let mut logs = std::vec![(0, pole), (sign, pole), (one, 0), (sign | one, nan)];
  let mut one_plus = std::vec![(0, 0), (sign, sign), (sign | one, pole)];
  one_plus.push((sign | number(3, -1), nan));
  if let Some(infinity) = model.infinity_bits() {
    for expected in [&mut logs, &mut one_plus] {
      expected.extend([(infinity, infinity), (sign | infinity, nan)]);
    }
  }
  for (names, expected) in [(LOGS, logs), (ONE_PLUS, one_plus)] {
    check_nans::<F>(model, &names);
    for name in names {
      for &(x, bits) in &expected {
        let results = results::<F>(name, x, Second::None);
        assert_eq!(results, [bits; 8], "{name}, {model:?}, {x:#x}");
      }
    }
  }

  check_nan_pairs::<F>(model, "log");
  let mut operands = std::vec![
    (0, f64::NEG_INFINITY),
    (sign, f64::NEG_INFINITY),
    (number(1, -1), -1.0),
    (one, 0.0),
    (number(3, -1), 1.0),
    (sign | one, f64::NAN),
  ];
  if let Some(infinity) = model.infinity_bits() {
    operands.extend([(infinity, f64::INFINITY), (sign | infinity, f64::NAN)]);
  }
  for &(x, dividend) in &operands {
    for &(base, divisor) in &operands {
      let quotient = dividend / divisor;
      let expected = if quotient.is_nan() {
        nan
      } else if quotient.is_infinite() {
        exact::overflow_bits(model, quotient < 0.0, RoundingMode::Up)
      } else if quotient == 0.0 {
        if quotient.is_sign_negative() { sign } else { 0 }
      } else {
        continue;
      };
      let results = results::<F>("log", x, Second::Float(base));
      assert_eq!(results, [expected; 8], "{model:?}, {x:#x}, {base:#x}");
    }
  }
}

#[test]
fn special_operands() {
  check_special_operands::<(U4, U3, NanOnly)>(F8E4M3);
  check_special_operands::<(U5, U2, Ieee)>(F8E5M2);
  check_special_operands::<Half>(F16);
  check_special_operands::<Binary32>(F32);
  check_special_operands::<Binary64>(F64);
  check_special_operands::<Extended>(F80);
  check_special_operands::<Binary128>(F128);
}

/// Every entry of the tables against the logarithm in ten limbs or against integers, and the two
/// constants against the ones that they invert.
#[test]
fn tables() {
  let check = |entry: &[u64; 3], multiplier: u64, shift: i64| {
    let number = BigFloat::<10, true>::from_u64(multiplier, 10).shl_exp(-shift);
    let ln = Approx::exact(number).ln();
    let expected = if multiplier == 1 << shift {
      BigInt::ZERO
    } else {
      let one = BigInt::from(1u8);
      let mant = from_limbs(&ln.value.mant, false);
      let lowest = ln.value.exp2 - 640;
      let error = one << ((ln.err - lowest) as usize);
      let dropped = (-192 - lowest) as usize;
      let floor: BigInt = (&mant - &error) >> dropped;
      assert_eq!(
        floor,
        (mant + error) >> dropped,
        "the error reaches an integer"
      );
      floor
    };
    assert_eq!(from_limbs(entry, false), expected, "{multiplier}");
  };
  for (i, entry) in (0..).zip(Tables::<3>::LN_32) {
    check(entry, (1u64 << 15).div_ceil(32 + i), 10);
  }
  for (j, entry) in (0..).zip(Tables::<3>::LN_1024) {
    check(entry, (1u64 << 30).div_ceil(1024 + j), 20);
  }
  fn check_width<const N: usize>() {
    for (short, long) in Tables::<N>::LN_32.iter().zip(Tables::<3>::LN_32) {
      assert_eq!(short[..], long[3 - N..]);
    }
    for (short, long) in Tables::<N>::LN_1024.iter().zip(Tables::<3>::LN_1024) {
      assert_eq!(short[..], long[3 - N..]);
    }
    for (k, entry) in Tables::<N>::INVERSES.iter().enumerate().skip(2) {
      let expected = (BigInt::from(1u8) << (64 * N)) / k;
      assert_eq!(from_limbs(entry, false), expected, "1 / {k}");
    }
  }
  check_width::<1>();
  check_width::<2>();
  check_width::<3>();

  // The mantissas of the logarithms have 5120 bits, and their inverses 640.
  for (long, long_exp2, short, exp2) in [
    (
      &consts::LN_2_MANT,
      consts::LN_2_EXP2,
      &consts::INVERSE_LN_2_MANT,
      consts::INVERSE_LN_2_EXP2,
    ),
    (
      &consts::LN_10_MANT,
      consts::LN_10_EXP2,
      &consts::INVERSE_LN_10_MANT,
      consts::INVERSE_LN_10_EXP2,
    ),
  ] {
    let power = BigInt::from(1u8) << ((5120 - long_exp2 + 640 - exp2) as usize);
    assert_eq!(from_limbs(short, false), power / from_limbs(long, false));
  }
}

/// Compares `ln` and `ln_1p` in `N` limbs with those in ten, for the same argument.
fn check_first<const N: usize>(mant: [u64; N], exp2: i64) {
  let mut limbs = [0; 10];
  limbs[10 - N..].copy_from_slice(&mant);
  let short = |neg| {
    Approx::<N, true>::exact(BigFloat::from_limbs_slice(
      &mant,
      neg,
      N,
      exp2 - 64 * N as i64,
    ))
  };
  let long =
    |neg| Approx::<10, true>::exact(BigFloat::from_limbs_slice(&limbs, neg, 10, exp2 - 640));
  let check = |short: Approx<N, true>, long: Approx<10, true>| {
    assert!(
      Evaluated::new(&short).meets(&Evaluated::new(&long)),
      "{N} limbs, {mant:x?}, {exp2}"
    );
  };
  check(short(false).ln(), long(false).ln());
  check(short(false).ln_1p(), long(false).ln_1p());
  // Above -1.
  if exp2 < 0 {
    check(short(true).ln_1p(), long(true).ln_1p());
  }
}

/// Arguments next to the steps of both tables, next to one on both sides, and anywhere.
fn check_first_evaluations<const N: usize>(seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 48,
    Tier::Miri => 1,
  };
  let mut words = Words::new(seed);
  for _ in 0..count {
    // `1 + k / 2^bits`, moved by up to two units of the last place.
    let bits = [5, 10, 20][words.next() as usize % 3];
    let mut mant = [0; N];
    mant[N - 1] = (1 << 63) | (words.next() % (1 << bits)) << (63 - bits);
    let exp2 = (words.next() % 4) as i64 - 1;
    let (mant, exp2) = moved(&mant, exp2, words.next() % 5);
    check_first::<N>(mant, exp2);
    // One and a few of the lowest bits, or one less a few.
    let few = words.next() % 60;
    let mut mant = [if words.next() & 1 == 0 { 0 } else { u64::MAX }; N];
    let above = mant[0] == 0;
    mant[N - 1] ^= words.next() >> few >> 1;
    mant[N - 1] |= 1 << 63;
    check_first::<N>(mant, i64::from(above));
    let mut mant = [0; N];
    mant.fill_with(|| words.next());
    mant[N - 1] |= 1 << 63;
    check_first::<N>(mant, (words.next() % 80) as i64 - 40);
    check_first::<N>(mant, (words.next() % 32_768) as i64 - 16_384);
  }
}

#[test]
fn first_evaluations_keep_their_bound() {
  check_first_evaluations::<1>(91);
  check_first_evaluations::<2>(92);
  check_first_evaluations::<3>(93);
}

/// Checks that no logarithm falls from a number to the next one.
fn check_neighbors<F: Spec>(model: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 13,
    Tier::Debug => 64,
    Tier::Miri => 1,
  };
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  // The order of the values, for numbers and infinities.
  let order = |bits: u128| {
    let magnitude = (bits & !sign) as i128;
    if bits & sign == 0 {
      magnitude
    } else {
      -magnitude
    }
  };
  let mut words = Words::new(seed);
  for index in 0..count {
    let x = single_value(&mut words, model, index, false) & !sign;
    let class = model.decode(x).0;
    if !(class.is_subnormal() || class.is_normal()) || x == model.max_bits() {
      continue;
    }
    let next = next_canonical(model, x);
    let check = |name: &str, x: u128, next: u128| {
      let [low, high] = [x, next].map(|x| results::<F>(name, x, Second::None));
      for mode in 0..8 {
        assert!(
          order(low[mode]) <= order(high[mode]),
          "{name}, {model:?}, {x:#x}"
        );
      }
    };
    for name in LOGS {
      check(name, x, next);
    }
    for name in ONE_PLUS {
      check(name, x, next);
      // Above -1, where the magnitude falls.
      if next <= one {
        check(name, sign | next, sign | x);
      }
    }
  }
}

#[test]
fn neighbors() {
  check_neighbors::<Binary32>(F32, 101);
  check_neighbors::<Binary64>(F64, 102);
  check_neighbors::<Extended>(F80, 103);
  check_neighbors::<Binary128>(F128, 104);
}

/// Checks the logarithm of random numbers of a 16-bit format to random bases, to nearest, by the
/// quotient of the logarithms of `f64`, whose error is far below the distance of two middles. No
/// quotient is a middle itself: a rational one is that of two integers up to 133.
fn check_quotients<F: Spec>(model: Model, seed: u64) {
  let line = Line::new(model);
  let logs: std::vec::Vec<f64> = line.value.iter().map(|value| value.ln()).collect();
  let count = match tier() {
    Tier::Full => 1usize << 25,
    Tier::Debug => 1 << 11,
    Tier::Miri => 4,
  };
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0) as u64;
  let mut words = Words::new(seed);
  for _ in 0..count {
    let word = words.next();
    // From the smallest number to the largest one.
    let x = 1 + word % model.max_bits() as u64;
    let base = 1 + (word >> 32) % model.max_bits() as u64;
    if x == one || base == one {
      continue;
    }
    let quotient = logs[x as usize] / logs[base as usize];
    let value = log::<F>(u128::from(x), u128::from(base));
    let bits = maths::finish::<F>(value, RoundingMode::HalfEven);
    let index = (bits & !sign) as usize;
    let (low, high) = (line.edge[index - 1], line.edge[index]);
    let near = quotient.abs() * 1e-12;
    assert!(
      (bits & sign != 0) == (quotient < 0.0)
        && low - near <= quotient.abs()
        && quotient.abs() <= high + near,
      "{model:?}, {x:#x}, {base:#x}: {bits:#x}, {quotient}"
    );
  }
}

#[test]
fn quotients_of_f16_and_bf16() {
  check_quotients::<Half>(F16, 111);
  check_quotients::<Brain>(BF16, 112);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const TWO: (f16, f80, f128) = (f16::from_f64(2.0), f80::from_f64(2.0), f128::from_f64(2.0));
  const LN_2: f16 = TWO.0.ln();
  assert_eq!(LN_2.to_bits(), 0x398c);
  const LOG2_3: f80 = f80::from_f64(3.0).log2();
  assert_eq!(LOG2_3.to_bits(), 0x3fff_cae0_0d1c_fdeb_43d0);
  const LOG10_2: f128 = TWO.2.log10();
  assert_eq!(LOG10_2.to_bits(), 0x3ffd_3441_3509_f79f_ef31_1f12_b358_16f9);
  const LN_1P: f80 = f80::ONE.ln_1p();
  assert_eq!(LN_1P.to_bits(), TWO.1.ln().to_bits());
  assert_eq!(LN_1P.to_bits(), 0x3ffe_b172_17f7_d1cf_79ac);
  const HALVED: f16 = f16::from_f64(-0.5).log2_1p();
  assert_eq!(HALVED.to_bits(), 0xbc00);
  const LOG10_1P: f128 = f128::ONE.log10_1p();
  assert_eq!(LOG10_1P.to_bits(), LOG10_2.to_bits());
  const CUBE: f16 = f16::from_f64(8.0).log(&TWO.0);
  assert_eq!(CUBE.to_bits(), 0x4200);
  const POLE: f8e4m3 = f8e4m3::ZERO.ln();
  assert_eq!(POLE.to_bits(), 0xff);
  // `1 - 2^-112` to the base `1 + 2^-110`: next to the middle of two numbers by about `2^-335`.
  const HARD: f128 = f128::from_bits(0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe)
    .log(&f128::from_bits((0x3fff << 112) | 4));
  assert_eq!(HARD.to_bits(), 0xbffd_0000_0000_0000_0000_0000_0000_0003);
}
