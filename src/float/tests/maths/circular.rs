//! Tests for the sine, the cosine and the tangent: the expected results, each evaluation by itself,
//! special operands and multiples of a quarter turn, the tables, the first evaluations next to each
//! of their steps, and the pairs against their halves.

use num_bigint::BigInt;
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model, exact},
  Evaluated, Second, calls, check_encodings, check_nans, check_rows, check_steps, check_streams,
  golden::{Row, Stream, circular as data},
  moved, nan_operands, results, rounded,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{Tier, floats::Words, from_limbs, tier},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{
      circular::*,
      table::{Tables, TwoOverPi},
    },
    round,
  },
  maths::{Approx, BigFloat},
};

type Extended = (U15, U64, X87);
type Half = (U5, U10, Ieee);
type Brain = (U8, U7, Ieee);

/// The names of the functions of an angle in radians, and of one in half turns.
const RADIANS: [&str; 3] = ["sin", "cos", "tan"];
const HALF_TURNS: [&str; 3] = ["sin_pi", "cos_pi", "tan_pi"];

#[test]
fn every_encoding_of_the_small_formats() {
  check_encodings::<(U4, U3, NanOnly)>(data::ONE_F8E4M3);
  check_encodings::<(U5, U2, Ieee)>(data::ONE_F8E5M2);
  check_encodings::<Brain>(data::ONE_BF16);
  check_encodings::<Half>(data::ONE_F16);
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
  check_rows::<Half>(F16, data::ROWS_F16);
  check_rows::<Brain>(BF16, data::ROWS_BF16);
  check_rows::<Binary32>(F32, data::ROWS_F32);
  check_rows::<Binary64>(F64, data::ROWS_F64);
  check_rows::<Extended>(F80, data::ROWS_F80);
  check_rows::<Binary128>(F128, data::ROWS_F128);
}

/// Checks each evaluation of the function `name` by itself, for a number that its cutoff and its
/// exact cases leave.
fn check_angle<F: Spec>(name: &str, x: u128) {
  let a = round::unpack::<F>(x);
  let expected = results::<F>(name, x, Second::None);
  // The sine and the cosine of a multiple of a quarter turn are no evaluation's.
  let lowest = a.exponent + a.significand.trailing_zeros() as i32;
  let is_whole = name.ends_with("_pi") && lowest >= -1;
  match name {
    _ if is_whole => {}
    "sin" if sin_cutoff::<F>(a).is_none() => check_steps!(F, sin_at<F>, 1, (a), expected),
    "cos" if cos_cutoff::<F>(a).is_none() => check_steps!(F, cos_at<F>, 1, (a), expected),
    "tan" if tan_cutoff::<F>(a).is_none() => check_steps!(F, tan_at<F>, 1, (a), expected),
    "sin_pi" => check_steps!(F, sin_pi_at<F>, 1, (a), expected),
    "cos_pi" if cos_pi_cutoff::<F>(a).is_none() => {
      check_steps!(F, cos_pi_at<F>, 1, (a), expected)
    }
    "tan_pi" if tan_pi_exact::<F>(a).is_none() => {
      check_steps!(F, tan_pi_at<F>, 1, (a), expected)
    }
    "sin" | "cos" | "tan" | "cos_pi" | "tan_pi" => {}
    _ => panic!("no function is called {name}"),
  }
}

/// Every evaluation by itself: for the operands of the streams; for those of the single results, of
/// which one is the nearest to a multiple of `π/2`; and for the largest number and the largest
/// power of two, whose reductions read `2/π` to its last limb.
fn check_evaluations<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  let step = if tier().is_full() { 1 } else { 101 };
  for stream in streams {
    for (x, _) in calls::<F>(model, stream).into_iter().step_by(step) {
      check_angle::<F>(stream.0, x);
    }
  }
  let step = if tier().is_miri() { 7 } else { 1 };
  for row in rows.iter().step_by(step) {
    check_angle::<F>(row.0, row.1);
  }
  let power = exact::encode(model, false, &BigInt::from(1u8), model.emax());
  for x in [model.max_bits(), power] {
    for name in RADIANS {
      check_angle::<F>(name, x);
    }
  }
}

