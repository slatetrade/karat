//! Tests for precision formatting (`{:.P}`, `{:.Pe}`, `{:.PE}`, `{:.P?}`) on
//! [`Float`](crate::Float): small formats and `f80`/`f128` against `core`, `f80` and `f128`
//! against an exact `num-bigint` model, literal rows, long-text FNV-1a digests, and all storages.

use core::{
  cmp::Ordering,
  fmt::{Debug, Display, LowerExp, UpperExp, Write as _},
};
use num_bigint::BigUint;
use std::{format, string::String, vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Model, StoragePattern,
  small_encodings,
};
use crate::{
  FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, tier},
};

macro_rules! assert_same_prec {
  ($x:expr, $y:expr, $p:expr, $bx:expr, $by:expr; $($fmt:literal),+ $(,)?) => {{
    $(
      $bx.clear();
      $by.clear();
      write!($bx, $fmt, $p, $x).unwrap();
      write!($by, $fmt, $p, $y).unwrap();
      assert_eq!($bx, $by, "format {} precision {}", $fmt, $p);
    )+
  }};
}

#[inline(never)]
fn check_small_precision_against_core<T>(
  model: Model,
  from_bits: fn(u128) -> T,
  to_f64: fn(&T) -> f64,
) where
  T: Copy + Display + Debug + LowerExp + UpperExp,
{
  const FULL_PRECS: &[usize] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 40, 133, 134,
    150, 1_000,
  ];
  const DEBUG_PRECS: &[usize] = &[0, 1, 2, 3, 5, 9, 14, 24, 134];
  const MIRI_PRECS: &[usize] = &[0, 5];

  let precisions = match tier() {
    Tier::Full => FULL_PRECS,
    Tier::Debug => DEBUG_PRECS,
    Tier::Miri => MIRI_PRECS,
  };
  let flag_precisions: &[usize] = match tier() {
    Tier::Miri => &[0, 5],
    Tier::Debug | Tier::Full => &[0, 1, 2, 5],
  };

  let encodings: Vec<u128> = match tier() {
    Tier::Miri => {
      let count = 1u128 << model.bits();
      vec![0, 1, model.max_bits(), count - 1]
    }
    Tier::Debug => {
      let step = if model.bits() == 16 { 211 } else { 1 };
      small_encodings(model.bits())
        .into_iter()
        .step_by(step)
        .collect()
    }
    Tier::Full => {
      let step = if model.bits() == 16 { 3 } else { 1 };
      small_encodings(model.bits())
        .into_iter()
        .step_by(step)
        .collect()
    }
  };

  let mut bx = String::with_capacity(256);
  let mut by = String::with_capacity(256);

  for bits in encodings {
    let x = from_bits(bits);
    let y = to_f64(&x);
    for &p in precisions {
      assert_same_prec!(
        x, y, p, &mut bx, &mut by;
        "{:.*}", "{:.*e}", "{:.*E}", "{:.*?}",
      );
    }
    for &p in flag_precisions {
      assert_same_prec!(
        x, y, p, &mut bx, &mut by;
        "{:+.*}", "{:12.*}", "{:<12.*}", "{:*^13.*e}", "{:012.*}", "{:+014.*E}", "{:6.*}",
      );
    }
  }
}

#[test]
fn small_formats_precision_matches_core() {
  check_small_precision_against_core(
    F16,
    |b| aliases::f16::from_bits(b as u16),
    aliases::f16::to_f64,
  );
  check_small_precision_against_core(BF16, |b| bf16::from_bits(b as u16), bf16::to_f64);
  check_small_precision_against_core(F8E4M3, |b| f8e4m3::from_bits(b as u8), f8e4m3::to_f64);
  check_small_precision_against_core(F8E5M2, |b| f8e5m2::from_bits(b as u8), f8e5m2::to_f64);
  check_small_precision_against_core(F6E2M3, |b| f6e2m3::from_bits(b as u8), f6e2m3::to_f64);
  check_small_precision_against_core(F6E3M2, |b| f6e3m2::from_bits(b as u8), f6e3m2::to_f64);
  check_small_precision_against_core(F4E2M1, |b| f4e2m1::from_bits(b as u8), f4e2m1::to_f64);
}

#[test]
fn wide_formats_from_f64_match_core() {
  let count = match tier() {
    Tier::Full => 1usize << 14,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };
  let mut words = Words::new(0x64_80_128);
  let mut bx = String::with_capacity(1200);
  let mut by = String::with_capacity(1200);

  for i in 0..count {
    let raw = words.next();
    let sign = raw & (1u64 << 63);
    let frac = raw & ((1u64 << 52) - 1);
    let bits = if tier().is_miri() || i % 4 == 1 {
      // Exponent near zero.
      let biased = 1023u64 - 20 + (words.next() % 41);
      sign | (biased << 52) | frac
    } else if i.is_multiple_of(4) {
      // Subnormal number.
      sign | if frac == 0 { 1 } else { frac }
    } else {
      raw
    };
    let y = f64::from_bits(bits);
    let x80 = f80::from_f64(y);
    let x128 = aliases::f128::from_f64(y);

    let p_small = (words.next() % 41) as usize;
    let p_large = (words.next() % 1_101) as usize;
    for p in [p_small, p_large] {
      assert_same_prec!(x80, y, p, &mut bx, &mut by; "{:.*}", "{:.*e}", "{:.*E}", "{:.*?}");
      assert_same_prec!(x128, y, p, &mut bx, &mut by; "{:.*}", "{:.*e}", "{:.*E}", "{:.*?}");
    }
  }
}

