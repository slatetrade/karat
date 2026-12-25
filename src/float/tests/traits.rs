//! Tests for [`BinaryFloat`], [`FloatNan`] and [`FloatInfinity`] on every [`Float`] format and
//! storage, and on `f32` and `f64`.

use core::{cmp::Ordering, fmt::Debug, num::FpCategory};

use std::{panic, vec::Vec};

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F80_SPECIAL_PATTERNS, F128, Kind,
  Model, StoragePattern,
  order::{model_clamp, model_clamp_bounds, model_max, model_maximum, model_min, model_minimum},
  sign::model_signum,
  small_encodings, wide_patterns,
};
use crate::{
  BinaryFloat, BinaryFormat, FiniteOnly, Float, FloatClass, FloatInfinity, FloatLayout, FloatNan,
  Ieee, NanOnly, RoundingMode, TryNewError, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, tier},
  float::format::{Binary32, Binary64, Spec},
};

pub(super) const F32_SAMPLES: [u32; 18] = [
  0x0000_0000,
  0x8000_0000,
  0x0000_0001,
  0x8000_0001,
  0x007f_ffff,
  0x807f_ffff,
  0x0080_0000,
  0x8080_0000,
  0x3f80_0000,
  0xbf80_0000,
  0x7f7f_ffff,
  0xff7f_ffff,
  0x7f80_0000,
  0xff80_0000,
  0x7f80_0001,
  0xff80_0005,
  0x7fc0_0000,
  0xffc0_0042,
];

pub(super) const F64_SAMPLES: [u64; 18] = [
  0x0000_0000_0000_0000,
  0x8000_0000_0000_0000,
  0x0000_0000_0000_0001,
  0x8000_0000_0000_0001,
  0x000f_ffff_ffff_ffff,
  0x800f_ffff_ffff_ffff,
  0x0010_0000_0000_0000,
  0x8010_0000_0000_0000,
  0x3ff0_0000_0000_0000,
  0xbff0_0000_0000_0000,
  0x7fef_ffff_ffff_ffff,
  0xffef_ffff_ffff_ffff,
  0x7ff0_0000_0000_0000,
  0xfff0_0000_0000_0000,
  0x7ff0_0000_0000_0001,
  0xfff0_0000_0000_0005,
  0x7ff8_0000_0000_0000,
  0xfff8_0000_0000_0042,
];

