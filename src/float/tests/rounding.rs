//! Exhaustive small-format tests of the rounding core (`word::small::round_pack` and
//! `word::wide::round_pack`), golden rounding vectors across all formats and `const` evaluation.

use num_bigint::BigInt;
use typenum::{U1, U2, U3, U4, U5};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, MINI, Mini, Model,
  exact::{self, Exact},
};
use crate::{
  FiniteOnly, Ieee, NanOnly, RoundingMode,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, tier},
  float::{format::Spec, word},
};

#[inline(never)]
fn check_small_core<F: Spec>(model: Model, expected_full: usize) -> usize {
  let stride = match tier() {
    Tier::Full => 1,
    Tier::Debug => 13,
    Tier::Miri => 4001,
  };
  let p = model.precision();
  let span = 1u32 << (p + 3);
  let mut idx = 0usize;
  let mut checked = 0usize;

  for sticky in [false, true] {
    let range = if sticky {
      let start = 1u32 << p;
      start..(start + span)
    } else {
      1..span
    };
    for sig in range {
      let len = (u32::BITS - sig.leading_zeros()) as i32;
      let exp_lo = model.quantum() - len - 2;
      let exp_hi = model.emax() - len + 3;
      for exp in exp_lo..=exp_hi {
        for negative in [false, true] {
          for mode in MODES {
            if idx.is_multiple_of(stride) {
              let small = word::small::round_pack::<F>(negative, exp, sig, sticky, mode);
              let wide = word::wide::round_pack::<F>(negative, exp, u128::from(sig), sticky, mode);
              let base = Exact {
                negative,
                significand: BigInt::from(sig),
                exponent: exp,
              };
              let val = if sticky { exact::above(base) } else { base };
              let exp_res = exact::round(model, &val, mode);

              assert_eq!(
                (u128::from(small.bits), small.overflow, small.inexact),
                (exp_res.bits, exp_res.overflow, exp_res.inexact),
                "small {model:?} neg={negative} sig={sig:#x} exp={exp} sticky={sticky} mode={mode:?}"
              );
              assert_eq!(
                (wide.bits, wide.overflow, wide.inexact),
                (exp_res.bits, exp_res.overflow, exp_res.inexact),
                "wide {model:?} neg={negative} sig={sig:#x} exp={exp} sticky={sticky} mode={mode:?}"
              );
              checked += 1;
            }
            idx += 1;
          }
        }
      }
    }
  }
  if tier().is_full() {
    assert_eq!(checked, expected_full, "case count for {model:?}");
  }
  checked
}

#[test]
fn core_small_exhaustive() {
  let mut total = 0;
  total += check_small_core::<(U2, U1, FiniteOnly)>(F4E2M1, 9_072);
  total += check_small_core::<(U2, U3, FiniteOnly)>(F6E2M3, 44_880);
  total += check_small_core::<(U3, U2, FiniteOnly)>(F6E3M2, 28_448);
  total += check_small_core::<(U4, U3, NanOnly)>(F8E4M3, 93_840);
  total += check_small_core::<(U5, U2, Ieee)>(F8E5M2, 75_184);
  total += check_small_core::<Mini>(MINI, 57_120);
  if tier().is_full() {
    assert_eq!(total, 308_544);
  } else {
    assert!(total > 0);
  }
}

#[inline(never)]
fn check_golden_f64(dst: Model, rows: &[(u64, [u128; 8])], convert: fn(f64, RoundingMode) -> u128) {
  for &(src_bits, expected) in rows {
    let x = f64::from_bits(src_bits);
    let (_, neg) = F64.decode(u128::from(src_bits));
    let (sig, exp) = F64.finite(u128::from(src_bits));
    let val = Exact {
      negative: neg,
      significand: BigInt::from(sig),
      exponent: exp,
    };
    for (mode, exp_bits) in MODES.into_iter().zip(expected) {
      assert_eq!(
        convert(x, mode),
        exp_bits,
        "code {dst:?} f64={src_bits:#018x} mode={mode:?}"
      );
      assert_eq!(
        exact::round(dst, &val, mode).bits,
        exp_bits,
        "model {dst:?} f64={src_bits:#018x} mode={mode:?}"
      );
    }
  }
}

