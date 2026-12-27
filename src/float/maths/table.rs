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

/// The tables in `N` limbs, at most three. A program has those of the widths that it uses.
pub(in crate::float) struct Tables<const N: usize>;

impl<const N: usize> Tables<N> {
  /// `e^(i/32)`, with two integer bits.
  pub(in crate::float) const EXP_32: &'static [[u64; N]; 23] = &top(&EXP_32);

  /// `e^(j/1024) - 1`.
  pub(in crate::float) const EXP_1024: &'static [[u64; N]; 32] = &top(&EXP_1024);

  /// `1 / k!` from the index 2 on, rounded down.
  pub(in crate::float) const INVERSE_FACTORIALS: &'static [[u64; N]; 20] = &inverse_factorials();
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

/// `floor(2^(64 N) / k!)`, each from the one before: the floor of a quotient of a floor is that of
/// the whole quotient.
const fn inverse_factorials<const N: usize>() -> [[u64; N]; 20] {
  let mut table = [[0; N]; 20];
  table[2][N - 1] = 1 << 63;
  let mut k = 3;
  while k < 20 {
    let mut rest = 0;
    let mut i = N;
    while i > 0 {
      i -= 1;
      let value = (rest as u128) << 64 | table[k - 1][i] as u128;
      table[k][i] = (value / k as u128) as u64;
      rest = (value % k as u128) as u64;
    }
    k += 1;
  }
  table
}
