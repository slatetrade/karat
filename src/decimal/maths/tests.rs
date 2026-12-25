//! The constants of the kernels and the decimal expansions against integer series; the bounds of
//! the kernels against evaluations with twice the limbs; and the steps of a repeated evaluation.

use core::cell::RefCell;
use std::{format, string::String, vec::Vec};

use num_bigint::{BigInt, Sign};

use super::{
  bigfloat::{self, Approx, BigFloat, Coefficient, LARGE, LAST, prec_for_digits},
  checked_pow_limbs32,
  consts::{self, DecimalConstant},
  evaluate::{self, Function, Outcome, Target},
};
use crate::{
  RoundingMode,
  bigint::{self, MODES, floats::Words},
};

/// The bits after the point of a series: the 5120 of the longest constant and 200 more, far beyond
/// the sum of the remainders that its divisions drop.
const POINT: u32 = 5320;

/// `atanh(1 / n)`, or `atan(1 / n)` where the terms alternate, times `2^POINT`.
fn series(n: u64, alternate: bool) -> BigInt {
  let mut power = (BigInt::from(1u8) << POINT) / n;
  let mut sum = power.clone();
  let mut k = 3u64;
  while power.sign() == Sign::Plus {
    power /= n * n;
    let term = &power / k;
    if alternate && k % 4 == 3 {
      sum -= term;
    } else {
      sum += term;
    }
    k += 2;
  }
  sum
}

/// `value * factor / 2^POINT` rounded down, which an error of `2^100` units in `value` does not
/// change.
fn floor(value: &BigInt, factor: &BigInt) -> BigInt {
  let margin = BigInt::from(1u8) << 100u8;
  let low = ((value - &margin) * factor) >> POINT;
  let high = ((value + &margin) * factor) >> POINT;
  assert_eq!(low, high);
  low
}

/// The logarithms and `pi` from two series each, `e` from its own, and the root of two from an
/// integer root.
#[test]
fn constants_match_integer_series() {
  let atan = |n: u64| series(n, true);
  let atanh = |n: u64| series(n, false);

  // Machin's formula and Takano's.
  let pi = [
    (atan(5) * 4u8 - atan(239)) * 4u8,
    (atan(49) * 12u8 + atan(57) * 32u8 - atan(239) * 5u8 + atan(110_443) * 12u8) * 4u8,
  ];
  let ln2 = [
    atanh(3) * 2u8,
    atanh(26) * 18u8 - atanh(4801) * 2u8 + atanh(8749) * 8u8,
  ];
  let ln10 = [
    atanh(3) * 6u8 + atanh(9) * 2u8,
    atanh(31) * 46u8 + atanh(49) * 34u8 + atanh(161) * 20u8,
  ];
  let mut term = BigInt::from(1u8) << POINT;
  let mut e = term.clone();
  let mut k = 1u32;
  while term.sign() == Sign::Plus {
    term /= k;
    e += &term;
    k += 1;
  }
  let sqrt2 = (BigInt::from(2u8) << (2 * POINT)).sqrt();

  // A mantissa of 5120 bits is the constant times `2^(5120 - exp2)`.
  let mantissa = |value: &BigInt, exp2: i64| {
    let bits = 5120 - u32::try_from(exp2).unwrap();
    floor(value, &(BigInt::from(1u8) << bits))
  };
  let digits = |constant: &DecimalConstant| -> BigInt {
    let fraction = core::str::from_utf8(constant.frac_digits).unwrap();
    format!("{}{fraction}", constant.int_part).parse().unwrap()
  };
  let scale = bigint::pow10(320);

  for pi in &pi {
    let half = pi / 2u8;
    assert_eq!(
      bigint::from_limbs(&consts::PI_OVER_2_MANT, false),
      mantissa(&half, consts::PI_OVER_2_EXP2)
    );
    let inverse = (BigInt::from(2u8) << (2 * POINT)) / pi;
    assert_eq!(
      bigint::from_limbs(&consts::TWO_OVER_PI, false),
      floor(&inverse, &(BigInt::from(1u8) << 3456u32))
    );
    assert_eq!(digits(&consts::PI), floor(pi, &scale));
    assert_eq!(digits(&consts::TAU), floor(&(pi * 2u8), &scale));
  }
  for ln2 in &ln2 {
    assert_eq!(
      bigint::from_limbs(&consts::LN_2_MANT, false),
      mantissa(ln2, consts::LN_2_EXP2)
    );
    assert_eq!(digits(&consts::LN2), floor(ln2, &scale));
  }
  for ln10 in &ln10 {
    assert_eq!(
      bigint::from_limbs(&consts::LN_10_MANT, false),
      mantissa(ln10, consts::LN_10_EXP2)
    );
    assert_eq!(digits(&consts::LN10), floor(ln10, &scale));
  }
  assert_eq!(digits(&consts::E), floor(&e, &scale));
  assert_eq!(digits(&consts::SQRT2), floor(&sqrt2, &scale));
  assert_eq!(
    BigInt::from(consts::SQRT_2_OVER_2_TOP),
    floor(&sqrt2, &(BigInt::from(1u8) << 63u8))
  );
}

