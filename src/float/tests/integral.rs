//! Tests for integral rounding (`round_to_integral`, `floor`, `ceil`, `trunc`, `round`,
//! `round_ties_even`), `fract` and neighbors (`next_up`, `next_down`) across all nine formats and
//! `Mini`.

use num_bigint::{BigInt, Sign};
use rustc_apfloat::{Float as _, Round, ieee};
use std::{vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, MINI, Mini, Model,
  StoragePattern, exact,
  order::model_quiet,
  small_encodings,
  traits::{F32_SAMPLES, F64_SAMPLES},
  wide_patterns,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, Ieee, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{
    MODES, Tier,
    floats::{Words, pow2},
    tier,
  },
  float::word,
};

const APFLOAT_MODES: [(RoundingMode, Round); 5] = [
  (RoundingMode::HalfEven, Round::NearestTiesToEven),
  (RoundingMode::HalfUp, Round::NearestTiesToAway),
  (RoundingMode::Ceiling, Round::TowardPositive),
  (RoundingMode::Floor, Round::TowardNegative),
  (RoundingMode::Down, Round::TowardZero),
];

/// Independent oracle for rounding a finite `f64` to an integral value in base 2.
pub(super) fn oracle_integral_f64(v: f64, mode: RoundingMode) -> f64 {
  match mode {
    RoundingMode::Up => v.abs().ceil().copysign(v),
    RoundingMode::Down => v.trunc(),
    RoundingMode::Ceiling => v.ceil(),
    RoundingMode::Floor => v.floor(),
    RoundingMode::HalfUp => v.round(),
    RoundingMode::HalfDown => {
      if (v - v.trunc()).abs() == 0.5 {
        v.trunc()
      } else {
        v.round()
      }
    }
    RoundingMode::HalfEven => v.round_ties_even(),
    RoundingMode::Up05 => {
      let t = v.trunc();
      if t != v && t % 2.0 == 0.0 {
        t + 1.0f64.copysign(v)
      } else {
        t
      }
    }
  }
}

struct IntegralOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  to_f64: fn(&Float<E, M, C, R>) -> f64,
  round_to_integral: fn(&Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  floor: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  ceil: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  trunc: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  round: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  round_ties_even: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  fract: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
}

macro_rules! integral_ops_for {
  ($ty:ty) => {
    IntegralOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      to_f64: <$ty>::to_f64,
      round_to_integral: <$ty>::round_to_integral,
      floor: <$ty>::floor,
      ceil: <$ty>::ceil,
      trunc: <$ty>::trunc,
      round: <$ty>::round,
      round_ties_even: <$ty>::round_ties_even,
      fract: <$ty>::fract,
    }
  };
}

#[inline(never)]
fn check_small_integral<E, M, C, R>(ops: &IntegralOps<E, M, C, R>, model: Model, is_f6e2m3: bool)
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let step = if tier().is_debug() && model.bits() == 16 {
    7
  } else {
    1
  };
  let encodings = small_encodings(model.bits());
  for &bits in encodings.iter().step_by(step) {
    let x = (ops.from_bits)(R::from_u128(bits));
    let (class, neg) = model.decode(bits);

    for mode in MODES {
      let got = (ops.round_to_integral)(&x, mode);
      let got_bits = (ops.to_bits)(&got).to_u128();
      match class {
        Class::Zero | Class::Infinity => {
          assert_eq!(got_bits, bits, "integral {model:?} {bits:#x} {mode:?}");
        }
        Class::QuietNan | Class::SignalingNan => {
          assert_eq!(
            got_bits,
            model_quiet(model, bits),
            "integral nan {model:?} {bits:#x} {mode:?}"
          );
        }
        Class::Subnormal | Class::Normal => {
          let (sig, exp) = model.finite(bits);
          let val = if neg {
            -(sig as f64 * pow2(exp))
          } else {
            sig as f64 * pow2(exp)
          };
          let mut exp_f64 = oracle_integral_f64(val, mode);
          if is_f6e2m3 && exp_f64.abs() == 8.0 {
            exp_f64 = 7.5f64.copysign(val);
          }
          assert_eq!(
            (ops.to_f64)(&got).to_bits(),
            exp_f64.to_bits(),
            "integral {model:?} {bits:#x} val={val} {mode:?}"
          );
        }
        Class::PseudoDenormal | Class::Unsupported => unreachable!(),
      }
    }

    assert_eq!(
      (ops.to_bits)(&(ops.floor)(&x)),
      (ops.to_bits)(&(ops.round_to_integral)(&x, RoundingMode::Floor))
    );
    assert_eq!(
      (ops.to_bits)(&(ops.ceil)(&x)),
      (ops.to_bits)(&(ops.round_to_integral)(&x, RoundingMode::Ceiling))
    );
    assert_eq!(
      (ops.to_bits)(&(ops.trunc)(&x)),
      (ops.to_bits)(&(ops.round_to_integral)(&x, RoundingMode::Down))
    );
    assert_eq!(
      (ops.to_bits)(&(ops.round)(&x)),
      (ops.to_bits)(&(ops.round_to_integral)(&x, RoundingMode::HalfUp))
    );
    assert_eq!(
      (ops.to_bits)(&(ops.round_ties_even)(&x)),
      (ops.to_bits)(&(ops.round_to_integral)(&x, RoundingMode::HalfEven))
    );

    let got_fract = (ops.fract)(&x);
    let got_fract_bits = (ops.to_bits)(&got_fract).to_u128();
    match class {
      Class::Zero => assert_eq!(got_fract_bits, 0, "fract zero {model:?} {bits:#x}"),
      Class::Infinity => assert_eq!(
        got_fract_bits,
        model.nan_bits().unwrap(),
        "fract inf {model:?} {bits:#x}"
      ),
      Class::QuietNan | Class::SignalingNan => assert_eq!(
        got_fract_bits,
        model_quiet(model, bits),
        "fract nan {model:?} {bits:#x}"
      ),
      Class::Subnormal | Class::Normal => {
        let (sig, exp) = model.finite(bits);
        let val = if neg {
          -(sig as f64 * pow2(exp))
        } else {
          sig as f64 * pow2(exp)
        };
        let exp_f64 = if val == val.trunc() {
          0.0_f64
        } else {
          val - val.trunc()
        };
        assert_eq!(
          (ops.to_f64)(&got_fract).to_bits(),
          exp_f64.to_bits(),
          "fract {model:?} {bits:#x} val={val}"
        );
      }
      Class::PseudoDenormal | Class::Unsupported => unreachable!(),
    }
  }
}

