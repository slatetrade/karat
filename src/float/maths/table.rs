//! The tables of the first evaluations, and their top limbs for the formats that need fewer.
//!
//! The literals have 192 bits an entry, least significant limb first. They were written from MPFR
//! 4.2.2, since computing them would take the compiler too long.

/// `e^(i/32)`, rounded down to 190 bits below the point: two integer bits.
const EXP_32: [[u64; 3]; 23] = [
  [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x4000_0000_0000_0000,
  ],
  [
    0xaa94_05e1_4911_a01a,
    0x82f4_20ea_ea03_25e9,
    0x4208_1580_449f_b263,
  ],
  [
    0x6e8a_555d_61f0_91be,
    0x6c68_0678_8972_6a54,
    0x4420_ad5d_f4d3_b5f5,
  ],
  [
    0x79ed_1ed4_7536_193a,
    0x4f46_336e_a03a_af0a,
    0x464a_4dc1_d383_35a2,
  ],
  [
    0x9e2f_c321_2a55_c15f,
    0x3b5a_20e1_381a_e350,
    0x4885_8116_dbd7_33e7,
  ],
  [
    0x9950_bb11_187a_a287,
    0x4dd9_f031_675f_64d2,
    0x4ad2_d62c_dcb1_e540,
  ],
  [
    0x4239_ac29_c4c1_23c6,
    0x3831_232d_f199_24d1,
    0x4d32_e05c_2d60_d4b5,
  ],
  [
    0xd5dd_81d8_0851_2ce5,
    0xddef_7010_3014_55b5,
    0x4fa6_37aa_8477_2ea8,
  ],
  [
    0xb10e_21c5_92ef_8ac2,
    0x9ef0_eda6_eaaf_94d3,
    0x522d_78f0_fa06_199d,
  ],
  [
    0xb191_961f_4dfd_0508,
    0x8b66_0a64_8da7_ed93,
    0x54c9_4603_3eb3_ddb2,
  ],
  [
    0xa76c_b0bc_033c_c9c2,
    0x44c9_194c_5d51_00f0,
    0x577a_45d8_117f_d4ed,
  ],
  [
    0x2e4d_a989_cef0_4bbb,
    0x6be6_0414_8de9_d2cc,
    0x5a41_24b2_fe50_cb3f,
  ],
  [
    0x5e3e_9087_cd2e_36df,
    0xd1e2_d966_c249_0171,
    0x5d1e_944f_6fbd_a988,
  ],
  [
    0x32d5_2029_f09a_3a02,
    0xb2e6_edc6_2252_f675,
    0x6013_4c0d_1ed5_172e,
  ],
  [
    0xc4df_8833_c2a9_3f7c,
    0x936d_03b6_14c4_42fb,
    0x6320_091d_ec00_3f70,
  ],
  [
    0xaa08_87ec_d4cb_54dc,
    0xc63d_c14d_3a28_0a4b,
    0x6645_8eb5_2c77_304d,
  ],
  [
    0x7d94_7c5b_04c2_d1d6,
    0xcb7f_bead_b7cc_fe6c,
    0x6984_a638_781a_6f25,
  ],
  [
    0xfb0a_e366_f382_7f53,
    0xb338_75c1_8aa0_d5af,
    0x6cde_1f72_03e5_7a8b,
  ],
  [
    0xdd30_bff0_f9fa_7aa3,
    0xcaa9_44ee_9088_017a,
    0x7052_d0c4_9591_1910,
  ],
  [
    0x2c1e_69dd_b7b3_c665,
    0xb363_a513_7666_25d9,
    0x73e3_9761_1d62_a2df,
  ],
  [
    0x650b_87ba_0281_c3f8,
    0xa25e_c1cb_db6a_96f1,
    0x7791_577e_038f_0172,
  ],
  [
    0xae01_dfac_1b20_2610,
    0xd5ec_7137_ff69_3322,
    0x7b5c_fc90_3705_07e1,
  ],
  [
    0x8938_453d_56c1_31d8,
    0xb0ed_b423_1965_c890,
    0x7f47_7986_0be3_2274,
  ],
];