/// A kernel at an operand, at every capacity and precision.
trait Kernel {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M>;
}

/// What an error counts in, beside its bound: `u = 2^(-64 * prec)`, or `u` times the value.
#[derive(Clone, Copy)]
enum Unit {
  Absolute,
  Relative,
}

/// The signed mantissa of `value` and its exponent.
fn parts<const M: usize>(value: &BigFloat<M>) -> (BigInt, i64) {
  let magnitude = bigint::from_limbs(&value.mant, false);
  let mantissa = if value.neg { -magnitude } else { magnitude };
  (mantissa, value.exp2 - (64 * value.prec) as i64)
}

/// `value * 2^exponent`, where `exponent` is not negative.
fn shifted(value: &BigInt, exponent: i64) -> BigInt {
  value << u32::try_from(exponent).unwrap()
}

fn magnitude(value: BigInt) -> BigInt {
  if value.sign() == Sign::Minus {
    -value
  } else {
    value
  }
}

/// Checks that `short` differs from `long`, the same value with twice the limbs, by at most the sum
/// of their bounds, and by at most `most` times its unit.
fn check_error<const M: usize, const N: usize>(
  short: &Approx<M>,
  long: &Approx<N>,
  (most, unit): (u32, Unit),
  context: &str,
) {
  let prec = short.value.prec;
  assert_eq!(long.value.prec, 2 * prec, "{context}");
  let one = BigInt::from(1u8);
  let ((short_mantissa, short_exp), (long_mantissa, long_exp)) =
    (parts(&short.value), parts(&long.value));
  // Every term as an integer, times `2^-low`.
  let low = short_exp.min(long_exp).min(short.err).min(long.err).min(0);
  let exact = shifted(&long_mantissa, long_exp - low);
  let error = magnitude(shifted(&short_mantissa, short_exp - low) - &exact);
  let bounds = shifted(&one, short.err - low) + shifted(&one, long.err - low);
  assert!(
    error <= bounds,
    "beyond the bound with {prec} limbs: {context}"
  );
  let whole = match unit {
    Unit::Absolute => shifted(&one, -low),
    Unit::Relative => magnitude(exact),
  };
  assert!(
    error << (64 * prec) <= whole * most,
    "more than {most} units with {prec} limbs: {context}"
  );
}

/// Checks `kernel` from 4 to 20 limbs, each against twice as many, and from 40 to 80 where `deep`.
/// The capacity changes nothing at one precision.
#[inline(never)]
fn check_kernel(kernel: &impl Kernel, most: (u32, Unit), deep: bool, context: &str) {
  let eight = kernel.at::<8>(8);
  check_error(&kernel.at::<8>(4), &eight, most, context);
  check_error(&eight, &kernel.at::<LARGE>(16), most, context);
  check_error(
    &kernel.at::<LARGE>(20),
    &kernel.at::<LAST>(40),
    most,
    context,
  );
  if deep {
    check_error(
      &kernel.at::<LAST>(40),
      &kernel.at::<LAST>(80),
      most,
      context,
    );
  }
  let wide = kernel.at::<LARGE>(8);
  assert!(
    parts(&eight.value) == parts(&wide.value) && eight.err == wide.err,
    "{context}"
  );
}

