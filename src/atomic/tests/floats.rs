//! Tests for atomic [`Float`], `f32` and `f64` cells across all native storages.

use core::{
  any::TypeId,
  ops::{Add, Sub},
  sync::atomic::{AtomicU16, AtomicU32, Ordering},
};

use rustc_apfloat::{Float as _, ieee};
use std::{format, thread, vec::Vec};
use typenum::{U1, U2, U3, U4, U5, U7, U8, U10};
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use typenum::{U15, U64, U112};

use crate::{
  Atomic, AtomicBf16, AtomicF4E2M1, AtomicF6E2M3, AtomicF6E3M2, AtomicF8E4M3, AtomicF8E5M2,
  AtomicF16, AtomicF32, AtomicF64, AtomicFloat, AtomicValue, BinaryFloat, FiniteOnly, Float, Ieee,
  NanOnly, aliases, bf16,
  bigint::{Tier, floats::Words, tier},
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2,
};
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use crate::{AtomicF80, AtomicF128, X87, f80};

const ALL_ORDERS: [Ordering; 5] = [
  Ordering::Relaxed,
  Ordering::Acquire,
  Ordering::Release,
  Ordering::AcqRel,
  Ordering::SeqCst,
];
const LOAD_ORDERS: [Ordering; 3] = [Ordering::Relaxed, Ordering::Acquire, Ordering::SeqCst];
const STORE_ORDERS: [Ordering; 3] = [Ordering::Relaxed, Ordering::Release, Ordering::SeqCst];

/// A float whose cell the tests write and read as a number.
trait Bits: AtomicValue + BinaryFloat + Send + Sync + 'static {
  fn of(bits: u128) -> Self;
  fn bits(self) -> u128;
}

macro_rules! impl_bits {
  ($($ty:ty, $raw:ident;)+) => {$(
    impl Bits for $ty {
      fn of(bits: u128) -> Self {
        <$ty as BinaryFloat>::from_bits(bits as $raw)
      }

      fn bits(self) -> u128 {
        u128::from(BinaryFloat::to_bits(&self))
      }
    }
  )+};
}

impl_bits! {
  aliases::f16, u16;
  bf16, u16;
  f8e4m3, u8;
  f8e5m2, u8;
  f6e2m3, u8;
  f6e3m2, u8;
  f4e2m1, u8;
  Float<U2, U3, FiniteOnly, u16>, u16;
  Float<U5, U10, Ieee, u32>, u32;
  Float<U8, U7, Ieee, u64>, u64;
  f32, u32;
  f64, u64;
}

#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
impl_bits! {
  f80, u128;
  aliases::f128, u128;
}

/// The place of a number among the numbers of its format, which has `width` bits.
fn place(bits: u128, width: u32) -> i128 {
  let sign = 1u128 << (width - 1);
  if bits & sign == 0 {
    bits as i128
  } else {
    -1 - (bits ^ sign) as i128
  }
}

/// The twenty boundary encodings of an IEEE binary format with `exp_bits` exponent bits and
/// `sig_bits` significand bits: zero, smallest and largest subnormal, smallest normal, the
/// neighbor below 1, 1, the neighbor above 1, 2, `MAX` and infinity, each with both signs.
fn boundaries_ieee(exp_bits: u32, sig_bits: u32) -> Vec<u128> {
  let total = 1 + exp_bits + sig_bits;
  let sign = 1u128 << (total - 1);
  let bias = (1u128 << (exp_bits - 1)) - 1;
  let exp_max = (1u128 << exp_bits) - 1;
  let sig_mask = (1u128 << sig_bits) - 1;
  let one = bias << sig_bits;
  let positive = [
    0,
    1,
    sig_mask,
    1u128 << sig_bits,
    one - 1,
    one,
    one + 1,
    (bias + 1) << sig_bits,
    ((exp_max - 1) << sig_bits) | sig_mask,
    exp_max << sig_bits,
  ];
  let mut out = Vec::with_capacity(positive.len() * 2);
  for p in positive {
    out.push(p);
    out.push(p | sign);
  }
  out
}

/// The twenty canonical boundary encodings of `f80`, with the explicit integer bit set on normals
/// and infinities and clear on zero and subnormals.
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
fn boundaries_f80() -> Vec<u128> {
  let sign = 1u128 << 79;
  let positive = [
    0x0000_0000_0000_0000_0000,
    0x0000_0000_0000_0000_0001,
    0x0000_7fff_ffff_ffff_ffff,
    0x0001_8000_0000_0000_0000,
    0x3ffe_ffff_ffff_ffff_ffff,
    0x3fff_8000_0000_0000_0000,
    0x3fff_8000_0000_0000_0001,
    0x4000_8000_0000_0000_0000,
    0x7ffe_ffff_ffff_ffff_ffff,
    0x7fff_8000_0000_0000_0000,
  ];
  let mut out = Vec::with_capacity(positive.len() * 2);
  for p in positive {
    out.push(p);
    out.push(p | sign);
  }
  out
}

/// Draws a canonical non-NaN pair for an IEEE or x87 format. When `near` is true, the exponent
/// field of the second operand lies within `p + 2` of the first's.
fn random_non_nan_pair(
  words: &mut Words,
  exp_bits: u32,
  sig_bits: u32,
  x87: bool,
  near: bool,
) -> (u128, u128) {
  let total = 1 + exp_bits + sig_bits;
  let mask = u128::MAX >> (128 - total);
  let exp_mask = (1u128 << exp_bits) - 1;
  let sig_mask = (1u128 << sig_bits) - 1;
  let sign_bit = 1u128 << (total - 1);
  let p = if x87 { sig_bits } else { sig_bits + 1 };

  let fix_x87 = |mut bits: u128| {
    if x87 {
      let j = 1u128 << (sig_bits - 1);
      if ((bits >> sig_bits) & exp_mask) != 0 {
        bits |= j;
      } else {
        bits &= !j;
      }
    }
    bits
  };
  let is_nan = |bits: u128| {
    if ((bits >> sig_bits) & exp_mask) != exp_mask {
      return false;
    }
    let frac_mask = if x87 {
      (1u128 << (sig_bits - 1)) - 1
    } else {
      sig_mask
    };
    (bits & frac_mask) != 0
  };
  let draw =
    |words: &mut Words| ((u128::from(words.next()) << 64) | u128::from(words.next())) & mask;

  let a = loop {
    let candidate = fix_x87(draw(words));
    if !is_nan(candidate) {
      break candidate;
    }
  };
  let exp_a = ((a >> sig_bits) & exp_mask) as i64;
  let span = i64::from(p + 2);
  let b = loop {
    let mut candidate = draw(words);
    if near {
      let delta = (words.next() % (2 * span as u64 + 1)) as i64 - span;
      let exp_b = (exp_a + delta).clamp(0, exp_mask as i64) as u128;
      candidate = (candidate & (sign_bit | sig_mask)) | (exp_b << sig_bits);
    }
    candidate = fix_x87(candidate);
    if !is_nan(candidate) {
      break candidate;
    }
  };
  (a, b)
}