#[test]
fn integral_small_formats_and_mini() {
  check_small_integral(&integral_ops_for!(aliases::f16), F16, false);
  check_small_integral(
    &integral_ops_for!(Float<U5, U10, Ieee, [u8; 2]>),
    F16,
    false,
  );
  check_small_integral(&integral_ops_for!(bf16), BF16, false);
  check_small_integral(
    &integral_ops_for!(Float<U8, U7, Ieee, [u8; 2]>),
    BF16,
    false,
  );
  check_small_integral(&integral_ops_for!(f8e4m3), F8E4M3, false);
  check_small_integral(
    &integral_ops_for!(Float<U4, U3, NanOnly, [u8; 1]>),
    F8E4M3,
    false,
  );
  check_small_integral(&integral_ops_for!(f8e5m2), F8E5M2, false);
  check_small_integral(
    &integral_ops_for!(Float<U5, U2, Ieee, [u8; 1]>),
    F8E5M2,
    false,
  );
  check_small_integral(&integral_ops_for!(f6e2m3), F6E2M3, true);
  check_small_integral(
    &integral_ops_for!(Float<U2, U3, FiniteOnly, [u8; 1]>),
    F6E2M3,
    true,
  );
  check_small_integral(&integral_ops_for!(f6e3m2), F6E3M2, false);
  check_small_integral(
    &integral_ops_for!(Float<U3, U2, FiniteOnly, [u8; 1]>),
    F6E3M2,
    false,
  );
  check_small_integral(&integral_ops_for!(f4e2m1), F4E2M1, false);
  check_small_integral(
    &integral_ops_for!(Float<U2, U1, FiniteOnly, [u8; 1]>),
    F4E2M1,
    false,
  );

  // Sweep `Mini` through both `word::small` and `word::wide`.
  for bits in small_encodings(MINI.bits()) {
    let (class, neg) = MINI.decode(bits);
    let sign = if neg { 1u128 << (MINI.bits() - 1) } else { 0 };
    for mode in MODES {
      let s = u128::from(word::small::round_to_integral::<Mini>(bits as u32, mode));
      let w = word::wide::round_to_integral::<Mini>(bits, mode);
      let exp = match class {
        Class::Unsupported => MINI.nan_bits().unwrap(),
        Class::QuietNan | Class::SignalingNan => model_quiet(MINI, bits),
        Class::Zero | Class::Infinity => bits,
        Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
          let (sig, e) = MINI.finite(bits);
          if e >= 0 {
            bits
          } else {
            let val = if neg {
              -(sig as f64 * pow2(e))
            } else {
              sig as f64 * pow2(e)
            };
            let r = oracle_integral_f64(val, mode);
            if r == 0.0 {
              sign
            } else {
              exact::encode(
                MINI,
                r.is_sign_negative(),
                &BigInt::from(r.abs() as u128),
                0,
              )
            }
          }
        }
      };
      assert_eq!(s, exp, "mini small integral {bits:#x} {mode:?}");
      assert_eq!(w, exp, "mini wide integral {bits:#x} {mode:?}");
    }

    let sf = u128::from(word::small::fract::<Mini>(bits as u32));
    let wf = word::wide::fract::<Mini>(bits);
    let exp_f = match class {
      Class::Unsupported | Class::Infinity => MINI.nan_bits().unwrap(),
      Class::QuietNan | Class::SignalingNan => model_quiet(MINI, bits),
      Class::Zero => 0,
      Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
        let (sig, e) = MINI.finite(bits);
        if e >= 0 {
          0
        } else {
          let below = e.unsigned_abs();
          let rest = if below >= 128 {
            sig
          } else {
            sig & ((1u128 << below) - 1)
          };
          if rest == 0 {
            0
          } else {
            exact::encode(MINI, neg, &BigInt::from(rest), e)
          }
        }
      }
    };
    assert_eq!(sf, exp_f, "mini small fract {bits:#x}");
    assert_eq!(wf, exp_f, "mini wide fract {bits:#x}");
  }
}

