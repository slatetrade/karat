//! Tests for the 21 mathematical constants and angle conversions (`to_degrees`, `to_radians`) of
//! [`Float`](crate::Float) and [`FloatNan`]: exact bit patterns across every NaN-capable format
//! in default and array storages, parity with `core::f32::consts`, `core::f64::consts`, and the
//! native angle methods, digit counts, and FNV-1a table integrity.

use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  StoragePattern,
  traits::{F32_SAMPLES, F64_SAMPLES},
};
use crate::{
  Float, FloatNan, Ieee, NanOnly, X87,
  aliases::{self, bf16, f8e4m3, f8e5m2, f80},
  bigint::{Tier, floats::Words, tier},
  float::constants::{self, float_constants},
};

macro_rules! check_format_constants {
  ($fn_name:ident, $ty:ty, [$($name:ident => $bits:expr),+ $(,)?]) => {
    #[inline(never)]
    fn $fn_name() {
      fn check_trait<T: FloatNan>()
      where
        T::Repr: StoragePattern,
      {
        $(
          assert_eq!(
            T::$name.to_bits().to_u128(),
            $bits,
            "FloatNan::{} for {}",
            stringify!($name),
            stringify!($ty)
          );
        )+
      }
      $(
        assert_eq!(
          <$ty>::$name.to_bits().to_u128(),
          $bits,
          "inherent {} for {}",
          stringify!($name),
          stringify!($ty)
        );
      )+
      check_trait::<$ty>();
    }
    $fn_name();
  };
}

macro_rules! check_both_storages {
  ($def_fn:ident, $arr_fn:ident, $def:ty, $arr:ty, [$($name:ident => $bits:expr),+ $(,)?]) => {
    check_format_constants!($def_fn, $def, [$($name => $bits),+]);
    check_format_constants!($arr_fn, $arr, [$($name => $bits),+]);
  };
}

