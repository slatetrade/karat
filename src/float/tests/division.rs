//! Tests for float division (`div_round`, `recip`, `/`, `/=`), remainders (`rem`, `remainder`,
//! `div_euclid`, `rem_euclid`, `%`, `%=`), square root (`sqrt_round`, `sqrt`), powers of two
//! (`scalbn_round`, `scalbn`, `ilogb`, `frexp`), and their [`FloatNan`] implementations.

use num_bigint::BigInt;
use rustc_apfloat::{Float as _, IEK_INF, IEK_NAN, IEK_ZERO, ieee};
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Kind, MINI, Mini, Model, StoragePattern,
  arithmetic::{Line, MODEL_ONLY_MODES, OTHER_MODES, is_nearest, parity_pairs, searched},
  convert::APFLOAT_MODES,
  exact::{self, Exact},
};
use crate::{
  BinaryFloat, Float, FloatLayout, FloatNan, Ieee, NanEncoding, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, floats::Words, tier},
  float::{
    format::{Binary32, Binary64, Spec},
    word,
  },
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
        let exp = exact::quotient(model, a128, b128, mode).bits;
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

      let exp_rem = exact::residue(model, a128, b128, false).bits;
      assert_eq!(
        u128::from(word::small::rem::<F>(a, b)),
        exp_rem,
        "small rem {model:?} a={a:#04x} b={b:#04x}"
      );
      small_pairs += 1;
      assert_eq!(
        word::wide::rem::<F>(a128, b128),
        exp_rem,
        "wide rem {model:?} a={a:#04x} b={b:#04x}"
      );
      wide_pairs += 1;

      let exp_remainder = exact::residue(model, a128, b128, true).bits;
      assert_eq!(
        u128::from(word::small::remainder::<F>(a, b)),
        exp_remainder,
        "small remainder {model:?} a={a:#04x} b={b:#04x}"
      );
      small_pairs += 1;
      assert_eq!(
        word::wide::remainder::<F>(a128, b128),
        exp_remainder,
        "wide remainder {model:?} a={a:#04x} b={b:#04x}"
      );
      wide_pairs += 1;

      let (exp_div_euclid, exp_rem_euclid) = exact::euclid(model, a128, b128);
      assert_eq!(
        u128::from(word::small::div_euclid::<F>(a, b)),
        exp_div_euclid,
        "small div_euclid {model:?} a={a:#04x} b={b:#04x}"
      );
      small_pairs += 1;
      assert_eq!(
        word::wide::div_euclid::<F>(a128, b128),
        exp_div_euclid,
        "wide div_euclid {model:?} a={a:#04x} b={b:#04x}"
      );
      wide_pairs += 1;

      assert_eq!(
        u128::from(word::small::rem_euclid::<F>(a, b)),
        exp_rem_euclid,
        "small rem_euclid {model:?} a={a:#04x} b={b:#04x}"
      );
      small_pairs += 1;
      assert_eq!(
        word::wide::rem_euclid::<F>(a128, b128),
        exp_rem_euclid,
        "wide rem_euclid {model:?} a={a:#04x} b={b:#04x}"
      );
      wide_pairs += 1;
    }
  }
  if tier().is_full() {
    assert_eq!(small_pairs, 786_432, "small count {model:?}");
    assert_eq!(wide_pairs, 786_432, "wide count {model:?}");
  } else {
    assert!(small_pairs > 0 && small_pairs == wide_pairs);
  }

  let val_stride = if tier().is_miri() { 37usize } else { 1 };
  let extra_exps = [i32::MIN, -65_536, 65_535, i32::MAX];
  for a in (0u32..256).step_by(val_stride) {
    let a128 = u128::from(a);
    for mode in MODES {
      let exp = exact::root(model, a128, mode).bits;
      assert_eq!(
        u128::from(word::small::sqrt::<F>(a, mode)),
        exp,
        "small sqrt {model:?} a={a:#04x} mode={mode:?}"
      );
      assert_eq!(
        word::wide::sqrt::<F>(a128, mode),
        exp,
        "wide sqrt {model:?} a={a:#04x} mode={mode:?}"
      );
    }
    for n in (-24..=24).chain(extra_exps) {
      for mode in MODES {
        let exp = exact::scaled(model, a128, n, mode).bits;
        assert_eq!(
          u128::from(word::small::scalbn::<F>(a, n, mode)),
          exp,
          "small scalbn {model:?} a={a:#04x} n={n} mode={mode:?}"
        );
        assert_eq!(
          word::wide::scalbn::<F>(a128, n, mode),
          exp,
          "wide scalbn {model:?} a={a:#04x} n={n} mode={mode:?}"
        );
      }
    }
    let exp_log = exact::ilogb(model, a128);
    assert_eq!(
      word::small::ilogb::<F>(a),
      exp_log,
      "small ilogb {model:?} a={a:#04x}"
    );
    assert_eq!(
      word::wide::ilogb::<F>(a128),
      exp_log,
      "wide ilogb {model:?} a={a:#04x}"
    );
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
    let exp = exact::quotient(model, one, u128::from(bits), RoundingMode::HalfEven).bits;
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

/// Checks `rem`, `remainder`, `div_euclid` and `rem_euclid` on random pairs of a 16-bit format,
/// where every second pair has `b`'s exponent within 30 below `a`'s.
#[inline(never)]
fn check_16bit_rem_and_euclid(
  model: Model,
  seed: u64,
  rem: fn(u16, u16) -> u16,
  remainder: fn(u16, u16) -> u16,
  div_euclid: fn(u16, u16) -> u16,
  rem_euclid: fn(u16, u16) -> u16,
) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let fast_count = match tier() {
    Tier::Full => 1usize << 24,
    Tier::Debug => 1 << 11,
    Tier::Miri => 8,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 16,
    Tier::Debug => 1 << 8,
    Tier::Miri => 4,
  };
  let exp_mask = ((1u16 << model.exp_bits) - 1) << model.sig_bits;
  let mut words = Words::new(seed);
  let draw_pair = |words: &mut Words, idx: usize| -> (u16, u16) {
    let w = words.next();
    let a = w as u16;
    let mut b = (w >> 16) as u16;
    if idx & 1 == 1 {
      let ea = ((a & exp_mask) >> model.sig_bits) as i32;
      let delta = ((w >> 32) % 31) as i32;
      let eb = (ea - delta).max(0) as u16;
      b = (b & !exp_mask) | (eb << model.sig_bits);
    }
    (a, b)
  };

  for idx in 0..fast_count {
    let (a, b) = draw_pair(&mut words, idx);
    let (da, db) = (decoded[usize::from(a)], decoded[usize::from(b)]);
    let got_rem = rem(a, b);
    let got_rem_euclid = rem_euclid(a, b);
    if !da.is_nan() && !db.is_nan() && da.is_finite() && db != 0.0 {
      let r = da % db;
      assert_eq!(
        decoded[usize::from(got_rem)].to_bits(),
        r.to_bits(),
        "{model:?} rem a={a:#06x} b={b:#06x} got={got_rem:#06x} r={r:?}"
      );
      if r < 0.0 {
        assert!(
          is_nearest(model, &line, got_rem_euclid, r + db.abs()),
          "{model:?} rem_euclid a={a:#06x} b={b:#06x} got={got_rem_euclid:#06x} r={r:?}"
        );
      } else {
        assert_eq!(
          decoded[usize::from(got_rem_euclid)].to_bits(),
          r.to_bits(),
          "{model:?} rem_euclid a={a:#06x} b={b:#06x} got={got_rem_euclid:#06x} r={r:?}"
        );
      }
    } else {
      assert_eq!(
        u128::from(got_rem),
        exact::residue(model, u128::from(a), u128::from(b), false).bits,
        "{model:?} special rem a={a:#06x} b={b:#06x}"
      );
      assert_eq!(
        u128::from(got_rem_euclid),
        exact::euclid(model, u128::from(a), u128::from(b)).1,
        "{model:?} special rem_euclid a={a:#06x} b={b:#06x}"
      );
    }
  }

  for idx in 0..model_count {
    let (a, b) = draw_pair(&mut words, idx);
    let (a128, b128) = (u128::from(a), u128::from(b));
    assert_eq!(
      u128::from(remainder(a, b)),
      exact::residue(model, a128, b128, true).bits,
      "{model:?} remainder a={a:#06x} b={b:#06x}"
    );
    assert_eq!(
      u128::from(div_euclid(a, b)),
      exact::euclid(model, a128, b128).0,
      "{model:?} div_euclid a={a:#06x} b={b:#06x}"
    );
  }
}

#[test]
fn f16_rem_and_euclid() {
  check_16bit_rem_and_euclid(
    F16,
    32_11,
    |a, b| aliases::f16::rem(&aliases::f16::from_bits(a), &aliases::f16::from_bits(b)).to_bits(),
    |a, b| {
      aliases::f16::from_bits(a)
        .remainder(&aliases::f16::from_bits(b))
        .to_bits()
    },
    |a, b| {
      aliases::f16::from_bits(a)
        .div_euclid(&aliases::f16::from_bits(b))
        .to_bits()
    },
    |a, b| {
      aliases::f16::from_bits(a)
        .rem_euclid(&aliases::f16::from_bits(b))
        .to_bits()
    },
  );
}

#[test]
fn bf16_rem_and_euclid() {
  check_16bit_rem_and_euclid(
    BF16,
    32_12,
    |a, b| bf16::rem(&bf16::from_bits(a), &bf16::from_bits(b)).to_bits(),
    |a, b| bf16::from_bits(a).remainder(&bf16::from_bits(b)).to_bits(),
    |a, b| bf16::from_bits(a).div_euclid(&bf16::from_bits(b)).to_bits(),
    |a, b| bf16::from_bits(a).rem_euclid(&bf16::from_bits(b)).to_bits(),
  );
}