/// Exact-model oracle for `round_to_integral` on any pattern of `model`.
fn model_round_to_integral(model: Model, bits: u128, mode: RoundingMode) -> u128 {
  let (class, neg) = model.decode(bits);
  let sign = if neg { 1u128 << (model.bits() - 1) } else { 0 };
  match class {
    Class::Unsupported => model.nan_bits().unwrap(),
    Class::QuietNan | Class::SignalingNan => model_quiet(model, bits),
    Class::Zero | Class::Infinity => bits,
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      if exp >= 0 {
        return bits;
      }
      let shift = exp.unsigned_abs() as usize;
      let len = (128 - sig.leading_zeros()) as usize;
      let integer = if shift > len {
        let signed = BigInt::from(if neg { -1i8 } else { 1i8 });
        let rounded = exact::round_binary(&signed, &BigInt::from(4u8), mode);
        BigInt::from(rounded.magnitude().clone())
      } else {
        let divisor = BigInt::from(1u8) << shift;
        let signed = if neg {
          -BigInt::from(sig)
        } else {
          BigInt::from(sig)
        };
        let rounded = exact::round_binary(&signed, &divisor, mode);
        BigInt::from(rounded.magnitude().clone())
      };
      if integer.sign() == Sign::NoSign {
        sign
      } else {
        exact::encode(model, neg, &integer, 0)
      }
    }
  }
}

/// Exact-model oracle for `fract` on any pattern of `model`.
fn model_fract(model: Model, bits: u128) -> u128 {
  let (class, neg) = model.decode(bits);
  match class {
    Class::Unsupported | Class::Infinity => model.nan_bits().unwrap(),
    Class::QuietNan | Class::SignalingNan => model_quiet(model, bits),
    Class::Zero => 0,
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      if exp >= 0 {
        return 0;
      }
      let below = exp.unsigned_abs();
      let rest = if below >= 128 {
        sig
      } else {
        sig & ((1u128 << below) - 1)
      };
      if rest == 0 {
        0
      } else {
        exact::encode(model, neg, &BigInt::from(rest), exp)
      }
    }
  }
}

fn integral_random_patterns(model: Model, count: usize, seed: u64) -> Vec<u128> {
  let mut words = Words::new(seed);
  let mut out = Vec::with_capacity(count);
  let lo = (model.bias() - 3).max(0) as u64;
  let hi = (model.bias() + model.precision() as i32 + 2) as u64;
  let span = hi - lo + 1;
  let sig_mask = u128::MAX >> (128 - model.sig_bits);
  let sign_bit = 1u128 << (model.bits() - 1);

  for i in 0..count {
    let neg = (words.next() & 1) != 0;
    let exp = (lo + (words.next() % span)) as u128;
    let mut sig = ((u128::from(words.next()) << 64) | u128::from(words.next())) & sig_mask;
    if i % 2 == 1 {
      // Half with few significand bits so exact ties are frequent.
      let keep = (words.next() % 5) as u32 + 1;
      let shift = model.sig_bits.saturating_sub(keep);
      sig &= !((1u128 << shift) - 1);
    }
    if matches!(model.kind, super::Kind::X87) && exp != 0 {
      sig |= 1u128 << (model.sig_bits - 1);
    }
    let bits = (if neg { sign_bit } else { 0 }) | (exp << model.sig_bits) | sig;
    out.push(bits);
  }
  out
}

#[inline(never)]
fn check_apfloat_integral<A: rustc_apfloat::Float>(
  model: Model,
  patterns: &[u128],
  run: fn(u128, RoundingMode) -> u128,
) {
  for &bits in patterns {
    let (class, _) = model.decode(bits);
    if class.is_unsupported() {
      continue;
    }
    let ap = A::from_bits(bits);
    for (mode, ap_round) in APFLOAT_MODES {
      let expected = ap.round_to_integral(ap_round).value.to_bits();
      assert_eq!(
        run(bits, mode),
        expected,
        "apfloat integral {model:?} {bits:#x} {mode:?}"
      );
    }
  }
}