struct InherentOps<E, M, C, R> {
  to_bits: fn(&Float<E, M, C, R>) -> R,
  from_bits: fn(R) -> Float<E, M, C, R>,
  try_from_bits: fn(R) -> Result<Float<E, M, C, R>, TryNewError>,
  wrapping_from_bits: fn(R) -> Float<E, M, C, R>,
  is_nan: fn(&Float<E, M, C, R>) -> bool,
  is_infinite: fn(&Float<E, M, C, R>) -> bool,
  is_finite: fn(&Float<E, M, C, R>) -> bool,
  is_zero: fn(&Float<E, M, C, R>) -> bool,
  is_normal: fn(&Float<E, M, C, R>) -> bool,
  is_subnormal: fn(&Float<E, M, C, R>) -> bool,
  is_sign_positive: fn(&Float<E, M, C, R>) -> bool,
  is_sign_negative: fn(&Float<E, M, C, R>) -> bool,
  is_signaling_nan: fn(&Float<E, M, C, R>) -> bool,
  is_canonical: fn(&Float<E, M, C, R>) -> bool,
  classify: fn(&Float<E, M, C, R>) -> FpCategory,
  class: fn(&Float<E, M, C, R>) -> FloatClass,
  abs: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  neg: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  copysign: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  signum: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  total_cmp: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Ordering,
  max: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  min: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  maximum: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  minimum: fn(&Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  clamp: fn(&Float<E, M, C, R>, &Float<E, M, C, R>, &Float<E, M, C, R>) -> Float<E, M, C, R>,
  round_to_integral: fn(&Float<E, M, C, R>, RoundingMode) -> Float<E, M, C, R>,
  floor: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  ceil: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  trunc: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  round: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  round_ties_even: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  fract: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  next_up: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  next_down: fn(&Float<E, M, C, R>) -> Float<E, M, C, R>,
  to_f32: fn(&Float<E, M, C, R>) -> f32,
  to_f64: fn(&Float<E, M, C, R>) -> f64,
  round_to_f32: fn(&Float<E, M, C, R>, RoundingMode) -> f32,
  round_to_f64: fn(&Float<E, M, C, R>, RoundingMode) -> f64,
  to_f128: fn(&Float<E, M, C, R>) -> aliases::f128,
}

macro_rules! inherent_ops_for {
  ($ty:ty) => {
    InherentOps {
      to_bits: <$ty>::to_bits,
      from_bits: <$ty>::from_bits,
      try_from_bits: <$ty>::try_from_bits,
      wrapping_from_bits: <$ty>::wrapping_from_bits,
      is_nan: <$ty>::is_nan,
      is_infinite: <$ty>::is_infinite,
      is_finite: <$ty>::is_finite,
      is_zero: <$ty>::is_zero,
      is_normal: <$ty>::is_normal,
      is_subnormal: <$ty>::is_subnormal,
      is_sign_positive: <$ty>::is_sign_positive,
      is_sign_negative: <$ty>::is_sign_negative,
      is_signaling_nan: <$ty>::is_signaling_nan,
      is_canonical: <$ty>::is_canonical,
      classify: <$ty>::classify,
      class: <$ty>::class,
      abs: <$ty>::abs,
      neg: <$ty>::neg,
      copysign: <$ty>::copysign,
      signum: <$ty>::signum,
      total_cmp: <$ty>::total_cmp,
      max: <$ty>::max,
      min: <$ty>::min,
      maximum: <$ty>::maximum,
      minimum: <$ty>::minimum,
      clamp: <$ty>::clamp,
      round_to_integral: <$ty>::round_to_integral,
      floor: <$ty>::floor,
      ceil: <$ty>::ceil,
      trunc: <$ty>::trunc,
      round: <$ty>::round,
      round_ties_even: <$ty>::round_ties_even,
      fract: <$ty>::fract,
      next_up: <$ty>::next_up,
      next_down: <$ty>::next_down,
      to_f32: <$ty>::to_f32,
      to_f64: <$ty>::to_f64,
      round_to_f32: <$ty>::round_to_f32,
      round_to_f64: <$ty>::round_to_f64,
      to_f128: <$ty>::to_f128,
    }
  };
}

/// Generic helper verifying every `BinaryFloat` method against closures that invoke the inherent
/// methods of `Float`.
#[inline(never)]
fn check_binary_float_via_trait<E, M, C, R>(ops: &InherentOps<E, M, C, R>, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  check_float_consts::<Float<E, M, C, R>, E, M, C, R>(ops);
  check_trait_unary::<Float<E, M, C, R>, E, M, C, R>(ops, patterns);
  check_trait_binary::<Float<E, M, C, R>, E, M, C, R>(ops, patterns);
}

#[inline(never)]
fn check_float_consts<T, E, M, C, R>(ops: &InherentOps<E, M, C, R>)
where
  T: BinaryFloat<Repr = R>,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  type F<E, M, C, R> = Float<E, M, C, R>;
  assert_eq!(T::BITS, F::<E, M, C, R>::BITS);
  assert_eq!(T::EXPONENT_BITS, F::<E, M, C, R>::EXPONENT_BITS);
  assert_eq!(T::SIGNIFICAND_BITS, F::<E, M, C, R>::SIGNIFICAND_BITS);
  assert_eq!(T::EXPONENT_BIAS, F::<E, M, C, R>::EXPONENT_BIAS);
  assert_eq!(T::RADIX, F::<E, M, C, R>::RADIX);
  assert_eq!(T::MANTISSA_DIGITS, F::<E, M, C, R>::MANTISSA_DIGITS);
  assert_eq!(T::DIGITS, F::<E, M, C, R>::DIGITS);
  assert_eq!(T::MIN_EXP, F::<E, M, C, R>::MIN_EXP);
  assert_eq!(T::MAX_EXP, F::<E, M, C, R>::MAX_EXP);
  assert_eq!(T::MIN_10_EXP, F::<E, M, C, R>::MIN_10_EXP);
  assert_eq!(T::MAX_10_EXP, F::<E, M, C, R>::MAX_10_EXP);

  assert_eq!(T::ZERO.to_bits(), (ops.to_bits)(&F::<E, M, C, R>::ZERO));
  assert_eq!(
    T::NEG_ZERO.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::NEG_ZERO)
  );
  assert_eq!(T::ONE.to_bits(), (ops.to_bits)(&F::<E, M, C, R>::ONE));
  assert_eq!(
    T::NEG_ONE.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::NEG_ONE)
  );
  assert_eq!(T::MAX.to_bits(), (ops.to_bits)(&F::<E, M, C, R>::MAX));
  assert_eq!(T::MIN.to_bits(), (ops.to_bits)(&F::<E, M, C, R>::MIN));
  assert_eq!(
    T::MIN_POSITIVE.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::MIN_POSITIVE)
  );
  assert_eq!(
    T::MIN_POSITIVE_SUBNORMAL.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::MIN_POSITIVE_SUBNORMAL)
  );
  assert_eq!(
    T::MAX_SUBNORMAL.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::MAX_SUBNORMAL)
  );
  assert_eq!(
    T::EPSILON.to_bits(),
    (ops.to_bits)(&F::<E, M, C, R>::EPSILON)
  );
  assert_eq!(T::default().to_bits(), T::ZERO.to_bits());
}

