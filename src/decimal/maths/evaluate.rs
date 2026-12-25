//! Correct rounding of the functions whose values have no finite expansion.
//!
//! An evaluation gives a value and a proved bound of its error, and so an interval that holds the
//! exact value. Where both ends of the interval round to one coefficient, that is the rounding of
//! the exact value. Where they do not, the function is evaluated again with twice the limbs, up to
//! the 5,120 bits of [`LAST`]. The nearest miss that is known, a power of `1 - 16 * 10^-307` whose
//! exponent has 308 decimals, passes its breakpoint by `2^-4070`.
//!
//! No precision could decide a value that lies on a breakpoint of the rounding, a multiple of half
//! a unit, and none comes here. The exponential, the logarithms and the ratios of the circle are
//! irrational at every decimal operand but those that the callers take first, and the integer paths
//! of the powers take every power on a breakpoint.

use core::cmp::Ordering;

use super::{
  bigfloat::{self, Approx, BigFloat, Coefficient, LARGE, LAST, bit_len, prec_for_digits},
  consts,
};
use crate::{
  int::{float::FloatParts, unsigned::b64},
  rounding::{self, RoundingMode},
};

/// The capacity in limbs of a first evaluation for at most 91 digits: 512 bits.
const SMALL: usize = 8;

/// What a result is rounded for: the digits and the sign of its type, and the mode.
#[derive(Clone, Copy)]
pub(super) struct Target {
  /// The fraction digits of the type.
  pub(super) frac: u32,
  /// The integral and the fraction digits of the type.
  pub(super) digits: u32,
  /// Whether the type holds negative values.
  pub(super) signed: bool,
  /// The rounding mode.
  pub(super) mode: RoundingMode,
}

/// Where a value rounds to.
enum Place {
  /// To a coefficient of the type.
  Within(Coefficient),
  /// Above the range of the type.
  Above,
  /// Below it.
  Below,
}

impl Target {
  /// The coefficient of one, `10^frac`.
  fn one(&self) -> [u64; 16] {
    b64::pow10(self.frac)
  }

  /// Rounds `scaled`, a value times `10^frac`, as if it were exact.
  fn place<const M: usize>(&self, scaled: &BigFloat<M>) -> Place {
    match scaled.round_to_integer(self.digits, self.mode) {
      Some(c)
        if (self.signed || !c.neg)
          && b64::cmp(&c.mag, &b64::max_magnitude(self.digits)) != Ordering::Greater =>
      {
        Place::Within(c)
      }
      _ if scaled.neg => Place::Below,
      _ => Place::Above,
    }
  }

  /// Rounds a value less than half a unit from the coefficient `base`, as [`round_epsilon`] does.
  fn near(&self, neg: bool, base: &[u64; 16], above: bool) -> Outcome {
    match round_epsilon(neg, base, above, self.mode) {
      Some(c) => Outcome::Decided(c),
      None => Outcome::Overflow,
    }
  }
}

/// Rounds a value whose exact magnitude is `base + eps` where `above`, and `base - eps` elsewhere,
/// for `0 < eps < 1/2` and, below, `base >= 1`. Returns `None` where 1024 bits do not hold the
/// result.
pub(super) fn round_epsilon(
  neg: bool,
  base: &[u64; 16],
  above: bool,
  mode: RoundingMode,
) -> Option<Coefficient> {
  let (toward_zero, half) = if above {
    (*base, Ordering::Less)
  } else {
    (b64::overflowing_sub(base, &b64::one()).0, Ordering::Greater)
  };
  let odd = (toward_zero[0] & 1) == 1;
  let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&toward_zero, 5).1 == 0;
  let mag = if rounding::increments(mode, neg, false, half, odd, ends_0_5) {
    b64::checked_add(&toward_zero, &b64::one())?
  } else {
    toward_zero
  };
  Some(Coefficient {
    neg: neg && !b64::is_zero(&mag),
    mag,
  })
}

/// What one evaluation says about the rounding of the exact value.
pub(super) enum Outcome {
  /// It rounds to this coefficient.
  Decided(Coefficient),
  /// It rounds out of the range of the type.
  Overflow,
  /// The bound leaves more than one rounding. Holds that of the value itself, or `None` where it is
  /// out of the range of the type.
  Undecided(Option<Coefficient>),
}