#[test]
fn integral_wide_model_and_apfloat() {
  let count = match tier() {
    Tier::Full => 1 << 17,
    Tier::Debug => 2048,
    Tier::Miri => 16,
  };

  let mut p80 = integral_random_patterns(F80, count, 8001);
  p80.extend_from_slice(&wide_patterns(80));
  for &bits in &p80 {
    let x = f80::from_bits(bits);
    let x_arr = Float::<U15, U64, X87, [u8; 10]>::from_bits(StoragePattern::from_u128(bits));
    for mode in MODES {
      let exp = model_round_to_integral(F80, bits, mode);
      assert_eq!(
        x.round_to_integral(mode).to_bits(),
        exp,
        "f80 {bits:#x} {mode:?}"
      );
      assert_eq!(x_arr.round_to_integral(mode).to_bits().to_u128(), exp);
    }
    assert_eq!(
      x.floor().to_bits(),
      x.round_to_integral(RoundingMode::Floor).to_bits()
    );
    assert_eq!(
      x.ceil().to_bits(),
      x.round_to_integral(RoundingMode::Ceiling).to_bits()
    );
    assert_eq!(
      x.trunc().to_bits(),
      x.round_to_integral(RoundingMode::Down).to_bits()
    );
    assert_eq!(
      x.round().to_bits(),
      x.round_to_integral(RoundingMode::HalfUp).to_bits()
    );
    assert_eq!(
      x.round_ties_even().to_bits(),
      x.round_to_integral(RoundingMode::HalfEven).to_bits()
    );
    let exp_f = model_fract(F80, bits);
    assert_eq!(x.fract().to_bits(), exp_f, "f80 fract {bits:#x}");
    assert_eq!(x_arr.fract().to_bits().to_u128(), exp_f);
  }

  let mut p128 = integral_random_patterns(F128, count, 12801);
  p128.extend_from_slice(&wide_patterns(128));
  for &bits in &p128 {
    let x = aliases::f128::from_bits(bits);
    let x_arr = Float::<U15, U112, Ieee, [u64; 2]>::from_bits(StoragePattern::from_u128(bits));
    for mode in MODES {
      let exp = model_round_to_integral(F128, bits, mode);
      assert_eq!(
        x.round_to_integral(mode).to_bits(),
        exp,
        "f128 {bits:#x} {mode:?}"
      );
      assert_eq!(x_arr.round_to_integral(mode).to_bits().to_u128(), exp);
    }
    assert_eq!(
      x.floor().to_bits(),
      x.round_to_integral(RoundingMode::Floor).to_bits()
    );
    assert_eq!(
      x.ceil().to_bits(),
      x.round_to_integral(RoundingMode::Ceiling).to_bits()
    );
    assert_eq!(
      x.trunc().to_bits(),
      x.round_to_integral(RoundingMode::Down).to_bits()
    );
    assert_eq!(
      x.round().to_bits(),
      x.round_to_integral(RoundingMode::HalfUp).to_bits()
    );
    assert_eq!(
      x.round_ties_even().to_bits(),
      x.round_to_integral(RoundingMode::HalfEven).to_bits()
    );
    let exp_f = model_fract(F128, bits);
    assert_eq!(x.fract().to_bits(), exp_f, "f128 fract {bits:#x}");
    assert_eq!(x_arr.fract().to_bits().to_u128(), exp_f);
  }

  // `rustc_apfloat` oracle in its five modes across the six formats it supports.
  let p16 = integral_random_patterns(F16, count, 1601);
  let pbf = integral_random_patterns(BF16, count, 1602);
  let pe5 = small_encodings(8);
  let pe4 = small_encodings(8);

  check_apfloat_integral::<ieee::Half>(F16, &p16, |b, m| {
    u128::from(
      aliases::f16::from_bits(b as u16)
        .round_to_integral(m)
        .to_bits(),
    )
  });
  check_apfloat_integral::<ieee::BFloat>(BF16, &pbf, |b, m| {
    u128::from(bf16::from_bits(b as u16).round_to_integral(m).to_bits())
  });
  check_apfloat_integral::<ieee::Float8E5M2>(F8E5M2, &pe5, |b, m| {
    u128::from(f8e5m2::from_bits(b as u8).round_to_integral(m).to_bits())
  });
  check_apfloat_integral::<ieee::Float8E4M3FN>(F8E4M3, &pe4, |b, m| {
    u128::from(f8e4m3::from_bits(b as u8).round_to_integral(m).to_bits())
  });
  check_apfloat_integral::<ieee::X87DoubleExtended>(F80, &p80, |b, m| {
    f80::from_bits(b).round_to_integral(m).to_bits()
  });
  check_apfloat_integral::<ieee::Quad>(F128, &p128, |b, m| {
    aliases::f128::from_bits(b).round_to_integral(m).to_bits()
  });
}