/// Divides `num` by `den` (`den > 0`), rounded half to even.
fn round_div_half_even(num: &BigUint, den: &BigUint) -> BigUint {
  if den.bits() == 1 {
    return num.clone();
  }
  let q = num / den;
  let r = num % den;
  let twice = &r << 1usize;
  match twice.cmp(den) {
    Ordering::Less => q,
    Ordering::Greater => q + 1u8,
    Ordering::Equal => {
      if q.iter_u64_digits().next().unwrap_or(0) % 2 == 1 {
        q + 1u8
      } else {
        q
      }
    }
  }
}

/// Rounds `significand * 2^exponent * 10^dec_shift` half to even by one integer division.
fn round_scaled_half_even(significand: u128, exponent: i32, dec_shift: i32) -> BigUint {
  let mut num = BigUint::from(significand);
  let mut den = BigUint::from(1u8);
  let pow2 = exponent + dec_shift;
  if pow2 >= 0 {
    num <<= pow2 as usize;
  } else {
    den <<= (-pow2) as usize;
  }
  if dec_shift >= 0 {
    num *= BigUint::from(5u8).pow(dec_shift as u32);
  } else {
    den *= BigUint::from(5u8).pow((-dec_shift) as u32);
  }
  round_div_half_even(&num, &den)
}

/// Compares `significand * 2^exponent` with `10^k`.
fn cmp_pow10(significand: u128, exponent: i32, k: i32) -> Ordering {
  let mut lhs = BigUint::from(significand);
  let mut rhs = BigUint::from(1u8);
  let diff2 = exponent - k;
  if diff2 >= 0 {
    lhs <<= diff2 as usize;
  } else {
    rhs <<= (-diff2) as usize;
  }
  if k >= 0 {
    rhs *= BigUint::from(5u8).pow(k as u32);
  } else {
    lhs *= BigUint::from(5u8).pow((-k) as u32);
  }
  lhs.cmp(&rhs)
}

/// Exact `floor(log10(significand * 2^exponent))` from comparisons with powers of ten.
fn exact_first(significand: u128, exponent: i32) -> i32 {
  let top_exp = exponent + (u128::BITS - significand.leading_zeros() - 1) as i32;
  let mut first = (f64::from(top_exp) * core::f64::consts::LOG10_2).floor() as i32;
  while cmp_pow10(significand, exponent, first) == Ordering::Less {
    first -= 1;
  }
  while cmp_pow10(significand, exponent, first + 1) != Ordering::Less {
    first += 1;
  }
  first
}

/// Exact text of `±significand * 2^exponent` rounded half to even to `precision` fraction digits,
/// positional or scientific.
fn exact_text(
  negative: bool,
  significand: u128,
  exponent: i32,
  first: i32,
  precision: u16,
  scientific: bool,
) -> String {
  let p = usize::from(precision);
  let sign = if negative { "-" } else { "" };
  if scientific {
    let mut exp = first;
    let n = round_scaled_half_even(significand, exponent, i32::from(precision) - exp);
    let mut s = n.to_str_radix(10);
    if s.len() == p + 2 {
      s.pop();
      exp += 1;
    }
    assert_eq!(s.len(), p + 1);
    if p == 0 {
      format!("{sign}{s}e{exp}")
    } else {
      format!("{sign}{}.{}e{exp}", &s[..1], &s[1..])
    }
  } else {
    if first + 1 + i32::from(precision) < 0 {
      if p == 0 {
        return format!("{sign}0");
      }
      let mut out = String::with_capacity(sign.len() + 2 + p);
      out.push_str(sign);
      out.push_str("0.");
      for _ in 0..p {
        out.push('0');
      }
      return out;
    }
    let n = round_scaled_half_even(significand, exponent, i32::from(precision));
    let s = n.to_str_radix(10);
    if p == 0 {
      return format!("{sign}{s}");
    }
    if s.len() <= p {
      let mut out = String::with_capacity(sign.len() + 2 + p);
      out.push_str(sign);
      out.push_str("0.");
      for _ in 0..(p - s.len()) {
        out.push('0');
      }
      out.push_str(&s);
      out
    } else {
      let split = s.len() - p;
      format!("{sign}{}.{}", &s[..split], &s[split..])
    }
  }
}

