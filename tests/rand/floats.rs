//! The distributions and the ranges of floats: each point of the grids; every range of the formats
//! of 4 and 6 bits against `f64` and a search; ranges of the wide formats against exact integers;
//! and literals. A sample is compared by its bits, so that a `-0` is not taken for a zero.

use core::convert::Infallible;

use ::rand::{
  RngExt, TryRng,
  distr::{
    Distribution, Open01, OpenClosed01, StandardUniform, Uniform,
    uniform::{Error, SampleUniform, UniformSampler},
  },
};
use karat::{
  FiniteOnly, Float, Ieee, NanOnly, X87,
  aliases::{f16, f128},
  bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  rand::UniformFloat,
  traits::BinaryFloat,
  typenum::{U1, U2, U3, U4, U5, U7, U8, U10, U15, U64, U112},
};
use num_bigint::BigInt;

use super::SplitMix64;

/// A generator that plays the words of a script and counts the calls. `next_u32` gives the high
/// half of a word.
struct Script<'a> {
  words: &'a [u64],
  u32_draws: usize,
  u64_draws: usize,
}

impl<'a> Script<'a> {
  fn new(words: &'a [u64]) -> Self {
    Self {
      words,
      u32_draws: 0,
      u64_draws: 0,
    }
  }

  fn word(&mut self) -> u64 {
    let (&word, rest) = self
      .words
      .split_first()
      .expect("a sample takes no further word");
    self.words = rest;
    word
  }
}

impl TryRng for Script<'_> {
  type Error = Infallible;

  fn try_next_u32(&mut self) -> Result<u32, Infallible> {
    self.u32_draws += 1;
    Ok((self.word() >> 32) as u32)
  }

  fn try_next_u64(&mut self) -> Result<u64, Infallible> {
    self.u64_draws += 1;
    Ok(self.word())
  }

  fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), Infallible> {
    unreachable!("a float takes whole words")
  }
}

/// The sample that `distribution` makes of `words`. It takes all of them, by `u32_draws` calls of
/// `next_u32` and `next_u64` for the others.
fn drawn<T>(distribution: &impl Distribution<T>, words: &[u64], u32_draws: usize) -> T {
  let mut rng = Script::new(words);
  let sample = distribution.sample(&mut rng);
  assert_eq!(
    (rng.u32_draws, rng.u64_draws),
    (u32_draws, words.len() - u32_draws)
  );
  sample
}

/// A word whose top `bits` bits are `k`. The others are all ones or all zeros.
fn word(k: u64, bits: u32, ones: bool) -> u64 {
  let below = if ones { (1u128 << (64 - bits)) - 1 } else { 0 };
  ((u128::from(k) << (64 - bits)) | below) as u64
}

/// Every point of the grid of `2^-$bits`, in the three distributions.
macro_rules! grids {
  ($($test:ident: $format:ident $bits:literal;)+) => {$(
    #[test]
    fn $test() {
      let unit = 1.0 / f64::from(1u32 << $bits);
      let check = |x: $format, multiple: u64| {
        assert_eq!(x.to_f64().to_bits(), (multiple as f64 * unit).to_bits(), "{multiple}");
      };
      for ones in [false, true] {
        for k in 0..1u64 << $bits {
          check(drawn(&StandardUniform, &[word(k, $bits, ones)], 1), k);
          check(drawn(&OpenClosed01, &[word(k, $bits, ones)], 1), k + 1);
        }
        for k in 0..1u64 << ($bits - 1) {
          check(drawn(&Open01, &[word(k, $bits - 1, ones)], 1), 2 * k + 1);
        }
      }
    }
  )+};
}

grids! {
  f16_grid: f16 11;
  bf16_grid: bf16 8;
  f8e4m3_grid: f8e4m3 4;
  f8e5m2_grid: f8e5m2 3;
  f6e2m3_grid: f6e2m3 3;
  f6e3m2_grid: f6e3m2 3;
  f4e2m1_grid: f4e2m1 1;
}

