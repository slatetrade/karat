//! Tests for the nine standard formats, their types, layouts, format constants and value
//! constants.

use core::any::TypeId;

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Model, StoragePattern,
};
use crate::{
  BinaryFormat, BitWidth, FiniteOnly, Float, FloatLayout, Ieee, InfinityEncoding, NanEncoding,
  NanOnly, X87,
  aliases::{self, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
};

/// Expected format constants of one format.
struct FormatSpec {
  bits: u32,
  exponent_bits: u32,
  significand_bits: u32,
  exponent_bias: i32,
  mantissa_digits: u32,
  digits: u32,
  min_exp: i32,
  max_exp: i32,
  min_10_exp: i32,
  max_10_exp: i32,
  /// Exact largest finite value in `f64` for the seven small formats, or `None` for `f80`/`f128`.
  max_f64: Option<f64>,
}

/// Expected value constant bit patterns of one format.
pub(super) struct ValuePatterns {
  pub(super) zero: u128,
  neg_zero: u128,
  pub(super) one: u128,
  neg_one: u128,
  pub(super) max: u128,
  min: u128,
  min_positive: u128,
  min_positive_subnormal: u128,
  max_subnormal: u128,
  epsilon: u128,
  pub(super) nan: Option<u128>,
  pub(super) infinity: Option<u128>,
  neg_infinity: Option<u128>,
}

pub(super) const F16_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x0000,
  neg_zero: 0x8000,
  one: 0x3c00,
  neg_one: 0xbc00,
  max: 0x7bff,
  min: 0xfbff,
  min_positive: 0x0400,
  min_positive_subnormal: 0x0001,
  max_subnormal: 0x03ff,
  epsilon: 0x1400,
  nan: Some(0x7e00),
  infinity: Some(0x7c00),
  neg_infinity: Some(0xfc00),
};

pub(super) const BF16_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x0000,
  neg_zero: 0x8000,
  one: 0x3f80,
  neg_one: 0xbf80,
  max: 0x7f7f,
  min: 0xff7f,
  min_positive: 0x0080,
  min_positive_subnormal: 0x0001,
  max_subnormal: 0x007f,
  epsilon: 0x3c00,
  nan: Some(0x7fc0),
  infinity: Some(0x7f80),
  neg_infinity: Some(0xff80),
};

pub(super) const F8E4M3_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x00,
  neg_zero: 0x80,
  one: 0x38,
  neg_one: 0xb8,
  max: 0x7e,
  min: 0xfe,
  min_positive: 0x08,
  min_positive_subnormal: 0x01,
  max_subnormal: 0x07,
  epsilon: 0x20,
  nan: Some(0x7f),
  infinity: None,
  neg_infinity: None,
};

pub(super) const F8E5M2_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x00,
  neg_zero: 0x80,
  one: 0x3c,
  neg_one: 0xbc,
  max: 0x7b,
  min: 0xfb,
  min_positive: 0x04,
  min_positive_subnormal: 0x01,
  max_subnormal: 0x03,
  epsilon: 0x34,
  nan: Some(0x7e),
  infinity: Some(0x7c),
  neg_infinity: Some(0xfc),
};

pub(super) const F6E2M3_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x00,
  neg_zero: 0x20,
  one: 0x08,
  neg_one: 0x28,
  max: 0x1f,
  min: 0x3f,
  min_positive: 0x08,
  min_positive_subnormal: 0x01,
  max_subnormal: 0x07,
  epsilon: 0x01,
  nan: None,
  infinity: None,
  neg_infinity: None,
};

pub(super) const F6E3M2_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x00,
  neg_zero: 0x20,
  one: 0x0c,
  neg_one: 0x2c,
  max: 0x1f,
  min: 0x3f,
  min_positive: 0x04,
  min_positive_subnormal: 0x01,
  max_subnormal: 0x03,
  epsilon: 0x04,
  nan: None,
  infinity: None,
  neg_infinity: None,
};

pub(super) const F4E2M1_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x0,
  neg_zero: 0x8,
  one: 0x2,
  neg_one: 0xa,
  max: 0x7,
  min: 0xf,
  min_positive: 0x2,
  min_positive_subnormal: 0x1,
  max_subnormal: 0x1,
  epsilon: 0x1,
  nan: None,
  infinity: None,
  neg_infinity: None,
};