/// Compares `d * 10^j` with `2^k`.
fn cmp_d_pow10_with_pow2(d: u32, j: i32, k: i32) -> Ordering {
  let mut lhs = BigUint::from(d);
  let mut rhs = BigUint::from(1u8);
  let diff2 = j - k;
  if diff2 >= 0 {
    lhs <<= diff2 as usize;
  } else {
    rhs <<= (-diff2) as usize;
  }
  if j >= 0 {
    lhs *= BigUint::from(5u8).pow(j as u32);
  } else {
    rhs *= BigUint::from(5u8).pow((-j) as u32);
  }
  lhs.cmp(&rhs)
}

/// Returns the bit pattern of the positive normal float of `model` (`F80` or `F128`) nearest to
/// `d * 10^j` (`1 <= d < 1000`, `-4900 <= j <= 4900`).
fn nearest_decimal_bits(model: Model, d: u32, j: i32) -> u128 {
  let mut e2 = (f64::from(d).log2() + f64::from(j) * core::f64::consts::LOG2_10).floor() as i32;
  while cmp_d_pow10_with_pow2(d, j, e2) == Ordering::Less {
    e2 -= 1;
  }
  while cmp_d_pow10_with_pow2(d, j, e2 + 1) != Ordering::Less {
    e2 += 1;
  }
  let p = model.precision();
  let lsb_exp = e2 - (p as i32 - 1);
  let mut num = BigUint::from(d);
  let mut den = BigUint::from(1u8);
  let pow2 = j - lsb_exp;
  if pow2 >= 0 {
    num <<= pow2 as usize;
  } else {
    den <<= (-pow2) as usize;
  }
  if j >= 0 {
    num *= BigUint::from(5u8).pow(j as u32);
  } else {
    den *= BigUint::from(5u8).pow((-j) as u32);
  }
  let rounded = round_div_half_even(&num, &den);
  let mut m = u128::try_from(&rounded).expect("significand fits u128");
  if m == (1u128 << p) {
    m >>= 1;
    e2 += 1;
  }
  let biased = (e2 + model.bias()) as u128;
  if model.bits() == 80 {
    (biased << 64) | m
  } else {
    (biased << 112) | (m & ((1u128 << 112) - 1))
  }
}

#[inline(never)]
fn check_wide_against_model<T>(
  model: Model,
  seed: u64,
  from_bits: fn(u128) -> T,
  to_bits: fn(&T) -> u128,
  next_down: fn(&T) -> T,
  next_up: fn(&T) -> T,
) where
  T: Copy + Display + Debug + LowerExp + UpperExp,
{
  const BASE_PRECS: &[u16] = &[0, 1, 2, 17, 18, 19, 20, 33, 34, 35, 36, 37, 38, 39, 57];
  let total = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 48,
    Tier::Miri => 1,
  };

  let mut words = Words::new(seed);
  let mut patterns: Vec<u128> = Vec::with_capacity(total);

  if tier().is_miri() {
    patterns.push(nearest_decimal_bits(model, 1, -1));
  } else {
    let push_triple = |patterns: &mut Vec<u128>, d: u32, j: i32| {
      let center = from_bits(nearest_decimal_bits(model, d, j));
      patterns.push(to_bits(&next_down(&center)));
      patterns.push(to_bits(&center));
      patterns.push(to_bits(&next_up(&center)));
    };

    if tier().is_full() {
      for j in -60..=60 {
        for d in [1u32, 5, 25] {
          push_triple(&mut patterns, d, j);
        }
      }
      for j in [
        -4_900, -4_800, -3_000, -1_000, -320, 320, 1_000, 3_000, 4_800, 4_900,
      ] {
        push_triple(&mut patterns, 1, j);
        push_triple(&mut patterns, 5, j);
      }
      while patterns.len() + 3 <= total / 2 {
        let d = (words.next() % 999) as u32 + 1;
        let j = (words.next() % 121) as i32 - 60;
        push_triple(&mut patterns, d, j);
      }
    } else {
      for (d, j) in [
        (1u32, -60),
        (5, -1),
        (25, 0),
        (1, 16),
        (5, 19),
        (25, 60),
        (1, -4_900),
        (5, 4_900),
      ] {
        push_triple(&mut patterns, d, j);
      }
      for _ in 0..2 {
        let d = (words.next() % 999) as u32 + 1;
        let j = (words.next() % 121) as i32 - 60;
        push_triple(&mut patterns, d, j);
      }
    }

    let mask = u128::MAX >> (128 - model.bits());
    while patterns.len() < total {
      let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
      let fixed = if model.bits() == 80 && ((raw >> 64) & 0x7fff) != 0 {
        raw | (1u128 << 63)
      } else {
        raw
      };
      let (class, _) = model.decode(fixed);
      if matches!(
        class,
        Class::Subnormal | Class::Normal | Class::PseudoDenormal
      ) {
        patterns.push(fixed);
      }
    }
  }

  let mut got = String::with_capacity(256);
  for bits in patterns {
    let (_, negative) = model.decode(bits);
    let (significand, exponent) = model.finite(bits);
    let first = exact_first(significand, exponent);
    let x = from_bits(bits);

    let mut precs: Vec<u16> = Vec::from(BASE_PRECS);
    precs.push((words.next() % 221) as u16);
    precs.push((words.next() % 221) as u16);
    if first < 0 {
      for offset in [-2, -1, 0, 1] {
        let p = -first + offset;
        if p >= 0 && p <= i32::from(u16::MAX) {
          precs.push(p as u16);
        }
      }
    }
    precs.sort_unstable();
    precs.dedup();

    for p in precs {
      let expected_pos = exact_text(negative, significand, exponent, first, p, false);
      got.clear();
      write!(&mut got, "{:.*}", usize::from(p), x).unwrap();
      assert_eq!(got, expected_pos, "{model:?} bits={bits:#x} {{:.{p}}}");

      got.clear();
      write!(&mut got, "{:.*?}", usize::from(p), x).unwrap();
      assert_eq!(got, expected_pos, "{model:?} bits={bits:#x} {{:.{p}?}}");

      if p <= 220 {
        let expected_sci = exact_text(negative, significand, exponent, first, p, true);
        got.clear();
        write!(&mut got, "{:.*e}", usize::from(p), x).unwrap();
        assert_eq!(got, expected_sci, "{model:?} bits={bits:#x} {{:.{p}e}}");

        got.clear();
        write!(&mut got, "{:.*E}", usize::from(p), x).unwrap();
        assert_eq!(
          got,
          expected_sci.replace('e', "E"),
          "{model:?} bits={bits:#x} {{:.{p}E}}"
        );
      }
    }
  }
}