/// `f80` takes one word and `f128` two, the low one first.
#[test]
fn grids_of_the_wide_formats() {
  macro_rules! rows {
    ($($format:ident $words:expr => $standard:literal, $upper:literal, $open:literal;)+) => {$(
      let words: &[u64] = &$words;
      let standard: $format = drawn(&StandardUniform, words, 0);
      let upper: $format = drawn(&OpenClosed01, words, 0);
      let open: $format = drawn(&Open01, words, 0);
      assert_eq!(standard.to_bits(), $standard, "{words:x?}");
      assert_eq!(upper.to_bits(), $upper, "{words:x?}");
      assert_eq!(open.to_bits(), $open, "{words:x?}");
    )+};
  }
  rows! {
    f80 [0] => 0, 0x3fbf_8000_0000_0000_0000, 0x3fbf_8000_0000_0000_0000;
    f80 [1] => 0x3fbf_8000_0000_0000_0000, 0x3fc0_8000_0000_0000_0000, 0x3fbf_8000_0000_0000_0000;
    f80 [1 << 63] =>
      0x3ffe_8000_0000_0000_0000, 0x3ffe_8000_0000_0000_0001, 0x3ffe_8000_0000_0000_0001;
    f80 [u64::MAX] =>
      0x3ffe_ffff_ffff_ffff_ffff, 0x3fff_8000_0000_0000_0000, 0x3ffe_ffff_ffff_ffff_ffff;
    f128 [0x7fff, 0] => 0, 0x3f8e_0000_0000_0000_0000_0000_0000_0000,
      0x3f8e_0000_0000_0000_0000_0000_0000_0000;
    f128 [0x1_0000, 0] => 0x3f8f_0000_0000_0000_0000_0000_0000_0000,
      0x3f8f_8000_0000_0000_0000_0000_0000_0000, 0x3f8f_8000_0000_0000_0000_0000_0000_0000;
    f128 [0, 1] => 0x3fbf_0000_0000_0000_0000_0000_0000_0000,
      0x3fbf_0000_0000_0000_8000_0000_0000_0000, 0x3fbf_0000_0000_0000_8000_0000_0000_0000;
    f128 [u64::MAX, u64::MAX] => 0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      0x3fff_0000_0000_0000_0000_0000_0000_0000, 0x3ffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff;
  }
}

/// A sample of a small format is that of `rand` for an `f32` of the same state, cut to the grid.
#[test]
fn samples_are_those_of_an_f32_cut_down() {
  macro_rules! check {
    ($($format:ident $bits:literal)+) => {$(
      let (mut ours, mut theirs) = (SplitMix64::new(11), SplitMix64::new(11));
      let scale = f32::from(1u16 << $bits);
      for _ in 0..256 {
        let x: $format = ours.random();
        let y: f32 = theirs.random();
        assert_eq!(x.to_f32(), (y * scale).floor() / scale, "{}", stringify!($format));
      }
    )+};
  }
  check!(f16 11 bf16 8 f8e4m3 4 f8e5m2 3 f6e2m3 3 f6e3m2 3 f4e2m1 1);
}

/// The number of values of a random share of a range in a format of at most 16 bits.
const SHARES: u64 = 1 << 53;

/// The sample of `range` with the share `share / 2^53`.
fn sample_at<T: SampleUniform>(range: &Uniform<T>, share: u64) -> T {
  drawn(range, &[(share << 11) | 0x7ff], 0)
}

/// What the number `number` gives in a range that ends at `values[last]`: the greatest value at
/// most `number` and below the end; or, in a closed range, the nearest value, the even one of two.
fn rounded(values: &[(f64, u32)], number: f64, last: usize, closed: bool) -> u32 {
  let above = values.partition_point(|&(value, _)| value <= number);
  let (low, bits) = values[above - 1];
  if !closed {
    return values[(above - 1).min(last - 1)].1;
  }
  if above > last {
    return values[last].1;
  }
  let (high, next) = values[above];
  let (down, up) = (number - low, high - number);
  if down > up || (down == up && bits % 2 == 1) {
    next
  } else {
    bits
  }
}

