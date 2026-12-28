//! Tests for the mathematical functions of the floats: expected results from MPFR, exact integers
//! where a function has them, special operands, each evaluation of a function by itself, and the
//! numbers that the evaluations compute with.

use core::num::FpCategory;
use num_bigint::BigInt;
use std::vec::Vec;

use golden::{Digests, Row, Second, Stream};

use super::{
  F80_SPECIAL_PATTERNS, Kind, Model, division::next_canonical, exact, order::model_quiet,
};
use crate::{
  bigint::{MODES, from_limbs, tier, to_limbs},
  float::{
    format::Spec,
    maths::{self, Value},
  },
  maths::Approx,
};

mod algebraic;
mod circular;
mod exponential;
mod golden;
mod hyperbolic;
mod inverse;
mod logarithm;
mod methods;
mod native;
mod numbers;
mod power;
mod status;

/// A function in one format, on the bits of its operands.
enum Function {
  One(fn(u128) -> Value),
  Two(fn(u128, u128) -> Value),
  Integer(fn(u128, i32) -> Value),
}

/// The function that the expected results call `name`.
fn function<F: Spec>(name: &str) -> Function {
  match name {
    "exp" => Function::One(maths::exponential::exp::<F>),
    "exp2" => Function::One(maths::exponential::exp2::<F>),
    "exp10" => Function::One(maths::exponential::exp10::<F>),
    "exp_m1" => Function::One(maths::exponential::exp_m1::<F>),
    "exp2_m1" => Function::One(maths::exponential::exp2_m1::<F>),
    "exp10_m1" => Function::One(maths::exponential::exp10_m1::<F>),
    "ln" => Function::One(maths::logarithm::ln::<F>),
    "log2" => Function::One(maths::logarithm::log2::<F>),
    "log10" => Function::One(maths::logarithm::log10::<F>),
    "ln_1p" => Function::One(maths::logarithm::ln_1p::<F>),
    "log2_1p" => Function::One(maths::logarithm::log2_1p::<F>),
    "log10_1p" => Function::One(maths::logarithm::log10_1p::<F>),
    "log" => Function::Two(maths::logarithm::log::<F>),
    "powf" => Function::Two(maths::power::powf::<F>),
    "powi" => Function::Integer(maths::power::powi::<F>),
    "nth_root" => Function::Integer(maths::power::nth_root::<F>),
    "cbrt" => Function::One(maths::power::cbrt::<F>),
    "compound" => Function::Integer(maths::power::compound::<F>),
    "sin" => Function::One(maths::circular::sin::<F>),
    "cos" => Function::One(maths::circular::cos::<F>),
    "tan" => Function::One(maths::circular::tan::<F>),
    "sin_pi" => Function::One(maths::circular::sin_pi::<F>),
    "cos_pi" => Function::One(maths::circular::cos_pi::<F>),
    "tan_pi" => Function::One(maths::circular::tan_pi::<F>),
    "asin" => Function::One(maths::inverse::asin::<F>),
    "acos" => Function::One(maths::inverse::acos::<F>),
    "atan" => Function::One(maths::inverse::atan::<F>),
    "asin_pi" => Function::One(maths::inverse::asin_pi::<F>),
    "acos_pi" => Function::One(maths::inverse::acos_pi::<F>),
    "atan_pi" => Function::One(maths::inverse::atan_pi::<F>),
    "atan2" => Function::Two(maths::inverse::atan2::<F>),
    "atan2_pi" => Function::Two(maths::inverse::atan2_pi::<F>),
    "sinh" => Function::One(maths::hyperbolic::sinh::<F>),
    "cosh" => Function::One(maths::hyperbolic::cosh::<F>),
    "tanh" => Function::One(maths::hyperbolic::tanh::<F>),
    "asinh" => Function::One(maths::hyperbolic::asinh::<F>),
    "acosh" => Function::One(maths::hyperbolic::acosh::<F>),
    "atanh" => Function::One(maths::hyperbolic::atanh::<F>),
    "hypot" => Function::Two(maths::algebraic::hypot::<F>),
    "recip_sqrt" => Function::One(maths::algebraic::recip_sqrt::<F>),
    _ => panic!("no function is called {name}"),
  }
}

/// The bits of `value` in `F` in every mode, in the order of [`MODES`].
fn rounded<F: Spec>(value: Value) -> [u128; 8] {
  MODES.map(|mode| maths::finish::<F>(value, mode))
}