#[test]
fn integral_reference_table_and_const() {
  macro_rules! check_row {
    ($ty:ty, $bits:expr, $expected:expr) => {{
      let x = <$ty>::from_bits($bits);
      for (mode, exp) in MODES.into_iter().zip($expected) {
        assert_eq!(
          x.round_to_integral(mode).to_bits(),
          exp,
          "{} {:#x} {mode:?}",
          stringify!($ty),
          $bits
        );
      }
    }};
  }

  check_row!(
    aliases::f16,
    0x3800,
    [
      0x3c00, 0x0000, 0x3c00, 0x0000, 0x3c00, 0x0000, 0x0000, 0x3c00
    ]
  );
  check_row!(
    aliases::f16,
    0xb800,
    [
      0xbc00, 0x8000, 0x8000, 0xbc00, 0xbc00, 0x8000, 0x8000, 0xbc00
    ]
  );
  check_row!(
    aliases::f16,
    0x3e00,
    [
      0x4000, 0x3c00, 0x4000, 0x3c00, 0x4000, 0x3c00, 0x4000, 0x3c00
    ]
  );
  check_row!(
    aliases::f16,
    0x4100,
    [
      0x4200, 0x4000, 0x4200, 0x4000, 0x4200, 0x4000, 0x4000, 0x4200
    ]
  );
  check_row!(
    aliases::f16,
    0xc100,
    [
      0xc200, 0xc000, 0xc000, 0xc200, 0xc200, 0xc000, 0xc000, 0xc200
    ]
  );
  check_row!(
    aliases::f16,
    0x4580,
    [
      0x4600, 0x4500, 0x4600, 0x4500, 0x4600, 0x4500, 0x4600, 0x4500
    ]
  );
  check_row!(
    aliases::f16,
    0xb400,
    [
      0xbc00, 0x8000, 0x8000, 0xbc00, 0x8000, 0x8000, 0x8000, 0xbc00
    ]
  );
  check_row!(
    aliases::f16,
    0x63ff,
    [
      0x6400, 0x63fe, 0x6400, 0x63fe, 0x6400, 0x63fe, 0x6400, 0x63fe
    ]
  );
  check_row!(
    f8e4m3,
    0x4f,
    [0x50, 0x4e, 0x50, 0x4e, 0x50, 0x4e, 0x50, 0x4e]
  );
  check_row!(
    f6e2m3,
    0x1f,
    [0x1f, 0x1e, 0x1f, 0x1e, 0x1f, 0x1e, 0x1f, 0x1e]
  );
  check_row!(
    f6e2m3,
    0x3f,
    [0x3f, 0x3e, 0x3e, 0x3f, 0x3f, 0x3e, 0x3f, 0x3e]
  );
  check_row!(f4e2m1, 0xb, [0xc, 0xa, 0xa, 0xc, 0xc, 0xa, 0xc, 0xa]);

  // `fract` of fractions, integers, a zero, the infinities and a pseudo-denormal.
  assert_eq!(aliases::f16::from_bits(0x4180).fract().to_bits(), 0x3a00);
  assert_eq!(aliases::f16::from_bits(0xc180).fract().to_bits(), 0xba00);
  assert_eq!(aliases::f16::from_bits(0xc200).fract().to_bits(), 0x0000);
  assert_eq!(aliases::f16::from_bits(0x8000).fract().to_bits(), 0x0000);
  assert_eq!(aliases::f16::INFINITY.fract().to_bits(), 0x7e00);
  assert_eq!(aliases::f16::NEG_INFINITY.fract().to_bits(), 0x7e00);
  assert_eq!(f6e2m3::from_bits(0x3f).fract().to_bits(), 0x24);
  assert_eq!(
    f80::from_bits(0x8000_8000_0000_0000_0001).fract().to_bits(),
    0x8001_8000_0000_0000_0001
  );

  // `const` evaluation.
  const FLOOR_V: u16 = aliases::f16::from_bits(0xb800).floor().to_bits();
  const CEIL_V: u16 = aliases::f16::from_bits(0xb800).ceil().to_bits();
  const TRUNC_V: u16 = aliases::f16::from_bits(0x4180).trunc().to_bits();
  const ROUND_V: u16 = aliases::f16::from_bits(0x4580).round().to_bits();
  const EVEN_V: u16 = aliases::f16::from_bits(0x4100).round_ties_even().to_bits();
  const FRACT_V: u16 = aliases::f16::from_bits(0x4180).fract().to_bits();
  assert_eq!(FLOOR_V, 0xbc00);
  assert_eq!(CEIL_V, 0x8000);
  assert_eq!(TRUNC_V, 0x4000);
  assert_eq!(ROUND_V, 0x4600);
  assert_eq!(EVEN_V, 0x4000);
  assert_eq!(FRACT_V, 0x3a00);
}

/// Builds the sorted table of canonical finite places of a small format (zeros collapsed into one
/// place `0`, bounded by the beyond-`MAX` and below-`MIN` patterns at the ends) and an O(1) lookup
/// table from canonical finite bit pattern to index in `places`.
fn build_neighbor_table(model: Model) -> (Vec<u128>, Vec<usize>, usize) {
  let count = 1usize << model.bits();
  let sign_bit = 1u128 << (model.bits() - 1);
  let above_max = match model.kind {
    super::Kind::Ieee | super::Kind::X87 => model.infinity_bits().unwrap(),
    super::Kind::NanOnly => model.nan_bits().unwrap(),
    super::Kind::FiniteOnly => model.max_bits(),
  };
  let below_min = sign_bit | above_max;

  let mut finite: Vec<(f64, u128)> = Vec::new();
  for pat in 0..(count as u128) {
    let (class, neg) = model.decode(pat);
    if matches!(class, Class::Subnormal | Class::Normal) {
      let (sig, exp) = model.finite(pat);
      let mag = sig as f64 * pow2(exp);
      let val = if neg { -mag } else { mag };
      finite.push((val, pat));
    }
  }
  finite.push((0.0, 0));
  finite.sort_by(|a, b| a.0.total_cmp(&b.0));

  let mut places = Vec::with_capacity(finite.len() + 2);
  places.push(below_min);
  for &(_, pat) in &finite {
    places.push(pat);
  }
  places.push(above_max);

  let mut pos = vec![0usize; count];
  let mut zero_idx = 0usize;
  for (idx, &pat) in places.iter().enumerate().take(places.len() - 1).skip(1) {
    pos[pat as usize] = idx;
    if pat == 0 {
      zero_idx = idx;
    }
  }
  (places, pos, zero_idx)
}

