//! Tests for generic float conversions ([`FloatSource`](crate::FloatSource), `round_from`,
//! `saturating_from`, `checked_from`, `exact_from` and `cast`) across every pair of floats, every
//! native integer, references, and every storage.

use num_bigint::BigInt;
use rustc_apfloat::ieee;
use std::{vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model, StoragePattern,
  convert::{APFLOAT_MODES, random_source},
  exact::{self, Exact},
  small_encodings,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, FloatSource, FromFloatError, Ieee, NanOnly,
  RoundingMode, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{MODES, Tier, floats::Words, tier},
};

#[inline(never)]
fn check_float_pair_trait<S, T>(src: Model, dst: Model, patterns: &[u128]) -> (usize, usize)
where
  S: BinaryFloat,
  S::Repr: StoragePattern,
  T: BinaryFloat,
  T::Repr: StoragePattern,
{
  let mut exact_ok = 0usize;
  let mut none_he = 0usize;
  for &bits in patterns {
    let x = <S as BinaryFloat>::from_bits(S::Repr::from_u128(bits));
    let exp_he = exact::convert_pattern(src, dst, bits, RoundingMode::HalfEven);
    let got_exact =
      <T as BinaryFloat>::exact_from(x).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
    assert_eq!(
      got_exact, exp_he.exact_bits,
      "exact_from {src:?}->{dst:?} bits={bits:#x}"
    );
    if got_exact.is_ok() {
      exact_ok += 1;
    }
    for mode in MODES {
      let exp = if mode.is_half_even() {
        exp_he
      } else {
        exact::convert_pattern(src, dst, bits, mode)
      };
      let got_round =
        <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(x, mode)).to_u128();
      assert_eq!(
        got_round, exp.round_bits,
        "round_from {src:?}->{dst:?} bits={bits:#x} mode={mode:?}"
      );
      let got_sat =
        <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::saturating_from(x, mode)).to_u128();
      assert_eq!(
        got_sat, exp.saturating_bits,
        "saturating_from {src:?}->{dst:?} bits={bits:#x} mode={mode:?}"
      );
      let got_chk = <T as BinaryFloat>::checked_from(x, mode)
        .map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
      assert_eq!(
        got_chk, exp.checked_bits,
        "checked_from {src:?}->{dst:?} bits={bits:#x} mode={mode:?}"
      );
      if mode.is_half_even() && got_chk.is_none() {
        none_he += 1;
      }
    }
  }
  (exact_ok, none_he)
}

#[inline(never)]
fn check_float_pair_with_cast<E, M, C, R, T>(
  src: Model,
  dst: Model,
  patterns: &[u128],
) -> (usize, usize)
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  T: BinaryFloat,
  T::Repr: StoragePattern,
{
  let counts = check_float_pair_trait::<Float<E, M, C, R>, T>(src, dst, patterns);
  for &bits in patterns {
    let x = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let exp = exact::convert_pattern(src, dst, bits, RoundingMode::HalfEven).round_bits;
    let got = <T as BinaryFloat>::to_bits(&x.cast::<T>()).to_u128();
    assert_eq!(got, exp, "cast {src:?}->{dst:?} bits={bits:#x}");
  }
  counts
}

fn miri_selects(src_idx: usize, dst_idx: usize) -> bool {
  !tier().is_miri() || dst_idx == (src_idx + 1) % 11 || dst_idx == (src_idx + 5) % 11
}

fn patterns_for_16bit(dst_idx: usize) -> Vec<u128> {
  match tier() {
    Tier::Full => ((dst_idx as u128)..65_536).step_by(5).collect(),
    Tier::Debug => ((dst_idx as u128)..65_536).step_by(509).collect(),
    Tier::Miri => small_encodings(16),
  }
}

fn patterns_for_wide(src: Model, dst: Model, seed: u64) -> Vec<u128> {
  let count = match tier() {
    Tier::Full => 1 << 13,
    Tier::Debug => 256,
    Tier::Miri => 4,
  };
  let mut words = Words::new(seed);
  (0..count)
    .map(|i| random_source(&mut words, src, dst, i))
    .collect()
}

macro_rules! check_karat_source_into_all {
  ($e:ty, $m:ty, $c:ty, $r:ty, $src_model:expr, $src_idx:expr, $pats_fn:expr) => {{
    let mut small_counts = [(0usize, 0usize); 7];
    if miri_selects($src_idx, 0) {
      let pats = ($pats_fn)(0, F16);
      small_counts[0] =
        check_float_pair_with_cast::<$e, $m, $c, $r, aliases::f16>($src_model, F16, &pats);
    }
    if miri_selects($src_idx, 1) {
      let pats = ($pats_fn)(1, BF16);
      small_counts[1] =
        check_float_pair_with_cast::<$e, $m, $c, $r, bf16>($src_model, BF16, &pats);
    }
    if miri_selects($src_idx, 2) {
      let pats = ($pats_fn)(2, F8E4M3);
      small_counts[2] =
        check_float_pair_with_cast::<$e, $m, $c, $r, f8e4m3>($src_model, F8E4M3, &pats);
    }
    if miri_selects($src_idx, 3) {
      let pats = ($pats_fn)(3, F8E5M2);
      small_counts[3] =
        check_float_pair_with_cast::<$e, $m, $c, $r, f8e5m2>($src_model, F8E5M2, &pats);
    }
    if miri_selects($src_idx, 4) {
      let pats = ($pats_fn)(4, F6E2M3);
      small_counts[4] =
        check_float_pair_with_cast::<$e, $m, $c, $r, f6e2m3>($src_model, F6E2M3, &pats);
    }
    if miri_selects($src_idx, 5) {
      let pats = ($pats_fn)(5, F6E3M2);
      small_counts[5] =
        check_float_pair_with_cast::<$e, $m, $c, $r, f6e3m2>($src_model, F6E3M2, &pats);
    }
    if miri_selects($src_idx, 6) {
      let pats = ($pats_fn)(6, F4E2M1);
      small_counts[6] =
        check_float_pair_with_cast::<$e, $m, $c, $r, f4e2m1>($src_model, F4E2M1, &pats);
    }
    if miri_selects($src_idx, 7) {
      let pats = ($pats_fn)(7, F32);
      let _ = check_float_pair_with_cast::<$e, $m, $c, $r, f32>($src_model, F32, &pats);
    }
    if miri_selects($src_idx, 8) {
      let pats = ($pats_fn)(8, F64);
      let _ = check_float_pair_with_cast::<$e, $m, $c, $r, f64>($src_model, F64, &pats);
    }
    if miri_selects($src_idx, 9) {
      let pats = ($pats_fn)(9, F80);
      let _ = check_float_pair_with_cast::<$e, $m, $c, $r, f80>($src_model, F80, &pats);
    }
    if miri_selects($src_idx, 10) {
      let pats = ($pats_fn)(10, F128);
      let _ = check_float_pair_with_cast::<$e, $m, $c, $r, aliases::f128>($src_model, F128, &pats);
    }
    small_counts
  }};
}

