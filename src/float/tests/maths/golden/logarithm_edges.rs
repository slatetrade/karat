//! Operands of the logarithms next to one and next to the largest exact power of ten, the ends of the
//! range, and what is next to the middle of two numbers. Generated from MPFR 4.2.2: never edit a
//! value.

use super::{
  Row,
  Second::{Float as F, None as N},
};

/// Rows of `f16`.
pub(in super::super) const EDGES_F16: &[Row] = &[
  // one, -2
  ("ln", 0x3bfe, N, 0x9400, 0b1111_1001),
  // one, -1
  ("ln", 0x3bff, N, 0x9000, 0b1000_1001),
  // one, +1
  ("ln", 0x3c01, N, 0x13ff, 0b0000_0101),
  // one, +2
  ("ln", 0x3c02, N, 0x17fe, 0b1000_0101),
  // one, -1
  ("log2", 0x3bff, N, 0x91c5, 0b0111_1001),
  // one, +1
  ("log2", 0x3c01, N, 0x15c4, 0b1111_0101),
  // one, -1
  ("log10", 0x3bff, N, 0x8af3, 0b0000_1001),
  // one, +1
  ("log10", 0x3c01, N, 0xef2, 0b1000_0101),
  // 10^4, -1
  ("log10", 0x70e1, N, 0x43ff, 0b0111_0101),
  // 10^4
  ("log10", 0x70e2, N, 0x4400, 0b0000_0000),
  // 10^4, +1
  ("log10", 0x70e3, N, 0x4400, 0b1000_0101),
  // the largest number
  ("ln", 0x7bff, N, 0x498b, 0b0111_0101),
  // the smallest number
  ("ln", 0x1, N, 0xcc28, 0b1111_1001),
  ("log10", 0x1, N, 0xc739, 0b0111_1001),
  // the middle of two numbers
  ("log", 0x3bfe, F(0x3c04), 0xb402, 0b1111_1001),
];

/// Rows of `bf16`.
pub(in super::super) const EDGES_BF16: &[Row] = &[
  // one, -2
  ("ln", 0x3f7e, N, 0xbc00, 0b1111_1001),
  // one, -1
  ("ln", 0x3f7f, N, 0xbb80, 0b1000_1001),
  // one, +1
  ("ln", 0x3f81, N, 0x3bff, 0b0000_0101),
  // one, +2
  ("ln", 0x3f82, N, 0x3c7e, 0b1000_0101),
  // one, -1
  ("log2", 0x3f7f, N, 0xbbb9, 0b0000_1001),
  // one, +1
  ("log2", 0x3f81, N, 0x3c37, 0b0111_0101),
  // one, -1
  ("log10", 0x3f7f, N, 0xbade, 0b1111_1001),
  // one, +1
  ("log10", 0x3f81, N, 0x3b5d, 0b0000_0101),
  // 10^3, -1
  ("log10", 0x4479, N, 0x403f, 0b0111_0101),
  // 10^3
  ("log10", 0x447a, N, 0x4040, 0b0000_0000),
  // 10^3, +1
  ("log10", 0x447b, N, 0x4040, 0b1000_0101),
  // the largest number
  ("ln", 0x7f7f, N, 0x42b1, 0b0000_0101),
  // the smallest number
  ("ln", 0x1, N, 0xc2b8, 0b1000_1001),
  ("log10", 0x1, N, 0xc220, 0b1000_1001),
  // the middle of two numbers
  ("log", 0x3f7e, F(0x3f84), 0xbe82, 0b1111_1001),
];

/// Rows of `f32`.
pub(in super::super) const EDGES_F32: &[Row] = &[
  // one, -2
  ("ln", 0x3f7f_fffe, N, 0xb400_0000, 0b1111_1001),
  // one, -1
  ("ln", 0x3f7f_ffff, N, 0xb380_0000, 0b1000_1001),
  // one, +1
  ("ln", 0x3f80_0001, N, 0x33ff_ffff, 0b0000_0101),
  // one, +2
  ("ln", 0x3f80_0002, N, 0x347f_fffe, 0b1000_0101),
  // one, -1
  ("log2", 0x3f7f_ffff, N, 0xb3b8_aa3b, 0b0111_1001),
  // one, +1
  ("log2", 0x3f80_0001, N, 0x3438_aa3a, 0b1000_0101),
  // one, -1
  ("log10", 0x3f7f_ffff, N, 0xb2de_5bd9, 0b0000_1001),
  // one, +1
  ("log10", 0x3f80_0001, N, 0x335e_5bd7, 0b0111_0101),
  // 10^10, -1
  ("log10", 0x5015_02f8, N, 0x411f_ffff, 0b0111_0101),
  // 10^10
  ("log10", 0x5015_02f9, N, 0x4120_0000, 0b0000_0000),
  // 10^10, +1
  ("log10", 0x5015_02fa, N, 0x4120_0000, 0b1000_0101),
  // the largest number
  ("ln", 0x7f7f_ffff, N, 0x42b1_7217, 0b0111_0101),
  // the smallest number
  ("ln", 0x1, N, 0xc2ce_8ecf, 0b0111_1001),
  ("log10", 0x1, N, 0xc233_69f3, 0b0111_1001),
  // the middle of two numbers
  ("log", 0x3f7f_fffe, F(0x3f80_0004), 0xbe80_0002, 0b1111_1001),
];