/// Checks `sqrt_round` across all eight modes against the exact model, and in Debug/Full also
/// `sqrt` on every non-negative non-NaN against `f64::sqrt` via `is_nearest`.
#[inline(never)]
fn check_16bit_sqrt(model: Model, sqrt_round: fn(u16, RoundingMode) -> u16, sqrt: fn(u16) -> u16) {
  let line = Line::new(model);
  let decoded = line.decode_all(model);
  let infinity = model.infinity_bits().expect("format has infinity") as u16;
  let max = model.max_bits() as u16;
  let stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 61,
    Tier::Miri => 4096,
  };
  for a in (0u32..32_768).step_by(stride) {
    let a = a as u16;
    for mode in MODES {
      assert_eq!(
        u128::from(sqrt_round(a, mode)),
        exact::root(model, u128::from(a), mode).bits,
        "{model:?} sqrt a={a:#06x} mode={mode:?}"
      );
    }
  }
  let quiet_bit = 1u16 << (model.sig_bits - 1);
  for neg in [
    0x8000u16,
    0x8001,
    0x8000 | ((model.bias() as u16) << model.sig_bits),
    0x8000 | max,
    0x8000 | infinity,
    0x8000 | (infinity + 1),
    0x8000 | infinity | quiet_bit,
    0xffff,
  ] {
    for mode in MODES {
      assert_eq!(
        u128::from(sqrt_round(neg, mode)),
        exact::root(model, u128::from(neg), mode).bits,
        "{model:?} neg sqrt a={neg:#06x} mode={mode:?}"
      );
    }
  }
  if !tier().is_miri() {
    for a in 0..=infinity {
      let got = sqrt(a);
      let exact = decoded[usize::from(a)].sqrt();
      assert!(
        is_nearest(model, &line, got, exact),
        "{model:?} sqrt HalfEven a={a:#06x} got={got:#06x} exact={exact:?}"
      );
    }
  }
}

#[test]
fn f16_sqrt_all_modes() {
  check_16bit_sqrt(
    F16,
    |a, m| aliases::f16::from_bits(a).sqrt_round(m).to_bits(),
    |a| aliases::f16::from_bits(a).sqrt().to_bits(),
  );
}

#[test]
fn bf16_sqrt_all_modes() {
  check_16bit_sqrt(
    BF16,
    |a, m| bf16::from_bits(a).sqrt_round(m).to_bits(),
    |a| bf16::from_bits(a).sqrt().to_bits(),
  );
}

/// Checks `ilogb` and `frexp` on every encoding of a 16-bit format (thinned in Debug and Miri).
#[inline(never)]
fn check_16bit_ilogb_frexp(
  model: Model,
  ilogb: fn(u16) -> Option<i32>,
  frexp: fn(u16) -> (u16, i32),
) {
  let stride = match tier() {
    Tier::Full => 1usize,
    Tier::Debug => 7,
    Tier::Miri => 521,
  };
  for bits in (0u32..65_536).step_by(stride) {
    let a = bits as u16;
    let a128 = u128::from(bits);
    assert_eq!(
      ilogb(a),
      exact::ilogb(model, a128),
      "{model:?} ilogb {a:#06x}"
    );
    let (got_m, got_e) = frexp(a);
    let (exp_m, exp_e) = exact::frexp(model, a128);
    assert_eq!(
      (u128::from(got_m), got_e),
      (exp_m, exp_e),
      "{model:?} frexp {a:#06x}"
    );
  }
}

