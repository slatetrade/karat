//! Tests for float arithmetic (`add_round`, `sub_round`, `mul_round`, `midpoint`, `+`, `-`, `*`,
//! `+=`, `-=`, `*=`, `Sum` and `Product`): exhaustive 8-bit sweeps, 16-bit sweeps and searches,
//! wide and native tests against `rustc_apfloat`, the hardware and the exact model, special-value
//! and golden tables, `const` evaluation, operators, folds, storage parity and [`FloatNan`].

use core::cmp::Ordering;

use rustc_apfloat::{Float as _, ieee};
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, MINI, Mini, Model, StoragePattern,
  convert::APFLOAT_MODES, exact, order::model_quiet,
};
use crate::{
  BinaryFloat, Float, FloatLayout, FloatNan, Ieee, NanEncoding, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f8e4m3, f8e5m2, f80},
  bigint::{
    MODES, Tier,
    floats::{Words, pow2},
    tier,
  },
  float::{format::Spec, word},
};

/// The seven rounding modes other than `HalfEven`.
pub(super) const OTHER_MODES: [RoundingMode; 7] = [
  RoundingMode::Up,
  RoundingMode::Down,
  RoundingMode::Ceiling,
  RoundingMode::Floor,
  RoundingMode::HalfUp,
  RoundingMode::HalfDown,
  RoundingMode::Up05,
];

/// The three rounding modes that `rustc_apfloat` does not provide.
pub(super) const MODEL_ONLY_MODES: [RoundingMode; 3] =
  [RoundingMode::Up, RoundingMode::HalfDown, RoundingMode::Up05];

#[derive(Clone, Copy, Debug)]
enum Op {
  Add,
  Sub,
  Mul,
}