#[test]
fn golden_rows() {
  #[inline(never)]
  fn check_add<T: Bits + Add<Output = T>>(cell: u128, operand: u128, expected: u128) {
    let atom = Atomic::from(T::of(cell));
    let prev = atom.fetch_add(T::of(operand), Ordering::AcqRel);
    assert_eq!(prev.bits(), cell, "fetch_add prev cell={cell:#x}");
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      expected,
      "fetch_add cell={cell:#x} operand={operand:#x}"
    );
  }

  #[inline(never)]
  fn check_sub<T: Bits + Sub<Output = T>>(cell: u128, operand: u128, expected: u128) {
    let atom = Atomic::from(T::of(cell));
    let prev = atom.fetch_sub(T::of(operand), Ordering::AcqRel);
    assert_eq!(prev.bits(), cell, "fetch_sub prev cell={cell:#x}");
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      expected,
      "fetch_sub cell={cell:#x} operand={operand:#x}"
    );
  }

  #[inline(never)]
  fn check_max<T: Bits>(cell: u128, operand: u128, expected: u128) {
    let atom = Atomic::from(T::of(cell));
    let prev = atom.fetch_max(T::of(operand), Ordering::AcqRel);
    assert_eq!(prev.bits(), cell, "fetch_max prev cell={cell:#x}");
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      expected,
      "fetch_max cell={cell:#x} operand={operand:#x}"
    );
  }

  #[inline(never)]
  fn check_min<T: Bits>(cell: u128, operand: u128, expected: u128) {
    let atom = Atomic::from(T::of(cell));
    let prev = atom.fetch_min(T::of(operand), Ordering::AcqRel);
    assert_eq!(prev.bits(), cell, "fetch_min prev cell={cell:#x}");
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      expected,
      "fetch_min cell={cell:#x} operand={operand:#x}"
    );
  }

  // `fetch_add` and `fetch_sub` golden rows.
  check_add::<aliases::f16>(0x3c00, 0x4000, 0x4200);
  check_add::<aliases::f16>(0x6800, 0x3c00, 0x6800);
  check_add::<aliases::f16>(0x6801, 0x3c00, 0x6802);
  check_add::<aliases::f16>(0x7bff, 0x4c00, 0x7c00);
  check_add::<aliases::f16>(0x8000, 0x0000, 0x0000);
  check_add::<aliases::f16>(0x8000, 0x8000, 0x8000);
  check_sub::<aliases::f16>(0x3c00, 0x3c00, 0x0000);
  check_sub::<aliases::f16>(0x7c00, 0x7c00, 0x7e00);
  check_add::<aliases::f16>(0x7c01, 0x3c00, 0x7e01);
  check_add::<aliases::f16>(0xfe05, 0x7c01, 0xfe05);
  check_sub::<aliases::f16>(0x3c00, 0xfc02, 0xfe02);
  check_add::<f8e4m3>(0x7e, 0x7e, 0x7f);
  check_sub::<f8e4m3>(0xfe, 0x7e, 0xff);
  check_add::<f8e5m2>(0x7b, 0x73, 0x7c);

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    check_add::<f80>(
      0x3fff_0000_0000_0000_0000,
      0x3fff_8000_0000_0000_0000,
      0x7fff_c000_0000_0000_0000,
    );
    check_add::<f80>(
      0x7fff_8000_0000_0000_0001,
      0x3fff_0000_0000_0000_0000,
      0x7fff_c000_0000_0000_0000,
    );
    check_sub::<aliases::f128>(
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
      0x4000_0000_0000_0000_0000_0000_0000_0000,
      0xbfff_0000_0000_0000_0000_0000_0000_0000,
    );
  }

  // `fetch_max` and `fetch_min` golden rows.
  check_max::<aliases::f16>(0x8000, 0x0000, 0x0000);
  check_max::<aliases::f16>(0x0000, 0x8000, 0x0000);
  check_min::<aliases::f16>(0x0000, 0x8000, 0x8000);
  check_min::<aliases::f16>(0x8000, 0x0000, 0x8000);
  check_max::<aliases::f16>(0x7c01, 0x3c00, 0x3c00);
  check_max::<aliases::f16>(0x3c00, 0x7e00, 0x3c00);
  check_max::<aliases::f16>(0x7c01, 0xfe05, 0x7e01);
  check_min::<aliases::f16>(0xfe05, 0x7c01, 0xfe05);
  check_max::<aliases::f16>(0xbc00, 0xc000, 0xbc00);
  check_min::<aliases::f16>(0x3c00, 0x8001, 0x8001);
  check_max::<aliases::f16>(0x7bff, 0x7c00, 0x7c00);
  check_max::<f6e2m3>(0x3f, 0x01, 0x01);
  check_min::<f6e2m3>(0x1f, 0x20, 0x20);

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    check_max::<f80>(
      0x0000_8000_0000_0000_0000,
      0x0001_8000_0000_0000_0000,
      0x0000_8000_0000_0000_0000,
    );
    check_max::<f80>(
      0x3fff_0000_0000_0000_0000,
      0x3fff_8000_0000_0000_0000,
      0x3fff_8000_0000_0000_0000,
    );
    check_min::<f80>(
      0x3fff_0000_0000_0000_0000,
      0x7fff_8000_0000_0000_0001,
      0x7fff_c000_0000_0000_0000,
    );
  }
}

