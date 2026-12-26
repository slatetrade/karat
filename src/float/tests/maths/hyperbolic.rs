//! Tests for the hyperbolic functions and their inverses: the expected results, each evaluation by
//! itself, special operands, the cosines and circular cosines that are nearest to the middle of two
//! numbers, and the edge from which on a tangent is next to one.

use num_bigint::BigInt;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    division::{next_canonical, prev_canonical},
    exact::{self, Exact},
  },
  Second, calls, check_encodings, check_nans, check_rows, check_steps, check_streams,
  golden::{Row, Stream, hyperbolic as data},
  results, rounded,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bigint::{MODES, tier},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{Value, hyperbolic::*},
    round,
  },
};

type Extended = (U15, U64, X87);
type Half = (U5, U10, Ieee);
type Brain = (U8, U7, Ieee);

const NAMES: [&str; 6] = ["sinh", "cosh", "tanh", "asinh", "acosh", "atanh"];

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

/// Checks each evaluation of the function `name` by itself. The operand is a number and not zero.
/// `acosh` up to one and `atanh` from one on in magnitude have special values.
fn check_each<F: Spec>(name: &str, x: u128) {
  let expected = results::<F>(name, x, Second::None);
  let a = round::unpack::<F>(x);
  let length = a.exponent + (u128::BITS - a.significand.leading_zeros()) as i32;
  let is_one = length == 1 && a.significand.is_power_of_two();
  match name {
    "sinh" if sinh_cutoff::<F>(a).is_none() => check_steps!(F, sinh_at, 1, (a), expected),
    "cosh" if cosh_cutoff::<F>(a).is_none() => check_steps!(F, cosh_at, 1, (a), expected),
    "tanh" if tanh_cutoff::<F>(a).is_none() => check_steps!(F, tanh_at, 1, (a), expected),
    "asinh" if asinh_cutoff::<F>(a).is_none() => check_steps!(F, asinh_at, 1, (a), expected),
    "acosh" if !a.negative && length > 0 && !is_one => {
      check_steps!(F, acosh_at, 1, (a), expected)
    }
    "atanh" if length <= 0 && atanh_cutoff::<F>(a).is_none() => {
      check_steps!(F, atanh_at, 1, (a), expected)
    }
    name if NAMES.contains(&name) => {}
    _ => panic!("no function is called {name}"),
  }
}

