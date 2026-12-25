//! Tests for fused multiplication and addition (`mul_add_round`, `mul_add`, and their
//! [`FloatNan`] implementations): exhaustive 8-bit sweeps, 16-bit searches, wide and native tests
//! against `rustc_apfloat`, the hardware and the exact model, constructed lost-bit triples,
//! special-value and golden tables, `const` evaluation, storage parity and generic code.

use num_bigint::BigInt;
use rustc_apfloat::{Float as _, Round, ieee};
use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, MINI, Mini, Model, StoragePattern,
  arithmetic::{Line, searched, two_sum},
  convert::APFLOAT_MODES,
  exact,
};
use crate::{
  BinaryFloat, Float, FloatLayout, FloatNan, Ieee, NanEncoding, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, floats::Words, tier},
  float::{format::Spec, word},
};

/// The magnitudes of an 8-bit format in units of its smallest one, in order, and after `MAX` the
/// value one step above it.
struct Grid {
  /// The value of each canonical magnitude.
  value: Vec<i128>,
  /// Its bits.
  bits: Vec<u128>,
}

impl Grid {
  /// Builds the exact magnitude grid of an 8-bit format in units of `2^quantum`.
  fn new(model: Model) -> Self {
    let quantum = model.quantum();
    let mut value = Vec::new();
    let mut bits = Vec::new();
    for raw in 0u128..128 {
      let (class, _) = model.decode(raw);
      if matches!(class, Class::Zero | Class::Subnormal | Class::Normal) {
        let (sig, exp) = model.finite(raw);
        value.push((sig as i128) << (exp - quantum) as u32);
        bits.push(raw);
      }
    }
    debug_assert!(value.windows(2).all(|w| w[0] < w[1]));
    let n = value.len();
    let step = value[n - 1] - value[n - 2];
    value.push(value[n - 1] + step);
    Self { value, bits }
  }
}

/// A decoded finite 8-bit encoding for the exhaustive sweep.
#[derive(Clone, Copy)]
struct Finite {
  neg: bool,
  sig: u128,
  exp: i32,
  val: i128,
}

/// Checks every triple of an 8-bit format (thinned in Debug and Miri) in both `word::small` and
/// `word::wide`, and through `fused_pair` whenever all three operands are finite and nonzero.
#[inline(never)]
fn check_8bit_exhaustive<F: Spec>(model: Model) {
  let stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 4_099,
    Tier::Miri => 2_000_003,
  };
  let grid = Grid::new(model);
  let quantum = model.quantum();
  let scale = 1i128 << (-quantum) as u32;
  let sign_bit = 1u128 << (model.bits() - 1);
  let last = grid.value.len() - 1;

  let finite: [Option<Finite>; 256] = core::array::from_fn(|raw| {
    let raw = raw as u128;
    let (class, neg) = model.decode(raw);
    if matches!(
      class,
      Class::Zero | Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      let (sig, exp) = model.finite(raw);
      let mag = (sig as i128) << (exp - quantum) as u32;
      Some(Finite {
        neg,
        sig,
        exp,
        val: if neg { -mag } else { mag },
      })
    } else {
      None
    }
  });

  let mut checked = 0usize;
  for a in 0u32..256 {
    let fa_opt = finite[a as usize];
    let a128 = u128::from(a);
    for b in 0u32..256 {
      let fb_opt = finite[b as usize];
      let b128 = u128::from(b);
      let ab_base = (a as usize) * 65_536 + (b as usize) * 256;
      for c in 0u32..256 {
        if !(ab_base + c as usize).is_multiple_of(stride) {
          continue;
        }
        checked += 1;
        let c128 = u128::from(c);
        let (expected, pair_args) = match (fa_opt, fb_opt, finite[c as usize]) {
          (Some(fa), Some(fb), Some(fc)) => {
            let total = fa.val * fb.val + fc.val * scale;
            let pair = if fa.sig != 0 && fb.sig != 0 && fc.sig != 0 {
              Some((fa, fb, fc))
            } else {
              None
            };
            if total == 0 {
              (
                MODES.map(|mode| exact::fused(model, a128, b128, c128, mode).bits),
                pair,
              )
            } else {
              let negative = total < 0;
              let mag = total.abs();
              let sign = if negative { sign_bit } else { 0 };
              let index = grid.value.partition_point(|&v| v * scale <= mag) - 1;
              let exp = if index == last {
                MODES.map(|mode| exact::overflow_bits(model, negative, mode))
              } else {
                let lo = grid.value[index] * scale;
                if lo == mag {
                  [sign | grid.bits[index]; 8]
                } else {
                  let hi = grid.value[index + 1] * scale;
                  let half = (2 * mag).cmp(&(lo + hi));
                  let odd = (index & 1) == 1;
                  MODES.map(|mode| {
                    let away = exact::steps_away(mode, negative, half, odd);
                    if index + usize::from(away) == last {
                      exact::overflow_bits(model, negative, mode)
                    } else {
                      sign | grid.bits[index + usize::from(away)]
                    }
                  })
                }
              };
              (exp, pair)
            }
          }
          _ => (
            MODES.map(|mode| exact::fused(model, a128, b128, c128, mode).bits),
            None,
          ),
        };

        for (mode, exp) in MODES.into_iter().zip(expected) {
          assert_eq!(
            u128::from(word::small::mul_add::<F>(a, b, c, mode)),
            exp,
            "small mul_add {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
          );
          assert_eq!(
            word::wide::mul_add::<F>(a128, b128, c128, mode),
            exp,
            "wide mul_add {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
          );
          if let Some((fa, fb, fc)) = pair_args {
            assert_eq!(
              u128::from(
                word::small::fused_pair::<F>(
                  (fa.neg, fa.sig as u32, fa.exp),
                  (fb.neg, fb.sig as u32, fb.exp),
                  (fc.neg, fc.sig as u32, fc.exp),
                  mode,
                )
                .bits
              ),
              exp,
              "small fused_pair {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
            );
            assert_eq!(
              word::wide::fused_pair::<F>(
                (fa.neg, fa.sig, fa.exp),
                (fb.neg, fb.sig, fb.exp),
                (fc.neg, fc.sig, fc.exp),
                mode,
              )
              .bits,
              exp,
              "wide fused_pair {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
            );
          }
        }
      }
    }
  }
  if tier().is_full() {
    assert_eq!(checked, 16_777_216, "triple count {model:?}");
  } else {
    assert!(checked > 0);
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

/// Checks random triples of a 16-bit IEEE format across all eight modes using `two_sum` and
/// `searched` for finite nonzero results and the exact model otherwise, plus `fused_pair` in
/// `word::small`.
#[inline(never)]
fn check_16bit_fused<F: Spec>(model: Model, seed: u64, op: fn(u16, u16, u16, RoundingMode) -> u16) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let count = match tier() {
    Tier::Full => 1usize << 24,
    Tier::Debug => 1 << 11,
    Tier::Miri => 8,
  };
  let pair_count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1 << 9,
    Tier::Miri => 2,
  };
  let exp_mask = ((1u16 << model.exp_bits) - 1) << model.sig_bits;
  let max_finite_exp = (1i32 << model.exp_bits) - 2;
  let span = 2 * model.precision() as i32 + 2;
  let mut words = Words::new(seed);

  for i in 0..count {
    let w = words.next();
    let a = w as u16;
    let b = (w >> 16) as u16;
    let mut c = (w >> 32) as u16;
    let (da, db) = (decoded[usize::from(a)], decoded[usize::from(b)]);
    if i & 7 == 0 {
      let prod = da * db;
      if prod.is_finite() && prod != 0.0 {
        let rounded = searched(model, &line, prod, 0.0, RoundingMode::HalfEven) as u16;
        c = rounded ^ 0x8000;
      }
    } else if i & 1 == 1 {
      let prod = da * db;
      if prod.is_finite() && prod != 0.0 {
        let prod_exp = (((prod.to_bits() >> 52) & 0x7ff) as i32) - 1023 + model.bias();
        let delta = ((words.next() % (2 * span as u64 + 1)) as i32) - span;
        let ec = (prod_exp + delta).clamp(0, max_finite_exp) as u16;
        c = (c & !exp_mask) | (ec << model.sig_bits);
      }
    }

    let dc = decoded[usize::from(c)];
    let finite_operands = da.is_finite() && db.is_finite() && dc.is_finite();
    let (s, t) = if finite_operands {
      two_sum(da * db, dc)
    } else {
      (0.0, 0.0)
    };
    let use_searched = finite_operands && s != 0.0 && s.is_finite();
    let pair_args = if i < pair_count && finite_operands && da != 0.0 && db != 0.0 && dc != 0.0 {
      let (sa, ea) = model.finite(u128::from(a));
      let (sb, eb) = model.finite(u128::from(b));
      let (sc, ec) = model.finite(u128::from(c));
      Some((
        ((a & 0x8000) != 0, sa as u32, ea),
        ((b & 0x8000) != 0, sb as u32, eb),
        ((c & 0x8000) != 0, sc as u32, ec),
      ))
    } else {
      None
    };

    for mode in MODES {
      let exp = if use_searched {
        searched(model, &line, s, t, mode)
      } else {
        exact::fused(model, u128::from(a), u128::from(b), u128::from(c), mode).bits
      };
      let got = u128::from(op(a, b, c, mode));
      assert_eq!(
        got, exp,
        "{model:?} mul_add a={a:#06x} b={b:#06x} c={c:#06x} mode={mode:?}"
      );
      if let Some((pa, pb, pc)) = pair_args {
        let pair_got = u128::from(word::small::fused_pair::<F>(pa, pb, pc, mode).bits);
        assert_eq!(
          pair_got, exp,
          "{model:?} fused_pair a={a:#06x} b={b:#06x} c={c:#06x} mode={mode:?}"
        );
      }
    }
  }
}