#[test]
fn f16_and_bf16_ilogb_frexp() {
  check_16bit_ilogb_frexp(
    F16,
    |a| aliases::f16::from_bits(a).ilogb(),
    |a| {
      let (m, e) = aliases::f16::from_bits(a).frexp();
      (m.to_bits(), e)
    },
  );
  check_16bit_ilogb_frexp(
    BF16,
    |a| bf16::from_bits(a).ilogb(),
    |a| {
      let (m, e) = bf16::from_bits(a).frexp();
      (m.to_bits(), e)
    },
  );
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
          exact::quotient(model, a, b, mode).bits,
          "model div {model:?} a={a:#x} b={b:#x} mode={mode:?}"
        );
      }
      assert_eq!(
        recip(a),
        exact::quotient(model, one, a, RoundingMode::HalfEven).bits,
        "model recip {model:?} a={a:#x}"
      );
    } else {
      for mode in MODEL_ONLY_MODES {
        assert_eq!(
          div(a, b, mode),
          exact::quotient(model, a, b, mode).bits,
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

/// Draws a pair for remainder and Euclidean tests: when `close`, finite-nonzero exponent fields
/// are at most 200 apart; otherwise at any distance.
fn rem_pair(words: &mut Words, model: Model, i: usize, close: bool) -> (u128, u128) {
  let exp_max = (1i32 << model.exp_bits) - 1;
  let sign_bit = 1u128 << (model.bits() - 1);
  let sig_mask = u128::MAX >> (128 - model.sig_bits);

  let exp_a = if i.is_multiple_of(8) {
    let r = (words.next() % 8) as i32;
    if r < 4 { r } else { exp_max - (r - 4) }
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let exp_b = if close {
    match words.next() % 16 {
      0 => exp_a,
      1 => (exp_a + 1).min(exp_max),
      2 => (exp_a - 1).max(0),
      3 => (exp_a + 2).min(exp_max),
      4 => exp_max,
      5 => 0,
      _ => {
        let delta = (words.next() % 201) as i32;
        (exp_a - delta).max(0)
      }
    }
  } else if i.is_multiple_of(4) {
    let r = (words.next() % 8) as i32;
    if r < 4 { r } else { exp_max - (r - 4) }
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let draw_sig = |words: &mut Words, exp: i32| -> u128 {
    if exp == 0 && close && exp_a > 200 {
      return 0;
    }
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
  let mut sa = draw_sig(words, exp_a);
  let mut sb = draw_sig(words, exp_b);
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
fn check_wide_rem_euclid<A: rustc_apfloat::Float>(
  model: Model,
  seed: u64,
  rem: fn(u128, u128) -> u128,
  remainder: fn(u128, u128) -> u128,
  div_euclid: fn(u128, u128) -> u128,
  rem_euclid: fn(u128, u128) -> u128,
) {
  let ap_close = match tier() {
    Tier::Full => 1usize << 17,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let ap_far = match tier() {
    Tier::Full => 64usize,
    Tier::Debug => 4,
    Tier::Miri => 0,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 14,
    Tier::Debug => 1 << 7,
    Tier::Miri => 2,
  };

  let mut words = Words::new(seed);
  for i in 0..ap_close {
    let (a, b) = rem_pair(&mut words, model, i, true);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    if ca.is_unsupported() || cb.is_unsupported() {
      continue;
    }
    let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));
    assert_eq!(
      rem(a, b),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "apfloat c_fmod {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      remainder(a, b),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "apfloat ieee_rem {model:?} a={a:#x} b={b:#x}"
    );
  }
  for i in 0..ap_far {
    let (a, b) = rem_pair(&mut words, model, i, false);
    let (ca, _) = model.decode(a);
    let (cb, _) = model.decode(b);
    if ca.is_unsupported() || cb.is_unsupported() {
      continue;
    }
    let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));
    assert_eq!(
      rem(a, b),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "apfloat far c_fmod {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      remainder(a, b),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "apfloat far ieee_rem {model:?} a={a:#x} b={b:#x}"
    );
  }
  for i in 0..model_count {
    let (a, b) = rem_pair(&mut words, model, i, i & 1 == 0);
    assert_eq!(
      rem(a, b),
      exact::residue(model, a, b, false).bits,
      "model rem {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      remainder(a, b),
      exact::residue(model, a, b, true).bits,
      "model remainder {model:?} a={a:#x} b={b:#x}"
    );
    let (exp_div, exp_rem) = exact::euclid(model, a, b);
    assert_eq!(
      div_euclid(a, b),
      exp_div,
      "model div_euclid {model:?} a={a:#x} b={b:#x}"
    );
    assert_eq!(
      rem_euclid(a, b),
      exp_rem,
      "model rem_euclid {model:?} a={a:#x} b={b:#x}"
    );
  }
}

#[test]
fn wide_f80_rem_euclid() {
  check_wide_rem_euclid::<ieee::X87DoubleExtended>(
    F80,
    81_02,
    |a, b| f80::rem(&f80::from_bits(a), &f80::from_bits(b)).to_bits(),
    |a, b| f80::from_bits(a).remainder(&f80::from_bits(b)).to_bits(),
    |a, b| f80::from_bits(a).div_euclid(&f80::from_bits(b)).to_bits(),
    |a, b| f80::from_bits(a).rem_euclid(&f80::from_bits(b)).to_bits(),
  );
}

#[test]
fn wide_f128_rem_euclid() {
  check_wide_rem_euclid::<ieee::Quad>(
    F128,
    129_02,
    |a, b| aliases::f128::rem(&aliases::f128::from_bits(a), &aliases::f128::from_bits(b)).to_bits(),
    |a, b| {
      aliases::f128::from_bits(a)
        .remainder(&aliases::f128::from_bits(b))
        .to_bits()
    },
    |a, b| {
      aliases::f128::from_bits(a)
        .div_euclid(&aliases::f128::from_bits(b))
        .to_bits()
    },
    |a, b| {
      aliases::f128::from_bits(a)
        .rem_euclid(&aliases::f128::from_bits(b))
        .to_bits()
    },
  );
}

/// The canonical positive bit pattern immediately above `b`, a finite one: infinity after the largest
/// number.
pub(super) fn next_canonical(model: Model, b: u128) -> u128 {
  match model.kind {
    Kind::X87 => {
      let sig_mask = u128::MAX >> (128 - model.sig_bits);
      let j = 1u128 << (model.sig_bits - 1);
      if b == j - 1 {
        (1u128 << model.sig_bits) | j
      } else if (b & sig_mask) == sig_mask {
        let exp = (b >> model.sig_bits) + 1;
        (exp << model.sig_bits) | j
      } else {
        b + 1
      }
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => b + 1,
  }
}

/// The canonical non-negative finite bit pattern immediately below `b` (requires `b > 0`).
pub(super) fn prev_canonical(model: Model, b: u128) -> u128 {
  match model.kind {
    Kind::X87 => {
      let sig_mask = u128::MAX >> (128 - model.sig_bits);
      let j = 1u128 << (model.sig_bits - 1);
      let exp = b >> model.sig_bits;
      let sig = b & sig_mask;
      if exp == 1 && sig == j {
        j - 1
      } else if exp > 1 && sig == j {
        ((exp - 1) << model.sig_bits) | sig_mask
      } else {
        b - 1
      }
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => b - 1,
  }
}

/// Draws a single encoding of `model` (mostly non-negative for square root, with occasional
/// negatives, edge exponents, sparse significands, infinities, NaNs and x87 special encodings).
pub(super) fn single_value(
  words: &mut Words,
  model: Model,
  i: usize,
  mostly_positive: bool,
) -> u128 {
  let exp_max = (1i32 << model.exp_bits) - 1;
  let sign_bit = 1u128 << (model.bits() - 1);
  let sig_mask = u128::MAX >> (128 - model.sig_bits);
  let exp = if i.is_multiple_of(4) {
    let r = (words.next() % 8) as i32;
    if r < 4 { r } else { exp_max - (r - 4) }
  } else {
    (words.next() % (exp_max as u64 + 1)) as i32
  };
  let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & sig_mask;
  let mut sig = if words.next() % 5 < 2 {
    let top_bits = ((words.next() % 6) as u32) + 1;
    let shift = model.sig_bits.saturating_sub(top_bits);
    let top = raw & !((1u128 << shift) - 1);
    top | u128::from(words.next() & 1)
  } else {
    raw
  };
  if matches!(model.kind, Kind::X87) && !i.is_multiple_of(20) && exp != 0 {
    sig |= 1u128 << (model.sig_bits - 1);
  }
  let negative = if mostly_positive {
    words.next().is_multiple_of(16)
  } else {
    words.next() & 1 == 1
  };
  (if negative { sign_bit } else { 0 }) | ((exp as u128) << model.sig_bits) | sig
}

#[inline(never)]
fn check_wide_sqrt(model: Model, seed: u64, sqrt_round: fn(u128, RoundingMode) -> u128) {
  let count = match tier() {
    Tier::Full => 1usize << 17,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let mut words = Words::new(seed);
  for i in 0..count {
    let a = single_value(&mut words, model, i, true);
    for mode in MODES {
      assert_eq!(
        sqrt_round(a, mode),
        exact::root(model, a, mode).bits,
        "wide sqrt {model:?} a={a:#x} mode={mode:?}"
      );
    }
  }

  if tier().is_miri() {
    return;
  }

  // Every interval of the reciprocal-root table: `i / 64`, its successor, and the predecessor of
  // `(i + 1) / 64`.
  for i in 64u128..=255 {
    let lo = exact::encode(model, false, &BigInt::from(i), -6);
    let hi = exact::encode(model, false, &BigInt::from(i + 1), -6);
    for a in [lo, next_canonical(model, lo), prev_canonical(model, hi)] {
      for mode in MODES {
        assert_eq!(
          sqrt_round(a, mode),
          exact::root(model, a, mode).bits,
          "table interval {model:?} i={i} a={a:#x} mode={mode:?}"
        );
      }
    }
  }

  // Exact squares of half-precision `q` (with neighbors) and rounded squares of full-precision `q`.
  let square_count = match tier() {
    Tier::Full => 1usize << 12,
    Tier::Debug => 64,
    Tier::Miri => unreachable!(),
  };
  let p = model.precision();
  let half_lo = (model.emin() / 2) + 2;
  let half_span = ((model.emax() / 2) - 60 - half_lo) as u64;
  for _ in 0..square_count {
    let q_bits = (words.next() % u64::from(p / 2)) as u32 + 1;
    let q_low_mask = (1u128 << (q_bits - 1)) - 1;
    let q = (1u128 << (q_bits - 1)) | (u128::from(words.next()) & q_low_mask);
    let sq = q * q;
    let e_half = half_lo + (words.next() % half_span) as i32;
    let sq_bits = exact::encode(model, false, &BigInt::from(sq), 2 * e_half);
    for a in [
      prev_canonical(model, sq_bits),
      sq_bits,
      next_canonical(model, sq_bits),
    ] {
      for mode in MODES {
        assert_eq!(
          sqrt_round(a, mode),
          exact::root(model, a, mode).bits,
          "exact square {model:?} a={a:#x} mode={mode:?}"
        );
      }
    }
  }

  let full_lo = (model.emin() / 2) + 2;
  let full_span = ((model.emax() / 2) - 120 - full_lo) as u64;
  let p_low_mask = (1u128 << (p - 1)) - 1;
  for _ in 0..square_count {
    let raw = (u128::from(words.next()) << 64) | u128::from(words.next());
    let q = (1u128 << (p - 1)) | (raw & p_low_mask);
    let q_big = BigInt::from(q);
    let sq_big = &q_big * &q_big;
    let e_half = full_lo + (words.next() % full_span) as i32;
    let exact_sq = Exact {
      negative: false,
      significand: sq_big,
      exponent: 2 * e_half,
    };
    let down = exact::round(model, &exact_sq, RoundingMode::Down).bits;
    let up = exact::round(model, &exact_sq, RoundingMode::Up).bits;
    for a in [down, up] {
      for mode in MODES {
        assert_eq!(
          sqrt_round(a, mode),
          exact::root(model, a, mode).bits,
          "rounded square {model:?} a={a:#x} mode={mode:?}"
        );
      }
    }
  }
}

#[test]
fn wide_f80_sqrt() {
  check_wide_sqrt(F80, 81_03, |a, m| f80::from_bits(a).sqrt_round(m).to_bits());
}

#[test]
fn wide_f128_sqrt() {
  check_wide_sqrt(F128, 129_03, |a, m| {
    aliases::f128::from_bits(a).sqrt_round(m).to_bits()
  });
}

/// Draws a shift exponent `n` for `scalbn` tests covering small shifts, format-spanning shifts,
/// and extreme `i32` bounds.
fn draw_scale_n(words: &mut Words, model: Model, i: usize) -> i32 {
  let span = (model.emax() - model.quantum() + 10) as u64;
  match i % 10 {
    0 => ((words.next() % 401) as i32) - 200,
    1 => ((words.next() % (2 * span + 1)) as i32) - span as i32,
    2 => match words.next() % 6 {
      0 => i32::MIN,
      1 => -65_537,
      2 => -65_536,
      3 => 65_535,
      4 => 65_536,
      _ => i32::MAX,
    },
    _ => {
      let p = i32::try_from(model.precision()).unwrap();
      let deltas = [0, 1, -1, p, -p, model.emin(), model.emax(), -model.emax()];
      let base = deltas[(words.next() % deltas.len() as u64) as usize];
      base.saturating_add(((words.next() % 11) as i32) - 5)
    }
  }
}

#[inline(never)]
fn check_wide_scale<A: rustc_apfloat::Float>(
  model: Model,
  seed: u64,
  scalbn_round: fn(u128, i32, RoundingMode) -> u128,
  ilogb: fn(u128) -> Option<i32>,
  frexp: fn(u128) -> (u128, i32),
) {
  let count = match tier() {
    Tier::Full => 1usize << 18,
    Tier::Debug => 1 << 9,
    Tier::Miri => 4,
  };
  let all_modes_count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug | Tier::Miri => count,
  };
  let mut words = Words::new(seed);
  for i in 0..count {
    let a = single_value(&mut words, model, i, false);
    let n = draw_scale_n(&mut words, model, i);
    let (ca, _) = model.decode(a);
    let unsupported = ca.is_unsupported();
    let in_ap_range = (-100_000..=100_000).contains(&n);

    if !unsupported {
      let ap = A::from_bits(a);
      if in_ap_range {
        for (mode, ap_round) in APFLOAT_MODES {
          assert_eq!(
            scalbn_round(a, n, mode),
            ap.scalbn_r(n, ap_round).to_bits(),
            "apfloat scalbn {model:?} a={a:#x} n={n} mode={mode:?}"
          );
        }
      }
      let ap_log = ap.ilogb();
      let expected_log = if ap_log == IEK_ZERO || ap_log == IEK_INF || ap_log == IEK_NAN {
        None
      } else {
        Some(i32::from(ap_log))
      };
      assert_eq!(ilogb(a), expected_log, "apfloat ilogb {model:?} a={a:#x}");

      let mut ap_exp = 0;
      let ap_frac = ap.frexp(&mut ap_exp);
      let expected_frexp = if ap_exp == IEK_INF || ap_exp == IEK_NAN {
        exact::frexp(model, a)
      } else {
        (ap_frac.to_bits(), i32::from(ap_exp))
      };
      assert_eq!(frexp(a), expected_frexp, "apfloat frexp {model:?} a={a:#x}");
    }

    if i < all_modes_count || unsupported || !in_ap_range {
      for mode in MODES {
        assert_eq!(
          scalbn_round(a, n, mode),
          exact::scaled(model, a, n, mode).bits,
          "model scalbn {model:?} a={a:#x} n={n} mode={mode:?}"
        );
      }
    } else {
      for mode in MODEL_ONLY_MODES {
        assert_eq!(
          scalbn_round(a, n, mode),
          exact::scaled(model, a, n, mode).bits,
          "model scalbn {model:?} a={a:#x} n={n} mode={mode:?}"
        );
      }
    }
    assert_eq!(
      ilogb(a),
      exact::ilogb(model, a),
      "model ilogb {model:?} a={a:#x}"
    );
    assert_eq!(
      frexp(a),
      exact::frexp(model, a),
      "model frexp {model:?} a={a:#x}"
    );
  }
}

#[test]
fn wide_f80_scale() {
  check_wide_scale::<ieee::X87DoubleExtended>(
    F80,
    81_04,
    |a, n, m| f80::from_bits(a).scalbn_round(n, m).to_bits(),
    |a| f80::from_bits(a).ilogb(),
    |a| {
      let (m, e) = f80::from_bits(a).frexp();
      (m.to_bits(), e)
    },
  );
}

#[test]
fn wide_f128_scale() {
  check_wide_scale::<ieee::Quad>(
    F128,
    129_04,
    |a, n, m| aliases::f128::from_bits(a).scalbn_round(n, m).to_bits(),
    |a| aliases::f128::from_bits(a).ilogb(),
    |a| {
      let (m, e) = aliases::f128::from_bits(a).frexp();
      (m.to_bits(), e)
    },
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
        exact::quotient(F32, a, b, mode).bits,
        "f32 model div a={a:#010x} b={b:#010x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::recip(&x).to_bits()),
      exact::quotient(F32, one, a, RoundingMode::HalfEven).bits,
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
        exact::quotient(F64, a, b, mode).bits,
        "f64 model div a={a:#018x} b={b:#018x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::recip(&x).to_bits()),
      exact::quotient(F64, one, a, RoundingMode::HalfEven).bits,
      "f64 model recip a={a:#018x}"
    );
  }
}

#[test]
fn native_f32_rem_euclid() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_close = match tier() {
    Tier::Full => 1usize << 17,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let ap_far = match tier() {
    Tier::Full => 64usize,
    Tier::Debug => 4,
    Tier::Miri => 0,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(33_02);
  for i in 0..hw_count {
    let (a, b) = rem_pair(&mut words, F32, i, i & 1 == 0);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let hw_rem = x % y;
    if !hw_rem.is_nan() {
      assert_eq!(
        word::small::rem::<Binary32>(a as u32, b as u32),
        hw_rem.to_bits(),
        "f32 hw rem a={a:#010x} b={b:#010x}"
      );
    }
    let hw_rem_euclid = f32::rem_euclid(x, y);
    if !hw_rem_euclid.is_nan() {
      assert_eq!(
        FloatNan::rem_euclid(&x, &y).to_bits(),
        hw_rem_euclid.to_bits(),
        "f32 hw rem_euclid a={a:#010x} b={b:#010x}"
      );
    }
  }

  for i in 0..ap_close {
    let (a, b) = rem_pair(&mut words, F32, i, true);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let (ap_a, ap_b) = (ieee::Single::from_bits(a), ieee::Single::from_bits(b));
    assert_eq!(
      u128::from(word::small::rem::<Binary32>(a as u32, b as u32)),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "f32 apfloat c_fmod a={a:#010x} b={b:#010x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "f32 apfloat ieee_rem a={a:#010x} b={b:#010x}"
    );
  }
  for i in 0..ap_far {
    let (a, b) = rem_pair(&mut words, F32, i, false);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    let (ap_a, ap_b) = (ieee::Single::from_bits(a), ieee::Single::from_bits(b));
    assert_eq!(
      u128::from(word::small::rem::<Binary32>(a as u32, b as u32)),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "f32 apfloat far c_fmod a={a:#010x} b={b:#010x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "f32 apfloat far ieee_rem a={a:#010x} b={b:#010x}"
    );
  }

  for i in 0..model_count {
    let (a, b) = rem_pair(&mut words, F32, i, i & 1 == 0);
    let (x, y) = (f32::from_bits(a as u32), f32::from_bits(b as u32));
    assert_eq!(
      u128::from(word::small::rem::<Binary32>(a as u32, b as u32)),
      exact::residue(F32, a, b, false).bits,
      "f32 model rem a={a:#010x} b={b:#010x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      exact::residue(F32, a, b, true).bits,
      "f32 model remainder a={a:#010x} b={b:#010x}"
    );
    let (exp_div, exp_rem) = exact::euclid(F32, a, b);
    assert_eq!(
      u128::from(FloatNan::div_euclid(&x, &y).to_bits()),
      exp_div,
      "f32 model div_euclid a={a:#010x} b={b:#010x}"
    );
    assert_eq!(
      u128::from(FloatNan::rem_euclid(&x, &y).to_bits()),
      exp_rem,
      "f32 model rem_euclid a={a:#010x} b={b:#010x}"
    );
  }

  // `1.0 / 0x3eaa_aaab` rounds to 3, whereas the integer below the exact quotient is 2.
  let y = f32::from_bits(0x3eaa_aaab);
  assert_eq!((1.0_f32 / y).to_bits(), 3.0_f32.to_bits());
  assert_eq!(
    FloatNan::div_euclid(&1.0_f32, &y).to_bits(),
    2.0_f32.to_bits()
  );
  assert_eq!(
    exact::euclid(F32, u128::from(1.0_f32.to_bits()), u128::from(y.to_bits())).0,
    u128::from(2.0_f32.to_bits())
  );
}

#[test]
fn native_f64_rem_euclid() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let ap_close = match tier() {
    Tier::Full => 1usize << 17,
    Tier::Debug => 1 << 8,
    Tier::Miri => 2,
  };
  let ap_far = match tier() {
    Tier::Full => 64usize,
    Tier::Debug => 4,
    Tier::Miri => 0,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(65_02);
  for i in 0..hw_count {
    let (a, b) = rem_pair(&mut words, F64, i, i & 1 == 0);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let hw_rem = x % y;
    if !hw_rem.is_nan() {
      assert_eq!(
        word::wide::rem::<Binary64>(a, b) as u64,
        hw_rem.to_bits(),
        "f64 hw rem a={a:#018x} b={b:#018x}"
      );
    }
    let hw_rem_euclid = f64::rem_euclid(x, y);
    if !hw_rem_euclid.is_nan() {
      assert_eq!(
        FloatNan::rem_euclid(&x, &y).to_bits(),
        hw_rem_euclid.to_bits(),
        "f64 hw rem_euclid a={a:#018x} b={b:#018x}"
      );
    }
  }

  for i in 0..ap_close {
    let (a, b) = rem_pair(&mut words, F64, i, true);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let (ap_a, ap_b) = (ieee::Double::from_bits(a), ieee::Double::from_bits(b));
    assert_eq!(
      word::wide::rem::<Binary64>(a, b),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "f64 apfloat c_fmod a={a:#018x} b={b:#018x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "f64 apfloat ieee_rem a={a:#018x} b={b:#018x}"
    );
  }
  for i in 0..ap_far {
    let (a, b) = rem_pair(&mut words, F64, i, false);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    let (ap_a, ap_b) = (ieee::Double::from_bits(a), ieee::Double::from_bits(b));
    assert_eq!(
      word::wide::rem::<Binary64>(a, b),
      ap_a.c_fmod(ap_b).value.to_bits(),
      "f64 apfloat far c_fmod a={a:#018x} b={b:#018x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      ap_a.ieee_rem(ap_b).value.to_bits(),
      "f64 apfloat far ieee_rem a={a:#018x} b={b:#018x}"
    );
  }

  for i in 0..model_count {
    let (a, b) = rem_pair(&mut words, F64, i, i & 1 == 0);
    let (x, y) = (f64::from_bits(a as u64), f64::from_bits(b as u64));
    assert_eq!(
      word::wide::rem::<Binary64>(a, b),
      exact::residue(F64, a, b, false).bits,
      "f64 model rem a={a:#018x} b={b:#018x}"
    );
    assert_eq!(
      u128::from(FloatNan::remainder(&x, &y).to_bits()),
      exact::residue(F64, a, b, true).bits,
      "f64 model remainder a={a:#018x} b={b:#018x}"
    );
    let (exp_div, exp_rem) = exact::euclid(F64, a, b);
    assert_eq!(
      u128::from(FloatNan::div_euclid(&x, &y).to_bits()),
      exp_div,
      "f64 model div_euclid a={a:#018x} b={b:#018x}"
    );
    assert_eq!(
      u128::from(FloatNan::rem_euclid(&x, &y).to_bits()),
      exp_rem,
      "f64 model rem_euclid a={a:#018x} b={b:#018x}"
    );
  }
}

#[test]
fn native_f32_sqrt() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(33_03);
  for i in 0..hw_count {
    let a = single_value(&mut words, F32, i, true);
    let x = f32::from_bits(a as u32);
    let hw = f32::sqrt(x);
    if !hw.is_nan() {
      assert_eq!(
        FloatNan::sqrt(&x).to_bits(),
        hw.to_bits(),
        "f32 hw sqrt a={a:#010x}"
      );
    }
  }
  for i in 0..model_count {
    let a = single_value(&mut words, F32, i, true);
    let x = f32::from_bits(a as u32);
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::sqrt_round(&x, mode).to_bits()),
        exact::root(F32, a, mode).bits,
        "f32 model sqrt a={a:#010x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::sqrt(&x).to_bits()),
      exact::root(F32, a, RoundingMode::HalfEven).bits,
      "f32 model sqrt default a={a:#010x}"
    );
  }
}

#[test]
fn native_f64_sqrt() {
  let hw_count = match tier() {
    Tier::Full => 1usize << 22,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };
  let model_count = match tier() {
    Tier::Full => 1usize << 15,
    Tier::Debug => 256,
    Tier::Miri => 2,
  };

  let mut words = Words::new(65_03);
  for i in 0..hw_count {
    let a = single_value(&mut words, F64, i, true);
    let x = f64::from_bits(a as u64);
    let hw = f64::sqrt(x);
    if !hw.is_nan() {
      assert_eq!(
        FloatNan::sqrt(&x).to_bits(),
        hw.to_bits(),
        "f64 hw sqrt a={a:#018x}"
      );
    }
  }
  for i in 0..model_count {
    let a = single_value(&mut words, F64, i, true);
    let x = f64::from_bits(a as u64);
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::sqrt_round(&x, mode).to_bits()),
        exact::root(F64, a, mode).bits,
        "f64 model sqrt a={a:#018x} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::sqrt(&x).to_bits()),
      exact::root(F64, a, RoundingMode::HalfEven).bits,
      "f64 model sqrt default a={a:#018x}"
    );
  }
}

#[test]
fn native_f32_scale() {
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

  let mut words = Words::new(33_04);
  for i in 0..ap_count {
    let a = single_value(&mut words, F32, i, false);
    let n = draw_scale_n(&mut words, F32, i);
    let x = f32::from_bits(a as u32);
    let ap = ieee::Single::from_bits(a);
    if (-100_000..=100_000).contains(&n) {
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          u128::from(FloatNan::scalbn_round(&x, n, mode).to_bits()),
          ap.scalbn_r(n, ap_round).to_bits(),
          "f32 apfloat scalbn a={a:#010x} n={n} mode={mode:?}"
        );
      }
    }
    let ap_log = ap.ilogb();
    let expected_log = if ap_log == IEK_ZERO || ap_log == IEK_INF || ap_log == IEK_NAN {
      None
    } else {
      Some(i32::from(ap_log))
    };
    assert_eq!(
      FloatNan::ilogb(&x),
      expected_log,
      "f32 apfloat ilogb a={a:#010x}"
    );

    let mut ap_exp = 0;
    let ap_frac = ap.frexp(&mut ap_exp);
    let (got_m, got_e) = FloatNan::frexp(&x);
    let expected_frexp = if ap_exp == IEK_INF || ap_exp == IEK_NAN {
      exact::frexp(F32, a)
    } else {
      (ap_frac.to_bits(), i32::from(ap_exp))
    };
    assert_eq!(
      (u128::from(got_m.to_bits()), got_e),
      expected_frexp,
      "f32 apfloat frexp a={a:#010x}"
    );
  }

  for i in 0..model_count {
    let a = single_value(&mut words, F32, i, false);
    let n = draw_scale_n(&mut words, F32, i);
    let x = f32::from_bits(a as u32);
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::scalbn_round(&x, n, mode).to_bits()),
        exact::scaled(F32, a, n, mode).bits,
        "f32 model scalbn a={a:#010x} n={n} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::scalbn(&x, n).to_bits()),
      exact::scaled(F32, a, n, RoundingMode::HalfEven).bits,
      "f32 model scalbn default a={a:#010x} n={n}"
    );
    assert_eq!(FloatNan::ilogb(&x), exact::ilogb(F32, a));
    let (got_m, got_e) = FloatNan::frexp(&x);
    assert_eq!((u128::from(got_m.to_bits()), got_e), exact::frexp(F32, a));
  }
}

#[test]
fn native_f64_scale() {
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

  let mut words = Words::new(65_04);
  for i in 0..ap_count {
    let a = single_value(&mut words, F64, i, false);
    let n = draw_scale_n(&mut words, F64, i);
    let x = f64::from_bits(a as u64);
    let ap = ieee::Double::from_bits(a);
    if (-100_000..=100_000).contains(&n) {
      for (mode, ap_round) in APFLOAT_MODES {
        assert_eq!(
          u128::from(FloatNan::scalbn_round(&x, n, mode).to_bits()),
          ap.scalbn_r(n, ap_round).to_bits(),
          "f64 apfloat scalbn a={a:#018x} n={n} mode={mode:?}"
        );
      }
    }
    let ap_log = ap.ilogb();
    let expected_log = if ap_log == IEK_ZERO || ap_log == IEK_INF || ap_log == IEK_NAN {
      None
    } else {
      Some(i32::from(ap_log))
    };
    assert_eq!(
      FloatNan::ilogb(&x),
      expected_log,
      "f64 apfloat ilogb a={a:#018x}"
    );

    let mut ap_exp = 0;
    let ap_frac = ap.frexp(&mut ap_exp);
    let (got_m, got_e) = FloatNan::frexp(&x);
    let expected_frexp = if ap_exp == IEK_INF || ap_exp == IEK_NAN {
      exact::frexp(F64, a)
    } else {
      (ap_frac.to_bits(), i32::from(ap_exp))
    };
    assert_eq!(
      (u128::from(got_m.to_bits()), got_e),
      expected_frexp,
      "f64 apfloat frexp a={a:#018x}"
    );
  }

  for i in 0..model_count {
    let a = single_value(&mut words, F64, i, false);
    let n = draw_scale_n(&mut words, F64, i);
    let x = f64::from_bits(a as u64);
    for mode in MODES {
      assert_eq!(
        u128::from(FloatNan::scalbn_round(&x, n, mode).to_bits()),
        exact::scaled(F64, a, n, mode).bits,
        "f64 model scalbn a={a:#018x} n={n} mode={mode:?}"
      );
    }
    assert_eq!(
      u128::from(FloatNan::scalbn(&x, n).to_bits()),
      exact::scaled(F64, a, n, RoundingMode::HalfEven).bits,
      "f64 model scalbn default a={a:#018x} n={n}"
    );
    assert_eq!(FloatNan::ilogb(&x), exact::ilogb(F64, a));
    let (got_m, got_e) = FloatNan::frexp(&x);
    assert_eq!((u128::from(got_m.to_bits()), got_e), exact::frexp(F64, a));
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
        exact::quotient(model, a, b, mode).bits,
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

/// Checks a slice of `(a, b, rem, remainder, div_euclid, rem_euclid)` rows in default storage,
/// one array storage, and through the exact model.
#[inline(never)]
fn check_rem_euclid_rows<D, A>(model: Model, rows: &[(u128, u128, u128, u128, u128, u128)])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, b, exp_rem, exp_remainder, exp_div, exp_rem_euclid) in rows {
    let (da, db) = (
      D::from_bits(D::Repr::from_u128(a)),
      D::from_bits(D::Repr::from_u128(b)),
    );
    let (aa, ab) = (
      A::from_bits(A::Repr::from_u128(a)),
      A::from_bits(A::Repr::from_u128(b)),
    );
    assert_eq!(
      (da % db).to_bits().to_u128(),
      exp_rem,
      "default rem {a:#x} {b:#x}"
    );
    assert_eq!(
      (aa % ab).to_bits().to_u128(),
      exp_rem,
      "array rem {a:#x} {b:#x}"
    );
    assert_eq!(
      exact::residue(model, a, b, false).bits,
      exp_rem,
      "model rem {a:#x} {b:#x}"
    );

    assert_eq!(
      da.remainder(&db).to_bits().to_u128(),
      exp_remainder,
      "default remainder {a:#x} {b:#x}"
    );
    assert_eq!(
      aa.remainder(&ab).to_bits().to_u128(),
      exp_remainder,
      "array remainder {a:#x} {b:#x}"
    );
    assert_eq!(
      exact::residue(model, a, b, true).bits,
      exp_remainder,
      "model remainder {a:#x} {b:#x}"
    );

    assert_eq!(
      da.div_euclid(&db).to_bits().to_u128(),
      exp_div,
      "default div_euclid {a:#x} {b:#x}"
    );
    assert_eq!(
      aa.div_euclid(&ab).to_bits().to_u128(),
      exp_div,
      "array div_euclid {a:#x} {b:#x}"
    );
    assert_eq!(
      da.rem_euclid(&db).to_bits().to_u128(),
      exp_rem_euclid,
      "default rem_euclid {a:#x} {b:#x}"
    );
    assert_eq!(
      aa.rem_euclid(&ab).to_bits().to_u128(),
      exp_rem_euclid,
      "array rem_euclid {a:#x} {b:#x}"
    );
    let (m_div, m_rem) = exact::euclid(model, a, b);
    assert_eq!(m_div, exp_div, "model div_euclid {a:#x} {b:#x}");
    assert_eq!(m_rem, exp_rem_euclid, "model rem_euclid {a:#x} {b:#x}");
  }
}

#[test]
fn special_and_golden_remainders_and_euclid() {
  check_rem_euclid_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      // Special operands.
      (0x7c00, 0x3c00, 0x7e00, 0x7e00, 0x7c00, 0x7e00),
      (0xfc00, 0x3c00, 0x7e00, 0x7e00, 0xfc00, 0x7e00),
      (0x4200, 0x0000, 0x7e00, 0x7e00, 0x7c00, 0x7e00),
      (0xc200, 0x0000, 0x7e00, 0x7e00, 0xfc00, 0x7e00),
      (0x0000, 0x0000, 0x7e00, 0x7e00, 0x7e00, 0x7e00),
      (0x4200, 0x7c00, 0x4200, 0x4200, 0x0000, 0x4200),
      (0xc200, 0x7c00, 0xc200, 0xc200, 0xbc00, 0x7c00),
      (0xc200, 0xfc00, 0xc200, 0xc200, 0x3c00, 0x7c00),
      (0x7c00, 0x7c00, 0x7e00, 0x7e00, 0x7e00, 0x7e00),
      (0x8000, 0x4200, 0x8000, 0x8000, 0x8000, 0x8000),
      (0x0000, 0xc200, 0x0000, 0x0000, 0x8000, 0x0000),
      (0xc600, 0x4200, 0x8000, 0x8000, 0xc000, 0x8000),
      (0x7c01, 0x4200, 0x7e01, 0x7e01, 0x7e01, 0x7e01),
      // Finite numbers.
      (0x4700, 0x4400, 0x4200, 0xbc00, 0x3c00, 0x4200), // 7, 4
      (0xc700, 0x4400, 0xc200, 0x3c00, 0xc000, 0x3c00), // -7, 4
      (0x4700, 0xc400, 0x4200, 0xbc00, 0xbc00, 0x4200), // 7, -4
      (0xc700, 0xc400, 0xc200, 0x3c00, 0x4000, 0x3c00), // -7, -4
      (0x4500, 0x4000, 0x3c00, 0x3c00, 0x4000, 0x3c00), // 5, 2
      (0x4700, 0x4000, 0x3c00, 0xbc00, 0x4200, 0x3c00), // 7, 2
      (0x4600, 0x4400, 0x4000, 0xc000, 0x3c00, 0x4000), // 6, 4
      (0x4900, 0x4400, 0x4000, 0x4000, 0x4000, 0x4000), // 10, 4
      (0x4200, 0x4400, 0x4200, 0xbc00, 0x0000, 0x4200), // 3, 4
      (0xc200, 0x4400, 0xc200, 0x3c00, 0xbc00, 0x3c00), // -3, 4
      (0x4000, 0x4400, 0x4000, 0x4000, 0x0000, 0x4000), // 2, 4
      (0x4600, 0xc200, 0x0000, 0x0000, 0xc000, 0x0000), // 6, -3
      (0x3c00, 0x2e66, 0x0c00, 0x0c00, 0x4900, 0x0c00), // 1, 0x2e66
      (0x4500, 0x3eab, 0x3eaa, 0x9400, 0x4000, 0x3eaa), // 5, 0x3eab
      (0x7bff, 0x0001, 0x0000, 0x0000, 0x7c00, 0x0000), // MAX, 2^-24
      (0x8001, 0x4200, 0x8001, 0x8001, 0xbc00, 0x4200), // -2^-24, 3
    ],
  );
  check_rem_euclid_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (0x44, 0x00, 0x7f, 0x7f, 0x7f, 0x7f),
      (0x7e, 0x01, 0x00, 0x00, 0x7f, 0x00),
    ],
  );
  check_rem_euclid_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        0x0000_8000_0000_0000_0001,
        0x7fff_8000_0000_0000_0000,
        0x0001_8000_0000_0000_0001,
        0x0001_8000_0000_0000_0001,
        0x0000_0000_0000_0000_0000,
        0x0001_8000_0000_0000_0001,
      ),
      (
        0x3fff_0000_0000_0000_0000,
        0x3fff_8000_0000_0000_0000,
        0x7fff_c000_0000_0000_0000,
        0x7fff_c000_0000_0000_0000,
        0x7fff_c000_0000_0000_0000,
        0x7fff_c000_0000_0000_0000,
      ),
    ],
  );

  // Pairs whose exact Euclidean integer quotient is wider than one word and sits halfway between
  // two representable values, while the real quotient lies off the tie.
  for (a, b, exp) in [
    (0xbd5a_068bu32, 0xa804_8b1du32, 0x54d2_8d4cu32),
    (0x68fc_2f41, 0x593c_1b01, 0x4f2b_9a96),
    (0xa0f4_b852, 0x0bcc_40df, 0xd499_5bfc),
    (0x16ab_c6c0, 0x85af_9ffb, 0xd07a_63e0),
  ] {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    assert_eq!(
      FloatNan::div_euclid(&x, &y).to_bits(),
      exp,
      "f32 exact-int div_euclid a={a:#010x} b={b:#010x}"
    );
    assert_eq!(
      exact::euclid(F32, u128::from(a), u128::from(b)).0,
      u128::from(exp),
      "f32 model exact-int div_euclid a={a:#010x} b={b:#010x}"
    );
  }
  for (a, b, exp) in [
    (
      0x5411_a7e5_02f1_9574_62d0u128,
      0xd396_d227_fc28_b838_04dd,
      0xc079_cc84_f551_6e77_2954,
    ),
    (
      0xff15_d263_6044_f978_df9a,
      0x7e97_a1bc_6e47_a256_23f7,
      0xc07d_a681_0110_fbee_c6e4,
    ),
    (
      0x5a7b_9a68_5b7f_fe6b_d085,
      0x59fe_ec8c_e4b5_a85d_762d,
      0x407b_a71a_74df_6466_fe3e,
    ),
    (
      0xf616_8934_dcfe_2799_bf47,
      0xf598_96c9_f675_379b_4d11,
      0x407c_e8f0_cc3d_0159_e5ea,
    ),
  ] {
    assert_eq!(
      f80::from_bits(a).div_euclid(&f80::from_bits(b)).to_bits(),
      exp,
      "f80 exact-int div_euclid a={a:#x} b={b:#x}"
    );
    let arr_a = Float::<U15, U64, X87, [u8; 10]>::from_bits(StoragePattern::from_u128(a));
    let arr_b = Float::<U15, U64, X87, [u8; 10]>::from_bits(StoragePattern::from_u128(b));
    assert_eq!(arr_a.div_euclid(&arr_b).to_bits().to_u128(), exp);
    assert_eq!(exact::euclid(F80, a, b).0, exp);
  }
  for (a, b, exp) in [
    (
      0x2b74_134f_ee1a_47ff_bc98_e5d0_3496_bab7u128,
      0x2adf_90b9_7c84_00b9_dfd7_f08c_ad9e_6201,
      0x4093_5fc3_3150_a352_ea35_9eb5_c276_9826,
    ),
    (
      0xd19d_6dab_c046_6d44_40d5_2387_b70a_d1ed,
      0xd0c3_dd3c_d095_c6c6_811b_38fb_49ac_9c4d,
      0x40d8_884e_855e_1112_873a_b6f1_7155_5aae,
    ),
    (
      0x4f8a_ede7_a896_8a8b_387e_c957_371c_7785,
      0xced1_1394_ca6d_4376_9bb7_c2a6_5c6a_863f,
      0xc0b8_cacf_95ac_945c_c1fc_5cc0_0103_95be,
    ),
    (
      0xc087_8301_2e05_9ab6_be97_c0cd_977d_dc44,
      0x3fb0_b797_624b_335c_b993_7dc6_4a0d_d39b,
      0xc0d5_c2c0_53b2_e94d_2465_52e5_4eb8_64f0,
    ),
  ] {
    assert_eq!(
      aliases::f128::from_bits(a)
        .div_euclid(&aliases::f128::from_bits(b))
        .to_bits(),
      exp,
      "f128 exact-int div_euclid a={a:#x} b={b:#x}"
    );
    let arr_a = Float::<U15, U112, Ieee, [u64; 2]>::from_bits(StoragePattern::from_u128(a));
    let arr_b = Float::<U15, U112, Ieee, [u64; 2]>::from_bits(StoragePattern::from_u128(b));
    assert_eq!(arr_a.div_euclid(&arr_b).to_bits().to_u128(), exp);
    assert_eq!(exact::euclid(F128, a, b).0, exp);
  }
}

