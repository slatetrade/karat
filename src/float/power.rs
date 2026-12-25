//! The powers of five that the text of the floats needs, as tables that the compiler builds, the
//! products with them, and the logarithms that choose a power. A power of ten is one of five and a
//! shift.

use crate::int::unsigned::b64;

/// `floor(log10(2^exponent))`, for exponents from -16600 to 16400.
#[inline]
pub(super) const fn floor_log10_pow2(exponent: i32) -> i32 {
  ((exponent as i64 * 20_201_781) >> 26) as i32
}

/// `floor(log10(3 / 4 * 2^exponent))`, for exponents from -16600 to 16400.
#[inline]
pub(super) const fn floor_log10_three_quarters_pow2(exponent: i32) -> i32 {
  ((exponent as i64 * 20_201_781 - 8_384_496) >> 26) as i32
}

/// `floor(log2(5^exponent))`, for exponents from -5100 to 5000.
#[inline]
pub(super) const fn floor_log2_pow5(exponent: i32) -> i32 {
  ((exponent as i64 * 38_955_489) >> 24) as i32
}

/// The largest power of five that a limb holds.
const FIVE_27: u64 = 5u64.pow(27);

/// The powers of the formats wider than 32 bits, in 256 bits.
pub(super) mod wide {
  use super::{FIVE_27, b64};

  /// The bits of a power.
  pub(in crate::float) const BITS: i32 = 256;

  /// The exponents between two entries of `POWERS`: `5^54` is `FIVE_27` squared.
  const STEP: i32 = 54;
  /// The first and the last entry of `POWERS`, in steps.
  const FIRST: i32 = -93;
  const LAST: i32 = 91;

  /// `5^(54 * k)` for each `k` from `FIRST` to `LAST`: its top 256 bits, rounded up.
  static POWERS: [[u64; 4]; (LAST - FIRST + 1) as usize] = {
    let one = b64::pow2::<9>(511);
    let mut table = [[0; 4]; (LAST - FIRST + 1) as usize];
    table[-FIRST as usize] = round_up(&one);
    // Two factors of `5^27` an entry, upward from one and then downward, on 512 bits: the error of
    // the entries at both ends stays more than 240 bits below their last bit.
    let mut power = one;
    let mut k = 1;
    while k <= LAST {
      power = times_five_27(&times_five_27(&power));
      table[(k - FIRST) as usize] = round_up(&power);
      k += 1;
    }
    let mut power = one;
    let mut k = -1;
    while k >= FIRST {
      power = over_five_27(&over_five_27(&power));
      table[(k - FIRST) as usize] = round_up(&power);
      k -= 1;
    }
    table
  };

  /// `5^r` for each `r` below `STEP`: at most 124 bits.
  static SMALL_POWERS: [u128; STEP as usize] = {
    let mut table = [1; STEP as usize];
    let mut r = 1;
    while r < STEP as usize {
      table[r] = table[r - 1] * 5;
      r += 1;
    }
    table
  };

  /// `value * 5^27`, for a value of 512 bits, cut to its top 512 bits.
  const fn times_five_27(value: &[u64; 9]) -> [u64; 9] {
    top_512(&b64::mul(value, &b64::from_u64(FIVE_27)))
  }

  /// `value / 5^27`, for a value of 512 bits, cut to its top 512 bits.
  const fn over_five_27(value: &[u64; 9]) -> [u64; 9] {
    top_512(&b64::div_rem_limb(&b64::shift_left(value, 64), FIVE_27).0)
  }

  /// `value`, of 512 bits or more, shifted right until 512 are left.
  const fn top_512(value: &[u64; 9]) -> [u64; 9] {
    match b64::checked_ilog2(value) {
      Some(top) => b64::shift_right(value, top - 511),
      None => panic!("a power of five is not zero"),
    }
  }

  /// The top 256 of the 512 bits of `value`, one more if anything is below them.
  const fn round_up(value: &[u64; 9]) -> [u64; 4] {
    let top = [value[4], value[5], value[6], value[7]];
    if value[0] | value[1] | value[2] | value[3] == 0 {
      top
    } else {
      b64::overflowing_add(&top, &b64::one()).0
    }
  }