#[test]
fn f16_mul_add() {
  check_16bit_fused::<(U5, U10, Ieee)>(F16, 41_01, |a, b, c, m| {
    aliases::f16::from_bits(a)
      .mul_add_round(&aliases::f16::from_bits(b), &aliases::f16::from_bits(c), m)
      .to_bits()
  });
}

#[test]
fn bf16_mul_add() {
  check_16bit_fused::<(U8, U7, Ieee)>(BF16, 41_02, |a, b, c, m| {
    bf16::from_bits(a)
      .mul_add_round(&bf16::from_bits(b), &bf16::from_bits(c), m)
      .to_bits()
  });
}

/// Draws a random significand field with sparse patterns that produce ties.
fn draw_wide_sig(words: &mut Words, model: Model) -> u128 {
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
}

/// Draws a triple of encodings for `f32`, `f64`, `f80` or `f128` covering products near 1,
/// `emax`, `emin`, the smallest subnormal and arbitrary scales, critical exponent differences
/// between the product and `c`, and near-cancelling addends.
fn wide_triple<A: rustc_apfloat::Float>(
  words: &mut Words,
  model: Model,
  i: usize,
  fast_mul: Option<fn(u128, u128) -> u128>,
) -> (u128, u128, u128) {
  let exp_max = (1i32 << model.exp_bits) - 1;
  let p = model.precision() as i32;
  let bias = model.bias();
  let sign_bit = 1u128 << (model.bits() - 1);
  let word_bits = if model.bits() <= 32 { 32 } else { 128 };

  let exp_a = (words.next() % (exp_max as u64 + 1)) as i32;
  let exp_b = match i % 5 {
    0 => {
      let jitter = (words.next() % 7) as i32 - 3;
      (2 * bias - exp_a + jitter).clamp(0, exp_max)
    }
    1 => {
      let jitter = (words.next() % 7) as i32 - 3;
      (model.emax() + 2 * bias - exp_a + jitter).clamp(0, exp_max)
    }
    2 => {
      let jitter = (words.next() % 7) as i32 - 3;
      (model.emin() + 2 * bias - exp_a + jitter).clamp(0, exp_max)
    }
    3 => {
      let jitter = (words.next() % 7) as i32 - 3;
      (model.quantum() + 2 * bias - exp_a + jitter).clamp(0, exp_max)
    }
    _ => (words.next() % (exp_max as u64 + 1)) as i32,
  };

  let mut sa = draw_wide_sig(words, model);
  let mut sb = draw_wide_sig(words, model);
  if matches!(model.kind, Kind::X87) && !i.is_multiple_of(20) {
    let j = 1u128 << (model.sig_bits - 1);
    if exp_a != 0 {
      sa |= j;
    }
    if exp_b != 0 {
      sb |= j;
    }
  }
  let sign_a = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let sign_b = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let a = sign_a | ((exp_a as u128) << model.sig_bits) | sa;
  let b = sign_b | ((exp_b as u128) << model.sig_bits) | sb;

  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if i % 10 < 3 && !ca.is_unsupported() && !cb.is_unsupported() {
    let prod = match fast_mul {
      Some(f) => f(a, b),
      None => A::from_bits(a)
        .mul_r(A::from_bits(b), Round::NearestTiesToEven)
        .value
        .to_bits(),
    };
    let (cp, _) = model.decode(prod);
    if matches!(
      cp,
      Class::Zero | Class::Subnormal | Class::Normal | Class::PseudoDenormal
    ) {
      let neg_prod = prod ^ sign_bit;
      let sig_mask = u128::MAX >> (128 - model.sig_bits);
      let frac_bits = match model.kind {
        Kind::X87 => model.sig_bits - 1,
        _ => model.sig_bits,
      };
      let frac_mask = u128::MAX >> (128 - frac_bits);
      let c = match words.next() % 3 {
        0 => neg_prod,
        1 if (neg_prod & sig_mask) < sig_mask => neg_prod + 1,
        2 if (neg_prod & frac_mask) > 0 => neg_prod - 1,
        _ => neg_prod,
      };
      return (a, b, c);
    }
  }

  let prod_exp = if matches!(ca, Class::Subnormal | Class::Normal | Class::PseudoDenormal)
    && matches!(cb, Class::Subnormal | Class::Normal | Class::PseudoDenormal)
  {
    let (s1, e1) = model.finite(a);
    let (s2, e2) = model.finite(b);
    let t1 = e1 + (u128::BITS - 1 - s1.leading_zeros()) as i32;
    let t2 = e2 + (u128::BITS - 1 - s2.leading_zeros()) as i32;
    t1 + t2 + bias
  } else {
    exp_a + exp_b - bias
  };
  let deltas = [
    0,
    1,
    -1,
    2,
    -2,
    3,
    p - 1,
    p,
    p + 1,
    p + 2,
    -p,
    -p - 1,
    2 * p,
    2 * p + 1,
    -2 * p,
    -2 * p - 2,
    word_bits,
    -word_bits,
    2 * word_bits,
    -2 * word_bits,
    2 * word_bits - 3,
  ];
  let choice = (words.next() % (deltas.len() as u64 + 1)) as usize;
  let exp_c = if choice < deltas.len() {
    (prod_exp + deltas[choice]).clamp(0, exp_max)
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let mut sc = draw_wide_sig(words, model);
  if matches!(model.kind, Kind::X87) && !i.is_multiple_of(20) && exp_c != 0 {
    sc |= 1u128 << (model.sig_bits - 1);
  }
  let sign_c = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let c = sign_c | ((exp_c as u128) << model.sig_bits) | sc;
  (a, b, c)
}

#[inline(never)]
fn check_wide_mul_add<A: rustc_apfloat::Float>(
  model: Model,
  seed: u64,
  fast_mul: Option<fn(u128, u128) -> u128>,
  op: fn(u128, u128, u128, RoundingMode) -> u128,
) {
  let ap_count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1 << 10,
    Tier::Miri => 4,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let mut words = Words::new(seed);
  for i in 0..ap_count {
    let (a, b, c) = wide_triple::<A>(&mut words, model, i, fast_mul);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    let (cc, _) = model.decode(c);
    let unsupported = ca.is_unsupported() || cb.is_unsupported() || cc.is_unsupported();
    if !unsupported {
      let (ap_a, ap_b, ap_c) = (A::from_bits(a), A::from_bits(b), A::from_bits(c));
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          op(a, b, c, mode),
          ap_a.mul_add_r(ap_b, ap_c, ap_round).value.to_bits(),
          "apfloat mul_add {model:?} a={a:#x} b={b:#x} c={c:#x} mode={mode:?}"
        );
      }
    }
    if i < model_count || unsupported {
      for mode in MODES {
        assert_eq!(
          op(a, b, c, mode),
          exact::fused(model, a, b, c, mode).bits,
          "model mul_add {model:?} a={a:#x} b={b:#x} c={c:#x} mode={mode:?}"
        );
      }
    }
  }
}