macro_rules! check_native_source_into_all {
  ($src_ty:ty, $src_model:expr, $src_idx:expr, $seed_base:expr) => {{
    if miri_selects($src_idx, 0) {
      let pats = patterns_for_wide($src_model, F16, $seed_base);
      let _ = check_float_pair_trait::<$src_ty, aliases::f16>($src_model, F16, &pats);
    }
    if miri_selects($src_idx, 1) {
      let pats = patterns_for_wide($src_model, BF16, $seed_base + 1);
      let _ = check_float_pair_trait::<$src_ty, bf16>($src_model, BF16, &pats);
    }
    if miri_selects($src_idx, 2) {
      let pats = patterns_for_wide($src_model, F8E4M3, $seed_base + 2);
      let _ = check_float_pair_trait::<$src_ty, f8e4m3>($src_model, F8E4M3, &pats);
    }
    if miri_selects($src_idx, 3) {
      let pats = patterns_for_wide($src_model, F8E5M2, $seed_base + 3);
      let _ = check_float_pair_trait::<$src_ty, f8e5m2>($src_model, F8E5M2, &pats);
    }
    if miri_selects($src_idx, 4) {
      let pats = patterns_for_wide($src_model, F6E2M3, $seed_base + 4);
      let _ = check_float_pair_trait::<$src_ty, f6e2m3>($src_model, F6E2M3, &pats);
    }
    if miri_selects($src_idx, 5) {
      let pats = patterns_for_wide($src_model, F6E3M2, $seed_base + 5);
      let _ = check_float_pair_trait::<$src_ty, f6e3m2>($src_model, F6E3M2, &pats);
    }
    if miri_selects($src_idx, 6) {
      let pats = patterns_for_wide($src_model, F4E2M1, $seed_base + 6);
      let _ = check_float_pair_trait::<$src_ty, f4e2m1>($src_model, F4E2M1, &pats);
    }
    if miri_selects($src_idx, 7) {
      let pats = patterns_for_wide($src_model, F32, $seed_base + 7);
      let _ = check_float_pair_trait::<$src_ty, f32>($src_model, F32, &pats);
    }
    if miri_selects($src_idx, 8) {
      let pats = patterns_for_wide($src_model, F64, $seed_base + 8);
      let _ = check_float_pair_trait::<$src_ty, f64>($src_model, F64, &pats);
    }
    if miri_selects($src_idx, 9) {
      let pats = patterns_for_wide($src_model, F80, $seed_base + 9);
      let _ = check_float_pair_trait::<$src_ty, f80>($src_model, F80, &pats);
    }
    if miri_selects($src_idx, 10) {
      let pats = patterns_for_wide($src_model, F128, $seed_base + 10);
      let _ = check_float_pair_trait::<$src_ty, aliases::f128>($src_model, F128, &pats);
    }
  }};
}

#[test]
fn between_floats_from_f16() {
  let _ = check_karat_source_into_all!(U5, U10, Ieee, u16, F16, 0, |dst_idx, _| {
    patterns_for_16bit(dst_idx)
  });
}

#[test]
fn between_floats_from_bf16() {
  let _ = check_karat_source_into_all!(U8, U7, Ieee, u16, BF16, 1, |dst_idx, _| {
    patterns_for_16bit(dst_idx)
  });
}

#[test]
fn between_floats_from_f8e4m3() {
  let all = small_encodings(8);
  let counts = check_karat_source_into_all!(U4, U3, NanOnly, u8, F8E4M3, 2, |_, _| all.clone());
  if !tier().is_miri() {
    assert_eq!(
      counts,
      [
        (256, 0),
        (256, 0),
        (256, 0),
        (138, 0),
        (64, 96),
        (64, 66),
        (16, 100),
      ]
    );
  }
}

#[test]
fn between_floats_from_f8e5m2() {
  let all = small_encodings(8);
  let counts = check_karat_source_into_all!(U5, U2, Ieee, u8, F8E5M2, 3, |_, _| all.clone());
  if !tier().is_miri() {
    assert_eq!(
      counts,
      [
        (256, 0),
        (256, 0),
        (142, 58),
        (256, 0),
        (40, 112),
        (64, 96),
        (16, 114),
      ]
    );
  }
}

#[test]
fn between_floats_from_f6e2m3() {
  let all = small_encodings(6);
  let counts = check_karat_source_into_all!(U2, U3, FiniteOnly, u8, F6E2M3, 4, |_, _| all.clone());
  if !tier().is_miri() {
    assert_eq!(
      counts,
      [
        (64, 0),
        (64, 0),
        (64, 0),
        (40, 0),
        (64, 0),
        (40, 0),
        (16, 4),
      ]
    );
  }
}

#[test]
fn between_floats_from_f6e3m2() {
  let all = small_encodings(6);
  let counts = check_karat_source_into_all!(U3, U2, FiniteOnly, u8, F6E3M2, 5, |_, _| all.clone());
  if !tier().is_miri() {
    assert_eq!(
      counts,
      [
        (64, 0),
        (64, 0),
        (64, 0),
        (64, 0),
        (40, 16),
        (64, 0),
        (16, 18),
      ]
    );
  }
}

#[test]
fn between_floats_from_f4e2m1() {
  let all = small_encodings(4);
  let counts = check_karat_source_into_all!(U2, U1, FiniteOnly, u8, F4E2M1, 6, |_, _| all.clone());
  if !tier().is_miri() {
    assert_eq!(counts, [(16, 0); 7]);
  }
}

#[test]
fn between_floats_from_f32() {
  check_native_source_into_all!(f32, F32, 7, 71_000);
}

#[test]
fn between_floats_from_f64() {
  check_native_source_into_all!(f64, F64, 8, 72_000);
}

#[test]
fn between_floats_from_f80() {
  let _ = check_karat_source_into_all!(U15, U64, X87, u128, F80, 9, |dst_idx, dst_model| {
    patterns_for_wide(F80, dst_model, 73_000 + dst_idx as u64)
  });
}

#[test]
fn between_floats_from_f128() {
  let _ = check_karat_source_into_all!(U15, U112, Ieee, u128, F128, 10, |dst_idx, dst_model| {
    patterns_for_wide(F128, dst_model, 74_000 + dst_idx as u64)
  });
}