impl<const M: usize> Approx<M> {
  /// Rounds the exact value, where the bound decides the rounding.
  ///
  /// Every mode is a non-decreasing function of the value, so a coefficient to which both ends of
  /// the interval round is the rounding of every value between them, and two ends that leave the
  /// range on one side show that the exact value does.
  pub(super) fn round(&self, target: &Target) -> Outcome {
    let prec = self.value.prec;
    // Exact: every precision for a type holds more than its digits.
    let scale = BigFloat::from_limbs_slice(&target.one(), false, prec, 0);
    let scaled = self.value.mul(&scale);
    // The error times less than `2^scale.exp2`, and that of the product: twice the larger. As much
    // again pays for the rounding of the two sums.
    let reach = (self.err + scale.exp2).max(scaled.bound(0)) + 2;
    let reach = BigFloat::from_u64(1, prec).shl_exp(reach);
    let low = target.place(&scaled.sub(&reach));
    let high = target.place(&scaled.add(&reach));
    match (low, high) {
      (Place::Within(low), Place::Within(high)) if low == high => Outcome::Decided(low),
      (Place::Above, Place::Above) | (Place::Below, Place::Below) => Outcome::Overflow,
      _ => Outcome::Undecided(match target.place(&scaled) {
        Place::Within(c) => Some(c),
        Place::Above | Place::Below => None,
      }),
    }
  }
}

/// A function at a decimal operand where its value has no finite expansion.
pub(super) trait Function {
  /// Evaluates the function once, with `prec` limbs of the capacity `M`, and rounds it.
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome;
}

/// The coefficient that `function` rounds to, or `None` where the type does not hold it.
///
/// The first evaluation has the precision for `digits` digits, those of the type or, where it has
/// more, of the exponent of a power, and the smaller capacity that holds this precision.
#[inline]
pub(super) fn evaluate<F: Function>(
  function: &F,
  digits: u32,
  target: &Target,
) -> Option<Coefficient> {
  let prec = prec_for_digits(digits);
  let outcome = if prec <= SMALL {
    first::<F, SMALL>(function, prec, target)
  } else {
    first::<F, LARGE>(function, prec, target)
  };
  settle(outcome, function, prec, target)
}

/// The first evaluation. It has a frame of its own, so that one of the small capacity never
/// reserves the space of the large one.
#[inline(never)]
fn first<F: Function, const M: usize>(function: &F, prec: usize, target: &Target) -> Outcome {
  function.at::<M>(prec, target)
}

/// Takes what the first evaluation, with `prec` limbs, decided, and evaluates again where it did
/// not decide.
#[inline]
fn settle<F: Function>(
  outcome: Outcome,
  function: &F,
  prec: usize,
  target: &Target,
) -> Option<Coefficient> {
  match outcome {
    Outcome::Decided(c) => Some(c),
    Outcome::Overflow => None,
    Outcome::Undecided(_) => repeat(function, prec, target),
  }
}

/// Evaluates with twice the limbs of the evaluation before, from the first one's `prec` on, until
/// the bound decides the rounding. No operand is known that [`LAST`] limbs leave undecided; it
/// would get the rounding of the value.
///
/// It stays out of the frame of the first evaluation, which decides nearly every operand.
#[cold]
#[inline(never)]
fn repeat<F: Function>(function: &F, prec: usize, target: &Target) -> Option<Coefficient> {
  let mut prec = prec;
  loop {
    prec = (2 * prec).min(LAST);
    match function.at::<LAST>(prec, target) {
      Outcome::Decided(c) => return Some(c),
      Outcome::Overflow => return None,
      Outcome::Undecided(nearest) if prec == LAST => {
        debug_assert!(false, "the highest precision left a rounding undecided");
        return nearest;
      }
      Outcome::Undecided(_) => {}
    }
  }
}

/// A decimal operand, `(-1)^neg * mag / 10^frac`.
#[derive(Clone, Copy)]
pub(super) struct Operand<'a> {
  pub(super) neg: bool,
  pub(super) mag: &'a [u64; 16],
  pub(super) frac: u32,
}