fn fast_mul_f32(a: u128, b: u128) -> u128 {
  u128::from((f32::from_bits(a as u32) * f32::from_bits(b as u32)).to_bits())
}

fn fast_mul_f64(a: u128, b: u128) -> u128 {
  u128::from((f64::from_bits(a as u64) * f64::from_bits(b as u64)).to_bits())
}

#[test]
fn wide_f32_mul_add() {
  check_wide_mul_add::<ieee::Single>(F32, 42_32, Some(fast_mul_f32), |a, b, c, m| {
    let (x, y, z) = (
      f32::from_bits(a as u32),
      f32::from_bits(b as u32),
      f32::from_bits(c as u32),
    );
    u128::from(FloatNan::mul_add_round(&x, &y, &z, m).to_bits())
  });
}

#[test]
fn wide_f64_mul_add() {
  check_wide_mul_add::<ieee::Double>(F64, 42_64, Some(fast_mul_f64), |a, b, c, m| {
    let (x, y, z) = (
      f64::from_bits(a as u64),
      f64::from_bits(b as u64),
      f64::from_bits(c as u64),
    );
    u128::from(FloatNan::mul_add_round(&x, &y, &z, m).to_bits())
  });
}

#[test]
fn wide_f80_mul_add() {
  check_wide_mul_add::<ieee::X87DoubleExtended>(F80, 42_80, None, |a, b, c, m| {
    f80::from_bits(a)
      .mul_add_round(&f80::from_bits(b), &f80::from_bits(c), m)
      .to_bits()
  });
}

#[test]
fn wide_f128_mul_add() {
  check_wide_mul_add::<ieee::Quad>(F128, 42_128, None, |a, b, c, m| {
    aliases::f128::from_bits(a)
      .mul_add_round(
        &aliases::f128::from_bits(b),
        &aliases::f128::from_bits(c),
        m,
      )
      .to_bits()
  });
}

#[cfg(not(all(windows, target_env = "gnu")))]
#[test]
fn native_f32_mul_add_hw() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4_096,
    Tier::Miri => 64,
  };
  let mut words = Words::new(43_32);
  for i in 0..hw_count {
    let (a, b, c) = wide_triple::<ieee::Single>(&mut words, F32, i, Some(fast_mul_f32));
    let (x, y, z) = (
      f32::from_bits(a as u32),
      f32::from_bits(b as u32),
      f32::from_bits(c as u32),
    );
    let hw = f32::mul_add(x, y, z);
    if !hw.is_nan() {
      assert_eq!(
        FloatNan::mul_add(&x, &y, &z).to_bits(),
        hw.to_bits(),
        "f32 hw mul_add a={a:#010x} b={b:#010x} c={c:#010x}"
      );
    }
  }
}

#[cfg(not(all(windows, target_env = "gnu")))]
#[test]
fn native_f64_mul_add_hw() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4_096,
    Tier::Miri => 64,
  };
  let mut words = Words::new(43_64);
  for i in 0..hw_count {
    let (a, b, c) = wide_triple::<ieee::Double>(&mut words, F64, i, Some(fast_mul_f64));
    let (x, y, z) = (
      f64::from_bits(a as u64),
      f64::from_bits(b as u64),
      f64::from_bits(c as u64),
    );
    let hw = f64::mul_add(x, y, z);
    if !hw.is_nan() {
      assert_eq!(
        FloatNan::mul_add(&x, &y, &z).to_bits(),
        hw.to_bits(),
        "f64 hw mul_add a={a:#018x} b={b:#018x} c={c:#018x}"
      );
    }
  }
}

/// The inverse of the odd `b` modulo `2^128`: each step doubles the low bits that are right,
/// from 3.
fn inverse(b: u128) -> u128 {
  let mut x = b;
  for _ in 0..6 {
    x = x.wrapping_mul(2u128.wrapping_sub(b.wrapping_mul(x)));
  }
  x
}

fn rand_u128(words: &mut Words) -> u128 {
  (u128::from(words.next()) << 64) | u128::from(words.next())
}