/// Every evaluation by itself: for the operands of the streams and of the single results; and for
/// the powers of two with their neighbors, from the cutoffs next to zero up to `2^15`, among which
/// are the thresholds of the kernels and the numbers next to one.
fn check_evaluations<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  let step = if tier().is_full() { 1 } else { 101 };
  for stream in streams {
    for (x, _) in calls::<F>(model, stream).into_iter().step_by(step) {
      check_each::<F>(stream.0, x);
    }
  }
  let step = if tier().is_miri() { 7 } else { 1 };
  for row in rows.iter().step_by(step) {
    check_each::<F>(row.0, row.1);
  }
  let low = (-(model.precision() as i32) / 2 - 2).max(model.emin());
  let step = if tier().is_full() { 1 } else { 7 };
  for exponent in (low..=model.emax().min(15)).step_by(step) {
    let power = exact::encode(model, false, &BigInt::from(1u8), exponent);
    for x in [
      prev_canonical(model, power),
      power,
      next_canonical(model, power),
    ] {
      for name in NAMES {
        check_each::<F>(name, x);
      }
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

/// Zeros, infinities, NaNs, one, and what has no inverse: by the functions of `f64`, for operands
/// of which the result is a zero, an infinity, one, or none.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  check_nans::<F>(model, &NAMES);
  let mut operands = std::vec![(0, 0.0f64), (one, 1.0)];
  for (significand, exponent, value) in [(1u8, -1, 0.5), (3, -1, 1.5), (1, 1, 2.0)] {
    let bits = exact::encode(model, false, &BigInt::from(significand), exponent);
    operands.push((bits, value));
  }
  if let Some(infinity) = model.infinity_bits() {
    operands.push((infinity, f64::INFINITY));
  }
  for (bits, value) in operands {
    for (x, value) in [(bits, value), (sign | bits, -value)] {
      for (name, function) in [
        ("sinh", f64::sinh as fn(f64) -> f64),
        ("cosh", f64::cosh),
        ("tanh", f64::tanh),
        ("asinh", f64::asinh),
        ("acosh", f64::acosh),
        ("atanh", f64::atanh),
      ] {
        let result = function(value);
        let negative = if result.is_sign_negative() { sign } else { 0 };
        let expected = if result.is_nan() {
          model.nan_bits().expect("the format has a NaN")
        } else if result.is_infinite() {
          exact::overflow_bits(model, result < 0.0, RoundingMode::Up)
        } else if result == 0.0 {
          negative
        } else if result.abs() == 1.0 && (value == 0.0 || value.is_infinite()) {
          negative | one
        } else {
          continue;
        };
        let results = results::<F>(name, x, Second::None);
        assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}");
      }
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

/// Checks the cosines of the small numbers `x = m * 2^-k` for which `1 + x^2 / 2` and `1 - x^2 / 2`
/// have at most `PRECISION + 1` bits. Both cosines are right above these, by `x^4 / 24`: next to
/// the middle of two numbers, or to a number, by about `2^-(2 PRECISION)`. A format of 16 bits has
/// every operand in its expected results.
fn check_cosines<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let precision = model.precision() as i32;
  for m in [1i32, 3, 5, 7] {
    for k in precision / 2 - 3..=precision / 2 {
      // `x^2 / 2` is a multiple of `2^-lowest`.
      let lowest = 2 * k + 1;
      let square = BigInt::from(m * m);
      let one = BigInt::from(1u8) << lowest as usize;
      let x = exact::encode(model, false, &BigInt::from(m), -k);
      for (name, significand) in [("cosh", &one + &square), ("cos", one - square)] {
        if significand.bits() > precision as u64 + 1 {
          continue;
        }
        let value = Exact {
          negative: false,
          significand: (significand << 100usize) + 1u8,
          exponent: -lowest - 100,
        };
        let expected = MODES.map(|mode| exact::round(model, &value, mode).bits);
        for x in [x, sign | x] {
          let results = results::<F>(name, x, Second::None);
          assert_eq!(results, expected, "{name}, {model:?}, {x:#x}");
        }
      }
    }
  }
}

#[test]
fn cosines_next_to_a_middle() {
  check_cosines::<Binary32>(F32);
  check_cosines::<Binary64>(F64);
  check_cosines::<Extended>(F80);
  check_cosines::<Binary128>(F128);
}

/// Checks the smallest integer whose tangent is taken for one and a little less, and the numbers
/// next to it, against ten limbs.
fn check_tangents<F: Spec>(model: Model) {
  let integer = |value: u8| exact::encode(model, false, &BigInt::from(value), 0);
  let first = (1..=u8::MAX)
    .map(integer)
    .find(|&x| tanh_cutoff::<F>(round::unpack::<F>(x)).is_some())
    .expect("an integer from which on the tangent is next to one");
  for x in [
    prev_canonical(model, first),
    first,
    next_canonical(model, first),
  ] {
    let value = tanh_at::<10>(round::unpack::<F>(x)).unrounded(F::PRECISION);
    let value = Value::Number(value.expect("ten limbs decide the rounding"));
    let results = results::<F>("tanh", x, Second::None);
    assert_eq!(rounded::<F>(value), results, "{model:?}, {x:#x}");
  }
}

#[test]
fn tangents_next_to_one() {
  check_tangents::<(U4, U3, NanOnly)>(F8E4M3);
  check_tangents::<(U5, U2, Ieee)>(F8E5M2);
  check_tangents::<Half>(F16);
  check_tangents::<Brain>(BF16);
  check_tangents::<Binary32>(F32);
  check_tangents::<Binary64>(F64);
  check_tangents::<Extended>(F80);
  check_tangents::<Binary128>(F128);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const SINH: f16 = f16::ONE.sinh();
  assert_eq!(SINH.to_bits(), 0x3cb3);
  const COSH: f16 = f16::ONE.cosh();
  assert_eq!(COSH.to_bits(), 0x3e2c);
  const TANH: f80 = f80::ONE.tanh();
  assert_eq!(TANH.to_bits(), 0x3ffe_c2f7_d5a8_a79c_a2ac);
  const ASINH: f128 = f128::ONE.asinh();
  assert_eq!(ASINH.to_bits(), 0x3ffe_c343_6617_9d42_6cc1_b1f3_3d1b_a4a3);
  const ACOSH: f80 = f80::from_f64(2.0).acosh();
  assert_eq!(ACOSH.to_bits(), 0x3fff_a892_138c_c021_a4df);
  const ATANH: f16 = f16::from_f64(0.5).atanh();
  assert_eq!(ATANH.to_bits(), 0x3865);
  const POLE: f8e4m3 = f8e4m3::from_f64(-1.0).atanh();
  assert_eq!(POLE.to_bits(), 0xff);
  // `1 + 2^-113 + 2^-226 / 6`: above the middle of one and the next number by about `2^-229`.
  const HARD: f128 = f128::from_bits(0x3fc7 << 112).cosh();
  assert_eq!(HARD.to_bits(), (0x3fff << 112) | 1);
}
