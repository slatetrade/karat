//! The first evaluations: fixed point in one, two or three limbs, with two small tables and a short
//! series for each kernel. Beyond three limbs, a kernel is the series of every precision.
//!
//! A *fraction* is `N` limbs for a number from 0 up to 1, least significant limb first. The errors
//! count in units of its last place.

use core::cmp::Ordering;

use super::{Approx, BigFloat, one, table::Tables};
use crate::{
  int::unsigned::b64,
  maths::{consts, larger, series},
};

/// The product of the top `limbs` limbs of two fractions, in as many limbs, over zeros. It leaves
/// out the partial products below the column under the result, so it is never above the product,
/// and less than `limbs + 2^-60` units below it.
const fn high_product<const N: usize>(a: &[u64; N], b: &[u64; N], limbs: usize) -> [u64; N] {
  let first = N - limbs;
  let (mut under, mut high) = (0, [0; N]);
  let mut i = first;
  while i < N {
    // The first product of a row ends in the column under the result, which only carries.
    let (sum, mut carry) = b64::carrying_mul_add(a[i], b[N - 1 - i + first], under, 0);
    under = sum;
    let mut j = N - i + first;
    while j < N {
      let column = i + j - N;
      (high[column], carry) = b64::carrying_mul_add(a[i], b[j], high[column], carry);
      j += 1;
    }
    high[i] = carry;
    i += 1;
  }
  high
}

/// `value * factor`, modulo one, and the limb above it.
const fn times<const N: usize>(value: &[u64; N], factor: u64) -> ([u64; N], u64) {
  let (mut product, mut above) = ([0; N], 0);
  let mut i = 0;
  while i < N {
    (product[i], above) = b64::carrying_mul_add(value[i], factor, above, 0);
    i += 1;
  }
  (product, above)
}

/// The sum of two fractions, which is one.
const fn sum<const N: usize>(a: &[u64; N], b: &[u64; N]) -> [u64; N] {
  let (sum, carry) = b64::overflowing_add(a, b);
  debug_assert!(!carry, "a sum of fractions reached one");
  sum
}

/// `value * multiplier / 2^shift`, rounded down, modulo one, for a shift from 1 to 63.
const fn scaled<const N: usize>(value: &[u64; N], multiplier: u64, shift: u32) -> [u64; N] {
  let (product, above) = times(value, multiplier);
  let mut result = b64::shift_right(&product, shift);
  result[N - 1] |= above << (64 - shift);
  result
}

/// The difference of two fractions, which is one.
const fn difference<const N: usize>(a: &[u64; N], b: &[u64; N]) -> [u64; N] {
  let (difference, borrow) = b64::overflowing_sub(a, b);
  debug_assert!(!borrow, "a difference of fractions is below zero");
  difference
}

/// The distance of two fractions, and whether the first is the smaller one.
const fn distance<const N: usize>(a: &[u64; N], b: &[u64; N]) -> ([u64; N], bool) {
  let (above, is_below) = b64::overflowing_sub(a, b);
  if is_below {
    (difference(b, a), true)
  } else {
    (above, false)
  }
}

/// A power series in a fraction, whose coefficients are entries of a table, `step` apart.
///
/// The terms of a high degree are small, so Horner's rule starts in one limb, and goes on in two
/// and in three where the argument has them.
struct Series {
  step: usize,
  /// The last index, for an argument of one, two and three limbs.
  last: [usize; 3],
  /// For each of these, the lowest index in one limb, in two and in three.
  lowest: [[usize; 3]; 3],
}

impl Series {
  /// `c_i + c_(i + step) x + c_(i + 2 step) x^2 + …` from the lowest index `i` up to the last, or
  /// with alternating signs.
  const fn at<const N: usize>(
    &self,
    x: &[u64; N],
    table: &[[u64; N]; 20],
    alternate: bool,
  ) -> [u64; N] {
    let mut k = self.last[N - 1];
    let mut sum = [0; N];
    sum[N - 1] = table[k][N - 1];
    let mut limbs = 1;
    while limbs <= N {
      while k > self.lowest[N - 1][limbs - 1] {
        k -= self.step;
        let product = high_product(x, &sum, limbs);
        // The coefficient in as many limbs.
        let mut coefficient = [0; N];
        let mut i = N - limbs;
        while i < N {
          coefficient[i] = table[k][i];
          i += 1;
        }
        let (next, carry) = if alternate {
          b64::overflowing_sub(&coefficient, &product)
        } else {
          b64::overflowing_add(&coefficient, &product)
        };
        debug_assert!(!carry, "a sum of the series left the fractions");
        sum = next;
      }
      limbs += 1;
    }
    sum
  }
}