/// Constructs triples where `a * b` sits slightly off a representable value or midpoint and `c`
/// removes that offset except for one unit in its last place, shifted below the working window.
#[inline(never)]
fn check_lost_addend_bit(
  model: Model,
  z: u32,
  seed: u64,
  op: fn(u128, u128, u128, RoundingMode) -> u128,
) {
  let count = match tier() {
    Tier::Full => 1usize << 14,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let p = model.precision();
  let max_s = p - z - 1;
  let mask = (1u128 << p) - 1;
  let top_bit = 1u128 << (p - 1);
  let emin = model.emin();
  let emax = model.emax();
  let mut words = Words::new(seed);

  for _ in 0..count {
    let s = 1 + (words.next() % u64::from(max_s)) as u32;
    let d_low_mask = (1u128 << (s - 1)) - 1;
    let d_mag = (1u128 << (s - 1)) | (rand_u128(&mut words) & d_low_mask);
    let d_neg = (words.next() & 1) != 0;
    let h = if (words.next() & 1) != 0 { top_bit } else { 0 };
    let target = if d_neg {
      h.wrapping_sub(d_mag)
    } else {
      h.wrapping_add(d_mag)
    } & mask;

    let (a_sig, b_sig) = loop {
      let b_sig = top_bit | (rand_u128(&mut words) & mask) | 1;
      let a_sig = target.wrapping_mul(inverse(b_sig)) & mask;
      if (a_sig & top_bit) != 0 {
        break (a_sig, b_sig);
      }
    };

    let c_sig = if (words.next() & 1) == 0 {
      (d_mag << (p - s)) + 1
    } else {
      (d_mag << (p - s)) - 1
    };

    let shift_c = 2 * p as i32 - s as i32;
    let prod_lo = emin + shift_c;
    let prod_span = (emax - prod_lo) as u64 + 1;
    let e_prod = prod_lo + (words.next() % prod_span) as i32;
    let ea_lo = emin.max(e_prod - emax);
    let ea_hi = emax.min(e_prod - emin);
    let e_a = ea_lo + (words.next() % ((ea_hi - ea_lo) as u64 + 1)) as i32;
    let e_b = e_prod - e_a;

    let ea = e_a - (p as i32 - 1);
    let eb = e_b - (p as i32 - 1);
    let ec = ea + eb - (p - s) as i32;

    let prod_neg = (words.next() & 1) != 0;
    let a_neg = (words.next() & 1) != 0;
    let b_neg = a_neg ^ prod_neg;
    let c_neg = !(prod_neg ^ d_neg);

    let a = exact::encode(model, a_neg, &BigInt::from(a_sig), ea);
    let b = exact::encode(model, b_neg, &BigInt::from(b_sig), eb);
    let c = exact::encode(model, c_neg, &BigInt::from(c_sig), ec);

    for mode in MODES {
      assert_eq!(
        op(a, b, c, mode),
        exact::fused(model, a, b, c, mode).bits,
        "lost addend bit {model:?} a={a:#x} b={b:#x} c={c:#x} mode={mode:?}"
      );
    }
  }
}

#[test]
fn lost_addend_bit_f16() {
  check_lost_addend_bit(F16, 8, 44_16, |a, b, c, m| {
    u128::from(
      aliases::f16::from_bits(a as u16)
        .mul_add_round(
          &aliases::f16::from_bits(b as u16),
          &aliases::f16::from_bits(c as u16),
          m,
        )
        .to_bits(),
    )
  });
}

#[test]
fn lost_addend_bit_f32() {
  check_lost_addend_bit(F32, 14, 44_32, |a, b, c, m| {
    let (x, y, z) = (
      f32::from_bits(a as u32),
      f32::from_bits(b as u32),
      f32::from_bits(c as u32),
    );
    u128::from(FloatNan::mul_add_round(&x, &y, &z, m).to_bits())
  });
}

#[test]
fn lost_addend_bit_f64() {
  check_lost_addend_bit(F64, 20, 44_64, |a, b, c, m| {
    let (x, y, z) = (
      f64::from_bits(a as u64),
      f64::from_bits(b as u64),
      f64::from_bits(c as u64),
    );
    u128::from(FloatNan::mul_add_round(&x, &y, &z, m).to_bits())
  });
}

#[test]
fn lost_addend_bit_f128() {
  check_lost_addend_bit(F128, 28, 44_128, |a, b, c, m| {
    aliases::f128::from_bits(a)
      .mul_add_round(
        &aliases::f128::from_bits(b),
        &aliases::f128::from_bits(c),
        m,
      )
      .to_bits()
  });
}

/// Checks a slice of `(a, b, c, [8 mode results])` rows in default storage, one array storage,
/// and through the exact model.
#[inline(never)]
fn check_golden_rows<D, A>(model: Model, rows: &[(u128, u128, u128, [u128; 8])])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, b, c, expected) in rows {
    let (da, db, dc) = (
      D::from_bits(D::Repr::from_u128(a)),
      D::from_bits(D::Repr::from_u128(b)),
      D::from_bits(D::Repr::from_u128(c)),
    );
    let (aa, ab, ac) = (
      A::from_bits(A::Repr::from_u128(a)),
      A::from_bits(A::Repr::from_u128(b)),
      A::from_bits(A::Repr::from_u128(c)),
    );
    assert_eq!(
      da.mul_add(&db, &dc).to_bits().to_u128(),
      expected[6],
      "default mul_add {model:?} a={a:#x} b={b:#x} c={c:#x}"
    );
    assert_eq!(
      aa.mul_add(&ab, &ac).to_bits().to_u128(),
      expected[6],
      "array mul_add {model:?} a={a:#x} b={b:#x} c={c:#x}"
    );
    for (mode, exp) in MODES.into_iter().zip(expected) {
      assert_eq!(
        da.mul_add_round(&db, &dc, mode).to_bits().to_u128(),
        exp,
        "default {model:?} a={a:#x} b={b:#x} c={c:#x} {mode:?}"
      );
      assert_eq!(
        aa.mul_add_round(&ab, &ac, mode).to_bits().to_u128(),
        exp,
        "array {model:?} a={a:#x} b={b:#x} c={c:#x} {mode:?}"
      );
      assert_eq!(
        exact::fused(model, a, b, c, mode).bits,
        exp,
        "model {model:?} a={a:#x} b={b:#x} c={c:#x} {mode:?}"
      );
    }
  }
}

/// Checks a slice of `(a, b, c, [8 mode results])` rows for `f32` or `f64` through [`FloatNan`]
/// and through the exact model.
#[inline(never)]
fn check_native_golden_rows<T>(model: Model, rows: &[(u128, u128, u128, [u128; 8])])
where
  T: FloatNan,
  T::Repr: StoragePattern,
{
  for &(a, b, c, expected) in rows {
    let (x, y, z) = (
      T::from_bits(T::Repr::from_u128(a)),
      T::from_bits(T::Repr::from_u128(b)),
      T::from_bits(T::Repr::from_u128(c)),
    );
    assert_eq!(
      FloatNan::mul_add(&x, &y, &z).to_bits().to_u128(),
      expected[6],
      "native mul_add {model:?} a={a:#x} b={b:#x} c={c:#x}"
    );
    for (mode, exp) in MODES.into_iter().zip(expected) {
      assert_eq!(
        FloatNan::mul_add_round(&x, &y, &z, mode)
          .to_bits()
          .to_u128(),
        exp,
        "native {model:?} a={a:#x} b={b:#x} c={c:#x} {mode:?}"
      );
      assert_eq!(
        exact::fused(model, a, b, c, mode).bits,
        exp,
        "model {model:?} a={a:#x} b={b:#x} c={c:#x} {mode:?}"
      );
    }
  }
}

