//! Unit tests for the shared [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`] generators and
//! shrink chains.

use core::fmt::Debug;
use std::string::ToString;
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use std::{vec, vec::Vec};

use typenum::{U9, U18, U28, U38, U76, U96, U256};

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use super::{DynamicChain, is_simpler};
use super::{GROWABLE_LARGE_CAP, GROWABLE_SMALL_CAP, dynamic_decimal, scaled_scale};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::GrowableDecimal;
use crate::{
  DynamicDecimal, Int, Uint, decimal::is_growable, sample::Source, traits::VariableScale,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::U4096;

/// Deterministic PRNG implementing [`Source`] for generator tests.
struct SplitMix(u64);

impl SplitMix {
  fn next_u64(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = self.0;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }
}

impl Source for SplitMix {
  fn below(&mut self, n: u32) -> u32 {
    (self.next_u64() % u64::from(n)) as u32
  }
}

/// Source that always returns `0`, matching empty `arbitrary` input.
struct ZeroSource;

impl Source for ZeroSource {
  fn below(&mut self, _n: u32) -> u32 {
    0
  }
}

fn check_dynamic_type<D, R>(draws: usize, check_distribution: bool)
where
  DynamicDecimal<D, R>: VariableScale,
  <DynamicDecimal<D, R> as VariableScale>::Repr: PartialEq + Debug,
{
  let zero = dynamic_decimal::<D, R>(&mut ZeroSource);
  assert_eq!(
    VariableScale::into_parts(zero),
    VariableScale::into_parts(DynamicDecimal::<D, R>::zero())
  );

  let digits_cap = if is_growable::<DynamicDecimal<D, R>>() {
    DynamicDecimal::<D, R>::DIGITS.min(GROWABLE_LARGE_CAP)
  } else {
    DynamicDecimal::<D, R>::DIGITS
  };
  let scale_cap = if is_growable::<DynamicDecimal<D, R>>() {
    DynamicDecimal::<D, R>::DIGITS.min(GROWABLE_SMALL_CAP) as i32
  } else {
    DynamicDecimal::<D, R>::DIGITS as i32
  };

  let mut rng = SplitMix(0x1234_5678_9abc_def0);
  let mut saw_zero = false;
  let mut saw_one = false;
  let mut saw_pos = false;
  let mut saw_neg = false;
  let mut saw_trailing_zero = false;
  let mut saw_base_scale = false;
  let mut saw_ext_scale = false;
  let mut saw_large_growable = false;
  let one_value = DynamicDecimal::<D, R>::one();

  for _ in 0..draws {
    let val = dynamic_decimal::<D, R>(&mut rng);
    let d = val.coefficient_digits();
    assert!(d >= 1 && d <= digits_cap);
    let s = val.scale();
    assert!(s >= -scale_cap && s <= 2 * scale_cap);

    let text = val.to_string();
    let reparsed = DynamicDecimal::<D, R>::parse(&text).expect("round-trip parse succeeds");
    assert_eq!(
      VariableScale::into_parts(reparsed),
      VariableScale::into_parts(val.clone())
    );

    if !DynamicDecimal::<D, R>::SIGNED {
      assert!(!val.is_negative());
    }
    if val.is_zero() {
      saw_zero = true;
    } else if val.is_negative() {
      saw_neg = true;
    } else {
      saw_pos = true;
    }
    if VariableScale::as_repr(&val.abs()) == VariableScale::as_repr(&one_value) {
      saw_one = true;
    }
    if val.significant_digits() < val.coefficient_digits() {
      saw_trailing_zero = true;
    }
    if (0..=scale_cap).contains(&s) {
      saw_base_scale = true;
    } else {
      saw_ext_scale = true;
    }
    if d > GROWABLE_SMALL_CAP {
      saw_large_growable = true;
    }
  }

  if check_distribution {
    assert!(saw_zero);
    assert!(saw_one);
    assert!(saw_pos);
    if DynamicDecimal::<D, R>::SIGNED {
      assert!(saw_neg);
    }
    if DynamicDecimal::<D, R>::DIGITS >= 2 {
      assert!(saw_trailing_zero);
    }
    assert!(saw_base_scale);
    assert!(saw_ext_scale);
    if is_growable::<DynamicDecimal<D, R>>() && DynamicDecimal::<D, R>::DIGITS > GROWABLE_SMALL_CAP
    {
      assert!(saw_large_growable);
    }
  }
}

#[test]
fn dynamic_generator_covers_types_and_roundtrips() {
  let draws = if cfg!(miri) { 16 } else { 512 };
  let dist = !cfg!(miri);

  check_dynamic_type::<U9, i32>(draws, dist);
  check_dynamic_type::<U9, u32>(draws, dist);
  check_dynamic_type::<U18, i64>(draws, dist);
  check_dynamic_type::<U18, u64>(draws, dist);
  check_dynamic_type::<U38, i128>(draws, dist);
  check_dynamic_type::<U38, u128>(draws, dist);
  check_dynamic_type::<U28, Int<U96, [u32; 3]>>(draws, dist);
  check_dynamic_type::<U28, Uint<U96, [u32; 3]>>(draws, dist);
  check_dynamic_type::<U76, Int<U256, [u64; 4]>>(draws, dist);
  check_dynamic_type::<U76, Uint<U256, [u64; 4]>>(draws, dist);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_dynamic_type::<U76, Int<U256, Box<[u64; 4]>>>(draws, dist);
    check_dynamic_type::<U4096, crate::Growable>(if cfg!(miri) { 8 } else { 768 }, dist);
    let _g: GrowableDecimal<U4096> = dynamic_decimal(&mut ZeroSource);
  }
}

