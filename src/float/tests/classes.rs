//! Tests for IEEE 754 classification of [`Float`](crate::Float) across all nine formats and
//! storages.

use core::num::FpCategory;

use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, Model, StoragePattern,
  small_encodings, wide_patterns,
};
use crate::{
  FiniteOnly, Float, FloatClass, FloatLayout, Ieee, NanOnly, X87,
  aliases::{self, bf16, f8e5m2, f80},
  bigint::tier,
};

struct ClassOps<E, M, C, R> {
  from_bits: fn(R) -> Float<E, M, C, R>,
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
}

/// Expected `(FpCategory, FloatClass, is_canonical, is_nan, is_signaling_nan, is_infinite,
/// is_finite, is_zero, is_normal, is_subnormal)` from the independent model.
fn expected_from_model(
  class: Class,
  neg: bool,
) -> (
  FpCategory,
  FloatClass,
  bool,
  bool,
  bool,
  bool,
  bool,
  bool,
  bool,
  bool,
) {
  match class {
    Class::Zero => (
      FpCategory::Zero,
      if neg {
        FloatClass::NegativeZero
      } else {
        FloatClass::PositiveZero
      },
      true,
      false,
      false,
      false,
      true,
      true,
      false,
      false,
    ),
    Class::Subnormal => (
      FpCategory::Subnormal,
      if neg {
        FloatClass::NegativeSubnormal
      } else {
        FloatClass::PositiveSubnormal
      },
      true,
      false,
      false,
      false,
      true,
      false,
      false,
      true,
    ),
    Class::Normal => (
      FpCategory::Normal,
      if neg {
        FloatClass::NegativeNormal
      } else {
        FloatClass::PositiveNormal
      },
      true,
      false,
      false,
      false,
      true,
      false,
      true,
      false,
    ),
    Class::PseudoDenormal => (
      FpCategory::Normal,
      if neg {
        FloatClass::NegativeNormal
      } else {
        FloatClass::PositiveNormal
      },
      false,
      false,
      false,
      false,
      true,
      false,
      true,
      false,
    ),
    Class::Infinity => (
      FpCategory::Infinite,
      if neg {
        FloatClass::NegativeInfinity
      } else {
        FloatClass::PositiveInfinity
      },
      true,
      false,
      false,
      true,
      false,
      false,
      false,
      false,
    ),
    Class::QuietNan => (
      FpCategory::Nan,
      FloatClass::QuietNan,
      true,
      true,
      false,
      false,
      false,
      false,
      false,
      false,
    ),
    Class::SignalingNan => (
      FpCategory::Nan,
      FloatClass::SignalingNan,
      true,
      true,
      true,
      false,
      false,
      false,
      false,
      false,
    ),
    Class::Unsupported => (
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
      true,
      true,
      false,
      false,
      false,
      false,
      false,
    ),
  }
}

/// Counts of encodings in each `FloatClass` across an exhaustive sweep.
#[derive(Default, Debug, PartialEq, Eq)]
struct ClassCounts {
  snan: usize,
  qnan: usize,
  neg_inf: usize,
  pos_inf: usize,
  neg_norm: usize,
  pos_norm: usize,
  neg_sub: usize,
  pos_sub: usize,
  neg_zero: usize,
  pos_zero: usize,
}

