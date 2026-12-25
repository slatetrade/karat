//! Tests for the IEEE 754 exceptions ([`FloatExceptions`]) and every status form of [`Float`]:
//! exhaustive 8-bit sweeps in both word families, wide edge tests against the exact model and
//! `rustc_apfloat`, special-value and golden tables, `FloatExceptions` algebra, `const`
//! evaluation, and storage parity across all nine formats.

use core::hash::{Hash, Hasher};

use rustc_apfloat::{Float as _, Status, ieee};
use std::{format, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Kind, MINI, Mini, Model,
  StoragePattern, convert::APFLOAT_MODES, exact,
};
use crate::{
  FiniteOnly, Float, FloatExceptions, Ieee, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f6e2m3, f8e4m3, f80},
  bigint::{MODES, Tier, floats::Words, tier},
  float::{format::Spec, word},
};

/// Formats `raised` into the letters `I`, `Z`, `O`, `U` and `X` in canonical order through the
/// five predicates of [`FloatExceptions`].
fn letters(raised: FloatExceptions) -> Vec<char> {
  let mut out = Vec::new();
  if raised.is_invalid() {
    out.push('I');
  }
  if raised.is_divide_by_zero() {
    out.push('Z');
  }
  if raised.is_overflow() {
    out.push('O');
  }
  if raised.is_underflow() {
    out.push('U');
  }
  if raised.is_inexact() {
    out.push('X');
  }
  out
}

/// Converts a shorthand string (`"-"` for none, or a subsequence of `"IZOUX"`) into a letter list.
fn expected_letters(spec: &str) -> Vec<char> {
  if spec == "-" {
    Vec::new()
  } else {
    spec.chars().collect()
  }
}

/// Asserts that `(bits, raised)` agrees with `rustc_apfloat`'s `(ap_bits, ap_status)` under the
/// narrower `OVERFLOW` and `UNDERFLOW` definitions of `rustc_apfloat`.
fn assert_apfloat_status(
  model: Model,
  got_bits: u128,
  got_exc: FloatExceptions,
  ap_bits: u128,
  ap_status: Status,
  label: &str,
) {
  assert_eq!(got_bits, ap_bits, "{label}: bits mismatch");
  assert_eq!(
    got_exc.is_invalid(),
    ap_status.contains(Status::INVALID_OP),
    "{label}: invalid mismatch got={got_exc:?} ap={ap_status:?}"
  );
  assert_eq!(
    got_exc.is_divide_by_zero(),
    ap_status.contains(Status::DIV_BY_ZERO),
    "{label}: divide_by_zero mismatch got={got_exc:?} ap={ap_status:?}"
  );
  assert_eq!(
    got_exc.is_inexact(),
    ap_status.contains(Status::INEXACT),
    "{label}: inexact mismatch got={got_exc:?} ap={ap_status:?}"
  );
  let sign_bit = 1u128 << (model.bits() - 1);
  let mag = got_bits & !sign_bit;
  if ap_status.contains(Status::OVERFLOW) {
    assert!(
      got_exc.is_overflow(),
      "{label}: apfloat overflow without karat overflow got={got_exc:?} ap={ap_status:?}"
    );
  } else if got_exc.is_overflow() {
    assert_eq!(
      mag,
      model.max_bits(),
      "{label}: karat-only overflow must give MAX got_bits={got_bits:#x} got={got_exc:?} ap={ap_status:?}"
    );
  }
  if ap_status.contains(Status::UNDERFLOW) {
    assert!(
      got_exc.is_underflow(),
      "{label}: apfloat underflow without karat underflow got={got_exc:?} ap={ap_status:?}"
    );
  } else if got_exc.is_underflow() {
    let min_normal = match model.kind {
      Kind::X87 => (1u128 << model.sig_bits) | (1u128 << (model.sig_bits - 1)),
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => 1u128 << model.sig_bits,
    };
    assert_eq!(
      mag, min_normal,
      "{label}: karat-only underflow must give 2^emin got_bits={got_bits:#x} got={got_exc:?} ap={ap_status:?}"
    );
  }
}

/// Expected exception letters raised at least once over an 8-bit format sweep.
struct SweepExpect {
  add: &'static str,
  sub: &'static str,
  mul: &'static str,
  div: &'static str,
  rem: &'static str,
  remainder: &'static str,
  sqrt: &'static str,
  scale: &'static str,
  integral: &'static str,
  fused: &'static str,
}

