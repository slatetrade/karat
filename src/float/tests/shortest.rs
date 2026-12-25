//! Tests of the shortest-decimal definition (`is_shortest` with exact `BigInt` arithmetic) across
//! all formats and both word families, and against `core` for `f32` and `f64`.

use core::fmt::Write as _;
use num_bigint::BigInt;
use std::{format, string::String, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  BF16, Class, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F80, F128, MINI, Mini, Model,
  small_encodings,
};
use crate::{
  FiniteOnly, Ieee, NanOnly, X87,
  aliases::{self, f80},
  bigint::{Tier, floats::Words, tier},
  float::{
    format::{Binary32, Binary64, Spec},
    text::{self, Shortest},
    word,
  },
};

/// The 21 golden `f80` rows requiring full power-of-five precision (including the 29-character
/// longest text).
pub(super) const F80_GOLDEN: [(u128, &str); 21] = [
  (0x804ef_f8cd_3811_efde_bb5, "-1.01434755867870138754e-4908"),
  (0x075df_1421_1585_0a78_bda, "8.7577946163799099133e-4365"),
  (0x1f6ab_c802_972d_d336_029, "1.8919471857206623135e-2511"),
  (0x3cddf_2334_45ea_f84c_8e2, "7.094276586584534385e-242"),
  (0x4c6f9_bdcb_3536_551b_9eb, "3.6731340604429901115e958"),
  (0x4f4fd_e20e_c71e_369c_08b, "1.8922457040583884604e1180"),
  (0x04e7f_8512_bbe8_2c0c_042, "2.0231226270409505797e-4554"),
  (0x3466a_d527_876b_5ffa_8cb, "2.3636707082049723876e-894"),
  (0x7ecd8_f44a_cd6b_86e5_ef7, "1.0214339983988342048e4840"),
  (0x199df_3955_3f61_39d8_de1, "2.2840213966628145742e-2958"),
  (0x19a2f_3955_3f61_39d8_de1, "7.3088684693210066374e-2957"),
  (0x040ff_ca1a_8fd3_5fff_4fa, "1.95444762530883234e-4619"),
  (0x15b6f_4814_f48b_a225_593, "4.2793215275105598167e-3259"),
  (0x1f679_6cce_df57_dc2b_354, "1.8919471857206623135e-2512"),
  (0x7686c_8c9b_45c6_bc04_c64, "1.8760182523884688499e4202"),
  (0x4c1dc_d040_8695_b756_2af, "9.9913417343253694043e933"),
  (0x4c1dc_d040_8695_b756_2ae, "9.991341734325369404e933"),
  (0x4f51d_e20e_c71e_369c_08c, "7.568982816233553842e1180"),
  (0x4f51d_e20e_c71e_369c_08b, "7.5689828162335538418e1180"),
  (0x79c3e_35dd_a6b4_7f4e_8e3, "7.6048841688526679845e4451"),
  (0x702fb_ed1e_a2df_2ff1_f2a, "4.7801374666573271086e3713"),
];

