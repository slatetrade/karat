//! Integration tests for the `rand` (`0.10`, `no_std`) feature.
#![cfg(feature = "rand")]

use core::{convert::Infallible, fmt, str::FromStr};

use ::rand::{
  Rng, RngExt, TryRng,
  distr::{
    Distribution, StandardUniform, Uniform,
    uniform::{Error, SampleUniform, UniformSampler},
  },
};
use karat::{
  B32, B160, B256, B2048, Decimal, FixedBits, FixedBytes, FixedHash, H1, H160, H256, H2048,
  HalfEven, Int, NonZeroInt, NonZeroUint, Rounded, Saturating, Uint, Wrapping, dec, i0, i1, i7,
  i192, i200, i256, i320, i1024, i4096,
  rand::{
    UniformDecimal, UniformInt, UniformRounded, UniformSaturating, UniformUint, UniformWrapping,
  },
  traits::{Layout, Storage},
  typenum::{U0, U1, U2, U7, U8, U10, U12, U18, U60, U64, U100, U128, U200, U256, U307, U308},
  u0, u1, u7, u192, u200, u256, u320, u1024, u4096,
};

#[path = "rand/dynamic.rs"]
mod dynamic;
#[path = "rand/floats.rs"]
mod floats;

/// Deterministic SplitMix64 RNG implementing pure `no_std` `rand::TryRng`, counting draw calls.
struct SplitMix64 {
  state: u64,
  u32_draws: usize,
  u64_draws: usize,
}

impl SplitMix64 {
  fn new(seed: u64) -> Self {
    Self {
      state: seed,
      u32_draws: 0,
      u64_draws: 0,
    }
  }

  fn total_draws(&self) -> usize {
    self.u32_draws + self.u64_draws
  }

  fn step(&mut self) -> u64 {
    self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = self.state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }
}

impl TryRng for SplitMix64 {
  type Error = Infallible;

  fn try_next_u32(&mut self) -> Result<u32, Infallible> {
    self.u32_draws += 1;
    Ok((self.step() >> 32) as u32)
  }

  fn try_next_u64(&mut self) -> Result<u64, Infallible> {
    self.u64_draws += 1;
    Ok(self.step())
  }

  fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
    let (chunks, rem) = dst.as_chunks_mut::<8>();
    for chunk in chunks {
      *chunk = self.next_u64().to_le_bytes();
    }
    if !rem.is_empty() {
      let bytes = self.next_u64().to_le_bytes();
      rem.copy_from_slice(&bytes[..rem.len()]);
    }
    Ok(())
  }
}

/// Scripted RNG yielding predetermined `u32` words to verify exact rejection behavior.
struct ScriptedU32Rng<'a> {
  words: &'a [u32],
  pos: usize,
}

impl<'a> ScriptedU32Rng<'a> {
  fn new(words: &'a [u32]) -> Self {
    Self { words, pos: 0 }
  }
}

impl TryRng for ScriptedU32Rng<'_> {
  type Error = Infallible;

  fn try_next_u32(&mut self) -> Result<u32, Infallible> {
    let v = self.words[self.pos];
    self.pos += 1;
    Ok(v)
  }

  fn try_next_u64(&mut self) -> Result<u64, Infallible> {
    let lo = u64::from(self.next_u32());
    let hi = u64::from(self.next_u32());
    Ok(lo | (hi << 32))
  }

  fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
    for chunk in dst.chunks_mut(4) {
      let bytes = self.next_u32().to_le_bytes();
      chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    Ok(())
  }
}

/// Pearson chi-squared test statistic for observed counts against a uniform expectation.
fn chi_squared_uniform(counts: &[usize], total: usize) -> f64 {
  let expected = (total as f64) / (counts.len() as f64);
  counts
    .iter()
    .map(|&c| {
      let diff = (c as f64) - expected;
      (diff * diff) / expected
    })
    .sum()
}

/// Verifies `StandardUniform` on `Decimal` compiles under minimal bounds (`R: Storage`,
/// `(I, F): Layout<R>`) without requiring `FixedDecimal`.
fn sample_decimal_minimal_bounds<I, F, R>(rng: &mut impl Rng) -> Decimal<I, F, R>
where
  R: Storage,
  (I, F): Layout<R>,
{
  rng.random()
}

/// Verifies `Clone`, `PartialEq`, `Eq`, and `Debug` on any sampler.
fn assert_clone_eq_debug<S: Clone + Eq + core::fmt::Debug>(s: &S) {
  let cloned = s.clone();
  assert_eq!(*s, cloned);
  assert!(!format!("{s:?}").is_empty());
}

