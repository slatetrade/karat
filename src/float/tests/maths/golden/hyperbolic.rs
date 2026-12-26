//! The hyperbolic functions. Generated from MPFR 4.2.2: never edit a value.

use super::{Digests, Row, Second::None as N, Stream};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[
  ("sinh", &[0x531d_edb6_489b_9f95]),
  ("cosh", &[0x3854_8fb2_0157_5d25]),
  ("tanh", &[0x57b5_fd4d_b2df_b76d]),
  ("asinh", &[0x91cc_54ce_e249_0f25]),
  ("acosh", &[0x0e19_95af_6801_ebc5]),
  ("atanh", &[0x89a8_a0ad_a17f_f0a7]),
];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[
  ("sinh", &[0xc35e_3dd5_9139_4f77]),
  ("cosh", &[0x3f23_04c3_f7dd_e05d]),
  ("tanh", &[0x6a02_5110_9602_6627]),
  ("asinh", &[0xad2a_0a44_1023_744b]),
  ("acosh", &[0xdc10_91e8_1517_5b83]),
  ("atanh", &[0x28c8_3974_9347_d617]),
];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[
  (
    "sinh",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x21e4_6236_8221_9665,
      0x1dde_57ac_9977_f048,
      0x09fa_4f64_d4db_765d,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x9c30_2a20_1ebe_a8e5,
      0x27d3_207d_8bd4_f890,
      0x9d37_aefb_0ea5_3de1,
      0x0d47_bb04_91a4_2325,
      0x0d47_bb04_91a4_2325,
      0x876e_d162_cb39_dc25,
    ],
  ),
  (
    "cosh",
    &[
      0xaad6_8209_3c95_442c,
      0x1115_2294_18b2_2325,
      0x1115_2294_18b2_2325,
      0x15b3_8ecd_330e_f6f8,
      0x7231_c389_8a9c_a1e2,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0xaad6_8209_3c95_442c,
      0x1115_2294_18b2_2325,
      0x1115_2294_18b2_2325,
      0x15b3_8ecd_330e_f6f8,
      0x7231_c389_8a9c_a1e2,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x6c89_ddc5_2a3b_a125,
    ],
  ),
  (
    "tanh",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xada7_28d1_7f37_bf95,
      0xa134_a814_063e_aabb,
      0xb791_4e8f_ca44_994a,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x49b9_bc3d_e97a_7625,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x48bc_02d2_447c_4815,
      0x88eb_281d_6a05_ced3,
      0xee76_71fa_79d6_e62a,
      0x3e1f_d45a_2fa4_2325,
      0x3e1f_d45a_2fa4_2325,
      0x52f1_b396_232d_1c25,
    ],
  ),
  (
    "asinh",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xada7_28d1_7f37_bf95,
      0xcc41_2112_6f65_f5c3,
      0xa9f4_63d8_1386_0c41,
      0xf4c0_c771_9acd_24a8,
      0x0937_397b_72b8_72ad,
      0xa725_125b_6aeb_da04,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x48bc_02d2_447c_4815,
      0xbcd7_cbf5_98eb_2313,
      0x84e8_fbae_4c25_9f41,
      0x2578_366d_fedc_f7d0,
      0x3d44_1b4c_a894_781d,
      0x2be7_24bb_a59f_d1ec,
    ],
  ),
  (
    "acosh",
    &[
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xdc24_9f1c_4720_24c5,
      0x7833_ecdf_23ec_b828,
      0xf4c0_c771_9acd_24a8,
      0x0937_397b_72b8_72ad,
      0xa725_125b_6aeb_da04,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "atanh",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x21e4_6236_8221_9665,
      0xadb3_945c_a11d_1c11,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xd1b8_702b_78c1_7f25,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x9c30_2a20_1ebe_a8e5,
      0x1dca_3242_8841_dd9d,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[
  (
    "sinh",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x9cea_62ea_60b1_86d7,
      0xc11c_38ba_5a0c_0796,
      0x32f8_781a_57d5_a81f,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x2f64_e832_a5b9_0e33,
      0x7267_b4a1_9bb7_4e12,
      0x1cdd_cef7_c0a4_fb57,
      0xbd89_e9ac_16f7_0325,
      0xbd89_e9ac_16f7_0325,
      0xecbe_e18f_23f8_d165,
    ],
  ),
  (
    "cosh",
    &[
      0x9a9d_7c01_e57d_505c,
      0xb45c_ac76_262a_2325,
      0xa913_6fd2_60f6_4767,
      0x5fb7_a7fb_2ba1_c3ea,
      0x0cfe_c03d_855c_8905,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x9a9d_7c01_e57d_505c,
      0xb45c_ac76_262a_2325,
      0xa913_6fd2_60f6_4767,
      0x5fb7_a7fb_2ba1_c3ea,
      0x0cfe_c03d_855c_8905,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0xf736_8237_f601_6465,
    ],
  ),
  (
    "tanh",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xf8e0_5100_1222_421c,
      0xa92f_3335_8d59_6789,
      0x9656_b9bb_aedb_767d,
      0x1957_252a_e94e_0325,
      0x1957_252a_e94e_0325,
      0xd8b3_0241_9c70_6665,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x92bf_a0a3_42c2_0db4,
      0x2884_28b3_5458_7419,
      0x9c14_a25e_8341_9535,
      0xa0f3_4446_02f7_0325,
      0xa0f3_4446_02f7_0325,
      0x3068_9cd0_b722_0165,
    ],
  ),
  (
    "asinh",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0x42fe_b351_df94_1506,
      0xcc10_3ffa_2d34_213e,
      0xbcb6_871f_2b31_cec9,
      0x4879_9186_7558_02b7,
      0x5c5c_db67_ba0c_1028,
      0xe010_7d0b_28f0_ea06,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x8e78_0836_99ea_bea2,
      0x87fc_331c_637e_200a,
      0xf32d_e1c7_c606_f365,
      0x5dae_4a2b_652e_359f,
      0xad33_5f4d_cdd3_4c0c,
      0xc9e7_69b1_ef46_39ea,
    ],
  ),
  (
    "acosh",
    &[
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x61b0_f484_dd2f_500c,
      0xac0e_7587_a422_c4ad,
      0x0d7b_2e55_19cb_0858,
      0x5c5c_db67_ba0c_1028,
      0xe010_7d0b_28f0_ea06,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "atanh",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x47ba_30d4_6179_5b32,
      0x767c_9979_8323_89dd,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x68eb_8c9c_bfd2_0725,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0xb76b_d322_b7d5_9352,
      0xfbf1_38f8_0321_9d79,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "sinh",
    0x0759_fa1b_d670_c3bc,
    &[-12, 7],
    0x916e_02f3_f762_170e,
  ),
  (
    "cosh",
    0x7f0f_de9e_a901_81db,
    &[-12, 7],
    0xa3c0_56bc_9927_437e,
  ),
  (
    "tanh",
    0x1ce8_3c03_ef9a_1063,
    &[-12, 5],
    0xbfa0_0bcb_b82f_1153,
  ),
  (
    "asinh",
    0xe11f_b986_c306_3a57,
    &[-12, 24],
    0x0338_a61f_6550_bc36,
  ),
  (
    "acosh",
    0x1cec_e902_a349_03a4,
    &[-12, 24],
    0xfaaa_9a2d_d5b2_3c62,
  ),
  (
    "atanh",
    0xf5e3_f75d_31ff_a7d8,
    &[-12, 0],
    0xf715_599a_efdb_5294,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "sinh",
    0xe672_3278_a204_d269,
    &[-26, 10],
    0xdcd6_00f0_fe4d_13ce,
  ),
  (
    "cosh",
    0x5419_0701_a9ba_9c3a,
    &[-26, 10],
    0x7afe_ba0f_d2d0_7e3b,
  ),
  (
    "tanh",
    0x4231_c072_8cb5_7996,
    &[-26, 5],
    0x2f2e_0ae7_7c84_7d5c,
  ),
  (
    "asinh",
    0x881d_771c_b105_3030,
    &[-26, 53],
    0x9995_6287_7dfd_c191,
  ),
  (
    "acosh",
    0x6daf_f3a0_e34d_322f,
    &[-26, 53],
    0x03cd_97aa_aaff_c3da,
  ),
  (
    "atanh",
    0x007d_a946_92b6_78df,
    &[-26, 0],
    0xef13_d3f9_e4a6_ca62,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "sinh",
    0x65c4_4cc1_0f48_4e8f,
    &[-32, 14],
    0xbeb5_36f7_8fef_e244,
  ),
  (
    "cosh",
    0xcbe9_5d48_f0cd_c5ec,
    &[-32, 14],
    0x23e4_3e8a_357c_aad9,
  ),
  (
    "tanh",
    0xee3d_da97_2e50_3ce0,
    &[-32, 5],
    0xdbb3_d519_8f59_725c,
  ),
  (
    "asinh",
    0xb368_71d5_8908_e8ba,
    &[-32, 64],
    0x048f_c339_6879_a478,
  ),
  (
    "acosh",
    0x4ba4_e258_6d6c_4b05,
    &[-32, 64],
    0x677b_429a_9128_6ada,
  ),
  (
    "atanh",
    0x7f01_539a_23f2_d665,
    &[-32, 0],
    0x9325_d010_af9a_2e1b,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "sinh",
    0x3876_c49c_0a92_9942,
    &[-56, 14],
    0x6311_a072_b374_5402,
  ),
  (
    "cosh",
    0xfd68_7520_2af2_759d,
    &[-56, 14],
    0x4d31_b800_2629_7727,
  ),
  (
    "tanh",
    0x7b2c_1660_5870_1a1d,
    &[-56, 5],
    0xb339_29a8_5477_8566,
  ),
  (
    "asinh",
    0x395f_94d7_3bd8_5a99,
    &[-56, 113],
    0xd69e_76bb_165f_61cd,
  ),
  (
    "acosh",
    0x50d4_2853_070a_1caa,
    &[-56, 113],
    0x6742_4152_3fa0_f0e7,
  ),
  (
    "atanh",
    0x6c74_e2cf_edfd_7806,
    &[-56, 0],
    0xa80c_746a_9d71_136f,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // the last argument of the cutoff
  ("sinh", 0x23ff, N, 0x23ff, 0b0000_0101),
  // the first above it
  ("sinh", 0x2400, N, 0x2400, 0b1000_0101),
  // the least subnormal
  ("sinh", 0x8001, N, 0x8001, 0b0000_1001),
  // the last argument of the cutoff
  ("tanh", 0x23ff, N, 0x23fe, 0b1111_0101),
  // the first above it
  ("tanh", 0x2400, N, 0x23ff, 0b0111_0101),
  // the least subnormal
  ("tanh", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("asinh", 0x23ff, N, 0x23fe, 0b1111_0101),
  // the first above it
  ("asinh", 0x2400, N, 0x23ff, 0b0111_0101),
  // the least subnormal
  ("asinh", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("atanh", 0x23ff, N, 0x23ff, 0b0000_0101),
  // the first above it
  ("atanh", 0x2400, N, 0x2400, 0b1000_0101),
  // the least subnormal
  ("atanh", 0x8001, N, 0x8001, 0b0000_1001),
  // far inside the cutoff
  ("cosh", 0x1, N, 0x3c00, 0b1000_0101),
  ("cosh", 0x8001, N, 0x3c00, 0b1000_0101),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  ("sinh", 0x8001, N, 0x8001, 0b0000_1001),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  ("tanh", 0x8001, N, 0x8000, 0b1111_1001),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  ("asinh", 0x8001, N, 0x8000, 0b1111_1001),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  ("atanh", 0x8001, N, 0x8001, 0b0000_1001),
  ("tanh", 0x7bff, N, 0x3bff, 0b0111_0101),
  // the threshold of the range
  ("sinh", 0x49e4, N, 0x7bfb, 0b0000_0101),
  ("sinh", 0x49e5, N, 0x7bff, 0b0111_0101),
  ("cosh", 0x49e4, N, 0x7bfb, 0b0000_0101),
  ("cosh", 0x49e5, N, 0x7bff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // the last argument of the cutoff
  ("sinh", 0x3d7f, N, 0x3d7f, 0b0000_0101),
  // the first above it
  ("sinh", 0x3d80, N, 0x3d80, 0b1000_0101),
  // the least subnormal
  ("sinh", 0x8001, N, 0x8001, 0b0000_1001),
  // the last argument of the cutoff
  ("tanh", 0x3d7f, N, 0x3d7e, 0b1111_0101),
  // the first above it
  ("tanh", 0x3d80, N, 0x3d7f, 0b0111_0101),
  // the least subnormal
  ("tanh", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("asinh", 0x3d7f, N, 0x3d7e, 0b1111_0101),
  // the first above it
  ("asinh", 0x3d80, N, 0x3d7f, 0b0111_0101),
  // the least subnormal
  ("asinh", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("atanh", 0x3d7f, N, 0x3d7f, 0b0000_0101),
  // the first above it
  ("atanh", 0x3d80, N, 0x3d80, 0b1000_0101),
  // the least subnormal
  ("atanh", 0x8001, N, 0x8001, 0b0000_1001),
  // far inside the cutoff
  ("cosh", 0x1, N, 0x3f80, 0b1000_0101),
  ("cosh", 0x8001, N, 0x3f80, 0b1000_0101),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  ("sinh", 0x8001, N, 0x8001, 0b0000_1001),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  ("tanh", 0x8001, N, 0x8000, 0b1111_1001),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  ("asinh", 0x8001, N, 0x8000, 0b1111_1001),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  ("atanh", 0x8001, N, 0x8001, 0b0000_1001),
  ("tanh", 0x7f7f, N, 0x3f7f, 0b0111_0101),
  // the threshold of the range
  ("sinh", 0x42b2, N, 0x7f28, 0b1111_0101),
  ("sinh", 0x42b3, N, 0x7f7f, 0b0111_0101),
  ("cosh", 0x42b2, N, 0x7f28, 0b1111_0101),
  ("cosh", 0x42b3, N, 0x7f7f, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // the last argument of the cutoff
  ("sinh", 0x397f_ffff, N, 0x397f_ffff, 0b0000_0101),
  // the first above it
  ("sinh", 0x3980_0000, N, 0x3980_0000, 0b1000_0101),
  // the least subnormal
  ("sinh", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  // the last argument of the cutoff
  ("tanh", 0x397f_ffff, N, 0x397f_fffe, 0b1111_0101),
  // the first above it
  ("tanh", 0x3980_0000, N, 0x397f_ffff, 0b0111_0101),
  // the least subnormal
  ("tanh", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  // the last argument of the cutoff
  ("asinh", 0x397f_ffff, N, 0x397f_fffe, 0b1111_0101),
  // the first above it
  ("asinh", 0x3980_0000, N, 0x397f_ffff, 0b0111_0101),
  // the least subnormal
  ("asinh", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  // the last argument of the cutoff
  ("atanh", 0x397f_ffff, N, 0x397f_ffff, 0b0000_0101),
  // the first above it
  ("atanh", 0x3980_0000, N, 0x3980_0000, 0b1000_0101),
  // the least subnormal
  ("atanh", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  // far inside the cutoff
  ("cosh", 0x1, N, 0x3f80_0000, 0b1000_0101),
  ("cosh", 0x8000_0001, N, 0x3f80_0000, 0b1000_0101),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  ("sinh", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  ("tanh", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  ("asinh", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  ("atanh", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  ("tanh", 0x7f7f_ffff, N, 0x3f7f_ffff, 0b0111_0101),
  // the threshold of the range
  ("sinh", 0x42b2_d4fc, N, 0x7f7f_ffec, 0b1000_0101),
  ("sinh", 0x42b2_d4fd, N, 0x7f7f_ffff, 0b0111_0101),
  ("cosh", 0x42b2_d4fc, N, 0x7f7f_ffec, 0b1000_0101),
  ("cosh", 0x42b2_d4fd, N, 0x7f7f_ffff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // the last argument of the cutoff
  (
    "sinh",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "sinh",
    0x3e40_0000_0000_0000,
    N,
    0x3e40_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "sinh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "tanh",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "tanh",
    0x3e40_0000_0000_0000,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "tanh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "asinh",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "asinh",
    0x3e40_0000_0000_0000,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "asinh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "atanh",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "atanh",
    0x3e40_0000_0000_0000,
    N,
    0x3e40_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "atanh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  // far inside the cutoff
  ("cosh", 0x1, N, 0x3ff0_0000_0000_0000, 0b1000_0101),
  (
    "cosh",
    0x8000_0000_0000_0001,
    N,
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  (
    "sinh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  (
    "tanh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  (
    "asinh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  (
    "atanh",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "tanh",
    0x7fef_ffff_ffff_ffff,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "sinh",
    0x4086_33ce_8fb9_f87d,
    N,
    0x7fef_ffff_ffff_fd3a,
    0b1111_0101,
  ),
  (
    "sinh",
    0x4086_33ce_8fb9_f87e,
    N,
    0x7fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cosh",
    0x4086_33ce_8fb9_f87d,
    N,
    0x7fef_ffff_ffff_fd3a,
    0b1111_0101,
  ),
  (
    "cosh",
    0x4086_33ce_8fb9_f87e,
    N,
    0x7fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // the last argument of the cutoff
  (
    "sinh",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "sinh",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fdf_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "sinh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "tanh",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "tanh",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "tanh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "asinh",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "asinh",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "asinh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "atanh",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "atanh",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fdf_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "atanh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // far inside the cutoff
  ("cosh", 0x1, N, 0x3fff_8000_0000_0000_0000, 0b1000_0101),
  (
    "cosh",
    0x8000_0000_0000_0000_0001,
    N,
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  (
    "sinh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  (
    "tanh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  (
    "asinh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  (
    "atanh",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "tanh",
    0x7ffe_ffff_ffff_ffff_ffff,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "sinh",
    0x400c_b174_ddc0_31ae_c0e9,
    N,
    0x7ffe_ffff_ffff_ffff_d3db,
    0b0000_0101,
  ),
  (
    "sinh",
    0x400c_b174_ddc0_31ae_c0ea,
    N,
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cosh",
    0x400c_b174_ddc0_31ae_c0e9,
    N,
    0x7ffe_ffff_ffff_ffff_d3db,
    0b0000_0101,
  ),
  (
    "cosh",
    0x400c_b174_ddc0_31ae_c0ea,
    N,
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // the last argument of the cutoff
  (
    "sinh",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "sinh",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "sinh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "tanh",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "tanh",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "tanh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "asinh",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "asinh",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "asinh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "atanh",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "atanh",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "atanh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // far inside the cutoff
  (
    "cosh",
    0x1,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "cosh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  ("sinh", 0x1, N, 0x1, 0b0000_0101),
  (
    "sinh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  ("tanh", 0x1, N, 0x0, 0b1111_0101),
  (
    "tanh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("asinh", 0x1, N, 0x0, 0b1111_0101),
  (
    "asinh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("atanh", 0x1, N, 0x1, 0b0000_0101),
  (
    "atanh",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "tanh",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "sinh",
    0x400c_62e9_bb80_635d_81d3_6125_b64d_a4a6,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_fcc2,
    0b1000_0101,
  ),
  (
    "sinh",
    0x400c_62e9_bb80_635d_81d3_6125_b64d_a4a7,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cosh",
    0x400c_62e9_bb80_635d_81d3_6125_b64d_a4a6,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_fcc2,
    0b1000_0101,
  ),
  (
    "cosh",
    0x400c_62e9_bb80_635d_81d3_6125_b64d_a4a7,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];
