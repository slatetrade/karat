//! The series of the exponential, of the logarithm and of the sine and the cosine, for every
//! precision.
//!
//! The bounds count in `u = 2^(-64 * prec)`, as those of the operations do.

use super::{BigFloat, consts};

/// `e^r - 1` for `|r| < 1/2`, without cancellation near zero, within `2^10 u` relative to it.
///
/// The series has at most 400 terms of one addition each. Each of the at most 5 doublings, from
/// `e^a - 1` to `(e^a - 1) * (e^a + 1)`, adds `2.5 u`, and together they multiply the error of the
/// series by at most 1.29.
pub(crate) const fn exp_m1_series<const M: usize, const FULL: bool>(
  r: &BigFloat<M, FULL>,
) -> BigFloat<M, FULL> {
  let prec = r.prec();
  if r.is_zero {
    return *r;
  }
  let s = if r.exp2 > -6 { (r.exp2 + 6) as u32 } else { 0 };
  let rp = r.shl_exp(-(s as i64));
  let mut term = rp;
  let mut total = rp;
  let mut k = 2u64;
  let limit = -((64 * prec) as i64) - 8;
  while !term.is_zero && term.exp2.saturating_sub(total.exp2) >= limit {
    term = term.mul(&rp).div_u64(k);
    total = total.add(&term);
    k += 1;
  }
  let two = BigFloat::from_u64(2, prec);
  let mut i = 0;
  while i < s {
    total = total.mul(&two.add(&total));
    i += 1;
  }
  total
}

/// `e^x` for `|x| < 2^19`, as `2^k * e^r` with `r = x - k * ln(2)`.
///
/// `k * ln(2)` errs by at most `3 u (|x| + 1)`, and the subtraction, the series and the last sum by
/// about `400 u` together, relative to the power.
pub(crate) const fn exp<const M: usize, const FULL: bool>(
  x: &BigFloat<M, FULL>,
) -> BigFloat<M, FULL> {
  let prec = x.prec();
  let ln2 = BigFloat::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, prec);
  let q = x.div(&ln2);
  let k: i64 = if q.is_zero || q.exp2 <= -1 {
    0
  } else {
    debug_assert!(q.exp2 <= 20);
    let shift = (63 - q.exp2) as u32;
    let val_2x = q.mant[prec - 1] >> shift;
    let k_abs = ((val_2x + 1) >> 1) as i64;
    if q.neg { -k_abs } else { k_abs }
  };
  let r = if k == 0 {
    *x
  } else {
    let mut k_ln2 = ln2.mul_u64(k.unsigned_abs());
    if k < 0 {
      k_ln2 = k_ln2.negated();
    }
    x.sub(&k_ln2)
  };
  let em1 = exp_m1_series(&r);
  BigFloat::from_u64(1, prec).add(&em1).shl_exp(k)
}

/// `2 * atanh(t)` for `|t| < 1/60`, within `1.01 d + 700 u` relative to it, where `d` is the
/// relative error of `t`.
///
/// Each term is below 1/3600 of the one before, so the series has at most 440 of them, of one
/// addition each.
pub(crate) const fn two_atanh<const M: usize, const FULL: bool>(
  t: &BigFloat<M, FULL>,
) -> BigFloat<M, FULL> {
  let limit = -((64 * t.prec()) as i64) - 8;
  let t2 = t.mul(t);
  let mut term = *t;
  let mut total = *t;
  let mut denom = 3u64;
  while !term.is_zero && term.exp2.saturating_sub(total.exp2) >= limit {
    term = term.mul(&t2);
    total = total.add(&term.div_u64(denom));
    denom += 2;
  }
  total.shl_exp(1)
}

/// `ln(x)` for a positive `x`, as `k * ln(2)` and 16 times the logarithm of the sixteenth root of
/// the rest, which is from `sqrt(2) / 2` to `sqrt(2)`.
///
/// `k * ln(2)` errs by `3 u` relative and the sum by at most as much again, and the series, of a
/// root whose distance to one errs by `4 u`, by about `300 u`. All of it is absolute: next to one,
/// where the logarithm is small, [`two_atanh`] of `(x - 1) / (x + 1)` is the accurate way.
pub(crate) const fn ln<const M: usize, const FULL: bool>(
  x: &BigFloat<M, FULL>,
) -> BigFloat<M, FULL> {
  let prec = x.prec();
  let mut m = *x;
  let mut k = m.exp2;
  m.exp2 = 0;
  if m.mant[prec - 1] < consts::SQRT_2_OVER_2_TOP {
    m = m.shl_exp(1);
    k -= 1;
  }
  let mut i = 0;
  while i < 4 {
    m = m.sqrt();
    i += 1;
  }
  let one = BigFloat::from_u64(1, prec);
  let t = m.sub(&one).div(&m.add(&one));
  let mut value = two_atanh(&t).shl_exp(4);
  if k != 0 {
    let ln2 = BigFloat::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, prec);
    let mut k_ln2 = ln2.mul_u64(k.unsigned_abs());
    if k < 0 {
      k_ln2 = k_ln2.negated();
    }
    value = value.add(&k_ln2);
  }
  value
}

/// `(sin(r), cos(r))` for `|r| < 1`, each within `2^10 u` relative to it.
///
/// A series has at most 230 terms of one addition each. Each of the at most 4 doublings turns the
/// relative errors `a` of the sine and `b` of the cosine into `a + b + u` and at most
/// `0.83 a + 3 u`.
pub(crate) const fn sin_cos<const M: usize, const FULL: bool>(
  r: &BigFloat<M, FULL>,
) -> (BigFloat<M, FULL>, BigFloat<M, FULL>) {
  let prec = r.prec();
  let s_halves = if !r.is_zero && r.exp2 > -4 {
    (r.exp2 + 4) as u32
  } else {
    0
  };
  let rp = r.shl_exp(-(s_halves as i64));
  let rp2 = rp.mul(&rp);
  let limit = -((64 * prec) as i64) - 8;
  let mut s_term = rp;
  let mut sin_v = rp;
  let mut k = 1u64;
  while !s_term.is_zero && s_term.exp2.saturating_sub(sin_v.exp2) >= limit {
    s_term = s_term.mul(&rp2).div_u64((2 * k) * (2 * k + 1)).negated();
    sin_v = sin_v.add(&s_term);
    k += 1;
  }
  let one = BigFloat::from_u64(1, prec);
  let mut c_term = one;
  let mut cos_v = one;
  let mut k = 1u64;
  while !c_term.is_zero && c_term.exp2.saturating_sub(cos_v.exp2) >= limit {
    c_term = c_term.mul(&rp2).div_u64((2 * k - 1) * (2 * k)).negated();
    cos_v = cos_v.add(&c_term);
    k += 1;
  }
  let mut i = 0;
  while i < s_halves {
    let new_sin = sin_v.mul(&cos_v).shl_exp(1);
    let new_cos = one.sub(&sin_v.mul(&sin_v).shl_exp(1));
    sin_v = new_sin;
    cos_v = new_cos;
    i += 1;
  }
  (sin_v, cos_v)
}
