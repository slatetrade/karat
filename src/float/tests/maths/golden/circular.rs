//! The circular functions. Generated from MPFR 4.2.2: never edit a value.

use super::{Digests, Row, Second::None as N, Stream};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[
  ("sin", &[0x3e57_3213_0cfe_0c2d]),
  ("cos", &[0x5310_f902_7a69_51c5]),
  ("tan", &[0xc3fc_5931_ca27_987d]),
  ("sin_pi", &[0xc80d_de1d_4c21_75a5]),
  ("cos_pi", &[0x727c_039d_58fa_4685]),
  ("tan_pi", &[0x26c5_06a3_46f7_d241]),
];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[
  ("sin", &[0x708b_283a_7699_7757]),
  ("cos", &[0x69c0_2c0c_9fcd_c545]),
  ("tan", &[0xb9e7_97bd_bc37_5df3]),
  ("sin_pi", &[0x32a4_6e71_a861_3d41]),
  ("cos_pi", &[0x3419_1778_e76a_5e4d]),
  ("tan_pi", &[0x717b_23e1_53e2_3471]),
];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[
  (
    "sin",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xada7_28d1_7f37_bf95,
      0x194c_6302_032e_1e71,
      0x0e7e_cf00_37c5_8637,
      0x37c5_707e_7e6f_739e,
      0x877d_71c2_4195_7ac1,
      0x5f6d_9d12_8411_e6ed,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x48bc_02d2_447c_4815,
      0x4d47_1adf_79a6_bf99,
      0x48e3_193c_ab40_fe6b,
      0x8bf2_0112_2311_8766,
      0x06f5_c4be_6ce0_b8b5,
      0xf958_d5ed_83fc_d299,
    ],
  ),
  (
    "cos",
    &[
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x6771_0c82_3857_bc9b,
      0x3856_3c91_c42e_803a,
      0x5eb6_b66b_da69_d1de,
      0x2aa7_024a_58b1_8500,
      0x350c_7498_2514_3362,
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x6771_0c82_3857_bc9b,
      0x3856_3c91_c42e_803a,
      0x5eb6_b66b_da69_d1de,
      0x2aa7_024a_58b1_8500,
      0xe8e6_d615_1b3e_cf62,
    ],
  ),
  (
    "tan",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x21e4_6236_8221_9665,
      0x688e_859b_0cfd_c95d,
      0xabaa_4cc2_54bd_a151,
      0x2494_3cd7_b3fc_e8b5,
      0x16e3_9423_bc2a_59c1,
      0x4018_8be6_a3d0_7fd6,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x9c30_2a20_1ebe_a8e5,
      0x8b08_9f54_508a_2315,
      0xb26c_7548_567a_7545,
      0x783f_b1a8_f022_0bb1,
      0xd098_6b72_ad13_27e1,
      0xc802_ab51_90fb_581e,
    ],
  ),
  (
    "sin_pi",
    &[
      0x1231_eb62_56b2_e4f8,
      0x9e6b_15d1_418e_68c5,
      0xc0d0_602d_daa0_9b85,
      0x22e0_0689_fbb7_dd91,
      0x03d5_d459_88a3_e6ed,
      0xeb05_052e_a5b6_2325,
      0xeb05_052e_a5b6_2325,
      0xe39b_4f2f_a67a_6f25,
      0xea14_8462_45f1_1e98,
      0xa32e_3fea_0403_0fc5,
      0x5dcd_872b_ed69_d905,
      0xb079_0edf_102b_dda5,
      0xb2d3_fddc_ceaa_63ed,
      0x67d9_777d_45b6_2325,
      0x67d9_777d_45b6_2325,
      0x6773_7b25_d580_ba25,
    ],
  ),
  (
    "cos_pi",
    &[
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x531a_b268_ace8_9144,
      0x982d_3ec5_b1d3_9a2d,
      0xef78_6c2e_d794_2325,
      0xef78_6c2e_d794_2325,
      0x7374_f045_07c9_7f25,
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x531a_b268_ace8_9144,
      0x982d_3ec5_b1d3_9a2d,
      0xef78_6c2e_d794_2325,
      0xef78_6c2e_d794_2325,
      0x6bae_9ecf_0bcf_ca25,
    ],
  ),
  (
    "tan_pi",
    &[
      0x1231_eb62_56b2_e4f8,
      0x9e6b_15d1_418e_68c5,
      0xc0d0_602d_daa0_9b85,
      0x6a44_06a3_6381_b9a5,
      0x9cda_7650_0ec1_70dd,
      0xeb05_052e_a5b6_2325,
      0xeb05_052e_a5b6_2325,
      0xe39b_4f2f_a67a_6f25,
      0xea14_8462_45f1_1e98,
      0xa32e_3fea_0403_0fc5,
      0x5dcd_872b_ed69_d905,
      0x2d36_a7b6_66e6_ec85,
      0x00ad_95da_febe_ca5d,
      0x67d9_777d_45b6_2325,
      0x67d9_777d_45b6_2325,
      0x6773_7b25_d580_ba25,
    ],
  ),
];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[
  (
    "sin",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xb603_a841_62cd_1cb7,
      0x7e38_28f3_bacd_bea2,
      0xdf2d_4b02_215e_4e40,
      0x0cd2_67d8_4af3_9a8f,
      0xf949_c10b_9636_b4aa,
      0x9461_ff5c_e44e_63f0,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x5b79_159c_b0ff_5a87,
      0x1c6e_df8c_b436_a64a,
      0x9131_d933_47a6_ff58,
      0x7cd3_90d2_17e7_3247,
      0xf880_2f2e_e7e2_8326,
      0x0860_eccb_99ba_7458,
    ],
  ),
  (
    "cos",
    &[
      0x5df0_7702_473a_ef13,
      0x1957_252a_e94e_0325,
      0xb47e_e37f_b829_cd36,
      0xb94d_3775_161f_54b7,
      0x22c0_5be3_9fa8_7064,
      0x67e5_7353_0785_34c0,
      0x1e3b_5796_72f8_0cea,
      0x67c2_5ff5_c392_8de6,
      0x5df0_7702_473a_ef13,
      0x1957_252a_e94e_0325,
      0xb47e_e37f_b829_cd36,
      0xb94d_3775_161f_54b7,
      0x22c0_5be3_9fa8_7064,
      0x67e5_7353_0785_34c0,
      0x1e3b_5796_72f8_0cea,
      0x40df_c58b_ee8e_f3e6,
    ],
  ),
  (
    "tan",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x481c_ddd5_e957_1957,
      0x33a2_1475_23d3_6c32,
      0xb2cd_3ccf_92ab_1187,
      0x9323_987f_4115_7a7d,
      0x3155_fb14_db1c_53c8,
      0x926e_bc1e_fefe_b62d,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0xbb0f_f085_7b9b_e83b,
      0xd05f_abc6_88a4_a7da,
      0x9117_3076_e999_f2d3,
      0xc090_596e_59c6_ae89,
      0xd7cd_1ba5_9a47_a7a0,
      0x3b0b_41bb_6f52_66c5,
    ],
  ),
  (
    "sin_pi",
    &[
      0xa737_7bc7_65fd_0055,
      0x6613_5751_b57d_9f1e,
      0x3c72_75b5_53cc_4442,
      0x1745_a9d3_54fe_7c31,
      0x9d2c_b67a_bcdf_4e9d,
      0xcc64_40cd_641c_45a5,
      0xca42_d31c_ebfc_a325,
      0x4609_e58b_c356_0725,
      0xe3ab_93ff_eae6_0ba1,
      0x49bb_1154_ca6e_5a42,
      0x5ba2_518c_7d3a_88da,
      0x31ce_1340_3749_af65,
      0xafa1_5158_f7f2_8f1d,
      0x73d1_f6a6_984e_45a5,
      0xe94e_cd12_41fc_a325,
      0xc025_9209_2365_5925,
    ],
  ),
  (
    "cos_pi",
    &[
      0x5df0_7702_473a_ef13,
      0x38c3_61e2_91ab_490d,
      0xc3f0_9c9a_e3b5_538c,
      0x65ea_f9d1_7ace_008b,
      0xc995_1fe4_a827_65ad,
      0x4baf_7179_d99f_f9a5,
      0xc1a1_ec0b_83c9_a325,
      0x90f0_c6eb_0add_0725,
      0x5df0_7702_473a_ef13,
      0x38c3_61e2_91ab_490d,
      0xc3f0_9c9a_e3b5_538c,
      0x65ea_f9d1_7ace_008b,
      0xc995_1fe4_a827_65ad,
      0x4baf_7179_d99f_f9a5,
      0xc1a1_ec0b_83c9_a325,
      0xb6e0_a1ad_72ec_5925,
    ],
  ),
  (
    "tan_pi",
    &[
      0xbe55_f5ea_8a4d_e134,
      0x39a3_8af7_5ae7_ee8f,
      0x1913_cd73_5777_678a,
      0x0df9_f1c3_cd55_40c3,
      0x9ddb_2d55_5acd_9fdd,
      0xf5ba_c79e_7bcb_25a5,
      0x6319_2f68_03fc_a325,
      0x4609_e58b_c356_0725,
      0x3374_73a4_47d6_15c0,
      0x3b66_3908_c15a_ab53,
      0xbf23_2822_ed36_493e,
      0x6b73_76cc_772b_28d3,
      0x0d08_f8db_f6ca_b47d,
      0xc659_c19d_71e0_57a5,
      0x9c58_b824_d9fc_a325,
      0xc025_9209_2365_5925,
    ],
  ),
];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "sin",
    0x5ac9_ca3d_44c2_773c,
    &[-12, 127],
    0x0c15_588f_1290_1219,
  ),
  (
    "cos",
    0xe39a_4f3d_91bf_db51,
    &[-12, 127],
    0xb1e7_c198_9991_8683,
  ),
  (
    "tan",
    0x4192_313d_36b1_7ef9,
    &[-12, 127],
    0x4976_3351_5f68_2b37,
  ),
  (
    "sin_pi",
    0xa5bd_3e7d_26dd_bf86,
    &[-12, 22],
    0x5eee_b902_31f3_75f7,
  ),
  (
    "cos_pi",
    0xd3cf_3b47_97f3_9b05,
    &[-12, 22],
    0x1291_6a1f_7b51_785d,
  ),
  (
    "tan_pi",
    0x5118_cb4b_84e9_fc1d,
    &[-12, 22],
    0xd20f_8ff8_94fe_eccb,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "sin",
    0x7fd5_c469_9eae_351b,
    &[-26, 1023],
    0x5937_2913_2df7_bc5a,
  ),
  (
    "cos",
    0x0cf3_3769_ef52_d1b6,
    &[-26, 1023],
    0x622f_84ea_b2fb_3d0c,
  ),
  (
    "tan",
    0x78bc_9969_9b19_b97a,
    &[-26, 1023],
    0x1ff1_e099_4879_2481,
  ),
  (
    "sin_pi",
    0x5d6c_5b04_f8d6_b407,
    &[-26, 51],
    0xfc10_918f_1e17_2a8e,
  ),
  (
    "cos_pi",
    0x4461_183a_14ee_d098,
    &[-26, 51],
    0x9d15_9a66_57f3_6529,
  ),
  (
    "tan_pi",
    0x97a7_1a88_c3b9_845c,
    &[-26, 51],
    0xc816_7a3b_810d_aa57,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "sin",
    0xc4dd_be6f_abe0_f9dd,
    &[-32, 9000],
    0xee9c_0ec4_600e_f12c,
  ),
  (
    "cos",
    0x512f_596f_fbd8_740c,
    &[-32, 9000],
    0x13d3_3c78_bacc_f4bc,
  ),
  (
    "tan",
    0x996c_0f6f_933b_9fc8,
    &[-32, 9000],
    0x20b3_db6a_4928_3b60,
  ),
  (
    "sin_pi",
    0xf627_dc08_323c_1531,
    &[-32, 62],
    0xe5a5_c1ca_7646_7a4e,
  ),
  (
    "cos_pi",
    0x0d85_53d0_4129_0336,
    &[-32, 62],
    0xf8af_58e1_d1f3_d84d,
  ),
  (
    "tan_pi",
    0x17e6_90e7_df53_fc82,
    &[-32, 62],
    0xfaf9_7507_7e98_b8f8,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "sin",
    0x2b0e_5e31_cb0f_0cde,
    &[-56, 9000],
    0xbb3d_831c_aeb1_ad73,
  ),
  (
    "cos",
    0xb4c6_0b32_18d0_e307,
    &[-56, 9000],
    0xd495_c4c7_dc48_1b69,
  ),
  (
    "tan",
    0xed7e_6131_a7ed_6c87,
    &[-56, 9000],
    0x524b_4de7_dac2_62a0,
  ),
  (
    "sin_pi",
    0x4e89_fb81_de0a_4510,
    &[-56, 111],
    0x846a_1848_5d36_fb8a,
  ),
  (
    "cos_pi",
    0x55cc_5820_5ac3_deb3,
    &[-56, 111],
    0xec20_54e0_b273_1dcc,
  ),
  (
    "tan_pi",
    0x31a8_6eb9_55c0_b733,
    &[-56, 111],
    0x0129_225e_d162_1d84,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // hard
  ("cos", 0x3602, N, 0x3b71, 0b0000_0101),
  // the last argument of the cutoff
  ("sin", 0x23ff, N, 0x23fe, 0b1111_0101),
  // the first above it
  ("sin", 0x2400, N, 0x23ff, 0b0111_0101),
  // the least subnormal
  ("sin", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("tan", 0x23ff, N, 0x23ff, 0b0000_0101),
  // the first above it
  ("tan", 0x2400, N, 0x2400, 0b1000_0101),
  // the least subnormal
  ("tan", 0x8001, N, 0x8001, 0b0000_1001),
  // exact: 1
  ("tan_pi", 0x3400, N, 0x3c00, 0b0000_0000),
  // far inside the cutoff
  ("cos", 0x1, N, 0x3bff, 0b0111_0101),
  ("cos", 0x8001, N, 0x3bff, 0b0111_0101),
  ("cos_pi", 0x1, N, 0x3bff, 0b0111_0101),
  ("cos_pi", 0x8001, N, 0x3bff, 0b0111_0101),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  ("sin", 0x8001, N, 0x8000, 0b1111_1001),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  ("tan", 0x8001, N, 0x8001, 0b0000_1001),
  // the nearest to a multiple of pi/2
  ("sin", 0x598c, N, 0x3bff, 0b0111_0101),
  ("cos", 0x598c, N, 0x80fc, 0b1111_1001),
  ("tan", 0x598c, N, 0xfbff, 0b0111_1001),
  // MIN
  ("sin", 0xfbff, N, 0xbbcd, 0b0111_1001),
  // MAX
  ("cos", 0x7bff, N, 0xb30e, 0b1111_1001),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // hard
  ("cos", 0x3f42, N, 0x3f39, 0b0111_0101),
  // the last argument of the cutoff
  ("sin", 0x3d7f, N, 0x3d7e, 0b1111_0101),
  // the first above it
  ("sin", 0x3d80, N, 0x3d7f, 0b0111_0101),
  // the least subnormal
  ("sin", 0x8001, N, 0x8000, 0b1111_1001),
  // the last argument of the cutoff
  ("tan", 0x3d7f, N, 0x3d7f, 0b0000_0101),
  // the first above it
  ("tan", 0x3d80, N, 0x3d80, 0b1000_0101),
  // the least subnormal
  ("tan", 0x8001, N, 0x8001, 0b0000_1001),
  // exact: 1
  ("tan_pi", 0x3e80, N, 0x3f80, 0b0000_0000),
  // far inside the cutoff
  ("cos", 0x1, N, 0x3f7f, 0b0111_0101),
  ("cos", 0x8001, N, 0x3f7f, 0b0111_0101),
  ("cos_pi", 0x1, N, 0x3f7f, 0b0111_0101),
  ("cos_pi", 0x8001, N, 0x3f7f, 0b0111_0101),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  ("sin", 0x8001, N, 0x8000, 0b1111_1001),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  ("tan", 0x8001, N, 0x8001, 0b0000_1001),
  // the nearest to a multiple of pi/2
  ("sin", 0x6105, N, 0x3f7f, 0b0111_0101),
  ("cos", 0x6105, N, 0xb930, 0b1111_1001),
  ("tan", 0x6105, N, 0xc5b9, 0b0000_1001),
  // MIN
  ("sin", 0xff7f, N, 0x3f7c, 0b1111_0101),
  // MAX
  ("cos", 0x7f7f, N, 0x3e25, 0b0111_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // hard
  ("cos", 0x3b40_0002, N, 0x3f7f_ffb8, 0b1000_0101),
  // the last argument of the cutoff
  ("sin", 0x397f_ffff, N, 0x397f_fffe, 0b1111_0101),
  // the first above it
  ("sin", 0x3980_0000, N, 0x397f_ffff, 0b0111_0101),
  // the least subnormal
  ("sin", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  // the last argument of the cutoff
  ("tan", 0x397f_ffff, N, 0x397f_ffff, 0b0000_0101),
  // the first above it
  ("tan", 0x3980_0000, N, 0x3980_0000, 0b1000_0101),
  // the least subnormal
  ("tan", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  // exact: 1
  ("tan_pi", 0x3e80_0000, N, 0x3f80_0000, 0b0000_0000),
  // far inside the cutoff
  ("cos", 0x1, N, 0x3f7f_ffff, 0b0111_0101),
  ("cos", 0x8000_0001, N, 0x3f7f_ffff, 0b0111_0101),
  ("cos_pi", 0x1, N, 0x3f7f_ffff, 0b0111_0101),
  ("cos_pi", 0x8000_0001, N, 0x3f7f_ffff, 0b0111_0101),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  ("sin", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  ("tan", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  // the nearest to a multiple of pi/2
  ("sin", 0x6f79_be45, N, 0x3f7f_ffff, 0b0111_0101),
  ("cos", 0x6f79_be45, N, 0xb0dd_eea9, 0b0000_1001),
  ("tan", 0x6f79_be45, N, 0xce13_a60d, 0b0111_1001),
  // MIN
  ("sin", 0xff7f_ffff, N, 0x3f05_99b3, 0b0000_0101),
  // MAX
  ("cos", 0x7f7f_ffff, N, 0x3f5a_5f96, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // hard
  (
    "cos",
    0x3e88_0000_0000_0002,
    N,
    0x3fef_ffff_ffff_ff70,
    0b1000_0101,
  ),
  // the last argument of the cutoff
  (
    "sin",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "sin",
    0x3e40_0000_0000_0000,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "sin",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "tan",
    0x3e3f_ffff_ffff_ffff,
    N,
    0x3e3f_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "tan",
    0x3e40_0000_0000_0000,
    N,
    0x3e40_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "tan",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  // exact: 1
  (
    "tan_pi",
    0x3fd0_0000_0000_0000,
    N,
    0x3ff0_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  ("cos", 0x1, N, 0x3fef_ffff_ffff_ffff, 0b0111_0101),
  (
    "cos",
    0x8000_0000_0000_0001,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("cos_pi", 0x1, N, 0x3fef_ffff_ffff_ffff, 0b0111_0101),
  (
    "cos_pi",
    0x8000_0000_0000_0001,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  (
    "sin",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  (
    "tan",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  // the nearest to a multiple of pi/2
  (
    "sin",
    0x7506_ac5b_262c_a1ff,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cos",
    0x7506_ac5b_262c_a1ff,
    N,
    0xbc21_4ae7_2e6b_a22e,
    0b1111_1001,
  ),
  (
    "tan",
    0x7506_ac5b_262c_a1ff,
    N,
    0xc3bd_9ba9_a797_5635,
    0b0111_1001,
  ),
  // MIN
  (
    "sin",
    0xffef_ffff_ffff_ffff,
    N,
    0xbf74_52fc_98b3_4e96,
    0b1111_1001,
  ),
  // MAX
  (
    "cos",
    0x7fef_ffff_ffff_ffff,
    N,
    0xbfef_ffe6_2ecf_ab75,
    0b0000_1001,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // hard
  (
    "cos",
    0x3fe2_c000_0000_0000_0002,
    N,
    0x3ffe_ffff_ffff_ffff_ffb8,
    0b1000_0101,
  ),
  // the last argument of the cutoff
  (
    "sin",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "sin",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "sin",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "tan",
    0x3fde_ffff_ffff_ffff_ffff,
    N,
    0x3fde_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "tan",
    0x3fdf_8000_0000_0000_0000,
    N,
    0x3fdf_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "tan",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // exact: 1
  (
    "tan_pi",
    0x3ffd_8000_0000_0000_0000,
    N,
    0x3fff_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  ("cos", 0x1, N, 0x3ffe_ffff_ffff_ffff_ffff, 0b0111_0101),
  (
    "cos",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("cos_pi", 0x1, N, 0x3ffe_ffff_ffff_ffff_ffff, 0b0111_0101),
  (
    "cos_pi",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  (
    "sin",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  (
    "tan",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the nearest to a multiple of pi/2
  (
    "sin",
    0x6961_f28a_b665_2254_6ee1,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "cos",
    0x6961_f28a_b665_2254_6ee1,
    N,
    0xbfb3_b059_4425_8a46_3fae,
    0b1111_1001,
  ),
  (
    "tan",
    0x6961_f28a_b665_2254_6ee1,
    N,
    0x404a_b9d0_4d43_b965_fb2b,
    0b0111_0101,
  ),
  // MIN
  (
    "sin",
    0xfffe_ffff_ffff_ffff_ffff,
    N,
    0xbffe_fdfd_9d4b_6d0e_5f7b,
    0b0111_1001,
  ),
  // MAX
  (
    "cos",
    0x7ffe_ffff_ffff_ffff_ffff,
    N,
    0xbffc_800b_bd00_61d4_f542,
    0b1111_1001,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // hard
  (
    "cos",
    0x3fca_8000_0000_0000_0000_0000_0000_0009,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ff70,
    0b1000_0101,
  ),
  // the last argument of the cutoff
  (
    "sin",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1111_0101,
  ),
  // the first above it
  (
    "sin",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the least subnormal
  (
    "sin",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // the last argument of the cutoff
  (
    "tan",
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fc5_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // the first above it
  (
    "tan",
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fc6_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the least subnormal
  (
    "tan",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // exact: 1
  (
    "tan_pi",
    0x3ffd_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  (
    "cos",
    0x1,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cos",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cos_pi",
    0x1,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cos_pi",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("sin", 0x1, N, 0x0, 0b1111_0101),
  (
    "sin",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  ("tan", 0x1, N, 0x1, 0b0000_0101),
  (
    "tan",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  // the nearest to a multiple of pi/2
  (
    "sin",
    0x47ab_b19e_e7c3_29d7_d951_906d_1e11_b5cf,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "cos",
    0x47ab_b19e_e7c3_29d7_d951_906d_1e11_b5cf,
    N,
    0x3f83_ad1a_2037_cd78_20f7_4848_3f5d_39c3,
    0b0000_0101,
  ),
  (
    "tan",
    0x47ab_b19e_e7c3_29d7_d951_906d_1e11_b5cf,
    N,
    0x407a_3174_db69_ef9d_c235_8be4_f966_70d1,
    0b0000_0101,
  ),
  // MIN
  (
    "sin",
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbffe_e761_623d_b0b6_ffc8_7a22_04a2_b016,
    0b1111_1001,
  ),
  // MAX
  (
    "cos",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbffd_39b7_257e_d4a6_f0d9_7d1c_b93e_f07d,
    0b0111_1001,
  ),
];