/// A decimal argument of the kernels.
struct Argument {
  neg: bool,
  mag: [u64; 16],
  frac: u32,
}

impl Argument {
  fn new(value: &BigInt, frac: u32) -> Self {
    let mag = bigint::to_limbs::<16>(&magnitude(value.clone()), false).expect("308 digits");
    Self {
      neg: value.sign() == Sign::Minus,
      mag,
      frac,
    }
  }

  fn text(&self) -> String {
    let sign = if self.neg { "-" } else { "" };
    format!(
      "{sign}{}e-{}",
      bigint::from_limbs(&self.mag, false),
      self.frac
    )
  }
}

struct Ln<'a>(&'a Argument);

impl Kernel for Ln<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    bigfloat::ln(&self.0.mag, self.0.frac, prec)
  }
}

struct Exp<'a>(&'a Argument);

impl Kernel for Exp<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    let x = self.0;
    bigfloat::exp(&Approx::from_decimal(&x.mag, x.neg, x.frac, prec))
  }
}

struct ExpM1<'a>(&'a Argument);

impl Kernel for ExpM1<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    let x = self.0;
    bigfloat::exp_m1(&Approx::from_decimal(&x.mag, x.neg, x.frac, prec))
  }
}

/// The logarithm of the first operand times the second.
struct LogOfPower<'a>(&'a Argument, &'a Argument);

impl Kernel for LogOfPower<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    let y = self.1;
    Approx::from_decimal(&y.mag, y.neg, y.frac, prec).mul(&Ln(self.0).at(prec))
  }
}

/// `log10` of the operand, a quotient.
struct Log10<'a>(&'a Argument);

impl Kernel for Log10<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    let ln10 = Approx::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, prec);
    Ln(self.0).at(prec).div(&ln10)
  }
}

/// The sine or, where the flag is set, the cosine of the remainder of the operand by `pi / 2`.
struct SinCos<'a>(&'a Argument, bool);

impl Kernel for SinCos<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    let x = self.0;
    let integral = 308 - x.frac;
    let (r, _) = bigfloat::reduce(&x.mag, x.frac, integral, prec);
    let (sin, cos) = bigfloat::sin_cos(&r);
    if self.1 { cos } else { sin }
  }
}

/// A magnitude of at most `bits` random bits, and not zero.
fn random_magnitude(words: &mut Words, bits: u32) -> BigInt {
  let limbs: [u64; 16] = core::array::from_fn(|_| words.next());
  (bigint::from_limbs(&limbs, false) >> (1024 - bits)) + 1u8
}

/// `ln` on both sides of one, of `1 - 1/32` and `1 + 1/32`, where the kernel changes its series,
/// and of the powers of two, and at random operands: near one, at most twice the 18 `u` relative
/// that were measured, and elsewhere at most twice the 2,178 `u` absolute.
#[test]
fn logarithms_stay_within_their_bounds() {
  let mut words = Words::new(1);
  let mut near = Vec::new();
  let mut far = Vec::new();
  for frac in [2u32, 10, 50, 153, 306] {
    let one = bigint::pow10(frac);
    let edge = &one >> 5u8;
    near.extend([1u8, 3].map(|k| (&one + k, frac)));
    near.extend([1u8, 3].map(|k| (&one - k, frac)));
    near.extend([(&one + &edge - 1u8, frac), (&one - &edge + 1u8, frac)]);
    far.extend([(&one + &edge, frac), (&one - &edge, frac)]);
    far.push((BigInt::from(2u8), frac));
    for _ in 0..4 {
      let bits = 1 + (words.next() % 1023) as u32;
      far.push((random_magnitude(&mut words, bits), frac));
    }
  }
  for shift in [1u32, 64, 500, 1022] {
    let power = BigInt::from(1u8) << shift;
    far.extend([(&power - 1u8, 40), (&power + 1u8, 0)]);
  }
  // `10^2 >> 5` leaves no operand between one and the edges at two fraction digits.
  near.retain(|(value, frac)| {
    let one = bigint::pow10(*frac);
    let distance = magnitude(value - &one);
    distance < &one >> 5u8
  });
  for (index, (value, frac)) in near.iter().enumerate() {
    let x = Argument::new(value, *frac);
    check_kernel(
      &Ln(&x),
      (36, Unit::Relative),
      index % 8 == 0,
      &format!("ln({})", x.text()),
    );
  }
  for (index, (value, frac)) in far.iter().enumerate() {
    let x = Argument::new(value, *frac);
    let context = format!("ln({})", x.text());
    check_kernel(&Ln(&x), (4356, Unit::Absolute), index % 12 == 0, &context);
    // The quotient adds the error of the constant, times a logarithm of at most 710.
    check_kernel(
      &Log10(&x),
      (4356, Unit::Absolute),
      index % 12 == 0,
      &format!("log10 {context}"),
    );
  }
}

