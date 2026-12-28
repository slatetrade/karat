//! Conversion tests: every decision region across format pairs, random tests against the exact
//! model and `rustc_apfloat`, the special-value tables, exhaustive small-format outputs, the
//! `f128` bridge, round trips, and storage parity across all storages.

use num_bigint::BigInt;
use rustc_apfloat::{Float as _, FloatConvert, Round, ieee};
use std::{vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, Model,
  StoragePattern,
  exact::{self, Exact},
  order::model_quiet,
  small_encodings, wide_patterns,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, FromFloatError, Ieee, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{
    MODES, Tier,
    floats::{Words, pow2},
    tier,
  },
  float::format::{Binary32, Binary64, Spec},
};

pub(super) const APFLOAT_MODES: [(RoundingMode, Round); 5] = [
  (RoundingMode::HalfEven, Round::NearestTiesToEven),
  (RoundingMode::HalfUp, Round::NearestTiesToAway),
  (RoundingMode::Ceiling, Round::TowardPositive),
  (RoundingMode::Floor, Round::TowardNegative),
  (RoundingMode::Down, Round::TowardZero),
];

/// The canonical non-negative finite pattern immediately above `b`
/// (requires `b < model.max_bits()`).
fn next_canonical(model: Model, b: u128) -> u128 {
  match model.kind {
    Kind::X87 => {
      let sig_mask = u128::MAX >> (128 - model.sig_bits);
      let j_mask = 1u128 << (model.sig_bits - 1);
      if b == j_mask - 1 {
        (1u128 << model.sig_bits) | j_mask
      } else if (b & sig_mask) == sig_mask {
        let exp = (b >> model.sig_bits) + 1;
        (exp << model.sig_bits) | j_mask
      } else {
        b + 1
      }
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => b + 1,
  }
}

/// The bits that `(k * 2^s + c) * 2^(step - s)`, with `0 <= c < 2^s`, rounds to in `target`, and
/// whether it overflows, where `b` holds `k * 2^step` and `mid` is `2^(s - 1)`: the rule of each
/// mode, written out.
fn gap_expected(
  target: Model,
  b: u128,
  negative: bool,
  c: u128,
  mid: u128,
  k_odd: bool,
  mode: RoundingMode,
) -> (u128, bool) {
  let sign = if negative {
    1u128 << (target.bits() - 1)
  } else {
    0
  };
  if c == 0 {
    return (sign | b, false);
  }
  let away = match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::HalfUp => c >= mid,
    RoundingMode::HalfDown => c > mid,
    RoundingMode::HalfEven => c > mid || (c == mid && k_odd),
    RoundingMode::Up05 => !k_odd,
  };
  if !away {
    (sign | b, false)
  } else if b == target.max_bits() {
    (exact::overflow_bits(target, negative, mode), true)
  } else {
    (sign | next_canonical(target, b), false)
  }
}

/// Five-form conversion operations from source bits `u128` into a
/// target `Float` (returning `u128`).
struct FromForms {
  from: fn(u128) -> u128,
  round: fn(u128, RoundingMode) -> u128,
  saturating: fn(u128, RoundingMode) -> u128,
  checked: fn(u128, RoundingMode) -> Option<u128>,
  exact: fn(u128) -> Result<u128, FromFloatError>,
}

macro_rules! from_f32_forms {
  ($ty:ty) => {
    FromForms {
      from: |b| {
        <$ty>::from_f32(f32::from_bits(b as u32))
          .to_bits()
          .to_u128()
      },
      round: |b, m| {
        <$ty>::round_from_f32(f32::from_bits(b as u32), m)
          .to_bits()
          .to_u128()
      },
      saturating: |b, m| {
        <$ty>::saturating_from_f32(f32::from_bits(b as u32), m)
          .to_bits()
          .to_u128()
      },
      checked: |b, m| {
        <$ty>::checked_from_f32(f32::from_bits(b as u32), m).map(|v| v.to_bits().to_u128())
      },
      exact: |b| <$ty>::exact_from_f32(f32::from_bits(b as u32)).map(|v| v.to_bits().to_u128()),
    }
  };
}

macro_rules! from_f64_forms {
  ($ty:ty) => {
    FromForms {
      from: |b| {
        <$ty>::from_f64(f64::from_bits(b as u64))
          .to_bits()
          .to_u128()
      },
      round: |b, m| {
        <$ty>::round_from_f64(f64::from_bits(b as u64), m)
          .to_bits()
          .to_u128()
      },
      saturating: |b, m| {
        <$ty>::saturating_from_f64(f64::from_bits(b as u64), m)
          .to_bits()
          .to_u128()
      },
      checked: |b, m| {
        <$ty>::checked_from_f64(f64::from_bits(b as u64), m).map(|v| v.to_bits().to_u128())
      },
      exact: |b| <$ty>::exact_from_f64(f64::from_bits(b as u64)).map(|v| v.to_bits().to_u128()),
    }
  };
}

macro_rules! from_f128_forms {
  ($ty:ty) => {
    FromForms {
      from: |b| {
        <$ty>::from_f128(aliases::f128::from_bits(b))
          .to_bits()
          .to_u128()
      },
      round: |b, m| {
        <$ty>::round_from_f128(aliases::f128::from_bits(b), m)
          .to_bits()
          .to_u128()
      },
      saturating: |b, m| {
        <$ty>::saturating_from_f128(aliases::f128::from_bits(b), m)
          .to_bits()
          .to_u128()
      },
      checked: |b, m| {
        <$ty>::checked_from_f128(aliases::f128::from_bits(b), m).map(|v| v.to_bits().to_u128())
      },
      exact: |b| <$ty>::exact_from_f128(aliases::f128::from_bits(b)).map(|v| v.to_bits().to_u128()),
    }
  };
}

fn small_target_gaps(target: Model, expected_full: usize) -> Vec<u128> {
  let max = target.max_bits();
  match tier() {
    Tier::Full => {
      let gaps: Vec<u128> = (0..=max).collect();
      assert_eq!(gaps.len(), expected_full, "gap count for {target:?}");
      gaps
    }
    Tier::Debug => {
      if target.bits() <= 8 {
        (0..=max).collect()
      } else {
        let mut gaps: Vec<u128> = (0..=max).step_by(97).collect();
        if gaps.last().copied() != Some(max) {
          gaps.push(max);
        }
        gaps
      }
    }
    Tier::Miri => {
      let max_sub = (1u128 << target.sig_bits) - 1;
      let min_norm = 1u128 << target.sig_bits;
      vec![0, max_sub, min_norm, max]
    }
  }
}