/// Exhaustive (or tier-thinned) sweep of an 8-bit format across both `word::small` and
/// `word::wide` kernels against the exact model.
#[inline(never)]
fn check_8bit_exceptions<F: Spec>(model: Model, expect: SweepExpect) {
  let pair_stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 61,
    Tier::Miri => 4001,
  };
  let triple_stride = match tier() {
    Tier::Full => 61usize,
    Tier::Debug => 16_411,
    Tier::Miri => 2_000_003,
  };
  let val_stride = if tier().is_miri() { 37usize } else { 1 };
  let min_normal = match model.kind {
    Kind::X87 => (1u128 << model.sig_bits) | (1u128 << (model.sig_bits - 1)),
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => 1u128 << model.sig_bits,
  };
  let sign_bit = 1u128 << (model.bits() - 1);

  let mut add_seen = FloatExceptions::NONE;
  let mut sub_seen = FloatExceptions::NONE;
  let mut mul_seen = FloatExceptions::NONE;
  let mut div_seen = FloatExceptions::NONE;
  let mut rem_seen = FloatExceptions::NONE;
  let mut remainder_seen = FloatExceptions::NONE;
  let mut sqrt_seen = FloatExceptions::NONE;
  let mut scale_seen = FloatExceptions::NONE;
  let mut integral_seen = FloatExceptions::NONE;
  let mut fused_seen = FloatExceptions::NONE;
  let mut normal_and_underflow = false;

  let mut small_pairs = 0usize;
  let mut wide_pairs = 0usize;

  for a in 0u32..256 {
    for b in 0u32..256 {
      let idx = (a as usize) * 256 + (b as usize);
      if !idx.is_multiple_of(pair_stride) {
        continue;
      }
      let (a128, b128) = (u128::from(a), u128::from(b));

      for mode in MODES {
        let exp_add = exact::sum(model, a128, b128, false, 0, mode);
        let s_add = word::small::sum::<F>(a, b, false, 0, mode);
        let w_add = word::wide::sum::<F>(a128, b128, false, 0, mode);
        assert_eq!(
          (u128::from(s_add.bits), letters(s_add.exceptions())),
          (exp_add.bits, exp_add.raised.clone()),
          "small add {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        assert_eq!(
          (w_add.bits, letters(w_add.exceptions())),
          (exp_add.bits, exp_add.raised),
          "wide add {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        add_seen |= w_add.exceptions();
        small_pairs += 1;
        wide_pairs += 1;

        let exp_sub = exact::sum(model, a128, b128, true, 0, mode);
        let s_sub = word::small::sum::<F>(a, b, true, 0, mode);
        let w_sub = word::wide::sum::<F>(a128, b128, true, 0, mode);
        assert_eq!(
          (u128::from(s_sub.bits), letters(s_sub.exceptions())),
          (exp_sub.bits, exp_sub.raised.clone()),
          "small sub {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        assert_eq!(
          (w_sub.bits, letters(w_sub.exceptions())),
          (exp_sub.bits, exp_sub.raised),
          "wide sub {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        sub_seen |= w_sub.exceptions();
        small_pairs += 1;
        wide_pairs += 1;

        let exp_mul = exact::product(model, a128, b128, mode);
        let s_mul = word::small::product::<F>(a, b, mode);
        let w_mul = word::wide::product::<F>(a128, b128, mode);
        assert_eq!(
          (u128::from(s_mul.bits), letters(s_mul.exceptions())),
          (exp_mul.bits, exp_mul.raised.clone()),
          "small mul {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        assert_eq!(
          (w_mul.bits, letters(w_mul.exceptions())),
          (exp_mul.bits, exp_mul.raised),
          "wide mul {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        let m_exc = w_mul.exceptions();
        mul_seen |= m_exc;
        if (w_mul.bits & !sign_bit) == min_normal && m_exc.is_underflow() {
          normal_and_underflow = true;
        }
        small_pairs += 1;
        wide_pairs += 1;

        let exp_div = exact::quotient(model, a128, b128, mode);
        let s_div = word::small::quotient::<F>(a, b, mode);
        let w_div = word::wide::quotient::<F>(a128, b128, mode);
        assert_eq!(
          (u128::from(s_div.bits), letters(s_div.exceptions())),
          (exp_div.bits, exp_div.raised.clone()),
          "small div {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        assert_eq!(
          (w_div.bits, letters(w_div.exceptions())),
          (exp_div.bits, exp_div.raised),
          "wide div {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        let d_exc = w_div.exceptions();
        div_seen |= d_exc;
        if (w_div.bits & !sign_bit) == min_normal && d_exc.is_underflow() {
          normal_and_underflow = true;
        }
        small_pairs += 1;
        wide_pairs += 1;
      }

      let exp_rem = exact::residue(model, a128, b128, false);
      let s_rem = word::small::residue::<F>(a, b, false);
      let w_rem = word::wide::residue::<F>(a128, b128, false);
      assert_eq!(
        (u128::from(s_rem.bits), letters(s_rem.exceptions())),
        (exp_rem.bits, exp_rem.raised.clone()),
        "small rem {model:?} a={a:#04x} b={b:#04x}"
      );
      assert_eq!(
        (w_rem.bits, letters(w_rem.exceptions())),
        (exp_rem.bits, exp_rem.raised),
        "wide rem {model:?} a={a:#04x} b={b:#04x}"
      );
      rem_seen |= w_rem.exceptions();
      small_pairs += 1;
      wide_pairs += 1;

      let exp_remainder = exact::residue(model, a128, b128, true);
      let s_remainder = word::small::residue::<F>(a, b, true);
      let w_remainder = word::wide::residue::<F>(a128, b128, true);
      assert_eq!(
        (
          u128::from(s_remainder.bits),
          letters(s_remainder.exceptions())
        ),
        (exp_remainder.bits, exp_remainder.raised.clone()),
        "small remainder {model:?} a={a:#04x} b={b:#04x}"
      );
      assert_eq!(
        (w_remainder.bits, letters(w_remainder.exceptions())),
        (exp_remainder.bits, exp_remainder.raised),
        "wide remainder {model:?} a={a:#04x} b={b:#04x}"
      );
      remainder_seen |= w_remainder.exceptions();
      small_pairs += 1;
      wide_pairs += 1;
    }
  }

  if tier().is_full() {
    assert_eq!(small_pairs, 2_228_224, "small pair count {model:?}");
    assert_eq!(wide_pairs, 2_228_224, "wide pair count {model:?}");
  } else {
    assert!(small_pairs > 0 && small_pairs == wide_pairs);
  }

  for a in (0u32..256).step_by(val_stride) {
    let a128 = u128::from(a);
    for mode in MODES {
      let exp_root = exact::root(model, a128, mode);
      let s_root = word::small::root::<F>(a, mode);
      let w_root = word::wide::root::<F>(a128, mode);
      assert_eq!(
        (u128::from(s_root.bits), letters(s_root.exceptions())),
        (exp_root.bits, exp_root.raised.clone()),
        "small root {model:?} a={a:#04x} mode={mode:?}"
      );
      assert_eq!(
        (w_root.bits, letters(w_root.exceptions())),
        (exp_root.bits, exp_root.raised),
        "wide root {model:?} a={a:#04x} mode={mode:?}"
      );
      sqrt_seen |= w_root.exceptions();

      let exp_int = exact::integral(model, a128, mode);
      let s_int = word::small::integral::<F>(a, mode);
      let w_int = word::wide::integral::<F>(a128, mode);
      assert_eq!(
        (u128::from(s_int.bits), letters(s_int.exceptions())),
        (exp_int.bits, exp_int.raised.clone()),
        "small integral {model:?} a={a:#04x} mode={mode:?}"
      );
      assert_eq!(
        (w_int.bits, letters(w_int.exceptions())),
        (exp_int.bits, exp_int.raised),
        "wide integral {model:?} a={a:#04x} mode={mode:?}"
      );
      integral_seen |= w_int.exceptions();
    }

    for n in -20..=20 {
      for mode in MODES {
        let exp_sc = exact::scaled(model, a128, n, mode);
        let s_sc = word::small::scale::<F>(a, n, mode);
        let w_sc = word::wide::scale::<F>(a128, n, mode);
        assert_eq!(
          (u128::from(s_sc.bits), letters(s_sc.exceptions())),
          (exp_sc.bits, exp_sc.raised.clone()),
          "small scale {model:?} a={a:#04x} n={n} mode={mode:?}"
        );
        assert_eq!(
          (w_sc.bits, letters(w_sc.exceptions())),
          (exp_sc.bits, exp_sc.raised),
          "wide scale {model:?} a={a:#04x} n={n} mode={mode:?}"
        );
        let sc_exc = w_sc.exceptions();
        scale_seen |= sc_exc;
        if (w_sc.bits & !sign_bit) == min_normal && sc_exc.is_underflow() {
          normal_and_underflow = true;
        }
      }
    }
  }

  for a in 0u32..256 {
    let a128 = u128::from(a);
    for b in 0u32..256 {
      let b128 = u128::from(b);
      let ab_base = (a as usize) * 65_536 + (b as usize) * 256;
      for c in 0u32..256 {
        if !(ab_base + c as usize).is_multiple_of(triple_stride) {
          continue;
        }
        let c128 = u128::from(c);
        for mode in MODES {
          let exp_f = exact::fused(model, a128, b128, c128, mode);
          let s_f = word::small::fused::<F>(a, b, c, mode);
          let w_f = word::wide::fused::<F>(a128, b128, c128, mode);
          assert_eq!(
            (u128::from(s_f.bits), letters(s_f.exceptions())),
            (exp_f.bits, exp_f.raised.clone()),
            "small fused {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
          );
          assert_eq!(
            (w_f.bits, letters(w_f.exceptions())),
            (exp_f.bits, exp_f.raised),
            "wide fused {model:?} a={a:#04x} b={b:#04x} c={c:#04x} mode={mode:?}"
          );
          let f_exc = w_f.exceptions();
          fused_seen |= f_exc;
          if (w_f.bits & !sign_bit) == min_normal && f_exc.is_underflow() {
            normal_and_underflow = true;
          }
        }
      }
    }
  }

  if !tier().is_miri() {
    assert!(!add_seen.is_underflow(), "add must never underflow");
    assert!(!sub_seen.is_underflow(), "sub must never underflow");
    assert_eq!(letters(add_seen), expected_letters(expect.add), "add seen");
    assert_eq!(letters(sub_seen), expected_letters(expect.sub), "sub seen");
    assert_eq!(letters(mul_seen), expected_letters(expect.mul), "mul seen");
    assert_eq!(letters(div_seen), expected_letters(expect.div), "div seen");
    assert_eq!(letters(rem_seen), expected_letters(expect.rem), "rem seen");
    assert_eq!(
      letters(remainder_seen),
      expected_letters(expect.remainder),
      "remainder seen"
    );
    assert_eq!(
      letters(sqrt_seen),
      expected_letters(expect.sqrt),
      "sqrt seen"
    );
    assert_eq!(
      letters(scale_seen),
      expected_letters(expect.scale),
      "scale seen"
    );
    assert_eq!(
      letters(integral_seen),
      expected_letters(expect.integral),
      "integral seen"
    );
    assert_eq!(
      letters(fused_seen),
      expected_letters(expect.fused),
      "fused seen"
    );
    assert!(
      normal_and_underflow,
      "sweep of {model:?} must observe a smallest normal result with underflow"
    );
  }
}

#[test]
fn exhaustive_8bit_f8e4m3() {
  check_8bit_exceptions::<(U4, U3, NanOnly)>(
    F8E4M3,
    SweepExpect {
      add: "OX",
      sub: "OX",
      mul: "OUX",
      div: "IZOUX",
      rem: "I",
      remainder: "I",
      sqrt: "IX",
      scale: "OUX",
      integral: "X",
      fused: "OUX",
    },
  );
}

#[test]
fn exhaustive_8bit_f8e5m2() {
  check_8bit_exceptions::<(U5, U2, Ieee)>(
    F8E5M2,
    SweepExpect {
      add: "IOX",
      sub: "IOX",
      mul: "IOUX",
      div: "IZOUX",
      rem: "I",
      remainder: "I",
      sqrt: "IX",
      scale: "IOUX",
      integral: "IX",
      fused: "IOUX",
    },
  );
}

#[test]
fn exhaustive_8bit_mini() {
  check_8bit_exceptions::<Mini>(
    MINI,
    SweepExpect {
      add: "IOX",
      sub: "IOX",
      mul: "IOUX",
      div: "IZOUX",
      rem: "I",
      remainder: "I",
      sqrt: "IUX",
      scale: "IOUX",
      integral: "IX",
      fused: "IOUX",
    },
  );
}

/// Draws a significand field that is uniform, all ones, or within 9 of a power of two.
fn draw_edge_sig(words: &mut Words, model: Model, exp: i32, allow_unsupported: bool) -> u128 {
  let sig_mask = u128::MAX >> (128 - model.sig_bits);
  let frac_bits = match model.kind {
    Kind::X87 => model.sig_bits - 1,
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => model.sig_bits,
  };
  let frac_mask = u128::MAX >> (128 - frac_bits);
  let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & frac_mask;
  let frac = match words.next() % 3 {
    0 => raw,
    1 => frac_mask,
    _ => {
      let delta = u128::from(words.next() % 10);
      match words.next() % 3 {
        0 => delta & frac_mask,
        1 => frac_mask.saturating_sub(delta),
        _ => {
          let mid = 1u128 << (frac_bits - 1);
          if (words.next() & 1) == 0 {
            (mid + delta) & frac_mask
          } else {
            mid.saturating_sub(delta)
          }
        }
      }
    }
  };
  match model.kind {
    Kind::X87 => {
      let j = 1u128 << (model.sig_bits - 1);
      if exp != 0 && (!allow_unsupported || !words.next().is_multiple_of(32)) {
        (j | frac) & sig_mask
      } else if exp == 0 && words.next().is_multiple_of(16) {
        (j | frac) & sig_mask
      } else {
        frac & sig_mask
      }
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => frac & sig_mask,
  }
}

fn pack_raw(model: Model, neg: bool, exp: i32, sig: u128) -> u128 {
  let sign_bit = if neg { 1u128 << (model.bits() - 1) } else { 0 };
  sign_bit | ((exp as u128) << model.sig_bits) | sig
}

/// Function pointers for the ten status operations of a format with NaNs.
struct WideStatusOps {
  add: fn(u128, u128, RoundingMode) -> (u128, FloatExceptions),
  sub: fn(u128, u128, RoundingMode) -> (u128, FloatExceptions),
  mul: fn(u128, u128, RoundingMode) -> (u128, FloatExceptions),
  div: fn(u128, u128, RoundingMode) -> (u128, FloatExceptions),
  rem: fn(u128, u128) -> (u128, FloatExceptions),
  remainder: fn(u128, u128) -> (u128, FloatExceptions),
  sqrt: fn(u128, RoundingMode) -> (u128, FloatExceptions),
  mul_add: fn(u128, u128, u128, RoundingMode) -> (u128, FloatExceptions),
  scalbn: fn(u128, i32, RoundingMode) -> (u128, FloatExceptions),
  integral: fn(u128, RoundingMode) -> (u128, FloatExceptions),
}

macro_rules! wide_status_ops {
  ($ty:ty) => {
    WideStatusOps {
      add: |a, b, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .add_status(&<$ty>::from_bits(StoragePattern::from_u128(b)), m);
        (v.to_bits().to_u128(), e)
      },
      sub: |a, b, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .sub_status(&<$ty>::from_bits(StoragePattern::from_u128(b)), m);
        (v.to_bits().to_u128(), e)
      },
      mul: |a, b, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .mul_status(&<$ty>::from_bits(StoragePattern::from_u128(b)), m);
        (v.to_bits().to_u128(), e)
      },
      div: |a, b, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .div_status(&<$ty>::from_bits(StoragePattern::from_u128(b)), m);
        (v.to_bits().to_u128(), e)
      },
      rem: |a, b| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .rem_status(&<$ty>::from_bits(StoragePattern::from_u128(b)));
        (v.to_bits().to_u128(), e)
      },
      remainder: |a, b| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a))
          .remainder_status(&<$ty>::from_bits(StoragePattern::from_u128(b)));
        (v.to_bits().to_u128(), e)
      },
      sqrt: |a, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a)).sqrt_status(m);
        (v.to_bits().to_u128(), e)
      },
      mul_add: |a, b, c, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a)).mul_add_status(
          &<$ty>::from_bits(StoragePattern::from_u128(b)),
          &<$ty>::from_bits(StoragePattern::from_u128(c)),
          m,
        );
        (v.to_bits().to_u128(), e)
      },
      scalbn: |a, n, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a)).scalbn_status(n, m);
        (v.to_bits().to_u128(), e)
      },
      integral: |a, m| {
        let (v, e) = <$ty>::from_bits(StoragePattern::from_u128(a)).round_to_integral_status(m);
        (v.to_bits().to_u128(), e)
      },
    }
  };
}