#[inline]
fn check_sum_pair<T, A>(a: u128, b: u128, native: bool)
where
  T: Bits + Add<Output = T> + Sub<Output = T>,
  A: rustc_apfloat::Float,
{
  let (xa, xb) = (T::of(a), T::of(b));
  let (ap_a, ap_b) = (A::from_bits(a), A::from_bits(b));

  let exp_add = (ap_a + ap_b).value;
  let atom = Atomic::from(xa);
  let prev = atom.fetch_add(xb, Ordering::AcqRel);
  assert_eq!(prev.bits(), a);
  let got = atom.load(Ordering::Relaxed);
  if native && exp_add.is_nan() {
    assert!(got.is_nan(), "add a={a:#x} b={b:#x}");
  } else {
    assert_eq!(got.bits(), exp_add.to_bits(), "add a={a:#x} b={b:#x}");
  }

  let exp_sub = (ap_a - ap_b).value;
  let atom = Atomic::from(xa);
  let prev = atom.fetch_sub(xb, Ordering::AcqRel);
  assert_eq!(prev.bits(), a);
  let got = atom.load(Ordering::Relaxed);
  if native && exp_sub.is_nan() {
    assert!(got.is_nan(), "sub a={a:#x} b={b:#x}");
  } else {
    assert_eq!(got.bits(), exp_sub.to_bits(), "sub a={a:#x} b={b:#x}");
  }
}

#[inline(never)]
fn check_sums_8bit<T, A>(seed: u64)
where
  T: Bits + Add<Output = T> + Sub<Output = T>,
  A: rustc_apfloat::Float,
{
  match tier() {
    Tier::Miri => {
      let mut words = Words::new(seed);
      let mut checked = 0usize;
      while checked < 64 {
        let a = u128::from((words.next() & 0xff) as u8);
        let b = u128::from((words.next() & 0xff) as u8);
        if A::from_bits(a).is_nan() || A::from_bits(b).is_nan() {
          continue;
        }
        check_sum_pair::<T, A>(a, b, false);
        checked += 1;
      }
    }
    Tier::Debug | Tier::Full => {
      let stride = if tier().is_full() { 1usize } else { 5usize };
      for a in 0u128..256 {
        if A::from_bits(a).is_nan() {
          continue;
        }
        for b in 0u128..256 {
          if A::from_bits(b).is_nan() {
            continue;
          }
          let idx = (a as usize) * 256 + (b as usize);
          if idx.is_multiple_of(stride) {
            check_sum_pair::<T, A>(a, b, false);
          }
        }
      }
    }
  }
}

#[inline(never)]
fn check_sums_wide<T, A>(
  boundaries: &[u128],
  exp_bits: u32,
  sig_bits: u32,
  x87: bool,
  native: bool,
  seed: u64,
) where
  T: Bits + Add<Output = T> + Sub<Output = T>,
  A: rustc_apfloat::Float,
{
  if tier().is_miri() {
    // Representative boundary subset (+0, -0, 1, -1, MAX, +inf) under Miri.
    let subset = [
      boundaries[0],
      boundaries[1],
      boundaries[10],
      boundaries[11],
      boundaries[16],
      boundaries[18],
    ];
    for &a in &subset {
      for &b in &subset {
        check_sum_pair::<T, A>(a, b, native);
      }
    }
  } else {
    for &a in boundaries {
      for &b in boundaries {
        check_sum_pair::<T, A>(a, b, native);
      }
    }
  }

  let random_count = match tier() {
    Tier::Miri => 16usize,
    Tier::Debug => 4_096,
    Tier::Full => 1 << 18,
  };
  let mut words = Words::new(seed);
  for i in 0..random_count {
    let (a, b) = random_non_nan_pair(&mut words, exp_bits, sig_bits, x87, i.is_multiple_of(2));
    check_sum_pair::<T, A>(a, b, native);
  }
}

#[test]
fn sums() {
  check_sums_8bit::<f8e5m2, ieee::Float8E5M2>(0x5001);
  check_sums_8bit::<f8e4m3, ieee::Float8E4M3FN>(0x5002);

  let b16 = boundaries_ieee(5, 10);
  check_sums_wide::<aliases::f16, ieee::Half>(&b16, 5, 10, false, false, 0x5003);
  let bbf = boundaries_ieee(8, 7);
  check_sums_wide::<bf16, ieee::BFloat>(&bbf, 8, 7, false, false, 0x5004);
  let b32 = boundaries_ieee(8, 23);
  check_sums_wide::<f32, ieee::Single>(&b32, 8, 23, false, true, 0x5005);
  let b64 = boundaries_ieee(11, 52);
  check_sums_wide::<f64, ieee::Double>(&b64, 11, 52, false, true, 0x5006);

  // Wider storages of `f16` and `bf16` on boundary pairs.
  if !tier().is_miri() {
    for &a in &b16 {
      for &b in &b16 {
        check_sum_pair::<Float<U5, U10, Ieee, u32>, ieee::Half>(a, b, false);
      }
    }
    for &a in &bbf {
      for &b in &bbf {
        check_sum_pair::<Float<U8, U7, Ieee, u64>, ieee::BFloat>(a, b, false);
      }
    }
  }

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    let b80 = boundaries_f80();
    check_sums_wide::<f80, ieee::X87DoubleExtended>(&b80, 15, 64, true, false, 0x5007);
    let b128 = boundaries_ieee(15, 112);
    check_sums_wide::<aliases::f128, ieee::Quad>(&b128, 15, 112, false, false, 0x5008);
  }
}

#[inline]
fn check_extremum_pair<T: Bits>(a: u128, b: u128, width: u32) {
  let (xa, xb) = (T::of(a), T::of(b));
  let (pa, pb) = (place(a, width), place(b, width));
  let exp_max = if pa >= pb { a } else { b };
  let exp_min = if pa <= pb { a } else { b };

  let atom = Atomic::from(xa);
  assert_eq!(atom.fetch_max(xb, Ordering::AcqRel).bits(), a);
  assert_eq!(
    atom.load(Ordering::Relaxed).bits(),
    exp_max,
    "max a={a:#x} b={b:#x}"
  );

  let atom = Atomic::from(xa);
  assert_eq!(atom.fetch_min(xb, Ordering::AcqRel).bits(), a);
  assert_eq!(
    atom.load(Ordering::Relaxed).bits(),
    exp_min,
    "min a={a:#x} b={b:#x}"
  );
}

