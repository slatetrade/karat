//! Tests for lossless [`Float::widen`](crate::Float::widen),
//! [`FloatWidenFrom`](crate::FloatWidenFrom), bit preservation between storages of one format, and
//! exact `From` conversions with native floats, native integers and `bool`.

use num_bigint::BigInt;
use std::{vec, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F80_SPECIAL_PATTERNS, F128,
  Model, StoragePattern, exact, formats, small_encodings, wide_patterns,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatLayout, FloatWidenFrom, Ieee, NanOnly, RoundingMode, X87,
  aliases::{self, bf16, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, tier},
};

const ALL_MODELS: [Model; 11] = [
  F16, BF16, F128, F80, F8E4M3, F8E5M2, F6E2M3, F6E3M2, F4E2M1, F32, F64,
];

/// Independently decides from the models whether `dst` holds every value of `src`: an infinity and
/// a NaN if `src` has them, at least `src`'s precision, a step at least as fine, and a `MAX` at
/// least as large.
fn model_holds(src: Model, dst: Model) -> bool {
  if src.infinity_bits().is_some() && dst.infinity_bits().is_none() {
    return false;
  }
  if src.nan_bits().is_some() && dst.nan_bits().is_none() {
    return false;
  }
  if src.precision() > dst.precision() {
    return false;
  }
  if dst.quantum() > src.quantum() {
    return false;
  }
  let (src_sig, src_exp) = src.finite(src.max_bits());
  let (dst_sig, dst_exp) = dst.finite(dst.max_bits());
  let base_exp = src_exp.min(dst_exp);
  let src_max = BigInt::from(src_sig) << ((src_exp - base_exp) as usize);
  let dst_max = BigInt::from(dst_sig) << ((dst_exp - base_exp) as usize);
  src_max <= dst_max
}

fn patterns_for_widen_source(src: Model, seed: u64) -> Vec<u128> {
  let bits = src.bits();
  if bits <= 8 {
    small_encodings(bits)
  } else if bits == 16 {
    match tier() {
      Tier::Miri => small_encodings(16),
      Tier::Debug => (0..(1u128 << 16)).step_by(61).collect(),
      Tier::Full => (0..(1u128 << 16)).collect(),
    }
  } else if bits == 32 {
    let mut out = vec![
      0x0000_0000,
      0x8000_0000,
      0x0000_0001,
      0x007f_ffff,
      0x0080_0000,
      0x3f80_0000,
      0xbf80_0000,
      0x7f7f_ffff,
      0xff7f_ffff,
      0x7f80_0000,
      0xff80_0000,
      0x7fc0_0000,
      0xffc0_1234,
      0x7f80_0001,
      0xffa0_0005,
    ];
    let count = match tier() {
      Tier::Miri => 8,
      Tier::Debug => 1024,
      Tier::Full => 1 << 16,
    };
    let mut words = Words::new(seed);
    for _ in 0..count {
      out.push(u128::from(words.next() as u32));
    }
    out
  } else if bits == 64 {
    let mut out = vec![
      0x0000_0000_0000_0000,
      0x8000_0000_0000_0000,
      0x0000_0000_0000_0001,
      0x000f_ffff_ffff_ffff,
      0x0010_0000_0000_0000,
      0x3ff0_0000_0000_0000,
      0xbff0_0000_0000_0000,
      0x7fef_ffff_ffff_ffff,
      0xffef_ffff_ffff_ffff,
      0x7ff0_0000_0000_0000,
      0xfff0_0000_0000_0000,
      0x7ff8_0000_0000_0000,
      0xfff8_0000_1234_5678,
      0x7ff0_0000_0000_0001,
      0xfff4_0000_0000_0005,
    ];
    let count = match tier() {
      Tier::Miri => 8,
      Tier::Debug => 1024,
      Tier::Full => 1 << 16,
    };
    let mut words = Words::new(seed);
    for _ in 0..count {
      out.push(u128::from(words.next()));
    }
    out
  } else {
    debug_assert_eq!(bits, 80);
    let mask = u128::MAX >> (128 - 80);
    let mut out = F80_SPECIAL_PATTERNS.to_vec();
    let count = match tier() {
      Tier::Miri => 8,
      Tier::Debug => 1024,
      Tier::Full => 1 << 16,
    };
    let mut words = Words::new(seed);
    for _ in 0..count {
      let raw = (u128::from(words.next()) << 64 | u128::from(words.next())) & mask;
      out.push(raw);
    }
    out
  }
}

