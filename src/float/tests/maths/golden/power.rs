//! The powers. Generated from MPFR 4.2.2: never edit a value.

use super::{
  Digests, Row,
  Second::{Float as F, Integer as I, None as N},
  Stream,
};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[("cbrt", &[0x717a_09a0_38e0_9d7d])];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[("cbrt", &[0xd6c2_4071_fdce_979d])];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[(
  "cbrt",
  &[
    0xb9c1_7d03_d5c4_03bc,
    0x672c_5570_0910_77ac,
    0xec1b_4a21_5f58_ecdb,
    0xef33_529b_00ce_2962,
    0x93e9_1c48_fdad_4f8c,
    0xaca7_be8e_6628_5afb,
    0x9b20_6c42_db98_3fe2,
    0xbc6f_4c3f_7b66_99f3,
    0xfb4a_9c26_68e7_7764,
    0x8e68_8488_a033_7c88,
    0x72f8_30a5_0d5e_0707,
    0xa206_0fb5_6db0_e79a,
    0xabcc_b9ae_46dc_b6e8,
    0xd095_ddc1_cd6e_baa7,
    0xf24c_747c_9a78_015a,
    0x24a3_4d5f_7238_712f,
  ],
)];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[(
  "cbrt",
  &[
    0x1dee_290a_f62a_a819,
    0xbcee_b46f_7558_6ebb,
    0x05c4_aeb2_2420_d3bc,
    0xfa07_8532_6b1b_83c6,
    0x1e1d_9976_0878_c37b,
    0xc3fd_7ca5_f805_abdc,
    0xb801_5b46_22c0_d3a6,
    0x66ae_54a6_c39b_2ef2,
    0x657e_c3b7_f0d8_66dd,
    0xe501_d745_e1d0_c327,
    0xf2c9_c9b0_2cf6_4544,
    0xb805_308d_7434_1d8a,
    0x1b03_8953_6230_6ce7,
    0x1f68_cca0_7207_6964,
    0x4c41_02ad_2ba8_24ea,
    0x8109_078f_9080_ab9a,
  ],
)];

/// Every pair of encodings of `f8e4m3`, the second one innermost, or an encoding and an integer
/// from -128 to 127, in blocks of 4096.
pub(in super::super) const PAIRS_F8E4M3: &[Digests] = &[
  (
    "powf",
    &[
      0x3b36_3fdb_3122_47e4,
      0x5d53_97cc_0bcb_777f,
      0x8992_ee6c_7618_e904,
      0x2ec4_fec4_16ad_4c24,
      0x7368_a3ba_6fd8_e5b8,
      0xd772_d1ed_dee8_51b7,
      0x69f1_8172_6d8c_652b,
      0x9735_5bf7_5233_0a7a,
      0xac7d_759e_5860_a5f5,
      0x24d0_a078_9e7a_27af,
      0xf10f_942e_83f8_5ac1,
      0x1d00_8990_a735_c47e,
      0x5050_a659_1695_e1cd,
      0x0210_19a6_ff2d_c1e8,
      0x23eb_aa4c_b1de_300e,
      0xbc13_5fa0_54b0_1385,
    ],
  ),
  (
    "powi",
    &[
      0xe64d_94e6_0d32_0aaa,
      0xcd94_2008_66ab_ecdb,
      0x3f9c_057a_dd5b_c427,
      0x253c_7827_f927_ef23,
      0xce63_e01a_b409_8d4f,
      0xcc61_2018_70f5_ef32,
      0xf676_3ac7_f622_f9a2,
      0xe29c_46fb_0eab_d430,
      0xc8c0_081b_f2b2_1b8e,
      0xf3f8_2c4c_5f84_7a33,
      0x91d2_5b4f_a53d_0f55,
      0x27d3_9109_08bd_6569,
      0x39b8_a185_e7b1_cb89,
      0x9ac8_39f1_8f08_fc34,
      0xb7f4_66a8_8c3d_e8d2,
      0x1cfc_7941_91a5_2256,
    ],
  ),
  (
    "nth_root",
    &[
      0xf556_caf4_ec89_ce3b,
      0x0b1c_4acd_bc70_c47c,
      0x24ea_563e_80ec_ed1c,
      0x2c21_a445_9908_ba26,
      0x91b1_ed7b_e917_696a,
      0xbda7_fb98_66e7_c0e8,
      0x163d_9b6c_cc41_9287,
      0x2d81_43b4_7f3b_079a,
      0x4ec6_05c1_4e96_297e,
      0xd998_6a55_5ab3_7f44,
      0xcb28_8b98_fe96_2a95,
      0xb4e2_834a_a0d1_8aa0,
      0x729f_1c5f_d73c_fffb,
      0x16a6_d645_bbfe_cc7c,
      0x10f6_60a6_db9f_be9e,
      0x5edc_dfcd_0b87_4567,
    ],
  ),
  (
    "compound",
    &[
      0x361f_5f74_08eb_bbdb,
      0x710d_60f7_1845_656f,
      0x3fa7_5603_6115_0ed7,
      0xe7b3_739a_e954_4e4c,
      0xb795_9597_5a25_1234,
      0x3a2b_72bf_1d7b_6c49,
      0xee08_8a29_a39d_26b7,
      0xa594_379b_4281_982f,
      0x6114_2db7_94b2_4658,
      0x9a9d_1493_3898_6ced,
      0xf0c3_b381_313d_f9a4,
      0x1548_a20c_9991_31c3,
      0x753d_9bcf_6d50_a325,
      0x753d_9bcf_6d50_a325,
      0x753d_9bcf_6d50_a325,
      0x6492_5e9d_6178_912d,
    ],
  ),
];