#[inline(never)]
fn check_extrema_small<T: Bits>(width: u32, is_nan: fn(u128) -> bool, seed: u64) {
  let count = 1u128 << width;
  let mask = count - 1;
  match tier() {
    Tier::Miri => {
      let mut words = Words::new(seed);
      let mut checked = 0usize;
      while checked < 64 {
        let a = u128::from(words.next()) & mask;
        let b = u128::from(words.next()) & mask;
        if is_nan(a) || is_nan(b) {
          continue;
        }
        check_extremum_pair::<T>(a, b, width);
        checked += 1;
      }
    }
    Tier::Debug | Tier::Full => {
      let stride = if tier().is_full() { 1usize } else { 5usize };
      for a in 0..count {
        if is_nan(a) {
          continue;
        }
        for b in 0..count {
          if is_nan(b) {
            continue;
          }
          let idx = (a as usize) * (count as usize) + (b as usize);
          if idx.is_multiple_of(stride) {
            check_extremum_pair::<T>(a, b, width);
          }
        }
      }
    }
  }
}

#[inline(never)]
fn check_extrema_wide<T: Bits>(
  boundaries: &[u128],
  exp_bits: u32,
  sig_bits: u32,
  x87: bool,
  seed: u64,
) {
  let width = 1 + exp_bits + sig_bits;
  if tier().is_miri() {
    let subset = [
      boundaries[0],
      boundaries[1],
      boundaries[10],
      boundaries[11],
      boundaries[16],
      boundaries[18],
    ];
    for &a in &subset {
      for &b in &subset {
        check_extremum_pair::<T>(a, b, width);
      }
    }
  } else {
    for &a in boundaries {
      for &b in boundaries {
        check_extremum_pair::<T>(a, b, width);
      }
    }
  }

  let random_count = match tier() {
    Tier::Miri => 16usize,
    Tier::Debug => 4_096,
    Tier::Full => 1 << 18,
  };
  let mut words = Words::new(seed);
  for i in 0..random_count {
    let (a, b) = random_non_nan_pair(&mut words, exp_bits, sig_bits, x87, i.is_multiple_of(2));
    check_extremum_pair::<T>(a, b, width);
  }
}

#[test]
fn extrema() {
  check_extrema_small::<f8e5m2>(8, |b| (b & 0x7f) > 0x7c, 0x6001);
  check_extrema_small::<f8e4m3>(8, |b| (b & 0x7f) == 0x7f, 0x6002);
  check_extrema_small::<f6e2m3>(6, |_| false, 0x6003);
  check_extrema_small::<f6e3m2>(6, |_| false, 0x6004);
  check_extrema_small::<f4e2m1>(4, |_| false, 0x6005);
  check_extrema_small::<Float<U2, U3, FiniteOnly, u16>>(6, |_| false, 0x6006);

  let b16 = boundaries_ieee(5, 10);
  check_extrema_wide::<aliases::f16>(&b16, 5, 10, false, 0x6007);
  let bbf = boundaries_ieee(8, 7);
  check_extrema_wide::<bf16>(&bbf, 8, 7, false, 0x6008);
  let b32 = boundaries_ieee(8, 23);
  check_extrema_wide::<f32>(&b32, 8, 23, false, 0x6009);
  let b64 = boundaries_ieee(11, 52);
  check_extrema_wide::<f64>(&b64, 11, 52, false, 0x600a);

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    let b80 = boundaries_f80();
    check_extrema_wide::<f80>(&b80, 15, 64, true, 0x600b);
    let b128 = boundaries_ieee(15, 112);
    check_extrema_wide::<aliases::f128>(&b128, 15, 112, false, 0x600c);
  }
}

#[test]
fn a_nan_gives_way() {
  #[inline(never)]
  fn check_format<T: Bits>(is_nan: fn(u128) -> bool) {
    let stride = if tier().is_miri() { 41usize } else { 1usize };
    let nans: Vec<u128> = (0u128..256).filter(|&b| is_nan(b)).collect();
    let nums: Vec<u128> = (0u128..256).filter(|&b| !is_nan(b)).collect();
    let mut idx = 0usize;
    for &nan in &nans {
      for &num in &nums {
        if idx.is_multiple_of(stride) {
          let (x_nan, x_num) = (T::of(nan), T::of(num));

          let atom = Atomic::from(x_nan);
          assert_eq!(atom.fetch_max(x_num, Ordering::AcqRel).bits(), nan);
          assert_eq!(atom.load(Ordering::Relaxed).bits(), num);

          let atom = Atomic::from(x_nan);
          assert_eq!(atom.fetch_min(x_num, Ordering::AcqRel).bits(), nan);
          assert_eq!(atom.load(Ordering::Relaxed).bits(), num);

          let atom = Atomic::from(x_num);
          assert_eq!(atom.fetch_max(x_nan, Ordering::AcqRel).bits(), num);
          assert_eq!(atom.load(Ordering::Relaxed).bits(), num);

          let atom = Atomic::from(x_num);
          assert_eq!(atom.fetch_min(x_nan, Ordering::AcqRel).bits(), num);
          assert_eq!(atom.load(Ordering::Relaxed).bits(), num);
        }
        idx += 1;
      }
    }
  }

  check_format::<f8e5m2>(|b| (b & 0x7f) > 0x7c);
  check_format::<f8e4m3>(|b| (b & 0x7f) == 0x7f);
}

#[inline(never)]
fn check_signs_patterns<T: Bits>(width: u32, patterns: &[u128]) {
  let sign = 1u128 << (width - 1);
  for &bits in patterns {
    let atom = Atomic::from(T::of(bits));
    assert_eq!(atom.fetch_neg(Ordering::AcqRel).bits(), bits);
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      bits ^ sign,
      "fetch_neg width={width} bits={bits:#x}"
    );

    let atom = Atomic::from(T::of(bits));
    assert_eq!(atom.fetch_abs(Ordering::AcqRel).bits(), bits);
    assert_eq!(
      atom.load(Ordering::Relaxed).bits(),
      bits & !sign,
      "fetch_abs width={width} bits={bits:#x}"
    );
  }
}

