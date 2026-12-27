//! Conversions between slices of floats, [`FloatSlice`](crate::FloatSlice): each element against
//! the conversion of the single value, against the exact model, and against literals.

use std::{
  panic::{AssertUnwindSafe, catch_unwind},
  thread, vec,
  vec::Vec,
};

use typenum::{U2, U3, U5, U10};

use super::{
  BF16, F4E2M1, F6E2M3, F6E3M2, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, Model, StoragePattern,
  bridge::panics_here, exact::convert_pattern,
};
use crate::{
  BinaryFloat, FiniteOnly, Float, FloatSlice, Ieee, RoundingMode,
  aliases::{f16, f128},
  bf16,
  bigint::{MODES, Tier, floats::Words, tier},
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  float::slice::round_shift,
  rounding::increments,
};

/// A float that the tests write and read as a number.
trait Pattern: BinaryFloat {
  fn of(bits: u128) -> Self;
  fn bits(self) -> u128;
}

impl<T: BinaryFloat> Pattern for T
where
  T::Repr: StoragePattern,
{
  fn of(bits: u128) -> Self {
    T::from_bits(T::Repr::from_u128(bits))
  }

  fn bits(self) -> u128 {
    T::to_bits(&self).to_u128()
  }
}

/// Every method gives for each element of `bits` what the conversion of the single value gives, and
/// for every `step`th what the exact model gives, which shares no code with either.
#[inline(never)]
fn check<S: Pattern, T: Pattern>(bits: &[u128], from: &Model, into: &Model, step: usize) {
  let source: Vec<S> = bits.iter().map(|&bits| S::of(bits)).collect();
  let mut rounded = vec![T::ONE; source.len()];
  let mut saturating = vec![T::ONE; source.len()];
  let nearest = RoundingMode::HalfEven;

  rounded.cast_from_slice(&source);
  for (&x, &y) in source.iter().zip(&rounded) {
    assert_eq!(
      y.bits(),
      T::round_from(x, nearest).bits(),
      "cast of {:#x}",
      x.bits()
    );
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let owned = source.cast_to_vec::<T>();
    assert_eq!(owned.len(), source.len());
    for (&x, y) in source.iter().zip(owned) {
      assert_eq!(
        y.bits(),
        T::round_from(x, nearest).bits(),
        "cast_to_vec of {:#x}",
        x.bits()
      );
    }
    assert!(<[S]>::cast_to_vec::<T>(&[]).is_empty());
  }

  for mode in MODES {
    rounded.round_from_slice(&source, mode);
    saturating.saturating_from_slice(&source, mode);
    for (index, &x) in source.iter().enumerate() {
      let (r, s) = (rounded[index].bits(), saturating[index].bits());
      assert_eq!(
        r,
        T::round_from(x, mode).bits(),
        "{mode:?} of {:#x}",
        bits[index]
      );
      assert_eq!(
        s,
        T::saturating_from(x, mode).bits(),
        "saturating {mode:?} of {:#x}",
        bits[index]
      );
      if index.is_multiple_of(step) {
        let forms = convert_pattern(*from, *into, bits[index], mode);
        assert_eq!(
          (r, s),
          (forms.round_bits, forms.saturating_bits),
          "{mode:?} of {:#x}",
          bits[index]
        );
      }
    }
  }
}

/// `cast_from_slice` alone.
#[inline(never)]
fn check_cast<S: Pattern, T: Pattern>(bits: &[u128]) {
  let source: Vec<S> = bits.iter().map(|&bits| S::of(bits)).collect();
  let mut target = vec![T::ONE; source.len()];
  target.cast_from_slice(&source);
  for (&x, &y) in source.iter().zip(&target) {
    let expected = T::round_from(x, RoundingMode::HalfEven);
    assert_eq!(y.bits(), expected.bits(), "{:#x}", x.bits());
  }
}