#[test]
fn special_values_between_formats() {
  use FromFloatError::{Inexact, Infinite, Nan};

  type F16Arr = Float<U5, U10, Ieee, [u8; 2]>;
  type Bf16Arr = Float<U8, U7, Ieee, [u8; 2]>;
  type F8E4M3Arr = Float<U4, U3, NanOnly, [u8; 1]>;
  type F8E5M2Arr = Float<U5, U2, Ieee, [u8; 1]>;
  type F6E2M3Arr = Float<U2, U3, FiniteOnly, [u8; 1]>;
  type F6E3M2Arr = Float<U3, U2, FiniteOnly, [u8; 1]>;
  type F4E2M1Arr = Float<U2, U1, FiniteOnly, [u8; 1]>;
  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type F128Arr = Float<U15, U112, Ieee, [u64; 2]>;

  macro_rules! check_special_karat {
    ($src:ty, $src_arr:ty, $bits:expr, $dst:ty, $dst_arr:ty, $r:expr, $s:expr, $c:expr, $e:expr) => {{
      let x = <$src>::from_bits(StoragePattern::from_u128($bits));
      let xa = <$src_arr>::from_bits(StoragePattern::from_u128($bits));
      assert_eq!(x.cast::<$dst>().to_bits().to_u128(), $r);
      assert_eq!(xa.cast::<$dst_arr>().to_bits().to_u128(), $r);
      assert_eq!(<$dst>::exact_from(x).map(|v| v.to_bits().to_u128()), $e);
      assert_eq!(
        <$dst_arr>::exact_from(xa).map(|v| v.to_bits().to_u128()),
        $e
      );
      for mode in MODES {
        assert_eq!(<$dst>::round_from(x, mode).to_bits().to_u128(), $r);
        assert_eq!(<$dst_arr>::round_from(xa, mode).to_bits().to_u128(), $r);
        assert_eq!(<$dst>::saturating_from(x, mode).to_bits().to_u128(), $s);
        assert_eq!(
          <$dst_arr>::saturating_from(xa, mode).to_bits().to_u128(),
          $s
        );
        assert_eq!(
          <$dst>::checked_from(x, mode).map(|v| v.to_bits().to_u128()),
          $c
        );
        assert_eq!(
          <$dst_arr>::checked_from(xa, mode).map(|v| v.to_bits().to_u128()),
          $c
        );
      }
    }};
  }

  check_special_karat!(
    aliases::f16,
    F16Arr,
    0x7c01,
    bf16,
    Bf16Arr,
    0x7fc0,
    0x7fc0,
    Some(0x7fc0),
    Ok(0x7fc0)
  );
  check_special_karat!(
    aliases::f16,
    F16Arr,
    0xfe03,
    f8e5m2,
    F8E5M2Arr,
    0xfe,
    0xfe,
    Some(0xfe),
    Ok(0xfe)
  );
  check_special_karat!(
    aliases::f16,
    F16Arr,
    0xfe01,
    f8e4m3,
    F8E4M3Arr,
    0xff,
    0xff,
    Some(0xff),
    Ok(0xff)
  );
  check_special_karat!(
    aliases::f16,
    F16Arr,
    0xfe01,
    f6e3m2,
    F6E3M2Arr,
    0x00,
    0x00,
    None,
    Err(Nan)
  );
  check_special_karat!(
    f8e4m3,
    F8E4M3Arr,
    0xff,
    aliases::f16,
    F16Arr,
    0xfe00,
    0xfe00,
    Some(0xfe00),
    Ok(0xfe00)
  );
  check_special_karat!(
    f8e5m2,
    F8E5M2Arr,
    0x7d,
    f80,
    F80Arr,
    0x7fff_e000_0000_0000_0000,
    0x7fff_e000_0000_0000_0000,
    Some(0x7fff_e000_0000_0000_0000),
    Ok(0x7fff_e000_0000_0000_0000)
  );
  check_special_karat!(
    aliases::f16,
    F16Arr,
    0x7c00,
    f8e5m2,
    F8E5M2Arr,
    0x7c,
    0x7b,
    Some(0x7c),
    Ok(0x7c)
  );
  check_special_karat!(
    bf16,
    Bf16Arr,
    0xff80,
    f8e4m3,
    F8E4M3Arr,
    0xff,
    0xfe,
    None,
    Err(Infinite)
  );
  check_special_karat!(
    bf16,
    Bf16Arr,
    0xff80,
    f4e2m1,
    F4E2M1Arr,
    0xf,
    0xf,
    None,
    Err(Infinite)
  );

  // `f80` `+∞` into `f32` (native target).
  let f80_inf = f80::from_bits(0x7fff_8000_0000_0000_0000);
  let f80_inf_arr = F80Arr::from_bits(StoragePattern::from_u128(0x7fff_8000_0000_0000_0000));
  assert_eq!(f80_inf.cast::<f32>().to_bits(), 0x7f80_0000);
  assert_eq!(f80_inf_arr.cast::<f32>().to_bits(), 0x7f80_0000);
  assert_eq!(
    <f32 as BinaryFloat>::exact_from(f80_inf).map(f32::to_bits),
    Ok(0x7f80_0000)
  );
  for mode in MODES {
    assert_eq!(
      <f32 as BinaryFloat>::round_from(f80_inf, mode).to_bits(),
      0x7f80_0000
    );
    assert_eq!(
      <f32 as BinaryFloat>::saturating_from(f80_inf, mode).to_bits(),
      0x7f7f_ffff
    );
    assert_eq!(
      <f32 as BinaryFloat>::checked_from(f80_inf, mode).map(f32::to_bits),
      Some(0x7f80_0000)
    );
  }

  check_special_karat!(
    f80,
    F80Arr,
    0xbfff_0000_0000_0000_0000,
    aliases::f16,
    F16Arr,
    0x7e00,
    0x7e00,
    Some(0x7e00),
    Ok(0x7e00)
  );
  check_special_karat!(
    f80,
    F80Arr,
    0xffff_0000_0000_0000_0001,
    f6e2m3,
    F6E2M3Arr,
    0x00,
    0x00,
    None,
    Err(Nan)
  );
  check_special_karat!(
    f80,
    F80Arr,
    0x8000_8000_0000_0000_0000,
    aliases::f128,
    F128Arr,
    0x8001_0000_0000_0000_0000_0000_0000_0000,
    0x8001_0000_0000_0000_0000_0000_0000_0000,
    Some(0x8001_0000_0000_0000_0000_0000_0000_0000),
    Ok(0x8001_0000_0000_0000_0000_0000_0000_0000)
  );
  check_special_karat!(
    aliases::f16,
    F16Arr,
    0x8000,
    f4e2m1,
    F4E2M1Arr,
    0x8,
    0x8,
    Some(0x8),
    Ok(0x8)
  );

  // `f16` `0x8001` (`-2^-24`) into `f8e4m3` under `HalfEven`.
  let tiny = aliases::f16::from_bits(0x8001);
  let tiny_arr = F16Arr::from_bits(StoragePattern::from_u128(0x8001));
  assert_eq!(tiny.cast::<f8e4m3>().to_bits(), 0x80);
  assert_eq!(
    f8e4m3::round_from(tiny, RoundingMode::HalfEven).to_bits(),
    0x80
  );
  assert_eq!(
    F8E4M3Arr::round_from(tiny_arr, RoundingMode::HalfEven)
      .to_bits()
      .to_u128(),
    0x80
  );
  assert_eq!(
    f8e4m3::saturating_from(tiny, RoundingMode::HalfEven).to_bits(),
    0x80
  );
  assert_eq!(
    f8e4m3::checked_from(tiny, RoundingMode::HalfEven).map(|v| v.to_bits()),
    Some(0x80)
  );
  assert_eq!(f8e4m3::exact_from(tiny).map(|v| v.to_bits()), Err(Inexact));
}

#[inline(never)]
fn check_int_into_target<S, T>(dst: Model, samples: &[(S, bool, u128)]) -> (usize, usize)
where
  S: FloatSource + Copy,
  T: BinaryFloat,
  T::Repr: StoragePattern,
{
  let mut exact_ok = 0usize;
  let mut none_he = 0usize;
  for &(val, neg, mag) in samples {
    let exact_val = Exact {
      negative: neg && mag != 0,
      significand: BigInt::from(mag),
      exponent: 0,
    };
    let exp_he = exact::convert_number(dst, &exact_val, RoundingMode::HalfEven);
    let got_exact =
      <T as BinaryFloat>::exact_from(val).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
    assert_eq!(
      got_exact, exp_he.exact_bits,
      "int exact_from {dst:?} mag={mag} neg={neg}"
    );
    if got_exact.is_ok() {
      exact_ok += 1;
    }
    for mode in MODES {
      let exp = if mode.is_half_even() {
        exp_he
      } else {
        exact::convert_number(dst, &exact_val, mode)
      };
      let got_round =
        <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(val, mode)).to_u128();
      assert_eq!(
        got_round, exp.round_bits,
        "int round_from {dst:?} mag={mag} neg={neg} mode={mode:?}"
      );
      let got_sat =
        <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::saturating_from(val, mode)).to_u128();
      assert_eq!(
        got_sat, exp.saturating_bits,
        "int saturating_from {dst:?} mag={mag} neg={neg} mode={mode:?}"
      );
      let got_chk = <T as BinaryFloat>::checked_from(val, mode)
        .map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
      assert_eq!(
        got_chk, exp.checked_bits,
        "int checked_from {dst:?} mag={mag} neg={neg} mode={mode:?}"
      );
      if mode.is_half_even() && got_chk.is_none() {
        none_he += 1;
      }
    }
  }
  (exact_ok, none_he)
}

macro_rules! check_int_into_all_eleven {
  ($samples:expr) => {{
    let s = $samples;
    let _ = check_int_into_target::<_, aliases::f16>(F16, s);
    let _ = check_int_into_target::<_, bf16>(BF16, s);
    let _ = check_int_into_target::<_, f8e4m3>(F8E4M3, s);
    let _ = check_int_into_target::<_, f8e5m2>(F8E5M2, s);
    let _ = check_int_into_target::<_, f6e2m3>(F6E2M3, s);
    let _ = check_int_into_target::<_, f6e3m2>(F6E3M2, s);
    let _ = check_int_into_target::<_, f4e2m1>(F4E2M1, s);
    let _ = check_int_into_target::<_, f32>(F32, s);
    let _ = check_int_into_target::<_, f64>(F64, s);
    let _ = check_int_into_target::<_, f80>(F80, s);
    let _ = check_int_into_target::<_, aliases::f128>(F128, s);
  }};
}

macro_rules! check_int_into_seven_small {
  ($samples:expr) => {{
    let s = $samples;
    [
      check_int_into_target::<_, aliases::f16>(F16, s),
      check_int_into_target::<_, bf16>(BF16, s),
      check_int_into_target::<_, f8e4m3>(F8E4M3, s),
      check_int_into_target::<_, f8e5m2>(F8E5M2, s),
      check_int_into_target::<_, f6e2m3>(F6E2M3, s),
      check_int_into_target::<_, f6e3m2>(F6E3M2, s),
      check_int_into_target::<_, f4e2m1>(F4E2M1, s),
    ]
  }};
}

#[test]
fn from_integer_u8() {
  let samples: Vec<(u8, bool, u128)> = if tier().is_miri() {
    vec![
      (0, false, 0),
      (1, false, 1),
      (u8::MAX, false, u128::from(u8::MAX)),
    ]
  } else {
    (0..=u8::MAX).map(|n| (n, false, u128::from(n))).collect()
  };
  check_int_into_all_eleven!(&samples);
}