#[inline(never)]
fn check_signs_small<T: Bits>(width: u32) {
  let sign = 1u128 << (width - 1);
  let mask = (1u128 << width) - 1;
  if tier().is_miri() {
    check_signs_patterns::<T>(width, &[0, 1, sign - 1, sign, sign + 1, mask]);
  } else {
    for bits in 0..=mask {
      let atom = Atomic::from(T::of(bits));
      assert_eq!(atom.fetch_neg(Ordering::AcqRel).bits(), bits);
      assert_eq!(atom.load(Ordering::Relaxed).bits(), bits ^ sign);

      let atom = Atomic::from(T::of(bits));
      assert_eq!(atom.fetch_abs(Ordering::AcqRel).bits(), bits);
      assert_eq!(atom.load(Ordering::Relaxed).bits(), bits & !sign);
    }
  }
}

#[test]
fn signs() {
  check_signs_small::<f4e2m1>(4);
  check_signs_small::<f6e2m3>(6);
  check_signs_small::<f6e3m2>(6);
  check_signs_small::<f8e4m3>(8);
  check_signs_small::<f8e5m2>(8);
  check_signs_small::<aliases::f16>(16);
  check_signs_small::<bf16>(16);
  check_signs_small::<Float<U2, U3, FiniteOnly, u16>>(6);
  check_signs_small::<Float<U5, U10, Ieee, u32>>(16);
  check_signs_small::<Float<U8, U7, Ieee, u64>>(16);

  if tier().is_miri() {
    let miri_pats = |width: u32| {
      let sign = 1u128 << (width - 1);
      let mask = u128::MAX >> (128 - width);
      [0, 1, sign - 1, sign, sign + 1, mask]
    };
    check_signs_patterns::<f32>(32, &miri_pats(32));
    check_signs_patterns::<f64>(64, &miri_pats(64));
    #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
    {
      check_signs_patterns::<f80>(80, &miri_pats(80));
      check_signs_patterns::<aliases::f128>(128, &miri_pats(128));
    }
  } else {
    let mut p32 = boundaries_ieee(8, 23);
    p32.extend([
      0x7f80_0001,
      0xff80_0001,
      0x7fc0_0000,
      0xffc0_0000,
      0x7fff_ffff,
      0xffff_ffff,
    ]);
    check_signs_patterns::<f32>(32, &p32);

    let mut p64 = boundaries_ieee(11, 52);
    p64.extend([
      0x7ff0_0000_0000_0001,
      0xfff0_0000_0000_0001,
      0x7ff8_0000_0000_0000,
      0xfff8_0000_0000_0000,
      0x7fff_ffff_ffff_ffff,
      0xffff_ffff_ffff_ffff,
    ]);
    check_signs_patterns::<f64>(64, &p64);

    #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
    {
      let mut p80 = boundaries_f80();
      p80.extend([
        0x7fff_8000_0000_0000_0001,
        0xffff_8000_0000_0000_0001,
        0x7fff_c000_0000_0000_0000,
        0xffff_c000_0000_0000_0000,
        0x7fff_ffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff_ffff,
        0x3fff_0000_0000_0000_0000,
        0xbfff_0000_0000_0000_0000,
        0x0000_8000_0000_0000_0000,
        0x8000_8000_0000_0000_0000,
      ]);
      check_signs_patterns::<f80>(80, &p80);

      let mut p128 = boundaries_ieee(15, 112);
      p128.extend([
        0x7fff_0000_0000_0000_0000_0000_0000_0001,
        0xffff_0000_0000_0000_0000_0000_0000_0001,
        0x7fff_8000_0000_0000_0000_0000_0000_0000,
        0xffff_8000_0000_0000_0000_0000_0000_0000,
        0x7fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
        0xffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff,
      ]);
      check_signs_patterns::<aliases::f128>(128, &p128);
    }
  }
}