#[test]
fn f80_precision_matches_exact_model() {
  check_wide_against_model(
    F80,
    0xf80_0001,
    f80::from_bits,
    f80::to_bits,
    f80::next_down,
    f80::next_up,
  );
}

#[test]
fn f128_precision_matches_exact_model() {
  check_wide_against_model(
    F128,
    0xf128_0001,
    aliases::f128::from_bits,
    aliases::f128::to_bits,
    aliases::f128::next_down,
    aliases::f128::next_up,
  );
}

fn fnv1a(bytes: &[u8]) -> u64 {
  let mut hash = 0xcbf2_9ce4_8422_2325u64;
  for &b in bytes {
    hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
  }
  hash
}

fn check_long_text(text: &str, len: usize, hash: u64, prefix: &str, suffix: &str) {
  assert_eq!(text.len(), len);
  assert_eq!(fnv1a(text.as_bytes()), hash);
  assert!(
    text.starts_with(prefix),
    "expected prefix {prefix}, got {}",
    &text[..prefix.len().min(text.len())]
  );
  assert!(
    text.ends_with(suffix),
    "expected suffix {suffix}, got {}",
    &text[text.len().saturating_sub(suffix.len())..]
  );
}

#[test]
fn literal_precision_rows() {
  // Small formats, ties, carries, trailing zeros and sign of zeros.
  assert_eq!(format!("{:.0}", aliases::f16::from_bits(0x3800)), "0");
  assert_eq!(format!("{:.0}", aliases::f16::from_bits(0x3e00)), "2");
  assert_eq!(format!("{:.0}", aliases::f16::from_bits(0x4100)), "2");
  assert_eq!(format!("{:.0}", aliases::f16::from_bits(0x3801)), "1");
  assert_eq!(
    format!("{:.13}", aliases::f16::from_bits(0x2e66)),
    "0.0999755859375"
  );
  assert_eq!(
    format!("{:.16}", aliases::f16::from_bits(0x2e66)),
    "0.0999755859375000"
  );
  assert_eq!(format!("{:.3}", aliases::f16::from_bits(0x2e66)), "0.100");
  assert_eq!(format!("{:.2}", aliases::f16::from_bits(0x3bff)), "1.00");
  assert_eq!(format!("{:.2e}", aliases::f16::from_bits(0x7bff)), "6.55e4");
  assert_eq!(format!("{:.0e}", aliases::f16::from_bits(0x7bff)), "7e4");
  assert_eq!(format!("{:.3}", aliases::f16::from_bits(0x0001)), "0.000");
  assert_eq!(format!("{:.3}", aliases::f16::from_bits(0x8001)), "-0.000");
  assert_eq!(
    format!("{:.24}", aliases::f16::from_bits(0x0001)),
    "0.000000059604644775390625"
  );
  assert_eq!(format!("{:.2}", aliases::f16::from_bits(0x8000)), "-0.00");
  assert_eq!(format!("{:.2e}", aliases::f16::from_bits(0x0000)), "0.00e0");
  // Parity of a carry out of leading nines (9.5) and padding after carry.
  assert_eq!(format!("{:.0}", aliases::f16::from_bits(0x48c0)), "10");
  assert_eq!(format!("{:6.0}", aliases::f16::from_bits(0x48c0)), "    10");
  assert_eq!(format!("{:.0e}", aliases::f16::from_bits(0x48c0)), "1e1");
  assert_eq!(format!("{:.0e}", aliases::f16::from_bits(0x4940)), "1e1");

  assert_eq!(
    format!("{:.0}", bf16::from_bits(0x7f7f)),
    "338953138925153547590470800371487866880"
  );
  assert_eq!(format!("{:.5e}", bf16::from_bits(0x0001)), "9.18355e-41");

  assert_eq!(format!("{:.0}", f8e4m3::from_bits(0x7e)), "448");
  assert_eq!(format!("{:.4E}", f8e4m3::from_bits(0x01)), "1.9531E-3");

  assert_eq!(format!("{:.0}", f6e2m3::from_bits(0x1f)), "8");
  assert_eq!(format!("{:.1}", f6e3m2::from_bits(0x21)), "-0.1");
  assert_eq!(format!("{:.0}", f4e2m1::from_bits(0x9)), "-0");

  // `f80` rows.
  assert_eq!(
    format!("{:.25}", f80::from_bits(0x3ffb_cccc_cccc_cccc_cccd)),
    "0.1000000000000000000013553"
  );
  assert_eq!(
    format!("{:.2}", f80::from_bits(0x4034_8e1b_c9bf_03ff_ffff)),
    "10000000000000000.00"
  );
  assert_eq!(
    format!("{:.3}", f80::from_bits(0x4034_8e1b_c9bf_03ff_ffff)),
    "9999999999999999.999"
  );
  assert_eq!(
    format!("{:.20e}", f80::from_bits(0x7ffe_ffff_ffff_ffff_ffff)),
    "1.18973149535723176502e4932"
  );
  assert_eq!(
    format!("{:.10e}", f80::from_bits(0x0000_0000_0000_0000_0001)),
    "3.6451995319e-4951"
  );
  assert_eq!(
    format!("{:.5e}", f80::from_bits(0x0000_8000_0000_0000_0000)),
    "3.36210e-4932"
  );

  // `f128` rows, including ties after trailing nines following an even chunk.
  assert_eq!(
    format!(
      "{:.40}",
      aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a)
    ),
    "0.1000000000000000000000000000000000048148"
  );
  assert_eq!(
    format!(
      "{:.34e}",
      aliases::f128::from_bits(0x3ffb_9999_9999_9999_9999_9999_9999_999a)
    ),
    "1.0000000000000000000000000000000000e-1"
  );
  assert_eq!(
    format!(
      "{:.40}",
      aliases::f128::from_bits(0x3ffd_5555_5555_5555_5555_5555_5555_5555)
    ),
    "0.3333333333333333333333333333333333172839"
  );
  assert_eq!(
    format!(
      "{:.0}",
      aliases::f128::from_bits(0x403e_68d2_8e3f_0027_ffff_0000_0000_0000)
    ),
    "13000000000000000000"
  );
  assert_eq!(
    format!(
      "{:.0}",
      aliases::f128::from_bits(0x403e_68d2_8e3f_0027_fffd_0000_0000_0000)
    ),
    "12999999999999999998"
  );
  assert_eq!(
    format!(
      "{:.17}",
      aliases::f128::from_bits(0x4034_1c37_937e_07ff_ffff_ffff_ffff_ffff)
    ),
    "10000000000000000.00000000000000000"
  );
  assert_eq!(
    format!(
      "{:.18}",
      aliases::f128::from_bits(0x4034_1c37_937e_07ff_ffff_ffff_ffff_ffff)
    ),
    "9999999999999999.999999999999999998"
  );
  assert_eq!(
    format!(
      "{:.35e}",
      aliases::f128::from_bits(0x3ff1_a36e_2eb1_c432_ca57_a786_c226_809c)
    ),
    "9.99999999999999999999999999999999849e-5"
  );
  assert_eq!(
    format!(
      "{:.38e}",
      aliases::f128::from_bits(0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff)
    ),
    "1.18973149535723176508575932662800701620e4932"
  );
  assert_eq!(
    format!(
      "{:.38e}",
      aliases::f128::from_bits(0x0000_0000_0000_0000_0000_0000_0000_0001)
    ),
    "6.47517511943802511092443895822764655250e-4966"
  );
  assert_eq!(
    format!(
      "{:.0e}",
      aliases::f128::from_bits(0x8000_0000_0000_0000_0000_0000_0000_0001)
    ),
    "-6e-4966"
  );
}