/// `e^x` and `e^x - 1` next to the ends of their range, where the remainder by `ln(2)` is largest,
/// next to `1/2`, where `e^x - 1` changes its form, near zero and at random operands: at most twice
/// the 1,706 `u` that were measured, relative to `max(1, e^x)`, and below 1/2 in magnitude at most
/// twice the 17 `u` relative to `e^x - 1`.
#[test]
fn exponentials_stay_within_their_bounds() {
  let mut words = Words::new(2);
  for frac in [1u32, 5, 40, 153, 300] {
    let one = bigint::pow10(frac);
    let limit = &one * 712u32;
    let mut operands = Vec::from([
      limit.clone(),
      &limit - 1u8,
      &one >> 1u8,
      (&one >> 1u8) - 1u8,
      (&one >> 1u8) + 1u8,
      BigInt::from(1u8),
      one.clone(),
    ]);
    // `(k + 1/2) * ln(2)`, to 18 digits.
    for k in [0u32, 1, 100, 1026] {
      let half_step = BigInt::from(346_573_590_279_972_655u64) * (2 * k + 1);
      operands.push(half_step * &one / bigint::pow10(18));
    }
    for _ in 0..4 {
      operands.push(random_magnitude(&mut words, 1000) % &limit);
    }
    for (index, operand) in operands.iter().enumerate() {
      for value in [operand.clone(), -operand] {
        let x = Argument::new(&value, frac);
        let deep = index == 0;
        check_kernel(
          &Exp(&x),
          (3412, Unit::Relative),
          deep,
          &format!("exp({})", x.text()),
        );
        let context = format!("exp_m1({})", x.text());
        let small = magnitude(value) < &one >> 1u8;
        let unit = if small {
          (34, Unit::Relative)
        } else if x.neg {
          (3412, Unit::Absolute)
        } else {
          // Relative to `e^x - 1`, at least `(1 - e^-0.5) * e^x`.
          (8700, Unit::Relative)
        };
        check_kernel(&ExpM1(&x), unit, deep, &context);
      }
    }
  }
}

/// The logarithm of a power, for bases near and far from one and exponents of every size: at most
/// twice the error that the logarithm brings, and the product's own.
#[test]
fn logarithms_of_powers_stay_within_their_bounds() {
  let mut words = Words::new(3);
  for frac in [2u32, 50, 306] {
    let one = bigint::pow10(frac);
    for base in [&one + 1u8, &one - 1u8, &one * 2u8, &one / 3u8] {
      let base = Argument::new(&base, frac);
      for bits in [1u32, 64, 1000] {
        let mut exponent = random_magnitude(&mut words, bits);
        if words.next() % 2 == 0 {
          exponent = -exponent;
        }
        let exponent = Argument::new(&exponent, 250);
        let context = format!("{} * ln({})", exponent.text(), base.text());
        // `ln` of a base that is not near one is above 1/2 in magnitude.
        check_kernel(
          &LogOfPower(&base, &exponent),
          (8712, Unit::Relative),
          false,
          &context,
        );
      }
    }
  }
}