/// Checks every pair of an 8-bit format (thinned in Debug and Miri) in both `word::small` and
/// `word::wide` against the exact integer model.
#[inline(never)]
fn check_8bit_exhaustive<F: Spec>(model: Model) {
  let stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 61,
    Tier::Miri => 4001,
  };
  let mut small_count = 0usize;
  let mut wide_count = 0usize;
  for a in 0u32..256 {
    for b in 0u32..256 {
      let idx = (a as usize) * 256 + (b as usize);
      if !idx.is_multiple_of(stride) {
        continue;
      }
      let (a128, b128) = (u128::from(a), u128::from(b));
      for mode in MODES {
        let exp_add = exact::sum(model, a128, b128, false, 0, mode).bits;
        assert_eq!(
          u128::from(word::small::add::<F>(a, b, mode)),
          exp_add,
          "small add {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        small_count += 1;
        assert_eq!(
          word::wide::add::<F>(a128, b128, mode),
          exp_add,
          "wide add {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        wide_count += 1;

        let exp_sub = exact::sum(model, a128, b128, true, 0, mode).bits;
        assert_eq!(
          u128::from(word::small::sub::<F>(a, b, mode)),
          exp_sub,
          "small sub {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        small_count += 1;
        assert_eq!(
          word::wide::sub::<F>(a128, b128, mode),
          exp_sub,
          "wide sub {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        wide_count += 1;

        let exp_mul = exact::product(model, a128, b128, mode).bits;
        assert_eq!(
          u128::from(word::small::mul::<F>(a, b, mode)),
          exp_mul,
          "small mul {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        small_count += 1;
        assert_eq!(
          word::wide::mul::<F>(a128, b128, mode),
          exp_mul,
          "wide mul {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        wide_count += 1;
      }

      let exp_mid = exact::sum(model, a128, b128, false, -1, RoundingMode::HalfEven).bits;
      assert_eq!(
        u128::from(word::small::midpoint::<F>(a, b)),
        exp_mid,
        "small midpoint {model:?} a={a:#04x} b={b:#04x}"
      );
      small_count += 1;
      assert_eq!(
        word::wide::midpoint::<F>(a128, b128),
        exp_mid,
        "wide midpoint {model:?} a={a:#04x} b={b:#04x}"
      );
      wide_count += 1;
    }
  }
  if tier().is_full() {
    assert_eq!(small_count, 1_638_400, "small count {model:?}");
    assert_eq!(wide_count, 1_638_400, "wide count {model:?}");
  } else {
    assert!(small_count > 0 && small_count == wide_count);
  }
}

#[test]
fn exhaustive_8bit_f8e4m3() {
  check_8bit_exhaustive::<(U4, U3, NanOnly)>(F8E4M3);
}

#[test]
fn exhaustive_8bit_f8e5m2() {
  check_8bit_exhaustive::<(U5, U2, Ieee)>(F8E5M2);
}

#[test]
fn exhaustive_8bit_mini() {
  check_8bit_exhaustive::<Mini>(MINI);
}

/// The magnitudes of a 16-bit format with infinities as `f64`s, all exact.
pub(super) struct Line {
  /// The value of each canonical magnitude, by its bits, and after `MAX` the value one step above
  /// it, at the bits of the infinity.
  pub(super) value: Vec<f64>,
  /// The middle between `value[k]` and `value[k + 1]`.
  pub(super) edge: Vec<f64>,
}

impl Line {
  /// Builds the exact magnitude table and midpoint table of a 16-bit IEEE format.
  pub(super) fn new(model: Model) -> Self {
    let max = model.max_bits() as usize;
    let mut value = Vec::with_capacity(max + 2);
    for k in 0..=max {
      let (sig, exp) = model.finite(k as u128);
      value.push(sig as f64 * pow2(exp));
    }
    value.push(2.0 * value[max] - value[max - 1]);
    let mut edge = Vec::with_capacity(max + 1);
    for k in 0..=max {
      edge.push(0.5 * (value[k] + value[k + 1]));
    }
    Self { value, edge }
  }

  /// Decodes every 16-bit pattern of `model` to its `f64` value (infinities and NaNs included).
  pub(super) fn decode_all(&self, model: Model) -> Vec<f64> {
    let infinity = model.infinity_bits().expect("16-bit format has infinity") as usize;
    let mut table = Vec::with_capacity(65_536);
    for bits in 0u32..65_536 {
      let mag = (bits & 0x7fff) as usize;
      let neg = (bits & 0x8000) != 0;
      let v = if mag < infinity {
        let x = self.value[mag];
        if neg { -x } else { x }
      } else if mag == infinity {
        if neg {
          f64::NEG_INFINITY
        } else {
          f64::INFINITY
        }
      } else {
        f64::NAN
      };
      table.push(v);
    }
    table
  }

  /// All non-NaN 16-bit encodings of `model`.
  pub(super) fn non_nan(model: Model) -> Vec<u16> {
    let infinity = model.infinity_bits().expect("16-bit format has infinity") as u16;
    let mut out = Vec::with_capacity((usize::from(infinity) + 1) * 2);
    for mag in 0..=infinity {
      out.push(mag);
    }
    for mag in 0..=infinity {
      out.push(0x8000 | mag);
    }
    out
  }
}

/// Whether `bits` is `exact` rounded to nearest, ties to even, by the definition: `exact` lies
/// between the two middles around the result, or on one of them if the result is even.
#[inline]
pub(super) fn is_nearest(model: Model, line: &Line, bits: u16, exact: f64) -> bool {
  let sign = 1u16 << 15;
  let (magnitude, infinity) = (
    bits & !sign,
    model.infinity_bits().expect("format has infinity") as u16,
  );
  if exact.is_nan() {
    return Some(u128::from(bits)) == model.nan_bits();
  }
  if exact.is_sign_negative() != (bits & sign != 0) || magnitude > infinity {
    return false;
  }
  let (x, even) = (exact.abs(), magnitude & 1 == 0);
  let above = magnitude == 0 || {
    let edge = line.edge[usize::from(magnitude) - 1];
    edge < x || (edge == x && even)
  };
  let below = magnitude == infinity || {
    let edge = line.edge[usize::from(magnitude)];
    x < edge || (x == edge && even)
  };
  above && below
}

/// `a + b` as its rounding to an `f64` and the exact error of that rounding.
#[inline]
pub(super) fn two_sum(a: f64, b: f64) -> (f64, f64) {
  let sum = a + b;
  let part = sum - a;
  (sum, (a - (sum - part)) + (b - part))
}

/// The nonzero value `s + t`, where `s` is its rounding to an `f64`, rounded with `mode`, by a
/// search among the values of the format.
#[inline]
pub(super) fn searched(model: Model, line: &Line, s: f64, t: f64, mode: RoundingMode) -> u128 {
  let negative = s < 0.0;
  let (s, t) = if negative { (-s, -t) } else { (s, t) };
  let last = line.value.len() - 1;
  let mut index = line.value.partition_point(|&value| value <= s) - 1;
  if line.value[index] == s && t < 0.0 {
    // The value lies just below `value[index]`.
    index -= 1;
  }
  if index == last {
    return exact::overflow_bits(model, negative, mode);
  }
  let sign = if negative { 1 << 15 } else { 0 };
  if line.value[index] == s && t == 0.0 {
    return sign | index as u128;
  }
  let half = match s.partial_cmp(&line.edge[index]) {
    Some(Ordering::Equal) => t.partial_cmp(&0.0),
    other => other,
  };
  let away = exact::steps_away(mode, negative, half.expect("no NaN"), index & 1 == 1);
  if index + usize::from(away) == last {
    exact::overflow_bits(model, negative, mode)
  } else {
    sign | (index + usize::from(away)) as u128
  }
}

/// Checks every non-NaN pair of a 16-bit format (random sample in Debug/Miri) in `HalfEven`.
#[inline(never)]
fn check_16bit_half_even_sweep(
  model: Model,
  expected_full_pairs: u64,
  seed: u64,
  op: fn(u16, u16) -> u16,
  oracle: fn(f64, f64) -> f64,
) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let non_nan = Line::non_nan(model);
  if tier().is_full() {
    let mut count = 0u64;
    for &a in &non_nan {
      let da = decoded[usize::from(a)];
      for &b in &non_nan {
        let got = op(a, b);
        let exact = oracle(da, decoded[usize::from(b)]);
        assert!(
          is_nearest(model, &line, got, exact),
          "{model:?} HalfEven a={a:#06x} b={b:#06x} got={got:#06x} exact={exact:?}"
        );
        count += 1;
      }
    }
    assert_eq!(count, expected_full_pairs);
  } else {
    let count = match tier() {
      Tier::Debug => 1usize << 13,
      Tier::Miri => 16,
      Tier::Full => unreachable!(),
    };
    let n = non_nan.len() as u64;
    let mut words = Words::new(seed);
    for _ in 0..count {
      let a = non_nan[(words.next() % n) as usize];
      let b = non_nan[(words.next() % n) as usize];
      let got = op(a, b);
      let exact = oracle(decoded[usize::from(a)], decoded[usize::from(b)]);
      assert!(
        is_nearest(model, &line, got, exact),
        "{model:?} HalfEven a={a:#06x} b={b:#06x} got={got:#06x} exact={exact:?}"
      );
    }
  }
}

#[test]
fn sweep_f16_add_half_even() {
  check_16bit_half_even_sweep(
    F16,
    4_030_980_100,
    16_01,
    |a, b| {
      aliases::f16::from_bits(a)
        .add_round(&aliases::f16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a + b,
  );
}

#[test]
fn sweep_f16_sub_half_even() {
  check_16bit_half_even_sweep(
    F16,
    4_030_980_100,
    16_02,
    |a, b| {
      aliases::f16::from_bits(a)
        .sub_round(&aliases::f16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a - b,
  );
}

#[test]
fn sweep_f16_mul_half_even() {
  check_16bit_half_even_sweep(
    F16,
    4_030_980_100,
    16_03,
    |a, b| {
      aliases::f16::from_bits(a)
        .mul_round(&aliases::f16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a * b,
  );
}

#[test]
fn sweep_bf16_add_half_even() {
  check_16bit_half_even_sweep(
    BF16,
    4_261_739_524,
    16_11,
    |a, b| {
      bf16::from_bits(a)
        .add_round(&bf16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a + b,
  );
}

#[test]
fn sweep_bf16_sub_half_even() {
  check_16bit_half_even_sweep(
    BF16,
    4_261_739_524,
    16_12,
    |a, b| {
      bf16::from_bits(a)
        .sub_round(&bf16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a - b,
  );
}

#[test]
fn sweep_bf16_mul_half_even() {
  check_16bit_half_even_sweep(
    BF16,
    4_261_739_524,
    16_13,
    |a, b| {
      bf16::from_bits(a)
        .mul_round(&bf16::from_bits(b), RoundingMode::HalfEven)
        .to_bits()
    },
    |a, b| a * b,
  );
}

/// Checks random finite nonzero-result pairs of a 16-bit format across the other seven modes by
/// binary search in `Line`.
#[inline(never)]
fn check_16bit_other_modes(
  model: Model,
  seed: u64,
  op: fn(u16, u16, RoundingMode) -> u16,
  exact_pair: fn(f64, f64) -> (f64, f64),
) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let count = match tier() {
    Tier::Full => 1usize << 24,
    Tier::Debug => 1 << 11,
    Tier::Miri => 8,
  };
  let exp_mask = ((1u16 << model.exp_bits) - 1) << model.sig_bits;
  let max_finite_exp = (1i32 << model.exp_bits) - 2;
  let infinity = model.infinity_bits().expect("format has infinity") as u16;
  let mut words = Words::new(seed);
  let mut checked = 0usize;
  let mut draw = 0usize;
  while checked < count {
    let w = words.next();
    let a = w as u16;
    let mut b = (w >> 16) as u16;
    if draw & 1 == 1 {
      let ea = ((a & exp_mask) >> model.sig_bits) as i32;
      let delta = ((w >> 32) % 27) as i32 - 13;
      let eb = (ea + delta).clamp(0, max_finite_exp) as u16;
      b = (b & !exp_mask) | (eb << model.sig_bits);
    }
    draw += 1;
    if (a & 0x7fff) >= infinity || (b & 0x7fff) >= infinity {
      continue;
    }
    let (s, t) = exact_pair(decoded[usize::from(a)], decoded[usize::from(b)]);
    if s == 0.0 || !s.is_finite() {
      continue;
    }
    for mode in OTHER_MODES {
      let got = u128::from(op(a, b, mode));
      let exp = searched(model, &line, s, t, mode);
      assert_eq!(
        got, exp,
        "{model:?} a={a:#06x} b={b:#06x} mode={mode:?} s={s:?} t={t:?}"
      );
    }
    checked += 1;
  }
}

#[test]
fn f16_add_other_modes() {
  check_16bit_other_modes(
    F16,
    17_01,
    |a, b, m| {
      aliases::f16::from_bits(a)
        .add_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    two_sum,
  );
}

#[test]
fn f16_sub_other_modes() {
  check_16bit_other_modes(
    F16,
    17_02,
    |a, b, m| {
      aliases::f16::from_bits(a)
        .sub_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    |a, b| two_sum(a, -b),
  );
}

#[test]
fn f16_mul_other_modes() {
  check_16bit_other_modes(
    F16,
    17_03,
    |a, b, m| {
      aliases::f16::from_bits(a)
        .mul_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    |a, b| (a * b, 0.0),
  );
}

#[test]
fn bf16_add_other_modes() {
  check_16bit_other_modes(
    BF16,
    17_11,
    |a, b, m| {
      bf16::from_bits(a)
        .add_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    two_sum,
  );
}

#[test]
fn bf16_sub_other_modes() {
  check_16bit_other_modes(
    BF16,
    17_12,
    |a, b, m| {
      bf16::from_bits(a)
        .sub_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    |a, b| two_sum(a, -b),
  );
}

#[test]
fn bf16_mul_other_modes() {
  check_16bit_other_modes(
    BF16,
    17_13,
    |a, b, m| {
      bf16::from_bits(a)
        .mul_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    |a, b| (a * b, 0.0),
  );
}

#[inline(never)]
fn check_16bit_nan_operands(
  model: Model,
  seed: u64,
  add: fn(u16, u16, RoundingMode) -> u16,
  sub: fn(u16, u16, RoundingMode) -> u16,
  mul: fn(u16, u16, RoundingMode) -> u16,
  mid: fn(u16, u16) -> u16,
) {
  let infinity = model.infinity_bits().expect("format has infinity") as u16;
  let mut nans = Vec::new();
  for mag in (infinity + 1)..=0x7fff {
    nans.push(mag);
    nans.push(0x8000 | mag);
  }
  let (nan_stride, other_count) = if tier().is_miri() {
    ((nans.len() / 8).max(1), 4usize)
  } else {
    (1, 64)
  };
  let mut words = Words::new(seed);
  let expected_nan = |a: u16, b: u16| -> u16 {
    let (ca, _) = model.decode(u128::from(a));
    if matches!(ca, Class::QuietNan | Class::SignalingNan) {
      model_quiet(model, u128::from(a)) as u16
    } else {
      model_quiet(model, u128::from(b)) as u16
    }
  };
  for &nan in nans.iter().step_by(nan_stride) {
    for _ in 0..other_count {
      let other = words.next() as u16;
      for (a, b) in [(nan, other), (other, nan)] {
        let exp = expected_nan(a, b);
        for mode in [RoundingMode::HalfEven, RoundingMode::Floor] {
          assert_eq!(
            add(a, b, mode),
            exp,
            "nan add {model:?} a={a:#06x} b={b:#06x} mode={mode:?}"
          );
          assert_eq!(
            sub(a, b, mode),
            exp,
            "nan sub {model:?} a={a:#06x} b={b:#06x} mode={mode:?}"
          );
          assert_eq!(
            mul(a, b, mode),
            exp,
            "nan mul {model:?} a={a:#06x} b={b:#06x} mode={mode:?}"
          );
        }
        assert_eq!(mid(a, b), exp, "nan mid {model:?} a={a:#06x} b={b:#06x}");
      }
    }
  }
}

#[test]
fn f16_and_bf16_nan_operands() {
  check_16bit_nan_operands(
    F16,
    18_01,
    |a, b, m| {
      aliases::f16::from_bits(a)
        .add_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    |a, b, m| {
      aliases::f16::from_bits(a)
        .sub_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    |a, b, m| {
      aliases::f16::from_bits(a)
        .mul_round(&aliases::f16::from_bits(b), m)
        .to_bits()
    },
    |a, b| {
      aliases::f16::from_bits(a)
        .midpoint(&aliases::f16::from_bits(b))
        .to_bits()
    },
  );
  check_16bit_nan_operands(
    BF16,
    18_02,
    |a, b, m| {
      bf16::from_bits(a)
        .add_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    |a, b, m| {
      bf16::from_bits(a)
        .sub_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    |a, b, m| {
      bf16::from_bits(a)
        .mul_round(&bf16::from_bits(b), m)
        .to_bits()
    },
    |a, b| bf16::from_bits(a).midpoint(&bf16::from_bits(b)).to_bits(),
  );
}

/// Draws a pair of encodings for `f32`, `f64`, `f80` or `f128` covering edge exponents, critical
/// exponent differences, sparse significands that produce ties, and (for `X87`) occasional
/// unsupported encodings.
fn wide_pair(words: &mut Words, model: Model, i: usize, for_mul: bool) -> (u128, u128) {
  let exp_max = (1i32 << model.exp_bits) - 1;
  let p = model.precision() as i32;
  let exp_a = if i.is_multiple_of(4) {
    let r = (words.next() % 8) as i32;
    if r < 4 { r } else { exp_max - (r - 4) }
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let exp_b = if for_mul && i.is_multiple_of(3) {
    let target = match words.next() % 3 {
      0 => model.emax(),
      1 => model.emin(),
      _ => model.quantum(),
    };
    let jitter = (words.next() % 7) as i32 - 3;
    (target + 2 * model.bias() - exp_a + jitter).clamp(0, exp_max)
  } else {
    let deltas = [0, 1, -1, 2, 3, 4, p - 1, p, p + 1, p + 2, p + 3, -p];
    let choice = (words.next() % 13) as usize;
    if choice < deltas.len() {
      (exp_a + deltas[choice]).clamp(0, exp_max)
    } else {
      (words.next() % (exp_max as u64 + 1)) as i32
    }
  };
  let draw_sig = |words: &mut Words| -> u128 {
    let mask = u128::MAX >> (128 - model.sig_bits);
    let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    if words.next() % 5 < 2 {
      let top_bits = ((words.next() % 6) as u32) + 1;
      let shift = model.sig_bits.saturating_sub(top_bits);
      let top = raw & !((1u128 << shift) - 1);
      top | u128::from(words.next() & 1)
    } else {
      raw
    }
  };
  let mut sa = draw_sig(words);
  let mut sb = draw_sig(words);
  if matches!(model.kind, Kind::X87) && !i.is_multiple_of(20) {
    let j = 1u128 << (model.sig_bits - 1);
    if exp_a != 0 {
      sa |= j;
    }
    if exp_b != 0 {
      sb |= j;
    }
  }
  let sign_bit = 1u128 << (model.bits() - 1);
  let sign_a = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let sign_b = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let a = sign_a | ((exp_a as u128) << model.sig_bits) | sa;
  let b = sign_b | ((exp_b as u128) << model.sig_bits) | sb;
  (a, b)
}

#[inline(never)]
fn check_wide_add_sub<A: rustc_apfloat::Float>(
  model: Model,
  seed: u64,
  add: fn(u128, u128, RoundingMode) -> u128,
  sub: fn(u128, u128, RoundingMode) -> u128,
  mid: fn(u128, u128) -> u128,
) {
  let count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1 << 10,
    Tier::Miri => 4,
  };
  let all_modes_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug | Tier::Miri => count,
  };
  let mut words = Words::new(seed);
  for i in 0..count {
    let (a, b) = wide_pair(&mut words, model, i, false);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    let unsupported = ca.is_unsupported() || cb.is_unsupported();
    if !unsupported {
      let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          add(a, b, mode),
          ap_a.add_r(ap_b, ap_round).value.to_bits(),
          "apfloat add {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
        assert_eq!(
          sub(a, b, mode),
          ap_a.sub_r(ap_b, ap_round).value.to_bits(),
          "apfloat sub {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
    if i < all_modes_count || unsupported {
      for mode in MODES {
        assert_eq!(
          add(a, b, mode),
          exact::sum(model, a, b, false, 0, mode).bits,
          "model add {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
        assert_eq!(
          sub(a, b, mode),
          exact::sum(model, a, b, true, 0, mode).bits,
          "model sub {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
      assert_eq!(
        mid(a, b),
        exact::sum(model, a, b, false, -1, RoundingMode::HalfEven).bits,
        "model midpoint {model:?} a={a:#x} b={b:#x}"
      );
    } else {
      for mode in MODEL_ONLY_MODES {
        assert_eq!(
          add(a, b, mode),
          exact::sum(model, a, b, false, 0, mode).bits,
          "model add {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
        assert_eq!(
          sub(a, b, mode),
          exact::sum(model, a, b, true, 0, mode).bits,
          "model sub {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
  }
}

#[test]
fn wide_f80_add_sub() {
  check_wide_add_sub::<ieee::X87DoubleExtended>(
    F80,
    80_01,
    |a, b, m| f80::from_bits(a).add_round(&f80::from_bits(b), m).to_bits(),
    |a, b, m| f80::from_bits(a).sub_round(&f80::from_bits(b), m).to_bits(),
    |a, b| f80::from_bits(a).midpoint(&f80::from_bits(b)).to_bits(),
  );
}

#[test]
fn wide_f128_add_sub() {
  check_wide_add_sub::<ieee::Quad>(
    F128,
    128_01,
    |a, b, m| {
      aliases::f128::from_bits(a)
        .add_round(&aliases::f128::from_bits(b), m)
        .to_bits()
    },
    |a, b, m| {
      aliases::f128::from_bits(a)
        .sub_round(&aliases::f128::from_bits(b), m)
        .to_bits()
    },
    |a, b| {
      aliases::f128::from_bits(a)
        .midpoint(&aliases::f128::from_bits(b))
        .to_bits()
    },
  );
}

#[inline(never)]
fn check_wide_mul<A: rustc_apfloat::Float>(
  model: Model,
  seed: u64,
  mul: fn(u128, u128, RoundingMode) -> u128,
) {
  let count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1 << 10,
    Tier::Miri => 4,
  };
  let all_modes_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug | Tier::Miri => count,
  };
  let mut words = Words::new(seed);
  for i in 0..count {
    let (a, b) = wide_pair(&mut words, model, i, true);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    let unsupported = ca.is_unsupported() || cb.is_unsupported();
    if !unsupported {
      let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          mul(a, b, mode),
          ap_a.mul_r(ap_b, ap_round).value.to_bits(),
          "apfloat mul {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
    if i < all_modes_count || unsupported {
      for mode in MODES {
        assert_eq!(
          mul(a, b, mode),
          exact::product(model, a, b, mode).bits,
          "model mul {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    } else {
      for mode in MODEL_ONLY_MODES {
        assert_eq!(
          mul(a, b, mode),
          exact::product(model, a, b, mode).bits,
          "model mul {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
  }
}

#[test]
fn wide_f80_mul() {
  check_wide_mul::<ieee::X87DoubleExtended>(F80, 80_02, |a, b, m| {
    f80::from_bits(a).mul_round(&f80::from_bits(b), m).to_bits()
  });
}

#[test]
fn wide_f128_mul() {
  check_wide_mul::<ieee::Quad>(F128, 128_02, |a, b, m| {
    aliases::f128::from_bits(a)
      .mul_round(&aliases::f128::from_bits(b), m)
      .to_bits()
  });
}

#[test]
fn native_f32_add_sub() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_count = match tier() {
    Tier::Full => 1usize << 19,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 512,
    Tier::Miri => 4,
  };

  let mut words = Words::new(32_01);
  for i in 0..hw_count {
    let (a, b) = wide_pair(&mut words, F32, i, false);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let hw_add = x + y;
    if !hw_add.is_nan() {
      assert_eq!(
        FloatNan::add_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_add.to_bits(),
        "f32 hw add a={a:#010x} b={b:#010x}"
      );
    }
    let hw_sub = x - y;
    if !hw_sub.is_nan() {
      assert_eq!(
        FloatNan::sub_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_sub.to_bits(),
        "f32 hw sub a={a:#010x} b={b:#010x}"
      );
    }
    let hw_mid = f32::midpoint(x, y);
    if !hw_mid.is_nan() {
      assert_eq!(
        FloatNan::midpoint(&x, &y).to_bits(),
        hw_mid.to_bits(),
        "f32 hw midpoint a={a:#010x} b={b:#010x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = wide_pair(&mut words, F32, i, false);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let (ap_a, ap_b) = (ieee::Single::from_bits(a), ieee::Single::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::add_round(&x, &y, mode).to_bits()),
        ap_a.add_r(ap_b, ap_round).value.to_bits(),
        "f32 apfloat add a={a:#010x} b={b:#010x} mode={mode:?}"
      );
      assert_eq!(
        u128::from(FloatNan::sub_round(&x, &y, mode).to_bits()),
        ap_a.sub_r(ap_b, ap_round).value.to_bits(),
        "f32 apfloat sub a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
  }

  for i in 0..model_count {
    let (a, b) = wide_pair(&mut words, F32, i, false);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::add_round(&x, &y, mode).to_bits()),
        exact::sum(F32, a, b, false, 0, mode).bits,
        "f32 model add a={a:#010x} b={b:#010x} mode={mode:?}"
      );
      assert_eq!(
        u128::from(FloatNan::sub_round(&x, &y, mode).to_bits()),
        exact::sum(F32, a, b, true, 0, mode).bits,
        "f32 model sub a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::midpoint(&x, &y).to_bits()),
      exact::sum(F32, a, b, false, -1, RoundingMode::HalfEven).bits,
      "f32 model midpoint a={a:#010x} b={b:#010x}"
    );
  }
}

#[test]
fn native_f64_add_sub() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_count = match tier() {
    Tier::Full => 1usize << 19,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 512,
    Tier::Miri => 4,
  };

  let mut words = Words::new(64_01);
  for i in 0..hw_count {
    let (a, b) = wide_pair(&mut words, F64, i, false);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let hw_add = x + y;
    if !hw_add.is_nan() {
      assert_eq!(
        FloatNan::add_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_add.to_bits(),
        "f64 hw add a={a:#018x} b={b:#018x}"
      );
    }
    let hw_sub = x - y;
    if !hw_sub.is_nan() {
      assert_eq!(
        FloatNan::sub_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_sub.to_bits(),
        "f64 hw sub a={a:#018x} b={b:#018x}"
      );
    }
    let hw_mid = f64::midpoint(x, y);
    if !hw_mid.is_nan() {
      assert_eq!(
        FloatNan::midpoint(&x, &y).to_bits(),
        hw_mid.to_bits(),
        "f64 hw midpoint a={a:#018x} b={b:#018x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = wide_pair(&mut words, F64, i, false);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let (ap_a, ap_b) = (ieee::Double::from_bits(a), ieee::Double::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::add_round(&x, &y, mode).to_bits()),
        ap_a.add_r(ap_b, ap_round).value.to_bits(),
        "f64 apfloat add a={a:#018x} b={b:#018x} mode={mode:?}"
      );
      assert_eq!(
        u128::from(FloatNan::sub_round(&x, &y, mode).to_bits()),
        ap_a.sub_r(ap_b, ap_round).value.to_bits(),
        "f64 apfloat sub a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
  }

  for i in 0..model_count {
    let (a, b) = wide_pair(&mut words, F64, i, false);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::add_round(&x, &y, mode).to_bits()),
        exact::sum(F64, a, b, false, 0, mode).bits,
        "f64 model add a={a:#018x} b={b:#018x} mode={mode:?}"
      );
      assert_eq!(
        u128::from(FloatNan::sub_round(&x, &y, mode).to_bits()),
        exact::sum(F64, a, b, true, 0, mode).bits,
        "f64 model sub a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::midpoint(&x, &y).to_bits()),
      exact::sum(F64, a, b, false, -1, RoundingMode::HalfEven).bits,
      "f64 model midpoint a={a:#018x} b={b:#018x}"
    );
  }
}

#[test]
fn native_f32_mul() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_count = match tier() {
    Tier::Full => 1usize << 19,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 512,
    Tier::Miri => 4,
  };

  let mut words = Words::new(32_02);
  for i in 0..hw_count {
    let (a, b) = wide_pair(&mut words, F32, i, true);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let hw_mul = x * y;
    if !hw_mul.is_nan() {
      assert_eq!(
        FloatNan::mul_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_mul.to_bits(),
        "f32 hw mul a={a:#010x} b={b:#010x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = wide_pair(&mut words, F32, i, true);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let (ap_a, ap_b) = (ieee::Single::from_bits(a), ieee::Single::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::mul_round(&x, &y, mode).to_bits()),
        ap_a.mul_r(ap_b, ap_round).value.to_bits(),
        "f32 apfloat mul a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
  }

  for i in 0..model_count {
    let (a, b) = wide_pair(&mut words, F32, i, true);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::mul_round(&x, &y, mode).to_bits()),
        exact::product(F32, a, b, mode).bits,
        "f32 model mul a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
  }
}

#[test]
fn native_f64_mul() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_count = match tier() {
    Tier::Full => 1usize << 19,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 512,
    Tier::Miri => 4,
  };

  let mut words = Words::new(64_02);
  for i in 0..hw_count {
    let (a, b) = wide_pair(&mut words, F64, i, true);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let hw_mul = x * y;
    if !hw_mul.is_nan() {
      assert_eq!(
        FloatNan::mul_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_mul.to_bits(),
        "f64 hw mul a={a:#018x} b={b:#018x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = wide_pair(&mut words, F64, i, true);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let (ap_a, ap_b) = (ieee::Double::from_bits(a), ieee::Double::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::mul_round(&x, &y, mode).to_bits()),
        ap_a.mul_r(ap_b, ap_round).value.to_bits(),
        "f64 apfloat mul a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
  }

  for i in 0..model_count {
    let (a, b) = wide_pair(&mut words, F64, i, true);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::mul_round(&x, &y, mode).to_bits()),
        exact::product(F64, a, b, mode).bits,
        "f64 model mul a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
  }
}

/// Checks a slice of `(op, a, b, [8 mode results])` rows in default storage, one array storage,
/// and through the exact model.
#[inline(never)]
fn check_golden_rows<D, A>(model: Model, rows: &[(Op, u128, u128, [u128; 8])])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(op, a, b, expected) in rows {
    let (da, db) = (
      D::from_bits(D::Repr::from_u128(a)),
      D::from_bits(D::Repr::from_u128(b)),
    );
    let (aa, ab) = (
      A::from_bits(A::Repr::from_u128(a)),
      A::from_bits(A::Repr::from_u128(b)),
    );
    for (mode, exp) in MODES.into_iter().zip(expected) {
      let (got_d, got_a, got_m) = match op {
        Op::Add => (
          da.add_round(&db, mode).to_bits().to_u128(),
          aa.add_round(&ab, mode).to_bits().to_u128(),
          exact::sum(model, a, b, false, 0, mode).bits,
        ),
        Op::Sub => (
          da.sub_round(&db, mode).to_bits().to_u128(),
          aa.sub_round(&ab, mode).to_bits().to_u128(),
          exact::sum(model, a, b, true, 0, mode).bits,
        ),
        Op::Mul => (
          da.mul_round(&db, mode).to_bits().to_u128(),
          aa.mul_round(&ab, mode).to_bits().to_u128(),
          exact::product(model, a, b, mode).bits,
        ),
      };
      assert_eq!(
        got_d, exp,
        "default {model:?} {op:?} a={a:#x} b={b:#x} {mode:?}"
      );
      assert_eq!(
        got_a, exp,
        "array {model:?} {op:?} a={a:#x} b={b:#x} {mode:?}"
      );
      assert_eq!(
        got_m, exp,
        "model {model:?} {op:?} a={a:#x} b={b:#x} {mode:?}"
      );
    }
  }
}

/// Checks a slice of `(a, b, expected)` midpoint rows in default storage, one array storage, and
/// through the exact model.
#[inline(never)]
fn check_midpoint_rows<D, A>(model: Model, rows: &[(u128, u128, u128)])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, b, exp) in rows {
    let (da, db) = (
      D::from_bits(D::Repr::from_u128(a)),
      D::from_bits(D::Repr::from_u128(b)),
    );
    let (aa, ab) = (
      A::from_bits(A::Repr::from_u128(a)),
      A::from_bits(A::Repr::from_u128(b)),
    );
    assert_eq!(
      da.midpoint(&db).to_bits().to_u128(),
      exp,
      "default midpoint {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      aa.midpoint(&ab).to_bits().to_u128(),
      exp,
      "array midpoint {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      exact::sum(model, a, b, false, -1, RoundingMode::HalfEven).bits,
      exp,
      "model midpoint {model:?} a={a:#x} b={b:#x}"
    );
  }
}

#[test]
fn special_operands_zeros_midpoint_and_golden() {
  // Special operands (infinities, NaNs, unsupported x87 encodings, pseudo-denormals), all modes.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (Op::Add, 0x7c00, 0xfc00, [0x7e00; 8]),
      (Op::Sub, 0x7c00, 0x7c00, [0x7e00; 8]),
      (Op::Sub, 0xfc00, 0x7c00, [0xfc00; 8]),
      (Op::Sub, 0x3c00, 0x7c00, [0xfc00; 8]),
      (Op::Add, 0x3c00, 0xfe01, [0xfe01; 8]),
      (Op::Sub, 0x3c00, 0xfe01, [0xfe01; 8]),
      (Op::Add, 0x7c01, 0xfe02, [0x7e01; 8]),
      (Op::Mul, 0xfe02, 0x7c01, [0xfe02; 8]),
      (Op::Mul, 0x0000, 0xfc00, [0x7e00; 8]),
      (Op::Mul, 0xbc00, 0x7c00, [0xfc00; 8]),
      (Op::Mul, 0x8000, 0x4500, [0x8000; 8]),
    ],
  );
  check_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        Op::Add,
        0x3fff_0000_0000_0000_0000,
        0xffff_c000_0000_0000_0001,
        [0x7fff_c000_0000_0000_0000; 8],
      ),
      (
        Op::Mul,
        0xffff_c000_0000_0000_0001,
        0x7fff_0000_0000_0000_0000,
        [0x7fff_c000_0000_0000_0000; 8],
      ),
      (
        Op::Sub,
        0x7fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        [0x7fff_c000_0000_0000_0001; 8],
      ),
      (
        Op::Add,
        0x0000_8000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        [0x0001_8000_0000_0000_0001; 8],
      ),
      (
        Op::Mul,
        0x8000_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        [0x8001_8000_0000_0000_0000; 8],
      ),
    ],
  );
  check_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (Op::Add, 0xff, 0x38, [0xff; 8]),
      (Op::Mul, 0x00, 0x7f, [0x7f; 8]),
      (Op::Sub, 0x38, 0x7f, [0x7f; 8]),
    ],
  );

  // Signed zeros, exact cancellations and subnormal underflow products in `f16`.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (Op::Add, 0x0000, 0x0000, [0x0000; 8]),
      (Op::Add, 0x8000, 0x8000, [0x8000; 8]),
      (
        Op::Add,
        0x0000,
        0x8000,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        Op::Sub,
        0x0000,
        0x0000,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (Op::Sub, 0x8000, 0x0000, [0x8000; 8]),
      (Op::Sub, 0x0000, 0x8000, [0x0000; 8]),
      (
        Op::Sub,
        0x3c00,
        0x3c00,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        Op::Add,
        0xc200,
        0x4200,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        Op::Mul,
        0x0001,
        0x0001,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        Op::Mul,
        0x8001,
        0x0001,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
    ],
  );

  // Midpoint special operands and edge cases across formats.
  check_midpoint_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x7c00, 0xfc00, 0x7e00),
      (0x7c00, 0x3c00, 0x7c00),
      (0x3c00, 0x3c01, 0x3c00),
      (0x3c01, 0x3c02, 0x3c02),
      (0x7bff, 0x7bff, 0x7bff),
      (0x7bff, 0xfbff, 0x0000),
      (0x0001, 0x0000, 0x0000),
      (0x0003, 0x0000, 0x0002),
      (0x4200, 0x4400, 0x4300),
    ],
  );
  check_midpoint_rows::<bf16, Float<U8, U7, Ieee, [u8; 2]>>(BF16, &[(0x3f80, 0x0001, 0x3f00)]);
  check_midpoint_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[(0x7e, 0x7e, 0x7e), (0x7e, 0x7c, 0x7d)],
  );
  check_midpoint_rows::<f8e5m2, Float<U5, U2, Ieee, [u8; 1]>>(F8E5M2, &[(0xbc, 0xbd, 0xbc)]);
  check_midpoint_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[(
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
      0x3fff_0000_0000_0000_0000_0000_0000_0001,
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
    )],
  );
  check_midpoint_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[(
      0x7ffe_ffff_ffff_ffff_ffff,
      0x7ffe_ffff_ffff_ffff_fffe,
      0x7ffe_ffff_ffff_ffff_fffe,
    )],
  );

  // Golden vectors for addition, subtraction and multiplication across all six formats with NaN.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (
        Op::Add,
        0x3c00,
        0x1000,
        [
          0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c01,
        ],
      ),
      (
        Op::Add,
        0x3c01,
        0x1000,
        [
          0x3c02, 0x3c01, 0x3c02, 0x3c01, 0x3c02, 0x3c01, 0x3c02, 0x3c01,
        ],
      ),
      (
        Op::Add,
        0x3c00,
        0x0001,
        [
          0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c01,
        ],
      ),
      (
        Op::Sub,
        0x3c00,
        0x0001,
        [
          0x3c00, 0x3bff, 0x3c00, 0x3bff, 0x3c00, 0x3c00, 0x3c00, 0x3bff,
        ],
      ),
      (
        Op::Sub,
        0xbc00,
        0x0800,
        [
          0xbc01, 0xbc00, 0xbc00, 0xbc01, 0xbc00, 0xbc00, 0xbc00, 0xbc01,
        ],
      ),
      (
        Op::Add,
        0x7bff,
        0x4c00,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff,
        ],
      ),
      (
        Op::Add,
        0x7bff,
        0x4bff,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
        ],
      ),
      (
        Op::Sub,
        0xfbff,
        0x4c00,
        [
          0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfbff, 0xfc00, 0xfbff,
        ],
      ),
      (Op::Sub, 0x0400, 0x0001, [0x03ff; 8]),
      (
        Op::Add,
        0x6800,
        0x3c00,
        [
          0x6801, 0x6800, 0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6801,
        ],
      ),
      (
        Op::Sub,
        0x6800,
        0x3800,
        [
          0x6800, 0x67ff, 0x6800, 0x67ff, 0x6800, 0x67ff, 0x6800, 0x67ff,
        ],
      ),
      (
        Op::Mul,
        0x3c01,
        0x3c01,
        [
          0x3c03, 0x3c02, 0x3c03, 0x3c02, 0x3c02, 0x3c02, 0x3c02, 0x3c03,
        ],
      ),
      (Op::Mul, 0x5c00, 0x5bff, [0x7bff; 8]),
      (
        Op::Mul,
        0x5c00,
        0x5c00,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
        ],
      ),
      (Op::Mul, 0xc200, 0x0001, [0x8003; 8]),
      (Op::Mul, 0x0400, 0x3802, [0x0201; 8]),
      (
        Op::Mul,
        0x0800,
        0x8c00,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8001, 0x8000, 0x8000, 0x8001,
        ],
      ),
      (
        Op::Mul,
        0x2e66,
        0x4900,
        [
          0x3c00, 0x3bff, 0x3c00, 0x3bff, 0x3c00, 0x3bff, 0x3c00, 0x3bff,
        ],
      ),
    ],
  );
  check_golden_rows::<bf16, Float<U8, U7, Ieee, [u8; 2]>>(
    BF16,
    &[
      (
        Op::Add,
        0x3f80,
        0x3b80,
        [
          0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f81,
        ],
      ),
      (
        Op::Add,
        0x3f80,
        0x0001,
        [
          0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f80, 0x3f80, 0x3f81,
        ],
      ),
      (
        Op::Sub,
        0x3f80,
        0x0001,
        [
          0x3f80, 0x3f7f, 0x3f80, 0x3f7f, 0x3f80, 0x3f80, 0x3f80, 0x3f7f,
        ],
      ),
      (
        Op::Mul,
        0x3f81,
        0x3f81,
        [
          0x3f83, 0x3f82, 0x3f83, 0x3f82, 0x3f82, 0x3f82, 0x3f82, 0x3f83,
        ],
      ),
      (
        Op::Mul,
        0x5f80,
        0x5f80,
        [
          0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f,
        ],
      ),
      (
        Op::Mul,
        0x1e80,
        0x1d80,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        Op::Mul,
        0x5f7f,
        0x5f7f,
        [
          0x7f7f, 0x7f7e, 0x7f7f, 0x7f7e, 0x7f7e, 0x7f7e, 0x7f7e, 0x7f7f,
        ],
      ),
    ],
  );
  check_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (
        Op::Add,
        0x7e,
        0x58,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e],
      ),
      (
        Op::Add,
        0x7e,
        0x59,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      ),
      (
        Op::Sub,
        0xfe,
        0x60,
        [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xfe],
      ),
      (
        Op::Mul,
        0x58,
        0x5f,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      ),
      (
        Op::Mul,
        0x39,
        0x39,
        [0x3b, 0x3a, 0x3b, 0x3a, 0x3a, 0x3a, 0x3a, 0x3b],
      ),
      (
        Op::Mul,
        0x08,
        0x18,
        [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
      ),
    ],
  );
  check_golden_rows::<f8e5m2, Float<U5, U2, Ieee, [u8; 1]>>(
    F8E5M2,
    &[
      (
        Op::Add,
        0x3c,
        0x30,
        [0x3d, 0x3c, 0x3d, 0x3c, 0x3d, 0x3c, 0x3c, 0x3d],
      ),
      (
        Op::Add,
        0x7b,
        0x6c,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b],
      ),
      (
        Op::Sub,
        0x3c,
        0x01,
        [0x3c, 0x3b, 0x3c, 0x3b, 0x3c, 0x3c, 0x3c, 0x3b],
      ),
      (
        Op::Mul,
        0x3f,
        0x3f,
        [0x43, 0x42, 0x43, 0x42, 0x42, 0x42, 0x42, 0x43],
      ),
      (
        Op::Mul,
        0x5c,
        0x5c,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7c, 0x7c, 0x7b],
      ),
    ],
  );
  check_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        Op::Add,
        0x3fff_8000_0000_0000_0000,
        0x3fbf_8000_0000_0000_0000,
        [
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
        ],
      ),
      (
        Op::Add,
        0x3fff_8000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        [
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
        ],
      ),
      (
        Op::Sub,
        0x3fff_8000_0000_0000_0000,
        0x3fbd_8000_0000_0000_0000,
        [
          0x3fff_8000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3fff_8000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        Op::Mul,
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0001,
        [
          0x3fff_8000_0000_0000_0003,
          0x3fff_8000_0000_0000_0002,
          0x3fff_8000_0000_0000_0003,
          0x3fff_8000_0000_0000_0002,
          0x3fff_8000_0000_0000_0002,
          0x3fff_8000_0000_0000_0002,
          0x3fff_8000_0000_0000_0002,
          0x3fff_8000_0000_0000_0003,
        ],
      ),
      (
        Op::Mul,
        0x7ffe_ffff_ffff_ffff_ffff,
        0x3fff_8000_0000_0000_0001,
        [
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7fff_8000_0000_0000_0000,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        Op::Mul,
        0x1fe0_8000_0000_0000_0000,
        0x9fe0_8000_0000_0000_0000,
        [
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0001,
        ],
      ),
      (
        Op::Add,
        0x7ffe_ffff_ffff_ffff_ffff,
        0x7fbe_8000_0000_0000_0000,
        [
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
        ],
      ),
    ],
  );
  check_golden_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[
      (
        Op::Add,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3f8e_0000_0000_0000_0000_0000_0000_0000,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        Op::Sub,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3f8c_0000_0000_0000_0000_0000_0000_0000,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        Op::Add,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        Op::Mul,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0003,
          0x3fff_0000_0000_0000_0000_0000_0000_0002,
          0x3fff_0000_0000_0000_0000_0000_0000_0003,
          0x3fff_0000_0000_0000_0000_0000_0000_0002,
          0x3fff_0000_0000_0000_0000_0000_0000_0002,
          0x3fff_0000_0000_0000_0000_0000_0000_0002,
          0x3fff_0000_0000_0000_0000_0000_0000_0002,
          0x3fff_0000_0000_0000_0000_0000_0000_0003,
        ],
      ),
      (
        Op::Mul,
        0x3fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x3fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        [
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x4000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        Op::Mul,
        0x3fff_8000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        [
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        Op::Mul,
        0x1fc8_8000_0000_0000_0000_0000_0000_0000,
        0x1fc7_0000_0000_0000_0000_0000_0000_0000,
        [
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        Op::Mul,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        [
          0x7fff_0000_0000_0000_0000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x7fff_0000_0000_0000_0000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x7fff_0000_0000_0000_0000_0000_0000_0000,
          0x7fff_0000_0000_0000_0000_0000_0000_0000,
          0x7fff_0000_0000_0000_0000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        Op::Sub,
        0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x7f8d_0000_0000_0000_0000_0000_0000_0000,
        [
          0xffff_0000_0000_0000_0000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0xffff_0000_0000_0000_0000_0000_0000_0000,
          0xffff_0000_0000_0000_0000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0xffff_0000_0000_0000_0000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
    ],
  );
}

#[test]
fn const_evaluation() {
  const ADD_CONST: aliases::f16 =
    aliases::f16::ONE.add_round(&aliases::f16::MIN_POSITIVE_SUBNORMAL, RoundingMode::Up);
  const SUB_CONST: aliases::f16 =
    aliases::f16::ONE.sub_round(&aliases::f16::MIN_POSITIVE_SUBNORMAL, RoundingMode::Floor);
  const MUL_INPUT: aliases::f128 =
    aliases::f128::from_bits(0x3fff_0000_0000_0000_0000_0000_0000_0001);
  const MUL_CONST: aliases::f128 = MUL_INPUT.mul_round(&MUL_INPUT, RoundingMode::Up);
  const MID_CONST: aliases::f16 = aliases::f16::MAX.midpoint(&aliases::f16::MAX);

  assert_eq!(ADD_CONST.to_bits(), 0x3c01);
  assert_eq!(SUB_CONST.to_bits(), 0x3bff);
  assert_eq!(
    MUL_CONST.to_bits(),
    0x3fff_0000_0000_0000_0000_0000_0000_0003
  );
  assert_eq!(MID_CONST.to_bits(), aliases::f16::MAX.to_bits());
}

/// Checks `+`, `-`, `*`, `+=`, `-=`, `*=` (every value/reference form) and `Sum`/`Product`
/// (owned and borrowed) against the exact model under `HalfEven`.
#[inline(never)]
fn check_operators_and_folds<E, M, C, R>(model: Model, seed: u64)
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  type F<E, M, C, R> = Float<E, M, C, R>;
  let mask = u128::MAX >> (128 - model.bits());
  let pair_count = if tier().is_miri() { 8usize } else { 64 };
  let seq_count = if tier().is_miri() { 4usize } else { 32 };
  let mut words = Words::new(seed);
  let draw = |words: &mut Words| -> u128 {
    ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask
  };

  for _ in 0..pair_count {
    let (pa, pb) = (draw(&mut words), draw(&mut words));
    let a = <F<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pa));
    let b = <F<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pb));

    let exp_add = exact::sum(model, pa, pb, false, 0, RoundingMode::HalfEven).bits;
    assert_eq!((a + b).to_bits().to_u128(), exp_add);
    assert_eq!((a + &b).to_bits().to_u128(), exp_add);
    assert_eq!((&a + b).to_bits().to_u128(), exp_add);
    assert_eq!((&a + &b).to_bits().to_u128(), exp_add);
    let mut acc = a;
    acc += b;
    assert_eq!(acc.to_bits().to_u128(), exp_add);
    let mut acc_ref = a;
    acc_ref += &b;
    assert_eq!(acc_ref.to_bits().to_u128(), exp_add);

    let exp_sub = exact::sum(model, pa, pb, true, 0, RoundingMode::HalfEven).bits;
    assert_eq!((a - b).to_bits().to_u128(), exp_sub);
    assert_eq!((a - &b).to_bits().to_u128(), exp_sub);
    assert_eq!((&a - b).to_bits().to_u128(), exp_sub);
    assert_eq!((&a - &b).to_bits().to_u128(), exp_sub);
    let mut acc = a;
    acc -= b;
    assert_eq!(acc.to_bits().to_u128(), exp_sub);
    let mut acc_ref = a;
    acc_ref -= &b;
    assert_eq!(acc_ref.to_bits().to_u128(), exp_sub);

    let exp_mul = exact::product(model, pa, pb, RoundingMode::HalfEven).bits;
    assert_eq!((a * b).to_bits().to_u128(), exp_mul);
    assert_eq!((a * &b).to_bits().to_u128(), exp_mul);
    assert_eq!((&a * b).to_bits().to_u128(), exp_mul);
    assert_eq!((&a * &b).to_bits().to_u128(), exp_mul);
    let mut acc = a;
    acc *= b;
    assert_eq!(acc.to_bits().to_u128(), exp_mul);
    let mut acc_ref = a;
    acc_ref *= &b;
    assert_eq!(acc_ref.to_bits().to_u128(), exp_mul);
  }

  let neg_zero_bits = F::<E, M, C, R>::NEG_ZERO.to_bits().to_u128();
  let one_bits = F::<E, M, C, R>::ONE.to_bits().to_u128();
  let empty: [F<E, M, C, R>; 0] = [];
  let sum_empty_owned: F<E, M, C, R> = empty.into_iter().sum();
  let sum_empty_ref: F<E, M, C, R> = empty.iter().sum();
  assert_eq!(sum_empty_owned.to_bits().to_u128(), neg_zero_bits);
  assert_eq!(sum_empty_ref.to_bits().to_u128(), neg_zero_bits);

  let prod_empty_owned: F<E, M, C, R> = empty.into_iter().product();
  let prod_empty_ref: F<E, M, C, R> = empty.iter().product();
  assert_eq!(prod_empty_owned.to_bits().to_u128(), one_bits);
  assert_eq!(prod_empty_ref.to_bits().to_u128(), one_bits);

  for one_val in [
    F::<E, M, C, R>::ZERO,
    F::<E, M, C, R>::NEG_ZERO,
    F::<E, M, C, R>::ONE,
    F::<E, M, C, R>::NAN,
  ] {
    let bits = one_val.to_bits().to_u128();
    let exp_s = exact::sum(model, neg_zero_bits, bits, false, 0, RoundingMode::HalfEven).bits;
    let owned_s: F<E, M, C, R> = [one_val].into_iter().sum();
    let borrowed_s: F<E, M, C, R> = [one_val].iter().sum();
    assert_eq!(owned_s.to_bits().to_u128(), exp_s);
    assert_eq!(borrowed_s.to_bits().to_u128(), exp_s);

    let exp_p = exact::product(model, one_bits, bits, RoundingMode::HalfEven).bits;
    let owned_p: F<E, M, C, R> = [one_val].into_iter().product();
    let borrowed_p: F<E, M, C, R> = [one_val].iter().product();
    assert_eq!(owned_p.to_bits().to_u128(), exp_p);
    assert_eq!(borrowed_p.to_bits().to_u128(), exp_p);
  }

  for _ in 0..seq_count {
    let raw: [u128; 8] = core::array::from_fn(|_| draw(&mut words));
    let vals = raw.map(|p| <F<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(p)));
    let exp_s = raw.into_iter().fold(neg_zero_bits, |acc, x| {
      exact::sum(model, acc, x, false, 0, RoundingMode::HalfEven).bits
    });
    let owned_s: F<E, M, C, R> = vals.into_iter().sum();
    let borrowed_s: F<E, M, C, R> = vals.iter().sum();
    assert_eq!(owned_s.to_bits().to_u128(), exp_s);
    assert_eq!(borrowed_s.to_bits().to_u128(), exp_s);

    let exp_p = raw.into_iter().fold(one_bits, |acc, x| {
      exact::product(model, acc, x, RoundingMode::HalfEven).bits
    });
    let owned_p: F<E, M, C, R> = vals.into_iter().product();
    let borrowed_p: F<E, M, C, R> = vals.iter().product();
    assert_eq!(owned_p.to_bits().to_u128(), exp_p);
    assert_eq!(borrowed_p.to_bits().to_u128(), exp_p);
  }
}

#[test]
fn operators_and_folds() {
  check_operators_and_folds::<U5, U10, Ieee, u16>(F16, 19_01);
  check_operators_and_folds::<U4, U3, NanOnly, u8>(F8E4M3, 19_02);
  check_operators_and_folds::<U15, U112, Ieee, u128>(F128, 19_03);
  check_operators_and_folds::<U15, U64, X87, [u32; 3]>(F80, 19_04);

  // Order dependence of `Sum` in `f16`: `[2048, 1, 1]` vs `[1, 1, 2048]`.
  let big = aliases::f16::from_bits(0x6800);
  let one = aliases::f16::ONE;
  let seq_a = [big, one, one];
  let seq_b = [one, one, big];
  assert_eq!(seq_a.into_iter().sum::<aliases::f16>().to_bits(), 0x6800);
  assert_eq!(seq_a.iter().sum::<aliases::f16>().to_bits(), 0x6800);
  assert_eq!(seq_b.into_iter().sum::<aliases::f16>().to_bits(), 0x6801);
  assert_eq!(seq_b.iter().sum::<aliases::f16>().to_bits(), 0x6801);
}

/// Checks arithmetic parity between an arbitrary storage `R` and the default storage `D` on 64
/// pairs under `HalfEven` and `Up05`.
#[inline(never)]
fn check_storage_parity<E, M, C, R, D>(
  pairs: &[(u128, u128)],
  add_r: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  sub_r: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  mul_r: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  mid_r: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
) where
  C: NanEncoding,
  (E, M, C): FloatLayout<R> + FloatLayout<D>,
  R: StoragePattern,
  D: StoragePattern,
{
  for &(pa, pb) in pairs {
    let (ra, rb) = (
      <Float<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pa)),
      <Float<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pb)),
    );
    let (da, db) = (
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pa)),
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pb)),
    );
    for mode in [RoundingMode::HalfEven, RoundingMode::Up05] {
      assert_eq!(
        add_r(&ra, &rb, mode).to_bits().to_u128(),
        FloatNan::add_round(&da, &db, mode).to_bits().to_u128()
      );
      assert_eq!(
        sub_r(&ra, &rb, mode).to_bits().to_u128(),
        FloatNan::sub_round(&da, &db, mode).to_bits().to_u128()
      );
      assert_eq!(
        mul_r(&ra, &rb, mode).to_bits().to_u128(),
        FloatNan::mul_round(&da, &db, mode).to_bits().to_u128()
      );
    }
    assert_eq!(
      mid_r(&ra, &rb).to_bits().to_u128(),
      FloatNan::midpoint(&da, &db).to_bits().to_u128()
    );
  }
}