#[test]
fn from_integer_i8() {
  let samples: Vec<(i8, bool, u128)> = if tier().is_miri() {
    vec![
      (i8::MIN, true, 128),
      (-1, true, 1),
      (0, false, 0),
      (1, false, 1),
      (i8::MAX, false, 127),
    ]
  } else {
    (i8::MIN..=i8::MAX)
      .map(|n| (n, n < 0, u128::from(n.unsigned_abs())))
      .collect()
  };
  check_int_into_all_eleven!(&samples);
}

#[test]
fn from_integer_u16() {
  let samples: Vec<(u16, bool, u128)> = match tier() {
    Tier::Full => (0..=u16::MAX).map(|n| (n, false, u128::from(n))).collect(),
    Tier::Debug => (0..=u16::MAX)
      .step_by(257)
      .map(|n| (n, false, u128::from(n)))
      .collect(),
    Tier::Miri => vec![
      (0, false, 0),
      (1, false, 1),
      (u16::MAX, false, u128::from(u16::MAX)),
    ],
  };
  let counts = check_int_into_seven_small!(&samples);
  if tier().is_full() {
    assert_eq!(
      counts,
      [
        (7168, 16),
        (1280, 0),
        (55, 65_071),
        (60, 4096),
        (8, 65_528),
        (16, 65_506),
        (6, 65_529),
      ]
    );
  }
}

#[test]
fn from_integer_i16() {
  let samples: Vec<(i16, bool, u128)> = match tier() {
    Tier::Full => (i16::MIN..=i16::MAX)
      .map(|n| (n, n < 0, u128::from(n.unsigned_abs())))
      .collect(),
    Tier::Debug => (i16::MIN..=i16::MAX)
      .step_by(257)
      .map(|n| (n, n < 0, u128::from(n.unsigned_abs())))
      .collect(),
    Tier::Miri => vec![
      (i16::MIN, true, 32_768),
      (-1, true, 1),
      (0, false, 0),
      (1, false, 1),
      (i16::MAX, false, 32_767),
    ],
  };
  let counts = check_int_into_seven_small!(&samples);
  if tier().is_full() {
    assert_eq!(
      counts.map(|(ok, _)| ok),
      [12_288, 2304, 109, 112, 15, 31, 11]
    );
  }
}

fn random_u128_bitlen(words: &mut Words, max_bits: u32) -> u128 {
  let len = (words.next() % u64::from(max_bits + 1)) as u32;
  if len == 0 {
    return 0;
  }
  let raw = (u128::from(words.next()) << 64) | u128::from(words.next());
  raw & (u128::MAX >> (128 - len))
}

macro_rules! wide_unsigned_int_test {
  ($fn_name:ident, $ty:ident, $seed:expr) => {
    #[test]
    fn $fn_name() {
      let rand_n = match tier() {
        Tier::Full => 1 << 12,
        Tier::Debug => 64,
        Tier::Miri => 2,
      };
      let mut words = Words::new($seed);
      let mut values = vec![0 as $ty, 1 as $ty, $ty::MAX];
      for _ in 0..rand_n {
        values.push(random_u128_bitlen(&mut words, $ty::BITS) as $ty);
      }
      for &n in &values {
        assert_eq!(
          <f32 as BinaryFloat>::round_from(n, RoundingMode::HalfEven).to_bits(),
          (n as f32).to_bits()
        );
        assert_eq!(
          <f64 as BinaryFloat>::round_from(n, RoundingMode::HalfEven).to_bits(),
          (n as f64).to_bits()
        );
      }
      let samples: Vec<($ty, bool, u128)> =
        values.into_iter().map(|n| (n, false, n as u128)).collect();
      check_int_into_all_eleven!(&samples);
    }
  };
}

macro_rules! wide_signed_int_test {
  ($fn_name:ident, $ty:ident, $seed:expr) => {
    #[test]
    fn $fn_name() {
      let rand_n = match tier() {
        Tier::Full => 1 << 12,
        Tier::Debug => 64,
        Tier::Miri => 2,
      };
      let mut words = Words::new($seed);
      let mut values = vec![$ty::MIN, -1, 0, 1, $ty::MAX];
      for _ in 0..rand_n {
        let mag = random_u128_bitlen(&mut words, $ty::BITS - 1) as $ty;
        let v = if (words.next() & 1) == 0 { mag } else { -mag };
        values.push(v);
      }
      for &n in &values {
        assert_eq!(
          <f32 as BinaryFloat>::round_from(n, RoundingMode::HalfEven).to_bits(),
          (n as f32).to_bits()
        );
        assert_eq!(
          <f64 as BinaryFloat>::round_from(n, RoundingMode::HalfEven).to_bits(),
          (n as f64).to_bits()
        );
      }
      let samples: Vec<($ty, bool, u128)> = values
        .into_iter()
        .map(|n| (n, n < 0, n.unsigned_abs() as u128))
        .collect();
      check_int_into_all_eleven!(&samples);
    }
  };
}

wide_unsigned_int_test!(from_integer_u32, u32, 81_032);
wide_signed_int_test!(from_integer_i32, i32, 81_132);
wide_unsigned_int_test!(from_integer_u64, u64, 81_064);
wide_signed_int_test!(from_integer_i64, i64, 81_164);
wide_unsigned_int_test!(from_integer_u128, u128, 81_128);
wide_signed_int_test!(from_integer_i128, i128, 81_228);
wide_unsigned_int_test!(from_integer_usize, usize, 81_001);
wide_signed_int_test!(from_integer_isize, isize, 81_002);

#[inline(never)]
fn check_apfloat_from_ints<Ap, T>(seed: u64)
where
  Ap: rustc_apfloat::Float,
  T: BinaryFloat,
  T::Repr: StoragePattern,
{
  let count = match tier() {
    Tier::Full => 1 << 16,
    Tier::Debug => 1024,
    Tier::Miri => 8,
  };
  let mut words = Words::new(seed);
  let mut u_vals = vec![0u128, 1, u128::MAX];
  let mut i_vals = vec![i128::MIN, -1, 0, 1, i128::MAX];
  for _ in 0..count {
    u_vals.push(random_u128_bitlen(&mut words, 128));
    let mag = random_u128_bitlen(&mut words, 127) as i128;
    i_vals.push(if (words.next() & 1) == 0 { mag } else { -mag });
  }
  for &u in &u_vals {
    for (mode, ap_round) in APFLOAT_MODES {
      let expected = Ap::from_u128_r(u, ap_round).value.to_bits();
      let got = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(u, mode)).to_u128();
      assert_eq!(got, expected, "apfloat u128={u} mode={mode:?}");
    }
  }
  for &i in &i_vals {
    for (mode, ap_round) in APFLOAT_MODES {
      let expected = Ap::from_i128_r(i, ap_round).value.to_bits();
      let got = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(i, mode)).to_u128();
      assert_eq!(got, expected, "apfloat i128={i} mode={mode:?}");
    }
  }
}

#[test]
fn from_integers_apfloat() {
  check_apfloat_from_ints::<ieee::Half, aliases::f16>(82_001);
  check_apfloat_from_ints::<ieee::BFloat, bf16>(82_002);
  check_apfloat_from_ints::<ieee::Single, f32>(82_003);
  check_apfloat_from_ints::<ieee::Double, f64>(82_004);
  check_apfloat_from_ints::<ieee::X87DoubleExtended, f80>(82_005);
  check_apfloat_from_ints::<ieee::Quad, aliases::f128>(82_006);
  check_apfloat_from_ints::<ieee::Float8E5M2, f8e5m2>(82_007);
  check_apfloat_from_ints::<ieee::Float8E4M3FN, f8e4m3>(82_008);
}

