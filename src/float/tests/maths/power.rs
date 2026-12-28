//! Tests for the powers: the expected results, powers and roots against integers, special operands,
//! powers beyond every format and right beside one, each evaluation by itself, and the powers of
//! 16-bit numbers against those of `f64`.

use num_bigint::BigInt;
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, Class, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    arithmetic::Line,
    division::{next_canonical, prev_canonical},
    exact::{self, Exact},
    order::model_quiet,
  },
  Draws, Second, check_encodings, check_nans, check_pairs, check_rows, check_steps, check_streams,
  golden::{Row, Stream, power as data},
  nan_operands, operands, results,
};
use crate::{
  Ieee, NanOnly, RoundingMode, X87,
  aliases::{f16, f128},
  bf16,
  bigint::{MODES, Tier, floats::Words, tier},
  f8e4m3, f80,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{
      self,
      power::{Power, exponent_at, power_cutoff, power_exact},
    },
    round::{self, Unpacked},
  },
  maths::Approx,
};

type Extended = (U15, U64, X87);
type Half = (U5, U10, Ieee);
type Brain = (U8, U7, Ieee);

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
  check_rows::<Half>(F16, data::ROWS_F16);
  check_rows::<Brain>(BF16, data::ROWS_BF16);
  check_rows::<Binary32>(F32, data::ROWS_F32);
  check_rows::<Binary64>(F64, data::ROWS_F64);
  check_rows::<Extended>(F80, data::ROWS_F80);
  check_rows::<Binary128>(F128, data::ROWS_F128);
}

/// The magnitude of a finite number.
fn magnitude(model: Model, x: u128) -> Exact {
  let (significand, exponent) = model.finite(x);
  Exact {
    negative: false,
    significand: BigInt::from(significand),
    exponent,
  }
}

/// `1 + x`, for a number above -1.
fn one_plus(model: Model, x: u128) -> Exact {
  let Exact {
    significand,
    exponent,
    ..
  } = magnitude(model, x);
  let lowest = exponent.min(0);
  let one = BigInt::from(1u8) << (lowest.unsigned_abs() as usize);
  let part = significand << ((exponent - lowest) as usize);
  Exact {
    negative: false,
    significand: if x >> (model.bits() - 1) == 1 {
      one - part
    } else {
      one + part
    },
    exponent: lowest,
  }
}

fn negated(value: &Exact) -> Exact {
  Exact {
    negative: true,
    ..value.clone()
  }
}

/// Checks a function in every mode against the rounding of an exact number.
fn check<F: Spec>(model: Model, name: &str, x: u128, y: Second, value: &Exact) {
  assert_eq!(
    results::<F>(name, x, y),
    MODES.map(|mode| exact::round(model, value, mode).bits),
    "{name}, {model:?}, {x:#x}, {y:x?}"
  );
}

/// A positive number with an exponent next to `center`, every other one of at most four bits.
fn number_near(draws: &mut Draws, model: Model, center: i32) -> u128 {
  let low = (center - 2).max(model.emin() + 1);
  let high = (center + 3).min(model.emax() + 1);
  let x = draws.float(model, low, high) & !(1u128 << (model.bits() - 1));
  let draw = draws.next();
  let cut = if draw & 1 == 0 {
    0
  } else {
    model.precision() - 1 - (draw >> 1) as u32 % 4
  };
  x >> cut << cut
}

