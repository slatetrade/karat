//! Tests for the exceptions that the functions raise: beside a result, by a longer format and by
//! exact cubes at the ends of the range, and for special operands by the functions of `f64`.

use num_bigint::BigInt;
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64};

use super::{
  super::{
    BF16, Class, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model,
    exact::{self, Exact},
    exceptions::letters,
  },
  Draws, Second, is_evaluated, nan_operands, native, value,
};
use crate::{
  FloatExceptions, Ieee, NanOnly, RoundingMode, X87,
  aliases::f16,
  bigint::{MODES, Tier, tier},
  f8e4m3,
  float::{
    format::{Binary32, Binary64, Binary128, Spec},
    maths::{finish, finish_status},
  },
};

type E4m3 = (U4, U3, NanOnly);
type E5m2 = (U5, U2, Ieee);
type Brain = (U8, U7, Ieee);
type Half = (U5, U10, Ieee);
type Extended = (U15, U64, X87);

/// Compares a function in every mode with the rounding of an exact number and what that raises.
fn check<F: Spec>(model: Model, name: &str, x: u128, y: Second, exact: &Exact) {
  let value = value::<F>(name, x, y);
  for mode in MODES {
    let (bits, raised) = finish_status::<F>(value, mode);
    let expected = exact::from_rounding(exact::round(model, exact, mode));
    assert_eq!(
      (bits, letters(raised)),
      (expected.bits, expected.raised),
      "{name}, {model:?}, {x:#x}, {y:x?}, {mode:?}"
    );
  }
}

/// The number with the bits `x`, as the format `long` has it.
fn widened(model: Model, long: Model, x: u128) -> u128 {
  let negative = x >> (model.bits() - 1) == 1;
  let (significand, exponent) = model.finite(x);
  exact::encode(long, negative, &BigInt::from(significand), exponent)
}

/// Checks a function where it has an ordinary result, against that in a longer format cut toward
/// zero: with a little more, if it is not exact there either.
fn check_by_a_longer_format<F: Spec, Long: Spec>(
  model: Model,
  long: Model,
  name: &str,
  x: u128,
  y: Second,
) {
  let long_y = match y {
    Second::Float(y) => Second::Float(widened(model, long, y)),
    Second::None | Second::Integer(_) => y,
  };
  let value = value::<Long>(name, widened(model, long, x), long_y);
  if !is_evaluated(value) {
    return;
  }
  let down = finish::<Long>(value, RoundingMode::Down);
  let (significand, exponent) = long.finite(down);
  let exact = Exact {
    negative: down >> (long.bits() - 1) == 1,
    significand: BigInt::from(significand),
    exponent,
  };
  let is_exact = finish::<Long>(value, RoundingMode::Up) == down;
  let exact = if is_exact { exact } else { exact::above(exact) };
  check::<F>(model, name, x, y, &exact);
}

/// Checks every function that gives one number for random operands: half of them any encodings, and
/// half numbers of the exponents where most functions have ordinary results.
fn check_ordinary_results<F: Spec, Long: Spec>(model: Model, long: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1u32 << 13,
    Tier::Debug => 32,
    Tier::Miri => 1,
  };
  let mask = u128::MAX >> (128 - model.bits());
  let (low, high) = ((model.emin() + 1).max(-26), (model.emax() + 1).min(8));
  let mut draws = Draws(seed);
  for index in 0..count {
    let [x, y] = [(); 2].map(|()| {
      if index % 2 == 0 {
        u128::from(draws.next()) & mask
      } else {
        draws.float(model, low, high)
      }
    });
    let n = draws.integer(-24, 24);
    let is_finite = |x: u128| {
      matches!(
        model.decode(x).0,
        Class::Zero | Class::Subnormal | Class::Normal
      )
    };
    if !is_finite(x) || !is_finite(y) {
      continue;
    }
    for (name, _, _) in native::ONE {
      check_by_a_longer_format::<F, Long>(model, long, name, x, Second::None);
    }
    for (name, _, _) in native::TWO {
      check_by_a_longer_format::<F, Long>(model, long, name, x, Second::Float(y));
    }
    for (name, _, _) in native::INTEGER {
      check_by_a_longer_format::<F, Long>(model, long, name, x, Second::Integer(n));
    }
  }
}

#[test]
fn ordinary_results() {
  check_ordinary_results::<E4m3, Extended>(F8E4M3, F80, 161);
  check_ordinary_results::<E5m2, Extended>(F8E5M2, F80, 162);
  check_ordinary_results::<Half, Extended>(F16, F80, 163);
  check_ordinary_results::<Brain, Extended>(BF16, F80, 164);
  check_ordinary_results::<Binary32, Extended>(F32, F80, 165);
  check_ordinary_results::<Binary64, Binary128>(F64, F128, 166);
}

/// Checks cubes next to both ends of the range, half of them of numbers of at most three bits.
fn check_cubes_at_the_ends<F: Spec>(model: Model, seed: u64) {
  let count = match tier() {
    Tier::Full => 1u32 << 11,
    Tier::Debug => 32,
    Tier::Miri => 1,
  };
  let precision = model.precision() as i32;
  let mut draws = Draws(seed);
  for index in 0..count {
    let (low, high) = if index % 2 == 0 {
      (model.emax() / 3, model.emax() / 3 + 1)
    } else {
      let lowest = (model.emin() - precision) / 3 - 1;
      (lowest.max(model.emin() + 1), model.emin() / 3 + 1)
    };
    let x = draws.float(model, low, high);
    let cut = if draws.next() & 1 == 0 {
      0
    } else {
      precision - 3
    };
    let x = x >> cut << cut;
    let (significand, exponent) = model.finite(x);
    let cube = Exact {
      negative: x >> (model.bits() - 1) == 1,
      significand: BigInt::from(significand).pow(3),
      exponent: 3 * exponent,
    };
    check::<F>(model, "powi", x, Second::Integer(3), &cube);
  }
}