#[test]
fn special_operands_zeros_and_golden() {
  // Special operands across all eight modes.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x0000, 0x7c00, 0x3c00, [0x7e00; 8]),
      (0x0000, 0x7c00, 0xfe01, [0x7e00; 8]),
      (0xfc00, 0x8000, 0x7c01, [0x7e00; 8]),
      (0x7c00, 0x3c00, 0xfc00, [0x7e00; 8]),
      (0x7c00, 0xbc00, 0xfc00, [0xfc00; 8]),
      (0x7c00, 0xc000, 0x3c00, [0xfc00; 8]),
      (0x7bff, 0x7bff, 0xfc00, [0xfc00; 8]),
      (0x3c00, 0x3c00, 0x7c00, [0x7c00; 8]),
      (0x7c01, 0x3c00, 0xfe02, [0x7e01; 8]),
      (0x3c00, 0xfe01, 0x7c02, [0xfe01; 8]),
      (0x3c00, 0x3c00, 0x7c02, [0x7e02; 8]),
      (0x7e01, 0x0000, 0x7c00, [0x7e01; 8]),
    ],
  );
  check_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[(0x7f, 0x38, 0xff, [0x7f; 8])],
  );
  check_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        0x7fff_c000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000,
        [0x7fff_c000_0000_0000_0000; 8],
      ),
      (
        0x3fff_0000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        0xffff_c000_0000_0000_0001,
        [0x7fff_c000_0000_0000_0000; 8],
      ),
      (
        0x0000_0000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        0x0000_8000_0000_0000_0001,
        [0x0001_8000_0000_0000_0001; 8],
      ),
    ],
  );

  // Signed zeros, exact cancellations and underflows to zero in `f16`.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x0000, 0x3c00, 0x0000, [0x0000; 8]),
      (0x8000, 0x3c00, 0x8000, [0x8000; 8]),
      (
        0x8000,
        0x3c00,
        0x0000,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        0x3c00,
        0x3c00,
        0xbc00,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        0xbc00,
        0x3c00,
        0x3c00,
        [
          0x0000, 0x0000, 0x0000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000,
        ],
      ),
      (
        0x0001,
        0x0001,
        0x8000,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0x8001,
        0x0001,
        0x0000,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
      (
        0x8001,
        0x0001,
        0x8000,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
    ],
  );

  // Golden rows for `f16`.
  check_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x3c01, 0x3bfe, 0xbc00, [0x8010; 8]),
      (0x2e66, 0x4900, 0xbc00, [0x8c00; 8]),
      (0x5c00, 0x5c00, 0xfbff, [0x5000; 8]),
      (
        0x3c01,
        0x3e00,
        0x0000,
        [
          0x3e02, 0x3e01, 0x3e02, 0x3e01, 0x3e02, 0x3e01, 0x3e02, 0x3e01,
        ],
      ),
      (
        0x3c01,
        0x3e00,
        0x0001,
        [
          0x3e02, 0x3e01, 0x3e02, 0x3e01, 0x3e02, 0x3e02, 0x3e02, 0x3e01,
        ],
      ),
      (
        0x3c01,
        0x3e00,
        0x8001,
        [
          0x3e02, 0x3e01, 0x3e02, 0x3e01, 0x3e01, 0x3e01, 0x3e01, 0x3e01,
        ],
      ),
      (
        0x0001,
        0x0001,
        0x6800,
        [
          0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6800, 0x6800, 0x6801,
        ],
      ),
      (
        0x0001,
        0x8001,
        0x6800,
        [
          0x6800, 0x67ff, 0x6800, 0x67ff, 0x6800, 0x6800, 0x6800, 0x67ff,
        ],
      ),
      (
        0x5c00,
        0x5bff,
        0x0001,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
        ],
      ),
      (
        0x5c00,
        0x5bff,
        0x4c00,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff,
        ],
      ),
      (
        0x5c00,
        0x5bff,
        0x4bff,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
        ],
      ),
      (
        0x0400,
        0x1000,
        0x0001,
        [
          0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001,
        ],
      ),
      (
        0x8400,
        0x1000,
        0x0001,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0x0400,
        0x3bff,
        0x8001,
        [
          0x03ff, 0x03fe, 0x03ff, 0x03fe, 0x03ff, 0x03fe, 0x03fe, 0x03ff,
        ],
      ),
      (0xc200, 0x3c01, 0x4200, [0x9a00; 8]),
      // The last bit of the product decides.
      (
        0x130f,
        0xbfef,
        0xb99e,
        [
          0xb9a2, 0xb9a1, 0xb9a1, 0xb9a2, 0xb9a2, 0xb9a2, 0xb9a2, 0xb9a1,
        ],
      ),
      (
        0x2bef,
        0x9f0f,
        0x3367,
        [
          0x3364, 0x3363, 0x3364, 0x3363, 0x3363, 0x3363, 0x3363, 0x3363,
        ],
      ),
      // The last bit of the addend decides.
      (
        0xed41,
        0x5c43,
        0x41ff,
        [
          0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfc00, 0xfc00, 0xfbff,
        ],
      ),
      (
        0xbc3d,
        0x7b15,
        0x27fe,
        [
          0xfb82, 0xfb81, 0xfb81, 0xfb82, 0xfb81, 0xfb81, 0xfb81, 0xfb81,
        ],
      ),
    ],
  );

  // Golden rows for `bf16`.
  check_golden_rows::<bf16, Float<U8, U7, Ieee, [u8; 2]>>(
    BF16,
    &[
      (0x3f81, 0x3f7e, 0xbf80, [0xb880; 8]),
      (
        0x1e80,
        0x1e00,
        0x3f80,
        [
          0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f80, 0x3f80, 0x3f81,
        ],
      ),
      (
        0x3f80,
        0x3f80,
        0x8001,
        [
          0x3f80, 0x3f7f, 0x3f80, 0x3f7f, 0x3f80, 0x3f80, 0x3f80, 0x3f7f,
        ],
      ),
      (0x5f80, 0x5f80, 0xff7f, [0x7b80; 8]),
      (
        0x1e80,
        0x1d80,
        0x0001,
        [
          0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001,
        ],
      ),
      (
        0x7180,
        0x0001,
        0x7b80,
        [
          0x7b81, 0x7b80, 0x7b81, 0x7b80, 0x7b80, 0x7b80, 0x7b80, 0x7b81,
        ],
      ),
    ],
  );

  // Golden rows for `f8e4m3`.
  check_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (0x58, 0x5f, 0xe0, [0x7e; 8]),
      (
        0x58,
        0x5f,
        0xd8,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e],
      ),
      (
        0x7e,
        0x7e,
        0xfe,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      ),
      (0x39, 0x39, 0xba, [0x08; 8]),
      (
        0x08,
        0x18,
        0x01,
        [0x02, 0x01, 0x02, 0x01, 0x02, 0x01, 0x02, 0x01],
      ),
      (
        0x01,
        0x01,
        0x38,
        [0x39, 0x38, 0x39, 0x38, 0x38, 0x38, 0x38, 0x39],
      ),
    ],
  );

  // Golden rows for `f8e5m2`.
  check_golden_rows::<f8e5m2, Float<U5, U2, Ieee, [u8; 1]>>(
    F8E5M2,
    &[
      (0x3f, 0x3f, 0xc2, [0x2c; 8]),
      (0x5c, 0x5c, 0xf0, [0x7b; 8]),
      (
        0x5c,
        0x5c,
        0xec,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b],
      ),
      (
        0x01,
        0x01,
        0xbc,
        [0xbc, 0xbb, 0xbb, 0xbc, 0xbc, 0xbc, 0xbc, 0xbb],
      ),
    ],
  );

  // Golden rows for `f32`, including triples where the last bit of the product decides.
  check_native_golden_rows::<f32>(
    F32,
    &[
      (0x3f80_0001, 0x3f7f_fffe, 0xbf80_0000, [0xa880_0000; 8]),
      (
        0x5b5b_7ba7,
        0x94e5_7c17,
        0xb831_20da,
        [
          0xb831_2264,
          0xb831_2263,
          0xb831_2263,
          0xb831_2264,
          0xb831_2264,
          0xb831_2264,
          0xb831_2264,
          0xb831_2263,
        ],
      ),
      (
        0x386d_4447,
        0x52f1_2577,
        0x5322_8e01,
        [
          0x5322_8fc1,
          0x5322_8fc0,
          0x5322_8fc1,
          0x5322_8fc0,
          0x5322_8fc0,
          0x5322_8fc0,
          0x5322_8fc0,
          0x5322_8fc1,
        ],
      ),
      (
        0x26e2_6915,
        0x59ea_9e3d,
        0x48d8_81e7,
        [
          0x48d8_8387,
          0x48d8_8386,
          0x48d8_8387,
          0x48d8_8386,
          0x48d8_8386,
          0x48d8_8386,
          0x48d8_8386,
          0x48d8_8387,
        ],
      ),
      (
        0x32fb_f825,
        0x4c47_63ad,
        0xc737_c6d5,
        [
          0xc737_c54d,
          0xc737_c54c,
          0xc737_c54c,
          0xc737_c54d,
          0xc737_c54c,
          0xc737_c54c,
          0xc737_c54c,
          0xc737_c54d,
        ],
      ),
      (
        0x9e8b_2bd4,
        0xc75a_115d,
        0x8fff_fffe,
        [
          0x266d_1987,
          0x266d_1986,
          0x266d_1987,
          0x266d_1986,
          0x266d_1986,
          0x266d_1986,
          0x266d_1986,
          0x266d_1987,
        ],
      ),
      (
        0xdf1b_28f7,
        0x8f16_3919,
        0x1b61_0001,
        [
          0x2eb6_1939,
          0x2eb6_1938,
          0x2eb6_1939,
          0x2eb6_1938,
          0x2eb6_1938,
          0x2eb6_1938,
          0x2eb6_1938,
          0x2eb6_1939,
        ],
      ),
      (
        0x3b0b_eac6,
        0xcb09_9ce1,
        0x30c0_0001,
        [
          0xc696_6cc4,
          0xc696_6cc3,
          0xc696_6cc3,
          0xc696_6cc4,
          0xc696_6cc4,
          0xc696_6cc4,
          0xc696_6cc4,
          0xc696_6cc3,
        ],
      ),
      (0x7f7f_ffff, 0x4000_0000, 0xff7f_ffff, [0x7f7f_ffff; 8]),
      (
        0x0000_0001,
        0x0000_0001,
        0x3f80_0000,
        [
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0000,
          0x3f80_0000,
          0x3f80_0000,
          0x3f80_0001,
        ],
      ),
      (
        0x3f80_0000,
        0x3f80_0000,
        0x8000_0001,
        [
          0x3f80_0000,
          0x3f7f_ffff,
          0x3f80_0000,
          0x3f7f_ffff,
          0x3f80_0000,
          0x3f80_0000,
          0x3f80_0000,
          0x3f7f_ffff,
        ],
      ),
    ],
  );

  // Golden rows for `f64`, including a triple where the last bit of the product decides.
  check_native_golden_rows::<f64>(
    F64,
    &[
      (
        0x3ff0_0000_0000_0001,
        0x3fef_ffff_ffff_fffe,
        0xbff0_0000_0000_0000,
        [0xb970_0000_0000_0000; 8],
      ),
      (
        0x3f22_938b_1437_d9dd,
        0x5f5e_2b0d_3f93_4675,
        0x5fef_644d_b80c_27ff,
        [
          0x5fef_644e_4426_aab5,
          0x5fef_644e_4426_aab4,
          0x5fef_644e_4426_aab5,
          0x5fef_644e_4426_aab4,
          0x5fef_644e_4426_aab5,
          0x5fef_644e_4426_aab5,
          0x5fef_644e_4426_aab5,
          0x5fef_644e_4426_aab5,
        ],
      ),
      (
        0xd5e4_e6b9_f76d_ae51,
        0xbe52_4f1e_e882_88b9,
        0xce31_1fff_ffff_ffff,
        [
          0x5447_eaec_cce9_cf5c,
          0x5447_eaec_cce9_cf5b,
          0x5447_eaec_cce9_cf5c,
          0x5447_eaec_cce9_cf5b,
          0x5447_eaec_cce9_cf5b,
          0x5447_eaec_cce9_cf5b,
          0x5447_eaec_cce9_cf5b,
          0x5447_eaec_cce9_cf5b,
        ],
      ),
      (
        0x3556_483b_bf60_2aee,
        0xaec8_ad75_e743_71eb,
        0x1f6e_8476_7a00_0001,
        [
          0xa431_2ef5_6bad_99b0,
          0xa431_2ef5_6bad_99af,
          0xa431_2ef5_6bad_99af,
          0xa431_2ef5_6bad_99b0,
          0xa431_2ef5_6bad_99af,
          0xa431_2ef5_6bad_99af,
          0xa431_2ef5_6bad_99af,
          0xa431_2ef5_6bad_99af,
        ],
      ),
    ],
  );

  // Golden rows for `f80`.
  check_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        0x3fff_8000_0000_0000_0001,
        0x3ffe_ffff_ffff_ffff_fffe,
        0xbfff_8000_0000_0000_0000,
        [0xbf81_8000_0000_0000_0000; 8],
      ),
      (
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0001,
        0xbfff_8000_0000_0000_0002,
        [0x3f81_8000_0000_0000_0000; 8],
      ),
      (
        0x3fff_8000_0000_0000_0001,
        0x3fff_c000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        [
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0001,
        ],
      ),
      (
        0x3fff_8000_0000_0000_0001,
        0x3fff_c000_0000_0000_0000,
        0x8000_0000_0000_0000_0001,
        [
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0002,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0001,
          0x3fff_c000_0000_0000_0001,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff,
        0x4000_8000_0000_0000_0000,
        0xfffe_ffff_ffff_ffff_ffff,
        [0x7ffe_ffff_ffff_ffff_ffff; 8],
      ),
      (
        0x0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000,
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
        0x1fe0_8000_0000_0000_0000,
        0x1fe0_8000_0000_0000_0000,
        0x0000_0000_0000_0000_0001,
        [
          0x0000_0000_0000_0000_0002,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0002,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0002,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0002,
          0x0000_0000_0000_0000_0001,
        ],
      ),
      (
        0x3fff_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        0x8000_0000_0000_0000_0001,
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
    ],
  );

  // Golden rows for `f128`.
  check_golden_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
        0xbfff_0000_0000_0000_0000_0000_0000_0000,
        [0xbf1f_0000_0000_0000_0000_0000_0000_0000; 8],
      ),
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0xbfff_0000_0000_0000_0000_0000_0000_0002,
        [0x3f1f_0000_0000_0000_0000_0000_0000_0000; 8],
      ),
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000_0000_0000_0000,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_8000_0000_0000_0000_0000_0000_0000,
        0x8000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0002,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        0xf70e_7a94_b3b9_e4d5_3e6d_b546_ced0_7c05,
        0xa6c4_b0b2_ff20_55ce_9fa4_b048_e7be_0cf9,
        0xdd36_8b4f_5273_afa9_db9b_9fff_ffff_ffff,
        [
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c24,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c24,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
          0x5dd4_3ff1_d1fc_4cf5_439b_6716_9992_8c25,
        ],
      ),
      (
        0x1d17_1b43_566d_cd65_78e0_3b5e_9596_749d,
        0x372e_585d_caff_8093_6c16_0979_c933_874b,
        0x1393_4552_a930_5808_0000_0000_0000_0001,
        [
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedd,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedc,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedd,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedc,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedc,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedc,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedc,
          0x1446_7d0a_4437_ca6e_7e36_352c_8ddb_dedd,
        ],
      ),
      (
        0x9889_189c_4ff2_0dc2_381d_1677_aa5b_58f0,
        0xb9c7_0eb4_7e43_45b8_bdfd_85f2_ff10_df9f,
        0x91bb_f157_e365_f940_0d53_4400_0000_0001,
        [
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9604,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9603,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9604,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9603,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9604,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9604,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9604,
          0x1251_28ba_b4a0_2d63_3504_539c_8676_9603,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x4000_0000_0000_0000_0000_0000_0000_0000,
        0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        [0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff; 8],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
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
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x8000_0000_0000_0000_0000_0000_0000_0001,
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
    ],
  );
}

