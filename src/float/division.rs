//! Significand division and square root kernels for the `small` (`u32`) and `wide` (`u128`) float
//! families.

pub(super) mod small {
  use super::super::format::Spec;

  /// Divides `a * 2^shift` by `b`: the quotient modulo `2^32`, and the remainder. Requires `a` and
  /// `b` below `2^PRECISION`, and `b` not zero.
  #[inline]
  pub(in crate::float) const fn divide<F: Spec>(a: u32, b: u32, shift: u32) -> (u32, u32) {
    // A format of 16 bits or fewer divides in `u32`, and `f32` in `u64`. A step takes the bits that
    // the word has beside a remainder.
    let word = if F::BITS <= 16 { u32::BITS } else { u64::BITS };
    let most = word - F::PRECISION;
    let (mut quotient, mut rest, mut left) = (0u32, a, shift);
    loop {
      let bits = if left < most { left } else { most };
      let (digit, remainder) = if F::BITS <= 16 {
        let value = rest << bits;
        (value / b, value % b)
      } else {
        let value = (rest as u64) << bits;
        ((value / b as u64) as u32, (value % b as u64) as u32)
      };
      quotient = quotient.unbounded_shl(bits).wrapping_add(digit);
      rest = remainder;
      left -= bits;
      if left == 0 {
        return (quotient, rest);
      }
    }
  }

  /// The square root of `radicand * 2^(2 * scale)`, rounded down, the `scale`, and whether the
  /// root is inexact. Requires `radicand >= 2^30`. The root has 16 bits for a format of 16 bits or
  /// fewer, and 32 for `f32`: more than the precision.
  #[inline]
  pub(in crate::float) const fn root<F: Spec>(radicand: u32) -> (u32, i32, bool) {
    if F::BITS <= 16 {
      let root = radicand.isqrt();
      (root, 0, root * root != radicand)
    } else {
      let value = (radicand as u64) << 32;
      let root = value.isqrt();
      (root as u32, 16, root * root != value)
    }
  }
}

pub(super) mod wide {
  use super::super::format::Spec;
  use crate::int::unsigned::b64;

  /// Divides `a * 2^shift` by `b`: the quotient modulo `2^128`, and the remainder. Requires `a` and
  /// `b` below `2^PRECISION`, and `b` not zero.
  #[inline]
  pub(in crate::float) const fn divide<F: Spec>(a: u128, b: u128, shift: u32) -> (u128, u128) {
    let zeros = b.leading_zeros();
    let divisor = b << zeros;
    let (d1, d0) = ((divisor >> 64) as u64, divisor as u64);
    // A divisor of at most 64 bits leaves the low limb of itself and of every remainder zero.
    let one_limb = F::PRECISION <= u64::BITS;
    let reciprocal = if one_limb {
      b64::reciprocal(d1)
    } else {
      b64::reciprocal_pair(d1, d0)
    };
    // `a` moves up to below `2^127`, and so below the divisor. At least one bit is left.
    let free = u128::BITS - 1 - F::PRECISION;
    let (mut quotient, mut rest, mut left) = (0u128, a << free, shift + zeros - free);
    while left > 0 {
      let bits = if left < u64::BITS { left } else { u64::BITS };
      // The three limbs of `rest * 2^bits`.
      let (high, low) = ((rest >> (u128::BITS - bits)) as u64, rest << bits);
      let digit = if one_limb {
        let (digit, r1) = b64::div_2by1(high, (low >> 64) as u64, d1, reciprocal);
        rest = (r1 as u128) << 64;
        digit
      } else {
        let (digit, r1, r0) =
          b64::quotient_limb(high, (low >> 64) as u64, low as u64, d1, d0, reciprocal);
        rest = (r1 as u128) << 64 | r0 as u128;
        digit
      };
      quotient = quotient << bits | digit as u128;
      left -= bits;
    }
    (quotient, rest >> zeros)
  }

  /// `2^16 / sqrt(m)`, rounded down, for `m` in the middle of each interval of `1 / 64` from 1 to
  /// 4: within `2^-8` of the reciprocal root of every number of the interval.
  const RECIPROCAL_ROOTS: [u16; 192] = {
    let mut table = [0; 192];
    let mut i = 0;
    while i < 192 {
      // `m` is `(2 * i + 129) / 128`, and the entry the root of `2^32 / m`.
      table[i] = ((1u64 << 39) / (2 * i as u64 + 129)).isqrt() as u16;
      i += 1;
    }
    table
  };

  /// `3 - 2^-59`, with 62 bits of fraction. The part below 3 is more than every rounding of the
  /// iteration adds up to, so that both of its results stay below the exact values.
  const THREE: u64 = (3 << 62) - 8;

  /// `a * b / 2^shift`, rounded down. Requires it to be below `2^64`.
  #[inline(always)]
  const fn scaled(a: u64, b: u64, shift: u32) -> u64 {
    ((a as u128 * b as u128) >> shift) as u64
  }

  /// The square root of `radicand * 2^(2 * scale)`, rounded down, the `scale`, and whether the
  /// root is inexact. Requires `radicand >= 2^126`. The root has 114 bits.
  #[inline]
  pub(in crate::float) const fn root<F: Spec>(radicand: u128) -> (u128, i32, bool) {
    debug_assert!(F::PRECISION < 114, "the root has too few bits");
    // With `m = radicand / 2^126`, from 1 to 4: `s` approaches its root, with 62 bits of fraction,
    // and `r` the reciprocal of the root, with 64.
    let m = (radicand >> 64) as u64;
    let mut r = (RECIPROCAL_ROOTS[(radicand >> 120) as usize - 64] as u64) << 48;
    let mut s = scaled(m, r, 64);
    let mut step = 0;
    while step < 3 {
      let correction = THREE - scaled(s, r, 64);
      r = scaled(r, correction, 63);
      s = scaled(s, correction, 63);
      step += 1;
    }
    // `2 * s` is below the root of `radicand` by less than 37. The rest of the root is the
    // distance of the squares over twice the root.
    let gap = ((radicand - ((s as u128 * s as u128) << 2)) >> 8) as u64;
    let root = ((s as u128) << 51) + ((gap as u128 * r as u128) >> 70);
    // The root itself, or one less. What its square leaves is below `2^116`, so the difference
    // modulo `2^128` is that number.
    let rest = (radicand << 100).wrapping_sub(root.wrapping_mul(root));
    if rest > 2 * root {
      (root + 1, 50, rest != 2 * root + 1)
    } else {
      (root, 50, rest != 0)
    }
  }
}
