//! Tests for the numbers that the functions compute with: quotients and roots of few limbs, the
//! errors that the operations carry on, the test whether an error leaves the rounding open, and the
//! numbers beside a breakpoint.

use num_bigint::{BigInt, Sign};
use typenum::{U5, U7, U8, U10, U15, U64};

use super::{
  super::{BF16, F16, F64, F80, F128, Model, exact},
  rounded,
};
use crate::{
  Ieee, X87,
  bigint::{MODES, Tier, floats::Words, from_limbs, tier, to_limbs},
  float::{
    format::{Binary64, Binary128, Spec},
    maths::{Value, beside},
  },
  maths::{Approx, BigFloat},
};

/// How many random operands each number of limbs gets.
fn count() -> usize {
  match tier() {
    Tier::Full => 1 << 14,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  }
}

/// A mantissa of `N` limbs, each random or at an end of its range, where a quotient limb is the
/// largest or one less than its estimate.
fn mantissa<const N: usize>(words: &mut Words) -> [u64; N] {
  let mut limbs = [0; N];
  for limb in &mut limbs {
    *limb = match words.next() % 8 {
      0 => 0,
      1 => 1,
      2 => u64::MAX,
      3 => u64::MAX - 1,
      4 => 1 << 63,
      _ => words.next(),
    };
  }
  limbs[N - 1] |= 1 << 63;
  limbs
}

/// `(-1)^neg * mant * 2^(exp2 - 64 N)`.
fn number<const N: usize>(neg: bool, mant: [u64; N], exp2: i64) -> BigFloat<N, true> {
  BigFloat {
    neg,
    mant,
    exp2,
    prec: N,
    is_zero: false,
  }
}

/// Checks quotients against the nearest one, a tie rounded up, and roots against the integer one.
fn check_quotients_and_roots<const N: usize>(seed: u64) {
  let mut words = Words::new(seed);
  for _ in 0..count() {
    let a = mantissa::<N>(&mut words);
    // Every other divisor is near the dividend, but for its low limb.
    let mut b = if words.next() & 1 == 0 {
      a
    } else {
      mantissa::<N>(&mut words)
    };
    b[0] = b[0].wrapping_add(words.next() % 5).wrapping_sub(2);
    b[N - 1] |= 1 << 63;
    let (x, y) = (from_limbs(&a, false), from_limbs(&b, false));
    let halved = usize::from(x >= y);
    // Twice the quotient of `64 N` bits, and one more for the half.
    let doubled = ((&x << (64 * N + 1 - halved)) + &y) / &y;
    let quotient = number(false, a, 5).div(&number(true, b, -3));
    assert!(quotient.neg);
    let mut nearest = doubled >> 1usize;
    let mut exp2 = 8 + halved as i64;
    if nearest.bits() > 64 * N as u64 {
      nearest >>= 1usize;
      exp2 += 1;
    }
    assert_eq!(quotient.exp2, exp2, "{a:x?} / {b:x?}");
    assert_eq!(
      Some(quotient.mant),
      to_limbs::<N>(&nearest, false),
      "{a:x?} / {b:x?}"
    );

    for exp2 in [-6i64, 7] {
      let odd = exp2.rem_euclid(2);
      let square = &x << (64 * N - odd as usize);
      let floor = square.sqrt();
      let root = number(false, a, exp2).sqrt();
      // One limb gives the nearest root. Newton's steps end next to it, which can be the power of
      // two above the mantissa.
      let carry = root.exp2 - (exp2 + odd) / 2;
      assert!(carry == 0 || carry == 1, "root of {a:x?}");
      let off = (from_limbs(&root.mant, false) << (carry as usize)) - &floor;
      let off = i64::try_from(&off).expect("a root next to the integer one");
      let rest = &square - &floor * &floor;
      let nearest = i64::from(rest > floor);
      let most = if N == 1 { 0 } else { 1 };
      assert!((off - nearest).abs() <= most, "root of {a:x?}: {off}");
    }
  }
}

#[test]
fn quotients_and_roots_of_few_limbs() {
  check_quotients_and_roots::<1>(1);
  check_quotients_and_roots::<2>(2);
  check_quotients_and_roots::<3>(3);
  check_quotients_and_roots::<10>(4);
}

/// The number `significand * 2^exponent`.
#[derive(Clone, Debug)]
struct Dyadic {
  significand: BigInt,
  exponent: i64,
}

