//! Tests for float division (`div_round`, `recip`, `/`, `/=`), remainders, square root, powers of
//! two, and their [`FloatNan`] implementations.

use rustc_apfloat::{Float as _, ieee};
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, MINI, Mini, Model, StoragePattern,
  arithmetic::{Line, MODEL_ONLY_MODES, OTHER_MODES, is_nearest, parity_pairs, searched},
  convert::APFLOAT_MODES,
  exact,
};
use crate::{
  BinaryFloat, Float, FloatLayout, FloatNan, Ieee, NanEncoding, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, floats::Words, tier},
  float::{format::Spec, word},
};

/// Checks every pair of an 8-bit format (thinned in Debug and Miri) in both `word::small` and
/// `word::wide` against the exact integer model.
#[inline(never)]
fn check_8bit_exhaustive<F: Spec>(model: Model) {
  let pair_stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 61,
    Tier::Miri => 4001,
  };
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
        let exp = exact::quotient(model, a128, b128, mode);
        assert_eq!(
          u128::from(word::small::div::<F>(a, b, mode)),
          exp,
          "small div {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        small_pairs += 1;
        assert_eq!(
          word::wide::div::<F>(a128, b128, mode),
          exp,
          "wide div {model:?} a={a:#04x} b={b:#04x} mode={mode:?}"
        );
        wide_pairs += 1;
      }
    }
  }
  if tier().is_full() {
    assert_eq!(small_pairs, 524_288, "small count {model:?}");
    assert_eq!(wide_pairs, 524_288, "wide count {model:?}");
  } else {
    assert!(small_pairs > 0 && small_pairs == wide_pairs);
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

/// Checks every non-NaN pair of a 16-bit format (random sample in Debug/Miri) for division in
/// `HalfEven`.
#[inline(never)]
fn check_16bit_div_half_even(
  model: Model,
  expected_full_pairs: u64,
  seed: u64,
  div: fn(u16, u16) -> u16,
) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let non_nan = Line::non_nan(model);
  if tier().is_full() {
    let mut count = 0u64;
    for &a in &non_nan {
      let da = decoded[usize::from(a)];
      for &b in &non_nan {
        let got = div(a, b);
        let exact = da / decoded[usize::from(b)];
        assert!(
          is_nearest(model, &line, got, exact),
          "{model:?} div HalfEven a={a:#06x} b={b:#06x} got={got:#06x} exact={exact:?}"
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
      let got = div(a, b);
      let exact = decoded[usize::from(a)] / decoded[usize::from(b)];
      assert!(
        is_nearest(model, &line, got, exact),
        "{model:?} div HalfEven a={a:#06x} b={b:#06x} got={got:#06x} exact={exact:?}"
      );
    }
  }
}

#[test]
fn sweep_f16_div_half_even() {
  check_16bit_div_half_even(F16, 4_030_980_100, 31_01, |a, b| {
    aliases::f16::from_bits(a)
      .div_round(&aliases::f16::from_bits(b), RoundingMode::HalfEven)
      .to_bits()
  });
}

#[test]
fn sweep_bf16_div_half_even() {
  check_16bit_div_half_even(BF16, 4_261_739_524, 31_02, |a, b| {
    bf16::from_bits(a)
      .div_round(&bf16::from_bits(b), RoundingMode::HalfEven)
      .to_bits()
  });
}

/// Checks random finite nonzero-quotient pairs of a 16-bit format across the other seven modes by
/// binary search in `Line`, using `f64::mul_add` for the exact remainder sign.
#[inline(never)]
fn check_16bit_div_other_modes(model: Model, seed: u64, div: fn(u16, u16, RoundingMode) -> u16) {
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
    let (da, db) = (decoded[usize::from(a)], decoded[usize::from(b)]);
    let s = da / db;
    if s == 0.0 || !s.is_finite() {
      continue;
    }
    let rem = f64::mul_add(-s, db, da);
    let t = if rem == 0.0 {
      0.0
    } else if (rem > 0.0) == (db > 0.0) {
      1.0
    } else {
      -1.0
    };
    for mode in OTHER_MODES {
      let got = u128::from(div(a, b, mode));
      let exp = searched(model, &line, s, t, mode);
      assert_eq!(
        got, exp,
        "{model:?} div a={a:#06x} b={b:#06x} mode={mode:?} s={s:?} t={t:?}"
      );
    }
    checked += 1;
  }
}

#[test]
fn f16_div_other_modes() {
  check_16bit_div_other_modes(F16, 32_01, |a, b, m| {
    aliases::f16::from_bits(a)
      .div_round(&aliases::f16::from_bits(b), m)
      .to_bits()
  });
}

#[test]
fn bf16_div_other_modes() {
  check_16bit_div_other_modes(BF16, 32_02, |a, b, m| {
    bf16::from_bits(a)
      .div_round(&bf16::from_bits(b), m)
      .to_bits()
  });
}

/// Checks `recip` on every encoding of a 16-bit format (thinned in Debug and Miri).
#[inline(never)]
fn check_16bit_recip(model: Model, one: u128, recip: fn(u16) -> u16) {
  let stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 7,
    Tier::Miri => 521,
  };
  for bits in (0u32..65_536).step_by(stride) {
    let got = u128::from(recip(bits as u16));
    let exp = exact::quotient(model, one, u128::from(bits), RoundingMode::HalfEven);
    assert_eq!(got, exp, "{model:?} recip a={bits:#06x}");
  }
}

