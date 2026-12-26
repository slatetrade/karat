//! The inverse circular functions. Generated from MPFR 4.2.2: never edit a value.

use super::{
  Digests, Row,
  Second::{Float as F, None as N},
  Stream,
};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[
  ("asin", &[0xc75e_5c9a_e3a4_dd09]),
  ("acos", &[0xb0cf_005b_328d_fb58]),
  ("atan", &[0x2f9c_cc57_6c66_e159]),
  ("asin_pi", &[0x1cb4_f8d9_ab91_d0bf]),
  ("acos_pi", &[0x5b5e_8f66_8a44_354b]),
  ("atan_pi", &[0xaf50_4129_e3f6_a95b]),
];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[
  ("asin", &[0xcbc2_2810_8a3a_f54d]),
  ("acos", &[0xf097_2de6_493f_ec57]),
  ("atan", &[0xc8b1_3d56_cc87_3709]),
  ("asin_pi", &[0xfdcc_6362_c7bc_db6f]),
  ("acos_pi", &[0x7e91_cced_a29a_7eb6]),
  ("atan_pi", &[0x7eaf_6702_c83b_c2a9]),
];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[
  (
    "asin",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x21e4_6236_8221_9665,
      0x7c62_8d23_8f0f_a02f,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xd1b8_702b_78c1_7f25,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x9c30_2a20_1ebe_a8e5,
      0x8147_18fc_4c02_9bab,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "acos",
    &[
      0x3842_9208_8734_2325,
      0x3842_9208_8734_2325,
      0x3842_9208_8734_2325,
      0x6af3_f71b_4cdc_f3de,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xd1b8_702b_78c1_7f25,
      0x3842_9208_8734_2325,
      0x3842_9208_8734_2325,
      0x3842_9208_8734_2325,
      0xd124_7b1e_a2e4_9d6a,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "atan",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xada7_28d1_7f37_bf95,
      0x509d_3457_6f43_018c,
      0xe7b9_15ce_52f2_4f97,
      0x3842_9208_8734_2325,
      0x3842_9208_8734_2325,
      0x0dc8_877b_0966_79e5,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x48bc_02d2_447c_4815,
      0x62c4_bd70_e168_28a0,
      0xbcb9_0759_6b02_2a73,
      0x5500_a74a_473d_e325,
      0x5500_a74a_473d_e325,
      0x8a3b_e25b_a0a8_f9c1,
    ],
  ),
  (
    "asin_pi",
    &[
      0x5d8f_7bc9_7482_2bcb,
      0xeafe_c33d_ec1e_7d15,
      0x87a2_d33d_d34b_43f5,
      0xd1da_df19_4b50_87be,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xd1b8_702b_78c1_7f25,
      0x434f_c28a_659d_ace7,
      0xb0f2_1503_3c7a_91f5,
      0xecea_429f_3955_2b95,
      0x6b71_fbd3_ac2b_3c52,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "acos_pi",
    &[
      0xeaea_5feb_08ef_37e1,
      0x5d6f_6323_697a_2325,
      0x5d6f_6323_697a_2325,
      0xbbd9_dfe6_3ad7_fc9f,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xd1b8_702b_78c1_7f25,
      0xfc67_5753_9c3e_0e2c,
      0x507c_be53_466a_2325,
      0x507c_be53_466a_2325,
      0x7328_a005_541c_00b6,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "atan_pi",
    &[
      0x5d8f_7bc9_7482_2bcb,
      0xeafe_c33d_ec1e_7d15,
      0x87a2_d33d_d34b_43f5,
      0x0bb5_d477_614b_f6b6,
      0x063c_befc_4308_d98e,
      0x5d6f_6323_697a_2325,
      0x5d6f_6323_697a_2325,
      0x7cd7_22a2_9c6c_4625,
      0x434f_c28a_659d_ace7,
      0xb0f2_1503_3c7a_91f5,
      0xecea_429f_3955_2b95,
      0x0bd2_13b1_d15b_fc2a,
      0x5d31_9d7c_ee0d_0116,
      0x6ec8_432b_a03e_2325,
      0x6ec8_432b_a03e_2325,
      0x3c08_f600_3115_5625,
    ],
  ),
];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[
  (
    "asin",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x7db6_e6d1_6de6_8604,
      0xe30c_b66e_7254_0769,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x68eb_8c9c_bfd2_0725,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0xd484_e63f_193a_527c,
      0x7d50_908c_11d5_47bd,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "acos",
    &[
      0x2c40_9273_edfe_f3f5,
      0x4c06_bb87_53f4_848e,
      0x895e_ec83_b039_4b75,
      0x4b03_27f1_f53b_6a3a,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x68eb_8c9c_bfd2_0725,
      0x7989_c4cc_f90e_6210,
      0x165c_2e83_ff3a_4bd8,
      0xffdd_87d4_8faf_fc4e,
      0xf305_9ffd_d85a_bfed,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "atan",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xfb60_75c0_6dff_01ab,
      0x663b_266d_bceb_218e,
      0x7b8d_b9f6_35d7_1568,
      0xeed9_7af3_8533_c7ac,
      0x177d_322f_6e43_7a6b,
      0x504b_6cc0_62ea_9988,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x8eb9_111a_e34c_b607,
      0x3282_c006_7727_a45e,
      0x73b5_1664_c4cb_20c4,
      0xc264_f8a5_9e38_5e14,
      0x1477_245b_c946_4fe3,
      0xa37c_c8a8_a826_82a4,
    ],
  ),
  (
    "asin_pi",
    &[
      0xe2ab_b5b7_f946_417e,
      0x7064_901c_1ffe_e34b,
      0xc816_a53a_2518_81a2,
      0xff05_2581_9ac5_3ced,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x68eb_8c9c_bfd2_0725,
      0x1a04_4ac4_515f_b43e,
      0x593f_90ed_5f24_051b,
      0xcb08_a5ee_3cf2_081a,
      0xd003_5d79_339e_1881,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "acos_pi",
    &[
      0xec83_4acd_db0a_f9b1,
      0x85c6_01b4_081d_42d7,
      0xa017_6dc2_fb0b_875a,
      0x1515_42f8_1d89_1abf,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x68eb_8c9c_bfd2_0725,
      0x6fa5_4608_b22a_7d5c,
      0x5529_8bf8_b7ba_ea9a,
      0xb163_f2cf_1021_16f3,
      0x0d65_9595_8c2d_c1f2,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "atan_pi",
    &[
      0xe2ab_b5b7_f946_417e,
      0x5f5c_dee1_966e_06ac,
      0x8d9a_d4c6_800c_ea1b,
      0xb623_b3f2_5e7a_b734,
      0x58a7_9415_7040_41f9,
      0x259a_fe1e_6c3d_4f52,
      0xc67f_01c8_a6a4_84ac,
      0x76e9_3d87_9d1c_15e5,
      0x1a04_4ac4_515f_b43e,
      0x516e_f558_9966_2594,
      0xf612_177a_d89b_9d5f,
      0x89f6_11f1_0dca_2aa0,
      0x4341_d2f1_6e4d_42a9,
      0xfe20_91e8_6161_ef26,
      0xf247_545b_936e_13dc,
      0xf77f_357b_9f6b_b7e5,
    ],
  ),
];

/// Every pair of encodings of `f8e4m3`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E4M3: &[Digests] = &[
  (
    "atan2",
    &[
      0xd94e_f064_9a45_c810,
      0x04c1_22e1_d680_0735,
      0xff85_8519_6a1d_aa0d,
      0xaa1e_295d_220d_2d28,
      0xfa99_8a09_e8d0_2eb3,
      0xfa5c_eac0_ae27_9512,
      0x4ef6_821d_94e4_1066,
      0x4683_db09_910a_d2dc,
      0x2f75_8126_d741_7c46,
      0x5b74_deca_8afe_0539,
      0x130e_dd8b_f60c_db0d,
      0x1b8f_61e5_3c51_5220,
      0x904a_cf6a_034e_0923,
      0x8292_c8f5_06bc_209a,
      0x1120_5b32_d940_3aa2,
      0x24a4_8c40_ee08_9a94,
    ],
  ),
  (
    "atan2_pi",
    &[
      0xaff9_eb23_4de3_4c9f,
      0x3c69_773f_d08e_87e0,
      0x3c2f_b3c6_1540_a76f,
      0x20ce_4342_9db8_4df5,
      0xe58e_bc81_114e_7132,
      0x5ab4_1815_ed95_9fe2,
      0x358e_447b_8679_5670,
      0xcfdf_0494_bc6d_803f,
      0xfc1d_ad46_d24e_684f,
      0xd42d_a7fb_795a_e214,
      0x7fbb_520f_78df_fb37,
      0x5b73_f3a4_0223_6229,
      0x5537_2acd_0a6c_0862,
      0xebc9_0881_757b_b97e,
      0x48d3_f681_dae0_9958,
      0x772e_cf2d_18d4_904b,
    ],
  ),
];

/// Every pair of encodings of `f8e5m2`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E5M2: &[Digests] = &[
  (
    "atan2",
    &[
      0x10c6_acfe_8105_f30c,
      0x7be7_0dd3_a30d_13d5,
      0x2171_e98a_e181_9125,
      0x7479_bb7e_cc52_3be8,
      0xc754_3647_bb9b_9180,
      0x89c3_b8c6_cd8d_c175,
      0xf328_44db_4740_5dd5,
      0x778c_e4dd_73df_cdda,
      0xf3d0_519c_1cc0_39f8,
      0x9598_5928_f296_ed8d,
      0xde49_1f9e_81d8_cf65,
      0xb848_933a_09a3_ee48,
      0xe9b2_8ecb_acfb_5ff0,
      0x60e2_cb99_70e7_244d,
      0x0590_b0d8_29b9_ec0d,
      0xda2f_a66f_e2ed_991a,
    ],
  ),
  (
    "atan2_pi",
    &[
      0x43d0_b901_7fd4_a5de,
      0x3f5f_33b3_4e09_777c,
      0x596d_2065_5319_29d5,
      0xef10_a888_46a9_6f16,
      0x69db_4177_bc0f_cf4b,
      0x79f9_7c23_96b6_85cd,
      0x8969_8638_ea65_b64d,
      0x19e0_a1e4_3dcf_1257,
      0x6edc_95e1_4f09_10ae,
      0xcf82_72de_3d84_fc68,
      0xfbd8_6ce9_04bf_5895,
      0x10a3_3f8f_084a_a94a,
      0xb118_4aee_0f27_67d3,
      0xefb6_2d27_7e10_6b61,
      0x7b75_f1c5_08fc_ae71,
      0x1c56_f87e_8f9c_4e37,
    ],
  ),
];

/// 1024 calls with operands of `f16`.
pub(in super::super) const STREAMS_F16: &[Stream] = &[
  (
    "atan2",
    0xdc34_41e9_a12e_b9a0,
    &[-5, 5, -5, 5],
    0x36b2_3cd5_f3f3_18a6,
  ),
  (
    "atan2_pi",
    0x4521_4d0c_d7ac_4f0a,
    &[-5, 5, -5, 5],
    0x58b2_fe06_fecf_96cf,
  ),
];

/// 1024 calls with operands of `bf16`.
pub(in super::super) const STREAMS_BF16: &[Stream] = &[
  (
    "atan2",
    0xa5f1_29f3_0e3a_0d20,
    &[-4, 4, -4, 4],
    0x93a8_108b_122b_e7c1,
  ),
  (
    "atan2_pi",
    0x8b5d_b810_4396_158a,
    &[-4, 4, -4, 4],
    0xef16_1c99_9e78_9a77,
  ),
];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "asin",
    0x725d_40b0_dc8c_aaa5,
    &[-12, 0],
    0x072c_1221_8f28_bd69,
  ),
  (
    "acos",
    0xe8a5_cbb0_8ecb_33a4,
    &[-12, 0],
    0xb012_0127_0d99_04b5,
  ),
  (
    "atan",
    0x4722_71b0_c416_5ca0,
    &[-12, 24],
    0x9ddd_2520_af14_7210,
  ),
  (
    "atan2",
    0xf5e3_c15d_31ff_4c16,
    &[-12, 12, -12, 12],
    0x06c1_f350_6050_7477,
  ),
  (
    "asin_pi",
    0x527c_7d91_1301_cc29,
    &[-12, 0],
    0x5c60_5c76_d963_117c,
  ),
  (
    "acos_pi",
    0x418d_e2c8_d40f_d39e,
    &[-12, 0],
    0x0324_b436_588c_94bf,
  ),
  (
    "atan_pi",
    0x252f_e943_1120_300a,
    &[-12, 24],
    0x4e3e_782f_1418_1287,
  ),
  (
    "atan2_pi",
    0x7831_d56a_ae5b_73b8,
    &[-12, 12, -12, 12],
    0x49ef_3d2b_ba48_1b2e,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "asin",
    0x4302_f50e_30aa_1778,
    &[-26, 0],
    0x717a_f093_a048_c9e9,
  ),
  (
    "acos",
    0xccc7_a20e_7e76_77fd,
    &[-26, 0],
    0xad4e_de5f_4f69_dc17,
  ),
  (
    "atan",
    0x6e74_e40e_494f_de4d,
    &[-26, 53],
    0x4c8b_a00d_4139_7d5e,
  ),
  (
    "atan2",
    0x007e_0346_92b7_11cd,
    &[-26, 26, -26, 26],
    0xc6f0_9f3a_a928_8dcf,
  ),
  (
    "asin_pi",
    0x4457_0a9a_c499_8a52,
    &[-26, 0],
    0xbafc_f49a_f2da_ab7f,
  ),
  (
    "acos_pi",
    0x4667_f6ec_7ed4_4b91,
    &[-26, 0],
    0xed86_c595_63fe_d28f,
  ),
  (
    "atan_pi",
    0x4f08_57d1_e1d4_07c1,
    &[-26, 53],
    0xb320_281c_48e0_2042,
  ),
  (
    "atan2_pi",
    0x8a48_642c_c75c_6e41,
    &[-26, 26, -26, 26],
    0x5b34_13e3_7a0f_a7af,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "asin",
    0xbd0b_f737_cf78_1336,
    &[-32, 0],
    0x244d_5de6_0030_51f0,
  ),
  (
    "acos",
    0x45e9_7438_1c7f_f40f,
    &[-32, 0],
    0x63d8_e487_2855_adb0,
  ),
  (
    "atan",
    0x7fb1_da37_ac83_cbef,
    &[-32, 64],
    0x8a5f_635d_a8ed_2fe1,
  ),
  (
    "atan2",
    0x7f01_a99a_23f3_6887,
    &[-32, 32, -32, 32],
    0x1031_8094_aaa6_8b14,
  ),
  (
    "asin_pi",
    0xe175_d1c7_df4e_9118,
    &[-32, 0],
    0x19fb_e05d_d39a_f73b,
  ),
  (
    "acos_pi",
    0x550a_3e08_b0cc_e1eb,
    &[-32, 0],
    0x628e_068a_ffc2_ebd2,
  ),
  (
    "atan_pi",
    0xd45c_5376_8cd8_f10b,
    &[-32, 64],
    0x1d20_489f_f1e7_1aa8,
  ),
  (
    "atan2_pi",
    0xda7d_78e8_81c8_0b33,
    &[-32, 32, -32, 32],
    0xeeb6_c665_501a_4f67,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "asin",
    0x81c6_cb13_53b4_94eb,
    &[-56, 0],
    0x80cf_4e60_2db7_530a,
  ),
  (
    "acos",
    0xf801_3e13_05e6_b7c6,
    &[-56, 0],
    0xa1ee_fff0_afcb_e583,
  ),
  (
    "atan",
    0x79d4_a013_4f68_288a,
    &[-56, 113],
    0x1e66_2483_98cc_a8ec,
  ),
  (
    "atan2",
    0x6c74_b8cf_edfd_30a8,
    &[-56, 56, -56, 56],
    0x9fa5_1421_07d9_c3cf,
  ),
  (
    "asin_pi",
    0x06a9_723b_130b_2d77,
    &[-56, 0],
    0x75fb_d104_6dc6_a669,
  ),
  (
    "acos_pi",
    0x0868_4e9d_e912_5188,
    &[-56, 0],
    0x50c7_e646_fd29_5a10,
  ),
  (
    "atan_pi",
    0xbdaf_eb4f_8e62_c68c,
    &[-56, 113],
    0x0b73_3737_22ee_df28,
  ),
  (
    "atan2_pi",
    0xf679_9940_39c4_20a2,
    &[-56, 56, -56, 56],
    0xfe7b_ee21_05a0_92cf,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // 3p - 4 bits
  ("atan2", 0x637e, F(0x6f74), 0x2fff, 0b0111_0101),
  // the quotient and a little less
  ("atan2", 0x30, F(0x3c00), 0x2f, 0b0111_0101),
  // a rational quotient
  ("atan2", 0x10, F(0x4200), 0x5, 0b0000_0101),
  // 3/4
  ("atan2_pi", 0x4200, F(0xc200), 0x3a00, 0b0000_0000),
  // the last argument of the cutoff
  ("asin", 0x23ff, N, 0x23ff, 0b0000_0101),
  // the first above it
  ("asin", 0x2400, N, 0x2400, 0b1000_0101),
  // the least subnormal
  ("asin", 0x8001, N, 0x8001, 0b0000_1001),
  // the last argument of the cutoff
  ("atan", 0x23ff, N, 0x23fe, 0b1111_0101),
  // the first above it
  ("atan", 0x2400, N, 0x23ff, 0b0111_0101),
  // the least subnormal
  ("atan", 0x8001, N, 0x8000, 0b1111_1001),
  // the cutoff
  ("atan_pi", 0x6c00, N, 0x37ff, 0b0111_0101),
  // below it
  ("atan_pi", 0x6bff, N, 0x37ff, 0b0111_0101),
  // 2/3
  ("acos_pi", 0xb800, N, 0x3955, 0b0000_0101),
  // far inside the cutoff
  ("acos_pi", 0x1, N, 0x37ff, 0b0111_0101),
  ("acos_pi", 0x8001, N, 0x3800, 0b1000_0101),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  ("asin", 0x8001, N, 0x8001, 0b0000_1001),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  ("atan", 0x8001, N, 0x8000, 0b1111_1001),
  ("atan_pi", 0x7bff, N, 0x37ff, 0b0111_0101),
  // an underflow
  ("atan2", 0x1, F(0x7bff), 0x0, 0b1000_0101),
  // pi less nothing visible
  ("atan2", 0x1, F(0xfbff), 0x4248, 0b1000_0101),
  // a quotient of p bits, far inside
  ("atan2", 0x3, F(0x3c00), 0x2, 0b1111_0101),
  // far inside the cutoff
  ("atan2_pi", 0x1, F(0xfbff), 0x3bff, 0b0111_0101),
  ("atan2_pi", 0x7bff, F(0x8001), 0x3800, 0b1000_0101),
  ("atan2_pi", 0x7bff, F(0x1), 0x37ff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // 3p - 4 bits
  ("atan2", 0x426c, F(0x42d8), 0x3eff, 0b0111_0101),
  // the quotient and a little less
  ("atan2", 0x37c0, F(0x3f80), 0x37bf, 0b0111_0101),
  // a rational quotient
  ("atan2", 0x3700, F(0x4040), 0x362a, 0b1111_0101),
  // 3/4
  ("atan2_pi", 0x4040, F(0xc040), 0x3f40, 0b0000_0000),
  // -1 and a little
  ("atan2_pi", 0xbf80, F(0xc800), 0xbf7f, 0b0111_1001),
  // the last argument of the cutoff
  ("asin", 0x3d7f, N, 0x3d7f, 0b0000_0101),
  // the first above it
  ("asin", 0x3d80, N, 0x3d80, 0b1000_0101),
  // the least subnormal
  ("asin", 0x8001, N, 0x8001, 0b0000_1001),
  // the last argument of the cutoff
  ("atan", 0x3d7f, N, 0x3d7e, 0b1111_0101),
  // the first above it
  ("atan", 0x3d80, N, 0x3d7f, 0b0111_0101),
  // the least subnormal
  ("atan", 0x8001, N, 0x8000, 0b1111_1001),
  // the cutoff
  ("atan_pi", 0x4400, N, 0x3eff, 0b0111_0101),
  // below it
  ("atan_pi", 0x43ff, N, 0x3eff, 0b0111_0101),
  // 2/3
  ("acos_pi", 0xbf00, N, 0x3f2a, 0b1111_0101),
  // far inside the cutoff
  ("acos_pi", 0x1, N, 0x3eff, 0b0111_0101),
  ("acos_pi", 0x8001, N, 0x3f00, 0b1000_0101),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  ("asin", 0x8001, N, 0x8001, 0b0000_1001),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  ("atan", 0x8001, N, 0x8000, 0b1111_1001),
  ("atan_pi", 0x7f7f, N, 0x3eff, 0b0111_0101),
  // an underflow
  ("atan2", 0x1, F(0x7f7f), 0x0, 0b1000_0101),
  // pi less nothing visible
  ("atan2", 0x1, F(0xff7f), 0x4049, 0b0000_0101),
  // a quotient of p bits, far inside
  ("atan2", 0x3, F(0x3f80), 0x2, 0b1111_0101),
  // far inside the cutoff
  ("atan2_pi", 0x1, F(0xff7f), 0x3f7f, 0b0111_0101),
  ("atan2_pi", 0x7f7f, F(0x8001), 0x3f00, 0b1000_0101),
  ("atan2_pi", 0x7f7f, F(0x1), 0x3eff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // 3p - 4 bits
  (
    "atan2",
    0x4a6f_fffc,
    F(0x4eef_ffe8),
    0x3aff_ffff,
    0b0111_0101,
  ),
  // the quotient and a little less
  (
    "atan2",
    0x2fc0_0000,
    F(0x3f80_0000),
    0x2fbf_ffff,
    0b0111_0101,
  ),
  // a rational quotient
  (
    "atan2",
    0x2f00_0000,
    F(0x4040_0000),
    0x2e2a_aaaa,
    0b1111_0101,
  ),
  // 3/4
  (
    "atan2_pi",
    0x4040_0000,
    F(0xc040_0000),
    0x3f40_0000,
    0b0000_0000,
  ),
  // -1 and a little
  (
    "atan2_pi",
    0xbf80_0000,
    F(0xd000_0000),
    0xbf7f_ffff,
    0b0111_1001,
  ),
  // the last argument of the cutoff
  ("asin", 0x397f_ffff, N, 0x397f_ffff, 0b0000_0101),
  // the first above it
  ("asin", 0x3980_0000, N, 0x3980_0000, 0b1000_0101),
  // the least subnormal
  ("asin", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  // the last argument of the cutoff
  ("atan", 0x397f_ffff, N, 0x397f_fffe, 0b1111_0101),
  // the first above it
  ("atan", 0x3980_0000, N, 0x397f_ffff, 0b0111_0101),
  // the least subnormal
  ("atan", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  // the cutoff
  ("atan_pi", 0x4c00_0000, N, 0x3eff_ffff, 0b0111_0101),
  // below it
  ("atan_pi", 0x4bff_ffff, N, 0x3eff_ffff, 0b0111_0101),
  // 2/3
  ("acos_pi", 0xbf00_0000, N, 0x3f2a_aaaa, 0b1111_0101),
  // far inside the cutoff
  ("acos_pi", 0x1, N, 0x3eff_ffff, 0b0111_0101),
  ("acos_pi", 0x8000_0001, N, 0x3f00_0000, 0b1000_0101),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  ("asin", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  ("atan", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  ("atan_pi", 0x7f7f_ffff, N, 0x3eff_ffff, 0b0111_0101),
  // an underflow
  ("atan2", 0x1, F(0x7f7f_ffff), 0x0, 0b1000_0101),
  // pi less nothing visible
  ("atan2", 0x1, F(0xff7f_ffff), 0x4049_0fda, 0b1111_0101),
  // a quotient of p bits, far inside
  ("atan2", 0x3, F(0x3f80_0000), 0x2, 0b1111_0101),
  // far inside the cutoff
  ("atan2_pi", 0x1, F(0xff7f_ffff), 0x3f7f_ffff, 0b0111_0101),
  (
    "atan2_pi",
    0x7f7f_ffff,
    F(0x8000_0001),
    0x3f00_0000,
    0b1000_0101,
  ),
  ("atan2_pi", 0x7f7f_ffff, F(0x1), 0x3eff_ffff, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // 3p - 4 bits
  (
    "atan2",
    0x432d_ffff_ffff_fffe,
    F(0x44ad_ffff_ffff_fff4),
    0x3e6f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the quotient and a little less
  (
    "atan2",
    0x3c28_0000_0000_0000,
    F(0x3ff0_0000_0000_0000),
    0x3c27_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // a rational quotient
  (
    "atan2",
    0x3c10_0000_0000_0000,
    F(0x4008_0000_0000_0000),
    0x3bf5_5555_5555_5555,
    0b0000_0101,
  ),
  // 3/4
  (
    "atan2_pi",
    0x4008_0000_0000_0000,
    F(0xc008_0000_0000_0000),
    0x3fe8_0000_0000_0000,
    0b0000_0000,
  ),
  // -1 and a little
  (
    "atan2_pi",
    0xbff0_0000_0000_0000,
    F(0xc3d0_0000_0000_0000),
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // the last argument of the cutoff
  (
    "asin",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "asin",
    0x3e40_0000_0000_0000,
    N,
    0x3e40_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "asin",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "atan",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "atan",
    0x3e40_0000_0000_0000,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "atan",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  // the cutoff
  (
    "atan_pi",
    0x4350_0000_0000_0000,
    N,
    0x3fdf_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // below it
  (
    "atan_pi",
    0x434f_ffff_ffff_ffff,
    N,
    0x3fdf_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2/3
  (
    "acos_pi",
    0xbfe0_0000_0000_0000,
    N,
    0x3fe5_5555_5555_5555,
    0b0000_0101,
  ),
  // far inside the cutoff
  ("acos_pi", 0x1, N, 0x3fdf_ffff_ffff_ffff, 0b0111_0101),
  (
    "acos_pi",
    0x8000_0000_0000_0001,
    N,
    0x3fe0_0000_0000_0000,
    0b1000_0101,
  ),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  (
    "asin",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  (
    "atan",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "atan_pi",
    0x7fef_ffff_ffff_ffff,
    N,
    0x3fdf_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // an underflow
  ("atan2", 0x1, F(0x7fef_ffff_ffff_ffff), 0x0, 0b1000_0101),
  // pi less nothing visible
  (
    "atan2",
    0x1,
    F(0xffef_ffff_ffff_ffff),
    0x4009_21fb_5444_2d18,
    0b1000_0101,
  ),
  // a quotient of p bits, far inside
  ("atan2", 0x3, F(0x3ff0_0000_0000_0000), 0x2, 0b1111_0101),
  // far inside the cutoff
  (
    "atan2_pi",
    0x1,
    F(0xffef_ffff_ffff_ffff),
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "atan2_pi",
    0x7fef_ffff_ffff_ffff,
    F(0x8000_0000_0000_0001),
    0x3fe0_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "atan2_pi",
    0x7fef_ffff_ffff_ffff,
    F(0x1),
    0x3fdf_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // 3p - 4 bits
  (
    "atan2",
    0x403c_efff_ffff_ffff_fffc,
    F(0x4059_efff_ffff_ffff_ffe8),
    0x3fe1_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the quotient and a little less
  (
    "atan2",
    0x3fb7_c000_0000_0000_0000,
    F(0x3fff_8000_0000_0000_0000),
    0x3fb7_bfff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // a rational quotient
  (
    "atan2",
    0x3fb6_8000_0000_0000_0000,
    F(0x4000_c000_0000_0000_0000),
    0x3fb4_aaaa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  // 3/4
  (
    "atan2_pi",
    0x4000_c000_0000_0000_0000,
    F(0xc000_c000_0000_0000_0000),
    0x3ffe_c000_0000_0000_0000,
    0b0000_0000,
  ),
  // -1 and a little
  (
    "atan2_pi",
    0xbfff_8000_0000_0000_0000,
    F(0xc048_8000_0000_0000_0000),
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // the last argument of the cutoff
  (
    "asin",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "asin",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fdf_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "asin",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "atan",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "atan",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "atan",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the cutoff
  (
    "atan_pi",
    0x4040_8000_0000_0000_0000,
    N,
    0x3ffd_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // below it
  (
    "atan_pi",
    0x403f_ffff_ffff_ffff_ffff,
    N,
    0x3ffd_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2/3
  (
    "acos_pi",
    0xbffe_8000_0000_0000_0000,
    N,
    0x3ffe_aaaa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  // far inside the cutoff
  ("acos_pi", 0x1, N, 0x3ffd_ffff_ffff_ffff_ffff, 0b0111_0101),
  (
    "acos_pi",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_8000_0000_0000_0000,
    0b1000_0101,
  ),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  (
    "asin",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  (
    "atan",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "atan_pi",
    0x7ffe_ffff_ffff_ffff_ffff,
    N,
    0x3ffd_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // an underflow
  (
    "atan2",
    0x1,
    F(0x7ffe_ffff_ffff_ffff_ffff),
    0x0,
    0b1000_0101,
  ),
  // pi less nothing visible
  (
    "atan2",
    0x1,
    F(0xfffe_ffff_ffff_ffff_ffff),
    0x4000_c90f_daa2_2168_c234,
    0b1111_0101,
  ),
  // a quotient of p bits, far inside
  (
    "atan2",
    0x3,
    F(0x3fff_8000_0000_0000_0000),
    0x2,
    0b1111_0101,
  ),
  // far inside the cutoff
  (
    "atan2_pi",
    0x1,
    F(0xfffe_ffff_ffff_ffff_ffff),
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "atan2_pi",
    0x7ffe_ffff_ffff_ffff_ffff,
    F(0x8000_0000_0000_0000_0001),
    0x3ffe_8000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "atan2_pi",
    0x7ffe_ffff_ffff_ffff_ffff,
    F(0x1),
    0x3ffd_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // 3p - 4 bits
  (
    "atan2",
    0x406e_dfff_ffff_ffff_ffff_ffff_ffff_fffe,
    F(0x40a4_dfff_ffff_ffff_ffff_ffff_ffff_fff4),
    0x3fc8_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the quotient and a little less
  (
    "atan2",
    0x3f86_8000_0000_0000_0000_0000_0000_0000,
    F(0x3fff_0000_0000_0000_0000_0000_0000_0000),
    0x3f86_7fff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // a rational quotient
  (
    "atan2",
    0x3f85_0000_0000_0000_0000_0000_0000_0000,
    F(0x4000_8000_0000_0000_0000_0000_0000_0000),
    0x3f83_5555_5555_5555_5555_5555_5555_5555,
    0b0000_0101,
  ),
  // 3/4
  (
    "atan2_pi",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0xc000_8000_0000_0000_0000_0000_0000_0000),
    0x3ffe_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // -1 and a little
  (
    "atan2_pi",
    0xbfff_0000_0000_0000_0000_0000_0000_0000,
    F(0xc079_0000_0000_0000_0000_0000_0000_0000),
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // the last argument of the cutoff
  (
    "asin",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "asin",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "asin",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the last argument of the cutoff
  (
    "atan",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "atan",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "atan",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the cutoff
  (
    "atan_pi",
    0x4071_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3ffd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // below it
  (
    "atan_pi",
    0x4070_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3ffd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2/3
  (
    "acos_pi",
    0xbffe_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3ffe_5555_5555_5555_5555_5555_5555_5555,
    0b0000_0101,
  ),
  // far inside the cutoff
  (
    "acos_pi",
    0x1,
    N,
    0x3ffd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "acos_pi",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  ("asin", 0x1, N, 0x1, 0b0000_0101),
  (
    "asin",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  ("atan", 0x1, N, 0x0, 0b1111_0101),
  (
    "atan",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "atan_pi",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3ffd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // an underflow
  (
    "atan2",
    0x1,
    F(0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff),
    0x0,
    0b1000_0101,
  ),
  // pi less nothing visible
  (
    "atan2",
    0x1,
    F(0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff),
    0x4000_921f_b544_42d1_8469_898c_c517_01b8,
    0b1000_0101,
  ),
  // a quotient of p bits, far inside
  (
    "atan2",
    0x3,
    F(0x3fff_0000_0000_0000_0000_0000_0000_0000),
    0x2,
    0b1111_0101,
  ),
  // far inside the cutoff
  (
    "atan2_pi",
    0x1,
    F(0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff),
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "atan2_pi",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    F(0x8000_0000_0000_0000_0000_0000_0000_0001),
    0x3ffe_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "atan2_pi",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    F(0x1),
    0x3ffd_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];