/// Checks a slice of `(a, [8 mode results])` square-root rows in default storage, one array
/// storage, and through the exact model.
#[inline(never)]
fn check_sqrt_golden_rows<D, A>(model: Model, rows: &[(u128, [u128; 8])])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, expected) in rows {
    let da = D::from_bits(D::Repr::from_u128(a));
    let aa = A::from_bits(A::Repr::from_u128(a));
    for (mode, exp) in MODES.into_iter().zip(expected) {
      assert_eq!(
        da.sqrt_round(mode).to_bits().to_u128(),
        exp,
        "default {model:?} sqrt a={a:#x} {mode:?}"
      );
      assert_eq!(
        aa.sqrt_round(mode).to_bits().to_u128(),
        exp,
        "array {model:?} sqrt a={a:#x} {mode:?}"
      );
      assert_eq!(
        exact::root(model, a, mode).bits,
        exp,
        "model {model:?} sqrt a={a:#x} {mode:?}"
      );
    }
  }
}

#[test]
fn special_and_golden_roots() {
  check_sqrt_golden_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      // Special operands, the same in every mode.
      (0x0000, [0x0000; 8]),
      (0x8000, [0x8000; 8]),
      (0xc400, [0x7e00; 8]),
      (0x8001, [0x7e00; 8]),
      (0x7c00, [0x7c00; 8]),
      (0xfc00, [0x7e00; 8]),
      (0xfc01, [0xfe01; 8]),
      // Golden roots.
      (
        0x4000,
        [
          0x3da9, 0x3da8, 0x3da9, 0x3da8, 0x3da8, 0x3da8, 0x3da8, 0x3da9,
        ],
      ),
      (
        0x4200,
        [
          0x3eee, 0x3eed, 0x3eee, 0x3eed, 0x3eee, 0x3eee, 0x3eee, 0x3eed,
        ],
      ),
      (0x4400, [0x4000; 8]),
      (0x0001, [0x0c00; 8]),
      (
        0x0003,
        [
          0x0eee, 0x0eed, 0x0eee, 0x0eed, 0x0eee, 0x0eee, 0x0eee, 0x0eed,
        ],
      ),
      (
        0x7bff,
        [
          0x5c00, 0x5bff, 0x5c00, 0x5bff, 0x5bff, 0x5bff, 0x5bff, 0x5bff,
        ],
      ),
      (
        0x3c01,
        [
          0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c01,
        ],
      ),
      (
        0x3bff,
        [
          0x3c00, 0x3bff, 0x3c00, 0x3bff, 0x3bff, 0x3bff, 0x3bff, 0x3bff,
        ],
      ),
    ],
  );
  check_sqrt_golden_rows::<bf16, Float<U8, U7, Ieee, [u8; 2]>>(
    BF16,
    &[
      (
        0x4000,
        [
          0x3fb6, 0x3fb5, 0x3fb6, 0x3fb5, 0x3fb5, 0x3fb5, 0x3fb5, 0x3fb5,
        ],
      ),
      (
        0x0001,
        [
          0x1e36, 0x1e35, 0x1e36, 0x1e35, 0x1e35, 0x1e35, 0x1e35, 0x1e35,
        ],
      ),
      (
        0x7f7f,
        [
          0x5f80, 0x5f7f, 0x5f80, 0x5f7f, 0x5f7f, 0x5f7f, 0x5f7f, 0x5f7f,
        ],
      ),
    ],
  );
  check_sqrt_golden_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[
      (0xff, [0xff; 8]),
      (0xb8, [0x7f; 8]),
      (0x7e, [0x5b, 0x5a, 0x5b, 0x5a, 0x5b, 0x5b, 0x5b, 0x5b]),
      (0x01, [0x14, 0x13, 0x14, 0x13, 0x13, 0x13, 0x13, 0x13]),
    ],
  );
  check_sqrt_golden_rows::<f8e5m2, Float<U5, U2, Ieee, [u8; 1]>>(
    F8E5M2,
    &[
      (0x7b, [0x5c, 0x5b, 0x5c, 0x5b, 0x5b, 0x5b, 0x5b, 0x5b]),
      (0x01, [0x1c; 8]),
    ],
  );
  check_sqrt_golden_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (0x3fff_0000_0000_0000_0000, [0x7fff_c000_0000_0000_0000; 8]),
      (0x0000_8000_0000_0000_0000, [0x2000_8000_0000_0000_0000; 8]),
      (
        0x4000_8000_0000_0000_0000,
        [
          0x3fff_b504_f333_f9de_6485,
          0x3fff_b504_f333_f9de_6484,
          0x3fff_b504_f333_f9de_6485,
          0x3fff_b504_f333_f9de_6484,
          0x3fff_b504_f333_f9de_6484,
          0x3fff_b504_f333_f9de_6484,
          0x3fff_b504_f333_f9de_6484,
          0x3fff_b504_f333_f9de_6485,
        ],
      ),
      (
        0x3fff_8000_0000_0000_0002,
        [
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0000,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0001,
          0x3fff_8000_0000_0000_0001,
        ],
      ),
      (
        0x3ffe_ffff_ffff_ffff_ffff,
        [
          0x3fff_8000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3fff_8000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0001,
        [
          0x1fe0_b504_f333_f9de_6485,
          0x1fe0_b504_f333_f9de_6484,
          0x1fe0_b504_f333_f9de_6485,
          0x1fe0_b504_f333_f9de_6484,
          0x1fe0_b504_f333_f9de_6484,
          0x1fe0_b504_f333_f9de_6484,
          0x1fe0_b504_f333_f9de_6484,
          0x1fe0_b504_f333_f9de_6485,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff,
        [
          0x5fff_8000_0000_0000_0000,
          0x5ffe_ffff_ffff_ffff_ffff,
          0x5fff_8000_0000_0000_0000,
          0x5ffe_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x3fff_8000_0003_0000_0004,
        [
          0x3fff_8000_0001_8000_0000,
          0x3fff_8000_0001_7fff_ffff,
          0x3fff_8000_0001_8000_0000,
          0x3fff_8000_0001_7fff_ffff,
          0x3fff_8000_0001_8000_0000,
          0x3fff_8000_0001_8000_0000,
          0x3fff_8000_0001_8000_0000,
          0x3fff_8000_0001_7fff_ffff,
        ],
      ),
    ],
  );
  check_sqrt_golden_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[
      (
        0x4000_0000_0000_0000_0000_0000_0000_0000,
        [
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea96,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea96,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
          0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
        ],
      ),
      (
        0x4000_8000_0000_0000_0000_0000_0000_0000,
        [
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b9,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b8,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b9,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b8,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b8,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b8,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b8,
          0x3fff_bb67_ae85_84ca_a73b_2574_2d70_78b9,
        ],
      ),
      (
        0x3fff_0000_0000_0000_0000_0000_0000_0002,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
          0x3fff_0000_0000_0000_0000_0000_0000_0001,
        ],
      ),
      (
        0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        [
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3fff_0000_0000_0000_0000_0000_0000_0000,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [0x1fc8_0000_0000_0000_0000_0000_0000_0000; 8],
      ),
      (
        0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        [
          0x5fff_0000_0000_0000_0000_0000_0000_0000,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x5fff_0000_0000_0000_0000_0000_0000_0000,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
          0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x3fff_092e_e1aa_109d_da45_ca5e_2089_0f2a,
        [
          0x3fff_048d_159e_26af_37bc_0000_0000_0000,
          0x3fff_048d_159e_26af_37bb_ffff_ffff_ffff,
          0x3fff_048d_159e_26af_37bc_0000_0000_0000,
          0x3fff_048d_159e_26af_37bb_ffff_ffff_ffff,
          0x3fff_048d_159e_26af_37bc_0000_0000_0000,
          0x3fff_048d_159e_26af_37bc_0000_0000_0000,
          0x3fff_048d_159e_26af_37bc_0000_0000_0000,
          0x3fff_048d_159e_26af_37bb_ffff_ffff_ffff,
        ],
      ),
      (
        0x4003_4b66_dc33_f6ac_deec_6cd7_a44a_4100,
        [0x4001_2345_6789_abcd_f000_0000_0000_0000; 8],
      ),
    ],
  );
}