/// `e^(j/1024) - 1`, rounded down to 192 bits.
const EXP_1024: [[u64; 3]; 32] = [
  [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
  ],
  [
    0x5481_1d51_45a7_5424,
    0xe38e_6ce8_6e92_77aa,
    0x0040_0800_aab5_55dd,
  ],
  [
    0x9bae_49a2_157e_9d0d,
    0x7d41_d5bd_72f4_c8f3,
    0x0080_2005_5600_1112,
  ],
  [
    0x052b_6d48_cb0a_9c1f,
    0xce89_4e3d_fc9a_70cc,
    0x00c0_4812_0360_81a9,
  ],
  [
    0xbcf0_0c93_0cec_0ede,
    0x8a2a_42d2_6aa9_ee67,
    0x0100_802a_b557_77d2,
  ],
  [
    0x00bb_9c91_7662_49a2,
    0x2198_ee75_1446_d792,
    0x0140_c853_6f66_8406,
  ],
  [
    0x7cb7_57c3_ce5e_4816,
    0xde55_91eb_1960_59a8,
    0x0181_2090_3610_3740,
  ],
  [
    0x7288_161b_93f7_ee38,
    0x0b51_ede8_a979_d440,
    0x01c1_88e5_0ed8_634a,
  ],
  [
    0x6f63_923d_dae1_f48d,
    0x3263_82bc_7368_9d32,
    0x0202_0156_0044_5b0c,
  ],
  [
    0xd530_83be_f0fc_3c49,
    0x71c8_195e_beb1_7169,
    0x0242_89e7_11db_32fd,
  ],
  [
    0x9f9b_429c_95b3_8a1d,
    0xedc3_1b41_d51d_a74b,
    0x0283_229c_4c26_0197,
  ],
  [
    0xe6de_850a_c49f_4051,
    0x625b_4002_f163_f947,
    0x02c3_cb79_b8b0_1fe2,
  ],
  [
    0x65b1_1db8_1591_418b,
    0xd941_1a1c_ee76_ca2d,
    0x0304_8483_6207_6a08,
  ],
  [
    0x9731_ef8a_613b_90a6,
    0x87e8_0e00_8252_399e,
    0x0345_4dbd_53bc_8005,
  ],
  [
    0xe9a3_15a0_0a66_cd2e,
    0xd9dc_4178_f723_669e,
    0x0386_272b_9a63_0659,
  ],
  [
    0x7eb3_fd06_1563_5f7a,
    0xab61_1408_2680_0b29,
    0x03c7_10d2_4391_e6d7,
  ],
  [
    0x6f21_041f_4627_6ecb,
    0xb864_b3e9_044e_6b45,
    0x0408_0ab5_5de3_917a,
  ],
  [
    0xa83c_7e3c_4035_8258,
    0x43d6_66ad_5a21_acc9,
    0x0449_14d8_f8f6_3d52,
  ],
  [
    0x1b50_e8f5_1611_c0bf,
    0xfb6e_1ff1_8062_6844,
    0x048a_2f41_256c_297a,
  ],
  [
    0xf4ee_910a_abea_8c43,
    0x1bf5_0467_f8d7_021b,
    0x04cb_59f1_f4eb_de29,
  ],
  [
    0x4ef6_a65a_3035_e9a7,
    0xda1f_7b86_de3f_8e86,
    0x050c_94ef_7a20_6dc2,
  ],
  [
    0xfa21_8672_e61a_5c36,
    0x140a_766a_36fe_2c57,
    0x054d_e03d_c8b9_b60b,
  ],
  [
    0x962f_4244_e49b_defe,
    0x4f6e_9708_6d73_73df,
    0x058f_3be0_f56c_a15c,
  ],
  [
    0xdc29_38f0_769a_b96a,
    0x089c_e7a1_9017_7321,
    0x05d0_a7dd_15f3_67f4,
  ],
  [
    0x857a_4e66_8c20_9c14,
    0x5659_d75e_95b7_6e1a,
    0x0612_2436_410d_d14e,
  ],
  [
    0x5a0a_39ab_0718_6f77,
    0xe6ac_3663_c7f0_01c2,
    0x0653_b0f0_8e81_7591,
  ],
  [
    0x63f7_6053_1e1c_27bd,
    0x58b6_f128_b74f_39ff,
    0x0695_4e10_1719_ff0c,
  ],
  [
    0x1c08_2287_9c5c_a27e,
    0xf7b5_50b8_c9db_997a,
    0x06d6_fb98_f4a9_6bbe,
  ],
  [
    0x7ec9_8c18_6106_14cd,
    0xdb32_8b91_9e69_0984,
    0x0718_b98f_4208_4efb,
  ],
  [
    0xf5da_0fd4_5e78_8a54,
    0x7096_7928_358c_4a7e,
    0x075a_87f7_1b16_1313,
  ],
  [
    0x3186_710e_3d4a_c443,
    0x7222_40b3_2486_05ef,
    0x079c_66d4_9cb9_3b12,
  ],
  [
    0xdef8_d0bb_2b99_2012,
    0x4f78_e2af_1791_681c,
    0x07de_562b_e4df_a490,
  ],
];