#[test]
fn cubes_at_the_ends() {
  check_cubes_at_the_ends::<E4m3>(F8E4M3, 171);
  check_cubes_at_the_ends::<E5m2>(F8E5M2, 172);
  check_cubes_at_the_ends::<Half>(F16, 173);
  check_cubes_at_the_ends::<Brain>(BF16, 174);
  check_cubes_at_the_ends::<Binary32>(F32, 175);
  check_cubes_at_the_ends::<Binary64>(F64, 176);
  check_cubes_at_the_ends::<Extended>(F80, 177);
  check_cubes_at_the_ends::<Binary128>(F128, 178);
}

/// Checks for which special operands and small numbers a function has no value or a pole: those for
/// which the function of `f64` gives a NaN, or an infinity from finite operands.
fn check_domains<F: Spec>(model: Model) {
  let sign = 1u128 << (model.bits() - 1);
  let number =
    |significand: u8, exponent| exact::encode(model, false, &BigInt::from(significand), exponent);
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
  let check = |name: &str, x: u128, y: Second, result: f64, is_finite: bool| {
    let value = value::<F>(name, x, y);
    for mode in MODES {
      let (_, raised) = finish_status::<F>(value, mode);
      assert_eq!(
        (raised.is_invalid(), raised.is_divide_by_zero()),
        (result.is_nan(), result.is_infinite() && is_finite),
        "{name}, {model:?}, {x:#x}, {y:x?}"
      );
    }
  };
  for &(x, a) in &operands {
    for (name, _, reference) in native::ONE {
      check(name, x, Second::None, reference(a), a.is_finite());
    }
    for &(y, b) in &operands {
      let is_finite = a.is_finite() && b.is_finite();
      for (name, _, reference) in native::TWO {
        check(name, x, Second::Float(y), reference(a, b), is_finite);
      }
    }
    for n in [1, -1, 2, -2, 3, -3] {
      for (name, _, reference) in native::INTEGER {
        check(name, x, Second::Integer(n), reference(a, n), a.is_finite());
      }
    }
    check("nth_root", x, Second::Integer(0), f64::NAN, true);
  }
}

/// Checks that a signaling NaN is invalid wherever it stands, and an encoding that x87 does not
/// support, and that a quiet NaN raises nothing but as the operand of a root of degree zero.
fn check_nans<F: Spec>(model: Model) {
  let nans = nan_operands(model);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let others = [
    0,
    one,
    model.max_bits(),
    model.infinity_bits().unwrap_or(one),
  ];
  let signals = |x: u128| {
    let class = model.decode(x).0;
    matches!(class, Class::SignalingNan) || class.is_unsupported()
  };
  let check = |name: &str, x: u128, y: Second, invalid: bool| {
    let value = value::<F>(name, x, y);
    let expected = FloatExceptions {
      invalid,
      ..FloatExceptions::NONE
    };
    for mode in MODES {
      let (_, raised) = finish_status::<F>(value, mode);
      assert_eq!(raised, expected, "{name}, {model:?}, {x:#x}, {y:x?}");
    }
  };
  for &nan in &nans {
    for (name, _, _) in native::ONE {
      check(name, nan, Second::None, signals(nan));
    }
    for (name, _, _) in native::TWO {
      for &other in others.iter().chain(&nans) {
        let invalid = signals(nan) || signals(other);
        check(name, nan, Second::Float(other), invalid);
        check(name, other, Second::Float(nan), invalid);
      }
    }
    for (name, _, _) in native::INTEGER {
      for n in [0, 1, -1, 2] {
        let has_no_root = name == "nth_root" && n == 0;
        check(name, nan, Second::Integer(n), signals(nan) || has_no_root);
      }
    }
  }
}

#[test]
fn special_operands() {
  fn check<F: Spec>(model: Model) {
    check_domains::<F>(model);
    check_nans::<F>(model);
  }
  check::<E4m3>(F8E4M3);
  check::<E5m2>(F8E5M2);
  check::<Half>(F16);
  check::<Brain>(BF16);
  check::<Binary32>(F32);
  check::<Binary64>(F64);
  check::<Extended>(F80);
  check::<Binary128>(F128);
}

#[test]
fn constants() {
  const LOG: (f16, FloatExceptions) = f16::ZERO.ln_status(RoundingMode::HalfEven);
  assert_eq!(LOG.0.to_bits(), f16::NEG_INFINITY.to_bits());
  assert_eq!(letters(LOG.1), ['Z']);
  const POWER: (f8e4m3, FloatExceptions) = f8e4m3::MAX.exp_status(RoundingMode::Down);
  assert_eq!(POWER.0.to_bits(), f8e4m3::MAX.to_bits());
  assert_eq!(letters(POWER.1), ['O', 'X']);
  const ANGLE: ((f16, f16), FloatExceptions) = f16::NAN.sin_cos_status(RoundingMode::Up);
  assert!(ANGLE.0.0.is_nan() && ANGLE.0.1.is_nan() && ANGLE.1.is_empty());
}