/// Checks a slice of `(a, n, [8 mode results])` `scalbn_round` rows in default storage, one array
/// storage, and through the exact model.
#[inline(never)]
fn check_scalbn_rows<D, A>(model: Model, rows: &[(u128, i32, [u128; 8])])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, n, expected) in rows {
    let da = D::from_bits(D::Repr::from_u128(a));
    let aa = A::from_bits(A::Repr::from_u128(a));
    for (mode, exp) in MODES.into_iter().zip(expected) {
      assert_eq!(
        da.scalbn_round(n, mode).to_bits().to_u128(),
        exp,
        "default {model:?} scalbn a={a:#x} n={n} {mode:?}"
      );
      assert_eq!(
        aa.scalbn_round(n, mode).to_bits().to_u128(),
        exp,
        "array {model:?} scalbn a={a:#x} n={n} {mode:?}"
      );
      assert_eq!(
        exact::scaled(model, a, n, mode).bits,
        exp,
        "model {model:?} scalbn a={a:#x} n={n} {mode:?}"
      );
    }
  }
}

/// Checks a slice of `(a, ilogb, (frexp_bits, frexp_exp))` rows in default storage, one array
/// storage, and through the exact model.
#[inline(never)]
fn check_ilogb_frexp_rows<D, A>(model: Model, rows: &[(u128, Option<i32>, (u128, i32))])
where
  D: FloatNan,
  D::Repr: StoragePattern,
  A: FloatNan,
  A::Repr: StoragePattern,
{
  for &(a, exp_log, (exp_m, exp_e)) in rows {
    let da = D::from_bits(D::Repr::from_u128(a));
    let aa = A::from_bits(A::Repr::from_u128(a));
    assert_eq!(da.ilogb(), exp_log, "default {model:?} ilogb {a:#x}");
    assert_eq!(aa.ilogb(), exp_log, "array {model:?} ilogb {a:#x}");
    assert_eq!(
      exact::ilogb(model, a),
      exp_log,
      "model {model:?} ilogb {a:#x}"
    );
    let (dm, de) = da.frexp();
    let (am, ae) = aa.frexp();
    assert_eq!(
      (dm.to_bits().to_u128(), de),
      (exp_m, exp_e),
      "default {model:?} frexp {a:#x}"
    );
    assert_eq!(
      (am.to_bits().to_u128(), ae),
      (exp_m, exp_e),
      "array {model:?} frexp {a:#x}"
    );
    assert_eq!(
      exact::frexp(model, a),
      (exp_m, exp_e),
      "model {model:?} frexp {a:#x}"
    );
  }
}