#[test]
fn exchanges_compare_bits() {
  // `+0` vs `-0` in `f16`.
  let zero = AtomicF16::new(aliases::f16::ZERO);
  assert_eq!(
    zero
      .compare_exchange(
        aliases::f16::NEG_ZERO,
        aliases::f16::ONE,
        Ordering::AcqRel,
        Ordering::Acquire,
      )
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x0000)
  );
  assert_eq!(
    zero
      .compare_exchange_weak(
        aliases::f16::NEG_ZERO,
        aliases::f16::ONE,
        Ordering::AcqRel,
        Ordering::Acquire,
      )
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x0000)
  );
  assert_eq!(
    zero
      .compare_exchange(
        aliases::f16::ZERO,
        aliases::f16::ONE,
        Ordering::AcqRel,
        Ordering::Acquire,
      )
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(0x0000)
  );
  assert_eq!(zero.load(Ordering::Relaxed).bits(), 0x3c00);

  zero.store(aliases::f16::ZERO, Ordering::Relaxed);
  loop {
    match zero.compare_exchange_weak(
      aliases::f16::ZERO,
      aliases::f16::ONE,
      Ordering::AcqRel,
      Ordering::Acquire,
    ) {
      Ok(prev) => {
        assert_eq!(prev.bits(), 0x0000);
        break;
      }
      Err(actual) => assert_eq!(actual.bits(), 0x0000),
    }
  }
  assert_eq!(zero.load(Ordering::Relaxed).bits(), 0x3c00);

  // NaN payload `0x7e05` vs `0x7e00` in `f16`.
  let nan5 = aliases::f16::from_bits(0x7e05);
  let nan0 = aliases::f16::from_bits(0x7e00);
  let cell = AtomicF16::new(nan5);
  assert_eq!(
    cell
      .compare_exchange(nan0, aliases::f16::ONE, Ordering::AcqRel, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x7e05)
  );
  assert_eq!(
    cell
      .compare_exchange_weak(nan0, aliases::f16::ONE, Ordering::AcqRel, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x7e05)
  );
  assert_eq!(
    cell
      .compare_exchange(nan5, aliases::f16::ONE, Ordering::AcqRel, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(0x7e05)
  );
  assert_eq!(cell.load(Ordering::Relaxed).bits(), 0x3c00);

  cell.store(nan5, Ordering::Relaxed);
  loop {
    match cell.compare_exchange_weak(nan5, aliases::f16::ONE, Ordering::AcqRel, Ordering::Acquire) {
      Ok(prev) => {
        assert_eq!(prev.bits(), 0x7e05);
        break;
      }
      Err(actual) => assert_eq!(actual.bits(), 0x7e05),
    }
  }
  assert_eq!(cell.load(Ordering::Relaxed).bits(), 0x3c00);

  // `+0` vs `-0` and NaN payloads in `f32`.
  let z32 = AtomicF32::new(0.0);
  assert_eq!(
    z32
      .compare_exchange(-0.0, 1.0, Ordering::AcqRel, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x0000_0000)
  );
  assert_eq!(
    z32
      .compare_exchange(0.0, 1.0, Ordering::AcqRel, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(0x0000_0000)
  );
  let n32 = AtomicF32::new(f32::from_bits(0x7fc0_0005));
  assert_eq!(
    n32
      .compare_exchange(
        f32::from_bits(0x7fc0_0000),
        1.0,
        Ordering::AcqRel,
        Ordering::Acquire,
      )
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(0x7fc0_0005)
  );
  assert_eq!(
    n32
      .compare_exchange(
        f32::from_bits(0x7fc0_0005),
        1.0,
        Ordering::AcqRel,
        Ordering::Acquire,
      )
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(0x7fc0_0005)
  );
}

#[inline(never)]
fn check_basic_common<T: Bits>(
  new: fn(T) -> Atomic<T>,
  into_inner: fn(Atomic<T>) -> T,
  as_ptr: fn(&Atomic<T>) -> *mut T,
  always_lock_free: fn() -> bool,
  expect_lock_free: Option<bool>,
  a_bits: u128,
  b_bits: u128,
  c_bits: u128,
) {
  if let Some(expected) = expect_lock_free {
    assert_eq!(Atomic::<T>::is_lock_free(), expected);
    assert_eq!(always_lock_free(), expected);
  }
  let (a, b, c) = (T::of(a_bits), T::of(b_bits), T::of(c_bits));
  let atom = new(a);
  assert_eq!(as_ptr(&atom) as usize, core::ptr::from_ref(&atom) as usize);
  assert_eq!(atom.load(Ordering::SeqCst).bits(), a_bits);

  atom.store(b, Ordering::SeqCst);
  assert_eq!(atom.load(Ordering::Acquire).bits(), b_bits);

  assert_eq!(atom.swap(c, Ordering::AcqRel).bits(), b_bits);
  assert_eq!(atom.load(Ordering::Relaxed).bits(), c_bits);

  assert_eq!(
    atom
      .compare_exchange(a, b, Ordering::SeqCst, Ordering::Acquire)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(c_bits)
  );
  assert_eq!(
    atom
      .compare_exchange(c, a, Ordering::AcqRel, Ordering::Relaxed)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(c_bits)
  );
  assert_eq!(atom.load(Ordering::Relaxed).bits(), a_bits);

  assert_eq!(
    atom
      .compare_exchange_weak(b, c, Ordering::SeqCst, Ordering::Relaxed)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(a_bits)
  );
  loop {
    match atom.compare_exchange_weak(a, b, Ordering::AcqRel, Ordering::Acquire) {
      Ok(prev) => {
        assert_eq!(prev.bits(), a_bits);
        break;
      }
      Err(actual) => assert_eq!(actual.bits(), a_bits),
    }
  }
  assert_eq!(atom.load(Ordering::Relaxed).bits(), b_bits);

  assert_eq!(
    atom
      .try_update(Ordering::SeqCst, Ordering::Acquire, |_| None)
      .map(Bits::bits)
      .map_err(Bits::bits),
    Err(b_bits)
  );
  assert_eq!(atom.load(Ordering::Relaxed).bits(), b_bits);
  let mut calls = 0usize;
  assert_eq!(
    atom
      .try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
        calls += 1;
        assert_eq!(cur.bits(), b_bits);
        Some(c)
      })
      .map(Bits::bits)
      .map_err(Bits::bits),
    Ok(b_bits)
  );
  assert!(calls >= 1);
  assert_eq!(atom.load(Ordering::Relaxed).bits(), c_bits);

  assert_eq!(
    atom
      .update(Ordering::SeqCst, Ordering::Relaxed, |_| a)
      .bits(),
    c_bits
  );
  assert_eq!(into_inner(atom).bits(), a_bits);

  let from_val = Atomic::from(b);
  assert_eq!(from_val.load(Ordering::Relaxed).bits(), b_bits);
  let default_val = Atomic::<T>::default();
  assert_eq!(default_val.load(Ordering::Relaxed).bits(), 0);

  for order in LOAD_ORDERS {
    let _ = from_val.load(order);
  }
  for order in STORE_ORDERS {
    from_val.store(a, order);
  }
  for order in ALL_ORDERS {
    let _ = from_val.swap(b, order);
    let _ = from_val.fetch_max(c, order);
    let _ = from_val.fetch_min(a, order);
    let _ = from_val.fetch_neg(order);
    let _ = from_val.fetch_abs(order);
  }
  for success in ALL_ORDERS {
    for failure in LOAD_ORDERS {
      from_val.store(a, Ordering::Relaxed);
      assert_eq!(
        from_val
          .compare_exchange(a, b, success, failure)
          .map(Bits::bits)
          .map_err(Bits::bits),
        Ok(a_bits)
      );
      assert_eq!(
        from_val
          .compare_exchange(a, c, success, failure)
          .map(Bits::bits)
          .map_err(Bits::bits),
        Err(b_bits)
      );
      from_val.store(a, Ordering::Relaxed);
      loop {
        if let Ok(prev) = from_val.compare_exchange_weak(a, b, success, failure) {
          assert_eq!(prev.bits(), a_bits);
          break;
        }
      }
    }
  }
}

#[inline(never)]
fn check_basic_arith<T: Bits + Add<Output = T> + Sub<Output = T>>(a_bits: u128, b_bits: u128) {
  let (a, b) = (T::of(a_bits), T::of(b_bits));
  let atom = Atomic::from(a);
  for order in ALL_ORDERS {
    let _ = atom.fetch_add(b, order);
    let _ = atom.fetch_sub(b, order);
  }
}