#[test]
fn const_evaluation() {
  const MUL_ADD_CONST: aliases::f16 = aliases::f16::from_bits(0x3c01)
    .mul_add(&aliases::f16::from_bits(0x3bfe), &aliases::f16::NEG_ONE);
  const MUL_ADD_ROUND_CONST: aliases::f128 = aliases::f128::ONE.mul_add_round(
    &aliases::f128::ONE,
    &aliases::f128::from_bits(1),
    RoundingMode::Up,
  );

  assert_eq!(MUL_ADD_CONST.to_bits(), 0x8010);
  assert_eq!(
    MUL_ADD_ROUND_CONST.to_bits(),
    0x3fff_0000_0000_0000_0000_0000_0000_0001
  );
}

struct InherentFusedOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  mul_add_round: fn(
    &Float<E, M, C, R>,
    &Float<E, M, C, R>,
    &Float<E, M, C, R>,
    RoundingMode,
  ) -> Float<E, M, C, R>,
  mul_add: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
}

macro_rules! inherent_fused_ops {
  ($ty:ty) => {
    InherentFusedOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      mul_add_round: <$ty>::mul_add_round,
      mul_add: <$ty>::mul_add,
    }
  };
}

fn parity_triples(model: Model, seed: u64) -> Vec<(u128, u128, u128)> {
  let mask = u128::MAX >> (128 - model.bits());
  let mut words = Words::new(seed);
  let mut triples = Vec::with_capacity(64);
  for _ in 0..64 {
    let a = rand_u128(&mut words) & mask;
    let b = rand_u128(&mut words) & mask;
    let c = rand_u128(&mut words) & mask;
    triples.push((a, b, c));
  }
  triples
}