#[test]
fn mathematical_constants_bits() {
  check_both_storages!(
    f16_def,
    f16_arr,
    aliases::f16,
    Float<U5, U10, Ieee, [u8; 2]>,
    [
      PI => 0x4248,
      TAU => 0x4648,
      E => 0x4170,
      GOLDEN_RATIO => 0x3e79,
      EULER_GAMMA => 0x389e,
      SQRT_2 => 0x3da8,
      FRAC_1_SQRT_2 => 0x39a8,
      LN_2 => 0x398c,
      LN_10 => 0x409b,
      LOG2_E => 0x3dc5,
      LOG2_10 => 0x42a5,
      LOG10_E => 0x36f3,
      LOG10_2 => 0x34d1,
      FRAC_PI_2 => 0x3e48,
      FRAC_PI_3 => 0x3c30,
      FRAC_PI_4 => 0x3a48,
      FRAC_PI_6 => 0x3830,
      FRAC_PI_8 => 0x3648,
      FRAC_1_PI => 0x3518,
      FRAC_2_PI => 0x3918,
      FRAC_2_SQRT_PI => 0x3c83,
    ]
  );

  check_both_storages!(
    bf16_def,
    bf16_arr,
    bf16,
    Float<U8, U7, Ieee, [u8; 2]>,
    [
      PI => 0x4049,
      TAU => 0x40c9,
      E => 0x402e,
      GOLDEN_RATIO => 0x3fcf,
      EULER_GAMMA => 0x3f14,
      SQRT_2 => 0x3fb5,
      FRAC_1_SQRT_2 => 0x3f35,
      LN_2 => 0x3f31,
      LN_10 => 0x4013,
      LOG2_E => 0x3fb9,
      LOG2_10 => 0x4055,
      LOG10_E => 0x3ede,
      LOG10_2 => 0x3e9a,
      FRAC_PI_2 => 0x3fc9,
      FRAC_PI_3 => 0x3f86,
      FRAC_PI_4 => 0x3f49,
      FRAC_PI_6 => 0x3f06,
      FRAC_PI_8 => 0x3ec9,
      FRAC_1_PI => 0x3ea3,
      FRAC_2_PI => 0x3f23,
      FRAC_2_SQRT_PI => 0x3f90,
    ]
  );

  check_both_storages!(
    f8e4m3_def,
    f8e4m3_arr,
    f8e4m3,
    Float<U4, U3, NanOnly, [u8; 1]>,
    [
      PI => 0x45,
      TAU => 0x4d,
      E => 0x43,
      GOLDEN_RATIO => 0x3d,
      EULER_GAMMA => 0x31,
      SQRT_2 => 0x3b,
      FRAC_1_SQRT_2 => 0x33,
      LN_2 => 0x33,
      LN_10 => 0x41,
      LOG2_E => 0x3c,
      LOG2_10 => 0x45,
      LOG10_E => 0x2e,
      LOG10_2 => 0x2a,
      FRAC_PI_2 => 0x3d,
      FRAC_PI_3 => 0x38,
      FRAC_PI_4 => 0x35,
      FRAC_PI_6 => 0x30,
      FRAC_PI_8 => 0x2d,
      FRAC_1_PI => 0x2a,
      FRAC_2_PI => 0x32,
      FRAC_2_SQRT_PI => 0x39,
    ]
  );

  check_both_storages!(
    f8e5m2_def,
    f8e5m2_arr,
    f8e5m2,
    Float<U5, U2, Ieee, [u8; 1]>,
    [
      PI => 0x42,
      TAU => 0x46,
      E => 0x41,
      GOLDEN_RATIO => 0x3e,
      EULER_GAMMA => 0x39,
      SQRT_2 => 0x3e,
      FRAC_1_SQRT_2 => 0x3a,
      LN_2 => 0x3a,
      LN_10 => 0x41,
      LOG2_E => 0x3e,
      LOG2_10 => 0x43,
      LOG10_E => 0x37,
      LOG10_2 => 0x35,
      FRAC_PI_2 => 0x3e,
      FRAC_PI_3 => 0x3c,
      FRAC_PI_4 => 0x3a,
      FRAC_PI_6 => 0x38,
      FRAC_PI_8 => 0x36,
      FRAC_1_PI => 0x35,
      FRAC_2_PI => 0x39,
      FRAC_2_SQRT_PI => 0x3d,
    ]
  );

  check_both_storages!(
    f80_def,
    f80_arr,
    f80,
    Float<U15, U64, X87, [u8; 10]>,
    [
      PI => 0x4000_c90f_daa2_2168_c235,
      TAU => 0x4001_c90f_daa2_2168_c235,
      E => 0x4000_adf8_5458_a2bb_4a9b,
      GOLDEN_RATIO => 0x3fff_cf1b_bcdc_bfa5_3e0b,
      EULER_GAMMA => 0x3ffe_93c4_67e3_7db0_c7a5,
      SQRT_2 => 0x3fff_b504_f333_f9de_6484,
      FRAC_1_SQRT_2 => 0x3ffe_b504_f333_f9de_6484,
      LN_2 => 0x3ffe_b172_17f7_d1cf_79ac,
      LN_10 => 0x4000_935d_8ddd_aaa8_ac17,
      LOG2_E => 0x3fff_b8aa_3b29_5c17_f0bc,
      LOG2_10 => 0x4000_d49a_784b_cd1b_8afe,
      LOG10_E => 0x3ffd_de5b_d8a9_3728_7195,
      LOG10_2 => 0x3ffd_9a20_9a84_fbcf_f799,
      FRAC_PI_2 => 0x3fff_c90f_daa2_2168_c235,
      FRAC_PI_3 => 0x3fff_860a_91c1_6b9b_2c23,
      FRAC_PI_4 => 0x3ffe_c90f_daa2_2168_c235,
      FRAC_PI_6 => 0x3ffe_860a_91c1_6b9b_2c23,
      FRAC_PI_8 => 0x3ffd_c90f_daa2_2168_c235,
      FRAC_1_PI => 0x3ffd_a2f9_836e_4e44_152a,
      FRAC_2_PI => 0x3ffe_a2f9_836e_4e44_152a,
      FRAC_2_SQRT_PI => 0x3fff_906e_ba82_14db_688d,
    ]
  );

  check_both_storages!(
    f128_def,
    f128_arr,
    aliases::f128,
    Float<U15, U112, Ieee, [u64; 2]>,
    [
      PI => 0x4000_921f_b544_42d1_8469_898c_c517_01b8,
      TAU => 0x4001_921f_b544_42d1_8469_898c_c517_01b8,
      E => 0x4000_5bf0_a8b1_4576_9535_5fb8_ac40_4e7a,
      GOLDEN_RATIO => 0x3fff_9e37_79b9_7f4a_7c15_f39c_c060_5cee,
      EULER_GAMMA => 0x3ffe_2788_cfc6_fb61_8f49_a37c_7f02_02a6,
      SQRT_2 => 0x3fff_6a09_e667_f3bc_c908_b2fb_1366_ea95,
      FRAC_1_SQRT_2 => 0x3ffe_6a09_e667_f3bc_c908_b2fb_1366_ea95,
      LN_2 => 0x3ffe_62e4_2fef_a39e_f357_93c7_6730_07e6,
      LN_10 => 0x4000_26bb_1bbb_5551_582d_d4ad_ac57_05a6,
      LOG2_E => 0x3fff_7154_7652_b82f_e177_7d0f_fda0_d23a,
      LOG2_10 => 0x4000_a934_f097_9a37_15fc_9257_edfe_9b60,
      LOG10_E => 0x3ffd_bcb7_b152_6e50_e32a_6ab7_555f_5a68,
      LOG10_2 => 0x3ffd_3441_3509_f79f_ef31_1f12_b358_16f9,
      FRAC_PI_2 => 0x3fff_921f_b544_42d1_8469_898c_c517_01b8,
      FRAC_PI_3 => 0x3fff_0c15_2382_d736_5846_5bb3_2e0f_567b,
      FRAC_PI_4 => 0x3ffe_921f_b544_42d1_8469_898c_c517_01b8,
      FRAC_PI_6 => 0x3ffe_0c15_2382_d736_5846_5bb3_2e0f_567b,
      FRAC_PI_8 => 0x3ffd_921f_b544_42d1_8469_898c_c517_01b8,
      FRAC_1_PI => 0x3ffd_45f3_06dc_9c88_2a53_f84e_afa3_ea6a,
      FRAC_2_PI => 0x3ffe_45f3_06dc_9c88_2a53_f84e_afa3_ea6a,
      FRAC_2_SQRT_PI => 0x3fff_20dd_7504_29b6_d11a_e3a9_14fe_d7fe,
    ]
  );
}

