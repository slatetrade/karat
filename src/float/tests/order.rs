//! Tests for comparison, total order, `max`/`min`/`maximum`/`minimum` and `clamp` of
//! [`Float`](crate::Float) across all nine formats and storages.

use core::cmp::Ordering;

use std::{panic, vec, vec::Vec};

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F80_SPECIAL_PATTERNS, F128, Kind,
  Model, StoragePattern, small_encodings,
};
use crate::{
  FiniteOnly, Float, FloatLayout, Ieee, NanOnly,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, structured_patterns, tier},
  float::{format::Spec, word},
};

/// Exact normalized magnitude `(top_exp, norm_sig)` of a nonzero finite float, where `norm_sig`
/// has its most significant 1-bit aligned to bit 127.
fn finite_magnitude(model: Model, pattern: u128) -> (i32, u128) {
  let sig_mask = u128::MAX >> (128 - model.sig_bits);
  let exp_mask = (1u128 << model.exp_bits) - 1;
  let exp = ((pattern >> model.sig_bits) & exp_mask) as i32;
  let sig = pattern & sig_mask;
  let bias = (1i32 << (model.exp_bits - 1)) - 1;
  let emin = 1 - bias;

  let (full_sig, raw_exp) = match model.kind {
    Kind::X87 => {
      // Precision p = sig_bits (64); value is sig * 2^(e - (sig_bits - 1)).
      let e = if exp == 0 { emin } else { exp - bias };
      (sig, e - (model.sig_bits as i32 - 1))
    }
    Kind::Ieee | Kind::NanOnly | Kind::FiniteOnly => {
      // Precision p = sig_bits + 1; value is full_sig * 2^(e - sig_bits).
      if exp == 0 {
        (sig, emin - model.sig_bits as i32)
      } else {
        (
          sig | (1u128 << model.sig_bits),
          exp - bias - model.sig_bits as i32,
        )
      }
    }
  };
  debug_assert!(full_sig != 0);
  let lz = full_sig.leading_zeros() as i32;
  (raw_exp + (127 - lz), full_sig << lz)
}

pub(super) fn model_is_nan(class: Class) -> bool {
  matches!(
    class,
    Class::QuietNan | Class::SignalingNan | Class::Unsupported
  )
}

pub(super) fn model_quiet(model: Model, pattern: u128) -> u128 {
  match model.kind {
    Kind::Ieee => pattern | (1u128 << (model.sig_bits - 1)),
    Kind::X87 => pattern | (1u128 << (model.sig_bits - 2)),
    Kind::NanOnly | Kind::FiniteOnly => pattern,
  }
}

/// Independent model of `value_order` for two non-NaN bit patterns (`-0 < +0`, pseudo-denormal
/// equal to its canonical normal).
pub(super) fn model_value_cmp(model: Model, a: u128, b: u128) -> Ordering {
  let (ca, sa) = model.decode(a);
  let (cb, sb) = model.decode(b);
  debug_assert!(!model_is_nan(ca) && !model_is_nan(cb));

  // Negative side below positive side (`-0 < +0`).
  match (sa, sb) {
    (true, false) => return Ordering::Less,
    (false, true) => return Ordering::Greater,
    _ => {}
  }

  let mag_cmp = |class: Class, bits: u128| -> (u8, i32, u128) {
    match class {
      Class::Zero => (0, i32::MIN, 0),
      Class::Subnormal | Class::Normal | Class::PseudoDenormal => {
        let (e, s) = finite_magnitude(model, bits);
        (1, e, s)
      }
      Class::Infinity => (2, i32::MAX, u128::MAX),
      Class::QuietNan | Class::SignalingNan | Class::Unsupported => unreachable!(),
    }
  };

  let ma = mag_cmp(ca, a);
  let mb = mag_cmp(cb, b);
  if sa { mb.cmp(&ma) } else { ma.cmp(&mb) }
}

/// Independent model of IEEE 754 `PartialEq`.
pub(super) fn model_eq(model: Model, a: u128, b: u128) -> bool {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if model_is_nan(ca) || model_is_nan(cb) {
    return false;
  }
  if ca.is_zero() && cb.is_zero() {
    return true;
  }
  model_value_cmp(model, a, b).is_eq()
}

