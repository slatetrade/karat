//! Tests for [`crate::float::power`] against exact `num-bigint` integers: the three floor
//! logarithms, the 256-bit and 64-bit tables of powers of five, and the rounding-to-odd margins of
//! every format.

use num_bigint::{BigInt, Sign};
use std::vec::Vec;

use super::{BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model};
use crate::{
  bigint::{Tier, from_limbs, tier},
  float::power,
};

#[test]
fn floor_logarithms() {
  let (q_lo, q_hi, j_lo, j_hi) = if tier().is_miri() {
    (-40, 40, -40, 40)
  } else {
    (-16_600, 16_400, -5_100, 5_000)
  };

  // 1. `floor_log10_pow2(q)` for `q >= 0`: `10^k <= 2^q < 10^(k + 1)`.
  {
    let mut pow2 = BigInt::from(1u8);
    let mut exp10 = 0i32;
    let mut pow10 = BigInt::from(1u8);
    let mut next_pow10 = BigInt::from(10u8);
    for q in 0..=q_hi {
      let k = power::floor_log10_pow2(q);
      assert!(
        k >= exp10,
        "non-monotonic floor_log10_pow2 at q={q}: {k} < {exp10}"
      );
      while exp10 < k {
        pow10 *= 10u8;
        next_pow10 *= 10u8;
        exp10 += 1;
      }
      assert!(
        pow10 <= pow2 && pow2 < next_pow10,
        "floor_log10_pow2({q}) = {k} out of bounds"
      );
      pow2 <<= 1usize;
    }
  }

  // `floor_log10_pow2(q)` for `q < 0` (`q = -m`, `k = -r`): `10^(r - 1) < 2^m <= 10^r`.
  {
    let mut pow2 = BigInt::from(2u8);
    let mut r = 1i32;
    let mut prev_pow10 = BigInt::from(1u8);
    let mut pow10 = BigInt::from(10u8);
    for m in 1..=(-q_lo) {
      let q = -m;
      let k = power::floor_log10_pow2(q);
      assert!(k < 0, "floor_log10_pow2({q}) = {k} must be negative");
      let target_r = -k;
      assert!(
        target_r >= r,
        "non-monotonic floor_log10_pow2 at q={q}: {target_r} < {r}"
      );
      while r < target_r {
        prev_pow10 *= 10u8;
        pow10 *= 10u8;
        r += 1;
      }
      assert!(
        prev_pow10 < pow2 && pow2 <= pow10,
        "floor_log10_pow2({q}) = {k} out of bounds"
      );
      pow2 <<= 1usize;
    }
  }

  // 2. `floor_log10_three_quarters_pow2(q)`: `10^k <= 3 * 2^(q - 2) < 10^(k + 1)`.
  assert_eq!(power::floor_log10_three_quarters_pow2(1), 0);
  {
    let mut val = BigInt::from(3u8);
    let mut exp10 = 0i32;
    let mut pow10 = BigInt::from(1u8);
    let mut next_pow10 = BigInt::from(10u8);
    for q in 2..=q_hi {
      let k = power::floor_log10_three_quarters_pow2(q);
      assert!(
        k >= exp10,
        "non-monotonic floor_log10_three_quarters_pow2 at q={q}"
      );
      while exp10 < k {
        pow10 *= 10u8;
        next_pow10 *= 10u8;
        exp10 += 1;
      }
      assert!(
        pow10 <= val && val < next_pow10,
        "floor_log10_three_quarters_pow2({q}) = {k} out of bounds"
      );
      val <<= 1usize;
    }
  }
  {
    // For `q <= 0`, let `m = 2 - q >= 2` and `r = -k >= 1`: `3 * 10^(r - 1) < 2^m <= 3 * 10^r`.
    let mut pow2 = BigInt::from(4u8);
    let mut r = 1i32;
    let mut prev3 = BigInt::from(3u8);
    let mut curr3 = BigInt::from(30u8);
    let mut q = 0i32;
    while q >= q_lo {
      let k = power::floor_log10_three_quarters_pow2(q);
      assert!(
        k < 0,
        "floor_log10_three_quarters_pow2({q}) = {k} must be negative"
      );
      let target_r = -k;
      assert!(
        target_r >= r,
        "non-monotonic floor_log10_three_quarters_pow2 at q={q}"
      );
      while r < target_r {
        prev3 *= 10u8;
        curr3 *= 10u8;
        r += 1;
      }
      assert!(
        prev3 < pow2 && pow2 <= curr3,
        "floor_log10_three_quarters_pow2({q}) = {k} out of bounds"
      );
      pow2 <<= 1usize;
      q -= 1;
    }
  }

  // 3. `floor_log2_pow5(j)`: `2^e <= 5^j < 2^(e + 1)`.
  {
    let mut pow5 = BigInt::from(1u8);
    let mut e = 0i32;
    let mut pow2 = BigInt::from(1u8);
    let mut next_pow2 = BigInt::from(2u8);
    for j in 0..=j_hi {
      let got = power::floor_log2_pow5(j);
      assert!(got >= e, "non-monotonic floor_log2_pow5 at j={j}");
      while e < got {
        pow2 <<= 1usize;
        next_pow2 <<= 1usize;
        e += 1;
      }
      assert!(
        pow2 <= pow5 && pow5 < next_pow2,
        "floor_log2_pow5({j}) = {got} out of bounds"
      );
      pow5 *= 5u8;
    }
  }
  {
    // For `j < 0` (`j = -m`, `e = -r`): `2^(r - 1) < 5^m <= 2^r`.
    let mut pow5 = BigInt::from(5u8);
    let mut r = 3i32;
    let mut prev_pow2 = BigInt::from(4u8);
    let mut pow2 = BigInt::from(8u8);
    for m in 1..=(-j_lo) {
      let j = -m;
      let got = power::floor_log2_pow5(j);
      assert!(got < 0, "floor_log2_pow5({j}) = {got} must be negative");
      let target_r = -got;
      assert!(target_r >= r, "non-monotonic floor_log2_pow5 at j={j}");
      while r < target_r {
        prev_pow2 <<= 1usize;
        pow2 <<= 1usize;
        r += 1;
      }
      assert!(
        prev_pow2 < pow5 && pow5 <= pow2,
        "floor_log2_pow5({j}) = {got} out of bounds"
      );
      pow5 *= 5u8;
    }
  }
}