pub(super) fn parity_pairs(model: Model, seed: u64) -> Vec<(u128, u128)> {
  let mask = u128::MAX >> (128 - model.bits());
  let mut words = Words::new(seed);
  let mut pairs = Vec::with_capacity(64);
  for _ in 0..64 {
    let a = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    let b = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    pairs.push((a, b));
  }
  pairs
}

macro_rules! check_storage_arith {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $d:ty, $pairs:expr) => {
    #[inline(never)]
    fn $fn_name(pairs: &[(u128, u128)]) {
      type F = Float<$e, $m, $c, $r>;
      check_storage_parity::<$e, $m, $c, $r, $d>(
        pairs,
        F::add_round,
        F::sub_round,
        F::mul_round,
        F::midpoint,
      );
    }
    $fn_name($pairs);
  };
}

#[test]
fn storage_parity_f16() {
  let pairs = parity_pairs(F16, 20_01);
  check_storage_arith!(s_u16, U5, U10, Ieee, u16, u16, &pairs);
  check_storage_arith!(s_u32, U5, U10, Ieee, u32, u16, &pairs);
  check_storage_arith!(s_u128, U5, U10, Ieee, u128, u16, &pairs);
  check_storage_arith!(s_u8_2, U5, U10, Ieee, [u8; 2], u16, &pairs);
  check_storage_arith!(s_u8_3, U5, U10, Ieee, [u8; 3], u16, &pairs);
  check_storage_arith!(s_u16_1, U5, U10, Ieee, [u16; 1], u16, &pairs);
  check_storage_arith!(s_u64_1, U5, U10, Ieee, [u64; 1], u16, &pairs);
  check_storage_arith!(s_u128_1, U5, U10, Ieee, [u128; 1], u16, &pairs);
}