/// Every range between two values of a small format, with the shares at both ends and beside each
/// boundary between two samples. `f64` computes the number, and a search rounds it.
fn check_every_range<T>(encodings: impl Iterator<Item = T>, bits: fn(&T) -> u32)
where
  T: BinaryFloat + SampleUniform,
{
  let mut floats: Vec<T> = encodings
    .filter(|x| x.is_finite() && (!x.is_zero() || x.is_sign_positive()))
    .collect();
  floats.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
  let values: Vec<(f64, u32)> = floats.iter().map(|x| (x.to_f64(), bits(x))).collect();

  for first in 0..values.len() {
    for last in 0..values.len() {
      for closed in [false, true] {
        let range: Result<Uniform<T>, Error> = if closed {
          Uniform::new_inclusive(floats[first], floats[last])
        } else {
          Uniform::new(floats[first], floats[last])
        };
        if first > last || (first == last && !closed) {
          assert_eq!(range.err(), Some(Error::EmptyRange));
          continue;
        }
        let range = range.unwrap();
        let (low, high) = (values[first].0, values[last].0);
        let mut shares = vec![0, SHARES - 1];
        for pair in values[first..=last].windows(2) {
          let boundary = if closed {
            (pair[0].0 + pair[1].0) / 2.0
          } else {
            pair[1].0
          };
          let share = ((boundary - low) / (high - low) * SHARES as f64) as u64;
          shares.extend([share.saturating_sub(1), share, share + 1]);
        }
        for share in shares.into_iter().filter(|&share| share < SHARES) {
          let number = low + share as f64 / SHARES as f64 * (high - low);
          let sample = bits(&sample_at(&range, share));
          assert_eq!(
            sample,
            rounded(&values, number, last, closed),
            "{low} to {high}, closed: {closed}, share {share}"
          );
        }
      }
    }
  }
}

#[test]
fn every_range_of_f4e2m1() {
  check_every_range((0..1 << 4).map(f4e2m1::from_bits), |x| {
    u32::from(x.to_bits())
  });
}

#[test]
fn every_range_of_f6e2m3() {
  check_every_range((0..1 << 6).map(f6e2m3::from_bits), |x| {
    u32::from(x.to_bits())
  });
}

#[test]
fn every_range_of_f6e3m2() {
  check_every_range((0..1 << 6).map(f6e3m2::from_bits), |x| {
    u32::from(x.to_bits())
  });
}

/// The values of `f4e2m1` from 0 to 6 with 4096 evenly spaced shares: a value comes as often as the
/// gap above it is wide, and in the closed range as the halves of the gaps on both sides.
#[test]
fn a_value_comes_as_often_as_its_gap_is_wide() {
  let count = |range: Uniform<f4e2m1>| {
    let mut counts = [0; 8];
    for share in 0..4096 {
      counts[usize::from(sample_at(&range, share * (SHARES / 4096)).to_bits())] += 1;
    }
    counts
  };
  // 0, 0.5, 1, 1.5, 2, 3, 4 and 6.
  let open = Uniform::new(f4e2m1::ZERO, f4e2m1::MAX).unwrap();
  assert_eq!(count(open), [342, 341, 341, 342, 682, 683, 1365, 0]);
  let closed = Uniform::new_inclusive(f4e2m1::ZERO, f4e2m1::MAX).unwrap();
  assert_eq!(count(closed), [171, 341, 342, 341, 512, 683, 1024, 682]);
}

/// The number at `place` among those of a format with 15 bits of exponent and `p` of precision, in
/// units of `2^-16607`, the smallest `f128` times `2^-113`. Zero has the place 0, the smallest
/// positive number the place 1, and a negative number that of its magnitude with a minus.
fn value(place: i128, p: u32) -> BigInt {
  let magnitude = place.unsigned_abs();
  let exponent = (magnitude >> (p - 1)) as u32;
  let fraction = magnitude & ((1 << (p - 1)) - 1);
  let significand = if exponent == 0 {
    fraction
  } else {
    fraction | (1 << (p - 1))
  };
  let value = BigInt::from(significand) << (exponent.max(1) + 225 - p);
  if place < 0 { -value } else { value }
}

