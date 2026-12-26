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
    let (mut product, mut above) = ([0; N], 0);
    let mut i = 0;
    while i < N {
      (product[i], above) = b64::carrying_mul_add(ln_2[i], multiple, above, 0);
      i += 1;
    }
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
  /// Bound there, relative to the result: 6.1, 75 and 1136 units of the last place for one, two and
  /// three limbs, `2^10 u` for more, and twice the relative error of `self`.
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
    // `t + t * (|t| * series)`, whose last factor has the sign of `t` in every other term.
    let fraction = b64::shift_right(&t.mant, -t.exp2 as u32);
    let series = EXP.at(&fraction, Tables::<N>::INVERSE_FACTORIALS, t.neg);
    let part = high_product(&t.mant, &high_product(&fraction, &series, N), N);
    let value = if t.neg {
      let (mant, _) = b64::overflowing_sub(&t.mant, &part);
      BigFloat::from_limbs_slice(&mant, true, N, t.exp2 - width)
    } else {
      let (mant, carry) = b64::overflowing_add(&t.mant, &part);
      if carry {
        let mut mant = b64::shift_right(&mant, 1);
        mant[N - 1] |= 1 << 63;
        BigFloat::from_limbs_slice(&mant, false, N, t.exp2 + 1 - width)
      } else {
        BigFloat::from_limbs_slice(&mant, false, N, t.exp2 - width)
      }
    };
    let places = if N == 1 { 3 } else { 11 };
    let kernel = value.exp2 - width + places;
    Self {
      value,
      err: larger(kernel, self.err + 1) + 1,
    }
  }
}