  /// `factor * power`, exact.
  #[inline]
  const fn multiply(factor: u128, power: &[u64; 4]) -> [u64; 6] {
    let mut product = [0; 6];
    b64::multiply_basecase(&mut product, power, &[factor as u64, (factor >> 64) as u64]);
    product
  }

  /// `5^exponent / 2^(floor(log2(5^exponent)) - 255)`, the power with its top bit at the top of 256
  /// bits: exact for exponents from 0 to 110, and otherwise above the exact value by less than 3
  /// units of the lowest bit. Requires an exponent from -5022 to 4967.
  pub(in crate::float) const fn power(exponent: i32) -> [u64; 4] {
    let base = &POWERS[(exponent.div_euclid(STEP) - FIRST) as usize];
    let rest = exponent.rem_euclid(STEP) as usize;
    if rest == 0 {
      return *base;
    }
    let product = multiply(SMALL_POWERS[rest], base);
    // The product has its top bit in the fifth or the sixth limb.
    let top = if product[5] == 0 { 4 } else { 5 };
    let shift = product[top].leading_zeros();
    let mut bits = [0; 4];
    let mut i = 0;
    while i < 4 {
      let at = top - 3 + i;
      bits[i] = if shift == 0 {
        product[at]
      } else {
        product[at] << shift | product[at - 1] >> (u64::BITS - shift)
      };
      i += 1;
    }
    // What is left below the top 256 bits.
    let mut below = product[top - 4] << shift;
    let mut i = 0;
    while i < top - 4 {
      below |= product[i];
      i += 1;
    }
    if below != 0 {
      bits = b64::overflowing_add(&bits, &b64::one()).0;
    }
    bits
  }

  /// `factor * power / 2^shift`, for a `power` of [`power`], rounded to odd: the integer below, with
  /// its lowest bit set unless the product with the exact power is that integer. Requires a factor
  /// below `2^115` and `252 <= shift <= 255`.
  #[inline]
  pub(in crate::float) const fn scale(factor: u128, power: &[u64; 4], shift: u32) -> u128 {
    let product = multiply(factor, power);
    let shift = shift - 192;
    let high = (product[5] as u128) << 64 | product[4] as u128;
    let whole = high << (64 - shift) | (product[3] >> shift) as u128;
    // The power is less than 3 units above the exact one, and so the product less than `2^117`:
    // only what is left from bit 120 up belongs to the exact product.
    let left = product[3] & ((1 << shift) - 1) | product[2] | product[1] >> 56;
    whole | (left != 0) as u128
  }
}

/// The powers of the formats of up to 32 bits, in 64 bits.
pub(super) mod small {
  /// The bits of a power.
  pub(in crate::float) const BITS: i32 = 64;

  /// The first and the last exponent of `POWERS`.
  const FIRST: i32 = -64;
  const LAST: i32 = 45;

  /// `5^k` for each `k` from `FIRST` to `LAST`: its top 64 bits, rounded up.
  static POWERS: [u64; (LAST - FIRST + 1) as usize] = {
    let mut table = [0; (LAST - FIRST + 1) as usize];
    let mut k = FIRST;
    while k <= LAST {
      let power = super::wide::power(k);
      let below = power[0] | power[1] | power[2];
      table[(k - FIRST) as usize] = power[3] + (below != 0) as u64;
      k += 1;
    }
    table
  };

  /// `5^exponent / 2^(floor(log2(5^exponent)) - 63)`: exact for exponents from 0 to 27, and
  /// otherwise above the exact value by less than one unit. Requires an exponent from -64 to 45.
  #[inline]
  pub(in crate::float) const fn power(exponent: i32) -> u64 {
    POWERS[(exponent - FIRST) as usize]
  }

  /// As the `scale` of the wide powers, for a factor below `2^26` and `60 <= shift <= 63`.
  #[inline]
  pub(in crate::float) const fn scale(factor: u32, power: &u64, shift: u32) -> u32 {
    let product = factor as u128 * *power as u128;
    // The product is less than `2^26` above the exact one.
    let left = (product as u64 & ((1 << shift) - 1)) >> 28;
    (product >> shift) as u32 | (left != 0) as u32
  }
}
