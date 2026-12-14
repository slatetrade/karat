//! Stack-allocated high-precision binary floating-point kernel for `Decimal` maths.
//!
//! All values live in fixed `[u64; MAX_PREC]` buffers on the stack (at most 1280 bits of mantissa,
//! ~385 decimal digits) with zero heap allocation and zero external dependencies.

use core::cmp::Ordering;

use super::consts;
use crate::{
  int::{self, unsigned::b64},
  rounding::{self, RoundingMode},
};

/// Maximum precision in 64-bit limbs (20 limbs = 1280 bits ~= 385 decimal digits).
pub(super) const MAX_PREC: usize = 20;

/// Returns the working precision in 64-bit limbs for a target of `digits` decimal digits.
///
/// Always returns at least `4` limbs (256 bits) and at most [`MAX_PREC`] limbs (1280 bits),
/// keeping at least 55 decimal guard digits (~200 guard bits) beyond `digits`.
#[inline]
pub(super) const fn prec_for_digits(digits: u32) -> usize {
  let bits = digits.saturating_add(24).saturating_mul(3322) / 1000 + 128;
  let limbs = (bits as usize).div_ceil(64);
  if limbs < 4 {
    4
  } else if limbs > MAX_PREC {
    MAX_PREC
  } else {
    limbs
  }
}

/// Rounds a normalized mantissa `m[0..prec]` up by 1 ULP, renormalizing on carry-out.
#[inline]
fn round_up_mant(m: &mut [u64; MAX_PREC], prec: usize, exp2: &mut i64) {
  let mut carry = 1u128;
  for limb in m.iter_mut().take(prec) {
    let sum = u128::from(*limb) + carry;
    *limb = sum as u64;
    carry = sum >> 64;
    if carry == 0 {
      break;
    }
  }
  if carry != 0 {
    for i in 0..prec - 1 {
      m[i] = (m[i] >> 1) | ((m[i + 1] & 1) << 63);
    }
    m[prec - 1] = (m[prec - 1] >> 1) | (1u64 << 63);
    *exp2 = exp2.saturating_add(1);
  }
}

/// A normalized stack-allocated binary floating-point number with runtime precision `prec` limbs.
///
/// Represents `(-1)^neg * (sum_{i=0..prec} mant[i] * 2^(64*i)) * 2^(exp2 - 64*prec)`.
/// When `!is_zero`, `(mant[prec - 1] >> 63) == 1` and `mant[prec..] == 0`, so the significand as a
/// binary fraction lies in `[0.5, 1)` and the magnitude lies in `[2^(exp2 - 1), 2^exp2)`.
#[derive(Clone, Copy)]
pub(super) struct BigFloat {
  pub(super) neg: bool,
  pub(super) mant: [u64; MAX_PREC],
  pub(super) exp2: i64,
  pub(super) prec: usize,
  pub(super) is_zero: bool,
}

impl BigFloat {
  /// Returns zero at precision `prec`.
  #[inline]
  pub(super) const fn zero(prec: usize) -> Self {
    Self {
      neg: false,
      mant: [0; MAX_PREC],
      exp2: 0,
      prec,
      is_zero: true,
    }
  }