#[test]
fn special_and_golden_powers_of_two() {
  check_scalbn_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x3c01, -14, [0x0401; 8]),
      (
        0x3c01,
        -15,
        [
          0x0201, 0x0200, 0x0201, 0x0200, 0x0201, 0x0200, 0x0200, 0x0201,
        ],
      ),
      (
        0x3c03,
        -15,
        [
          0x0202, 0x0201, 0x0202, 0x0201, 0x0202, 0x0201, 0x0202, 0x0201,
        ],
      ),
      (
        0x3c00,
        -25,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0x3c00,
        i32::MAX,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
        ],
      ),
      (
        0xbc00,
        i32::MIN,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
      (
        0x0001,
        40,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff,
        ],
      ),
      (0x0001, 39, [0x7800; 8]),
      (0x8000, 5, [0x8000; 8]),
      (0xfc00, -5, [0xfc00; 8]),
    ],
  );
  check_scalbn_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[(0x7e, 1, [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e])],
  );

  check_ilogb_frexp_rows::<aliases::f16, Float<U5, U10, Ieee, [u8; 2]>>(
    F16,
    &[
      (0x3c00, Some(0), (0x3800, 1)),
      (0xc500, Some(2), (0xb900, 3)),
      (0x0001, Some(-24), (0x3800, -23)),
      (0x7bff, Some(15), (0x3bff, 16)),
      (0x0000, None, (0x0000, 0)),
      (0x8000, None, (0x8000, 0)),
      (0xfc00, None, (0xfc00, 0)),
      (0xfc01, None, (0xfe01, 0)),
    ],
  );
  check_ilogb_frexp_rows::<f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>>(
    F8E4M3,
    &[(0x7f, None, (0x7f, 0))],
  );
  check_ilogb_frexp_rows::<f80, Float<U15, U64, X87, [u8; 10]>>(
    F80,
    &[
      (
        0x0000_8000_0000_0000_0001,
        Some(-16_382),
        (0x3ffe_8000_0000_0000_0001, -16_381),
      ),
      (
        0x3fff_0000_0000_0000_0000,
        None,
        (0x7fff_c000_0000_0000_0000, 0),
      ),
    ],
  );
  check_ilogb_frexp_rows::<aliases::f128, Float<U15, U112, Ieee, [u64; 2]>>(
    F128,
    &[(
      0x0000_0000_0000_0000_0000_0000_0000_0001,
      Some(-16_494),
      (0x3ffe_0000_0000_0000_0000_0000_0000_0000, -16_493),
    )],
  );
}

