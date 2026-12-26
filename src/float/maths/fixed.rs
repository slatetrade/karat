//! The first evaluations: fixed point in one, two or three limbs, with two small tables and a short
//! series for each kernel. Beyond three limbs, a kernel is the series of every precision.
//!
//! A *fraction* is `N` limbs for a number from 0 up to 1, least significant limb first. The errors
//! count in units of its last place.

use super::{Approx, BigFloat, one, table::Tables};
use crate::{
  int::unsigned::b64,
  maths::{consts, larger, series},
};

/// The product of the top `limbs` limbs of two fractions, in as many limbs, over zeros. It leaves
/// out the partial products below the column under the result, so it is never above the product, and
/// less than `limbs + 2^-60` units below it.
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

/// A power series in a fraction, whose coefficient `c_k` is entry `k` of a table.
///
/// The terms of a high degree are small, so Horner's rule starts in one limb, and goes on in two and
/// in three where the argument has them.
struct Series {
  /// The last index, for an argument of one, two and three limbs.
  last: [usize; 3],
  /// For each of these, the lowest index in one limb, in two and in three.
  lowest: [[usize; 3]; 3],
}

impl Series {
  /// `c_2 + c_3 x + c_4 x^2 + …` up to the last index, or with alternating signs.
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
        k -= 1;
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
  last: [6, 11, 15],
  lowest: [[2, 2, 2], [7, 2, 2], [13, 7, 2]],
};

/// `1/2 - x/3 + x^2/4 - …` for `x < 2^-10`, or the same terms with one sign.
const LN: Series = Series {
  last: [7, 13, 19],
  lowest: [[2, 2, 2], [7, 2, 2], [13, 7, 2]],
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
  let (product, above) = times(g, multiplier);
  let mut result = b64::shift_right(&product, shift);
  // Modulo one: a multiplier of `2^shift` adds nothing.
  let high = result[N - 1] | above << (64 - shift);
  result[N - 1] = high.wrapping_add(multiplier << (64 - shift));
  result
}

impl<const N: usize> Approx<N> {
  /// `e^self`, for a number below `2^15` in magnitude that is not zero.
  ///
  /// It is `2^k * e^r` with `self = k * ln(2) + r`. Bound: that of `e^r`, and twice the error of
  /// `r`: two units of the last place of the scaled argument, from its cut and from `k` times that
  /// of `ln(2)`, or the error of `self`.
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
}