#[test]
fn storage_parity_bf16() {
  let pairs = parity_pairs(BF16, 20_02);
  check_storage_arith!(s_u16, U8, U7, Ieee, u16, u16, &pairs);
  check_storage_arith!(s_u32, U8, U7, Ieee, u32, u16, &pairs);
  check_storage_arith!(s_u8_2, U8, U7, Ieee, [u8; 2], u16, &pairs);
  check_storage_arith!(s_u8_3, U8, U7, Ieee, [u8; 3], u16, &pairs);
  check_storage_arith!(s_u16_1, U8, U7, Ieee, [u16; 1], u16, &pairs);
  check_storage_arith!(s_u64_1, U8, U7, Ieee, [u64; 1], u16, &pairs);
  check_storage_arith!(s_u128_1, U8, U7, Ieee, [u128; 1], u16, &pairs);
}

#[test]
fn storage_parity_f8e4m3() {
  let pairs = parity_pairs(F8E4M3, 20_03);
  check_storage_arith!(s_u8, U4, U3, NanOnly, u8, u8, &pairs);
  check_storage_arith!(s_u32, U4, U3, NanOnly, u32, u8, &pairs);
  check_storage_arith!(s_u8_1, U4, U3, NanOnly, [u8; 1], u8, &pairs);
  check_storage_arith!(s_u8_2, U4, U3, NanOnly, [u8; 2], u8, &pairs);
  check_storage_arith!(s_u16_1, U4, U3, NanOnly, [u16; 1], u8, &pairs);
  check_storage_arith!(s_u64_1, U4, U3, NanOnly, [u64; 1], u8, &pairs);
  check_storage_arith!(s_u128_1, U4, U3, NanOnly, [u128; 1], u8, &pairs);
}