/// What the function `name` gives before its rounding.
fn value<F: Spec>(name: &str, x: u128, y: Second) -> Value {
  match (function::<F>(name), y) {
    (Function::One(function), Second::None) => function(x),
    (Function::Two(function), Second::Float(y)) => function(x, y),
    (Function::Integer(function), Second::Integer(n)) => function(x, n),
    _ => panic!("{name} takes other operands"),
  }
}

/// The results of the function `name` in every mode.
fn results<F: Spec>(name: &str, x: u128, y: Second) -> [u128; 8] {
  rounded::<F>(value::<F>(name, x, y))
}

/// A digest as [`golden`] defines it.
struct Digest(u64);

impl Digest {
  fn new() -> Self {
    Self(0xcbf2_9ce4_8422_2325)
  }

  fn add<F: Spec>(&mut self, results: [u128; 8]) {
    let bytes = F::BITS.div_ceil(8) as usize;
    for bits in results {
      for byte in &bits.to_le_bytes()[..bytes] {
        self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
      }
    }
  }
}

/// Compares the digests of blocks of `length` calls with the expected ones, for `call` giving the
/// operands of a call by its index: every block in the full tier, and one of each function in an
/// unoptimized build.
fn check_blocks<F: Spec>(data: &[Digests], length: usize, call: impl Fn(usize) -> (u128, Second)) {
  if tier().is_miri() {
    return;
  }
  for &(name, digests) in data {
    for (block, &expected) in digests.iter().enumerate() {
      if !tier().is_full() && block != digests.len() / 4 {
        continue;
      }
      let mut digest = Digest::new();
      for index in block * length..(block + 1) * length {
        let (x, y) = call(index);
        digest.add::<F>(results::<F>(name, x, y));
      }
      assert_eq!(
        digest.0,
        expected,
        "{name}, {} bits, block {block}",
        F::BITS
      );
    }
  }
}

/// Every encoding of a small format.
fn check_encodings<F: Spec>(data: &[Digests]) {
  let length = if F::BITS == 16 { 4096 } else { 256 };
  check_blocks::<F>(data, length, |index| (index as u128, Second::None));
}

/// Every pair of encodings of a format of 8 bits, the second one innermost, or every encoding and
/// every integer from -128 to 127.
fn check_pairs<F: Spec>(data: &[Digests]) {
  for entry in data {
    let integer = matches!(function::<F>(entry.0), Function::Integer(_));
    check_blocks::<F>(core::slice::from_ref(entry), 4096, |index| {
      let (x, y) = (index >> 8, index & 255);
      let second = if integer {
        Second::Integer(y as i32 - 128)
      } else {
        Second::Float(y as u128)
      };
      (x as u128, second)
    });
  }
}

/// The generator of the streams, SplitMix64.
struct Draws(u64);

impl Draws {
  fn next(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = self.0;
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }

  /// An integer from `low` to `high`.
  fn integer(&mut self, low: i32, high: i32) -> i32 {
    low + ((self.next() >> 1) % (high - low + 1) as u64) as i32
  }

  /// The bits of a number with an exponent from `low` to `high`.
  fn float(&mut self, model: Model, low: i32, high: i32) -> u128 {
    let draw = self.next();
    let exponent = low + ((draw >> 1) % (high - low + 1) as u64) as i32;
    let mut significand = u128::from(self.next());
    if model.precision() > 64 {
      significand |= u128::from(self.next()) << 64;
    }
    let top = 1u128 << (model.precision() - 1);
    let significand = BigInt::from(significand & (top - 1) | top);
    let lowest = exponent - model.precision() as i32;
    exact::encode(model, draw & 1 == 1, &significand, lowest)
  }
}

/// The operands of the calls of a stream: the first few of the 1024 under Miri.
fn calls<F: Spec>(model: Model, &(name, seed, ranges, _): &Stream) -> Vec<(u128, Second)> {
  let integer = matches!(function::<F>(name), Function::Integer(_));
  let count = if tier().is_miri() { 2 } else { 1024 };
  let mut draws = Draws(seed);
  let mut calls = Vec::with_capacity(count);
  for _ in 0..count {
    calls.push(match *ranges {
      [low, high] => (draws.float(model, low, high), Second::None),
      [low, high, from, to] => {
        let x = draws.float(model, low, high);
        let second = if integer {
          Second::Integer(draws.integer(from, to))
        } else {
          Second::Float(draws.float(model, from, to))
        };
        (x, second)
      }
      _ => panic!("the ranges of {name}"),
    });
  }
  calls
}