/// Independent model of IEEE 754 `PartialOrd`.
pub(super) fn model_partial_cmp(model: Model, a: u128, b: u128) -> Option<Ordering> {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if model_is_nan(ca) || model_is_nan(cb) {
    return None;
  }
  if ca.is_zero() && cb.is_zero() {
    return Some(Ordering::Equal);
  }
  Some(model_value_cmp(model, a, b))
}

/// Independent model of IEEE 754 `totalOrder` via a rank tuple `(side, class, value, tiebreak,
/// nan_mag)`.
pub(super) fn model_total_cmp(model: Model, a: u128, b: u128) -> Ordering {
  let mag_mask = (1u128 << (model.bits() - 1)) - 1;
  let rank = |bits: u128| -> (bool, (u8, i32, u128, u8, u128)) {
    let (class, neg) = model.decode(bits);
    let pos_tuple = match class {
      Class::Zero => (0, i32::MIN, 0, 0, 0),
      Class::Subnormal | Class::Normal => {
        let (e, s) = finite_magnitude(model, bits);
        (1, e, s, 0, 0)
      }
      Class::PseudoDenormal => {
        let (e, s) = finite_magnitude(model, bits);
        (1, e, s, 1, 0)
      }
      Class::Infinity => (2, i32::MAX, u128::MAX, 0, 0),
      Class::QuietNan | Class::SignalingNan | Class::Unsupported => (3, 0, 0, 0, bits & mag_mask),
    };
    (neg, pos_tuple)
  };

  let (sa, ta) = rank(a);
  let (sb, tb) = rank(b);
  match (sa, sb) {
    (true, false) => Ordering::Less,
    (false, true) => Ordering::Greater,
    (false, false) => ta.cmp(&tb),
    (true, true) => tb.cmp(&ta),
  }
}

pub(super) fn model_max(model: Model, a: u128, b: u128, default_nan: Option<u128>) -> u128 {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  let a_nan = model_is_nan(ca);
  let b_nan = model_is_nan(cb);
  if a_nan && b_nan {
    if ca.is_unsupported() || cb.is_unsupported() {
      return default_nan.expect("unsupported only exists for X87");
    }
    return model_quiet(model, a);
  }
  if a_nan {
    return b;
  }
  if b_nan {
    return a;
  }
  if model_value_cmp(model, b, a).is_gt() {
    b
  } else {
    a
  }
}

pub(super) fn model_min(model: Model, a: u128, b: u128, default_nan: Option<u128>) -> u128 {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  let a_nan = model_is_nan(ca);
  let b_nan = model_is_nan(cb);
  if a_nan && b_nan {
    if ca.is_unsupported() || cb.is_unsupported() {
      return default_nan.expect("unsupported only exists for X87");
    }
    return model_quiet(model, a);
  }
  if a_nan {
    return b;
  }
  if b_nan {
    return a;
  }
  if model_value_cmp(model, b, a).is_lt() {
    b
  } else {
    a
  }
}

pub(super) fn model_maximum(model: Model, a: u128, b: u128, default_nan: Option<u128>) -> u128 {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if ca.is_unsupported() || cb.is_unsupported() {
    return default_nan.expect("unsupported only exists for X87");
  }
  if model_is_nan(ca) {
    return model_quiet(model, a);
  }
  if model_is_nan(cb) {
    return model_quiet(model, b);
  }
  if model_value_cmp(model, b, a).is_gt() {
    b
  } else {
    a
  }
}

pub(super) fn model_minimum(model: Model, a: u128, b: u128, default_nan: Option<u128>) -> u128 {
  let (ca, _) = model.decode(a);
  let (cb, _) = model.decode(b);
  if ca.is_unsupported() || cb.is_unsupported() {
    return default_nan.expect("unsupported only exists for X87");
  }
  if model_is_nan(ca) {
    return model_quiet(model, a);
  }
  if model_is_nan(cb) {
    return model_quiet(model, b);
  }
  if model_value_cmp(model, b, a).is_lt() {
    b
  } else {
    a
  }
}

pub(super) fn model_clamp_bounds(model: Model, min: u128, max: u128) -> bool {
  matches!(
    model_partial_cmp(model, min, max),
    Some(Ordering::Less | Ordering::Equal)
  )
}