/// Every pair of encodings of `f8e5m2`, the second one innermost, or an encoding and an integer
/// from -128 to 127, in blocks of 4096.
pub(in super::super) const PAIRS_F8E5M2: &[Digests] = &[
  (
    "powf",
    &[
      0x966c_54d3_01d3_c0f1,
      0x620e_20b9_f610_16c3,
      0xb348_65b1_a2fc_3788,
      0xfe6b_5a66_9874_099b,
      0x7876_be2f_544f_737d,
      0xd983_7dd7_e908_5dbe,
      0x023b_e3a3_d90a_4a74,
      0x6a1c_39dc_b214_fae8,
      0x2c94_d344_e1e3_269d,
      0x65c4_8da9_050e_d442,
      0xe305_e5d7_8b86_8228,
      0x4ba2_4b8f_6061_6b92,
      0x354b_4001_c0ba_d34f,
      0x4abf_c49b_cdd3_0284,
      0xd73a_1643_97e5_655d,
      0x4822_91a8_d966_e576,
    ],
  ),
  (
    "powi",
    &[
      0xfbf8_991e_b62f_6902,
      0xceb9_fd97_8537_5626,
      0x8fac_b8c5_c05f_d5e4,
      0x5219_8156_9900_ad36,
      0xba17_5f1b_a775_938d,
      0x3302_6e85_0480_b418,
      0x8cdf_6ef2_c8b7_9675,
      0x011f_d0ea_2f10_4d88,
      0xa164_2edf_3be6_e53c,
      0x8f88_f788_fdaf_ffb2,
      0x8841_9632_e588_a68c,
      0x7b5d_234e_caab_bad2,
      0xc6d4_2ddf_b193_eac1,
      0xc01a_496e_87a0_d744,
      0xa99e_4564_68a1_fe2d,
      0x69b1_57ae_4715_1a16,
    ],
  ),
  (
    "nth_root",
    &[
      0x9f77_6ee4_f91a_06b0,
      0x7139_023a_885f_ab66,
      0x8db9_37af_9a40_d1e6,
      0xc5c9_7eac_52fd_cfbd,
      0x3168_c08a_010e_c50c,
      0x248b_4e4e_6cc2_8ee0,
      0x82eb_9ca5_8de9_3ba6,
      0x7b05_c3d9_3130_27b2,
      0xd9fc_67c7_9389_c678,
      0x5057_607e_73f0_1d92,
      0x8220_bcbb_0f3c_6be8,
      0xce83_ec42_ebaf_8dcc,
      0x9df7_0d4a_fbfa_1ced,
      0x9fbe_282c_379a_ad96,
      0xc3fa_4bbe_5c89_f0f2,
      0x65c3_7075_4128_8612,
    ],
  ),
  (
    "compound",
    &[
      0x35b8_018d_8de3_51aa,
      0xdb6d_4df4_3262_1838,
      0x869e_2892_74ab_b062,
      0xc44d_83d3_8df8_4335,
      0x508b_ca93_197d_026a,
      0x7df8_f88f_05c0_43d6,
      0x4078_0661_b7db_1a75,
      0x1898_4f6b_d24e_2b8d,
      0xf534_ca0c_9df7_6538,
      0x6fb5_5086_a856_ab50,
      0xba50_c0a2_1d9b_1862,
      0x98d3_8692_931a_b09e,
      0x9548_4674_b9e4_2325,
      0x9548_4674_b9e4_2325,
      0x9548_4674_b9e4_2325,
      0xda48_2f0a_c26d_a46d,
    ],
  ),
];