/// `ln(2^10 / c)` for `c = ceil(2^15 / (32 + i))`, rounded down to 192 bits.
const LN_32: [[u64; 3]; 32] = [
  [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
  ],
  [
    0xb612_732c_5b31_0d19,
    0x938d_f3eb_88a9_f043,
    0x07de_a6c5_9e0a_156c,
  ],
  [
    0x897e_8027_f5b2_5512,
    0x3606_d890_9327_8a93,
    0x0f75_18e0_035c_3dd8,
  ],
  [
    0xa919_d2bc_78c5_58bc,
    0x9811_24d5_b051_05b1,
    0x16ba_d83c_1883_b5e7,
  ],
  [
    0xbd3e_bdfa_d3de_7e33,
    0xbed1_658b_80a1_dd56,
    0x1def_0d8d_466d_b8af,
  ],
  [
    0xf698_d9c2_3c6a_d0f6,
    0x3593_02e6_6777_1d5a,
    0x250e_a778_2357_494e,
  ],
  [
    0x505e_7c37_d78c_f08b,
    0x0c4d_6f15_83a6_0bc0,
    0x2bca_6628_982e_31f4,
  ],
  [
    0x6b06_5fe5_e2fd_f738,
    0x3abd_47d9_9a4a_112e,
    0x3266_bcba_b293_115c,
  ],
  [
    0x3935_145c_aebe_7301,
    0xd3a6_9d42_dada_1e07,
    0x38df_f78d_e01e_e138,
  ],
  [
    0xb227_6e3e_4f3d_32ca,
    0x3283_37cc_050c_6d83,
    0x3f32_38d9_6766_f2fb,
  ],
  [
    0x2ebe_3c37_93bb_acd2,
    0x9024_aa2e_d781_1ebd,
    0x4559_7bb5_157f_0c52,
  ],
  [
    0x53b0_44a4_fd7b_b782,
    0x1195_5f35_20ea_0835,
    0x4b51_980a_b733_b979,
  ],
  [
    0x8666_7e0b_0e5a_c1dc,
    0xe305_eaf5_a200_8397,
    0x516e_3028_5f7c_4ddb,
  ],
  [
    0x1507_0e66_2ab3_ca25,
    0x0a4b_b3f2_0818_b696,
    0x56fd_01ad_50f6_c7ee,
  ],
  [
    0xd373_6913_f360_6180,
    0x4c50_9e97_2079_5ff4,
    0x5cab_66e1_d631_8170,
  ],
  [
    0x7b2a_9e03_63cb_19b8,
    0xf040_1db4_9cc0_b172,
    0x621c_d960_c9f3_3b8e,
  ],
  [
    0x28c2_46c9_5f66_db24,
    0xd3ce_4ee4_4e2f_bace,
    0x67ac_91b2_d3ba_84b9,
  ],
  [
    0xb8a2_0ce6_b05b_c660,
    0x11ca_2675_23ad_9fd8,
    0x6cf9_df41_1b5c_9da8,
  ],
  [
    0x009a_fed0_c06c_34b2,
    0x1f56_db28_da4d_629d,
    0x71ff_e71d_1553_2491,
  ],
  [
    0xacdb_f025_8904_cc9a,
    0xdc6e_5df6_b62a_020b,
    0x771f_acf4_6467_ac1b,
  ],
  [
    0x45c4_527f_a738_2496,
    0x0342_c734_8b72_6ebc,
    0x7bf2_4c9b_45aa_e2a1,
  ],
  [
    0xff53_840e_b553_a06a,
    0xa931_df69_ab12_d0df,
    0x80dc_a10c_c52d_0756,
  ],
  [
    0x4b95_beeb_ac25_74ec,
    0x56b5_e6b9_90de_a20d,
    0x85df_97e9_1eea_0740,
  ],
  [
    0x4dcc_687f_2008_838e,
    0x2eb6_28db_a173_c82d,
    0x8a8e_1fb7_94b0_9134,
  ],
  [
    0x0971_5be9_a8be_c553,
    0x85d9_c1c4_0bb9_391c,
    0x8ee3_0cef_034a_20da,
  ],
  [
    0x1539_a396_1c3e_913c,
    0x7335_9b78_b941_7e88,
    0x93bc_f0f6_49f6_5233,
  ],
  [
    0xfda0_cfb9_7877_3e49,
    0x5662_f033_b632_0456,
    0x983a_b9a2_7870_9be8,
  ],
  [
    0x772b_628a_aeb7_a841,
    0xa255_4b2d_d461_9e63,
    0x9c57_10b8_cbb7_3a42,
  ],
  [
    0xa07c_e282_563e_936d,
    0x372c_5f4b_bebe_d708,
    0xa084_945c_7ca8_7ba0,
  ],
  [
    0xbd15_8836_8631_e5d5,
    0x15c6_b2f3_ec0f_c5b6,
    0xa4c3_d670_6d5d_83ed,
  ],
  [
    0xc624_6aaf_9a02_bce3,
    0x8164_c759_686a_2208,
    0xa915_7039_c51e_be70,
  ],
  [
    0xbdc6_459b_3c22_f97c,
    0x6ae2_e581_71ef_6d58,
    0xacfc_19fc_ea14_7ffa,
  ],
];