#[inline(never)]
fn check_classification<E, M, C, R>(
  ops: &ClassOps<E, M, C, R>,
  model: Model,
  patterns: &[u128],
) -> ClassCounts
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  let mut counts = ClassCounts::default();
  for &pattern in patterns {
    let f = (ops.from_bits)(R::from_u128(pattern));
    let (m_class, neg) = model.decode(pattern);
    let (exp_cat, exp_fc, exp_canon, exp_nan, exp_snan, exp_inf, exp_fin, exp_z, exp_norm, exp_sub) =
      expected_from_model(m_class, neg);

    assert_eq!((ops.is_nan)(&f), exp_nan, "is_nan for {pattern:#x}");
    assert_eq!(
      (ops.is_signaling_nan)(&f),
      exp_snan,
      "is_signaling_nan for {pattern:#x}"
    );
    assert_eq!(
      (ops.is_infinite)(&f),
      exp_inf,
      "is_infinite for {pattern:#x}"
    );
    assert_eq!((ops.is_finite)(&f), exp_fin, "is_finite for {pattern:#x}");
    assert_eq!((ops.is_zero)(&f), exp_z, "is_zero for {pattern:#x}");
    assert_eq!((ops.is_normal)(&f), exp_norm, "is_normal for {pattern:#x}");
    assert_eq!(
      (ops.is_subnormal)(&f),
      exp_sub,
      "is_subnormal for {pattern:#x}"
    );
    assert_eq!(
      (ops.is_sign_negative)(&f),
      neg,
      "is_sign_negative for {pattern:#x}"
    );
    assert_eq!(
      (ops.is_sign_positive)(&f),
      !neg,
      "is_sign_positive for {pattern:#x}"
    );
    assert_eq!(
      (ops.is_canonical)(&f),
      exp_canon,
      "is_canonical for {pattern:#x}"
    );
    assert_eq!((ops.classify)(&f), exp_cat, "classify for {pattern:#x}");
    let fc = (ops.class)(&f);
    assert_eq!(fc, exp_fc, "class for {pattern:#x}");

    match fc {
      FloatClass::SignalingNan => counts.snan += 1,
      FloatClass::QuietNan => counts.qnan += 1,
      FloatClass::NegativeInfinity => counts.neg_inf += 1,
      FloatClass::PositiveInfinity => counts.pos_inf += 1,
      FloatClass::NegativeNormal => counts.neg_norm += 1,
      FloatClass::PositiveNormal => counts.pos_norm += 1,
      FloatClass::NegativeSubnormal => counts.neg_sub += 1,
      FloatClass::PositiveSubnormal => counts.pos_sub += 1,
      FloatClass::NegativeZero => counts.neg_zero += 1,
      FloatClass::PositiveZero => counts.pos_zero += 1,
    }
  }
  counts
}

macro_rules! check_storage_classes {
  ($fn_name:ident, $e:ty, $m:ty, $c:ty, $r:ty, $model:expr, $patterns:expr) => {{
    #[inline(never)]
    fn $fn_name(patterns: &[u128]) -> ClassCounts {
      type F = Float<$e, $m, $c, $r>;
      let ops = ClassOps::<$e, $m, $c, $r> {
        from_bits: F::from_bits,
        is_nan: F::is_nan,
        is_infinite: F::is_infinite,
        is_finite: F::is_finite,
        is_zero: F::is_zero,
        is_normal: F::is_normal,
        is_subnormal: F::is_subnormal,
        is_sign_positive: F::is_sign_positive,
        is_sign_negative: F::is_sign_negative,
        is_signaling_nan: F::is_signaling_nan,
        is_canonical: F::is_canonical,
        classify: F::classify,
        class: F::class,
      };
      check_classification(&ops, $model, patterns)
    }
    $fn_name($patterns)
  }};
}

