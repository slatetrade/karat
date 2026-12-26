//! Binary floating point of a few limbs on the stack, and its arithmetic.
//!
//! A [`BigFloat<M>`] holds its mantissa in place, in at most `M` limbs of 64 bits, and computes
//! with the first `prec` of them, so that no value and no working space is on the heap.
//!
//! The bounds count in `u = 2^(-64 * prec)`. A value of exponent `e` is at least `2^(e - 1)`, so
//! half a unit in its last place is at most `u` relative to it. Relative to the exact result of its
//! operands, an operation errs by at most:
//!
//! - `u`: `from_limbs_slice`, `mul`, `mul_u64` and `div`;
//! - `1.01 u`: `div_u64` by a divisor below `2^32`, and `add` of opposite signs;
//! - `1.5 u`: `add` of equal signs, whose carry drops one more bit;
//! - `2 u`: `from_const`, which truncates;
//! - `2 u` and half the error of its operand: `sqrt`.

use core::cmp::Ordering;

/// Rounds a normalized mantissa `m[0..prec]` up by 1 ULP, renormalizing on carry-out.
#[inline]
fn round_up_mant<const M: usize>(m: &mut [u64; M], prec: usize, exp2: &mut i64) {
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

/// A normalized stack-allocated binary floating-point number with a capacity of `M` limbs and a
/// precision of `prec <= M` limbs, which every operand of an operation shares.
///
/// Represents `(-1)^neg * (sum_{i=0..prec} mant[i] * 2^(64*i)) * 2^(exp2 - 64*prec)`.
/// When `!is_zero`, `(mant[prec - 1] >> 63) == 1` and `mant[prec..] == 0`, so the significand as a
/// binary fraction lies in `[0.5, 1)` and the magnitude lies in `[2^(exp2 - 1), 2^exp2)`.
#[derive(Clone, Copy)]
pub(crate) struct BigFloat<const M: usize> {
  pub(crate) neg: bool,
  pub(crate) mant: [u64; M],
  pub(crate) exp2: i64,
  pub(crate) prec: usize,
  pub(crate) is_zero: bool,
}

impl<const M: usize> BigFloat<M> {
  /// Returns zero at precision `prec`.
  #[inline]
  pub(crate) const fn zero(prec: usize) -> Self {
    Self {
      neg: false,
      mant: [0; M],
      exp2: 0,
      prec,
      is_zero: true,
    }
  }

  /// The exponent of an absolute bound of an error of at most `2^k * u` relative to `self`.
  #[inline]
  pub(crate) const fn bound(&self, k: i64) -> i64 {
    self.exp2 + k - (64 * self.prec) as i64
  }

  /// Loads the top `prec` limbs of a positive constant.
  #[inline]
  pub(crate) fn from_const<const L: usize>(limbs: &[u64; L], exp2: i64, prec: usize) -> Self {
    let mut mant = [0u64; M];
    mant[..prec].copy_from_slice(&limbs[L - prec..]);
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
  pub(crate) fn from_u64(v: u64, prec: usize) -> Self {
    if v == 0 {
      return Self::zero(prec);
    }
    let lz = v.leading_zeros();
    let mut mant = [0u64; M];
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
  pub(crate) fn from_limbs_slice(limbs: &[u64], neg: bool, prec: usize, base_exp2: i64) -> Self {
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
    let mut mant = [0u64; M];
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

  /// Returns `-self`.
  #[inline]
  pub(crate) const fn negated(&self) -> Self {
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
  pub(crate) const fn shl_exp(&self, k: i64) -> Self {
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
  pub(crate) fn cmp_abs(&self, other: &Self) -> Ordering {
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
  pub(crate) fn add(&self, other: &Self) -> Self {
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
      let mut b_sh = [0u64; M];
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
      let mut res = [0u64; M];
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
      let mut b_sh = [0u64; M];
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
      let mut wide = [[0u64; M]; 2];
      let full = wide.as_flattened_mut();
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
  pub(crate) fn sub(&self, other: &Self) -> Self {
    self.add(&other.negated())
  }

  /// Returns `self * other`.
  pub(crate) fn mul(&self, other: &Self) -> Self {
    let prec = self.prec;
    debug_assert_eq!(prec, other.prec);
    if self.is_zero || other.is_zero {
      return Self::zero(prec);
    }
    let neg = self.neg != other.neg;
    let mut wide = [[0u64; M]; 2];
    let prod = wide.as_flattened_mut();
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
    let mut mant = [0u64; M];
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
  pub(crate) fn mul_u64(&self, k: u64) -> Self {
    let prec = self.prec;
    if self.is_zero || k == 0 {
      return Self::zero(prec);
    }
    let mut wide = [[0u64; M]; 2];
    let prod = wide.as_flattened_mut();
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

  /// Returns `self / d` for a nonzero `d` below `2^32`.
  pub(crate) fn div_u64(&self, d: u64) -> Self {
    let prec = self.prec;
    debug_assert!(
      d != 0 && d >> 32 == 0,
      "the bound of the error holds for a divisor below 2^32"
    );
    if self.is_zero {
      return Self::zero(prec);
    }
    let mut wide = [[0u64; M]; 2];
    let q = wide.as_flattened_mut();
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
  pub(crate) fn div(&self, other: &Self) -> Self {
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
    // `2 * M + 1` limbs, in one piece.
    let mut wide = [[0u64; M]; 3];
    let u = wide.as_flattened_mut();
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
    let mut q = [0u64; M];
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

  /// Returns `sqrt(self)` for non-negative `self` using a `u128::isqrt` seed, right to 63 bits, and
  /// Newton's steps, each of which doubles the bits that are right.
  pub(crate) fn sqrt(&self) -> Self {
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
    let mut mant = [0u64; M];
    mant[prec - 1] = g_int;
    let mut x = Self {
      neg: false,
      mant,
      exp2: g_exp,
      prec,
      is_zero: false,
    };
    let steps = match prec {
      0..=4 => 3,
      5..=8 => 4,
      9..=20 => 5,
      21..=40 => 6,
      _ => 7,
    };
    for _ in 0..steps {
      let q = self.div(&x);
      x = x.add(&q).shl_exp(-1);
    }
    x
  }
}