impl Operand<'_> {
  fn at<const M: usize>(&self, prec: usize) -> Approx<M> {
    Approx::from_decimal(self.mag, self.neg, self.frac, prec)
  }
}

/// Rounds `(-1)^neg * e^t`.
fn round_exp<const M: usize>(t: &Approx<M>, neg: bool, target: &Target) -> Outcome {
  if t.value.cmp_abs(&BigFloat::from_u64(712, t.value.prec)) == Ordering::Greater {
    // `e^712 > 10^309`, and `e^-712 < 10^-309` is less than half a unit of every type.
    return if t.value.neg {
      target.near(neg, &[0; 16], true)
    } else {
      Outcome::Overflow
    };
  }
  let one = target.one();
  if t.value.exp2 <= -(bit_len(&one) + 2) {
    // The power is less than half a unit from one. Below `2^-(64 * prec + 2)`, the sum of one and
    // the series is exactly one at every precision, so no other test ends a directed mode.
    return target.near(neg, &one, !t.value.neg);
  }
  bigfloat::exp(t).signed(neg).round(target)
}

/// `e^x`.
pub(super) struct Exp<'a> {
  pub(super) x: Operand<'a>,
}

impl Function for Exp<'_> {
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome {
    round_exp(&self.x.at::<M>(prec), false, target)
  }
}

/// `e^x - 1`.
pub(super) struct ExpM1<'a> {
  pub(super) x: Operand<'a>,
}

impl Function for ExpM1<'_> {
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome {
    let one = target.one();
    // Below `-(bits + 1) * ln(2)`, where `one` has `bits` bits, `e^x` is less than half a unit.
    let limit = if self.x.neg {
      ((bit_len(&one) + 1) * 6932 / 10_000 + 1).min(712)
    } else {
      712
    };
    let x = self.x.at::<M>(prec);
    if x
      .value
      .cmp_abs(&BigFloat::from_u64(limit.unsigned_abs(), prec))
      == Ordering::Greater
    {
      return if self.x.neg {
        target.near(true, &one, false)
      } else {
        Outcome::Overflow
      };
    }
    bigfloat::exp_m1(&x).round(target)
  }
}

/// The base of a logarithm.
#[derive(Clone, Copy)]
pub(super) enum Base {
  /// `e`.
  E,
  /// Two.
  Two,
  /// Ten.
  Ten,
}

/// The logarithm of a positive `x` to `base`.
pub(super) struct Log<'a> {
  pub(super) x: Operand<'a>,
  pub(super) base: Base,
}

impl Function for Log<'_> {
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome {
    let ln = bigfloat::ln::<M>(self.x.mag, self.x.frac, prec);
    let base = match self.base {
      Base::E => return ln.round(target),
      Base::Two => Approx::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, prec),
      Base::Ten => Approx::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, prec),
    };
    ln.div(&base).round(target)
  }
}

/// The exponent of a power.
#[derive(Clone, Copy)]
pub(super) enum Exponent<'a> {
  /// A decimal or an integer.
  Decimal(Operand<'a>),
  /// A float.
  Float(FloatParts),
}

/// `base^exponent` for a positive `base`, negated where `neg`.
pub(super) struct Power<'a> {
  pub(super) base: Operand<'a>,
  pub(super) exponent: Exponent<'a>,
  pub(super) neg: bool,
}

impl Function for Power<'_> {
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome {
    let ln = bigfloat::ln::<M>(self.base.mag, self.base.frac, prec);
    let exponent = match self.exponent {
      Exponent::Decimal(operand) => operand.at::<M>(prec),
      Exponent::Float(parts) => Approx::from_float_parts(parts, prec),
    };
    round_exp(&exponent.mul(&ln), self.neg, target)
  }
}

/// A ratio of the circle.
#[derive(Clone, Copy)]
pub(super) enum Ratio {
  /// The sine.
  Sin,
  /// The cosine.
  Cos,
  /// The tangent.
  Tan,
}

/// `ratio` at the angle `x`, whose type is that of the result.
pub(super) struct Trig<'a> {
  pub(super) x: Operand<'a>,
  pub(super) ratio: Ratio,
}

impl Function for Trig<'_> {
  fn at<const M: usize>(&self, prec: usize, target: &Target) -> Outcome {
    Angle::<M>::new(&self.x, prec, target).ratio(self.ratio, target)
  }
}