#[test]
fn storage_parity_f8e5m2() {
  let pairs = parity_pairs(F8E5M2, 20_04);
  check_storage_arith!(s_u8, U5, U2, Ieee, u8, u8, &pairs);
  check_storage_arith!(s_u32, U5, U2, Ieee, u32, u8, &pairs);
  check_storage_arith!(s_u8_1, U5, U2, Ieee, [u8; 1], u8, &pairs);
  check_storage_arith!(s_u8_2, U5, U2, Ieee, [u8; 2], u8, &pairs);
  check_storage_arith!(s_u16_1, U5, U2, Ieee, [u16; 1], u8, &pairs);
  check_storage_arith!(s_u64_1, U5, U2, Ieee, [u64; 1], u8, &pairs);
  check_storage_arith!(s_u128_1, U5, U2, Ieee, [u128; 1], u8, &pairs);
}

#[test]
fn storage_parity_f80() {
  let pairs = parity_pairs(F80, 20_05);
  check_storage_arith!(s_u128, U15, U64, X87, u128, u128, &pairs);
  check_storage_arith!(s_u8_10, U15, U64, X87, [u8; 10], u128, &pairs);
  check_storage_arith!(s_u16_5, U15, U64, X87, [u16; 5], u128, &pairs);
  check_storage_arith!(s_u32_3, U15, U64, X87, [u32; 3], u128, &pairs);
  check_storage_arith!(s_u64_2, U15, U64, X87, [u64; 2], u128, &pairs);
  check_storage_arith!(s_u128_1, U15, U64, X87, [u128; 1], u128, &pairs);
  check_storage_arith!(s_u64_3, U15, U64, X87, [u64; 3], u128, &pairs);
}