#[test]
fn basics() {
  macro_rules! check_finite {
    ($fn_name:ident, $ty:ty, $a:expr, $b:expr, $c:expr) => {
      #[inline(never)]
      fn $fn_name() {
        check_basic_common::<$ty>(
          Atomic::<$ty>::new,
          Atomic::<$ty>::into_inner,
          Atomic::<$ty>::as_ptr,
          Atomic::<$ty>::is_always_lock_free,
          Some(true),
          $a,
          $b,
          $c,
        );
      }
      $fn_name();
    };
  }

  macro_rules! check_arith {
    ($fn_name:ident, $ty:ty, $lock_free:expr, $a:expr, $b:expr, $c:expr) => {
      #[inline(never)]
      fn $fn_name() {
        check_basic_common::<$ty>(
          Atomic::<$ty>::new,
          Atomic::<$ty>::into_inner,
          Atomic::<$ty>::as_ptr,
          Atomic::<$ty>::is_always_lock_free,
          $lock_free,
          $a,
          $b,
          $c,
        );
        check_basic_arith::<$ty>($a, $b);
      }
      $fn_name();
    };
  }

  check_arith!(b_f16, aliases::f16, Some(true), 0x0000, 0x3c00, 0xc000);
  check_arith!(b_bf16, bf16, Some(true), 0x0000, 0x3f80, 0xc000);
  check_arith!(b_f8e4m3, f8e4m3, Some(true), 0x00, 0x38, 0xc0);
  check_arith!(b_f8e5m2, f8e5m2, Some(true), 0x00, 0x3c, 0xc0);
  check_finite!(b_f6e2m3, f6e2m3, 0x00, 0x08, 0x30);
  check_finite!(b_f6e3m2, f6e3m2, 0x00, 0x0c, 0x30);
  check_finite!(b_f4e2m1, f4e2m1, 0x00, 0x02, 0x0c);
  check_finite!(
    b_f6e2m3_u16,
    Float<U2, U3, FiniteOnly, u16>,
    0x0000,
    0x0008,
    0x0030
  );
  check_arith!(
    b_f16_u32,
    Float<U5, U10, Ieee, u32>,
    Some(true),
    0x0000,
    0x3c00,
    0xc000
  );
  check_arith!(
    b_bf16_u64,
    Float<U8, U7, Ieee, u64>,
    Some(true),
    0x0000,
    0x3f80,
    0xc000
  );
  check_arith!(
    b_f32,
    f32,
    Some(true),
    0x0000_0000,
    0x3f80_0000,
    0xc000_0000
  );
  check_arith!(
    b_f64,
    f64,
    Some(true),
    0x0000_0000_0000_0000,
    0x3ff0_0000_0000_0000,
    0xc000_0000_0000_0000
  );

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    assert_eq!(
      AtomicF80::is_lock_free(),
      portable_atomic::AtomicU128::is_lock_free()
    );
    assert_eq!(
      AtomicF80::is_always_lock_free(),
      portable_atomic::AtomicU128::is_always_lock_free()
    );
    assert_eq!(
      AtomicF128::is_lock_free(),
      portable_atomic::AtomicU128::is_lock_free()
    );
    assert_eq!(
      AtomicF128::is_always_lock_free(),
      portable_atomic::AtomicU128::is_always_lock_free()
    );
    check_arith!(
      b_f80,
      f80,
      None,
      0x0000_0000_0000_0000_0000,
      0x3fff_8000_0000_0000_0000,
      0xc000_8000_0000_0000_0000
    );
    check_arith!(
      b_f128,
      aliases::f128,
      None,
      0x0000_0000_0000_0000_0000_0000_0000_0000,
      0x3fff_0000_0000_0000_0000_0000_0000_0000,
      0xc000_0000_0000_0000_0000_0000_0000_0000
    );
  }
}

#[test]
fn bits() {
  macro_rules! check_bits_row {
    ($fn_name:ident, $atom:ty, $ty:ty, $patterns:expr) => {
      #[inline(never)]
      fn $fn_name() {
        let atom = <$atom>::new(<$ty>::of(0));
        assert_eq!(
          core::ptr::from_ref(atom.as_bits()) as usize,
          core::ptr::from_ref(&atom) as usize
        );
        for pat in $patterns {
          atom.as_bits().store(pat, Ordering::Release);
          assert_eq!(atom.load(Ordering::Acquire).bits(), u128::from(pat));

          let flipped = pat ^ 1;
          atom.store(<$ty>::of(u128::from(flipped)), Ordering::Release);
          assert_eq!(atom.as_bits().load(Ordering::Acquire), flipped);
        }
      }
      $fn_name();
    };
  }

  check_bits_row!(
    bits_f16,
    AtomicF16,
    aliases::f16,
    [
      0x0000_u16, 0x8000, 0x0001, 0x3c00, 0xbc00, 0x7bff, 0x7c00, 0x7e05
    ]
  );
  check_bits_row!(
    bits_bf16,
    AtomicBf16,
    bf16,
    [
      0x0000_u16, 0x8000, 0x0001, 0x3f80, 0xbf80, 0x7f7f, 0x7f80, 0x7fc3
    ]
  );
  check_bits_row!(
    bits_f8e4m3,
    AtomicF8E4M3,
    f8e4m3,
    [0x00_u8, 0x80, 0x01, 0x38, 0xb8, 0x7e, 0x7f, 0xff]
  );
  check_bits_row!(
    bits_f8e5m2,
    AtomicF8E5M2,
    f8e5m2,
    [0x00_u8, 0x80, 0x01, 0x3c, 0xbc, 0x7b, 0x7c, 0x7e]
  );
  check_bits_row!(
    bits_f32,
    AtomicF32,
    f32,
    [
      0x0000_0000_u32,
      0x8000_0000,
      0x0000_0001,
      0x3f80_0000,
      0xbf80_0000,
      0x7f7f_ffff,
      0x7f80_0000,
      0x7fc0_0005,
    ]
  );
  check_bits_row!(
    bits_f64,
    AtomicF64,
    f64,
    [
      0x0000_0000_0000_0000_u64,
      0x8000_0000_0000_0000,
      0x0000_0000_0000_0001,
      0x3ff0_0000_0000_0000,
      0xbff0_0000_0000_0000,
      0x7fef_ffff_ffff_ffff,
      0x7ff0_0000_0000_0000,
      0x7ff8_0000_0000_0005,
    ]
  );
}