fn table_neighbor(
  model: Model,
  places: &[u128],
  pos: &[usize],
  zero_idx: usize,
  bits: u128,
) -> (u128, u128) {
  let sign_bit = 1u128 << (model.bits() - 1);
  let (class, neg) = model.decode(bits);
  match class {
    Class::Unsupported => {
      let n = model.nan_bits().unwrap();
      (n, n)
    }
    Class::QuietNan | Class::SignalingNan => {
      let q = model_quiet(model, bits);
      (q, q)
    }
    Class::Infinity => {
      if neg {
        (sign_bit | model.max_bits(), bits)
      } else {
        (bits, model.max_bits())
      }
    }
    Class::Zero => (places[zero_idx + 1], places[zero_idx - 1]),
    Class::Subnormal | Class::Normal => {
      let idx = pos[bits as usize];
      let up = if idx + 1 == zero_idx {
        if neg { sign_bit } else { 0 }
      } else {
        places[idx + 1]
      };
      let down = if idx - 1 == zero_idx {
        if neg { sign_bit } else { 0 }
      } else {
        places[idx - 1]
      };
      (up, down)
    }
    Class::PseudoDenormal => {
      let canon = bits | (1u128 << model.sig_bits);
      let idx = pos[canon as usize];
      (places[idx + 1], places[idx - 1])
    }
  }
}

#[inline(never)]
fn check_small_neighbors<E, M, C, R>(
  model: Model,
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  next_up: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  next_down: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let (places, pos, zero_idx) = build_neighbor_table(model);
  for bits in small_encodings(model.bits()) {
    let x = from_bits(R::from_u128(bits));
    let (exp_up, exp_down) = table_neighbor(model, &places, &pos, zero_idx, bits);
    assert_eq!(
      to_bits(&next_up(&x)).to_u128(),
      exp_up,
      "next_up {model:?} {bits:#x}"
    );
    assert_eq!(
      to_bits(&next_down(&x)).to_u128(),
      exp_down,
      "next_down {model:?} {bits:#x}"
    );
  }
}

#[test]
fn neighbors_small_and_mini() {
  macro_rules! check_both {
    ($model:ident, $def:ty, $arr:ty) => {
      check_small_neighbors(
        $model,
        <$def>::from_bits,
        <$def>::to_bits,
        <$def>::next_up,
        <$def>::next_down,
      );
      check_small_neighbors(
        $model,
        <$arr>::from_bits,
        <$arr>::to_bits,
        <$arr>::next_up,
        <$arr>::next_down,
      );
    };
  }
  check_both!(F16, aliases::f16, Float<U5, U10, Ieee, [u8; 2]>);
  check_both!(BF16, bf16, Float<U8, U7, Ieee, [u8; 2]>);
  check_both!(F8E4M3, f8e4m3, Float<U4, U3, NanOnly, [u8; 1]>);
  check_both!(F8E5M2, f8e5m2, Float<U5, U2, Ieee, [u8; 1]>);
  check_both!(F6E2M3, f6e2m3, Float<U2, U3, FiniteOnly, [u8; 1]>);
  check_both!(F6E3M2, f6e3m2, Float<U3, U2, FiniteOnly, [u8; 1]>);
  check_both!(F4E2M1, f4e2m1, Float<U2, U1, FiniteOnly, [u8; 1]>);

  let (places, pos, zero_idx) = build_neighbor_table(MINI);
  for bits in small_encodings(MINI.bits()) {
    let (exp_up, exp_down) = table_neighbor(MINI, &places, &pos, zero_idx, bits);
    assert_eq!(
      u128::from(word::small::neighbor::<Mini>(bits as u32, true)),
      exp_up,
      "mini small next_up {bits:#x}"
    );
    assert_eq!(
      word::wide::neighbor::<Mini>(bits, true),
      exp_up,
      "mini wide next_up {bits:#x}"
    );
    assert_eq!(
      u128::from(word::small::neighbor::<Mini>(bits as u32, false)),
      exp_down,
      "mini small next_down {bits:#x}"
    );
    assert_eq!(
      word::wide::neighbor::<Mini>(bits, false),
      exp_down,
      "mini wide next_down {bits:#x}"
    );
  }
}