/// Verifies `Copy` on an inline sampler.
fn assert_copy<S: Copy + Eq + core::fmt::Debug>(s: S) {
  let a = s;
  let b = s;
  assert_eq!(a, b);
}

/// The texts of the values that `T` gives from one state of a generator, over its whole range and
/// from `low` to `high`, by a sampler and by a single call, and the draws that they took.
fn sampled<T>(low: &str, high: &str) -> (Vec<String>, usize)
where
  T: SampleUniform + FromStr<Err: fmt::Debug> + fmt::Display,
  StandardUniform: Distribution<T>,
{
  let mut rng = SplitMix64::new(0x0123_4567_89ab_cdef);
  let low: T = low.parse().unwrap();
  let high: T = high.parse().unwrap();
  let range = Uniform::<T>::new_inclusive(&low, &high).unwrap();
  let mut texts = Vec::new();
  for _ in 0..16 {
    texts.push(rng.random::<T>().to_string());
    texts.push(range.sample(&mut rng).to_string());
    let single = <T::Sampler as UniformSampler>::sample_single(&low, &high, &mut rng);
    texts.push(single.unwrap().to_string());
  }
  (texts, rng.total_draws())
}

/// The texts of the values that `T`, which has no ranges, gives from one state of a generator, and
/// the draws that they took.
fn sampled_whole<T>() -> (Vec<String>, usize)
where
  T: fmt::Display,
  StandardUniform: Distribution<T>,
{
  let mut rng = SplitMix64::new(0x0123_4567_89ab_cdef);
  let texts = (0..16).map(|_| rng.random::<T>().to_string()).collect();
  (texts, rng.total_draws())
}

/// Asserts that each type gives what the first one gives, from the same state of a generator.
macro_rules! assert_same_samples {
  ($low:literal, $high:literal; $first:ty, $($type:ty),+ $(,)?) => {{
    let expected = sampled::<$first>($low, $high);
    $(assert_eq!(sampled::<$type>($low, $high), expected, "{}", stringify!($type));)+
  }};
  ($first:ty, $($type:ty),+ $(,)?) => {{
    let expected = sampled_whole::<$first>();
    $(assert_eq!(sampled_whole::<$type>(), expected, "{}", stringify!($type));)+
  }};
}

/// One state of a generator gives the same values in every storage of a type, with the same draws.
#[test]
fn every_storage_gives_the_same_values() {
  assert_same_samples!(
    "3", "100";
    Uint<U7, u8>, Uint<U7, u128>, Uint<U7, [u8; 1]>, Uint<U7, [u32; 2]>, Uint<U7, [u64; 3]>,
  );
  assert_same_samples!(
    "-50", "63";
    Int<U7, i8>, Int<U7, i16>, Int<U7, i32>, Int<U7, i64>, Int<U7, i128>, Int<U7, [u8; 1]>,
    Int<U7, [u16; 1]>, Int<U7, [u32; 1]>, Int<U7, [u64; 1]>, Int<U7, [u128; 1]>,
  );
  assert_same_samples!(
    "-600000000000000000000000000000", "5";
    Int<U100, i128>, Int<U100, [u8; 13]>, Int<U100, [u16; 7]>, Int<U100, [u32; 4]>,
    Int<U100, [u64; 2]>, Int<U100, [u128; 1]>,
  );
  assert_same_samples!(
    "-1", "1000000000000000000000000000000000000000000000000000000000000";
    i256, Int<U256, [u8; 32]>, Int<U256, [u16; 16]>, Int<U256, [u32; 8]>, Int<U256, [u128; 2]>,
  );

  assert_same_samples!(
    "-1.2", "9.9";
    Decimal<U1, U1, i8>, Decimal<U1, U1, i16>, Decimal<U1, U1, i32>, Decimal<U1, U1, i64>,
    Decimal<U1, U1, i128>, Decimal<U1, U1, i192>, Decimal<U1, U1, i1024>,
  );
  assert_same_samples!(
    "-1234567890.12345678", "9999999999.99999999";
    Decimal<U10, U8, i64>, Decimal<U10, U8, i128>, Decimal<U10, U8, i192>, Decimal<U10, U8, i256>,
    Decimal<U10, U8, i1024>,
  );
  assert_same_samples!(
    "0.00000001", "1234567890.12345678";
    Decimal<U10, U8, u64>, Decimal<U10, U8, u128>, Decimal<U10, U8, u192>, Decimal<U10, U8, u256>,
    Decimal<U10, U8, u1024>,
  );
  assert_same_samples!(
    "-0.000000000000000001", "123456789012345678901234567890";
    Decimal<U60, U18, i320>, Decimal<U60, U18, i1024>,
  );

  assert_same_samples!(
    FixedBytes<U7, u8>, FixedBytes<U7, u64>, FixedBytes<U7, [u8; 1]>, FixedBytes<U7, [u32; 1]>,
  );
  assert_same_samples!(
    FixedBytes<U100, u128>, FixedBytes<U100, [u8; 13]>, FixedBytes<U100, [u64; 2]>,
  );
  assert_same_samples!(
    B256, FixedBytes<U256, [u16; 16]>, FixedBytes<U256, [u32; 8]>, FixedBytes<U256, [u64; 4]>,
    FixedBytes<U256, [u128; 2]>,
  );

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::rc::Rc;

    assert_same_samples!(
      "-1", "1000000000000000000000000000000000000000000000000000000000000";
      i256, Int<U256, Box<[u64; 4]>>, Int<U256, Rc<[u32; 8]>>,
    );
    assert_same_samples!(
      "-1234567890.12345678", "9999999999.99999999";
      Decimal<U10, U8, i64>, Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>,
      Decimal<U10, U8, Int<U256, Rc<[u64; 4]>>>,
    );
    assert_same_samples!(B256, FixedBytes<U256, Box<[u8; 32]>>, FixedBytes<U256, Rc<[u64; 4]>>);
  }
}