/// The 21 golden `f128` rows requiring full 256-bit power-of-five precision (including the
/// 44-character longest text).
pub(super) const F128_GOLDEN: [(u128, &str); 21] = [
  (
    0x804efdfd5c7637f8fc9c5883de09c1e3,
    "-1.01214359626681964666747751103773335e-4908",
  ),
  (
    0x49494b4a26fee202b456735e023b7f21,
    "9.147398549159389053132190070784383e715",
  ),
  (
    0x4949b9b833fe82ae45c899d2ada4a982,
    "1.2196531398879185404176253427712511e716",
  ),
  (
    0x09e3d77db1443d82a8f7ff4b33708310,
    "2.4988114748499220339221276014448026e-4170",
  ),
  (
    0x37952caaef34c608080750fd906c80ff,
    "4.479568354266396385236129338774721e-649",
  ),
  (
    0x0f4be2f2009cb5349e377e2d45110e3f,
    "1.0806176574650647401907607278633609e-3753",
  ),
  (
    0x1f42539a5dded6a2a8569404ef45a5b6,
    "1.550022085827355244252547681424319e-2523",
  ),
  (
    0x2b173e34ae16645f7d27c56becc0725e,
    "9.592488936566199701599835905401165e-1612",
  ),
  (
    0x4945b9b833fe82ae45c899d2ada4a982,
    "7.622832124299490877610158392320319e714",
  ),
  (
    0x611116b8a4ceea06457a0e03eeb00454,
    "3.6047357195734924359037750219855466e2548",
  ),
  (
    0x0f22b46d91f317d7de0587992a1d10a5,
    "4.4407557632028900177684529999564686e-3766",
  ),
  (
    0x290d4c53cad3f99a7d8dccb525752752,
    "7.296784857364725524396209388186221e-1769",
  ),
  (
    0x37fe0927a85c9bc4a6ee0cd02de17b35,
    "1.6025020628927206049460164935759093e-617",
  ),
  (
    0x4947b9b833fe82ae45c899d2ada4a982,
    "3.0491328497197963510440633569281277e715",
  ),
  (
    0x6435bbcac6a3810ca9a26bc5be56dfd5,
    "6.1234954636961297919524957235639395e2790",
  ),
  (
    0x631bd8ad451d4e8c7e3d3952f7694a9f,
    "8.3931576808250481298379257668436256e2705",
  ),
  (
    0x45d2ecd8ae869ea086a0e296b03af354,
    "1.3188492897172729344670544615105709e449",
  ),
  (
    0x430379cde1d56ce4da16fa97dc30873f,
    "3.6659243629602611039912626169889605e232",
  ),
  (
    0x56e4f312b0e58b2f2a0b9296ffcaaa13,
    "4.2337840896635218795432876918532382e1764",
  ),
  (
    0x4e491b862d47f5b9af98871bf1a4cda5,
    "1.6295744156255203690598005732543954e1101",
  ),
  (
    0x39c666037d3cf5f3983f3bac4a971a3a,
    "4.0260253276676546342196227241896123e-480",
  ),
];

fn abs_diff(a: &BigInt, b: &BigInt) -> BigInt {
  if a >= b { a - b } else { b - a }
}

/// Precomputed powers of ten `10^0..=10^max` for exact big-integer oracle comparisons.
struct Pow10Cache(Vec<BigInt>);

impl Pow10Cache {
  fn new(max_exp: usize) -> Self {
    let mut table = Vec::with_capacity(max_exp + 1);
    let mut cur = BigInt::from(1u8);
    table.push(cur.clone());
    for _ in 0..max_exp {
      cur *= 10u8;
      table.push(cur.clone());
    }
    Self(table)
  }

  fn get(&self, exp: u32) -> BigInt {
    if let Some(entry) = self.0.get(exp as usize) {
      entry.clone()
    } else {
      crate::bigint::pow10(exp)
    }
  }
}

/// Decides with exact integers whether `digits * 10^exponent` is the shortest decimal of the
/// positive finite encoding `magnitude` in `model`.
fn is_shortest_with(
  model: Model,
  magnitude: u128,
  digits: u128,
  exponent: i32,
  pow10: &Pow10Cache,
) -> bool {
  if digits == 0 || digits.is_multiple_of(10) {
    return false;
  }
  let (c, q) = model.finite(magnitude);
  assert!(c != 0, "zero has no shortest digits");
  let p = model.precision();
  let narrow = c == (1u128 << (p - 1)) && q > model.quantum();

  let t = exponent - 1;
  let a_scale = pow10.get((-t).max(0) as u32) << ((q - 2).max(0) as usize);
  let b_scale = pow10.get(t.max(0) as u32) << ((2 - q).max(0) as usize);

  let value = &a_scale * (4 * c);
  let low = &a_scale * (4 * c - 2 + u128::from(narrow));
  let high = &a_scale * (4 * c + 2);
  let even = c.is_multiple_of(2);

  let inside = |n: &BigInt| -> bool {
    let pos = n * &b_scale;
    if even {
      low <= pos && pos <= high
    } else {
      low < pos && pos < high
    }
  };

  let ten_digits = BigInt::from(digits) * 10u8;
  if !inside(&ten_digits) {
    return false;
  }

  let mut candidates: Vec<BigInt> = Vec::new();
  if digits >= 10 {
    let hundred_b = &b_scale * 100u8;
    let a = &value / &hundred_b;
    let a0 = &a * 100u8;
    let a1 = (&a + 1u8) * 100u8;
    if inside(&a0) || inside(&a1) {
      return false;
    }
    let ten_b = &b_scale * 10u8;
    let b = &value / &ten_b;
    candidates.push(&b * 10u8);
    candidates.push((&b + 1u8) * 10u8);
  } else {
    for d in 1u32..=9 {
      candidates.push(BigInt::from(d));
      candidates.push(BigInt::from(10 * d));
      candidates.push(BigInt::from(100 * d));
    }
  }

  let mut best: Option<(BigInt, BigInt)> = None;
  for cand in candidates {
    if !inside(&cand) {
      continue;
    }
    let dist = abs_diff(&(&cand * &b_scale), &value);
    let take = match &best {
      None => true,
      Some((best_cand, best_dist)) => {
        dist < *best_dist || (dist == *best_dist && cand > *best_cand)
      }
    };
    if take {
      best = Some((cand, dist));
    }
  }

  matches!(best, Some((best_cand, _)) if best_cand == ten_digits)
}