pub(super) fn model_clamp(
  model: Model,
  value: u128,
  min: u128,
  max: u128,
  default_nan: Option<u128>,
) -> u128 {
  debug_assert!(model_clamp_bounds(model, min, max));
  let (cv, _) = model.decode(value);
  if cv.is_unsupported() {
    return default_nan.expect("unsupported only exists for X87");
  }
  if model_is_nan(cv) {
    return model_quiet(model, value);
  }
  if matches!(
    model_partial_cmp(model, value, max),
    Some(Ordering::Greater)
  ) {
    max
  } else if matches!(model_partial_cmp(model, value, min), Some(Ordering::Less)) {
    min
  } else {
    value
  }
}

struct OrderOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
  to_bits: fn(&Float<E, M, C, R>) -> R,
  total_cmp: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Ordering,
  max: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  min: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  maximum: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  minimum: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  clamp: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
}

macro_rules! order_ops_for {
  ($ty:ty) => {
    OrderOps {
      from_bits: <$ty>::from_bits,
      to_bits: <$ty>::to_bits,
      total_cmp: <$ty>::total_cmp,
      max: <$ty>::max,
      min: <$ty>::min,
      maximum: <$ty>::maximum,
      minimum: <$ty>::minimum,
      clamp: <$ty>::clamp,
    }
  };
}

#[inline(never)]
fn check_pair<E, M, C, R>(
  ops: &OrderOps<E, M, C, R>,
  model: Model,
  a_bits: u128,
  b_bits: u128,
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let a = (ops.from_bits)(R::from_u128(a_bits));
  let b = (ops.from_bits)(R::from_u128(b_bits));

  let exp_eq = model_eq(model, a_bits, b_bits);
  let exp_pcmp = model_partial_cmp(model, a_bits, b_bits);
  let exp_tcmp = model_total_cmp(model, a_bits, b_bits);

  assert_eq!(a == b, exp_eq, "eq({a_bits:#x}, {b_bits:#x})");
  assert_eq!(a != b, !exp_eq, "ne({a_bits:#x}, {b_bits:#x})");
  assert_eq!(
    a.partial_cmp(&b),
    exp_pcmp,
    "partial_cmp({a_bits:#x}, {b_bits:#x})"
  );
  assert_eq!(
    a < b,
    exp_pcmp == Some(Ordering::Less),
    "lt({a_bits:#x}, {b_bits:#x})"
  );
  assert_eq!(
    a <= b,
    matches!(exp_pcmp, Some(Ordering::Less | Ordering::Equal)),
    "le({a_bits:#x}, {b_bits:#x})"
  );
  assert_eq!(
    a > b,
    exp_pcmp == Some(Ordering::Greater),
    "gt({a_bits:#x}, {b_bits:#x})"
  );
  assert_eq!(
    a >= b,
    matches!(exp_pcmp, Some(Ordering::Greater | Ordering::Equal)),
    "ge({a_bits:#x}, {b_bits:#x})"
  );

  let t_ab = (ops.total_cmp)(&a, &b);
  assert_eq!(t_ab, exp_tcmp, "total_cmp({a_bits:#x}, {b_bits:#x})");
  let t_ba = (ops.total_cmp)(&b, &a);
  assert_eq!(
    t_ab,
    t_ba.reverse(),
    "total_cmp antisymmetry({a_bits:#x}, {b_bits:#x})"
  );

  // total_cmp agrees with partial_cmp whenever partial_cmp is Some and neither +/-0 nor a
  // pseudo-denormal/normal pair.
  if let Some(ord) = exp_pcmp {
    let (ca, _) = model.decode(a_bits);
    let (cb, _) = model.decode(b_bits);
    let zero_pair = ca.is_zero() && cb.is_zero();
    let pseudo_pair = ca.is_pseudo_denormal() || cb.is_pseudo_denormal();
    if !zero_pair && !pseudo_pair {
      assert_eq!(
        t_ab, ord,
        "total_cmp vs partial_cmp({a_bits:#x}, {b_bits:#x})"
      );
    }
  }

  let max_ab = (ops.to_bits)(&(ops.max)(&a, &b)).to_u128();
  let exp_max = model_max(model, a_bits, b_bits, default_nan);
  assert_eq!(max_ab, exp_max, "max({a_bits:#x}, {b_bits:#x})");

  let min_ab = (ops.to_bits)(&(ops.min)(&a, &b)).to_u128();
  let exp_min = model_min(model, a_bits, b_bits, default_nan);
  assert_eq!(min_ab, exp_min, "min({a_bits:#x}, {b_bits:#x})");

  let maximum_ab = (ops.to_bits)(&(ops.maximum)(&a, &b)).to_u128();
  let exp_maximum = model_maximum(model, a_bits, b_bits, default_nan);
  assert_eq!(maximum_ab, exp_maximum, "maximum({a_bits:#x}, {b_bits:#x})");

  let minimum_ab = (ops.to_bits)(&(ops.minimum)(&a, &b)).to_u128();
  let exp_minimum = model_minimum(model, a_bits, b_bits, default_nan);
  assert_eq!(minimum_ab, exp_minimum, "minimum({a_bits:#x}, {b_bits:#x})");

  // max(a, b) == max(b, a) unless both are NaN or equal values.
  let (ca, _) = model.decode(a_bits);
  let (cb, _) = model.decode(b_bits);
  let both_nan = model_is_nan(ca) && model_is_nan(cb);
  let equal_vals = exp_pcmp == Some(Ordering::Equal);
  if !both_nan && !equal_vals {
    let max_ba = (ops.to_bits)(&(ops.max)(&b, &a)).to_u128();
    assert_eq!(
      max_ab, max_ba,
      "max commutativity({a_bits:#x}, {b_bits:#x})"
    );
  }
}