/// The angle `x`, as `|x| = quarter * pi / 2 + r`, and the ratios of `r`.
struct Angle<const M: usize> {
  neg: bool,
  quarter: u8,
  /// Whether `r^2 / 2`, which exceeds `1 - cos(r)`, is below a quarter of a unit.
  small: bool,
  sin: Approx<M>,
  cos: Approx<M>,
}

impl<const M: usize> Angle<M> {
  fn new(x: &Operand<'_>, prec: usize, target: &Target) -> Self {
    let integral = target.digits - target.frac;
    let (r, quarter) = bigfloat::reduce::<M>(x.mag, x.frac, integral, prec);
    let (sin, cos) = bigfloat::sin_cos(&r);
    Self {
      neg: x.neg,
      quarter,
      small: r.value.is_zero || 2 * r.value.exp2 < -bit_len(&target.one()),
      sin,
      cos,
    }
  }

  fn ratio(&self, ratio: Ratio, target: &Target) -> Outcome {
    match ratio {
      Ratio::Sin => self.sine(self.quarter, self.neg, target),
      // `cos(x) = sin(|x| + pi / 2)`.
      Ratio::Cos => self.sine(self.quarter + 1, false, target),
      Ratio::Tan if self.quarter & 1 == 0 => {
        round_tangent(&self.sin.signed(self.neg), &self.cos, target)
      }
      Ratio::Tan => round_tangent(&self.cos.signed(!self.neg), &self.sin, target),
    }
  }

  /// Rounds `sin(quarter * pi / 2 + r)`, negated where `neg`.
  fn sine(&self, quarter: u8, neg: bool, target: &Target) -> Outcome {
    let neg = neg != (quarter & 2 != 0);
    if quarter & 1 == 0 {
      self.sin.signed(neg).round(target)
    } else if self.small {
      target.near(neg, &target.one(), false)
    } else {
      self.cos.signed(neg).round(target)
    }
  }
}

/// Rounds the tangent `sin / cos`.
///
/// Near a pole, the error of the cosine can reach the cosine, and the quotient has no bound. Its
/// size is then at least the least sine over the greatest cosine that the bounds allow, which shows
/// an overflow of either sign, or leaves the rounding undecided.
pub(super) fn round_tangent<const M: usize>(
  sin: &Approx<M>,
  cos: &Approx<M>,
  target: &Target,
) -> Outcome {
  if cos.relative_err() <= -2 {
    return sin.div(cos).round(target);
  }
  let least_sin = sin.value.exp2 - 2;
  let greatest_cos = cos.value.exp2.max(cos.err) + 1;
  let range = i64::from(((target.digits - target.frac) * 3322).div_ceil(1000));
  if sin.relative_err() <= -2 && least_sin - greatest_cos >= range {
    Outcome::Overflow
  } else {
    Outcome::Undecided(None)
  }
}

/// The coefficients of the sine and of the cosine of `x`, or `None` where the type does not hold
/// one of them. One evaluation serves both, and only one that it leaves undecided is repeated.
pub(super) fn evaluate_sin_cos(
  x: Operand<'_>,
  target: &Target,
) -> Option<(Coefficient, Coefficient)> {
  let prec = prec_for_digits(target.digits);
  let (sin, cos) = if prec <= SMALL {
    first_sin_cos::<SMALL>(&x, prec, target)
  } else {
    first_sin_cos::<LARGE>(&x, prec, target)
  };
  let sine = Trig {
    x,
    ratio: Ratio::Sin,
  };
  let cosine = Trig {
    x,
    ratio: Ratio::Cos,
  };
  Some((
    settle(sin, &sine, prec, target)?,
    settle(cos, &cosine, prec, target)?,
  ))
}

/// The first evaluation of a sine and a cosine, in a frame of its own as [`first`] has.
#[inline(never)]
fn first_sin_cos<const M: usize>(
  x: &Operand<'_>,
  prec: usize,
  target: &Target,
) -> (Outcome, Outcome) {
  let angle = Angle::<M>::new(x, prec, target);
  (
    angle.ratio(Ratio::Sin, target),
    angle.ratio(Ratio::Cos, target),
  )
}