pub(super) fn is_shortest(model: Model, magnitude: u128, digits: u128, exponent: i32) -> bool {
  let cache = Pow10Cache::new(0);
  is_shortest_with(model, magnitude, digits, exponent, &cache)
}

#[inline(never)]
fn check_small_format_shortest<F: Spec>(model: Model, pow10: &Pow10Cache) {
  let step = if tier().is_debug() && model.bits() == 16 {
    7
  } else {
    1
  };
  let encodings = small_encodings(model.bits());
  for &bits in encodings.iter().step_by(step) {
    let (class, neg) = model.decode(bits);
    if neg
      || !matches!(
        class,
        Class::Subnormal | Class::Normal | Class::PseudoDenormal
      )
    {
      continue;
    }
    let (ds, es) = word::small::shortest::<F>(bits as u32);
    let small = text::strip_zeros(u128::from(ds), es);
    let (dw, ew) = word::wide::shortest::<F>(bits);
    let wide = text::strip_zeros(dw, ew);
    let comp = text::compute::<F>(bits);

    assert_eq!(
      (small.digits, small.exponent),
      (wide.digits, wide.exponent),
      "{model:?} bits={bits:#x} small vs wide"
    );
    assert_eq!(
      (small.digits, small.exponent),
      (comp.digits, comp.exponent),
      "{model:?} bits={bits:#x} small vs compute"
    );
    assert!(
      is_shortest_with(model, bits, small.digits, small.exponent, pow10),
      "{model:?} bits={bits:#x}: ({}, {}) is not the shortest decimal",
      small.digits,
      small.exponent
    );
  }
}

#[test]
fn shortest_small_formats_and_mini() {
  let pow10 = Pow10Cache::new(64);
  check_small_format_shortest::<(U5, U10, Ieee)>(F16, &pow10);
  check_small_format_shortest::<(U8, U7, Ieee)>(BF16, &pow10);
  check_small_format_shortest::<(U4, U3, NanOnly)>(F8E4M3, &pow10);
  check_small_format_shortest::<(U5, U2, Ieee)>(F8E5M2, &pow10);
  check_small_format_shortest::<(U2, U3, FiniteOnly)>(F6E2M3, &pow10);
  check_small_format_shortest::<(U3, U2, FiniteOnly)>(F6E3M2, &pow10);
  check_small_format_shortest::<(U2, U1, FiniteOnly)>(F4E2M1, &pow10);
  check_small_format_shortest::<Mini>(MINI, &pow10);
}

#[test]
fn shortest_rows_differing_from_core_dragon() {
  let bf16_min = text::shortest::<(U8, U7, Ieee)>(0x0001);
  assert_eq!((bf16_min.digits, bf16_min.exponent), (9, -41));
  assert!(is_shortest(BF16, 0x0001, 9, -41));
  assert!(!is_shortest(BF16, 0x0001, 1, -40));

  let e5m2_val = text::shortest::<(U5, U2, Ieee)>(0x2e);
  assert_eq!((e5m2_val.digits, e5m2_val.exponent), (9, -2));
  assert!(is_shortest(F8E5M2, 0x2e, 9, -2));
  assert!(!is_shortest(F8E5M2, 0x2e, 1, -1));
}

#[inline(never)]
fn check_shortest_table<F: Spec>(model: Model) {
  let expected_len = 1usize << (F::BITS - 1);
  assert_eq!(F::SHORTEST.len(), expected_len);
  for mag in 0..(expected_len as u128) {
    let (class, _) = model.decode(mag);
    if matches!(class, Class::Subnormal | Class::Normal) {
      let from_table = text::shortest::<F>(mag);
      let computed = text::compute::<F>(mag);
      assert_eq!(
        (from_table.digits, from_table.exponent),
        (computed.digits, computed.exponent),
        "{model:?} mag={mag:#x} table vs compute"
      );
    }
  }
}