/// Each pattern of the bits that a trial draws gives one coefficient, in order from the smallest,
/// or is past the span and rejected. The coefficients of two digits in an `i8` pass 127 on the way
/// as unsigned integers.
#[test]
fn each_pattern_gives_one_decimal() {
  type Tenths = Decimal<U1, U1, i8>;
  type Whole = Decimal<U2, U0, i8>;
  type Digit = Decimal<U1, U0, u8>;

  // -1.2 to 1.2: 25 values, 5 bits. The patterns past the span come first.
  let words: Vec<u32> = (25..32).chain(0..25).collect();
  let mut scripted = ScriptedU32Rng::new(&words);
  let range = Uniform::try_from(dec!(-1.2 as Tenths)..=dec!(1.2 as Tenths)).unwrap();
  for coefficient in -12..=12 {
    assert_eq!(range.sample(&mut scripted).into_repr(), coefficient);
  }
  assert_eq!(scripted.pos, 32);

  // Every value of a signed type: 199 values, 8 bits.
  let words: Vec<u32> = (199..256).chain(0..199).collect();
  let mut scripted = ScriptedU32Rng::new(&words);
  for coefficient in -99..=99 {
    let value: Whole = StandardUniform.sample(&mut scripted);
    assert_eq!(value.into_repr(), coefficient);
  }
  assert_eq!(scripted.pos, 256);

  // Every value of an unsigned type: 10 values, 4 bits.
  let words: Vec<u32> = (10..16).chain(0..10).collect();
  let mut scripted = ScriptedU32Rng::new(&words);
  for coefficient in 0..=9 {
    let value: Digit = StandardUniform.sample(&mut scripted);
    assert_eq!(value.into_repr(), coefficient);
  }
  assert_eq!(scripted.pos, 16);
}