/// The operands that the evaluations of a function are checked with one by one: those of its
/// stream, each of them in the full tier, and those of its single results.
fn operands<F: Spec>(model: Model, stream: &Stream, rows: &[Row]) -> Vec<(u128, Second)> {
  let step = if tier().is_full() { 1 } else { 101 };
  let rows = if tier().is_miri() { &rows[..0] } else { rows };
  let hard = rows.iter().filter(|row| row.0 == stream.0);
  let calls = calls::<F>(model, stream).into_iter().step_by(step);
  calls.chain(hard.map(|row| (row.1, row.2))).collect()
}

/// The streams of a format.
fn check_streams<F: Spec>(model: Model, data: &[Stream]) {
  if tier().is_miri() {
    return;
  }
  for stream in data {
    let mut digest = Digest::new();
    for (x, y) in calls::<F>(model, stream) {
      digest.add::<F>(results::<F>(stream.0, x, y));
    }
    assert_eq!(digest.0, stream.3, "{}, {model:?}", stream.0);
  }
}

/// The single results of a format: the first few under Miri.
fn check_rows<F: Spec>(model: Model, data: &[Row]) {
  let count = if tier().is_miri() { 2 } else { data.len() };
  let sign = 1u128 << (model.bits() - 1);
  for &(name, x, y, down, up) in &data[..count] {
    let next = down & sign | next_canonical(model, down & !sign);
    let expected: [u128; 8] =
      core::array::from_fn(|mode| if up >> mode & 1 == 1 { next } else { down });
    assert_eq!(
      results::<F>(name, x, y),
      expected,
      "{name}, {model:?}, {x:#x} {y:x?}"
    );
  }
}

/// A value of an evaluation, as an integer times a power of two, and the exponent of its error.
struct Evaluated {
  significand: BigInt,
  exponent: i64,
  err: i64,
}

impl Evaluated {
  fn new<const N: usize>(approx: &Approx<N, true>) -> Self {
    let magnitude = from_limbs(&approx.value.mant, false);
    Self {
      significand: if approx.value.neg {
        -magnitude
      } else {
        magnitude
      },
      exponent: approx.value.exp2 - 64 * N as i64,
      err: approx.err,
    }
  }

  /// Whether a number can be within the errors of both.
  fn meets(&self, other: &Self) -> bool {
    let low = self
      .exponent
      .min(other.exponent)
      .min(self.err)
      .min(other.err);
    let at = |significand: &BigInt, exponent: i64| significand << ((exponent - low) as usize);
    let distance = at(&self.significand, self.exponent) - at(&other.significand, other.exponent);
    let one = BigInt::from(1u8);
    distance.magnitude() <= (at(&one, self.err) + at(&one, other.err)).magnitude()
  }
}

/// `mant * 2^(exp2 - 64 N)`, moved by up to two units of its last place: down for a `by` of 0 and
/// 1, and up for one of 3 and 4.
fn moved<const N: usize>(mant: &[u64; N], exp2: i64, by: u64) -> ([u64; N], i64) {
  let value = from_limbs(mant, false) + by - 2u8;
  // Below a power of two the bits all move up.
  let zeros = 64 * N as u64 - value.bits();
  let mant = to_limbs::<N>(&(value << (zeros as usize)), false).expect("a mantissa of N limbs");
  (mant, exp2 - zeros as i64)
}

/// Checks an evaluation by itself: it rounds to `expected`, or leaves that to a longer one, which
/// the `last` does not.
fn check_step<F: Spec, const N: usize>(
  approx: &Approx<N, true>,
  last: bool,
  expected: [u128; 8],
) -> Evaluated {
  match approx.unrounded(F::PRECISION) {
    Some(value) => assert_eq!(
      rounded::<F>(Value::Number(value)),
      expected,
      "{} bits, {N} limbs",
      F::BITS
    ),
    None => assert!(!last, "{} bits: {N} limbs do not decide", F::BITS),
  }
  Evaluated::new(approx)
}

/// Whether a result comes from a cutoff, an exact case or an evaluation. A special value does not:
/// the default NaN, a pole, a zero, an infinity, a NaN operand.
fn is_evaluated(value: Value) -> bool {
  matches!(value, Value::Number(number) if matches!(number.category, FpCategory::Normal))
}