#[inline(never)]
fn check_trait_unary<T, E, M, C, R>(ops: &InherentOps<E, M, C, R>, patterns: &[u128])
where
  T: BinaryFloat<Repr = R>,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  for &pattern in patterns {
    let raw = R::from_u128(pattern);
    let inh = (ops.from_bits)(raw);
    let tr = T::from_bits(raw);

    assert_eq!(tr.to_bits(), (ops.to_bits)(&inh));
    assert_eq!(
      T::try_from_bits(raw).map(|v| v.to_bits()),
      (ops.try_from_bits)(raw).map(|v| (ops.to_bits)(&v))
    );
    assert_eq!(
      T::wrapping_from_bits(raw).to_bits(),
      (ops.to_bits)(&(ops.wrapping_from_bits)(raw))
    );

    assert_eq!(tr.is_nan(), (ops.is_nan)(&inh));
    assert_eq!(tr.is_infinite(), (ops.is_infinite)(&inh));
    assert_eq!(tr.is_finite(), (ops.is_finite)(&inh));
    assert_eq!(tr.is_zero(), (ops.is_zero)(&inh));
    assert_eq!(tr.is_normal(), (ops.is_normal)(&inh));
    assert_eq!(tr.is_subnormal(), (ops.is_subnormal)(&inh));
    assert_eq!(tr.is_sign_positive(), (ops.is_sign_positive)(&inh));
    assert_eq!(tr.is_sign_negative(), (ops.is_sign_negative)(&inh));
    assert_eq!(tr.is_canonical(), (ops.is_canonical)(&inh));
    assert_eq!(tr.classify(), (ops.classify)(&inh));
    assert_eq!(tr.class(), (ops.class)(&inh));

    assert_eq!(tr.abs().to_bits(), (ops.to_bits)(&(ops.abs)(&inh)));
    assert_eq!(
      BinaryFloat::neg(&tr).to_bits(),
      (ops.to_bits)(&(ops.neg)(&inh))
    );
    assert_eq!((-tr).to_bits(), (ops.to_bits)(&(ops.neg)(&inh)));
    assert_eq!(tr.signum().to_bits(), (ops.to_bits)(&(ops.signum)(&inh)));

    assert_eq!(tr.floor().to_bits(), (ops.to_bits)(&(ops.floor)(&inh)));
    assert_eq!(tr.ceil().to_bits(), (ops.to_bits)(&(ops.ceil)(&inh)));
    assert_eq!(tr.trunc().to_bits(), (ops.to_bits)(&(ops.trunc)(&inh)));
    assert_eq!(tr.round().to_bits(), (ops.to_bits)(&(ops.round)(&inh)));
    assert_eq!(
      tr.round_ties_even().to_bits(),
      (ops.to_bits)(&(ops.round_ties_even)(&inh))
    );
    assert_eq!(tr.fract().to_bits(), (ops.to_bits)(&(ops.fract)(&inh)));
    assert_eq!(tr.next_up().to_bits(), (ops.to_bits)(&(ops.next_up)(&inh)));
    assert_eq!(
      tr.next_down().to_bits(),
      (ops.to_bits)(&(ops.next_down)(&inh))
    );
    assert_eq!(tr.to_f32().to_bits(), (ops.to_f32)(&inh).to_bits());
    assert_eq!(tr.to_f64().to_bits(), (ops.to_f64)(&inh).to_bits());
    assert_eq!(tr.to_f128().to_bits(), (ops.to_f128)(&inh).to_bits());
    for mode in [
      RoundingMode::HalfEven,
      RoundingMode::Ceiling,
      RoundingMode::Up05,
    ] {
      assert_eq!(
        tr.round_to_integral(mode).to_bits(),
        (ops.to_bits)(&(ops.round_to_integral)(&inh, mode))
      );
      assert_eq!(
        tr.round_to_f32(mode).to_bits(),
        (ops.round_to_f32)(&inh, mode).to_bits()
      );
      assert_eq!(
        tr.round_to_f64(mode).to_bits(),
        (ops.round_to_f64)(&inh, mode).to_bits()
      );
    }
  }

  // Verify out-of-range bits through trait `try_from_bits`, `wrapping_from_bits`, `from_bits`.
  if let Some(junk) = R::with_high_junk(patterns[0], T::BITS) {
    assert_eq!(
      T::try_from_bits(junk).err(),
      Some(TryNewError::new(T::BITS))
    );
    assert_eq!(
      T::wrapping_from_bits(junk).to_bits(),
      (ops.to_bits)(&(ops.wrapping_from_bits)(junk))
    );
    let res = panic::catch_unwind(panic::AssertUnwindSafe(|| T::from_bits(junk)));
    assert!(res.is_err());
  }
}

/// The operands of the binary methods: all of `patterns` for a format of at most 8 bits. For a
/// wider one, about 32 of them spread over their range, `-0`, the all-ones magnitude of each sign,
/// which is a NaN, and for `f80` its special patterns.
fn binary_sample(bits: u32, patterns: &[u128]) -> Vec<u128> {
  let mut sorted = patterns.to_vec();
  if bits <= 8 {
    return sorted;
  }
  sorted.sort_unstable();
  sorted.dedup();
  let step = (sorted.len() / 32).max(1);
  let mut sample: Vec<u128> = sorted.into_iter().step_by(step).collect();
  let sign = 1u128 << (bits - 1);
  sample.extend([sign, sign - 1, sign | (sign - 1)]);
  if bits == 80 {
    sample.extend_from_slice(&F80_SPECIAL_PATTERNS);
  }
  sample
}