/// The sine and the cosine of the remainder by `pi / 2`: below 1/2, where the operand is its own
/// remainder, near the multiples of `pi / 4`, and at random operands of every size. At most twice
/// the 17 `u` that were measured of the series, and the error of the remainder.
#[test]
fn sines_and_cosines_stay_within_their_bounds() {
  let mut words = Words::new(4);
  for frac in [0u32, 1, 20, 153, 307] {
    let one = bigint::pow10(frac);
    let mut operands = Vec::from([
      BigInt::from(1u8),
      &one >> 1u8,
      (&one >> 1u8) - 1u8,
      (&one >> 1u8) + 1u8,
      &one / 3u8,
      one.clone(),
    ]);
    // `k * pi / 4`, to 18 digits.
    for k in [1u32, 2, 3, 4, 8] {
      operands.push(BigInt::from(785_398_163_397_448_309u64) * k * &one / bigint::pow10(18));
    }
    for _ in 0..4 {
      let bits = 1 + (words.next() % 1023) as u32;
      operands.push(random_magnitude(&mut words, bits));
    }
    for (index, operand) in operands.iter().enumerate() {
      if operand.sign() == Sign::NoSign {
        continue;
      }
      let x = Argument::new(operand, frac);
      let deep = index == 5;
      for cos in [false, true] {
        let name = if cos { "cos" } else { "sin" };
        let context = format!("{name} of the remainder of {}", x.text());
        // The sine and the cosine keep the error of the remainder, `4.01 u` of at most `pi / 4`.
        check_kernel(&SinCos(&x, cos), (40, Unit::Absolute), deep, &context);
      }
    }
  }
}

/// The square root of a normalized number with 4 to 80 limbs, within `2 u`: every count of Newton's
/// steps, at the least and the greatest mantissa and between, with an even and an odd exponent.
#[test]
fn square_roots_at_every_precision() {
  let mut words = Words::new(5);
  for prec in 4..=LAST {
    let mut least = [0u64; LAST];
    least[prec - 1] = 1 << 63;
    let mut greatest = [0u64; LAST];
    greatest[..prec].fill(u64::MAX);
    let mut random = [0u64; LAST];
    random[..prec].fill_with(|| words.next());
    random[prec - 1] |= 1 << 63;
    for mant in [least, greatest, random] {
      for exp2 in [0i64, 1] {
        let operand = BigFloat {
          neg: false,
          mant,
          exp2,
          prec,
          is_zero: false,
        };
        let (mantissa, exp) = parts(&operand);
        let (root, root_exp) = parts(&operand.sqrt());
        // `sqrt(m * 2^e) = sqrt(m * 2^(e - 2 low)) * 2^low`, with 64 bits more than the root.
        let low = root_exp - 64;
        let exact = shifted(&mantissa, exp - 2 * low).sqrt();
        let error = magnitude((root << 64u32) - &exact);
        assert!(
          error << (64 * prec) <= exact * 2u8,
          "{prec} limbs, exponent {exp2}"
        );
      }
    }
  }
}

/// The result of [`Steps`].
const FOUND: Coefficient = Coefficient {
  neg: false,
  mag: [7; 16],
};

const TARGET: Target = Target {
  frac: 2,
  digits: 4,
  signed: true,
  mode: RoundingMode::HalfEven,
};

/// A function that an evaluation with `limbs` decides, and that notes the capacity and the
/// precision of each.
struct Steps {
  limbs: usize,
  overflows: bool,
  seen: RefCell<Vec<(usize, usize)>>,
}

impl Function for Steps {
  fn at<const M: usize>(&self, prec: usize, _: &Target) -> Outcome {
    self.seen.borrow_mut().push((M, prec));
    if prec < self.limbs {
      Outcome::Undecided(None)
    } else if self.overflows {
      Outcome::Overflow
    } else {
      Outcome::Decided(FOUND)
    }
  }
}