#[inline(never)]
fn check_all_pairs<E, M, C, R>(
  ops: &OrderOps<E, M, C, R>,
  model: Model,
  patterns: &[u128],
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  for &a in patterns {
    for &b in patterns {
      check_pair(ops, model, a, b, default_nan);
    }
  }
}

#[inline(never)]
fn check_random_pairs<E, M, C, R>(
  ops: &OrderOps<E, M, C, R>,
  model: Model,
  count: usize,
  seed: u64,
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let mask = u128::MAX >> (128 - model.bits());
  let mut words = Words::new(seed);
  for _ in 0..count {
    let a = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    let b = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    check_pair(ops, model, a, b, default_nan);
  }
}

#[inline(never)]
fn check_clamp_triple<E, M, C, R>(
  ops: &OrderOps<E, M, C, R>,
  model: Model,
  v_bits: u128,
  min_bits: u128,
  max_bits: u128,
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let kernel_valid = if <(E, M, C) as Spec>::BITS <= u32::BITS {
    word::small::clamp_bounds::<(E, M, C)>(min_bits as u32, max_bits as u32)
  } else {
    word::wide::clamp_bounds::<(E, M, C)>(min_bits, max_bits)
  };
  let exp_valid = model_clamp_bounds(model, min_bits, max_bits);
  assert_eq!(
    kernel_valid, exp_valid,
    "clamp_bounds({min_bits:#x}, {max_bits:#x})"
  );
  if exp_valid {
    let v = (ops.from_bits)(R::from_u128(v_bits));
    let lo = (ops.from_bits)(R::from_u128(min_bits));
    let hi = (ops.from_bits)(R::from_u128(max_bits));
    let got = (ops.to_bits)(&(ops.clamp)(&v, &lo, &hi)).to_u128();
    let exp = model_clamp(model, v_bits, min_bits, max_bits, default_nan);
    assert_eq!(got, exp, "clamp({v_bits:#x}, {min_bits:#x}, {max_bits:#x})");
  }
}

#[inline(never)]
fn check_clamp_panics<E, M, C, R>(ops: &OrderOps<E, M, C, R>, invalid: &[(u128, u128, u128)])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  for &(v_bits, min_bits, max_bits) in invalid {
    let v = (ops.from_bits)(R::from_u128(v_bits));
    let lo = (ops.from_bits)(R::from_u128(min_bits));
    let hi = (ops.from_bits)(R::from_u128(max_bits));
    let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
      let _ = (ops.clamp)(&v, &lo, &hi);
    }));
    let err = result.expect_err("clamp with invalid bounds must panic");
    let msg = err
      .downcast_ref::<&'static str>()
      .copied()
      .expect("clamp panic payload must be &'static str");
    assert_eq!(msg, "min > max, or either was NaN");
  }
}