/// Tests a wide format (`f16`, `bf16`, `f80`, `f128`) at its underflow, overflow and random edges
/// against both the exact model and `rustc_apfloat`.
#[inline(never)]
fn check_wide_exceptions<A: rustc_apfloat::Float>(model: Model, seed: u64, ops: &WideStatusOps) {
  let count = match tier() {
    Tier::Full => 1usize << 18,
    Tier::Debug => 1 << 9,
    Tier::Miri => 4,
  };
  let exp_max = (1i32 << model.exp_bits) - 1;
  let bias = model.bias();
  let emin = model.emin();
  let emax = model.emax();
  let p = model.precision() as i32;
  let sign_bit = 1u128 << (model.bits() - 1);
  let mut words = Words::new(seed);

  for i in 0..count {
    let target = match i % 10 {
      0 | 1 => Some(emin - 1),
      2 | 3 => Some(if (words.next() & 1) == 0 {
        emin
      } else {
        emin - 2
      }),
      4 | 5 => Some(emax),
      _ => None,
    };

    // Operands whose product lands at `target` (or anywhere).
    let (ma, mb) = if let Some(t) = target {
      let sum_exp = t + 2 * bias;
      let lo = 1.max(sum_exp - (exp_max - 1));
      let hi = (exp_max - 1).min(sum_exp - 1);
      let ea = lo + (words.next() % ((hi - lo) as u64 + 1)) as i32;
      let eb = sum_exp - ea;
      (
        pack_raw(
          model,
          (words.next() & 1) != 0,
          ea,
          draw_edge_sig(&mut words, model, ea, true),
        ),
        pack_raw(
          model,
          (words.next() & 1) != 0,
          eb,
          draw_edge_sig(&mut words, model, eb, true),
        ),
      )
    } else {
      let ea = (words.next() % (exp_max as u64 + 1)) as i32;
      let eb = (words.next() % (exp_max as u64 + 1)) as i32;
      (
        pack_raw(
          model,
          (words.next() & 1) != 0,
          ea,
          draw_edge_sig(&mut words, model, ea, true),
        ),
        pack_raw(
          model,
          (words.next() & 1) != 0,
          eb,
          draw_edge_sig(&mut words, model, eb, true),
        ),
      )
    };

    // Operands whose quotient lands at `target` (or anywhere).
    let (da, db) = if let Some(t) = target {
      let lo = 1.max(1 - t);
      let hi = (exp_max - 1).min(exp_max - 1 - t);
      let eb = lo + (words.next() % ((hi - lo) as u64 + 1)) as i32;
      let ea = eb + t;
      (
        pack_raw(
          model,
          (words.next() & 1) != 0,
          ea,
          draw_edge_sig(&mut words, model, ea, true),
        ),
        pack_raw(
          model,
          (words.next() & 1) != 0,
          eb,
          draw_edge_sig(&mut words, model, eb, true),
        ),
      )
    } else {
      let ea = (words.next() % (exp_max as u64 + 1)) as i32;
      let eb = (words.next() % (exp_max as u64 + 1)) as i32;
      (
        pack_raw(
          model,
          (words.next() & 1) != 0,
          ea,
          draw_edge_sig(&mut words, model, ea, true),
        ),
        pack_raw(
          model,
          (words.next() & 1) != 0,
          eb,
          draw_edge_sig(&mut words, model, eb, true),
        ),
      )
    };

    // Addend for `mul_add`: same size as the product, or the smallest value.
    let mc = if (words.next() & 1) == 0 {
      let ec = match target {
        Some(t) => (t + bias).clamp(0, exp_max),
        None => (words.next() % (exp_max as u64 + 1)) as i32,
      };
      pack_raw(
        model,
        (words.next() & 1) != 0,
        ec,
        draw_edge_sig(&mut words, model, ec, true),
      )
    } else if (words.next() & 1) == 0 {
      1u128
    } else {
      sign_bit | 1u128
    };

    // Operands for add/sub/rem with close exponents (at most 200 apart).
    let ea = match target {
      Some(t) => (t + bias).clamp(0, exp_max),
      None => (words.next() % (exp_max as u64 + 1)) as i32,
    };
    let delta = ((words.next() % 201) as i32) - 100;
    let eb = (ea + delta).clamp(0, exp_max);
    let aa = pack_raw(
      model,
      (words.next() & 1) != 0,
      ea,
      draw_edge_sig(&mut words, model, ea, true),
    );
    let ab = pack_raw(
      model,
      (words.next() & 1) != 0,
      eb,
      draw_edge_sig(&mut words, model, eb, true),
    );

    // `scalbn` operand and shift leading to `target`.
    let scale_n = match target {
      Some(t) => t - (ea - bias),
      None => ((words.next() % 4096) as i32) - 2048,
    };

    // `round_to_integral` operand: half near the integral edge, half general.
    let ia = if (words.next() & 1) == 0 {
      let lo = (bias - 3).max(0);
      let hi = (bias + p + 2).min(exp_max - 1);
      let ei = lo + (words.next() % ((hi - lo) as u64 + 1)) as i32;
      pack_raw(
        model,
        (words.next() & 1) != 0,
        ei,
        draw_edge_sig(&mut words, model, ei, true),
      )
    } else {
      aa
    };

    let mode = MODES[(words.next() as usize) % MODES.len()];

    // Check against the exact model.
    let (got_bits, got_exc) = (ops.mul)(ma, mb, mode);
    let exp = exact::product(model, ma, mb, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model mul {model:?} a={ma:#x} b={mb:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.div)(da, db, mode);
    let exp = exact::quotient(model, da, db, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model div {model:?} a={da:#x} b={db:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.mul_add)(ma, mb, mc, mode);
    let exp = exact::fused(model, ma, mb, mc, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model mul_add {model:?} a={ma:#x} b={mb:#x} c={mc:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.scalbn)(aa, scale_n, mode);
    let exp = exact::scaled(model, aa, scale_n, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model scalbn {model:?} a={aa:#x} n={scale_n} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.add)(aa, ab, mode);
    let exp = exact::sum(model, aa, ab, false, 0, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model add {model:?} a={aa:#x} b={ab:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.sub)(aa, ab, mode);
    let exp = exact::sum(model, aa, ab, true, 0, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model sub {model:?} a={aa:#x} b={ab:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.sqrt)(aa, mode);
    let exp = exact::root(model, aa, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model sqrt {model:?} a={aa:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.integral)(ia, mode);
    let exp = exact::integral(model, ia, mode);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model integral {model:?} a={ia:#x} mode={mode:?}"
    );

    let (got_bits, got_exc) = (ops.rem)(aa, ab);
    let exp = exact::residue(model, aa, ab, false);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model rem {model:?} a={aa:#x} b={ab:#x}"
    );

    let (got_bits, got_exc) = (ops.remainder)(aa, ab);
    let exp = exact::residue(model, aa, ab, true);
    assert_eq!(
      (got_bits, letters(got_exc)),
      (exp.bits, exp.raised),
      "model remainder {model:?} a={aa:#x} b={ab:#x}"
    );

    // Check against `rustc_apfloat` in its five modes, skipping unsupported x87 operands.
    let (ap_mode, ap_round) = APFLOAT_MODES[(words.next() as usize) % APFLOAT_MODES.len()];
    if !model.decode(aa).0.is_unsupported() && !model.decode(ab).0.is_unsupported() {
      let (ap_a, ap_b) = (A::from_bits(aa), A::from_bits(ab));
      let ap = ap_a.add_r(ap_b, ap_round);
      let (gb, ge) = (ops.add)(aa, ab, ap_mode);
      assert_apfloat_status(model, gb, ge, ap.value.to_bits(), ap.status, "apfloat add");

      let ap = ap_a.c_fmod(ap_b);
      let (gb, ge) = (ops.rem)(aa, ab);
      assert_apfloat_status(
        model,
        gb,
        ge,
        ap.value.to_bits(),
        ap.status,
        "apfloat c_fmod",
      );
    }
    if !model.decode(ma).0.is_unsupported() && !model.decode(mb).0.is_unsupported() {
      let (ap_a, ap_b) = (A::from_bits(ma), A::from_bits(mb));
      let ap = ap_a.mul_r(ap_b, ap_round);
      let (gb, ge) = (ops.mul)(ma, mb, ap_mode);
      assert_apfloat_status(model, gb, ge, ap.value.to_bits(), ap.status, "apfloat mul");

      if !model.decode(mc).0.is_unsupported() {
        let ap_c = A::from_bits(mc);
        let ap = ap_a.mul_add_r(ap_b, ap_c, ap_round);
        let (gb, ge) = (ops.mul_add)(ma, mb, mc, ap_mode);
        assert_apfloat_status(
          model,
          gb,
          ge,
          ap.value.to_bits(),
          ap.status,
          "apfloat mul_add",
        );
      }
    }
    if !model.decode(da).0.is_unsupported() && !model.decode(db).0.is_unsupported() {
      let (ap_a, ap_b) = (A::from_bits(da), A::from_bits(db));
      let ap = ap_a.div_r(ap_b, ap_round);
      let (gb, ge) = (ops.div)(da, db, ap_mode);
      assert_apfloat_status(model, gb, ge, ap.value.to_bits(), ap.status, "apfloat div");
    }
  }
}

#[test]
fn wide_f16_exceptions() {
  check_wide_exceptions::<ieee::Half>(F16, 51_16, &wide_status_ops!(aliases::f16));
}

#[test]
fn wide_bf16_exceptions() {
  check_wide_exceptions::<ieee::BFloat>(BF16, 51_17, &wide_status_ops!(bf16));
}

#[test]
fn wide_f80_exceptions() {
  check_wide_exceptions::<ieee::X87DoubleExtended>(F80, 51_80, &wide_status_ops!(f80));
}

#[test]
fn wide_f128_exceptions() {
  check_wide_exceptions::<ieee::Quad>(F128, 51_128, &wide_status_ops!(aliases::f128));
}

/// Checks every special-operand arithmetic and integral row in all eight modes, in default storage,
/// in an array storage, and through the exact model.
#[test]
fn special_table_arithmetic() {
  type F16Arr = Float<U5, U10, Ieee, [u8; 2]>;
  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type E4Arr = Float<U4, U3, NanOnly, [u8; 1]>;

  #[derive(Clone, Copy)]
  enum Case {
    Add(u128, u128),
    Mul(u128, u128),
    Div(u128, u128),
    Rem(u128, u128),
    Remainder(u128, u128),
    Sqrt(u128),
    Scalbn(u128, i32),
    MulAdd(u128, u128, u128),
    Integral(u128),
  }

  let f16_cases: [(Case, u128, &str); 20] = [
    (Case::Add(0x7c00, 0xfc00), 0x7e00, "I"),
    (Case::Add(0x7c00, 0x3c00), 0x7c00, "-"),
    (Case::Add(0x7e01, 0x3c00), 0x7e01, "-"),
    (Case::Add(0x7e01, 0x7c01), 0x7e01, "I"),
    (Case::Mul(0x0000, 0x7c00), 0x7e00, "I"),
    (Case::Div(0x3c00, 0x0000), 0x7c00, "Z"),
    (Case::Div(0x0000, 0x0000), 0x7e00, "I"),
    (Case::Div(0x7c00, 0x0000), 0x7c00, "-"),
    (Case::Div(0x7c00, 0x7c00), 0x7e00, "I"),
    (Case::Rem(0x7c00, 0x3c00), 0x7e00, "I"),
    (Case::Rem(0x3c00, 0x0000), 0x7e00, "I"),
    (Case::Remainder(0x4700, 0x4000), 0xbc00, "-"),
    (Case::Sqrt(0xbc00), 0x7e00, "I"),
    (Case::Sqrt(0x8000), 0x8000, "-"),
    (Case::Sqrt(0xfc00), 0x7e00, "I"),
    (Case::Scalbn(0x7c01, 1), 0x7e01, "I"),
    (Case::MulAdd(0x0000, 0x7c00, 0x7e01), 0x7e00, "I"),
    (Case::MulAdd(0x7e01, 0x0000, 0x7c00), 0x7e01, "-"),
    (Case::MulAdd(0x7e01, 0x3c00, 0x7c01), 0x7e01, "I"),
    (Case::Integral(0x7c01), 0x7e01, "I"),
  ];

  for (case, exp_bits, exp_flag) in f16_cases {
    let exp_l = expected_letters(exp_flag);
    for mode in MODES {
      let (def, arr, mdl) = match case {
        Case::Add(a, b) => {
          let (d, de) =
            aliases::f16::from_bits(a as u16).add_status(&aliases::f16::from_bits(b as u16), mode);
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a))
            .add_status(&F16Arr::from_bits(StoragePattern::from_u128(b)), mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::sum(F16, a, b, false, 0, mode),
          )
        }
        Case::Mul(a, b) => {
          let (d, de) =
            aliases::f16::from_bits(a as u16).mul_status(&aliases::f16::from_bits(b as u16), mode);
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a))
            .mul_status(&F16Arr::from_bits(StoragePattern::from_u128(b)), mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::product(F16, a, b, mode),
          )
        }
        Case::Div(a, b) => {
          let (d, de) =
            aliases::f16::from_bits(a as u16).div_status(&aliases::f16::from_bits(b as u16), mode);
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a))
            .div_status(&F16Arr::from_bits(StoragePattern::from_u128(b)), mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::quotient(F16, a, b, mode),
          )
        }
        Case::Rem(a, b) => {
          let (d, de) =
            aliases::f16::from_bits(a as u16).rem_status(&aliases::f16::from_bits(b as u16));
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a))
            .rem_status(&F16Arr::from_bits(StoragePattern::from_u128(b)));
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::residue(F16, a, b, false),
          )
        }
        Case::Remainder(a, b) => {
          let (d, de) =
            aliases::f16::from_bits(a as u16).remainder_status(&aliases::f16::from_bits(b as u16));
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a))
            .remainder_status(&F16Arr::from_bits(StoragePattern::from_u128(b)));
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::residue(F16, a, b, true),
          )
        }
        Case::Sqrt(a) => {
          let (d, de) = aliases::f16::from_bits(a as u16).sqrt_status(mode);
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a)).sqrt_status(mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::root(F16, a, mode),
          )
        }
        Case::Scalbn(a, n) => {
          let (d, de) = aliases::f16::from_bits(a as u16).scalbn_status(n, mode);
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a)).scalbn_status(n, mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::scaled(F16, a, n, mode),
          )
        }
        Case::MulAdd(a, b, c) => {
          let (d, de) = aliases::f16::from_bits(a as u16).mul_add_status(
            &aliases::f16::from_bits(b as u16),
            &aliases::f16::from_bits(c as u16),
            mode,
          );
          let (r, re) = F16Arr::from_bits(StoragePattern::from_u128(a)).mul_add_status(
            &F16Arr::from_bits(StoragePattern::from_u128(b)),
            &F16Arr::from_bits(StoragePattern::from_u128(c)),
            mode,
          );
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::fused(F16, a, b, c, mode),
          )
        }
        Case::Integral(a) => {
          let (d, de) = aliases::f16::from_bits(a as u16).round_to_integral_status(mode);
          let (r, re) =
            F16Arr::from_bits(StoragePattern::from_u128(a)).round_to_integral_status(mode);
          (
            (u128::from(d.to_bits()), de),
            (r.to_bits().to_u128(), re),
            exact::integral(F16, a, mode),
          )
        }
      };
      assert_eq!((def.0, letters(def.1)), (exp_bits, exp_l.clone()));
      assert_eq!((arr.0, letters(arr.1)), (exp_bits, exp_l.clone()));
      assert_eq!((mdl.bits, mdl.raised), (exp_bits, exp_l.clone()));
    }
  }

  // x87 unnormal in `add`.
  let (ua, ub, uexp) = (
    0x3fff_0000_0000_0000_0000u128,
    0x3fff_8000_0000_0000_0000u128,
    0x7fff_c000_0000_0000_0000u128,
  );
  for mode in MODES {
    let (d, de) = f80::from_bits(ua).add_status(&f80::from_bits(ub), mode);
    let (r, re) = F80Arr::from_bits(StoragePattern::from_u128(ua))
      .add_status(&F80Arr::from_bits(StoragePattern::from_u128(ub)), mode);
    let mdl = exact::sum(F80, ua, ub, false, 0, mode);
    assert_eq!((d.to_bits(), letters(de)), (uexp, expected_letters("I")));
    assert_eq!(
      (r.to_bits().to_u128(), letters(re)),
      (uexp, expected_letters("I"))
    );
    assert_eq!((mdl.bits, mdl.raised), (uexp, expected_letters("I")));
  }

  // `f8e4m3`: `1 / 0` raises divide by zero alone.
  for mode in MODES {
    let (d, de) = f8e4m3::from_bits(0x38).div_status(&f8e4m3::from_bits(0x00), mode);
    let (r, re) = E4Arr::from_bits([0x38]).div_status(&E4Arr::from_bits([0x00]), mode);
    let mdl = exact::quotient(F8E4M3, 0x38, 0x00, mode);
    assert_eq!(
      (u128::from(d.to_bits()), letters(de)),
      (0x7f, expected_letters("Z"))
    );
    assert_eq!(
      (r.to_bits().to_u128(), letters(re)),
      (0x7f, expected_letters("Z"))
    );
    assert_eq!((mdl.bits, mdl.raised), (0x7f, expected_letters("Z")));
  }
}

