//! Lower layer for `[u64; N]`: unsigned integers of `N` limbs of `B = 64` bits, least significant
//! first.
//!
//! The functions mirror the native lower layer, generic over `N >= 1`: they have the same names
//! and contracts, except that some preconditions are weaker, as each function states. Where native
//! arithmetic would overflow on a violated precondition, they wrap modulo `2^(B * N)` and fail a
//! debug assertion.
//!
//! `limb_layer!` generates the layer from the three functions below, which compute in `u128`, the
//! reciprocal from a table and products, with no division.

use super::limb_layer::limb_layer;

/// `a * b + carry + add` as two limbs, the low one first. It is at most
/// `(2^64 - 1)^2 + 2 * (2^64 - 1) = 2^128 - 1`, so it does not overflow.
#[inline]
pub(crate) const fn carrying_mul_add(a: u64, b: u64, carry: u64, add: u64) -> (u64, u64) {
  let wide = a as u128 * b as u128 + carry as u128 + add as u128;
  (wide as u64, (wide >> 64) as u64)
}

/// Quotient and remainder of `high * 2^64 + low` by `divisor`. Requires `high < divisor`, so that
/// the quotient fits a limb. A zero divisor fails as native division does.
#[inline]
const fn div_rem_wide(high: u64, low: u64, divisor: u64) -> (u64, u64) {
  debug_assert!(
    divisor == 0 || high < divisor,
    "the quotient overflows a limb"
  );
  let wide = (high as u128) << 64 | low as u128;
  (
    (wide / divisor as u128) as u64,
    (wide % divisor as u128) as u64,
  )
}

/// `(2^19 - 3 * 2^8) / d9` for each `d9` from 256 to 511, the top nine bits of a divisor whose top
/// bit is set: the first 11 bits of its reciprocal, which `reciprocal` refines.
const RECIPROCAL_TABLE: [u16; 256] = {
  let numerator: u32 = (1 << 19) - 3 * (1 << 8);
  let mut table = [0; 256];
  let mut i = 0;
  while i < 256 {
    // At most 2045, which a `u16` holds.
    table[i] = (numerator / (256 + i as u32)) as u16;
    i += 1;
  }
  table
};

/// The reciprocal of `d`, whose top bit is set: `(2^128 - 1) / d - 2^64`, by algorithm 3 of Möller
/// and Granlund, "Improved division by invariant integers" (2011): 11 bits from a table, refined by
/// products, with no division, which for a `u128` by a `u64` is a library call on x86-64 and
/// aarch64.
#[inline]
pub(crate) const fn reciprocal(d: u64) -> u64 {
  let d0 = d & 1;
  let d9 = d >> 55;
  let d40 = (d >> 24) + 1;
  let d63 = (d >> 1) + d0;
  let v0 = RECIPROCAL_TABLE[(d9 - 256) as usize] as u64;
  // 21 bits, then 34: the products and the differences of these two steps stay within 64 bits.
  let v1 = (v0 << 11) - ((v0 * v0 * d40) >> 40) - 1;
  let v2 = (v1 << 13) + ((v1 * ((1 << 60) - v1 * d40)) >> 47);
  // The last steps are computed modulo `2^64`, as the algorithm states them: each operation below
  // wraps for some divisor, and the mask for every odd one.
  let e = ((v2 >> 1) & d0.wrapping_neg()).wrapping_sub(v2.wrapping_mul(d63));
  let v3 = (carrying_mul_add(v2, e, 0, 0).1 >> 1).wrapping_add(v2 << 31);
  // `v3 - floor((v3 + 1) * d / 2^64) - d`, modulo `2^64`.
  let high = carrying_mul_add(v3, d, d, 0).1;
  v3.wrapping_sub(high).wrapping_sub(d)
}

limb_layer!(
  unsigned limb: u64,
  carrying_mul_add: carrying_mul_add,
  div_rem_wide: div_rem_wide,
  reciprocal: reciprocal
);

/// `value` in limbs. Requires `value < 2^(64 * N)`.
pub(crate) const fn from_u64<const N: usize>(value: u64) -> [u64; N] {
  let mut limbs = [0; N];
  if value != 0 {
    limbs[0] = value;
  }
  limbs
}

super::limb_layer::chunk_tree!();

/// Widen two small operands already extended to whole words. Their lengths
/// depend only on the types. The result holds either all the product words
/// or all but the last carry when the partial input words share a word.
#[inline(always)]
pub(crate) const fn short_product<const N: usize>(
  lhs: &[u64],
  rhs: &[u64],
  signed: bool,
) -> [u64; N] {
  // The final word of a correction can itself be outside the result.
  #[inline(always)]
  const fn correct(high: &mut [u64], operand: &[u64]) {
    let mut borrow = false;
    let mut i = 0;
    while i < high.len() {
      (high[i], borrow) = sub_with_borrow(high[i], operand[i], borrow);
      i += 1;
    }
  }

  let mut out = [0; N];
  if lhs.is_empty() || rhs.is_empty() {
    return out;
  }
  let (x, y) = if lhs.len() >= rhs.len() {
    (lhs, rhs)
  } else {
    (rhs, lhs)
  };
  let (n, m) = (x.len(), y.len());
  debug_assert!(n <= 16 && (n + m == N || n + m == N + 1));
  let mut i = 0;
  while i < m {
    let row = out.split_at_mut(i).1.split_at_mut(n).0;
    let mut carry = 0;
    let mut j = 0;
    while j < n {
      (row[j], carry) = carrying_mul_add(x[j], y[i], carry, row[j]);
      j += 1;
    }
    if i + n < N {
      out[i + n] = carry;
    }
    i += 1;
  }
  // For radix R, negative x denotes x - R^n. Subtract the two
  // cross terms. R^(n+m) vanishes modulo R^N.
  if signed && x[n - 1] >> 63 != 0 {
    correct(out.split_at_mut(n).1, y);
  }
  if signed && y[m - 1] >> 63 != 0 {
    correct(out.split_at_mut(m).1, x);
  }
  out
}

// Pins the derived step to 19 digits, the most that a `u64` holds, and the bound on the digits of
// a limb to 20. A smaller step or a larger bound would give the same results with more limb
// operations or more stack, so no test would notice it.
const _: () =
  assert!(MAX_STEP == 19 && TEN_POW == 10_000_000_000_000_000_000 && DIGITS_PER_LIMB == 20);

/// The caller already has both unsigned magnitudes. Compare twice the
/// remainder in place and reduce the quotient modulo five only for Up05.
pub(crate) const fn rounds_away<const N: usize>(
  quotient: &[Limb; N],
  remainder: &[Limb; N],
  divisor: &[Limb; N],
  negative: bool,
  mode: RoundingMode,
) -> bool {
  if is_zero(remainder) {
    return false;
  }
  let half = if needs_half(DivMode::Round(mode)) {
    compare_half::<false, false>(MagSlice::plain(remainder), MagSlice::plain(divisor))
  } else {
    Ordering::Less
  };
  round_increment(quotient, negative, mode, half)
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
