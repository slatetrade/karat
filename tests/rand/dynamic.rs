//! Integration tests for `rand` uniform range sampling of [`DynamicDecimal`] and `GrowableDecimal`.

use ::rand::{
  RngExt,
  distr::{
    Distribution, Uniform,
    uniform::{Error, SampleUniform, UniformSampler},
  },
};
#[cfg(any(feature = "std", feature = "alloc"))]
use karat::GrowableDecimal;
use karat::{
  DynamicDecimal, Int, Uint,
  rand::UniformDynamicDecimal,
  traits::VariableScale,
  typenum::{U2, U9, U18, U19, U28, U38, U64, U76, U96, U128, U256},
};

use super::{ScriptedU32Rng, SplitMix64};

#[test]
fn dynamic_inclusive_and_exclusive_bounds() {
  type D9 = DynamicDecimal<U9, i32>;

  let mut rng = SplitMix64::new(0x1111_2222_3333_4444);

  // Inclusive `1.00..=2.00` gives cents and hits both ends.
  let low = D9::parse("1.00").unwrap();
  let high = D9::parse("2.00").unwrap();
  let dist = Uniform::new_inclusive(low, high).unwrap();
  let mut saw_low = false;
  let mut saw_high = false;
  for _ in 0..4_000 {
    let v = dist.sample(&mut rng);
    let (coeff, scale) = v.into_parts();
    assert_eq!(scale, 2);
    assert!((100..=200).contains(&coeff));
    if coeff == 100 {
      saw_low = true;
    }
    if coeff == 200 {
      saw_high = true;
    }
  }
  assert!(saw_low, "inclusive range must hit lower bound");
  assert!(saw_high, "inclusive range must hit upper bound");

  // Mixed scales (`1..=2.00` and `1.00..=2`) align to the finer scale (`2`).
  let one = D9::parse("1").unwrap();
  let two = D9::parse("2").unwrap();
  for dist in [
    Uniform::new_inclusive(one, high).unwrap(),
    Uniform::new_inclusive(low, two).unwrap(),
  ] {
    let mut hit_low = false;
    let mut hit_high = false;
    for _ in 0..4_000 {
      let (coeff, scale) = dist.sample(&mut rng).into_parts();
      assert_eq!(scale, 2);
      assert!((100..=200).contains(&coeff));
      if coeff == 100 {
        hit_low = true;
      }
      if coeff == 200 {
        hit_high = true;
      }
    }
    assert!(hit_low && hit_high);
  }

  // Exclusive `1.00..2.00` hits `1.00` and `1.99`, never `2.00`.
  let excl = Uniform::new(low, high).unwrap();
  let mut hit_100 = false;
  let mut hit_199 = false;
  for _ in 0..4_000 {
    let (coeff, scale) = excl.sample(&mut rng).into_parts();
    assert_eq!(scale, 2);
    assert!((100..200).contains(&coeff));
    if coeff == 100 {
      hit_100 = true;
    }
    if coeff == 199 {
      hit_199 = true;
    }
  }
  assert!(hit_100 && hit_199);

  // `RngExt::random_range` (direct `sample_single` / `sample_single_inclusive`).
  let s_excl = rng.random_range(low..high);
  assert_eq!(s_excl.scale(), 2);
  assert!(s_excl >= low && s_excl < high);
  let s_incl = rng.random_range(low..=high);
  assert_eq!(s_incl.scale(), 2);
  assert!(s_incl >= low && s_incl <= high);

  // Negative scales (`1e2..=3e2`) stay at scale `-2`.
  let n_low = D9::from_parts(1, -2).unwrap();
  let n_high = D9::from_parts(3, -2).unwrap();
  let n_dist = Uniform::new_inclusive(n_low, n_high).unwrap();
  let mut seen = [false; 3];
  for _ in 0..100 {
    let (coeff, scale) = n_dist.sample(&mut rng).into_parts();
    assert_eq!(scale, -2);
    assert!((1..=3).contains(&coeff));
    seen[(coeff - 1) as usize] = true;
  }
  assert!(seen.into_iter().all(|b| b));

  // Mixed positive and negative scales (`0.1..=20` = `(1, 1)..=(2, -1)` -> scale 1).
  let mixed_low = D9::from_parts(1, 1).unwrap();
  let mixed_high = D9::from_parts(2, -1).unwrap();
  let mixed = Uniform::new_inclusive(mixed_low, mixed_high).unwrap();
  for _ in 0..200 {
    let (coeff, scale) = mixed.sample(&mut rng).into_parts();
    assert_eq!(scale, 1);
    assert!((1..=200).contains(&coeff));
  }

  // Exclusive range ending at zero (`-2..0` hits `-2` and `-1`, never `0`).
  let neg_zero = Uniform::new(
    D9::from_parts(-2, 0).unwrap(),
    D9::from_parts(0, 0).unwrap(),
  )
  .unwrap();
  let mut saw_m2 = false;
  let mut saw_m1 = false;
  for _ in 0..100 {
    let (coeff, scale) = neg_zero.sample(&mut rng).into_parts();
    assert_eq!(scale, 0);
    assert!(coeff == -2 || coeff == -1);
    if coeff == -2 {
      saw_m2 = true;
    }
    if coeff == -1 {
      saw_m1 = true;
    }
  }
  assert!(saw_m2 && saw_m1);
}

