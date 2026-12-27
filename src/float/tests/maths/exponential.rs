//! Tests for the exponentials: the expected results, special operands, the tables, the first
//! evaluations next to each of their steps, and neighbors.

use num_bigint::BigInt;
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    division::{next_canonical, single_value},
    exact,
  },
  Evaluated, Second, check_encodings, check_nans, check_rows, check_streams, check_unary_steps,
  golden::{Row, Stream, exponential as data},
  moved, operands, results,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{Tier, floats::Words, from_limbs, tier},
  f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{exponential::*, table::Tables},
  },
  maths::{Approx, BigFloat, consts},
};

type Extended = (U15, U64, X87);

/// The names of the powers, and of the powers less one.
const POWERS: [&str; 3] = ["exp", "exp2", "exp10"];
const LESS_ONE: [&str; 3] = ["exp_m1", "exp2_m1", "exp10_m1"];

#[test]
fn every_encoding_of_the_small_formats() {
  check_encodings::<(U4, U3, NanOnly)>(data::ONE_F8E4M3);
  check_encodings::<(U5, U2, Ieee)>(data::ONE_F8E5M2);
  check_encodings::<(U8, U7, Ieee)>(data::ONE_BF16);
  check_encodings::<(U5, U10, Ieee)>(data::ONE_F16);
}

#[test]
fn streams() {
  check_streams::<Binary32>(F32, data::STREAMS_F32);
  check_streams::<Binary64>(F64, data::STREAMS_F64);
  check_streams::<Extended>(F80, data::STREAMS_F80);
  check_streams::<Binary128>(F128, data::STREAMS_F128);
}

#[test]
fn rows() {
  check_rows::<(U5, U10, Ieee)>(F16, data::ROWS_F16);
  check_rows::<(U8, U7, Ieee)>(BF16, data::ROWS_BF16);
  check_rows::<Binary32>(F32, data::ROWS_F32);
  check_rows::<Binary64>(F64, data::ROWS_F64);
  check_rows::<Extended>(F80, data::ROWS_F80);
  check_rows::<Binary128>(F128, data::ROWS_F128);
}

fn check_evaluations<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  for stream in streams {
    let operands = operands::<F>(model, stream, rows);
    match stream.0 {
      "exp" => check_unary_steps!(F, operands, exp, exp_cutoff, exp_at),
      "exp2" => check_unary_steps!(F, operands, exp2, exp2_cutoff, exp2_at, exp2_exact),
      "exp10" => check_unary_steps!(F, operands, exp10, exp10_cutoff, exp10_at, exp10_exact),
      "exp_m1" => check_unary_steps!(F, operands, exp_m1, exp_m1_cutoff, exp_m1_at),
      "exp2_m1" => check_unary_steps!(
        F,
        operands,
        exp2_m1,
        exp2_m1_cutoff,
        exp2_m1_at,
        exp2_m1_exact
      ),
      "exp10_m1" => check_unary_steps!(
        F,
        operands,
        exp10_m1,
        exp10_m1_cutoff,
        exp10_m1_at,
        exp10_m1_exact
      ),
      name => panic!("no function is called {name}"),
    }
  }
}

#[test]
fn every_evaluation_by_itself() {
  check_evaluations::<Binary32>(F32, data::STREAMS_F32, data::ROWS_F32);
  check_evaluations::<Binary64>(F64, data::STREAMS_F64, data::ROWS_F64);
  check_evaluations::<Extended>(F80, data::STREAMS_F80, data::ROWS_F80);
  check_evaluations::<Binary128>(F128, data::STREAMS_F128, data::ROWS_F128);
}

/// Zeros, infinities and NaNs, in every mode.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let mut operands = Vec::from([0, sign]);
  let (mut powers, mut less_one) = (Vec::from([one, one]), Vec::from([0, sign]));
  if let Some(infinity) = model.infinity_bits() {
    operands.extend([infinity, sign | infinity]);
    powers.extend([infinity, 0]);
    less_one.extend([infinity, sign | one]);
  }
  for (names, expected) in [(POWERS, powers), (LESS_ONE, less_one)] {
    check_nans::<F>(model, &names);
    for name in names {
      for (&x, &bits) in operands.iter().zip(&expected) {
        let results = results::<F>(name, x, Second::None);
        assert_eq!(results, [bits; 8], "{name}, {model:?}, {x:#x}");
      }
    }
  }
}

