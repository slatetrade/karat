//! Behavioural integration tests for fixed-width unsigned and signed integers: ordering and
//! clamping, multi-limb division, partial-top-byte slice decoding, string parsing and error
//! precedence, wide floating-point boundary conversions and non-finite float rejection, wide
//! greatest common divisor, and `num-traits` checked shifts on signed integers.

mod ordering {
  use karat::{
    Int, Uint, i0, i1, i7, i256, n,
    typenum::{U64, U256},
    u0, u1, u7, u256,
  };

  fn assert_ord_ops<T: Ord + Copy + core::fmt::Debug>(lo: T, mid: T, hi: T) {
    assert!(lo < mid && mid < hi);

    assert_eq!(lo.min(hi), lo);
    assert_eq!(hi.min(lo), lo);
    assert_eq!(mid.min(mid), mid);

    assert_eq!(lo.max(hi), hi);
    assert_eq!(hi.max(lo), hi);
    assert_eq!(mid.max(mid), mid);

    assert_eq!(lo.clamp(mid, hi), mid);
    assert_eq!(mid.clamp(lo, hi), mid);
    assert_eq!(hi.clamp(lo, mid), mid);
    assert_eq!(lo.clamp(lo, hi), lo);
    assert_eq!(hi.clamp(lo, hi), hi);
    assert_eq!(lo.clamp(mid, mid), mid);
    assert_eq!(hi.clamp(mid, mid), mid);
  }

  #[test]
  fn uint_and_int_min_max_clamp() {
    assert_eq!(u0::ZERO.min(u0::ZERO), u0::ZERO);
    assert_eq!(u0::ZERO.max(u0::ZERO), u0::ZERO);
    assert_eq!(u0::ZERO.clamp(u0::ZERO, u0::ZERO), u0::ZERO);
    assert_eq!(i0::ZERO.min(i0::ZERO), i0::ZERO);
    assert_eq!(i0::ZERO.max(i0::ZERO), i0::ZERO);
    assert_eq!(i0::ZERO.clamp(i0::ZERO, i0::ZERO), i0::ZERO);

    assert_eq!(u1::ZERO.min(u1::ONE), u1::ZERO);
    assert_eq!(u1::ZERO.max(u1::ONE), u1::ONE);
    assert_eq!(u1::ONE.clamp(u1::ZERO, u1::ZERO), u1::ZERO);
    assert_eq!(i1::MIN.min(i1::ZERO), i1::MIN);
    assert_eq!(i1::MIN.max(i1::ZERO), i1::ZERO);
    assert_eq!(i1::ZERO.clamp(i1::MIN, i1::MIN), i1::MIN);

    assert_ord_ops(u7::ZERO, u7::new(63), u7::MAX);
    assert_ord_ops(i7::MIN, i7::new(-1), i7::MAX);
    assert_ord_ops(i7::new(-40), i7::ZERO, i7::new(40));

    assert_ord_ops(
      Uint::<U64>::ZERO,
      Uint::<U64>::new(1u64 << 63),
      Uint::<U64>::MAX,
    );
    assert_ord_ops(Int::<U64>::MIN, Int::<U64>::new(-1), Int::<U64>::MAX);

    // Multi-limb values differing only in the high limb vs only in the low limb.
    let u_lo = u256::from_limbs([u64::MAX, 0, 0, 1]);
    let u_mid = u256::from_limbs([0, 1, 0, 1]);
    let u_hi = u256::from_limbs([0, 0, 0, 2]);
    assert_ord_ops(u_lo, u_mid, u_hi);
    assert_ord_ops(u256::ZERO, n!(1_000_000 as u256), u256::MAX);

    let i_neg_hi = i256::from_limbs([0, 0, 0, 0x8000_0000_0000_0000]);
    let i_neg_lo = -i256::ONE;
    let i_pos = i256::from_limbs([1, 0, 0, 0x7fff_ffff_ffff_ffff]);
    assert_ord_ops(i_neg_hi, i_neg_lo, i_pos);
    assert_ord_ops(i256::MIN, i256::ZERO, i256::MAX);

    // Non-default array limb storages.
    type U256Bytes = Uint<U256, [u8; 32]>;
    type I256Words = Int<U256, [u32; 8]>;
    assert_ord_ops(
      U256Bytes::ZERO,
      U256Bytes::from_str_radix("100000000000000000000", 16).unwrap(),
      U256Bytes::MAX,
    );
    assert_ord_ops(I256Words::MIN, -I256Words::ONE, I256Words::MAX);
  }

  #[test]
  #[should_panic]
  fn uint_narrow_clamp_panics_when_min_exceeds_max() {
    let _ = u7::new(5).clamp(u7::new(10), u7::new(3));
  }

  #[test]
  #[should_panic]
  fn uint_wide_clamp_panics_when_min_exceeds_max() {
    let lo = u256::from_limbs([0, 0, 0, 2]);
    let hi = u256::from_limbs([u64::MAX, u64::MAX, u64::MAX, 1]);
    let _ = u256::ZERO.clamp(lo, hi);
  }

  #[test]
  #[should_panic]
  fn int_narrow_clamp_panics_when_min_exceeds_max() {
    let _ = i7::ZERO.clamp(i7::ONE, i7::new(-1));
  }

  #[test]
  #[should_panic]
  fn int_wide_clamp_panics_when_min_exceeds_max() {
    let lo = -i256::from_str_radix("2", 10).unwrap();
    let hi = -i256::from_str_radix("5", 10).unwrap();
    let _ = (-i256::from_str_radix("10", 10).unwrap()).clamp(lo, hi);
  }
}

mod division {
  use karat::{Uint, i512, typenum::U512, u512};