/// Checks the functions on random operands whose powers are rational, or roots of what is: ordinary
/// results, and some at each end of the range.
fn check_against_integers<F: Spec>(model: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1usize << 11,
    Tier::Debug => 16,
    Tier::Miri => 1,
  };
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let (least, greatest) = (model.emin() + 1, model.emax() + 1);
  let mut draws = Draws(seed);
  for index in 0..count {
    let size = draws.integer(1, 24);
    let n = if draws.next() & 1 == 0 { size } else { -size };
    let (odd, y) = (n % 2 != 0, Second::Integer(n));
    let end = model.emax() / size;
    let x = number_near(&mut draws, model, [0, 0, end, -end][index % 4]);
    let power = exact::power(model, &magnitude(model, x), n, 1);
    check::<F>(model, "powi", x, y, &power);
    let of_negative = if odd { negated(&power) } else { power };
    check::<F>(model, "powi", sign | x, y, &of_negative);

    // One and a small number of either sign, or one and a large number.
    let x = if index % 4 == 2 {
      x
    } else {
      let low = (-4 - model.precision() as i32).max(least);
      let x = draws.float(model, low, 3);
      if x & !sign < one { x } else { x & !sign }
    };
    let power = exact::power(model, &one_plus(model, x), n, 1);
    check::<F>(model, "compound", x, y, &power);

    let x = if index % 4 == 3 {
      // A subnormal number.
      1 + u128::from(draws.next()) % ((1u128 << (model.precision() - 1)) - 1)
    } else {
      draws.float(model, least, greatest) & !sign
    };
    let root = exact::power(model, &magnitude(model, x), n.signum(), size as u32);
    check::<F>(model, "nth_root", x, y, &root);
    if odd {
      check::<F>(model, "nth_root", sign | x, y, &negated(&root));
    }
    let root = exact::power(model, &magnitude(model, x), 1, 3);
    check::<F>(model, "cbrt", x, Second::None, &root);
    check::<F>(model, "cbrt", sign | x, Second::None, &negated(&root));

    // The power to `k / 2^j`.
    let (k, j) = (draws.integer(1, 15), draws.integer(0, 4));
    let end = ((model.emax() << j) / k).min(model.emax());
    let x = number_near(&mut draws, model, [0, 0, end, -end][index % 4]);
    let y = exact::encode(model, n < 0, &BigInt::from(k), -j);
    let power = exact::power(model, &magnitude(model, x), k * n.signum(), 1 << j);
    check::<F>(model, "powf", x, Second::Float(y), &power);
  }
}

#[test]
fn powers_and_roots_against_integers() {
  check_against_integers::<Half>(F16, 121);
  check_against_integers::<Brain>(BF16, 122);
  check_against_integers::<Binary32>(F32, 123);
  check_against_integers::<Binary64>(F64, 124);
  check_against_integers::<Extended>(F80, 125);
  check_against_integers::<Binary128>(F128, 126);
}

/// Checks the powers of small integers up to the first one that is no number of the format, and the
/// roots of each and of the numbers next to it.
fn check_exact_powers<F: Spec>(model: Model) {
  let bases: &[u128] = match tier() {
    Tier::Full => &[3, 5, 7, 9, 15],
    Tier::Debug => &[15],
    Tier::Miri => &[],
  };
  for &base in bases {
    let x = exact::encode(model, false, &BigInt::from(base), 0);
    let mut power = base;
    for degree in 2i32.. {
      power *= base;
      let y = Second::Integer(degree);
      check::<F>(
        model,
        "powi",
        x,
        y,
        &exact::power(model, &magnitude(model, x), degree, 1),
      );
      if power >> model.precision() != 0 {
        break;
      }
      let x = exact::encode(model, false, &BigInt::from(power), 0);
      for x in [prev_canonical(model, x), x, next_canonical(model, x)] {
        let value = magnitude(model, x);
        for n in [degree, -degree] {
          let root = exact::power(model, &value, n.signum(), n.unsigned_abs());
          check::<F>(model, "nth_root", x, Second::Integer(n), &root);
        }
        if degree & (degree - 1) != 0 {
          continue;
        }
        // `degree` is `2^j`, and an exponent of the power is `times / 2^j`.
        for times in [1i32, 3] {
          let j = degree.trailing_zeros() as i32;
          let y = exact::encode(model, false, &BigInt::from(times), -j);
          let root = exact::power(model, &value, times, degree.unsigned_abs());
          check::<F>(model, "powf", x, Second::Float(y), &root);
        }
      }
    }
  }
}

#[test]
fn exact_powers_and_their_roots() {
  check_exact_powers::<Half>(F16);
  check_exact_powers::<Brain>(BF16);
  check_exact_powers::<Binary32>(F32);
  check_exact_powers::<Binary64>(F64);
  check_exact_powers::<Extended>(F80);
  check_exact_powers::<Binary128>(F128);
}

