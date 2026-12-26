//! `hypot` and `recip_sqrt`. Generated from MPFR 4.2.2: never edit a value.

use super::{
  Digests, Row,
  Second::{Float as F, None as N},
  Stream,
};

/// Every encoding of `f8e4m3`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E4M3: &[Digests] = &[("recip_sqrt", &[0x5faa_88c2_652f_ca42])];

/// Every encoding of `f8e5m2`, in order, in blocks of 256.
pub(in super::super) const ONE_F8E5M2: &[Digests] = &[("recip_sqrt", &[0x35ce_e37f_1442_31a5])];

/// Every encoding of `bf16`, in order, in blocks of 4096.
pub(in super::super) const ONE_BF16: &[Digests] = &[(
  "recip_sqrt",
  &[
    0xfd0b_d91c_fea6_81ff,
    0x749e_be5d_fb77_b6d5,
    0x99a9_4cf5_79be_c435,
    0x9d4a_086c_dc6f_c515,
    0x8763_0d15_9f86_75b5,
    0x55e1_d027_6b39_9395,
    0xbb30_8be6_961b_94b5,
    0xca3e_e0a2_237f_6315,
    0x89ff_cc36_f97e_b525,
    0x1ad3_b990_d894_2325,
    0x1ad3_b990_d894_2325,
    0x1ad3_b990_d894_2325,
    0x1ad3_b990_d894_2325,
    0x1ad3_b990_d894_2325,
    0x1ad3_b990_d894_2325,
    0xc9f2_1eb5_7cc7_ca25,
  ],
)];

/// Every encoding of `f16`, in order, in blocks of 4096.
pub(in super::super) const ONE_F16: &[Digests] = &[(
  "recip_sqrt",
  &[
    0xfb43_a8f6_446e_c02f,
    0x530b_5c28_d815_4e89,
    0x63d7_dfb7_83a5_5dc9,
    0xc941_9328_4437_43e9,
    0x9020_a5a7_7746_4ee9,
    0xf0e5_42df_fa95_8a49,
    0x3a07_0faf_2dbe_86c9,
    0xfa6a_086f_02eb_9095,
    0xb3d4_d719_2476_6365,
    0xf660_46f2_a106_2325,
    0xf660_46f2_a106_2325,
    0xf660_46f2_a106_2325,
    0xf660_46f2_a106_2325,
    0xf660_46f2_a106_2325,
    0xf660_46f2_a106_2325,
    0x8edb_675f_27e1_5925,
  ],
)];

/// Every pair of encodings of `f8e4m3`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E4M3: &[Digests] = &[(
  "hypot",
  &[
    0xff40_c92c_fd1f_4fbd,
    0xfc0e_8e56_2ce0_0f81,
    0xbdd0_69b2_df6b_137d,
    0xef38_9eec_75da_1c5d,
    0xcc7d_9790_2f46_17bd,
    0x0c63_da42_4833_57dd,
    0x6075_d790_5f79_c57d,
    0x51bf_641a_3eea_df61,
    0xff40_c92c_fd1f_4fbd,
    0xfc0e_8e56_2ce0_0f81,
    0xbdd0_69b2_df6b_137d,
    0xef38_9eec_75da_1c5d,
    0xcc7d_9790_2f46_17bd,
    0x0c63_da42_4833_57dd,
    0x6075_d790_5f79_c57d,
    0x1642_35d4_b83a_df61,
  ],
)];

/// Every pair of encodings of `f8e5m2`, the second one innermost, in blocks of 4096.
pub(in super::super) const PAIRS_F8E5M2: &[Digests] = &[(
  "hypot",
  &[
    0xe9b1_e655_bd83_6289,
    0xed0d_4607_124e_a645,
    0xef4e_d1f4_7cff_ad45,
    0xfc7e_5cad_7ce8_acc5,
    0x2fc5_c2af_662a_b6c5,
    0xffd0_7f52_08fc_1645,
    0xbb68_20e4_2f3f_bc45,
    0x6b9a_0882_bfa3_67d1,
    0xe9b1_e655_bd83_6289,
    0xed0d_4607_124e_a645,
    0xef4e_d1f4_7cff_ad45,
    0xfc7e_5cad_7ce8_acc5,
    0x2fc5_c2af_662a_b6c5,
    0xffd0_7f52_08fc_1645,
    0xbb68_20e4_2f3f_bc45,
    0xf2c9_1ed3_2ee4_5dd1,
  ],
)];