fn boundary_set_16(exp_bits: u32, sig_bits: u32) -> Vec<u128> {
  let sign = 1u128 << 15;
  let xmax = (1u128 << exp_bits) - 1;
  let bias = (1u128 << (exp_bits - 1)) - 1;
  let sig_mask = (1u128 << sig_bits) - 1;
  let qbit = 1u128 << (sig_bits - 1);

  let inf = xmax << sig_bits;
  let min_norm = 1u128 << sig_bits;
  let max_sub = sig_mask;
  let one = bias << sig_bits;
  let max_fin = ((xmax - 1) << sig_bits) | sig_mask;

  let mut raw = vec![
    0,
    1,
    2,
    max_sub - 1,
    max_sub,
    min_norm,
    min_norm + 1,
    one - 1,
    one,
    one + 1,
    max_fin - 1,
    max_fin,
    inf,
    inf | 1,          // sNaN payload 1
    inf | (qbit - 1), // sNaN max payload
    inf | qbit,       // canonical qNaN
    inf | qbit | 1,   // qNaN payload 1
    inf | sig_mask,   // qNaN max payload
  ];
  let len = raw.len();
  for i in 0..len {
    raw.push(raw[i] | sign);
  }
  raw.sort_unstable();
  raw.dedup();
  raw
}

fn build_invalid_triples(model: Model, seed: u64, limit: usize) -> Vec<(u128, u128, u128)> {
  let mask = u128::MAX >> (128 - model.bits());
  let mut out = Vec::new();
  let mut words = Words::new(seed);
  while out.len() < limit {
    let v = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    let lo = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    let hi = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    if !model_clamp_bounds(model, lo, hi) {
      out.push((v, lo, hi));
    }
  }
  out
}

#[test]
fn order_f4e2m1_f6_f8_exhaustive() {
  for_each_small_exhaustive();
}

fn for_each_small_exhaustive() {
  let p4 = small_encodings(4);
  check_all_pairs(&order_ops_for!(f4e2m1), F4E2M1, &p4, None);

  let p6 = small_encodings(6);
  check_all_pairs(&order_ops_for!(f6e2m3), F6E2M3, &p6, None);
  check_all_pairs(&order_ops_for!(f6e3m2), F6E3M2, &p6, None);

  let p8 = small_encodings(8);
  check_all_pairs(&order_ops_for!(f8e4m3), F8E4M3, &p8, Some(0x7f));
  check_all_pairs(&order_ops_for!(f8e5m2), F8E5M2, &p8, Some(0x7e));
}

#[test]
fn order_f16_and_bf16() {
  let f16_bounds = if tier().is_miri() {
    vec![
      0x0000, 0x8000, 0x0001, 0x3c00, 0x7bff, 0x7c00, 0x7c01, 0x7e00, 0xfc00, 0xfe05,
    ]
  } else {
    boundary_set_16(5, 10)
  };
  let bf16_bounds = if tier().is_miri() {
    vec![
      0x0000, 0x8000, 0x0001, 0x3f80, 0x7f7f, 0x7f80, 0x7f81, 0x7fc0, 0xff80, 0xffc5,
    ]
  } else {
    boundary_set_16(8, 7)
  };
  let rand_n = match tier() {
    Tier::Miri => 64,
    Tier::Debug => 1 << 14,
    Tier::Full => 1 << 22,
  };

  check_all_pairs(
    &order_ops_for!(aliases::f16),
    F16,
    &f16_bounds,
    Some(0x7e00),
  );
  check_random_pairs(&order_ops_for!(aliases::f16), F16, rand_n, 16, Some(0x7e00));

  check_all_pairs(&order_ops_for!(bf16), BF16, &bf16_bounds, Some(0x7fc0));
  check_random_pairs(&order_ops_for!(bf16), BF16, rand_n, 17, Some(0x7fc0));
}