#[test]
fn integer_tables_and_golden_rows() {
  use FromFloatError::{Inexact, NegOverflow, PosOverflow};
  use aliases::{f16, f128};

  type F16Arr = Float<U5, U10, Ieee, [u8; 2]>;
  type Bf16Arr = Float<U8, U7, Ieee, [u8; 2]>;
  type F8E4M3Arr = Float<U4, U3, NanOnly, [u8; 1]>;
  type F8E5M2Arr = Float<U5, U2, Ieee, [u8; 1]>;
  type F6E2M3Arr = Float<U2, U3, FiniteOnly, [u8; 1]>;
  type F6E3M2Arr = Float<U3, U2, FiniteOnly, [u8; 1]>;
  type F4E2M1Arr = Float<U2, U1, FiniteOnly, [u8; 1]>;
  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type F128Arr = Float<U15, U112, Ieee, [u64; 2]>;

  macro_rules! arr_of {
    (f16) => {
      F16Arr
    };
    (bf16) => {
      Bf16Arr
    };
    (f8e4m3) => {
      F8E4M3Arr
    };
    (f8e5m2) => {
      F8E5M2Arr
    };
    (f6e2m3) => {
      F6E2M3Arr
    };
    (f6e3m2) => {
      F6E3M2Arr
    };
    (f4e2m1) => {
      F4E2M1Arr
    };
    (f80) => {
      F80Arr
    };
    (f128) => {
      F128Arr
    };
  }

  macro_rules! check_int_table_karat {
    ($(($src:ty, $val:expr, $dst:ident, $r:expr, $s:expr, $c_he:expr, $c_dn:expr, $ex:expr)),+ $(,)?) => {$(
      {
        let n: $src = $val;
        assert_eq!(<$dst>::round_from(n, RoundingMode::HalfEven).to_bits().to_u128(), $r);
        assert_eq!(<arr_of!($dst)>::round_from(n, RoundingMode::HalfEven).to_bits().to_u128(), $r);
        assert_eq!(<$dst>::saturating_from(n, RoundingMode::HalfEven).to_bits().to_u128(), $s);
        assert_eq!(<arr_of!($dst)>::saturating_from(n, RoundingMode::HalfEven).to_bits().to_u128(), $s);
        assert_eq!(<$dst>::checked_from(n, RoundingMode::HalfEven).map(|v| v.to_bits().to_u128()), $c_he);
        assert_eq!(<arr_of!($dst)>::checked_from(n, RoundingMode::HalfEven).map(|v| v.to_bits().to_u128()), $c_he);
        assert_eq!(<$dst>::checked_from(n, RoundingMode::Down).map(|v| v.to_bits().to_u128()), $c_dn);
        assert_eq!(<arr_of!($dst)>::checked_from(n, RoundingMode::Down).map(|v| v.to_bits().to_u128()), $c_dn);
        assert_eq!(<$dst>::exact_from(n).map(|v| v.to_bits().to_u128()), $ex);
        assert_eq!(<arr_of!($dst)>::exact_from(n).map(|v| v.to_bits().to_u128()), $ex);
      }
    )+};
  }

  macro_rules! check_int_table_native {
    ($(($src:ty, $val:expr, $dst:ty, $r:expr, $s:expr, $c_he:expr, $c_dn:expr, $ex:expr)),+ $(,)?) => {$(
      {
        let n: $src = $val;
        assert_eq!(<$dst as BinaryFloat>::to_bits(&<$dst as BinaryFloat>::round_from(n, RoundingMode::HalfEven)).to_u128(), $r);
        assert_eq!(<$dst as BinaryFloat>::to_bits(&<$dst as BinaryFloat>::saturating_from(n, RoundingMode::HalfEven)).to_u128(), $s);
        assert_eq!(<$dst as BinaryFloat>::checked_from(n, RoundingMode::HalfEven).map(|v| <$dst as BinaryFloat>::to_bits(&v).to_u128()), $c_he);
        assert_eq!(<$dst as BinaryFloat>::checked_from(n, RoundingMode::Down).map(|v| <$dst as BinaryFloat>::to_bits(&v).to_u128()), $c_dn);
        assert_eq!(<$dst as BinaryFloat>::exact_from(n).map(|v| <$dst as BinaryFloat>::to_bits(&v).to_u128()), $ex);
      }
    )+};
  }

  check_int_table_karat!(
    (
      u8,
      0,
      bf16,
      0x0000,
      0x0000,
      Some(0x0000),
      Some(0x0000),
      Ok(0x0000)
    ),
    (
      i32,
      -1,
      f8e4m3,
      0xb8,
      0xb8,
      Some(0xb8),
      Some(0xb8),
      Ok(0xb8)
    ),
    (
      u16,
      300,
      f8e4m3,
      0x79,
      0x79,
      Some(0x79),
      Some(0x79),
      Err(Inexact)
    ),
    (
      u16,
      464,
      f8e4m3,
      0x7e,
      0x7e,
      Some(0x7e),
      Some(0x7e),
      Err(PosOverflow)
    ),
    (
      i16,
      -465,
      f8e4m3,
      0xff,
      0xfe,
      None,
      Some(0xfe),
      Err(NegOverflow)
    ),
    (
      u8,
      255,
      f8e5m2,
      0x5c,
      0x5c,
      Some(0x5c),
      Some(0x5b),
      Err(Inexact)
    ),
    (
      u32,
      100_000,
      f8e5m2,
      0x7c,
      0x7b,
      None,
      None,
      Err(PosOverflow)
    ),
    (i8, -8, f6e2m3, 0x3f, 0x3f, None, None, Err(NegOverflow)),
    (u8, 7, f4e2m1, 0x7, 0x7, None, Some(0x7), Err(PosOverflow)),
    (
      u16,
      65_535,
      f16,
      0x7c00,
      0x7bff,
      None,
      Some(0x7bff),
      Err(PosOverflow)
    ),
    (
      u32,
      2049,
      f16,
      0x6800,
      0x6800,
      Some(0x6800),
      Some(0x6800),
      Err(Inexact)
    ),
    (
      u64,
      18_446_744_073_709_551_615,
      f80,
      0x403e_ffff_ffff_ffff_ffff,
      0x403e_ffff_ffff_ffff_ffff,
      Some(0x403e_ffff_ffff_ffff_ffff),
      Some(0x403e_ffff_ffff_ffff_ffff),
      Ok(0x403e_ffff_ffff_ffff_ffff)
    ),
    (
      i128,
      -170_141_183_460_469_231_731_687_303_715_884_105_728,
      f128,
      0xc07e_0000_0000_0000_0000_0000_0000_0000,
      0xc07e_0000_0000_0000_0000_0000_0000_0000,
      Some(0xc07e_0000_0000_0000_0000_0000_0000_0000),
      Some(0xc07e_0000_0000_0000_0000_0000_0000_0000),
      Ok(0xc07e_0000_0000_0000_0000_0000_0000_0000)
    ),
  );

  check_int_table_native!(
    (
      u128,
      340_282_366_920_938_463_463_374_607_431_768_211_455,
      f32,
      0x7f80_0000,
      0x7f7f_ffff,
      None,
      Some(0x7f7f_ffff),
      Err(PosOverflow)
    ),
    (
      u64,
      1_152_921_573_326_323_713,
      f32,
      0x5d80_0001,
      0x5d80_0001,
      Some(0x5d80_0001),
      Some(0x5d80_0000),
      Err(Inexact)
    ),
    (
      i64,
      -9_223_372_036_854_775_808,
      f64,
      0xc3e0_0000_0000_0000,
      0xc3e0_0000_0000_0000,
      Some(0xc3e0_0000_0000_0000),
      Some(0xc3e0_0000_0000_0000),
      Ok(0xc3e0_0000_0000_0000)
    ),
  );

  macro_rules! check_golden_one {
    (@target f32, $n:ident, $expected:ident) => {
      for (mode, exp) in MODES.into_iter().zip($expected) {
        assert_eq!(
          u128::from(<f32 as BinaryFloat>::round_from($n, mode).to_bits()),
          exp
        );
      }
    };
    (@target f64, $n:ident, $expected:ident) => {
      for (mode, exp) in MODES.into_iter().zip($expected) {
        assert_eq!(
          u128::from(<f64 as BinaryFloat>::round_from($n, mode).to_bits()),
          exp
        );
      }
    };
    (@target $dst:ident, $n:ident, $expected:ident) => {
      for (mode, exp) in MODES.into_iter().zip($expected) {
        assert_eq!(<$dst>::round_from($n, mode).to_bits().to_u128(), exp);
        assert_eq!(
          <arr_of!($dst)>::round_from($n, mode).to_bits().to_u128(),
          exp
        );
      }
    };
  }

  macro_rules! check_golden_rows {
    ($(($src:ty, $val:expr, $dst:ident, [$($b:expr),+])),+ $(,)?) => {$(
      {
        let n: $src = $val;
        let expected: [u128; 8] = [$($b),+];
        check_golden_one!(@target $dst, n, expected);
      }
    )+};
  }

  check_golden_rows!(
    (
      u16,
      2049,
      f16,
      [
        0x6801, 0x6800, 0x6801, 0x6800, 0x6801, 0x6800, 0x6800, 0x6801
      ]
    ),
    (
      u16,
      65519,
      f16,
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7bff, 0x7bff, 0x7bff, 0x7bff
      ]
    ),
    (
      u16,
      65535,
      f16,
      [
        0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff
      ]
    ),
    (
      i32,
      -65520,
      f16,
      [
        0xfc00, 0xfbff, 0xfbff, 0xfc00, 0xfc00, 0xfbff, 0xfc00, 0xfbff
      ]
    ),
    (
      u16,
      257,
      bf16,
      [
        0x4381, 0x4380, 0x4381, 0x4380, 0x4381, 0x4380, 0x4380, 0x4381
      ]
    ),
    (
      i16,
      -259,
      bf16,
      [
        0xc382, 0xc381, 0xc381, 0xc382, 0xc382, 0xc381, 0xc382, 0xc381
      ]
    ),
    (
      u128,
      340282366920938463463374607431768211455,
      bf16,
      [
        0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f
      ]
    ),
    (
      u16,
      449,
      f8e4m3,
      [0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e, 0x7e, 0x7e]
    ),
    (
      i16,
      -464,
      f8e4m3,
      [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xfe, 0xfe, 0xfe]
    ),
    (
      i16,
      -465,
      f8e4m3,
      [0xff, 0xfe, 0xfe, 0xff, 0xff, 0xff, 0xff, 0xfe]
    ),
    (
      u8,
      9,
      f8e5m2,
      [0x49, 0x48, 0x49, 0x48, 0x49, 0x48, 0x48, 0x49]
    ),
    (
      u8,
      11,
      f8e5m2,
      [0x4a, 0x49, 0x4a, 0x49, 0x4a, 0x49, 0x4a, 0x49]
    ),
    (
      i64,
      -9223372036854775808,
      f8e5m2,
      [0xfc, 0xfb, 0xfb, 0xfc, 0xfc, 0xfc, 0xfc, 0xfb]
    ),
    (
      u8,
      8,
      f6e2m3,
      [0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f, 0x1f]
    ),
    (
      i8,
      -7,
      f6e2m3,
      [0x3e, 0x3e, 0x3e, 0x3e, 0x3e, 0x3e, 0x3e, 0x3e]
    ),
    (
      u8,
      9,
      f6e3m2,
      [0x19, 0x18, 0x19, 0x18, 0x19, 0x18, 0x18, 0x19]
    ),
    (u8, 5, f4e2m1, [0x7, 0x6, 0x7, 0x6, 0x7, 0x6, 0x6, 0x7]),
    (i8, -7, f4e2m1, [0xf, 0xf, 0xf, 0xf, 0xf, 0xf, 0xf, 0xf]),
    (
      u32,
      16777217,
      f32,
      [
        0x4b800001, 0x4b800000, 0x4b800001, 0x4b800000, 0x4b800001, 0x4b800000, 0x4b800000,
        0x4b800001
      ]
    ),
    (
      u32,
      4294967295,
      f32,
      [
        0x4f800000, 0x4f7fffff, 0x4f800000, 0x4f7fffff, 0x4f800000, 0x4f800000, 0x4f800000,
        0x4f7fffff
      ]
    ),
    (
      u128,
      340282366920938463463374607431768211455,
      f32,
      [
        0x7f800000, 0x7f7fffff, 0x7f800000, 0x7f7fffff, 0x7f800000, 0x7f800000, 0x7f800000,
        0x7f7fffff
      ]
    ),
    (
      u128,
      340282356779733661637539395458142568448,
      f32,
      [
        0x7f800000, 0x7f7fffff, 0x7f800000, 0x7f7fffff, 0x7f800000, 0x7f7fffff, 0x7f800000,
        0x7f7fffff
      ]
    ),
    (
      i128,
      -170141183460469231731687303715884105728,
      f32,
      [
        0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff000000,
        0xff000000
      ]
    ),
    (
      u64,
      9007199254740993,
      f64,
      [
        0x4340000000000001,
        0x4340000000000000,
        0x4340000000000001,
        0x4340000000000000,
        0x4340000000000001,
        0x4340000000000000,
        0x4340000000000000,
        0x4340000000000001
      ]
    ),
    (
      i64,
      -9007199254740995,
      f64,
      [
        0xc340000000000002,
        0xc340000000000001,
        0xc340000000000001,
        0xc340000000000002,
        0xc340000000000002,
        0xc340000000000001,
        0xc340000000000002,
        0xc340000000000001
      ]
    ),
    (
      u64,
      18446744073709551615,
      f64,
      [
        0x43f0000000000000,
        0x43efffffffffffff,
        0x43f0000000000000,
        0x43efffffffffffff,
        0x43f0000000000000,
        0x43f0000000000000,
        0x43f0000000000000,
        0x43efffffffffffff
      ]
    ),
    (
      u128,
      170141183460469250621153235194464960513,
      f64,
      [
        0x47e0000000000001,
        0x47e0000000000000,
        0x47e0000000000001,
        0x47e0000000000000,
        0x47e0000000000001,
        0x47e0000000000001,
        0x47e0000000000001,
        0x47e0000000000001
      ]
    ),
    (
      u64,
      18446744073709551615,
      f80,
      [
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff,
        0x403effffffffffffffff
      ]
    ),
    (
      u128,
      18446744073709551617,
      f80,
      [
        0x403f8000000000000001,
        0x403f8000000000000000,
        0x403f8000000000000001,
        0x403f8000000000000000,
        0x403f8000000000000001,
        0x403f8000000000000000,
        0x403f8000000000000000,
        0x403f8000000000000001
      ]
    ),
    (
      i128,
      -36893488147419103238,
      f80,
      [
        0xc0408000000000000002,
        0xc0408000000000000001,
        0xc0408000000000000001,
        0xc0408000000000000002,
        0xc0408000000000000002,
        0xc0408000000000000001,
        0xc0408000000000000002,
        0xc0408000000000000001
      ]
    ),
    (
      u128,
      340282366920938463463374607431768211455,
      f80,
      [
        0x407f8000000000000000,
        0x407effffffffffffffff,
        0x407f8000000000000000,
        0x407effffffffffffffff,
        0x407f8000000000000000,
        0x407f8000000000000000,
        0x407f8000000000000000,
        0x407effffffffffffffff
      ]
    ),
    (
      u128,
      10384593717069655257060992658440193,
      f128,
      [
        0x40700000000000000000000000000001,
        0x40700000000000000000000000000000,
        0x40700000000000000000000000000001,
        0x40700000000000000000000000000000,
        0x40700000000000000000000000000001,
        0x40700000000000000000000000000000,
        0x40700000000000000000000000000000,
        0x40700000000000000000000000000001
      ]
    ),
    (
      i128,
      -20769187434139310514121985316880390,
      f128,
      [
        0xc0710000000000000000000000000002,
        0xc0710000000000000000000000000001,
        0xc0710000000000000000000000000001,
        0xc0710000000000000000000000000002,
        0xc0710000000000000000000000000002,
        0xc0710000000000000000000000000001,
        0xc0710000000000000000000000000002,
        0xc0710000000000000000000000000001
      ]
    ),
    (
      i128,
      170141183460469231731687303715884105727,
      f128,
      [
        0x407e0000000000000000000000000000,
        0x407dffffffffffffffffffffffffffff,
        0x407e0000000000000000000000000000,
        0x407dffffffffffffffffffffffffffff,
        0x407e0000000000000000000000000000,
        0x407e0000000000000000000000000000,
        0x407e0000000000000000000000000000,
        0x407dffffffffffffffffffffffffffff
      ]
    ),
  );
}