fn wide_target_gaps(target: Model, seed: u64) -> Vec<u128> {
  let max = target.max_bits();
  let (max_sub, min_norm) = match target.kind {
    Kind::X87 => {
      let j = 1u128 << (target.sig_bits - 1);
      (j - 1, (1u128 << target.sig_bits) | j)
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => {
      let m = 1u128 << target.sig_bits;
      (m - 1, m)
    }
  };
  let count = match tier() {
    Tier::Full => 65_536,
    Tier::Debug => 512,
    Tier::Miri => return vec![0, max_sub, min_norm, max],
  };
  let mut gaps = vec![0, 1, max_sub, min_norm, max];
  let mut words = Words::new(seed);
  let exp_limit = match target.kind {
    Kind::Ieee | Kind::X87 => (1u128 << target.exp_bits) - 1,
    Kind::NanOnly | Kind::FiniteOnly => 1u128 << target.exp_bits,
  };
  let sig_mask = u128::MAX >> (128 - target.sig_bits);
  while gaps.len() < count {
    let exp = u128::from(words.next()) % exp_limit;
    let raw_sig = ((u128::from(words.next()) << 64) | u128::from(words.next())) & sig_mask;
    let sig = match target.kind {
      Kind::X87 => {
        let j = 1u128 << (target.sig_bits - 1);
        if exp == 0 { raw_sig & !j } else { raw_sig | j }
      }
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => raw_sig,
    };
    let pat = (exp << target.sig_bits) | sig;
    if pat <= max {
      gaps.push(pat);
    }
  }
  gaps
}

#[inline(never)]
fn check_decision_regions_into(
  src: Model,
  dst: Model,
  s: u32,
  gaps: &[u128],
  has_beyond: bool,
  forms: &FromForms,
) {
  let mid = 1u128 << (s - 1);
  let offsets = [
    0u128,
    1,
    1u128 << (s - 2),
    mid - 1,
    mid,
    mid + 1,
    3u128 << (s - 2),
    (1u128 << s) - 1,
  ];
  let dst_sign_bit = 1u128 << (dst.bits() - 1);

  for &b in gaps {
    let (k, step) = dst.finite(b);
    let k_odd = (k & 1) == 1;
    let is_max = b == dst.max_bits();
    for &c in &offsets {
      let sig_big = (BigInt::from(k) << (s as usize)) + BigInt::from(c);
      let exp = step - s as i32;
      for negative in [false, true] {
        let src_bits = exact::encode(src, negative, &sig_big, exp);
        let exp_exact = if c == 0 {
          Ok((if negative { dst_sign_bit } else { 0 }) | b)
        } else if is_max {
          Err(if negative {
            FromFloatError::NegOverflow
          } else {
            FromFloatError::PosOverflow
          })
        } else {
          Err(FromFloatError::Inexact)
        };
        assert_eq!(
          (forms.exact)(src_bits),
          exp_exact,
          "exact {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative}"
        );

        for mode in MODES {
          let (exp_round, overflow) = gap_expected(dst, b, negative, c, mid, k_odd, mode);
          let exp_sat = if overflow {
            (if negative { dst_sign_bit } else { 0 }) | dst.max_bits()
          } else {
            exp_round
          };
          let exp_chk = if overflow { None } else { Some(exp_round) };

          assert_eq!(
            (forms.round)(src_bits, mode),
            exp_round,
            "round {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative} mode={mode:?}"
          );
          if mode.is_half_even() {
            assert_eq!(
              (forms.from)(src_bits),
              exp_round,
              "from {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative}"
            );
          }
          assert_eq!(
            (forms.saturating)(src_bits, mode),
            exp_sat,
            "sat {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative} mode={mode:?}"
          );
          assert_eq!(
            (forms.checked)(src_bits, mode),
            exp_chk,
            "chk {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative} mode={mode:?}"
          );
        }
      }
    }
  }

  if has_beyond {
    let (k_max, step_max) = dst.finite(dst.max_bits());
    let first_beyond = BigInt::from(k_max) + 1u8;
    let beyond_points = [
      exact::encode(src, false, &first_beyond, step_max),
      exact::encode(src, false, &first_beyond, step_max + 1),
      src.max_bits(),
    ];
    let src_sign_bit = 1u128 << (src.bits() - 1);
    for &pos_src in &beyond_points {
      for negative in [false, true] {
        let src_bits = if negative {
          pos_src | src_sign_bit
        } else {
          pos_src
        };
        let exp_exact = Err(if negative {
          FromFloatError::NegOverflow
        } else {
          FromFloatError::PosOverflow
        });
        assert_eq!((forms.exact)(src_bits), exp_exact);
        for mode in MODES {
          let exp_round = exact::overflow_bits(dst, negative, mode);
          let exp_sat = (if negative { dst_sign_bit } else { 0 }) | dst.max_bits();
          assert_eq!((forms.round)(src_bits, mode), exp_round);
          if mode.is_half_even() {
            assert_eq!((forms.from)(src_bits), exp_round);
          }
          assert_eq!((forms.saturating)(src_bits, mode), exp_sat);
          assert_eq!((forms.checked)(src_bits, mode), None);
        }
      }
    }
  }
}

#[inline(never)]
fn check_decision_regions_to_native(
  src: Model,
  dst: Model,
  s: u32,
  gaps: &[u128],
  to_default: fn(u128) -> u128,
  round_to: fn(u128, RoundingMode) -> u128,
) {
  let mid = 1u128 << (s - 1);
  let offsets = [
    0u128,
    1,
    1u128 << (s - 2),
    mid - 1,
    mid,
    mid + 1,
    3u128 << (s - 2),
    (1u128 << s) - 1,
  ];

  for &b in gaps {
    let (k, step) = dst.finite(b);
    let k_odd = (k & 1) == 1;
    for &c in &offsets {
      let sig_big = (BigInt::from(k) << (s as usize)) + BigInt::from(c);
      let exp = step - s as i32;
      for negative in [false, true] {
        let src_bits = exact::encode(src, negative, &sig_big, exp);
        for mode in MODES {
          let (exp_round, _) = gap_expected(dst, b, negative, c, mid, k_odd, mode);
          assert_eq!(
            round_to(src_bits, mode),
            exp_round,
            "round_to {src:?}->{dst:?} b={b:#x} c={c:#x} neg={negative} mode={mode:?}"
          );
          if mode.is_half_even() {
            assert_eq!(to_default(src_bits), exp_round);
          }
        }
      }
    }
  }

  let (k_max, step_max) = dst.finite(dst.max_bits());
  let first_beyond = BigInt::from(k_max) + 1u8;
  let beyond_points = [
    exact::encode(src, false, &first_beyond, step_max),
    exact::encode(src, false, &first_beyond, step_max + 1),
    src.max_bits(),
  ];
  let src_sign_bit = 1u128 << (src.bits() - 1);
  for &pos_src in &beyond_points {
    for negative in [false, true] {
      let src_bits = if negative {
        pos_src | src_sign_bit
      } else {
        pos_src
      };
      for mode in MODES {
        let exp_round = exact::overflow_bits(dst, negative, mode);
        assert_eq!(round_to(src_bits, mode), exp_round);
        if mode.is_half_even() {
          assert_eq!(to_default(src_bits), exp_round);
        }
      }
    }
  }
}

#[test]
fn decision_regions_from_f32() {
  let g_f16 = small_target_gaps(F16, 31_744);
  let g_bf16 = small_target_gaps(BF16, 32_640);
  let g_e4m3 = small_target_gaps(F8E4M3, 127);
  let g_e5m2 = small_target_gaps(F8E5M2, 124);
  let g_e2m3 = small_target_gaps(F6E2M3, 32);
  let g_e3m2 = small_target_gaps(F6E3M2, 32);
  let g_e2m1 = small_target_gaps(F4E2M1, 8);

  check_decision_regions_into(F32, F16, 8, &g_f16, true, &from_f32_forms!(aliases::f16));
  check_decision_regions_into(F32, BF16, 8, &g_bf16, false, &from_f32_forms!(bf16));
  check_decision_regions_into(F32, F8E4M3, 8, &g_e4m3, true, &from_f32_forms!(f8e4m3));
  check_decision_regions_into(F32, F8E5M2, 8, &g_e5m2, true, &from_f32_forms!(f8e5m2));
  check_decision_regions_into(F32, F6E2M3, 8, &g_e2m3, true, &from_f32_forms!(f6e2m3));
  check_decision_regions_into(F32, F6E3M2, 8, &g_e3m2, true, &from_f32_forms!(f6e3m2));
  check_decision_regions_into(F32, F4E2M1, 8, &g_e2m1, true, &from_f32_forms!(f4e2m1));
}

#[test]
fn decision_regions_from_f64() {
  let g_f16 = small_target_gaps(F16, 31_744);
  let g_bf16 = small_target_gaps(BF16, 32_640);
  let g_e4m3 = small_target_gaps(F8E4M3, 127);
  let g_e5m2 = small_target_gaps(F8E5M2, 124);
  let g_e2m3 = small_target_gaps(F6E2M3, 32);
  let g_e3m2 = small_target_gaps(F6E3M2, 32);
  let g_e2m1 = small_target_gaps(F4E2M1, 8);

  check_decision_regions_into(F64, F16, 40, &g_f16, true, &from_f64_forms!(aliases::f16));
  check_decision_regions_into(F64, BF16, 40, &g_bf16, true, &from_f64_forms!(bf16));
  check_decision_regions_into(F64, F8E4M3, 40, &g_e4m3, true, &from_f64_forms!(f8e4m3));
  check_decision_regions_into(F64, F8E5M2, 40, &g_e5m2, true, &from_f64_forms!(f8e5m2));
  check_decision_regions_into(F64, F6E2M3, 40, &g_e2m3, true, &from_f64_forms!(f6e2m3));
  check_decision_regions_into(F64, F6E3M2, 40, &g_e3m2, true, &from_f64_forms!(f6e3m2));
  check_decision_regions_into(F64, F4E2M1, 40, &g_e2m1, true, &from_f64_forms!(f4e2m1));
}

#[test]
fn decision_regions_from_f128() {
  let g_f16 = small_target_gaps(F16, 31_744);
  let g_bf16 = small_target_gaps(BF16, 32_640);
  let g_e4m3 = small_target_gaps(F8E4M3, 127);
  let g_e5m2 = small_target_gaps(F8E5M2, 124);
  let g_e2m3 = small_target_gaps(F6E2M3, 32);
  let g_e3m2 = small_target_gaps(F6E3M2, 32);
  let g_e2m1 = small_target_gaps(F4E2M1, 8);
  let g_f80 = wide_target_gaps(F80, 1280);

  check_decision_regions_into(F128, F16, 40, &g_f16, true, &from_f128_forms!(aliases::f16));
  check_decision_regions_into(F128, BF16, 40, &g_bf16, true, &from_f128_forms!(bf16));
  check_decision_regions_into(F128, F8E4M3, 40, &g_e4m3, true, &from_f128_forms!(f8e4m3));
  check_decision_regions_into(F128, F8E5M2, 40, &g_e5m2, true, &from_f128_forms!(f8e5m2));
  check_decision_regions_into(F128, F6E2M3, 40, &g_e2m3, true, &from_f128_forms!(f6e2m3));
  check_decision_regions_into(F128, F6E3M2, 40, &g_e3m2, true, &from_f128_forms!(f6e3m2));
  check_decision_regions_into(F128, F4E2M1, 40, &g_e2m1, true, &from_f128_forms!(f4e2m1));
  check_decision_regions_into(F128, F80, 40, &g_f80, false, &from_f128_forms!(f80));
}

#[test]
fn decision_regions_wide_to_native() {
  let g_f32_a = wide_target_gaps(F32, 8032);
  let g_f32_b = wide_target_gaps(F32, 12832);
  let g_f64_a = wide_target_gaps(F64, 8064);
  let g_f64_b = wide_target_gaps(F64, 12864);

  check_decision_regions_to_native(
    F80,
    F32,
    30,
    &g_f32_a,
    |b| u128::from(f80::from_bits(b).to_f32().to_bits()),
    |b, m| u128::from(f80::from_bits(b).round_to_f32(m).to_bits()),
  );
  check_decision_regions_to_native(
    F128,
    F32,
    40,
    &g_f32_b,
    |b| u128::from(aliases::f128::from_bits(b).to_f32().to_bits()),
    |b, m| u128::from(aliases::f128::from_bits(b).round_to_f32(m).to_bits()),
  );
  check_decision_regions_to_native(
    F128,
    F64,
    40,
    &g_f64_b,
    |b| u128::from(aliases::f128::from_bits(b).to_f64().to_bits()),
    |b, m| u128::from(aliases::f128::from_bits(b).round_to_f64(m).to_bits()),
  );
  check_decision_regions_to_native(
    F80,
    F64,
    8,
    &g_f64_a,
    |b| u128::from(f80::from_bits(b).to_f64().to_bits()),
    |b, m| u128::from(f80::from_bits(b).round_to_f64(m).to_bits()),
  );
  let g_f32_c = wide_target_gaps(F32, 6432);
  check_decision_regions_to_native(
    F64,
    F32,
    20,
    &g_f32_c,
    |b| u128::from(BinaryFloat::to_f32(&f64::from_bits(b as u64)).to_bits()),
    |b, m| u128::from(BinaryFloat::round_to_f32(&f64::from_bits(b as u64), m).to_bits()),
  );
}

pub(super) fn random_source(words: &mut Words, src: Model, dst: Model, i: usize) -> u128 {
  let mask = u128::MAX >> (128 - src.bits());
  let mut bits = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
  if i % 2 == 1 {
    let exp_max = (1i32 << src.exp_bits) - 1;
    let lo = (dst.quantum() - 3 + src.bias()).clamp(0, exp_max);
    let hi = (dst.emax() + 2 + src.bias()).clamp(0, exp_max);
    let span = (hi - lo + 1) as u64;
    let exp = (lo as u64 + (words.next() % span)) as u128;
    let exp_mask = ((1u128 << src.exp_bits) - 1) << src.sig_bits;
    bits = (bits & !exp_mask) | (exp << src.sig_bits);
  }
  if matches!(src.kind, Kind::X87) {
    let exp_mask = (1u128 << src.exp_bits) - 1;
    if ((bits >> src.sig_bits) & exp_mask) != 0 {
      bits |= 1u128 << (src.sig_bits - 1);
    }
  }
  bits
}

#[inline(never)]
fn check_random_model(src: Model, dst: Model, seed: u64, convert: fn(u128, RoundingMode) -> u128) {
  let count = match tier() {
    Tier::Full => 1 << 17,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let mut words = Words::new(seed);
  for i in 0..count {
    let bits = random_source(&mut words, src, dst, i);
    for mode in MODES {
      let expected = exact::convert_pattern(src, dst, bits, mode).round_bits;
      assert_eq!(
        convert(bits, mode),
        expected,
        "random model {src:?}->{dst:?} bits={bits:#x} mode={mode:?}"
      );
    }
  }
}

#[test]
fn random_model_from_f32() {
  check_random_model(F32, F16, 1001, |b, m| {
    u128::from(aliases::f16::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, BF16, 1002, |b, m| {
    u128::from(bf16::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F8E4M3, 1003, |b, m| {
    u128::from(f8e4m3::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F8E5M2, 1004, |b, m| {
    u128::from(f8e5m2::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F6E2M3, 1005, |b, m| {
    u128::from(f6e2m3::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F6E3M2, 1006, |b, m| {
    u128::from(f6e3m2::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F4E2M1, 1007, |b, m| {
    u128::from(f4e2m1::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_model(F32, F80, 1008, |b, m| {
    f80::round_from_f32(f32::from_bits(b as u32), m).to_bits()
  });
  check_random_model(F32, F128, 1009, |b, m| {
    aliases::f128::round_from_f32(f32::from_bits(b as u32), m).to_bits()
  });
}

#[test]
fn random_model_from_f64() {
  check_random_model(F64, F16, 2001, |b, m| {
    u128::from(aliases::f16::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, BF16, 2002, |b, m| {
    u128::from(bf16::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F8E4M3, 2003, |b, m| {
    u128::from(f8e4m3::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F8E5M2, 2004, |b, m| {
    u128::from(f8e5m2::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F6E2M3, 2005, |b, m| {
    u128::from(f6e2m3::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F6E3M2, 2006, |b, m| {
    u128::from(f6e3m2::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F4E2M1, 2007, |b, m| {
    u128::from(f4e2m1::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_model(F64, F80, 2008, |b, m| {
    f80::round_from_f64(f64::from_bits(b as u64), m).to_bits()
  });
  check_random_model(F64, F128, 2009, |b, m| {
    aliases::f128::round_from_f64(f64::from_bits(b as u64), m).to_bits()
  });
}

#[test]
fn random_model_from_f128_and_wide_to_native() {
  check_random_model(F128, F16, 3001, |b, m| {
    u128::from(aliases::f16::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, BF16, 3002, |b, m| {
    u128::from(bf16::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F8E4M3, 3003, |b, m| {
    u128::from(f8e4m3::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F8E5M2, 3004, |b, m| {
    u128::from(f8e5m2::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F6E2M3, 3005, |b, m| {
    u128::from(f6e2m3::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F6E3M2, 3006, |b, m| {
    u128::from(f6e3m2::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F4E2M1, 3007, |b, m| {
    u128::from(f4e2m1::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_model(F128, F80, 3008, |b, m| {
    f80::round_from_f128(aliases::f128::from_bits(b), m).to_bits()
  });
  check_random_model(F128, F128, 3009, |b, m| {
    aliases::f128::round_from_f128(aliases::f128::from_bits(b), m).to_bits()
  });
  check_random_model(F80, F32, 3010, |b, m| {
    u128::from(f80::from_bits(b).round_to_f32(m).to_bits())
  });
  check_random_model(F80, F64, 3011, |b, m| {
    u128::from(f80::from_bits(b).round_to_f64(m).to_bits())
  });
  check_random_model(F128, F32, 3012, |b, m| {
    u128::from(aliases::f128::from_bits(b).round_to_f32(m).to_bits())
  });
  check_random_model(F128, F64, 3013, |b, m| {
    u128::from(aliases::f128::from_bits(b).round_to_f64(m).to_bits())
  });
}

#[inline(never)]
fn check_random_apfloat<S, T>(
  src: Model,
  dst: Model,
  seed: u64,
  skip_src_nan: bool,
  convert: fn(u128, RoundingMode) -> u128,
) where
  S: FloatConvert<T>,
  T: rustc_apfloat::Float,
{
  let count = match tier() {
    Tier::Full => 1 << 20,
    Tier::Debug => 4096,
    Tier::Miri => 8,
  };
  let src_sign = 1u128 << (src.bits() - 1);
  let dst_sign = 1u128 << (dst.bits() - 1);
  let mut words = Words::new(seed);
  for i in 0..count {
    let bits = random_source(&mut words, src, dst, i);
    let (class, negative) = src.decode(bits);
    if class.is_unsupported()
      || (skip_src_nan && matches!(class, Class::QuietNan | Class::SignalingNan))
    {
      continue;
    }
    // For a value that it rounds to the pattern of the NaN, `rustc_apfloat` 0.2.3 picks the result
    // of the overflow by the mode alone, without the sign. So a negative value goes into
    // `Float8E4M3FN` as its magnitude, in the mirrored mode.
    let mirrored = negative && matches!(dst.kind, Kind::NanOnly);
    let ap_src = S::from_bits(if mirrored { bits & !src_sign } else { bits });
    for (mode, ap_round) in APFLOAT_MODES {
      let ap_round = if mirrored { -ap_round } else { ap_round };
      let mut lost = false;
      let magnitude = <S as FloatConvert<T>>::convert_r(ap_src, ap_round, &mut lost)
        .value
        .to_bits();
      let expected = if mirrored {
        magnitude | dst_sign
      } else {
        magnitude
      };
      assert_eq!(
        convert(bits, mode),
        expected,
        "apfloat {src:?}->{dst:?} bits={bits:#x} mode={mode:?}"
      );
    }
  }
}

#[test]
fn random_apfloat_from_f32_and_f64() {
  check_random_apfloat::<ieee::Single, ieee::Half>(F32, F16, 4001, false, |b, m| {
    u128::from(aliases::f16::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_apfloat::<ieee::Single, ieee::BFloat>(F32, BF16, 4002, false, |b, m| {
    u128::from(bf16::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_apfloat::<ieee::Single, ieee::Float8E4M3FN>(F32, F8E4M3, 4003, false, |b, m| {
    u128::from(f8e4m3::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_apfloat::<ieee::Single, ieee::Float8E5M2>(F32, F8E5M2, 4004, false, |b, m| {
    u128::from(f8e5m2::round_from_f32(f32::from_bits(b as u32), m).to_bits())
  });
  check_random_apfloat::<ieee::Single, ieee::X87DoubleExtended>(F32, F80, 4005, false, |b, m| {
    f80::round_from_f32(f32::from_bits(b as u32), m).to_bits()
  });
  check_random_apfloat::<ieee::Single, ieee::Quad>(F32, F128, 4006, false, |b, m| {
    aliases::f128::round_from_f32(f32::from_bits(b as u32), m).to_bits()
  });

  check_random_apfloat::<ieee::Double, ieee::Half>(F64, F16, 4011, false, |b, m| {
    u128::from(aliases::f16::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_apfloat::<ieee::Double, ieee::BFloat>(F64, BF16, 4012, false, |b, m| {
    u128::from(bf16::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_apfloat::<ieee::Double, ieee::Float8E4M3FN>(F64, F8E4M3, 4013, false, |b, m| {
    u128::from(f8e4m3::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_apfloat::<ieee::Double, ieee::Float8E5M2>(F64, F8E5M2, 4014, false, |b, m| {
    u128::from(f8e5m2::round_from_f64(f64::from_bits(b as u64), m).to_bits())
  });
  check_random_apfloat::<ieee::Double, ieee::X87DoubleExtended>(F64, F80, 4015, false, |b, m| {
    f80::round_from_f64(f64::from_bits(b as u64), m).to_bits()
  });
  check_random_apfloat::<ieee::Double, ieee::Quad>(F64, F128, 4016, false, |b, m| {
    aliases::f128::round_from_f64(f64::from_bits(b as u64), m).to_bits()
  });
}

#[test]
fn random_apfloat_from_f128_and_to_native() {
  check_random_apfloat::<ieee::Quad, ieee::Half>(F128, F16, 4021, false, |b, m| {
    u128::from(aliases::f16::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::BFloat>(F128, BF16, 4022, false, |b, m| {
    u128::from(bf16::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::Float8E4M3FN>(F128, F8E4M3, 4023, false, |b, m| {
    u128::from(f8e4m3::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::Float8E5M2>(F128, F8E5M2, 4024, false, |b, m| {
    u128::from(f8e5m2::round_from_f128(aliases::f128::from_bits(b), m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::X87DoubleExtended>(F128, F80, 4025, false, |b, m| {
    f80::round_from_f128(aliases::f128::from_bits(b), m).to_bits()
  });
  check_random_apfloat::<ieee::Quad, ieee::Quad>(F128, F128, 4026, false, |b, m| {
    aliases::f128::round_from_f128(aliases::f128::from_bits(b), m).to_bits()
  });

  check_random_apfloat::<ieee::Half, ieee::Single>(F16, F32, 4031, false, |b, m| {
    u128::from(aliases::f16::from_bits(b as u16).round_to_f32(m).to_bits())
  });
  check_random_apfloat::<ieee::BFloat, ieee::Single>(BF16, F32, 4032, false, |b, m| {
    u128::from(bf16::from_bits(b as u16).round_to_f32(m).to_bits())
  });
  check_random_apfloat::<ieee::Float8E4M3FN, ieee::Single>(F8E4M3, F32, 4033, true, |b, m| {
    u128::from(f8e4m3::from_bits(b as u8).round_to_f32(m).to_bits())
  });
  check_random_apfloat::<ieee::Float8E5M2, ieee::Single>(F8E5M2, F32, 4034, false, |b, m| {
    u128::from(f8e5m2::from_bits(b as u8).round_to_f32(m).to_bits())
  });
  check_random_apfloat::<ieee::X87DoubleExtended, ieee::Single>(F80, F32, 4035, false, |b, m| {
    u128::from(f80::from_bits(b).round_to_f32(m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::Single>(F128, F32, 4036, false, |b, m| {
    u128::from(aliases::f128::from_bits(b).round_to_f32(m).to_bits())
  });

  check_random_apfloat::<ieee::Half, ieee::Double>(F16, F64, 4041, false, |b, m| {
    u128::from(aliases::f16::from_bits(b as u16).round_to_f64(m).to_bits())
  });
  check_random_apfloat::<ieee::BFloat, ieee::Double>(BF16, F64, 4042, false, |b, m| {
    u128::from(bf16::from_bits(b as u16).round_to_f64(m).to_bits())
  });
  check_random_apfloat::<ieee::Float8E4M3FN, ieee::Double>(F8E4M3, F64, 4043, true, |b, m| {
    u128::from(f8e4m3::from_bits(b as u8).round_to_f64(m).to_bits())
  });
  check_random_apfloat::<ieee::Float8E5M2, ieee::Double>(F8E5M2, F64, 4044, false, |b, m| {
    u128::from(f8e5m2::from_bits(b as u8).round_to_f64(m).to_bits())
  });
  check_random_apfloat::<ieee::X87DoubleExtended, ieee::Double>(F80, F64, 4045, false, |b, m| {
    u128::from(f80::from_bits(b).round_to_f64(m).to_bits())
  });
  check_random_apfloat::<ieee::Quad, ieee::Double>(F128, F64, 4046, false, |b, m| {
    u128::from(aliases::f128::from_bits(b).round_to_f64(m).to_bits())
  });

  check_random_apfloat::<ieee::X87DoubleExtended, ieee::Quad>(F80, F128, 4051, false, |b, _| {
    f80::from_bits(b).to_f128().to_bits()
  });
  check_random_apfloat::<ieee::Float8E4M3FN, ieee::Quad>(F8E4M3, F128, 4052, true, |b, _| {
    f8e4m3::from_bits(b as u8).to_f128().to_bits()
  });
}

#[test]
fn special_value_tables() {
  use FromFloatError::{Inexact, Infinite, Nan, NegOverflow, PosOverflow};

  // Rounded, overflowing and inexact values, in the default storage and in one array storage.
  macro_rules! check_f64_row {
    ($def:ty, $arr:ty, $x:expr, $from:expr, $sat:expr, [$(($cm:expr, $cv:expr)),+], $ex:expr) => {{
      assert_eq!(<$def>::from_f64($x).to_bits(), $from);
      assert_eq!(<$arr>::from_f64($x).to_bits().to_u128(), u128::from($from));
      assert_eq!(
        <$def>::saturating_from_f64($x, RoundingMode::HalfEven).to_bits(),
        $sat
      );
      assert_eq!(
        <$arr>::saturating_from_f64($x, RoundingMode::HalfEven)
          .to_bits()
          .to_u128(),
        u128::from($sat)
      );
      $(
        assert_eq!(
          <$def>::checked_from_f64($x, $cm).map(|v| v.to_bits()),
          $cv
        );
        assert_eq!(
          <$arr>::checked_from_f64($x, $cm).map(|v| v.to_bits().to_u128()),
          <$def>::checked_from_f64($x, $cm).map(|v| v.to_bits().to_u128())
        );
      )+
      assert_eq!(<$def>::exact_from_f64($x).map(|v| v.to_bits()), $ex);
      assert_eq!(
        <$arr>::exact_from_f64($x).map(|v| v.to_bits().to_u128()),
        <$def>::exact_from_f64($x).map(|v| v.to_bits().to_u128())
      );
    }};
  }

  type F8E4M3Arr = Float<U4, U3, NanOnly, [u8; 1]>;
  type F8E5M2Arr = Float<U5, U2, Ieee, [u8; 1]>;
  type F6E2M3Arr = Float<U2, U3, FiniteOnly, [u8; 1]>;
  type F4E2M1Arr = Float<U2, U1, FiniteOnly, [u8; 1]>;
  type F16Arr = Float<U5, U10, Ieee, [u8; 2]>;
  type Bf16Arr = Float<U8, U7, Ieee, [u8; 2]>;
  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type F128Arr = Float<U15, U112, Ieee, [u64; 2]>;

  check_f64_row!(
    f8e4m3,
    F8E4M3Arr,
    464.0,
    0x7e_u8,
    0x7e_u8,
    [(RoundingMode::HalfEven, Some(0x7e_u8))],
    Err(PosOverflow)
  );
  check_f64_row!(
    f8e4m3,
    F8E4M3Arr,
    465.0,
    0x7f_u8,
    0x7e_u8,
    [
      (RoundingMode::HalfEven, None),
      (RoundingMode::Down, Some(0x7e_u8))
    ],
    Err(PosOverflow)
  );
  check_f64_row!(
    f8e4m3,
    F8E4M3Arr,
    -465.0,
    0xff_u8,
    0xfe_u8,
    [(RoundingMode::HalfEven, None)],
    Err(NegOverflow)
  );
  check_f64_row!(
    f8e5m2,
    F8E5M2Arr,
    1e6,
    0x7c_u8,
    0x7b_u8,
    [(RoundingMode::HalfEven, None)],
    Err(PosOverflow)
  );
  check_f64_row!(
    f6e2m3,
    F6E2M3Arr,
    7.6,
    0x1f_u8,
    0x1f_u8,
    [
      (RoundingMode::Down, Some(0x1f_u8)),
      (RoundingMode::Up, None)
    ],
    Err(PosOverflow)
  );
  check_f64_row!(
    aliases::f16,
    F16Arr,
    65520.0,
    0x7c00_u16,
    0x7bff_u16,
    [(RoundingMode::HalfEven, None)],
    Err(PosOverflow)
  );
  check_f64_row!(
    aliases::f16,
    F16Arr,
    0.1,
    0x2e66_u16,
    0x2e66_u16,
    [(RoundingMode::HalfEven, Some(0x2e66_u16))],
    Err(Inexact)
  );
  check_f64_row!(
    aliases::f16,
    F16Arr,
    1e6,
    0x7c00_u16,
    0x7bff_u16,
    [(RoundingMode::Down, None)],
    Err(PosOverflow)
  );
  check_f64_row!(
    aliases::f16,
    F16Arr,
    1e-9,
    0x0000_u16,
    0x0000_u16,
    [(RoundingMode::HalfEven, Some(0x0000_u16))],
    Err(Inexact)
  );

  // Special values into floats across all eight modes and all five forms,
  // default and array storage.
  macro_rules! check_special_into {
    ($def:ty, $arr:ty, $from:ident, $round:ident, $sat:ident, $chk:ident, $ex:ident,
     $src:expr, $r:expr, $s:expr, $c:expr, $e:expr) => {{
      let x = $src;
      assert_eq!(<$def>::$from(x).to_bits().to_u128(), $r);
      assert_eq!(<$arr>::$from(x).to_bits().to_u128(), $r);
      assert_eq!(<$def>::$ex(x).map(|v| v.to_bits().to_u128()), $e);
      assert_eq!(<$arr>::$ex(x).map(|v| v.to_bits().to_u128()), $e);
      for mode in MODES {
        assert_eq!(<$def>::$round(x, mode).to_bits().to_u128(), $r);
        assert_eq!(<$arr>::$round(x, mode).to_bits().to_u128(), $r);
        assert_eq!(<$def>::$sat(x, mode).to_bits().to_u128(), $s);
        assert_eq!(<$arr>::$sat(x, mode).to_bits().to_u128(), $s);
        assert_eq!(<$def>::$chk(x, mode).map(|v| v.to_bits().to_u128()), $c);
        assert_eq!(<$arr>::$chk(x, mode).map(|v| v.to_bits().to_u128()), $c);
      }
    }};
  }

  check_special_into!(
    aliases::f16,
    F16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x7f80_0001),
    0x7e00,
    0x7e00,
    Some(0x7e00),
    Ok(0x7e00)
  );
  check_special_into!(
    aliases::f16,
    F16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xffc0_2000),
    0xfe01,
    0xfe01,
    Some(0xfe01),
    Ok(0xfe01)
  );
  check_special_into!(
    bf16,
    Bf16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xff80_2000),
    0xffc0,
    0xffc0,
    Some(0xffc0),
    Ok(0xffc0)
  );
  check_special_into!(
    aliases::f16,
    F16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x7fa0_0000),
    0x7f00,
    0x7f00,
    Some(0x7f00),
    Ok(0x7f00)
  );
  check_special_into!(
    f8e4m3,
    F8E4M3Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xff80_0001),
    0xff,
    0xff,
    Some(0xff),
    Ok(0xff)
  );
  check_special_into!(
    f8e5m2,
    F8E5M2Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x7fe0_0000),
    0x7f,
    0x7f,
    Some(0x7f),
    Ok(0x7f)
  );
  check_special_into!(
    f6e2m3,
    F6E2M3Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xffc0_0001),
    0x00,
    0x00,
    None,
    Err(Nan)
  );
  check_special_into!(
    aliases::f16,
    F16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x7f80_0000),
    0x7c00,
    0x7bff,
    Some(0x7c00),
    Ok(0x7c00)
  );
  check_special_into!(
    f8e5m2,
    F8E5M2Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xff80_0000),
    0xfc,
    0xfb,
    Some(0xfc),
    Ok(0xfc)
  );
  check_special_into!(
    f8e4m3,
    F8E4M3Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x7f80_0000),
    0x7f,
    0x7e,
    None,
    Err(Infinite)
  );
  check_special_into!(
    f8e4m3,
    F8E4M3Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xff80_0000),
    0xff,
    0xfe,
    None,
    Err(Infinite)
  );
  check_special_into!(
    f6e2m3,
    F6E2M3Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0xff80_0000),
    0x3f,
    0x3f,
    None,
    Err(Infinite)
  );
  check_special_into!(
    aliases::f16,
    F16Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x8000_0000),
    0x8000,
    0x8000,
    Some(0x8000),
    Ok(0x8000)
  );
  check_special_into!(
    f4e2m1,
    F4E2M1Arr,
    from_f32,
    round_from_f32,
    saturating_from_f32,
    checked_from_f32,
    exact_from_f32,
    f32::from_bits(0x8000_0000),
    0x8,
    0x8,
    Some(0x8),
    Ok(0x8)
  );
  check_special_into!(
    f80,
    F80Arr,
    from_f64,
    round_from_f64,
    saturating_from_f64,
    checked_from_f64,
    exact_from_f64,
    f64::from_bits(0xfff0_0000_0000_0001),
    0xffff_c000_0000_0000_0800,
    0xffff_c000_0000_0000_0800,
    Some(0xffff_c000_0000_0000_0800),
    Ok(0xffff_c000_0000_0000_0800)
  );
  check_special_into!(
    aliases::f128,
    F128Arr,
    from_f64,
    round_from_f64,
    saturating_from_f64,
    checked_from_f64,
    exact_from_f64,
    f64::from_bits(0x7ff8_0000_0000_0001),
    0x7fff_8000_0000_0000_1000_0000_0000_0000,
    0x7fff_8000_0000_0000_1000_0000_0000_0000,
    Some(0x7fff_8000_0000_0000_1000_0000_0000_0000),
    Ok(0x7fff_8000_0000_0000_1000_0000_0000_0000)
  );
  check_special_into!(
    f80,
    F80Arr,
    from_f128,
    round_from_f128,
    saturating_from_f128,
    checked_from_f128,
    exact_from_f128,
    aliases::f128::from_bits(0xffff_0000_0000_0000_0000_0000_0000_0001),
    0xffff_c000_0000_0000_0000,
    0xffff_c000_0000_0000_0000,
    Some(0xffff_c000_0000_0000_0000),
    Ok(0xffff_c000_0000_0000_0000)
  );
  check_special_into!(
    f80,
    F80Arr,
    from_f128,
    round_from_f128,
    saturating_from_f128,
    checked_from_f128,
    exact_from_f128,
    aliases::f128::from_bits(0x7fff_4000_0000_0000_0000_0000_0000_0000),
    0x7fff_e000_0000_0000_0000,
    0x7fff_e000_0000_0000_0000,
    Some(0x7fff_e000_0000_0000_0000),
    Ok(0x7fff_e000_0000_0000_0000)
  );

  // Special values out of floats, default and array storage.
  assert_eq!(
    f80::from_bits(0x3fff_0000_0000_0000_0000)
      .to_f128()
      .to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0x3fff_0000_0000_0000_0000))
      .to_f128()
      .to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    f80::from_bits(0xbfff_0000_0000_0000_0000)
      .to_f128()
      .to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0xbfff_0000_0000_0000_0000))
      .to_f128()
      .to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    f80::from_bits(0xffff_0000_0000_0000_0001)
      .to_f64()
      .to_bits(),
    0x7ff8_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0xffff_0000_0000_0000_0001))
      .to_f64()
      .to_bits(),
    0x7ff8_0000_0000_0000
  );
  assert_eq!(
    f80::from_bits(0xffff_8000_0000_0000_0001)
      .to_f128()
      .to_bits(),
    0xffff_8000_0000_0000_0002_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0xffff_8000_0000_0000_0001))
      .to_f128()
      .to_bits(),
    0xffff_8000_0000_0000_0002_0000_0000_0000
  );
  assert_eq!(
    f80::from_bits(0xffff_c000_0000_0000_0000)
      .to_f32()
      .to_bits(),
    0xffc0_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0xffff_c000_0000_0000_0000))
      .to_f32()
      .to_bits(),
    0xffc0_0000
  );
  assert_eq!(
    f80::from_bits(0x0000_8000_0000_0000_0000)
      .to_f128()
      .to_bits(),
    0x0001_0000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0x0000_8000_0000_0000_0000))
      .to_f128()
      .to_bits(),
    0x0001_0000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    f80::from_bits(0x8000_8000_0000_0000_0001)
      .to_f128()
      .to_bits(),
    0x8001_0000_0000_0000_0002_0000_0000_0000
  );
  assert_eq!(
    F80Arr::from_bits(StoragePattern::from_u128(0x8000_8000_0000_0000_0001))
      .to_f128()
      .to_bits(),
    0x8001_0000_0000_0000_0002_0000_0000_0000
  );
  assert_eq!(f8e4m3::from_bits(0xff).to_f32().to_bits(), 0xffc0_0000);
  assert_eq!(F8E4M3Arr::from_bits([0xff]).to_f32().to_bits(), 0xffc0_0000);
  assert_eq!(
    f8e4m3::from_bits(0x7f).to_f128().to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    F8E4M3Arr::from_bits([0x7f]).to_f128().to_bits(),
    0x7fff_8000_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(f8e5m2::from_bits(0x7d).to_f32().to_bits(), 0x7fe0_0000);
  assert_eq!(F8E5M2Arr::from_bits([0x7d]).to_f32().to_bits(), 0x7fe0_0000);
  assert_eq!(
    f8e5m2::from_bits(0xff).to_f64().to_bits(),
    0xfffc_0000_0000_0000
  );
  assert_eq!(
    F8E5M2Arr::from_bits([0xff]).to_f64().to_bits(),
    0xfffc_0000_0000_0000
  );
  assert_eq!(
    aliases::f16::from_bits(0xfc01).to_f64().to_bits(),
    0xfff8_0400_0000_0000
  );
  assert_eq!(
    F16Arr::from_bits(StoragePattern::from_u128(0xfc01))
      .to_f64()
      .to_bits(),
    0xfff8_0400_0000_0000
  );
  assert_eq!(
    aliases::f16::from_bits(0x7e01).to_f128().to_bits(),
    0x7fff_8040_0000_0000_0000_0000_0000_0000
  );
  assert_eq!(
    F16Arr::from_bits(StoragePattern::from_u128(0x7e01))
      .to_f128()
      .to_bits(),
    0x7fff_8040_0000_0000_0000_0000_0000_0000
  );
}

#[inline(never)]
fn check_small_outputs(
  model: Model,
  to_f32: fn(u128) -> u32,
  round_to_f32: fn(u128, RoundingMode) -> u32,
  to_f64: fn(u128) -> u64,
  round_to_f64: fn(u128, RoundingMode) -> u64,
  to_f128: fn(u128) -> u128,
) {
  let step = if tier().is_debug() && model.bits() == 16 {
    7
  } else {
    1
  };
  let encodings = small_encodings(model.bits());
  for &bits in encodings.iter().step_by(step) {
    let (class, neg) = model.decode(bits);
    let (exp32, exp64, exp128) = match class {
      Class::Zero => (
        if neg { 0x8000_0000 } else { 0 },
        if neg { 0x8000_0000_0000_0000 } else { 0 },
        if neg { 1u128 << 127 } else { 0 },
      ),
      Class::Infinity => (
        if neg { 0xff80_0000 } else { 0x7f80_0000 },
        if neg {
          0xfff0_0000_0000_0000
        } else {
          0x7ff0_0000_0000_0000
        },
        if neg {
          0xffff_0000_0000_0000_0000_0000_0000_0000
        } else {
          0x7fff_0000_0000_0000_0000_0000_0000_0000
        },
      ),
      Class::QuietNan | Class::SignalingNan => (
        exact::convert_pattern(model, F32, bits, RoundingMode::HalfEven).round_bits as u32,
        exact::convert_pattern(model, F64, bits, RoundingMode::HalfEven).round_bits as u64,
        exact::convert_pattern(model, F128, bits, RoundingMode::HalfEven).round_bits,
      ),
      Class::Subnormal | Class::Normal => {
        let (sig, exp) = model.finite(bits);
        let mag = sig as f64 * pow2(exp);
        let val = if neg { -mag } else { mag };
        (
          (val as f32).to_bits(),
          val.to_bits(),
          exact::encode(F128, neg, &BigInt::from(sig), exp),
        )
      }
      Class::PseudoDenormal | Class::Unsupported => unreachable!(),
    };
    assert_eq!(to_f32(bits), exp32, "to_f32 {model:?} {bits:#x}");
    assert_eq!(to_f64(bits), exp64, "to_f64 {model:?} {bits:#x}");
    assert_eq!(to_f128(bits), exp128, "to_f128 {model:?} {bits:#x}");
    for mode in MODES {
      assert_eq!(
        round_to_f32(bits, mode),
        exp32,
        "round_to_f32 {model:?} {bits:#x} {mode:?}"
      );
      assert_eq!(
        round_to_f64(bits, mode),
        exp64,
        "round_to_f64 {model:?} {bits:#x} {mode:?}"
      );
    }
  }
}

#[test]
fn small_formats_to_f32_f64_f128() {
  check_small_outputs(
    F16,
    |b| aliases::f16::from_bits(b as u16).to_f32().to_bits(),
    |b, m| aliases::f16::from_bits(b as u16).round_to_f32(m).to_bits(),
    |b| aliases::f16::from_bits(b as u16).to_f64().to_bits(),
    |b, m| aliases::f16::from_bits(b as u16).round_to_f64(m).to_bits(),
    |b| aliases::f16::from_bits(b as u16).to_f128().to_bits(),
  );
  check_small_outputs(
    BF16,
    |b| bf16::from_bits(b as u16).to_f32().to_bits(),
    |b, m| bf16::from_bits(b as u16).round_to_f32(m).to_bits(),
    |b| bf16::from_bits(b as u16).to_f64().to_bits(),
    |b, m| bf16::from_bits(b as u16).round_to_f64(m).to_bits(),
    |b| bf16::from_bits(b as u16).to_f128().to_bits(),
  );
  check_small_outputs(
    F8E4M3,
    |b| f8e4m3::from_bits(b as u8).to_f32().to_bits(),
    |b, m| f8e4m3::from_bits(b as u8).round_to_f32(m).to_bits(),
    |b| f8e4m3::from_bits(b as u8).to_f64().to_bits(),
    |b, m| f8e4m3::from_bits(b as u8).round_to_f64(m).to_bits(),
    |b| f8e4m3::from_bits(b as u8).to_f128().to_bits(),
  );
  check_small_outputs(
    F8E5M2,
    |b| f8e5m2::from_bits(b as u8).to_f32().to_bits(),
    |b, m| f8e5m2::from_bits(b as u8).round_to_f32(m).to_bits(),
    |b| f8e5m2::from_bits(b as u8).to_f64().to_bits(),
    |b, m| f8e5m2::from_bits(b as u8).round_to_f64(m).to_bits(),
    |b| f8e5m2::from_bits(b as u8).to_f128().to_bits(),
  );
  check_small_outputs(
    F6E2M3,
    |b| f6e2m3::from_bits(b as u8).to_f32().to_bits(),
    |b, m| f6e2m3::from_bits(b as u8).round_to_f32(m).to_bits(),
    |b| f6e2m3::from_bits(b as u8).to_f64().to_bits(),
    |b, m| f6e2m3::from_bits(b as u8).round_to_f64(m).to_bits(),
    |b| f6e2m3::from_bits(b as u8).to_f128().to_bits(),
  );
  check_small_outputs(
    F6E3M2,
    |b| f6e3m2::from_bits(b as u8).to_f32().to_bits(),
    |b, m| f6e3m2::from_bits(b as u8).round_to_f32(m).to_bits(),
    |b| f6e3m2::from_bits(b as u8).to_f64().to_bits(),
    |b, m| f6e3m2::from_bits(b as u8).round_to_f64(m).to_bits(),
    |b| f6e3m2::from_bits(b as u8).to_f128().to_bits(),
  );
  check_small_outputs(
    F4E2M1,
    |b| f4e2m1::from_bits(b as u8).to_f32().to_bits(),
    |b, m| f4e2m1::from_bits(b as u8).round_to_f32(m).to_bits(),
    |b| f4e2m1::from_bits(b as u8).to_f64().to_bits(),
    |b, m| f4e2m1::from_bits(b as u8).round_to_f64(m).to_bits(),
    |b| f4e2m1::from_bits(b as u8).to_f128().to_bits(),
  );
}

#[inline(never)]
fn check_bridge_pair(
  src: Model,
  dst: Model,
  to_f128: fn(u128) -> u128,
  forms: &FromForms,
  expected_counts: (usize, usize, usize),
) {
  let encodings: Vec<u128> = match tier() {
    Tier::Full => (0..65_536u128).collect(),
    Tier::Debug => (0..65_536u128).step_by(61).collect(),
    Tier::Miri => (0..65_536u128).step_by(4096).collect(),
  };
  let mut exact_ok = 0usize;
  let mut none_he = 0usize;
  let mut none_down = 0usize;

  for &bits in &encodings {
    let f128_bits = to_f128(bits);
    let exact_got = (forms.exact)(f128_bits);
    if exact_got.is_ok() {
      exact_ok += 1;
    }
    let (class, neg) = src.decode(bits);
    let exact_val = match class {
      Class::Subnormal | Class::Normal => {
        let (sig, exp) = src.finite(bits);
        Some(Exact {
          negative: neg,
          significand: BigInt::from(sig),
          exponent: exp,
        })
      }
      _ => None,
    };
    let expected_exact = match &exact_val {
      Some(val) => {
        let up = exact::round(dst, val, RoundingMode::Up);
        if up.overflow {
          Err(if neg {
            FromFloatError::NegOverflow
          } else {
            FromFloatError::PosOverflow
          })
        } else if up.inexact {
          Err(FromFloatError::Inexact)
        } else {
          Ok(up.bits)
        }
      }
      None => exact::convert_pattern(src, dst, bits, RoundingMode::HalfEven).exact_bits,
    };
    assert_eq!(
      exact_got, expected_exact,
      "bridge exact {src:?}->{dst:?} {bits:#x}"
    );

    let dst_sign = if neg { 1u128 << (dst.bits() - 1) } else { 0 };
    for mode in MODES {
      let (exp_round, exp_sat, exp_chk) = match &exact_val {
        Some(val) => {
          let r = exact::round(dst, val, mode);
          (
            r.bits,
            if r.overflow {
              dst_sign | dst.max_bits()
            } else {
              r.bits
            },
            if r.overflow { None } else { Some(r.bits) },
          )
        }
        None => {
          let c = exact::convert_pattern(src, dst, bits, mode);
          (c.round_bits, c.saturating_bits, c.checked_bits)
        }
      };
      assert_eq!(
        (forms.round)(f128_bits, mode),
        exp_round,
        "bridge round {src:?}->{dst:?} {bits:#x} {mode:?}"
      );
      if mode.is_half_even() {
        assert_eq!((forms.from)(f128_bits), exp_round);
      }
      assert_eq!((forms.saturating)(f128_bits, mode), exp_sat);
      let chk = (forms.checked)(f128_bits, mode);
      assert_eq!(chk, exp_chk);
      if chk.is_none() {
        if mode.is_half_even() {
          none_he += 1;
        }
        if mode.is_down() {
          none_down += 1;
        }
      }
    }
  }

  if tier().is_full() {
    assert_eq!(
      (exact_ok, none_he, none_down),
      expected_counts,
      "bridge counts {src:?}->{dst:?}"
    );
  }
}

#[test]
fn bridge_f16_and_bf16() {
  let f16_to_128: fn(u128) -> u128 = |b| aliases::f16::from_bits(b as u16).to_f128().to_bits();
  let bf16_to_128: fn(u128) -> u128 = |b| bf16::from_bits(b as u16).to_f128().to_bits();

  check_bridge_pair(
    F16,
    BF16,
    f16_to_128,
    &from_f128_forms!(bf16),
    (10_752, 0, 0),
  );
  check_bridge_pair(
    F16,
    F8E4M3,
    f16_to_128,
    &from_f128_forms!(f8e4m3),
    (2_300, 14_720, 14_594),
  );
  check_bridge_pair(
    F16,
    F8E5M2,
    f16_to_128,
    &from_f128_forms!(f8e5m2),
    (2_296, 256, 0),
  );
  check_bridge_pair(
    F16,
    F6E2M3,
    f16_to_128,
    &from_f128_forms!(f6e2m3),
    (64, 28_800, 28_672),
  );
  check_bridge_pair(
    F16,
    F6E3M2,
    f16_to_128,
    &from_f128_forms!(f6e3m2),
    (64, 24_832, 24_576),
  );
  check_bridge_pair(
    F16,
    F4E2M1,
    f16_to_128,
    &from_f128_forms!(f4e2m1),
    (16, 29_184, 28_672),
  );

  check_bridge_pair(
    BF16,
    F16,
    bf16_to_128,
    &from_f128_forms!(aliases::f16),
    (8_960, 28_672, 28_672),
  );
  check_bridge_pair(
    BF16,
    F8E4M3,
    bf16_to_128,
    &from_f128_forms!(f8e4m3),
    (508, 30_512, 30_498),
  );
  check_bridge_pair(
    BF16,
    F8E5M2,
    bf16_to_128,
    &from_f128_forms!(f8e5m2),
    (504, 28_704, 28_672),
  );
  check_bridge_pair(
    BF16,
    F6E2M3,
    bf16_to_128,
    &from_f128_forms!(f6e2m3),
    (64, 32_272, 32_256),
  );
  check_bridge_pair(
    BF16,
    F6E3M2,
    bf16_to_128,
    &from_f128_forms!(f6e3m2),
    (64, 31_776, 31_744),
  );
  check_bridge_pair(
    BF16,
    F4E2M1,
    bf16_to_128,
    &from_f128_forms!(f4e2m1),
    (16, 32_320, 32_256),
  );
}

#[inline(never)]
fn check_round_trip(
  model: Model,
  patterns: &[u128],
  trip: fn(u128) -> Result<u128, FromFloatError>,
) {
  for &bits in patterns {
    let (class, _) = model.decode(bits);
    let expected = match class {
      Class::SignalingNan => model_quiet(model, bits),
      Class::PseudoDenormal => bits | (1u128 << model.sig_bits),
      Class::Unsupported => model.nan_bits().unwrap(),
      Class::Zero | Class::Subnormal | Class::Normal | Class::Infinity | Class::QuietNan => bits,
    };
    assert_eq!(trip(bits), Ok(expected), "round trip {model:?} {bits:#x}");
  }
}

#[test]
fn round_trip_through_f128() {
  check_round_trip(F16, &small_encodings(16), |b| {
    aliases::f16::exact_from_f128(aliases::f16::from_bits(b as u16).to_f128())
      .map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(BF16, &small_encodings(16), |b| {
    bf16::exact_from_f128(bf16::from_bits(b as u16).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F8E4M3, &small_encodings(8), |b| {
    f8e4m3::exact_from_f128(f8e4m3::from_bits(b as u8).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F8E5M2, &small_encodings(8), |b| {
    f8e5m2::exact_from_f128(f8e5m2::from_bits(b as u8).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F6E2M3, &small_encodings(6), |b| {
    f6e2m3::exact_from_f128(f6e2m3::from_bits(b as u8).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F6E3M2, &small_encodings(6), |b| {
    f6e3m2::exact_from_f128(f6e3m2::from_bits(b as u8).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F4E2M1, &small_encodings(4), |b| {
    f4e2m1::exact_from_f128(f4e2m1::from_bits(b as u8).to_f128()).map(|v| u128::from(v.to_bits()))
  });
  check_round_trip(F80, &wide_patterns(80), |b| {
    f80::exact_from_f128(f80::from_bits(b).to_f128()).map(|v| v.to_bits())
  });
  check_round_trip(F128, &wide_patterns(128), |b| {
    aliases::f128::exact_from_f128(aliases::f128::from_bits(b).to_f128()).map(|v| v.to_bits())
  });
}

type CheckedFrom<S, F> = fn(S, RoundingMode) -> Option<F>;
type ExactFrom<S, F> = fn(S) -> Result<F, FromFloatError>;

struct StorageConvOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  from_f32: fn(f32) -> Float<E, M, C, R>,
  round_from_f32: fn(f32, RoundingMode) -> Float<E, M, C, R>,
  saturating_from_f32: fn(f32, RoundingMode) -> Float<E, M, C, R>,
  checked_from_f32: CheckedFrom<f32, Float<E, M, C, R>>,
  exact_from_f32: ExactFrom<f32, Float<E, M, C, R>>,
  from_f64: fn(f64) -> Float<E, M, C, R>,
  round_from_f64: fn(f64, RoundingMode) -> Float<E, M, C, R>,
  saturating_from_f64: fn(f64, RoundingMode) -> Float<E, M, C, R>,
  checked_from_f64: CheckedFrom<f64, Float<E, M, C, R>>,
  exact_from_f64: ExactFrom<f64, Float<E, M, C, R>>,
  from_f128: fn(aliases::f128) -> Float<E, M, C, R>,
  round_from_f128: fn(aliases::f128, RoundingMode) -> Float<E, M, C, R>,
  saturating_from_f128: fn(aliases::f128, RoundingMode) -> Float<E, M, C, R>,
  checked_from_f128: CheckedFrom<aliases::f128, Float<E, M, C, R>>,
  exact_from_f128: ExactFrom<aliases::f128, Float<E, M, C, R>>,
  to_f32: fn(&Float<E, M, C, R>) -> f32,
  round_to_f32: fn(&Float<E, M, C, R>, RoundingMode) -> f32,
  to_f64: fn(&Float<E, M, C, R>) -> f64,
  round_to_f64: fn(&Float<E, M, C, R>, RoundingMode) -> f64,
  to_f128: fn(&Float<E, M, C, R>) -> aliases::f128,
}

macro_rules! storage_conv_ops_for {
  ($ty:ty) => {
    StorageConvOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      from_f32: <$ty>::from_f32,
      round_from_f32: <$ty>::round_from_f32,
      saturating_from_f32: <$ty>::saturating_from_f32,
      checked_from_f32: <$ty>::checked_from_f32,
      exact_from_f32: <$ty>::exact_from_f32,
      from_f64: <$ty>::from_f64,
      round_from_f64: <$ty>::round_from_f64,
      saturating_from_f64: <$ty>::saturating_from_f64,
      checked_from_f64: <$ty>::checked_from_f64,
      exact_from_f64: <$ty>::exact_from_f64,
      from_f128: <$ty>::from_f128,
      round_from_f128: <$ty>::round_from_f128,
      saturating_from_f128: <$ty>::saturating_from_f128,
      checked_from_f128: <$ty>::checked_from_f128,
      exact_from_f128: <$ty>::exact_from_f128,
      to_f32: <$ty>::to_f32,
      round_to_f32: <$ty>::round_to_f32,
      to_f64: <$ty>::to_f64,
      round_to_f64: <$ty>::round_to_f64,
      to_f128: <$ty>::to_f128,
    }
  };
}

#[inline(never)]
fn check_storage_parity<E, M, C, D, R>(
  def: &StorageConvOps<E, M, C, D>,
  alt: &StorageConvOps<E, M, C, R>,
  patterns: &[u128],
  f32s: &[f32],
  f64s: &[f64],
  f128s: &[aliases::f128],
) where
  (E, M, C): FloatLayout<D> + FloatLayout<R>,
  D: StoragePattern,
  R: StoragePattern,
{
  let modes = [RoundingMode::HalfEven, RoundingMode::Up05];
  for &pat in patterns {
    let d = (def.from_bits)(D::from_u128(pat));
    let a = (alt.from_bits)(R::from_u128(pat));
    assert_eq!((alt.to_f32)(&a).to_bits(), (def.to_f32)(&d).to_bits());
    assert_eq!((alt.to_f64)(&a).to_bits(), (def.to_f64)(&d).to_bits());
    assert_eq!((alt.to_f128)(&a).to_bits(), (def.to_f128)(&d).to_bits());
    for mode in modes {
      assert_eq!(
        (alt.round_to_f32)(&a, mode).to_bits(),
        (def.round_to_f32)(&d, mode).to_bits()
      );
      assert_eq!(
        (alt.round_to_f64)(&a, mode).to_bits(),
        (def.round_to_f64)(&d, mode).to_bits()
      );
    }
  }
  for &x in f32s {
    assert_eq!(
      (alt.to_bits)(&(alt.from_f32)(x)).to_u128(),
      (def.to_bits)(&(def.from_f32)(x)).to_u128()
    );
    assert_eq!(
      (alt.exact_from_f32)(x).map(|v| (alt.to_bits)(&v).to_u128()),
      (def.exact_from_f32)(x).map(|v| (def.to_bits)(&v).to_u128())
    );
    for mode in modes {
      assert_eq!(
        (alt.to_bits)(&(alt.round_from_f32)(x, mode)).to_u128(),
        (def.to_bits)(&(def.round_from_f32)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.to_bits)(&(alt.saturating_from_f32)(x, mode)).to_u128(),
        (def.to_bits)(&(def.saturating_from_f32)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.checked_from_f32)(x, mode).map(|v| (alt.to_bits)(&v).to_u128()),
        (def.checked_from_f32)(x, mode).map(|v| (def.to_bits)(&v).to_u128())
      );
    }
  }
  for &x in f64s {
    assert_eq!(
      (alt.to_bits)(&(alt.from_f64)(x)).to_u128(),
      (def.to_bits)(&(def.from_f64)(x)).to_u128()
    );
    assert_eq!(
      (alt.exact_from_f64)(x).map(|v| (alt.to_bits)(&v).to_u128()),
      (def.exact_from_f64)(x).map(|v| (def.to_bits)(&v).to_u128())
    );
    for mode in modes {
      assert_eq!(
        (alt.to_bits)(&(alt.round_from_f64)(x, mode)).to_u128(),
        (def.to_bits)(&(def.round_from_f64)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.to_bits)(&(alt.saturating_from_f64)(x, mode)).to_u128(),
        (def.to_bits)(&(def.saturating_from_f64)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.checked_from_f64)(x, mode).map(|v| (alt.to_bits)(&v).to_u128()),
        (def.checked_from_f64)(x, mode).map(|v| (def.to_bits)(&v).to_u128())
      );
    }
  }
  for &x in f128s {
    assert_eq!(
      (alt.to_bits)(&(alt.from_f128)(x)).to_u128(),
      (def.to_bits)(&(def.from_f128)(x)).to_u128()
    );
    assert_eq!(
      (alt.exact_from_f128)(x).map(|v| (alt.to_bits)(&v).to_u128()),
      (def.exact_from_f128)(x).map(|v| (def.to_bits)(&v).to_u128())
    );
    for mode in modes {
      assert_eq!(
        (alt.to_bits)(&(alt.round_from_f128)(x, mode)).to_u128(),
        (def.to_bits)(&(def.round_from_f128)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.to_bits)(&(alt.saturating_from_f128)(x, mode)).to_u128(),
        (def.to_bits)(&(def.saturating_from_f128)(x, mode)).to_u128()
      );
      assert_eq!(
        (alt.checked_from_f128)(x, mode).map(|v| (alt.to_bits)(&v).to_u128()),
        (def.checked_from_f128)(x, mode).map(|v| (def.to_bits)(&v).to_u128())
      );
    }
  }
}

fn sample_64(bits: u32, seed: u64) -> Vec<u128> {
  let limit = if tier().is_miri() { 8 } else { 64 };
  if bits <= 6 {
    let mut v = small_encodings(bits);
    v.truncate(limit);
    return v;
  }
  let mask = u128::MAX >> (128 - bits);
  let mut words = Words::new(seed);
  let mut out = vec![0, 1, mask, 1u128 << (bits - 1)];
  while out.len() < limit {
    out.push(((u128::from(words.next()) << 64) | u128::from(words.next())) & mask);
  }
  out.truncate(limit);
  out
}

macro_rules! check_storage_convert {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $def:ty, $r:ty, $pats:expr, $f32s:expr, $f64s:expr, $f128s:expr) => {
    #[inline(never)]
    fn $fn_name(pats: &[u128], f32s: &[f32], f64s: &[f64], f128s: &[aliases::f128]) {
      check_storage_parity(
        &storage_conv_ops_for!(Float<$e, $m, $c, $def>),
        &storage_conv_ops_for!(Float<$e, $m, $c, $r>),
        pats,
        f32s,
        f64s,
        f128s,
      );
    }
    $fn_name($pats, $f32s, $f64s, $f128s);
  };
}

fn storage_inputs() -> (Vec<f32>, Vec<f64>, Vec<aliases::f128>) {
  let count = if tier().is_miri() { 8 } else { 64 };
  let mut words = Words::new(9090);
  let mut f32s = vec![
    0.0_f32,
    -0.0,
    0.1,
    465.0,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::from_bits(0x7f80_0001),
    f32::from_bits(0xffc0_2000),
  ];
  let mut f64s = vec![
    0.0_f64,
    -0.0,
    0.1,
    465.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::from_bits(0xfff0_0000_0000_0001),
    f64::from_bits(0x7ff8_0000_0000_0001),
  ];
  let mut f128s = vec![
    aliases::f128::ZERO,
    aliases::f128::NEG_ZERO,
    aliases::f128::ONE,
    aliases::f128::MAX,
    aliases::f128::INFINITY,
    aliases::f128::NEG_INFINITY,
    aliases::f128::from_bits(0x7fff_4000_0000_0000_0000_0000_0000_0000),
    aliases::f128::from_bits(0xffff_0000_0000_0000_0000_0000_0000_0001),
  ];
  while f32s.len() < count {
    f32s.push(f32::from_bits(words.next() as u32));
    f64s.push(f64::from_bits(words.next()));
    f128s.push(aliases::f128::from_bits(
      (u128::from(words.next()) << 64) | u128::from(words.next()),
    ));
  }
  f32s.truncate(count);
  f64s.truncate(count);
  f128s.truncate(count);
  (f32s, f64s, f128s)
}

#[test]
fn storages_convert_f16_and_bf16() {
  let (f32s, f64s, f128s) = storage_inputs();
  let p16 = sample_64(16, 16);
  check_storage_convert!(s1, U5, U10, Ieee, u16, u32, &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(s2, U5, U10, Ieee, u16, u128, &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(s3, U5, U10, Ieee, u16, [u8; 2], &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(s4, U5, U10, Ieee, u16, [u8; 3], &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(s5, U5, U10, Ieee, u16, [u16; 1], &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(s6, U5, U10, Ieee, u16, [u64; 1], &p16, &f32s, &f64s, &f128s);
  check_storage_convert!(
    s7, U5, U10, Ieee, u16, [u128; 1], &p16, &f32s, &f64s, &f128s
  );

  let pb = sample_64(16, 17);
  check_storage_convert!(b1, U8, U7, Ieee, u16, u32, &pb, &f32s, &f64s, &f128s);
  check_storage_convert!(b2, U8, U7, Ieee, u16, [u8; 2], &pb, &f32s, &f64s, &f128s);
  check_storage_convert!(b3, U8, U7, Ieee, u16, [u8; 3], &pb, &f32s, &f64s, &f128s);
  check_storage_convert!(b4, U8, U7, Ieee, u16, [u16; 1], &pb, &f32s, &f64s, &f128s);
  check_storage_convert!(b5, U8, U7, Ieee, u16, [u64; 1], &pb, &f32s, &f64s, &f128s);
  check_storage_convert!(b6, U8, U7, Ieee, u16, [u128; 1], &pb, &f32s, &f64s, &f128s);
}

#[test]
fn storages_convert_tiny() {
  let (f32s, f64s, f128s) = storage_inputs();
  let p8 = sample_64(8, 8);
  check_storage_convert!(a1, U4, U3, NanOnly, u8, u32, &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(a2, U4, U3, NanOnly, u8, [u8; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(a3, U4, U3, NanOnly, u8, [u8; 2], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(a4, U4, U3, NanOnly, u8, [u16; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(a5, U4, U3, NanOnly, u8, [u64; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(
    a6, U4, U3, NanOnly, u8, [u128; 1], &p8, &f32s, &f64s, &f128s
  );

  check_storage_convert!(c1, U5, U2, Ieee, u8, u32, &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(c2, U5, U2, Ieee, u8, [u8; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(c3, U5, U2, Ieee, u8, [u8; 2], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(c4, U5, U2, Ieee, u8, [u16; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(c5, U5, U2, Ieee, u8, [u64; 1], &p8, &f32s, &f64s, &f128s);
  check_storage_convert!(c6, U5, U2, Ieee, u8, [u128; 1], &p8, &f32s, &f64s, &f128s);

  let p6 = sample_64(6, 6);
  check_storage_convert!(d1, U2, U3, FiniteOnly, u8, u32, &p6, &f32s, &f64s, &f128s);
  check_storage_convert!(
    d2, U2, U3, FiniteOnly, u8, [u8; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    d3, U2, U3, FiniteOnly, u8, [u8; 2], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    d4, U2, U3, FiniteOnly, u8, [u16; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    d5, U2, U3, FiniteOnly, u8, [u64; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    d6, U2, U3, FiniteOnly, u8, [u128; 1], &p6, &f32s, &f64s, &f128s
  );

  check_storage_convert!(e1, U3, U2, FiniteOnly, u8, u32, &p6, &f32s, &f64s, &f128s);
  check_storage_convert!(
    e2, U3, U2, FiniteOnly, u8, [u8; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    e3, U3, U2, FiniteOnly, u8, [u8; 2], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    e4, U3, U2, FiniteOnly, u8, [u16; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    e5, U3, U2, FiniteOnly, u8, [u64; 1], &p6, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    e6, U3, U2, FiniteOnly, u8, [u128; 1], &p6, &f32s, &f64s, &f128s
  );

  let p4 = sample_64(4, 4);
  check_storage_convert!(f1, U2, U1, FiniteOnly, u8, u32, &p4, &f32s, &f64s, &f128s);
  check_storage_convert!(
    f2, U2, U1, FiniteOnly, u8, [u8; 1], &p4, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    f3, U2, U1, FiniteOnly, u8, [u8; 2], &p4, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    f4, U2, U1, FiniteOnly, u8, [u16; 1], &p4, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    f5, U2, U1, FiniteOnly, u8, [u64; 1], &p4, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    f6, U2, U1, FiniteOnly, u8, [u128; 1], &p4, &f32s, &f64s, &f128s
  );
}

#[test]
fn storages_convert_wide() {
  let (f32s, f64s, f128s) = storage_inputs();
  let p80 = sample_64(80, 80);
  check_storage_convert!(
    x1, U15, U64, X87, u128, [u8; 10], &p80, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    x2, U15, U64, X87, u128, [u16; 5], &p80, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    x3, U15, U64, X87, u128, [u32; 3], &p80, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    x4, U15, U64, X87, u128, [u64; 2], &p80, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    x5, U15, U64, X87, u128, [u128; 1], &p80, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    x6, U15, U64, X87, u128, [u64; 3], &p80, &f32s, &f64s, &f128s
  );

  let p128 = sample_64(128, 128);
  check_storage_convert!(
    q1, U15, U112, Ieee, u128, [u8; 16], &p128, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    q2, U15, U112, Ieee, u128, [u16; 8], &p128, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    q3, U15, U112, Ieee, u128, [u32; 4], &p128, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    q4, U15, U112, Ieee, u128, [u64; 2], &p128, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    q5, U15, U112, Ieee, u128, [u128; 1], &p128, &f32s, &f64s, &f128s
  );
  check_storage_convert!(
    q6, U15, U112, Ieee, u128, [u64; 3], &p128, &f32s, &f64s, &f128s
  );
}

#[test]
fn decode_table_lengths() {
  assert_eq!(<(U4, U3, NanOnly) as Spec>::DECODE.len(), 1 << 8);
  assert_eq!(<(U5, U2, Ieee) as Spec>::DECODE.len(), 1 << 8);
  assert_eq!(<(U2, U3, FiniteOnly) as Spec>::DECODE.len(), 1 << 6);
  assert_eq!(<(U3, U2, FiniteOnly) as Spec>::DECODE.len(), 1 << 6);
  assert_eq!(<(U2, U1, FiniteOnly) as Spec>::DECODE.len(), 1 << 4);

  assert_eq!(<(U5, U10, Ieee) as Spec>::DECODE.len(), 0);
  assert_eq!(<(U8, U7, Ieee) as Spec>::DECODE.len(), 0);
  assert_eq!(<(U15, U64, X87) as Spec>::DECODE.len(), 0);
  assert_eq!(<(U15, U112, Ieee) as Spec>::DECODE.len(), 0);
  assert_eq!(<Binary32 as Spec>::DECODE.len(), 0);
  assert_eq!(<Binary64 as Spec>::DECODE.len(), 0);
}

#[test]
fn native_f64_to_f32_hardware_and_trait_conversions() {
  let count = match tier() {
    Tier::Full => 1 << 20,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let mut words = Words::new(64320);
  for i in 0..count {
    let bits = random_source(&mut words, F64, F32, i) as u64;
    let x = f64::from_bits(bits);
    if !x.is_nan() {
      assert_eq!(
        BinaryFloat::to_f32(&x).to_bits(),
        (x as f32).to_bits(),
        "f64->f32 hardware bits={bits:#018x}"
      );
    }
    let ap_src = ieee::Double::from_bits(u128::from(bits));
    for (mode, ap_round) in APFLOAT_MODES {
      let mut lost = false;
      let exp_f32 =
        <ieee::Double as FloatConvert<ieee::Single>>::convert_r(ap_src, ap_round, &mut lost)
          .value
          .to_bits() as u32;
      assert_eq!(
        BinaryFloat::round_to_f32(&x, mode).to_bits(),
        exp_f32,
        "f64->f32 apfloat bits={bits:#018x} mode={mode:?}"
      );
    }
  }

  // `BinaryFloat::to_f32` on `f32` and `to_f64` on `f64` quiet a signaling NaN while keeping its
  // sign and payload, and preserve non-NaN values; `to_f128` is exact.
  assert_eq!(
    BinaryFloat::to_f32(&f32::from_bits(0xff80_0005)).to_bits(),
    0xffc0_0005
  );
  assert_eq!(
    BinaryFloat::to_f64(&f64::from_bits(0xfff0_0000_0000_0005)).to_bits(),
    0xfff8_0000_0000_0005
  );
  assert_eq!(
    BinaryFloat::to_f64(&f32::from_bits(0x3f80_0000)).to_bits(),
    1.0_f64.to_bits()
  );
  assert_eq!(
    BinaryFloat::to_f128(&f32::from_bits(0x3f80_0000)).to_bits(),
    aliases::f128::ONE.to_bits()
  );
  assert_eq!(
    BinaryFloat::to_f128(&f64::from_bits(0xbff0_0000_0000_0000)).to_bits(),
    aliases::f128::NEG_ONE.to_bits()
  );
}