/// Checks one table entry `g` of `bits` bits (256 or 64) at exponent `j` against `pow5_abs = 5^|j|`
/// without division.
fn check_power_value(
  j: i32,
  g: &BigInt,
  pow5_abs: &BigInt,
  bits: i32,
  max_units: u8,
  exact_hi: i32,
) {
  let log2_5j = if j >= 0 {
    pow5_abs.bits() as i32 - 1
  } else {
    -(pow5_abs.bits() as i32)
  };
  assert_eq!(power::floor_log2_pow5(j), log2_5j, "log2(5^{j})");
  let e = log2_5j - (bits - 1);
  let (diff, unit) = if j >= 0 && e >= 0 {
    let shift = e as usize;
    ((g << shift) - pow5_abs, BigInt::from(1u8) << shift)
  } else if j >= 0 {
    let shift = (-e) as usize;
    (g - (pow5_abs << shift), BigInt::from(1u8))
  } else {
    let shift = (-e) as usize;
    (
      g * pow5_abs - (BigInt::from(1u8) << shift),
      pow5_abs.clone(),
    )
  };
  assert!(
    diff >= BigInt::ZERO && diff < &unit * max_units,
    "power(j={j}, bits={bits}): diff={diff}, unit={unit}, max_units={max_units}"
  );
  assert_eq!(
    diff == BigInt::ZERO,
    (0..=exact_hi).contains(&j),
    "exactness of power(j={j}, bits={bits})"
  );
}