/// Checks the powers to -1, 1 and 2, which are a quotient, the base itself and a product, by exact
/// integers: for every encoding of a small format, and in the others for special operands and
/// random numbers, half of them of so few bits that their square can be the middle of two numbers.
fn check_powers_of_one_operation<F: Spec>(model: Model, seed: u64) {
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let check = |x: u128| {
    let powers = [
      (
        -1i32,
        MODES.map(|mode| exact::quotient(model, one, x, mode)),
      ),
      (1, MODES.map(|mode| exact::quotient(model, x, one, mode))),
      (2, MODES.map(|mode| exact::product(model, x, x, mode))),
    ];
    for (n, power) in powers {
      let expected = power.map(|power| power.bits);
      let float = exact::encode(model, n < 0, &BigInt::from(n.unsigned_abs()), 0);
      for (name, y) in [("powi", Second::Integer(n)), ("powf", Second::Float(float))] {
        let results = results::<F>(name, x, y);
        assert_eq!(results, expected, "{name}, {model:?}, {x:#x}, {n}");
      }
    }
  };
  let (step, count) = match tier() {
    Tier::Full => (1, 1u32 << 12),
    Tier::Debug => (61, 64),
    Tier::Miri => (16_001, 2),
  };
  if model.bits() <= 16 {
    (0..1u128 << model.bits()).step_by(step).for_each(check);
    return;
  }
  let sign = 1u128 << (model.bits() - 1);
  // The square of the number after one is right above a number.
  let after_one = next_canonical(model, one);
  let ends = [0, 1, one, after_one, model.max_bits()];
  for x in ends.into_iter().chain(model.infinity_bits()) {
    check(x);
    check(sign | x);
  }
  nan_operands(model).into_iter().for_each(check);
  let mut draws = Draws(seed);
  for index in 0..count {
    let x = draws.float(model, model.emin() + 1, model.emax() + 1);
    let cut = if index % 2 == 0 {
      0
    } else {
      model.precision() / 2
    };
    check(x >> cut << cut);
  }
}

#[test]
fn powers_of_one_operation() {
  check_powers_of_one_operation::<(U4, U3, NanOnly)>(F8E4M3, 141);
  check_powers_of_one_operation::<(U5, U2, Ieee)>(F8E5M2, 142);
  check_powers_of_one_operation::<Half>(F16, 143);
  check_powers_of_one_operation::<Brain>(BF16, 144);
  check_powers_of_one_operation::<Binary32>(F32, 145);
  check_powers_of_one_operation::<Binary64>(F64, 146);
  check_powers_of_one_operation::<Extended>(F80, 147);
  check_powers_of_one_operation::<Binary128>(F128, 148);
}

/// Checks powers beyond every format, right beside one, and right beside the power of a large
/// number, and sums with one that are breakpoints.
fn check_ends<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let (least, most) = (1u128, model.max_bits());
  let power_of_two = |exponent| exact::encode(model, false, &BigInt::from(1u8), exponent);
  let next = next_canonical(model, power_of_two(0));
  let value = |significand: BigInt, exponent| Exact {
    negative: false,
    significand,
    exponent,
  };
  let one = BigInt::from(1u8);
  let (huge, tiny) = (value(one.clone(), 100_000), value(one.clone(), -100_000));
  let (above, below) = (
    value((&one << 200usize) + 1u8, -200),
    value((&one << 200usize) - 1u8, -200),
  );
  for (x, up, down) in [(most, &huge, &tiny), (least, &tiny, &huge)] {
    check::<F>(model, "powi", x, Second::Integer(i32::MAX), up);
    check::<F>(model, "powi", x, Second::Integer(i32::MIN), down);
    check::<F>(
      model,
      "powi",
      sign | x,
      Second::Integer(i32::MAX),
      &negated(up),
    );
    check::<F>(model, "powi", sign | x, Second::Integer(i32::MIN), down);
    check::<F>(model, "powf", x, Second::Float(most), up);
    check::<F>(model, "powf", x, Second::Float(sign | most), down);
  }
  // On both sides of the exponent `2^15` of `e`, which an evaluation does not take any more.
  for (base, n) in [(2u8, 47_274), (2, 47_275), (3, 29_826), (3, 29_827)] {
    let x = exact::encode(model, false, &BigInt::from(base), 0);
    check::<F>(model, "powi", x, Second::Integer(n), &huge);
    check::<F>(model, "powi", x, Second::Integer(-n), &tiny);
  }
  check::<F>(model, "compound", most, Second::Integer(i32::MAX), &huge);
  check::<F>(model, "compound", most, Second::Integer(i32::MIN), &tiny);

  for (x, up, down) in [(most, &above, &below), (least, &below, &above)] {
    check::<F>(model, "powf", x, Second::Float(least), up);
    check::<F>(model, "powf", x, Second::Float(sign | least), down);
  }
  for (x, up, down) in [(least, &above, &below), (sign | least, &below, &above)] {
    check::<F>(model, "compound", x, Second::Integer(1), up);
    check::<F>(model, "compound", x, Second::Integer(-1), down);
  }
  check::<F>(model, "nth_root", next, Second::Integer(i32::MAX), &above);
  check::<F>(model, "nth_root", next, Second::Integer(i32::MIN), &below);
  let root = negated(&above);
  check::<F>(
    model,
    "nth_root",
    sign | next,
    Second::Integer(i32::MAX),
    &root,
  );

  // Large numbers, and three whose sum with one is the middle of two numbers.
  let precision = model.precision() as i32;
  let three = exact::encode(model, true, &BigInt::from(3u8), -precision - 1);
  for (x, n) in [
    (most, 1),
    (most, -1),
    (power_of_two(model.emax()), -1),
    (power_of_two(model.emax() / 2), 2),
    (power_of_two(model.emax() / 2), -2),
    (power_of_two(precision), 1),
    (power_of_two(-precision), 1),
    (three, 1),
  ] {
    let power = exact::power(model, &one_plus(model, x), n, 1);
    check::<F>(model, "compound", x, Second::Integer(n), &power);
  }
}