#[test]
fn special_operands() {
  check_special_operands::<(U4, U3, NanOnly)>(F8E4M3);
  check_special_operands::<(U5, U2, Ieee)>(F8E5M2);
  check_special_operands::<(U5, U10, Ieee)>(F16);
  check_special_operands::<Binary32>(F32);
  check_special_operands::<Binary64>(F64);
  check_special_operands::<Extended>(F80);
  check_special_operands::<Binary128>(F128);
}

/// The integral part of `value * 2^bits`, which its error does not change.
fn floor(value: &Approx<10, true>, bits: i64) -> BigInt {
  let (mant, one) = (from_limbs(&value.value.mant, false), BigInt::from(1u8));
  let lowest = value.value.exp2 - 640;
  let error = one << ((value.err - lowest) as usize);
  let dropped = (-bits - lowest) as usize;
  let floor: BigInt = (&mant - &error) >> dropped;
  assert_eq!(
    floor,
    (mant + error) >> dropped,
    "the error reaches an integer"
  );
  floor
}

/// Every entry of the tables against the kernels in ten limbs, and the factorials against integers.
#[test]
fn tables() {
  let at = |index: usize, shift: i64| {
    Approx::<10, true>::exact(BigFloat::from_u64(index as u64, 10).shl_exp(-shift))
  };
  assert_eq!(Tables::<3>::EXP_32[0], [0, 0, 1 << 62]);
  for (index, entry) in Tables::<3>::EXP_32.iter().enumerate().skip(1) {
    let expected = floor(&at(index, 5).exp(), 190);
    assert_eq!(from_limbs(entry, false), expected, "EXP_32, {index}");
  }
  assert_eq!(Tables::<3>::EXP_1024[0], [0; 3]);
  for (index, entry) in Tables::<3>::EXP_1024.iter().enumerate().skip(1) {
    let expected = floor(&at(index, 10).exp_m1(), 192);
    assert_eq!(from_limbs(entry, false), expected, "EXP_1024, {index}");
  }
  fn check_width<const N: usize>() {
    for (short, long) in Tables::<N>::EXP_32.iter().zip(Tables::<3>::EXP_32) {
      assert_eq!(short[..], long[3 - N..]);
    }
    for (short, long) in Tables::<N>::EXP_1024.iter().zip(Tables::<3>::EXP_1024) {
      assert_eq!(short[..], long[3 - N..]);
    }
    let mut factorial = BigInt::from(1u8);
    for (k, entry) in Tables::<N>::INVERSE_FACTORIALS.iter().enumerate().skip(2) {
      factorial *= k;
      let expected = (BigInt::from(1u8) << (64 * N)) / &factorial;
      assert_eq!(from_limbs(entry, false), expected, "1 / {k}!");
    }
  }
  check_width::<1>();
  check_width::<2>();
  check_width::<3>();
}

/// Compares both kernels in `N` limbs with those in ten, for the same argument
/// `mant * 2^(exp2 - 64 N)`, of either sign.
fn check_first<const N: usize>(mant: [u64; N], exp2: i64) {
  let mut limbs = [0; 10];
  limbs[10 - N..].copy_from_slice(&mant);
  for neg in [false, true] {
    let short = Approx::<N, true>::exact(BigFloat::from_limbs_slice(
      &mant,
      neg,
      N,
      exp2 - 64 * N as i64,
    ));
    let long = Approx::<10, true>::exact(BigFloat::from_limbs_slice(&limbs, neg, 10, exp2 - 640));
    for (short, long) in [(short.exp(), long.exp()), (short.exp_m1(), long.exp_m1())] {
      assert!(
        Evaluated::new(&short).meets(&Evaluated::new(&long)),
        "{N} limbs, {neg}, {mant:x?}, {exp2}"
      );
    }
  }
}