/// An evaluation starts with the precision and the capacity of its digits, doubles the precision at
/// the highest capacity until one decides, and ends at 80 limbs, from every first precision.
#[test]
fn evaluations_repeat_until_one_decides() {
  for digits in 1..=308 {
    let first = prec_for_digits(digits);
    assert!((4..=LARGE).contains(&first));
    let mut steps = Vec::from([(if first <= 8 { 8 } else { LARGE }, first)]);
    while let Some(&(_, prec)) = steps.last()
      && prec < LAST
    {
      steps.push((LAST, (2 * prec).min(LAST)));
    }
    for (index, &(_, limbs)) in steps.iter().enumerate() {
      for overflows in [false, true] {
        let function = Steps {
          limbs,
          overflows,
          seen: RefCell::default(),
        };
        let found = evaluate::evaluate(&function, digits, &TARGET);
        assert!(
          found == (!overflows).then_some(FOUND),
          "{digits} digits, {limbs} limbs"
        );
        assert_eq!(function.seen.into_inner(), steps[..=index]);
      }
    }
  }
  assert_eq!((prec_for_digits(91), prec_for_digits(92)), (8, 9));
  assert_eq!(prec_for_digits(308), LARGE);
}

/// A rounding that 80 limbs leave undecided is a defect, which a debug build reports.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "the highest precision left a rounding undecided")]
fn a_rounding_that_no_precision_decides() {
  let function = Steps {
    limbs: LAST + 1,
    overflows: false,
    seen: RefCell::default(),
  };
  let _ = evaluate::evaluate(&function, 4, &TARGET);
}

/// `numerator / 2^shift` with an error of at most `2^err`, at 4 limbs.
fn approx(numerator: i64, shift: i64, err: i64) -> Approx<8> {
  let mut value = BigFloat::from_u64(numerator.unsigned_abs(), 4).shl_exp(-shift);
  if numerator < 0 {
    value = value.negated();
  }
  Approx { value, err }
}

/// The coefficient of a decided outcome with its sign, or why there is none.
fn outcome(outcome: Outcome) -> Result<i64, &'static str> {
  match outcome {
    Outcome::Decided(c) => {
      assert!(c.mag[1..].iter().all(|&limb| limb == 0));
      let magnitude = i64::try_from(c.mag[0]).unwrap();
      Ok(if c.neg { -magnitude } else { magnitude })
    }
    Outcome::Overflow => Err("overflow"),
    Outcome::Undecided(_) => Err("undecided"),
  }
}

/// A value is decided where no multiple of a unit or of half a unit that its mode breaks at is
/// within the bound, and overflows where the whole interval is out of the range, on one side.
#[test]
fn an_interval_decides_a_rounding() {
  let round = |value: &Approx<8>, signed: bool, mode: RoundingMode| {
    outcome(value.round(&Target {
      signed,
      mode,
      ..TARGET
    }))
  };
  for mode in MODES {
    let to_nearest = matches!(
      mode,
      RoundingMode::HalfUp | RoundingMode::HalfDown | RoundingMode::HalfEven
    );
    // 1.25 is a multiple of a unit, and 0.125 half way between two.
    let expected = if to_nearest {
      Ok(125)
    } else {
      Err("undecided")
    };
    assert_eq!(
      round(&approx(5, 2, -100), true, mode),
      expected,
      "1.25, {mode}"
    );
    let expected = match mode {
      RoundingMode::Up | RoundingMode::Ceiling => Ok(13),
      RoundingMode::Down | RoundingMode::Floor | RoundingMode::Up05 => Ok(12),
      _ => Err("undecided"),
    };
    assert_eq!(
      round(&approx(1, 3, -100), true, mode),
      expected,
      "0.125, {mode}"
    );
    // The bound of 1.3125 holds neither 1.31 nor 1.315, until it is as large as 2^-9.
    let expected = match mode {
      RoundingMode::Up | RoundingMode::Ceiling => Ok(132),
      _ => Ok(131),
    };
    assert_eq!(
      round(&approx(21, 4, -13), true, mode),
      expected,
      "1.3125, {mode}"
    );
    assert_eq!(
      round(&approx(21, 4, -9), true, mode),
      Err("undecided"),
      "1.3125, {mode}"
    );
    // Beyond 99.99 on either side, and next to it.
    for value in [201, -201] {
      assert_eq!(
        round(&approx(value, 1, -100), true, mode),
        Err("overflow"),
        "{value} / 2"
      );
    }
    assert_eq!(
      round(&approx(100, 0, 3), true, mode),
      Err("undecided"),
      "{mode}"
    );
    // A negative value rounds to zero or leaves the range of an unsigned type.
    assert_eq!(
      round(&approx(-1, 1, -100), false, mode),
      Err("overflow"),
      "{mode}"
    );
    let expected = match mode {
      RoundingMode::Up | RoundingMode::Floor | RoundingMode::Up05 => Err("overflow"),
      _ => Ok(0),
    };
    assert_eq!(
      round(&approx(-1, 10, -100), false, mode),
      expected,
      "-1/1024, {mode}"
    );
    // An interval around zero, which only a mode away from zero on one side splits.
    let expected = if to_nearest || mode == RoundingMode::Down {
      Ok(0)
    } else {
      Err("undecided")
    };
    assert_eq!(
      round(&approx(0, 0, -100), true, mode),
      expected,
      "0, {mode}"
    );
  }
}