macro_rules! small_sources {
  ($($name:ident: $source:ident $from:ident;)+) => {$(
    #[test]
    fn $name() {
      let count = 1u128 << $from.bits();
      let (step, model) = match (tier(), $from.bits()) {
        (Tier::Miri, _) => (count as usize / 16 + 1, 4),
        (Tier::Debug, 9..) => (61, 8),
        (Tier::Debug | Tier::Full, _) => (1, 1),
      };
      let sign = count / 2;
      let specials = [
        Some($from.max_bits()),
        $from.infinity_bits(),
        $from.nan_bits(),
      ]
      .into_iter()
      .flatten()
      .flat_map(move |bits| [bits, bits | sign]);
      // The ends of both halves, together with `MAX`, `MIN`, infinities, and default NaNs.
      let ends = (0..4)
        .chain(sign - 4..sign + 4)
        .chain(count - 4..count)
        .chain(specials);
      let some: Vec<u128> = (0..count).step_by(step).chain(ends).collect();
      let every: Vec<u128> = (0..count).step_by(if tier().is_miri() { step } else { 1 }).collect();
      small_sources!(@into $source $from, &some, &every, model;
        f16 F16, bf16 BF16, f8e4m3 F8E4M3, f8e5m2 F8E5M2, f6e2m3 F6E2M3, f6e3m2 F6E3M2,
        f4e2m1 F4E2M1, f32 F32, f64 F64, f80 F80, f128 F128);
    }
  )+};
  (@into $source:ident $from:ident, $some:expr, $every:expr, $model:expr;
    $($target:ident $into:ident),+) => {$(
    check::<$source, $target>($some, &$from, &$into, $model);
    check_cast::<$source, $target>($every);
  )+};
}

small_sources! {
  from_f16: f16 F16;
  from_bf16: bf16 BF16;
  from_f8e4m3: f8e4m3 F8E4M3;
  from_f8e5m2: f8e5m2 F8E5M2;
  from_f6e2m3: f6e2m3 F6E2M3;
  from_f6e3m2: f6e3m2 F6E3M2;
  from_f4e2m1: f4e2m1 F4E2M1;
}

/// Every `step`th value of `T` from zero to `MAX`, and `MAX`, each with the point halfway to the
/// next one: all are values of an `f32`.
fn values_and_middles<T: Pattern>(step: usize) -> Vec<f64> {
  let value = |bits: u128| T::to_f64(&T::of(bits));
  let max = T::MAX.bits();
  let mut points = vec![];
  for bits in (0..max).step_by(step).chain([max]) {
    let low = value(bits);
    let gap = if bits == max {
      low - value(bits - 1)
    } else {
      value(bits + 1) - low
    };
    points.extend([low, low + gap / 2.0]);
  }
  points
}

macro_rules! native_sources {
  ($($name:ident: $target:ident $into:ident;)+) => {$(
    #[test]
    fn $name() {
      let (step, random, model) = match (tier(), $into.bits()) {
        (Tier::Miri, bits) => ((1 << bits) / 8 + 1, 16, 32),
        (Tier::Debug, 9..) => (211, 1 << 11, 37),
        (Tier::Debug, _) => (1, 1 << 11, 37),
        (Tier::Full, _) => (1, 1 << 22, 1021),
      };
      let mut words = Words::new(u64::from($into.bits()));
      let points = values_and_middles::<$target>(step);
      let (mut singles, mut doubles) = (vec![], vec![]);
      for &point in &points {
        let (single, double) = ((point as f32).to_bits(), point.to_bits());
        singles.extend((single.saturating_sub(2)..=single + 2).map(u128::from));
        doubles.extend((double.saturating_sub(1)..=double + 1).map(u128::from));
      }
      for index in 0u32..random {
        let (word, more) = (words.next(), words.next());
        // Uniform bits, and values of the target with random bits below its last place.
        let point = points[more as usize % points.len()];
        let near = index.is_multiple_of(2);
        singles.push(u128::from(if near {
          (point as f32).to_bits() | (word as u32 >> 20)
        } else {
          word as u32
        }));
        doubles.push(u128::from(if near { point.to_bits() | (word >> 24) } else { word }));
      }
      for (bits, sign) in [(&mut singles, 1u128 << 31), (&mut doubles, 1 << 63)] {
        // The infinity, a signaling and a quiet NaN, and the last pattern.
        let infinity = if sign == 1 << 31 { 0x7f80_0000 } else { 0x7ff0_0000_0000_0000 };
        bits.extend([infinity, infinity + 1, sign - (sign >> 13), sign - 1]);
        bits.extend_from_within(..);
        let half = bits.len() / 2;
        bits[half..].iter_mut().for_each(|bits| *bits ^= sign);
      }
      check::<f32, $target>(&singles, &F32, &$into, model);
      check::<f64, $target>(&doubles, &F64, &$into, model);
    }
  )+};
}