#[test]
fn native_constants_match_core() {
  macro_rules! check_core {
    ($($name:ident),+ $(,)?) => {$(
      assert_eq!(
        <f32 as FloatNan>::$name.to_bits(),
        core::f32::consts::$name.to_bits(),
        "f32::{}",
        stringify!($name)
      );
      assert_eq!(
        <f64 as FloatNan>::$name.to_bits(),
        core::f64::consts::$name.to_bits(),
        "f64::{}",
        stringify!($name)
      );
    )+};
  }

  check_core!(
    PI,
    TAU,
    E,
    GOLDEN_RATIO,
    EULER_GAMMA,
    SQRT_2,
    FRAC_1_SQRT_2,
    LN_2,
    LN_10,
    LOG2_E,
    LOG2_10,
    LOG10_E,
    LOG10_2,
    FRAC_PI_2,
    FRAC_PI_3,
    FRAC_PI_4,
    FRAC_PI_6,
    FRAC_PI_8,
    FRAC_1_PI,
    FRAC_2_PI,
    FRAC_2_SQRT_PI,
  );
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
  for &b in bytes {
    hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
  }
  hash
}

#[test]
fn constants_table_digits_and_digest() {
  macro_rules! collect_entries {
    ([] $($(#[$doc:meta])+ $name:ident = $digits:literal;)+) => {
      &[$((stringify!($name), $digits)),+]
    };
  }

  let entries: &[(&str, &str)] = float_constants!(collect_entries![]);
  assert_eq!(entries.len(), 21);

  let mut hash = 0xcbf2_9ce4_8422_2325u64;
  let mut total_bytes = 0usize;
  for &(name, digits) in entries {
    let sig_digits = digits
      .bytes()
      .filter(|&b| b != b'.')
      .skip_while(|&b| b == b'0')
      .count();
    assert_eq!(sig_digits, 60, "significant digits of {name}");
    hash = fnv1a_update(hash, name.as_bytes());
    hash = fnv1a_update(hash, b"=");
    hash = fnv1a_update(hash, digits.as_bytes());
    hash = fnv1a_update(hash, b"\n");
    total_bytes += name.len() + 1 + digits.len() + 1;
  }

  assert_eq!(total_bytes, 1_494);
  assert_eq!(hash, 0x2a62_89a8_15ff_aad1);

  for (name, digits) in [
    ("DEGREES", constants::DEGREES),
    ("RADIANS", constants::RADIANS),
  ] {
    let sig_digits = digits
      .bytes()
      .filter(|&b| b != b'.')
      .skip_while(|&b| b == b'0')
      .count();
    assert_eq!(sig_digits, 60, "significant digits of {name}");
  }
  let mut dr_hash = 0xcbf2_9ce4_8422_2325u64;
  dr_hash = fnv1a_update(dr_hash, constants::DEGREES.as_bytes());
  dr_hash = fnv1a_update(dr_hash, b"\n");
  dr_hash = fnv1a_update(dr_hash, constants::RADIANS.as_bytes());
  dr_hash = fnv1a_update(dr_hash, b"\n");
  assert_eq!(dr_hash, 0xddd0_1d33_c54b_2f0a);
}

macro_rules! check_angle_rows {
  ($fn_name:ident, $ty:ty, $rows:expr) => {{
    #[inline(never)]
    fn $fn_name(rows: &[(u128, u128, u128)]) {
      fn check_trait<T: FloatNan>(rows: &[(u128, u128, u128)])
      where
        T::Repr: StoragePattern,
      {
        for &(input, deg, rad) in rows {
          let x = T::from_bits(T::Repr::from_u128(input));
          assert_eq!(
            x.to_degrees().to_bits().to_u128(),
            deg,
            "FloatNan::to_degrees {} {input:#x}",
            stringify!($ty)
          );
          assert_eq!(
            x.to_radians().to_bits().to_u128(),
            rad,
            "FloatNan::to_radians {} {input:#x}",
            stringify!($ty)
          );
        }
      }
      for &(input, deg, rad) in rows {
        let x = <$ty>::from_bits(StoragePattern::from_u128(input));
        assert_eq!(
          x.to_degrees().to_bits().to_u128(),
          deg,
          "inherent to_degrees {} {input:#x}",
          stringify!($ty)
        );
        assert_eq!(
          x.to_radians().to_bits().to_u128(),
          rad,
          "inherent to_radians {} {input:#x}",
          stringify!($ty)
        );
      }
      check_trait::<$ty>(rows);
    }
    $fn_name($rows);
  }};
}

const CONST_F16_DEG: aliases::f16 = aliases::f16::ONE.to_degrees();
const CONST_F16_RAD: aliases::f16 = aliases::f16::ONE.to_radians();

#[test]
fn degrees_and_radians_rows() {
  assert_eq!(CONST_F16_DEG.to_bits(), 0x5329);
  assert_eq!(CONST_F16_RAD.to_bits(), 0x2478);

  const F16_ANGLES: [(u128, u128, u128); 4] = [
    (0x3c00, 0x5329, 0x2478),
    (0x4248, 0x599f, 0x2b04),
    (0x59a0, 0x7109, 0x4249),
    (0xd5a0, 0xed09, 0xbe49),
  ];
  const BF16_ANGLES: [(u128, u128, u128); 4] = [
    (0x3f80, 0x4265, 0x3c8f),
    (0x4049, 0x4334, 0x3d61),
    (0x4334, 0x4621, 0x4049),
    (0xc2b4, 0xc5a1, 0xbfc9),
  ];
  const F8E4M3_ANGLES: [(u128, u128, u128); 4] = [
    (0x38, 0x66, 0x09),
    (0x45, 0x73, 0x17),
    (0x73, 0x7f, 0x44),
    (0xeb, 0xff, 0xbc),
  ];
  const F8E5M2_ANGLES: [(u128, u128, u128); 4] = [
    (0x3c, 0x53, 0x24),
    (0x42, 0x59, 0x2a),
    (0x5a, 0x71, 0x42),
    (0xd6, 0xed, 0xbe),
  ];
  const F80_ANGLES: [(u128, u128, u128); 4] = [
    (
      0x3fff_8000_0000_0000_0000,
      0x4004_e52e_e0d3_1e0f_bdc3,
      0x3ff9_8efa_3512_94e9_c8ae,
    ),
    (
      0x4000_c90f_daa2_2168_c235,
      0x4006_b400_0000_0000_0000,
      0x3ffa_e096_9ce0_a264_e792,
    ),
    (
      0x4006_b400_0000_0000_0000,
      0x400c_a124_f614_7123_116d,
      0x4000_c90f_daa2_2168_c235,
    ),
    (
      0xc005_b400_0000_0000_0000,
      0xc00b_a124_f614_7123_116d,
      0xbfff_c90f_daa2_2168_c235,
    ),
  ];
  const F128_ANGLES: [(u128, u128, u128); 4] = [
    (
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
      0x4004_ca5d_c1a6_3c1f_7b86_152e_a6fe_81a5,
      0x3ff9_1df4_6a25_29d3_915c_1d8b_ecdd_290c,
    ),
    (
      0x4000_921f_b544_42d1_8469_898c_c517_01b8,
      0x4006_6800_0000_0000_0000_0000_0000_0000,
      0x3ffa_c12d_39c1_44c9_cf23_1945_79e2_23b1,
    ),
    (
      0x4006_6800_0000_0000_0000_0000_0000_0000,
      0x400c_4249_ec28_e246_22da_46e4_cd6a_f328,
      0x4000_921f_b544_42d1_8469_898c_c517_01b9,
    ),
    (
      0xc005_6800_0000_0000_0000_0000_0000_0000,
      0xc00b_4249_ec28_e246_22da_46e4_cd6a_f328,
      0xbfff_921f_b544_42d1_8469_898c_c517_01b9,
    ),
  ];

  check_angle_rows!(a_f16_def, aliases::f16, &F16_ANGLES);
  check_angle_rows!(a_f16_arr, Float<U5, U10, Ieee, [u8; 2]>, &F16_ANGLES);
  check_angle_rows!(a_bf16_def, bf16, &BF16_ANGLES);
  check_angle_rows!(a_bf16_arr, Float<U8, U7, Ieee, [u8; 2]>, &BF16_ANGLES);
  check_angle_rows!(a_f8e4m3_def, f8e4m3, &F8E4M3_ANGLES);
  check_angle_rows!(a_f8e4m3_arr, Float<U4, U3, NanOnly, [u8; 1]>, &F8E4M3_ANGLES);
  check_angle_rows!(a_f8e5m2_def, f8e5m2, &F8E5M2_ANGLES);
  check_angle_rows!(a_f8e5m2_arr, Float<U5, U2, Ieee, [u8; 1]>, &F8E5M2_ANGLES);
  check_angle_rows!(a_f80_def, f80, &F80_ANGLES);
  check_angle_rows!(a_f80_arr, Float<U15, U64, X87, [u8; 10]>, &F80_ANGLES);
  check_angle_rows!(a_f128_def, aliases::f128, &F128_ANGLES);
  check_angle_rows!(a_f128_arr, Float<U15, U112, Ieee, [u64; 2]>, &F128_ANGLES);

  // Special values: zeros, infinities, and quieted NaNs behave as in `mul_round`.
  assert_eq!(aliases::f16::ZERO.to_degrees().to_bits(), 0x0000);
  assert_eq!(aliases::f16::NEG_ZERO.to_radians().to_bits(), 0x8000);
  assert_eq!(aliases::f16::INFINITY.to_degrees().to_bits(), 0x7c00);
  assert_eq!(aliases::f16::NEG_INFINITY.to_radians().to_bits(), 0xfc00);
  assert_eq!(
    aliases::f16::from_bits(0xfc05).to_degrees().to_bits(),
    0xfe05
  );
  assert_eq!(
    aliases::f16::from_bits(0xfc05).to_radians().to_bits(),
    0xfe05
  );
}

#[test]
fn native_degrees_and_radians_match_core() {
  let count = match tier() {
    Tier::Full => 1usize << 20,
    Tier::Debug => 1usize << 12,
    Tier::Miri => 16,
  };
  let mut words = Words::new(0xde9_7ad);

  let check_f32 = |bits: u32| {
    let x = f32::from_bits(bits);
    let exp_deg = x.to_degrees();
    let got_deg = <f32 as FloatNan>::to_degrees(&x);
    if exp_deg.is_nan() {
      assert!(got_deg.is_nan(), "f32 to_degrees NaN {bits:#010x}");
    } else {
      assert_eq!(
        got_deg.to_bits(),
        exp_deg.to_bits(),
        "f32 to_degrees {bits:#010x}"
      );
    }
    let exp_rad = x.to_radians();
    let got_rad = <f32 as FloatNan>::to_radians(&x);
    if exp_rad.is_nan() {
      assert!(got_rad.is_nan(), "f32 to_radians NaN {bits:#010x}");
    } else {
      assert_eq!(
        got_rad.to_bits(),
        exp_rad.to_bits(),
        "f32 to_radians {bits:#010x}"
      );
    }
  };
  for &bits in &F32_SAMPLES {
    check_f32(bits);
  }
  for _ in 0..count {
    check_f32(words.next() as u32);
  }

  let check_f64 = |bits: u64| {
    let x = f64::from_bits(bits);
    let exp_deg = x.to_degrees();
    let got_deg = <f64 as FloatNan>::to_degrees(&x);
    if exp_deg.is_nan() {
      assert!(got_deg.is_nan(), "f64 to_degrees NaN {bits:#018x}");
    } else {
      assert_eq!(
        got_deg.to_bits(),
        exp_deg.to_bits(),
        "f64 to_degrees {bits:#018x}"
      );
    }
    let exp_rad = x.to_radians();
    let got_rad = <f64 as FloatNan>::to_radians(&x);
    if exp_rad.is_nan() {
      assert!(got_rad.is_nan(), "f64 to_radians NaN {bits:#018x}");
    } else {
      assert_eq!(
        got_rad.to_bits(),
        exp_rad.to_bits(),
        "f64 to_radians {bits:#018x}"
      );
    }
  };
  for &bits in &F64_SAMPLES {
    check_f64(bits);
  }
  for _ in 0..count {
    check_f64(words.next());
  }
}