/// Near a pole, a cosine that its error can reach shows an overflow by its size, of either sign, or
/// leaves the tangent undecided; one that is far enough from zero gives a quotient.
#[test]
fn tangents_near_a_pole() {
  let tangent =
    |sin: &Approx<8>, cos: &Approx<8>| outcome(evaluate::round_tangent(sin, cos, &TARGET));
  for sign in [1, -1] {
    let one = approx(sign, 0, -240);
    // `1 / 2^-20` is out of the range of two integral digits, `1 / 2^-4` may not be.
    assert_eq!(tangent(&one, &approx(1, 20, -20)), Err("overflow"));
    assert_eq!(tangent(&one, &approx(-1, 20, -19)), Err("overflow"));
    assert_eq!(tangent(&one, &approx(1, 20, -4)), Err("undecided"));
    assert_eq!(tangent(&one, &approx(1, 4, -4)), Err("undecided"));
    assert_eq!(tangent(&one, &approx(0, 0, -200)), Err("undecided"));
    // `1 / 0.75`, and a quotient beyond the range.
    assert_eq!(tangent(&one, &approx(3, 2, -240)), Ok(sign * 133));
    assert_eq!(tangent(&one, &approx(1, 20, -240)), Err("overflow"));
  }
}

/// The 2048-bit powers against `num-bigint`, on both sides of the width, where the bit length of
/// the base proves some of the overflows.
#[test]
fn powers_in_2048_bits() {
  let mut words = Words::new(6);
  let width = BigInt::from(1u8) << 2048u32;
  let mut bases = Vec::from([1u8, 2, 3, 5, 7, 255].map(BigInt::from));
  for bits in [9u32, 64, 65, 500, 1023] {
    bases.push(BigInt::from(1u8) << bits);
    bases.push((BigInt::from(1u8) << bits) - 1u8);
    bases.push(random_magnitude(&mut words, bits));
  }
  for base in &bases {
    let limbs = bigint::to_limbs::<16>(base, false).unwrap();
    let log2 = u32::try_from(base.bits()).unwrap() - 1;
    let last = 2048 / log2.max(1);
    let around = last.saturating_sub(3)..=last + 3;
    for exp in (0..4).chain(around) {
      let power = base.pow(exp);
      let expected = (power < width).then(|| bigint::to_limbs::<32>(&power, false).unwrap());
      assert_eq!(
        checked_pow_limbs32(&limbs, u64::from(exp)),
        expected,
        "{base}^{exp}"
      );
    }
    let huge = checked_pow_limbs32(&limbs, u64::MAX);
    assert_eq!(huge.is_some(), log2 == 0, "{base}");
  }
}