pub(super) const F80_VALUES: ValuePatterns = ValuePatterns {
  zero: 0x0000_0000_0000_0000_0000,
  neg_zero: 0x8000_0000_0000_0000_0000,
  one: 0x3fff_8000_0000_0000_0000,
  neg_one: 0xbfff_8000_0000_0000_0000,
  max: 0x7ffe_ffff_ffff_ffff_ffff,
  min: 0xfffe_ffff_ffff_ffff_ffff,
  min_positive: 0x0001_8000_0000_0000_0000,
  min_positive_subnormal: 0x0000_0000_0000_0000_0001,
  max_subnormal: 0x0000_7fff_ffff_ffff_ffff,
  epsilon: 0x3fc0_8000_0000_0000_0000,
  nan: Some(0x7fff_c000_0000_0000_0000),
  infinity: Some(0x7fff_8000_0000_0000_0000),
  neg_infinity: Some(0xffff_8000_0000_0000_0000),
};

pub(super) const F128_VALUES: ValuePatterns = ValuePatterns {
  zero: 0,
  neg_zero: 0x8000 << 112,
  one: 0x3fff << 112,
  neg_one: 0xbfff << 112,
  max: 0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
  min: 0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
  min_positive: 0x0001 << 112,
  min_positive_subnormal: 1,
  max_subnormal: 0x0000_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
  epsilon: 0x3f8f << 112,
  nan: Some(0x7fff_8000 << 96),
  infinity: Some(0x7fff << 112),
  neg_infinity: Some(0xffff << 112),
};

#[inline(never)]
fn check_alias_type<Alias: 'static, E: 'static, M: 'static, C: 'static, R: 'static>()
where
  (E, M, C): BinaryFormat<Repr = R>,
{
  assert_eq!(TypeId::of::<Alias>(), TypeId::of::<Float<E, M, C>>());
  assert_eq!(TypeId::of::<Alias>(), TypeId::of::<Float<E, M, C, R>>());
  assert_eq!(
    TypeId::of::<<(E, M, C) as BinaryFormat>::Repr>(),
    TypeId::of::<<<(E, M, C) as BinaryFormat>::Bits as BitWidth>::Unsigned>(),
  );
  assert_eq!(size_of::<Alias>(), size_of::<R>());
  assert_eq!(align_of::<Alias>(), align_of::<R>());
}

#[inline(never)]
fn check_format_constants<E, M, C>(expected: &FormatSpec)
where
  (E, M, C): BinaryFormat,
{
  assert_eq!(Float::<E, M, C>::BITS, expected.bits);
  assert_eq!(Float::<E, M, C>::EXPONENT_BITS, expected.exponent_bits);
  assert_eq!(
    Float::<E, M, C>::SIGNIFICAND_BITS,
    expected.significand_bits
  );
  assert_eq!(Float::<E, M, C>::EXPONENT_BIAS, expected.exponent_bias);
  assert_eq!(Float::<E, M, C>::RADIX, 2);
  assert_eq!(Float::<E, M, C>::MANTISSA_DIGITS, expected.mantissa_digits);
  assert_eq!(Float::<E, M, C>::DIGITS, expected.digits);
  assert_eq!(Float::<E, M, C>::MIN_EXP, expected.min_exp);
  assert_eq!(Float::<E, M, C>::MAX_EXP, expected.max_exp);
  assert_eq!(Float::<E, M, C>::MIN_10_EXP, expected.min_10_exp);
  assert_eq!(Float::<E, M, C>::MAX_10_EXP, expected.max_10_exp);

  // Independently recompute DIGITS, MIN_10_EXP and MAX_10_EXP with f64.
  let p = Float::<E, M, C>::MANTISSA_DIGITS;
  let emin = Float::<E, M, C>::MIN_EXP - 1;
  let emax = Float::<E, M, C>::MAX_EXP - 1;
  let digits = ((p - 1) as f64 * core::f64::consts::LOG10_2).floor() as u32;
  let min_10_exp = (emin as f64 * core::f64::consts::LOG10_2).ceil() as i32;
  let max_10_exp = match expected.max_f64 {
    Some(max) => max.log10().floor() as i32,
    None => {
      let mantissa_log = (2.0 - 2.0_f64.powi(1 - p as i32)).log10();
      (emax as f64 * core::f64::consts::LOG10_2 + mantissa_log).floor() as i32
    }
  };
  assert_eq!(Float::<E, M, C>::DIGITS, digits);
  assert_eq!(Float::<E, M, C>::MIN_10_EXP, min_10_exp);
  assert_eq!(Float::<E, M, C>::MAX_10_EXP, max_10_exp);
}