#[test]
fn classify_f16() {
  let patterns = small_encodings(16);
  let c1 = check_storage_classes!(s_u16, U5, U10, Ieee, u16, F16, &patterns);
  let c2 = check_storage_classes!(s_arr, U5, U10, Ieee, [u8; 2], F16, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 1022,
        qnan: 1024,
        neg_inf: 1,
        pos_inf: 1,
        neg_norm: 30720,
        pos_norm: 30720,
        neg_sub: 1023,
        pos_sub: 1023,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[test]
fn classify_bf16() {
  let patterns = small_encodings(16);
  let c1 = check_storage_classes!(s_u16, U8, U7, Ieee, u16, BF16, &patterns);
  let c2 = check_storage_classes!(s_arr, U8, U7, Ieee, [u8; 2], BF16, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 126,
        qnan: 128,
        neg_inf: 1,
        pos_inf: 1,
        neg_norm: 32512,
        pos_norm: 32512,
        neg_sub: 127,
        pos_sub: 127,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[test]
fn classify_f8e4m3() {
  let patterns = small_encodings(8);
  let c1 = check_storage_classes!(s_u8, U4, U3, NanOnly, u8, F8E4M3, &patterns);
  let c2 = check_storage_classes!(s_arr, U4, U3, NanOnly, [u8; 1], F8E4M3, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 0,
        qnan: 2,
        neg_inf: 0,
        pos_inf: 0,
        neg_norm: 119,
        pos_norm: 119,
        neg_sub: 7,
        pos_sub: 7,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[test]
fn classify_f8e5m2() {
  let patterns = small_encodings(8);
  let c1 = check_storage_classes!(s_u8, U5, U2, Ieee, u8, F8E5M2, &patterns);
  let c2 = check_storage_classes!(s_arr, U5, U2, Ieee, [u8; 1], F8E5M2, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 2,
        qnan: 4,
        neg_inf: 1,
        pos_inf: 1,
        neg_norm: 120,
        pos_norm: 120,
        neg_sub: 3,
        pos_sub: 3,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }

  // Explicit E5M2 NaN checks.
  for raw in [0x7du8, 0xfd] {
    let f = f8e5m2::from_bits(raw);
    assert!(f.is_nan());
    assert!(f.is_signaling_nan());
    assert_eq!(f.class(), FloatClass::SignalingNan);
    assert!(f.class().is_signaling_nan());
  }
  for raw in [0x7eu8, 0x7f, 0xfe, 0xff] {
    let f = f8e5m2::from_bits(raw);
    assert!(f.is_nan());
    assert!(!f.is_signaling_nan());
    assert_eq!(f.class(), FloatClass::QuietNan);
    assert!(f.class().is_quiet_nan());
  }
}

#[test]
fn classify_f6e2m3() {
  let patterns = small_encodings(6);
  let c1 = check_storage_classes!(s_u8, U2, U3, FiniteOnly, u8, F6E2M3, &patterns);
  let c2 = check_storage_classes!(s_arr, U2, U3, FiniteOnly, [u8; 1], F6E2M3, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 0,
        qnan: 0,
        neg_inf: 0,
        pos_inf: 0,
        neg_norm: 24,
        pos_norm: 24,
        neg_sub: 7,
        pos_sub: 7,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[test]
fn classify_f6e3m2() {
  let patterns = small_encodings(6);
  let c1 = check_storage_classes!(s_u8, U3, U2, FiniteOnly, u8, F6E3M2, &patterns);
  let c2 = check_storage_classes!(s_arr, U3, U2, FiniteOnly, [u8; 1], F6E3M2, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 0,
        qnan: 0,
        neg_inf: 0,
        pos_inf: 0,
        neg_norm: 28,
        pos_norm: 28,
        neg_sub: 3,
        pos_sub: 3,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[test]
fn classify_f4e2m1() {
  let patterns = small_encodings(4);
  let c1 = check_storage_classes!(s_u8, U2, U1, FiniteOnly, u8, F4E2M1, &patterns);
  let c2 = check_storage_classes!(s_arr, U2, U1, FiniteOnly, [u8; 1], F4E2M1, &patterns);
  assert_eq!(c1, c2);
  if !tier().is_miri() {
    assert_eq!(
      c1,
      ClassCounts {
        snan: 0,
        qnan: 0,
        neg_inf: 0,
        pos_inf: 0,
        neg_norm: 6,
        pos_norm: 6,
        neg_sub: 1,
        pos_sub: 1,
        neg_zero: 1,
        pos_zero: 1,
      }
    );
  }
}

#[inline(never)]
fn check_f80_table_in<R: StoragePattern>(ops: &ClassOps<U15, U64, X87, R>)
where
  (U15, U64, X87): FloatLayout<R>,
{
  let cases: [(u128, FpCategory, FloatClass, bool); 20] = [
    (
      0x0000_0000_0000_0000_0000,
      FpCategory::Zero,
      FloatClass::PositiveZero,
      true,
    ),
    (
      0x0000_0000_0000_0000_0001,
      FpCategory::Subnormal,
      FloatClass::PositiveSubnormal,
      true,
    ),
    (
      0x0000_7fff_ffff_ffff_ffff,
      FpCategory::Subnormal,
      FloatClass::PositiveSubnormal,
      true,
    ),
    (
      0x0000_8000_0000_0000_0000,
      FpCategory::Normal,
      FloatClass::PositiveNormal,
      false,
    ),
    (
      0x0000_ffff_ffff_ffff_ffff,
      FpCategory::Normal,
      FloatClass::PositiveNormal,
      false,
    ),
    (
      0x8000_8000_0000_0000_0000,
      FpCategory::Normal,
      FloatClass::NegativeNormal,
      false,
    ),
    (
      0x0001_8000_0000_0000_0000,
      FpCategory::Normal,
      FloatClass::PositiveNormal,
      true,
    ),
    (
      0x3fff_8000_0000_0000_0000,
      FpCategory::Normal,
      FloatClass::PositiveNormal,
      true,
    ),
    (
      0x7ffe_ffff_ffff_ffff_ffff,
      FpCategory::Normal,
      FloatClass::PositiveNormal,
      true,
    ),
    (
      0x0001_0000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0x3fff_0000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0xbfff_0000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0x7ffe_7fff_ffff_ffff_ffff,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0x7fff_0000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0x7fff_4000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0xffff_0000_0000_0000_0001,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      false,
    ),
    (
      0x7fff_8000_0000_0000_0000,
      FpCategory::Infinite,
      FloatClass::PositiveInfinity,
      true,
    ),
    (
      0x7fff_8000_0000_0000_0001,
      FpCategory::Nan,
      FloatClass::SignalingNan,
      true,
    ),
    (
      0x7fff_c000_0000_0000_0000,
      FpCategory::Nan,
      FloatClass::QuietNan,
      true,
    ),
    (
      0x7fff_ffff_ffff_ffff_ffff,
      FpCategory::Nan,
      FloatClass::QuietNan,
      true,
    ),
  ];

  for (bits, cat, fc, canonical) in cases {
    let f = (ops.from_bits)(R::from_u128(bits));
    let neg = ((bits >> 79) & 1) != 0;
    assert_eq!((ops.classify)(&f), cat, "f80 classify {bits:#x}");
    assert_eq!((ops.class)(&f), fc, "f80 class {bits:#x}");
    assert_eq!((ops.is_canonical)(&f), canonical, "f80 canonical {bits:#x}");
    assert_eq!((ops.is_nan)(&f), cat == FpCategory::Nan);
    assert_eq!((ops.is_signaling_nan)(&f), fc == FloatClass::SignalingNan);
    assert_eq!((ops.is_infinite)(&f), cat == FpCategory::Infinite);
    assert_eq!(
      (ops.is_finite)(&f),
      matches!(
        cat,
        FpCategory::Zero | FpCategory::Subnormal | FpCategory::Normal
      )
    );
    assert_eq!((ops.is_zero)(&f), cat == FpCategory::Zero);
    assert_eq!((ops.is_normal)(&f), cat == FpCategory::Normal);
    assert_eq!((ops.is_subnormal)(&f), cat == FpCategory::Subnormal);
    assert_eq!((ops.is_sign_negative)(&f), neg);
    assert_eq!((ops.is_sign_positive)(&f), !neg);
  }
}

#[test]
fn classify_f80() {
  #[inline(never)]
  fn table_u128() {
    type F = Float<U15, U64, X87, u128>;
    let ops = ClassOps::<U15, U64, X87, u128> {
      from_bits: F::from_bits,
      is_nan: F::is_nan,
      is_infinite: F::is_infinite,
      is_finite: F::is_finite,
      is_zero: F::is_zero,
      is_normal: F::is_normal,
      is_subnormal: F::is_subnormal,
      is_sign_positive: F::is_sign_positive,
      is_sign_negative: F::is_sign_negative,
      is_signaling_nan: F::is_signaling_nan,
      is_canonical: F::is_canonical,
      classify: F::classify,
      class: F::class,
    };
    check_f80_table_in(&ops);
  }

  #[inline(never)]
  fn table_packed() {
    type F = Float<U15, U64, X87, [u8; 10]>;
    let ops = ClassOps::<U15, U64, X87, [u8; 10]> {
      from_bits: F::from_bits,
      is_nan: F::is_nan,
      is_infinite: F::is_infinite,
      is_finite: F::is_finite,
      is_zero: F::is_zero,
      is_normal: F::is_normal,
      is_subnormal: F::is_subnormal,
      is_sign_positive: F::is_sign_positive,
      is_sign_negative: F::is_sign_negative,
      is_signaling_nan: F::is_signaling_nan,
      is_canonical: F::is_canonical,
      classify: F::classify,
      class: F::class,
    };
    check_f80_table_in(&ops);
  }

  table_u128();
  table_packed();

  let patterns = wide_patterns(80);
  let c1 = check_storage_classes!(s_u128, U15, U64, X87, u128, F80, &patterns);
  let c2 = check_storage_classes!(s_arr, U15, U64, X87, [u8; 10], F80, &patterns);
  assert_eq!(c1, c2);
}

#[test]
fn classify_f128() {
  let patterns = wide_patterns(128);
  let c1 = check_storage_classes!(s_u128, U15, U112, Ieee, u128, F128, &patterns);
  let c2 = check_storage_classes!(s_arr, U15, U112, Ieee, [u8; 16], F128, &patterns);
  assert_eq!(c1, c2);
}

#[test]
fn classify_const_eval() {
  const CAT_F16: FpCategory = aliases::f16::MAX.classify();
  const CLS_BF16: FloatClass = bf16::NEG_ZERO.class();
  const PSEUDO_CANON: bool = f80::from_bits(0x0000_8000_0000_0000_0000).is_canonical();
  const PSEUDO_CAT: FpCategory = f80::from_bits(0x0000_8000_0000_0000_0000).classify();
  const UNNORMAL_SNAN: bool = f80::from_bits(0x3fff_0000_0000_0000_0000).is_signaling_nan();

  assert_eq!(CAT_F16, FpCategory::Normal);
  assert_eq!(CLS_BF16, FloatClass::NegativeZero);
  const { assert!(!PSEUDO_CANON) };
  assert_eq!(PSEUDO_CAT, FpCategory::Normal);
  const { assert!(UNNORMAL_SNAN) };
}

#[test]
fn each_float_class_answers_its_own_predicate_alone() {
  type Case = (FloatClass, fn(&FloatClass) -> bool);
  let cases: [Case; 10] = [
    (FloatClass::SignalingNan, FloatClass::is_signaling_nan),
    (FloatClass::QuietNan, FloatClass::is_quiet_nan),
    (
      FloatClass::NegativeInfinity,
      FloatClass::is_negative_infinity,
    ),
    (FloatClass::NegativeNormal, FloatClass::is_negative_normal),
    (
      FloatClass::NegativeSubnormal,
      FloatClass::is_negative_subnormal,
    ),
    (FloatClass::NegativeZero, FloatClass::is_negative_zero),
    (FloatClass::PositiveZero, FloatClass::is_positive_zero),
    (
      FloatClass::PositiveSubnormal,
      FloatClass::is_positive_subnormal,
    ),
    (FloatClass::PositiveNormal, FloatClass::is_positive_normal),
    (
      FloatClass::PositiveInfinity,
      FloatClass::is_positive_infinity,
    ),
  ];
  for (i, (value, _)) in cases.iter().enumerate() {
    for (j, (_, predicate)) in cases.iter().enumerate() {
      assert_eq!(predicate(value), i == j, "{value:?}, predicate {j}");
    }
  }
}