#[test]
fn standard_uniform_integers_and_draw_counts() {
  let mut rng = SplitMix64::new(0x1234_5678_9abc_def0);

  // Zero-bit integers consume zero RNG output.
  let draws_before = rng.total_draws();
  let z_u: u0 = rng.random();
  let z_i: i0 = rng.random();
  assert_eq!(z_u, u0::ZERO);
  assert_eq!(z_i, i0::ZERO);
  assert_eq!(rng.total_draws(), draws_before);

  // `1..=32` bits consumes exactly one `next_u32()` call and respects canonical bounds.
  let u32_before = rng.u32_draws;
  let u64_before = rng.u64_draws;
  let small_u: u7 = rng.random();
  assert_eq!(rng.u32_draws, u32_before + 1);
  assert_eq!(rng.u64_draws, u64_before);
  assert!(small_u <= u7::MAX);

  // Sub-64-bit limb arrays (`[u8; 32]`, `[u16; 16]`, `[u32; 8]`, `[u64; 4]`, `[u128; 2]`) all
  // consume exactly `ceil(256 / 64) = 4` `next_u64()` calls and produce identical values from
  // identical seeds.
  let mut r_u8 = SplitMix64::new(42);
  let mut r_u16 = SplitMix64::new(42);
  let mut r_u32 = SplitMix64::new(42);
  let mut r_u64 = SplitMix64::new(42);
  let mut r_u128 = SplitMix64::new(42);

  let v_u8: Uint<U256, [u8; 32]> = r_u8.random();
  let v_u16: Uint<U256, [u16; 16]> = r_u16.random();
  let v_u32: Uint<U256, [u32; 8]> = r_u32.random();
  let v_u64: Uint<U256, [u64; 4]> = r_u64.random();
  let v_u128: Uint<U256, [u128; 2]> = r_u128.random();

  assert_eq!(r_u8.u64_draws, 4);
  assert_eq!(r_u8.u32_draws, 0);
  assert_eq!(r_u16.u64_draws, 4);
  assert_eq!(r_u32.u64_draws, 4);
  assert_eq!(r_u64.u64_draws, 4);
  assert_eq!(r_u128.u64_draws, 4);
  assert_eq!(v_u8.to_le_bytes(), v_u64.to_le_bytes());
  assert_eq!(v_u16.to_le_bytes(), v_u64.to_le_bytes());
  assert_eq!(v_u32.to_le_bytes(), v_u64.to_le_bytes());
  assert_eq!(v_u128.to_le_bytes(), v_u64.to_le_bytes());

  // Signed integers: both signs appear and unused high bits are sign-extended canonically.
  let mut seen_neg_i1 = false;
  let mut seen_zero_i1 = false;
  for _ in 0..64 {
    let v: i1 = rng.random();
    assert!(v == i1::new(-1) || v == i1::ZERO);
    if v == i1::new(-1) {
      seen_neg_i1 = true;
    } else {
      seen_zero_i1 = true;
    }
  }
  assert!(seen_neg_i1 && seen_zero_i1);

  let mut seen_neg_i7 = false;
  let mut seen_pos_i7 = false;
  for _ in 0..128 {
    let v: i7 = rng.random();
    assert!((i7::MIN..=i7::MAX).contains(&v));
    if v.is_negative() {
      seen_neg_i7 = true;
    } else if v.is_positive() {
      seen_pos_i7 = true;
    }
  }
  assert!(seen_neg_i7 && seen_pos_i7);

  // Wide widths up to 4096 bits.
  let a200: u200 = rng.random();
  let b200: u200 = rng.random();
  assert_ne!(a200, b200);
  let i200_v: i200 = rng.random();
  assert_eq!(
    i200::checked_from_le_bytes(i200_v.to_le_bytes()),
    Some(i200_v)
  );

  let u4096_v: u4096 = rng.random();
  let i4096_v: i4096 = rng.random();
  assert_eq!(
    u4096::checked_from_le_bytes(u4096_v.to_le_bytes()),
    Some(u4096_v)
  );
  assert_eq!(
    i4096::checked_from_le_bytes(i4096_v.to_le_bytes()),
    Some(i4096_v)
  );

  // Native-width `Uint`/`Int`.
  let _u64: Uint<U64, u64> = rng.random();
  let _u128: Uint<U128, u128> = rng.random();
  let _i64: Int<U64, i64> = rng.random();
  let _i128: Int<U128, i128> = rng.random();

  // `NonZeroUint` and `NonZeroInt`: never zero, and deterministic rejection verified.
  let mut scripted = ScriptedU32Rng::new(&[0, 0, 1]);
  let nz1: NonZeroUint<U1> = StandardUniform.sample(&mut scripted);
  assert_eq!(nz1.get(), u1::ONE);
  assert_eq!(scripted.pos, 3);

  let mut scripted_i = ScriptedU32Rng::new(&[0, 1]);
  let nzi1: NonZeroInt<U1> = StandardUniform.sample(&mut scripted_i);
  assert_eq!(nzi1.get(), i1::new(-1));
  assert_eq!(scripted_i.pos, 2);

  for _ in 0..64 {
    let nzu: NonZeroUint<U7> = rng.random();
    assert!(!nzu.get().is_zero());
    let nzi: NonZeroInt<U7> = rng.random();
    assert!(!nzi.get().is_zero());
    let nzu256: NonZeroUint<U256> = rng.random();
    assert!(!nzu256.get().is_zero());
    let nzi256: NonZeroInt<U256> = rng.random();
    assert!(!nzi256.get().is_zero());
  }
}