#[test]
fn const_evaluation() {
  const THREE: aliases::f16 = aliases::f16::from_bits(0x4200);
  const FOUR: aliases::f16 = aliases::f16::from_bits(0x4400);
  const NEG_SEVEN: aliases::f16 = aliases::f16::from_bits(0xc700);
  const DIV_CONST: aliases::f16 = aliases::f16::ONE.div_round(&THREE, RoundingMode::Up);
  const RECIP_CONST: aliases::f16 = THREE.recip();
  const REM_CONST: aliases::f16 = aliases::f16::rem(&NEG_SEVEN, &FOUR);
  const REMAINDER_CONST: aliases::f16 = NEG_SEVEN.remainder(&FOUR);
  const DIV_EUCLID_CONST: aliases::f16 = NEG_SEVEN.div_euclid(&FOUR);
  const REM_EUCLID_CONST: aliases::f16 = NEG_SEVEN.rem_euclid(&FOUR);
  const SQRT_F128_CONST: aliases::f128 =
    aliases::f128::from_bits(0x4000_0000_0000_0000_0000_0000_0000_0000).sqrt();
  const SQRT_ROUND_CONST: aliases::f16 =
    aliases::f16::from_bits(0x4000).sqrt_round(RoundingMode::Up);
  const SCALBN_ROUND_CONST: aliases::f16 =
    aliases::f16::from_bits(0x3c01).scalbn_round(-15, RoundingMode::Up);
  const SCALBN_CONST: aliases::f16 = aliases::f16::from_bits(0x3c01).scalbn(-15);
  const ILOGB_CONST: Option<i32> = aliases::f16::from_bits(0xc500).ilogb();
  const FREXP_CONST: (aliases::f16, i32) = aliases::f16::from_bits(0xc500).frexp();

  assert_eq!(DIV_CONST.to_bits(), 0x3556);
  assert_eq!(RECIP_CONST.to_bits(), 0x3555);
  assert_eq!(REM_CONST.to_bits(), 0xc200);
  assert_eq!(REMAINDER_CONST.to_bits(), 0x3c00);
  assert_eq!(DIV_EUCLID_CONST.to_bits(), 0xc000);
  assert_eq!(REM_EUCLID_CONST.to_bits(), 0x3c00);
  assert_eq!(
    SQRT_F128_CONST.to_bits(),
    0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95
  );
  assert_eq!(SQRT_ROUND_CONST.to_bits(), 0x3da9);
  assert_eq!(SCALBN_ROUND_CONST.to_bits(), 0x0201);
  assert_eq!(SCALBN_CONST.to_bits(), 0x0200);
  assert_eq!(ILOGB_CONST, Some(2));
  assert_eq!((FREXP_CONST.0.to_bits(), FREXP_CONST.1), (0xb900, 3));
}