  // Seeded multi-limb 512-bit unsigned division vectors classified by a 64-bit-word model of
  // Knuth's Algorithm D: 10 single-add-back and 10 two-add-back inputs each at 5-by-4, 8-by-4,
  // and 3-by-2 words, plus `dividend = divisor + 1` boundaries across 2-, 4-, and 8-word divisors.
  const DIV_5X4_ONE_ADDBACK: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "5x4_ab1_0",
      [
        0x59ff_ffff_ffff_ffed,
        0xa1ff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0x02ff_ffff_ffff_ffff,
        0x0100_0000_0000_0000,
        0,
        0,
        0,
      ],
      [
        0xa5ff_ffff_ffff_ffff,
        0x03ff_ffff_ffff_ffff,
        0x0400_0000_0000_0000,
        0x0100_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0xa5ff_ffff_ffff_ffeb,
        0x03ff_ffff_ffff_ffff,
        0x0400_0000_0000_0000,
        0x0100_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_1",
      [
        0x0000_0000_006b_fff6,
        0xffff_ffff_ffc7_ffff,
        0x0000_0000_0000_ffff,
        0xffff_ffff_ffff_0000,
        0x0000_0000_0000_7fff,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffc9_ffff,
        0x0000_0000_0000_ffff,
        0,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffc9_fff3,
        0x0000_0000_0000_ffff,
        0,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_2",
      [
        0x0000_0000_0000_0059,
        0x0000_0000_0000_003a,
        0xffff_ffff_ffff_ffe1,
        0x7fff_ffff_ffff_fffc,
        0x7fff_ffff_ffff_ffff,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffdd,
        0xffff_ffff_ffff_ffe0,
        0xffff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffc, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffff_ffcd,
        0xffff_ffff_ffff_ffe0,
        0xffff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_3",
      [
        8,
        0xffff_ffff_ffff_ffdd,
        0xffff_ffff_ffff_fffd,
        4,
        1,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_ffe1, 3, 6, 1, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_ffca, 3, 6, 1, 0, 0, 0, 0],
    ),
    (
      "5x4_ab1_4",
      [
        0x8000_0000_0000_0001,
        0x8000_0000_0000_0000,
        0x7fff_ffff_ffff_fff9,
        0x3fff_ffff_ffff_ffff,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
      ],
      [
        0x7fff_ffff_ffff_fffa,
        0xffff_ffff_ffff_fff9,
        0x7fff_ffff_ffff_ffff,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x7fff_ffff_ffff_fff5,
        0xffff_ffff_ffff_fff9,
        0x7fff_ffff_ffff_ffff,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_5",
      [
        0x0007_ffff_ffff_ffe8,
        0xfff9_ffff_ffff_ffff,
        0xfffe_ffff_ffff_ffff,
        0x0000_7fff_ffff_ffff,
        0x0000_4000_0000_0000,
        0,
        0,
        0,
      ],
      [
        0xfffb_ffff_ffff_ffff,
        0x0000_ffff_ffff_ffff,
        0x0001_0000_0000_0000,
        0x0000_4000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [
        0xfffb_ffff_ffff_ffe5,
        0x0000_ffff_ffff_ffff,
        0x0001_0000_0000_0000,
        0x0000_4000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_6",
      [
        0x0000_00a7_ffff_fff6,
        0xffff_ffab_ffff_ffff,
        0xffff_ffef_ffff_ffff,
        0x0000_0005_ffff_ffff,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
      ],
      [
        0xffff_ffab_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0x0000_0007_ffff_ffff,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffab_ffff_fff3,
        0xffff_ffff_ffff_ffff,
        0x0000_0007_ffff_ffff,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_7",
      [
        0x0000_0000_0000_0045,
        0x0000_0000_0000_0018,
        0xffff_ffff_ffff_fff4,
        0xbfff_ffff_ffff_fffc,
        0x3fff_ffff_ffff_ffff,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffe8,
        0xffff_ffff_ffff_fff3,
        0xbfff_ffff_ffff_ffff,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffb, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffff_ffcd,
        0xffff_ffff_ffff_fff3,
        0xbfff_ffff_ffff_ffff,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_8",
      [
        0x0000_0000_0087_0001,
        0xffff_ffff_ffd2_ffff,
        0xffff_ffff_fffb_7fff,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_0000_7fff,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffd2_ffff,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_0001_7fff,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffc, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffd2_fffd,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_0001_7fff,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab1_9",
      [
        0x0000_0000_0032_ffe6,
        0xffff_ffff_ffee_ffff,
        0xffff_ffff_fff9_ffff,
        0x0000_0000_0000_7fff,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffee_ffff,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_0001_ffff,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffc, 0, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffee_ffe2,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_0001_ffff,
        0x0000_0000_0000_8000,
        0,
        0,
        0,
        0,
      ],
    ),
  ];
  const DIV_5X4_TWO_ADDBACKS: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "5x4_ab2_0",
      [
        0x0000_0000_0000_0086,
        0x0000_0000_0000_1090,
        0x0000_0000_0000_175d,
        0xffff_ffff_ffff_fef9,
        0xffff_ffff_ffff_ffe6,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff66,
        0xffff_ffff_ffff_ff13,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffe5,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff52,
        0xffff_ffff_ffff_ff13,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_1",
      [
        0x0000_0000_0000_003b,
        0x0000_0000_0000_1246,
        0x0000_0000_0000_18a4,
        0xffff_ffff_ffff_ff4d,
        0xffff_ffff_ffff_ffce,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffa5,
        0xffff_ffff_ffff_ff7f,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffcd,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff85,
        0xffff_ffff_ffff_ff7f,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_2",
      [
        0x0000_0000_0000_0055,
        0x0000_0000_0000_07ef,
        0x0000_0000_0000_0498,
        0xffff_ffff_ffff_ffa2,
        0xffff_ffff_ffff_ffef,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff8d,
        0xffff_ffff_ffff_ffb3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffee,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff6f,
        0xffff_ffff_ffff_ffb3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_3",
      [
        0x0000_0000_0000_00fc,
        0x0000_0000_0000_0340,
        0xffff_ffff_ffff_ffbf,
        0xffff_ffff_ffff_ffbb,
        0xffff_ffff_ffff_fffd,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff00,
        0xffff_ffff_ffff_ffbf,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffc,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fefc,
        0xffff_ffff_ffff_ffbf,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_4",
      [
        0x0000_0000_0000_0015,
        0x0000_0000_0000_073d,
        0x0000_0000_0000_02dc,
        0xffff_ffff_ffff_ffc4,
        0xffff_ffff_ffff_ffd9,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffd1,
        0xffff_ffff_ffff_ffeb,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffd8,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffb7,
        0xffff_ffff_ffff_ffeb,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_5",
      [
        1,
        0x0000_0000_0000_01e4,
        0x0000_0000_0000_0359,
        0xffff_ffff_ffff_ffbf,
        0xffff_ffff_ffff_ffec,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffea,
        0xffff_ffff_ffff_ffd3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffeb,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffd5,
        0xffff_ffff_ffff_ffd3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_6",
      [
        0x0000_0000_0000_00a7,
        0x0000_0000_0000_1fbe,
        0x0000_0000_0000_0cf8,
        0xffff_ffff_ffff_ff85,
        0xffff_ffff_ffff_ffd2,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff51,
        0xffff_ffff_ffff_ffb3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffd1,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff49,
        0xffff_ffff_ffff_ffb3,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_7",
      [
        0x0000_0000_0000_000c,
        0x0000_0000_0000_0356,
        0x0000_0000_0000_0a9c,
        0xffff_ffff_ffff_ff81,
        0xffff_ffff_ffff_ffe4,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffe5,
        0xffff_ffff_ffff_ff9d,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffe3,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffd6,
        0xffff_ffff_ffff_ff9d,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_8",
      [
        0x0000_0000_0000_0097,
        0x0000_0000_0000_1a28,
        0x0000_0000_0000_1cb8,
        0xffff_ffff_ffff_ff13,
        0xffff_ffff_ffff_ffda,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff55,
        0xffff_ffff_ffff_ff39,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffd9,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ff41,
        0xffff_ffff_ffff_ff39,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "5x4_ab2_9",
      [
        0xffff_ffff_ffff_fff8,
        0x0000_0000_0000_00dd,
        0x0000_0000_0000_0170,
        0xffff_ffff_ffff_ff3d,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fff1,
        0xffff_ffff_ffff_ff3f,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffd,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffda,
        0xffff_ffff_ffff_ff3f,
        0,
        1,
        0,
        0,
        0,
        0,
      ],
    ),
  ];
  const DIV_8X4_ONE_ADDBACK: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "8x4_ab1_0",
      [
        0x0000_0002_ffff_fff5,
        0x6872_5081_7ed4_53fd,
        0x84d2_07f5_2089_eebf,
        0xa7e1_6661_82bb_ca67,
        0xd240_dd70_d7af_7506,
        0xb68b_711d_129b_3b6f,
        0xa4e0_69ad_264e_e07d,
        0x0000_0000_1db8_fac8,
      ],
      [
        0xffff_fffc_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_7fff_ffff,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x140a_ab75_812b_ac02,
        0x112b_cb6a_2356_0ee0,
        0x3b71_f591_49c0_d35a,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_fffc_ffff_fff3,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_7fff_ffff,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_1",
      [
        0x2cfb_ea1e_26b1_5dd8,
        0xda6b_9e02_7216_8376,
        0xeedc_bfb0_7f80_bde5,
        0x0282_f46c_a684_7d2f,
        0xb164_a4c4_f054_e529,
        0x6001_834f_3065_e9df,
        0xffff_ffff_ffff_ffff,
        0x129d_65d9_ab3b_10e2,
      ],
      [
        0xffff_ffff_ffff_fff0,
        0xffff_ffff_ffff_ffe4,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x3d30_415e_1d94_ea21,
        0x2b17_d7d1_06f3_4caf,
        0xffff_ffff_ffff_fffe,
        0x253a_cbb3_5676_21c5,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffe8,
        0xffff_ffff_ffff_ffe4,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_2",
      [
        0x0000_001a_0000_0000,
        0x6b65_25db_99f0_22db,
        0xcc1f_ba78_6a29_ce37,
        0x69dd_2eb8_e143_2261,
        0x4c7b_3b48_dab2_120c,
        0xffff_ffff_b20f_096a,
        0x865c_d32f_7fff_ffff,
        0x0000_0000_25a3_f5ce,
      ],
      [
        0xffff_ffe5_ffff_ffff,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x36fe_6460_660f_dd24,
        0xffff_ffff_ffff_fffe,
        0x4b47_eb9d_0cb9_a65e,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe5_ffff_fffe,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_3",
      [
        6,
        0x2e37_1e69_f7b1_0e86,
        0x5097_719d_cb19_ffdd,
        0x08f0_03f5_4cf4_0033,
        0x45dc_3441_aa52_5699,
        0xae71_622e_1f1e_46c8,
        0x94f6_80bd_6137_f695,
        0x0719_7d88_fe20_acfc,
      ],
      [
        0xffff_ffff_ffff_ffec,
        0xffff_ffff_ffff_fff5,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x2416_d814_4d37_25ac,
        0x29ed_017a_c26f_ed2b,
        0x0e32_fb11_fc41_59f9,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffde,
        0xffff_ffff_ffff_fff5,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_4",
      [
        0x0000_0000_0000_000c,
        0xb15e_4667_30fd_0686,
        0xf638_37ee_91dd_2fc7,
        0x6308_fe1c_d84f_8cc3,
        0x5d98_8321_d020_8b7b,
        0x9d89_14ba_f95e_ac5f,
        0x8e8a_ef58_6a9a_18c3,
        0x0e8a_ef58_6a9a_18c4,
      ],
      [
        0xffff_ffff_ffff_ffe9,
        0xffff_ffff_ffff_fff4,
        0x7fff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x3b12_2975_f2bd_58c2,
        0xffff_ffff_ffff_fffe,
        0x1d15_deb0_d534_3188,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffde,
        0xffff_ffff_ffff_fff4,
        0x7fff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_5",
      [
        0xad4f_a520_1f5f_fea4,
        0x1c9b_0618_5647_fc73,
        0xe63b_311e_bf5f_070b,
        0xbe4d_ccc2_8c4f_530c,
        0x052b_05ad_fe0a_0037,
        0x019c_4cee_140a_0f7b,
        0x819c_4cee_140a_0f91,
        0x7fff_ffff_ffff_ffff,
      ],
      [
        0xffff_ffff_ffff_fff8,
        0xffff_ffff_ffff_ffe9,
        0x7fff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x0a56_0b5b_fc14_0029,
        0xffff_ffff_ffff_fffe,
        0x0338_99dc_2814_1f23,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffec,
        0xffff_ffff_ffff_ffe9,
        0x7fff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_6",
      [
        0x8b6d_888f_2976_5b16,
        0xce24_7f7a_28d8_1504,
        0x883b_4980_c0f3_b84f,
        0x4fea_5fba_11bd_2975,
        0x5412_49dd_c35a_2693,
        0xbc9f_12d9_fcfc_311e,
        0xfc9f_12d9_fcfc_311e,
        0x03ff_ffff_ffff_ffff,
      ],
      [
        0x97ff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0x03ff_ffff_ffff_ffff,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x0492_7770_d689_a4e5,
        0xffff_ffff_ffff_fffe,
        0x27c4_b67f_3f0c_47b0,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0x97ff_ffff_ffff_fffb,
        0xffff_ffff_ffff_ffff,
        0x03ff_ffff_ffff_ffff,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_7",
      [
        0xf5f6_8e5f_8a04_4b9b,
        0x75fb_b48f_9bca_bb9b,
        0xf9d2_f6c3_bfe4_d3ff,
        0x45da_d46b_2dbb_9522,
        0x36c2_0bd6_1ac0_4b6a,
        0x3b52_bd8a_810b_1da1,
        0x9b61_05eb_8f64_4e62,
        0x0000_0000_0085_8ed0,
      ],
      [
        0xffff_ffe1_ffff_ffff,
        0x0000_0000_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x368a_4f14_75fb_b459,
        0xffff_ffff_ffff_fffe,
        0x1ec8_9cc4_76a5_7b14,
        0x010b_1da1_36c2_0bd7,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe1_ffff_fff4,
        0x0000_0000_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_8",
      [
        0x336a_8bd7_afbc_5e25,
        0x743e_b6e7_3820_4161,
        0x592c_2a84_743e_f0f2,
        0x2258_0521_761b_6851,
        0x8258_7a36_36c3_cdae,
        0x6191_65c9_9085_0237,
        0xc12c_82b3_f5b0_3964,
        0x0000_02e4_c842_811b,
      ],
      [
        0xfffd_9fff_ffff_ffff,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x2c40_5428_5043_a1d2,
        0xffff_ffff_ffff_fffe,
        0x2b3f_5b03_9646_1915,
        0x2e4c_8428_11bc_12c8,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffd_9fff_ffff_fff7,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab1_9",
      [
        0x07ff_ffff_ffff_fffa,
        0x1222_4ebe_8dd1_07e4,
        0xefd1_1275_f46e_8841,
        0xb034_4d67_bd14_8b20,
        0x6e20_2afe_ed8c_189a,
        0xf9f7_4bc6_183c_a345,
        0x7fff_ffff_ffff_ffff,
        0x00ef_ea80_8939_f3b2,
      ],
      [
        0xf7ff_ffff_ffff_ffff,
        0x07ff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x05dd_b141_722e_f81b,
        0xffff_ffff_ffff_fffe,
        0x3bfa_a022_4e7c_ec9f,
        0,
        0,
        0,
        0,
      ],
      [
        0xf7ff_ffff_ffff_fff8,
        0x07ff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
  ];
  const DIV_8X4_TWO_ADDBACKS: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "8x4_ab2_0",
      [
        0xe048_732a_694a_edae,
        0xb296_607a_667d_b100,
        0x920d_3310_b05c_e080,
        0x205f_4f18_439f_6043,
        0x58be_de33_565a_d448,
        0x0817_d3c6_10e7_d810,
        0xfc00_0000_0000_0000,
        0x03ff_ffff_ffff_ffff,
      ],
      [
        0xd7ff_ffff_ffff_ffff,
        0x0fff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x2fb7_8cd5_96b5_1245,
        0x05f4_f184_39f6_0424,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xd7ff_ffff_ffff_fff3,
        0x0fff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_1",
      [
        0xdf49_bb40_b64e_6ae5,
        0x0fa4_dda0_5b27_3578,
        0x620b_644b_f49b_1953,
        0x7b2a_4798_0021_2007,
        0x6a17_fcde_fd37_5657,
        0xffcd_5b86_7ffd_edff,
        0xe3ff_ffff_ffff_ffff,
        0x00f3_56e1_9fff_7b7f,
      ],
      [
        0x7fff_ffff_ffff_ffff,
        0x0fff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x20b6_44bf_49b1_9511,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0x3cd5_b867_ffde_dff8,
        0,
        0,
        0,
        0,
      ],
      [
        0x7fff_ffff_ffff_fff6,
        0x0fff_ffff_ffff_ffff,
        0,
        0x0400_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_2",
      [
        0x4a46_dff0_b7c3_5f3f,
        0x9079_419f_8a1f_44ab,
        0x0000_0017_2ea8_59bb,
        0xa3e4_5e53_f91c_97e4,
        0x0dc6_d02f_a321_07a2,
        0x0000_0000_0c7b_ee22,
        0x8371_b40e_0000_0000,
        0x0000_0000_231e_fb88,
      ],
      [
        0xffff_ffe4_ffff_ffff,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x1754_2cdd_483c_a0b5,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0x463d_f711_06e3_681b,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe4_ffff_fff4,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_3",
      [
        0x3e54_dd8c_e9c3_a70a,
        0x8dea_14f0_2434_90f1,
        0x5835_644e_62c7_8b52,
        0x3e4b_66e0_4a53_33d0,
        0x43eb_99ab_f599_e36f,
        0x4836_9323_f6b5_997f,
        0,
        0x320d_a4c8_fdad_6662,
      ],
      [
        0xffff_ffff_ffff_fff0,
        0xffff_ffff_ffff_ffeb,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x2c1a_b227_3163_c58e,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0x641b_4991_fb5a_ccc3,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_ffea,
        0xffff_ffff_ffff_ffeb,
        1,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_4",
      [
        0xacec_1324_f2ea_2c24,
        0x1a2b_a7cd_a73e_5f78,
        0x0000_0014_3210_22b7,
        0xd07c_aa76_98f9_1354,
        0xce0d_d955_cac2_993b,
        0xffff_ffff_9ad0_1e9e,
        0xb383_7655_ffff_ffff,
        0x0000_0000_06b4_07a7,
      ],
      [
        0xffff_ffe7_ffff_ffff,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x1908_115b_0d15_d3cf,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0x0d68_0f4f_6706_ecab,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe7_ffff_fff3,
        0x0000_0001_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_5",
      [
        0x0c77_3ae1_fd7e_13d6,
        0x9b7f_adb3_036e_d679,
        0xe445_71e4_4a61_b8ac,
        0x1ec4_a780_1098_15a7,
        0x721c_f2f2_ec51_e027,
        0x0000_03c0_084c_0ad3,
        0xffff_f000_0000_0000,
        0x0000_0fff_ffff_ffff,
      ],
      [
        0xfffc_ffff_ffff_ffff,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x2f2e_c51e_0281_ec1d,
        0x3c00_84c0_ad37_2201,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffc_ffff_ffff_fff3,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_6",
      [
        0x531e_711d_ff79_0df2,
        0x7f09_dd0f_accd_77e0,
        0x71fb_fd98_4d2a_c808,
        0x6f20_449f_af09_2568,
        0xdc7e_3121_f4ee_2007,
        0x0000_2127_ebc2_4959,
        0xffff_f000_0000_0000,
        0x0000_0fff_ffff_ffff,
      ],
      [
        0xffff_9fff_ffff_ffff,
        0x0000_3fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x121f_4ee2_0086_f205,
        0x127e_bc24_959d_c7ed,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_9fff_ffff_fff7,
        0x0000_3fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_7",
      [
        0x99aa_45fb_fd40_46e5,
        0xa3da_b02e_d38d_147e,
        0x6639_5a63_c7f4_b992,
        0x015f_dca3_309f_2b85,
        0x331c_acfb_8cae_be05,
        0x0000_0000_184f_95c2,
        0xffff_ffff_8000_0000,
        0x0000_0000_7fff_ffff,
      ],
      [
        0xffff_ffe3_ffff_ffff,
        0x0000_0000_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x195d_7c0c_02bf_b911,
        0x309f_2b84_6639_5a31,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe3_ffff_fff6,
        0x0000_0000_ffff_ffff,
        0,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_8",
      [
        0xa12c_9dcf_cb0b_81d8,
        0xe8a7_8303_e250_b5fe,
        0x1e81_96dd_5055_a0aa,
        0x47e3_8356_03fe_ccc5,
        0x0f3d_811d_c223_034e,
        0x0000_01ab_01ff_6662,
        0xffff_f000_0000_0000,
        0x0000_0fff_ffff_ffff,
      ],
      [
        0xfffe_5fff_ffff_ffff,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x11dc_2230_34f4_7e21,
        0x1ab0_1ff6_6620_f3f4,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffe_5fff_ffff_fff9,
        0x0000_1fff_ffff_ffff,
        0,
        0x0000_1000_0000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "8x4_ab2_9",
      [
        0x1da9_2658_f07a_11df,
        0x6699_50b1_87eb_1af1,
        0x87c2_f74a_bae3_9376,
        0xca23_3d2b_8852_78f4,
        0x4260_45de_8dbd_9ce3,
        0xffff_fffe_856b_23f1,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_7fff_ffff,
      ],
      [
        0xffff_ffe1_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_7fff_ffff,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
      [
        0x10a4_f1e7_0f85_ee1f,
        0x0ad6_47e2_84c0_8bfb,
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_fffe,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffe1_ffff_fffe,
        0xffff_ffff_ffff_ffff,
        0x0000_0000_7fff_ffff,
        0x0000_0000_8000_0000,
        0,
        0,
        0,
        0,
      ],
    ),
  ];
  const DIV_3X2_ONE_ADDBACK: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "3x2_ab1_0",
      [0xbbb9_4484_74e6_1965, 5, 1, 0, 0, 0, 0, 0],
      [7, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xbbb9_4484_74e6_1973, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_1",
      [0x63fc_654c_aef9_92b3, 1, 1, 0, 0, 0, 0, 0],
      [3, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0x63fc_654c_aef9_92b9, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_2",
      [0xfbe5_2ad3_ec18_393f, 1, 1, 0, 0, 0, 0, 0],
      [3, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xfbe5_2ad3_ec18_3945, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_3",
      [0x3766_497a_7dca_fb54, 1, 1, 0, 0, 0, 0, 0],
      [3, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0x3766_497a_7dca_fb5a, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_4",
      [0xd81b_18aa_6f4a_96e5, 5, 1, 0, 0, 0, 0, 0],
      [7, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xd81b_18aa_6f4a_96f3, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_5",
      [0x046a_8e53_2014_9ef5, 4, 1, 0, 0, 0, 0, 0],
      [7, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [0x046a_8e53_2014_9f0a, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_6",
      [0xb331_e27d_8617_5d0f, 5, 1, 0, 0, 0, 0, 0],
      [7, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xb331_e27d_8617_5d1d, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_7",
      [0x0399_aea5_660f_f0e9, 4, 1, 0, 0, 0, 0, 0],
      [7, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [0x0399_aea5_660f_f0fe, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_8",
      [0x0eba_754a_9937_02ff, 0, 1, 0, 0, 0, 0, 0],
      [3, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [0x0eba_754a_9937_0308, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "3x2_ab1_9",
      [0xeac5_2014_02d3_e8b3, 1, 1, 0, 0, 0, 0, 0],
      [3, 1, 0, 0, 0, 0, 0, 0],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [0xeac5_2014_02d3_e8b9, 0, 0, 0, 0, 0, 0, 0],
    ),
  ];
  const DIV_3X2_TWO_ADDBACKS: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "3x2_ab2_0",
      [
        0xcc69_db0c_7e42_6537,
        0x83c7_718e_e818_6e99,
        0x8000_0000_0000_0001,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffe_3cd1_e040_b943,
        0x4000_0000_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 1, 0, 0, 0, 0, 0, 0],
      [
        0xcc66_54b0_3ec3_d7bd,
        0x03ca_f7eb_2796_fc15,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_1",
      [
        0x950f_f6b7_bab8_dd20,
        0x0000_0000_8e9e_149d,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x0000_0001_fffb_213c,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x950f_f6bb_baaf_1f98,
        0x0000_0000_8ea2_f361,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_2",
      [
        0x0d5a_6f64_672c_67da,
        0x1a5e_ec62_b901_a658,
        0x8000_0000_0000_0003,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffe_7faf_e095_01e3,
        0x8000_0000_0000_0003,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x0d57_6ec4_2856_6ba0,
        0x1a60_6cb2_d86c_a47d,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_3",
      [
        0x3fc9_ada7_365d_7d5e,
        0x0000_0002_14da_b853,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x0000_0003_fffb_72ab,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x3fc9_adaf_3654_62b4,
        0x0000_0000_14df_45a8,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_4",
      [
        0x6d1e_511b_4dfa_a3e3,
        0x8728_cb98_1d5e_e80a,
        0x8000_0000_0000_0001,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xfffe_d266_640f_5b22,
        0x8000_0000_0000_0002,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [
        0x6d1a_c84e_7a28_b549,
        0x0729_f931_b94f_8cf1,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_5",
      [
        0xc430_9332_dedb_7aea,
        0xfffc_2249_3c91_c9b1,
        0x0003_ffff_ffff_ffff,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x0007_fff1_87f2_313c,
        0x0004_0000_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffd, 0, 0, 0, 0, 0, 0, 0],
      [
        0xc448_9307_76b2_0e9e,
        0x0000_2257_b49f_9875,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_6",
      [
        0x553c_332a_d00f_c47c,
        0x6d79_a2d0_83f3_ee8d,
        0x8000_0000_0000_0003,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_f593_918d_239b,
        0x8000_0000_0000_0003,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x553c_1e51_f32a_0bb2,
        0x6d79_ad3c_f266_cafa,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_7",
      [
        0x31dd_9f44_7720_f292,
        0xa1f7_0bc0_0673_aafc,
        0x4000_0000_0000_0001,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_004f_9d3e_6604,
        0x4000_0000_0000_0001,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 0, 0, 0, 0, 0, 0, 0],
      [
        0x31db_9fe3_b19d_be9a,
        0x21f8_0b70_6935_44fc,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_8",
      [
        0xf304_e413_286b_3145,
        0x80bf_af1e_bcde_69af,
        0x8000_0000_0000_0003,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_faf5_f9d9_dcbb,
        0x4000_0000_0000_0001,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [0xffff_ffff_ffff_fffe, 1, 0, 0, 0, 0, 0, 0],
      [
        0xf304_d9ff_1c1e_eabb,
        0x00bf_b932_c92a_b03d,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
    (
      "3x2_ab2_9",
      [
        0x211c_d35b_2d47_4d48,
        0x8e5b_3041_868d_6a12,
        0x31cb_8936_0000_0001,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x0000_0007_fffa_592e,
        0x0000_0001_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0x0000_0000_31cb_8935,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x211c_d36b_2d3b_ffa4,
        0x0000_0000_088a_fc5e,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
    ),
  ];
  const DIV_PLUS_ONE: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])] = &[
    (
      "div_plus_one_0",
      [2, 0x8000_0000_0000_0000, 0, 0, 0, 0, 0, 0],
      [1, 0x8000_0000_0000_0000, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_1",
      [0, 0x8000_0000_0000_0001, 0, 0, 0, 0, 0, 0],
      [
        0xffff_ffff_ffff_ffff,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_2",
      [2, 0, 0, 0x8000_0000_0000_0000, 0, 0, 0, 0],
      [1, 0, 0, 0x8000_0000_0000_0000, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_3",
      [0, 0, 1, 0x8000_0000_0000_0000, 0, 0, 0, 0],
      [
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0,
        0x8000_0000_0000_0000,
        0,
        0,
        0,
        0,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_4",
      [2, 0, 0, 0, 0, 0, 0, 0x8000_0000_0000_0000],
      [1, 0, 0, 0, 0, 0, 0, 0x8000_0000_0000_0000],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_5",
      [
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
      ],
      [
        0xffff_ffff_ffff_fffe,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_6",
      [
        0x744b_0169_b1b3_220c,
        0x8722_a1e3_b270_fca7,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [
        0x744b_0169_b1b3_220b,
        0x8722_a1e3_b270_fca7,
        0,
        0,
        0,
        0,
        0,
        0,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_7",
      [
        0xfc52_fcf9_5b27_841e,
        0x6f7f_ebb2_c7b9_0444,
        0x85cb_1cb5_1351_70f2,
        0xb566_24b5_1414_42f9,
        0,
        0,
        0,
        0,
      ],
      [
        0xfc52_fcf9_5b27_841d,
        0x6f7f_ebb2_c7b9_0444,
        0x85cb_1cb5_1351_70f2,
        0xb566_24b5_1414_42f9,
        0,
        0,
        0,
        0,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
      "div_plus_one_8",
      [
        0x8ff0_a9a3_d34f_285a,
        0xa085_6fa3_dd67_f82e,
        0x49d3_17f7_93de_c436,
        0x75a0_a88c_57e0_7b39,
        0xd282_6899_f5ce_2726,
        0xda71_b2f9_7d68_747e,
        0xec92_cc05_5de0_b0a8,
        0xda7e_21ff_4df3_13fc,
      ],
      [
        0x8ff0_a9a3_d34f_2859,
        0xa085_6fa3_dd67_f82e,
        0x49d3_17f7_93de_c436,
        0x75a0_a88c_57e0_7b39,
        0xd282_6899_f5ce_2726,
        0xda71_b2f9_7d68_747e,
        0xec92_cc05_5de0_b0a8,
        0xda7e_21ff_4df3_13fc,
      ],
      [1, 0, 0, 0, 0, 0, 0, 0],
      [1, 0, 0, 0, 0, 0, 0, 0],
    ),
  ];

  fn check_u512_group(
    vectors: &[(&str, [u64; 8], [u64; 8], [u64; 8], [u64; 8])],
    check_alt_every: usize,
  ) {
    type U512x32 = Uint<U512, [u32; 16]>;
    type U512x128 = Uint<U512, [u128; 4]>;

    for (idx, &(name, u_l, v_l, q_l, r_l)) in vectors.iter().enumerate() {
      let u = u512::from_limbs(u_l);
      let v = u512::from_limbs(v_l);
      let expected_q = u512::from_limbs(q_l);
      let expected_r = u512::from_limbs(r_l);

      assert_eq!(u / v, expected_q, "{name}: quotient");
      assert_eq!(u % v, expected_r, "{name}: remainder");
      assert_eq!(u.checked_div(&v), Some(expected_q), "{name}: checked_div");
      assert_eq!(u.checked_rem(&v), Some(expected_r), "{name}: checked_rem");
      assert!(expected_r < v, "{name}: remainder bound");
      assert_eq!(
        expected_q
          .checked_mul(&v)
          .and_then(|p| p.checked_add(&expected_r)),
        Some(u),
        "{name}: Euclidean identity"
      );

      if !cfg!(miri) || idx.is_multiple_of(check_alt_every) {
        let u32_a = U512x32::from_le_bytes(u.to_le_bytes());
        let u32_b = U512x32::from_le_bytes(v.to_le_bytes());
        let u32_q = U512x32::from_le_bytes(expected_q.to_le_bytes());
        let u32_r = U512x32::from_le_bytes(expected_r.to_le_bytes());
        assert_eq!(u32_a / u32_b, u32_q, "{name}: [u32; 16] quotient");
        assert_eq!(u32_a % u32_b, u32_r, "{name}: [u32; 16] remainder");

        let u128_a = U512x128::from_le_bytes(u.to_le_bytes());
        let u128_b = U512x128::from_le_bytes(v.to_le_bytes());
        let u128_q = U512x128::from_le_bytes(expected_q.to_le_bytes());
        let u128_r = U512x128::from_le_bytes(expected_r.to_le_bytes());
        assert_eq!(u128_a / u128_b, u128_q, "{name}: [u128; 4] quotient");
        assert_eq!(u128_a % u128_b, u128_r, "{name}: [u128; 4] remainder");

        // Signed 512-bit truncating division across all four sign combinations where positive
        // operands fit in `i512`.
        if u_l[7] < 0x8000_0000_0000_0000 {
          let su = i512::from_le_bytes(u.to_le_bytes());
          let sv = i512::from_le_bytes(v.to_le_bytes());
          let sq = i512::from_le_bytes(expected_q.to_le_bytes());
          let sr = i512::from_le_bytes(expected_r.to_le_bytes());
          assert_eq!((su / sv, su % sv), (sq, sr), "{name}: (+/+)");
          assert_eq!(((-su) / sv, (-su) % sv), (-sq, -sr), "{name}: (-/+)");
          assert_eq!((su / (-sv), su % (-sv)), (-sq, sr), "{name}: (+/-)");
          assert_eq!(((-su) / (-sv), (-su) % (-sv)), (sq, -sr), "{name}: (-/-)");
        }
      }
    }
  }

  #[test]
  fn multi_limb_512_bit_addback_and_boundary_division() {
    check_u512_group(DIV_5X4_ONE_ADDBACK, 5);
    check_u512_group(DIV_5X4_TWO_ADDBACKS, 5);
    check_u512_group(DIV_8X4_ONE_ADDBACK, 5);
    check_u512_group(DIV_8X4_TWO_ADDBACKS, 5);
    check_u512_group(DIV_3X2_ONE_ADDBACK, 5);
    check_u512_group(DIV_3X2_TWO_ADDBACKS, 5);
    check_u512_group(DIV_PLUS_ONE, 3);
  }
}

mod slices {
  use karat::{
    Int, Uint, i60, i121, i185,
    traits::{ConstFixedInteger, IntegerBytes},
    typenum::{U60, U121, U185},
    u57, u60, u63, u121, u127, u185, u188, u253,
  };

  /// Verifies that `checked_from_le_slice` and `checked_from_be_slice` accept exact in-range
  /// full-length slices and reject slices with any unused top bit set when `BITS % 64` lies in
  /// `57..=63` (`BYTES == 8 * LIMBS` with a partial top byte).
  fn assert_unsigned_partial_top_byte<T>()
  where
    T: ConstFixedInteger + IntegerBytes + core::fmt::Debug,
  {
    let bits = T::BITS;
    let rem = bits % 64;
    assert!((57..=63).contains(&rem));
    let nbytes = T::BYTES;
    assert_eq!(nbytes, bits.div_ceil(64) as usize * 8);

    let top_bits = bits % 8;
    let max_top = (1u8 << top_bits) - 1;
    let first_overflow_bit = 1u8 << top_bits;

    // All-0xff full-length slice must be rejected in both byte orders.
    let all_ff = vec![0xffu8; nbytes];
    assert_eq!(T::checked_from_le_slice(&all_ff), None);
    assert_eq!(T::checked_from_be_slice(&all_ff), None);

    // Exact maximum value: lower bytes 0xff, top byte = max_top.
    let mut le_max = vec![0xffu8; nbytes];
    le_max[nbytes - 1] = max_top;
    let mut be_max = le_max.clone();
    be_max.reverse();
    assert_eq!(T::checked_from_le_slice(&le_max), Some(T::MAX));
    assert_eq!(T::checked_from_be_slice(&be_max), Some(T::MAX));

    // Zero-extended longer slices representing MAX are accepted.
    let mut le_padded = le_max.clone();
    le_padded.extend_from_slice(&[0, 0]);
    let mut be_padded = vec![0, 0];
    be_padded.extend_from_slice(&be_max);
    assert_eq!(T::checked_from_le_slice(&le_padded), Some(T::MAX));
    assert_eq!(T::checked_from_be_slice(&be_padded), Some(T::MAX));

    // Every individual overflow bit in the top byte (with lower bytes zero or 0xff) is rejected.
    for bit in top_bits..8 {
      let mut le_single = vec![0u8; nbytes];
      le_single[nbytes - 1] = 1u8 << bit;
      let mut be_single = le_single.clone();
      be_single.reverse();
      assert_eq!(T::checked_from_le_slice(&le_single), None);
      assert_eq!(T::checked_from_be_slice(&be_single), None);

      let mut le_with_low = vec![0xffu8; nbytes];
      le_with_low[nbytes - 1] = max_top | (1u8 << bit);
      let mut be_with_low = le_with_low.clone();
      be_with_low.reverse();
      assert_eq!(T::checked_from_le_slice(&le_with_low), None);
      assert_eq!(T::checked_from_be_slice(&be_with_low), None);
    }

    // Lowest overflow bit alone (2^BITS) is rejected even when zero-padded beyond BYTES.
    let mut le_ovf_padded = vec![0u8; nbytes + 1];
    le_ovf_padded[nbytes - 1] = first_overflow_bit;
    let mut be_ovf_padded = le_ovf_padded.clone();
    be_ovf_padded.reverse();
    assert_eq!(T::checked_from_le_slice(&le_ovf_padded), None);
    assert_eq!(T::checked_from_be_slice(&be_ovf_padded), None);
  }

  fn assert_signed_partial_top_byte<T>()
  where
    T: ConstFixedInteger + IntegerBytes + core::fmt::Debug,
  {
    let bits = T::BITS;
    let nbytes = T::BYTES;
    let top_bits = bits % 8;
    assert!((1..=7).contains(&top_bits));

    let max_top = (1u8 << (top_bits - 1)) - 1;
    let pos_ovf_top = 1u8 << (top_bits - 1);
    let min_top = 0xffu8 << (top_bits - 1);
    let neg_ovf_top = min_top.wrapping_sub(1);

    // Exact MAX and MIN are accepted.
    let mut le_max = vec![0xffu8; nbytes];
    le_max[nbytes - 1] = max_top;
    let mut be_max = le_max.clone();
    be_max.reverse();
    assert_eq!(T::checked_from_le_slice(&le_max), Some(T::MAX));
    assert_eq!(T::checked_from_be_slice(&be_max), Some(T::MAX));

    let mut le_min = vec![0u8; nbytes];
    le_min[nbytes - 1] = min_top;
    let mut be_min = le_min.clone();
    be_min.reverse();
    assert_eq!(T::checked_from_le_slice(&le_min), Some(T::MIN));
    assert_eq!(T::checked_from_be_slice(&be_min), Some(T::MIN));

    // All-0xff is -1 in two's complement, which always fits.
    let all_ff = vec![0xffu8; nbytes];
    assert!(T::checked_from_le_slice(&all_ff).is_some());
    assert!(T::checked_from_be_slice(&all_ff).is_some());

    // +2^(BITS - 1) overflows positive range.
    let mut le_pos_ovf = vec![0u8; nbytes];
    le_pos_ovf[nbytes - 1] = pos_ovf_top;
    let mut be_pos_ovf = le_pos_ovf.clone();
    be_pos_ovf.reverse();
    assert_eq!(T::checked_from_le_slice(&le_pos_ovf), None);
    assert_eq!(T::checked_from_be_slice(&be_pos_ovf), None);

    // -(2^(BITS - 1) + 1) overflows negative range.
    let mut le_neg_ovf = vec![0xffu8; nbytes];
    le_neg_ovf[nbytes - 1] = neg_ovf_top;
    let mut be_neg_ovf = le_neg_ovf.clone();
    be_neg_ovf.reverse();
    assert_eq!(T::checked_from_le_slice(&le_neg_ovf), None);
    assert_eq!(T::checked_from_be_slice(&be_neg_ovf), None);
  }

  #[test]
  fn unsigned_partial_top_byte_slices_reject_overflow_bits() {
    assert_unsigned_partial_top_byte::<u57>();
    assert_unsigned_partial_top_byte::<u60>();
    assert_unsigned_partial_top_byte::<u63>();
    assert_unsigned_partial_top_byte::<u121>();
    assert_unsigned_partial_top_byte::<u127>();
    assert_unsigned_partial_top_byte::<u185>();
    assert_unsigned_partial_top_byte::<u188>();
    assert_unsigned_partial_top_byte::<u253>();

    // Explicit array-limb storages with BYTES == 8 * LIMBS.
    assert_unsigned_partial_top_byte::<Uint<U60, [u64; 1]>>();
    assert_unsigned_partial_top_byte::<Uint<U121, [u64; 2]>>();
    assert_unsigned_partial_top_byte::<Uint<U185, [u64; 3]>>();

    // Direct smoke checks at 60 and 121 bits.
    assert_eq!(u60::checked_from_le_slice(&[0xff; 8]), None);
    assert_eq!(u60::checked_from_be_slice(&[0xff; 8]), None);
    assert_eq!(u121::checked_from_le_slice(&[0xff; 16]), None);
    assert_eq!(u121::checked_from_be_slice(&[0xff; 16]), None);
  }

  #[test]
  fn signed_partial_top_byte_slices_reject_out_of_range_values() {
    assert_signed_partial_top_byte::<i60>();
    assert_signed_partial_top_byte::<i121>();
    assert_signed_partial_top_byte::<i185>();
    assert_signed_partial_top_byte::<Int<U60, [u64; 1]>>();
    assert_signed_partial_top_byte::<Int<U121, [u64; 2]>>();
    assert_signed_partial_top_byte::<Int<U185, [u64; 3]>>();
  }
}

mod parse {
  use core::num::{IntErrorKind, ParseIntError};

  use karat::{
    Int, Uint, i256,
    traits::{ByteArray, ConstFixedInteger},
    typenum::{U128, U256},
    u256,
  };
  use num_bigint::{BigInt, BigUint};

  const TEXT_CASES: &[&str] = &[
    // Empty and valid edge inputs.
    "",
    "0",
    "+0",
    "-0",
    "0000000000000000",
    "+000000000000042",
    "-000000000000042",
    "340282366920938463463374607431768211455",
    "340282366920938463463374607431768211456",
    "170141183460469231731687303715884105727",
    "170141183460469231731687303715884105728",
    "-170141183460469231731687303715884105728",
    "-170141183460469231731687303715884105729",
    // Overflow vs trailing invalid ASCII and multi-byte UTF-8 precedence.
    "340282366920938463463374607431768211455!",
    "340282366920938463463374607431768211455🚀",
    "340282366920938463463374607431768211456!",
    "340282366920938463463374607431768211456🚀",
    "000000340282366920938463463374607431768211456!",
    "170141183460469231731687303715884105727!",
    "170141183460469231731687303715884105728!",
    "170141183460469231731687303715884105728🚀",
    "-170141183460469231731687303715884105728!",
    "-170141183460469231731687303715884105729!",
    "-170141183460469231731687303715884105729🚀",
    "-00000170141183460469231731687303715884105729!",
    "99999999999999999999999999999999999999999999x",
    "-99999999999999999999999999999999999999999999x",
    // Multi-byte UTF-8 emoji and Latin-1 / mathematical symbols.
    "🚀",
    "12🚀",
    "🚀12",
    "+🚀",
    "-🚀",
    "£",
    "£10",
    "10£",
    "²",
    "½",
    "é",
    "ß",
    "±1",
    "§",
    // Non-ASCII digits, signs, and whitespace.
    "−1",
    "＋1",
    "１２３",
    "٠١٢",
    "\u{00a0}1",
    "1\u{2003}",
    // Lone signs, mixed signs, and trailing signs.
    "+",
    "-",
    "+-",
    "-+",
    "+-1",
    "-+1",
    "++1",
    "--1",
    "+-0",
    "-+0",
    "1+",
    "1-",
    // Embedded/surrounding ASCII whitespace, underscores, and radix prefixes.
    " ",
    " 1",
    "1 ",
    "1 2",
    "\t1",
    "1\n",
    "1\r",
    "1_000",
    "_1",
    "1_",
    "0x10",
    "0b10",
    "0o10",
  ];

  fn as_kind<T>(result: Result<T, ParseIntError>) -> Result<T, IntErrorKind> {
    result.map_err(|err| *err.kind())
  }

  /// Judges any 128-bit unsigned karat storage directly against native `u128`.
  fn judge_u128<T>(radices: &[u32])
  where
    T: ConstFixedInteger + ByteArray<Bytes = [u8; 16]>,
  {
    let to_u128 = |v: T| u128::from_le_bytes(v.to_le_bytes());
    for &s in TEXT_CASES {
      assert_eq!(
        as_kind(s.parse::<T>().map(to_u128)),
        as_kind(s.parse::<u128>()),
        "FromStr({s:?}) vs native u128"
      );
      for radix in [2u32, 10, 16, 36] {
        assert_eq!(
          as_kind(T::from_str_radix(s, radix).map(to_u128)),
          as_kind(u128::from_str_radix(s, radix)),
          "from_str_radix({s:?}, {radix}) vs native u128"
        );
      }
    }

    let max_big = BigUint::from(u128::MAX);
    let max_plus_one = &max_big + 1u8;
    for &radix in radices {
      let max_lo = max_big.to_str_radix(radix);
      let max_up = max_lo.to_ascii_uppercase();
      let ovf = max_plus_one.to_str_radix(radix);
      let bad_digit = if radix < 10 {
        (b'0' + radix as u8) as char
      } else if radix < 36 {
        (b'a' + (radix - 10) as u8) as char
      } else {
        '{'
      };
      let probe = [
        max_lo.clone(),
        max_up,
        ovf.clone(),
        format!("{max_lo}!"),
        format!("{ovf}!"),
        format!("{ovf}🚀"),
        format!("1{bad_digit}"),
        format!("-{max_lo}"),
      ];
      for text in &probe {
        assert_eq!(
          as_kind(T::from_str_radix(text, radix).map(to_u128)),
          as_kind(u128::from_str_radix(text, radix)),
          "u128 radix {radix} on {text:?}"
        );
      }
    }
  }

  /// Judges any 128-bit signed karat storage directly against native `i128`.
  fn judge_i128<T>(radices: &[u32])
  where
    T: ConstFixedInteger + ByteArray<Bytes = [u8; 16]>,
  {
    let to_i128 = |v: T| i128::from_le_bytes(v.to_le_bytes());
    for &s in TEXT_CASES {
      assert_eq!(
        as_kind(s.parse::<T>().map(to_i128)),
        as_kind(s.parse::<i128>()),
        "FromStr({s:?}) vs native i128"
      );
      for radix in [2u32, 10, 16, 36] {
        assert_eq!(
          as_kind(T::from_str_radix(s, radix).map(to_i128)),
          as_kind(i128::from_str_radix(s, radix)),
          "from_str_radix({s:?}, {radix}) vs native i128"
        );
      }
    }

    let max_big = BigUint::from(i128::MAX as u128);
    let max_plus_one = &max_big + 1u8;
    let min_abs = BigUint::from(i128::MIN.unsigned_abs());
    let min_minus_one_abs = &min_abs + 1u8;
    for &radix in radices {
      let max_lo = max_big.to_str_radix(radix);
      let max_up = max_lo.to_ascii_uppercase();
      let pos_ovf = max_plus_one.to_str_radix(radix);
      let min_str = format!("-{}", min_abs.to_str_radix(radix));
      let neg_ovf = format!("-{}", min_minus_one_abs.to_str_radix(radix));
      let bad_digit = if radix < 10 {
        (b'0' + radix as u8) as char
      } else if radix < 36 {
        (b'a' + (radix - 10) as u8) as char
      } else {
        '{'
      };
      let probe = [
        max_lo.clone(),
        max_up,
        pos_ovf.clone(),
        min_str.clone(),
        neg_ovf.clone(),
        format!("{max_lo}!"),
        format!("{pos_ovf}!"),
        format!("{pos_ovf}🚀"),
        format!("{min_str}!"),
        format!("{neg_ovf}!"),
        format!("{neg_ovf}🚀"),
        format!("-1{bad_digit}"),
      ];
      for text in &probe {
        assert_eq!(
          as_kind(T::from_str_radix(text, radix).map(to_i128)),
          as_kind(i128::from_str_radix(text, radix)),
          "i128 radix {radix} on {text:?}"
        );
      }
    }
  }

  #[test]
  fn parse_matches_native_u128_and_i128_judge() {
    let all_radices: Vec<u32> = (2..=36).collect();
    let miri_radices: &[u32] = &[2, 3, 7, 8, 10, 16, 20, 35, 36];
    let array_radices: &[u32] = if cfg!(miri) {
      miri_radices
    } else {
      &all_radices
    };

    // Native-backed and array-backed 128-bit storages judged directly against `u128`/`i128`.
    judge_u128::<Uint<U128>>(&all_radices);
    judge_i128::<Int<U128>>(&all_radices);
    judge_u128::<Uint<U128, [u64; 2]>>(array_radices);
    judge_i128::<Int<U128, [u64; 2]>>(array_radices);
    if !cfg!(miri) {
      judge_u128::<Uint<U128, [u8; 16]>>(&all_radices);
      judge_i128::<Int<U128, [u32; 4]>>(&all_radices);
    }
  }

  #[test]
  fn wide_256_bit_radix_2_to_36_boundaries_and_precedence() {
    let all_radices: Vec<u32> = (2..=36).collect();
    let miri_radices: &[u32] = &[2, 3, 8, 10, 16, 35, 36];
    let radices: &[u32] = if cfg!(miri) {
      miri_radices
    } else {
      &all_radices
    };

    let u256_max = (BigUint::from(1u8) << 256usize) - 1u8;
    let u256_ovf = &u256_max + 1u8;
    let i256_min_abs = BigUint::from(1u8) << 255usize;
    let i256_max = &i256_min_abs - 1u8;
    let i256_pos_ovf = &i256_max + 1u8;
    let i256_neg_ovf = &i256_min_abs + 1u8;

    for &radix in radices {
      let u_max_s = u256_max.to_str_radix(radix);
      let u_ovf_s = u256_ovf.to_str_radix(radix);
      assert_eq!(u256::from_str_radix(&u_max_s, radix), Ok(u256::MAX));
      assert_eq!(
        u256::from_str_radix(&u_max_s.to_ascii_uppercase(), radix),
        Ok(u256::MAX)
      );
      assert_eq!(
        u256::from_str_radix(&u_ovf_s, radix).unwrap_err().kind(),
        &IntErrorKind::PosOverflow
      );
      assert_eq!(
        u256::from_str_radix(&format!("{u_max_s}!"), radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::InvalidDigit
      );
      assert_eq!(
        u256::from_str_radix(&format!("{u_ovf_s}🚀"), radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::PosOverflow
      );

      let i_max_s = i256_max.to_str_radix(radix);
      let i_pos_ovf_s = i256_pos_ovf.to_str_radix(radix);
      let i_min_s = format!("-{}", i256_min_abs.to_str_radix(radix));
      let i_neg_ovf_s = format!("-{}", i256_neg_ovf.to_str_radix(radix));
      assert_eq!(i256::from_str_radix(&i_max_s, radix), Ok(i256::MAX));
      assert_eq!(i256::from_str_radix(&i_min_s, radix), Ok(i256::MIN));
      assert_eq!(
        i256::from_str_radix(&i_pos_ovf_s, radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::PosOverflow
      );
      assert_eq!(
        i256::from_str_radix(&i_neg_ovf_s, radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::NegOverflow
      );
      assert_eq!(
        i256::from_str_radix(&format!("{i_min_s}!"), radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::InvalidDigit
      );
      assert_eq!(
        i256::from_str_radix(&format!("{i_neg_ovf_s}🚀"), radix)
          .unwrap_err()
          .kind(),
        &IntErrorKind::NegOverflow
      );
    }

    // Verify invalid UTF-8 / mixed signs / embedded spaces on 256-bit array storages too.
    for bad in ["🚀", "12🚀", "+-1", "-+1", "1 2", "£10", "−1", "１２３"] {
      assert_eq!(
        bad.parse::<u256>().unwrap_err().kind(),
        &IntErrorKind::InvalidDigit
      );
      assert_eq!(
        bad.parse::<i256>().unwrap_err().kind(),
        &IntErrorKind::InvalidDigit
      );
      assert_eq!(
        bad.parse::<Uint<U256, [u8; 32]>>().unwrap_err().kind(),
        &IntErrorKind::InvalidDigit
      );
      assert_eq!(
        bad.parse::<Int<U256, [u32; 8]>>().unwrap_err().kind(),
        &IntErrorKind::InvalidDigit
      );
    }

    let neg_min = -BigInt::from(i256_min_abs);
    assert_eq!(
      i256::from_str_radix(&neg_min.to_str_radix(16), 16),
      Ok(i256::MIN)
    );
  }
}

mod float_conversions {
  use karat::{
    FromFloatError, Int, RoundingMode, Uint, i2048, i4096,
    traits::{ConstFixedInteger, IntegerFloat},
    typenum::{Sum, U1, U64, U1024},
    u1024, u2048, u4096,
  };

  type U1025 = Uint<Sum<U1024, U1>, [u64; 17]>;
  type U1088 = Uint<Sum<U1024, U64>, [u64; 17]>;
  type I1025 = Int<Sum<U1024, U1>, [u64; 17]>;
  type I1088 = Int<Sum<U1024, U64>, [u64; 17]>;

  #[test]
  fn wide_uint_and_int_to_f64_max_to_infinity_boundary() {
    // Exact `f64::MAX = (2^53 - 1) << 971 = 2^1024 - 2^971`.
    let mut f64_max_limbs = [0u64; 17];
    f64_max_limbs[15] = 0xffff_ffff_ffff_f800;

    // Largest integer rounding down to `f64::MAX`: `2^1024 - 2^970 - 1`.
    let mut max_finite_limbs = [u64::MAX; 17];
    max_finite_limbs[15] = 0xffff_ffff_ffff_fbff;
    max_finite_limbs[16] = 0;

    // Exact midpoint `f64::MAX + 2^970 = 2^1024 - 2^970`, which rounds to `+inf` (ties-to-even;
    // `f64::MAX` has an odd significand LSB).
    let mut min_inf_limbs = [0u64; 17];
    min_inf_limbs[15] = 0xffff_ffff_ffff_fc00;

    // `2^1024`, `(1 << 1024) + (1 << 1023)`, `2^1025 - 1`, and `2^1026`.
    let mut pow2_1024 = [0u64; 17];
    pow2_1024[16] = 1;

    let mut pow2_1024_plus_1023 = [0u64; 17];
    pow2_1024_plus_1023[15] = 0x8000_0000_0000_0000;
    pow2_1024_plus_1023[16] = 1;

    let mut pow2_1025_minus_1 = [u64::MAX; 17];
    pow2_1025_minus_1[16] = 1;

    let mut pow2_1026 = [0u64; 17];
    pow2_1026[16] = 4;

    let f64_max_bits = f64::MAX.to_bits();
    let f64_min_bits = f64::MIN.to_bits();
    let pos_inf_bits = f64::INFINITY.to_bits();
    let neg_inf_bits = f64::NEG_INFINITY.to_bits();

    // 1024-bit unsigned boundary.
    let u1024_exact = u1024::from_limbs(f64_max_limbs[..16].try_into().unwrap());
    let u1024_still_max = u1024::from_limbs(max_finite_limbs[..16].try_into().unwrap());
    let u1024_first_inf = u1024::from_limbs(min_inf_limbs[..16].try_into().unwrap());
    assert_eq!(u1024_exact.to_f64().to_bits(), f64_max_bits);
    assert_eq!(u1024_still_max.to_f64().to_bits(), f64_max_bits);
    assert_eq!(u1024_first_inf.to_f64().to_bits(), pos_inf_bits);
    assert_eq!(u1024::MAX.to_f64().to_bits(), pos_inf_bits);

    // 1025-bit unsigned boundary.
    assert_eq!(
      U1025::checked_from_limbs(f64_max_limbs)
        .unwrap()
        .to_f64()
        .to_bits(),
      f64_max_bits
    );
    assert_eq!(
      U1025::checked_from_limbs(max_finite_limbs)
        .unwrap()
        .to_f64()
        .to_bits(),
      f64_max_bits
    );
    for overflow_limbs in [
      min_inf_limbs,
      pow2_1024,
      pow2_1024_plus_1023,
      pow2_1025_minus_1,
    ] {
      let val = U1025::checked_from_limbs(overflow_limbs).unwrap();
      let f = val.to_f64();
      assert_eq!(f.to_bits(), pos_inf_bits);
      assert!(!f.is_nan() && f.is_infinite() && f.is_sign_positive());
    }
    assert_eq!(U1025::MAX.to_f64().to_bits(), pos_inf_bits);

    // 1088-bit unsigned boundary (includes 2^1026 and full 17-limb MAX).
    assert_eq!(
      U1088::from_limbs(f64_max_limbs).to_f64().to_bits(),
      f64_max_bits
    );
    assert_eq!(
      U1088::from_limbs(max_finite_limbs).to_f64().to_bits(),
      f64_max_bits
    );
    for overflow_limbs in [
      min_inf_limbs,
      pow2_1024,
      pow2_1024_plus_1023,
      pow2_1025_minus_1,
      pow2_1026,
    ] {
      let f = U1088::from_limbs(overflow_limbs).to_f64();
      assert_eq!(f.to_bits(), pos_inf_bits);
      assert!(!f.is_nan() && f.is_infinite() && f.is_sign_positive());
    }
    assert_eq!(U1088::MAX.to_f64().to_bits(), pos_inf_bits);
    assert_eq!(u2048::MAX.to_f64().to_bits(), pos_inf_bits);

    // Signed 1025-bit and 1088-bit negative mirrors.
    let i1025_exact = I1025::checked_from_limbs(f64_max_limbs).unwrap();
    let i1025_still_max = I1025::checked_from_limbs(max_finite_limbs).unwrap();
    let i1025_first_inf = I1025::checked_from_limbs(min_inf_limbs).unwrap();
    assert_eq!((-i1025_exact).to_f64().to_bits(), f64_min_bits);
    assert_eq!((-i1025_still_max).to_f64().to_bits(), f64_min_bits);
    assert_eq!((-i1025_first_inf).to_f64().to_bits(), neg_inf_bits);
    assert_eq!(I1025::MIN.to_f64().to_bits(), neg_inf_bits);

    let i1088_first_inf = I1088::from_limbs(min_inf_limbs);
    assert_eq!((-i1088_first_inf).to_f64().to_bits(), neg_inf_bits);
    assert_eq!(I1088::MIN.to_f64().to_bits(), neg_inf_bits);
    assert_eq!(I1088::MAX.to_f64().to_bits(), pos_inf_bits);
  }

  fn assert_non_finite_rejected<T>()
  where
    T: ConstFixedInteger + IntegerFloat + core::fmt::Debug,
  {
    let non_finite_f64s = [
      (f64::INFINITY, FromFloatError::Infinite, T::MAX),
      (f64::NEG_INFINITY, FromFloatError::Infinite, T::MIN),
      (f64::NAN, FromFloatError::Nan, T::ZERO),
      (-f64::NAN, FromFloatError::Nan, T::ZERO),
      (
        f64::from_bits(0x7ff0_0000_0000_0001),
        FromFloatError::Nan,
        T::ZERO,
      ),
      (
        f64::from_bits(0xfff8_0000_0000_0000),
        FromFloatError::Nan,
        T::ZERO,
      ),
      (
        f64::from_bits(0xfff0_0000_0000_0001),
        FromFloatError::Nan,
        T::ZERO,
      ),
      (
        f64::from_bits(0xffff_ffff_ffff_ffff),
        FromFloatError::Nan,
        T::ZERO,
      ),
    ];

    for (x, expected_err, expected_sat) in non_finite_f64s {
      assert_eq!(T::checked_from_f64(x), None, "checked_from_f64({x:?})");
      assert_eq!(
        T::exact_from_f64(x),
        Err(expected_err),
        "exact_from_f64({x:?})"
      );
      for mode in [RoundingMode::Down, RoundingMode::HalfEven, RoundingMode::Up] {
        assert_eq!(
          T::round_from_f64(x, mode),
          Err(expected_err),
          "round_from_f64({x:?}, {mode:?})"
        );
      }
      assert_eq!(
        T::saturating_from_f64(x),
        expected_sat,
        "saturating_from_f64({x:?})"
      );
    }

    let non_finite_f32s = [
      (f32::INFINITY, FromFloatError::Infinite, T::MAX),
      (f32::NEG_INFINITY, FromFloatError::Infinite, T::MIN),
      (f32::NAN, FromFloatError::Nan, T::ZERO),
      (-f32::NAN, FromFloatError::Nan, T::ZERO),
      (f32::from_bits(0x7f80_0001), FromFloatError::Nan, T::ZERO),
      (f32::from_bits(0xffc0_0000), FromFloatError::Nan, T::ZERO),
      (f32::from_bits(0xff80_0001), FromFloatError::Nan, T::ZERO),
      (f32::from_bits(0xffff_ffff), FromFloatError::Nan, T::ZERO),
    ];

    for (x, expected_err, expected_sat) in non_finite_f32s {
      assert_eq!(T::checked_from_f32(x), None, "checked_from_f32({x:?})");
      assert_eq!(
        T::exact_from_f32(x),
        Err(expected_err),
        "exact_from_f32({x:?})"
      );
      assert_eq!(
        T::round_from_f32(x, RoundingMode::HalfEven),
        Err(expected_err),
        "round_from_f32({x:?})"
      );
      assert_eq!(
        T::saturating_from_f32(x),
        expected_sat,
        "saturating_from_f32({x:?})"
      );
    }

    // Confirm finite `f64::MAX` converts cleanly and round-trips at widths > f64::MAX_EXP.
    let converted = T::exact_from_f64(f64::MAX).expect("f64::MAX fits in >1024-bit integer");
    assert_eq!(converted.to_f64().to_bits(), f64::MAX.to_bits());
  }

  #[test]
  fn widths_above_f64_max_exp_reject_non_finite_floats() {
    assert_non_finite_rejected::<u2048>();
    assert_non_finite_rejected::<i2048>();
    if !cfg!(miri) {
      assert_non_finite_rejected::<u4096>();
      assert_non_finite_rejected::<i4096>();
    }
  }
}

mod gcd {
  use karat::{
    Uint, i129,
    typenum::{U129, U192, U257},
    u129, u192, u257,
  };
  use num_bigint::{BigInt, Sign};

  // Seeded wide GCD pairs at 129, 192, and 257 bits where top-64-bit word quotients diverge from
  // the true Euclidean quotients (on step 1 and after multi-step Lehmer runs), alongside the
  // largest consecutive Fibonacci neighbours at each bit width.
  const GCD_129_PAIRS: &[(&str, [u64; 3], [u64; 3], [u64; 3])] = &[
    (
      "fib_129",
      [0xf8be_5493_1aab_3e85, 0x9523_a14f_41e2_4f1b, 1],
      [0xc8a7_213b_3332_70f8, 0xfa63_c8d9_fa21_6a8f, 0],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_129_0",
      [0x60ec_e927_8b49_dd5b, 0xe625_5a73_416b_bace, 1],
      [0xa4e5_a880_f03d_75e5, 0x1c98_c915_d6ab_fbee, 0],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_129_1",
      [0xb6e9_f438_6b41_c7d9, 0x29d6_15da_e5fc_ed61, 1],
      [0xb9b8_0cbe_0322_a569, 0x1185_1058_2ba5_7761, 0],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_129_2",
      [0x0ca4_0207_6bb9_278c, 0x0d8d_3ed7_1a7a_8bd9, 1],
      [0xd937_7f57_1fa2_65d8, 0x86c6_9f6b_8d3d_45ed, 0],
      [4, 0, 0],
    ),
    (
      "multi_diverge_129_0_s20",
      [0x4596_652f_3b64_ba79, 0xca49_220a_853e_7fae, 1],
      [0x4160_7a78_9c38_7e7a, 0xb567_3347_4971_58ac, 0],
      [1, 0, 0],
    ),
    (
      "multi_diverge_129_1_s20",
      [0x20cc_34e0_fd70_7ecf, 0x1891_5dfd_adc5_fe21, 1],
      [0x5458_be93_65fa_5e27, 0xa94d_51be_d9e3_7435, 0],
      [1, 0, 0],
    ),
    (
      "multi_diverge_129_2_s15",
      [0x78a7_e8cd_f829_bb8e, 0x8562_5ced_2bcd_2a66, 1],
      [0xe08d_a6da_58ac_214a, 0xe6e9_dc03_5da4_7775, 0],
      [0x0000_0003_326e_ed6e, 0, 0],
    ),
  ];
  const GCD_192_PAIRS: &[(&str, [u64; 3], [u64; 3], [u64; 3])] = &[
    (
      "fib_192",
      [
        0x86d5_c7d6_3103_6e09,
        0x7484_1c1e_eb08_f094,
        0xe4da_cbdd_2685_42ea,
      ],
      [
        0xd9f9_baad_092a_4119,
        0x25b9_a593_85bb_b2fc,
        0x8d70_a1a5_888d_8143,
      ],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_192_0",
      [
        0x30aa_6257_5529_6a12,
        0x2a60_2846_2a76_8a9b,
        0xa0ed_083e_9bb8_be63,
      ],
      [
        0x552c_fd65_6be6_3c0f,
        0xfe01_add6_3bbb_5c79,
        0x35a4_5814_de92_ea21,
      ],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_192_1",
      [
        0x1d07_c004_6085_b119,
        0x0e1b_a65c_21c6_5113,
        0x8da1_9dd1_506b_af41,
      ],
      [
        0x2956_849d_6c64_13ba,
        0x8624_6d2f_016f_1927,
        0x1c53_85f6_a9af_230d,
      ],
      [1, 0, 0],
    ),
    (
      "step1_mismatch_192_2",
      [
        0xd504_6a77_02da_3bdb,
        0x3fca_d30e_bd22_7c5c,
        0x8d00_943d_d388_09d4,
      ],
      [
        0xfe2a_b2f0_d094_b32f,
        0xd461_827b_1089_51aa,
        0x084b_5403_a308_0094,
      ],
      [3, 0, 0],
    ),
    (
      "multi_diverge_192_0_s18",
      [
        0x5223_89dc_a1be_7112,
        0xf690_4e5e_2119_2fea,
        0x8b80_e5ec_4b66_4273,
      ],
      [
        0x6d1f_e757_5b8f_edd1,
        0x19c3_5fba_c08a_87ab,
        0x6e70_9eff_b7ac_2f81,
      ],
      [1, 0, 0],
    ),
    (
      "multi_diverge_192_1_s24",
      [
        0x3cad_3a56_26d3_80c1,
        0x7366_6f73_5d39_7b4d,
        0xa89c_2665_c6ca_ac14,
      ],
      [
        0x6c4c_a77a_6b29_d2a6,
        0x7a9c_44dc_1a88_0a65,
        0x7852_52d4_fa1b_de70,
      ],
      [1, 0, 0],
    ),
    (
      "multi_diverge_192_2_s28",
      [
        0x44f4_24dd_5608_c68f,
        0xe87e_c12b_2f76_60b9,
        0x9590_78c2_f67c_eb0e,
      ],
      [
        0xac03_81ac_1c8e_9e63,
        0x5f12_f47e_de88_f3ac,
        0x772c_dcbc_300a_da63,
      ],
      [0x0000_0001_77c2_cc43, 0, 0],
    ),
  ];
  const GCD_257_PAIRS: &[(&str, [u64; 5], [u64; 5], [u64; 5])] = &[
    (
      "fib_257",
      [
        0x9ed0_450e_f1f5_0fe9,
        0x4467_ef91_760c_85b1,
        0x55cd_edbc_f8df_8529,
        0x5272_6b60_8311_4e05,
        1,
      ],
      [
        0xcc70_eb22_d7c2_8187,
        0xe1cc_7390_52cb_fa4b,
        0x4fdf_4e79_a339_eb28,
        0xd12b_f5c7_f45a_49f5,
        0,
      ],
      [1, 0, 0, 0, 0],
    ),
    (
      "step1_mismatch_257_0",
      [
        0x734d_96c9_3cfd_d0fd,
        0xe466_8a1e_b906_f064,
        0xb313_5a0c_6bf1_24da,
        0xc4c6_f5cf_acc1_f56c,
        1,
      ],
      [
        0xb9b8_4fb3_e5e5_9593,
        0x66ee_d66e_e3d5_6c5d,
        0x947d_ec17_eb4d_7061,
        0x5a8e_3129_88f3_977d,
        0,
      ],
      [1, 0, 0, 0, 0],
    ),
    (
      "step1_mismatch_257_1",
      [
        0x2647_2692_4c22_acea,
        0xb72c_ca20_4ca3_88f2,
        0x1971_d6bd_095f_4baf,
        0x5cd1_7712_d8a7_38ad,
        1,
      ],
      [
        0x0d1a_437b_8224_27d1,
        0x6262_2f85_96e8_7def,
        0xf3e6_a58c_21d5_18e2,
        0x45c3_7e36_f821_71bc,
        0,
      ],
      [1, 0, 0, 0, 0],
    ),
    (
      "step1_mismatch_257_2",
      [
        0x13c4_a1e6_c038_a35d,
        0x257c_f8ad_3792_6b84,
        0x28f0_b596_3c71_fdb3,
        0xd1a7_7528_9f43_03a1,
        1,
      ],
      [
        0x9ad6_70c5_8594_4b32,
        0xff9f_02fa_c8d3_ad10,
        0xc5f1_c155_878c_69de,
        0xe8d3_ba94_4fa1_81d1,
        0,
      ],
      [3, 0, 0, 0, 0],
    ),
    (
      "multi_diverge_257_0_s26",
      [
        0xd3e4_2469_dc4f_d637,
        0x6cf2_e933_2281_cbfd,
        0xc2e9_c201_aad3_9e26,
        0xc9ac_effa_bc46_d390,
        1,
      ],
      [
        0xb8f5_3484_5867_de2f,
        0x783f_4eeb_896e_ddc3,
        0x061a_e084_a1d4_e4a6,
        0xc239_8008_d76b_0d83,
        0,
      ],
      [1, 0, 0, 0, 0],
    ),
    (
      "multi_diverge_257_1_s14",
      [
        0xa3b0_8a39_0f97_90e3,
        0x5b1f_bee3_8b1a_fa8f,
        0xcd2d_e0e0_4f9f_b6db,
        0x9475_a6de_2307_4cbd,
        1,
      ],
      [
        0x2e28_4c85_cc6c_0cb1,
        0x2b43_0f8c_bbdf_423b,
        0x59c2_f3d5_efe6_babb,
        0xc350_ef28_efa5_12d1,
        0,
      ],
      [1, 0, 0, 0, 0],
    ),
    (
      "multi_diverge_257_2_s19",
      [
        0x7606_c23e_47fa_221c,
        0xdade_27c8_7c19_3d22,
        0x1da9_e63d_3196_2cd9,
        0x06f3_e177_0b74_a1ba,
        1,
      ],
      [
        0xeaf6_c206_dbb5_a5e8,
        0x9e76_4c15_385c_3278,
        0xcdff_24b1_73bb_de78,
        0xe635_7bfe_f352_a182,
        0,
      ],
      [0x0000_0005_aeef_790c, 0, 0, 0, 0],
    ),
  ];

  #[test]
  fn lehmer_129_192_257_bit_divergent_and_fibonacci_gcd() {
    type U129x32 = Uint<U129, [u32; 5]>;
    type U129x128 = Uint<U129, [u128; 2]>;
    type U192x32 = Uint<U192, [u32; 6]>;
    type U257x32 = Uint<U257, [u32; 9]>;

    for (idx, &(name, a_l, b_l, g_l)) in GCD_129_PAIRS.iter().enumerate() {
      let a = u129::checked_from_limbs(a_l).unwrap();
      let b = u129::checked_from_limbs(b_l).unwrap();
      let expected = u129::checked_from_limbs(g_l).unwrap();

      assert_eq!(a.gcd(&b), expected, "{name}: gcd(a, b)");
      assert_eq!(b.gcd(&a), expected, "{name}: gcd(b, a)");

      let (g, x, y) = a.extended_gcd(&b);
      assert_eq!(g, expected, "{name}: extended_gcd");
      let big_a = BigInt::from_bytes_le(Sign::Plus, &a.to_le_bytes());
      let big_b = BigInt::from_bytes_le(Sign::Plus, &b.to_le_bytes());
      let big_g = BigInt::from_bytes_le(Sign::Plus, &g.to_le_bytes());
      let big_x = BigInt::from_signed_bytes_le(&x.to_le_bytes());
      let big_y = BigInt::from_signed_bytes_le(&y.to_le_bytes());
      assert_eq!(
        &big_a * &big_x + &big_b * &big_y,
        big_g,
        "{name}: Bezout identity"
      );

      if !cfg!(miri) || matches!(idx, 0 | 1 | 4) {
        let a32 = U129x32::checked_from_le_bytes(a.to_le_bytes()).unwrap();
        let b32 = U129x32::checked_from_le_bytes(b.to_le_bytes()).unwrap();
        let g32 = U129x32::checked_from_le_bytes(expected.to_le_bytes()).unwrap();
        assert_eq!(a32.gcd(&b32), g32, "{name}: [u32; 5]");

        let a128 = U129x128::checked_from_le_bytes(a.to_le_bytes()).unwrap();
        let b128 = U129x128::checked_from_le_bytes(b.to_le_bytes()).unwrap();
        let g128 = U129x128::checked_from_le_bytes(expected.to_le_bytes()).unwrap();
        assert_eq!(a128.gcd(&b128), g128, "{name}: [u128; 2]");
      }
    }

    for (idx, &(name, a_l, b_l, g_l)) in GCD_192_PAIRS.iter().enumerate() {
      let a = u192::from_limbs(a_l);
      let b = u192::from_limbs(b_l);
      let expected = u192::from_limbs(g_l);

      assert_eq!(a.gcd(&b), expected, "{name}: gcd(a, b)");
      assert_eq!(b.gcd(&a), expected, "{name}: gcd(b, a)");

      let (g, x, y) = a.extended_gcd(&b);
      assert_eq!(g, expected, "{name}: extended_gcd");
      let big_a = BigInt::from_bytes_le(Sign::Plus, &a.to_le_bytes());
      let big_b = BigInt::from_bytes_le(Sign::Plus, &b.to_le_bytes());
      let big_g = BigInt::from_bytes_le(Sign::Plus, &g.to_le_bytes());
      let big_x = BigInt::from_signed_bytes_le(&x.to_le_bytes());
      let big_y = BigInt::from_signed_bytes_le(&y.to_le_bytes());
      assert_eq!(
        &big_a * &big_x + &big_b * &big_y,
        big_g,
        "{name}: Bezout identity"
      );

      if !cfg!(miri) || matches!(idx, 0 | 1 | 4) {
        let a32 = U192x32::from_le_bytes(a.to_le_bytes());
        let b32 = U192x32::from_le_bytes(b.to_le_bytes());
        let g32 = U192x32::from_le_bytes(expected.to_le_bytes());
        assert_eq!(a32.gcd(&b32), g32, "{name}: [u32; 6]");
      }
    }

    for (idx, &(name, a_l, b_l, g_l)) in GCD_257_PAIRS.iter().enumerate() {
      let a = u257::checked_from_limbs(a_l).unwrap();
      let b = u257::checked_from_limbs(b_l).unwrap();
      let expected = u257::checked_from_limbs(g_l).unwrap();

      assert_eq!(a.gcd(&b), expected, "{name}: gcd(a, b)");
      assert_eq!(b.gcd(&a), expected, "{name}: gcd(b, a)");

      let (g, x, y) = a.extended_gcd(&b);
      assert_eq!(g, expected, "{name}: extended_gcd");
      let big_a = BigInt::from_bytes_le(Sign::Plus, &a.to_le_bytes());
      let big_b = BigInt::from_bytes_le(Sign::Plus, &b.to_le_bytes());
      let big_g = BigInt::from_bytes_le(Sign::Plus, &g.to_le_bytes());
      let big_x = BigInt::from_signed_bytes_le(&x.to_le_bytes());
      let big_y = BigInt::from_signed_bytes_le(&y.to_le_bytes());
      assert_eq!(
        &big_a * &big_x + &big_b * &big_y,
        big_g,
        "{name}: Bezout identity"
      );

      if !cfg!(miri) || matches!(idx, 0 | 1 | 4) {
        let a32 = U257x32::checked_from_le_bytes(a.to_le_bytes()).unwrap();
        let b32 = U257x32::checked_from_le_bytes(b.to_le_bytes()).unwrap();
        let g32 = U257x32::checked_from_le_bytes(expected.to_le_bytes()).unwrap();
        assert_eq!(a32.gcd(&b32), g32, "{name}: [u32; 9]");
      }
    }

    // Signed 129-bit negative operands share the same unsigned GCD.
    let s_a = i129::from_str_radix("-340282366920938463463374607431768211455", 10).unwrap();
    let s_b = i129::from_str_radix("340282366920938463463374607431768211453", 10).unwrap();
    assert_eq!(s_a.gcd(&s_b), u129::ONE);
    assert_eq!(s_a.gcd(&(-s_b)), u129::ONE);
  }
}

#[cfg(feature = "num-traits")]
mod num_traits_shifts {
  use ::num_traits::{CheckedShl, CheckedShr};
  use karat::{
    Int, i0, i1, i7, i129, i256,
    traits::ConstFixedInteger,
    typenum::{U64, U256},
  };

  fn assert_generic_checked_shifts<T>(sample_neg: T, expected_shl1: T, expected_shr1: T, bits: u32)
  where
    T: ConstFixedInteger + CheckedShl + CheckedShr + core::fmt::Debug,
  {
    assert_eq!(CheckedShl::checked_shl(&sample_neg, 0), Some(sample_neg));
    assert_eq!(CheckedShr::checked_shr(&sample_neg, 0), Some(sample_neg));
    assert_eq!(CheckedShl::checked_shl(&sample_neg, 1), Some(expected_shl1));
    assert_eq!(CheckedShr::checked_shr(&sample_neg, 1), Some(expected_shr1));
    assert_eq!(CheckedShl::checked_shl(&sample_neg, bits), None);
    assert_eq!(CheckedShr::checked_shr(&sample_neg, bits), None);
    assert_eq!(CheckedShl::checked_shl(&sample_neg, bits + 1), None);
    assert_eq!(CheckedShr::checked_shr(&sample_neg, bits + 1), None);
    assert_eq!(CheckedShl::checked_shl(&sample_neg, u32::MAX), None);
    assert_eq!(CheckedShr::checked_shr(&sample_neg, u32::MAX), None);
  }

  #[test]
  fn signed_checked_shl_and_arithmetic_checked_shr() {
    // 0-bit signed integer: every shift amount >= 0 returns None.
    assert_eq!(CheckedShl::checked_shl(&i0::ZERO, 0), None);
    assert_eq!(CheckedShr::checked_shr(&i0::ZERO, 0), None);
    assert_eq!(CheckedShl::checked_shl(&i0::ZERO, 1), None);
    assert_eq!(CheckedShr::checked_shr(&i0::ZERO, 1), None);

    // 1-bit signed integer (holds only -1 and 0): shift 0 succeeds, >= 1 returns None.
    assert_eq!(CheckedShl::checked_shl(&i1::MIN, 0), Some(i1::MIN));
    assert_eq!(CheckedShr::checked_shr(&i1::MIN, 0), Some(i1::MIN));
    assert_eq!(CheckedShl::checked_shl(&i1::MIN, 1), None);
    assert_eq!(CheckedShr::checked_shr(&i1::MIN, 1), None);

    // Narrow native signed integer (`i7`, range -64..=63).
    assert_generic_checked_shifts(i7::new(-15), i7::new(-30), i7::new(-8), 7);
    assert_eq!(CheckedShl::checked_shl(&i7::ONE, 6), Some(i7::MIN));
    assert_eq!(CheckedShl::checked_shl(&i7::new(-1), 6), Some(i7::MIN));
    assert_eq!(CheckedShl::checked_shl(&i7::MIN, 1), Some(i7::ZERO));
    assert_eq!(CheckedShr::checked_shr(&i7::MIN, 6), Some(i7::new(-1)));
    assert_eq!(CheckedShr::checked_shr(&i7::new(-1), 6), Some(i7::new(-1)));
    assert_eq!(CheckedShr::checked_shr(&i7::MAX, 6), Some(i7::ZERO));
    assert_eq!(CheckedShr::checked_shr(&i7::new(-16), 2), Some(i7::new(-4)));
    assert_eq!(CheckedShr::checked_shr(&i7::new(-15), 2), Some(i7::new(-4)));

    // Full native 64-bit signed integer.
    assert_generic_checked_shifts(
      Int::<U64>::new(-101),
      Int::<U64>::new(-202),
      Int::<U64>::new(-51),
      64,
    );
    assert_eq!(
      CheckedShl::checked_shl(&Int::<U64>::ONE, 63),
      Some(Int::<U64>::MIN)
    );
    assert_eq!(
      CheckedShr::checked_shr(&Int::<U64>::MIN, 63),
      Some(Int::<U64>::new(-1))
    );
    assert_eq!(
      CheckedShr::checked_shr(&Int::<U64>::MAX, 63),
      Some(Int::<U64>::ZERO)
    );

    // Non-limb-multiple wide signed integer (`i129`, Bits = 129).
    let neg_one_129 = -i129::ONE;
    assert_generic_checked_shifts(
      i129::from_str_radix("-35", 10).unwrap(),
      i129::from_str_radix("-70", 10).unwrap(),
      i129::from_str_radix("-18", 10).unwrap(),
      129,
    );
    assert_eq!(CheckedShl::checked_shl(&i129::ONE, 128), Some(i129::MIN));
    assert_eq!(CheckedShr::checked_shr(&i129::MIN, 128), Some(neg_one_129));
    assert_eq!(CheckedShr::checked_shr(&neg_one_129, 64), Some(neg_one_129));
    assert_eq!(CheckedShr::checked_shr(&i129::MAX, 128), Some(i129::ZERO));
    assert_eq!(CheckedShl::checked_shl(&i129::ONE, 129), None);
    assert_eq!(CheckedShr::checked_shr(&i129::MIN, 129), None);

    // Wide 256-bit signed integer (`i256`, default `[u64; 4]`) and alternate limb storages.
    let neg_one_256 = -i256::ONE;
    assert_generic_checked_shifts(
      i256::from_str_radix("-257", 10).unwrap(),
      i256::from_str_radix("-514", 10).unwrap(),
      i256::from_str_radix("-129", 10).unwrap(),
      256,
    );
    assert_eq!(CheckedShl::checked_shl(&i256::ONE, 255), Some(i256::MIN));
    assert_eq!(CheckedShl::checked_shl(&i256::MIN, 1), Some(i256::ZERO));
    assert_eq!(CheckedShr::checked_shr(&i256::MIN, 255), Some(neg_one_256));
    assert_eq!(
      CheckedShr::checked_shr(&neg_one_256, 192),
      Some(neg_one_256)
    );
    assert_eq!(CheckedShr::checked_shr(&i256::MAX, 255), Some(i256::ZERO));
    // Arithmetic right shift across a 64-bit limb boundary preserves sign-extension in top limb.
    let min_shr_64 = CheckedShr::checked_shr(&i256::MIN, 64).unwrap();
    assert_eq!(
      min_shr_64,
      i256::from_limbs([0, 0, 0x8000_0000_0000_0000, u64::MAX])
    );

    type I256Bytes = Int<U256, [u8; 32]>;
    type I256Words = Int<U256, [u32; 8]>;
    assert_generic_checked_shifts(
      I256Bytes::from_str_radix("-19", 10).unwrap(),
      I256Bytes::from_str_radix("-38", 10).unwrap(),
      I256Bytes::from_str_radix("-10", 10).unwrap(),
      256,
    );
    assert_generic_checked_shifts(
      I256Words::from_str_radix("-19", 10).unwrap(),
      I256Words::from_str_radix("-38", 10).unwrap(),
      I256Words::from_str_radix("-10", 10).unwrap(),
      256,
    );
  }
}