#[test]
fn order_f80_and_f128() {
  const F80_NAN: u128 = 0x7fff_c000_0000_0000_0000;
  const F128_NAN: u128 = 0x7fff_8000_0000_0000_0000_0000_0000_0000;

  let rand_n = match tier() {
    Tier::Miri => 64,
    Tier::Debug => 4096,
    Tier::Full => 1 << 18,
  };

  let f80_table = if tier().is_miri() {
    &F80_SPECIAL_PATTERNS[..8]
  } else {
    &F80_SPECIAL_PATTERNS[..]
  };
  check_all_pairs(&order_ops_for!(f80), F80, f80_table, Some(F80_NAN));
  check_random_pairs(&order_ops_for!(f80), F80, rand_n, 80, Some(F80_NAN));

  let mut f128_struct = structured_patterns(128);
  if tier().is_miri() {
    f128_struct.truncate(8);
  }
  check_all_pairs(
    &order_ops_for!(aliases::f128),
    F128,
    &f128_struct,
    Some(F128_NAN),
  );
  check_random_pairs(
    &order_ops_for!(aliases::f128),
    F128,
    rand_n,
    128,
    Some(F128_NAN),
  );
}

#[test]
fn order_array_storages() {
  let count = if tier().is_miri() { 64 } else { 1 << 12 };
  check_random_pairs(
    &order_ops_for!(Float<U5, U10, Ieee, [u8; 2]>),
    F16,
    count,
    101,
    Some(0x7e00),
  );
  check_random_pairs(
    &order_ops_for!(Float<U8, U7, Ieee, [u8; 2]>),
    BF16,
    count,
    102,
    Some(0x7fc0),
  );
  check_random_pairs(
    &order_ops_for!(Float<U4, U3, NanOnly, [u8; 1]>),
    F8E4M3,
    count,
    103,
    Some(0x7f),
  );
  check_random_pairs(
    &order_ops_for!(Float<U5, U2, Ieee, [u8; 1]>),
    F8E5M2,
    count,
    104,
    Some(0x7e),
  );
  check_random_pairs(
    &order_ops_for!(Float<U2, U3, FiniteOnly, [u8; 1]>),
    F6E2M3,
    count,
    105,
    None,
  );
  check_random_pairs(
    &order_ops_for!(Float<U3, U2, FiniteOnly, [u8; 1]>),
    F6E3M2,
    count,
    106,
    None,
  );
  check_random_pairs(
    &order_ops_for!(Float<U2, U1, FiniteOnly, [u8; 1]>),
    F4E2M1,
    count,
    107,
    None,
  );
}

#[inline(never)]
fn check_clamp_exhaustive<E, M, C, R>(ops: &OrderOps<E, M, C, R>, model: Model)
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let pats = if tier().is_miri() {
    let mut p = small_encodings(model.bits());
    p.truncate(4);
    p
  } else {
    small_encodings(model.bits())
  };
  for &v in &pats {
    for &lo in &pats {
      for &hi in &pats {
        check_clamp_triple(ops, model, v, lo, hi, None);
      }
    }
  }
}

#[inline(never)]
fn check_clamp_random<E, M, C, R>(
  ops: &OrderOps<E, M, C, R>,
  model: Model,
  count: usize,
  seed: u64,
  default_nan: Option<u128>,
) where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let mask = u128::MAX >> (128 - model.bits());
  let mut words = Words::new(seed);
  for _ in 0..count {
    let v = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    let lo = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    let hi = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
    check_clamp_triple(ops, model, v, lo, hi, default_nan);
  }
}

#[test]
fn clamp_exhaustive_small() {
  check_clamp_exhaustive(&order_ops_for!(f4e2m1), F4E2M1);
  check_clamp_exhaustive(&order_ops_for!(f6e2m3), F6E2M3);
  check_clamp_exhaustive(&order_ops_for!(f6e3m2), F6E3M2);
}