#[test]
fn f16_and_bf16_recip() {
  check_16bit_recip(F16, u128::from(aliases::f16::ONE.to_bits()), |a| {
    aliases::f16::from_bits(a).recip().to_bits()
  });
  check_16bit_recip(BF16, u128::from(bf16::ONE.to_bits()), |a| {
    bf16::from_bits(a).recip().to_bits()
  });
}

/// Draws a pair of encodings for `f32`, `f64`, `f80` or `f128` for division: every third pair
/// places the quotient exponent near `emax`, `emin` or `quantum`, one in ten constructs an exact
/// quotient `a = b * q` for a small odd `q`, and occasional pairs include zeros, infinities, NaNs
/// and (for `X87`) unsupported encodings.
fn div_pair(words: &mut Words, model: Model, i: usize) -> (u128, u128) {
  let exp_max = (1i32 << model.exp_bits) - 1;
  let p = model.precision();
  let sign_bit = 1u128 << (model.bits() - 1);
  let sig_mask = u128::MAX >> (128 - model.sig_bits);

  if i % 10 == 5 {
    let q_bits = (words.next() % 5) as u32 + 1;
    let q_low_mask = (1u128 << (q_bits - 1)) - 1;
    let q = (1u128 << (q_bits - 1)) | (u128::from(words.next()) & q_low_mask) | 1;
    let b_bits = p - q_bits;
    let b_low_mask = (1u128 << (b_bits - 1)) - 1;
    let b_raw = (u128::from(words.next()) << 64) | u128::from(words.next());
    let b_sig = (1u128 << (b_bits - 1)) | (b_raw & b_low_mask);
    let a_sig = b_sig * q;
    let b_full = b_sig << (p - b_bits);
    let a_len = u128::BITS - a_sig.leading_zeros();
    let a_full = a_sig << (p - a_len);
    let exp_b = (words.next() % (exp_max as u64 - 1)) as i32 + 1;
    let exp_a = (words.next() % (exp_max as u64 - 1)) as i32 + 1;
    let sign_a = if words.next() & 1 == 1 { sign_bit } else { 0 };
    let sign_b = if words.next() & 1 == 1 { sign_bit } else { 0 };
    let stored_a = match model.kind {
      Kind::X87 => a_full,
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => a_full & sig_mask,
    };
    let stored_b = match model.kind {
      Kind::X87 => b_full,
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => b_full & sig_mask,
    };
    return (
      sign_a | ((exp_a as u128) << model.sig_bits) | stored_a,
      sign_b | ((exp_b as u128) << model.sig_bits) | stored_b,
    );
  }

  let exp_a = if i.is_multiple_of(4) {
    let r = (words.next() % 8) as i32;
    if r < 4 { r } else { exp_max - (r - 4) }
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let exp_b = if i.is_multiple_of(3) {
    let target = match words.next() % 3 {
      0 => model.emax(),
      1 => model.emin(),
      _ => model.quantum(),
    };
    let jitter = (words.next() % 7) as i32 - 3;
    (exp_a - target + jitter).clamp(0, exp_max)
  } else {
    let pi = p as i32;
    let deltas = [0, 1, -1, 2, 3, 4, pi - 1, pi, pi + 1, pi + 2, pi + 3, -pi];
    let choice = (words.next() % 13) as usize;
    if choice < deltas.len() {
      (exp_a + deltas[choice]).clamp(0, exp_max)
    } else {
      (words.next() % (exp_max as u64 + 1)) as i32
    }
  };
  let draw_sig = |words: &mut Words| -> u128 {
    let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & sig_mask;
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
  let sign_a = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let sign_b = if words.next() & 1 == 1 { sign_bit } else { 0 };
  let a = sign_a | ((exp_a as u128) << model.sig_bits) | sa;
  let b = sign_b | ((exp_b as u128) << model.sig_bits) | sb;
  (a, b)
}

#[inline(never)]
fn check_wide_div<A: rustc_apfloat::Float>(
  model: Model,
  one: u128,
  seed: u64,
  div: fn(u128, u128, RoundingMode) -> u128,
  recip: fn(u128) -> u128,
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
    let (a, b) = div_pair(&mut words, model, i);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    let unsupported = ca.is_unsupported() || cb.is_unsupported();
    if !unsupported {
      let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          div(a, b, mode),
          ap_a.div_r(ap_b, ap_round).value.to_bits(),
          "apfloat div {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
    if i < all_modes_count || unsupported {
      for mode in MODES {
        assert_eq!(
          div(a, b, mode),
          exact::quotient(model, a, b, mode),
          "model div {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
      assert_eq!(
        recip(a),
        exact::quotient(model, one, a, RoundingMode::HalfEven),
        "model recip {model:?} a={a:#x}"
      );
    } else {
      for mode in MODEL_ONLY_MODES {
        assert_eq!(
          div(a, b, mode),
          exact::quotient(model, a, b, mode),
          "model div {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
    }
  }
}

#[test]
fn wide_f80_div() {
  check_wide_div::<ieee::X87DoubleExtended>(
    F80,
    f80::ONE.to_bits(),
    81_01,
    |a, b, m| f80::from_bits(a).div_round(&f80::from_bits(b), m).to_bits(),
    |a| f80::from_bits(a).recip().to_bits(),
  );
}

#[test]
fn wide_f128_div() {
  check_wide_div::<ieee::Quad>(
    F128,
    aliases::f128::ONE.to_bits(),
    129_01,
    |a, b, m| {
      aliases::f128::from_bits(a)
        .div_round(&aliases::f128::from_bits(b), m)
        .to_bits()
    },
    |a| aliases::f128::from_bits(a).recip().to_bits(),
  );
}

#[test]
fn native_f32_div() {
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
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(33_01);
  for i in 0..hw_count {
    let (a, b) = div_pair(&mut words, F32, i);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let hw_div = x / y;
    if !hw_div.is_nan() {
      assert_eq!(
        FloatNan::div_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_div.to_bits(),
        "f32 hw div a={a:#010x} b={b:#010x}"
      );
    }
    let hw_recip = 1.0_f32 / x;
    if !hw_recip.is_nan() {
      assert_eq!(
        FloatNan::recip(&x).to_bits(),
        hw_recip.to_bits(),
        "f32 hw recip a={a:#010x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = div_pair(&mut words, F32, i);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let (ap_a, ap_b) = (ieee::Single::from_bits(a), ieee::Single::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::div_round(&x, &y, mode).to_bits()),
        ap_a.div_r(ap_b, ap_round).value.to_bits(),
        "f32 apfloat div a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
  }

  let one = u128::from(1.0_f32.to_bits());
  for i in 0..model_count {
    let (a, b) = div_pair(&mut words, F32, i);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::div_round(&x, &y, mode).to_bits()),
        exact::quotient(F32, a, b, mode),
        "f32 model div a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::recip(&x).to_bits()),
      exact::quotient(F32, one, a, RoundingMode::HalfEven),
      "f32 model recip a={a:#010x}"
    );
  }
}

#[test]
fn native_f64_div() {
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
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(65_01);
  for i in 0..hw_count {
    let (a, b) = div_pair(&mut words, F64, i);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let hw_div = x / y;
    if !hw_div.is_nan() {
      assert_eq!(
        FloatNan::div_round(&x, &y, RoundingMode::HalfEven).to_bits(),
        hw_div.to_bits(),
        "f64 hw div a={a:#018x} b={b:#018x}"
      );
    }
    let hw_recip = 1.0_f64 / x;
    if !hw_recip.is_nan() {
      assert_eq!(
        FloatNan::recip(&x).to_bits(),
        hw_recip.to_bits(),
        "f64 hw recip a={a:#018x}"
      );
    }
  }

  for i in 0..ap_count {
    let (a, b) = div_pair(&mut words, F64, i);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let (ap_a, ap_b) = (ieee::Double::from_bits(a), ieee::Double::from_bits(b));
    for (mode, ap_round) in APFLOAT_MODES {
      assert_eq!(
        u128::from(FloatNan::div_round(&x, &y, mode).to_bits()),
        ap_a.div_r(ap_b, ap_round).value.to_bits(),
        "f64 apfloat div a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
  }

  let one = u128::from(1.0_f64.to_bits());
  for i in 0..model_count {
    let (a, b) = div_pair(&mut words, F64, i);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::div_round(&x, &y, mode).to_bits()),
        exact::quotient(F64, a, b, mode),
        "f64 model div a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::recip(&x).to_bits()),
      exact::quotient(F64, one, a, RoundingMode::HalfEven),
      "f64 model recip a={a:#018x}"
    );
  }
}

/// Checks a slice of `(a, b, [8 mode results])` division rows in default storage, one array
/// storage, and through the exact model.
#[inline(never)]
fn check_div_golden_rows<D, A>(model: Model, rows: &[(u128, u128, [u128; 8])])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, b, expected) in rows {
    let (da, db) = (
      D::from_bits(D::Repr::from_u128(a)),
      D::from_bits(D::Repr::from_u128(b)),
    );
    let (aa, ab) = (
      A::from_bits(A::Repr::from_u128(a)),
      A::from_bits(A::Repr::from_u128(b)),
    );
    for (mode, exp) in MODES.into_iter().zip(expected) {
      assert_eq!(
        da.div_round(&db, mode).to_bits().to_u128(),
        exp,
        "default {model:?} div a={a:#x} b={b:#x} {mode:?}"
      );
      assert_eq!(
        aa.div_round(&ab, mode).to_bits().to_u128(),
        exp,
        "array {model:?} div a={a:#x} b={b:#x} {mode:?}"
      );
      assert_eq!(
        exact::quotient(model, a, b, mode),
        exp,
        "model {model:?} div a={a:#x} b={b:#x} {mode:?}"
      );
    }
  }
}

#[test]
fn special_and_golden_quotients() {
  check_div_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      // Special operands, the same in every mode.
      (0x4000, 0x0000, [0x7c00; 8]),
      (0x4000, 0x8000, [0xfc00; 8]),
      (0x0000, 0x8000, [0x7e00; 8]),
      (0x7c00, 0x7c00, [0x7e00; 8]),
      (0xfc00, 0x0000, [0xfc00; 8]),
      (0x7c00, 0xc000, [0xfc00; 8]),
      (0x4000, 0xfc00, [0x8000; 8]),
      (0x8000, 0x4000, [0x8000; 8]),
      (0x7c01, 0xfe02, [0x7e01; 8]),
      (0x0000, 0xfe02, [0xfe02; 8]),
      // Golden quotients.
      (
        0x3c00,
        0x4200,
        [
          0x3556, 0x3555, 0x3556, 0x3555, 0x3555, 0x3555, 0x3555, 0x3555,
        ],
      ),
      (
        0xc000,
        0x4200,
        [
          0xb956, 0xb955, 0xb955, 0xb956, 0xb955, 0xb955, 0xb955, 0xb955,
        ],
      ),
      (
        0x3c00,
        0x4900,
        [
          0x2e67, 0x2e66, 0x2e67, 0x2e66, 0x2e66, 0x2e66, 0x2e66, 0x2e67,
        ],
      ),
      (
        0x7bff,
        0x3800,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
        ],
      ),
      (
        0x7bff,
        0x3bff,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
        ],
      ),
      (
        0x0400,
        0x6800,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0x0003,
        0x4000,
        [
          0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001,
        ],
      ),
      (
        0x0005,
        0x4000,
        [
          0x0003, 0x0002, 0x0003, 0x0002, 0x0003, 0x0002, 0x0002, 0x0003,
        ],
      ),
      (
        0x0001,
        0x7bff,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (0x3c01, 0x3c00, [0x3c01; 8]),
      (0x03ff, 0x3bfe, [0x0400; 8]),
    ],
  );
  check_div_golden_rows::<bf16, Float<U8, U7, Ieee, [u8; 2]>>(
    BF16,
    &[
      (
        0x3f80,
        0x4040,
        [
          0x3eab, 0x3eaa, 0x3eab, 0x3eaa, 0x3eab, 0x3eab, 0x3eab, 0x3eab,
        ],
      ),
      (
        0x7f00,
        0x0001,
        [
          0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f,
        ],
      ),
      (
        0x0001,
        0x7f00,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0x00ff,
        0x4000,
        [
          0x0080, 0x007f, 0x0080, 0x007f, 0x0080, 0x007f, 0x0080, 0x007f,
        ],
      ),
    ],
  );
  check_div_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (0x40, 0x00, [0x7f; 8]),
      (0xc0, 0x00, [0xff; 8]),
      (0x00, 0x80, [0x7f; 8]),
      (0x38, 0x44, [0x2b, 0x2a, 0x2b, 0x2a, 0x2b, 0x2b, 0x2b, 0x2b]),
      (0x7e, 0x30, [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e]),
      (0xfe, 0x37, [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xfe]),
      (0x5f, 0x18, [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e]),
      (0x01, 0x40, [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01]),
    ],
  );
  check_div_golden_rows::<f8e5m2, Float<U5, U2, Ieee, [u8; 1]>>(
    F8E5M2,
    &[
      (0x3c, 0x42, [0x36, 0x35, 0x36, 0x35, 0x35, 0x35, 0x35, 0x35]),
      (0x7b, 0x3b, [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7c, 0x7c, 0x7b]),
    ],
  );
  check_div_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        0x3fff_0000_0000_0000_0000,
        0xffff_c000_0000_0000_0001,
        [0x7fff_c000_0000_0000_0000; 8],
      ),
      (
        0x3fff_8000_0000_0000_0000,
        0x0000_0000_0000_0000_0000,
        [0x7fff_8000_0000_0000_0000; 8],
      ),
      (
        0x0000_8000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        [0x0001_8000_0000_0000_0000; 8],
      ),
      (
        0x3fff_8000_0000_0000_0000,
        0x4000_c000_0000_0000_0000,
        [
          0x3ffd_aaaa_aaaa_aaaa_aaab,
          0x3ffd_aaaa_aaaa_aaaa_aaaa,
          0x3ffd_aaaa_aaaa_aaaa_aaab,
          0x3ffd_aaaa_aaaa_aaaa_aaaa,
          0x3ffd_aaaa_aaaa_aaaa_aaab,
          0x3ffd_aaaa_aaaa_aaaa_aaab,
          0x3ffd_aaaa_aaaa_aaaa_aaab,
          0x3ffd_aaaa_aaaa_aaaa_aaab,
        ],
      ),
      (
        0x3fff_8000_0000_0000_0001,
        0x3fff_8000_0000_0000_0002,
        [
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0001,
        0x4000_8000_0000_0000_0000,
        [
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0001,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff,
        0x3ffe_ffff_ffff_ffff_ffff,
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
        0x8001_ffff_ffff_ffff_ffff,
        0x4000_8000_0000_0000_0000,
        [
          0x8001_8000_0000_0000_0000,
          0x8000_7fff_ffff_ffff_ffff,
          0x8000_7fff_ffff_ffff_ffff,
          0x8001_8000_0000_0000_0000,
          0x8001_8000_0000_0000_0000,
          0x8000_7fff_ffff_ffff_ffff,
          0x8001_8000_0000_0000_0000,
          0x8000_7fff_ffff_ffff_ffff,
        ],
      ),
    ],
  );
  check_div_golden_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0000,
        0x4000_8000_0000_0000_0000_0000_0000_0000,
        [
          0x3ffd_5555_5555_5555_5555_5555_5555_5556,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
          0x3ffd_5555_5555_5555_5555_5555_5555_5556,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
          0x3ffd_5555_5555_5555_5555_5555_5555_5555,
        ],
      ),
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0001,
        0x3fff_0000_0000_0000_0000_0000_0000_0002,
        [
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        0x4000_0000_0000_0000_0000_0000_0000_0000,
        [
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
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
        0x0001_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0x4000_0000_0000_0000_0000_0000_0000_0000,
        [
          0x0001_0000_0000_0000_0000_0000_0000_0000,
          0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x0001_0000_0000_0000_0000_0000_0000_0000,
          0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x0001_0000_0000_0000_0000_0000_0000_0000,
          0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x0001_0000_0000_0000_0000_0000_0000_0000,
          0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
    ],
  );
}