/// `ln(2^20 / d)` for `d = ceil(2^30 / (1024 + j))`, rounded down to 192 bits.
const LN_1024: [[u64; 3]; 32] = [
  [
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
    0x0000_0000_0000_0000,
  ],
  [
    0x38db_7ff5_40cd_2f38,
    0x7809_a08d_cf43_d179,
    0x003f_f7fd_5515_6227,
  ],
  [
    0x1fc7_db11_e233_9ab7,
    0xe29e_0f6a_9394_7007,
    0x007f_dfea_a6ac_4599,
  ],
  [
    0xde2e_3865_fbcf_9af0,
    0x44e4_dae4_0bd6_f9ec,
    0x00bf_b7b7_ebcc_359b,
  ],
  [
    0x0444_cbff_8f6f_e7fd,
    0x4fee_055f_c515_062c,
    0x00ff_7f55_1588_de02,
  ],
  [
    0x3d8c_0055_3cb0_b326,
    0xa276_856b_48b9_5e96,
    0x013f_36b2_0f08_30dd,
  ],
  [
    0xfe2a_55dc_57bb_82b1,
    0x6b89_c761_585f_aa56,
    0x017e_ddbe_bd88_9b3a,
  ],
  [
    0x8aff_b357_0820_5c5f,
    0x671c_143d_2a4b_b4d9,
    0x01be_746b_0067_4917,
  ],
  [
    0x1a41_8e13_1702_47c4,
    0x18cb_e98e_72fe_3e8f,
    0x01fd_faa6_b126_788f,
  ],
  [
    0x30ea_bb8f_5b54_08db,
    0x13ba_3195_57d0_5ad6,
    0x023d_7061_a373_dc44,
  ],
  [
    0xd29c_52be_cbec_3ebf,
    0x08da_9455_af46_dff3,
    0x027c_d58b_a52f_0d1a,
  ],
  [
    0x8a8a_387e_ad1e_671a,
    0xd48b_afe3_02f3_f706,
    0x02bc_3a40_7da2_7c09,
  ],
  [
    0x9fa1_ab6d_44f4_b2d1,
    0xff45_50b9_5c1d_ed97,
    0x02fb_7e1b_f05b_c359,
  ],
  [
    0x908f_5f80_9c78_4866,
    0x301d_821a_3c7e_ca59,
    0x033a_c169_b8d9_8a5e,
  ],
  [
    0xd3de_eb96_6053_c963,
    0xaae8_f6c8_9146_3a63,
    0x0379_e3b5_8ebd_81f6,
  ],
  [
    0x37b6_6d57_06b6_6bf7,
    0xf1b8_410e_19f6_c4e7,
    0x03b9_055b_224f_22b4,
  ],
  [
    0x85d1_608f_ad53_0284,
    0x55aa_2e16_6bbd_f56f,
    0x03f8_05d6_1ff4_c475,
  ],
  [
    0xce9a_df5e_7450_5d68,
    0x4db2_03e9_0fd0_61ec,
    0x0437_0592_2c37_9d2e,
  ],
  [
    0x74e7_1504_7b74_0d87,
    0x2d02_e777_a15c_fab2,
    0x0475_f442_e7ea_33d0,
  ],
  [
    0xf036_1509_cef8_b7da,
    0x200e_6846_401d_809e,
    0x04b4_d1d7_ed82_0842,
  ],
  [
    0x9e48_2bb9_f670_976e,
    0x27cc_4ea3_855f_2d1b,
    0x04f3_9e40_d1e3_d1ba,
  ],
  [
    0x7cbc_24bb_5ef0_3b9c,
    0xf56d_0e70_05a5_937d,
    0x0532_596d_246a_93f5,
  ],
  [
    0x6e87_59cb_76f8_cf10,
    0xe6d6_417b_d0f1_95ae,
    0x0571_13a4_6e39_32a4,
  ],
  [
    0x49f6_00fb_f5f6_b21a,
    0x8cc1_9dc1_acd6_81d3,
    0x05af_ac2a_34a1_875a,
  ],
  [
    0xdfb4_9856_4781_88fa,
    0x3fd1_2889_87c9_212d,
    0x05ee_43a1_f571_28aa,
  ],
  [
    0x9645_986c_d8e8_07b1,
    0x39cb_779c_7b36_78d7,
    0x062c_b93f_2ad7_a54b,
  ],
  [
    0x9793_218a_b934_ba5f,
    0xee6c_0868_d10b_ad21,
    0x066b_2db5_477a_c710,
  ],
  [
    0x6f6c_9762_4e51_c1fa,
    0x74e6_d079_4d5f_e210,
    0x06a9_9093_ba54_dabb,
  ],
  [
    0x6880_31a4_1e82_66ea,
    0x308d_961a_b9ee_789a,
    0x06e7_e1c9_ec49_edfb,
  ],
  [
    0x83ea_ac84_7119_4cf8,
    0x76fb_c7da_3488_8fe4,
    0x0726_31bb_4035_8c15,
  ],
  [
    0xaae5_b8c3_63d0_1697,
    0x5592_5f86_51a3_d6e7,
    0x0764_5f73_1542_c417,
  ],
  [
    0x273c_ab75_a460_eb2a,
    0xccf1_d8d0_90ca_ccce,
    0x07a2_8bcc_c33e_dbca,
  ],
];