#[test]
fn shortest_tables_match_compute() {
  const E4M3_CONST: Shortest = text::shortest::<(U4, U3, NanOnly)>(0x3a);
  assert_eq!((E4M3_CONST.digits, E4M3_CONST.exponent), (13, -1));

  check_shortest_table::<(U4, U3, NanOnly)>(F8E4M3);
  check_shortest_table::<(U5, U2, Ieee)>(F8E5M2);
  check_shortest_table::<(U2, U3, FiniteOnly)>(F6E2M3);
  check_shortest_table::<(U3, U2, FiniteOnly)>(F6E3M2);
  check_shortest_table::<(U2, U1, FiniteOnly)>(F4E2M1);

  assert_eq!(<(U5, U10, Ieee) as Spec>::SHORTEST.len(), 0);
  assert_eq!(<(U8, U7, Ieee) as Spec>::SHORTEST.len(), 0);
  assert_eq!(<(U15, U64, X87) as Spec>::SHORTEST.len(), 0);
  assert_eq!(<(U15, U112, Ieee) as Spec>::SHORTEST.len(), 0);
  assert_eq!(<Binary32 as Spec>::SHORTEST.len(), 0);
  assert_eq!(<Binary64 as Spec>::SHORTEST.len(), 0);
  assert_eq!(<Mini as Spec>::SHORTEST.len(), 0);
}

/// Checks the shortest decimal of each number of a sample, and that `{:e}` of its negation, which
/// `negated` writes, is at most `longest` characters long: the docs count the sign.
#[inline(never)]
fn check_wide_format_shortest<F: Spec>(
  model: Model,
  golden: &[(u128, &str)],
  miri_samples: &[u128],
  pow10: &Pow10Cache,
  longest: usize,
  negated: fn(u128) -> String,
) {
  let mag_mask = u128::MAX >> (129 - F::BITS);
  let mut patterns: Vec<u128> = Vec::new();

  if tier().is_miri() {
    patterns.extend_from_slice(miri_samples);
  } else {
    let (binade_stride, random_count) = match tier() {
      Tier::Full => (1usize, 1usize << 14),
      Tier::Debug => (257usize, 256usize),
      Tier::Miri => unreachable!(),
    };
    let max_biased = (1u32 << model.exp_bits) - 2;

    // Binade 0 (subnormals, and pseudo-denormals for X87).
    if F::BITS == 80 {
      let frac_mask = (1u128 << 63) - 1;
      patterns.extend([
        1,
        2,
        frac_mask,
        1u128 << 63,
        (1u128 << 63) + 1,
        u128::from(u64::MAX),
      ]);
    } else {
      let frac_mask = (1u128 << model.sig_bits) - 1;
      patterns.extend([1, 2, frac_mask]);
    }

    // Normal binades: first two and last encoding.
    for biased in (1..=max_biased).step_by(binade_stride) {
      if F::BITS == 80 {
        let base = (u128::from(biased) << 64) | (1u128 << 63);
        let frac_mask = (1u128 << 63) - 1;
        patterns.extend([base, base + 1, base | frac_mask]);
      } else {
        let base = u128::from(biased) << model.sig_bits;
        let frac_mask = (1u128 << model.sig_bits) - 1;
        patterns.extend([base, base + 1, base | frac_mask]);
      }
    }

    // First 64 positive encodings, `MAX`, and golden rows.
    for mag in 1u128..=64 {
      patterns.push(mag);
    }
    patterns.push(model.max_bits());
    for &(bits, _) in golden {
      patterns.push(bits & mag_mask);
    }

    // Random positive finite encodings.
    let mut words = Words::new(u64::from(F::BITS) ^ 0x517c_c1b7);
    let mut added = 0usize;
    while added < random_count {
      let raw = ((u128::from(words.next()) << 64) | u128::from(words.next())) & mag_mask;
      let fixed = if F::BITS == 80 && (raw >> 64) != 0 {
        raw | (1u128 << 63)
      } else {
        raw
      };
      let (class, neg) = model.decode(fixed);
      if !neg
        && matches!(
          class,
          Class::Subnormal | Class::Normal | Class::PseudoDenormal
        )
      {
        patterns.push(fixed);
        added += 1;
      }
    }
  }

  for mag in patterns {
    let Shortest { digits, exponent } = text::shortest::<F>(mag);
    let comp = text::compute::<F>(mag);
    assert_eq!((digits, exponent), (comp.digits, comp.exponent));
    assert!(
      is_shortest_with(model, mag, digits, exponent, pow10),
      "{model:?} mag={mag:#x}: ({digits}, {exponent}) is not the shortest decimal"
    );
    let written = negated(mag);
    assert!(
      written.len() <= longest,
      "{model:?} mag={mag:#x} writes {written}, more than {longest} characters"
    );
  }
}

