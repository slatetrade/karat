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
}
