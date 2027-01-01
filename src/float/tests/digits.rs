//! Tests for [`Digits`](crate::float::digits::Digits) against `num-bigint`: exact decimal digits
//! across chunk sizes, buffer limits, the room for the digits of a decimal, `compare_half`, and
//! constant evaluation.

use core::{cmp::Ordering, fmt::Write as _};
use num_bigint::BigUint;
use std::{string::String, vec::Vec};

use super::{BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, Model, small_encodings};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{
  DynamicDecimalError,
  float::dynamic::{binary_digits_room, read_binary_digits},
  int::float::FloatParts,
};
use crate::{
  bigint::{Tier, tier},
  float::digits::{CHUNK, Digits, LONG_LIMBS, SHORT_EXPONENT, SHORT_LIMBS},
};

const SIZES: [&[u32]; 2] = [&[CHUNK], &[1, 7, CHUNK, 3]];

/// Takes every digit from `Digits` in chunks of `sizes` in turn, zero-padded to each returned
/// count, and returns the joined decimal text together with `first()`.
fn all_digits(limbs: &mut [u64], significand: u128, exponent: i32, sizes: &[u32]) -> (String, i32) {
  let mut digits = Digits::new(limbs, significand, exponent);
  let first = digits.first();
  let mut out = String::new();
  let mut idx = 0;
  loop {
    let size = sizes[idx % sizes.len()];
    idx += 1;
    let (chunk, count) = digits.take(size);
    if count == 0 {
      break;
    }
    write!(&mut out, "{chunk:0width$}", width = count as usize).unwrap();
  }
  (out, first)
}

/// Computes the exact integer `m * 2^max(e, 0) * 5^places` after making `significand` odd (`m`,
/// `e`), with `places = max(-e, 0)`.
fn oracle_integer(significand: u128, exponent: i32) -> (BigUint, u32) {
  let zeros = significand.trailing_zeros();
  let odd = significand >> zeros;
  let exp = exponent + zeros as i32;
  let places = (-exp).max(0) as u32;
  let mut value = BigUint::from(odd);
  if exp > 0 {
    value <<= exp as usize;
  }
  if places > 0 {
    value *= BigUint::from(5u8).pow(places);
  }
  (value, places)
}

fn check_compare_half(
  limbs: &mut [u64],
  significand: u128,
  exponent: i32,
  integer: &BigUint,
  len: u32,
) {
  let mut ks = Vec::from([
    0,
    1,
    18,
    19,
    20,
    len.saturating_sub(3),
    len.saturating_sub(2),
    len.saturating_sub(1),
    len,
  ]);
  ks.retain(|&k| k <= len);
  ks.sort_unstable();
  ks.dedup();

  for k in ks {
    let mut digits = Digits::new(limbs, significand, exponent);
    let mut remaining = k;
    while remaining > 0 {
      let step = remaining.min(CHUNK);
      let (_, read) = digits.take(step);
      assert!(read > 0, "digits ended early at k={k} of {len}");
      remaining -= read;
    }
    let got = digits.compare_half();
    let expected = if k == len {
      Ordering::Less
    } else {
      let unit = BigUint::from(10u8).pow(len - k);
      let rest = integer % &unit;
      let half = unit >> 1usize;
      rest.cmp(&half)
    };
    assert_eq!(
      got, expected,
      "compare_half mismatch for ({significand:#x}, {exponent}) at k={k}/{len}"
    );
  }
}

fn check_entry(limbs: &mut [u64], significand: u128, exponent: i32, with_half: bool) {
  let (integer, places) = oracle_integer(significand, exponent);
  let expected_digits = integer.to_str_radix(10);
  let expected_first = expected_digits.len() as i32 - 1 - places as i32;

  for sizes in SIZES {
    let (got_digits, got_first) = all_digits(limbs, significand, exponent, sizes);
    assert_eq!(
      got_first, expected_first,
      "first mismatch for ({significand:#x}, {exponent}) with sizes {sizes:?}"
    );
    assert_eq!(
      got_digits, expected_digits,
      "digits mismatch for ({significand:#x}, {exponent}) with sizes {sizes:?}"
    );
  }

  if with_half {
    check_compare_half(
      limbs,
      significand,
      exponent,
      &integer,
      expected_digits.len() as u32,
    );
  }
}

#[inline(never)]
fn check_small_format_digits(model: Model, limbs: &mut [u64; SHORT_LIMBS]) {
  let step = if tier().is_debug() && model.bits() == 16 {
    61
  } else {
    1
  };
  let encodings = small_encodings(model.bits());
  for &bits in encodings.iter().step_by(step) {
    let (class, neg) = model.decode(bits);
    if neg
      || !matches!(
        class,
        Class::Subnormal | Class::Normal | Class::PseudoDenormal
      )
    {
      continue;
    }
    let (significand, exponent) = model.finite(bits);
    check_entry(limbs, significand, exponent, true);
  }
}