#[test]
fn every_evaluation_by_itself() {
  check_evaluations::<Half>(F16, &[], data::ROWS_F16);
  check_evaluations::<Brain>(BF16, &[], data::ROWS_BF16);
  check_evaluations::<Binary32>(F32, data::STREAMS_F32, data::ROWS_F32);
  check_evaluations::<Binary64>(F64, data::STREAMS_F64, data::ROWS_F64);
  check_evaluations::<Extended>(F80, data::STREAMS_F80, data::ROWS_F80);
  check_evaluations::<Binary128>(F128, data::STREAMS_F128, data::ROWS_F128);
}

/// Zeros, infinities and NaNs, and the multiples of an eighth of a turn, small and large ones.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let number =
    |significand: u128, exponent| exact::encode(model, false, &BigInt::from(significand), exponent);
  let one = number(1, 0);
  let nan = model.nan_bits().expect("the format has a NaN");
  let infinity = exact::overflow_bits(model, false, RoundingMode::Up);
  let check = |name: &str, x: u128, expected: u128| {
    let results = results::<F>(name, x, Second::None);
    assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}");
  };
  check_nans::<F>(model, &RADIANS);
  check_nans::<F>(model, &HALF_TURNS);
  for name in RADIANS.into_iter().chain(HALF_TURNS) {
    for x in [0, sign] {
      check(name, x, if name.starts_with("cos") { one } else { x });
    }
    if let Some(infinity) = model.infinity_bits() {
      check(name, infinity, nan);
      check(name, sign | infinity, nan);
    }
  }

  // `k / 2` and `k / 4`: small ones, and the largest ones with this lowest bit.
  let most = (1u128 << model.precision()) - 1;
  for k in [1, 2, 3, 4, 5, 6, 7, most - 3, most - 2, most - 1, most] {
    let x = number(k, -1);
    let quarters = (k % 4) as usize;
    let sin = [0, one, 0, sign | one][quarters];
    let cos = [one, 0, sign | one, 0][quarters];
    let tan = [0, infinity, sign, sign | infinity][quarters];
    check("sin_pi", x, sin);
    check("sin_pi", sign | x, sign ^ sin);
    check("cos_pi", x, cos);
    check("cos_pi", sign | x, cos);
    check("tan_pi", x, tan);
    check("tan_pi", sign | x, sign ^ tan);
    if k % 2 == 1 {
      let x = number(k, -2);
      let tan = if k % 4 == 1 { one } else { sign | one };
      check("tan_pi", x, tan);
      check("tan_pi", sign | x, sign ^ tan);
    }
  }
}

#[test]
fn special_operands() {
  check_special_operands::<(U4, U3, NanOnly)>(F8E4M3);
  check_special_operands::<(U5, U2, Ieee)>(F8E5M2);
  check_special_operands::<Half>(F16);
  check_special_operands::<Brain>(BF16);
  check_special_operands::<Binary32>(F32);
  check_special_operands::<Binary64>(F64);
  check_special_operands::<Extended>(F80);
  check_special_operands::<Binary128>(F128);
}

/// `π * 2^bits`, within some thousand units, by Machin's formula.
pub(super) fn pi(bits: usize) -> BigInt {
  let inverse_tangent = |k: u32| {
    let mut power = (BigInt::from(1u8) << bits) / k;
    let (mut sum, mut n) = (BigInt::ZERO, 1u32);
    while power != BigInt::ZERO {
      let term = &power / n;
      if n % 4 == 1 {
        sum += term;
      } else {
        sum -= term;
      }
      power /= k * k;
      n += 2;
    }
    sum
  };
  (inverse_tangent(5) * 4u8 - inverse_tangent(239)) * 4u8
}