/// Rows of `f64`.
pub(in super::super) const EDGES_F64: &[Row] = &[
  // one, -2
  (
    "ln",
    0x3fef_ffff_ffff_fffe,
    N,
    0xbcb0_0000_0000_0000,
    0b1111_1001,
  ),
  // one, -1
  (
    "ln",
    0x3fef_ffff_ffff_ffff,
    N,
    0xbca0_0000_0000_0000,
    0b1000_1001,
  ),
  // one, +1
  (
    "ln",
    0x3ff0_0000_0000_0001,
    N,
    0x3caf_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // one, +2
  (
    "ln",
    0x3ff0_0000_0000_0002,
    N,
    0x3cbf_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // one, -1
  (
    "log2",
    0x3fef_ffff_ffff_ffff,
    N,
    0xbca7_1547_652b_82fe,
    0b1000_1001,
  ),
  // one, +1
  (
    "log2",
    0x3ff0_0000_0000_0001,
    N,
    0x3cb7_1547_652b_82fd,
    0b0000_0101,
  ),
  // one, -1
  (
    "log10",
    0x3fef_ffff_ffff_ffff,
    N,
    0xbc8b_cb7b_1526_e50e,
    0b1111_1001,
  ),
  // one, +1
  (
    "log10",
    0x3ff0_0000_0000_0001,
    N,
    0x3c9b_cb7b_1526_e50d,
    0b0000_0101,
  ),
  // 10^22, -1
  (
    "log10",
    0x4480_f0cf_064d_d591,
    N,
    0x4035_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 10^22
  (
    "log10",
    0x4480_f0cf_064d_d592,
    N,
    0x4036_0000_0000_0000,
    0b0000_0000,
  ),
  // 10^22, +1
  (
    "log10",
    0x4480_f0cf_064d_d593,
    N,
    0x4036_0000_0000_0000,
    0b1000_0101,
  ),
  // the largest number
  (
    "ln",
    0x7fef_ffff_ffff_ffff,
    N,
    0x4086_2e42_fefa_39ef,
    0b0000_0101,
  ),
  // the smallest number
  ("ln", 0x1, N, 0xc087_4385_446d_71c3, 0b0000_1001),
  ("log10", 0x1, N, 0xc074_34e6_420f_4373, 0b0111_1001),
  // the middle of two numbers
  (
    "log",
    0x3fef_ffff_ffff_fffe,
    F(0x3ff0_0000_0000_0004),
    0xbfd0_0000_0000_0002,
    0b1111_1001,
  ),
];

/// Rows of `f80`.
pub(in super::super) const EDGES_F80: &[Row] = &[
  // one, -2
  (
    "ln",
    0x3ffe_ffff_ffff_ffff_fffe,
    N,
    0xbfc0_8000_0000_0000_0000,
    0b1111_1001,
  ),
  // one, -1
  (
    "ln",
    0x3ffe_ffff_ffff_ffff_ffff,
    N,
    0xbfbf_8000_0000_0000_0000,
    0b1000_1001,
  ),
  // one, +1
  (
    "ln",
    0x3fff_8000_0000_0000_0001,
    N,
    0x3fbf_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // one, +2
  (
    "ln",
    0x3fff_8000_0000_0000_0002,
    N,
    0x3fc0_ffff_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // one, -1
  (
    "log2",
    0x3ffe_ffff_ffff_ffff_ffff,
    N,
    0xbfbf_b8aa_3b29_5c17_f0bc,
    0b1000_1001,
  ),
  // one, +1
  (
    "log2",
    0x3fff_8000_0000_0000_0001,
    N,
    0x3fc0_b8aa_3b29_5c17_f0bb,
    0b0000_0101,
  ),
  // one, -1
  (
    "log10",
    0x3ffe_ffff_ffff_ffff_ffff,
    N,
    0xbfbd_de5b_d8a9_3728_7195,
    0b0111_1001,
  ),
  // one, +1
  (
    "log10",
    0x3fff_8000_0000_0000_0001,
    N,
    0x3fbe_de5b_d8a9_3728_7194,
    0b1000_0101,
  ),
  // 10^27, -1
  (
    "log10",
    0x4058_cecb_8f27_f420_0f39,
    N,
    0x4003_d7ff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 10^27
  (
    "log10",
    0x4058_cecb_8f27_f420_0f3a,
    N,
    0x4003_d800_0000_0000_0000,
    0b0000_0000,
  ),
  // 10^27, +1
  (
    "log10",
    0x4058_cecb_8f27_f420_0f3b,
    N,
    0x4003_d800_0000_0000_0000,
    0b1000_0101,
  ),
  // the largest number
  (
    "ln",
    0x7ffe_ffff_ffff_ffff_ffff,
    N,
    0x400c_b172_17f7_d1cf_79ab,
    0b0111_0101,
  ),
  // the smallest number
  ("ln", 0x1, N, 0xc00c_b21b_38b6_aa03_736b, 0b0111_1001),
  ("log10", 0x1, N, 0xc00b_9ab3_8198_428f_f9d0, 0b1111_1001),
  // the middle of two numbers
  (
    "log",
    0x3ffe_ffff_ffff_ffff_fffe,
    F(0x3fff_8000_0000_0000_0004),
    0xbffd_8000_0000_0000_0002,
    0b1111_1001,
  ),
  // the smallest operand above the cutoff
  (
    "ln_1p",
    0x3fbf_8000_0000_0000_0000,
    N,
    0x3fbe_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];

/// Rows of `f128`.
pub(in super::super) const EDGES_F128: &[Row] = &[
  // one, -2
  (
    "ln",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    N,
    0xbf8f_0000_0000_0000_0000_0000_0000_0000,
    0b1111_1001,
  ),
  // one, -1
  (
    "ln",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbf8e_0000_0000_0000_0000_0000_0000_0000,
    0b1000_1001,
  ),
  // one, +1
  (
    "ln",
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3f8e_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0000_0101,
  ),
  // one, +2
  (
    "ln",
    0x3fff_0000_0000_0000_0000_0000_0000_0002,
    N,
    0x3f8f_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    0b1000_0101,
  ),
  // one, -1
  (
    "log2",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbf8e_7154_7652_b82f_e177_7d0f_fda0_d23a,
    0b1111_1001,
  ),
  // one, +1
  (
    "log2",
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3f8f_7154_7652_b82f_e177_7d0f_fda0_d239,
    0b0111_0101,
  ),
  // one, -1
  (
    "log10",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0xbf8c_bcb7_b152_6e50_e32a_6ab7_555f_5a68,
    0b1000_1001,
  ),
  // one, +1
  (
    "log10",
    0x3fff_0000_0000_0000_0000_0000_0000_0001,
    N,
    0x3f8d_bcb7_b152_6e50_e32a_6ab7_555f_5a66,
    0b1111_0101,
  ),
  // 10^48, -1
  (
    "log10",
    0x409e_5e53_1a0a_1c87_2bad_2ce1_6256_fe81,
    N,
    0x4004_7fff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
  // 10^48
  (
    "log10",
    0x409e_5e53_1a0a_1c87_2bad_2ce1_6256_fe82,
    N,
    0x4004_8000_0000_0000_0000_0000_0000_0000,
    0b0000_0000,
  ),
  // 10^48, +1
  (
    "log10",
    0x409e_5e53_1a0a_1c87_2bad_2ce1_6256_fe83,
    N,
    0x4004_8000_0000_0000_0000_0000_0000_0000,
    0b1000_0101,
  ),
  // the largest number
  (
    "ln",
    0x7ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    N,
    0x400c_62e4_2fef_a39e_f357_93c7_6730_07e5,
    0b0111_0101,
  ),
  // the smallest number
  (
    "ln",
    0x1,
    N,
    0xc00c_6546_2822_0780_2c89_d24d_65e9_6273,
    0b0111_1001,
  ),
  (
    "log10",
    0x1,
    N,
    0xc00b_3653_051d_20c1_8a14_3b80_1b7c_5660,
    0b1111_1001,
  ),
  // the middle of two numbers
  (
    "log",
    0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_fffe,
    F(0x3fff_0000_0000_0000_0000_0000_0000_0004),
    0xbffd_0000_0000_0000_0000_0000_0000_0002,
    0b1111_1001,
  ),
  // the smallest operand above the cutoff
  (
    "ln_1p",
    0x3f8e_0000_0000_0000_0000_0000_0000_0000,
    N,
    0x3f8d_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
    0b0111_0101,
  ),
];