#[test]
fn const_evaluation() {
  const THREE: aliases::f16 = aliases::f16::from_bits(0x4200);
  const DIV_CONST: aliases::f16 = aliases::f16::ONE.div_round(&THREE, RoundingMode::Up);
  const RECIP_CONST: aliases::f16 = THREE.recip();

  assert_eq!(DIV_CONST.to_bits(), 0x3556);
  assert_eq!(RECIP_CONST.to_bits(), 0x3555);
}

/// Checks `/`, `/=` (every value/reference form) and confirms `+`, `-` and `*` still match the
/// exact model under `HalfEven`.
#[inline(never)]
fn check_operators<E, M, C, R>(model: Model, seed: u64)
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  type F<E, M, C, R> = Float<E, M, C, R>;
  let mask = u128::MAX >> (128 - model.bits());
  let pair_count = if tier().is_miri() { 8usize } else { 64 };
  let mut words = Words::new(seed);
  let draw = |words: &mut Words| -> u128 {
    ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask
  };

  for _ in 0..pair_count {
    let (pa, pb) = (draw(&mut words), draw(&mut words));
    let a = <F<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pa));
    let b = <F<E, M, C, R> as BinaryFloat>::from_bits(R::from_u128(pb));

    let exp_div = exact::quotient(model, pa, pb, RoundingMode::HalfEven);
    assert_eq!((a / b).to_bits().to_u128(), exp_div);
    assert_eq!((a / &b).to_bits().to_u128(), exp_div);
    assert_eq!((&a / b).to_bits().to_u128(), exp_div);
    assert_eq!((&a / &b).to_bits().to_u128(), exp_div);
    let mut acc = a;
    acc /= b;
    assert_eq!(acc.to_bits().to_u128(), exp_div);
    let mut acc_ref = a;
    acc_ref /= &b;
    assert_eq!(acc_ref.to_bits().to_u128(), exp_div);

    assert_eq!(
      (a + b).to_bits().to_u128(),
      exact::sum(model, pa, pb, false, 0, RoundingMode::HalfEven)
    );
    assert_eq!(
      (a - b).to_bits().to_u128(),
      exact::sum(model, pa, pb, true, 0, RoundingMode::HalfEven)
    );
    assert_eq!(
      (a * b).to_bits().to_u128(),
      exact::product(model, pa, pb, RoundingMode::HalfEven)
    );
  }
}