#[test]
fn dynamic_coarse_uniformity_and_rejection() {
  type D9 = DynamicDecimal<U9, i32>;

  let mut rng = SplitMix64::new(0x1234_5678_9abc_def0);
  let low = D9::parse("0.0").unwrap();
  let high_incl = D9::parse("0.9").unwrap();
  let high_excl = D9::parse("1.0").unwrap();

  let dist_incl = Uniform::new_inclusive(low, high_incl).unwrap();
  let mut counts = [0u32; 10];
  for _ in 0..10_000 {
    let (coeff, scale) = dist_incl.sample(&mut rng).into_parts();
    assert_eq!(scale, 1);
    counts[coeff as usize] += 1;
  }
  for (bucket, &count) in counts.iter().enumerate() {
    assert!(
      (850..=1_150).contains(&count),
      "inclusive bucket {bucket} count {count} out of expected range"
    );
  }

  let dist_excl = Uniform::new(low, high_excl).unwrap();
  let mut counts_excl = [0u32; 10];
  for _ in 0..10_000 {
    let (coeff, scale) = dist_excl.sample(&mut rng).into_parts();
    assert_eq!(scale, 1);
    assert!(coeff < 10);
    counts_excl[coeff as usize] += 1;
  }
  for (bucket, &count) in counts_excl.iter().enumerate() {
    assert!(
      (850..=1_150).contains(&count),
      "exclusive bucket {bucket} count {count} out of expected range"
    );
  }

  // Exact rejection sampling: `0.0..=0.2` has span 2 (`span_bits == 2`, mask 0b11).
  // Value `3` is rejected twice; `2` is accepted on the third draw.
  let mut scripted = ScriptedU32Rng::new(&[3, 3, 2]);
  let narrow =
    Uniform::new_inclusive(D9::parse("0.0").unwrap(), D9::parse("0.2").unwrap()).unwrap();
  assert_eq!(narrow.sample(&mut scripted).into_parts(), (2, 1));
  assert_eq!(scripted.pos, 3);
}