#[test]
fn clamp_random_and_panics() {
  const F80_NAN: u128 = 0x7fff_c000_0000_0000_0000;
  const F128_NAN: u128 = 0x7fff_8000_0000_0000_0000_0000_0000_0000;
  let rand_n = match tier() {
    Tier::Miri => 64,
    Tier::Debug => 1 << 14,
    Tier::Full => 1 << 20,
  };
  let panic_n = if tier().is_miri() { 4 } else { 64 };

  check_clamp_random(&order_ops_for!(f8e4m3), F8E4M3, rand_n, 201, Some(0x7f));
  check_clamp_random(&order_ops_for!(f8e5m2), F8E5M2, rand_n, 202, Some(0x7e));
  check_clamp_random(
    &order_ops_for!(aliases::f16),
    F16,
    rand_n,
    203,
    Some(0x7e00),
  );
  check_clamp_random(&order_ops_for!(bf16), BF16, rand_n, 204, Some(0x7fc0));
  check_clamp_random(&order_ops_for!(f80), F80, rand_n, 205, Some(F80_NAN));
  check_clamp_random(
    &order_ops_for!(aliases::f128),
    F128,
    rand_n,
    206,
    Some(F128_NAN),
  );

  check_clamp_panics(
    &order_ops_for!(f4e2m1),
    &build_invalid_triples(F4E2M1, 301, panic_n),
  );
  check_clamp_panics(
    &order_ops_for!(f6e2m3),
    &build_invalid_triples(F6E2M3, 302, panic_n),
  );
  check_clamp_panics(
    &order_ops_for!(f6e3m2),
    &build_invalid_triples(F6E3M2, 303, panic_n),
  );

  let mut inv_e4m3 = vec![(0x00, 0x7f, 0x7e), (0x00, 0x00, 0xff)];
  inv_e4m3.extend(build_invalid_triples(F8E4M3, 304, panic_n - inv_e4m3.len()));
  check_clamp_panics(&order_ops_for!(f8e4m3), &inv_e4m3);

  let mut inv_e5m2 = vec![(0x00, 0x7d, 0x7b), (0x00, 0x00, 0xfe)];
  inv_e5m2.extend(build_invalid_triples(F8E5M2, 305, panic_n - inv_e5m2.len()));
  check_clamp_panics(&order_ops_for!(f8e5m2), &inv_e5m2);

  let mut inv_f16 = vec![(0x0000, 0x7c01, 0x3c00), (0x0000, 0x0000, 0x7e00)];
  inv_f16.extend(build_invalid_triples(F16, 306, panic_n - inv_f16.len()));
  check_clamp_panics(&order_ops_for!(aliases::f16), &inv_f16);

  let mut inv_bf16 = vec![(0x0000, 0x7f81, 0x3f80), (0x0000, 0x0000, 0x7fc0)];
  inv_bf16.extend(build_invalid_triples(BF16, 307, panic_n - inv_bf16.len()));
  check_clamp_panics(&order_ops_for!(bf16), &inv_bf16);

  // Include x87 unsupported bounds (unnormal and pseudo-infinity).
  let mut inv_f80 = vec![
    (0, 0x3fff_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000),
    (0, 0, 0x7fff_0000_0000_0000_0000),
  ];
  inv_f80.extend(build_invalid_triples(F80, 308, panic_n - inv_f80.len()));
  check_clamp_panics(&order_ops_for!(f80), &inv_f80);

  let mut inv_f128 = vec![(0, F128_NAN, 0), (0, 0, F128_NAN)];
  inv_f128.extend(build_invalid_triples(F128, 309, panic_n - inv_f128.len()));
  check_clamp_panics(&order_ops_for!(aliases::f128), &inv_f128);
}