#[test]
fn powers_at_the_ends() {
  check_ends::<Half>(F16);
  check_ends::<Brain>(BF16);
  check_ends::<Binary32>(F32);
  check_ends::<Binary64>(F64);
  check_ends::<Extended>(F80);
  check_ends::<Binary128>(F128);
}

/// Checks the operands that settle a power without an evaluation, zeros, infinities, one and minus
/// one, and those without a power: by the powers of `f64`.
fn check_special_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let number =
    |significand: u8, exponent| exact::encode(model, false, &BigInt::from(significand), exponent);
  let expect = |name: &str, x: u128, y: Second, value: f64| {
    let negative = if value.is_sign_negative() { sign } else { 0 };
    let expected = if value.is_nan() {
      model.nan_bits().expect("the format has a NaN")
    } else if value.is_infinite() {
      exact::overflow_bits(model, value < 0.0, RoundingMode::Up)
    } else if value == 0.0 {
      negative
    } else {
      negative | number(1, 0)
    };
    let results = results::<F>(name, x, y);
    assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}, {y:x?}");
  };
  let is_settled = |base: f64, exponent: f64, power: f64| {
    let is_ordinary = |value: f64| value.is_finite() && value != 0.0;
    power.is_nan() || !is_ordinary(base) || base.abs() == 1.0 || !is_ordinary(exponent)
  };
  let mut operands = std::vec![
    (0, 0.0f64),
    (number(1, -1), 0.5),
    (number(1, 0), 1.0),
    (number(3, -1), 1.5),
    (number(1, 1), 2.0),
    (number(3, 0), 3.0),
  ];
  if let Some(infinity) = model.infinity_bits() {
    operands.push((infinity, f64::INFINITY));
  }
  let operands: Vec<_> = operands
    .into_iter()
    .flat_map(|(bits, value)| [(bits, value), (sign | bits, -value)])
    .collect();
  for &(x, base) in &operands {
    for &(y, exponent) in &operands {
      let power = base.powf(exponent);
      if is_settled(base, exponent, power) {
        expect("powf", x, Second::Float(y), power);
      }
    }
    if is_settled(base, 1.0, base) {
      expect("cbrt", x, Second::None, base);
    }
    for n in [0, 1, -1, 2, -2, 3, -3, i32::MAX, i32::MIN] {
      let (y, exponent) = (Second::Integer(n), f64::from(n));
      let power = base.powf(exponent);
      if is_settled(base, exponent, power) {
        expect("powi", x, y, power);
      }
      let root = base.abs().powf(1.0 / exponent);
      let root = if n == 0 || n % 2 == 0 && base < 0.0 {
        f64::NAN
      } else if n % 2 == 0 {
        root
      } else {
        root.copysign(base)
      };
      if is_settled(base, 1.0, root) {
        expect("nth_root", x, y, root);
      }
      let power = if base < -1.0 {
        f64::NAN
      } else {
        (1.0 + base).powf(exponent)
      };
      if is_settled(1.0 + base, exponent, power) {
        expect("compound", x, y, power);
      }
    }
  }
}