  /// Loads a positive precomputed 1280-bit constant truncated to `prec` limbs.
  #[inline]
  pub(super) fn from_const(mant20: &[u64; MAX_PREC], exp2: i64, prec: usize) -> Self {
    let off = MAX_PREC - prec;
    let mut mant = [0u64; MAX_PREC];
    mant[..prec].copy_from_slice(&mant20[off..MAX_PREC]);
    Self {
      neg: false,
      mant,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Converts an unsigned 64-bit integer to a `BigFloat`.
  #[inline]
  pub(super) fn from_u64(v: u64, prec: usize) -> Self {
    if v == 0 {
      return Self::zero(prec);
    }
    let lz = v.leading_zeros();
    let mut mant = [0u64; MAX_PREC];
    mant[prec - 1] = v << lz;
    Self {
      neg: false,
      mant,
      exp2: i64::from(64 - lz),
      prec,
      is_zero: false,
    }
  }

  /// Converts a little-endian unsigned limb slice multiplied by `2^base_exp2` into a normalized
  /// `BigFloat` with rounding to nearest.
  pub(super) fn from_limbs_slice(limbs: &[u64], neg: bool, prec: usize, base_exp2: i64) -> Self {
    let mut hi = limbs.len();
    while hi > 0 && limbs[hi - 1] == 0 {
      hi -= 1;
    }
    if hi == 0 {
      return Self::zero(prec);
    }
    let hi = hi - 1;
    let lz = limbs[hi].leading_zeros();
    let bit_len = ((hi + 1) as i64) * 64 - i64::from(lz);
    let mut exp2 = bit_len.saturating_add(base_exp2);
    let mut mant = [0u64; MAX_PREC];
    for (dst, slot) in mant.iter_mut().enumerate().take(prec) {
      let offset = prec - 1 - dst;
      if hi >= offset {
        let src = hi - offset;
        let hi_part = limbs[src] << lz;
        let lo_part = if lz > 0 && src > 0 {
          limbs[src - 1] >> (64 - lz)
        } else {
          0
        };
        *slot = hi_part | lo_part;
      }
    }
    if hi >= prec && ((limbs[hi - prec] >> (63 - lz)) & 1) != 0 {
      round_up_mant(&mut mant, prec, &mut exp2);
    }
    Self {
      neg,
      mant,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Converts a decimal value `(-1)^neg * mag / 10^frac` into a `BigFloat`.
  pub(super) fn from_decimal(mag: &[u64; 16], neg: bool, frac: u32, prec: usize) -> Self {
    if b64::is_zero(mag) {
      return Self::zero(prec);
    }
    let c = Self::from_limbs_slice(mag, neg, prec, 0);
    if frac == 0 {
      return c;
    }
    let p10: [u64; 16] = b64::pow10(frac);
    let d = Self::from_limbs_slice(&p10, false, prec, 0);
    c.div(&d)
  }

  /// Converts finite IEEE-754 parts into an exact `BigFloat`.
  pub(super) fn from_float_parts(parts: int::float::FloatParts, prec: usize) -> Self {
    if parts.significand == 0 {
      return Self::zero(prec);
    }
    let lz = parts.significand.leading_zeros();
    let mut mant = [0u64; MAX_PREC];
    mant[prec - 1] = parts.significand << lz;
    let exp2 = i64::from(parts.exponent) + i64::from(64 - lz);
    Self {
      neg: parts.negative,
      mant,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Returns `-self`.
  #[inline]
  pub(super) const fn negated(&self) -> Self {
    if self.is_zero {
      *self
    } else {
      Self {
        neg: !self.neg,
        ..*self
      }
    }
  }

  /// Returns `self * 2^k`.
  #[inline]
  pub(super) const fn shl_exp(&self, k: i64) -> Self {
    if self.is_zero {
      *self
    } else {
      Self {
        exp2: self.exp2.saturating_add(k),
        ..*self
      }
    }
  }

  /// Compares `|self|` against `|other|`.
  pub(super) fn cmp_abs(&self, other: &Self) -> Ordering {
    match (self.is_zero, other.is_zero) {
      (true, true) => return Ordering::Equal,
      (true, false) => return Ordering::Less,
      (false, true) => return Ordering::Greater,
      (false, false) => {}
    }
    match self.exp2.cmp(&other.exp2) {
      Ordering::Equal => {}
      ord => return ord,
    }
    let mut i = self.prec;
    while i > 0 {
      i -= 1;
      match self.mant[i].cmp(&other.mant[i]) {
        Ordering::Equal => {}
        ord => return ord,
      }
    }
    Ordering::Equal
  }

  /// Returns `self + other`.
  pub(super) fn add(&self, other: &Self) -> Self {
    let prec = self.prec;
    debug_assert_eq!(prec, other.prec);
    if self.is_zero {
      return *other;
    }
    if other.is_zero {
      return *self;
    }
    if self.neg == other.neg {
      let (a, b) = if self.exp2 >= other.exp2 {
        (self, other)
      } else {
        (other, self)
      };
      let shift_i64 = a.exp2.saturating_sub(b.exp2);
      if shift_i64 >= (64 * prec + 2) as i64 {
        return *a;
      }
      let shift = shift_i64 as usize;
      let limb_shift = shift / 64;
      let bit_shift = (shift % 64) as u32;
      let mut b_sh = [0u64; MAX_PREC];
      for (i, slot) in b_sh.iter_mut().enumerate().take(prec) {
        let src = i + limb_shift;
        let lo = if src < prec {
          b.mant[src] >> bit_shift
        } else {
          0
        };
        let hi = if bit_shift > 0 && src + 1 < prec {
          b.mant[src + 1] << (64 - bit_shift)
        } else {
          0
        };
        *slot = lo | hi;
      }
      let guard = if shift > 0 {
        let bit_idx = shift - 1;
        let li = bit_idx / 64;
        let bi = (bit_idx % 64) as u32;
        if li < prec { (b.mant[li] >> bi) & 1 } else { 0 }
      } else {
        0
      };
      let mut res = [0u64; MAX_PREC];
      let mut carry = u128::from(guard);
      for i in 0..prec {
        let sum = u128::from(a.mant[i]) + u128::from(b_sh[i]) + carry;
        res[i] = sum as u64;
        carry = sum >> 64;
      }
      let mut exp2 = a.exp2;
      if carry != 0 {
        for i in 0..prec - 1 {
          res[i] = (res[i] >> 1) | ((res[i + 1] & 1) << 63);
        }
        res[prec - 1] = (res[prec - 1] >> 1) | (1u64 << 63);
        exp2 = exp2.saturating_add(1);
      }
      Self {
        neg: a.neg,
        mant: res,
        exp2,
        prec,
        is_zero: false,
      }
    } else {
      let (a, b) = match self.cmp_abs(other) {
        Ordering::Equal => return Self::zero(prec),
        Ordering::Greater => (self, other),
        Ordering::Less => (other, self),
      };
      let shift_i64 = a.exp2.saturating_sub(b.exp2);
      if shift_i64 >= (64 * prec + 2) as i64 {
        return *a;
      }
      let shift = shift_i64 as usize;
      let limb_shift = shift / 64;
      let bit_shift = (shift % 64) as u32;
      let b_lo = if shift > 0 {
        if limb_shift == 0 {
          b.mant[0] << (64 - bit_shift)
        } else {
          let p0 = if limb_shift - 1 < prec {
            b.mant[limb_shift - 1] >> bit_shift
          } else {
            0
          };
          let p1 = if bit_shift > 0 && limb_shift < prec {
            b.mant[limb_shift] << (64 - bit_shift)
          } else {
            0
          };
          p0 | p1
        }
      } else {
        0
      };
      let mut b_sh = [0u64; MAX_PREC];
      for (i, slot) in b_sh.iter_mut().enumerate().take(prec) {
        let src = i + limb_shift;
        let lo = if src < prec {
          b.mant[src] >> bit_shift
        } else {
          0
        };
        let hi = if bit_shift > 0 && src + 1 < prec {
          b.mant[src + 1] << (64 - bit_shift)
        } else {
          0
        };
        *slot = lo | hi;
      }
      let mut full = [0u64; MAX_PREC + 1];
      full[0] = 0u64.wrapping_sub(b_lo);
      let mut borrow = u64::from(b_lo != 0);
      for i in 0..prec {
        let (d1, bw1) = a.mant[i].overflowing_sub(b_sh[i]);
        let (d2, bw2) = d1.overflowing_sub(borrow);
        full[i + 1] = d2;
        borrow = u64::from(bw1 || bw2);
      }
      debug_assert_eq!(borrow, 0);
      Self::from_limbs_slice(
        &full[..=prec],
        a.neg,
        prec,
        a.exp2.saturating_sub((64 * (prec + 1)) as i64),
      )
    }
  }

  /// Returns `self - other`.
  #[inline]
  pub(super) fn sub(&self, other: &Self) -> Self {
    self.add(&other.negated())
  }

  /// Returns `self * other`.
  pub(super) fn mul(&self, other: &Self) -> Self {
    let prec = self.prec;
    debug_assert_eq!(prec, other.prec);
    if self.is_zero || other.is_zero {
      return Self::zero(prec);
    }
    let neg = self.neg != other.neg;
    let mut prod = [0u64; 2 * MAX_PREC];
    for i in 0..prec {
      let ai = u128::from(self.mant[i]);
      if ai == 0 {
        continue;
      }
      let mut carry = 0u128;
      for j in 0..prec {
        let sum = ai * u128::from(other.mant[j]) + u128::from(prod[i + j]) + carry;
        prod[i + j] = sum as u64;
        carry = sum >> 64;
      }
      prod[i + prec] = carry as u64;
    }
    let mut exp2 = self.exp2.saturating_add(other.exp2);
    let mut mant = [0u64; MAX_PREC];
    let rnd = if (prod[2 * prec - 1] >> 63) == 1 {
      mant[..prec].copy_from_slice(&prod[prec..2 * prec]);
      (prod[prec - 1] >> 63) & 1
    } else {
      for (i, slot) in mant.iter_mut().enumerate().take(prec) {
        *slot = (prod[prec + i] << 1) | (prod[prec + i - 1] >> 63);
      }
      exp2 = exp2.saturating_sub(1);
      (prod[prec - 1] >> 62) & 1
    };
    if rnd != 0 {
      round_up_mant(&mut mant, prec, &mut exp2);
    }
    Self {
      neg,
      mant,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Returns `self * k`.
  pub(super) fn mul_u64(&self, k: u64) -> Self {
    let prec = self.prec;
    if self.is_zero || k == 0 {
      return Self::zero(prec);
    }
    let mut prod = [0u64; MAX_PREC + 1];
    let k128 = u128::from(k);
    let mut carry = 0u128;
    for (dst, &src) in prod.iter_mut().zip(self.mant.iter()).take(prec) {
      let t = u128::from(src) * k128 + carry;
      *dst = t as u64;
      carry = t >> 64;
    }
    prod[prec] = carry as u64;
    Self::from_limbs_slice(
      &prod[..=prec],
      self.neg,
      prec,
      self.exp2.saturating_sub((64 * prec) as i64),
    )
  }

  /// Returns `self / d` for nonzero `d`.
  pub(super) fn div_u64(&self, d: u64) -> Self {
    let prec = self.prec;
    debug_assert!(d != 0);
    if self.is_zero {
      return Self::zero(prec);
    }
    let mut q = [0u64; MAX_PREC + 1];
    let d128 = u128::from(d);
    let mut rem = 0u128;
    let mut i = prec;
    while i > 0 {
      i -= 1;
      let cur = (rem << 64) | u128::from(self.mant[i]);
      q[i + 1] = (cur / d128) as u64;
      rem = cur % d128;
    }
    q[0] = ((rem << 64) / d128) as u64;
    Self::from_limbs_slice(
      &q[..=prec],
      self.neg,
      prec,
      self.exp2.saturating_sub((64 * (prec + 1)) as i64),
    )
  }

  /// Returns `self / other` via Knuth Algorithm D on normalized mantissas.
  pub(super) fn div(&self, other: &Self) -> Self {
    let prec = self.prec;
    debug_assert!(prec == other.prec && !other.is_zero && prec >= 2);
    if self.is_zero {
      return Self::zero(prec);
    }
    let neg = self.neg != other.neg;
    let mut ge = true;
    let mut k = prec;
    while k > 0 {
      k -= 1;
      if self.mant[k] != other.mant[k] {
        ge = self.mant[k] > other.mant[k];
        break;
      }
    }
    let mut u = [0u64; 2 * MAX_PREC + 1];
    let mut exp2 = if ge {
      u[prec - 1] = (self.mant[0] & 1) << 63;
      for i in 0..prec {
        let lo = self.mant[i] >> 1;
        let hi = if i + 1 < prec {
          (self.mant[i + 1] & 1) << 63
        } else {
          0
        };
        u[prec + i] = lo | hi;
      }
      self.exp2.saturating_sub(other.exp2).saturating_add(1)
    } else {
      u[prec..2 * prec].copy_from_slice(&self.mant[..prec]);
      self.exp2.saturating_sub(other.exp2)
    };
    let bn1 = u128::from(other.mant[prec - 1]);
    let bn2 = u128::from(other.mant[prec - 2]);
    let mut q = [0u64; MAX_PREC];
    let mut j = prec;
    while j > 0 {
      j -= 1;
      let u2 = u128::from(u[j + prec]);
      let u1 = u128::from(u[j + prec - 1]);
      let u0 = u128::from(u[j + prec - 2]);
      let top = (u2 << 64) | u1;
      let (mut qhat, mut rhat) = if u2 >= bn1 {
        let qmax = u128::from(u64::MAX);
        (qmax, top - qmax * bn1)
      } else {
        (top / bn1, top % bn1)
      };
      while qhat > 0 && rhat < (1u128 << 64) && qhat * bn2 > ((rhat << 64) | u0) {
        qhat -= 1;
        rhat += bn1;
      }
      let mut borrow = 0u64;
      for i in 0..prec {
        let t = qhat * u128::from(other.mant[i]) + u128::from(borrow);
        let (diff, bw) = u[j + i].overflowing_sub(t as u64);
        u[j + i] = diff;
        borrow = (t >> 64) as u64 + u64::from(bw);
      }
      let (top_diff, underflow) = u[j + prec].overflowing_sub(borrow);
      if underflow {
        qhat -= 1;
        let mut carry = 0u128;
        for i in 0..prec {
          let sum = u128::from(u[j + i]) + u128::from(other.mant[i]) + carry;
          u[j + i] = sum as u64;
          carry = sum >> 64;
        }
        u[j + prec] = top_diff.wrapping_add(carry as u64);
      } else {
        u[j + prec] = top_diff;
      }
      q[j] = qhat as u64;
    }
    let mut rem_ord = if (u[prec - 1] >> 63) != 0 {
      Ordering::Greater
    } else {
      Ordering::Equal
    };
    if rem_ord == Ordering::Equal {
      let mut i = prec;
      while i > 0 {
        i -= 1;
        let dbl = (u[i] << 1) | if i > 0 { u[i - 1] >> 63 } else { 0 };
        if dbl != other.mant[i] {
          rem_ord = dbl.cmp(&other.mant[i]);
          break;
        }
      }
    }
    if rem_ord != Ordering::Less {
      round_up_mant(&mut q, prec, &mut exp2);
    }
    Self {
      neg,
      mant: q,
      exp2,
      prec,
      is_zero: false,
    }
  }

  /// Returns `sqrt(self)` for non-negative `self` using a 64-bit `u128::isqrt` seed and Newton
  /// refinement.
  pub(super) fn sqrt(&self) -> Self {
    let prec = self.prec;
    debug_assert!(!self.neg && prec >= 2);
    if self.is_zero {
      return *self;
    }
    let top128 = (u128::from(self.mant[prec - 1]) << 64) | u128::from(self.mant[prec - 2]);
    let (g_int, g_exp) = if (self.exp2 & 1) == 0 {
      (top128.isqrt() as u64, self.exp2 >> 1)
    } else {
      (
        (top128 >> 1).isqrt() as u64,
        (self.exp2.saturating_sub(1) >> 1) + 1,
      )
    };
    let mut mant = [0u64; MAX_PREC];
    mant[prec - 1] = g_int;
    let mut x = Self {
      neg: false,
      mant,
      exp2: g_exp,
      prec,
      is_zero: false,
    };
    let iters = if prec <= 4 {
      3
    } else if prec <= 8 {
      4
    } else {
      5
    };
    for _ in 0..iters {
      let q = self.div(&x);
      x = x.add(&q).shl_exp(-1);
    }
    x
  }

  /// Rounds `self * 10^frac` to a decimal coefficient magnitude in `[u64; 16]` under `mode`,
  /// returning `None` if the magnitude exceeds `max_digits` decimal digits (or 1024 bits).
  pub(super) fn round_to_decimal_mag_sign(
    &self,
    frac: u32,
    max_digits: u32,
    mode: RoundingMode,
  ) -> Option<(bool, [u64; 16])> {
    if self.is_zero {
      return Some((false, [0; 16]));
    }
    let prec = self.prec;
    let scaled = if frac == 0 {
      *self
    } else {
      let p10: [u64; 16] = b64::pow10(frac);
      let p10_bf = Self::from_limbs_slice(&p10, false, prec, 0);
      self.mul(&p10_bf)
    };
    if scaled.is_zero {
      return Some((false, [0; 16]));
    }
    let e = scaled.exp2;
    let max_bits = (i64::from(max_digits) * 3322) / 1000 + 2;
    if e > max_bits || e > 1024 {
      return None;
    }
    if e <= 0 {
      let half = if e < 0 {
        Ordering::Less
      } else {
        let mut exact_half = scaled.mant[prec - 1] == (1u64 << 63);
        if exact_half {
          for &limb in scaled.mant.iter().take(prec - 1) {
            if limb != 0 {
              exact_half = false;
              break;
            }
          }
        }
        if exact_half {
          Ordering::Equal
        } else {
          Ordering::Greater
        }
      };
      let away = rounding::increments(mode, scaled.neg, false, half, false, true);
      return if away {
        Some((scaled.neg, b64::one()))
      } else {
        Some((false, [0; 16]))
      };
    }
    let int_bits = e as usize;
    let total_bits = 64 * prec;
    debug_assert!(total_bits > int_bits);
    let frac_bits = total_bits - int_bits;
    let fl = frac_bits / 64;
    let fb = (frac_bits % 64) as u32;
    let mut q = [0u64; 16];
    for (i, slot) in q.iter_mut().enumerate() {
      let src = i + fl;
      let lo = if src < prec {
        scaled.mant[src] >> fb
      } else {
        0
      };
      let hi = if fb > 0 && src + 1 < prec {
        scaled.mant[src + 1] << (64 - fb)
      } else {
        0
      };
      *slot = lo | hi;
    }
    let msb_idx = frac_bits - 1;
    let msb_limb = msb_idx / 64;
    let msb_bit = (msb_idx % 64) as u32;
    let half_bit = ((scaled.mant[msb_limb] >> msb_bit) & 1) != 0;
    let low_mask = (1u64 << msb_bit) - 1;
    let mut sticky = (scaled.mant[msb_limb] & low_mask) != 0;
    if !sticky {
      for &limb in scaled.mant.iter().take(msb_limb) {
        if limb != 0 {
          sticky = true;
          break;
        }
      }
    }
    let remainder_is_zero = !half_bit && !sticky;
    let half = if !half_bit {
      Ordering::Less
    } else if sticky {
      Ordering::Greater
    } else {
      Ordering::Equal
    };
    let odd = (q[0] & 1) == 1;
    let ends_0_5 = matches!(mode, RoundingMode::Up05) && b64::div_rem_limb(&q, 5).1 == 0;
    let away = rounding::increments(mode, scaled.neg, remainder_is_zero, half, odd, ends_0_5);
    if away {
      let (inc, overflow) = b64::overflowing_add(&q, &b64::one());
      if overflow {
        return None;
      }
      q = inc;
    }
    Some((scaled.neg, q))
  }
}

/// Computes `e^r - 1` for `|r| <= ln(2) / 2` without cancellation near zero.
pub(super) fn exp_m1_small(r: &BigFloat) -> BigFloat {
  let prec = r.prec;
  if r.is_zero {
    return *r;
  }
  let s = if r.exp2 > -6 { (r.exp2 + 6) as u32 } else { 0 };
  let rp = r.shl_exp(-i64::from(s));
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
  for _ in 0..s {
    total = total.mul(&two.add(&total));
  }
  total
}

/// Computes `e^x` for `|x| <= 712`.
pub(super) fn exp(x: &BigFloat) -> BigFloat {
  let prec = x.prec;
  if x.is_zero {
    return BigFloat::from_u64(1, prec);
  }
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
  let em1 = exp_m1_small(&r);
  BigFloat::from_u64(1, prec).add(&em1).shl_exp(k)
}

/// Computes `e^x - 1` for `|x| <= 712`.
pub(super) fn exp_m1(x: &BigFloat) -> BigFloat {
  let prec = x.prec;
  if x.is_zero {
    return BigFloat::zero(prec);
  }
  if x.exp2 <= -1 {
    return exp_m1_small(x);
  }
  exp(x).sub(&BigFloat::from_u64(1, prec))
}

/// Computes `ln(mag / 10^frac)` for positive `mag`.
pub(super) fn ln_from_dec(mag: &[u64; 16], frac: u32, prec: usize) -> BigFloat {
  debug_assert!(!b64::is_zero(mag));
  let p10: [u64; 16] = b64::pow10(frac);
  let cmp = b64::cmp(mag, &p10);
  if cmp == Ordering::Equal {
    return BigFloat::zero(prec);
  }
  let (diff, diff_neg) = if cmp == Ordering::Less {
    (b64::overflowing_sub(&p10, mag).0, true)
  } else {
    (b64::overflowing_sub(mag, &p10).0, false)
  };
  let threshold = b64::shr(&p10, 5);
  let limit = -((64 * prec) as i64) - 8;
  if b64::cmp(&diff, &threshold) == Ordering::Less {
    let (sum_lo, carry) = b64::overflowing_add(mag, &p10);
    let mut sum17 = [0u64; 17];
    sum17[..16].copy_from_slice(&sum_lo);
    sum17[16] = u64::from(carry);
    let t = BigFloat::from_limbs_slice(&diff, diff_neg, prec, 0)
      .div(&BigFloat::from_limbs_slice(&sum17, false, prec, 0));
    let t2 = t.mul(&t);
    let mut term = t;
    let mut total = t;
    let mut denom = 3u64;
    while !term.is_zero && term.exp2.saturating_sub(total.exp2) >= limit {
      term = term.mul(&t2);
      total = total.add(&term.div_u64(denom));
      denom += 2;
    }
    return total.shl_exp(1);
  }
  let c_bf = BigFloat::from_limbs_slice(mag, false, prec, 0);
  let mut k = c_bf.exp2;
  let mut m = BigFloat {
    neg: false,
    mant: c_bf.mant,
    exp2: 0,
    prec,
    is_zero: false,
  };
  if m.mant[prec - 1] < consts::SQRT_2_OVER_2_TOP {
    m = m.shl_exp(1);
    k -= 1;
  }
  for _ in 0..4 {
    m = m.sqrt();
  }
  let one = BigFloat::from_u64(1, prec);
  let t = m.sub(&one).div(&m.add(&one));
  let t2 = t.mul(&t);
  let mut term = t;
  let mut total = t;
  let mut denom = 3u64;
  while !term.is_zero && term.exp2.saturating_sub(total.exp2) >= limit {
    term = term.mul(&t2);
    total = total.add(&term.div_u64(denom));
    denom += 2;
  }
  let mut res = total.shl_exp(5);
  let ln2 = BigFloat::from_const(&consts::LN_2_MANT, consts::LN_2_EXP2, prec);
  if k != 0 {
    let mut k_ln2 = ln2.mul_u64(k.unsigned_abs());
    if k < 0 {
      k_ln2 = k_ln2.negated();
    }
    res = res.add(&k_ln2);
  }
  if frac != 0 {
    let ln10 = BigFloat::from_const(&consts::LN_10_MANT, consts::LN_10_EXP2, prec);
    res = res.sub(&ln10.mul_u64(u64::from(frac)));
  }
  res
}

/// Computes `(sin(x), cos(x))` for `x = (-1)^neg * mag / 10^frac` using Payne-Hanek range
/// reduction modulo `pi / 2`.
pub(super) fn sin_cos_from_dec(
  mag: &[u64; 16],
  neg: bool,
  frac: u32,
  integral: u32,
  prec: usize,
) -> (BigFloat, BigFloat) {
  if b64::is_zero(mag) {
    return (BigFloat::zero(prec), BigFloat::from_u64(1, prec));
  }
  let (r, q_mod4) = if frac > 0 && b64::cmp(mag, &b64::shr(&b64::pow10(frac), 1)) == Ordering::Less
  {
    (BigFloat::from_decimal(mag, false, frac, prec), 0u8)
  } else {
    let ibits = (integral * 3322).div_ceil(1000) as usize;
    let fbits = (frac * 3322).div_ceil(1000) as usize;
    let ph_limbs = ((3 * ibits + fbits + 256) / 64 + 2).clamp(8, consts::TWO_OVER_PI.len());
    let mut c_len = 16;
    while c_len > 0 && mag[c_len - 1] == 0 {
      c_len -= 1;
    }
    let sl = &consts::TWO_OVER_PI[consts::TWO_OVER_PI.len() - ph_limbs..];
    let prod_len = c_len + ph_limbs;
    let mut prod = [0u64; 70];
    for i in 0..c_len {
      let ai = u128::from(mag[i]);
      if ai == 0 {
        continue;
      }
      let mut carry = 0u128;
      for j in 0..ph_limbs {
        let sum = ai * u128::from(sl[j]) + u128::from(prod[i + j]) + carry;
        prod[i + j] = sum as u64;
        carry = sum >> 64;
      }
      prod[i + ph_limbs] = carry as u64;
    }
    let mut rem_f = frac;
    while rem_f > 0 {
      let step = rem_f.min(19);
      let div = u128::from(10u64.pow(step));
      let mut rem = 0u128;
      let mut i = prod_len;
      while i > 0 {
        i -= 1;
        let cur = (rem << 64) | u128::from(prod[i]);
        prod[i] = (cur / div) as u64;
        rem = cur % div;
      }
      rem_f -= step;
    }
    let mut q_mod4 = (prod[ph_limbs] & 3) as u8;
    let f_neg = if (prod[ph_limbs - 1] >> 63) != 0 {
      q_mod4 = (q_mod4 + 1) & 3;
      let mut carry = 1u128;
      for limb in prod.iter_mut().take(ph_limbs) {
        let sum = u128::from(!*limb) + carry;
        *limb = sum as u64;
        carry = sum >> 64;
      }
      true
    } else {
      false
    };
    let f_bf =
      BigFloat::from_limbs_slice(&prod[..ph_limbs], f_neg, prec, -((64 * ph_limbs) as i64));
    let pi2 = BigFloat::from_const(&consts::PI_OVER_2_MANT, consts::PI_OVER_2_EXP2, prec);
    (f_bf.mul(&pi2), q_mod4)
  };
  let s_halves = if !r.is_zero && r.exp2 > -4 {
    (r.exp2 + 4) as u32
  } else {
    0
  };
  let rp = r.shl_exp(-i64::from(s_halves));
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
  for _ in 0..s_halves {
    let new_sin = sin_v.mul(&cos_v).shl_exp(1);
    let new_cos = one.sub(&sin_v.mul(&sin_v).shl_exp(1));
    sin_v = new_sin;
    cos_v = new_cos;
  }
  let (mut res_s, res_c) = match q_mod4 {
    0 => (sin_v, cos_v),
    1 => (cos_v, sin_v.negated()),
    2 => (sin_v.negated(), cos_v.negated()),
    _ => (cos_v.negated(), sin_v),
  };
  if neg {
    res_s = res_s.negated();
  }
  (res_s, res_c)
}