/// Checks parity between an arbitrary storage `R` and the default storage `D` on 64 triples under
/// `HalfEven` and `Up05`.
#[inline(never)]
fn check_storage_parity<E, M, C, R, D>(
  triples: &[(u128, u128, u128)],
  ops: &InherentFusedOps<E, M, C, R>,
) where
  C: NanEncoding,
  (E, M, C): FloatLayout<R> + FloatLayout<D>,
  R: StoragePattern,
  D: StoragePattern,
{
  for &(pa, pb, pc) in triples {
    let (ra, rb, rc) = (
      (ops.from_bits)(R::from_u128(pa)),
      (ops.from_bits)(R::from_u128(pb)),
      (ops.from_bits)(R::from_u128(pc)),
    );
    let (da, db, dc) = (
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pa)),
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pb)),
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pc)),
    );
    for mode in [RoundingMode::HalfEven, RoundingMode::Up05] {
      assert_eq!(
        (ops.to_bits)(&(ops.mul_add_round)(&ra, &rb, &rc, mode)).to_u128(),
        FloatNan::mul_add_round(&da, &db, &dc, mode)
          .to_bits()
          .to_u128()
      );
    }
    assert_eq!(
      (ops.to_bits)(&(ops.mul_add)(&ra, &rb, &rc)).to_u128(),
      FloatNan::mul_add(&da, &db, &dc).to_bits().to_u128()
    );
  }
}

macro_rules! check_storage_fused {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $d:ty, $triples:expr) => {
    #[inline(never)]
    fn $fn_name(triples: &[(u128, u128, u128)]) {
      let ops = inherent_fused_ops!(Float<$e, $m, $c, $r>);
      check_storage_parity::<$e, $m, $c, $r, $d>(triples, &ops);
    }
    $fn_name($triples);
  };
}

#[test]
fn storage_parity_f16() {
  let triples = parity_triples(F16, 45_01);
  check_storage_fused!(s_u16, U5, U10, Ieee, u16, u16, &triples);
  check_storage_fused!(s_u32, U5, U10, Ieee, u32, u16, &triples);
  check_storage_fused!(s_u128, U5, U10, Ieee, u128, u16, &triples);
  check_storage_fused!(s_u8_2, U5, U10, Ieee, [u8; 2], u16, &triples);
  check_storage_fused!(s_u8_3, U5, U10, Ieee, [u8; 3], u16, &triples);
  check_storage_fused!(s_u16_1, U5, U10, Ieee, [u16; 1], u16, &triples);
  check_storage_fused!(s_u64_1, U5, U10, Ieee, [u64; 1], u16, &triples);
  check_storage_fused!(s_u128_1, U5, U10, Ieee, [u128; 1], u16, &triples);
}

#[test]
fn storage_parity_bf16() {
  let triples = parity_triples(BF16, 45_02);
  check_storage_fused!(s_u16, U8, U7, Ieee, u16, u16, &triples);
  check_storage_fused!(s_u32, U8, U7, Ieee, u32, u16, &triples);
  check_storage_fused!(s_u8_2, U8, U7, Ieee, [u8; 2], u16, &triples);
  check_storage_fused!(s_u8_3, U8, U7, Ieee, [u8; 3], u16, &triples);
  check_storage_fused!(s_u16_1, U8, U7, Ieee, [u16; 1], u16, &triples);
  check_storage_fused!(s_u64_1, U8, U7, Ieee, [u64; 1], u16, &triples);
  check_storage_fused!(s_u128_1, U8, U7, Ieee, [u128; 1], u16, &triples);
}

#[test]
fn storage_parity_f8e4m3() {
  let triples = parity_triples(F8E4M3, 45_03);
  check_storage_fused!(s_u8, U4, U3, NanOnly, u8, u8, &triples);
  check_storage_fused!(s_u32, U4, U3, NanOnly, u32, u8, &triples);
  check_storage_fused!(s_u8_1, U4, U3, NanOnly, [u8; 1], u8, &triples);
  check_storage_fused!(s_u8_2, U4, U3, NanOnly, [u8; 2], u8, &triples);
  check_storage_fused!(s_u16_1, U4, U3, NanOnly, [u16; 1], u8, &triples);
  check_storage_fused!(s_u64_1, U4, U3, NanOnly, [u64; 1], u8, &triples);
  check_storage_fused!(s_u128_1, U4, U3, NanOnly, [u128; 1], u8, &triples);
}