#[test]
fn operators() {
  check_operators::<U5, U10, Ieee, u16>(F16, 34_01);
  check_operators::<U4, U3, NanOnly, u8>(F8E4M3, 34_02);
  check_operators::<U15, U112, Ieee, u128>(F128, 34_03);
  check_operators::<U15, U64, X87, [u32; 3]>(F80, 34_04);
}

struct InherentDivOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  div_round: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  recip: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
}

macro_rules! inherent_div_ops {
  ($ty:ty) => {
    InherentDivOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      div_round: <$ty>::div_round,
      recip: <$ty>::recip,
    }
  };
}

/// Checks parity between an arbitrary storage `R` and the default storage `D` on 64 pairs under
/// `HalfEven` and `Up05`.
#[inline(never)]
fn check_storage_parity<E, M, C, R, D>(pairs: &[(u128, u128)], ops: &InherentDivOps<E, M, C, R>)
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R> + FloatLayout<D>,
  R: StoragePattern,
  D: StoragePattern,
{
  for &(pa, pb) in pairs {
    let (ra, rb) = (
      (ops.from_bits)(R::from_u128(pa)),
      (ops.from_bits)(R::from_u128(pb)),
    );
    let (da, db) = (
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pa)),
      <Float<E, M, C, D> as BinaryFloat>::from_bits(D::from_u128(pb)),
    );
    for mode in [RoundingMode::HalfEven, RoundingMode::Up05] {
      assert_eq!(
        (ops.to_bits)(&(ops.div_round)(&ra, &rb, mode)).to_u128(),
        FloatNan::div_round(&da, &db, mode).to_bits().to_u128()
      );
    }
    assert_eq!(
      (ops.to_bits)(&(ops.recip)(&ra)).to_u128(),
      FloatNan::recip(&da).to_bits().to_u128()
    );
  }
}