/// 1024 calls with operands of `f16`.
pub(in super::super) const STREAMS_F16: &[Stream] = &[(
  "hypot",
  0x47eb_f133_6e77_d976,
  &[-9, 9, -9, 9],
  0xad22_84f3_abb7_b448,
)];

/// 1024 calls with operands of `bf16`.
pub(in super::super) const STREAMS_BF16: &[Stream] = &[(
  "hypot",
  0x11a8_d93c_db83_2cf6,
  &[-9, 9, -9, 9],
  0xfd10_0b2e_3edf_3230,
)];

/// 1024 calls with operands of `f32`.
pub(in super::super) const STREAMS_F32: &[Stream] = &[
  (
    "hypot",
    0x891b_d479_0d77_e150,
    &[-9, 9, -9, 9],
    0xbcb4_504c_3aef_6b91,
  ),
  (
    "recip_sqrt",
    0x0473_96b6_4a17_2590,
    &[-124, 127],
    0xb424_dc89_7092_84d3,
  ),
];

/// 1024 calls with operands of `f64`.
pub(in super::super) const STREAMS_F64: &[Stream] = &[
  (
    "hypot",
    0x5a03_e479_8dcd_ce47,
    &[-9, 9, -9, 9],
    0x6e50_0f90_e437_d929,
  ),
  (
    "recip_sqrt",
    0x33a7_e0ea_2411_9a1d,
    &[-1020, 1023],
    0xc1e4_606b_fb12_ff38,
  ),
];

/// 1024 calls with operands of `f80`.
pub(in super::super) const STREAMS_F80: &[Stream] = &[
  (
    "hypot",
    0xea77_d63b_9589_f995,
    &[-9, 9, -9, 9],
    0xd32a_2de6_a01e_a030,
  ),
  (
    "recip_sqrt",
    0xb057_81be_36b8_d857,
    &[-3998, 4000],
    0x82dc_2872_2d6f_9894,
  ),
];