#[inline(never)]
fn check_model_patterns(model: Model, values: &ValuePatterns) {
  assert_eq!(model.decode(values.zero), (Class::Zero, false));
  assert_eq!(model.decode(values.neg_zero), (Class::Zero, true));
  assert_eq!(model.decode(values.one), (Class::Normal, false));
  assert_eq!(model.decode(values.neg_one), (Class::Normal, true));
  assert_eq!(model.decode(values.max), (Class::Normal, false));
  assert_eq!(model.decode(values.min), (Class::Normal, true));
  assert_eq!(model.decode(values.min_positive), (Class::Normal, false));
  assert_eq!(
    model.decode(values.min_positive_subnormal),
    (Class::Subnormal, false)
  );
  assert_eq!(
    model.decode(values.max_subnormal),
    (Class::Subnormal, false)
  );
  let (eps_class, eps_neg) = model.decode(values.epsilon);
  assert!(!eps_neg);
  assert!(eps_class.is_normal() || eps_class.is_subnormal());
  if let Some(nan) = values.nan {
    assert_eq!(model.decode(nan), (Class::QuietNan, false));
  }
  if let Some(inf) = values.infinity {
    assert_eq!(model.decode(inf), (Class::Infinity, false));
  }
  if let Some(neg_inf) = values.neg_infinity {
    assert_eq!(model.decode(neg_inf), (Class::Infinity, true));
  }
}

#[inline(never)]
fn check_common_constants<E, M, C, R>(bits: fn(&Float<E, M, C, R>) -> R, values: &ValuePatterns)
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let check = |value: Float<E, M, C, R>, expected: u128| {
    let raw = bits(&value);
    assert_eq!(raw, R::from_u128(expected));
    assert_eq!(raw.to_u128(), expected);
  };
  check(Float::<E, M, C, R>::ZERO, values.zero);
  check(Float::<E, M, C, R>::NEG_ZERO, values.neg_zero);
  check(Float::<E, M, C, R>::ONE, values.one);
  check(Float::<E, M, C, R>::NEG_ONE, values.neg_one);
  check(Float::<E, M, C, R>::MAX, values.max);
  check(Float::<E, M, C, R>::MIN, values.min);
  check(Float::<E, M, C, R>::MIN_POSITIVE, values.min_positive);
  check(
    Float::<E, M, C, R>::MIN_POSITIVE_SUBNORMAL,
    values.min_positive_subnormal,
  );
  check(Float::<E, M, C, R>::MAX_SUBNORMAL, values.max_subnormal);
  check(Float::<E, M, C, R>::EPSILON, values.epsilon);

  // Default, Clone and Copy.
  let default = Float::<E, M, C, R>::default();
  assert_eq!(bits(&default), bits(&Float::<E, M, C, R>::ZERO));
  let copied = Float::<E, M, C, R>::MAX;
  #[expect(
    clippy::clone_on_copy,
    reason = "an implicit copy would skip the float's Clone implementation"
  )]
  let cloned = copied.clone();
  assert_eq!(bits(&cloned), bits(&copied));
  let mut target = Float::<E, M, C, R>::ZERO;
  target.clone_from(&Float::<E, M, C, R>::NEG_ONE);
  assert_eq!(bits(&target), bits(&Float::<E, M, C, R>::NEG_ONE));
}

#[inline(never)]
fn check_nan_constant<E, M, C, R>(bits: fn(&Float<E, M, C, R>) -> R, expected: u128)
where
  (E, M, C): FloatLayout<R>,
  C: NanEncoding,
  R: StoragePattern,
{
  let raw = bits(&Float::<E, M, C, R>::NAN);
  assert_eq!(raw, R::from_u128(expected));
  assert_eq!(raw.to_u128(), expected);
}

#[inline(never)]
fn check_infinity_constants<E, M, C, R>(bits: fn(&Float<E, M, C, R>) -> R, pos: u128, neg: u128)
where
  (E, M, C): FloatLayout<R>,
  C: InfinityEncoding,
  R: StoragePattern,
{
  let raw_pos = bits(&Float::<E, M, C, R>::INFINITY);
  assert_eq!(raw_pos, R::from_u128(pos));
  assert_eq!(raw_pos.to_u128(), pos);
  let raw_neg = bits(&Float::<E, M, C, R>::NEG_INFINITY);
  assert_eq!(raw_neg, R::from_u128(neg));
  assert_eq!(raw_neg.to_u128(), neg);
}

