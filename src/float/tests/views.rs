//! Tests for the views of slices and `Vec`s of bits as floats and back: the place, the length and
//! the capacity, each element in both directions, constants, and which formats have them.

use core::marker::PhantomData;

use std::vec::Vec;
use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{StoragePattern, small_encodings, wide_patterns};
use crate::{
  BinaryFloat, BinaryFormat, FillsRepr, FiniteOnly, Float, FloatLayout, Ieee, NanOnly, X87,
  aliases::{bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f16, f80, f128},
  bigint::tier,
  view::Transparent,
};

/// `f80` in ten bytes, which it fills.
type Packed80 = Float<U15, U64, X87, [u8; 10]>;

/// The storages of floats, read one by one.
fn bits_of<E, M, C, R>(floats: &[Float<E, M, C, R>]) -> Vec<R>
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  floats.iter().map(BinaryFloat::to_bits).collect()
}

/// The floats of storages, made one by one.
fn floats_of<E, M, C, R>(bits: &[R]) -> Vec<Float<E, M, C, R>>
where
  (E, M, C): FloatLayout<R>,
  R: StoragePattern,
{
  bits
    .iter()
    .map(|&bits| <Float<E, M, C, R> as BinaryFloat>::from_bits(bits))
    .collect()
}

/// Checks every view of a slice. A view moves nothing and changes nothing: it has the place and the
/// length of the slice, and at each index the float of the storage there.
#[inline(never)]
fn check_views<E, M, C, R>(bits: &[R])
where
  (E, M, C): FloatLayout<R>,
  <(E, M, C) as BinaryFormat>::Bits: FillsRepr<R>,
  R: StoragePattern,
{
  let len = bits.len();
  let mut reversed = bits.to_vec();
  reversed.reverse();

  let floats = Float::<E, M, C, R>::from_bits_slice(bits);
  assert_eq!(floats.len(), len);
  assert_eq!(floats.as_ptr().cast::<R>(), bits.as_ptr());
  assert_eq!(bits_of(floats), bits);
  let back = Float::<E, M, C, R>::as_bits_slice(floats);
  assert_eq!(back.as_ptr(), bits.as_ptr());
  assert_eq!(back, bits);

  // Through a mutable view, a write at every index, which the other side then has.
  let mut storages = bits.to_vec();
  let place = storages.as_ptr();
  let view = Float::<E, M, C, R>::from_bits_slice_mut(&mut storages);
  assert_eq!(view.len(), len);
  assert_eq!(view.as_ptr().cast::<R>(), place);
  view.reverse();
  assert_eq!(storages, reversed);

  let mut floats = floats_of::<E, M, C, R>(bits);
  let place = floats.as_ptr().cast::<R>();
  let view = Float::<E, M, C, R>::as_bits_slice_mut(&mut floats);
  assert_eq!(view.len(), len);
  assert_eq!(view.as_ptr(), place);
  view.reverse();
  assert_eq!(bits_of(&floats), reversed);

  #[cfg(any(feature = "std", feature = "alloc"))]
  check_vec_views::<E, M, C, R>(bits);
}

/// Checks that both conversions of a `Vec` keep its place, its length and its capacity, and that
/// the result grows and is freed as any other.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(never)]
fn check_vec_views<E, M, C, R>(bits: &[R])
where
  (E, M, C): FloatLayout<R>,
  <(E, M, C) as BinaryFormat>::Bits: FillsRepr<R>,
  R: StoragePattern,
{
  let len = bits.len();
  let mut storages = Vec::with_capacity(len + 3);
  storages.extend_from_slice(bits);
  let place = storages.as_ptr();
  let capacity = storages.capacity();

  let mut floats = Float::<E, M, C, R>::from_bits_vec(storages);
  assert_eq!(floats.as_ptr().cast::<R>(), place);
  assert_eq!((floats.len(), floats.capacity()), (len, capacity));
  assert_eq!(bits_of(&floats), bits);

  // One more, within the capacity.
  let one = Float::<E, M, C, R>::ONE;
  floats.push(one);
  let mut storages = Float::<E, M, C, R>::into_bits_vec(floats);
  assert_eq!(storages.as_ptr(), place);
  assert_eq!(storages.capacity(), capacity);
  assert_eq!(storages.pop(), Some(BinaryFloat::to_bits(&one)));
  assert_eq!(storages, bits);

  // A new allocation, which frees the old one with the layout of the storages.
  storages.reserve_exact(capacity + 1);
  assert_eq!(storages, bits);

  let empty = Float::<E, M, C, R>::from_bits_vec(Vec::new());
  assert_eq!((empty.len(), empty.capacity()), (0, 0));
  assert!(Float::<E, M, C, R>::into_bits_vec(empty).is_empty());
}

/// Checks the views of a format in several storages: of all `patterns`, of one and of none.
macro_rules! check_storages {
  ($e:ty, $m:ty, $c:ty: $patterns:expr => $($repr:ty),+) => {{
    let patterns: &[u128] = $patterns;
    $(
      let bits: Vec<$repr> =
        patterns.iter().map(|&it| <$repr as StoragePattern>::from_u128(it)).collect();
      check_views::<$e, $m, $c, $repr>(&bits);
      check_views::<$e, $m, $c, $repr>(&bits[..1]);
      check_views::<$e, $m, $c, $repr>(&[]);
    )+
  }};
}

