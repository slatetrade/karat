//! Binary floating point of a few limbs on the stack, and its arithmetic.
//!
//! A [`BigFloat`] holds its mantissa in place, in at most `M` limbs of 64 bits, and computes with the
//! first `prec` of them, so that no value and no working space is on the heap. Everything here is a
//! `const fn`: hence the loops with an index, and the comparisons by hand.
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

use crate::int::unsigned::b64;

/// Rounds a normalized mantissa `m[0..prec]` up by 1 ULP, renormalizing on carry-out.
#[inline]
const fn round_up_mant<const M: usize>(m: &mut [u64; M], prec: usize, exp2: &mut i64) {
  let mut carry = 1u128;
  let mut i = 0;
  while i < prec && carry != 0 {
    let sum = m[i] as u128 + carry;
    m[i] = sum as u64;
    carry = sum >> 64;
    i += 1;
  }
  if carry != 0 {
    let mut i = 0;
    while i < prec - 1 {
      m[i] = (m[i] >> 1) | ((m[i + 1] & 1) << 63);
      i += 1;
    }
    m[prec - 1] = (m[prec - 1] >> 1) | (1u64 << 63);
    *exp2 = exp2.saturating_add(1);
  }
}

/// A normalized stack-allocated binary floating-point number with a capacity of `M` limbs and a
/// precision of `prec <= M` limbs, which every operand of an operation shares.
///
/// Where `FULL`, the precision is the capacity, and `prec` is `M`: every loop over the limbs then has
/// a length that the compiler knows. Elsewhere the precision is chosen at run time.
///
/// Represents `(-1)^neg * (sum_{i=0..prec} mant[i] * 2^(64*i)) * 2^(exp2 - 64*prec)`.
/// When `!is_zero`, `(mant[prec - 1] >> 63) == 1` and `mant[prec..] == 0`, so the significand as a
/// binary fraction lies in `[0.5, 1)` and the magnitude lies in `[2^(exp2 - 1), 2^exp2)`.
#[derive(Clone, Copy)]
pub(crate) struct BigFloat<const M: usize, const FULL: bool> {
  pub(crate) neg: bool,
  pub(crate) mant: [u64; M],
  pub(crate) exp2: i64,
  pub(crate) prec: usize,
  pub(crate) is_zero: bool,
}