/// Checks the powers of a NaN and to a NaN. A zero for the exponent, and one for the base, give one
/// beside a quiet NaN.
fn check_nan_operands<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let default = model.nan_bits().expect("the format has a NaN");
  let nans = nan_operands(model);
  let quieted = |x: u128| {
    if model.decode(x).0.is_unsupported() {
      default
    } else {
      model_quiet(model, x)
    }
  };
  let check = |name: &str, x: u128, y: Second, expected: u128| {
    let results = results::<F>(name, x, y);
    assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}, {y:x?}");
  };
  check_nans::<F>(model, &["cbrt"]);
  for &nan in &nans {
    let is_quiet = matches!(model.decode(nan).0, Class::QuietNan);
    let or_one = |settled: bool| {
      if settled && is_quiet {
        one
      } else {
        quieted(nan)
      }
    };
    for n in [0, 1, -1, 2, i32::MAX, i32::MIN] {
      let y = Second::Integer(n);
      check("powi", nan, y, or_one(n == 0));
      check("compound", nan, y, or_one(n == 0));
      check(
        "nth_root",
        nan,
        y,
        if n == 0 { default } else { quieted(nan) },
      );
    }
    let infinity = model.infinity_bits().unwrap_or(one);
    for other in [0, sign, one, sign | one, model.max_bits(), infinity] {
      check(
        "powf",
        nan,
        Second::Float(other),
        or_one(other & !sign == 0),
      );
      check("powf", other, Second::Float(nan), or_one(other == one));
    }
    for &other in &nans {
      let unsupported = model.decode(other).0.is_unsupported();
      let expected = if unsupported { default } else { quieted(nan) };
      check("powf", nan, Second::Float(other), expected);
    }
  }
}

#[test]
fn special_operands() {
  fn check<F: Spec>(model: Model) {
    check_special_operands::<F>(model);
    check_nan_operands::<F>(model);
  }
  check::<(U4, U3, NanOnly)>(F8E4M3);
  check::<(U5, U2, Ieee)>(F8E5M2);
  check::<Half>(F16);
  check::<Binary32>(F32);
  check::<Binary64>(F64);
  check::<Extended>(F80);
  check::<Binary128>(F128);
}

fn power_at<const N: usize>(x: Unpacked, power: Power) -> Approx<N, true> {
  exponent_at::<N>(x, power).exp()
}

/// Every evaluation by itself, for the operands of the streams and of the single results that reach
/// one.
fn check_evaluations<F: Spec>(model: Model, streams: &[Stream], rows: &[Row]) {
  let sign = 1u128 << (model.bits() - 1);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  for stream in streams {
    let name = stream.0;
    for (x, y) in operands::<F>(model, stream, rows) {
      let power = match (name, y) {
        (_, Second::Integer(0)) => continue,
        ("powf", Second::Float(y)) => Power::Float(round::unpack::<F>(y)),
        ("powi", Second::Integer(n)) => Power::Times(n),
        ("nth_root", Second::Integer(n)) => Power::Root(n),
        ("cbrt", Second::None) => Power::Root(3),
        ("compound", Second::Integer(n)) => Power::Compound(n),
        _ => panic!("{name} takes other operands"),
      };
      // The sign of the others is no part of an evaluation, and one has none.
      let x = if name == "compound" { x } else { x & !sign };
      if name != "compound" && x == one {
        continue;
      }
      let base = round::unpack::<F>(x);
      let t = exponent_at::<10>(base, power);
      if power_cutoff::<F, 10>(&t).is_none() && power_exact::<F>(base, power).is_none() {
        check_steps!(F, power_at, 2, (base, power), results::<F>(name, x, y));
      }
    }
  }
}

#[test]
fn every_evaluation_by_itself() {
  check_evaluations::<Half>(F16, data::STREAMS_F16, data::ROWS_F16);
  check_evaluations::<Brain>(BF16, data::STREAMS_BF16, data::ROWS_BF16);
  check_evaluations::<Binary32>(F32, data::STREAMS_F32, data::ROWS_F32);
  check_evaluations::<Binary64>(F64, data::STREAMS_F64, data::ROWS_F64);
  check_evaluations::<Extended>(F80, data::STREAMS_F80, data::ROWS_F80);
  check_evaluations::<Binary128>(F128, data::STREAMS_F128, data::ROWS_F128);
}