#[test]
fn shortest_f80_and_f128() {
  let max_pow10 = if tier().is_miri() { 48 } else { 5_000 };
  let pow10 = Pow10Cache::new(max_pow10);

  let f80_miri = [
    0x3fff_8000_0000_0000_0000,
    0x3ffb_cccc_cccc_cccc_cccd,
    0x4002_a000_0000_0000_0000,
    0x3ff8_8000_0000_0000_0000,
  ];
  let f128_miri = [
    0x3fff_0000_0000_0000_0000_0000_0000_0000,
    0x3ffb_9999_9999_9999_9999_9999_9999_999a,
    0x4002_4000_0000_0000_0000_0000_0000_0000,
    0x3ff8_0000_0000_0000_0000_0000_0000_0000,
  ];

  // The longest texts are those that the docs of `Float` promise.
  check_wide_format_shortest::<(U15, U64, X87)>(F80, &F80_GOLDEN, &f80_miri, &pow10, 29, |mag| {
    format!("{:e}", -f80::from_bits(mag))
  });
  check_wide_format_shortest::<(U15, U112, Ieee)>(
    F128,
    &F128_GOLDEN,
    &f128_miri,
    &pow10,
    44,
    |mag| format!("{:e}", -aliases::f128::from_bits(mag)),
  );
}

/// Fixed-capacity stack writer to read `core`'s `{:e}` output without heap allocation.
struct StackBuf {
  bytes: [u8; 64],
  len: usize,
}

impl StackBuf {
  const fn new() -> Self {
    Self {
      bytes: [0; 64],
      len: 0,
    }
  }

  fn clear(&mut self) {
    self.len = 0;
  }

  fn as_str(&self) -> &str {
    core::str::from_utf8(&self.bytes[..self.len]).expect("ASCII scientific output")
  }
}

impl core::fmt::Write for StackBuf {
  fn write_str(&mut self, s: &str) -> core::fmt::Result {
    let next = self.len + s.len();
    self.bytes[self.len..next].copy_from_slice(s.as_bytes());
    self.len = next;
    Ok(())
  }
}

fn parse_core_exp(text: &str) -> (u128, i32) {
  let (mantissa, exp_str) = text.split_once('e').expect("scientific notation has 'e'");
  let first: i32 = exp_str.parse().expect("valid exponent");
  match mantissa.split_once('.') {
    None => (mantissa.parse().expect("valid single digit"), first),
    Some((lead, frac)) => {
      assert_eq!(lead.len(), 1);
      let mut digits: u128 = lead.parse().expect("valid lead");
      for b in frac.bytes() {
        digits = digits * 10 + u128::from(b - b'0');
      }
      (digits, first - frac.len() as i32)
    }
  }
}

#[inline(never)]
fn check_f32_bits(bits: u32, buf: &mut StackBuf) {
  let value = f32::from_bits(bits);
  buf.clear();
  write!(buf, "{value:e}").unwrap();
  let expected = parse_core_exp(buf.as_str());

  let (ds, es) = word::small::shortest::<Binary32>(bits);
  let small = text::strip_zeros(u128::from(ds), es);
  let (dw, ew) = word::wide::shortest::<Binary32>(u128::from(bits));
  let wide = text::strip_zeros(dw, ew);

  assert_eq!(
    (small.digits, small.exponent),
    expected,
    "f32 small bits={bits:#010x} ({value:e})"
  );
  assert_eq!(
    (wide.digits, wide.exponent),
    expected,
    "f32 wide bits={bits:#010x} ({value:e})"
  );
}