#[test]
fn storage_parity_f8e5m2() {
  let triples = parity_triples(F8E5M2, 45_04);
  check_storage_fused!(s_u8, U5, U2, Ieee, u8, u8, &triples);
  check_storage_fused!(s_u32, U5, U2, Ieee, u32, u8, &triples);
  check_storage_fused!(s_u8_1, U5, U2, Ieee, [u8; 1], u8, &triples);
  check_storage_fused!(s_u8_2, U5, U2, Ieee, [u8; 2], u8, &triples);
  check_storage_fused!(s_u16_1, U5, U2, Ieee, [u16; 1], u8, &triples);
  check_storage_fused!(s_u64_1, U5, U2, Ieee, [u64; 1], u8, &triples);
  check_storage_fused!(s_u128_1, U5, U2, Ieee, [u128; 1], u8, &triples);
}

#[test]
fn storage_parity_f80() {
  let triples = parity_triples(F80, 45_05);
  check_storage_fused!(s_u128, U15, U64, X87, u128, u128, &triples);
  check_storage_fused!(s_u8_10, U15, U64, X87, [u8; 10], u128, &triples);
  check_storage_fused!(s_u16_5, U15, U64, X87, [u16; 5], u128, &triples);
  check_storage_fused!(s_u32_3, U15, U64, X87, [u32; 3], u128, &triples);
  check_storage_fused!(s_u64_2, U15, U64, X87, [u64; 2], u128, &triples);
  check_storage_fused!(s_u128_1, U15, U64, X87, [u128; 1], u128, &triples);
  check_storage_fused!(s_u64_3, U15, U64, X87, [u64; 3], u128, &triples);
}

#[test]
fn storage_parity_f128() {
  let triples = parity_triples(F128, 45_06);
  check_storage_fused!(s_u128, U15, U112, Ieee, u128, u128, &triples);
  check_storage_fused!(s_u8_16, U15, U112, Ieee, [u8; 16], u128, &triples);
  check_storage_fused!(s_u16_8, U15, U112, Ieee, [u16; 8], u128, &triples);
  check_storage_fused!(s_u32_4, U15, U112, Ieee, [u32; 4], u128, &triples);
  check_storage_fused!(s_u64_2, U15, U112, Ieee, [u64; 2], u128, &triples);
  check_storage_fused!(s_u128_1, U15, U112, Ieee, [u128; 1], u128, &triples);
  check_storage_fused!(s_u64_3, U15, U112, Ieee, [u64; 3], u128, &triples);
}

#[inline(never)]
fn check_nan_trait_vs_inherent<E, M, C, R>(
  ops: &InherentFusedOps<E, M, C, R>,
  triples: &[(u128, u128, u128)],
) where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn run<T: FloatNan<Repr = R>, E, M, C, R>(
    ops: &InherentFusedOps<E, M, C, R>,
    triples: &[(u128, u128, u128)],
  ) where
    (E, M, C): FloatLayout<R>,
    R: StoragePattern,
  {
    for &(pa, pb, pc) in triples {
      let (ra, rb, rc) = (R::from_u128(pa), R::from_u128(pb), R::from_u128(pc));
      let (ia, ib, ic) = (
        (ops.from_bits)(ra),
        (ops.from_bits)(rb),
        (ops.from_bits)(rc),
      );
      let (ta, tb, tc) = (T::from_bits(ra), T::from_bits(rb), T::from_bits(rc));
      for mode in [
        RoundingMode::HalfEven,
        RoundingMode::Floor,
        RoundingMode::Up05,
      ] {
        assert_eq!(
          ta.mul_add_round(&tb, &tc, mode).to_bits(),
          (ops.to_bits)(&(ops.mul_add_round)(&ia, &ib, &ic, mode))
        );
      }
      assert_eq!(
        ta.mul_add(&tb, &tc).to_bits(),
        (ops.to_bits)(&(ops.mul_add)(&ia, &ib, &ic))
      );
    }
  }

  run::<Float<E, M, C, R>, E, M, C, R>(ops, triples);
}

#[test]
fn float_nan_trait_matches_inherent() {
  let t16 = parity_triples(F16, 46_01);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(aliases::f16), &t16);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(Float<U5, U10, Ieee, [u8; 2]>), &t16);

  let tbf = parity_triples(BF16, 46_02);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(bf16), &tbf);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(Float<U8, U7, Ieee, [u8; 2]>), &tbf);

  let te4 = parity_triples(F8E4M3, 46_03);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(f8e4m3), &te4);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(Float<U4, U3, NanOnly, [u8; 1]>), &te4);

  let te5 = parity_triples(F8E5M2, 46_04);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(f8e5m2), &te5);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(Float<U5, U2, Ieee, [u8; 1]>), &te5);

  let t80 = parity_triples(F80, 46_05);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(f80), &t80);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(Float<U15, U64, X87, [u8; 10]>), &t80);

  let t128 = parity_triples(F128, 46_06);
  check_nan_trait_vs_inherent(&inherent_fused_ops!(aliases::f128), &t128);
  check_nan_trait_vs_inherent(
    &inherent_fused_ops!(Float<U15, U112, Ieee, [u64; 2]>),
    &t128,
  );
}

#[test]
fn generic_float_nan_horner() {
  fn horner<T: FloatNan>(coefficients: &[T], x: T) -> T {
    coefficients
      .iter()
      .fold(T::ZERO, |sum, &c| sum.mul_add(&x, &c))
  }

  // `(1 + 2^-10) * (1 - 2^-10) - 1 = -2^-20`, where unfused arithmetic loses every bit.
  let f16_cancel = [aliases::f16::from_bits(0x3c01), aliases::f16::NEG_ONE];
  assert_eq!(
    horner(&f16_cancel, aliases::f16::from_bits(0x3bfe)).to_bits(),
    0x8010
  );

  let f16_coeffs = [
    aliases::f16::from_bits(0x4000),
    aliases::f16::from_bits(0x4200),
    aliases::f16::ONE,
  ];
  let f16_x = aliases::f16::from_bits(0x3e00);
  let f16_expected = f16_coeffs.iter().fold(0u128, |sum, c| {
    exact::fused(
      F16,
      sum,
      u128::from(f16_x.to_bits()),
      u128::from(c.to_bits()),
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
    exact::fused(
      F80,
      sum,
      f80_x.to_bits(),
      c.to_bits(),
      RoundingMode::HalfEven,
    )
    .bits
  });
  assert_eq!(horner(&f80_coeffs, f80_x).to_bits(), f80_expected);

  let f32_coeffs = [2.5_f32, -1.25, 0.1, 1.0];
  let f32_x = 1.75_f32;
  let f32_model = f32_coeffs.iter().fold(0u128, |sum, c| {
    exact::fused(
      F32,
      sum,
      u128::from(f32_x.to_bits()),
      u128::from(c.to_bits()),
      RoundingMode::HalfEven,
    )
    .bits
  });
  assert_eq!(u128::from(horner(&f32_coeffs, f32_x).to_bits()), f32_model);
  #[cfg(not(all(windows, target_env = "gnu")))]
  {
    let f32_loop = f32_coeffs
      .iter()
      .fold(0.0_f32, |sum, &c| f32::mul_add(sum, f32_x, c));
    assert_eq!(horner(&f32_coeffs, f32_x).to_bits(), f32_loop.to_bits());
  }
}