/// The sines and cosines against those in ten limbs, and `2/π` against `π`.
#[test]
fn tables() {
  let check = |entry: &[u64; 3], value: &Approx<10, true>| {
    let value = Evaluated::new(value);
    let error = BigInt::from(1u8) << ((value.err - value.exponent) as usize);
    let dropped = (-192 - value.exponent) as usize;
    let floor: BigInt = (&value.significand - &error) >> dropped;
    assert_eq!(
      floor,
      (value.significand + error) >> dropped,
      "the error reaches an integer"
    );
    assert_eq!(from_limbs(entry, false), floor);
  };
  let (sines, cosines) = (Tables::<3>::SIN_64, Tables::<3>::COS_64);
  assert_eq!((sines[0], cosines[0]), ([0; 3], [0; 3]));
  for i in 1..51 {
    let angle = BigFloat::<10, true>::from_u64(i, 10).shl_exp(-6);
    let (sin, cos) = Approx::exact(angle).sin_cos();
    check(&sines[i as usize], &sin);
    check(&cosines[i as usize], &cos);
  }
  fn check_width<const N: usize>() {
    for (short, long) in [
      (Tables::<N>::SIN_64, Tables::<3>::SIN_64),
      (Tables::<N>::COS_64, Tables::<3>::COS_64),
    ] {
      for (short, long) in short.iter().zip(long) {
        assert_eq!(short[..], long[3 - N..]);
      }
    }
  }
  check_width::<1>();
  check_width::<2>();

  if tier().is_miri() {
    return;
  }
  let mut limbs = *TwoOverPi::<268>::LIMBS;
  assert_eq!(limbs[..4], TwoOverPi::<4>::LIMBS[..]);
  assert_eq!(limbs[..29], TwoOverPi::<29>::LIMBS[..]);
  limbs.reverse();
  let bits = 64 * 268;
  let quotient = (BigInt::from(1u8) << (2 * bits + 65)) / pi(bits + 64);
  assert_eq!(from_limbs(&limbs, false), quotient);
}

/// Compares the sine and the cosine in `N` limbs with those in ten, for the same number of either
/// sign.
fn check_first<const N: usize>(mant: [u64; N], exp2: i64) {
  let mut limbs = [0; 10];
  limbs[10 - N..].copy_from_slice(&mant);
  for neg in [false, true] {
    let short = BigFloat::from_limbs_slice(&mant, neg, N, exp2 - 64 * N as i64);
    let long = BigFloat::from_limbs_slice(&limbs, neg, 10, exp2 - 640);
    let short = Approx::<N, true>::exact(short).sin_cos();
    let long = Approx::<10, true>::exact(long).sin_cos();
    assert!(
      Evaluated::new(&short.0).meets(&Evaluated::new(&long.0))
        && Evaluated::new(&short.1).meets(&Evaluated::new(&long.1)),
      "{N} limbs, {mant:x?}, {exp2}"
    );
  }
}

/// Numbers next to the entries of the tables and next to the middles between them, on both sides,
/// small ones, and any up to `π/4`.
fn check_first_evaluations<const N: usize>(seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 48,
    Tier::Miri => 1,
  };
  let mut words = Words::new(seed);
  for _ in 0..count {
    // `k / 128`, moved by up to two units of the last place.
    let k = 1 + words.next() % 100;
    let mut fraction = [0; N];
    fraction[N - 1] = k << 57;
    let (mant, exp2) = moved(&fraction, 0, words.next() % 5);
    check_first::<N>(mant, exp2);

    let mut mant = [0; N];
    mant.fill_with(|| words.next());
    mant[N - 1] |= 1 << 63;
    check_first::<N>(mant, -((words.next() % 40) as i64) - 1);
    check_first::<N>(mant, -((words.next() % 16_384) as i64) - 1);
    // From 1/2 up to `π/4`, whose top limb is `0xc90f_…`.
    mant[N - 1] = (1 << 63) | (mant[N - 1] % 0x490f_0000_0000_0000);
    check_first::<N>(mant, 0);
  }
}

#[test]
fn first_evaluations_keep_their_bound() {
  check_first_evaluations::<1>(141);
  check_first_evaluations::<2>(142);
  check_first_evaluations::<3>(143);
}