#[test]
fn standard_uniform_fixed_bits_bytes_hashes_decimals_and_wrappers() {
  let mut rng = SplitMix64::new(0xfeed_face_cafe_beef);

  // Zero-bit containers consume zero RNG output.
  let draws_before = rng.total_draws();
  let fb0: FixedBits<U0> = rng.random();
  let fby0: FixedBytes<U0> = rng.random();
  let fh0: FixedHash<U0> = rng.random();
  assert_eq!(fb0, FixedBits::ZERO);
  assert_eq!(fby0, FixedBytes::ZERO);
  assert_eq!(fh0, FixedHash::ZERO);
  assert_eq!(rng.total_draws(), draws_before);

  // Partial-width `FixedBytes` and `FixedHash` mask unused top bits to zero.
  for _ in 0..64 {
    let b1: FixedBytes<U1> = rng.random();
    assert_eq!(b1.byte(0) & !0x01, 0);

    let b12: FixedBytes<U12> = rng.random();
    assert_eq!(b12.byte(0) & !0x0f, 0);
    let mut buf12 = [0u8; 2];
    b12.copy_be_bytes_to(&mut buf12);
    assert_eq!(FixedBytes::<U12>::try_from_slice(&buf12), Ok(b12));

    let h1: H1 = rng.random();
    assert_eq!(h1.byte(0) & !0x01, 0);

    let b200: FixedBytes<U200> = rng.random();
    let mut buf200 = [0u8; 25];
    b200.copy_be_bytes_to(&mut buf200);
    assert_eq!(FixedBytes::<U200>::try_from_slice(&buf200), Ok(b200));
  }

  // Standard byte/hash widths and `FixedBits`.
  let _b32: B32 = rng.random();
  let _b160: B160 = rng.random();
  let _b256: B256 = rng.random();
  let _b2048: B2048 = rng.random();
  let _h160: H160 = rng.random();
  let _h256: H256 = rng.random();
  let _h2048: H2048 = rng.random();
  let _fb256: FixedBits<U256> = rng.random();

  // `Decimal` `StandardUniform`: signed, unsigned, `U0` integral, wide, and max 308 digits.
  type Price = Decimal<U10, U8>;
  type PureFrac = Decimal<U0, U2, i8>;
  type TokenAmt = Decimal<U60, U18, u320>;
  type MaxUnsigned = Decimal<U308, U0, u1024>;
  type MaxSigned = Decimal<U307, U0, i1024>;

  for _ in 0..32 {
    let p: Price = sample_decimal_minimal_bounds(&mut rng);
    assert!((Price::MIN..=Price::MAX).contains(&p));
    let f: PureFrac = sample_decimal_minimal_bounds(&mut rng);
    assert!((PureFrac::MIN..=PureFrac::MAX).contains(&f));
    let t: TokenAmt = sample_decimal_minimal_bounds(&mut rng);
    assert!((TokenAmt::MIN..=TokenAmt::MAX).contains(&t));
    let mu: MaxUnsigned = sample_decimal_minimal_bounds(&mut rng);
    assert!((MaxUnsigned::MIN..=MaxUnsigned::MAX).contains(&mu));
    let ms: MaxSigned = sample_decimal_minimal_bounds(&mut rng);
    assert!((MaxSigned::MIN..=MaxSigned::MAX).contains(&ms));
  }

  // `Wrapping`, `Saturating`, and `Rounded` delegate to inner `StandardUniform`.
  let mut r1 = SplitMix64::new(777);
  let mut r2 = SplitMix64::new(777);
  let mut r3 = SplitMix64::new(777);
  let plain_u: u256 = r1.random();
  let wrap_u: Wrapping<u256> = r2.random();
  let sat_u: Saturating<u256> = r3.random();
  assert_eq!(wrap_u.0, plain_u);
  assert_eq!(sat_u.0, plain_u);

  let mut r4 = SplitMix64::new(888);
  let mut r5 = SplitMix64::new(888);
  let plain_d: Price = r4.random();
  let rounded_d: Rounded<Price, HalfEven> = r5.random();
  assert_eq!(*rounded_d.as_inner(), plain_d);
}