#[test]
fn wide_and_small_powers() {
  const W_ZERO: [u64; 4] = power::wide::power(0);
  const S_ZERO: u64 = power::small::power(0);
  assert_eq!(W_ZERO, [0, 0, 0, 1u64 << 63]);
  assert_eq!(S_ZERO, 1u64 << 63);

  // `small::power(j)` for every `j` from -64 to 45.
  {
    let mut pow5 = BigInt::from(1u8);
    for j in 0..=45 {
      let raw = power::small::power(j);
      assert_eq!(raw >> 63, 1, "small top bit at j={j}");
      check_power_value(j, &BigInt::from(raw), &pow5, 64, 1, 27);
      pow5 *= 5u8;
    }
    let mut pow5_neg = BigInt::from(5u8);
    for m in 1..=64 {
      let j = -m;
      let raw = power::small::power(j);
      assert_eq!(raw >> 63, 1, "small top bit at j={j}");
      check_power_value(j, &BigInt::from(raw), &pow5_neg, 64, 1, 27);
      pow5_neg *= 5u8;
    }
  }

  // `wide::power(j)`: Full -5022..=4967; Debug every 61st, both ends, -1, 0, 110, 111;
  // Miri -1, 0, 1, 111.
  match tier() {
    Tier::Full => {
      let mut pow5 = BigInt::from(1u8);
      for j in 0..=4967 {
        let raw = power::wide::power(j);
        assert_eq!(raw[3] >> 63, 1, "wide top bit at j={j}");
        let g = from_limbs(&raw, false);
        let bound = if j.unsigned_abs().is_multiple_of(54) {
          1
        } else {
          3
        };
        check_power_value(j, &g, &pow5, 256, bound, 110);
        pow5 *= 5u8;
      }
      let mut pow5_neg = BigInt::from(5u8);
      for m in 1..=5022 {
        let j = -m;
        let raw = power::wide::power(j);
        assert_eq!(raw[3] >> 63, 1, "wide top bit at j={j}");
        let g = from_limbs(&raw, false);
        let bound = if j.unsigned_abs().is_multiple_of(54) {
          1
        } else {
          3
        };
        check_power_value(j, &g, &pow5_neg, 256, bound, 110);
        pow5_neg *= 5u8;
      }
    }
    Tier::Debug | Tier::Miri => {
      let mut samples: Vec<i32> = if tier().is_miri() {
        Vec::from([-1, 0, 1, 111])
      } else {
        let mut list: Vec<i32> = (-5022..=4967).step_by(61).collect();
        list.extend([-5022, 4967, -1, 0, 110, 111]);
        list
      };
      samples.sort_unstable();
      samples.dedup();
      for j in samples {
        let raw = power::wide::power(j);
        assert_eq!(raw[3] >> 63, 1, "wide top bit at j={j}");
        let g = from_limbs(&raw, false);
        let pow5_abs = BigInt::from(5u8).pow(j.unsigned_abs());
        let bound = if j.unsigned_abs().is_multiple_of(54) {
          1
        } else {
          3
        };
        check_power_value(j, &g, &pow5_abs, 256, bound, 110);
      }
    }
  }
}

/// The least nonzero distances of `x * num / den` (`1 <= x <= top`) from the integer below and from
/// the integer above, as numerators over `den`.
fn nearest(num: &BigInt, den: &BigInt, top: u128) -> (Option<BigInt>, Option<BigInt>) {
  let mut low = num % den;
  if low.sign() == Sign::NoSign {
    return (None, None);
  }
  let mut at_low = 1u128;
  let mut high = den.clone();
  let mut at_high = 0u128;
  while at_low + at_high <= top {
    if low > high {
      let cap = BigInt::from((top - at_low) / at_high);
      let step = ((&low - 1u8) / &high).min(cap);
      let n = u128::try_from(&step).expect("continued-fraction step fits u128");
      if n == 0 {
        break;
      }
      low -= &high * n;
      at_low += n * at_high;
    } else {
      let cap = BigInt::from((top - at_high) / at_low);
      let step = ((&high - 1u8) / &low).min(cap);
      let n = u128::try_from(&step).expect("continued-fraction step fits u128");
      if n == 0 {
        break;
      }
      high -= &low * n;
      at_high += n * at_low;
    }
  }
  let gap = if at_high != 0 { Some(high) } else { None };
  (Some(low), gap)
}