/// Checks the powers of random numbers of a 16-bit format, to nearest, by those of `f64`, whose
/// error is far below the distance of two middles. The exponents are drawn up to where the power
/// leaves the range. A power within that error of a middle may round either way here.
fn check_against_f64<F: Spec>(model: Model, seed: u64) {
  let line = Line::new(model);
  let (sign, max) = (1u128 << (model.bits() - 1), model.max_bits() as usize);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0) as usize;
  let range = f64::from(model.emax()) + f64::from(model.precision()) + 2.0;
  let count = match tier() {
    Tier::Full => 1usize << 25,
    Tier::Debug => 1 << 11,
    Tier::Miri => 4,
  };
  let check = |name: &str, x: usize, y: Second, power: f64| {
    let x = x as u128;
    let value = match (name, y) {
      ("powf", Second::Float(y)) => maths::power::powf::<F>(x, y),
      ("powi", Second::Integer(n)) => maths::power::powi::<F>(x, n),
      ("nth_root", Second::Integer(n)) => maths::power::nth_root::<F>(x, n),
      ("compound", Second::Integer(n)) => maths::power::compound::<F>(x, n),
      _ => panic!("{name} takes other operands"),
    };
    let bits = maths::finish::<F>(value, RoundingMode::HalfEven);
    let index = bits as usize;
    let low = if index == 0 {
      0.0
    } else {
      line.edge[index - 1]
    };
    let high = line.edge.get(index).copied().unwrap_or(f64::INFINITY);
    let near = power * 1e-12;
    assert!(
      low - near <= power && power <= high + near,
      "{name}, {model:?}, {x:#x}, {y:x?}: {bits:#x}, {power}"
    );
  };
  // An integer up to `limit`, of either sign.
  let integer = |word: u64, limit: f64| {
    let most = limit.clamp(1.0, f64::from(i32::MAX)) as u32;
    let n = 1 + (word >> 33) as u32 % most;
    if word >> 32 & 1 == 0 {
      n as i32
    } else {
      -(n as i32)
    }
  };
  let mut words = Words::new(seed);
  for index in 0..count {
    let word = words.next();
    let x = 1 + word as u32 as usize % max;
    if x == one {
      continue;
    }
    let base = line.value[x];
    let limit = range / base.log2().abs();
    // From the largest exponent below the limit, down by 14 binades.
    let top = line
      .value
      .partition_point(|&value| value <= limit)
      .min(max + 1)
      - 1;
    let y = top.saturating_sub((word >> 33) as usize % (14 << (model.precision() - 1)));
    if y > 0 {
      let (y, exponent) = if word >> 32 & 1 == 0 {
        (y as u128, line.value[y])
      } else {
        (sign | y as u128, -line.value[y])
      };
      check("powf", x, Second::Float(y), base.powf(exponent));
    }
    if index.is_multiple_of(8) {
      let word = words.next();
      let n = integer(word, limit);
      check("powi", x, Second::Integer(n), base.powf(f64::from(n)));
      let n = integer(word, 100.0);
      check(
        "nth_root",
        x,
        Second::Integer(n),
        base.powf(1.0 / f64::from(n)),
      );
      let ln = base.ln_1p();
      let n = integer(word, range / ln);
      check("compound", x, Second::Integer(n), (f64::from(n) * ln).exp());
    }
  }
}

#[test]
fn powers_of_f16_and_bf16_against_f64() {
  check_against_f64::<Half>(F16, 131);
  check_against_f64::<Brain>(BF16, 132);
}

/// Each function in a constant, one of them where it takes ten limbs.
#[test]
fn constants() {
  const TWO: (f16, f80, f128) = (f16::from_f64(2.0), f80::from_f64(2.0), f128::from_f64(2.0));
  const ROOT: f80 = TWO.1.powf(&f80::from_f64(0.5));
  assert_eq!(ROOT.to_bits(), TWO.1.sqrt().to_bits());
  const KIBI: f16 = TWO.0.powi(10);
  assert_eq!(KIBI.to_bits(), 0x6400);
  const TWELFTH: f128 = TWO.2.nth_root(12);
  assert_eq!(TWELFTH.to_bits(), 0x3fff_0f38_f92d_9796_2cbc_b533_704a_0d39);
  const CUBE_ROOT: f80 = f80::from_f64(-27.0).cbrt();
  assert_eq!(CUBE_ROOT.to_bits(), f80::from_f64(-3.0).to_bits());
  const INTEREST: bf16 = bf16::from_f64(0.001).compound(365);
  assert_eq!(INTEREST.to_bits(), 0x3fb8);
  const POLE: f8e4m3 = f8e4m3::ZERO.powi(-2);
  assert_eq!(POLE.to_bits(), 0x7f);
  // `1 - 2^-110` to the power `-(1 - 5 * 2^-113) / 4`:
  // above the number after one by about `2^-446`.
  const HARD: f128 = f128::from_bits(0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fff8)
    .powf(&f128::from_bits(0xbffc_ffff_ffff_ffff_ffff_ffff_ffff_fffb));
  assert_eq!(HARD.to_bits(), (0x3fff << 112) | 1);
}