/// `width`, which is not negative, rounded to 113 bits, ties to even.
fn to_113_bits(width: &BigInt) -> BigInt {
  let excess = width.bits().saturating_sub(113);
  if excess == 0 {
    return width.clone();
  }
  let quotient = width >> excess;
  let rest = width - (&quotient << excess);
  let half = BigInt::from(1) << (excess - 1);
  let up = rest > half || (rest == half && quotient.bit(0));
  (quotient + u8::from(up)) << excess
}

/// Ranges of a wide format between random places, near and far, with the first share, the last one
/// and two random ones. The number is an exact integer, and it lies where the sample says: between
/// the sample and the next value, or, in a closed range, nearest to the sample.
fn check_wide_ranges<T: SampleUniform>(p: u32, encoding: fn(i128) -> T, place: fn(&T) -> i128) {
  let mut rng = SplitMix64::new(u64::from(p));
  // The places of the largest number and of 1.
  let (most, one) = ((0x7fff_i128 << (p - 1)) - 1, 0x3fff_i128 << (p - 1));
  for round in 0..512 {
    let mut random = |bound: i128| rng.random::<i128>() % bound;
    let (a, b) = match round % 4 {
      0 => (random(most), random(most)),
      1 => {
        let a = random(most - (1 << 20));
        (a, a + random(1 << 20))
      }
      2 => (
        one + random(1 << (p + 5)),
        random(2) * one + random(1 << (p + 5)),
      ),
      _ => {
        let ends = [most, 0, random(most)];
        ([-most, -1, 0, 1, most][round / 4 % 5], ends[round / 4 % 3])
      }
    };
    let (low, high) = (a.min(b), a.max(b));
    let (first, last) = (value(low, p), value(high, p));
    let width = to_113_bits(&(&last - &first));
    for closed in [false, true] {
      let range: Result<Uniform<T>, Error> = if closed {
        Uniform::new_inclusive(encoding(low), encoding(high))
      } else {
        Uniform::new(encoding(low), encoding(high))
      };
      if low == high && !closed {
        assert_eq!(range.err(), Some(Error::EmptyRange));
        continue;
      }
      // An `f128` holds nothing from `2^16384` on.
      if width.bits() > 16_384 + 16_607 {
        assert_eq!(range.err(), Some(Error::NonFinite), "{low} to {high}");
        continue;
      }
      let range = range.unwrap();
      for words in [[0; 2], [u64::MAX; 2], rng.random(), rng.random()] {
        let share = ((u128::from(words[1]) << 64) | u128::from(words[0])) >> 15;
        let number = &first + (&width >> 113u32) * share;
        let sample = place(&drawn(&range, &words, 0));
        let [below, at, above] = [sample - 1, sample, sample + 1].map(|place| value(place, p));
        let message = format!("{low} to {high}, closed: {closed}, words {words:x?}");
        if closed {
          let (twice, from, to) = (&number * 2, &below + &at, &at + &above);
          assert!(from <= twice && twice <= to, "{message}");
          assert!(sample % 2 == 0 || (from < twice && twice < to), "{message}");
          assert!(low <= sample && sample <= high, "{message}");
        } else {
          assert!(at <= number && number < above, "{message}");
          assert!(low <= sample && sample < high, "{message}");
        }
      }
    }
  }
}

#[test]
fn wide_ranges_of_f128() {
  fn encoding(place: i128) -> f128 {
    f128::from_bits(place.unsigned_abs() | (u128::from(place < 0) << 127))
  }
  fn place(x: &f128) -> i128 {
    assert_ne!(x.to_bits(), 1 << 127, "a sample of -0");
    let magnitude = (x.to_bits() & (u128::MAX >> 1)) as i128;
    if x.to_bits() >> 127 == 0 {
      magnitude
    } else {
      -magnitude
    }
  }
  check_wide_ranges(113, encoding, place);
}

