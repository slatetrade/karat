//! Tests for converting [`Float`](crate::Float), `f32` and `f64` into the twelve native integers
//! (`to_int_checked`, `to_int_saturating` and `to_int_strict`).

use core::fmt::Debug;

use num_bigint::BigInt;
use rustc_apfloat::{Round, Status, ieee};
use std::{panic, vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F80_SPECIAL_PATTERNS,
  F128, Kind, Model, StoragePattern, small_encodings,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, Ieee, IntFromFloat, NanOnly, X87,
  aliases::{self, bf16, f6e2m3, f8e4m3, f80},
  bigint::{
    Tier,
    floats::{Words, in_range, pow2},
    tier,
  },
};

const PANIC_MESSAGE: &str = "the value cannot be represented in the target integer type";

/// Test-local adapter over the twelve native integers for independent oracle comparison.
trait NativeTarget: IntFromFloat + Copy + Debug + PartialEq {
  const BITS: u32;
  const SIGNED: bool;

  fn cast_from_f64(v: f64) -> Self;
  fn cast_from_f32(v: f32) -> Self;
  fn min_big() -> BigInt;
  fn max_big() -> BigInt;
  fn from_big(v: &BigInt) -> Self;
  fn to_u128_if_unsigned(self) -> u128;
  fn to_i128_if_signed(self) -> i128;
}

macro_rules! impl_native_target {
  (unsigned $($ty:ident)+) => {$(
    impl NativeTarget for $ty {
      const BITS: u32 = $ty::BITS;
      const SIGNED: bool = false;

      fn cast_from_f64(v: f64) -> Self {
        v as $ty
      }

      fn cast_from_f32(v: f32) -> Self {
        v as $ty
      }

      fn min_big() -> BigInt {
        BigInt::ZERO
      }

      fn max_big() -> BigInt {
        BigInt::from($ty::MAX as u128)
      }

      fn from_big(v: &BigInt) -> Self {
        u128::try_from(v).expect("in-range unsigned integer") as $ty
      }

      fn to_u128_if_unsigned(self) -> u128 {
        self as u128
      }

      fn to_i128_if_signed(self) -> i128 {
        0
      }
    }
  )+};
  (signed $($ty:ident)+) => {$(
    impl NativeTarget for $ty {
      const BITS: u32 = $ty::BITS;
      const SIGNED: bool = true;

      fn cast_from_f64(v: f64) -> Self {
        v as $ty
      }

      fn cast_from_f32(v: f32) -> Self {
        v as $ty
      }

      fn min_big() -> BigInt {
        BigInt::from($ty::MIN as i128)
      }

      fn max_big() -> BigInt {
        BigInt::from($ty::MAX as i128)
      }

      fn from_big(v: &BigInt) -> Self {
        i128::try_from(v).expect("in-range signed integer") as $ty
      }

      fn to_u128_if_unsigned(self) -> u128 {
        0
      }

      fn to_i128_if_signed(self) -> i128 {
        self as i128
      }
    }
  )+};
}

impl_native_target!(unsigned u8 u16 u32 u64 u128 usize);
impl_native_target!(signed i8 i16 i32 i64 i128 isize);

fn exact_f64_of_small(model: Model, bits: u128) -> f64 {
  let (class, neg) = model.decode(bits);
  match class {
    Class::Zero => {
      if neg {
        -0.0
      } else {
        0.0
      }
    }
    Class::Infinity => {
      if neg {
        f64::NEG_INFINITY
      } else {
        f64::INFINITY
      }
    }
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => f64::NAN,
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      let mag = (sig as f64) * pow2(exp);
      if neg { -mag } else { mag }
    }
  }
}