native_sources! {
  into_f16: f16 F16;
  into_bf16: bf16 BF16;
  into_f8e4m3: f8e4m3 F8E4M3;
  into_f8e5m2: f8e5m2 F8E5M2;
  into_f6e2m3: f6e2m3 F6E2M3;
  into_f6e3m2: f6e3m2 F6E3M2;
  into_f4e2m1: f4e2m1 F4E2M1;
}

/// The pairs that no other test has: between `f32` and `f64`, and with `f80` or `f128`.
#[test]
fn between_the_wide_floats() {
  let count = match tier() {
    Tier::Miri => 8,
    Tier::Debug => 128,
    Tier::Full => 1 << 12,
  };
  let mut words = Words::new(80);
  // An `f64` at, below and above the middle between two `f32`s, and with uniform bits below them.
  let doubles: Vec<u64> = (0..count)
    .map(|index| {
      let word = words.next();
      let low = [0, 1 << 28, (1 << 28) - 1, (1 << 28) + 1, word & 0x1fff_ffff][index % 5];
      (word & !0x1fff_ffff) | low
    })
    .chain([
      0,
      1,
      0x7ff0_0000_0000_0000,
      0x7ff0_0000_0000_0001,
      0xfff8_0400_0000_0001,
    ])
    .collect();
  let single: Vec<u128> = doubles.iter().map(|&bits| u128::from(bits >> 32)).collect();
  let double: Vec<u128> = doubles.iter().map(|&bits| u128::from(bits)).collect();
  // More bits below those of the `f64`.
  let extended: Vec<u128> = doubles
    .iter()
    .map(|&bits| f80::from(f64::from_bits(bits)).bits() | u128::from(bits & 0x7ff))
    .collect();
  let quad: Vec<u128> = doubles
    .iter()
    .map(|&bits| f128::from(f64::from_bits(bits)).bits() | u128::from(bits >> 4))
    .collect();
  macro_rules! pairs {
    ($($target:ident $into:ident),+) => {$(
      check::<f32, $target>(&single, &F32, &$into, 1);
      check::<f64, $target>(&double, &F64, &$into, 1);
      check::<f80, $target>(&extended, &F80, &$into, 1);
      check::<f128, $target>(&quad, &F128, &$into, 1);
    )+};
  }
  pairs!(f32 F32, f64 F64, f80 F80, f128 F128);
  pairs!(f16 F16, f8e4m3 F8E4M3, f6e2m3 F6E2M3);
}

/// Every `f32` into `T`, in the Full tier.
#[inline(never)]
fn check_every_f32<T: Pattern>() {
  let threads = thread::available_parallelism().map_or(1, usize::from);
  thread::scope(|scope| {
    for first in 0..threads {
      scope.spawn(move || {
        let mut source = vec![0.0f32; 1 << 16];
        let mut target = vec![T::ZERO; 1 << 16];
        for high in (first as u32..1 << 16).step_by(threads) {
          for (low, x) in (0..).zip(&mut source) {
            *x = f32::from_bits((high << 16) | low);
          }
          target.cast_from_slice(&source);
          for (&x, y) in source.iter().zip(&target) {
            let expected = T::round_from(x, RoundingMode::HalfEven);
            assert!(y.bits() == expected.bits(), "{:#x}", x.to_bits());
          }
        }
      });
    }
  });
}