macro_rules! check_storage_values {
  (ieee, $fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $values:expr) => {
    #[inline(never)]
    fn $fn_name() {
      let to_bits: fn(&Float<$e, $m, $c, $r>) -> $r = Float::<$e, $m, $c, $r>::to_bits;
      check_common_constants::<$e, $m, $c, $r>(to_bits, &$values);
      check_nan_constant::<$e, $m, $c, $r>(to_bits, $values.nan.unwrap());
      check_infinity_constants::<$e, $m, $c, $r>(
        to_bits,
        $values.infinity.unwrap(),
        $values.neg_infinity.unwrap(),
      );
    }
  };
  (nan_only, $fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $values:expr) => {
    #[inline(never)]
    fn $fn_name() {
      let to_bits: fn(&Float<$e, $m, $c, $r>) -> $r = Float::<$e, $m, $c, $r>::to_bits;
      check_common_constants::<$e, $m, $c, $r>(to_bits, &$values);
      check_nan_constant::<$e, $m, $c, $r>(to_bits, $values.nan.unwrap());
    }
  };
  (finite_only, $fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $values:expr) => {
    #[inline(never)]
    fn $fn_name() {
      let to_bits: fn(&Float<$e, $m, $c, $r>) -> $r = Float::<$e, $m, $c, $r>::to_bits;
      check_common_constants::<$e, $m, $c, $r>(to_bits, &$values);
    }
  };
}

#[test]
fn alias_types_and_layouts() {
  check_alias_type::<aliases::f16, U5, U10, Ieee, u16>();
  check_alias_type::<bf16, U8, U7, Ieee, u16>();
  check_alias_type::<aliases::f128, U15, U112, Ieee, u128>();
  check_alias_type::<f80, U15, U64, X87, u128>();
  check_alias_type::<f8e4m3, U4, U3, NanOnly, u8>();
  check_alias_type::<f8e5m2, U5, U2, Ieee, u8>();
  check_alias_type::<f6e2m3, U2, U3, FiniteOnly, u8>();
  check_alias_type::<f6e3m2, U3, U2, FiniteOnly, u8>();
  check_alias_type::<f4e2m1, U2, U1, FiniteOnly, u8>();

  assert_eq!(TypeId::of::<crate::bf16>(), TypeId::of::<aliases::bf16>());
  assert_eq!(TypeId::of::<crate::f80>(), TypeId::of::<aliases::f80>());
  assert_eq!(
    TypeId::of::<crate::f8e4m3>(),
    TypeId::of::<aliases::f8e4m3>()
  );
  assert_eq!(
    TypeId::of::<crate::f8e5m2>(),
    TypeId::of::<aliases::f8e5m2>()
  );
  assert_eq!(
    TypeId::of::<crate::f6e2m3>(),
    TypeId::of::<aliases::f6e2m3>()
  );
  assert_eq!(
    TypeId::of::<crate::f6e3m2>(),
    TypeId::of::<aliases::f6e3m2>()
  );
  assert_eq!(
    TypeId::of::<crate::f4e2m1>(),
    TypeId::of::<aliases::f4e2m1>()
  );

  assert_eq!(size_of::<Float<U15, U64, X87, [u8; 10]>>(), 10);
  assert_eq!(align_of::<Float<U15, U64, X87, [u8; 10]>>(), 1);
  assert_eq!(size_of::<Float<U15, U64, X87, [u32; 3]>>(), 12);
}