#[test]
fn storage_parity_f128() {
  let pairs = parity_pairs(F128, 20_06);
  check_storage_arith!(s_u128, U15, U112, Ieee, u128, u128, &pairs);
  check_storage_arith!(s_u8_16, U15, U112, Ieee, [u8; 16], u128, &pairs);
  check_storage_arith!(s_u16_8, U15, U112, Ieee, [u16; 8], u128, &pairs);
  check_storage_arith!(s_u32_4, U15, U112, Ieee, [u32; 4], u128, &pairs);
  check_storage_arith!(s_u64_2, U15, U112, Ieee, [u64; 2], u128, &pairs);
  check_storage_arith!(s_u128_1, U15, U112, Ieee, [u128; 1], u128, &pairs);
  check_storage_arith!(s_u64_3, U15, U112, Ieee, [u64; 3], u128, &pairs);
}

struct InherentNanOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  add_round: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  sub_round: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  mul_round: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  midpoint: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
}

macro_rules! inherent_nan_ops {
  ($ty:ty) => {
    InherentNanOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      add_round: <$ty>::add_round,
      sub_round: <$ty>::sub_round,
      mul_round: <$ty>::mul_round,
      midpoint: <$ty>::midpoint,
    }
  };
}

#[inline(never)]
fn check_nan_trait_vs_inherent<E, M, C, R>(ops: &InherentNanOps<E, M, C, R>, pairs: &[(u128, u128)])
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn run<T: FloatNan<Repr = R>, E, M, C, R>(
    ops: &InherentNanOps<E, M, C, R>,
    pairs: &[(u128, u128)],
  ) where
    (E, M, C): FloatLayout<R>,
    R: StoragePattern,
  {
    for &(pa, pb) in pairs {
      let (ra, rb) = (R::from_u128(pa), R::from_u128(pb));
      let (ia, ib) = ((ops.from_bits)(ra), (ops.from_bits)(rb));
      let (ta, tb) = (T::from_bits(ra), T::from_bits(rb));
      for mode in [
        RoundingMode::HalfEven,
        RoundingMode::Floor,
        RoundingMode::Up05,
      ] {
        assert_eq!(
          ta.add_round(&tb, mode).to_bits(),
          (ops.to_bits)(&(ops.add_round)(&ia, &ib, mode))
        );
        assert_eq!(
          ta.sub_round(&tb, mode).to_bits(),
          (ops.to_bits)(&(ops.sub_round)(&ia, &ib, mode))
        );
        assert_eq!(
          ta.mul_round(&tb, mode).to_bits(),
          (ops.to_bits)(&(ops.mul_round)(&ia, &ib, mode))
        );
      }
      assert_eq!(
        ta.midpoint(&tb).to_bits(),
        (ops.to_bits)(&(ops.midpoint)(&ia, &ib))
      );
    }
  }

  run::<Float<E, M, C, R>, E, M, C, R>(ops, pairs);
}