/// `f80` stores the leading bit of its significand, which a place leaves out.
#[test]
fn wide_ranges_of_f80() {
  const FRACTION: u128 = (1 << 63) - 1;
  fn encoding(place: i128) -> f80 {
    let magnitude = place.unsigned_abs();
    let exponent = magnitude >> 63;
    let leading = u128::from(exponent != 0);
    let sign = u128::from(place < 0);
    f80::from_bits((sign << 79) | (exponent << 64) | (leading << 63) | (magnitude & FRACTION))
  }
  fn place(x: &f80) -> i128 {
    assert_ne!(x.to_bits(), 1 << 79, "a sample of -0");
    let exponent = (x.to_bits() >> 64) & 0x7fff;
    let magnitude = ((exponent << 63) | (x.to_bits() & FRACTION)) as i128;
    if x.to_bits() >> 79 == 0 {
      magnitude
    } else {
      -magnitude
    }
  }
  check_wide_ranges(64, encoding, place);
}

/// Samples where one wrong step gives a neighbour: the number is beside a boundary, or the
/// arithmetic of the range is inexact.
#[test]
fn samples_beside_a_boundary() {
  macro_rules! rows {
    ($($float:ident $low:literal $high:literal $words:expr => $open:literal, $shut:literal;)+) => {$(
      let (low, high) = ($float::from_bits($low), $float::from_bits($high));
      let words: &[u64] = &$words;
      let open: $float = drawn(&Uniform::new(low, high).unwrap(), words, 0);
      let closed: $float = drawn(&Uniform::new_inclusive(low, high).unwrap(), words, 0);
      let samples = (open.to_bits(), closed.to_bits());
      assert_eq!(samples, ($open, $shut), "{} from {:#x}", stringify!($float), low.to_bits());
    )+};
  }
  const LAST: u64 = u64::MAX;
  rows! {
    // 1 to 2: the sum in `f64` is 2.
    f16 0x3c00 0x4000 [LAST] => 0x3fff, 0x4000;
    // The whole range at both ends, a range whose width no `f64` holds, and the smallest numbers.
    bf16 0xff7f 0x7f7f [LAST] => 0x7f7e, 0x7f7f;
    bf16 0xff7f 0x7f7f [0] => 0xff7f, 0xff7f;
    bf16 0x8001 0x7f7f [LAST] => 0x7f7e, 0x7f7f;
    bf16 0x8001 0x0001 [LAST] => 0x0000, 0x0001;
    f8e4m3 0xfe 0x7e [LAST] => 0x7d, 0x7e;
    // Up to zero, given as a `-0`: the value below it, and a `+0`.
    f16 0xbc00 0x8000 [LAST] => 0x8001, 0x0000;
    f4e2m1 0xa 0x0 [LAST] => 0x9, 0x0;
    // A product and a sum that are fused give the value below.
    f16 0x38dd 0x3be9 [0x1c_6e46_e46e_46e3 << 11] => 0x3b92, 0x3b92;
    f16 0x3d1e 0x42a2 [0x1f_0c84_8a6e_735b << 11] => 0x4283, 0x4283;
    // A number that goes through an `f32` gives the value above.
    f16 0x47e4 0x4da1 [0x9_20d2_0d20_d20c << 11] => 0x4a07, 0x4a08;
    // The middle between two of the smallest numbers: the even one.
    f80 0x0 0x1 [0, 1 << 63] => 0x0, 0x0;
    f80 0x1 0x2 [0, 1 << 63] => 0x1, 0x2;
    f128 0x0 0x1 [0, 1 << 63] => 0x0, 0x0;
    f128 0x1 0x2 [0, 1 << 63] => 0x1, 0x2;
    // The number is just above 1/4, between two multiples of `2^-64`.
    f80 0x0 0x3fff_8000_0000_0000_0000 [1 << 63, 1 << 62] =>
      0x3ffd_8000_0000_0000_0001, 0x3ffd_8000_0000_0000_0001;
    // Just below a value, which a first rounding to nearest reaches.
    f80 0x0 0x3fff_fedc_ba98_7654_3211 [0xf780_87f7_8087_8000, 0xb1db_63e1_a867_8087] =>
      0x3fff_b111_0747_0e0e_4b9f, 0x3fff_b111_0747_0e0e_4ba0;
    // Just below and just above the middle of two values, which a first rounding reaches too.
    f80 0x0 0x3fff_fedc_ba98_7654_3211 [0xef01_0fef_010f_0000, 0xe3b6_c7c3_50cf_010f] =>
      0x3fff_e2b3_b141_e0f2_7e37, 0x3fff_e2b3_b141_e0f2_7e37;
    f80 0x0 0x3fff_fedc_ba98_7654_3211 [0x43fb_c043_fbc4_0000, 0xf124_e0f2_bcc3_fbc0] =>
      0x3fff_f012_82a6_90b0_e86e, 0x3fff_f012_82a6_90b0_e86f;
  }
}