#[test]
fn format_constants() {
  check_format_constants::<U5, U10, Ieee>(&FormatSpec {
    bits: 16,
    exponent_bits: 5,
    significand_bits: 10,
    exponent_bias: 15,
    mantissa_digits: 11,
    digits: 3,
    min_exp: -13,
    max_exp: 16,
    min_10_exp: -4,
    max_10_exp: 4,
    max_f64: Some(65504.0),
  });
  check_format_constants::<U8, U7, Ieee>(&FormatSpec {
    bits: 16,
    exponent_bits: 8,
    significand_bits: 7,
    exponent_bias: 127,
    mantissa_digits: 8,
    digits: 2,
    min_exp: -125,
    max_exp: 128,
    min_10_exp: -37,
    max_10_exp: 38,
    max_f64: Some((2.0 - 2.0_f64.powi(-7)) * 2.0_f64.powi(127)),
  });
  check_format_constants::<U15, U112, Ieee>(&FormatSpec {
    bits: 128,
    exponent_bits: 15,
    significand_bits: 112,
    exponent_bias: 16383,
    mantissa_digits: 113,
    digits: 33,
    min_exp: -16381,
    max_exp: 16384,
    min_10_exp: -4931,
    max_10_exp: 4932,
    max_f64: None,
  });
  check_format_constants::<U15, U64, X87>(&FormatSpec {
    bits: 80,
    exponent_bits: 15,
    significand_bits: 64,
    exponent_bias: 16383,
    mantissa_digits: 64,
    digits: 18,
    min_exp: -16381,
    max_exp: 16384,
    min_10_exp: -4931,
    max_10_exp: 4932,
    max_f64: None,
  });
  check_format_constants::<U4, U3, NanOnly>(&FormatSpec {
    bits: 8,
    exponent_bits: 4,
    significand_bits: 3,
    exponent_bias: 7,
    mantissa_digits: 4,
    digits: 0,
    min_exp: -5,
    max_exp: 9,
    min_10_exp: -1,
    max_10_exp: 2,
    max_f64: Some(448.0),
  });
  check_format_constants::<U5, U2, Ieee>(&FormatSpec {
    bits: 8,
    exponent_bits: 5,
    significand_bits: 2,
    exponent_bias: 15,
    mantissa_digits: 3,
    digits: 0,
    min_exp: -13,
    max_exp: 16,
    min_10_exp: -4,
    max_10_exp: 4,
    max_f64: Some(57344.0),
  });
  check_format_constants::<U2, U3, FiniteOnly>(&FormatSpec {
    bits: 6,
    exponent_bits: 2,
    significand_bits: 3,
    exponent_bias: 1,
    mantissa_digits: 4,
    digits: 0,
    min_exp: 1,
    max_exp: 3,
    min_10_exp: 0,
    max_10_exp: 0,
    max_f64: Some(7.5),
  });
  check_format_constants::<U3, U2, FiniteOnly>(&FormatSpec {
    bits: 6,
    exponent_bits: 3,
    significand_bits: 2,
    exponent_bias: 3,
    mantissa_digits: 3,
    digits: 0,
    min_exp: -1,
    max_exp: 5,
    min_10_exp: 0,
    max_10_exp: 1,
    max_f64: Some(28.0),
  });
  check_format_constants::<U2, U1, FiniteOnly>(&FormatSpec {
    bits: 4,
    exponent_bits: 2,
    significand_bits: 1,
    exponent_bias: 1,
    mantissa_digits: 2,
    digits: 0,
    min_exp: 1,
    max_exp: 3,
    min_10_exp: 0,
    max_10_exp: 0,
    max_f64: Some(6.0),
  });
}

#[test]
fn value_constants_model_checks() {
  check_model_patterns(F16, &F16_VALUES);
  check_model_patterns(BF16, &BF16_VALUES);
  check_model_patterns(F128, &F128_VALUES);
  check_model_patterns(F80, &F80_VALUES);
  check_model_patterns(F8E4M3, &F8E4M3_VALUES);
  check_model_patterns(F8E5M2, &F8E5M2_VALUES);
  check_model_patterns(F6E2M3, &F6E2M3_VALUES);
  check_model_patterns(F6E3M2, &F6E3M2_VALUES);
  check_model_patterns(F4E2M1, &F4E2M1_VALUES);
}