macro_rules! check_storage_div {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $d:ty, $pairs:expr) => {
    #[inline(never)]
    fn $fn_name(pairs: &[(u128, u128)]) {
      let ops = inherent_div_ops!(Float<$e, $m, $c, $r>);
      check_storage_parity::<$e, $m, $c, $r, $d>(pairs, &ops);
    }
    $fn_name($pairs);
  };
}

#[test]
fn storage_parity_f16() {
  let pairs = parity_pairs(F16, 35_01);
  check_storage_div!(s_u16, U5, U10, Ieee, u16, u16, &pairs);
  check_storage_div!(s_u32, U5, U10, Ieee, u32, u16, &pairs);
  check_storage_div!(s_u128, U5, U10, Ieee, u128, u16, &pairs);
  check_storage_div!(s_u8_2, U5, U10, Ieee, [u8; 2], u16, &pairs);
  check_storage_div!(s_u8_3, U5, U10, Ieee, [u8; 3], u16, &pairs);
  check_storage_div!(s_u16_1, U5, U10, Ieee, [u16; 1], u16, &pairs);
  check_storage_div!(s_u64_1, U5, U10, Ieee, [u64; 1], u16, &pairs);
  check_storage_div!(s_u128_1, U5, U10, Ieee, [u128; 1], u16, &pairs);
}