#[test]
fn constants_and_aliases() {
  static CELL_F16: AtomicF16 = AtomicF16::new(aliases::f16::ONE);
  static CELL_F32: AtomicF32 = AtomicF32::new(1.5);
  assert_eq!(CELL_F16.load(Ordering::Relaxed).to_bits(), 0x3c00);
  assert_eq!(
    CELL_F32.load(Ordering::Relaxed).to_bits(),
    1.5_f32.to_bits()
  );

  const _: () = {
    let a = AtomicF16::new(aliases::f16::ONE);
    let _bits: &AtomicU16 = a.as_bits();
    assert!(a.into_inner().to_bits() == 0x3c00);
    assert!(AtomicF16::is_always_lock_free());

    let b = AtomicF32::new(1.5);
    let _bits: &AtomicU32 = b.as_bits();
    assert!(b.into_inner().to_bits() == 1.5_f32.to_bits());
    assert!(AtomicF32::is_always_lock_free());
  };

  assert_eq!(
    TypeId::of::<AtomicFloat<U5, U10>>(),
    TypeId::of::<Atomic<Float<U5, U10, Ieee, u16>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF16>(),
    TypeId::of::<Atomic<Float<U5, U10, Ieee, u16>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicBf16>(),
    TypeId::of::<Atomic<Float<U8, U7, Ieee, u16>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF8E4M3>(),
    TypeId::of::<Atomic<Float<U4, U3, NanOnly, u8>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF8E5M2>(),
    TypeId::of::<Atomic<Float<U5, U2, Ieee, u8>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF6E2M3>(),
    TypeId::of::<Atomic<Float<U2, U3, FiniteOnly, u8>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF6E3M2>(),
    TypeId::of::<Atomic<Float<U3, U2, FiniteOnly, u8>>>()
  );
  assert_eq!(
    TypeId::of::<AtomicF4E2M1>(),
    TypeId::of::<Atomic<Float<U2, U1, FiniteOnly, u8>>>()
  );
  assert_eq!(TypeId::of::<AtomicF32>(), TypeId::of::<Atomic<f32>>());
  assert_eq!(TypeId::of::<AtomicF64>(), TypeId::of::<Atomic<f64>>());

  assert_eq!(size_of::<AtomicF16>(), size_of::<AtomicU16>());
  assert_eq!(align_of::<AtomicF16>(), align_of::<AtomicU16>());
  assert_eq!(size_of::<AtomicF32>(), size_of::<AtomicU32>());
  assert_eq!(align_of::<AtomicF32>(), align_of::<AtomicU32>());

  #[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
  {
    assert_eq!(
      TypeId::of::<AtomicF80>(),
      TypeId::of::<Atomic<Float<U15, U64, X87, u128>>>()
    );
    assert_eq!(
      TypeId::of::<AtomicF128>(),
      TypeId::of::<Atomic<Float<U15, U112, Ieee, u128>>>()
    );

    const _: () = {
      let a = AtomicF80::new(f80::ONE);
      assert!(a.into_inner().to_bits() == f80::ONE.to_bits());
      assert!(
        AtomicF80::is_always_lock_free() == portable_atomic::AtomicU128::is_always_lock_free()
      );
    };
  }
}

#[test]
fn threads() {
  let (t16, k16) = match tier() {
    Tier::Miri => (2usize, 8usize),
    Tier::Debug => (4, 500),
    Tier::Full => (8, 256),
  };
  let sum16 = AtomicF16::new(aliases::f16::ZERO);
  thread::scope(|scope| {
    for _ in 0..t16 {
      scope.spawn(|| {
        for _ in 0..k16 {
          sum16.fetch_add(aliases::f16::ONE, Ordering::Relaxed);
        }
      });
    }
  });
  let expected16 = ieee::Half::from_u128((t16 * k16) as u128).value.to_bits();
  assert_eq!(sum16.load(Ordering::SeqCst).bits(), expected16);

  thread::scope(|scope| {
    for _ in 0..t16 {
      scope.spawn(|| {
        for _ in 0..k16 {
          sum16.fetch_sub(aliases::f16::ONE, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(sum16.load(Ordering::SeqCst).bits(), 0x0000);

  let (t, k) = match tier() {
    Tier::Miri => (2usize, 8usize),
    Tier::Debug => (4, 2_000),
    Tier::Full => (8, 100_000),
  };
  let sum32 = AtomicF32::new(0.0);
  thread::scope(|scope| {
    for _ in 0..t {
      scope.spawn(|| {
        for _ in 0..k {
          sum32.fetch_add(1.0, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(
    sum32.load(Ordering::SeqCst).to_bits(),
    ((t * k) as f32).to_bits()
  );

  thread::scope(|scope| {
    for _ in 0..t {
      scope.spawn(|| {
        for _ in 0..k {
          sum32.fetch_sub(1.0, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(sum32.load(Ordering::SeqCst).to_bits(), 0.0_f32.to_bits());

  let peak64 = AtomicF64::new(f64::NEG_INFINITY);
  thread::scope(|scope| {
    for i in 0..t {
      let peak = &peak64;
      scope.spawn(move || {
        for j in 0..k {
          peak.fetch_max((i + j * t) as f64, Ordering::Relaxed);
        }
      });
    }
  });
  assert_eq!(
    peak64.load(Ordering::SeqCst).to_bits(),
    ((t * k - 1) as f64).to_bits()
  );

  let flipped = AtomicBf16::new(bf16::ONE);
  thread::scope(|scope| {
    for _ in 0..t {
      scope.spawn(|| {
        for _ in 0..k {
          flipped.fetch_neg(Ordering::Relaxed);
        }
      });
    }
  });
  flipped.fetch_neg(Ordering::Relaxed);
  assert_eq!(flipped.load(Ordering::SeqCst).to_bits(), 0xbf80);
}

#[test]
fn native_debug() {
  assert_eq!(format!("{:?}", AtomicF32::new(1.5)), "1.5");
}

#[cfg(feature = "serde")]
#[test]
fn native_serde() {
  for value in [0.0_f32, -0.0, 1.5, -42.25, f32::MIN_POSITIVE, f32::MAX] {
    let atom = AtomicF32::new(value);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&value).unwrap());
    let back: AtomicF32 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed).to_bits(), value.to_bits());

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&value).unwrap());
    let back: AtomicF32 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed).to_bits(), value.to_bits());
  }

  for value in [0.0_f64, -0.0, 1.5, -42.25, f64::MIN_POSITIVE, f64::MAX] {
    let atom = AtomicF64::new(value);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&value).unwrap());
    let back: AtomicF64 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed).to_bits(), value.to_bits());

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&value).unwrap());
    let back: AtomicF64 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed).to_bits(), value.to_bits());
  }
}