#[test]
fn dynamic_single_value_and_errors() {
  type D2 = DynamicDecimal<U2, i8>;
  type D9 = DynamicDecimal<U9, i32>;
  type D18 = DynamicDecimal<U18, i64>;

  // Single-value inclusive range consumes 0 RNG draws and retains the finer scale.
  let mut rng = SplitMix64::new(42);
  let a = D9::parse("1.5").unwrap();
  let b = D9::parse("1.50").unwrap();
  let single = Uniform::new_inclusive(a, b).unwrap();
  assert_eq!(single.sample(&mut rng).into_parts(), (150, 2));
  assert_eq!(rng.total_draws(), 0);
  assert_eq!(rng.random_range(a..=b).into_parts(), (150, 2));
  assert_eq!(rng.total_draws(), 0);

  // Zero at distinct scales keeps the finer scale with 0 draws.
  let z_lo = D9::from_parts(0, -3).unwrap();
  let z_hi = D9::from_parts(0, 5).unwrap();
  let z_dist = Uniform::new_inclusive(z_lo, z_hi).unwrap();
  assert_eq!(z_dist.sample(&mut rng).into_parts(), (0, 5));
  assert_eq!(rng.total_draws(), 0);

  // EmptyRange errors.
  assert_eq!(Uniform::new(a, b).unwrap_err(), Error::EmptyRange);
  assert_eq!(
    Uniform::new(D9::parse("2.0").unwrap(), D9::parse("1.0").unwrap()).unwrap_err(),
    Error::EmptyRange
  );
  assert_eq!(
    Uniform::new_inclusive(D9::parse("2.0").unwrap(), D9::parse("1.0").unwrap()).unwrap_err(),
    Error::EmptyRange
  );
  // Reversed bounds that also cannot align still report `EmptyRange` (an empty range is reported
  // first).
  assert_eq!(
    Uniform::new(
      D2::from_parts(99, 0).unwrap(),
      D2::from_parts(1, 2).unwrap()
    )
    .unwrap_err(),
    Error::EmptyRange
  );
  assert_eq!(
    Uniform::new(
      D2::from_parts(50, 0).unwrap(),
      D2::from_parts(99, 1).unwrap()
    )
    .unwrap_err(),
    Error::EmptyRange
  );
  assert_eq!(
    Uniform::new_inclusive(
      D2::from_parts(50, 0).unwrap(),
      D2::from_parts(99, 1).unwrap()
    )
    .unwrap_err(),
    Error::EmptyRange
  );

  // NonFinite errors (no common scale within `D` digits).
  assert_eq!(
    Uniform::new_inclusive(D2::from_parts(0, 2).unwrap(), D2::from_parts(1, 0).unwrap())
      .unwrap_err(),
    Error::NonFinite
  );
  assert_eq!(
    Uniform::new_inclusive(
      D2::from_parts(1, 2).unwrap(),
      D2::from_parts(1, -2).unwrap()
    )
    .unwrap_err(),
    Error::NonFinite
  );
  assert_eq!(
    Uniform::new_inclusive(
      D18::from_parts(1, i32::MAX).unwrap(),
      D18::from_parts(1, i32::MIN).unwrap()
    )
    .unwrap_err(),
    Error::NonFinite
  );

  // `UniformDynamicDecimal` traits: `Clone`, `Copy`, `PartialEq`/`Eq` (scale-sensitive), `Debug`.
  fn assert_copy<T: Copy>() {}
  assert_copy::<UniformDynamicDecimal<U9, i32>>();
  let u1 =
    UniformDynamicDecimal::new_inclusive(D9::parse("1.0").unwrap(), D9::parse("2.0").unwrap())
      .unwrap();
  let u2 =
    UniformDynamicDecimal::new_inclusive(D9::parse("1.00").unwrap(), D9::parse("1.10").unwrap())
      .unwrap();
  let u3 =
    UniformDynamicDecimal::new_inclusive(D9::parse("1").unwrap(), D9::parse("2.00").unwrap())
      .unwrap();
  let u4 =
    UniformDynamicDecimal::new_inclusive(D9::parse("1.00").unwrap(), D9::parse("2.00").unwrap())
      .unwrap();
  assert_ne!(u1, u2);
  assert_eq!(u3, u4);
  assert_eq!(u1.clone(), u1);
  assert!(format!("{u1:?}").contains("UniformDynamicDecimal"));
}