#[test]
fn storage_parity_bf16() {
  let pairs = parity_pairs(BF16, 35_02);
  check_storage_div!(s_u16, U8, U7, Ieee, u16, u16, &pairs);
  check_storage_div!(s_u32, U8, U7, Ieee, u32, u16, &pairs);
  check_storage_div!(s_u8_2, U8, U7, Ieee, [u8; 2], u16, &pairs);
  check_storage_div!(s_u8_3, U8, U7, Ieee, [u8; 3], u16, &pairs);
  check_storage_div!(s_u16_1, U8, U7, Ieee, [u16; 1], u16, &pairs);
  check_storage_div!(s_u64_1, U8, U7, Ieee, [u64; 1], u16, &pairs);
  check_storage_div!(s_u128_1, U8, U7, Ieee, [u128; 1], u16, &pairs);
}

#[test]
fn storage_parity_f8e4m3() {
  let pairs = parity_pairs(F8E4M3, 35_03);
  check_storage_div!(s_u8, U4, U3, NanOnly, u8, u8, &pairs);
  check_storage_div!(s_u32, U4, U3, NanOnly, u32, u8, &pairs);
  check_storage_div!(s_u8_1, U4, U3, NanOnly, [u8; 1], u8, &pairs);
  check_storage_div!(s_u8_2, U4, U3, NanOnly, [u8; 2], u8, &pairs);
  check_storage_div!(s_u16_1, U4, U3, NanOnly, [u16; 1], u8, &pairs);
  check_storage_div!(s_u64_1, U4, U3, NanOnly, [u64; 1], u8, &pairs);
  check_storage_div!(s_u128_1, U4, U3, NanOnly, [u128; 1], u8, &pairs);
}