#[test]
fn value_constants_f16() {
  check_storage_values!(ieee, s_u16, U5, U10, Ieee, u16, F16_VALUES);
  check_storage_values!(ieee, s_u32, U5, U10, Ieee, u32, F16_VALUES);
  check_storage_values!(ieee, s_u128, U5, U10, Ieee, u128, F16_VALUES);
  check_storage_values!(ieee, s_u8_2, U5, U10, Ieee, [u8; 2], F16_VALUES);
  check_storage_values!(ieee, s_u8_3, U5, U10, Ieee, [u8; 3], F16_VALUES);
  check_storage_values!(ieee, s_u16_1, U5, U10, Ieee, [u16; 1], F16_VALUES);
  check_storage_values!(ieee, s_u64_1, U5, U10, Ieee, [u64; 1], F16_VALUES);
  check_storage_values!(ieee, s_u128_1, U5, U10, Ieee, [u128; 1], F16_VALUES);
  s_u16();
  s_u32();
  s_u128();
  s_u8_2();
  s_u8_3();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_bf16() {
  check_storage_values!(ieee, s_u16, U8, U7, Ieee, u16, BF16_VALUES);
  check_storage_values!(ieee, s_u32, U8, U7, Ieee, u32, BF16_VALUES);
  check_storage_values!(ieee, s_u8_2, U8, U7, Ieee, [u8; 2], BF16_VALUES);
  check_storage_values!(ieee, s_u8_3, U8, U7, Ieee, [u8; 3], BF16_VALUES);
  check_storage_values!(ieee, s_u16_1, U8, U7, Ieee, [u16; 1], BF16_VALUES);
  check_storage_values!(ieee, s_u64_1, U8, U7, Ieee, [u64; 1], BF16_VALUES);
  check_storage_values!(ieee, s_u128_1, U8, U7, Ieee, [u128; 1], BF16_VALUES);
  s_u16();
  s_u32();
  s_u8_2();
  s_u8_3();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f8e4m3() {
  check_storage_values!(nan_only, s_u8, U4, U3, NanOnly, u8, F8E4M3_VALUES);
  check_storage_values!(nan_only, s_u32, U4, U3, NanOnly, u32, F8E4M3_VALUES);
  check_storage_values!(nan_only, s_u8_1, U4, U3, NanOnly, [u8; 1], F8E4M3_VALUES);
  check_storage_values!(nan_only, s_u8_2, U4, U3, NanOnly, [u8; 2], F8E4M3_VALUES);
  check_storage_values!(nan_only, s_u16_1, U4, U3, NanOnly, [u16; 1], F8E4M3_VALUES);
  check_storage_values!(nan_only, s_u64_1, U4, U3, NanOnly, [u64; 1], F8E4M3_VALUES);
  check_storage_values!(
    nan_only,
    s_u128_1,
    U4,
    U3,
    NanOnly,
    [u128; 1],
    F8E4M3_VALUES
  );
  s_u8();
  s_u32();
  s_u8_1();
  s_u8_2();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f8e5m2() {
  check_storage_values!(ieee, s_u8, U5, U2, Ieee, u8, F8E5M2_VALUES);
  check_storage_values!(ieee, s_u32, U5, U2, Ieee, u32, F8E5M2_VALUES);
  check_storage_values!(ieee, s_u8_1, U5, U2, Ieee, [u8; 1], F8E5M2_VALUES);
  check_storage_values!(ieee, s_u8_2, U5, U2, Ieee, [u8; 2], F8E5M2_VALUES);
  check_storage_values!(ieee, s_u16_1, U5, U2, Ieee, [u16; 1], F8E5M2_VALUES);
  check_storage_values!(ieee, s_u64_1, U5, U2, Ieee, [u64; 1], F8E5M2_VALUES);
  check_storage_values!(ieee, s_u128_1, U5, U2, Ieee, [u128; 1], F8E5M2_VALUES);
  s_u8();
  s_u32();
  s_u8_1();
  s_u8_2();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f6e2m3() {
  check_storage_values!(finite_only, s_u8, U2, U3, FiniteOnly, u8, F6E2M3_VALUES);
  check_storage_values!(finite_only, s_u32, U2, U3, FiniteOnly, u32, F6E2M3_VALUES);
  check_storage_values!(
    finite_only,
    s_u8_1,
    U2,
    U3,
    FiniteOnly,
    [u8; 1],
    F6E2M3_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u8_2,
    U2,
    U3,
    FiniteOnly,
    [u8; 2],
    F6E2M3_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u16_1,
    U2,
    U3,
    FiniteOnly,
    [u16; 1],
    F6E2M3_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u64_1,
    U2,
    U3,
    FiniteOnly,
    [u64; 1],
    F6E2M3_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u128_1,
    U2,
    U3,
    FiniteOnly,
    [u128; 1],
    F6E2M3_VALUES
  );
  s_u8();
  s_u32();
  s_u8_1();
  s_u8_2();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f6e3m2() {
  check_storage_values!(finite_only, s_u8, U3, U2, FiniteOnly, u8, F6E3M2_VALUES);
  check_storage_values!(finite_only, s_u32, U3, U2, FiniteOnly, u32, F6E3M2_VALUES);
  check_storage_values!(
    finite_only,
    s_u8_1,
    U3,
    U2,
    FiniteOnly,
    [u8; 1],
    F6E3M2_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u8_2,
    U3,
    U2,
    FiniteOnly,
    [u8; 2],
    F6E3M2_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u16_1,
    U3,
    U2,
    FiniteOnly,
    [u16; 1],
    F6E3M2_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u64_1,
    U3,
    U2,
    FiniteOnly,
    [u64; 1],
    F6E3M2_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u128_1,
    U3,
    U2,
    FiniteOnly,
    [u128; 1],
    F6E3M2_VALUES
  );
  s_u8();
  s_u32();
  s_u8_1();
  s_u8_2();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f4e2m1() {
  check_storage_values!(finite_only, s_u8, U2, U1, FiniteOnly, u8, F4E2M1_VALUES);
  check_storage_values!(finite_only, s_u32, U2, U1, FiniteOnly, u32, F4E2M1_VALUES);
  check_storage_values!(
    finite_only,
    s_u8_1,
    U2,
    U1,
    FiniteOnly,
    [u8; 1],
    F4E2M1_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u8_2,
    U2,
    U1,
    FiniteOnly,
    [u8; 2],
    F4E2M1_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u16_1,
    U2,
    U1,
    FiniteOnly,
    [u16; 1],
    F4E2M1_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u64_1,
    U2,
    U1,
    FiniteOnly,
    [u64; 1],
    F4E2M1_VALUES
  );
  check_storage_values!(
    finite_only,
    s_u128_1,
    U2,
    U1,
    FiniteOnly,
    [u128; 1],
    F4E2M1_VALUES
  );
  s_u8();
  s_u32();
  s_u8_1();
  s_u8_2();
  s_u16_1();
  s_u64_1();
  s_u128_1();
}

#[test]
fn value_constants_f80() {
  check_storage_values!(ieee, s_u128, U15, U64, X87, u128, F80_VALUES);
  check_storage_values!(ieee, s_u8_10, U15, U64, X87, [u8; 10], F80_VALUES);
  check_storage_values!(ieee, s_u16_5, U15, U64, X87, [u16; 5], F80_VALUES);
  check_storage_values!(ieee, s_u32_3, U15, U64, X87, [u32; 3], F80_VALUES);
  check_storage_values!(ieee, s_u64_2, U15, U64, X87, [u64; 2], F80_VALUES);
  check_storage_values!(ieee, s_u128_1, U15, U64, X87, [u128; 1], F80_VALUES);
  check_storage_values!(ieee, s_u64_3, U15, U64, X87, [u64; 3], F80_VALUES);
  s_u128();
  s_u8_10();
  s_u16_5();
  s_u32_3();
  s_u64_2();
  s_u128_1();
  s_u64_3();
}

#[test]
fn value_constants_f128() {
  check_storage_values!(ieee, s_u128, U15, U112, Ieee, u128, F128_VALUES);
  check_storage_values!(ieee, s_u8_16, U15, U112, Ieee, [u8; 16], F128_VALUES);
  check_storage_values!(ieee, s_u16_8, U15, U112, Ieee, [u16; 8], F128_VALUES);
  check_storage_values!(ieee, s_u32_4, U15, U112, Ieee, [u32; 4], F128_VALUES);
  check_storage_values!(ieee, s_u64_2, U15, U112, Ieee, [u64; 2], F128_VALUES);
  check_storage_values!(ieee, s_u128_1, U15, U112, Ieee, [u128; 1], F128_VALUES);
  check_storage_values!(ieee, s_u64_3, U15, U112, Ieee, [u64; 3], F128_VALUES);
  s_u128();
  s_u8_16();
  s_u16_8();
  s_u32_4();
  s_u64_2();
  s_u128_1();
  s_u64_3();
}

#[test]
fn const_evaluation() {
  const MAX_BITS: u16 = aliases::f16::MAX.to_bits();
  const PACKED_ONE: [u8; 10] = Float::<U15, U64, X87, [u8; 10]>::ONE.to_bits();
  const NAN_BITS: u8 = f8e4m3::NAN.to_bits();
  const INF_BITS: u16 = bf16::INFINITY.to_bits();
  const BITS_COUNT: u32 = f80::BITS;

  assert_eq!(MAX_BITS, 0x7bff);
  assert_eq!(PACKED_ONE, [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);
  assert_eq!(NAN_BITS, 0x7f);
  assert_eq!(INF_BITS, 0x7f80);
  assert_eq!(BITS_COUNT, 80);
}