#[inline(never)]
fn check_trait_binary<T, E, M, C, R>(ops: &InherentOps<E, M, C, R>, patterns: &[u128])
where
  T: BinaryFloat<Repr = R>,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let sample = binary_sample(T::BITS, patterns);
  let lo_inh = Float::<E, M, C, R>::NEG_ONE;
  let hi_inh = Float::<E, M, C, R>::ONE;
  let lo_tr = T::NEG_ONE;
  let hi_tr = T::ONE;

  for &pa in &sample {
    let ra = R::from_u128(pa);
    let ia = (ops.from_bits)(ra);
    let ta = T::from_bits(ra);
    assert_eq!(
      ta.clamp(&lo_tr, &hi_tr).to_bits(),
      (ops.to_bits)(&(ops.clamp)(&ia, &lo_inh, &hi_inh))
    );
    for &pb in &sample {
      let rb = R::from_u128(pb);
      let ib = (ops.from_bits)(rb);
      let tb = T::from_bits(rb);

      assert_eq!(
        ta.copysign(&tb).to_bits(),
        (ops.to_bits)(&(ops.copysign)(&ia, &ib))
      );
      assert_eq!(ta.total_cmp(&tb), (ops.total_cmp)(&ia, &ib));
      assert_eq!(ta.max(&tb).to_bits(), (ops.to_bits)(&(ops.max)(&ia, &ib)));
      assert_eq!(ta.min(&tb).to_bits(), (ops.to_bits)(&(ops.min)(&ia, &ib)));
      assert_eq!(
        ta.maximum(&tb).to_bits(),
        (ops.to_bits)(&(ops.maximum)(&ia, &ib))
      );
      assert_eq!(
        ta.minimum(&tb).to_bits(),
        (ops.to_bits)(&(ops.minimum)(&ia, &ib))
      );
    }
  }

  let err = panic::catch_unwind(panic::AssertUnwindSafe(|| {
    let _ = T::ZERO.clamp(&T::ONE, &T::NEG_ONE);
  }))
  .expect_err("BinaryFloat::clamp with min > max must panic");
  let msg = err.downcast_ref::<&'static str>().copied().unwrap();
  assert_eq!(msg, "min > max, or either was NaN");
}

#[inline(never)]
fn check_float_nan_via_trait<E, M, C, R>(ops: &InherentOps<E, M, C, R>, patterns: &[u128])
where
  C: crate::NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn check<T: FloatNan<Repr = R>, E, M, C, R>(
    ops: &InherentOps<E, M, C, R>,
    expected_nan: R,
    patterns: &[u128],
  ) where
    (E, M, C): FloatLayout<R>,
    R: StoragePattern,
  {
    assert_eq!(T::NAN.to_bits(), expected_nan);
    for &pattern in patterns {
      let raw = R::from_u128(pattern);
      let inh = (ops.from_bits)(raw);
      let tr = T::from_bits(raw);
      assert_eq!(tr.is_signaling_nan(), (ops.is_signaling_nan)(&inh));
    }
  }

  let expected_nan = (ops.to_bits)(&Float::<E, M, C, R>::NAN);
  check::<Float<E, M, C, R>, E, M, C, R>(ops, expected_nan, patterns);
}

#[inline(never)]
fn check_float_infinity_via_trait<E, M, C, R>(ops: &InherentOps<E, M, C, R>)
where
  C: crate::InfinityEncoding,
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  fn check<T: FloatInfinity<Repr = R>, R: Debug + PartialEq>(expected_pos: R, expected_neg: R) {
    assert_eq!(T::INFINITY.to_bits(), expected_pos);
    assert_eq!(T::NEG_INFINITY.to_bits(), expected_neg);
  }

  let pos = (ops.to_bits)(&Float::<E, M, C, R>::INFINITY);
  let neg = (ops.to_bits)(&Float::<E, M, C, R>::NEG_INFINITY);
  check::<Float<E, M, C, R>, R>(pos, neg);
}

macro_rules! test_format_traits {
  ($name:ident, $ty:ty, $arr:ty, $pats:expr, nan_inf) => {
    #[test]
    fn $name() {
      let pats = $pats;
      let o1 = inherent_ops_for!($ty);
      let o2 = inherent_ops_for!($arr);
      check_binary_float_via_trait(&o1, &pats);
      check_binary_float_via_trait(&o2, &pats);
      check_float_nan_via_trait(&o1, &pats);
      check_float_nan_via_trait(&o2, &pats);
      check_float_infinity_via_trait(&o1);
      check_float_infinity_via_trait(&o2);
    }
  };
  ($name:ident, $ty:ty, $arr:ty, $pats:expr, nan_only) => {
    #[test]
    fn $name() {
      let pats = $pats;
      let o1 = inherent_ops_for!($ty);
      let o2 = inherent_ops_for!($arr);
      check_binary_float_via_trait(&o1, &pats);
      check_binary_float_via_trait(&o2, &pats);
      check_float_nan_via_trait(&o1, &pats);
      check_float_nan_via_trait(&o2, &pats);
    }
  };
  ($name:ident, $ty:ty, $arr:ty, $pats:expr, finite_only) => {
    #[test]
    fn $name() {
      let pats = $pats;
      let o1 = inherent_ops_for!($ty);
      let o2 = inherent_ops_for!($arr);
      check_binary_float_via_trait(&o1, &pats);
      check_binary_float_via_trait(&o2, &pats);
    }
  };
}