#[inline(never)]
fn check_f64_bits(bits: u64, buf: &mut StackBuf) {
  let value = f64::from_bits(bits);
  buf.clear();
  write!(buf, "{value:e}").unwrap();
  let expected = parse_core_exp(buf.as_str());

  let (dw, ew) = word::wide::shortest::<Binary64>(u128::from(bits));
  let wide = text::strip_zeros(dw, ew);

  assert_eq!(
    (wide.digits, wide.exponent),
    expected,
    "f64 wide bits={bits:#018x} ({value:e})"
  );
}

#[test]
fn kernel_matches_core_f32_and_f64() {
  let mut buf = StackBuf::new();

  if tier().is_miri() {
    let f32_miri: [u32; 16] = [
      1,
      2,
      10,
      0x007f_ffff,
      0x0080_0000,
      0x0080_0001,
      0x3d00_0000,
      0x3dcc_cccd,
      0x3f80_0000,
      0x3fc0_0000,
      0x4000_0000,
      0x42c8_0000,
      0x5a0e_1bc9,
      0x7f7f_fffe,
      0x7f7f_ffff,
      0x2000_0000,
    ];
    for bits in f32_miri {
      check_f32_bits(bits, &mut buf);
    }
    let f64_miri: [u64; 16] = [
      1,
      2,
      10,
      0x000f_ffff_ffff_ffff,
      0x0010_0000_0000_0000,
      0x0010_0000_0000_0001,
      0x3f80_0000_0000_0000,
      0x3fb9_9999_9999_999a,
      0x3ff0_0000_0000_0000,
      0x3ff8_0000_0000_0000,
      0x4000_0000_0000_0000,
      0x4059_0000_0000_0000,
      0x4341_c379_37e0_8000,
      0x7fef_ffff_ffff_fffe,
      0x7fef_ffff_ffff_ffff,
      0x2000_0000_0000_0000,
    ];
    for bits in f64_miri {
      check_f64_bits(bits, &mut buf);
    }
    return;
  }

  // First 4,096 positive numbers and first two and last of each binade for `f32`.
  for bits in 1u32..=4_096 {
    check_f32_bits(bits, &mut buf);
  }
  check_f32_bits(0x007f_ffff, &mut buf);
  for biased in 1u32..=254 {
    let base = biased << 23;
    check_f32_bits(base, &mut buf);
    check_f32_bits(base + 1, &mut buf);
    check_f32_bits(base | 0x007f_ffff, &mut buf);
  }

  // First 4,096 positive numbers and first two and last of each binade for `f64`.
  for bits in 1u64..=4_096 {
    check_f64_bits(bits, &mut buf);
  }
  check_f64_bits(0x000f_ffff_ffff_ffff, &mut buf);
  for biased in 1u64..=2_046 {
    let base = biased << 52;
    check_f64_bits(base, &mut buf);
    check_f64_bits(base + 1, &mut buf);
    check_f64_bits(base | 0x000f_ffff_ffff_ffff, &mut buf);
  }

  match tier() {
    Tier::Full => {
      let mut bits = 1u32;
      while bits < 0x7f80_0000 {
        check_f32_bits(bits, &mut buf);
        bits += 257;
      }
      let mut words = Words::new(64 ^ 0x9e37_79b9);
      let mut checked = 0usize;
      while checked < (1usize << 20) {
        let raw = words.next() & 0x7fff_ffff_ffff_ffff;
        if raw != 0 && raw < 0x7ff0_0000_0000_0000 {
          check_f64_bits(raw, &mut buf);
          checked += 1;
        }
      }
    }
    Tier::Debug => {
      let mut words32 = Words::new(32 ^ 0x9e37_79b9);
      let mut checked32 = 0usize;
      while checked32 < 4_096 {
        let raw = (words32.next() as u32) & 0x7fff_ffff;
        if raw != 0 && raw < 0x7f80_0000 {
          check_f32_bits(raw, &mut buf);
          checked32 += 1;
        }
      }
      let mut words64 = Words::new(64 ^ 0x9e37_79b9);
      let mut checked64 = 0usize;
      while checked64 < 4_096 {
        let raw = words64.next() & 0x7fff_ffff_ffff_ffff;
        if raw != 0 && raw < 0x7ff0_0000_0000_0000 {
          check_f64_bits(raw, &mut buf);
          checked64 += 1;
        }
      }
    }
    Tier::Miri => unreachable!(),
  }
}