#[test]
fn dynamic_full_spans_and_wide_storages() {
  fn check_full_range<T>()
  where
    T: VariableScale + ::rand::distr::uniform::SampleUniform,
    T::Repr: PartialEq + core::fmt::Debug,
  {
    let mut rng = SplitMix64::new(0xabcd_ef01_2345_6789);
    let max_text = "9".repeat(T::DIGITS as usize);
    let high = T::parse(&max_text).unwrap();
    let low = if T::SIGNED {
      T::parse(&format!("-{max_text}")).unwrap()
    } else {
      T::default()
    };
    let dist = Uniform::new_inclusive(low.clone(), high.clone()).unwrap();
    for _ in 0..32 {
      let sample = dist.sample(&mut rng);
      assert_eq!(sample.scale(), 0);
      assert!(sample >= low && sample <= high);
    }
  }

  check_full_range::<DynamicDecimal<U2, i8>>();
  check_full_range::<DynamicDecimal<U9, i32>>();
  check_full_range::<DynamicDecimal<U18, i64>>();
  check_full_range::<DynamicDecimal<U38, i128>>();
  check_full_range::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>();
  check_full_range::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>();
  check_full_range::<DynamicDecimal<U19, u64>>();
  check_full_range::<DynamicDecimal<U28, Uint<U96, [u32; 3]>>>();
}