test_format_traits!(
  traits_f16,
  aliases::f16,
  Float<U5, U10, Ieee, [u8; 2]>,
  small_encodings(F16.bits()),
  nan_inf
);
test_format_traits!(
  traits_bf16,
  bf16,
  Float<U8, U7, Ieee, [u8; 2]>,
  small_encodings(BF16.bits()),
  nan_inf
);
test_format_traits!(
  traits_f8e4m3,
  f8e4m3,
  Float<U4, U3, NanOnly, [u8; 1]>,
  small_encodings(F8E4M3.bits()),
  nan_only
);
test_format_traits!(
  traits_f8e5m2,
  f8e5m2,
  Float<U5, U2, Ieee, [u8; 1]>,
  small_encodings(F8E5M2.bits()),
  nan_inf
);
test_format_traits!(
  traits_f6e2m3,
  f6e2m3,
  Float<U2, U3, FiniteOnly, [u8; 1]>,
  small_encodings(F6E2M3.bits()),
  finite_only
);
test_format_traits!(
  traits_f6e3m2,
  f6e3m2,
  Float<U3, U2, FiniteOnly, [u8; 1]>,
  small_encodings(F6E3M2.bits()),
  finite_only
);
test_format_traits!(
  traits_f4e2m1,
  f4e2m1,
  Float<U2, U1, FiniteOnly, [u8; 1]>,
  small_encodings(F4E2M1.bits()),
  finite_only
);
test_format_traits!(
  traits_f80,
  f80,
  Float<U15, U64, X87, [u8; 10]>,
  wide_patterns(F80.bits()),
  nan_inf
);
test_format_traits!(
  traits_f128,
  aliases::f128,
  Float<U15, U112, Ieee, [u64; 2]>,
  wide_patterns(F128.bits()),
  nan_inf
);

/// Generic function bounded only by `(E, M, C): BinaryFormat`.
fn binary_format_bound_only<E, M, C>(
  a: Float<E, M, C>,
  b: Float<E, M, C>,
) -> (bool, Ordering, Float<E, M, C>)
where
  (E, M, C): BinaryFormat,
{
  (a.is_nan(), a.total_cmp(&b), a.max(&b))
}

#[test]
fn generic_binary_format_bound_alone() {
  let (nan, ord, m) = binary_format_bound_only(bf16::NEG_ZERO, bf16::ZERO);
  assert!(!nan);
  assert_eq!(ord, Ordering::Less);
  assert_eq!(m.to_bits(), bf16::ZERO.to_bits());

  let (nan, ord, m) = binary_format_bound_only(f8e4m3::NAN, f8e4m3::MAX);
  assert!(nan);
  assert_eq!(ord, Ordering::Greater);
  assert_eq!(m.to_bits(), f8e4m3::MAX.to_bits());

  let (nan, ord, m) = binary_format_bound_only(f6e2m3::MIN, f6e2m3::MAX);
  assert!(!nan);
  assert_eq!(ord, Ordering::Less);
  assert_eq!(m.to_bits(), f6e2m3::MAX.to_bits());
}

fn model_float_class(model: Model, bits: u128) -> FloatClass {
  let (class, neg) = model.decode(bits);
  match class {
    Class::Zero => {
      if neg {
        FloatClass::NegativeZero
      } else {
        FloatClass::PositiveZero
      }
    }
    Class::Subnormal => {
      if neg {
        FloatClass::NegativeSubnormal
      } else {
        FloatClass::PositiveSubnormal
      }
    }
    Class::Normal | Class::PseudoDenormal => {
      if neg {
        FloatClass::NegativeNormal
      } else {
        FloatClass::PositiveNormal
      }
    }
    Class::Infinity => {
      if neg {
        FloatClass::NegativeInfinity
      } else {
        FloatClass::PositiveInfinity
      }
    }
    Class::QuietNan => FloatClass::QuietNan,
    Class::SignalingNan | Class::Unsupported => FloatClass::SignalingNan,
  }
}