#[test]
fn every_f32() {
  if tier().is_full() {
    check_every_f32::<f16>();
    check_every_f32::<bf16>();
    check_every_f32::<f8e4m3>();
  }
}

/// [`round_shift`] in the mode `mode`.
fn round_shift_in(mode: RoundingMode, z: u32, shift: u32, negative: bool) -> u32 {
  let of_mode = match mode {
    RoundingMode::Up => round_shift::<{ RoundingMode::Up as u8 }>,
    RoundingMode::Down => round_shift::<{ RoundingMode::Down as u8 }>,
    RoundingMode::Ceiling => round_shift::<{ RoundingMode::Ceiling as u8 }>,
    RoundingMode::Floor => round_shift::<{ RoundingMode::Floor as u8 }>,
    RoundingMode::HalfUp => round_shift::<{ RoundingMode::HalfUp as u8 }>,
    RoundingMode::HalfDown => round_shift::<{ RoundingMode::HalfDown as u8 }>,
    RoundingMode::HalfEven => round_shift::<{ RoundingMode::HalfEven as u8 }>,
    RoundingMode::Up05 => round_shift::<{ RoundingMode::Up05 as u8 }>,
  };
  of_mode(z, shift, negative)
}

/// What the loops add before a shift, against the table of the modes, for every remainder.
#[test]
fn round_shift_follows_the_table_of_the_modes() {
  let sizes = if tier().is_miri() { 1..4 } else { 1..10 };
  for shift in sizes {
    for z in 0..8u32 << shift {
      let (kept, rest) = (z >> shift, z & ((1 << shift) - 1));
      let half = rest.cmp(&((1 << shift) - rest));
      let odd = kept % 2 == 1;
      for negative in [false, true] {
        for mode in MODES {
          // In base 2 the last argument is that of an even quotient.
          let up = increments(mode, negative, rest == 0, half, odd, !odd);
          let got = round_shift_in(mode, z, shift, negative);
          assert_eq!(
            got,
            kept + u32::from(up),
            "{mode:?} of {z} >> {shift}, {negative}"
          );
        }
      }
    }
  }
}

macro_rules! golden_rows {
  (@saturating $rounded:expr) => {
    $rounded
  };
  (@saturating $rounded:expr, $saturating:expr) => {
    $saturating
  };
  ($($source:ident, $bits:literal => $target:ident, $rounded:expr $(, $saturating:expr)?;)+) => {$(
    let bits: u128 = $bits;
    let rounded: [u128; 8] = $rounded;
    let saturating: [u128; 8] = golden_rows!(@saturating $rounded $(, $saturating)?);
    for (index, mode) in MODES.into_iter().enumerate() {
      let source = [<$source as Pattern>::of(bits)];
      let mut target = [<$target as BinaryFloat>::ONE];
      target.round_from_slice(&source, mode);
      assert_eq!(target[0].bits(), rounded[index], "{mode:?} of {bits:#x}");
      target.saturating_from_slice(&source, mode);
      assert_eq!(target[0].bits(), saturating[index], "saturating {mode:?} of {bits:#x}");
    }
  )+};
}