#[inline(never)]
fn check_small_format_into<E, M, C, R, I>(model: Model, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  I: NativeTarget,
{
  for &bits in patterns {
    let x = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let v = exact_f64_of_small(model, bits);
    let exp_sat = I::cast_from_f64(v);
    let exp_chk = if v.is_finite() && in_range(v.trunc(), I::BITS, I::SIGNED) {
      Some(exp_sat)
    } else {
      None
    };

    assert_eq!(
      x.to_int_saturating::<I>(),
      exp_sat,
      "to_int_saturating {model:?} bits={bits:#x}"
    );
    assert_eq!(
      x.to_int_checked::<I>(),
      exp_chk,
      "to_int_checked {model:?} bits={bits:#x}"
    );
    assert_eq!(
      <Float<E, M, C, R> as BinaryFloat>::to_int_saturating::<I>(&x),
      exp_sat
    );
    assert_eq!(
      <Float<E, M, C, R> as BinaryFloat>::to_int_checked::<I>(&x),
      exp_chk
    );
    if let Some(expected) = exp_chk {
      assert_eq!(x.to_int_strict::<I>(), expected);
      assert_eq!(
        <Float<E, M, C, R> as BinaryFloat>::to_int_strict::<I>(&x),
        expected
      );
    }
  }
}

macro_rules! check_small_into_all_12 {
  ($e:ty, $m:ty, $c:ty, $r:ty, $model:expr, $pats:expr) => {{
    check_small_format_into::<$e, $m, $c, $r, u8>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, u16>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, u32>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, u64>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, u128>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, usize>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, i8>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, i16>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, i32>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, i64>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, i128>($model, $pats);
    check_small_format_into::<$e, $m, $c, $r, isize>($model, $pats);
  }};
}

#[test]
fn small_formats_into_all_12_integers() {
  let p16: Vec<u128> = match tier() {
    Tier::Miri => small_encodings(16),
    Tier::Debug => (0..(1u128 << 16)).step_by(7).collect(),
    Tier::Full => (0..(1u128 << 16)).collect(),
  };
  let p8 = small_encodings(8);
  let p6 = small_encodings(6);
  let p4 = small_encodings(4);

  check_small_into_all_12!(U5, U10, Ieee, u16, F16, &p16);
  check_small_into_all_12!(U8, U7, Ieee, u16, BF16, &p16);
  check_small_into_all_12!(U4, U3, NanOnly, u8, F8E4M3, &p8);
  check_small_into_all_12!(U5, U2, Ieee, u8, F8E5M2, &p8);
  check_small_into_all_12!(U2, U3, FiniteOnly, u8, F6E2M3, &p6);
  check_small_into_all_12!(U3, U2, FiniteOnly, u8, F6E3M2, &p6);
  check_small_into_all_12!(U2, U1, FiniteOnly, u8, F4E2M1, &p4);

  // One array storage per small format on a sample.
  let s16 = &p16[..p16.len().min(32)];
  check_small_into_all_12!(U5, U10, Ieee, [u8; 2], F16, s16);
  check_small_into_all_12!(U8, U7, Ieee, [u8; 2], BF16, s16);
  check_small_into_all_12!(U4, U3, NanOnly, [u8; 1], F8E4M3, &p8[..p8.len().min(32)]);
}

fn integer_boundary_and_random_patterns(model: Model, count: usize, seed: u64) -> Vec<u128> {
  let total_bits = model.bits();
  let mask = u128::MAX >> (128 - total_bits);
  let sign_bit = 1u128 << (total_bits - 1);
  let exp_max = (1u128 << model.exp_bits) - 1;
  let sig_mask = u128::MAX >> (128 - model.sig_bits);

  let mut out = vec![
    0,
    sign_bit,
    1,
    sign_bit | 1,
    model.max_bits(),
    sign_bit | model.max_bits(),
  ];
  if let Some(inf) = model.infinity_bits() {
    out.push(inf);
    out.push(sign_bit | inf);
  }
  if let Some(nan) = model.nan_bits() {
    out.push(nan);
    out.push(sign_bit | nan);
  }
  if model.kind == Kind::X87 {
    out.extend_from_slice(&F80_SPECIAL_PATTERNS);
  }

  // Powers of two from 2^6 to 2^128 that the format holds, plus ±1 bit neighbors of both signs.
  for k in 6..=128i32 {
    if k > model.emax() || k < model.emin() {
      continue;
    }
    let biased = (k + model.bias()) as u128;
    let pow_bits = match model.kind {
      Kind::X87 => (biased << model.sig_bits) | (1u128 << (model.sig_bits - 1)),
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => biased << model.sig_bits,
    };
    let below = match model.kind {
      Kind::X87 => {
        if biased > 1 {
          ((biased - 1) << model.sig_bits) | sig_mask
        } else {
          (1u128 << (model.sig_bits - 1)) - 1
        }
      }
      Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => pow_bits - 1,
    };
    let above = pow_bits + 1;
    for p in [below, pow_bits, above] {
      let (cls, _) = model.decode(p);
      if !cls.is_unsupported() {
        out.push(p);
        out.push(sign_bit | p);
      }
    }
  }

  // Random patterns with exponent in -3..=131 (clamped to format), plus occasional full-range bits.
  let lo_e = (-3i32).max(model.emin() - 1);
  let hi_e = (131i32).min(model.emax() + 1);
  let span = (hi_e - lo_e + 1).max(1) as u64;
  let mut words = Words::new(seed);
  for i in 0..count {
    let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;
    if i % 8 == 0 {
      out.push(raw);
    } else {
      let e = lo_e + (words.next() % span) as i32;
      let biased = (e + model.bias()).clamp(0, exp_max as i32) as u128;
      let mut pat = (raw & sign_bit) | (biased << model.sig_bits) | (raw & sig_mask);
      if model.kind == Kind::X87 && biased != 0 {
        pat |= 1u128 << (model.sig_bits - 1);
      }
      out.push(pat);
    }
  }
  out
}

#[inline(never)]
fn check_f32_into<I: NativeTarget>(patterns: &[u128]) {
  for &bits in patterns {
    let x = f32::from_bits(bits as u32);
    let exp_sat = I::cast_from_f32(x);
    let w = f64::from(x);
    let exp_chk = if w.is_finite() && in_range(w.trunc(), I::BITS, I::SIGNED) {
      Some(exp_sat)
    } else {
      None
    };

    assert_eq!(BinaryFloat::to_int_saturating::<I>(&x), exp_sat);
    assert_eq!(BinaryFloat::to_int_checked::<I>(&x), exp_chk);
    if let Some(expected) = exp_chk {
      assert_eq!(BinaryFloat::to_int_strict::<I>(&x), expected);
    }
  }
}

#[inline(never)]
fn check_f64_into<I: NativeTarget>(patterns: &[u128]) {
  for &bits in patterns {
    let x = f64::from_bits(bits as u64);
    let exp_sat = I::cast_from_f64(x);
    let exp_chk = if x.is_finite() && in_range(x.trunc(), I::BITS, I::SIGNED) {
      Some(exp_sat)
    } else {
      None
    };

    assert_eq!(BinaryFloat::to_int_saturating::<I>(&x), exp_sat);
    assert_eq!(BinaryFloat::to_int_checked::<I>(&x), exp_chk);
    if let Some(expected) = exp_chk {
      assert_eq!(BinaryFloat::to_int_strict::<I>(&x), expected);
    }
  }
}

#[test]
fn native_f32_and_f64_into_all_12_integers() {
  let count = match tier() {
    Tier::Miri => 64,
    Tier::Debug => 4096,
    Tier::Full => 1 << 20,
  };

  let p32 = integer_boundary_and_random_patterns(F32, count, 0x6101);
  check_f32_into::<u8>(&p32);
  check_f32_into::<u16>(&p32);
  check_f32_into::<u32>(&p32);
  check_f32_into::<u64>(&p32);
  check_f32_into::<u128>(&p32);
  check_f32_into::<usize>(&p32);
  check_f32_into::<i8>(&p32);
  check_f32_into::<i16>(&p32);
  check_f32_into::<i32>(&p32);
  check_f32_into::<i64>(&p32);
  check_f32_into::<i128>(&p32);
  check_f32_into::<isize>(&p32);

  let p64 = integer_boundary_and_random_patterns(F64, count, 0x6102);
  check_f64_into::<u8>(&p64);
  check_f64_into::<u16>(&p64);
  check_f64_into::<u32>(&p64);
  check_f64_into::<u64>(&p64);
  check_f64_into::<u128>(&p64);
  check_f64_into::<usize>(&p64);
  check_f64_into::<i8>(&p64);
  check_f64_into::<i16>(&p64);
  check_f64_into::<i32>(&p64);
  check_f64_into::<i64>(&p64);
  check_f64_into::<i128>(&p64);
  check_f64_into::<isize>(&p64);
}

fn model_truncate_into<I: NativeTarget>(model: Model, bits: u128) -> (Option<I>, I) {
  let min_b = I::min_big();
  let max_b = I::max_big();
  let zero = I::from_big(&BigInt::ZERO);
  let min_i = I::from_big(&min_b);
  let max_i = I::from_big(&max_b);

  let (class, neg) = model.decode(bits);
  match class {
    Class::QuietNan | Class::SignalingNan | Class::Unsupported => (None, zero),
    Class::Infinity => (None, if neg { min_i } else { max_i }),
    Class::Zero => (Some(zero), zero),
    Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
      let (sig, exp) = model.finite(bits);
      if sig == 0 {
        return (Some(zero), zero);
      }
      // If exponent >= 129, magnitude is >= 2^129 > max of any 128-bit integer.
      if exp >= 129 {
        return (None, if neg { min_i } else { max_i });
      }
      if exp <= -129 {
        return (Some(zero), zero);
      }
      let mag = if exp >= 0 {
        BigInt::from(sig) << (exp as usize)
      } else {
        BigInt::from(sig) >> ((-exp) as usize)
      };
      let trunc = if neg { -mag } else { mag };
      if trunc < min_b {
        (None, min_i)
      } else if trunc > max_b {
        (None, max_i)
      } else {
        let val = I::from_big(&trunc);
        (Some(val), val)
      }
    }
  }
}