/// Arguments next to the steps of the tables and to multiples of `ln(2)`, where a step or a multiple
/// changes, at the threshold of the series near zero, and anywhere.
fn check_first_evaluations<const N: usize>(seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 48,
    Tier::Miri => 1,
  };
  let mut words = Words::new(seed);
  // The top limbs of a number, moved by up to two units of the last place.
  let near = |value: &BigFloat<10, true>, by: u64| {
    let mut mant = [0; N];
    mant.copy_from_slice(&value.mant[10 - N..]);
    moved(&mant, value.exp2, by)
  };
  let ln_2 = BigFloat::<10, true>::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, 10);
  for _ in 0..count {
    let step = BigFloat::from_u64(words.next() % 1420 + 1, 10).shl_exp(-10);
    let (mant, exp2) = near(&step, words.next() % 5);
    check_first::<N>(mant, exp2);
    let (mant, exp2) = near(&ln_2.mul_u64(words.next() % 47_000 + 1), words.next() % 5);
    check_first::<N>(mant, exp2);
    let mut mant = [0; N];
    mant.fill_with(|| words.next());
    mant[N - 1] |= 1 << 63;
    check_first::<N>(mant, (words.next() % 40) as i64 - 24);
  }
}

#[test]
fn first_evaluations_keep_their_bound() {
  check_first_evaluations::<1>(71);
  check_first_evaluations::<2>(72);
  check_first_evaluations::<3>(73);
}

/// Checks that no result falls from a number to the next one: a power rises, and so does the
/// magnitude of a power less one with that of its exponent.
fn check_neighbors<F: Spec>(model: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 13,
    Tier::Debug => 64,
    Tier::Miri => 1,
  };
  let sign = 1u128 << (model.bits() - 1);
  let mut words = Words::new(seed);
  for index in 0..count {
    let x = single_value(&mut words, model, index, false) & !sign;
    let class = model.decode(x).0;
    let canonical = class.is_zero() || class.is_subnormal() || class.is_normal();
    if !canonical || x == model.max_bits() {
      continue;
    }
    let next = next_canonical(model, x);
    for name in POWERS {
      let [low, high, lower, least] =
        [x, next, sign | x, sign | next].map(|x| results::<F>(name, x, Second::None));
      for mode in 0..8 {
        assert!(low[mode] <= high[mode], "{name}, {model:?}, {x:#x}");
        assert!(least[mode] <= lower[mode], "{name}, {model:?}, -{x:#x}");
      }
    }
    for name in LESS_ONE {
      for sign in [0, sign] {
        let [low, high] = [x, next].map(|x| results::<F>(name, sign | x, Second::None));
        for mode in 0..8 {
          assert!(
            low[mode] <= high[mode],
            "{name}, {model:?}, {sign:#x} {x:#x}"
          );
        }
      }
    }
  }
}

#[test]
fn neighbors() {
  check_neighbors::<Binary32>(F32, 81);
  check_neighbors::<Binary64>(F64, 82);
  check_neighbors::<Extended>(F80, 83);
  check_neighbors::<Binary128>(F128, 84);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const E: (f16, f16) = (f16::ONE.exp(), f16::ONE.exp_round(RoundingMode::Down));
  assert_eq!((E.0.to_bits(), E.1.to_bits()), (0x4170, 0x416f));
  const HALF: f80 = f80::from_bits(0x3ffe_8000_0000_0000_0000);
  const SQRT_2: f80 = HALF.exp2();
  assert_eq!(SQRT_2.to_bits(), 0x3fff_b504_f333_f9de_6484);
  const SQRT_10: f128 = f128::from_bits(0x3ffe << 112).exp10();
  assert_eq!(SQRT_10.to_bits(), 0x4000_94c5_83ad_a5b5_2920_4a2b_c830_cd9c);
  const E_LESS_ONE: f80 = f80::ONE.exp_m1();
  assert_eq!(E_LESS_ONE.to_bits(), 0x3fff_dbf0_a8b1_4576_9535);
  const LOSS: f16 = f16::from_bits(0xb800).exp2_m1();
  assert_eq!(LOSS.to_bits(), 0xb4b0);
  const NINE_TENTHS: f128 = f128::NEG_ONE.exp10_m1();
  assert_eq!(
    NINE_TENTHS.to_bits(),
    0xbffe_cccc_cccc_cccc_cccc_cccc_cccc_cccd
  );
  // `2^-112 * (1 - 2^-113)`: the power is below the number after one by about `2^-338`.
  const HARD: f128 = f128::from_bits(0x3f8e_ffff_ffff_ffff_ffff_ffff_ffff_ffff).exp();
  assert_eq!(HARD.to_bits(), (0x3fff << 112) | 1);
}