/// The results in the order of `MODES`, then the saturating ones where they differ.
#[test]
fn golden_rows() {
  golden_rows! {
    // the smallest subnormal
    f16, 0x0001 => f32, [0x33800000; 8];
    // the largest subnormal, negative
    f16, 0x83ff => f32, [0xb87fc000; 8];
    // a signaling NaN
    f16, 0x7c01 => f32, [0x7fc02000; 8];
    // an infinity
    f16, 0x7c00 => f64, [0x7ff0000000000000; 8],
      [0x7fefffffffffffff; 8];
    // a NaN with a payload
    f16, 0xfe05 => f64, [0xfff8140000000000; 8];
    // a subnormal
    f8e4m3, 0x01 => f32, [0x3b000000; 8];
    // the NaN
    f8e4m3, 0xff => f32, [0xffc00000; 8];
    // a subnormal
    f8e5m2, 0x03 => bf16, [0x3840; 8];
    // a subnormal
    f6e2m3, 0x01 => f32, [0x3e000000; 8];
    // -7.5
    f6e2m3, 0x3f => f8e4m3, [0xcf; 8];
    // a subnormal of both
    bf16, 0x0001 => f32, [0x00010000; 8];
    // beyond MAX
    bf16, 0x7f7f => f16, [0x7c00, 0x7bff, 0x7c00, 0x7bff, 0x7c00, 0x7c00, 0x7c00, 0x7bff],
      [0x7bff; 8];
    // the smallest subnormal of f32
    f32, 0x00000001 => f16, [0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001];
    // the same, negative
    f32, 0x80000001 => f8e5m2, [0x81, 0x80, 0x80, 0x81, 0x80, 0x80, 0x80, 0x81];
    // the largest subnormal of f32
    f32, 0x007fffff => bf16, [0x0080, 0x007f, 0x0080, 0x007f, 0x0080, 0x0080, 0x0080, 0x007f];
    // half the smallest subnormal
    f32, 0x33000000 => f16, [0x0001, 0x0000, 0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0001];
    // a tie between two subnormals
    f32, 0x33c00000 => f16, [0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001, 0x0002, 0x0001];
    // just below the smallest normal
    f32, 0x387fffff => f16, [0x0400, 0x03ff, 0x0400, 0x03ff, 0x0400, 0x0400, 0x0400, 0x03ff];
    // 1 + 2^-11, a tie
    f32, 0x3f801000 => f16, [0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c01];
    // 1 + 3 * 2^-11, a tie
    f32, 0x3f803000 => f16, [0x3c02, 0x3c01, 0x3c02, 0x3c01, 0x3c02, 0x3c01, 0x3c02, 0x3c01];
    // just above 1
    f32, 0x3f800001 => f16, [0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c01];
    // just beyond -(1 + 2^-10)
    f32, 0xbf802001 => f16, [0xbc02, 0xbc01, 0xbc01, 0xbc02, 0xbc01, 0xbc01, 0xbc01, 0xbc01];
    // the tie at MAX
    f32, 0x43e80000 => f8e4m3, [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7e, 0x7e, 0x7e],
      [0x7e; 8];
    // above it
    f32, 0x43e88000 => f8e4m3, [0x7f, 0x7e, 0x7f, 0x7e, 0x7f, 0x7f, 0x7f, 0x7e],
      [0x7e; 8];
    // the tie at MIN
    f32, 0xc0f80000 => f6e2m3, [0x3f; 8];
    // the largest f32
    f32, 0x7f7fffff => bf16, [0x7f80, 0x7f7f, 0x7f80, 0x7f7f, 0x7f80, 0x7f80, 0x7f80, 0x7f7f],
      [0x7f7f; 8];
    // an infinity
    f32, 0x7f800000 => f8e5m2, [0x7c; 8],
      [0x7b; 8];
    // an infinity, negative
    f32, 0xff800000 => f8e4m3, [0xff; 8],
      [0xfe; 8];
    // the same
    f32, 0xff800000 => f4e2m1, [0xf; 8];
    // a NaN with a payload
    f32, 0xffc12345 => f16, [0xfe09; 8];
    // the same
    f32, 0xffc12345 => f6e3m2, [0x00; 8];
    // -0
    f32, 0x80000000 => f6e3m2, [0x20; 8];
    // just above a tie
    f64, 0x3ff0020000001000 => f16,
      [0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c01, 0x3c01, 0x3c01, 0x3c01];
    // just below a tie
    f64, 0x3ff001fffffff000 => f16,
      [0x3c01, 0x3c00, 0x3c01, 0x3c00, 0x3c00, 0x3c00, 0x3c00, 0x3c01];
    // a tie
    f64, 0x3ff0100000000000 => bf16,
      [0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f81, 0x3f80, 0x3f80, 0x3f81];
    // the smallest f64
    f64, 0x0000000000000001 => f16,
      [0x0001, 0x0000, 0x0001, 0x0000, 0x0000, 0x0000, 0x0000, 0x0001];
    // beyond every f32
    f64, 0xfe37e43c8800759c => bf16,
      [0xff80, 0xff7f, 0xff7f, 0xff80, 0xff80, 0xff80, 0xff80, 0xff7f],
      [0xff7f; 8];
    // an infinity
    f64, 0x7ff0000000000000 => f8e4m3, [0x7f; 8],
      [0x7e; 8];
    // a NaN with a payload
    f64, 0xfff8040000000001 => f16, [0xfe01; 8];
  }
}