#[test]
fn order_reference_examples() {
  use aliases::f16;

  assert_eq!(
    f16::from_bits(0x8000)
      .max(&f16::from_bits(0x0000))
      .to_bits(),
    0x0000
  );
  assert_eq!(
    f16::from_bits(0x0000)
      .max(&f16::from_bits(0x8000))
      .to_bits(),
    0x0000
  );
  assert_eq!(
    f16::from_bits(0x0000)
      .min(&f16::from_bits(0x8000))
      .to_bits(),
    0x8000
  );
  assert_eq!(
    f16::from_bits(0x7c01)
      .max(&f16::from_bits(0x3c00))
      .to_bits(),
    0x3c00
  );
  assert_eq!(
    f16::from_bits(0x7c01)
      .max(&f16::from_bits(0xfe05))
      .to_bits(),
    0x7e01
  );
  assert_eq!(
    f16::from_bits(0x3c00)
      .maximum(&f16::from_bits(0xfc01))
      .to_bits(),
    0xfe01
  );
  assert_eq!(
    f16::from_bits(0x7e00)
      .minimum(&f16::from_bits(0x7c02))
      .to_bits(),
    0x7e00
  );
  assert_eq!(f16::from_bits(0x8000).signum().to_bits(), 0xbc00);
  assert_eq!(f16::from_bits(0xfc01).signum().to_bits(), 0xfe01);
  assert_eq!(
    f16::from_bits(0xfe00).total_cmp(&f16::from_bits(0xfc00)),
    Ordering::Less
  );
  assert_eq!(
    f16::from_bits(0x8000).total_cmp(&f16::from_bits(0x0000)),
    Ordering::Less
  );
  assert_eq!(
    f16::from_bits(0x8000)
      .clamp(&f16::from_bits(0x0000), &f16::from_bits(0x3c00))
      .to_bits(),
    0x8000
  );
  assert_eq!(
    f16::from_bits(0x8000)
      .clamp(&f16::from_bits(0x0000), &f16::from_bits(0x0000))
      .to_bits(),
    0x8000
  );

  let norm = f80::from_bits(0x0001_8000_0000_0000_0000);
  let pseudo = f80::from_bits(0x0000_8000_0000_0000_0000);
  assert_eq!(norm.total_cmp(&pseudo), Ordering::Less);
  assert!(norm == pseudo);
  assert_eq!(norm.max(&pseudo).to_bits(), norm.to_bits());
  assert_eq!(pseudo.max(&norm).to_bits(), pseudo.to_bits());

  // The negative side mirrors the positive one in the total order.
  let neg_norm = f80::from_bits(0x8001_8000_0000_0000_0000);
  let neg_pseudo = f80::from_bits(0x8000_8000_0000_0000_0000);
  assert!(neg_norm == neg_pseudo);
  assert_eq!(neg_norm.total_cmp(&neg_pseudo), Ordering::Greater);
  assert_eq!(neg_norm.max(&neg_pseudo).to_bits(), neg_norm.to_bits());
  assert_eq!(neg_pseudo.min(&neg_norm).to_bits(), neg_pseudo.to_bits());

  let unnormal = f80::from_bits(0x3fff_0000_0000_0000_0000);
  let one = f80::from_bits(0x3fff_8000_0000_0000_0000);
  assert_eq!(unnormal.max(&one).to_bits(), one.to_bits());
  assert_eq!(one.max(&unnormal).to_bits(), one.to_bits());
  assert_eq!(unnormal.min(&one).to_bits(), one.to_bits());
  assert_eq!(one.min(&unnormal).to_bits(), one.to_bits());
  assert_eq!(
    unnormal.max(&unnormal).to_bits(),
    0x7fff_c000_0000_0000_0000
  );
  assert_eq!(unnormal.min(&f80::NAN).to_bits(), f80::NAN.to_bits());
  assert_eq!(unnormal.maximum(&one).to_bits(), 0x7fff_c000_0000_0000_0000);
  assert_eq!(unnormal.minimum(&one).to_bits(), 0x7fff_c000_0000_0000_0000);
  assert_eq!(
    unnormal.clamp(&f80::ZERO, &f80::ONE).to_bits(),
    0x7fff_c000_0000_0000_0000
  );
}

#[test]
fn max_and_min_folds_keep_their_numbers_past_an_unsupported_operand() {
  let five = f80::from_bits(0x4001_a000_0000_0000_0000);
  let one = f80::ONE;
  let unnormal = f80::from_bits(0x3fff_0000_0000_0000_0000);
  for [a, b, c] in [
    [five, unnormal, one],
    [unnormal, five, one],
    [five, one, unnormal],
    [unnormal, one, five],
  ] {
    assert_eq!(a.max(&b).max(&c).to_bits(), five.to_bits());
    assert_eq!(a.min(&b).min(&c).to_bits(), one.to_bits());
  }
}

const _: () = {
  use aliases::f16;
  assert!(matches!(
    f16::NEG_ZERO.total_cmp(&f16::ZERO),
    Ordering::Less
  ));
  assert!(f16::NEG_ZERO.max(&f16::ZERO).to_bits() == 0x0000);
  assert!(f16::ZERO.min(&f16::NEG_ZERO).to_bits() == 0x8000);
  assert!(f16::ONE.maximum(&f16::NAN).to_bits() == f16::NAN.to_bits());
  assert!(f16::ONE.minimum(&f16::NAN).to_bits() == f16::NAN.to_bits());
  assert!(f16::NEG_ONE.clamp(&f16::ZERO, &f16::ONE).to_bits() == f16::ZERO.to_bits());
};