/// Eight samples from one seed in `-1..x` and in `-1..=x`, for the `x` nearest to 2.7. As literals
/// they hold on every target.
#[test]
fn one_seed_gives_these_samples() {
  macro_rules! rows {
    ($($format:ident [$($open:literal),+], [$($closed:literal),+];)+) => {$(
      let (low, high) = ($format::NEG_ONE, $format::from_f64(2.7));
      let mut rng = SplitMix64::new(2026);
      for expected in [$($open),+] {
        let sample: $format = rng.random_range(low..high);
        assert_eq!(sample.to_bits(), expected, "{}", stringify!($format));
      }
      let mut rng = SplitMix64::new(2026);
      for expected in [$($closed),+] {
        let sample: $format = rng.random_range(low..=high);
        assert_eq!(sample.to_bits(), expected, "{}", stringify!($format));
      }
    )+};
  }
  rows! {
    f16 [0x4058, 0x39f5, 0x3ddf, 0x36c6, 0x3fb6, 0x3ebf, 0x410d, 0x3fe7],
      [0x4059, 0x39f5, 0x3de0, 0x36c6, 0x3fb7, 0x3ec0, 0x410d, 0x3fe8];
    bf16 [0x400b, 0x3f3f, 0x3fbc, 0x3ed9, 0x3ff7, 0x3fd8, 0x4021, 0x3ffd],
      [0x400b, 0x3f3f, 0x3fbc, 0x3eda, 0x3ff7, 0x3fd8, 0x4022, 0x3ffd];
    f80 [
        0x3ffe_beb9_b79e_ba78_537e, 0x3ffd_d8ea_aa36_9341_2e76, 0x3fff_d806_68d1_e7d3_44c6,
        0x3fff_fd08_85db_9251_412e, 0xbffc_9855_67c4_ca92_3bfd, 0x4000_958f_f9f4_8dcf_b15f,
        0x3ffa_9df3_5d08_7553_3c1d, 0xbffd_d66e_a3d0_43b0_e50d
      ], [
        0x3ffe_beb9_b79e_ba78_537e, 0x3ffd_d8ea_aa36_9341_2e77, 0x3fff_d806_68d1_e7d3_44c7,
        0x3fff_fd08_85db_9251_412e, 0xbffc_9855_67c4_ca92_3bfc, 0x4000_958f_f9f4_8dcf_b15f,
        0x3ffa_9df3_5d08_7553_3c1e, 0xbffd_d66e_a3d0_43b0_e50d
      ];
    f128 [
        0x3ffe_7d73_6f3d_74f0_a6fc_9af7_ddee_55d4, 0x3ffd_b1d5_546d_2682_5ced_fdf1_ed89_4e7b,
        0x3fff_b00c_d1a3_cfa6_898d_82a1_545a_8701, 0x3fff_fa11_0bb7_24a2_825c_c3bc_5cb3_e8e5,
        0xbffc_30aa_cf89_9524_77f8_b314_0cf5_ab00, 0x4000_2b1f_f3e9_1b9f_62be_3db1_8ab6_ca20,
        0x3ffa_3be6_ba10_eaa6_783b_459d_9e89_2568, 0xbffd_acdd_47a0_8761_ca19_a1bf_b130_61f2
      ], [
        0x3ffe_7d73_6f3d_74f0_a6fc_9af7_ddee_55d4, 0x3ffd_b1d5_546d_2682_5ced_fdf1_ed89_4e7c,
        0x3fff_b00c_d1a3_cfa6_898d_82a1_545a_8701, 0x3fff_fa11_0bb7_24a2_825c_c3bc_5cb3_e8e6,
        0xbffc_30aa_cf89_9524_77f8_b314_0cf5_aaff, 0x4000_2b1f_f3e9_1b9f_62be_3db1_8ab6_ca21,
        0x3ffa_3be6_ba10_eaa6_783b_459d_9e89_2569, 0xbffd_acdd_47a0_8761_ca19_a1bf_b130_61f1
      ];
    f8e4m3 [0x40, 0x34, 0x3c, 0x2e, 0x3f, 0x3d, 0x42, 0x40],
      [0x41, 0x34, 0x3c, 0x2e, 0x40, 0x3e, 0x42, 0x40];
    f8e5m2 [0x40, 0x39, 0x3d, 0x35, 0x3f, 0x3e, 0x40, 0x3f],
      [0x40, 0x39, 0x3d, 0x36, 0x3f, 0x3e, 0x41, 0x3f];
    f6e2m3 [0x10, 0x06, 0x0c, 0x03, 0x0f, 0x0d, 0x12, 0x10],
      [0x11, 0x06, 0x0c, 0x04, 0x10, 0x0e, 0x12, 0x10];
    f6e3m2 [0x10, 0x09, 0x0d, 0x05, 0x0f, 0x0e, 0x10, 0x0f],
      [0x10, 0x09, 0x0d, 0x06, 0x0f, 0x0e, 0x11, 0x0f];
    f4e2m1 [0x4, 0x1, 0x3, 0x1, 0x4, 0x3, 0x4, 0x4],
      [0x4, 0x2, 0x3, 0x1, 0x4, 0x4, 0x5, 0x4];
  }
}