#[test]
fn neighbors_wide_apfloat() {
  for bits in wide_patterns(80) {
    let (class, _) = F80.decode(bits);
    let x = f80::from_bits(bits);
    let x_arr = Float::<U15, U64, X87, [u8; 10]>::from_bits(StoragePattern::from_u128(bits));
    let up = x.next_up().to_bits();
    let down = x.next_down().to_bits();
    assert_eq!(x_arr.next_up().to_bits().to_u128(), up);
    assert_eq!(x_arr.next_down().to_bits().to_u128(), down);
    match class {
      Class::Unsupported => {
        assert_eq!(up, F80.nan_bits().unwrap());
        assert_eq!(down, F80.nan_bits().unwrap());
      }
      Class::SignalingNan => {
        let q = model_quiet(F80, bits);
        assert_eq!(up, q);
        assert_eq!(down, q);
      }
      _ => {
        let ap = ieee::X87DoubleExtended::from_bits(bits);
        assert_eq!(up, ap.next_up().value.to_bits(), "f80 next_up {bits:#x}");
        assert_eq!(
          down,
          ap.next_down().value.to_bits(),
          "f80 next_down {bits:#x}"
        );
      }
    }
  }

  for bits in wide_patterns(128) {
    let (class, _) = F128.decode(bits);
    let x = aliases::f128::from_bits(bits);
    let x_arr = Float::<U15, U112, Ieee, [u64; 2]>::from_bits(StoragePattern::from_u128(bits));
    let up = x.next_up().to_bits();
    let down = x.next_down().to_bits();
    assert_eq!(x_arr.next_up().to_bits().to_u128(), up);
    assert_eq!(x_arr.next_down().to_bits().to_u128(), down);
    if class.is_signaling_nan() {
      let q = model_quiet(F128, bits);
      assert_eq!(up, q);
      assert_eq!(down, q);
    } else {
      let ap = ieee::Quad::from_bits(bits);
      assert_eq!(up, ap.next_up().value.to_bits(), "f128 next_up {bits:#x}");
      assert_eq!(
        down,
        ap.next_down().value.to_bits(),
        "f128 next_down {bits:#x}"
      );
    }
  }
}

#[test]
fn neighbors_reference_table_and_const() {
  macro_rules! check_row {
    ($ty:ty, $bits:expr, $up:expr, $down:expr) => {{
      let x = <$ty>::from_bits($bits);
      assert_eq!(
        x.next_up().to_bits(),
        $up,
        "{} next_up({:#x})",
        stringify!($ty),
        x.to_bits()
      );
      assert_eq!(
        x.next_down().to_bits(),
        $down,
        "{} next_down({:#x})",
        stringify!($ty),
        x.to_bits()
      );
    }};
  }

  check_row!(aliases::f16, 0x0000, 0x0001, 0x8001);
  check_row!(aliases::f16, 0x8000, 0x0001, 0x8001);
  check_row!(aliases::f16, 0x0001, 0x0002, 0x0000);
  check_row!(aliases::f16, 0x8001, 0x8000, 0x8002);
  check_row!(aliases::f16, 0x7bff, 0x7c00, 0x7bfe);
  check_row!(aliases::f16, 0x7c00, 0x7c00, 0x7bff);
  check_row!(aliases::f16, 0xfc00, 0xfbff, 0xfc00);
  check_row!(aliases::f16, 0x7c01, 0x7e01, 0x7e01);
  check_row!(f8e4m3, 0x7e, 0x7f, 0x7d);
  check_row!(f8e4m3, 0xfe, 0xfd, 0xff);
  check_row!(f8e4m3, 0xff, 0xff, 0xff);
  check_row!(f6e2m3, 0x1f, 0x1f, 0x1e);
  check_row!(f6e2m3, 0x3f, 0x3e, 0x3f);
  check_row!(
    f80,
    0x0000_7fff_ffff_ffff_ffff,
    0x0001_8000_0000_0000_0000,
    0x0000_7fff_ffff_ffff_fffe
  );
  check_row!(
    f80,
    0x0001_8000_0000_0000_0000,
    0x0001_8000_0000_0000_0001,
    0x0000_7fff_ffff_ffff_ffff
  );
  check_row!(
    f80,
    0x3fff_ffff_ffff_ffff_ffff,
    0x4000_8000_0000_0000_0000,
    0x3fff_ffff_ffff_ffff_fffe
  );
  check_row!(
    f80,
    0x7ffe_ffff_ffff_ffff_ffff,
    0x7fff_8000_0000_0000_0000,
    0x7ffe_ffff_ffff_ffff_fffe
  );
  check_row!(
    f80,
    0x0000_8000_0000_0000_0000,
    0x0001_8000_0000_0000_0001,
    0x0000_7fff_ffff_ffff_ffff
  );
  check_row!(
    f80,
    0x8000_8000_0000_0000_0000,
    0x8000_7fff_ffff_ffff_ffff,
    0x8001_8000_0000_0000_0001
  );
  check_row!(
    f80,
    0xbfff_0000_0000_0000_0000,
    0x7fff_c000_0000_0000_0000,
    0x7fff_c000_0000_0000_0000
  );

  // `const` evaluation.
  const UP_ZERO: u16 = aliases::f16::NEG_ZERO.next_up().to_bits();
  const DOWN_MAX: u8 = f6e2m3::MAX.next_down().to_bits();
  assert_eq!(UP_ZERO, 0x0001);
  assert_eq!(DOWN_MAX, 0x1e);
}