/// `1/2! + x/3! + x^2/4! + …` for `x < 2^-10`.
const EXP: Series = Series {
  step: 1,
  last: [6, 11, 15],
  lowest: [[2, 2, 2], [7, 2, 2], [13, 7, 2]],
};

/// `1/2 - x/3 + x^2/4 - …` for `x < 2^-10`, or the same terms with one sign.
const LN: Series = Series {
  step: 1,
  last: [7, 13, 19],
  lowest: [[2, 2, 2], [7, 2, 2], [13, 7, 2]],
};

/// `1/3! - x/5! + x^2/7! - …` for `x < 2^-14`.
const SIN: Series = Series {
  step: 2,
  last: [7, 13, 19],
  lowest: [[3, 3, 3], [9, 3, 3], [19, 9, 3]],
};

/// `1/2! - x/4! + x^2/6! - …` for `x < 2^-14`.
const COS: Series = Series {
  step: 2,
  last: [6, 12, 18],
  lowest: [[2, 2, 2], [10, 2, 2], [18, 10, 2]],
};

/// `1/3 - x/5 + x^2/7 - …` for `x < 2^-21`.
const ATAN: Series = Series {
  step: 2,
  last: [5, 11, 17],
  lowest: [[3, 3, 3], [7, 3, 3], [13, 7, 3]],
};

/// `2^62 / ln(2)`, rounded down.
const INVERSE_LN_2: u64 = 0x5c55_1d94_ae0b_f85d;

/// `e^r` with two integer bits, for a fraction `r < ln(2) + 2^-39`: the product of `e^(i/32)`,
/// `e^(j/1024)` and `e^v`, for the top five bits `i` of `r`, the next five `j`, and the rest `v`.
///
/// It is within 4.04, 6.56 and 9.33 units of the last place, for one, two and three limbs.
const fn exp_fraction<const N: usize>(r: &[u64; N]) -> [u64; N] {
  let high = r[N - 1];
  let (i, j) = ((high >> 59) as usize, (high >> 54 & 31) as usize);
  let mut v = *r;
  v[N - 1] = high & (u64::MAX >> 10);
  let series = EXP.at(&v, Tables::<N>::INVERSE_FACTORIALS, false);
  let less_one = sum(&v, &high_product(&v, &high_product(&v, &series, N), N));
  let step = &Tables::<N>::EXP_32[i];
  let steps = sum(step, &high_product(step, &Tables::<N>::EXP_1024[j], N));
  sum(&steps, &high_product(&steps, &less_one, N))
}

/// `(1 + g) * multiplier / 2^shift - 1` for a fraction `g`, where that is a fraction, for a
/// multiplier up to `2^shift` and a shift up to 20.
const fn scaled_less_one<const N: usize>(g: &[u64; N], multiplier: u64, shift: u32) -> [u64; N] {
  let mut result = scaled(g, multiplier, shift);
  // Modulo one: a multiplier of `2^shift` adds nothing.
  result[N - 1] = result[N - 1].wrapping_add(multiplier << (64 - shift));
  result
}

/// `value * (1 - part)`, for two fractions.
const fn lessened<const N: usize>(value: &[u64; N], part: &[u64; N]) -> [u64; N] {
  let (rest, _) = b64::overflowing_sub(value, &high_product(value, part, N));
  rest
}

/// `1 - atan(v) / v`, for a fraction `v` below `2^-10.5`.
const fn atan_part<const N: usize>(v: &[u64; N]) -> [u64; N] {
  let square = high_product(v, v, N);
  let series = ATAN.at(&square, Tables::<N>::INVERSES, true);
  high_product(&square, &series, N)
}

/// The top three limbs of a positive number.
const fn top_limbs<const N: usize>(x: &BigFloat<N>) -> Approx<3> {
  Approx::exact(BigFloat::<3>::from_const(&x.mant, x.exp2, 3))
}