#[test]
fn dynamic_cross_storage_determinism() {
  type Native = DynamicDecimal<U18, i64>;
  type Array = DynamicDecimal<U18, Int<U64, [u64; 1]>>;

  let n_dist = Uniform::new_inclusive(
    Native::parse("-50.25").unwrap(),
    Native::parse("75.50").unwrap(),
  )
  .unwrap();
  let a_dist = Uniform::new_inclusive(
    Array::parse("-50.25").unwrap(),
    Array::parse("75.50").unwrap(),
  )
  .unwrap();

  let mut rng_n = SplitMix64::new(0xfeed_face_cafe_babe);
  let mut rng_a = SplitMix64::new(0xfeed_face_cafe_babe);
  let native_seq: Vec<(String, i32)> = (0..32)
    .map(|_| {
      let v = n_dist.sample(&mut rng_n);
      (v.to_string(), v.scale())
    })
    .collect();
  let array_seq: Vec<(String, i32)> = (0..32)
    .map(|_| {
      let v = a_dist.sample(&mut rng_a);
      (v.to_string(), v.scale())
    })
    .collect();
  assert_eq!(native_seq, array_seq);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::GrowableDecimal;

    type Boxed = DynamicDecimal<U18, Int<U64, Box<[u64; 1]>>>;
    type Grow = GrowableDecimal<U18>;

    let b_dist = Uniform::new_inclusive(
      Boxed::parse("-50.25").unwrap(),
      Boxed::parse("75.50").unwrap(),
    )
    .unwrap();
    let g_dist = Uniform::new_inclusive(
      Grow::parse("-50.25").unwrap(),
      Grow::parse("75.50").unwrap(),
    )
    .unwrap();

    let mut rng_b = SplitMix64::new(0xfeed_face_cafe_babe);
    let mut rng_g = SplitMix64::new(0xfeed_face_cafe_babe);
    let box_seq: Vec<(String, i32)> = (0..32)
      .map(|_| {
        let v = b_dist.sample(&mut rng_b);
        (v.to_string(), v.scale())
      })
      .collect();
    let grow_seq: Vec<(String, i32)> = (0..32)
      .map(|_| {
        let v = g_dist.sample(&mut rng_g);
        (v.to_string(), v.scale())
      })
      .collect();
    assert_eq!(native_seq, box_seq);
    assert_eq!(native_seq, grow_seq);
  }

  // One seed and the same bounds yield identical `(coefficient, scale)` sequences across `i128`,
  // `Int<U128, [u32; 4]>`, its `Box`, and `GrowableDecimal<U38>`, for a 1-word span and a 2-word
  // span.
  fn sample_128_parts<T>(seed: u64, lo: &str, hi: &str) -> Vec<(i128, i32)>
  where
    T: VariableScale + ::rand::distr::uniform::SampleUniform,
  {
    let dist = Uniform::new_inclusive(T::parse(lo).unwrap(), T::parse(hi).unwrap()).unwrap();
    let mut rng = SplitMix64::new(seed);
    (0..32)
      .map(|_| {
        dist
          .sample(&mut rng)
          .to_precision::<DynamicDecimal<U38, i128>>()
          .unwrap()
          .into_parts()
      })
      .collect()
  }

  for (seed, lo_str, hi_str) in [
    // 1-word span: `12_500_000_000_075` (44 bits, 1 u64 word).
    (
      0x1357_9bdf_2468_ace0u64,
      "-50000000000.25",
      "75000000000.50",
    ),
    // 2-word span: `3 * 10^22` (75 bits, 2 u64 words).
    (
      0x2468_ace0_1357_9bdfu64,
      "-100000000000000000000.00",
      "200000000000000000000.00",
    ),
  ] {
    let native = sample_128_parts::<DynamicDecimal<U38, i128>>(seed, lo_str, hi_str);
    let array = sample_128_parts::<DynamicDecimal<U38, Int<U128, [u32; 4]>>>(seed, lo_str, hi_str);
    assert_eq!(native, array);

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use karat::GrowableDecimal;

      assert_eq!(
        native,
        sample_128_parts::<DynamicDecimal<U38, Int<U128, Box<[u32; 4]>>>>(seed, lo_str, hi_str)
      );
      assert_eq!(
        native,
        sample_128_parts::<GrowableDecimal<U38>>(seed, lo_str, hi_str)
      );
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_heap_and_growable_ranges() {
  use std::rc::Rc;

  use karat::{
    GrowableDecimal,
    typenum::{U100, U4096},
  };

  let mut rng = SplitMix64::new(0x9876_5432_10fe_dcba);

  // Heap storages (`Box`, `Rc`, `Arc`, `triomphe::Arc`).
  macro_rules! check_heap {
    ($ty:ty) => {{
      let lo = <$ty>::parse("-1.00").unwrap();
      let hi = <$ty>::parse("1.00").unwrap();
      let d = Uniform::new_inclusive(lo.clone(), hi.clone()).unwrap();
      for _ in 0..16 {
        let v = d.sample(&mut rng);
        assert_eq!(v.scale(), 2);
        assert!(v >= lo && v <= hi);
      }
    }};
  }
  check_heap!(DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>);
  check_heap!(DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>);
  #[cfg(target_has_atomic = "ptr")]
  check_heap!(DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check_heap!(DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>);

  // `GrowableDecimal<U100>` inclusive, exclusive, negative-only, positive-only, crossing zero.
  let lo = GrowableDecimal::<U100>::parse("1.00").unwrap();
  let hi = GrowableDecimal::<U100>::parse("1.05").unwrap();
  let incl = Uniform::new_inclusive(lo.clone(), hi.clone()).unwrap();
  let mut saw_lo = false;
  let mut saw_hi = false;
  for _ in 0..300 {
    let v = incl.sample(&mut rng);
    assert_eq!(v.scale(), 2);
    assert!(v >= lo && v <= hi);
    if v == lo {
      saw_lo = true;
    }
    if v == hi {
      saw_hi = true;
    }
  }
  assert!(saw_lo && saw_hi);

  let excl = Uniform::new(lo.clone(), hi.clone()).unwrap();
  for _ in 0..300 {
    let v = excl.sample(&mut rng);
    assert_eq!(v.scale(), 2);
    assert!(v >= lo && v < hi);
  }

  // Negative-to-negative and negative-to-zero exclusive growable ranges.
  let neg_lo = GrowableDecimal::<U100>::parse("-5.0").unwrap();
  let neg_hi = GrowableDecimal::<U100>::parse("-2.0").unwrap();
  for _ in 0..64 {
    let v = rng.random_range(neg_lo.clone()..=neg_hi.clone());
    assert_eq!(v.scale(), 1);
    assert!(v >= neg_lo && v <= neg_hi);
    let ve = rng.random_range(neg_lo.clone()..neg_hi.clone());
    assert_eq!(ve.scale(), 1);
    assert!(ve >= neg_lo && ve < neg_hi);
  }
  let g_m2 = GrowableDecimal::<U100>::parse("-2").unwrap();
  let g_zero = GrowableDecimal::<U100>::zero();
  let g_neg_zero = Uniform::new(g_m2.clone(), g_zero.clone()).unwrap();
  for _ in 0..64 {
    let v = g_neg_zero.sample(&mut rng);
    assert_eq!(v.scale(), 0);
    assert!(v >= g_m2 && v < g_zero);
  }

  // Single-value growable range draws 0 words and preserves finer scale.
  let mut zero_rng = SplitMix64::new(7);
  let ga = GrowableDecimal::<U100>::parse("1.5").unwrap();
  let gb = GrowableDecimal::<U100>::parse("1.50").unwrap();
  let g_single = Uniform::new_inclusive(ga.clone(), gb.clone()).unwrap();
  assert_eq!(g_single.sample(&mut zero_rng).into_parts(), gb.into_parts());
  assert_eq!(zero_rng.total_draws(), 0);

  // Growable errors (`EmptyRange` and `NonFinite`).
  assert_eq!(
    Uniform::new(
      GrowableDecimal::<U9>::parse("1.5").unwrap(),
      GrowableDecimal::<U9>::parse("1.50").unwrap()
    )
    .unwrap_err(),
    Error::EmptyRange
  );
  assert_eq!(
    Uniform::new_inclusive(
      GrowableDecimal::<U2>::parse("0.00").unwrap(),
      GrowableDecimal::<U2>::parse("1").unwrap()
    )
    .unwrap_err(),
    Error::NonFinite
  );

  // 350 digits on both sides of zero: the span has more than sixteen words.
  let wide_lo = GrowableDecimal::<U4096>::parse(&format!("-{}", "9".repeat(350))).unwrap();
  let wide_hi = GrowableDecimal::<U4096>::parse(&"9".repeat(350)).unwrap();
  let wide_dist = Uniform::new_inclusive(wide_lo.clone(), wide_hi.clone()).unwrap();
  for _ in 0..8 {
    let v = wide_dist.sample(&mut rng);
    assert_eq!(v.scale(), 0);
    assert!(v >= wide_lo && v <= wide_hi);
  }

  // `99` has too many digits at the scale of `0.01`, and the range is empty as well.
  let bound = |text: &str| GrowableDecimal::<U2>::parse(text).unwrap();
  assert_eq!(
    Uniform::new(bound("99"), bound("0.01")).unwrap_err(),
    Error::EmptyRange
  );
}

/// One seed gives one sequence of values, drawn directly or through a sampler, whatever storage
/// holds the coefficient.
#[test]
fn dynamic_direct_draws_agree_across_storages() {
  fn draws<T>(low: &str, high: &str) -> Vec<(String, i32)>
  where
    T: VariableScale + SampleUniform + PartialOrd,
  {
    let bound = |text: &str| T::parse(text).unwrap();
    let mut rng = SplitMix64::new(0x0123_4567_89ab_cdef);
    let mut drawn = Vec::new();
    for _ in 0..16 {
      drawn.push(rng.random_range(bound(low)..bound(high)));
      drawn.push(rng.random_range(bound(low)..=bound(high)));
      drawn.push(rng.random_range(bound(low)..=bound(low)));
    }
    let open = Uniform::new(bound(low), bound(high)).unwrap();
    for _ in 0..16 {
      drawn.push(open.sample(&mut rng));
    }
    let (low, high) = (bound(low), bound(high));
    let scale = low.scale().max(high.scale());
    for value in &drawn {
      assert!(*value >= low && *value <= high);
    }
    let parts = drawn.iter().map(|value| (value.to_string(), value.scale()));
    let parts: Vec<_> = parts.collect();
    assert!(parts[0].1 == scale && parts[1].1 == scale);
    parts
  }

  type Array = DynamicDecimal<U76, Int<U256, [u64; 4]>>;
  type Compact = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;

  for (low, high) in [
    ("-1.5", "2.50"),
    ("-9e70", "9.5e70"),
    ("-0.5", "0"),
    ("1", "1.0000000000000000000000000001"),
    // `2^64 + 2^63`: the low word decides for half of the trials.
    ("0", "27670116110564327424"),
  ] {
    let expected = draws::<Array>(low, high);
    assert_eq!(expected.len(), 64);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type Boxed = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
      assert_eq!(draws::<Boxed>(low, high), expected, "{low}..{high}");
      let grown = draws::<GrowableDecimal<U76>>(low, high);
      assert_eq!(grown, expected, "{low}..{high}");
    }
  }

  for (low, high) in [("0.5", "2.50"), ("0", "7e27")] {
    let expected = draws::<Compact>(low, high);
    assert_eq!(expected.len(), 64);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      type Boxed = DynamicDecimal<U28, Uint<U96, Box<[u32; 3]>>>;
      assert_eq!(draws::<Boxed>(low, high), expected, "{low}..{high}");
    }
  }
}

