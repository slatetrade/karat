//! The logarithms. Generated from MPFR 4.2.2: never edit a value.

use super::{
  Digests, Row,
  Second::{Float as F, None as N},
  Stream,
};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[
  ("ln", &[0x736e_e286_b198_d9df]),
  ("log2", &[0x0cd8_34f3_c6a9_d71f]),
  ("log10", &[0x23f2_2f2e_7141_140d]),
  ("ln_1p", &[0xbe88_2422_ea4a_6f2f]),
  ("log2_1p", &[0xc92b_92cd_a675_e1a1]),
  ("log10_1p", &[0xed66_ef35_00ca_45de]),
];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[
  ("ln", &[0x9da1_0543_eb54_acc0]),
  ("log2", &[0xa49d_dedf_d333_d0a0]),
  ("log10", &[0xcd74_90d0_cbea_18fb]),
  ("ln_1p", &[0x1138_77f3_87d9_e21b]),
  ("log2_1p", &[0x401b_b493_8c60_9757]),
  ("log10_1p", &[0x824b_1e5a_e766_86d2]),
];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[
  (
    "ln",
    &[
      0x7b80_9088_b62b_627e,
      0x8655_4499_5db1_44db,
      0xbd92_853f_9b40_be87,
      0x01cd_4e95_3854_eb63,
      0x813e_2c45_ac1b_7ca4,
      0x0bcd_99e9_7d98_aa15,
      0x5248_d9ae_ce1b_af04,
      0x9657_5e54_fdbc_7040,
      0x89ff_cc36_f97e_b525,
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
    "log2",
    &[
      0x63e2_ef26_645e_4937,
      0x885f_ab96_5ffd_e33b,
      0xdad9_dfe7_284d_cb86,
      0x0e55_b9f1_6bbd_85bf,
      0x569b_cfef_21ea_2428,
      0x7d73_a629_8e45_99ab,
      0x821c_adde_247c_c625,
      0x2948_26c0_6091_88ad,
      0x89ff_cc36_f97e_b525,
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
    "log10",
    &[
      0x8e74_841b_15ec_e636,
      0x937f_52a0_2567_d367,
      0x42f7_68d8_6582_8377,
      0x70c7_1c19_dc62_967e,
      0x3180_ff91_f508_2dd8,
      0xb597_f20f_d925_c873,
      0x205b_0a18_dd3c_3084,
      0x10f9_d643_7dec_dbbb,
      0x89ff_cc36_f97e_b525,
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
    "ln_1p",
    &[
      0x4b44_26f5_4247_d6d3,
      0xab51_6ef0_ba2a_4175,
      0xada7_28d1_7f37_bf95,
      0x7e08_24fc_d002_be4b,
      0x2a42_a0cf_1eb0_3bd0,
      0x0bcd_99e9_7d98_aa15,
      0x5248_d9ae_ce1b_af04,
      0x9657_5e54_fdbc_7040,
      0x99f8_3830_20bd_4cc4,
      0x551a_9930_bc36_12a5,
      0x9c30_2a20_1ebe_a8e5,
      0x9cd8_c10c_f13e_4c16,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "log2_1p",
    &[
      0x923a_e846_74e1_de73,
      0x37b3_a6b8_4434_9745,
      0xa8d6_e2e8_6cdc_6085,
      0x7ae0_4267_f63c_ee85,
      0x17be_4d08_3bd3_94a1,
      0xaeba_8212_a2b4_1c2b,
      0xa62b_ac01_52ff_92a5,
      0x75e0_0d91_fa6a_0188,
      0xe4e5_4294_f8b6_fa5b,
      0x4456_28e7_e150_24a5,
      0xd2b3_020d_4062_6225,
      0x214e_0b06_25e9_e715,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0x1ad3_b990_d894_2325,
      0xc9f2_1eb5_7cc7_ca25,
    ],
  ),
  (
    "log10_1p",
    &[
      0xb5e5_bc5c_fd28_afa7,
      0x330c_ebcf_bc79_7dc5,
      0x1aec_85fd_e4fd_18c5,
      0x0495_6f1c_7880_48ad,
      0x4df4_eec3_6e67_4d9f,
      0xb597_f20f_d925_c873,
      0x205b_0a18_dd3c_3084,
      0x10f9_d643_7dec_dbbb,
      0x4abe_ecfc_5c22_541f,
      0xdf6e_ef23_1c1e_5a05,
      0x67ce_e98d_0f51_f585,
      0xcedb_7763_9c11_06b4,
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
    "ln",
    &[
      0xc2d3_341c_9d0c_00f5,
      0x6339_90b3_f9f9_a036,
      0x41bc_2af7_16a1_56a1,
      0x6709_0f92_38f0_4f37,
      0xd66b_4ee4_6774_fedb,
      0xe668_8805_ab00_7aa0,
      0x296e_d56c_a1ac_20cd,
      0x8c55_e98e_39f0_4d60,
      0xb3d4_d719_2476_6365,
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
    "log2",
    &[
      0xfac8_f04c_0874_e1ef,
      0xb369_1c25_c6de_57ad,
      0x65da_5133_edda_cae8,
      0x3904_63b0_6443_2ede,
      0xfc50_e116_4865_3974,
      0xb79b_b418_85be_f626,
      0x8ee1_c6bc_fc6c_3fbf,
      0x5eb1_4b39_c171_5e00,
      0xb3d4_d719_2476_6365,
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
    "log10",
    &[
      0xadcc_aa68_10f2_aaa8,
      0x5f94_89d1_c8f8_40d5,
      0xb0e5_7e70_8703_2fdc,
      0x8b00_a2b6_270a_7be7,
      0xaebb_cbaa_e699_898d,
      0x1633_dbb1_bd0b_85e8,
      0xf17b_745c_a419_f750,
      0x8697_b8ac_2fd6_fb4f,
      0xb3d4_d719_2476_6365,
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
    "ln_1p",
    &[
      0x4b44_26f5_4247_d6d3,
      0xade0_c311_e5db_98ab,
      0x61e4_75fd_3e96_1f05,
      0x7051_5eb4_3d99_bc7a,
      0x24c0_4199_e0b2_2a41,
      0xba1c_0608_d2b2_a830,
      0x7231_d71a_24e0_c0e6,
      0x009c_9bf9_0eeb_8b8f,
      0x99f8_3830_20bd_4cc4,
      0x8f31_342d_1f46_7063,
      0xdb68_1627_4a6c_9088,
      0x2fe2_7e19_a5b3_4bbc,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "log2_1p",
    &[
      0x0900_7849_4016_5ba5,
      0x2786_c1bf_9edb_4ff7,
      0x42fc_f749_f207_ab26,
      0xac0d_2045_fff6_7d34,
      0x97cc_aa94_8c62_096b,
      0xdbe1_427b_a419_beb8,
      0x1bd6_fefb_0c9e_1d00,
      0x66f0_3352_b504_c3c9,
      0x11b5_df8c_77ec_53b9,
      0x95eb_0ef5_35b7_feb5,
      0xa401_8fdd_8a31_2175,
      0xc37c_7109_7d77_6cc2,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
  (
    "log10_1p",
    &[
      0x8f43_5230_d356_4bb9,
      0xb584_d3cd_9aa4_8f71,
      0x1fa6_b2b5_f095_67b6,
      0x431e_1903_2458_43aa,
      0x971e_7c09_3a47_ee91,
      0x5596_b857_30bf_d8bb,
      0xd969_a302_c7df_db89,
      0x1cc9_b6c2_5dea_2667,
      0x6afb_051f_016e_783a,
      0x8eda_a193_1635_33d9,
      0xa65d_ce69_c2fc_91b3,
      0x3db8_8a44_6deb_5db8,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0xf660_46f2_a106_2325,
      0x8edb_675f_27e1_5925,
    ],
  ),
];

/// Every pair of encodings of `f8e4m3`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E4M3: &[Digests] = &[(
  "log",
  &[
    0x93ff_d7a4_c0b3_9a2e,
    0x05f8_d1e1_f0de_a245,
    0x5237_8757_012c_0bc4,
    0xc26e_e4bc_2081_c8a9,
    0x4d36_f934_695f_d9b1,
    0x7963_bce7_ef87_9eeb,
    0x2514_c6bb_bfa4_8037,
    0xca75_a2b2_7269_c58b,
    0x0f9d_4ce1_eb46_4d25,
    0x8a13_1c77_a9a6_d325,
    0x8a13_1c77_a9a6_d325,
    0x8a13_1c77_a9a6_d325,
    0x8a13_1c77_a9a6_d325,
    0x8a13_1c77_a9a6_d325,
    0x8a13_1c77_a9a6_d325,
    0xc779_8dc5_c141_7025,
  ],
)];

/// Every pair of encodings of `f8e5m2`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E5M2: &[Digests] = &[(
  "log",
  &[
    0xd9fb_d7d1_6012_f516,
    0xe7d3_492c_433f_8a80,
    0x8d89_bebe_579d_def6,
    0x9991_f906_5016_aecc,
    0xafd2_cd64_fb0d_cdce,
    0xbdc4_7358_3718_7588,
    0x994a_e215_76eb_afd7,
    0x6a44_05e8_5b8f_acb0,
    0x65cc_8670_d0f2_c945,
    0x3cba_98af_440b_7525,
    0x3cba_98af_440b_7525,
    0x3cba_98af_440b_7525,
    0x3cba_98af_440b_7525,
    0x3cba_98af_440b_7525,
    0x3cba_98af_440b_7525,
    0x0977_3717_5696_8685,
  ],
)];

/// 1024 calls with operands of `f16`.
pub(in super::super) const STREAMS_F16: &[Stream] = &[(
  "log",
  0x08c3_5a24_6054_1cce,
  &[-12, 12, -12, 12],
  0x62ac_bad9_c9d0_35e8,
)];

/// 1024 calls with operands of `bf16`.
pub(in super::super) const STREAMS_BF16: &[Stream] = &[(
  "log",
  0x574e_a775_45ae_c44e,
  &[-60, 60, -60, 60],
  0x720f_53ab_08e0_021a,
)];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "ln",
    0x931d_1539_d08b_9d08,
    &[-124, 127],
    0xc079_6932_93ae_9ec6,
  ),
  (
    "log2",
    0x04b1_2e45_71f1_a3d2,
    &[-124, 127],
    0xe1f5_9536_8791_fb82,
  ),
  (
    "log10",
    0xeab2_1c00_9d96_95dd,
    &[-124, 127],
    0xd909_3c13_8ed9_0620,
  ),
  (
    "ln_1p",
    0xd924_5df9_290a_3294,
    &[-12, 24],
    0xdf3a_802e_5d78_3cb2,
  ),
  (
    "log2_1p",
    0x3e91_7009_a514_fc86,
    &[-12, 24],
    0x12a6_a711_7541_5edf,
  ),
  (
    "log10_1p",
    0xe03a_29fb_9c0f_38df,
    &[-12, 24],
    0x335e_6aa3_e4d4_3962,
  ),
  (
    "log",
    0x860b_a03d_5d3e_efd4,
    &[-60, 60, -60, 60],
    0xc6ab_5b50_ea6b_4700,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "ln",
    0xfdb4_e4fc_1fa2_cac5,
    &[-1020, 1023],
    0x8501_f096_98f9_aab4,
  ),
  (
    "log2",
    0x08bd_1eb3_fc9f_50e7,
    &[-1020, 1023],
    0x2f6f_9acc_2b2a_a5fe,
  ),
  (
    "log10",
    0x78af_88d6_42b9_76de,
    &[-1020, 1023],
    0x9d9e_de1f_559e_af4e,
  ),
  (
    "ln_1p",
    0x49d5_66db_df8d_2307,
    &[-26, 53],
    0xb58d_ebe0_13c2_6814,
  ),
  (
    "log2_1p",
    0x9432_85e4_865d_6d31,
    &[-26, 53],
    0x5f11_02ef_07cb_3925,
  ),
  (
    "log10_1p",
    0xf7d8_3d86_874f_2362,
    &[-26, 53],
    0xbe18_5823_2b0a_9b0b,
  ),
  (
    "log",
    0xbd28_da69_c19c_51cf,
    &[-60, 60, -60, 60],
    0x6c45_84ec_e8b3_1ce6,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "ln",
    0xf178_70ca_b41b_4a4f,
    &[-3998, 4000],
    0x060e_ecc2_b93f_9aec,
  ),
  (
    "log2",
    0x1105_4161_9c0b_9629,
    &[-3998, 4000],
    0x328b_0308_ebea_d8c2,
  ),
  (
    "log10",
    0xf77a_1fdc_27a7_9960,
    &[-3998, 4000],
    0xa5c3_c653_5edf_86f9,
  ),
  (
    "ln_1p",
    0x3d9b_6de1_759e_bf59,
    &[-32, 64],
    0xb432_a649_6b25_b249,
  ),
  (
    "log2_1p",
    0xb0bc_e9d5_580e_613b,
    &[-32, 64],
    0xc14b_79e5_73e3_983e,
  ),
  (
    "log10_1p",
    0x544d_ad07_0b5f_d54c,
    &[-32, 64],
    0x03e0_175f_3f98_ba33,
  ),
  (
    "log",
    0x6aee_f070_0a5d_0281,
    &[-60, 60, -60, 60],
    0x6644_14cc_baf2_d57e,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "ln",
    0x7ed3_63d0_723d_d7f2,
    &[-3998, 4000],
    0x953d_9ffa_741d_8432,
  ),
  (
    "log2",
    0xbdea_192a_d782_c77c,
    &[-3998, 4000],
    0x77e3_4229_ec10_4e89,
  ),
  (
    "log10",
    0x379a_81cc_3341_bc5f,
    &[-3998, 4000],
    0xb99d_5df2_d073_7b6b,
  ),
  (
    "ln_1p",
    0x464a_b3c1_fbd9_7d66,
    &[-56, 113],
    0xb995_5ecd_f7ea_f457,
  ),
  (
    "log2_1p",
    0xe47f_ee8f_f1f6_f1f8,
    &[-56, 113],
    0x4971_43db_42cb_07a5,
  ),
  (
    "log10_1p",
    0x7307_0b82_19fd_f3a9,
    &[-56, 113],
    0x473c_c93e_3f21_e192,
  ),
  (
    "log",
    0xbf0e_1032_1f19_04a6,
    &[-60, 60, -60, 60],
    0xd42a_14ba_4a9f_81d4,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // hard
  ("ln_1p", 0x9600, N, 0x9601, 0b0000_1001),
  // 3p - 3.5 bits
  ("log", 0x3c04, F(0x3bfe), 0xc3fb, 0b0000_1001),
  // exact
  ("log2", 0x400, N, 0xcb00, 0b0000_0000),
  // a subnormal power of two
  ("log2", 0x1, N, 0xce00, 0b0000_0000),
  // below the cutoff
  ("log2_1p", 0x6c00, N, 0x4a00, 0b1000_0101),
  // the cutoff
  ("log2_1p", 0x7000, N, 0x4a80, 0b1000_0101),
  // exact: -p
  ("log2_1p", 0xbbff, N, 0xc980, 0b0000_0000),
  // exact: 1
  ("log10_1p", 0x4880, N, 0x3c00, 0b0000_0000),
  // 3/2
  ("log", 0x4ec0, F(0x4880), 0x3e00, 0b0000_0000),
  // 2/3
  ("log", 0x4880, F(0x4ec0), 0x3955, 0b0000_0101),
  // 5/3
  ("log", 0x5000, F(0x4800), 0x3eaa, 0b1111_0101),
  // -7/4
  ("log", 0x5800, F(0x2c00), 0xbf00, 0b0000_0000),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  ("ln_1p", 0x8001, N, 0x8001, 0b0000_1001),
  ("log2_1p", 0x7800, N, 0x4b80, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // hard
  ("ln_1p", 0xbc40, N, 0xbc41, 0b0000_1001),
  // 3p - 3.5 bits
  ("log", 0x3f84, F(0x3f7e), 0xc07b, 0b0000_1001),
  // exact
  ("log2", 0x80, N, 0xc2fc, 0b0000_0000),
  // a subnormal power of two
  ("log2", 0x1, N, 0xc305, 0b0000_0000),
  // below the cutoff
  ("log2_1p", 0x4400, N, 0x4110, 0b1000_0101),
  // the cutoff
  ("log2_1p", 0x4480, N, 0x4120, 0b1000_0101),
  // exact: -p
  ("log2_1p", 0xbf7f, N, 0xc100, 0b0000_0000),
  // exact: 1
  ("log10_1p", 0x4110, N, 0x3f80, 0b0000_0000),
  // 3/2
  ("log", 0x41d8, F(0x4110), 0x3fc0, 0b0000_0000),
  // 2/3
  ("log", 0x4110, F(0x41d8), 0x3f2a, 0b1111_0101),
  // 5/3
  ("log", 0x4200, F(0x4100), 0x3fd5, 0b0000_0101),
  // -7/4
  ("log", 0x4300, F(0x3d80), 0xbfe0, 0b0000_0000),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  ("ln_1p", 0x8001, N, 0x8001, 0b0000_1001),
  ("log2_1p", 0x7f00, N, 0x42fe, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // hard
  ("ln_1p", 0xb440_0000, N, 0xb440_0001, 0b0000_1001),
  // 3p - 3.5 bits
  ("log", 0x3f80_0004, F(0x3f7f_fffe), 0xc07f_fffb, 0b0000_1001),
  // exact
  ("log2", 0x80_0000, N, 0xc2fc_0000, 0b0000_0000),
  // a subnormal power of two
  ("log2", 0x1, N, 0xc315_0000, 0b0000_0000),
  // below the cutoff
  ("log2_1p", 0x4c00_0000, N, 0x41c8_0000, 0b1000_0101),
  // the cutoff
  ("log2_1p", 0x4c80_0000, N, 0x41d0_0000, 0b1000_0101),
  // exact: -p
  ("log2_1p", 0xbf7f_ffff, N, 0xc1c0_0000, 0b0000_0000),
  // exact: 1
  ("log10_1p", 0x4110_0000, N, 0x3f80_0000, 0b0000_0000),
  // 3/2
  ("log", 0x41d8_0000, F(0x4110_0000), 0x3fc0_0000, 0b0000_0000),
  // 2/3
  ("log", 0x4110_0000, F(0x41d8_0000), 0x3f2a_aaaa, 0b1111_0101),
  // 5/3
  ("log", 0x4200_0000, F(0x4100_0000), 0x3fd5_5555, 0b0000_0101),
  // -7/4
  ("log", 0x4300_0000, F(0x3d80_0000), 0xbfe0_0000, 0b0000_0000),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  ("ln_1p", 0x8000_0001, N, 0x8000_0001, 0b0000_1001),
  ("log2_1p", 0x7f00_0000, N, 0x42fe_0000, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // hard
  (
    "ln_1p",
    0xbcb7_ffff_ffff_fffd,
    N,
    0xbcb7_ffff_ffff_fffe,
    0b1000_1001,
  ),
  // 3p - 3.5 bits
  (
    "log",
    0x3ff0_0000_0000_0004,
    F(0x3fef_ffff_ffff_fffe),
    0xc00f_ffff_ffff_fffb,
    0b0000_1001,
  ),
  // exact
  (
    "log2",
    0x10_0000_0000_0000,
    N,
    0xc08f_f000_0000_0000,
    0b0000_0000,
  ),
  // a subnormal power of two
  ("log2", 0x1, N, 0xc090_c800_0000_0000, 0b0000_0000),
  // below the cutoff
  (
    "log2_1p",
    0x4350_0000_0000_0000,
    N,
    0x404b_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "log2_1p",
    0x4360_0000_0000_0000,
    N,
    0x404b_8000_0000_0000,
    0b1000_0101,
  ),
  // exact: -p
  (
    "log2_1p",
    0xbfef_ffff_ffff_ffff,
    N,
    0xc04a_8000_0000_0000,
    0b0000_0000,
  ),
  // exact: 1
  (
    "log10_1p",
    0x4022_0000_0000_0000,
    N,
    0x3ff0_0000_0000_0000,
    0b0000_0000,
  ),
  // 3/2
  (
    "log",
    0x403b_0000_0000_0000,
    F(0x4022_0000_0000_0000),
    0x3ff8_0000_0000_0000,
    0b0000_0000,
  ),
  // 2/3
  (
    "log",
    0x4022_0000_0000_0000,
    F(0x403b_0000_0000_0000),
    0x3fe5_5555_5555_5555,
    0b0000_0101,
  ),
  // 5/3
  (
    "log",
    0x4040_0000_0000_0000,
    F(0x4020_0000_0000_0000),
    0x3ffa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  // -7/4
  (
    "log",
    0x4060_0000_0000_0000,
    F(0x3fb0_0000_0000_0000),
    0xbffc_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  (
    "ln_1p",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "log2_1p",
    0x7fe0_0000_0000_0000,
    N,
    0x408f_f800_0000_0000,
    0b1000_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // hard
  (
    "ln_1p",
    0xbfc0_bfff_ffff_ffff_fffd,
    N,
    0xbfc0_bfff_ffff_ffff_fffe,
    0b1000_1001,
  ),
  // 3p - 3.5 bits
  (
    "log",
    0x3fff_8000_0000_0000_0004,
    F(0x3ffe_ffff_ffff_ffff_fffe),
    0xc000_ffff_ffff_ffff_fffb,
    0b0000_1001,
  ),
  // exact
  (
    "log2",
    0x1_8000_0000_0000_0000,
    N,
    0xc00c_fff8_0000_0000_0000,
    0b0000_0000,
  ),
  // a subnormal power of two
  ("log2", 0x1, N, 0xc00d_807a_0000_0000_0000, 0b0000_0000),
  // below the cutoff
  (
    "log2_1p",
    0x4040_8000_0000_0000_0000,
    N,
    0x4005_8200_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "log2_1p",
    0x4041_8000_0000_0000_0000,
    N,
    0x4005_8400_0000_0000_0000,
    0b1000_0101,
  ),
  // exact: -p
  (
    "log2_1p",
    0xbffe_ffff_ffff_ffff_ffff,
    N,
    0xc005_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact: 1
  (
    "log10_1p",
    0x4002_9000_0000_0000_0000,
    N,
    0x3fff_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // 3/2
  (
    "log",
    0x4003_d800_0000_0000_0000,
    F(0x4002_9000_0000_0000_0000),
    0x3fff_c000_0000_0000_0000,
    0b0000_0000,
  ),
  // 2/3
  (
    "log",
    0x4002_9000_0000_0000_0000,
    F(0x4003_d800_0000_0000_0000),
    0x3ffe_aaaa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  // 5/3
  (
    "log",
    0x4004_8000_0000_0000_0000,
    F(0x4002_8000_0000_0000_0000),
    0x3fff_d555_5555_5555_5555,
    0b0000_0101,
  ),
  // -7/4
  (
    "log",
    0x4006_8000_0000_0000_0000,
    F(0x3ffb_8000_0000_0000_0000),
    0xbfff_e000_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  (
    "ln_1p",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "log2_1p",
    0x7ffe_8000_0000_0000_0000,
    N,
    0x400c_fffc_0000_0000_0000,
    0b1000_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // hard
  (
    "ln_1p",
    0xbf8f_7fff_ffff_ffff_ffff_ffff_ffff_fffd,
    N,
    0xbf8f_7fff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1000_1001,
  ),
  // 3p - 3.5 bits
  (
    "log",
    0x3fff_0000_0000_0000_0000_0000_0000_0004,
    F(0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe),
    0xc000_ffff_ffff_ffff_ffff_ffff_ffff_fffb,
    0b0000_1001,
  ),
  // exact
  (
    "log2",
    0x1_0000_0000_0000_0000_0000_0000_0000,
    N,
    0xc00c_fff0_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // a subnormal power of two
  (
    "log2",
    0x1,
    N,
    0xc00d_01b8_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // below the cutoff
  (
    "log2_1p",
    0x4071_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x4005_c800_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "log2_1p",
    0x4072_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x4005_cc00_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // exact: -p
  (
    "log2_1p",
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xc005_c400_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact: 1
  (
    "log10_1p",
    0x4002_2000_0000_0000_0000_0000_0000_0000,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // 3/2
  (
    "log",
    0x4003_b000_0000_0000_0000_0000_0000_0000,
    F(0x4002_2000_0000_0000_0000_0000_0000_0000),
    0x3fff_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // 2/3
  (
    "log",
    0x4002_2000_0000_0000_0000_0000_0000_0000,
    F(0x4003_b000_0000_0000_0000_0000_0000_0000),
    0x3ffe_5555_5555_5555_5555_5555_5555_5555,
    0b0000_0101,
  ),
  // 5/3
  (
    "log",
    0x4004_0000_0000_0000_0000_0000_0000_0000,
    F(0x4002_0000_0000_0000_0000_0000_0000_0000),
    0x3fff_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa,
    0b1111_0101,
  ),
  // -7/4
  (
    "log",
    0x4006_0000_0000_0000_0000_0000_0000_0000,
    F(0x3ffb_0000_0000_0000_0000_0000_0000_0000),
    0xbfff_c000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // far inside the cutoff
  ("ln_1p", 0x1, N, 0x0, 0b1111_0101),
  (
    "ln_1p",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    0b0000_1001,
  ),
  (
    "log2_1p",
    0x7ffe_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x400c_fff8_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
];