#[test]
fn storage_parity_f8e5m2() {
  let pairs = parity_pairs(F8E5M2, 35_04);
  check_storage_div!(s_u8, U5, U2, Ieee, u8, u8, &pairs);
  check_storage_div!(s_u32, U5, U2, Ieee, u32, u8, &pairs);
  check_storage_div!(s_u8_1, U5, U2, Ieee, [u8; 1], u8, &pairs);
  check_storage_div!(s_u8_2, U5, U2, Ieee, [u8; 2], u8, &pairs);
  check_storage_div!(s_u16_1, U5, U2, Ieee, [u16; 1], u8, &pairs);
  check_storage_div!(s_u64_1, U5, U2, Ieee, [u64; 1], u8, &pairs);
  check_storage_div!(s_u128_1, U5, U2, Ieee, [u128; 1], u8, &pairs);
}

#[test]
fn storage_parity_f80() {
  let pairs = parity_pairs(F80, 35_05);
  check_storage_div!(s_u128, U15, U64, X87, u128, u128, &pairs);
  check_storage_div!(s_u8_10, U15, U64, X87, [u8; 10], u128, &pairs);
  check_storage_div!(s_u16_5, U15, U64, X87, [u16; 5], u128, &pairs);
  check_storage_div!(s_u32_3, U15, U64, X87, [u32; 3], u128, &pairs);
  check_storage_div!(s_u64_2, U15, U64, X87, [u64; 2], u128, &pairs);
  check_storage_div!(s_u128_1, U15, U64, X87, [u128; 1], u128, &pairs);
  check_storage_div!(s_u64_3, U15, U64, X87, [u64; 3], u128, &pairs);
}