/// Checks `/`, `/=`, `%`, `%=` (every value/reference form) and confirms `+`, `-` and `*` still
/// match the exact model under `HalfEven`.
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

    let exp_div = exact::quotient(model, pa, pb, RoundingMode::HalfEven).bits;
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

    let exp_rem = exact::residue(model, pa, pb, false).bits;
    assert_eq!((a % b).to_bits().to_u128(), exp_rem);
    assert_eq!((a % &b).to_bits().to_u128(), exp_rem);
    assert_eq!((&a % b).to_bits().to_u128(), exp_rem);
    assert_eq!((&a % &b).to_bits().to_u128(), exp_rem);
    let mut acc_rem = a;
    acc_rem %= b;
    assert_eq!(acc_rem.to_bits().to_u128(), exp_rem);
    let mut acc_rem_ref = a;
    acc_rem_ref %= &b;
    assert_eq!(acc_rem_ref.to_bits().to_u128(), exp_rem);

    assert_eq!(
      (a + b).to_bits().to_u128(),
      exact::sum(model, pa, pb, false, 0, RoundingMode::HalfEven).bits
    );
    assert_eq!(
      (a - b).to_bits().to_u128(),
      exact::sum(model, pa, pb, true, 0, RoundingMode::HalfEven).bits
    );
    assert_eq!(
      (a * b).to_bits().to_u128(),
      exact::product(model, pa, pb, RoundingMode::HalfEven).bits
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
  rem: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  remainder: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  div_euclid: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  rem_euclid: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  sqrt_round: fn(&Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  sqrt: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  scalbn_round: fn(&Float<E, M, C, R>, i32, RoundingMode) -> Float<E, M, C, R>,
  scalbn: fn(&Float<E, M, C, R>, i32) -> Float<E, M, C, R>,
  ilogb: fn(&Float<E, M, C, R>) -> Option<i32>,
  frexp: fn(&Float<E, M, C, R>) -> (Float<E, M, C, R>, i32),
}

macro_rules! inherent_div_ops {
  ($ty:ty) => {
    InherentDivOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      div_round: <$ty>::div_round,
      recip: <$ty>::recip,
      rem: <$ty>::rem,
      remainder: <$ty>::remainder,
      div_euclid: <$ty>::div_euclid,
      rem_euclid: <$ty>::rem_euclid,
      sqrt_round: <$ty>::sqrt_round,
      sqrt: <$ty>::sqrt,
      scalbn_round: <$ty>::scalbn_round,
      scalbn: <$ty>::scalbn,
      ilogb: <$ty>::ilogb,
      frexp: <$ty>::frexp,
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
      assert_eq!(
        (ops.to_bits)(&(ops.sqrt_round)(&ra, mode)).to_u128(),
        FloatNan::sqrt_round(&da, mode).to_bits().to_u128()
      );
      assert_eq!(
        (ops.to_bits)(&(ops.scalbn_round)(&ra, -3, mode)).to_u128(),
        FloatNan::scalbn_round(&da, -3, mode).to_bits().to_u128()
      );
    }
    assert_eq!(
      (ops.to_bits)(&(ops.recip)(&ra)).to_u128(),
      FloatNan::recip(&da).to_bits().to_u128()
    );
    assert_eq!(
      (ops.to_bits)(&(ops.sqrt)(&ra)).to_u128(),
      FloatNan::sqrt(&da).to_bits().to_u128()
    );
    assert_eq!(
      (ops.to_bits)(&(ops.scalbn)(&ra, 5)).to_u128(),
      FloatNan::scalbn(&da, 5).to_bits().to_u128()
    );
    assert_eq!((ops.ilogb)(&ra), FloatNan::ilogb(&da));
    let (rm, re) = (ops.frexp)(&ra);
    let (dm, de) = FloatNan::frexp(&da);
    assert_eq!(
      ((ops.to_bits)(&rm).to_u128(), re),
      (dm.to_bits().to_u128(), de)
    );
    assert_eq!(
      (ops.to_bits)(&(ops.rem)(&ra, &rb)).to_u128(),
      (da % db).to_bits().to_u128()
    );
    assert_eq!(
      (ops.to_bits)(&(ops.remainder)(&ra, &rb)).to_u128(),
      FloatNan::remainder(&da, &db).to_bits().to_u128()
    );
    assert_eq!(
      (ops.to_bits)(&(ops.div_euclid)(&ra, &rb)).to_u128(),
      FloatNan::div_euclid(&da, &db).to_bits().to_u128()
    );
    assert_eq!(
      (ops.to_bits)(&(ops.rem_euclid)(&ra, &rb)).to_u128(),
      FloatNan::rem_euclid(&da, &db).to_bits().to_u128()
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
        assert_eq!(
          ta.sqrt_round(mode).to_bits(),
          (ops.to_bits)(&(ops.sqrt_round)(&ia, mode))
        );
        assert_eq!(
          ta.scalbn_round(-3, mode).to_bits(),
          (ops.to_bits)(&(ops.scalbn_round)(&ia, -3, mode))
        );
      }
      assert_eq!(ta.recip().to_bits(), (ops.to_bits)(&(ops.recip)(&ia)));
      assert_eq!(ta.sqrt().to_bits(), (ops.to_bits)(&(ops.sqrt)(&ia)));
      assert_eq!(ta.scalbn(5).to_bits(), (ops.to_bits)(&(ops.scalbn)(&ia, 5)));
      assert_eq!(ta.ilogb(), (ops.ilogb)(&ia));
      let (tm, te) = ta.frexp();
      let (im, ie) = (ops.frexp)(&ia);
      assert_eq!((tm.to_bits(), te), ((ops.to_bits)(&im), ie));
      assert_eq!((ta % tb).to_bits(), (ops.to_bits)(&(ops.rem)(&ia, &ib)));
      assert_eq!(
        ta.remainder(&tb).to_bits(),
        (ops.to_bits)(&(ops.remainder)(&ia, &ib))
      );
      assert_eq!(
        ta.div_euclid(&tb).to_bits(),
        (ops.to_bits)(&(ops.div_euclid)(&ia, &ib))
      );
      assert_eq!(
        ta.rem_euclid(&tb).to_bits(),
        (ops.to_bits)(&(ops.rem_euclid)(&ia, &ib))
      );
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
    exact::sum(F80, acc, v.to_bits(), false, 0, RoundingMode::HalfEven).bits
  });
  assert_eq!(
    mean(&f80_vals, f80::from_f64(3.0)).to_bits(),
    exact::quotient(
      F80,
      f80_sum,
      f80::from_f64(3.0).to_bits(),
      RoundingMode::HalfEven
    )
    .bits
  );

  let f32_vals = [1.0_f32, 2.0, 4.0];
  assert_eq!(
    mean(&f32_vals, 3.0_f32).to_bits(),
    (7.0_f32 / 3.0_f32).to_bits()
  );
}

#[test]
fn generic_float_nan_gcd() {
  fn gcd<T: FloatNan>(a: T, b: T) -> T {
    if b.is_zero() { a } else { gcd(b, a % b) }
  }

  // `12` and `18` give `6`.
  assert_eq!(
    gcd(
      aliases::f16::from_bits(0x4a00),
      aliases::f16::from_bits(0x4c80)
    )
    .to_bits(),
    0x4600
  );
  assert_eq!(
    gcd(f80::from_f64(1071.0), f80::from_f64(462.0)).to_bits(),
    f80::from_f64(21.0).to_bits()
  );
  assert_eq!(gcd(1071.0_f32, 462.0_f32).to_bits(), 21.0_f32.to_bits());
}
