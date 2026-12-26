//! The exponentials. Generated from MPFR 4.2.2: never edit a value.

use super::{Digests, Row, Second::None as N, Stream};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[
  ("exp", &[0x5f05_cae9_cf05_7b7d]),
  ("exp2", &[0x25d7_b11c_d4ed_6bae]),
  ("exp10", &[0x9273_e6fe_dc85_90b4]),
  ("exp_m1", &[0x12fd_3eea_1efa_a134]),
  ("exp2_m1", &[0x018a_a089_cbb2_2284]),
  ("exp10_m1", &[0x3473_c7e3_81c8_d42c]),
];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[
  ("exp", &[0xaf73_081b_f4c5_69de]),
  ("exp2", &[0x1221_5d09_d620_cc55]),
  ("exp10", &[0x9b3e_708d_5e1f_afd2]),
  ("exp_m1", &[0xd83e_1149_ee79_381d]),
  ("exp2_m1", &[0x7e41_148f_7495_fdc8]),
  ("exp10_m1", &[0xe721_06fd_bdda_3c38]),
];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[
  (
    "exp",
    &[
      0xaad6_8209_3c95_442c,
      0x1115_2294_18b2_2325,
      0x1115_2294_18b2_2325,
      0x7ee2_7109_bfe7_4bf3,
      0x20d8_5370_4f9b_efb6,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x2161_2b68_2ec3_ec64,
      0x3a45_3834_33ff_0273,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xc22a_4bdc_d71b_80c5,
    ],
  ),
  (
    "exp2",
    &[
      0xaad6_8209_3c95_442c,
      0x1115_2294_18b2_2325,
      0x1115_2294_18b2_2325,
      0xae27_111b_93c4_c2b8,
      0x0e9b_5122_661b_8109,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x1621_32f0_0e7e_c767,
      0x1786_8e20_ebe9_f3f0,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xc22a_4bdc_d71b_80c5,
    ],
  ),
  (
    "exp10",
    &[
      0xaad6_8209_3c95_442c,
      0x1115_2294_18b2_2325,
      0x1115_2294_18b2_2325,
      0x3039_0bdb_7110_88a6,
      0x31e4_56bd_4a7f_57fd,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x0e7c_f524_0e08_343e,
      0xfd13_aca7_f434_2325,
      0xfd13_aca7_f434_2325,
      0x926c_f770_7766_33d4,
      0x1107_90ed_46ba_0c34,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xc22a_4bdc_d71b_80c5,
    ],
  ),
  (
    "exp_m1",
    &[
      0x13a4_49bc_6ac7_5bac,
      0x3e62_4e91_0c01_a865,
      0x21e4_6236_8221_9665,
      0x885d_481f_1690_e4df,
      0x977a_3031_0167_a143,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x2e97_ad66_a1bf_f923,
      0xe5ba_0eba_4a66_a5b5,
      0x48bc_02d2_447c_4815,
      0xedaa_d586_ca8b_93b9,
      0x258d_cf7c_2e34_eb38,
      0x3e1f_d45a_2fa4_2325,
      0x3e1f_d45a_2fa4_2325,
      0x52f1_b396_232d_1c25,
    ],
  ),
  (
    "exp2_m1",
    &[
      0xe76a_58a6_fe57_80f2,
      0xdff9_066d_94cc_7b65,
      0x6b59_1b8d_97e4_b865,
      0x8d63_ae8a_bf2a_7cb7,
      0x241c_72aa_0cf1_a5ce,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x446c_ef2b_1803_ce66,
      0xe57f_b821_d505_87e5,
      0xba3a_3b02_52ed_ab25,
      0x2214_5e23_2f03_1842,
      0x7734_68fe_6479_2140,
      0x3e1f_d45a_2fa4_2325,
      0x3e1f_d45a_2fa4_2325,
      0x52f1_b396_232d_1c25,
    ],
  ),
  (
    "exp10_m1",
    &[
      0xee2a_ace4_0b7a_731b,
      0xe0e6_9d39_2a20_5b75,
      0x04af_9824_3e07_21d5,
      0xccd2_5604_97c9_188c,
      0x9992_3161_ae6e_e719,
      0x9488_9f18_0b34_2325,
      0x9488_9f18_0b34_2325,
      0x7450_2f3b_2635_5625,
      0x3a80_1401_b1e8_753f,
      0x002e_ac2c_dcc6_6055,
      0x1c40_9f2d_55b7_16f5,
      0x0b23_3200_d70f_144e,
      0xc05e_20e3_25fa_e69d,
      0x3e1f_d45a_2fa4_2325,
      0x3e1f_d45a_2fa4_2325,
      0x52f1_b396_232d_1c25,
    ],
  ),
];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[
  (
    "exp",
    &[
      0x9a9d_7c01_e57d_505c,
      0xbfc4_cc90_6e94_4db8,
      0xc34e_308c_c7d6_adf1,
      0x0ebd_b700_6e0e_22d1,
      0x23fe_4f85_a849_9007,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0xd5fe_bf21_079e_6699,
      0xd65f_7193_38c1_1e99,
      0xdbb7_d550_9f32_30c0,
      0xd916_8e1e_1153_25ff,
      0x125a_ec9d_30d9_7fcc,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xd447_0b18_917f_8f25,
    ],
  ),
  (
    "exp2",
    &[
      0x9a9d_7c01_e57d_505c,
      0xf821_a626_9e31_b1ad,
      0x09e3_0ed2_1c1e_813d,
      0x9175_2285_701c_2aec,
      0xac00_1bed_600a_3ea5,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0xbaed_e71b_b1ee_b4bf,
      0xaf9f_9519_2ea2_be16,
      0xf7e2_6f9c_e09a_1c7d,
      0x41ee_f7f5_df92_5746,
      0x8932_fea4_6a39_eafb,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xd447_0b18_917f_8f25,
    ],
  ),
  (
    "exp10",
    &[
      0x3f84_e0fb_b03f_f7ed,
      0x0144_9153_8a09_c29c,
      0x3cf9_9b2b_6423_f051,
      0x6db5_3efd_2715_a402,
      0x0b85_8b11_296a_4db4,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x629c_5b89_9b9c_d37a,
      0xa55f_ce8d_2ef4_e8c7,
      0x9719_eb43_80f1_8cff,
      0x1fb0_1881_2a2c_59e0,
      0xdc6b_2a57_e63c_d635,
      0x07e6_c6c4_7a04_2325,
      0x07e6_c6c4_7a04_2325,
      0xd447_0b18_917f_8f25,
    ],
  ),
  (
    "exp_m1",
    &[
      0x13a4_49bc_6ac7_5bac,
      0xe42f_a94f_462f_998f,
      0xeb69_5d10_b3ac_0d9c,
      0xd2bd_e652_ffd4_ec22,
      0x8152_dbe6_80ed_b5dd,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x2e97_ad66_a1bf_f923,
      0x3aa5_6c0d_d8b3_0ec7,
      0x1200_b5ee_34ae_2a89,
      0x0c8b_9411_e60b_b7ad,
      0xaa44_399e_73fa_d597,
      0xa0f3_4446_02f7_0325,
      0xa0f3_4446_02f7_0325,
      0x3068_9cd0_b722_0165,
    ],
  ),
  (
    "exp2_m1",
    &[
      0x3ead_a9fb_3d50_26c2,
      0x8bf5_efe9_c94f_cddd,
      0x4a3b_07c8_a4e7_8a72,
      0x9543_5092_6ce3_cb11,
      0x6f60_798d_4d41_7934,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x1a32_ed0b_3460_46b1,
      0xa6e9_594a_052d_81ac,
      0x5fe6_da16_6593_5bb7,
      0x6c19_4133_bf13_76fc,
      0x48b6_7b16_1473_047d,
      0xa0f3_4446_02f7_0325,
      0xa0f3_4446_02f7_0325,
      0x3068_9cd0_b722_0165,
    ],
  ),
  (
    "exp10_m1",
    &[
      0x879d_931d_9391_20e4,
      0x3c79_8469_f34d_86c7,
      0xde33_d140_6e17_34b0,
      0x70b1_652c_20b3_bcc7,
      0x98dd_0fb8_1b6c_079c,
      0x2ade_1096_324e_0325,
      0x2ade_1096_324e_0325,
      0x9709_bede_a6de_b665,
      0x7946_15b7_0f15_58d0,
      0x1549_6053_0073_f7ff,
      0xe32c_efbd_2734_4029,
      0x5f5a_85f0_e27a_440c,
      0x25d2_b562_051a_579d,
      0xa0f3_4446_02f7_0325,
      0xa0f3_4446_02f7_0325,
      0x3068_9cd0_b722_0165,
    ],
  ),
];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "exp",
    0xd522_003d_8a5c_a051,
    &[-12, 7],
    0xa924_b718_0dfc_89fd,
  ),
  (
    "exp2",
    0x8566_cb92_1b64_8839,
    &[-12, 7],
    0x9980_2858_465c_ca42,
  ),
  (
    "exp10",
    0x1229_e044_8bca_b430,
    &[-12, 7],
    0x7fbc_3852_7d78_e6c0,
  ),
  (
    "exp_m1",
    0xe152_7b77_f6ea_0e9c,
    &[-12, 7],
    0xf4c7_f5f7_0a92_6dac,
  ),
  (
    "exp2_m1",
    0x9b87_da9e_b74f_c3f4,
    &[-12, 7],
    0x35c2_aba1_aa83_24fb,
  ),
  (
    "exp10_m1",
    0x1998_9737_0c85_6b53,
    &[-12, 7],
    0xf398_001c_d590_ba3d,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "exp",
    0xfac9_e669_e4cc_7ed6,
    &[-26, 10],
    0x7b13_166c_6a2f_72e8,
  ),
  (
    "exp2",
    0xf191_69ef_c77b_9d6c,
    &[-26, 10],
    0x2397_1678_f767_a1b6,
  ),
  (
    "exp10",
    0xf5be_d06f_f715_798f,
    &[-26, 10],
    0x7e87_cffc_bc80_6c77,
  ),
  (
    "exp_m1",
    0x7959_c63f_0b58_bb79,
    &[-26, 10],
    0x0f4a_d6be_4186_1908,
  ),
  (
    "exp2_m1",
    0xbd47_0e16_8add_e3a7,
    &[-26, 10],
    0xc13b_38a7_aea1_b07b,
  ),
  (
    "exp10_m1",
    0x88e5_a939_83f5_6782,
    &[-26, 10],
    0xfb04_ed2b_cbb2_e0b0,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "exp",
    0x1b42_686f_dcbf_3718,
    &[-32, 14],
    0x751f_636c_13a4_0c85,
  ),
  (
    "exp2",
    0x110e_a014_18ea_bc5e,
    &[-32, 14],
    0x7259_2e4b_389c_2a92,
  ),
  (
    "exp10",
    0xe692_ea26_56db_1561,
    &[-32, 14],
    0x1067_0e59_a558_b981,
  ),
  (
    "exp_m1",
    0xab43_0d26_2a08_89eb,
    &[-32, 14],
    0x0f14_41ff_a1f3_6ead,
  ),
  (
    "exp2_m1",
    0x97ae_72e5_34b7_6ab1,
    &[-32, 14],
    0x7667_de19_4013_4acc,
  ),
  (
    "exp10_m1",
    0xe313_e4ce_85f7_528c,
    &[-32, 14],
    0x501f_8039_6aa8_e553,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "exp",
    0x81e6_fc31_fc50_2643,
    &[-56, 14],
    0xb979_33d5_a10d_da25,
  ),
  (
    "exp2",
    0x0ba4_f9ef_bc31_5203,
    &[-56, 14],
    0x6561_e7a9_50c8_3e7d,
  ),
  (
    "exp10",
    0xfaa9_eb5c_c7d0_ecb2,
    &[-56, 14],
    0x34c6_8bce_8fd8_24bc,
  ),
  (
    "exp_m1",
    0xd8b2_bba5_e3c0_f55e,
    &[-56, 14],
    0x29e6_5d0e_2805_6eb6,
  ),
  (
    "exp2_m1",
    0xae64_e6a6_655f_6f9e,
    &[-56, 14],
    0x8a12_c0a4_f713_0494,
  ),
  (
    "exp10_m1",
    0x0d9f_9874_41e1_5d6d,
    &[-56, 14],
    0x0f34_8ced_9d4b_32b8,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // 3p bits
  ("exp", 0x13ff, N, 0x3c00, 0b1111_0101),
  // hard
  ("exp", 0x93ff, N, 0x3bfe, 0b1000_0101),
  // 10^k of p + 1 bits or fewer
  ("exp10", 0x4500, N, 0x7bff, 0b0111_0101),
  // one more
  ("exp10", 0x4600, N, 0x7bff, 0b0111_0101),
  // 0.1
  ("exp10", 0xbc00, N, 0x2e66, 0b1000_0101),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4980, N, 0x67ff, 0b0000_0000),
  // its negative
  ("exp2_m1", 0xc980, N, 0xbbff, 0b0000_0000),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4a00, N, 0x6bff, 0b0101_0101),
  // its negative
  ("exp2_m1", 0xca00, N, 0xbbff, 0b0101_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4a80, N, 0x6fff, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xca80, N, 0xbbff, 0b0111_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4b00, N, 0x73ff, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xcb00, N, 0xbbff, 0b0111_1001),
  // above the cutoff
  ("exp_m1", 0x1000, N, 0x1000, 0b1000_0101),
  // the cutoff
  ("exp_m1", 0x8fff, N, 0x8ffe, 0b1111_1001),
  // far inside the cutoff
  ("exp", 0x1, N, 0x3c00, 0b1000_0101),
  ("exp", 0x8001, N, 0x3bff, 0b0111_0101),
  ("exp2", 0x1, N, 0x3c00, 0b1000_0101),
  ("exp2", 0x8001, N, 0x3bff, 0b0111_0101),
  ("exp10", 0x1, N, 0x3c00, 0b1000_0101),
  ("exp10", 0x8001, N, 0x3bff, 0b0111_0101),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  ("exp_m1", 0x8001, N, 0x8000, 0b1111_1001),
  ("exp_m1", 0xfbff, N, 0xbbff, 0b0111_1001),
  ("exp_m1", 0xc800, N, 0xbbff, 0b0000_1001),
  ("exp2_m1", 0xfbff, N, 0xbbff, 0b0111_1001),
  ("exp2_m1", 0xc800, N, 0xbbf8, 0b0000_0000),
  ("exp10_m1", 0xfbff, N, 0xbbff, 0b0111_1001),
  ("exp10_m1", 0xc800, N, 0xbbff, 0b0111_1001),
  // 2^k - 1 far above the precision
  ("exp2_m1", 0x4800, N, 0x5bf8, 0b0000_0000),
  // the threshold of the range
  ("exp", 0x498b, N, 0x7bf6, 0b1111_0101),
  ("exp", 0x498c, N, 0x7bff, 0b0111_0101),
  // 2^(emax + 1)
  ("exp2", 0x4c00, N, 0x7bff, 0b0111_0101),
  // half the least subnormal: a tie
  ("exp2", 0xce40, N, 0x0, 0b1001_0101),
  // the threshold of the range
  ("exp10", 0x44d0, N, 0x7bed, 0b0000_0101),
  ("exp10", 0x44d1, N, 0x7bff, 0b0111_0101),
  ("exp", 0xcc55, N, 0x0, 0b1111_0101),
  ("exp", 0xcc56, N, 0x0, 0b1000_0101),
  ("exp10", 0xc786, N, 0x0, 0b1111_0101),
  ("exp10", 0xc787, N, 0x0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // 3p bits
  ("exp", 0x3bff, N, 0x3f80, 0b1111_0101),
  // hard
  ("exp", 0xbbff, N, 0x3f7e, 0b1000_0101),
  // 10^k of p + 1 bits or fewer
  ("exp10", 0x4040, N, 0x447a, 0b0000_0000),
  // one more
  ("exp10", 0x4080, N, 0x461c, 0b1000_0101),
  // 0.1
  ("exp10", 0xbf80, N, 0x3dcc, 0b1111_0101),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4100, N, 0x437f, 0b0000_0000),
  // its negative
  ("exp2_m1", 0xc100, N, 0xbf7f, 0b0000_0000),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4110, N, 0x43ff, 0b0101_0101),
  // its negative
  ("exp2_m1", 0xc110, N, 0xbf7f, 0b0101_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4120, N, 0x447f, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xc120, N, 0xbf7f, 0b0111_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x4130, N, 0x44ff, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xc130, N, 0xbf7f, 0b0111_1001),
  // above the cutoff
  ("exp_m1", 0x3b80, N, 0x3b80, 0b1000_0101),
  // the cutoff
  ("exp_m1", 0xbb7f, N, 0xbb7e, 0b1111_1001),
  // far inside the cutoff
  ("exp", 0x1, N, 0x3f80, 0b1000_0101),
  ("exp", 0x8001, N, 0x3f7f, 0b0111_0101),
  ("exp2", 0x1, N, 0x3f80, 0b1000_0101),
  ("exp2", 0x8001, N, 0x3f7f, 0b0111_0101),
  ("exp10", 0x1, N, 0x3f80, 0b1000_0101),
  ("exp10", 0x8001, N, 0x3f7f, 0b0111_0101),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  ("exp_m1", 0x8001, N, 0x8000, 0b1111_1001),
  ("exp_m1", 0xff7f, N, 0xbf7f, 0b0111_1001),
  ("exp_m1", 0xc280, N, 0xbf7f, 0b0111_1001),
  ("exp2_m1", 0xff7f, N, 0xbf7f, 0b0111_1001),
  ("exp2_m1", 0xc280, N, 0xbf7f, 0b0111_1001),
  ("exp10_m1", 0xff7f, N, 0xbf7f, 0b0111_1001),
  ("exp10_m1", 0xc280, N, 0xbf7f, 0b0111_1001),
  // 2^k - 1 far above the precision
  ("exp2_m1", 0x4280, N, 0x5f7f, 0b0111_0101),
  // the threshold of the range
  ("exp", 0x42b1, N, 0x7f4c, 0b1111_0101),
  ("exp", 0x42b2, N, 0x7f7f, 0b0111_0101),
  // 2^(emax + 1)
  ("exp2", 0x4300, N, 0x7f7f, 0b0111_0101),
  // half the least subnormal: a tie
  ("exp2", 0xc306, N, 0x0, 0b1001_0101),
  // the threshold of the range
  ("exp10", 0x421a, N, 0x7f6d, 0b0111_0101),
  ("exp10", 0x421b, N, 0x7f7f, 0b0111_0101),
  ("exp", 0xc2b9, N, 0x0, 0b1111_0101),
  ("exp", 0xc2ba, N, 0x0, 0b1000_0101),
  ("exp10", 0xc221, N, 0x0, 0b1111_0101),
  ("exp10", 0xc222, N, 0x0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // 3p bits
  ("exp", 0x33ff_ffff, N, 0x3f80_0000, 0b1111_0101),
  // hard
  ("exp", 0xb3ff_ffff, N, 0x3f7f_fffe, 0b1000_0101),
  // 10^k of p + 1 bits or fewer
  ("exp10", 0x4120_0000, N, 0x5015_02f9, 0b0000_0000),
  // one more
  ("exp10", 0x4130_0000, N, 0x51ba_43b7, 0b0000_0101),
  // 0.1
  ("exp10", 0xbf80_0000, N, 0x3dcc_cccc, 0b1111_0101),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x41c0_0000, N, 0x4b7f_ffff, 0b0000_0000),
  // its negative
  ("exp2_m1", 0xc1c0_0000, N, 0xbf7f_ffff, 0b0000_0000),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x41c8_0000, N, 0x4bff_ffff, 0b0101_0101),
  // its negative
  ("exp2_m1", 0xc1c8_0000, N, 0xbf7f_ffff, 0b0101_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x41d0_0000, N, 0x4c7f_ffff, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xc1d0_0000, N, 0xbf7f_ffff, 0b0111_1001),
  // 2^x - 1 at the precision
  ("exp2_m1", 0x41d8_0000, N, 0x4cff_ffff, 0b0111_0101),
  // its negative
  ("exp2_m1", 0xc1d8_0000, N, 0xbf7f_ffff, 0b0111_1001),
  // above the cutoff
  ("exp_m1", 0x3380_0000, N, 0x3380_0000, 0b1000_0101),
  // the cutoff
  ("exp_m1", 0xb37f_ffff, N, 0xb37f_fffe, 0b1111_1001),
  // far inside the cutoff
  ("exp", 0x1, N, 0x3f80_0000, 0b1000_0101),
  ("exp", 0x8000_0001, N, 0x3f7f_ffff, 0b0111_0101),
  ("exp2", 0x1, N, 0x3f80_0000, 0b1000_0101),
  ("exp2", 0x8000_0001, N, 0x3f7f_ffff, 0b0111_0101),
  ("exp10", 0x1, N, 0x3f80_0000, 0b1000_0101),
  ("exp10", 0x8000_0001, N, 0x3f7f_ffff, 0b0111_0101),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  ("exp_m1", 0x8000_0001, N, 0x8000_0000, 0b1111_1001),
  ("exp_m1", 0xff7f_ffff, N, 0xbf7f_ffff, 0b0111_1001),
  ("exp_m1", 0xc280_0000, N, 0xbf7f_ffff, 0b0111_1001),
  ("exp2_m1", 0xff7f_ffff, N, 0xbf7f_ffff, 0b0111_1001),
  ("exp2_m1", 0xc280_0000, N, 0xbf7f_ffff, 0b0111_1001),
  ("exp10_m1", 0xff7f_ffff, N, 0xbf7f_ffff, 0b0111_1001),
  ("exp10_m1", 0xc280_0000, N, 0xbf7f_ffff, 0b0111_1001),
  // 2^k - 1 far above the precision
  ("exp2_m1", 0x4280_0000, N, 0x5f7f_ffff, 0b0111_0101),
  // the threshold of the range
  ("exp", 0x42b1_7217, N, 0x7f7f_ff84, 0b1000_0101),
  ("exp", 0x42b1_7218, N, 0x7f7f_ffff, 0b0111_0101),
  // 2^(emax + 1)
  ("exp2", 0x4300_0000, N, 0x7f7f_ffff, 0b0111_0101),
  // half the least subnormal: a tie
  ("exp2", 0xc316_0000, N, 0x0, 0b1001_0101),
  // the threshold of the range
  ("exp10", 0x421a_209a, N, 0x7f7f_ffb3, 0b0000_0101),
  ("exp10", 0x421a_209b, N, 0x7f7f_ffff, 0b0111_0101),
  ("exp", 0xc2cf_f1b4, N, 0x0, 0b1111_0101),
  ("exp", 0xc2cf_f1b5, N, 0x0, 0b1000_0101),
  ("exp10", 0xc234_9e35, N, 0x0, 0b1111_0101),
  ("exp10", 0xc234_9e36, N, 0x0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // 3p bits
  (
    "exp",
    0x3caf_ffff_ffff_ffff,
    N,
    0x3ff0_0000_0000_0000,
    0b1111_0101,
  ),
  // hard
  (
    "exp",
    0xbcaf_ffff_ffff_ffff,
    N,
    0x3fef_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // 10^k of p + 1 bits or fewer
  (
    "exp10",
    0x4037_0000_0000_0000,
    N,
    0x44b5_2d02_c7e1_4af6,
    0b1001_0101,
  ),
  // one more
  (
    "exp10",
    0x4038_0000_0000_0000,
    N,
    0x44ea_7843_79d9_9db4,
    0b1000_0101,
  ),
  // 0.1
  (
    "exp10",
    0xbff0_0000_0000_0000,
    N,
    0x3fb9_9999_9999_9999,
    0b0111_0101,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x404a_8000_0000_0000,
    N,
    0x433f_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // its negative
  (
    "exp2_m1",
    0xc04a_8000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x404b_0000_0000_0000,
    N,
    0x434f_ffff_ffff_ffff,
    0b0101_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc04b_0000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0101_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x404b_8000_0000_0000,
    N,
    0x435f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc04b_8000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x404c_0000_0000_0000,
    N,
    0x436f_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc04c_0000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // above the cutoff
  (
    "exp_m1",
    0x3ca0_0000_0000_0000,
    N,
    0x3ca0_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "exp_m1",
    0xbc9f_ffff_ffff_ffff,
    N,
    0xbc9f_ffff_ffff_fffe,
    0b1111_1001,
  ),
  // far inside the cutoff
  ("exp", 0x1, N, 0x3ff0_0000_0000_0000, 0b1000_0101),
  (
    "exp",
    0x8000_0000_0000_0001,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp2", 0x1, N, 0x3ff0_0000_0000_0000, 0b1000_0101),
  (
    "exp2",
    0x8000_0000_0000_0001,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp10", 0x1, N, 0x3ff0_0000_0000_0000, 0b1000_0101),
  (
    "exp10",
    0x8000_0000_0000_0001,
    N,
    0x3fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  (
    "exp_m1",
    0x8000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "exp_m1",
    0xffef_ffff_ffff_ffff,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp_m1",
    0xc080_0000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xffef_ffff_ffff_ffff,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xc080_0000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xffef_ffff_ffff_ffff,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xc080_0000_0000_0000,
    N,
    0xbfef_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^k - 1 far above the precision
  (
    "exp2_m1",
    0x4080_0000_0000_0000,
    N,
    0x5fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "exp",
    0x4086_2e42_fefa_39ef,
    N,
    0x7fef_ffff_ffff_ff2a,
    0b1000_0101,
  ),
  (
    "exp",
    0x4086_2e42_fefa_39f0,
    N,
    0x7fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2^(emax + 1)
  (
    "exp2",
    0x4090_0000_0000_0000,
    N,
    0x7fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // half the least subnormal: a tie
  ("exp2", 0xc090_cc00_0000_0000, N, 0x0, 0b1001_0101),
  // the threshold of the range
  (
    "exp10",
    0x4073_4413_509f_79fe,
    N,
    0x7fef_ffff_ffff_fba0,
    0b1111_0101,
  ),
  (
    "exp10",
    0x4073_4413_509f_79ff,
    N,
    0x7fef_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp", 0xc087_4910_d52d_3051, N, 0x0, 0b1111_0101),
  ("exp", 0xc087_4910_d52d_3052, N, 0x0, 0b1000_0101),
  ("exp10", 0xc074_39b7_46e3_6b52, N, 0x0, 0b1111_0101),
  ("exp10", 0xc074_39b7_46e3_6b53, N, 0x0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // 3p bits
  (
    "exp",
    0x3fbf_ffff_ffff_ffff_ffff,
    N,
    0x3fff_8000_0000_0000_0000,
    0b1111_0101,
  ),
  // hard
  (
    "exp",
    0xbfbf_ffff_ffff_ffff_ffff,
    N,
    0x3ffe_ffff_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // 10^k of p + 1 bits or fewer
  (
    "exp10",
    0x4003_d800_0000_0000_0000,
    N,
    0x4058_cecb_8f27_f420_0f3a,
    0b0000_0000,
  ),
  // one more
  (
    "exp10",
    0x4003_e000_0000_0000_0000,
    N,
    0x405c_813f_3978_f894_0984,
    0b1000_0101,
  ),
  // 0.1
  (
    "exp10",
    0xbfff_8000_0000_0000_0000,
    N,
    0x3ffb_cccc_cccc_cccc_cccc,
    0b1111_0101,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_8000_0000_0000_0000,
    N,
    0x403e_ffff_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_8000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_8200_0000_0000_0000,
    N,
    0x403f_ffff_ffff_ffff_ffff,
    0b0101_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_8200_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0101_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_8400_0000_0000_0000,
    N,
    0x4040_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_8400_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_8600_0000_0000_0000,
    N,
    0x4041_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_8600_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // above the cutoff
  (
    "exp_m1",
    0x3fbf_8000_0000_0000_0000,
    N,
    0x3fbf_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "exp_m1",
    0xbfbe_ffff_ffff_ffff_ffff,
    N,
    0xbfbe_ffff_ffff_ffff_fffe,
    0b1111_1001,
  ),
  // far inside the cutoff
  ("exp", 0x1, N, 0x3fff_8000_0000_0000_0000, 0b1000_0101),
  (
    "exp",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp2", 0x1, N, 0x3fff_8000_0000_0000_0000, 0b1000_0101),
  (
    "exp2",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp10", 0x1, N, 0x3fff_8000_0000_0000_0000, 0b1000_0101),
  (
    "exp10",
    0x8000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  (
    "exp_m1",
    0x8000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "exp_m1",
    0xfffe_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp_m1",
    0xc00c_8000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xfffe_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xc00c_8000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xfffe_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xc00c_8000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^k - 1 far above the precision
  (
    "exp2_m1",
    0x400c_8000_0000_0000_0000,
    N,
    0x5ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "exp",
    0x400c_b172_17f7_d1cf_79ab,
    N,
    0x7ffe_ffff_ffff_ffff_cd87,
    0b0000_0101,
  ),
  (
    "exp",
    0x400c_b172_17f7_d1cf_79ac,
    N,
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2^(emax + 1)
  (
    "exp2",
    0x400d_8000_0000_0000_0000,
    N,
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // half the least subnormal: a tie
  ("exp2", 0xc00d_807c_0000_0000_0000, N, 0x0, 0b1001_0101),
  // the threshold of the range
  (
    "exp10",
    0x400b_9a20_9a84_fbcf_f798,
    N,
    0x7ffe_ffff_ffff_ffff_d6af,
    0b0111_0101,
  ),
  (
    "exp10",
    0x400b_9a20_9a84_fbcf_f799,
    N,
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp", 0xc00c_b21d_fe7f_09e2_baa9, N, 0x0, 0b1111_0101),
  ("exp", 0xc00c_b21d_fe7f_09e2_baaa, N, 0x0, 0b1000_0101),
  ("exp10", 0xc00b_9ab5_ea1a_aca3_e910, N, 0x0, 0b1111_0101),
  ("exp10", 0xc00b_9ab5_ea1a_aca3_e911, N, 0x0, 0b1000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // 3p bits
  (
    "exp",
    0x3f8e_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1111_0101,
  ),
  // hard
  (
    "exp",
    0xbf8e_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // 10^k of p + 1 bits or fewer
  (
    "exp10",
    0x4004_8800_0000_0000_0000_0000_0000_0000,
    N,
    0x40a1_b5e7_e08c_a3a8_f698_7819_baec_be22,
    0b1001_0101,
  ),
  // one more
  (
    "exp10",
    0x4004_9000_0000_0000_0000_0000_0000_0000,
    N,
    0x40a5_11b0_ec57_e649_9a1f_4b10_14d3_f6d5,
    0b0111_0101,
  ),
  // 0.1
  (
    "exp10",
    0xbfff_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3ffb_9999_9999_9999_9999_9999_9999_9999,
    0b0111_0101,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_c400_0000_0000_0000_0000_0000_0000,
    N,
    0x406f_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_c400_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0000,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_c800_0000_0000_0000_0000_0000_0000,
    N,
    0x4070_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0101_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_c800_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0101_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_cc00_0000_0000_0000_0000_0000_0000,
    N,
    0x4071_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_cc00_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^x - 1 at the precision
  (
    "exp2_m1",
    0x4005_d000_0000_0000_0000_0000_0000_0000,
    N,
    0x4072_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // its negative
  (
    "exp2_m1",
    0xc005_d000_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // above the cutoff
  (
    "exp_m1",
    0x3f8e_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3f8e_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "exp_m1",
    0xbf8d_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbf8d_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1111_1001,
  ),
  // far inside the cutoff
  (
    "exp",
    0x1,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "exp",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "exp2",
    0x1,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "exp2",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "exp10",
    0x1,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  (
    "exp10",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  ("exp_m1", 0x1, N, 0x1, 0b0000_0101),
  (
    "exp_m1",
    0x8000_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x8000_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  (
    "exp_m1",
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp_m1",
    0xc00c_0000_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp2_m1",
    0xc00c_0000_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  (
    "exp10_m1",
    0xc00c_0000_0000_0000_0000_0000_0000_0000,
    N,
    0xbffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_1001,
  ),
  // 2^k - 1 far above the precision
  (
    "exp2_m1",
    0x400c_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x5ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // the threshold of the range
  (
    "exp",
    0x400c_62e4_2fef_a39e_f357_93c7_6730_07e5,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_c4a8,
    0b1000_0101,
  ),
  (
    "exp",
    0x400c_62e4_2fef_a39e_f357_93c7_6730_07e6,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 2^(emax + 1)
  (
    "exp2",
    0x400d_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // half the least subnormal: a tie
  (
    "exp2",
    0xc00d_01bc_0000_0000_0000_0000_0000_0000,
    N,
    0x0,
    0b1001_0101,
  ),
  // the threshold of the range
  (
    "exp10",
    0x400b_3441_3509_f79f_ef31_1f12_b358_16f9,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_f5f1,
    0b0111_0101,
  ),
  (
    "exp10",
    0x400b_3441_3509_f79f_ef31_1f12_b358_16fa,
    N,
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  (
    "exp",
    0xc00c_654b_b3b2_c73e_bb05_9fab_b506_ff33,
    N,
    0x0,
    0b1111_0101,
  ),
  (
    "exp",
    0xc00c_654b_b3b2_c73e_bb05_9fab_b506_ff34,
    N,
    0x0,
    0b1000_0101,
  ),
  (
    "exp10",
    0xc00b_3657_d621_f4e9_6893_f844_97c7_23c0,
    N,
    0x0,
    0b1111_0101,
  ),
  (
    "exp10",
    0xc00b_3657_d621_f4e9_6893_f844_97c7_23c1,
    N,
    0x0,
    0b1000_0101,
  ),
];