#[test]
fn scaled_scale_bounds_and_zero_source() {
  assert_eq!(scaled_scale(8, &mut ZeroSource), 0);
  assert_eq!(scaled_scale(0, &mut ZeroSource), 0);
  assert_eq!(scaled_scale(u16::MAX as u32, &mut ZeroSource), 0);

  let mut rng = SplitMix(0x55aa_55aa_1122_3344);
  let mut saw_base = false;
  let mut saw_ext = false;
  let mut saw_capped_nonzero = false;
  let n = if cfg!(miri) { 32 } else { 512 };
  for _ in 0..n {
    let s = scaled_scale(4, &mut rng);
    assert!(s <= 12);
    if s <= 4 {
      saw_base = true;
    } else {
      saw_ext = true;
    }
    if scaled_scale(u16::MAX as u32 - 2, &mut rng) > 0 {
      saw_capped_nonzero = true;
    }
  }
  if !cfg!(miri) {
    assert!(saw_base && saw_ext && saw_capped_nonzero);
  }
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn collect_chain<D, R>(value: DynamicDecimal<D, R>) -> Vec<DynamicDecimal<D, R>>
where
  DynamicDecimal<D, R>: VariableScale,
{
  let chain = DynamicChain::new(value);
  let mut out = Vec::new();
  let mut slot = 0;
  while let Some((found, cand)) = chain.next_from(slot) {
    out.push(cand);
    slot = found + 1;
  }
  out
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[test]
fn dynamic_shrink_chain_exact_sequence() {
  type D18 = DynamicDecimal<U18, i64>;

  // Zero at scale 0 has no candidates.
  assert!(collect_chain(D18::zero()).is_empty());

  // Zero at nonzero scale shrinks to 0 @ 0 only.
  let z5 = D18::from_parts(0, 5).unwrap();
  let z5_cands: Vec<(i64, i32)> = collect_chain(z5)
    .into_iter()
    .map(VariableScale::into_parts)
    .collect();
  assert_eq!(z5_cands, vec![(0, 0)]);

  // Example from specification: 123456 @ 2 gives 1 @ -3, 12 @ -2, ..., 12345 @ 1.
  let v = D18::from_parts(123_456, 2).unwrap();
  let cands = collect_chain(v);
  for c in &cands {
    assert!(is_simpler(c, &v));
    assert_ne!(c.into_parts(), v.into_parts());
  }
  let parts: Vec<(i64, i32)> = cands.into_iter().map(VariableScale::into_parts).collect();
  assert_eq!(
    parts,
    vec![
      (0, 0),
      (123_456, 0),
      (1, -3),
      (12, -2),
      (123, -1),
      (1_234, 0),
      (12_345, 1),
    ]
  );

  // Negative value includes magnitude before scale 0.
  let neg = D18::from_parts(-123, 2).unwrap();
  let neg_parts: Vec<(i64, i32)> = collect_chain(neg)
    .into_iter()
    .map(VariableScale::into_parts)
    .collect();
  assert_eq!(
    neg_parts,
    vec![(0, 0), (123, 2), (-123, 0), (-1, 0), (-12, 1)]
  );

  // Scale at i32::MIN skips underflowing truncations without panicking.
  let min_scale = D18::from_parts(123, i32::MIN).unwrap();
  let min_parts: Vec<(i64, i32)> = collect_chain(min_scale)
    .into_iter()
    .map(VariableScale::into_parts)
    .collect();
  assert_eq!(min_parts, vec![(0, 0), (123, 0)]);
}