#[test]
fn uniform_ranges_edge_cases_and_sampler_traits() {
  let mut rng = SplitMix64::new(0x0102_0304_0506_0708);

  // Empty ranges return `Error::EmptyRange` across every sampler.
  assert_eq!(Uniform::new(u7::new(5), u7::new(5)), Err(Error::EmptyRange));
  assert_eq!(Uniform::new(u7::new(6), u7::new(5)), Err(Error::EmptyRange));
  assert_eq!(
    Uniform::new_inclusive(u7::new(6), u7::new(5)),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    UniformUint::<U7, u8>::sample_single(u7::new(5), u7::new(5), &mut rng),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    UniformUint::<U7, u8>::sample_single_inclusive(u7::new(6), u7::new(5), &mut rng),
    Err(Error::EmptyRange)
  );

  assert_eq!(
    Uniform::new(i7::new(-2), i7::new(-2)),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new(i7::new(3), i7::new(-3)),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new_inclusive(i7::new(3), i7::new(-3)),
    Err(Error::EmptyRange)
  );
  assert_eq!(Uniform::new(i1::ZERO, i1::new(-1)), Err(Error::EmptyRange));
  assert_eq!(Uniform::new(u0::ZERO, u0::ZERO), Err(Error::EmptyRange));
  assert_eq!(Uniform::new(i0::ZERO, i0::ZERO), Err(Error::EmptyRange));

  type Price = Decimal<U10, U2>;
  assert_eq!(
    Uniform::new(dec!(1.00 as Price), dec!(1.00 as Price)),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new_inclusive(dec!(2.00 as Price), dec!(1.00 as Price)),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new(Wrapping(u7::new(5)), Wrapping(u7::new(5))),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new(Saturating(i7::new(1)), Saturating(i7::new(0))),
    Err(Error::EmptyRange)
  );
  assert_eq!(
    Uniform::new(
      Rounded::<Price, HalfEven>::new(dec!(2.00)),
      Rounded::<Price, HalfEven>::new(dec!(1.00)),
    ),
    Err(Error::EmptyRange)
  );

  // Single-value ranges consume ZERO RNG draws and always return `low`.
  let draws_before = rng.total_draws();
  let u0_dist = Uniform::new_inclusive(u0::ZERO, u0::ZERO).unwrap();
  assert_eq!(u0_dist.sample(&mut rng), u0::ZERO);
  let i0_dist = Uniform::new_inclusive(i0::ZERO, i0::ZERO).unwrap();
  assert_eq!(i0_dist.sample(&mut rng), i0::ZERO);
  let i1_only_neg = Uniform::new(i1::new(-1), i1::ZERO).unwrap();
  assert_eq!(i1_only_neg.sample(&mut rng), i1::new(-1));
  let i1_only_zero = Uniform::new_inclusive(i1::ZERO, i1::ZERO).unwrap();
  assert_eq!(i1_only_zero.sample(&mut rng), i1::ZERO);
  let single_u = Uniform::new(u7::new(42), u7::new(43)).unwrap();
  assert_eq!(single_u.sample(&mut rng), u7::new(42));
  let single_d = Uniform::new(dec!(-5.00 as Price), dec!(-4.99 as Price)).unwrap();
  assert_eq!(single_d.sample(&mut rng), dec!(-5.00 as Price));
  assert_eq!(rng.total_draws(), draws_before);

  // `Int<U1>` full inclusive range `-1..=0` samples both `-1` and `0`.
  let i1_full = Uniform::try_from(i1::new(-1)..=i1::ZERO).unwrap();
  let mut seen = [false; 2];
  for _ in 0..64 {
    let v = i1_full.sample(&mut rng);
    if v == i1::new(-1) {
      seen[0] = true;
    } else if v == i1::ZERO {
      seen[1] = true;
    } else {
      panic!("unexpected i1 value");
    }
  }
  assert!(seen[0] && seen[1]);

  // Full-span `MIN..=MAX` without overflow for narrow and 4096-bit `Uint` & `Int`.
  let u7_full = Uniform::try_from(u7::MIN..=u7::MAX).unwrap();
  let i7_full = Uniform::try_from(i7::MIN..=i7::MAX).unwrap();
  let u256_full = Uniform::try_from(u256::MIN..=u256::MAX).unwrap();
  let i256_full = Uniform::try_from(i256::MIN..=i256::MAX).unwrap();
  let u4096_full = Uniform::try_from(u4096::MIN..=u4096::MAX).unwrap();
  let i4096_full = Uniform::try_from(i4096::MIN..=i4096::MAX).unwrap();
  for _ in 0..16 {
    let _ = u7_full.sample(&mut rng);
    let _ = i7_full.sample(&mut rng);
    let _ = u256_full.sample(&mut rng);
    let _ = i256_full.sample(&mut rng);
    let _ = u4096_full.sample(&mut rng);
    let _ = i4096_full.sample(&mut rng);
  }

  // `RngExt::random_range` and `sample_single` / `sample_single_inclusive`.
  for _ in 0..32 {
    let v = rng.random_range(u7::new(10)..u7::new(20));
    assert!((u7::new(10)..u7::new(20)).contains(&v));
    let vi = rng.random_range(i7::new(-10)..=i7::new(10));
    assert!((i7::new(-10)..=i7::new(10)).contains(&vi));
    let vd = rng.random_range(dec!(-1.50 as Price)..=dec!(1.50 as Price));
    assert!((dec!(-1.50 as Price)..=dec!(1.50 as Price)).contains(&vd));
    let vw = rng.random_range(Wrapping(u7::new(1))..Wrapping(u7::new(9)));
    assert!((Wrapping(u7::new(1))..Wrapping(u7::new(9))).contains(&vw));
    let vs = rng.random_range(Saturating(i7::new(-5))..=Saturating(i7::new(5)));
    assert!((Saturating(i7::new(-5))..=Saturating(i7::new(5))).contains(&vs));
    let vr = rng.random_range(
      Rounded::<Price, HalfEven>::new(dec!(0.10))..Rounded::<Price, HalfEven>::new(dec!(0.20)),
    );
    assert!(
      (Rounded::<Price, HalfEven>::new(dec!(0.10))..Rounded::<Price, HalfEven>::new(dec!(0.20)))
        .contains(&vr)
    );
  }

  // Explicit `UniformSampler` methods and `Clone`/`Copy`/`Eq`/`Debug` on all 6 samplers.
  let s_u = UniformUint::<U7, u8>::new(u7::new(1), u7::new(5)).unwrap();
  assert_clone_eq_debug(&s_u);
  assert_copy(s_u);

  let s_i = UniformInt::<U7, i8>::new_inclusive(i7::new(-3), i7::new(3)).unwrap();
  assert_clone_eq_debug(&s_i);
  assert_copy(s_i);

  let (low, high): (Price, Price) = (dec!(-1.00), dec!(1.00));
  let s_d = UniformDecimal::<U10, U2>::new_inclusive(low, high).unwrap();
  assert_clone_eq_debug(&s_d);
  assert_copy(s_d);

  let s_w =
    UniformWrapping::<UniformUint<U7>>::new(Wrapping(u7::new(1)), Wrapping(u7::new(5))).unwrap();
  assert_clone_eq_debug(&s_w);
  assert_copy(s_w);

  let s_s = UniformSaturating::<UniformInt<U7>>::new_inclusive(
    Saturating(i7::new(-2)),
    Saturating(i7::new(2)),
  )
  .unwrap();
  assert_clone_eq_debug(&s_s);
  assert_copy(s_s);

  let s_r = UniformRounded::<UniformDecimal<U10, U2>, HalfEven>::new_inclusive(
    Rounded::new(low),
    Rounded::new(high),
  )
  .unwrap();
  assert_clone_eq_debug(&s_r);
  assert_copy(s_r);

  // Scripted rejection check: range `0..3` (`span = 2`, `span_bits = 2`) rejects `3` (`0b11`) and
  // accepts `2` (`0b10`).
  let mut scripted = ScriptedU32Rng::new(&[3, 3, 2]);
  let picked = UniformUint::<U7, u8>::sample_single(u7::ZERO, u7::new(3), &mut scripted).unwrap();
  assert_eq!(picked, u7::new(2));
  assert_eq!(scripted.pos, 3);
}