#[inline(never)]
fn check_native_f32_trait<T: FloatNan<Repr = u32> + FloatInfinity>(samples: &[u32]) {
  let model = Model::new(8, 23, Kind::Ieee);
  let one_bits = u128::from(1.0_f32.to_bits());

  assert_eq!(T::BITS, <Binary32 as Spec>::BITS);
  assert_eq!(T::EXPONENT_BITS, <Binary32 as Spec>::EXPONENT_BITS);
  assert_eq!(T::SIGNIFICAND_BITS, <Binary32 as Spec>::SIGNIFICAND_BITS);
  assert_eq!(T::EXPONENT_BIAS, <Binary32 as Spec>::BIAS);
  assert_eq!(T::RADIX, f32::RADIX);
  assert_eq!(T::MANTISSA_DIGITS, f32::MANTISSA_DIGITS);
  assert_eq!(T::DIGITS, <Binary32 as Spec>::DIGITS);
  assert_eq!(T::DIGITS, f32::DIGITS);
  assert_eq!(T::MIN_EXP, f32::MIN_EXP);
  assert_eq!(T::MAX_EXP, f32::MAX_EXP);
  assert_eq!(T::MIN_10_EXP, <Binary32 as Spec>::MIN_10_EXP);
  assert_eq!(T::MIN_10_EXP, f32::MIN_10_EXP);
  assert_eq!(T::MAX_10_EXP, <Binary32 as Spec>::MAX_10_EXP);
  assert_eq!(T::MAX_10_EXP, f32::MAX_10_EXP);

  assert_eq!(T::ZERO.to_bits(), 0.0_f32.to_bits());
  assert_eq!(T::NEG_ZERO.to_bits(), (-0.0_f32).to_bits());
  assert_eq!(T::ONE.to_bits(), 1.0_f32.to_bits());
  assert_eq!(T::NEG_ONE.to_bits(), (-1.0_f32).to_bits());
  assert_eq!(T::MAX.to_bits(), f32::MAX.to_bits());
  assert_eq!(T::MIN.to_bits(), f32::MIN.to_bits());
  assert_eq!(T::MIN_POSITIVE.to_bits(), f32::MIN_POSITIVE.to_bits());
  assert_eq!(T::MIN_POSITIVE_SUBNORMAL.to_bits(), 1);
  assert_eq!(T::MAX_SUBNORMAL.to_bits(), 0x007f_ffff);
  assert_eq!(T::EPSILON.to_bits(), f32::EPSILON.to_bits());
  assert_eq!(T::NAN.to_bits(), 0x7fc0_0000);
  assert_eq!(T::INFINITY.to_bits(), f32::INFINITY.to_bits());
  assert_eq!(T::NEG_INFINITY.to_bits(), f32::NEG_INFINITY.to_bits());

  for &bits in samples {
    let std_v = f32::from_bits(bits);
    let tr = T::from_bits(bits);
    let b128 = u128::from(bits);
    let (mclass, _) = model.decode(b128);

    assert_eq!(tr.to_bits(), std_v.to_bits());
    assert_eq!(T::try_from_bits(bits).unwrap().to_bits(), bits);
    assert_eq!(T::wrapping_from_bits(bits).to_bits(), bits);
    assert_eq!(tr.is_nan(), std_v.is_nan());
    assert_eq!(tr.is_infinite(), std_v.is_infinite());
    assert_eq!(tr.is_finite(), std_v.is_finite());
    assert_eq!(tr.is_zero(), std_v == 0.0);
    assert_eq!(tr.is_normal(), std_v.is_normal());
    assert_eq!(tr.is_subnormal(), std_v.is_subnormal());
    assert_eq!(tr.is_sign_positive(), std_v.is_sign_positive());
    assert_eq!(tr.is_sign_negative(), std_v.is_sign_negative());
    assert!(tr.is_canonical());
    assert_eq!(tr.classify(), std_v.classify());
    assert_eq!(tr.class(), model_float_class(model, b128));
    assert_eq!(tr.is_signaling_nan(), mclass.is_signaling_nan());

    assert_eq!(tr.abs().to_bits(), std_v.abs().to_bits());
    assert_eq!(BinaryFloat::neg(&tr).to_bits(), (-std_v).to_bits());
    assert_eq!((-tr).to_bits(), (-std_v).to_bits());
    assert_eq!(
      tr.copysign(&T::NEG_ZERO).to_bits(),
      std_v.copysign(-0.0).to_bits()
    );
    assert_eq!(
      tr.copysign(&T::ZERO).to_bits(),
      std_v.copysign(0.0).to_bits()
    );
    assert_eq!(
      u128::from(tr.signum().to_bits()),
      model_signum(model, b128, one_bits, Some(0x7fc0_0000))
    );
  }

  let pair_count = samples.len().min(32);
  for &a in &samples[..pair_count] {
    let sa = f32::from_bits(a);
    let ta = T::from_bits(a);
    for &b in &samples[..pair_count] {
      let sb = f32::from_bits(b);
      let tb = T::from_bits(b);
      assert_eq!(ta.total_cmp(&tb), sa.total_cmp(&sb));
      assert_eq!(
        u128::from(ta.max(&tb).to_bits()),
        model_max(model, u128::from(a), u128::from(b), Some(0x7fc0_0000))
      );
      assert_eq!(
        u128::from(ta.min(&tb).to_bits()),
        model_min(model, u128::from(a), u128::from(b), Some(0x7fc0_0000))
      );
      assert_eq!(
        u128::from(ta.maximum(&tb).to_bits()),
        model_maximum(model, u128::from(a), u128::from(b), Some(0x7fc0_0000))
      );
      assert_eq!(
        u128::from(ta.minimum(&tb).to_bits()),
        model_minimum(model, u128::from(a), u128::from(b), Some(0x7fc0_0000))
      );
    }
  }

  // Clamp against the model on a triple sample, plus invalid-bound panics.
  let triple_n = samples.len().min(12);
  for &v in &samples[..triple_n] {
    for &lo in &samples[..triple_n] {
      for &hi in &samples[..triple_n] {
        if model_clamp_bounds(model, u128::from(lo), u128::from(hi)) {
          let got = T::from_bits(v)
            .clamp(&T::from_bits(lo), &T::from_bits(hi))
            .to_bits();
          let exp = model_clamp(
            model,
            u128::from(v),
            u128::from(lo),
            u128::from(hi),
            Some(0x7fc0_0000),
          );
          assert_eq!(u128::from(got), exp);
        }
      }
    }
  }

  let err = panic::catch_unwind(panic::AssertUnwindSafe(|| {
    let _ = T::ZERO.clamp(&T::NAN, &T::ONE);
  }))
  .expect_err("f32 clamp with NaN bound must panic");
  assert_eq!(
    err.downcast_ref::<&'static str>().copied().unwrap(),
    "min > max, or either was NaN"
  );
}