impl Dyadic {
  fn of<const N: usize>(x: &BigFloat<N, true>) -> Self {
    let magnitude = from_limbs(&x.mant, false);
    Self {
      significand: if x.neg { -magnitude } else { magnitude },
      exponent: x.exp2 - 64 * N as i64,
    }
  }

  fn power(exponent: i64) -> Self {
    Self {
      significand: BigInt::from(1u8),
      exponent,
    }
  }

  /// The integer that it is times `2^-low`.
  fn at(&self, low: i64) -> BigInt {
    &self.significand << ((self.exponent - low) as usize)
  }

  fn plus(&self, other: &Self) -> Self {
    let low = self.exponent.min(other.exponent);
    Self {
      significand: self.at(low) + other.at(low),
      exponent: low,
    }
  }

  fn negated(&self) -> Self {
    Self {
      significand: -&self.significand,
      exponent: self.exponent,
    }
  }

  fn minus(&self, other: &Self) -> Self {
    self.plus(&other.negated())
  }

  fn times(&self, other: &Self) -> Self {
    Self {
      significand: &self.significand * &other.significand,
      exponent: self.exponent + other.exponent,
    }
  }

  /// Whether its magnitude is at most that of `other`.
  fn within(&self, other: &Self) -> bool {
    let low = self.exponent.min(other.exponent);
    self.at(low).magnitude() <= other.at(low).magnitude()
  }

  fn is_negative(&self) -> bool {
    self.significand.sign() == Sign::Minus
  }
}

/// An operand, exact or with an error of at most `2^-below` of the power of two above it, and an
/// exact number that is off from it by all of its error or by nothing.
fn operand<const N: usize>(words: &mut Words, below: i64) -> (Approx<N, true>, Dyadic) {
  let exp2 = (words.next() % 40) as i64 - 20;
  let value = number(words.next() & 1 == 1, mantissa::<N>(words), exp2);
  let exact = Dyadic::of(&value);
  if words.next().is_multiple_of(4) {
    return (Approx::exact(value), exact);
  }
  let err = exp2 - below - (words.next() % (64 * N as u64 + 4)) as i64;
  let error = Dyadic::power(err);
  let exact = match words.next() % 3 {
    0 => exact.plus(&error),
    1 => exact.minus(&error),
    _ => exact,
  };
  (Approx { value, err }, exact)
}

/// An integer that is not zero, of any length.
fn integer(words: &mut Words) -> i32 {
  let word = words.next();
  let value = match word % 8 {
    0 => i32::MIN,
    1 => i32::MAX,
    _ => (word >> 32) as i32 >> ((word >> 3) % 32),
  };
  if value == 0 { 1 } else { value }
}

/// Checks that the error which each operation states holds the exact result of exact operands.
fn check_errors<const N: usize>(seed: u64) {
  let mut words = Words::new(seed);
  for _ in 0..count() {
    let (a, x) = operand::<N>(&mut words, 1);
    let (b, y) = operand::<N>(&mut words, 3);
    let sum = a.add(&b);
    let error = x.plus(&y).minus(&Dyadic::of(&sum.value));
    assert!(
      sum.value.is_zero || error.within(&Dyadic::power(sum.err)),
      "{x:?} + {y:?}"
    );
    let product = a.mul(&b);
    let error = x.times(&y).minus(&Dyadic::of(&product.value));
    assert!(error.within(&Dyadic::power(product.err)), "{x:?} * {y:?}");
    // `x / y` is within the error of `q` if `x` is within that of `q * y`, times `y`.
    let quotient = a.div(&b);
    let error = x.minus(&Dyadic::of(&quotient.value).times(&y));
    let most = Dyadic::power(quotient.err).times(&y);
    assert!(error.within(&most), "{x:?} / {y:?}");

    let (a, x) = operand::<N>(&mut words, 2);
    let x = if a.value.neg { x.negated() } else { x };
    let root = a.signed(a.value.neg).sqrt();
    let (value, most) = (Dyadic::of(&root.value), Dyadic::power(root.err));
    let (low, high) = (value.minus(&most), value.plus(&most));
    assert!(
      low.is_negative() || low.times(&low).within(&x),
      "root of {x:?}"
    );
    assert!(x.within(&high.times(&high)), "root of {x:?}");

    let k = integer(&mut words);
    // `x` is the magnitude since the root: the rules take the magnitude of `a` too.
    let a = a.signed(a.value.neg);
    let factor = Dyadic {
      significand: BigInt::from(k),
      exponent: 0,
    };
    let product = a.mul_int(k);
    let error = x.times(&factor).minus(&Dyadic::of(&product.value));
    assert!(error.within(&Dyadic::power(product.err)), "{x:?} * {k}");
    let quotient = a.div_int(k);
    let error = x.minus(&Dyadic::of(&quotient.value).times(&factor));
    let most = Dyadic::power(quotient.err).times(&factor);
    assert!(error.within(&most), "{x:?} / {k}");

    // What cancels has no error of its own.
    let nothing = a.add(&a.signed(true));
    assert!(nothing.value.is_zero && nothing.err == a.err + 2);
  }
}