/// An operation and operands for the golden-row table.
#[derive(Clone, Copy)]
enum GoldenOp {
  Add(u128, u128),
  Sub(u128, u128),
  Mul(u128, u128),
  Div(u128, u128),
  Scalbn(u128, i32),
  Sqrt(u128),
  MulAdd(u128, u128, u128),
  Integral(u128),
}

/// Checks golden rows on a format with NaNs in default storage, one array storage, and the model.
#[inline(never)]
fn check_golden_nan(
  model: Model,
  def_ops: &WideStatusOps,
  arr_ops: &WideStatusOps,
  rows: &[(GoldenOp, [&str; 8])],
) {
  let run_model = |op: GoldenOp, mode: RoundingMode| match op {
    GoldenOp::Add(a, b) => exact::sum(model, a, b, false, 0, mode),
    GoldenOp::Sub(a, b) => exact::sum(model, a, b, true, 0, mode),
    GoldenOp::Mul(a, b) => exact::product(model, a, b, mode),
    GoldenOp::Div(a, b) => exact::quotient(model, a, b, mode),
    GoldenOp::Scalbn(a, n) => exact::scaled(model, a, n, mode),
    GoldenOp::Sqrt(a) => exact::root(model, a, mode),
    GoldenOp::MulAdd(a, b, c) => exact::fused(model, a, b, c, mode),
    GoldenOp::Integral(a) => exact::integral(model, a, mode),
  };
  let run_ops = |ops: &WideStatusOps, op: GoldenOp, mode: RoundingMode| match op {
    GoldenOp::Add(a, b) => (ops.add)(a, b, mode),
    GoldenOp::Sub(a, b) => (ops.sub)(a, b, mode),
    GoldenOp::Mul(a, b) => (ops.mul)(a, b, mode),
    GoldenOp::Div(a, b) => (ops.div)(a, b, mode),
    GoldenOp::Scalbn(a, n) => (ops.scalbn)(a, n, mode),
    GoldenOp::Sqrt(a) => (ops.sqrt)(a, mode),
    GoldenOp::MulAdd(a, b, c) => (ops.mul_add)(a, b, c, mode),
    GoldenOp::Integral(a) => (ops.integral)(a, mode),
  };

  for &(op, flags) in rows {
    for (mode, flag) in MODES.into_iter().zip(flags) {
      let mdl = run_model(op, mode);
      let exp_l = expected_letters(flag);
      assert_eq!(mdl.raised, exp_l, "model golden {model:?} {mode:?}");
      let (def_bits, def_exc) = run_ops(def_ops, op, mode);
      let (arr_bits, arr_exc) = run_ops(arr_ops, op, mode);
      assert_eq!(
        (def_bits, letters(def_exc)),
        (mdl.bits, exp_l.clone()),
        "default golden {model:?} {mode:?}"
      );
      assert_eq!(
        (arr_bits, letters(arr_exc)),
        (mdl.bits, exp_l),
        "array golden {model:?} {mode:?}"
      );
    }
  }
}