#[test]
fn integral_and_neighbors_native_f32_and_f64_trait() {
  let count = match tier() {
    Tier::Full => 1 << 20,
    Tier::Debug => 4096,
    Tier::Miri => 64,
  };

  let mut words = Words::new(3264);
  let mut f32_cases: Vec<u32> = F32_SAMPLES.to_vec();
  for i in 0..count {
    let mut b = words.next() as u32;
    if i % 2 == 1 {
      // Focus half the draws near the integer/fraction transition around 2^0 .. 2^25.
      let exp = 124 + (words.next() % 30) as u32;
      b = (b & !0x7f80_0000) | (exp << 23);
    }
    f32_cases.push(b);
  }

  for bits in f32_cases {
    let x = f32::from_bits(bits);
    if x.is_nan() {
      let q = model_quiet(F32, u128::from(bits)) as u32;
      for mode in MODES {
        assert_eq!(BinaryFloat::round_to_integral(&x, mode).to_bits(), q);
      }
      assert_eq!(BinaryFloat::floor(&x).to_bits(), q);
      assert_eq!(BinaryFloat::ceil(&x).to_bits(), q);
      assert_eq!(BinaryFloat::trunc(&x).to_bits(), q);
      assert_eq!(BinaryFloat::round(&x).to_bits(), q);
      assert_eq!(BinaryFloat::round_ties_even(&x).to_bits(), q);
      assert_eq!(BinaryFloat::fract(&x).to_bits(), q);
      assert_eq!(BinaryFloat::next_up(&x).to_bits(), q);
      assert_eq!(BinaryFloat::next_down(&x).to_bits(), q);
    } else {
      assert_eq!(BinaryFloat::floor(&x).to_bits(), x.floor().to_bits());
      assert_eq!(BinaryFloat::ceil(&x).to_bits(), x.ceil().to_bits());
      assert_eq!(BinaryFloat::trunc(&x).to_bits(), x.trunc().to_bits());
      assert_eq!(BinaryFloat::round(&x).to_bits(), x.round().to_bits());
      assert_eq!(
        BinaryFloat::round_ties_even(&x).to_bits(),
        x.round_ties_even().to_bits()
      );
      if x.is_infinite() {
        assert_eq!(BinaryFloat::fract(&x).to_bits(), 0x7fc0_0000);
        for mode in MODES {
          assert_eq!(BinaryFloat::round_to_integral(&x, mode).to_bits(), bits);
        }
      } else {
        assert_eq!(BinaryFloat::fract(&x).to_bits(), x.fract().to_bits());
        for mode in MODES {
          let exp = (oracle_integral_f64(f64::from(x), mode) as f32).to_bits();
          assert_eq!(
            BinaryFloat::round_to_integral(&x, mode).to_bits(),
            exp,
            "f32 integral {bits:#010x} {mode:?}"
          );
        }
      }
      assert_eq!(BinaryFloat::next_up(&x).to_bits(), x.next_up().to_bits());
      assert_eq!(
        BinaryFloat::next_down(&x).to_bits(),
        x.next_down().to_bits()
      );
    }
  }

  let mut f64_cases: Vec<u64> = F64_SAMPLES.to_vec();
  for i in 0..count {
    let mut b = words.next();
    if i % 2 == 1 {
      let exp = 1020 + (words.next() % 58);
      b = (b & !0x7ff0_0000_0000_0000) | (exp << 52);
    }
    f64_cases.push(b);
  }

  for bits in f64_cases {
    let x = f64::from_bits(bits);
    if x.is_nan() {
      let q = model_quiet(F64, u128::from(bits)) as u64;
      for mode in MODES {
        assert_eq!(BinaryFloat::round_to_integral(&x, mode).to_bits(), q);
      }
      assert_eq!(BinaryFloat::floor(&x).to_bits(), q);
      assert_eq!(BinaryFloat::ceil(&x).to_bits(), q);
      assert_eq!(BinaryFloat::trunc(&x).to_bits(), q);
      assert_eq!(BinaryFloat::round(&x).to_bits(), q);
      assert_eq!(BinaryFloat::round_ties_even(&x).to_bits(), q);
      assert_eq!(BinaryFloat::fract(&x).to_bits(), q);
      assert_eq!(BinaryFloat::next_up(&x).to_bits(), q);
      assert_eq!(BinaryFloat::next_down(&x).to_bits(), q);
    } else {
      assert_eq!(BinaryFloat::floor(&x).to_bits(), x.floor().to_bits());
      assert_eq!(BinaryFloat::ceil(&x).to_bits(), x.ceil().to_bits());
      assert_eq!(BinaryFloat::trunc(&x).to_bits(), x.trunc().to_bits());
      assert_eq!(BinaryFloat::round(&x).to_bits(), x.round().to_bits());
      assert_eq!(
        BinaryFloat::round_ties_even(&x).to_bits(),
        x.round_ties_even().to_bits()
      );
      if x.is_infinite() {
        assert_eq!(BinaryFloat::fract(&x).to_bits(), 0x7ff8_0000_0000_0000);
        for mode in MODES {
          assert_eq!(BinaryFloat::round_to_integral(&x, mode).to_bits(), bits);
        }
      } else {
        assert_eq!(BinaryFloat::fract(&x).to_bits(), x.fract().to_bits());
        for mode in MODES {
          let exp = oracle_integral_f64(x, mode).to_bits();
          assert_eq!(
            BinaryFloat::round_to_integral(&x, mode).to_bits(),
            exp,
            "f64 integral {bits:#018x} {mode:?}"
          );
        }
      }
      assert_eq!(BinaryFloat::next_up(&x).to_bits(), x.next_up().to_bits());
      assert_eq!(
        BinaryFloat::next_down(&x).to_bits(),
        x.next_down().to_bits()
      );
    }
  }
}