#[inline(never)]
fn check_native_f64_trait<T: FloatNan<Repr = u64> + FloatInfinity>(samples: &[u64]) {
  let model = Model::new(11, 52, Kind::Ieee);
  let one_bits = u128::from(1.0_f64.to_bits());
  const F64_NAN: u128 = 0x7ff8_0000_0000_0000;

  assert_eq!(T::BITS, <Binary64 as Spec>::BITS);
  assert_eq!(T::EXPONENT_BITS, <Binary64 as Spec>::EXPONENT_BITS);
  assert_eq!(T::SIGNIFICAND_BITS, <Binary64 as Spec>::SIGNIFICAND_BITS);
  assert_eq!(T::EXPONENT_BIAS, <Binary64 as Spec>::BIAS);
  assert_eq!(T::RADIX, f64::RADIX);
  assert_eq!(T::MANTISSA_DIGITS, f64::MANTISSA_DIGITS);
  assert_eq!(T::DIGITS, <Binary64 as Spec>::DIGITS);
  assert_eq!(T::DIGITS, f64::DIGITS);
  assert_eq!(T::MIN_EXP, f64::MIN_EXP);
  assert_eq!(T::MAX_EXP, f64::MAX_EXP);
  assert_eq!(T::MIN_10_EXP, <Binary64 as Spec>::MIN_10_EXP);
  assert_eq!(T::MIN_10_EXP, f64::MIN_10_EXP);
  assert_eq!(T::MAX_10_EXP, <Binary64 as Spec>::MAX_10_EXP);
  assert_eq!(T::MAX_10_EXP, f64::MAX_10_EXP);

  assert_eq!(T::ZERO.to_bits(), 0.0_f64.to_bits());
  assert_eq!(T::NEG_ZERO.to_bits(), (-0.0_f64).to_bits());
  assert_eq!(T::ONE.to_bits(), 1.0_f64.to_bits());
  assert_eq!(T::NEG_ONE.to_bits(), (-1.0_f64).to_bits());
  assert_eq!(T::MAX.to_bits(), f64::MAX.to_bits());
  assert_eq!(T::MIN.to_bits(), f64::MIN.to_bits());
  assert_eq!(T::MIN_POSITIVE.to_bits(), f64::MIN_POSITIVE.to_bits());
  assert_eq!(T::MIN_POSITIVE_SUBNORMAL.to_bits(), 1);
  assert_eq!(T::MAX_SUBNORMAL.to_bits(), 0x000f_ffff_ffff_ffff);
  assert_eq!(T::EPSILON.to_bits(), f64::EPSILON.to_bits());
  assert_eq!(T::NAN.to_bits(), 0x7ff8_0000_0000_0000);
  assert_eq!(T::INFINITY.to_bits(), f64::INFINITY.to_bits());
  assert_eq!(T::NEG_INFINITY.to_bits(), f64::NEG_INFINITY.to_bits());

  for &bits in samples {
    let std_v = f64::from_bits(bits);
    let tr = T::from_bits(bits);
    let b128 = u128::from(bits);
    let (mclass, _) = model.decode(b128);

    assert_eq!(tr.to_bits(), std_v.to_bits());
    assert_eq!(T::try_from_bits(bits).unwrap().to_bits(), bits);
    assert_eq!(T::wrapping_from_bits(bits).to_bits(), bits);
    assert_eq!(tr.is_nan(), std_v.is_nan());
    assert_eq!(tr.is_infinite(), std_v.is_infinite());
    assert_eq!(tr.is_finite(), std_v.is_finite());
    assert_eq!(tr.is_zero(), std_v == 0.0);
    assert_eq!(tr.is_normal(), std_v.is_normal());
    assert_eq!(tr.is_subnormal(), std_v.is_subnormal());
    assert_eq!(tr.is_sign_positive(), std_v.is_sign_positive());
    assert_eq!(tr.is_sign_negative(), std_v.is_sign_negative());
    assert!(tr.is_canonical());
    assert_eq!(tr.classify(), std_v.classify());
    assert_eq!(tr.class(), model_float_class(model, b128));
    assert_eq!(tr.is_signaling_nan(), mclass.is_signaling_nan());

    assert_eq!(tr.abs().to_bits(), std_v.abs().to_bits());
    assert_eq!(BinaryFloat::neg(&tr).to_bits(), (-std_v).to_bits());
    assert_eq!((-tr).to_bits(), (-std_v).to_bits());
    assert_eq!(
      tr.copysign(&T::NEG_ZERO).to_bits(),
      std_v.copysign(-0.0).to_bits()
    );
    assert_eq!(
      tr.copysign(&T::ZERO).to_bits(),
      std_v.copysign(0.0).to_bits()
    );
    assert_eq!(
      u128::from(tr.signum().to_bits()),
      model_signum(model, b128, one_bits, Some(F64_NAN))
    );
  }

  let pair_count = samples.len().min(32);
  for &a in &samples[..pair_count] {
    let sa = f64::from_bits(a);
    let ta = T::from_bits(a);
    for &b in &samples[..pair_count] {
      let sb = f64::from_bits(b);
      let tb = T::from_bits(b);
      assert_eq!(ta.total_cmp(&tb), sa.total_cmp(&sb));
      assert_eq!(
        u128::from(ta.max(&tb).to_bits()),
        model_max(model, u128::from(a), u128::from(b), Some(F64_NAN))
      );
      assert_eq!(
        u128::from(ta.min(&tb).to_bits()),
        model_min(model, u128::from(a), u128::from(b), Some(F64_NAN))
      );
      assert_eq!(
        u128::from(ta.maximum(&tb).to_bits()),
        model_maximum(model, u128::from(a), u128::from(b), Some(F64_NAN))
      );
      assert_eq!(
        u128::from(ta.minimum(&tb).to_bits()),
        model_minimum(model, u128::from(a), u128::from(b), Some(F64_NAN))
      );
    }
  }

  let triple_n = samples.len().min(12);
  for &v in &samples[..triple_n] {
    for &lo in &samples[..triple_n] {
      for &hi in &samples[..triple_n] {
        if model_clamp_bounds(model, u128::from(lo), u128::from(hi)) {
          let got = T::from_bits(v)
            .clamp(&T::from_bits(lo), &T::from_bits(hi))
            .to_bits();
          let exp = model_clamp(
            model,
            u128::from(v),
            u128::from(lo),
            u128::from(hi),
            Some(F64_NAN),
          );
          assert_eq!(u128::from(got), exp);
        }
      }
    }
  }

  let err = panic::catch_unwind(panic::AssertUnwindSafe(|| {
    let _ = T::ZERO.clamp(&T::ONE, &T::ZERO);
  }))
  .expect_err("f64 clamp with min > max must panic");
  assert_eq!(
    err.downcast_ref::<&'static str>().copied().unwrap(),
    "min > max, or either was NaN"
  );
}