#[inline(never)]
fn check_format_margins(
  model: Model,
  bits: i32,
  error: u8,
  seen: u32,
  expected_exponents: usize,
  stride: usize,
  pow5s: &[BigInt],
) {
  let p = model.precision();
  let q_lo = model.quantum();
  let q_hi = model.emax() - p as i32 + 1;
  let total_exponents = (q_hi - q_lo + 1) as usize;
  assert_eq!(total_exponents, expected_exponents);

  let error_limit = u128::from(error) * (1u128 << (p + 2));
  assert!(error_limit < (1u128 << seen));

  let mut counted = 0usize;
  for q in (q_lo..=q_hi).step_by(stride) {
    for narrow in [false, true] {
      if narrow && q == q_lo {
        continue;
      }
      let k = if narrow {
        power::floor_log10_three_quarters_pow2(q)
      } else {
        power::floor_log10_pow2(q)
      };
      let num = (&pow5s[(-k).max(0) as usize]) << ((q - k).max(0) as usize);
      let den = (&pow5s[k.max(0) as usize]) << ((k - q).max(0) as usize);
      let shift = bits - 1 - (q - k + power::floor_log2_pow5(-k));
      assert!(den <= num && (bits - 4..bits).contains(&shift));

      let (found_rest, found_gap) = if narrow {
        let mid = 1u128 << (p + 1);
        let mut min_rest: Option<BigInt> = None;
        let mut min_gap: Option<BigInt> = None;
        for x in [mid - 1, mid, mid + 2] {
          let r = (BigInt::from(x) * &num) % &den;
          if r.sign() != Sign::NoSign {
            let g = &den - &r;
            min_rest = Some(match min_rest {
              Some(cur) => cur.min(r),
              None => r,
            });
            min_gap = Some(match min_gap {
              Some(cur) => cur.min(g),
              None => g,
            });
          }
        }
        (min_rest, min_gap)
      } else {
        counted += 1;
        nearest(&num, &den, 1u128 << (p + 2))
      };

      let shift_u = shift as usize;
      if let Some(rest) = found_rest {
        assert!(
          (&rest << shift_u) >= (&den << (seen as usize)),
          "rest margin failed for {model:?} q={q} narrow={narrow}"
        );
      }
      if let Some(gap) = found_gap {
        assert!(
          (&gap << shift_u) > (BigInt::from(error_limit) * &den),
          "gap margin failed for {model:?} q={q} narrow={narrow}"
        );
      }
    }
  }
  if stride == 1 {
    assert_eq!(counted, expected_exponents);
  } else {
    assert!(counted > 0);
  }
}

#[test]
fn margins_of_products() {
  let max_pow5 = if tier().is_miri() { 16 } else { 5_000 };
  let mut pow5s = Vec::with_capacity(max_pow5 + 1);
  let mut cur = BigInt::from(1u8);
  pow5s.push(cur.clone());
  for _ in 0..max_pow5 {
    cur *= 5u8;
    pow5s.push(cur.clone());
  }

  if tier().is_miri() {
    check_format_margins(F8E5M2, 64, 1, 28, 30, 1, &pow5s);
    return;
  }

  let (f64_stride, wide_stride) = match tier() {
    Tier::Full => (1, 1),
    Tier::Debug => (61, 1_021),
    Tier::Miri => unreachable!(),
  };

  for (model, count) in [
    (F16, 30),
    (BF16, 254),
    (F8E4M3, 15),
    (F8E5M2, 30),
    (F6E2M3, 3),
    (F6E3M2, 7),
    (F4E2M1, 3),
    (F32, 254),
  ] {
    check_format_margins(model, 64, 1, 28, count, 1, &pow5s);
  }

  check_format_margins(F64, 256, 3, 120, 2_046, f64_stride, &pow5s);
  check_format_margins(F80, 256, 3, 120, 32_766, wide_stride, &pow5s);
  check_format_margins(F128, 256, 3, 120, 32_766, wide_stride, &pow5s);
}