#[inline(never)]
fn check_widen_trait_pair<S, T>(src: Model, dst: Model, patterns: &[u128])
where
  S: BinaryFloat,
  S::Repr: StoragePattern,
  T: FloatWidenFrom<S>,
  T::Repr: StoragePattern,
{
  assert!(
    model_holds(src, dst),
    "pair {src:?} -> {dst:?} must satisfy model_holds"
  );
  for &bits in patterns {
    let x = <S as BinaryFloat>::from_bits(S::Repr::from_u128(bits));
    let exp = exact::convert_pattern(src, dst, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("widen pair must convert every source pattern exactly");
    let got = <T as BinaryFloat>::to_bits(&<T as FloatWidenFrom<S>>::widen_from(x)).to_u128();
    assert_eq!(got, exp, "widen_from {src:?} -> {dst:?} bits={bits:#x}");
  }
}

#[inline(never)]
fn check_widen_float_pair<E, M, C, R, T>(src: Model, dst: Model, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  T: FloatWidenFrom<Float<E, M, C, R>>,
  T::Repr: StoragePattern,
{
  check_widen_trait_pair::<Float<E, M, C, R>, T>(src, dst, patterns);
  for &bits in patterns {
    let x = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let exp = exact::convert_pattern(src, dst, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("widen pair must convert every source pattern exactly");
    let got = <T as BinaryFloat>::to_bits(&x.widen::<T>()).to_u128();
    assert_eq!(got, exp, "widen {src:?} -> {dst:?} bits={bits:#x}");
  }
}

#[test]
fn widen_relation_and_all_51_pairs() {
  let mut model_count = 0usize;
  for (i, &src) in ALL_MODELS.iter().enumerate() {
    assert!(model_holds(src, src), "every format holds itself: {src:?}");
    for (j, &dst) in ALL_MODELS.iter().enumerate() {
      if i != j && model_holds(src, dst) {
        model_count += 1;
      }
    }
  }
  assert_eq!(model_count, 51);

  let mut table_count = 0usize;

  macro_rules! check_table {
    (
      float: $(
        ($e:ty, $m:ty, $c:ty, $r:ty, $arr:ty, $src_m:expr, $seed:expr) => [
          $(($dst_ty:ty, $dst_m:expr)),+ $(,)?
        ];
      )+
      native: $(
        ($src_ty:ty, $nsrc_m:expr, $nseed:expr) => [
          $(($ndst_ty:ty, $ndst_m:expr)),+ $(,)?
        ];
      )+
    ) => {
      $(
        let pats = patterns_for_widen_source($src_m, $seed);
        let sample_len = pats.len().min(64);
        $(
          table_count += 1;
          check_widen_float_pair::<$e, $m, $c, $r, $dst_ty>($src_m, $dst_m, &pats);
          check_widen_float_pair::<$e, $m, $c, $arr, $dst_ty>($src_m, $dst_m, &pats[..sample_len]);
        )+
      )+
      $(
        let pats = patterns_for_widen_source($nsrc_m, $nseed);
        $(
          table_count += 1;
          check_widen_trait_pair::<$src_ty, $ndst_ty>($nsrc_m, $ndst_m, &pats);
        )+
      )+
    };
  }

  type F80Arr = Float<U15, U64, X87, [u8; 10]>;
  type F128Arr = Float<U15, U112, Ieee, [u64; 2]>;

  check_table! {
    float:
      (U5, U10, Ieee, u16, [u8; 2], F16, 0x5101) => [
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U8, U7, Ieee, u16, [u8; 2], BF16, 0x5102) => [
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U4, U3, NanOnly, u8, [u8; 1], F8E4M3, 0x5103) => [
        (aliases::f16, F16),
        (bf16, BF16),
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U5, U2, Ieee, u8, [u8; 1], F8E5M2, 0x5104) => [
        (aliases::f16, F16),
        (bf16, BF16),
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U2, U3, FiniteOnly, u8, [u8; 1], F6E2M3, 0x5105) => [
        (aliases::f16, F16),
        (bf16, BF16),
        (f8e4m3, F8E4M3),
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U3, U2, FiniteOnly, u8, [u8; 1], F6E3M2, 0x5106) => [
        (aliases::f16, F16),
        (bf16, BF16),
        (f8e4m3, F8E4M3),
        (f8e5m2, F8E5M2),
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U2, U1, FiniteOnly, u8, [u8; 1], F4E2M1, 0x5107) => [
        (aliases::f16, F16),
        (bf16, BF16),
        (f8e4m3, F8E4M3),
        (f8e5m2, F8E5M2),
        (f6e2m3, F6E2M3),
        (f6e3m2, F6E3M2),
        (f32, F32),
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (U15, U64, X87, u128, [u8; 10], F80, 0x5108) => [
        (aliases::f128, F128),
      ];
    native:
      (f32, F32, 0x5109) => [
        (f64, F64),
        (f80, F80),
        (aliases::f128, F128),
      ];
      (f64, F64, 0x510a) => [
        (f80, F80),
        (aliases::f128, F128),
      ];
  }

  assert_eq!(table_count, 51);

  // Also check widening into array-stored `Float` targets from native floats and `Float` sources.
  check_widen_trait_pair::<f32, F80Arr>(F32, F80, &patterns_for_widen_source(F32, 0x5111)[..23]);
  check_widen_trait_pair::<f64, F128Arr>(F64, F128, &patterns_for_widen_source(F64, 0x5112)[..23]);
  check_widen_float_pair::<U4, U3, NanOnly, u8, F80Arr>(F8E4M3, F80, &small_encodings(8));
  check_widen_float_pair::<U15, U64, X87, [u8; 10], F128Arr>(F80, F128, &F80_SPECIAL_PATTERNS);
}

#[inline(never)]
fn check_same_format_storage_roundtrip<E, M, C, R, Q>(patterns: &[u128])
where
  (E, M, C): FloatLayout<R> + FloatLayout<Q>,
  R: StoragePattern,
  Q: StoragePattern,
{
  for &bits in patterns {
    let orig = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let widened: Float<E, M, C, Q> = orig.widen();
    assert_eq!(widened.to_bits().to_u128(), bits);
    let via_trait = <Float<E, M, C, Q> as FloatWidenFrom<Float<E, M, C, R>>>::widen_from(orig);
    assert_eq!(via_trait.to_bits().to_u128(), bits);
    let back: Float<E, M, C, R> = widened.widen();
    assert_eq!(back.to_bits().to_u128(), bits);
  }
}

fn same_format_16bit_patterns() -> Vec<u128> {
  match tier() {
    Tier::Miri => small_encodings(16),
    Tier::Debug => (0..(1u128 << 16)).step_by(7).collect(),
    Tier::Full => (0..(1u128 << 16)).collect(),
  }
}

#[test]
fn widen_same_format_preserves_every_bit() {
  macro_rules! check_storages {
    ($fn_prefix:ident, $e:ty, $m:ty, $c:ty, $def:ty, [$($fn_name:ident: $alt:ty),+ $(,)?], $pats:expr) => {{
      #[inline(never)]
      fn $fn_prefix(p: &[u128]) {
        check_same_format_storage_roundtrip::<$e, $m, $c, $def, $def>(p);
      }
      $fn_prefix($pats);
      $(
        #[inline(never)]
        fn $fn_name(p: &[u128]) {
          check_same_format_storage_roundtrip::<$e, $m, $c, $def, $alt>(p);
        }
        $fn_name($pats);
      )+
    }};
  }

  let p16 = same_format_16bit_patterns();
  check_storages!(
    self_f16,
    U5,
    U10,
    Ieee,
    u16,
    [
      f16_u32: u32,
      f16_u128: u128,
      f16_u8_2: [u8; 2],
      f16_u8_3: [u8; 3],
      f16_u16_1: [u16; 1],
      f16_u64_1: [u64; 1],
      f16_u128_1: [u128; 1],
    ],
    &p16
  );
  check_storages!(
    self_bf16,
    U8,
    U7,
    Ieee,
    u16,
    [
      bf16_u32: u32,
      bf16_u8_2: [u8; 2],
      bf16_u8_3: [u8; 3],
      bf16_u16_1: [u16; 1],
      bf16_u64_1: [u64; 1],
      bf16_u128_1: [u128; 1],
    ],
    &p16
  );

  let p8 = small_encodings(8);
  check_storages!(
    self_e4m3,
    U4,
    U3,
    NanOnly,
    u8,
    [
      e4m3_u32: u32,
      e4m3_u8_1: [u8; 1],
      e4m3_u8_2: [u8; 2],
      e4m3_u16_1: [u16; 1],
      e4m3_u64_1: [u64; 1],
      e4m3_u128_1: [u128; 1],
    ],
    &p8
  );
  check_storages!(
    self_e5m2,
    U5,
    U2,
    Ieee,
    u8,
    [
      e5m2_u32: u32,
      e5m2_u8_1: [u8; 1],
      e5m2_u8_2: [u8; 2],
      e5m2_u16_1: [u16; 1],
      e5m2_u64_1: [u64; 1],
      e5m2_u128_1: [u128; 1],
    ],
    &p8
  );

  let p6 = small_encodings(6);
  check_storages!(
    self_e2m3,
    U2,
    U3,
    FiniteOnly,
    u8,
    [
      e2m3_u32: u32,
      e2m3_u8_1: [u8; 1],
      e2m3_u8_2: [u8; 2],
      e2m3_u16_1: [u16; 1],
      e2m3_u64_1: [u64; 1],
      e2m3_u128_1: [u128; 1],
    ],
    &p6
  );
  check_storages!(
    self_e3m2,
    U3,
    U2,
    FiniteOnly,
    u8,
    [
      e3m2_u32: u32,
      e3m2_u8_1: [u8; 1],
      e3m2_u8_2: [u8; 2],
      e3m2_u16_1: [u16; 1],
      e3m2_u64_1: [u64; 1],
      e3m2_u128_1: [u128; 1],
    ],
    &p6
  );

  let p4 = small_encodings(4);
  check_storages!(
    self_e2m1,
    U2,
    U1,
    FiniteOnly,
    u8,
    [
      e2m1_u32: u32,
      e2m1_u8_1: [u8; 1],
      e2m1_u8_2: [u8; 2],
      e2m1_u16_1: [u16; 1],
      e2m1_u64_1: [u64; 1],
      e2m1_u128_1: [u128; 1],
    ],
    &p4
  );

  let p80 = wide_patterns(80);
  check_storages!(
    self_f80,
    U15,
    U64,
    X87,
    u128,
    [
      f80_u8_10: [u8; 10],
      f80_u16_5: [u16; 5],
      f80_u32_3: [u32; 3],
      f80_u64_2: [u64; 2],
      f80_u128_1: [u128; 1],
      f80_u64_3: [u64; 3],
    ],
    &p80
  );

  let mut p128 = wide_patterns(128);
  // Explicit signaling NaNs for f128 alongside wide_patterns(128).
  p128.extend_from_slice(&[
    (0x7fff_u128 << 112) | 1,
    (0xffff_u128 << 112) | (1u128 << 110) | 0x55,
  ]);
  check_storages!(
    self_f128,
    U15,
    U112,
    Ieee,
    u128,
    [
      f128_u8_16: [u8; 16],
      f128_u16_8: [u16; 8],
      f128_u32_4: [u32; 4],
      f128_u64_2: [u64; 2],
      f128_u128_1: [u128; 1],
      f128_u64_3: [u64; 3],
    ],
    &p128
  );

  // Native f32 and f64 signaling NaNs stay as they are under identity `FloatWidenFrom`.
  for snan in [0x7f80_0001_u32, 0xffa0_0000_u32] {
    let got = <f32 as FloatWidenFrom<f32>>::widen_from(f32::from_bits(snan)).to_bits();
    assert_eq!(got, snan);
  }
  let snan64 = 0x7ff0_0000_0000_0001_u64;
  let got64 = <f64 as FloatWidenFrom<f64>>::widen_from(f64::from_bits(snan64)).to_bits();
  assert_eq!(got64, snan64);
}

#[inline(never)]
fn check_small_into_native_from<E, M, C, R>(src: Model, patterns: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  f32: From<Float<E, M, C, R>>,
  f64: From<Float<E, M, C, R>>,
{
  for &bits in patterns {
    let x = Float::<E, M, C, R>::from_bits(R::from_u128(bits));
    let exp32 = exact::convert_pattern(src, F32, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("f32 holds every small format value");
    let exp64 = exact::convert_pattern(src, F64, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("f64 holds every small format value");
    assert_eq!(u128::from(f32::from(x).to_bits()), exp32);
    assert_eq!(u128::from(f64::from(x).to_bits()), exp64);
  }
}

#[test]
fn from_small_formats_into_f32_and_f64() {
  let p16 = same_format_16bit_patterns();
  let p8 = small_encodings(8);
  let p6 = small_encodings(6);
  let p4 = small_encodings(4);

  check_small_into_native_from::<U5, U10, Ieee, u16>(F16, &p16);
  check_small_into_native_from::<U5, U10, Ieee, [u8; 2]>(F16, &p16);

  check_small_into_native_from::<U8, U7, Ieee, u16>(BF16, &p16);
  check_small_into_native_from::<U8, U7, Ieee, [u8; 2]>(BF16, &p16);

  check_small_into_native_from::<U4, U3, NanOnly, u8>(F8E4M3, &p8);
  check_small_into_native_from::<U4, U3, NanOnly, [u8; 1]>(F8E4M3, &p8);

  check_small_into_native_from::<U5, U2, Ieee, u8>(F8E5M2, &p8);
  check_small_into_native_from::<U5, U2, Ieee, [u8; 1]>(F8E5M2, &p8);

  check_small_into_native_from::<U2, U3, FiniteOnly, u8>(F6E2M3, &p6);
  check_small_into_native_from::<U2, U3, FiniteOnly, [u8; 1]>(F6E2M3, &p6);

  check_small_into_native_from::<U3, U2, FiniteOnly, u8>(F6E3M2, &p6);
  check_small_into_native_from::<U3, U2, FiniteOnly, [u8; 1]>(F6E3M2, &p6);

  check_small_into_native_from::<U2, U1, FiniteOnly, u8>(F4E2M1, &p4);
  check_small_into_native_from::<U2, U1, FiniteOnly, [u8; 1]>(F4E2M1, &p4);
}

#[inline(never)]
fn check_native_into_wide_from<E, M, C, R>(dst: Model, p32: &[u128], p64: &[u128])
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  Float<E, M, C, R>: From<f32> + From<f64>,
{
  for &bits in p32 {
    let x = f32::from_bits(bits as u32);
    let exp = exact::convert_pattern(F32, dst, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("f80 and f128 hold every f32 value");
    let got = Float::<E, M, C, R>::from(x).to_bits().to_u128();
    assert_eq!(got, exp);
  }
  for &bits in p64 {
    let x = f64::from_bits(bits as u64);
    let exp = exact::convert_pattern(F64, dst, bits, RoundingMode::HalfEven)
      .exact_bits
      .expect("f80 and f128 hold every f64 value");
    let got = Float::<E, M, C, R>::from(x).to_bits().to_u128();
    assert_eq!(got, exp);
  }
}

#[test]
fn from_f32_and_f64_into_f80_and_f128() {
  let p32 = patterns_for_widen_source(F32, 0x7101);
  let p64 = patterns_for_widen_source(F64, 0x7102);

  check_native_into_wide_from::<U15, U64, X87, u128>(F80, &p32, &p64);
  check_native_into_wide_from::<U15, U64, X87, [u8; 10]>(F80, &p32, &p64);

  check_native_into_wide_from::<U15, U112, Ieee, u128>(F128, &p32, &p64);
  check_native_into_wide_from::<U15, U112, Ieee, [u64; 2]>(F128, &p32, &p64);
}

#[inline(never)]
fn check_from_int_slice<E, M, C, R, N>(dst: Model, values: &[N], parts: fn(N) -> (bool, u128))
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
  N: Copy,
  Float<E, M, C, R>: From<N>,
{
  for &n in values {
    let (neg, mag) = parts(n);
    let exp = if mag == 0 {
      0
    } else {
      exact::encode(dst, neg, &BigInt::from(mag), 0)
    };
    let got = Float::<E, M, C, R>::from(n).to_bits().to_u128();
    assert_eq!(got, exp);
  }
}

#[test]
fn from_exact_native_integers() {
  let u8s: Vec<u8> = if tier().is_miri() {
    vec![0, 1, 2, 127, 128, 254, 255]
  } else {
    (0..=u8::MAX).collect()
  };
  let i8s: Vec<i8> = if tier().is_miri() {
    vec![i8::MIN, -2, -1, 0, 1, 2, i8::MAX]
  } else {
    (i8::MIN..=i8::MAX).collect()
  };

  let u8_parts = |v: u8| (false, u128::from(v));
  let i8_parts = |v: i8| (v < 0, u128::from(v.unsigned_abs()));

  // u8 and i8 into f16, bf16, f80, f128 (default and one array storage each).
  check_from_int_slice::<U5, U10, Ieee, u16, u8>(F16, &u8s, u8_parts);
  check_from_int_slice::<U5, U10, Ieee, [u8; 2], u8>(F16, &u8s, u8_parts);
  check_from_int_slice::<U5, U10, Ieee, u16, i8>(F16, &i8s, i8_parts);
  check_from_int_slice::<U5, U10, Ieee, [u8; 2], i8>(F16, &i8s, i8_parts);

  check_from_int_slice::<U8, U7, Ieee, u16, u8>(BF16, &u8s, u8_parts);
  check_from_int_slice::<U8, U7, Ieee, [u8; 2], u8>(BF16, &u8s, u8_parts);
  check_from_int_slice::<U8, U7, Ieee, u16, i8>(BF16, &i8s, i8_parts);
  check_from_int_slice::<U8, U7, Ieee, [u8; 2], i8>(BF16, &i8s, i8_parts);

  check_from_int_slice::<U15, U64, X87, u128, u8>(F80, &u8s, u8_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], u8>(F80, &u8s, u8_parts);
  check_from_int_slice::<U15, U64, X87, u128, i8>(F80, &i8s, i8_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], i8>(F80, &i8s, i8_parts);

  check_from_int_slice::<U15, U112, Ieee, u128, u8>(F128, &u8s, u8_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], u8>(F128, &u8s, u8_parts);
  check_from_int_slice::<U15, U112, Ieee, u128, i8>(F128, &i8s, i8_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], i8>(F128, &i8s, i8_parts);

  // u16 and i16 into f80 and f128.
  let u16s: Vec<u16> = match tier() {
    Tier::Miri => vec![0, 1, 255, 256, u16::MAX - 1, u16::MAX],
    Tier::Debug => (0..=u16::MAX).step_by(257).collect(),
    Tier::Full => (0..=u16::MAX).collect(),
  };
  let i16s: Vec<i16> = match tier() {
    Tier::Miri => vec![i16::MIN, -1, 0, 1, i16::MAX],
    Tier::Debug => (i16::MIN..=i16::MAX).step_by(257).collect(),
    Tier::Full => (i16::MIN..=i16::MAX).collect(),
  };
  let u16_parts = |v: u16| (false, u128::from(v));
  let i16_parts = |v: i16| (v < 0, u128::from(v.unsigned_abs()));

  check_from_int_slice::<U15, U64, X87, u128, u16>(F80, &u16s, u16_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], u16>(F80, &u16s, u16_parts);
  check_from_int_slice::<U15, U64, X87, u128, i16>(F80, &i16s, i16_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], i16>(F80, &i16s, i16_parts);

  check_from_int_slice::<U15, U112, Ieee, u128, u16>(F128, &u16s, u16_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], u16>(F128, &u16s, u16_parts);
  check_from_int_slice::<U15, U112, Ieee, u128, i16>(F128, &i16s, i16_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], i16>(F128, &i16s, i16_parts);

  // u32, i32, u64, i64 into f80 and f128: MIN, -1, 0, 1, MAX and 1024 random values (Miri: 8).
  let rand_n = if tier().is_miri() { 8 } else { 1024 };

  let mut u32s = vec![0u32, 1, u32::MAX];
  let mut w32 = Words::new(0x7201);
  for _ in 0..rand_n {
    let bits = (w32.next() % 32) + 1;
    let mask = u32::MAX >> (32 - bits);
    u32s.push((w32.next() as u32) & mask);
  }
  let mut i32s = vec![i32::MIN, -1, 0, 1, i32::MAX];
  for _ in 0..rand_n {
    i32s.push(w32.next() as i32);
  }

  let mut u64s = vec![0u64, 1, u64::MAX];
  let mut w64 = Words::new(0x7202);
  for _ in 0..rand_n {
    let bits = (w64.next() % 64) + 1;
    let mask = u64::MAX >> (64 - bits);
    u64s.push(w64.next() & mask);
  }
  let mut i64s = vec![i64::MIN, -1, 0, 1, i64::MAX];
  for _ in 0..rand_n {
    i64s.push(w64.next() as i64);
  }

  let u32_parts = |v: u32| (false, u128::from(v));
  let i32_parts = |v: i32| (v < 0, u128::from(v.unsigned_abs()));
  let u64_parts = |v: u64| (false, u128::from(v));
  let i64_parts = |v: i64| (v < 0, u128::from(v.unsigned_abs()));

  check_from_int_slice::<U15, U64, X87, u128, u32>(F80, &u32s, u32_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], u32>(F80, &u32s, u32_parts);
  check_from_int_slice::<U15, U64, X87, u128, i32>(F80, &i32s, i32_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], i32>(F80, &i32s, i32_parts);
  check_from_int_slice::<U15, U64, X87, u128, u64>(F80, &u64s, u64_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], u64>(F80, &u64s, u64_parts);
  check_from_int_slice::<U15, U64, X87, u128, i64>(F80, &i64s, i64_parts);
  check_from_int_slice::<U15, U64, X87, [u8; 10], i64>(F80, &i64s, i64_parts);

  check_from_int_slice::<U15, U112, Ieee, u128, u32>(F128, &u32s, u32_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], u32>(F128, &u32s, u32_parts);
  check_from_int_slice::<U15, U112, Ieee, u128, i32>(F128, &i32s, i32_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], i32>(F128, &i32s, i32_parts);
  check_from_int_slice::<U15, U112, Ieee, u128, u64>(F128, &u64s, u64_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], u64>(F128, &u64s, u64_parts);
  check_from_int_slice::<U15, U112, Ieee, u128, i64>(F128, &i64s, i64_parts);
  check_from_int_slice::<U15, U112, Ieee, [u64; 2], i64>(F128, &i64s, i64_parts);
}

#[inline(never)]
fn check_from_bool<E, M, C, R>(values: &formats::ValuePatterns)
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  assert_eq!(
    Float::<E, M, C, R>::from(false).to_bits().to_u128(),
    values.zero
  );
  assert_eq!(
    Float::<E, M, C, R>::from(true).to_bits().to_u128(),
    values.one
  );
}

#[test]
fn from_bool_all_nine_formats() {
  check_from_bool::<U5, U10, Ieee, u16>(&formats::F16_VALUES);
  check_from_bool::<U5, U10, Ieee, [u8; 2]>(&formats::F16_VALUES);

  check_from_bool::<U8, U7, Ieee, u16>(&formats::BF16_VALUES);
  check_from_bool::<U8, U7, Ieee, [u8; 2]>(&formats::BF16_VALUES);

  check_from_bool::<U15, U112, Ieee, u128>(&formats::F128_VALUES);
  check_from_bool::<U15, U112, Ieee, [u64; 2]>(&formats::F128_VALUES);

  check_from_bool::<U15, U64, X87, u128>(&formats::F80_VALUES);
  check_from_bool::<U15, U64, X87, [u8; 10]>(&formats::F80_VALUES);

  check_from_bool::<U4, U3, NanOnly, u8>(&formats::F8E4M3_VALUES);
  check_from_bool::<U4, U3, NanOnly, [u8; 1]>(&formats::F8E4M3_VALUES);

  check_from_bool::<U5, U2, Ieee, u8>(&formats::F8E5M2_VALUES);
  check_from_bool::<U5, U2, Ieee, [u8; 1]>(&formats::F8E5M2_VALUES);

  check_from_bool::<U2, U3, FiniteOnly, u8>(&formats::F6E2M3_VALUES);
  check_from_bool::<U2, U3, FiniteOnly, [u8; 1]>(&formats::F6E2M3_VALUES);

  check_from_bool::<U3, U2, FiniteOnly, u8>(&formats::F6E3M2_VALUES);
  check_from_bool::<U3, U2, FiniteOnly, [u8; 1]>(&formats::F6E3M2_VALUES);

  check_from_bool::<U2, U1, FiniteOnly, u8>(&formats::F4E2M1_VALUES);
  check_from_bool::<U2, U1, FiniteOnly, [u8; 1]>(&formats::F4E2M1_VALUES);
}