impl<const N: usize> Approx<N> {
  /// `e^self`, for a number below `2^15` in magnitude that is not zero.
  ///
  /// It is `2^k * e^r` with `self = k * ln(2) + r`. Bound: that of `e^r`, and twice the error of
  /// `r`: up to four units of the last place of the scaled argument, from the two cuts and from `k`
  /// times that of `ln(2)`, or the error of `self`.
  pub(in crate::float) const fn exp(&self) -> Self {
    let t = &self.value;
    debug_assert!(!t.is_zero && t.exp2 <= 15);
    let width = 64 * N as i64;
    if N > 3 {
      // Relative to the power, `3 u (|t| + 1)` from the multiple of `ln(2)` and `250 u` from the
      // series in ten limbs, and twice the error of `t`.
      let value = series::exp(t);
      let kernel = larger(t.exp2 + 2, 8) + 1 - width;
      let err = value.exp2 + larger(kernel, self.err + 1) + 1;
      return Self { value, err };
    }
    // `|t| / 2^scale`, rounded down.
    let scale = if t.exp2 > 0 { t.exp2 as u32 } else { 0 };
    let fraction = b64::shift_right(&t.mant, (scale as i64 - t.exp2) as u32);
    // The multiple of `ln(2)` from the top limb, which makes it too small by less than `2^-44`. So
    // the multiple below a positive number leaves `r < ln(2) + 2^-39`, and so does the one above a
    // negative one, whose estimate is raised by `2^-40` so that `r` is never negative.
    let estimate = fraction[N - 1] as u128 * INVERSE_LN_2 as u128;
    let point = 126 - scale;
    let multiple = if t.neg {
      ((estimate + (1 << (86 - scale))) >> point) as u64 + 1
    } else {
      (estimate >> point) as u64
    };
    let ln_2 = BigFloat::<N>::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, N).mant;
    let (product, above) = times(&ln_2, multiple);
    // `multiple * ln(2) / 2^scale`, modulo one, as the difference is taken.
    let mut product = b64::shift_right(&product, scale);
    if scale > 0 {
      product[N - 1] |= above << (64 - scale);
    }
    let (rest, _) = if t.neg {
      b64::overflowing_sub(&product, &fraction)
    } else {
      b64::overflowing_sub(&fraction, &product)
    };
    let power = exp_fraction(&b64::shift_left(&rest, scale));
    let k = if t.neg {
      -(multiple as i64)
    } else {
      multiple as i64
    };
    // Two integer bits: the last place is `2^(2 - width)`.
    let places = if N == 3 { 4 } else { 3 };
    let kernel = places + 2 - width;
    let reduction = larger(scale as i64 + 2 - width, self.err) + 3;
    Self {
      value: BigFloat::from_limbs_slice(&power, false, N, k + 2 - width),
      err: k + larger(kernel, reduction) + 1,
    }
  }

  /// `e^self - 1`, for a number below `2^15` in magnitude that is not zero, without cancellation
  /// near zero.
  ///
  /// Bound there: that of `next_to_zero`, and in ten limbs `2^10 u` and twice the relative error of
  /// `self`.
  pub(in crate::float) const fn exp_m1(&self) -> Self {
    let t = &self.value;
    debug_assert!(!t.is_zero && t.exp2 <= 15);
    let width = 64 * N as i64;
    if N > 3 {
      if t.exp2 >= 0 {
        return self.exp().sub(&one());
      }
      let value = series::exp_m1_series(t);
      let err = value.exp2 + larger(10 - width, self.err - t.exp2 + 2) + 1;
      return Self { value, err };
    }
    if t.exp2 > -10 {
      return self.exp().sub(&one());
    }
    self.next_to_zero(&EXP, Tables::<N>::INVERSE_FACTORIALS, t.neg)
  }

  /// `self + self * (|self| * s)` for the sum `s` of a series at a magnitude below `2^-10`, or
  /// `self - self * (|self| * s)` where its signs alternate.
  ///
  /// Bound relative to the result, for both series: 6.1, 79 and 1177 units of the last place, for
  /// one, two and three limbs, and twice the relative error of `self`.
  const fn next_to_zero(&self, series: &Series, table: &[[u64; N]; 20], alternate: bool) -> Self {
    let x = &self.value;
    let width = 64 * N as i64;
    let fraction = b64::shift_right(&x.mant, -x.exp2 as u32);
    let sum = series.at(&fraction, table, alternate);
    let part = high_product(&x.mant, &high_product(&fraction, &sum, N), N);
    let value = if alternate {
      let (mant, _) = b64::overflowing_sub(&x.mant, &part);
      BigFloat::from_limbs_slice(&mant, x.neg, N, x.exp2 - width)
    } else {
      let (mant, carry) = b64::overflowing_add(&x.mant, &part);
      if carry {
        let mut mant = b64::shift_right(&mant, 1);
        mant[N - 1] |= 1 << 63;
        BigFloat::from_limbs_slice(&mant, x.neg, N, x.exp2 + 1 - width)
      } else {
        BigFloat::from_limbs_slice(&mant, x.neg, N, x.exp2 - width)
      }
    };
    let places = if N == 1 { 3 } else { 11 };
    let kernel = value.exp2 - width + places;
    Self {
      value,
      err: larger(kernel, self.err + 1) + 1,
    }
  }

  /// `ln(self)`, for a positive number.
  ///
  /// It is `e * ln(2) + ln(1 + g)` for `self = 2^e * (1 + g)`. A multiplier `c` from the top five
  /// bits of `g` brings `1 + g` below `1 + 1/32`, and `d` from the next five below `1 + 2^-10`, so
  /// that `ln(1 + g) = ln(2^10 / c) + ln(2^20 / d) + ln(1 + z)` is two table entries and a series.
  /// Next to one, where the logarithm is small, it is that of one and the exact difference.
  ///
  /// Bound: 8 units of the last place and one for each `ln(2)`, or one of the result, and twice the
  /// relative error of `self`. In ten limbs, `2^13 u` or `4 |e| u`, and the same.
  pub(in crate::float) const fn ln(&self) -> Self {
    let x = &self.value;
    debug_assert!(!x.is_zero && !x.neg);
    let width = 64 * N as i64;
    if x.exp2 == 0 || x.exp2 == 1 {
      let value = x.sub(&one::<N>().value);
      if value.is_zero {
        let err = self.err + 1;
        return Self { value, err };
      }
      let near = if N > 3 { -6 } else { -10 };
      if value.exp2 <= near {
        let err = self.err;
        return Self { value, err }.ln_1p();
      }
    }
    if N > 3 {
      let bits = 64 - (x.exp2.unsigned_abs() + 1).leading_zeros() as i64;
      let kernel = larger(bits + 2, 13) - width;
      return Self {
        value: series::ln(x),
        err: larger(kernel, self.relative_err() + 1) + 1,
      };
    }
    let g = b64::shift_left(&x.mant, 1);
    let i = g[N - 1] >> 59;
    let z = scaled_less_one(&g, (1u64 << 15).div_ceil(32 + i), 10);
    let j = z[N - 1] >> 54;
    debug_assert!(j < 32, "the first step leaves too much");
    let z = scaled_less_one(&z, (1u64 << 30).div_ceil(1024 + j), 20);
    debug_assert!(z[N - 1] >> 54 == 0, "the second step leaves too much");
    let series = high_product(&z, &LN.at(&z, Tables::<N>::INVERSES, true), N);
    let steps = sum(
      &Tables::<N>::LN_32[i as usize],
      &Tables::<N>::LN_1024[j as usize],
    );
    let (part, _) = b64::overflowing_sub(&sum(&steps, &z), &high_product(&z, &series, N));
    // `e * ln(2)` and that, with a limb above them. Next to one below it, where the two nearly
    // cancel, this is not reached.
    let e = x.exp2 - 1;
    let ln_2 = BigFloat::<N>::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, N).mant;
    let (product, above) = times(&ln_2, e.unsigned_abs());
    let mut wide = [[0; N]; 2];
    if e < 0 {
      let (difference, borrow) = b64::overflowing_sub(&product, &part);
      wide[0] = difference;
      wide[1][0] = above - borrow as u64;
    } else {
      let (total, carry) = b64::overflowing_add(&product, &part);
      wide[0] = total;
      wide[1][0] = above + carry as u64;
    }
    let value = BigFloat::from_limbs_slice(wide.as_flattened(), e < 0, N, -width);
    let units = 64 - (e.unsigned_abs() + 7).leading_zeros() as i64;
    Self {
      value,
      err: larger(larger(units, value.exp2) - width, self.relative_err() + 1) + 1,
    }
  }

  /// `ln(1 + self)`, for a number above -1 that is not zero, without cancellation near zero.
  ///
  /// Bound there: that of `next_to_zero`, and in ten limbs `2^10 u` and twice the relative error of
  /// `self`.
  pub(in crate::float) const fn ln_1p(&self) -> Self {
    let x = &self.value;
    debug_assert!(!x.is_zero && (!x.neg || x.exp2 <= 0));
    if N > 3 && x.exp2 <= -6 {
      // `2 atanh(x / (x + 2))`
      let two = one::<N>().value.shl_exp(1);
      let value = series::two_atanh(&x.div(&x.add(&two)));
      let kernel = 10 - 64 * N as i64;
      let err = value.exp2 + larger(kernel, self.relative_err() + 1) + 1;
      return Self { value, err };
    }
    if N <= 3 && x.exp2 <= -10 {
      return self.next_to_zero(&LN, Tables::<N>::INVERSES, !x.neg);
    }
    one().add(self).ln()
  }

  /// `(sin(self), cos(self))`, for a number up to `π/4` in magnitude that is not zero.
  ///
  /// The two of `i/64`, the multiple next to the magnitude, are in the tables. Those of the
  /// difference `v` are `v (1 - a)` and `1 - b`, for a short series each.
  ///
  /// Bound: 6.6, 15.1 and 25.7 units of the last place for one, two and three limbs, or the error
  /// of `self`. The sine of a number below 1/128 has 6.4, 1035 and 1560 units of its own last
  /// place. In ten limbs, `2^10 u` relative to each, or the error of `self`.
  pub(in crate::float) const fn sin_cos(&self) -> (Self, Self) {
    let r = &self.value;
    debug_assert!(!r.is_zero && r.exp2 <= 0);
    let width = 64 * N as i64;
    if N > 3 {
      let (sin, cos) = series::sin_cos(r);
      let sin_err = larger(sin.exp2 + 10 - width, self.err) + 1;
      let cos_err = larger(10 - width, self.err) + 1;
      return (
        Self {
          value: sin,
          err: sin_err,
        },
        Self {
          value: cos,
          err: cos_err,
        },
      );
    }
    let fraction = b64::shift_right(&r.mant, -r.exp2 as u32);
    let i = (fraction[N - 1] + (1 << 57)) >> 58;
    let mut step = [0; N];
    step[N - 1] = i << 58;
    let (above, is_below) = b64::overflowing_sub(&fraction, &step);
    let v = if is_below {
      b64::overflowing_sub(&step, &fraction).0
    } else {
      above
    };
    let square = high_product(&v, &v, N);
    let factorials = Tables::<N>::INVERSE_FACTORIALS;
    let a = high_product(&square, &SIN.at(&square, factorials, true), N);
    let b = high_product(&square, &COS.at(&square, factorials, true), N);
    let kernel = N as i64 + 2 - width;
    if i == 0 {
      let mant = lessened(&r.mant, &a);
      let sin = BigFloat::from_limbs_slice(&mant, r.neg, N, r.exp2 - width);
      let (rest, is_less) = b64::overflowing_sub(&[0; N], &b);
      let cos = if is_less {
        BigFloat::from_limbs_slice(&rest, false, N, -width)
      } else {
        one().value
      };
      let places = if N == 1 { 3 } else { 11 };
      let sin_err = larger(sin.exp2 - width + places, self.err) + 1;
      // The cosine moves by at most 1/64 of what the number does.
      let cos_err = larger(kernel, self.err - 6) + 1;
      return (
        Self {
          value: sin,
          err: sin_err,
        },
        Self {
          value: cos,
          err: cos_err,
        },
      );
    }
    let sin_v = lessened(&v, &a);
    let sin_i = &Tables::<N>::SIN_64[i as usize];
    let cos_i = &Tables::<N>::COS_64[i as usize];
    let (sin, cos) = (lessened(sin_i, &b), lessened(cos_i, &b));
    let to_sin = high_product(cos_i, &sin_v, N);
    let to_cos = high_product(sin_i, &sin_v, N);
    let (sin, cos) = if is_below {
      (difference(&sin, &to_sin), sum(&cos, &to_cos))
    } else {
      (sum(&sin, &to_sin), difference(&cos, &to_cos))
    };
    let err = larger(kernel, self.err) + 1;
    (
      Self {
        value: BigFloat::from_limbs_slice(&sin, r.neg, N, -width),
        err,
      },
      Self {
        value: BigFloat::from_limbs_slice(&cos, false, N, -width),
        err,
      },
    )
  }

  /// `atan(self / divisor)`, for two positive numbers, of which the divisor is not the smaller one.
  ///
  /// With the multiple `i/32` next to the quotient, `atan(n/d) = atan(i/32) + atan(n'/d')` for
  /// `n' = n - d i/32` and `d' = d + n i/32`, and once more with `j/1024`. Those two are in the
  /// tables, and the last quotient is below `2^-10.5` and has a short series.
  ///
  /// Bound: 21.3, 22.3 and 23.3 units of the last place for one, two and three limbs, or 6.8, 13.3
  /// and 19.6 of its own last place for a quotient below `2^-12`, and twice the relative errors of
  /// the operands.
  pub(in crate::float) const fn atan(&self, divisor: &Self) -> Self {
    let (n, d) = (&self.value, &divisor.value);
    debug_assert!(!n.is_zero && !matches!(n.cmp_abs(d), Ordering::Greater));
    if N > 3 {
      return self.atan_again(divisor);
    }
    let width = 64 * N as i64;
    let inexact = larger(self.relative_err(), divisor.relative_err()) + 1;
    let apart = d.exp2 - n.exp2;
    if apart >= 13 {
      let quotient = n.div(d);
      let v = b64::shift_right(&quotient.mant, -quotient.exp2 as u32);
      let mant = lessened(&quotient.mant, &atan_part(&v));
      let value = BigFloat::from_limbs_slice(&mant, false, N, quotient.exp2 - width);
      let places = if N == 1 { 3 } else { 11 };
      let err = value.exp2 + larger(places - width, inexact) + 1;
      return Self { value, err };
    }
    // Both on one scale, on which the divisor is from 1/4 up to 1/2.
    let d = b64::shift_right(&d.mant, 1);
    let n = b64::shift_right(&n.mant, 1 + apart as u32);
    let (high_n, high_d) = (n[N - 1] >> 32, d[N - 1] >> 32);
    let i = (64 * high_n + high_d) / (2 * high_d);
    let (n, d, is_below_i) = {
      let (rest, is_below) = distance(&n, &scaled(&d, i, 5));
      (rest, sum(&d, &scaled(&n, i, 5)), is_below)
    };
    let (high_n, high_d) = (n[N - 1] >> 32, d[N - 1] >> 32);
    let j = (2048 * high_n + high_d) / (2 * high_d);
    let (n, d, is_below_j) = {
      let (rest, is_below) = distance(&n, &scaled(&d, j, 10));
      (rest, sum(&d, &scaled(&n, j, 10)), is_below)
    };
    let last = if b64::is_zero(&n) {
      n
    } else {
      let n = BigFloat::from_limbs_slice(&n, false, N, 0);
      let quotient = n.div(&BigFloat::from_limbs_slice(&d, false, N, 0));
      let v = b64::shift_right(&quotient.mant, -quotient.exp2 as u32);
      lessened(&v, &atan_part(&v))
    };
    let step = &Tables::<N>::ATAN_1024[j as usize];
    let rest = if is_below_j {
      difference(step, &last)
    } else {
      sum(step, &last)
    };
    let step = &Tables::<N>::ATAN_32[i as usize];
    let angle = if is_below_i {
      difference(step, &rest)
    } else {
      sum(step, &rest)
    };
    let value = BigFloat::from_limbs_slice(&angle, false, N, -width);
    Self {
      value,
      err: larger(5 - width, value.exp2 + inexact) + 1,
    }
  }

  /// As [`atan`](Self::atan), in more than three limbs.
  ///
  /// With `y`, the angle in three limbs, `atan(n/d) = y + atan(z)` for
  /// `z = (n cos(y) - d sin(y)) / (d cos(y) + n sin(y))`, whatever `y` is. `z` is below `2^-150`,
  /// and three terms of its series leave out less than `2^-1050`.
  const fn atan_again(&self, divisor: &Self) -> Self {
    let first = top_limbs(&self.value).atan(&top_limbs(&divisor.value));
    let exp2 = first.value.exp2 - 192;
    let y = Self::exact(BigFloat::from_limbs_slice(
      &first.value.mant,
      false,
      N,
      exp2,
    ));
    let (sin, cos) = y.sin_cos();
    let across = self.mul(&cos).sub(&divisor.mul(&sin));
    if across.value.is_zero {
      // The quotient is `y` itself, and so small that its angle is no other number of `N` limbs.
      let err = across.err - divisor.value.exp2 + 2;
      return y.add(&Self {
        value: across.value,
        err,
      });
    }
    let z = across.div(&divisor.mul(&cos).add(&self.mul(&sin)));
    let square = z.value.mul(&z.value);
    let cube = z.value.mul(&square);
    let fifth = cube.mul(&square).div_u64(5);
    let rest = z.value.sub(&cube.div_u64(3)).add(&fifth);
    y.add(&Self {
      value: rest,
      err: z.err + 1,
    })
  }
}