#[inline(never)]
fn convert_slice<S: BinaryFloat, T: BinaryFloat>(values: &[S], mode: RoundingMode) -> Vec<T> {
  values.iter().map(|v| T::round_from(v, mode)).collect()
}

#[inline(never)]
fn check_refs<S: FloatSource + Copy, T: BinaryFloat>(val: S)
where
  T::Repr: StoragePattern,
{
  let r1 = &val;
  let r2 = &r1;
  let ex0 = <T as BinaryFloat>::exact_from(val).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
  let ex1 = <T as BinaryFloat>::exact_from(r1).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
  let ex2 = <T as BinaryFloat>::exact_from(r2).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
  assert_eq!(ex0, ex1);
  assert_eq!(ex0, ex2);
  for mode in MODES {
    let a0 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(val, mode)).to_u128();
    let a1 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(r1, mode)).to_u128();
    let a2 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::round_from(r2, mode)).to_u128();
    assert_eq!(a0, a1);
    assert_eq!(a0, a2);

    let s0 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::saturating_from(val, mode)).to_u128();
    let s1 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::saturating_from(r1, mode)).to_u128();
    let s2 = <T as BinaryFloat>::to_bits(&<T as BinaryFloat>::saturating_from(r2, mode)).to_u128();
    assert_eq!(s0, s1);
    assert_eq!(s0, s2);

    let c0 = <T as BinaryFloat>::checked_from(val, mode)
      .map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
    let c1 =
      <T as BinaryFloat>::checked_from(r1, mode).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
    let c2 =
      <T as BinaryFloat>::checked_from(r2, mode).map(|v| <T as BinaryFloat>::to_bits(&v).to_u128());
    assert_eq!(c0, c1);
    assert_eq!(c0, c2);
  }
}