#[test]
fn digits_small_formats() {
  let mut limbs = [0; SHORT_LIMBS];
  // Trailing decimal zeros on an integer (`125 * 2^3 = 1000`) and trailing binary zeros stripped
  // (`1024 * 2^-10 = 1`).
  check_entry(&mut limbs, 125, 3, true);
  check_entry(&mut limbs, 1024, -10, true);

  check_small_format_digits(F8E4M3, &mut limbs);
  check_small_format_digits(F8E5M2, &mut limbs);
  check_small_format_digits(F6E2M3, &mut limbs);
  check_small_format_digits(F6E3M2, &mut limbs);
  check_small_format_digits(F4E2M1, &mut limbs);
  check_small_format_digits(F16, &mut limbs);
  check_small_format_digits(BF16, &mut limbs);
}

#[test]
fn digits_buffer_ends() {
  let mut short = [0; SHORT_LIMBS];
  if tier().is_miri() {
    check_entry(&mut short, 1, -30, true);
    check_entry(&mut short, 3, 20, true);
    return;
  }

  let significands: [u128; 4] = [(1u128 << 116) - 1, (1u128 << 113) - 1, 1, 6];
  let limit = SHORT_EXPONENT as i32;
  let step = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 16usize,
    Tier::Miri => unreachable!(),
  };
  for exp in (-limit..=limit).step_by(step) {
    for &sig in &significands {
      let with_half = sig == significands[0] && (exp == -limit || exp == limit);
      check_entry(&mut short, sig, exp, with_half);
    }
  }
  // Ensure the upper end is always checked even if a step ever missed it.
  if !(2 * limit as usize).is_multiple_of(step) {
    for &sig in &significands {
      check_entry(&mut short, sig, limit, sig == significands[0]);
    }
  }

  let mut long = [0; LONG_LIMBS];
  let extremes: [(u128, i32, bool); 7] = [
    ((1u128 << 116) - 1, 16_268, true),
    (1u128 << 114, 16_270, false),
    (1, 16_383, false),
    ((1u128 << 113) - 1, -16_494, false),
    (1, -16_494, true),
    ((1u128 << 114) - 1, -16_610, false),
    ((1u128 << 116) - 1, -16_610, false),
  ];
  for (sig, exp, with_half) in extremes {
    check_entry(&mut long, sig, exp, with_half);
  }
}

/// Next to a power of two a bit length tells least about the number of digits.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn digits_of_every_f64_exponent_fit_their_room() {
  let step = if tier().is_miri() { 101 } else { 1 };
  let mut out = [0; 800];
  for exponent in (-1074..=971).step_by(step) {
    for significand in [1, (1 << 52) + 1, (1 << 53) - 1] {
      let (integer, places) = oracle_integer(significand, exponent);
      let text = integer.to_str_radix(10);
      let parts = FloatParts {
        negative: false,
        significand,
        exponent,
        precision: 53,
      };
      // All of the digits, the first of them, and none.
      for cut in [0, text.len() - 1, text.len()] {
        let scale = places as i32 - cut as i32;
        let digits = text.len() - cut;
        for most in [digits, digits + 1] {
          let room = binary_digits_room(parts, scale, most as u32);
          assert!(
            room <= digits + 1,
            "({significand:#x}, {exponent}) at {scale}"
          );
          let read = read_binary_digits(parts, scale, most as u32, true, &mut out[..room]).unwrap();
          assert_eq!(read.total_digits, digits);
          assert!(text.as_bytes().starts_with(&out[..read.written]));
        }
        // With a digit too many nothing is written.
        if digits > 0 {
          let read = read_binary_digits(parts, scale, digits as u32 - 1, true, &mut []);
          assert_eq!(read, Err(DynamicDecimalError::OutOfRange));
        }
      }
    }
  }
}

const HALF_DIGITS: ((u64, u32), i32, Ordering, Ordering) = {
  let mut limbs = [0; SHORT_LIMBS];
  let mut digits = Digits::new(&mut limbs, 1, -1);
  let first = digits.first();
  let before = digits.compare_half();
  let taken = digits.take(CHUNK);
  let after = digits.compare_half();
  (taken, first, before, after)
};

#[test]
fn digits_const_eval() {
  assert_eq!(HALF_DIGITS, ((5, 1), -1, Ordering::Equal, Ordering::Less));
}