#[test]
fn unbiased_uniformity_chi_squared() {
  const N: usize = 30_000;
  let mut rng = SplitMix64::new(0x5a17_c0de_2026_1214);

  // 1. `u7` over `0..3` (df = 2; critical value at p = 0.001 is 13.82).
  let dist_u3 = Uniform::try_from(u7::ZERO..u7::new(3)).unwrap();
  let mut counts_u3 = [0usize; 3];
  for _ in 0..N {
    let v = dist_u3.sample(&mut rng);
    counts_u3[usize::from(v.value())] += 1;
  }
  assert!(chi_squared_uniform(&counts_u3, N) < 13.82);

  // 2. `u7` over `10..=19` (10 buckets, df = 9; critical value at p = 0.001 is 27.88).
  let dist_u10 = Uniform::try_from(u7::new(10)..=u7::new(19)).unwrap();
  let mut counts_u10 = [0usize; 10];
  for _ in 0..N {
    let v = dist_u10.sample(&mut rng);
    counts_u10[usize::from(v.value() - 10)] += 1;
  }
  assert!(chi_squared_uniform(&counts_u10, N) < 27.88);

  // 3. `i7` over `-5..=7` (13 buckets, df = 12; critical value at p = 0.001 is 32.91).
  let dist_i13 = Uniform::try_from(i7::new(-5)..=i7::new(7)).unwrap();
  let mut counts_i13 = [0usize; 13];
  for _ in 0..N {
    let v = dist_i13.sample(&mut rng);
    counts_i13[(v.value() + 5) as usize] += 1;
  }
  assert!(chi_squared_uniform(&counts_i13, N) < 32.91);

  // 4. `Decimal<U1, U0, u8>` `StandardUniform` (0..=9, 10 buckets, df = 9; crit 27.88).
  type Digit = Decimal<U1, U0, u8>;
  let mut counts_dec = [0usize; 10];
  for _ in 0..N {
    let d: Digit = rng.random();
    counts_dec[usize::from(d.into_repr())] += 1;
  }
  assert!(chi_squared_uniform(&counts_dec, N) < 27.88);

  // 5. `Decimal<U1, U1, i8>` over `-1.2..=1.2` (25 buckets, df = 24; crit 51.18).
  type Tenths = Decimal<U1, U1, i8>;
  let dist_dec = Uniform::try_from(dec!(-1.2 as Tenths)..=dec!(1.2 as Tenths)).unwrap();
  let mut counts_tenths = [0usize; 25];
  for _ in 0..N {
    let d = dist_dec.sample(&mut rng);
    counts_tenths[(d.into_repr() + 12) as usize] += 1;
  }
  assert!(chi_squared_uniform(&counts_tenths, N) < 51.18);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_rand() {
  use std::rc::Rc;

  use karat::{
    traits::{FixedDecimal, FixedInteger, FixedNonZero},
    typenum::U320,
  };

  let mut rng = SplitMix64::new(0xdead_beef_0000_0001);

  // `Box` and `Rc` for `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`,
  // `FixedHash`, `Decimal`, `Wrapping`, `Saturating`, and `Rounded`.
  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type RcNzI256 = NonZeroInt<U256, Rc<[u64; 4]>>;
  type BoxFb256 = FixedBits<U256, Box<[u64; 4]>>;
  type BoxFby256 = FixedBytes<U256, Box<[u64; 4]>>;
  type RcFh256 = FixedHash<U256, Rc<[u64; 4]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type RcDec = Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>;

  let _u: BoxU256 = rng.random();
  let _i: RcI256 = rng.random();
  let nzu: BoxNzU256 = rng.random();
  assert!(!nzu.get().is_zero());
  let nzi: RcNzI256 = rng.random();
  assert!(!nzi.get().is_zero());
  let _fb: BoxFb256 = rng.random();
  let _fby: BoxFby256 = rng.random();
  let _fh: RcFh256 = rng.random();
  let d: BoxDec = sample_decimal_minimal_bounds(&mut rng);
  assert!((BoxDec::min_value()..=BoxDec::max_value()).contains(&d));
  let rd: Rounded<RcDec, HalfEven> = rng.random();
  assert!((RcDec::min_value()..=RcDec::max_value()).contains(rd.as_inner()));

  // Uniform range sampling over heap storages (`Box`, `Rc`).
  let lo_u = BoxU256::zero();
  let hi_u: BoxU256 = "1000".parse().unwrap();
  let dist_u = Uniform::new_inclusive(&lo_u, &hi_u).unwrap();
  for _ in 0..16 {
    let v = dist_u.sample(&mut rng);
    assert!((&lo_u..=&hi_u).contains(&&v));
  }
  let v_single = rng.random_range(lo_u.clone()..=hi_u.clone());
  assert!((&lo_u..=&hi_u).contains(&&v_single));

  let lo_i: RcI256 = "-500".parse().unwrap();
  let hi_i: RcI256 = "500".parse().unwrap();
  let dist_i = Uniform::new(&lo_i, &hi_i).unwrap();
  for _ in 0..16 {
    let v = dist_i.sample(&mut rng);
    assert!((&lo_i..&hi_i).contains(&&v));
  }

  let lo_d = BoxDec::from_inline(dec!(1.0));
  let hi_d = BoxDec::from_inline(dec!(2.0));
  let dist_d = Uniform::new_inclusive(&lo_d, &hi_d).unwrap();
  for _ in 0..16 {
    let v = dist_d.sample(&mut rng);
    assert!((&lo_d..=&hi_d).contains(&&v));
  }

  let w_dist = Uniform::new_inclusive(Wrapping(lo_u.clone()), Wrapping(hi_u.clone())).unwrap();
  let w_sample = w_dist.sample(&mut rng);
  assert!((&lo_u..=&hi_u).contains(&&w_sample.0));

  let s_dist = Uniform::new(Saturating(lo_i.clone()), Saturating(hi_i.clone())).unwrap();
  let s_sample = s_dist.sample(&mut rng);
  assert!((&lo_i..&hi_i).contains(&&s_sample.0));

  let r_dist = Uniform::new_inclusive(
    Rounded::<BoxDec, HalfEven>::new(lo_d.clone()),
    Rounded::<BoxDec, HalfEven>::new(hi_d.clone()),
  )
  .unwrap();
  let r_sample = r_dist.sample(&mut rng);
  assert!((&lo_d..=&hi_d).contains(&r_sample.as_inner()));

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    type ArcU256 = Uint<U256, Arc<[u64; 4]>>;
    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
    let _a: ArcU256 = rng.random();
    let _ad: ArcDec = rng.random();
    let lo: ArcU256 = "10".parse().unwrap();
    let hi: ArcU256 = "20".parse().unwrap();
    let v = rng.random_range(lo.clone()..=hi.clone());
    assert!((&lo..=&hi).contains(&&v));
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
    type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
    let _t: TriU256 = rng.random();
    let _td: TriDec = rng.random();
    let lo: TriU256 = "10".parse().unwrap();
    let hi: TriU256 = "20".parse().unwrap();
    let v = rng.random_range(lo.clone()..=hi.clone());
    assert!((&lo..=&hi).contains(&&v));
  }
}