#[test]
fn traits_native_f32_and_f64() {
  let rand_n = match tier() {
    Tier::Miri => 64,
    Tier::Debug => 1 << 14,
    Tier::Full => 1 << 20,
  };

  let mut f32_samples: Vec<u32> = F32_SAMPLES.to_vec();
  let mut words = Words::new(32);
  for _ in 0..rand_n {
    f32_samples.push(words.next() as u32);
  }
  check_native_f32_trait::<f32>(&f32_samples);

  // Fully qualified trait calls demonstrating documented divergences from std.
  assert_eq!(BinaryFloat::max(&-0.0_f32, &0.0_f32).to_bits(), 0x0000_0000);
  assert_eq!(BinaryFloat::min(&0.0_f32, &-0.0_f32).to_bits(), 0x8000_0000);
  assert_eq!(
    BinaryFloat::signum(&f32::from_bits(0xff80_0005)).to_bits(),
    0xffc0_0005
  );
  assert_eq!(
    BinaryFloat::clamp(&f32::from_bits(0xff80_0005), &0.0_f32, &1.0_f32).to_bits(),
    0xffc0_0005
  );
  assert_eq!(
    BinaryFloat::maximum(&1.0_f32, &f32::from_bits(0x7f80_0001)).to_bits(),
    0x7fc0_0001
  );
  assert_eq!(
    BinaryFloat::minimum(&1.0_f32, &f32::from_bits(0xff80_0007)).to_bits(),
    0xffc0_0007
  );

  let mut f64_samples: Vec<u64> = F64_SAMPLES.to_vec();
  let mut words64 = Words::new(64);
  for _ in 0..rand_n {
    f64_samples.push(words64.next());
  }
  check_native_f64_trait::<f64>(&f64_samples);

  assert_eq!(
    BinaryFloat::max(&-0.0_f64, &0.0_f64).to_bits(),
    0x0000_0000_0000_0000
  );
  assert_eq!(
    BinaryFloat::signum(&f64::from_bits(0xfff0_0000_0000_0005)).to_bits(),
    0xfff8_0000_0000_0005
  );
  assert_eq!(
    BinaryFloat::clamp(&f64::from_bits(0xfff0_0000_0000_0005), &0.0_f64, &1.0_f64).to_bits(),
    0xfff8_0000_0000_0005
  );
}
