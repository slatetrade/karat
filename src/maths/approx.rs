//! A value with a bound of its error, which the operations carry on.

use super::BigFloat;

/// The exponent of the error of an exact value: it stays below every other error, whatever the
/// operations add to it.
const EXACT: i64 = -(1 << 40);

/// The larger of two exponents: `Ord::max` is not `const`.
pub(crate) const fn larger(a: i64, b: i64) -> i64 {
  if a > b { a } else { b }
}

/// A value and a bound of its absolute error: the exact value is within `2^err` of `value`.
///
/// The exponent of a zero is 0, so a bound relative to it is that of a value below one: too large,
/// never too small.
#[derive(Clone, Copy)]
pub(crate) struct Approx<const M: usize, const FULL: bool> {
  pub(crate) value: BigFloat<M, FULL>,
  pub(crate) err: i64,
}

impl<const M: usize, const FULL: bool> Approx<M, FULL> {
  /// A value without an error.
  #[inline]
  pub(crate) const fn exact(value: BigFloat<M, FULL>) -> Self {
    Self { value, err: EXACT }
  }

  /// A constant of [`consts`](super::consts), within one unit in its last place.
  pub(crate) const fn from_const<const L: usize>(limbs: &[u64; L], exp2: i64, prec: usize) -> Self {
    let value = BigFloat::from_const(limbs, exp2, prec);
    Self {
      value,
      err: value.bound(0),
    }
  }

  /// `(-1)^neg * self`.
  #[inline]
  pub(crate) const fn signed(&self, neg: bool) -> Self {
    if neg {
      Self {
        value: self.value.negated(),
        err: self.err,
      }
    } else {
      *self
    }
  }

  /// `self * 2^k`.
  #[inline]
  pub(crate) const fn shl_exp(&self, k: i64) -> Self {
    Self {
      value: self.value.shl_exp(k),
      err: self.err + k,
    }
  }

  /// The exponent of a bound of the error relative to the value. A zero has none.
  #[inline]
  pub(crate) const fn relative_err(&self) -> i64 {
    if self.value.is_zero {
      i64::MAX
    } else {
      self.err - self.value.exp2 + 1
    }
  }

  /// `self + other`.
  ///
  /// Bound: the two errors, and `1.5 u` of the sum, which is below `2 u`: less than four times the
  /// largest of the three. A sum of zero is not rounded.
  pub(crate) const fn add(&self, other: &Self) -> Self {
    let value = self.value.add(&other.value);
    let rounding = if value.is_zero { EXACT } else { value.bound(1) };
    let err = larger(larger(self.err, other.err), rounding);
    Self {
      value,
      err: err + 2,
    }
  }

  /// `self - other`, with the bound of a sum.
  #[inline]
  pub(crate) const fn sub(&self, other: &Self) -> Self {
    self.add(&other.signed(true))
  }

  /// `self * other`, where the error of one operand is at most half of the power of two above it.
  ///
  /// Bound: each operand times the error of the other, and `u` of the product: three terms, and
  /// four times the largest pays for the product of the two errors too.
  pub(crate) const fn mul(&self, other: &Self) -> Self {
    debug_assert!(self.err < self.value.exp2 || other.err < other.value.exp2);
    let value = self.value.mul(&other.value);
    let err = larger(
      larger(self.value.exp2 + other.err, other.value.exp2 + self.err),
      value.bound(0),
    );
    Self {
      value,
      err: err + 2,
    }
  }

  /// `self * k`, for an integer that is not zero.
  ///
  /// Bound: `|k|` times the error, and `u` of the product.
  pub(crate) const fn mul_int(&self, k: i32) -> Self {
    let size = k.unsigned_abs();
    let bits = (u32::BITS - size.leading_zeros()) as i64;
    let value = self.value.mul_u64(size as u64);
    let err = larger(self.err + bits, value.bound(0)) + 1;
    Self { value, err }.signed(k < 0)
  }

  /// `self / d`, for an integer that is not zero.
  ///
  /// Bound: the error over `|d|`, and `1.01 u` of the quotient.
  pub(crate) const fn div_int(&self, d: i32) -> Self {
    let size = d.unsigned_abs();
    let bits = (u32::BITS - size.leading_zeros()) as i64;
    let value = self.value.div_u64(size as u64);
    let err = larger(self.err - bits + 1, value.bound(0)) + 1;
    Self { value, err }.signed(d < 0)
  }

  /// `self / divisor`, for a divisor whose relative error `d` is at most 1/4.
  ///
  /// Bound: the error of `self` over the divisor, and `d` times the quotient, both over `1 - d`,
  /// so 4/3 of their sum, and `u` of the quotient: less than four times the largest of the three.
  pub(crate) const fn div(&self, divisor: &Self) -> Self {
    debug_assert!(divisor.relative_err() <= -2);
    let value = self.value.div(&divisor.value);
    let err = larger(
      larger(
        self.err - divisor.value.exp2 + 1,
        value.exp2 + divisor.relative_err(),
      ),
      value.bound(0),
    );
    Self {
      value,
      err: err + 2,
    }
  }

  /// The square root of `self`, a positive number whose relative error `d` is at most 1/2.
  ///
  /// Bound: the root of `1 + d` is within `0.6 d` of one, and `2 u` of the root: less than four
  /// times the larger of `d / 2` and `u`, times the root.
  pub(crate) const fn sqrt(&self) -> Self {
    debug_assert!(self.relative_err() < 0);
    let value = self.value.sqrt();
    let err = larger(value.exp2 + self.relative_err() - 1, value.bound(0));
    Self {
      value,
      err: err + 2,
    }
  }
}