#[test]
fn long_precision_texts_fnv1a() {
  if tier().is_miri() {
    return;
  }

  check_long_text(
    &format!(
      "{:.0}",
      aliases::f128::from_bits(0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff)
    ),
    4_933,
    0xb546_e6c7_30d4_0f76,
    "11897314953572317650",
    "1760403137363968",
  );
  check_long_text(
    &format!(
      "{:.16494}",
      aliases::f128::from_bits(0x0000_0000_0000_0000_0000_0000_0000_0001)
    ),
    16_496,
    0x9e36_3c59_d944_3e0f,
    "0.000000000000000000",
    "1822662353515625",
  );
  check_long_text(
    &format!(
      "{:.11528e}",
      aliases::f128::from_bits(0x0000_0000_0000_0000_0000_0000_0000_0001)
    ),
    11_536,
    0x1472_7aa4_7268_d40e,
    "6.475175119438025110",
    "2353515625e-4966",
  );
  check_long_text(
    &format!(
      "{:.11562e}",
      aliases::f128::from_bits(0x0001_ffff_ffff_ffff_ffff_ffff_ffff_ffff)
    ),
    11_570,
    0x4604_37ac_3519_ddc0,
    "6.724206286224187012",
    "7646484375e-4932",
  );
  check_long_text(
    &format!(
      "{:.11561e}",
      aliases::f128::from_bits(0x0001_ffff_ffff_ffff_ffff_ffff_ffff_ffff)
    ),
    11_569,
    0x41af_7dda_5447_0b28,
    "6.724206286224187012",
    "3764648438e-4932",
  );
  check_long_text(
    &format!(
      "{:.65535e}",
      aliases::f128::from_bits(0x0001_ffff_ffff_ffff_ffff_ffff_ffff_ffff)
    ),
    65_543,
    0x1e53_6fd0_6b82_f860,
    "6.724206286224187012",
    "0000000000e-4932",
  );
  check_long_text(
    &format!("{:.0}", f80::from_bits(0x7ffe_ffff_ffff_ffff_ffff)),
    4_933,
    0x142a_c37b_8a61_dfe2,
    "11897314953572317650",
    "2086811989770240",
  );
  check_long_text(
    &format!("{:.16445}", f80::from_bits(0x0000_0000_0000_0000_0001)),
    16_447,
    0x88e6_586c_9c59_1a0b,
    "0.000000000000000000",
    "3479766845703125",
  );
  check_long_text(
    &format!("{:.11513e}", f80::from_bits(0x0001_ffff_ffff_ffff_ffff)),
    11_521,
    0x50b8_8332_64fa_0141,
    "6.724206286224187012",
    "3154296875e-4932",
  );
  check_long_text(
    &format!(
      "{:.65535}",
      aliases::f128::from_bits(0x3fff_0000_0000_0000_0000_0000_0000_0000)
    ),
    65_537,
    0xf62e_849a_98c9_9ae2,
    "1.000000000000000000",
    "0000000000000000",
  );
  check_long_text(
    &format!("{:.133}", bf16::from_bits(0x0001)),
    135,
    0xf011_8516_0438_391c,
    "0.000000000000000000",
    "5603790283203125",
  );
}