#[inline(never)]
fn check_wide_into<E, M, C, R, Ap, I>(model: Model, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  Ap: rustc_apfloat::Float,
  I: NativeTarget,
{
  for &bits in patterns {
    let x = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let (exp_chk, exp_sat) = model_truncate_into::<I>(model, bits);

    let got_chk = x.to_int_checked::<I>();
    let got_sat = x.to_int_saturating::<I>();
    assert_eq!(
      got_chk, exp_chk,
      "wide to_int_checked {model:?} bits={bits:#x}"
    );
    assert_eq!(
      got_sat, exp_sat,
      "wide to_int_saturating {model:?} bits={bits:#x}"
    );
    if let Some(expected) = exp_chk {
      assert_eq!(x.to_int_strict::<I>(), expected);
    }

    let (class, _) = model.decode(bits);
    if !class.is_unsupported() {
      let ap_val = Ap::from_bits(bits);
      let mut is_exact = false;
      if I::SIGNED {
        let ap = ap_val.to_i128_r(I::BITS as usize, Round::TowardZero, &mut is_exact);
        assert_eq!(
          ap.status.contains(Status::INVALID_OP),
          got_chk.is_none(),
          "apfloat i128 INVALID_OP {model:?} bits={bits:#x} width={}",
          I::BITS
        );
        assert_eq!(
          ap.value,
          got_sat.to_i128_if_signed(),
          "apfloat i128 value {model:?} bits={bits:#x} width={}",
          I::BITS
        );
      } else {
        let ap = ap_val.to_u128_r(I::BITS as usize, Round::TowardZero, &mut is_exact);
        assert_eq!(
          ap.status.contains(Status::INVALID_OP),
          got_chk.is_none(),
          "apfloat u128 INVALID_OP {model:?} bits={bits:#x} width={}",
          I::BITS
        );
        assert_eq!(
          ap.value,
          got_sat.to_u128_if_unsigned(),
          "apfloat u128 value {model:?} bits={bits:#x} width={}",
          I::BITS
        );
      }
    }
  }
}

macro_rules! check_wide_into_all_12 {
  ($e:ty, $m:ty, $c:ty, $r:ty, $ap:ty, $model:expr, $pats:expr) => {{
    check_wide_into::<$e, $m, $c, $r, $ap, u8>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, u16>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, u32>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, u64>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, u128>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, usize>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, i8>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, i16>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, i32>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, i64>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, i128>($model, $pats);
    check_wide_into::<$e, $m, $c, $r, $ap, isize>($model, $pats);
  }};
}

#[test]
fn f80_into_all_12_integers() {
  let count = match tier() {
    Tier::Miri => 8,
    Tier::Debug => 256,
    Tier::Full => 1 << 14,
  };
  let p80 = integer_boundary_and_random_patterns(F80, count, 0x6201);
  check_wide_into_all_12!(U15, U64, X87, u128, ieee::X87DoubleExtended, F80, &p80);
  check_wide_into_all_12!(
    U15,
    U64,
    X87,
    [u8; 10],
    ieee::X87DoubleExtended,
    F80,
    &p80[..p80.len().min(32)]
  );
}

#[test]
fn f128_into_all_12_integers() {
  let count = match tier() {
    Tier::Miri => 8,
    Tier::Debug => 256,
    Tier::Full => 1 << 14,
  };
  let p128 = integer_boundary_and_random_patterns(F128, count, 0x6202);
  check_wide_into_all_12!(U15, U112, Ieee, u128, ieee::Quad, F128, &p128);
  check_wide_into_all_12!(
    U15,
    U112,
    Ieee,
    [u64; 2],
    ieee::Quad,
    F128,
    &p128[..p128.len().min(32)]
  );
}

#[test]
fn integer_conversion_table_rows() {
  type F16Arr = Float<U5, U10, Ieee, [u8; 2]>;
  type Bf16Arr = Float<U8, U7, Ieee, [u8; 2]>;
  type F8E4M3Arr = Float<U4, U3, NanOnly, [u8; 1]>;
  type F6E2M3Arr = Float<U2, U3, FiniteOnly, [u8; 1]>;
  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type F128Arr = Float<U15, U112, Ieee, [u64; 2]>;

  macro_rules! row {
    ($def:ty, $def_repr:ty, $arr:ty, $arr_repr:ty, $bits:expr, $int:ty, $chk:expr, $sat:expr) => {{
      let x = <$def>::from_bits(<$def_repr as StoragePattern>::from_u128($bits));
      let xa = <$arr>::from_bits(<$arr_repr as StoragePattern>::from_u128($bits));
      let exp_chk: Option<$int> = $chk;
      let exp_sat: $int = $sat;
      assert_eq!(x.to_int_checked::<$int>(), exp_chk);
      assert_eq!(xa.to_int_checked::<$int>(), exp_chk);
      assert_eq!(x.to_int_saturating::<$int>(), exp_sat);
      assert_eq!(xa.to_int_saturating::<$int>(), exp_sat);
      if let Some(v) = exp_chk {
        assert_eq!(x.to_int_strict::<$int>(), v);
        assert_eq!(xa.to_int_strict::<$int>(), v);
      }
    }};
  }

  // The bounds of the integers from both sides, fractions, a negative zero, NaNs, infinities, and
  // the `f80` encodings that are not canonical.
  row!(
    aliases::f16,
    u16,
    F16Arr,
    [u8; 2],
    0x5bfc,
    u8,
    Some(255),
    255
  );
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0x5c00, u8, None, 255);
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0xbb00, u8, Some(0), 0);
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0xbc00, u8, None, 0);
  row!(
    aliases::f16,
    u16,
    F16Arr,
    [u8; 2],
    0xd807,
    i8,
    Some(-128),
    -128
  );
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0xd808, i8, None, -128);
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0x7e00, i32, None, 0);
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0x7c00, u16, None, 65535);
  row!(
    aliases::f16,
    u16,
    F16Arr,
    [u8; 2],
    0xfc00,
    i16,
    None,
    -32768
  );
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0x8000, u128, Some(0), 0);
  row!(aliases::f16, u16, F16Arr, [u8; 2], 0x0001, i8, Some(0), 0);
  row!(f8e4m3, u8, F8E4M3Arr, [u8; 1], 0x7e, u8, None, 255);
  row!(f8e4m3, u8, F8E4M3Arr, [u8; 1], 0x7f, u8, None, 0);
  row!(f6e2m3, u8, F6E2M3Arr, [u8; 1], 0x3f, i8, Some(-7), -7);
  row!(f6e2m3, u8, F6E2M3Arr, [u8; 1], 0x3f, u8, None, 0);
  row!(
    bf16,
    u16,
    Bf16Arr,
    [u8; 2],
    0x7f00,
    i128,
    None,
    170_141_183_460_469_231_731_687_303_715_884_105_727
  );
  row!(
    bf16,
    u16,
    Bf16Arr,
    [u8; 2],
    0xff00,
    i128,
    Some(-170_141_183_460_469_231_731_687_303_715_884_105_728),
    -170_141_183_460_469_231_731_687_303_715_884_105_728
  );
  row!(
    bf16,
    u16,
    Bf16Arr,
    [u8; 2],
    0x7f7f,
    u128,
    Some(338_953_138_925_153_547_590_470_800_371_487_866_880),
    338_953_138_925_153_547_590_470_800_371_487_866_880
  );
  row!(
    f80,
    u128,
    F80Arr,
    [u8; 10],
    0x407e_ffff_ffff_ffff_ffff,
    u128,
    Some(340_282_366_920_938_463_444_927_863_358_058_659_840),
    340_282_366_920_938_463_444_927_863_358_058_659_840
  );
  row!(
    f80,
    u128,
    F80Arr,
    [u8; 10],
    0x407f_8000_0000_0000_0000,
    u128,
    None,
    340_282_366_920_938_463_463_374_607_431_768_211_455
  );
  row!(
    f80,
    u128,
    F80Arr,
    [u8; 10],
    0x0000_8000_0000_0000_0000,
    u8,
    Some(0),
    0
  );
  row!(
    f80,
    u128,
    F80Arr,
    [u8; 10],
    0xbfff_0000_0000_0000_0000,
    i8,
    None,
    0
  );
  row!(
    aliases::f128,
    u128,
    F128Arr,
    [u64; 2],
    0x407e_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    u128,
    Some(340_282_366_920_938_463_463_374_607_431_768_178_688),
    340_282_366_920_938_463_463_374_607_431_768_178_688
  );
  row!(
    aliases::f128,
    u128,
    F128Arr,
    [u64; 2],
    0xc07e_0000_0000_0000_0000_0000_0000_0001,
    i128,
    None,
    -170_141_183_460_469_231_731_687_303_715_884_105_728
  );
  row!(
    aliases::f128,
    u128,
    F128Arr,
    [u64; 2],
    0x7ffe_0000_0000_0000_0000_0000_0000_0000,
    u64,
    None,
    18_446_744_073_709_551_615
  );
}