#[test]
fn storage_parity_f128() {
  let pairs = parity_pairs(F128, 35_06);
  check_storage_div!(s_u128, U15, U112, Ieee, u128, u128, &pairs);
  check_storage_div!(s_u8_16, U15, U112, Ieee, [u8; 16], u128, &pairs);
  check_storage_div!(s_u16_8, U15, U112, Ieee, [u16; 8], u128, &pairs);
  check_storage_div!(s_u32_4, U15, U112, Ieee, [u32; 4], u128, &pairs);
  check_storage_div!(s_u64_2, U15, U112, Ieee, [u64; 2], u128, &pairs);
  check_storage_div!(s_u128_1, U15, U112, Ieee, [u128; 1], u128, &pairs);
  check_storage_div!(s_u64_3, U15, U112, Ieee, [u64; 3], u128, &pairs);
}

#[inline(never)]
fn check_nan_trait_vs_inherent<E, M, C, R>(ops: &InherentDivOps<E, M, C, R>, pairs: &[(u128, u128)])
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn run<T: FloatNan<Repr = R>, E, M, C, R>(
    ops: &InherentDivOps<E, M, C, R>,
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
          ta.div_round(&tb, mode).to_bits(),
          (ops.to_bits)(&(ops.div_round)(&ia, &ib, mode))
        );
      }
      assert_eq!(ta.recip().to_bits(), (ops.to_bits)(&(ops.recip)(&ia)));
    }
  }

  run::<Float<E, M, C, R>, E, M, C, R>(ops, pairs);
}

#[test]
fn float_nan_trait_matches_inherent() {
  let p16 = parity_pairs(F16, 36_01);
  check_nan_trait_vs_inherent(&inherent_div_ops!(aliases::f16), &p16);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U5, U10, Ieee, [u8; 2]>), &p16);

  let pbf = parity_pairs(BF16, 36_02);
  check_nan_trait_vs_inherent(&inherent_div_ops!(bf16), &pbf);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U8, U7, Ieee, [u8; 2]>), &pbf);

  let pe4 = parity_pairs(F8E4M3, 36_03);
  check_nan_trait_vs_inherent(&inherent_div_ops!(f8e4m3), &pe4);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U4, U3, NanOnly, [u8; 1]>), &pe4);

  let pe5 = parity_pairs(F8E5M2, 36_04);
  check_nan_trait_vs_inherent(&inherent_div_ops!(f8e5m2), &pe5);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U5, U2, Ieee, [u8; 1]>), &pe5);

  let p80 = parity_pairs(F80, 36_05);
  check_nan_trait_vs_inherent(&inherent_div_ops!(f80), &p80);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U15, U64, X87, [u8; 10]>), &p80);

  let p128 = parity_pairs(F128, 36_06);
  check_nan_trait_vs_inherent(&inherent_div_ops!(aliases::f128), &p128);
  check_nan_trait_vs_inherent(&inherent_div_ops!(Float<U15, U112, Ieee, [u64; 2]>), &p128);
}

#[test]
fn generic_float_nan_mean() {
  fn mean<T: FloatNan>(values: &[T], count: T) -> T {
    values.iter().copied().sum::<T>() / count
  }

  let f16_vals = [
    aliases::f16::from_bits(0x4000), // 2
    aliases::f16::from_bits(0x4400), // 4
    aliases::f16::from_bits(0x4600), // 6
  ];
  assert_eq!(
    mean(&f16_vals, aliases::f16::from_bits(0x4200)).to_bits(),
    0x4400
  );

  let f80_vals = [f80::from_f64(1.0), f80::from_f64(2.0), f80::from_f64(4.0)];
  let f80_sum = f80_vals.iter().fold(f80::NEG_ZERO.to_bits(), |acc, v| {
    exact::sum(F80, acc, v.to_bits(), false, 0, RoundingMode::HalfEven)
  });
  assert_eq!(
    mean(&f80_vals, f80::from_f64(3.0)).to_bits(),
    exact::quotient(
      F80,
      f80_sum,
      f80::from_f64(3.0).to_bits(),
      RoundingMode::HalfEven
    )
  );

  let f32_vals = [1.0_f32, 2.0, 4.0];
  assert_eq!(
    mean(&f32_vals, 3.0_f32).to_bits(),
    (7.0_f32 / 3.0_f32).to_bits()
  );
}