/// 1024 calls with operands of `f128`.
pub(in super::super) const STREAMS_F128: &[Stream] = &[
  (
    "hypot",
    0x686d_f71a_03e5_c29e,
    &[-9, 9, -9, 9],
    0x2830_d7af_d196_50d6,
  ),
  (
    "recip_sqrt",
    0x8f25_ad85_fa5d_42ea,
    &[-3998, 4000],
    0x52f6_26fc_6907_95ba,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f16`.
pub(in super::super) const ROWS_F16: &[Row] = &[
  // exact
  ("hypot", 0x4200, F(0xc400), 0x4500, 0b0000_0000),
  // exact; a tie at p = 3
  ("hypot", 0x4500, F(0x4a00), 0x4a80, 0b0000_0000),
  // under the cutoff
  ("hypot", 0x3c00, F(0x2000), 0x3c00, 0b1000_0101),
  // the cutoff
  ("hypot", 0x3c00, F(0x1800), 0x3c00, 0b1000_0101),
  // exact
  ("recip_sqrt", 0x2c00, N, 0x4400, 0b0000_0000),
  // next to one
  ("recip_sqrt", 0x3bff, N, 0x3c00, 0b1000_0101),
  // far inside the cutoff
  ("hypot", 0x7bff, F(0x1), 0x7bff, 0b0000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `bf16`.
pub(in super::super) const ROWS_BF16: &[Row] = &[
  // exact
  ("hypot", 0x4040, F(0xc080), 0x40a0, 0b0000_0000),
  // exact; a tie at p = 3
  ("hypot", 0x40a0, F(0x4140), 0x4150, 0b0000_0000),
  // under the cutoff
  ("hypot", 0x3f80, F(0x3d00), 0x3f80, 0b1000_0101),
  // the cutoff
  ("hypot", 0x3f80, F(0x3c00), 0x3f80, 0b1000_0101),
  // exact
  ("recip_sqrt", 0x3d80, N, 0x4080, 0b0000_0000),
  // next to one
  ("recip_sqrt", 0x3f7f, N, 0x3f80, 0b1000_0101),
  // far inside the cutoff
  ("hypot", 0x7f7f, F(0x1), 0x7f7f, 0b0000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f32`.
pub(in super::super) const ROWS_F32: &[Row] = &[
  // exact
  (
    "hypot",
    0x4040_0000,
    F(0xc080_0000),
    0x40a0_0000,
    0b0000_0000,
  ),
  // exact; a tie at p = 3
  (
    "hypot",
    0x40a0_0000,
    F(0x4140_0000),
    0x4150_0000,
    0b0000_0000,
  ),
  // under the cutoff
  (
    "hypot",
    0x3f80_0000,
    F(0x3900_0000),
    0x3f80_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "hypot",
    0x3f80_0000,
    F(0x3800_0000),
    0x3f80_0000,
    0b1000_0101,
  ),
  // exact
  ("recip_sqrt", 0x3d80_0000, N, 0x4080_0000, 0b0000_0000),
  // next to one
  ("recip_sqrt", 0x3f7f_ffff, N, 0x3f80_0000, 0b1000_0101),
  // far inside the cutoff
  ("hypot", 0x7f7f_ffff, F(0x1), 0x7f7f_ffff, 0b0000_0101),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f64`.
pub(in super::super) const ROWS_F64: &[Row] = &[
  // exact
  (
    "hypot",
    0x4008_0000_0000_0000,
    F(0xc010_0000_0000_0000),
    0x4014_0000_0000_0000,
    0b0000_0000,
  ),
  // exact; a tie at p = 3
  (
    "hypot",
    0x4014_0000_0000_0000,
    F(0x4028_0000_0000_0000),
    0x402a_0000_0000_0000,
    0b0000_0000,
  ),
  // under the cutoff
  (
    "hypot",
    0x3ff0_0000_0000_0000,
    F(0x3e30_0000_0000_0000),
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "hypot",
    0x3ff0_0000_0000_0000,
    F(0x3e10_0000_0000_0000),
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  // exact
  (
    "recip_sqrt",
    0x3fb0_0000_0000_0000,
    N,
    0x4010_0000_0000_0000,
    0b0000_0000,
  ),
  // next to one
  (
    "recip_sqrt",
    0x3fef_ffff_ffff_ffff,
    N,
    0x3ff0_0000_0000_0000,
    0b1000_0101,
  ),
  // far inside the cutoff
  (
    "hypot",
    0x7fef_ffff_ffff_ffff,
    F(0x1),
    0x7fef_ffff_ffff_ffff,
    0b0000_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f80`.
pub(in super::super) const ROWS_F80: &[Row] = &[
  // exact
  (
    "hypot",
    0x4000_c000_0000_0000_0000,
    F(0xc001_8000_0000_0000_0000),
    0x4001_a000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact; a tie at p = 3
  (
    "hypot",
    0x4001_a000_0000_0000_0000,
    F(0x4002_c000_0000_0000_0000),
    0x4002_d000_0000_0000_0000,
    0b0000_0000,
  ),
  // under the cutoff
  (
    "hypot",
    0x3fff_8000_0000_0000_0000,
    F(0x3fde_8000_0000_0000_0000),
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "hypot",
    0x3fff_8000_0000_0000_0000,
    F(0x3fdc_8000_0000_0000_0000),
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // exact
  (
    "recip_sqrt",
    0x3ffb_8000_0000_0000_0000,
    N,
    0x4001_8000_0000_0000_0000,
    0b0000_0000,
  ),
  // next to one
  (
    "recip_sqrt",
    0x3ffe_ffff_ffff_ffff_ffff,
    N,
    0x3fff_8000_0000_0000_0000,
    0b1000_0101,
  ),
  // far inside the cutoff
  (
    "hypot",
    0x7ffe_ffff_ffff_ffff_ffff,
    F(0x1),
    0x7ffe_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
];

/// Hard cases, exact cases, cutoffs and the ends of the range of `f128`.
pub(in super::super) const ROWS_F128: &[Row] = &[
  // exact
  (
    "hypot",
    0x4000_8000_0000_0000_0000_0000_0000_0000,
    F(0xc001_0000_0000_0000_0000_0000_0000_0000),
    0x4001_4000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // exact; a tie at p = 3
  (
    "hypot",
    0x4001_4000_0000_0000_0000_0000_0000_0000,
    F(0x4002_8000_0000_0000_0000_0000_0000_0000),
    0x4002_a000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // under the cutoff
  (
    "hypot",
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    F(0x3fc5_0000_0000_0000_0000_0000_0000_0000),
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the cutoff
  (
    "hypot",
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    F(0x3fc3_0000_0000_0000_0000_0000_0000_0000),
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // exact
  (
    "recip_sqrt",
    0x3ffb_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x4001_0000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // next to one
  (
    "recip_sqrt",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // far inside the cutoff
  (
    "hypot",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    F(0x1),
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
];