/// The tables in `N` limbs, at most three. A program has those of the widths that it uses.
pub(in crate::float) struct Tables<const N: usize>;

impl<const N: usize> Tables<N> {
  /// `e^(i/32)`, with two integer bits.
  pub(in crate::float) const EXP_32: &'static [[u64; N]; 23] = &top(&EXP_32);

  /// `e^(j/1024) - 1`.
  pub(in crate::float) const EXP_1024: &'static [[u64; N]; 32] = &top(&EXP_1024);

  /// The logarithm of the inverse of the first multiplier.
  pub(in crate::float) const LN_32: &'static [[u64; N]; 32] = &top(&LN_32);

  /// The logarithm of the inverse of the second multiplier.
  pub(in crate::float) const LN_1024: &'static [[u64; N]; 32] = &top(&LN_1024);

  /// `1 / k` from the index 2 on, rounded down.
  pub(in crate::float) const INVERSES: &'static [[u64; N]; 20] = &inverses(false);

  /// `1 / k!` from the index 2 on, rounded down.
  pub(in crate::float) const INVERSE_FACTORIALS: &'static [[u64; N]; 20] = &inverses(true);
}

/// The top `N` limbs of each entry. The compiler can ask for more than three where a function names
/// a table in a branch that it never takes, and gets zeros.
const fn top<const N: usize, const K: usize>(table: &[[u64; 3]; K]) -> [[u64; N]; K] {
  let mut result = [[0; N]; K];
  let mut k = 0;
  while k < K && N <= 3 {
    let mut i = 0;
    while i < N {
      result[k][i] = table[k][3 - N + i];
      i += 1;
    }
    k += 1;
  }
  result
}

/// `floor(2^(64 N) / k)`, or `floor(2^(64 N) / k!)` if `factorials`, each of those from the one
/// before: the floor of a quotient of a floor is that of the whole quotient.
const fn inverses<const N: usize>(factorials: bool) -> [[u64; N]; 20] {
  let mut table = [[0; N]; 20];
  table[2][N - 1] = 1 << 63;
  let mut k = 3;
  while k < 20 {
    // The quotient of one, whose digit above the limbs is 1, or of the entry before.
    let mut rest = if factorials { 0 } else { 1 };
    let mut i = N;
    while i > 0 {
      i -= 1;
      let limb = if factorials { table[k - 1][i] } else { 0 };
      let value = (rest as u128) << 64 | limb as u128;
      table[k][i] = (value / k as u128) as u64;
      rest = (value % k as u128) as u64;
    }
    k += 1;
  }
  table
}