/// 1024 calls with operands of `f16`.
pub(in super::super) const STREAMS_F16: &[Stream] = &[
  (
    "powf",
    0x727f_e4b8_f5d3_8eec,
    &[-8, 8, -4, 0],
    0x1e40_86ae_ba09_92cb,
  ),
  (
    "powi",
    0x727f_ebb8_f5d3_9ad1,
    &[-6, 6, -60, 60],
    0x6e4e_e90d_2a47_1abb,
  ),
  (
    "nth_root",
    0xba0e_0f42_b478_1023,
    &[-12, 12, -40, 40],
    0x953a_eb78_652e_7121,
  ),
  (
    "compound",
    0x038a_5c1f_39fa_fb09,
    &[-5, 0, -60, 60],
    0xeeac_a03e_a750_2304,
  ),
];

/// 1024 calls with operands of `bf16`.
pub(in super::super) const STREAMS_BF16: &[Stream] = &[
  (
    "powf",
    0x43db_c52e_aede_2d6c,
    &[-8, 8, -4, 3],
    0x7bd0_689e_3c27_b52d,
  ),
  (
    "powi",
    0x43db_cc2e_aede_3951,
    &[-6, 6, -300, 300],
    0xfaff_983c_afbf_09a6,
  ),
  (
    "nth_root",
    0x004a_7a46_2061_d6a3,
    &[-60, 60, -40, 40],
    0xc2c3_5f87_8e8b_09d7,
  ),
  (
    "compound",
    0x49c6_c722_a5e4_c189,
    &[-4, 0, -9000, 9000],
    0x34f2_a717_e519_93fa,
  ),
];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "powf",
    0xe8b8_ea21_7c25_151a,
    &[-8, 8, -4, 3],
    0x0e1e_384a_0a0f_69d1,
  ),
  (
    "powi",
    0xe8b8_dd21_7c24_ff03,
    &[-6, 6, -300, 300],
    0x474c_8c6b_d326_0dde,
  ),
  (
    "nth_root",
    0xaaa4_4c9b_2beb_6db1,
    &[-60, 60, -40, 40],
    0x0ad5_396a_45a3_50fa,
  ),
  (
    "cbrt",
    0x6276_539e_9811_6139,
    &[-124, 127],
    0xeb0e_2a3b_d500_0795,
  ),
  (
    "compound",
    0xf3b0_5eda_34fe_ddb3,
    &[-12, 0, -9000, 9000],
    0x0426_5cbf_169f_3501,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "powf",
    0x18d5_fa91_4242_f18f,
    &[-8, 8, -4, 6],
    0xd295_e806_c6e3_a78f,
  ),
  (
    "powi",
    0x18d5_ff91_4242_fa0e,
    &[-6, 6, -300, 300],
    0xa08f_c573_5ed9_bfd8,
  ),
  (
    "nth_root",
    0x7c4a_92cd_1eba_c560,
    &[-60, 60, -40, 40],
    0xb320_f6b3_f4b4_74a2,
  ),
  (
    "cbrt",
    0x28bf_1a01_9129_6aac,
    &[-1020, 1023],
    0xec40_b44a_f3b4_05ae,
  ),
  (
    "compound",
    0x7559_6119_7fbc_1c5e,
    &[-26, 0, -9000, 9000],
    0xc9e8_7f76_eb81_7d0b,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "powf",
    0x4a55_74ba_b70f_a8f9,
    &[-8, 8, -4, 10],
    0x018b_a781_9011_85f0,
  ),
  (
    "powi",
    0x4a55_7dba_b70f_b844,
    &[-6, 6, -300, 300],
    0x415e_bce7_f04d_ed2e,
  ),
  (
    "nth_root",
    0x9cf7_e7de_7af9_4c3a,
    &[-60, 60, -40, 40],
    0x7de8_0def_5004_b9fc,
  ),
  (
    "cbrt",
    0x5bcb_5048_b16f_be46,
    &[-3998, 4000],
    0xa2e6_4a0e_fd40_21e7,
  ),
  (
    "compound",
    0x4bd3_03d3_c8f3_126c,
    &[-32, 0, -9000, 9000],
    0x642e_9c41_baa5_c5b3,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "powf",
    0xf814_5483_f340_8ba4,
    &[-8, 8, -4, 10],
    0x2293_f46a_6e64_1d12,
  ),
  (
    "powi",
    0xf814_4b83_f340_7c59,
    &[-6, 6, -300, 300],
    0x3123_938f_bbf8_3292,
  ),
  (
    "nth_root",
    0xa2c9_d097_95b5_66db,
    &[-60, 60, -40, 40],
    0xaa6b_3653_9ef6_5fc5,
  ),
  (
    "cbrt",
    0xe3e2_fa20_1c9f_8f03,
    &[-3998, 4000],
    0xe53f_1579_f11e_118d,
  ),
  (
    "compound",
    0x4ae8_4ccb_6a8a_1591,
    &[-56, 0, -9000, 9000],
    0x035c_279e_74d6_68d6,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // 4p - 5.5 bits
  ("powf", 0x3bf8, F(0xb3fb), 0x3c01, 0b0000_0101),
  // its mirror
  ("powf", 0x3c08, F(0xb405), 0x3bfc, 0b1000_0101),
  // 3p bits
  ("compound", 0x8fff, I(-1), 0x3c00, 0b1000_0101),
  // hard
  ("compound", 0x13ff, I(2), 0x3c01, 0b0111_0101),
  // exact or rational
  ("powf", 0x4880, F(0x3800), 0x4200, 0b0000_0000),
  ("powf", 0x4080, F(0x3e00), 0x42c0, 0b0000_0000),
  ("powf", 0x4000, F(0xc200), 0x3000, 0b0000_0000),
  ("powf", 0x5510, F(0x3400), 0x4200, 0b0000_0000),
  ("powf", 0x4200, F(0x4500), 0x5b98, 0b0000_0000),
  ("powf", 0x4200, F(0xbc00), 0x3555, 0b0000_0101),
  ("powf", 0xc200, F(0x4200), 0xcec0, 0b0000_0000),
  // 3^k of at most p + 1 bits
  ("powi", 0x4200, I(7), 0x6845, 0b0101_0101),
  // one more
  ("powi", 0x4200, I(8), 0x6e68, 0b1000_0101),
  // negative base
  ("powi", 0xc200, I(7), 0xe845, 0b0101_1001),
  // exact
  ("nth_root", 0x4ec0, I(3), 0x4200, 0b0000_0000),
  // exact, negative
  ("nth_root", 0xcec0, I(3), 0xc200, 0b0000_0000),
  // exact, negative degree
  ("nth_root", 0x5400, I(-3), 0x3400, 0b0000_0000),
  // exact
  ("cbrt", 0xcbd0, N, 0xc100, 0b0000_0000),
  ("compound", 0xb800, I(3), 0x3000, 0b0000_0000),
  // far inside the cutoff
  ("powf", 0x4200, F(0x1), 0x3c00, 0b1000_0101),
  ("powf", 0x4200, F(0x8001), 0x3bff, 0b0111_0101),
  ("nth_root", 0x4200, I(2147483647), 0x3c00, 0b1000_0101),
  ("compound", 0x1, I(3), 0x3c00, 0b1000_0101),
  // a square and a little, far above the precision
  ("compound", 0x5800, I(2), 0x7410, 0b1000_0101),
  // its inverse
  ("compound", 0x5800, I(-2), 0x3f0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // 4p - 5.5 bits
  ("powf", 0x3f78, F(0xbe7b), 0x3f81, 0b0000_0101),
  // its mirror
  ("powf", 0x3f88, F(0xbe85), 0x3f7c, 0b1000_0101),
  // 3p bits
  ("compound", 0xbb7f, I(-1), 0x3f80, 0b1000_0101),
  // hard
  ("compound", 0x3bff, I(2), 0x3f81, 0b0111_0101),
  // exact or rational
  ("powf", 0x4110, F(0x3f00), 0x4040, 0b0000_0000),
  ("powf", 0x4010, F(0x3fc0), 0x4058, 0b0000_0000),
  ("powf", 0x4000, F(0xc040), 0x3e00, 0b0000_0000),
  ("powf", 0x42a2, F(0x3e80), 0x4040, 0b0000_0000),
  ("powf", 0x4040, F(0x40a0), 0x4373, 0b0000_0000),
  ("powf", 0x4040, F(0xbf80), 0x3eaa, 0b1111_0101),
  ("powf", 0xc040, F(0x4040), 0xc1d8, 0b0000_0000),
  // 3^k of at most p + 1 bits
  ("powi", 0x4040, I(5), 0x4373, 0b0000_0000),
  // one more
  ("powi", 0x4040, I(6), 0x4436, 0b1000_0101),
  // negative base
  ("powi", 0xc040, I(5), 0xc373, 0b0000_0000),
  // exact
  ("nth_root", 0x41d8, I(3), 0x4040, 0b0000_0000),
  // exact, negative
  ("nth_root", 0xc1d8, I(3), 0xc040, 0b0000_0000),
  // exact, negative degree
  ("nth_root", 0x4280, I(-3), 0x3e80, 0b0000_0000),
  // exact
  ("cbrt", 0xc17a, N, 0xc020, 0b0000_0000),
  ("compound", 0xbf00, I(3), 0x3e00, 0b0000_0000),
  // a power of two and a little
  ("compound", 0x4800, I(1), 0x4800, 0b1000_0101),
  // its inverse
  ("compound", 0x4800, I(-1), 0x36ff, 0b0111_0101),
  // far inside the cutoff
  ("powf", 0x4040, F(0x1), 0x3f80, 0b1000_0101),
  ("powf", 0x4040, F(0x8001), 0x3f7f, 0b0111_0101),
  ("nth_root", 0x4040, I(2147483647), 0x3f80, 0b1000_0101),
  ("compound", 0x1, I(3), 0x3f80, 0b1000_0101),
  // a square and a little, far above the precision
  ("compound", 0x5f00, I(2), 0x7e80, 0b1000_0101),
  // its inverse
  ("compound", 0x5f00, I(-2), 0x7f, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // 4p - 5.5 bits
  (
    "powf",
    0x3f7f_fff8,
    F(0xbe7f_fffb),
    0x3f80_0001,
    0b0000_0101,
  ),
  // its mirror
  (
    "powf",
    0x3f80_0008,
    F(0xbe80_0005),
    0x3f7f_fffc,
    0b1000_0101,
  ),
  // 3p bits
  ("compound", 0xb37f_ffff, I(-1), 0x3f80_0000, 0b1000_0101),
  // hard
  ("compound", 0x33ff_ffff, I(2), 0x3f80_0001, 0b0111_0101),
  // exact or rational
  (
    "powf",
    0x4110_0000,
    F(0x3f00_0000),
    0x4040_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4010_0000,
    F(0x3fc0_0000),
    0x4058_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_0000,
    F(0xc040_0000),
    0x3e00_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x42a2_0000,
    F(0x3e80_0000),
    0x4040_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4040_0000,
    F(0x40a0_0000),
    0x4373_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4040_0000,
    F(0xbf80_0000),
    0x3eaa_aaaa,
    0b1111_0101,
  ),
  (
    "powf",
    0xc040_0000,
    F(0x4040_0000),
    0xc1d8_0000,
    0b0000_0000,
  ),
  // 3^k of at most p + 1 bits
  ("powi", 0x4040_0000, I(15), 0x4b5a_f26b, 0b0000_0000),
  // one more
  ("powi", 0x4040_0000, I(16), 0x4c24_35d0, 0b1000_0101),
  // negative base
  ("powi", 0xc040_0000, I(15), 0xcb5a_f26b, 0b0000_0000),
  // exact
  ("nth_root", 0x41d8_0000, I(3), 0x4040_0000, 0b0000_0000),
  // exact, negative
  ("nth_root", 0xc1d8_0000, I(3), 0xc040_0000, 0b0000_0000),
  // exact, negative degree
  ("nth_root", 0x4280_0000, I(-3), 0x3e80_0000, 0b0000_0000),
  // exact
  ("cbrt", 0xc17a_0000, N, 0xc020_0000, 0b0000_0000),
  ("compound", 0xbf00_0000, I(3), 0x3e00_0000, 0b0000_0000),
  // a power of two and a little
  ("compound", 0x5000_0000, I(1), 0x5000_0000, 0b1000_0101),
  // its inverse
  ("compound", 0x5000_0000, I(-1), 0x2eff_ffff, 0b0111_0101),
  // far inside the cutoff
  ("powf", 0x4040_0000, F(0x1), 0x3f80_0000, 0b1000_0101),
  (
    "powf",
    0x4040_0000,
    F(0x8000_0001),
    0x3f7f_ffff,
    0b0111_0101,
  ),
  (
    "nth_root",
    0x4040_0000,
    I(2147483647),
    0x3f80_0000,
    0b1000_0101,
  ),
  ("compound", 0x1, I(3), 0x3f80_0000, 0b1000_0101),
  // a square and a little, far above the precision
  ("compound", 0x5f00_0000, I(2), 0x7e80_0000, 0b1000_0101),
  // its inverse
  ("compound", 0x5f00_0000, I(-2), 0x7f_ffff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // 4p - 5.5 bits
  (
    "powf",
    0x3fef_ffff_ffff_fff8,
    F(0xbfcf_ffff_ffff_fffb),
    0x3ff0_0000_0000_0001,
    0b0000_0101,
  ),
  // its mirror
  (
    "powf",
    0x3ff0_0000_0000_0008,
    F(0xbfd0_0000_0000_0005),
    0x3fef_ffff_ffff_fffc,
    0b1000_0101,
  ),
  // 3p bits
  (
    "compound",
    0xbc9f_ffff_ffff_ffff,
    I(-1),
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  // hard
  (
    "compound",
    0x3caf_ffff_ffff_ffff,
    I(2),
    0x3ff0_0000_0000_0001,
    0b0111_0101,
  ),
  // exact or rational
  (
    "powf",
    0x4022_0000_0000_0000,
    F(0x3fe0_0000_0000_0000),
    0x4008_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4002_0000_0000_0000,
    F(0x3ff8_0000_0000_0000),
    0x400b_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_0000_0000_0000,
    F(0xc008_0000_0000_0000),
    0x3fc0_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4054_4000_0000_0000,
    F(0x3fd0_0000_0000_0000),
    0x4008_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4008_0000_0000_0000,
    F(0x4014_0000_0000_0000),
    0x406e_6000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4008_0000_0000_0000,
    F(0xbff0_0000_0000_0000),
    0x3fd5_5555_5555_5555,
    0b0000_0101,
  ),
  (
    "powf",
    0xc008_0000_0000_0000,
    F(0x4008_0000_0000_0000),
    0xc03b_0000_0000_0000,
    0b0000_0000,
  ),
  // 3^k of at most p + 1 bits
  (
    "powi",
    0x4008_0000_0000_0000,
    I(34),
    0x434d_9fe7_7988_1944,
    0b1001_0101,
  ),
  // one more
  (
    "powi",
    0x4008_0000_0000_0000,
    I(35),
    0x4366_37ed_9b26_12f3,
    0b0000_0101,
  ),
  // negative base
  (
    "powi",
    0xc008_0000_0000_0000,
    I(34),
    0x434d_9fe7_7988_1944,
    0b1001_0101,
  ),
  // exact
  (
    "nth_root",
    0x403b_0000_0000_0000,
    I(3),
    0x4008_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative
  (
    "nth_root",
    0xc03b_0000_0000_0000,
    I(3),
    0xc008_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative degree
  (
    "nth_root",
    0x4050_0000_0000_0000,
    I(-3),
    0x3fd0_0000_0000_0000,
    0b0000_0000,
  ),
  // exact
  (
    "cbrt",
    0xc02f_4000_0000_0000,
    N,
    0xc004_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "compound",
    0xbfe0_0000_0000_0000,
    I(3),
    0x3fc0_0000_0000_0000,
    0b0000_0000,
  ),
  // a power of two and a little
  (
    "compound",
    0x43d0_0000_0000_0000,
    I(1),
    0x43d0_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x43d0_0000_0000_0000,
    I(-1),
    0x3c0f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // far inside the cutoff
  (
    "powf",
    0x4008_0000_0000_0000,
    F(0x1),
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "powf",
    0x4008_0000_0000_0000,
    F(0x8000_0000_0000_0001),
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "nth_root",
    0x4008_0000_0000_0000,
    I(2147483647),
    0x3ff0_0000_0023_27d4,
    0b1111_0101,
  ),
  ("compound", 0x1, I(3), 0x3ff0_0000_0000_0000, 0b1000_0101),
  // a square and a little, far above the precision
  (
    "compound",
    0x5fe0_0000_0000_0000,
    I(2),
    0x7fd0_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x5fe0_0000_0000_0000,
    I(-2),
    0xf_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // 4p - 5.5 bits
  (
    "powf",
    0x3ffe_ffff_ffff_ffff_fff8,
    F(0xbffc_ffff_ffff_ffff_fffb),
    0x3fff_8000_0000_0000_0001,
    0b0000_0101,
  ),
  // its mirror
  (
    "powf",
    0x3fff_8000_0000_0000_0008,
    F(0xbffd_8000_0000_0000_0005),
    0x3ffe_ffff_ffff_ffff_fffc,
    0b1000_0101,
  ),
  // 3p bits
  (
    "compound",
    0xbfbe_ffff_ffff_ffff_ffff,
    I(-1),
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // hard
  (
    "compound",
    0x3fbf_ffff_ffff_ffff_ffff,
    I(2),
    0x3fff_8000_0000_0000_0001,
    0b0111_0101,
  ),
  // exact or rational
  (
    "powf",
    0x4002_9000_0000_0000_0000,
    F(0x3ffe_8000_0000_0000_0000),
    0x4000_c000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_9000_0000_0000_0000,
    F(0x3fff_c000_0000_0000_0000),
    0x4000_d800_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_8000_0000_0000_0000,
    F(0xc000_c000_0000_0000_0000),
    0x3ffc_8000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4005_a200_0000_0000_0000,
    F(0x3ffd_8000_0000_0000_0000),
    0x4000_c000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_c000_0000_0000_0000,
    F(0x4001_a000_0000_0000_0000),
    0x4006_f300_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_c000_0000_0000_0000,
    F(0xbfff_8000_0000_0000_0000),
    0x3ffd_aaaa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  (
    "powf",
    0xc000_c000_0000_0000_0000,
    F(0x4000_c000_0000_0000_0000),
    0xc003_d800_0000_0000_0000,
    0b0000_0000,
  ),
  // 3^k of at most p + 1 bits
  (
    "powi",
    0x4000_c000_0000_0000_0000,
    I(41),
    0x403f_fd15_0e7b_3daf_dc31,
    0b0101_0101,
  ),
  // one more
  (
    "powi",
    0x4000_c000_0000_0000_0000,
    I(42),
    0x4041_bdcf_cadc_6e43_e525,
    0b0000_0101,
  ),
  // negative base
  (
    "powi",
    0xc000_c000_0000_0000_0000,
    I(41),
    0xc03f_fd15_0e7b_3daf_dc31,
    0b0101_1001,
  ),
  // exact
  (
    "nth_root",
    0x4003_d800_0000_0000_0000,
    I(3),
    0x4000_c000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative
  (
    "nth_root",
    0xc003_d800_0000_0000_0000,
    I(3),
    0xc000_c000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative degree
  (
    "nth_root",
    0x4005_8000_0000_0000_0000,
    I(-3),
    0x3ffd_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact
  (
    "cbrt",
    0xc002_fa00_0000_0000_0000,
    N,
    0xc000_a000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "compound",
    0xbffe_8000_0000_0000_0000,
    I(3),
    0x3ffc_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // a power of two and a little
  (
    "compound",
    0x4048_8000_0000_0000_0000,
    I(1),
    0x4048_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x4048_8000_0000_0000_0000,
    I(-1),
    0x3fb5_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // far inside the cutoff
  (
    "powf",
    0x4000_c000_0000_0000_0000,
    F(0x1),
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "powf",
    0x4000_c000_0000_0000_0000,
    F(0x8000_0000_0000_0000_0001),
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "nth_root",
    0x4000_c000_0000_0000_0000,
    I(2147483647),
    0x3fff_8000_0001_193e_a7ae,
    0b1000_0101,
  ),
  (
    "compound",
    0x1,
    I(3),
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // a square and a little, far above the precision
  (
    "compound",
    0x5ffe_8000_0000_0000_0000,
    I(2),
    0x7ffd_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x5ffe_8000_0000_0000_0000,
    I(-2),
    0x7fff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // 4p - 5.5 bits
  (
    "powf",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fff8,
    F(0xbffc_ffff_ffff_ffff_ffff_ffff_ffff_fffb),
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0b0000_0101,
  ),
  // its mirror
  (
    "powf",
    0x3fff_0000_0000_0000_0000_0000_0000_0008,
    F(0xbffd_0000_0000_0000_0000_0000_0000_0005),
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffc,
    0b1000_0101,
  ),
  // 3p bits
  (
    "compound",
    0xbf8d_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    I(-1),
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // hard
  (
    "compound",
    0x3f8e_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    I(2),
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    0b0111_0101,
  ),
  // exact or rational
  (
    "powf",
    0x4002_2000_0000_0000_0000_0000_0000_0000,
    F(0x3ffe_0000_0000_0000_0000_0000_0000_0000),
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_2000_0000_0000_0000_0000_0000_0000,
    F(0x3fff_8000_0000_0000_0000_0000_0000_0000),
    0x4000_b000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_0000_0000_0000_0000_0000_0000_0000,
    F(0xc000_8000_0000_0000_0000_0000_0000_0000),
    0x3ffc_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4005_4400_0000_0000_0000_0000_0000_0000,
    F(0x3ffd_0000_0000_0000_0000_0000_0000_0000),
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0x4001_4000_0000_0000_0000_0000_0000_0000),
    0x4006_e600_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "powf",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0xbfff_0000_0000_0000_0000_0000_0000_0000),
    0x3ffd_5555_5555_5555_5555_5555_5555_5555,
    0b0000_0101,
  ),
  (
    "powf",
    0xc000_8000_0000_0000_0000_0000_0000_0000,
    F(0x4000_8000_0000_0000_0000_0000_0000_0000),
    0xc003_b000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // 3^k of at most p + 1 bits
  (
    "powi",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    I(71),
    0x406f_723e_caf7_ceb0_5f77_dd11_edb8_a78b,
    0b0000_0000,
  ),
  // one more
  (
    "powi",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    I(72),
    0x4071_15af_1839_db04_4799_e5cd_724a_7da8,
    0b1000_0101,
  ),
  // negative base
  (
    "powi",
    0xc000_8000_0000_0000_0000_0000_0000_0000,
    I(71),
    0xc06f_723e_caf7_ceb0_5f77_dd11_edb8_a78b,
    0b0000_0000,
  ),
  // exact
  (
    "nth_root",
    0x4003_b000_0000_0000_0000_0000_0000_0000,
    I(3),
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative
  (
    "nth_root",
    0xc003_b000_0000_0000_0000_0000_0000_0000,
    I(3),
    0xc000_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact, negative degree
  (
    "nth_root",
    0x4005_0000_0000_0000_0000_0000_0000_0000,
    I(-3),
    0x3ffd_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact
  (
    "cbrt",
    0xc002_f400_0000_0000_0000_0000_0000_0000,
    N,
    0xc000_4000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  (
    "compound",
    0xbffe_0000_0000_0000_0000_0000_0000_0000,
    I(3),
    0x3ffc_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // a power of two and a little
  (
    "compound",
    0x4079_0000_0000_0000_0000_0000_0000_0000,
    I(1),
    0x4079_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x4079_0000_0000_0000_0000_0000_0000_0000,
    I(-1),
    0x3f84_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // far inside the cutoff
  (
    "powf",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0x1),
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "powf",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0x8000_0000_0000_0000_0000_0000_0000_0001),
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "nth_root",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    I(2147483647),
    0x3fff_0000_0002_327d_4f5c_6f51_2882_0288,
    0b1111_0101,
  ),
  (
    "compound",
    0x1,
    I(3),
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // a square and a little, far above the precision
  (
    "compound",
    0x5ffe_0000_0000_0000_0000_0000_0000_0000,
    I(2),
    0x7ffd_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // its inverse
  (
    "compound",
    0x5ffe_0000_0000_0000_0000_0000_0000_0000,
    I(-2),
    0xffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];