#[test]
fn bounds_that_make_no_range() {
  const EMPTY: Option<Error> = Some(Error::EmptyRange);
  const NON_FINITE: Option<Error> = Some(Error::NonFinite);
  macro_rules! rows {
    ($($format:ident $low:expr, $high:expr => $open:expr, $closed:expr;)+) => {$(
      let (low, high): ($format, $format) = ($low, $high);
      assert_eq!(Uniform::<$format>::new(low, high).err(), $open);
      assert_eq!(Uniform::<$format>::new_inclusive(low, high).err(), $closed);
    )+};
  }
  rows! {
    f16 f16::ONE, f16::ONE => EMPTY, None;
    f16 f16::NEG_ZERO, f16::ZERO => EMPTY, None;
    f16 f16::ONE, f16::ZERO => EMPTY, EMPTY;
    f128 f128::ONE, f128::NEG_ONE => EMPTY, EMPTY;
    // A bound that is no number comes before an empty range.
    f16 f16::NAN, f16::ONE => NON_FINITE, NON_FINITE;
    f16 f16::ONE, f16::INFINITY => NON_FINITE, NON_FINITE;
    f16 f16::INFINITY, f16::ONE => NON_FINITE, NON_FINITE;
    f8e4m3 f8e4m3::ONE, f8e4m3::NAN => NON_FINITE, NON_FINITE;
    f80 f80::from_bits(0x3fff_0000_0000_0000_0000), f80::MAX => NON_FINITE, NON_FINITE;
    // The widths of the small formats are all in range. An `f128` does not hold every one.
    bf16 bf16::MIN, bf16::MAX => None, None;
    f80 f80::MIN, f80::ZERO => None, None;
    f80 f80::MIN, f80::MAX => NON_FINITE, NON_FINITE;
    f128 f128::ZERO, f128::MAX => None, None;
    f128 f128::MIN, f128::MAX => NON_FINITE, NON_FINITE;
  }
}