/// Checks both numbers of each pair against the functions that give one of them.
fn check_pair<F: Spec>(x: u128) {
  let (first, second) = sin_cos::<F>(x);
  let halves = [sin::<F>(x), cos::<F>(x)];
  assert_eq!(
    [first, second].map(rounded::<F>),
    halves.map(rounded::<F>),
    "{x:#x}"
  );
  let (first, second) = sin_cos_pi::<F>(x);
  let halves = [sin_pi::<F>(x), cos_pi::<F>(x)];
  assert_eq!(
    [first, second].map(rounded::<F>),
    halves.map(rounded::<F>),
    "{x:#x}"
  );
}

/// Checks the pairs for special operands, for the operands of the streams and of the single
/// results, and for every encoding of a small format.
fn check_pairs_of<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  let sign = 1u128 << (model.bits() - 1);
  let mut operands: Vec<u128> = rows.iter().map(|row| row.1).collect();
  operands.extend(nan_operands(model));
  operands.extend([0, sign, model.max_bits(), 1]);
  operands.extend(model.infinity_bits());
  let step = if tier().is_full() { 1 } else { 101 };
  for stream in streams {
    let calls = calls::<F>(model, stream).into_iter().step_by(step);
    operands.extend(calls.map(|(x, _)| x));
  }
  if model.bits() <= 16 {
    operands.extend((0..1u128 << model.bits()).step_by(step));
  }
  let count = if tier().is_miri() { 2 } else { operands.len() };
  for &x in &operands[..count] {
    check_pair::<F>(x);
  }
}

#[test]
fn pairs_are_their_halves() {
  check_pairs_of::<(U4, U3, NanOnly)>(F8E4M3, &[], &[]);
  check_pairs_of::<(U5, U2, Ieee)>(F8E5M2, &[], &[]);
  check_pairs_of::<Half>(F16, &[], data::ROWS_F16);
  check_pairs_of::<Brain>(BF16, &[], data::ROWS_BF16);
  check_pairs_of::<Binary32>(F32, data::STREAMS_F32, data::ROWS_F32);
  check_pairs_of::<Binary64>(F64, data::STREAMS_F64, data::ROWS_F64);
  check_pairs_of::<Extended>(F80, data::STREAMS_F80, data::ROWS_F80);
  check_pairs_of::<Binary128>(F128, data::STREAMS_F128, data::ROWS_F128);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const SIN: f16 = f16::ONE.sin();
  const COS: f80 = f80::ONE.cos();
  const TAN: f128 = f128::ONE.tan();
  const PAIR: (f80, f80) = f80::ONE.sin_cos();
  const TURNS: (f128, f128) = f128::from_f64(0.25).sin_cos_pi();
  const POLES: (f8e4m3, f8e4m3) = (
    f8e4m3::from_f64(0.5).tan_pi(),
    f8e4m3::from_f64(1.5).tan_pi(),
  );
  assert_eq!(SIN.to_bits(), 0x3abb);
  assert_eq!(COS.to_bits(), 0x3ffe_8a51_407d_a834_5c92);
  assert_eq!(TAN.to_bits(), 0x3fff_8eb2_45cb_ee3a_5b8a_cc7d_4132_3141);
  assert_eq!(PAIR.0.to_bits(), 0x3ffe_d76a_a478_4867_7021);
  assert_eq!(PAIR.1.to_bits(), COS.to_bits());
  assert_eq!(TURNS.0.to_bits(), f128::from_f64(0.5).sqrt().to_bits());
  assert_eq!(TURNS.1.to_bits(), TURNS.0.to_bits());
  assert_eq!((POLES.0.to_bits(), POLES.1.to_bits()), (0x7f, 0xff));
  // The number of the format that is nearest to a multiple of `π/2`. Three limbs decide its
  // cosine; its sine is within `2^-247` of one, and takes ten.
  const NEAREST: f128 = f128::from_bits(0x47ab_b19e_e7c3_29d7_d951_906d_1e11_b5cf);
  const SMALL: f128 = NEAREST.cos();
  const HARD: f128 = NEAREST.sin_round(RoundingMode::Down);
  assert_eq!(SMALL.to_bits(), 0x3f83_ad1a_2037_cd78_20f7_4848_3f5d_39c3);
  assert_eq!(HARD.to_bits(), 0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff);
}