/// Every length from 0 to 67 at every offset from 0 to 15: the elements, and their neighbors.
#[inline(never)]
fn check_lengths<S: Pattern, T: Pattern>(x: S) {
  let source = [x; 84];
  let (one, expected) = (
    T::ONE.bits(),
    T::round_from(x, RoundingMode::HalfEven).bits(),
  );
  assert!(one != expected);
  let (lengths, offsets) = if tier().is_miri() { (18, 2) } else { (68, 16) };
  for length in 0..lengths {
    for offset in 0..offsets {
      let range = offset..offset + length;
      let mut target = [T::ONE; 84];
      target[range.clone()].cast_from_slice(&source[range.clone()]);
      for (index, y) in target.iter().enumerate() {
        let want = if range.contains(&index) {
          expected
        } else {
          one
        };
        assert_eq!(y.bits(), want, "element {index} of {range:?}");
      }
    }
  }
}

#[test]
fn every_length_and_offset() {
  check_lengths::<f32, bf16>(-2.5);
  check_lengths::<f32, f8e4m3>(-2.5);
  check_lengths::<f16, f32>(f16::NEG_ONE);
  check_lengths::<bf16, f64>(bf16::NEG_ONE);
  check_lengths::<f64, f16>(-2.5);
  check_lengths::<f64, f32>(-2.5);
  check_lengths::<f80, f16>(f80::NEG_ONE);
}

#[test]
fn unequal_lengths_panic_before_a_write() {
  let source = [1.0f32; 4];
  type Method = fn(&mut [bf16], &[f32]);
  let methods: [Method; 3] = [
    |target, source| target.cast_from_slice(source),
    |target, source| target.round_from_slice(source, RoundingMode::Up),
    |target, source| target.saturating_from_slice(source, RoundingMode::Up),
  ];
  for method in methods {
    for (to, from) in [(3, 4), (4, 3), (0, 1), (1, 0)] {
      let mut target = [bf16::ZERO; 4];
      let call = AssertUnwindSafe(|| method(&mut target[..to], &source[..from]));
      let payload = catch_unwind(call).expect_err("a panic");
      assert_eq!(
        payload.downcast_ref::<&'static str>(),
        Some(&"the source and the target slice have different lengths")
      );
      assert!(target.iter().all(|x| x.to_bits() == 0));
    }
  }
  const UNEQUAL: &str = "the source and the target slice have different lengths";
  let (mut to, from, up) = ([bf16::ZERO; 3], [1.0f32; 4], RoundingMode::Up);
  panics_here!(to.cast_from_slice(&from), UNEQUAL);
  panics_here!(to.round_from_slice(&from, up), UNEQUAL);
  panics_here!(to.saturating_from_slice(&from, up), UNEQUAL);
}

/// Elements in other storages than the default one.
#[test]
fn other_storages() {
  let bits: Vec<u128> = (0..1 << 16).step_by(509).collect();
  check::<Float<U5, U10, Ieee, [u8; 2]>, f32>(&bits, &F16, &F32, 1);
  check::<Float<U5, U10, Ieee, u32>, bf16>(&bits, &F16, &BF16, 1);
  check::<bf16, Float<U5, U10, Ieee, [u16; 1]>>(&bits, &BF16, &F16, 1);
  check::<bf16, Float<U2, U3, FiniteOnly, u16>>(&bits, &BF16, &F6E2M3, 1);
}