/// `random_range` gives what `Uniform` gives. A range takes one `next_u64` for a sample of at most
/// 16 bits, and two for a wider one.
#[test]
fn random_range_is_uniform() {
  macro_rules! check {
    ($($format:ident $draws:literal)+) => {$(
      let (low, high) = ($format::NEG_ONE, $format::MAX);
      let open = Uniform::new(low, high).unwrap();
      let closed = Uniform::new_inclusive(low, high).unwrap();
      let (mut a, mut b) = (SplitMix64::new(5), SplitMix64::new(5));
      for _ in 0..32 {
        let (x, y): ($format, $format) = (a.random_range(low..high), open.sample(&mut b));
        assert_eq!(x.to_bits(), y.to_bits(), "{}", stringify!($format));
        let (x, y): ($format, $format) = (a.random_range(low..=high), closed.sample(&mut b));
        assert_eq!(x.to_bits(), y.to_bits(), "{}", stringify!($format));
      }
      assert_eq!((a.u32_draws, a.u64_draws), (0, 64 * $draws), "{}", stringify!($format));
    )+};
  }
  check!(f16 1 bf16 1 f80 2 f128 2 f8e4m3 1 f8e5m2 1 f6e2m3 1 f6e3m2 1 f4e2m1 1);
}

/// One seed gives the same samples in every storage of a format.
#[test]
fn storages_give_the_same_samples() {
  macro_rules! samples {
    ($float:ty) => {{
      let (low, high) = (<$float>::NEG_ONE, <$float>::MAX);
      let mut rng = SplitMix64::new(23);
      let samples: [$float; 5] = [
        rng.sample(StandardUniform),
        rng.sample(OpenClosed01),
        rng.sample(Open01),
        rng.random_range(low..high),
        rng.random_range(low..=high),
      ];
      samples.map(|x| x.to_le_bytes())
    }};
  }
  macro_rules! check {
    ($(($e:ty, $m:ty, $c:ty): $($repr:ty),+;)+) => {$(
      let expected = samples!(Float<$e, $m, $c>);
      $(assert_eq!(samples!(Float<$e, $m, $c, $repr>), expected, "{}", stringify!($repr));)+
    )+};
  }
  check! {
    (U5, U10, Ieee): [u8; 2], u64, [u128; 1];
    (U8, U7, Ieee): [u8; 3], u32;
    (U15, U64, X87): [u8; 10], [u16; 5], [u64; 2];
    (U15, U112, Ieee): [u8; 16], [u32; 4], [u64; 3];
    (U4, U3, NanOnly): [u8; 1], u128;
    (U5, U2, Ieee): u16;
    (U2, U3, FiniteOnly): [u16; 1];
    (U3, U2, FiniteOnly): u64;
    (U2, U1, FiniteOnly): [u8; 2];
  }
}

/// The samplers are public, `Copy` and comparable, and the arithmetic of a range is a part of
/// their type.
#[test]
fn samplers_have_a_name() {
  let open: UniformFloat<f16, f64> = UniformSampler::new(f16::ZERO, f16::ONE).unwrap();
  let closed: UniformFloat<f16, f64> = UniformSampler::new_inclusive(f16::ZERO, f16::ONE).unwrap();
  let copy = open;
  assert!(open == copy && open != closed);
  let wide: UniformFloat<f80, f128> = UniformSampler::new(f80::ZERO, f80::ONE).unwrap();
  let sample = wide.sample(&mut SplitMix64::new(1));
  assert!(f80::ZERO <= sample && sample < f80::ONE);
}