#[test]
fn generic_function_and_references() {
  // `f16` -> `f32`
  let f16_bits: [u128; 6] = [0x0000, 0x8000, 0x0001, 0x3c00, 0x7bff, 0x7c01];
  let f16_vals: Vec<aliases::f16> = f16_bits
    .iter()
    .map(|&b| aliases::f16::from_bits(b as u16))
    .collect();
  for mode in MODES {
    let out: Vec<f32> = convert_slice(&f16_vals, mode);
    for (&b, y) in f16_bits.iter().zip(&out) {
      let exp = exact::convert_pattern(F16, F32, b, mode).round_bits;
      assert_eq!(u128::from(y.to_bits()), exp);
    }
  }

  // `f32` -> `f8e4m3`
  let f32_bits: [u32; 6] = [
    0x0000_0000,
    0x3e99_999a,
    0x43e8_0000,
    0x43e8_8000,
    0x7f80_0000,
    0xff80_0001,
  ];
  let f32_vals: Vec<f32> = f32_bits.iter().map(|&b| f32::from_bits(b)).collect();
  for mode in MODES {
    let out: Vec<f8e4m3> = convert_slice(&f32_vals, mode);
    for (&b, y) in f32_bits.iter().zip(&out) {
      let exp = exact::convert_pattern(F32, F8E4M3, u128::from(b), mode).round_bits;
      assert_eq!(u128::from(y.to_bits()), exp);
    }
  }

  // `f80` in `[u32; 3]` -> `bf16` in `[u8; 2]`
  type F80x3 = Float<U15, U64, X87, [u32; 3]>;
  type Bf16x2 = Float<U8, U7, Ieee, [u8; 2]>;
  let f80_bits: [u128; 6] = [
    0x0000_0000_0000_0000_0000,
    0x3fff_8000_0000_0000_0000,
    0x4008_8080_0000_0000_0000,
    0x8000_8000_0000_0000_0000,
    0xbfff_0000_0000_0000_0000,
    0x7fff_8000_0000_0000_0001,
  ];
  let f80_vals: Vec<F80x3> = f80_bits
    .iter()
    .map(|&b| F80x3::from_bits(StoragePattern::from_u128(b)))
    .collect();
  for mode in MODES {
    let out: Vec<Bf16x2> = convert_slice(&f80_vals, mode);
    for (&b, y) in f80_bits.iter().zip(&out) {
      let exp = exact::convert_pattern(F80, BF16, b, mode).round_bits;
      assert_eq!(y.to_bits().to_u128(), exp);
    }
  }

  // `x`, `&x` and `&&x` parity.
  check_refs::<u16, aliases::f16>(2049);
  check_refs::<u16, f8e4m3>(465);
  check_refs::<i64, f32>(-9_007_199_254_740_995);
  check_refs::<i128, aliases::f128>(i128::MIN);
  check_refs::<aliases::f16, f8e5m2>(aliases::f16::from_bits(0x7c00));
  check_refs::<f32, bf16>(0.3_f32);
  check_refs::<f80, f6e2m3>(f80::from_bits(0xbfff_0000_0000_0000_0000));
}

#[inline(never)]
fn check_inherent_vs_trait<E, M, C, R>(patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  type F<E, M, C, R> = Float<E, M, C, R>;
  let modes = [RoundingMode::HalfEven, RoundingMode::Up05];
  let int_sources: [i32; 4] = [-465, 0, 257, 65_535];

  for &bits in patterns {
    let src = F::<E, M, C, R>::from_bits(R::from_u128(bits));
    assert_eq!(
      F::<E, M, C, R>::exact_from(src).map(|v| v.to_bits().to_u128()),
      <F<E, M, C, R> as BinaryFloat>::exact_from(src).map(|v| v.to_bits().to_u128())
    );
    assert_eq!(
      bf16::exact_from(src).map(|v| v.to_bits()),
      <bf16 as BinaryFloat>::exact_from(src).map(|v| v.to_bits())
    );
    assert_eq!(
      src.cast::<bf16>().to_bits(),
      bf16::round_from(src, RoundingMode::HalfEven).to_bits()
    );
    for mode in modes {
      assert_eq!(
        F::<E, M, C, R>::round_from(src, mode).to_bits().to_u128(),
        <F<E, M, C, R> as BinaryFloat>::round_from(src, mode)
          .to_bits()
          .to_u128()
      );
      assert_eq!(
        F::<E, M, C, R>::saturating_from(src, mode)
          .to_bits()
          .to_u128(),
        <F<E, M, C, R> as BinaryFloat>::saturating_from(src, mode)
          .to_bits()
          .to_u128()
      );
      assert_eq!(
        F::<E, M, C, R>::checked_from(src, mode).map(|v| v.to_bits().to_u128()),
        <F<E, M, C, R> as BinaryFloat>::checked_from(src, mode).map(|v| v.to_bits().to_u128())
      );
    }
  }

  for n in int_sources {
    assert_eq!(
      F::<E, M, C, R>::exact_from(n).map(|v| v.to_bits().to_u128()),
      <F<E, M, C, R> as BinaryFloat>::exact_from(n).map(|v| v.to_bits().to_u128())
    );
    for mode in modes {
      assert_eq!(
        F::<E, M, C, R>::round_from(n, mode).to_bits().to_u128(),
        <F<E, M, C, R> as BinaryFloat>::round_from(n, mode)
          .to_bits()
          .to_u128()
      );
      assert_eq!(
        F::<E, M, C, R>::saturating_from(n, mode)
          .to_bits()
          .to_u128(),
        <F<E, M, C, R> as BinaryFloat>::saturating_from(n, mode)
          .to_bits()
          .to_u128()
      );
      assert_eq!(
        F::<E, M, C, R>::checked_from(n, mode).map(|v| v.to_bits().to_u128()),
        <F<E, M, C, R> as BinaryFloat>::checked_from(n, mode).map(|v| v.to_bits().to_u128())
      );
    }
  }

  for &bits in patterns {
    let val = F::<E, M, C, R>::from_bits(R::from_u128(bits));
    assert_eq!(
      val.to_int_checked::<i32>(),
      <F<E, M, C, R> as BinaryFloat>::to_int_checked::<i32>(&val)
    );
    assert_eq!(
      val.to_int_saturating::<i32>(),
      <F<E, M, C, R> as BinaryFloat>::to_int_saturating::<i32>(&val)
    );
    assert_eq!(
      val.to_int_checked::<u128>(),
      <F<E, M, C, R> as BinaryFloat>::to_int_checked::<u128>(&val)
    );
    assert_eq!(
      val.to_int_saturating::<u128>(),
      <F<E, M, C, R> as BinaryFloat>::to_int_saturating::<u128>(&val)
    );
    if val.to_int_checked::<i32>().is_some() {
      assert_eq!(
        val.to_int_strict::<i32>(),
        <F<E, M, C, R> as BinaryFloat>::to_int_strict::<i32>(&val)
      );
    }
  }
}