#[inline(never)]
fn check_golden_f128(
  dst: Model,
  rows: &[(u128, [u128; 8])],
  convert: fn(aliases::f128, RoundingMode) -> u128,
) {
  for &(src_bits, expected) in rows {
    let x = aliases::f128::from_bits(src_bits);
    let (_, neg) = F128.decode(src_bits);
    let (sig, exp) = F128.finite(src_bits);
    let val = Exact {
      negative: neg,
      significand: BigInt::from(sig),
      exponent: exp,
    };
    for (mode, exp_bits) in MODES.into_iter().zip(expected) {
      assert_eq!(
        convert(x, mode),
        exp_bits,
        "code {dst:?} f128={src_bits:#034x} mode={mode:?}"
      );
      assert_eq!(
        exact::round(dst, &val, mode).bits,
        exp_bits,
        "model {dst:?} f128={src_bits:#034x} mode={mode:?}"
      );
    }
  }
}

#[test]
fn golden_rows() {
  check_golden_f64(
    F16,
    &[
      (
        0x3fb9_9999_9999_999a,
        [
          0x2e67, 0x2e66, 0x2e67, 0x2e66, 0x2e66, 0x2e66, 0x2e66, 0x2e67,
        ],
      ),
      (
        0x40a0_0200_0000_0000,
        [
          0x6801, 0x6800, 0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6801,
        ],
      ),
      (
        0x40a0_0600_0000_0000,
        [
          0x6802, 0x6801, 0x6802, 0x6801, 0x6802, 0x6801, 0x6802, 0x6801,
        ],
      ),
      (
        0xc0a0_0600_0000_0000,
        [
          0xe802, 0xe801, 0xe801, 0xe802, 0xe802, 0xe801, 0xe802, 0xe801,
        ],
      ),
      (
        0x40ef_fde0_0000_0000,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff,
        ],
      ),
      (
        0x40ef_fe00_0000_0000,
        [
          0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7bff,
        ],
      ),
      (
        0xc0f0_0000_0000_0000,
        [
          0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfc00, 0xfc00, 0xfbff,
        ],
      ),
      (
        0x3e60_0000_0000_0000,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0xbe10_0000_0000_0000,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
      (
        0x3f0f_fc00_0000_0000,
        [
          0x0400, 0x03ff, 0x0400, 0x03ff, 0x0400, 0x03ff, 0x0400, 0x03ff,
        ],
      ),
    ],
    |x, m| u128::from(aliases::f16::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    BF16,
    &[
      (
        0x3fb9_9999_9999_999a,
        [
          0x3dcd, 0x3dcc, 0x3dcd, 0x3dcc, 0x3dcd, 0x3dcd, 0x3dcd, 0x3dcd,
        ],
      ),
      (
        0x4070_1000_0000_0000,
        [
          0x4381, 0x4380, 0x4381, 0x4380, 0x4381, 0x4380, 0x4380, 0x4381,
        ],
      ),
      (
        0xc070_3000_0000_0000,
        [
          0xc382, 0xc381, 0xc381, 0xc382, 0xc382, 0xc381, 0xc382, 0xc381,
        ],
      ),
      (
        0x47ef_f000_0000_0000,
        [
          0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f7f,
        ],
      ),
      (
        0x47ef_efff_ffff_8000,
        [
          0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f7f, 0x7f7f, 0x7f7f, 0x7f7f,
        ],
      ),
      (
        0xc7f0_0000_0000_0000,
        [
          0xff80, 0xff7f, 0xff7f, 0xff80, 0xff80, 0xff80, 0xff80, 0xff7f,
        ],
      ),
      (
        0x3790_0000_0000_0000,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001,
        ],
      ),
      (
        0xb730_0000_0000_0000,
        [
          0x8001, 0x8000, 0x8000, 0x8001, 0x8000, 0x8000, 0x8000, 0x8001,
        ],
      ),
      (
        0x380f_e000_0000_0000,
        [
          0x0080, 0x007f, 0x0080, 0x007f, 0x0080, 0x007f, 0x0080, 0x007f,
        ],
      ),
    ],
    |x, m| u128::from(bf16::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    F8E4M3,
    &[
      (
        0x4031_0000_0000_0000,
        [0x59, 0x58, 0x59, 0x58, 0x59, 0x58, 0x58, 0x59],
      ),
      (
        0xc033_0000_0000_0000,
        [0xda, 0xd9, 0xd9, 0xda, 0xda, 0xd9, 0xda, 0xd9],
      ),
      (
        0x407c_1000_0000_0000,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e, 0x7e, 0x7e],
      ),
      (
        0x407d_0000_0000_0000,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e],
      ),
      (
        0xc07d_0000_0000_0000,
        [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xfe, 0xfe, 0xfe],
      ),
      (
        0x407d_1000_0000_0000,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      ),
      (
        0x407e_0000_0000_0000,
        [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      ),
      (
        0xc08f_4000_0000_0000,
        [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xfe],
      ),
      (
        0x3f50_0000_0000_0000,
        [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
      ),
      (
        0xbf30_0000_0000_0000,
        [0x81, 0x80, 0x80, 0x81, 0x80, 0x80, 0x80, 0x81],
      ),
      (
        0x3f8e_0000_0000_0000,
        [0x08, 0x07, 0x08, 0x07, 0x08, 0x07, 0x08, 0x07],
      ),
    ],
    |x, m| u128::from(f8e4m3::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    F8E5M2,
    &[
      (
        0x4022_0000_0000_0000,
        [0x49, 0x48, 0x49, 0x48, 0x49, 0x48, 0x48, 0x49],
      ),
      (
        0xc026_0000_0000_0000,
        [0xca, 0xc9, 0xc9, 0xca, 0xca, 0xc9, 0xca, 0xc9],
      ),
      (
        0x40ec_0020_0000_0000,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7b, 0x7b, 0x7b, 0x7b],
      ),
      (
        0x40ee_0000_0000_0000,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7b],
      ),
      (
        0xc0ee_0020_0000_0000,
        [0xfc, 0xfb, 0xfb, 0xfc, 0xfc, 0xfc, 0xfc, 0xfb],
      ),
      (
        0x40f0_0000_0000_0000,
        [0x7c, 0x7b, 0x7c, 0x7b, 0x7c, 0x7c, 0x7c, 0x7b],
      ),
      (
        0x3ee0_0000_0000_0000,
        [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
      ),
      (
        0xbeb0_0000_0000_0000,
        [0x81, 0x80, 0x80, 0x81, 0x80, 0x80, 0x80, 0x81],
      ),
      (
        0x3f0c_0000_0000_0000,
        [0x04, 0x03, 0x04, 0x03, 0x04, 0x03, 0x04, 0x03],
      ),
    ],
    |x, m| u128::from(f8e5m2::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    F6E2M3,
    &[
      (
        0x3ff1_0000_0000_0000,
        [0x09, 0x08, 0x09, 0x08, 0x09, 0x08, 0x08, 0x09],
      ),
      (
        0xbff3_0000_0000_0000,
        [0x2a, 0x29, 0x29, 0x2a, 0x2a, 0x29, 0x2a, 0x29],
      ),
      (
        0x401e_6666_6666_6666,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0x401f_0000_0000_0000,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0xc01f_0000_0000_0000,
        [0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f],
      ),
      (
        0x4020_0000_0000_0000,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0xc1cd_cd65_0000_0000,
        [0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f],
      ),
      (
        0x3fb0_0000_0000_0000,
        [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
      ),
      (
        0xbf84_7ae1_47ae_147b,
        [0x21, 0x20, 0x20, 0x21, 0x20, 0x20, 0x20, 0x21],
      ),
      (
        0x3fee_0000_0000_0000,
        [0x08, 0x07, 0x08, 0x07, 0x08, 0x07, 0x08, 0x07],
      ),
    ],
    |x, m| u128::from(f6e2m3::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    F6E3M2,
    &[
      (
        0x3fd2_0000_0000_0000,
        [0x05, 0x04, 0x05, 0x04, 0x05, 0x04, 0x04, 0x05],
      ),
      (
        0xbfd6_0000_0000_0000,
        [0x26, 0x25, 0x25, 0x26, 0x26, 0x25, 0x26, 0x25],
      ),
      (
        0x403c_8000_0000_0000,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0x403e_0000_0000_0000,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0xc03e_0000_0000_0000,
        [0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f, 0x3f],
      ),
      (
        0x4040_0000_0000_0000,
        [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f],
      ),
      (
        0x3fa0_0000_0000_0000,
        [0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x01],
      ),
      (
        0xbf50_624d_d2f1_a9fc,
        [0x21, 0x20, 0x20, 0x21, 0x20, 0x20, 0x20, 0x21],
      ),
      (
        0x3fcc_0000_0000_0000,
        [0x04, 0x03, 0x04, 0x03, 0x04, 0x03, 0x04, 0x03],
      ),
    ],
    |x, m| u128::from(f6e3m2::round_from_f64(x, m).to_bits()),
  );

  check_golden_f64(
    F4E2M1,
    &[
      (
        0x3fd0_0000_0000_0000,
        [0x1, 0x0, 0x1, 0x0, 0x1, 0x0, 0x0, 0x1],
      ),
      (
        0xbfe8_0000_0000_0000,
        [0xa, 0x9, 0x9, 0xa, 0xa, 0x9, 0xa, 0x9],
      ),
      (
        0x3ff4_0000_0000_0000,
        [0x3, 0x2, 0x3, 0x2, 0x3, 0x2, 0x2, 0x3],
      ),
      (
        0x4004_0000_0000_0000,
        [0x5, 0x4, 0x5, 0x4, 0x5, 0x4, 0x4, 0x5],
      ),
      (
        0xc014_0000_0000_0000,
        [0xf, 0xe, 0xe, 0xf, 0xf, 0xe, 0xe, 0xf],
      ),
      (
        0x401a_0000_0000_0000,
        [0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7],
      ),
      (
        0x401c_0000_0000_0000,
        [0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7],
      ),
      (
        0x4020_0000_0000_0000,
        [0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7, 0x7],
      ),
      (
        0xbfb9_9999_9999_999a,
        [0x9, 0x8, 0x8, 0x9, 0x8, 0x8, 0x8, 0x9],
      ),
    ],
    |x, m| u128::from(f4e2m1::round_from_f64(x, m).to_bits()),
  );

  check_golden_f128(
    F80,
    &[
      (
        0x3fff_0000_0000_0000_0001_0000_0000_0000,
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
        0xbfff_0000_0000_0000_0003_0000_0000_0000,
        [
          0xbfff_8000_0000_0000_0002,
          0xbfff_8000_0000_0000_0001,
          0xbfff_8000_0000_0000_0001,
          0xbfff_8000_0000_0000_0002,
          0xbfff_8000_0000_0000_0002,
          0xbfff_8000_0000_0000_0001,
          0xbfff_8000_0000_0000_0002,
          0xbfff_8000_0000_0000_0001,
        ],
      ),
      (
        0x3fff_0000_0000_0000_0001_0000_0000_0001,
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
        0x7ffe_ffff_ffff_ffff_ffff_0000_0000_0000,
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
      (
        0xfffe_ffff_ffff_ffff_ffff_0000_0000_0000,
        [
          0xffff_8000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff,
          0xfffe_ffff_ffff_ffff_ffff,
          0xffff_8000_0000_0000_0000,
          0xffff_8000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff,
          0xffff_8000_0000_0000_0000,
          0xfffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x7ffe_ffff_ffff_ffff_fffe_0000_0000_0001,
        [
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7fff_8000_0000_0000_0000,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7ffe_ffff_ffff_ffff_ffff,
          0x7ffe_ffff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0001_0000_0000_0000,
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
        0x8000_0000_0000_0000_0001_0000_0000_0001,
        [
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0000,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0001,
          0x8000_0000_0000_0000_0001,
        ],
      ),
      (
        0x0000_ffff_ffff_ffff_ffff_0000_0000_0000,
        [
          0x0001_8000_0000_0000_0000,
          0x0000_7fff_ffff_ffff_ffff,
          0x0001_8000_0000_0000_0000,
          0x0000_7fff_ffff_ffff_ffff,
          0x0001_8000_0000_0000_0000,
          0x0000_7fff_ffff_ffff_ffff,
          0x0001_8000_0000_0000_0000,
          0x0000_7fff_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0001,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0000,
          0x0000_0000_0000_0000_0001,
        ],
      ),
    ],
    |x, m| f80::round_from_f128(x, m).to_bits(),
  );

  check_golden_f128(
    F64,
    &[
      (
        0x3fff_0000_0000_0000_0800_0000_0000_0000,
        [
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0001,
        ],
      ),
      (
        0xbfff_0000_0000_0000_1800_0000_0000_0000,
        [
          0xbff0_0000_0000_0002,
          0xbff0_0000_0000_0001,
          0xbff0_0000_0000_0001,
          0xbff0_0000_0000_0002,
          0xbff0_0000_0000_0002,
          0xbff0_0000_0000_0001,
          0xbff0_0000_0000_0002,
          0xbff0_0000_0000_0001,
        ],
      ),
      (
        0x3fff_0000_0000_0000_0800_0000_0000_0001,
        [
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0000,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0001,
          0x3ff0_0000_0000_0001,
        ],
      ),
      (
        0x43fe_ffff_ffff_ffff_f800_0000_0000_0000,
        [
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
        ],
      ),
      (
        0x43fe_ffff_ffff_ffff_f000_0000_0000_0001,
        [
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
          0x7ff0_0000_0000_0000,
          0x7fef_ffff_ffff_ffff,
          0x7fef_ffff_ffff_ffff,
          0x7fef_ffff_ffff_ffff,
          0x7fef_ffff_ffff_ffff,
          0x7fef_ffff_ffff_ffff,
        ],
      ),
      (
        0x3bcc_0000_0000_0000_0000_0000_0000_0000,
        [
          0x0000_0000_0000_0001,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0001,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0001,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0001,
        ],
      ),
      (
        0xbbcc_0000_0000_0000_0000_0000_0000_0001,
        [
          0x8000_0000_0000_0001,
          0x8000_0000_0000_0000,
          0x8000_0000_0000_0000,
          0x8000_0000_0000_0001,
          0x8000_0000_0000_0001,
          0x8000_0000_0000_0001,
          0x8000_0000_0000_0001,
          0x8000_0000_0000_0001,
        ],
      ),
      (
        0x3c00_ffff_ffff_ffff_f000_0000_0000_0000,
        [
          0x0010_0000_0000_0000,
          0x000f_ffff_ffff_ffff,
          0x0010_0000_0000_0000,
          0x000f_ffff_ffff_ffff,
          0x0010_0000_0000_0000,
          0x000f_ffff_ffff_ffff,
          0x0010_0000_0000_0000,
          0x000f_ffff_ffff_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x0000_0000_0000_0001,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0001,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0000,
          0x0000_0000_0000_0001,
        ],
      ),
    ],
    |x, m| u128::from(x.round_to_f64(m).to_bits()),
  );

  check_golden_f128(
    F32,
    &[
      (
        0x3fff_0000_0100_0000_0000_0000_0000_0000,
        [
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0000,
          0x3f80_0001,
        ],
      ),
      (
        0xbfff_0000_0300_0000_0000_0000_0000_0000,
        [
          0xbf80_0002,
          0xbf80_0001,
          0xbf80_0001,
          0xbf80_0002,
          0xbf80_0002,
          0xbf80_0001,
          0xbf80_0002,
          0xbf80_0001,
        ],
      ),
      (
        0x3fff_0000_0100_0000_0000_0000_0000_0001,
        [
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0001,
          0x3f80_0000,
          0x3f80_0001,
          0x3f80_0001,
          0x3f80_0001,
          0x3f80_0001,
        ],
      ),
      (
        0x407e_ffff_ff00_0000_0000_0000_0000_0000,
        [
          0x7f80_0000,
          0x7f7f_ffff,
          0x7f80_0000,
          0x7f7f_ffff,
          0x7f80_0000,
          0x7f7f_ffff,
          0x7f80_0000,
          0x7f7f_ffff,
        ],
      ),
      (
        0xc07e_ffff_ff00_0000_0000_0000_0000_0000,
        [
          0xff80_0000,
          0xff7f_ffff,
          0xff7f_ffff,
          0xff80_0000,
          0xff80_0000,
          0xff7f_ffff,
          0xff80_0000,
          0xff7f_ffff,
        ],
      ),
      (
        0x3f69_0000_0000_0000_0000_0000_0000_0000,
        [
          0x0000_0001,
          0x0000_0000,
          0x0000_0001,
          0x0000_0000,
          0x0000_0001,
          0x0000_0000,
          0x0000_0000,
          0x0000_0001,
        ],
      ),
      (
        0x3f80_ffff_fe00_0000_0000_0000_0000_0000,
        [
          0x0080_0000,
          0x007f_ffff,
          0x0080_0000,
          0x007f_ffff,
          0x0080_0000,
          0x007f_ffff,
          0x0080_0000,
          0x007f_ffff,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x0000_0001,
          0x0000_0000,
          0x0000_0001,
          0x0000_0000,
          0x0000_0000,
          0x0000_0000,
          0x0000_0000,
          0x0000_0001,
        ],
      ),
    ],
    |x, m| u128::from(x.round_to_f32(m).to_bits()),
  );

  check_golden_f128(
    F16,
    &[
      (
        0x3fff_0020_0000_0000_0000_0000_0000_0000,
        [
          0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c01,
        ],
      ),
      (
        0x3fff_0020_0000_0000_0000_0000_0000_0001,
        [
          0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c01, 0x3c01, 0x3c01, 0x3c01,
        ],
      ),
      (
        0xc00e_ffe0_0000_0000_0000_0000_0000_0000,
        [
          0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfbff, 0xfc00, 0xfbff,
        ],
      ),
      (
        0x3fe6_0000_0000_0000_0000_0000_0000_0001,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001,
        ],
      ),
      (
        0x0000_0000_0000_0000_0000_0000_0000_0001,
        [
          0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
      ),
    ],
    |x, m| u128::from(aliases::f16::round_from_f128(x, m).to_bits()),
  );
}

#[test]
fn const_round_from_f64() {
  const RESULTS: [u16; 8] = [
    aliases::f16::round_from_f64(0.1, RoundingMode::Up).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::Down).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::Ceiling).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::Floor).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::HalfUp).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::HalfDown).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::HalfEven).to_bits(),
    aliases::f16::round_from_f64(0.1, RoundingMode::Up05).to_bits(),
  ];
  assert_eq!(
    RESULTS,
    [
      0x2e67, 0x2e66, 0x2e67, 0x2e66, 0x2e66, 0x2e66, 0x2e66, 0x2e67
    ]
  );

  const SAT: u8 = f8e4m3::saturating_from_f64(465.0, RoundingMode::HalfEven).to_bits();
  const CHK: Option<u8> = match f8e4m3::checked_from_f64(464.0, RoundingMode::HalfEven) {
    Some(v) => Some(v.to_bits()),
    None => None,
  };
  const EX: Result<u16, crate::FromFloatError> = match aliases::f16::exact_from_f32(1.5) {
    Ok(v) => Ok(v.to_bits()),
    Err(e) => Err(e),
  };
  const BRIDGE: u16 =
    bf16::round_from_f128(aliases::f16::MAX.to_f128(), RoundingMode::Down).to_bits();
  const TO32: u32 = f8e4m3::MAX.to_f32().to_bits();
  const TO64: u64 = f8e4m3::MAX.to_f64().to_bits();
  assert_eq!(SAT, 0x7e);
  assert_eq!(CHK, Some(0x7e));
  assert_eq!(EX, Ok(0x3e00));
  assert_eq!(BRIDGE, 0x477f);
  assert_eq!(TO32, 448.0_f32.to_bits());
  assert_eq!(TO64, 448.0_f64.to_bits());
}