#[inline(never)]
fn check_storage_precision<E, M, C, R>(
  from_bits: fn(R) -> Float<E, M, C, R>,
  samples: &[u128; 8],
  expected: &[[String; 2]; 8],
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  for (i, &bits) in samples.iter().enumerate() {
    let val = from_bits(R::from_u128(bits));
    assert_eq!(format!("{val:.3}"), expected[i][0]);
    assert_eq!(format!("{val:.20e}"), expected[i][1]);
  }
}

fn reference_precision<T: Copy + Display + LowerExp>(
  samples: &[u128; 8],
  from_bits: fn(u128) -> T,
) -> [[String; 2]; 8] {
  core::array::from_fn(|i| {
    let x = from_bits(samples[i]);
    [format!("{x:.3}"), format!("{x:.20e}")]
  })
}

macro_rules! check_storage {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $samples:expr, $expected:expr) => {
    #[inline(never)]
    fn $fn_name(samples: &[u128; 8], expected: &[[String; 2]; 8]) {
      type F = Float<$e, $m, $c, $r>;
      check_storage_precision::<$e, $m, $c, $r>(F::from_bits, samples, expected);
    }
    $fn_name($samples, $expected);
  };
}

#[test]
fn storages_write_identical_precision_texts() {
  // `f16`
  let f16_samples: [u128; 8] = [
    0x0000, 0x8000, 0x0001, 0x2e66, 0x48c0, 0x7bff, 0x7c00, 0xfe01,
  ];
  let f16_ref = reference_precision(&f16_samples, |b| aliases::f16::from_bits(b as u16));
  check_storage!(f16_u16, U5, U10, Ieee, u16, &f16_samples, &f16_ref);
  check_storage!(f16_u32, U5, U10, Ieee, u32, &f16_samples, &f16_ref);
  check_storage!(f16_u128, U5, U10, Ieee, u128, &f16_samples, &f16_ref);
  check_storage!(f16_u8_2, U5, U10, Ieee, [u8; 2], &f16_samples, &f16_ref);
  check_storage!(f16_u8_3, U5, U10, Ieee, [u8; 3], &f16_samples, &f16_ref);
  check_storage!(f16_u16_1, U5, U10, Ieee, [u16; 1], &f16_samples, &f16_ref);
  check_storage!(f16_u64_1, U5, U10, Ieee, [u64; 1], &f16_samples, &f16_ref);
  check_storage!(f16_u128_1, U5, U10, Ieee, [u128; 1], &f16_samples, &f16_ref);

  // `bf16`
  let bf16_samples: [u128; 8] = [
    0x0000, 0x8000, 0x0001, 0x3dcd, 0x3f80, 0x7f7f, 0xff80, 0x7fc0,
  ];
  let bf16_ref = reference_precision(&bf16_samples, |b| bf16::from_bits(b as u16));
  check_storage!(bf16_u16, U8, U7, Ieee, u16, &bf16_samples, &bf16_ref);
  check_storage!(bf16_u32, U8, U7, Ieee, u32, &bf16_samples, &bf16_ref);
  check_storage!(bf16_u8_2, U8, U7, Ieee, [u8; 2], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u8_3, U8, U7, Ieee, [u8; 3], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u16_1, U8, U7, Ieee, [u16; 1], &bf16_samples, &bf16_ref);
  check_storage!(bf16_u64_1, U8, U7, Ieee, [u64; 1], &bf16_samples, &bf16_ref);
  check_storage!(
    bf16_u128_1,
    U8,
    U7,
    Ieee,
    [u128; 1],
    &bf16_samples,
    &bf16_ref
  );

  // `f8e4m3`
  let e4m3_samples: [u128; 8] = [0x00, 0x80, 0x01, 0x38, 0x3a, 0x7e, 0xfe, 0x7f];
  let e4m3_ref = reference_precision(&e4m3_samples, |b| f8e4m3::from_bits(b as u8));
  check_storage!(e4m3_u8, U4, U3, NanOnly, u8, &e4m3_samples, &e4m3_ref);
  check_storage!(e4m3_u32, U4, U3, NanOnly, u32, &e4m3_samples, &e4m3_ref);
  check_storage!(
    e4m3_u8_1,
    U4,
    U3,
    NanOnly,
    [u8; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u8_2,
    U4,
    U3,
    NanOnly,
    [u8; 2],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u16_1,
    U4,
    U3,
    NanOnly,
    [u16; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u64_1,
    U4,
    U3,
    NanOnly,
    [u64; 1],
    &e4m3_samples,
    &e4m3_ref
  );
  check_storage!(
    e4m3_u128_1,
    U4,
    U3,
    NanOnly,
    [u128; 1],
    &e4m3_samples,
    &e4m3_ref
  );

  // `f8e5m2`
  let e5m2_samples: [u128; 8] = [0x00, 0x80, 0x01, 0x2e, 0x3c, 0x7b, 0x7c, 0xff];
  let e5m2_ref = reference_precision(&e5m2_samples, |b| f8e5m2::from_bits(b as u8));
  check_storage!(e5m2_u8, U5, U2, Ieee, u8, &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u32, U5, U2, Ieee, u32, &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u8_1, U5, U2, Ieee, [u8; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u8_2, U5, U2, Ieee, [u8; 2], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u16_1, U5, U2, Ieee, [u16; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(e5m2_u64_1, U5, U2, Ieee, [u64; 1], &e5m2_samples, &e5m2_ref);
  check_storage!(
    e5m2_u128_1,
    U5,
    U2,
    Ieee,
    [u128; 1],
    &e5m2_samples,
    &e5m2_ref
  );

  // `f6e2m3`
  let f6e2m3_samples: [u128; 8] = [0x00, 0x20, 0x01, 0x02, 0x0c, 0x1f, 0x28, 0x3f];
  let f6e2m3_ref = reference_precision(&f6e2m3_samples, |b| f6e2m3::from_bits(b as u8));
  check_storage!(
    f6e2m3_u8,
    U2,
    U3,
    FiniteOnly,
    u8,
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u32,
    U2,
    U3,
    FiniteOnly,
    u32,
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u8_1,
    U2,
    U3,
    FiniteOnly,
    [u8; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u8_2,
    U2,
    U3,
    FiniteOnly,
    [u8; 2],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u16_1,
    U2,
    U3,
    FiniteOnly,
    [u16; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u64_1,
    U2,
    U3,
    FiniteOnly,
    [u64; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );
  check_storage!(
    f6e2m3_u128_1,
    U2,
    U3,
    FiniteOnly,
    [u128; 1],
    &f6e2m3_samples,
    &f6e2m3_ref
  );

  // `f6e3m2`
  let f6e3m2_samples: [u128; 8] = [0x00, 0x20, 0x01, 0x21, 0x0c, 0x1f, 0x34, 0x3f];
  let f6e3m2_ref = reference_precision(&f6e3m2_samples, |b| f6e3m2::from_bits(b as u8));
  check_storage!(
    f6e3m2_u8,
    U3,
    U2,
    FiniteOnly,
    u8,
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u32,
    U3,
    U2,
    FiniteOnly,
    u32,
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u8_1,
    U3,
    U2,
    FiniteOnly,
    [u8; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u8_2,
    U3,
    U2,
    FiniteOnly,
    [u8; 2],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u16_1,
    U3,
    U2,
    FiniteOnly,
    [u16; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u64_1,
    U3,
    U2,
    FiniteOnly,
    [u64; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );
  check_storage!(
    f6e3m2_u128_1,
    U3,
    U2,
    FiniteOnly,
    [u128; 1],
    &f6e3m2_samples,
    &f6e3m2_ref
  );

  // `f4e2m1`
  let f4e2m1_samples: [u128; 8] = [0x0, 0x8, 0x1, 0x9, 0x4, 0x7, 0xc, 0xf];
  let f4e2m1_ref = reference_precision(&f4e2m1_samples, |b| f4e2m1::from_bits(b as u8));
  check_storage!(
    f4e2m1_u8,
    U2,
    U1,
    FiniteOnly,
    u8,
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u32,
    U2,
    U1,
    FiniteOnly,
    u32,
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u8_1,
    U2,
    U1,
    FiniteOnly,
    [u8; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u8_2,
    U2,
    U1,
    FiniteOnly,
    [u8; 2],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u16_1,
    U2,
    U1,
    FiniteOnly,
    [u16; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u64_1,
    U2,
    U1,
    FiniteOnly,
    [u64; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );
  check_storage!(
    f4e2m1_u128_1,
    U2,
    U1,
    FiniteOnly,
    [u128; 1],
    &f4e2m1_samples,
    &f4e2m1_ref
  );

  // `f80`
  let f80_samples: [u128; 8] = if tier().is_miri() {
    [
      0x0000_0000_0000_0000_0000,
      0x8000_0000_0000_0000_0000,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x3fff_8000_0000_0000_0000,
      0xbfff_8000_0000_0000_0000,
      0x4034_8e1b_c9bf_03ff_ffff,
      0x7fff_8000_0000_0000_0000,
      0x3fff_0000_0000_0000_0000,
    ]
  } else {
    [
      0x0000_0000_0000_0000_0000,
      0x8000_0000_0000_0000_0000,
      0x0000_0000_0000_0000_0001,
      0x0000_8000_0000_0000_0000,
      0x3ffb_cccc_cccc_cccc_cccd,
      0x7ffe_ffff_ffff_ffff_ffff,
      0x7fff_8000_0000_0000_0000,
      0x3fff_0000_0000_0000_0000,
    ]
  };
  let f80_ref = reference_precision(&f80_samples, f80::from_bits);
  check_storage!(f80_u128, U15, U64, X87, u128, &f80_samples, &f80_ref);
  check_storage!(f80_u8_10, U15, U64, X87, [u8; 10], &f80_samples, &f80_ref);
  check_storage!(f80_u16_5, U15, U64, X87, [u16; 5], &f80_samples, &f80_ref);
  check_storage!(f80_u32_3, U15, U64, X87, [u32; 3], &f80_samples, &f80_ref);
  check_storage!(f80_u64_2, U15, U64, X87, [u64; 2], &f80_samples, &f80_ref);
  check_storage!(f80_u128_1, U15, U64, X87, [u128; 1], &f80_samples, &f80_ref);
  check_storage!(f80_u64_3, U15, U64, X87, [u64; 3], &f80_samples, &f80_ref);

  // `f128`
  let f128_samples: [u128; 8] = if tier().is_miri() {
    [
      0x0000_0000_0000_0000_0000_0000_0000_0000,
      0x8000_0000_0000_0000_0000_0000_0000_0000,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
      0xbfff_0000_0000_0000_0000_0000_0000_0000,
      0x4034_1c37_937e_07ff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7fff_8000_0000_0000_0000_0000_0000_0000,
    ]
  } else {
    [
      0x0000_0000_0000_0000_0000_0000_0000_0000,
      0x8000_0000_0000_0000_0000_0000_0000_0000,
      0x0000_0000_0000_0000_0000_0000_0000_0001,
      0x3ffb_9999_9999_9999_9999_9999_9999_999a,
      0x4034_1c37_937e_07ff_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x7fff_0000_0000_0000_0000_0000_0000_0000,
      0x7fff_8000_0000_0000_0000_0000_0000_0000,
    ]
  };
  let f128_ref = reference_precision(&f128_samples, aliases::f128::from_bits);
  check_storage!(f128_u128, U15, U112, Ieee, u128, &f128_samples, &f128_ref);
  check_storage!(
    f128_u8_16,
    U15,
    U112,
    Ieee,
    [u8; 16],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u16_8,
    U15,
    U112,
    Ieee,
    [u16; 8],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u32_4,
    U15,
    U112,
    Ieee,
    [u32; 4],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u64_2,
    U15,
    U112,
    Ieee,
    [u64; 2],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u128_1,
    U15,
    U112,
    Ieee,
    [u128; 1],
    &f128_samples,
    &f128_ref
  );
  check_storage!(
    f128_u64_3,
    U15,
    U112,
    Ieee,
    [u64; 3],
    &f128_samples,
    &f128_ref
  );
}