fn sample_32(bits: u32, seed: u64) -> Vec<u128> {
  let limit = if tier().is_miri() { 8 } else { 32 };
  if bits <= 4 {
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

macro_rules! check_storage_inherent_fn {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $pats:expr) => {{
    #[inline(never)]
    fn $fn_name(pats: &[u128]) {
      check_inherent_vs_trait::<$e, $m, $c, $r>(pats);
    }
    $fn_name($pats);
  }};
}

#[test]
fn inherent_matches_trait_all_storages() {
  let p_f16 = sample_32(16, 90_001);
  check_storage_inherent_fn!(f16_u16, U5, U10, Ieee, u16, &p_f16);
  check_storage_inherent_fn!(f16_u32, U5, U10, Ieee, u32, &p_f16);
  check_storage_inherent_fn!(f16_u128, U5, U10, Ieee, u128, &p_f16);
  check_storage_inherent_fn!(f16_u8_2, U5, U10, Ieee, [u8; 2], &p_f16);
  check_storage_inherent_fn!(f16_u8_3, U5, U10, Ieee, [u8; 3], &p_f16);
  check_storage_inherent_fn!(f16_u16_1, U5, U10, Ieee, [u16; 1], &p_f16);
  check_storage_inherent_fn!(f16_u64_1, U5, U10, Ieee, [u64; 1], &p_f16);
  check_storage_inherent_fn!(f16_u128_1, U5, U10, Ieee, [u128; 1], &p_f16);

  let p_bf16 = sample_32(16, 90_002);
  check_storage_inherent_fn!(bf16_u16, U8, U7, Ieee, u16, &p_bf16);
  check_storage_inherent_fn!(bf16_u32, U8, U7, Ieee, u32, &p_bf16);
  check_storage_inherent_fn!(bf16_u8_2, U8, U7, Ieee, [u8; 2], &p_bf16);
  check_storage_inherent_fn!(bf16_u8_3, U8, U7, Ieee, [u8; 3], &p_bf16);
  check_storage_inherent_fn!(bf16_u16_1, U8, U7, Ieee, [u16; 1], &p_bf16);
  check_storage_inherent_fn!(bf16_u64_1, U8, U7, Ieee, [u64; 1], &p_bf16);
  check_storage_inherent_fn!(bf16_u128_1, U8, U7, Ieee, [u128; 1], &p_bf16);

  let p_e4m3 = sample_32(8, 90_003);
  check_storage_inherent_fn!(e4m3_u8, U4, U3, NanOnly, u8, &p_e4m3);
  check_storage_inherent_fn!(e4m3_u32, U4, U3, NanOnly, u32, &p_e4m3);
  check_storage_inherent_fn!(e4m3_u8_1, U4, U3, NanOnly, [u8; 1], &p_e4m3);
  check_storage_inherent_fn!(e4m3_u8_2, U4, U3, NanOnly, [u8; 2], &p_e4m3);
  check_storage_inherent_fn!(e4m3_u16_1, U4, U3, NanOnly, [u16; 1], &p_e4m3);
  check_storage_inherent_fn!(e4m3_u64_1, U4, U3, NanOnly, [u64; 1], &p_e4m3);
  check_storage_inherent_fn!(e4m3_u128_1, U4, U3, NanOnly, [u128; 1], &p_e4m3);

  let p_e5m2 = sample_32(8, 90_004);
  check_storage_inherent_fn!(e5m2_u8, U5, U2, Ieee, u8, &p_e5m2);
  check_storage_inherent_fn!(e5m2_u32, U5, U2, Ieee, u32, &p_e5m2);
  check_storage_inherent_fn!(e5m2_u8_1, U5, U2, Ieee, [u8; 1], &p_e5m2);
  check_storage_inherent_fn!(e5m2_u8_2, U5, U2, Ieee, [u8; 2], &p_e5m2);
  check_storage_inherent_fn!(e5m2_u16_1, U5, U2, Ieee, [u16; 1], &p_e5m2);
  check_storage_inherent_fn!(e5m2_u64_1, U5, U2, Ieee, [u64; 1], &p_e5m2);
  check_storage_inherent_fn!(e5m2_u128_1, U5, U2, Ieee, [u128; 1], &p_e5m2);

  let p_e2m3 = sample_32(6, 90_005);
  check_storage_inherent_fn!(e2m3_u8, U2, U3, FiniteOnly, u8, &p_e2m3);
  check_storage_inherent_fn!(e2m3_u32, U2, U3, FiniteOnly, u32, &p_e2m3);
  check_storage_inherent_fn!(e2m3_u8_1, U2, U3, FiniteOnly, [u8; 1], &p_e2m3);
  check_storage_inherent_fn!(e2m3_u8_2, U2, U3, FiniteOnly, [u8; 2], &p_e2m3);
  check_storage_inherent_fn!(e2m3_u16_1, U2, U3, FiniteOnly, [u16; 1], &p_e2m3);
  check_storage_inherent_fn!(e2m3_u64_1, U2, U3, FiniteOnly, [u64; 1], &p_e2m3);
  check_storage_inherent_fn!(e2m3_u128_1, U2, U3, FiniteOnly, [u128; 1], &p_e2m3);

  let p_e3m2 = sample_32(6, 90_006);
  check_storage_inherent_fn!(e3m2_u8, U3, U2, FiniteOnly, u8, &p_e3m2);
  check_storage_inherent_fn!(e3m2_u32, U3, U2, FiniteOnly, u32, &p_e3m2);
  check_storage_inherent_fn!(e3m2_u8_1, U3, U2, FiniteOnly, [u8; 1], &p_e3m2);
  check_storage_inherent_fn!(e3m2_u8_2, U3, U2, FiniteOnly, [u8; 2], &p_e3m2);
  check_storage_inherent_fn!(e3m2_u16_1, U3, U2, FiniteOnly, [u16; 1], &p_e3m2);
  check_storage_inherent_fn!(e3m2_u64_1, U3, U2, FiniteOnly, [u64; 1], &p_e3m2);
  check_storage_inherent_fn!(e3m2_u128_1, U3, U2, FiniteOnly, [u128; 1], &p_e3m2);

  let p_e2m1 = sample_32(4, 90_007);
  check_storage_inherent_fn!(e2m1_u8, U2, U1, FiniteOnly, u8, &p_e2m1);
  check_storage_inherent_fn!(e2m1_u32, U2, U1, FiniteOnly, u32, &p_e2m1);
  check_storage_inherent_fn!(e2m1_u8_1, U2, U1, FiniteOnly, [u8; 1], &p_e2m1);
  check_storage_inherent_fn!(e2m1_u8_2, U2, U1, FiniteOnly, [u8; 2], &p_e2m1);
  check_storage_inherent_fn!(e2m1_u16_1, U2, U1, FiniteOnly, [u16; 1], &p_e2m1);
  check_storage_inherent_fn!(e2m1_u64_1, U2, U1, FiniteOnly, [u64; 1], &p_e2m1);
  check_storage_inherent_fn!(e2m1_u128_1, U2, U1, FiniteOnly, [u128; 1], &p_e2m1);

  let p_f80 = sample_32(80, 90_008);
  check_storage_inherent_fn!(f80_u128, U15, U64, X87, u128, &p_f80);
  check_storage_inherent_fn!(f80_u8_10, U15, U64, X87, [u8; 10], &p_f80);
  check_storage_inherent_fn!(f80_u16_5, U15, U64, X87, [u16; 5], &p_f80);
  check_storage_inherent_fn!(f80_u32_3, U15, U64, X87, [u32; 3], &p_f80);
  check_storage_inherent_fn!(f80_u64_2, U15, U64, X87, [u64; 2], &p_f80);
  check_storage_inherent_fn!(f80_u128_1, U15, U64, X87, [u128; 1], &p_f80);
  check_storage_inherent_fn!(f80_u64_3, U15, U64, X87, [u64; 3], &p_f80);

  let p_f128 = sample_32(128, 90_009);
  check_storage_inherent_fn!(f128_u128, U15, U112, Ieee, u128, &p_f128);
  check_storage_inherent_fn!(f128_u8_16, U15, U112, Ieee, [u8; 16], &p_f128);
  check_storage_inherent_fn!(f128_u16_8, U15, U112, Ieee, [u16; 8], &p_f128);
  check_storage_inherent_fn!(f128_u32_4, U15, U112, Ieee, [u32; 4], &p_f128);
  check_storage_inherent_fn!(f128_u64_2, U15, U112, Ieee, [u64; 2], &p_f128);
  check_storage_inherent_fn!(f128_u128_1, U15, U112, Ieee, [u128; 1], &p_f128);
  check_storage_inherent_fn!(f128_u64_3, U15, U112, Ieee, [u64; 3], &p_f128);
}
