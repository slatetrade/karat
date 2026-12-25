//! The distributions of floats: each point of the grids, and literals. A sample is compared by its
//! bits, so that a `-0` is not taken for a zero.

use core::convert::Infallible;

use ::rand::{
  RngExt, TryRng,
  distr::{Distribution, Open01, OpenClosed01, StandardUniform},
};
use karat::{
  aliases::{f16, f128},
  bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
};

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