fn assert_strict_panic<F: FnOnce()>(f: F) {
  let result = panic::catch_unwind(panic::AssertUnwindSafe(f));
  let err = result.expect_err("to_int_strict on unrepresentable float must panic");
  let msg = err
    .downcast_ref::<&'static str>()
    .copied()
    .expect("to_int_strict panic payload must be &'static str");
  assert_eq!(msg, PANIC_MESSAGE);
}

#[test]
fn to_int_strict_panics_with_expected_message() {
  // Inherent on `Float`: NaN, +inf, -inf, x87 unnormal, above range, below range.
  assert_strict_panic(|| {
    let _ = aliases::f16::NAN.to_int_strict::<i32>();
  });
  assert_strict_panic(|| {
    let _ = aliases::f16::INFINITY.to_int_strict::<u16>();
  });
  assert_strict_panic(|| {
    let _ = aliases::f16::NEG_INFINITY.to_int_strict::<i16>();
  });
  assert_strict_panic(|| {
    let _ = f80::from_bits(0xbfff_0000_0000_0000_0000).to_int_strict::<i8>();
  });
  assert_strict_panic(|| {
    let _ = aliases::f16::from_bits(0x5c00).to_int_strict::<u8>(); // 256 -> u8
  });
  assert_strict_panic(|| {
    let _ = aliases::f16::from_bits(0xd808).to_int_strict::<i8>(); // -129 -> i8
  });
  assert_strict_panic(|| {
    let _ = aliases::f16::NEG_ONE.to_int_strict::<u8>(); // -1 -> u8
  });

  // Through `BinaryFloat` on `f32`: NaN, +inf, -inf, above range, below range.
  assert_strict_panic(|| {
    let _ = BinaryFloat::to_int_strict::<i32>(&f32::NAN);
  });
  assert_strict_panic(|| {
    let _ = BinaryFloat::to_int_strict::<u32>(&f32::INFINITY);
  });
  assert_strict_panic(|| {
    let _ = BinaryFloat::to_int_strict::<i32>(&f32::NEG_INFINITY);
  });
  assert_strict_panic(|| {
    let _ = BinaryFloat::to_int_strict::<u8>(&256.0_f32);
  });
  assert_strict_panic(|| {
    let _ = BinaryFloat::to_int_strict::<i8>(&(-129.0_f32));
  });
}