#[test]
fn errors_hold_the_exact_result() {
  check_errors::<1>(11);
  check_errors::<2>(12);
  check_errors::<3>(13);
  check_errors::<10>(14);
}

/// Checks which errors leave the rounding to `precision` bits open, for values around a breakpoint
/// at every distance that is next to the error or to twice the error.
fn check_open_roundings<const N: usize>(precision: u32) {
  let one = BigInt::from(1u8);
  let below = 64 * N - precision as usize - 1;
  // 5/8 and the lowest bit of a breakpoint.
  let breakpoint = (BigInt::from(5u8) << (64 * N - 3)) + (&one << below);
  for g in 0..below + 3 {
    let error = &one << g;
    let twice = &one << (g + 1);
    let half = &one << (below - 1);
    let zero = BigInt::ZERO;
    for distance in [&zero, &one, &error, &twice, &half] {
      for near in [-1i8, 0, 1] {
        for mant in [&breakpoint + distance + near, &breakpoint - distance + near] {
          let limbs = to_limbs::<N>(&mant, false).expect("a mantissa of N limbs");
          let approx = Approx {
            value: number(true, limbs, 9),
            err: 9 - 64 * N as i64 + g as i64,
          };
          let low = &mant % (&one << below);
          let open = g + 1 >= below || low < twice || low >= (&one << below) - &twice;
          match approx.unrounded(precision) {
            None => assert!(open, "{mant:x}, an error of 2^{g}"),
            Some(value) => {
              assert!(!open, "{mant:x}, an error of 2^{g}");
              let bits = if N == 1 { 64 } else { 128 };
              let top = u128::try_from(mant >> (64 * N - bits)).expect("128 bits");
              assert_eq!(value.significand, top);
              assert_eq!(value.exponent, 9 - bits as i32);
              assert!(value.negative && value.sticky);
            }
          }
        }
      }
    }
  }
  assert!(
    Approx::exact(BigFloat::<N, true>::zero(N))
      .unrounded(precision)
      .is_none()
  );
}

#[test]
fn an_error_leaves_a_rounding_open() {
  check_open_roundings::<1>(11);
  check_open_roundings::<1>(24);
  check_open_roundings::<2>(53);
  check_open_roundings::<2>(64);
  check_open_roundings::<3>(113);
  check_open_roundings::<10>(113);
}

/// Checks the numbers right beside a breakpoint, normal and subnormal, against integers.
fn check_beside<F: Spec>(model: Model) {
  let precision = model.precision();
  let lead = 1u128 << precision;
  // A number of few bits, the middle of two, a power of two, and the last middle below one.
  for significand in [3, lead + 1, lead, 2 * lead - 1] {
    for exponent in [-7, model.quantum() - 3] {
      for (negative, farther) in [(false, false), (false, true), (true, false), (true, true)] {
        // Off by `2^-200` of the lowest bit, far below the precision of every format.
        let near = BigInt::from(significand) << 200usize;
        let value = exact::Exact {
          negative,
          significand: if farther { near + 1u8 } else { near - 1u8 },
          exponent: exponent - 200,
        };
        assert_eq!(
          rounded::<F>(Value::Number(beside(
            negative,
            significand,
            exponent,
            farther
          ))),
          MODES.map(|mode| exact::round(model, &value, mode).bits),
          "{model:?} {significand:#x} * 2^{exponent}, {negative}, {farther}"
        );
      }
    }
  }
}

#[test]
fn numbers_beside_a_breakpoint() {
  check_beside::<(U5, U10, Ieee)>(F16);
  check_beside::<(U8, U7, Ieee)>(BF16);
  check_beside::<Binary64>(F64);
  check_beside::<(U15, U64, X87)>(F80);
  check_beside::<Binary128>(F128);
}