/// The last value of an open range is one unit below its high bound, across zero and where the
/// magnitude gets a word more or a word less.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_exclusive_ranges_end_one_unit_earlier() {
  type Grown = GrowableDecimal<U76>;
  type Sampler = <Grown as SampleUniform>::Sampler;

  for (low, open, closed) in [
    ("-5", "1", "0"),
    ("-5", "0", "-1"),
    ("-5", "2", "1"),
    ("0", "18446744073709551616", "18446744073709551615"),
    (
      "-36893488147419103232",
      "-18446744073709551615",
      "-18446744073709551616",
    ),
    (
      "-36893488147419103232",
      "-18446744073709551616",
      "-18446744073709551617",
    ),
    (
      "0",
      "340282366920938463463374607431768211456",
      "340282366920938463463374607431768211455",
    ),
    (
      "-9e40",
      "-340282366920938463463374607431768211455",
      "-340282366920938463463374607431768211456",
    ),
    ("0.5", "1.0", "0.9"),
    // These high bounds are converted first.
    ("-0.5", "2", "1.9"),
    ("-0.5", "0", "-0.1"),
    ("-2.5", "-1", "-1.1"),
  ] {
    let bound = |text: &str| Grown::parse(text).unwrap();
    let expected = Sampler::new_inclusive(bound(low), bound(closed)).unwrap();
    let sampler = Sampler::new(bound(low), bound(open)).unwrap();
    assert_eq!(sampler, expected, "{low}..{open}");
  }
}