impl<const M: usize, const FULL: bool> BigFloat<M, FULL> {
  /// The precision in limbs, which every loop reads here.
  #[inline(always)]
  pub(crate) const fn prec(&self) -> usize {
    if FULL { M } else { self.prec }
  }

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
    self.exp2 + k - (64 * self.prec()) as i64
  }

  /// Loads the top `prec` limbs of a positive constant.
  #[inline]
  pub(crate) const fn from_const<const L: usize>(limbs: &[u64; L], exp2: i64, prec: usize) -> Self {
    let mut mant = [0u64; M];
    let mut i = 0;
    while i < prec {
      mant[i] = limbs[L - prec + i];
      i += 1;
    }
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
  pub(crate) const fn from_u64(v: u64, prec: usize) -> Self {
    if v == 0 {
      return Self::zero(prec);
    }
    let lz = v.leading_zeros();
    let mut mant = [0u64; M];
    mant[prec - 1] = v << lz;
    Self {
      neg: false,
      mant,
      exp2: (64 - lz) as i64,
      prec,
      is_zero: false,
    }
  }

  /// Converts a little-endian unsigned limb slice multiplied by `2^base_exp2` into a normalized
  /// `BigFloat` with rounding to nearest.
  pub(crate) const fn from_limbs_slice(
    limbs: &[u64],
    neg: bool,
    prec: usize,
    base_exp2: i64,
  ) -> Self {
    let mut hi = limbs.len();
    while hi > 0 && limbs[hi - 1] == 0 {
      hi -= 1;
    }
    if hi == 0 {
      return Self::zero(prec);
    }
    let hi = hi - 1;
    let lz = limbs[hi].leading_zeros();
    let bit_len = ((hi + 1) as i64) * 64 - lz as i64;
    let mut exp2 = bit_len.saturating_add(base_exp2);
    let mut mant = [0u64; M];
    let mut dst = 0;
    while dst < prec {
      let offset = prec - 1 - dst;
      if hi >= offset {
        let src = hi - offset;
        let hi_part = limbs[src] << lz;
        let lo_part = if lz > 0 && src > 0 {
          limbs[src - 1] >> (64 - lz)
        } else {
          0
        };
        mant[dst] = hi_part | lo_part;
      }
      dst += 1;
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
  pub(crate) const fn cmp_abs(&self, other: &Self) -> Ordering {
    match (self.is_zero, other.is_zero) {
      (true, true) => return Ordering::Equal,
      (true, false) => return Ordering::Less,
      (false, true) => return Ordering::Greater,
      (false, false) => {}
    }
    if self.exp2 != other.exp2 {
      return if self.exp2 < other.exp2 {
        Ordering::Less
      } else {
        Ordering::Greater
      };
    }
    let mut i = self.prec();
    while i > 0 {
      i -= 1;
      if self.mant[i] != other.mant[i] {
        return if self.mant[i] < other.mant[i] {
          Ordering::Less
        } else {
          Ordering::Greater
        };
      }
    }
    Ordering::Equal
  }

  /// Returns `self + other`.
  pub(crate) const fn add(&self, other: &Self) -> Self {
    let prec = self.prec();
    debug_assert!(prec == other.prec());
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
      let mut i = 0;
      while i < prec {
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
        b_sh[i] = lo | hi;
        i += 1;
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
      let mut carry = guard as u128;
      let mut i = 0;
      while i < prec {
        let sum = a.mant[i] as u128 + b_sh[i] as u128 + carry;
        res[i] = sum as u64;
        carry = sum >> 64;
        i += 1;
      }
      let mut exp2 = a.exp2;
      if carry != 0 {
        let mut i = 0;
        while i < prec - 1 {
          res[i] = (res[i] >> 1) | ((res[i + 1] & 1) << 63);
          i += 1;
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
      let mut i = 0;
      while i < prec {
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
        b_sh[i] = lo | hi;
        i += 1;
      }
      let mut wide = [[0u64; M]; 2];
      let full = wide.as_flattened_mut();
      full[0] = 0u64.wrapping_sub(b_lo);
      let mut borrow = (b_lo != 0) as u64;
      let mut i = 0;
      while i < prec {
        let (d1, bw1) = a.mant[i].overflowing_sub(b_sh[i]);
        let (d2, bw2) = d1.overflowing_sub(borrow);
        full[i + 1] = d2;
        borrow = (bw1 || bw2) as u64;
        i += 1;
      }
      debug_assert!(borrow == 0);
      Self::from_limbs_slice(
        full.split_at(prec + 1).0,
        a.neg,
        prec,
        a.exp2.saturating_sub((64 * (prec + 1)) as i64),
      )
    }
  }

  /// Returns `self - other`.
  #[inline]
  pub(crate) const fn sub(&self, other: &Self) -> Self {
    self.add(&other.negated())
  }

  /// Returns `self * other`.
  pub(crate) const fn mul(&self, other: &Self) -> Self {
    let prec = self.prec();
    debug_assert!(prec == other.prec());
    if self.is_zero || other.is_zero {
      return Self::zero(prec);
    }
    let neg = self.neg != other.neg;
    let mut wide = [[0u64; M]; 2];
    let prod = wide.as_flattened_mut();
    let mut i = 0;
    while i < prec {
      let ai = self.mant[i] as u128;
      if ai != 0 {
        let mut carry = 0u128;
        let mut j = 0;
        while j < prec {
          let sum = ai * other.mant[j] as u128 + prod[i + j] as u128 + carry;
          prod[i + j] = sum as u64;
          carry = sum >> 64;
          j += 1;
        }
        prod[i + prec] = carry as u64;
      }
      i += 1;
    }
    let mut exp2 = self.exp2.saturating_add(other.exp2);
    let mut mant = [0u64; M];
    let rnd = if (prod[2 * prec - 1] >> 63) == 1 {
      let mut i = 0;
      while i < prec {
        mant[i] = prod[prec + i];
        i += 1;
      }
      (prod[prec - 1] >> 63) & 1
    } else {
      let mut i = 0;
      while i < prec {
        mant[i] = (prod[prec + i] << 1) | (prod[prec + i - 1] >> 63);
        i += 1;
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
  pub(crate) const fn mul_u64(&self, k: u64) -> Self {
    let prec = self.prec();
    if self.is_zero || k == 0 {
      return Self::zero(prec);
    }
    let mut wide = [[0u64; M]; 2];
    let prod = wide.as_flattened_mut();
    let k128 = k as u128;
    let mut carry = 0u128;
    let mut i = 0;
    while i < prec {
      let t = self.mant[i] as u128 * k128 + carry;
      prod[i] = t as u64;
      carry = t >> 64;
      i += 1;
    }
    prod[prec] = carry as u64;
    Self::from_limbs_slice(
      prod.split_at(prec + 1).0,
      self.neg,
      prec,
      self.exp2.saturating_sub((64 * prec) as i64),
    )
  }

  /// Returns `self / d` for a nonzero `d` below `2^32`.
  pub(crate) const fn div_u64(&self, d: u64) -> Self {
    let prec = self.prec();
    debug_assert!(
      d != 0 && d >> 32 == 0,
      "the bound of the error holds for a divisor below 2^32"
    );
    if self.is_zero {
      return Self::zero(prec);
    }
    let mut wide = [[0u64; M]; 2];
    let q = wide.as_flattened_mut();
    let d128 = d as u128;
    let mut rem = 0u128;
    let mut i = prec;
    while i > 0 {
      i -= 1;
      let cur = (rem << 64) | self.mant[i] as u128;
      q[i + 1] = (cur / d128) as u64;
      rem = cur % d128;
    }
    q[0] = ((rem << 64) / d128) as u64;
    Self::from_limbs_slice(
      q.split_at(prec + 1).0,
      self.neg,
      prec,
      self.exp2.saturating_sub((64 * (prec + 1)) as i64),
    )
  }

  /// Returns `self / other` by schoolbook division: each limb of the quotient comes from the
  /// reciprocal of the divisor's top two limbs, which is computed once.
  pub(crate) const fn div(&self, other: &Self) -> Self {
    let prec = self.prec();
    debug_assert!(prec == other.prec() && !other.is_zero);
    if self.is_zero {
      return Self::zero(prec);
    }
    if prec == 1 {
      return self.div_limb(other);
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
      let mut i = 0;
      while i < prec {
        let lo = self.mant[i] >> 1;
        let hi = if i + 1 < prec {
          (self.mant[i + 1] & 1) << 63
        } else {
          0
        };
        u[prec + i] = lo | hi;
        i += 1;
      }
      self.exp2.saturating_sub(other.exp2).saturating_add(1)
    } else {
      let mut i = 0;
      while i < prec {
        u[prec + i] = self.mant[i];
        i += 1;
      }
      self.exp2.saturating_sub(other.exp2)
    };
    let (d1, d0) = (other.mant[prec - 1], other.mant[prec - 2]);
    let reciprocal = b64::reciprocal_pair(d1, d0);
    let mut q = [0u64; M];
    let mut j = prec;
    while j > 0 {
      j -= 1;
      let (u2, u1, u0) = (u[j + prec], u[j + prec - 1], u[j + prec - 2]);
      // The top limbs give the limb of the quotient or one more. Where the top two are those of
      // the divisor, it is the largest, because what is left of the dividend is below the divisor.
      let mut digit = if u2 == d1 && u1 == d0 {
        u64::MAX
      } else {
        b64::quotient_limb(u2, u1, u0, d1, d0, reciprocal).0
      };
      let mut borrow = 0u64;
      let mut i = 0;
      while i < prec {
        let t = digit as u128 * other.mant[i] as u128 + borrow as u128;
        let (diff, bw) = u[j + i].overflowing_sub(t as u64);
        u[j + i] = diff;
        borrow = (t >> 64) as u64 + bw as u64;
        i += 1;
      }
      let (top_diff, underflow) = u[j + prec].overflowing_sub(borrow);
      if underflow {
        digit -= 1;
        let mut carry = 0u128;
        let mut i = 0;
        while i < prec {
          let sum = u[j + i] as u128 + other.mant[i] as u128 + carry;
          u[j + i] = sum as u64;
          carry = sum >> 64;
          i += 1;
        }
        u[j + prec] = top_diff.wrapping_add(carry as u64);
      } else {
        u[j + prec] = top_diff;
      }
      q[j] = digit;
    }
    // Up if twice the remainder is at least the divisor.
    let mut up = true;
    if (u[prec - 1] >> 63) == 0 {
      let mut i = prec;
      while i > 0 {
        i -= 1;
        let dbl = (u[i] << 1) | if i > 0 { u[i - 1] >> 63 } else { 0 };
        if dbl != other.mant[i] {
          up = dbl > other.mant[i];
          break;
        }
      }
    }
    if up {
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

  /// Returns `self / other` in one limb, for numbers that are not zero.
  const fn div_limb(&self, other: &Self) -> Self {
    let (n, d) = (self.mant[0], other.mant[0]);
    let mut exp2 = self.exp2.saturating_sub(other.exp2);
    // The high limb of the dividend has to be below the divisor.
    let (high, low) = if n < d {
      (n, 0)
    } else {
      exp2 = exp2.saturating_add(1);
      (n >> 1, n << 63)
    };
    let (quotient, rest) = b64::div_2by1(high, low, d, b64::reciprocal(d));
    let mut mant = [0u64; M];
    mant[0] = quotient;
    // Up if twice the remainder is at least the divisor.
    if rest >= d - rest {
      round_up_mant(&mut mant, 1, &mut exp2);
    }
    Self {
      neg: self.neg != other.neg,
      mant,
      exp2,
      prec: 1,
      is_zero: false,
    }
  }

  /// Returns `sqrt(self)` for non-negative `self` using a `u128::isqrt` seed, right to 63 bits, and
  /// Newton's steps, each of which doubles the bits that are right.
  pub(crate) const fn sqrt(&self) -> Self {
    let prec = self.prec();
    debug_assert!(!self.neg);
    if self.is_zero {
      return *self;
    }
    if prec == 1 {
      return self.sqrt_limb();
    }
    let top128 = ((self.mant[prec - 1] as u128) << 64) | self.mant[prec - 2] as u128;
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
      0..=3 => 2,
      4 => 3,
      5..=8 => 4,
      9..=20 => 5,
      21..=40 => 6,
      _ => 7,
    };
    let mut step = 0;
    while step < steps {
      let q = self.div(&x);
      x = x.add(&q).shl_exp(-1);
      step += 1;
    }
    x
  }

  /// Returns `sqrt(self)` in one limb, for a positive number.
  const fn sqrt_limb(&self) -> Self {
    // The mantissa times `2^64`, or half of it to make the exponent even.
    let odd = self.exp2 & 1;
    let radicand = ((self.mant[0] as u128) << 64) >> odd;
    let root = radicand.isqrt();
    let mut exp2 = self.exp2.saturating_add(odd) >> 1;
    let mut mant = [0u64; M];
    mant[0] = root as u64;
    // Up if the root is above the middle, `root + 1/2`, whose square is `root^2 + root + 1/4`.
    if radicand - root * root > root {
      round_up_mant(&mut mant, 1, &mut exp2);
    }
    Self {
      neg: false,
      mant,
      exp2,
      prec: 1,
      is_zero: false,
    }
  }
}