#[test]
fn float_nan_trait_matches_inherent() {
  let p16 = parity_pairs(F16, 21_01);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(aliases::f16), &p16);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U5, U10, Ieee, [u8; 2]>), &p16);

  let pbf = parity_pairs(BF16, 21_02);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(bf16), &pbf);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U8, U7, Ieee, [u8; 2]>), &pbf);

  let pe4 = parity_pairs(F8E4M3, 21_03);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(f8e4m3), &pe4);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U4, U3, NanOnly, [u8; 1]>), &pe4);

  let pe5 = parity_pairs(F8E5M2, 21_04);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(f8e5m2), &pe5);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U5, U2, Ieee, [u8; 1]>), &pe5);

  let p80 = parity_pairs(F80, 21_05);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(f80), &p80);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U15, U64, X87, [u8; 10]>), &p80);

  let p128 = parity_pairs(F128, 21_06);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(aliases::f128), &p128);
  check_nan_trait_vs_inherent(&inherent_nan_ops!(Float<U15, U112, Ieee, [u64; 2]>), &p128);
}

#[test]
fn generic_float_nan_horner() {
  fn horner<T: FloatNan>(coefficients: &[T], x: T) -> T {
    coefficients.iter().fold(T::ZERO, |sum, &c| sum * x + c)
  }

  // `2x^2 + 3x + 1` at `x = 1.5`: `(2 * 1.5 + 3) * 1.5 + 1 = 10`.
  let f16_coeffs = [
    aliases::f16::from_bits(0x4000),
    aliases::f16::from_bits(0x4200),
    aliases::f16::ONE,
  ];
  let f16_x = aliases::f16::from_bits(0x3e00);
  let f16_expected = f16_coeffs.iter().fold(0u128, |sum, c| {
    let prod = exact::product(
      F16,
      sum,
      u128::from(f16_x.to_bits()),
      RoundingMode::HalfEven,
    )
    .bits;
    exact::sum(
      F16,
      prod,
      u128::from(c.to_bits()),
      false,
      0,
      RoundingMode::HalfEven,
    )
    .bits
  });
  assert_eq!(
    u128::from(horner(&f16_coeffs, f16_x).to_bits()),
    f16_expected
  );
  assert_eq!(horner(&f16_coeffs, f16_x).to_bits(), 0x4900);

  let f80_coeffs = [
    f80::from_f64(2.5),
    f80::from_f64(-1.25),
    f80::from_f64(0.1),
    f80::ONE,
  ];
  let f80_x = f80::from_f64(1.75);
  let f80_expected = f80_coeffs.iter().fold(0u128, |sum, c| {
    let prod = exact::product(F80, sum, f80_x.to_bits(), RoundingMode::HalfEven).bits;
    exact::sum(F80, prod, c.to_bits(), false, 0, RoundingMode::HalfEven).bits
  });
  assert_eq!(horner(&f80_coeffs, f80_x).to_bits(), f80_expected);

  let f32_coeffs = [2.5_f32, -1.25, 0.1, 1.0];
  let f32_x = 1.75_f32;
  let f32_loop = f32_coeffs.iter().fold(0.0_f32, |sum, &c| sum * f32_x + c);
  assert_eq!(horner(&f32_coeffs, f32_x).to_bits(), f32_loop.to_bits());
}