/// A range is empty as its bounds compare, whatever signs, words and scales they have.
#[test]
fn dynamic_ranges_are_empty_as_their_bounds_compare() {
  fn check<T>(values: &[T])
  where
    T: VariableScale + SampleUniform,
  {
    for low in values {
      for high in values {
        let scale = low.scale().max(high.scale());
        let aligned = low.rescale_exact(scale).is_ok() && high.rescale_exact(scale).is_ok();
        let expected = |empty: bool| match (empty, aligned) {
          (true, _) => Some(Error::EmptyRange),
          (false, false) => Some(Error::NonFinite),
          (false, true) => None,
        };
        let closed = Uniform::<T>::new_inclusive(low, high).err();
        assert_eq!(closed, expected(low > high), "{low:?}..={high:?}");
        let open = Uniform::<T>::new(low, high).err();
        assert_eq!(open, expected(low >= high), "{low:?}..{high:?}");
      }
    }
  }

  /// The values of those `texts` that a `T` holds.
  fn of<T: VariableScale>(texts: &[String]) -> Vec<T> {
    texts
      .iter()
      .filter_map(|text| T::parse(text).ok())
      .collect()
  }

  let mut small = Vec::new();
  let step = if cfg!(miri) { 33 } else { 1 };
  for scale in -1..=1 {
    for coefficient in (-99_i8..=99).step_by(step) {
      small.push(DynamicDecimal::<U2, i8>::from_parts(coefficient, scale).unwrap());
    }
  }
  check(&small);

  let nines = "9".repeat(28);
  let mut texts = vec!["0".to_string(), "0.00".to_string()];
  for magnitude in [
    nines.as_str(),
    "18446744073709551616",
    "18446744073709551615.5",
    "4294967296",
    "1",
    "0.5",
  ] {
    texts.push(magnitude.to_string());
    texts.push(format!("-{magnitude}"));
  }

  check(&of::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(&texts));
  check(&of::<DynamicDecimal<U28, Uint<U96, [u32; 3]>>>(&texts));
  check(&of::<DynamicDecimal<U38, i128>>(&texts));
  check(&of::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(&texts));
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check(&of::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(&texts));
    // A zero at a scale that no other value but zero comes to.
    let mut far = texts.clone();
    far.push("0e-300".to_string());
    check(&of::<GrowableDecimal<U28>>(&far));
    check(&of::<GrowableDecimal<U76>>(&far));
  }
}