#[test]
fn golden_rows() {
  use GoldenOp::{Add, Div, Integral, Mul, MulAdd, Scalbn, Sqrt, Sub};

  check_golden_nan(
    F16,
    &wide_status_ops!(aliases::f16),
    &wide_status_ops!(Float<U5, U10, Ieee, [u8; 2]>),
    &[
      (
        Mul(0x3be0, 0x0410),
        ["X", "UX", "X", "UX", "X", "UX", "X", "UX"],
      ),
      (
        Mul(0x3bff, 0x0400),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Mul(0x3bfe, 0x0400),
        ["-", "-", "-", "-", "-", "-", "-", "-"],
      ),
      (
        Mul(0x0400, 0x8400),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Mul(0x7bff, 0x7bff),
        ["OX", "OX", "OX", "OX", "OX", "OX", "OX", "OX"],
      ),
      (
        Add(0x7bff, 0x4c00),
        ["OX", "X", "OX", "X", "OX", "X", "OX", "X"],
      ),
      (
        Add(0x7bff, 0x4bff),
        ["OX", "X", "OX", "X", "X", "X", "X", "X"],
      ),
      (
        Mul(0x7bff, 0x3c01),
        ["OX", "OX", "OX", "OX", "OX", "OX", "OX", "OX"],
      ),
      (
        Sub(0x0401, 0x0400),
        ["-", "-", "-", "-", "-", "-", "-", "-"],
      ),
      (
        Div(0x0400, 0x3c01),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Div(0x0001, 0x4000),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Div(0x3c00, 0x4200),
        ["X", "X", "X", "X", "X", "X", "X", "X"],
      ),
      (
        Scalbn(0x3fff, -15),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Scalbn(0x3c01, -14),
        ["-", "-", "-", "-", "-", "-", "-", "-"],
      ),
      (
        Scalbn(0x3c00, 16),
        ["OX", "OX", "OX", "OX", "OX", "OX", "OX", "OX"],
      ),
      (Sqrt(0x4000), ["X", "X", "X", "X", "X", "X", "X", "X"]),
      (Sqrt(0x4400), ["-", "-", "-", "-", "-", "-", "-", "-"]),
      (
        MulAdd(0x3be0, 0x0410, 0x8001),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        MulAdd(0x5c00, 0x5c00, 0xfbff),
        ["-", "-", "-", "-", "-", "-", "-", "-"],
      ),
      (Integral(0x3800), ["X", "X", "X", "X", "X", "X", "X", "X"]),
      (Integral(0x4100), ["X", "X", "X", "X", "X", "X", "X", "X"]),
      (Integral(0x4200), ["-", "-", "-", "-", "-", "-", "-", "-"]),
    ],
  );

  check_golden_nan(
    F8E4M3,
    &wide_status_ops!(f8e4m3),
    &wide_status_ops!(Float<U4, U3, NanOnly, [u8; 1]>),
    &[
      (
        Mul(0x7e, 0x40),
        ["OX", "OX", "OX", "OX", "OX", "OX", "OX", "OX"],
      ),
      (
        Scalbn(0x37, -6),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Div(0x08, 0x39),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
    ],
  );

  check_golden_nan(
    F8E5M2,
    &wide_status_ops!(Float<U5, U2, Ieee, u8>),
    &wide_status_ops!(Float<U5, U2, Ieee, [u8; 1]>),
    &[
      (
        Mul(0x3b, 0x04),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Add(0x7b, 0x6c),
        ["OX", "X", "OX", "X", "OX", "X", "OX", "X"],
      ),
    ],
  );

  // `f6e2m3` (no NaN): `round_to_integral_status` on 7.5 and 1.5.
  type F6Arr = Float<U2, U3, FiniteOnly, [u8; 1]>;
  let f6_rows: [(u8, [&str; 8]); 2] = [
    (0x1f, ["OX", "X", "OX", "X", "OX", "X", "OX", "X"]),
    (0x0c, ["X", "X", "X", "X", "X", "X", "X", "X"]),
  ];
  for (bits, flags) in f6_rows {
    for (mode, flag) in MODES.into_iter().zip(flags) {
      let mdl = exact::integral(F6E2M3, u128::from(bits), mode);
      let exp_l = expected_letters(flag);
      assert_eq!(mdl.raised, exp_l);
      let (d, de) = f6e2m3::from_bits(bits).round_to_integral_status(mode);
      let (r, re) = F6Arr::from_bits([bits]).round_to_integral_status(mode);
      assert_eq!(
        (u128::from(d.to_bits()), letters(de)),
        (mdl.bits, exp_l.clone())
      );
      assert_eq!((r.to_bits().to_u128(), letters(re)), (mdl.bits, exp_l));
    }
  }

  check_golden_nan(
    F80,
    &wide_status_ops!(f80),
    &wide_status_ops!(Float<U15, U64, X87, [u8; 10]>),
    &[
      (
        Mul(0x3ffe_ffff_ffff_ffff_ffff, 0x0001_8000_0000_0000_0000),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Mul(0x3ffe_ffff_ffff_8000_0000, 0x0001_8000_0000_8000_0000),
        ["X", "X", "X", "X", "X", "X", "X", "X"],
      ),
      (
        Scalbn(0x3fff_ffff_ffff_ffff_ffff, -16383),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Mul(0x0000_0000_0000_0000_0001, 0x0000_0000_0000_0000_0001),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
    ],
  );

  check_golden_nan(
    F128,
    &wide_status_ops!(aliases::f128),
    &wide_status_ops!(Float<U15, U112, Ieee, [u64; 2]>),
    &[
      (
        Mul(
          0x3ffe_ffff_ffff_ffff_ff00_0000_0000_0000,
          0x0001_0000_0000_0000_0080_0000_0000_0000,
        ),
        ["X", "UX", "X", "UX", "X", "UX", "X", "UX"],
      ),
      (
        Mul(
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x0001_0000_0000_0000_0000_0000_0000_0000,
        ),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Div(
          0x0001_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
        ),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
      (
        Mul(
          0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ),
        ["OX", "OX", "OX", "OX", "OX", "OX", "OX", "OX"],
      ),
      (
        MulAdd(
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
        ),
        ["UX", "UX", "UX", "UX", "UX", "UX", "UX", "UX"],
      ),
    ],
  );
}

#[test]
fn float_exceptions_type_and_const() {
  assert_eq!(FloatExceptions::NONE, FloatExceptions::default());
  assert!(FloatExceptions::NONE.is_empty());

  let invalid = FloatExceptions {
    invalid: true,
    ..FloatExceptions::NONE
  };
  let div_zero = FloatExceptions {
    divide_by_zero: true,
    ..FloatExceptions::NONE
  };
  let overflow = FloatExceptions {
    overflow: true,
    ..FloatExceptions::NONE
  };
  let underflow = FloatExceptions {
    underflow: true,
    ..FloatExceptions::NONE
  };
  let inexact = FloatExceptions {
    inexact: true,
    ..FloatExceptions::NONE
  };

  // All 32 combinations built by `union` from the five single-flag literals.
  let singles = [invalid, div_zero, overflow, underflow, inexact];
  let all: [FloatExceptions; 32] = core::array::from_fn(|mask| {
    let mut e = FloatExceptions::NONE;
    for (bit, &single) in singles.iter().enumerate() {
      if (mask >> bit) & 1 != 0 {
        e = e.union(&single);
      }
    }
    e
  });

  for (mask, &e) in all.iter().enumerate() {
    assert_eq!(e.is_invalid(), (mask & 1) != 0);
    assert_eq!(e.is_divide_by_zero(), (mask & 2) != 0);
    assert_eq!(e.is_overflow(), (mask & 4) != 0);
    assert_eq!(e.is_underflow(), (mask & 8) != 0);
    assert_eq!(e.is_inexact(), (mask & 16) != 0);
    assert_eq!(e.is_empty(), mask == 0);
  }

  // `f16` `0 / 0`, `1 / 0`, and `1 / 3` match the single-flag literals directly.
  assert_eq!(
    aliases::f16::ZERO
      .div_status(&aliases::f16::ZERO, RoundingMode::HalfEven)
      .1,
    invalid
  );
  assert_eq!(
    aliases::f16::ONE
      .div_status(&aliases::f16::ZERO, RoundingMode::HalfEven)
      .1,
    div_zero
  );
  assert_eq!(
    aliases::f16::ONE
      .div_status(&aliases::f16::from_f64(3.0), RoundingMode::HalfEven)
      .1,
    inexact
  );

  // `union`, `|`, and `|=` agree on all 1024 pairs, and `Eq` / `Hash` are consistent.
  let hash_of = |e: FloatExceptions| {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    e.hash(&mut h);
    h.finish()
  };
  for (i, &a) in all.iter().enumerate() {
    for (j, &b) in all.iter().enumerate() {
      let expected = all[i | j];
      assert_eq!(a.union(&b), expected);
      assert_eq!(a | b, expected);
      let mut assigned = a;
      assigned |= b;
      assert_eq!(assigned, expected);
      assert_eq!(a == b, i == j);
      if i == j {
        assert_eq!(hash_of(a), hash_of(b));
      }
    }
  }

  // Derived `Debug` names each raised exception.
  let dbg_invalid = format!("{invalid:?}");
  assert!(dbg_invalid.contains("invalid: true"));
  let dbg_div_zero = format!("{div_zero:?}");
  assert!(dbg_div_zero.contains("divide_by_zero: true"));
  let dbg_overflow = format!("{overflow:?}");
  assert!(dbg_overflow.contains("overflow: true"));
  let dbg_underflow = format!("{underflow:?}");
  assert!(dbg_underflow.contains("underflow: true"));
  let dbg_inexact = format!("{inexact:?}");
  assert!(dbg_inexact.contains("inexact: true"));

  // `const` items for quotient status, integral status, and `union`.
  const QUOT: (aliases::f16, FloatExceptions) =
    aliases::f16::ONE.div_status(&aliases::f16::from_f64(3.0), RoundingMode::HalfEven);
  const INT_OVERFLOW: (f6e2m3, FloatExceptions) =
    f6e2m3::MAX.round_to_integral_status(RoundingMode::Up);
  const COMBINED: FloatExceptions = QUOT.1.union(&INT_OVERFLOW.1);

  assert_eq!(QUOT.0.to_bits(), 0x3555);
  assert_eq!(QUOT.1, inexact);
  assert_eq!(INT_OVERFLOW.0.to_bits(), 0x1f);
  assert!(INT_OVERFLOW.1.is_overflow() && INT_OVERFLOW.1.is_inexact());
  assert!(COMBINED.is_overflow() && COMBINED.is_inexact() && !COMBINED.is_invalid());
}

/// Builds 64 (or 4 under Miri) operand patterns for a format for storage parity tests.
fn parity_operands(model: Model, seed: u64) -> Vec<u128> {
  let count = if tier().is_miri() { 4usize } else { 64 };
  let mask = u128::MAX >> (128 - model.bits());
  let sign_bit = 1u128 << (model.bits() - 1);
  let mut out = Vec::with_capacity(count);
  let edges = [
    0u128,
    sign_bit,
    1,
    model.max_bits(),
    sign_bit | model.max_bits(),
  ];
  for &e in &edges {
    if out.len() < count {
      out.push(e);
    }
  }
  let mut words = Words::new(seed);
  while out.len() < count {
    let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    out.push(raw);
  }
  out
}

macro_rules! check_storage_parity {
  (nan, $fn_name:ident, $e:ty, $m:ty, $c:ty, $def:ty, $repr:ty, $operands:expr) => {
    #[inline(never)]
    fn $fn_name(operands: &[u128]) {
      type Def = Float<$e, $m, $c, $def>;
      type Alt = Float<$e, $m, $c, $repr>;
      let modes = [RoundingMode::HalfEven, RoundingMode::Up05];
      let n = operands.len();
      for i in 0..n {
        let a = operands[i];
        let b = operands[(i + 1) % n];
        let c = operands[(i + 2) % n];
        let scale = (i as i32 % 11) - 5;

        let (da, db, dc) = (
          Def::from_bits(StoragePattern::from_u128(a)),
          Def::from_bits(StoragePattern::from_u128(b)),
          Def::from_bits(StoragePattern::from_u128(c)),
        );
        let (ra, rb, rc) = (
          Alt::from_bits(StoragePattern::from_u128(a)),
          Alt::from_bits(StoragePattern::from_u128(b)),
          Alt::from_bits(StoragePattern::from_u128(c)),
        );

        let (d_rem, d_rem_e) = da.rem_status(&db);
        let (r_rem, r_rem_e) = ra.rem_status(&rb);
        assert_eq!(r_rem.to_bits(), ra.rem(&rb).to_bits());
        assert_eq!(r_rem.to_bits().to_u128(), d_rem.to_bits().to_u128());
        assert_eq!(r_rem_e, d_rem_e);

        let (d_remd, d_remd_e) = da.remainder_status(&db);
        let (r_remd, r_remd_e) = ra.remainder_status(&rb);
        assert_eq!(r_remd.to_bits(), ra.remainder(&rb).to_bits());
        assert_eq!(r_remd.to_bits().to_u128(), d_remd.to_bits().to_u128());
        assert_eq!(r_remd_e, d_remd_e);

        for mode in modes {
          let (dv, de) = da.add_status(&db, mode);
          let (rv, re) = ra.add_status(&rb, mode);
          assert_eq!(rv.to_bits(), ra.add_round(&rb, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.sub_status(&db, mode);
          let (rv, re) = ra.sub_status(&rb, mode);
          assert_eq!(rv.to_bits(), ra.sub_round(&rb, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.mul_status(&db, mode);
          let (rv, re) = ra.mul_status(&rb, mode);
          assert_eq!(rv.to_bits(), ra.mul_round(&rb, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.div_status(&db, mode);
          let (rv, re) = ra.div_status(&rb, mode);
          assert_eq!(rv.to_bits(), ra.div_round(&rb, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.sqrt_status(mode);
          let (rv, re) = ra.sqrt_status(mode);
          assert_eq!(rv.to_bits(), ra.sqrt_round(mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.mul_add_status(&db, &dc, mode);
          let (rv, re) = ra.mul_add_status(&rb, &rc, mode);
          assert_eq!(rv.to_bits(), ra.mul_add_round(&rb, &rc, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.scalbn_status(scale, mode);
          let (rv, re) = ra.scalbn_status(scale, mode);
          assert_eq!(rv.to_bits(), ra.scalbn_round(scale, mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));

          let (dv, de) = da.round_to_integral_status(mode);
          let (rv, re) = ra.round_to_integral_status(mode);
          assert_eq!(rv.to_bits(), ra.round_to_integral(mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));
        }
      }
    }
    $fn_name($operands);
  };
  (finite, $fn_name:ident, $e:ty, $m:ty, $c:ty, $def:ty, $repr:ty, $operands:expr) => {
    #[inline(never)]
    fn $fn_name(operands: &[u128]) {
      type Def = Float<$e, $m, $c, $def>;
      type Alt = Float<$e, $m, $c, $repr>;
      let modes = [RoundingMode::HalfEven, RoundingMode::Up05];
      for &a in operands {
        let da = Def::from_bits(StoragePattern::from_u128(a));
        let ra = Alt::from_bits(StoragePattern::from_u128(a));
        for mode in modes {
          let (dv, de) = da.round_to_integral_status(mode);
          let (rv, re) = ra.round_to_integral_status(mode);
          assert_eq!(rv.to_bits(), ra.round_to_integral(mode).to_bits());
          assert_eq!((rv.to_bits().to_u128(), re), (dv.to_bits().to_u128(), de));
        }
      }
    }
    $fn_name($operands);
  };
}

#[test]
fn storage_parity_f16() {
  let ops = parity_operands(F16, 61_16);
  check_storage_parity!(nan, s_u16, U5, U10, Ieee, u16, u16, &ops);
  check_storage_parity!(nan, s_u32, U5, U10, Ieee, u16, u32, &ops);
  check_storage_parity!(nan, s_u128, U5, U10, Ieee, u16, u128, &ops);
  check_storage_parity!(nan, s_u8_2, U5, U10, Ieee, u16, [u8; 2], &ops);
  check_storage_parity!(nan, s_u8_3, U5, U10, Ieee, u16, [u8; 3], &ops);
  check_storage_parity!(nan, s_u16_1, U5, U10, Ieee, u16, [u16; 1], &ops);
  check_storage_parity!(nan, s_u64_1, U5, U10, Ieee, u16, [u64; 1], &ops);
  check_storage_parity!(nan, s_u128_1, U5, U10, Ieee, u16, [u128; 1], &ops);
}

#[test]
fn storage_parity_bf16() {
  let ops = parity_operands(BF16, 61_17);
  check_storage_parity!(nan, s_u16, U8, U7, Ieee, u16, u16, &ops);
  check_storage_parity!(nan, s_u32, U8, U7, Ieee, u16, u32, &ops);
  check_storage_parity!(nan, s_u8_2, U8, U7, Ieee, u16, [u8; 2], &ops);
  check_storage_parity!(nan, s_u8_3, U8, U7, Ieee, u16, [u8; 3], &ops);
  check_storage_parity!(nan, s_u16_1, U8, U7, Ieee, u16, [u16; 1], &ops);
  check_storage_parity!(nan, s_u64_1, U8, U7, Ieee, u16, [u64; 1], &ops);
  check_storage_parity!(nan, s_u128_1, U8, U7, Ieee, u16, [u128; 1], &ops);
}

#[test]
fn storage_parity_f8e4m3() {
  let ops = parity_operands(F8E4M3, 61_84);
  check_storage_parity!(nan, s_u8, U4, U3, NanOnly, u8, u8, &ops);
  check_storage_parity!(nan, s_u32, U4, U3, NanOnly, u8, u32, &ops);
  check_storage_parity!(nan, s_u8_1, U4, U3, NanOnly, u8, [u8; 1], &ops);
  check_storage_parity!(nan, s_u8_2, U4, U3, NanOnly, u8, [u8; 2], &ops);
  check_storage_parity!(nan, s_u16_1, U4, U3, NanOnly, u8, [u16; 1], &ops);
  check_storage_parity!(nan, s_u64_1, U4, U3, NanOnly, u8, [u64; 1], &ops);
  check_storage_parity!(nan, s_u128_1, U4, U3, NanOnly, u8, [u128; 1], &ops);
}

#[test]
fn storage_parity_f8e5m2() {
  let ops = parity_operands(F8E5M2, 61_85);
  check_storage_parity!(nan, s_u8, U5, U2, Ieee, u8, u8, &ops);
  check_storage_parity!(nan, s_u32, U5, U2, Ieee, u8, u32, &ops);
  check_storage_parity!(nan, s_u8_1, U5, U2, Ieee, u8, [u8; 1], &ops);
  check_storage_parity!(nan, s_u8_2, U5, U2, Ieee, u8, [u8; 2], &ops);
  check_storage_parity!(nan, s_u16_1, U5, U2, Ieee, u8, [u16; 1], &ops);
  check_storage_parity!(nan, s_u64_1, U5, U2, Ieee, u8, [u64; 1], &ops);
  check_storage_parity!(nan, s_u128_1, U5, U2, Ieee, u8, [u128; 1], &ops);
}

#[test]
fn storage_parity_f6e2m3() {
  let ops = parity_operands(F6E2M3, 61_62);
  check_storage_parity!(finite, s_u8, U2, U3, FiniteOnly, u8, u8, &ops);
  check_storage_parity!(finite, s_u32, U2, U3, FiniteOnly, u8, u32, &ops);
  check_storage_parity!(finite, s_u8_1, U2, U3, FiniteOnly, u8, [u8; 1], &ops);
  check_storage_parity!(finite, s_u8_2, U2, U3, FiniteOnly, u8, [u8; 2], &ops);
  check_storage_parity!(finite, s_u16_1, U2, U3, FiniteOnly, u8, [u16; 1], &ops);
  check_storage_parity!(finite, s_u64_1, U2, U3, FiniteOnly, u8, [u64; 1], &ops);
  check_storage_parity!(finite, s_u128_1, U2, U3, FiniteOnly, u8, [u128; 1], &ops);
}

#[test]
fn storage_parity_f6e3m2() {
  let ops = parity_operands(F6E3M2, 61_63);
  check_storage_parity!(finite, s_u8, U3, U2, FiniteOnly, u8, u8, &ops);
  check_storage_parity!(finite, s_u32, U3, U2, FiniteOnly, u8, u32, &ops);
  check_storage_parity!(finite, s_u8_1, U3, U2, FiniteOnly, u8, [u8; 1], &ops);
  check_storage_parity!(finite, s_u8_2, U3, U2, FiniteOnly, u8, [u8; 2], &ops);
  check_storage_parity!(finite, s_u16_1, U3, U2, FiniteOnly, u8, [u16; 1], &ops);
  check_storage_parity!(finite, s_u64_1, U3, U2, FiniteOnly, u8, [u64; 1], &ops);
  check_storage_parity!(finite, s_u128_1, U3, U2, FiniteOnly, u8, [u128; 1], &ops);
}

#[test]
fn storage_parity_f4e2m1() {
  let ops = parity_operands(F4E2M1, 61_42);
  check_storage_parity!(finite, s_u8, U2, U1, FiniteOnly, u8, u8, &ops);
  check_storage_parity!(finite, s_u32, U2, U1, FiniteOnly, u8, u32, &ops);
  check_storage_parity!(finite, s_u8_1, U2, U1, FiniteOnly, u8, [u8; 1], &ops);
  check_storage_parity!(finite, s_u8_2, U2, U1, FiniteOnly, u8, [u8; 2], &ops);
  check_storage_parity!(finite, s_u16_1, U2, U1, FiniteOnly, u8, [u16; 1], &ops);
  check_storage_parity!(finite, s_u64_1, U2, U1, FiniteOnly, u8, [u64; 1], &ops);
  check_storage_parity!(finite, s_u128_1, U2, U1, FiniteOnly, u8, [u128; 1], &ops);
}

#[test]
fn storage_parity_f80() {
  let ops = parity_operands(F80, 61_80);
  check_storage_parity!(nan, s_u128, U15, U64, X87, u128, u128, &ops);
  check_storage_parity!(nan, s_u8_10, U15, U64, X87, u128, [u8; 10], &ops);
  check_storage_parity!(nan, s_u16_5, U15, U64, X87, u128, [u16; 5], &ops);
  check_storage_parity!(nan, s_u32_3, U15, U64, X87, u128, [u32; 3], &ops);
  check_storage_parity!(nan, s_u64_2, U15, U64, X87, u128, [u64; 2], &ops);
  check_storage_parity!(nan, s_u128_1, U15, U64, X87, u128, [u128; 1], &ops);
  check_storage_parity!(nan, s_u64_3, U15, U64, X87, u128, [u64; 3], &ops);
}

#[test]
fn storage_parity_f128() {
  let ops = parity_operands(F128, 61_128);
  check_storage_parity!(nan, s_u128, U15, U112, Ieee, u128, u128, &ops);
  check_storage_parity!(nan, s_u8_16, U15, U112, Ieee, u128, [u8; 16], &ops);
  check_storage_parity!(nan, s_u16_8, U15, U112, Ieee, u128, [u16; 8], &ops);
  check_storage_parity!(nan, s_u32_4, U15, U112, Ieee, u128, [u32; 4], &ops);
  check_storage_parity!(nan, s_u64_2, U15, U112, Ieee, u128, [u64; 2], &ops);
  check_storage_parity!(nan, s_u128_1, U15, U112, Ieee, u128, [u128; 1], &ops);
  check_storage_parity!(nan, s_u64_3, U15, U112, Ieee, u128, [u64; 3], &ops);
}