/// Checks every evaluation of a function in the format `$format` by itself, with `$at` in each
/// number of limbs that `ladder!` gives it with `$small`, `at<F>` for one that reads the format:
/// each rounds to `$expected`, and each meets the one in ten limbs. A result alone does not show an
/// error in a longer evaluation, which hardly any operand reaches. In `f32` two limbs decide every
/// operand that is known.
macro_rules! check_steps {
  (
    $format:ident,
    $at:ident $(<$reads:ident>)?,
    $small:expr,
    ($($x:expr),+),
    $expected:expr
  ) => {{
    use $crate::float::tests::maths::check_step;

    let (small, few, expected) = ($small, $format::BITS <= 16, $expected);
    let mut steps = std::vec::Vec::new();
    if $format::BITS <= 32 {
      let step = $at::<$($reads,)? 1>($($x),+);
      steps.push(check_step::<$format, 1>(&step, few && small == 1, expected));
    }
    if $format::PRECISION <= 64 && (!few || small == 2) {
      let step = $at::<$($reads,)? 2>($($x),+);
      steps.push(check_step::<$format, 2>(&step, $format::BITS <= 32, expected));
    }
    if $format::PRECISION > 64 {
      let step = $at::<$($reads,)? 3>($($x),+);
      steps.push(check_step::<$format, 3>(&step, false, expected));
    }
    let long = $at::<$($reads,)? 10>($($x),+);
    let long = check_step::<$format, 10>(&long, true, expected);
    for step in &steps {
      assert!(step.meets(&long), "{} bits: the bounds do not meet", $format::BITS);
    }
  }};
}

/// Checks every evaluation of the function `$function` of one operand by itself, for those of the
/// `$operands` that its special values, its cutoffs and its exact cases leave.
macro_rules! check_unary_steps {
  (
    $format:ident, $operands:expr, $function:ident, $cutoff:ident, $at:ident $(, $exact:ident)?
  ) => {{
    use $crate::float::{
      round,
      tests::maths::{check_steps, is_evaluated, rounded},
    };

    for (x, _) in $operands {
      let (a, value) = (round::unpack::<$format>(x), $function::<$format>(x));
      // An operand with a special value is none that a cutoff,
      // an exact case or an evaluation takes.
      if is_evaluated(value)
        && $cutoff::<$format>(a).is_none()
        $(&& $exact::<$format>(a).is_none())?
      {
        check_steps!($format, $at, 1, (a), rounded::<$format>(value));
      }
    }
  }};
}

pub(super) use check_steps;
pub(super) use check_unary_steps;

/// Every kind of NaN of a format, and the encodings that x87 does not support.
fn nan_operands(model: Model) -> Vec<u128> {
  let sign = 1u128 << (model.bits() - 1);
  let nan = model.nan_bits().expect("the format has a NaN");
  let mut operands = std::vec![nan, sign | nan];
  if let Some(infinity) = model.infinity_bits() {
    // A quiet and a signaling NaN with a payload.
    operands.extend([nan | 1, sign | nan | 1, infinity | 1, sign | infinity | 1]);
  }
  if model.kind == Kind::X87 {
    operands.extend(
      F80_SPECIAL_PATTERNS
        .into_iter()
        .filter(|&x| model.decode(x).0.is_unsupported()),
    );
  }
  operands
}

/// Checks that functions of one operand give back a NaN, quieted, and the default NaN for an
/// encoding that x87 does not support.
fn check_nans<F: Spec>(model: Model, names: &[&str]) {
  let nan = model.nan_bits().expect("the format has a NaN");
  for name in names {
    for x in nan_operands(model) {
      let unsupported = model.decode(x).0.is_unsupported();
      let expected = if unsupported {
        nan
      } else {
        model_quiet(model, x)
      };
      let results = results::<F>(name, x, Second::None);
      assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}");
    }
  }
}

/// Checks that a function of two operands gives back the first NaN of them, quieted, and the
/// default NaN if either is an encoding that x87 does not support.
fn check_nan_pairs<F: Spec>(model: Model, name: &str) {
  let nans = nan_operands(model);
  let one = exact::encode(model, false, &BigInt::from(1u8), 0);
  let minus_one = exact::encode(model, true, &BigInt::from(1u8), 0);
  let infinity = model.infinity_bits().unwrap_or(one);
  let others = [0, one, minus_one, model.max_bits(), infinity];
  let nan = model.nan_bits().expect("the format has a NaN");
  let check = |x: u128, y: u128, first: u128| {
    let unsupported = [x, y].map(|bits| model.decode(bits).0.is_unsupported());
    let expected = if unsupported.contains(&true) {
      nan
    } else {
      model_quiet(model, first)
    };
    let results = results::<F>(name, x, Second::Float(y));
    assert_eq!(results, [expected; 8], "{name}, {model:?}, {x:#x}, {y:#x}");
  };
  for &x in &nans {
    for &y in &nans {
      check(x, y, x);
    }
    for y in others {
      check(x, y, x);
      check(y, x, x);
    }
  }
}