/// The patterns of a wide format, fewer under Miri.
fn thinned(bits: u32) -> Vec<u128> {
  let step = if tier().is_miri() { 23 } else { 1 };
  wide_patterns(bits).into_iter().step_by(step).collect()
}

#[test]
fn views_of_formats_of_16_bits() {
  let patterns = small_encodings(16);
  check_storages!(U5, U10, Ieee: &patterns => u16, [u8; 2], [u16; 1]);
  check_storages!(U8, U7, Ieee: &patterns => u16, [u8; 2], [u16; 1]);
}

#[test]
fn views_of_formats_of_8_bits() {
  let patterns = small_encodings(8);
  check_storages!(U4, U3, NanOnly: &patterns => u8, [u8; 1]);
  check_storages!(U5, U2, Ieee: &patterns => u8, [u8; 1]);
}

#[test]
fn views_of_f80() {
  check_storages!(U15, U64, X87: &thinned(80) => [u8; 10], [u16; 5]);
}

#[test]
fn views_of_f128() {
  check_storages!(
    U15, U112, Ieee: &thinned(128) => u128, [u8; 16], [u16; 8], [u32; 4], [u64; 2], [u128; 1]
  );
}

const HALF_BITS: [u16; 4] = [0x3c00, 0xbc00, 0x8000, 0x7c00];
const HALVES: &[f16] = f16::from_bits_slice(&HALF_BITS);
const HALF_BITS_AGAIN: &[u16] = f16::as_bits_slice(HALVES);
const WRITTEN: ([u16; 2], [f8e5m2; 2]) = {
  let mut bits = [0x3c00, 0x0000];
  f16::from_bits_slice_mut(&mut bits)[1] = f16::NEG_ONE;
  let mut floats = [f8e5m2::ONE; 2];
  f8e5m2::as_bits_slice_mut(&mut floats)[0] = 0x7c;
  (bits, floats)
};

/// The compiler's interpreter runs the four views of slices in every build, and the values are
/// those of the standards: 1, -1, -0 and the infinity.
#[test]
fn the_views_run_in_constants() {
  assert!(HALVES[0] == f16::ONE && HALVES[1] == f16::NEG_ONE);
  assert!(HALVES[2].is_zero() && HALVES[2].is_sign_negative() && HALVES[3].is_infinite());
  assert_eq!(HALF_BITS_AGAIN, HALF_BITS);
  let (bits, floats) = WRITTEN;
  assert_eq!(bits, [0x3c00, 0xbc00]);
  assert!(floats[0].is_infinite() && floats[1] == f8e5m2::ONE);

  // The least significant byte of a storage of bytes comes first.
  let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
  let packed = Packed80::from_bits_slice(core::slice::from_ref(&one));
  assert!(packed[0] == Packed80::ONE);
}

/// Autoref probe for `Transparent`: a type that implements it finds the method of `HasViews`, and
/// any other type that of `HasNone`.
struct Probe<T>(PhantomData<T>);

trait HasViews {
  fn has_views(&self) -> bool;
}

impl<T: Transparent> HasViews for Probe<T> {
  fn has_views(&self) -> bool {
    true
  }
}

trait HasNone {
  fn has_views(&self) -> bool;
}

impl<T> HasNone for &Probe<T> {
  fn has_views(&self) -> bool {
    false
  }
}

macro_rules! has_views {
  ($($type:ty),+) => {
    [$({
      let probe = &Probe::<$type>(PhantomData);
      probe.has_views()
    }),+]
  };
}

/// A view of a format with bits to spare would let safe code set them, and no float has them set.
#[test]
fn only_formats_that_fill_their_storage_have_views() {
  assert_eq!(has_views!(f16, bf16, f8e4m3, f8e5m2), [true; 4]);
  assert_eq!(has_views!(f128, Packed80), [true; 2]);
  assert_eq!(has_views!(f80, f6e2m3, f6e3m2, f4e2m1), [false; 4]);
  // Storages with a limb or a byte to spare.
  assert_eq!(
    has_views!(
      Float<U5, U10, Ieee, u32>,
      Float<U5, U10, Ieee, [u8; 3]>,
      Float<U15, U64, X87, [u32; 3]>,
      Float<U2, U3, FiniteOnly, [u8; 1]>,
      Float<U15, U112, Ieee, [u64; 3]>
    ),
    [false; 5]
  );
}

/// The views go both ways, so a float has to cross threads wherever its storage does.
#[test]
fn floats_cross_threads() {
  fn crosses_threads<T: Send + Sync>() {}
  crosses_threads::<f16>();
  crosses_threads::<bf16>();
  crosses_threads::<f128>();
  crosses_threads::<Packed80>();
  crosses_threads::<f8e4m3>();
  crosses_threads::<f8e5m2>();
}
