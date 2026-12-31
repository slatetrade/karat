// Each row of the bit table gets a test named after its `typenum` constant.
#![allow(non_snake_case)]

use core::{any::TypeId, array, cell::Cell};

use typenum::{
  Add1, Shleft, Sub1, U, U0, U1, U2, U6, U8, U9, U16, U17, U24, U32, U33, U64, U65, U128, U129,
  U192, U193, U200, U256, U320, U384, U448, U512, U768, U1024, U2047, U2048, U3600, U4095, U4096,
  U8191, U8192, U10000, U16383, U16384, U32767, U32768, U65535, U65536, U131072, Unsigned,
};

use super::{
  BitWidth, FitsBits, LimbArray, Limbs, limbs_of_words, limbs_of_words_filled,
  limbs_of_words_filled_into, limbs_of_words_into,
};
use crate::{
  Int, Uint, i192, i256, i320, i384, i448, i512, i768, i1024, i2048, i4096, u192, u256, u320, u384,
  u448, u512, u768, u1024, u2048, u4096,
};

/// Asserts that `Limbs<$bits, $limb>` is the array `$array` of `$count` limbs.
macro_rules! assert_limbs {
  ($bits:ty, $limb:ty => $array:ty, $count:ty) => {
    assert_eq!(TypeId::of::<Limbs<$bits, $limb>>(), TypeId::of::<$array>());
    assert_eq!(
      TypeId::of::<<$limb as LimbArray<$bits>>::Count>(),
      TypeId::of::<$count>()
    );
  };
}

/// Each limb type of `b` bits holds zero bits in no limbs, 1 to `b` bits in one limb, `b + 1` bits
/// in two, and `1024 * b` bits in 1024, the most that has an array.
#[test]
fn limb_array() {
  assert_limbs!(U0, u8 => [u8; 0], U0);
  assert_limbs!(U1, u8 => [u8; 1], U1);
  assert_limbs!(U8, u8 => [u8; 1], U1);
  assert_limbs!(U9, u8 => [u8; 2], U2);
  assert_limbs!(U8192, u8 => [u8; 1024], U1024);
  assert_limbs!(U0, u16 => [u16; 0], U0);
  assert_limbs!(U1, u16 => [u16; 1], U1);
  assert_limbs!(U16, u16 => [u16; 1], U1);
  assert_limbs!(U17, u16 => [u16; 2], U2);
  assert_limbs!(U16384, u16 => [u16; 1024], U1024);
  assert_limbs!(U0, u32 => [u32; 0], U0);
  assert_limbs!(U1, u32 => [u32; 1], U1);
  assert_limbs!(U32, u32 => [u32; 1], U1);
  assert_limbs!(U33, u32 => [u32; 2], U2);
  assert_limbs!(U32768, u32 => [u32; 1024], U1024);
  assert_limbs!(U0, u64 => [u64; 0], U0);
  assert_limbs!(U1, u64 => [u64; 1], U1);
  assert_limbs!(U64, u64 => [u64; 1], U1);
  assert_limbs!(U65, u64 => [u64; 2], U2);
  assert_limbs!(U65536, u64 => [u64; 1024], U1024);
  assert_limbs!(U0, u128 => [u128; 0], U0);
  assert_limbs!(U1, u128 => [u128; 1], U1);
  assert_limbs!(U128, u128 => [u128; 1], U1);
  assert_limbs!(U129, u128 => [u128; 2], U2);
  assert_limbs!(U131072, u128 => [u128; 1024], U1024);

  // The limb type defaults to `u64`.
  assert_eq!(TypeId::of::<Limbs<U200>>(), TypeId::of::<[u64; 4]>());
  assert_eq!(TypeId::of::<Limbs<U24, u8>>(), TypeId::of::<[u8; 3]>());
}

fn assert_fits<B: FitsBits<R>, R>() {}

/// Checks a row of the bit table: the constant has the value, the default storages are the natives
/// of the row and hold the width, and no smaller native holds it.
macro_rules! test_bits {
  ($($bits:ident = $value:literal => $uint:ident, $int:ident),+ $(,)?) => {$(
    #[test]
    fn $bits() {
      type Bits = typenum::consts::$bits;
      assert_eq!(<Bits as Unsigned>::U32, $value);
      assert_eq!(TypeId::of::<<Bits as BitWidth>::Unsigned>(), TypeId::of::<$uint>());
      assert_eq!(TypeId::of::<<Bits as BitWidth>::Signed>(), TypeId::of::<$int>());
      assert_fits::<Bits, $uint>();
      assert_fits::<Bits, $int>();
      // The native of half the bits, if any, would not hold the width.
      let (bits, native) = ($value, $uint::BITS);
      assert!(bits <= native && (native == 8 || bits > native / 2));
    }
  )+};
}

mod bit_width {
  use super::*;

  bit_table!(test_bits);

  /// Zero bits default to `[u64; 0]`, which holds them in no space, rather than to a native
  /// integer.
  #[test]
  fn U0() {
    type Bits = typenum::consts::U0;
    assert_eq!(<Bits as Unsigned>::U32, 0);
    assert_eq!(
      TypeId::of::<<Bits as BitWidth>::Unsigned>(),
      TypeId::of::<[u64; 0]>()
    );
    assert_eq!(
      TypeId::of::<<Bits as BitWidth>::Signed>(),
      TypeId::of::<[u64; 0]>()
    );
    assert_fits::<Bits, [u64; 0]>();
  }
}

/// Asserts that the default storages of `Bits` bits are both `[u64; N]`, the fewest 64-bit limbs
/// that hold the width.
fn assert_default_array<Bits: BitWidth + 'static, const N: usize>() {
  assert_eq!(TypeId::of::<Bits::Unsigned>(), TypeId::of::<[u64; N]>());
  assert_eq!(TypeId::of::<Bits::Signed>(), TypeId::of::<[u64; N]>());
  let (bits, limbs) = (Bits::U32, N as u32);
  assert!(64 * (limbs - 1) < bits && bits <= 64 * limbs, "{bits} bits");
}

/// The default above 128 bits at both ends of a sample of limb counts, `64 * N - 63` and `64 * N`
/// bits, and at the widths that `typenum` names above 128 bits.
#[test]
fn wide_default() {
  macro_rules! assert_limb_counts {
    ($($n:literal),+) => {$(
      assert_default_array::<Add1<Shleft<Sub1<U<$n>>, U6>>, $n>();
      assert_default_array::<Shleft<U<$n>, U6>, $n>();
    )+};
  }
  assert_limb_counts!(
    3, 4, 5, 8, 16, 17, 31, 32, 33, 63, 64, 65, 100, 127, 128, 129, 255, 256, 257, 511, 512, 513,
    1000, 1023, 1024
  );

  assert_default_array::<U129, 3>();
  assert_default_array::<U192, 3>();
  assert_default_array::<U193, 4>();
  assert_default_array::<U200, 4>();
  assert_default_array::<U256, 4>();
  assert_default_array::<U1024, 16>();
  assert_default_array::<Add1<U1024>, 17>();
  assert_default_array::<U2047, 32>();
  assert_default_array::<U2048, 32>();
  assert_default_array::<U3600, 57>();
  assert_default_array::<U4095, 64>();
  assert_default_array::<U4096, 64>();
  assert_default_array::<U8191, 128>();
  assert_default_array::<U8192, 128>();
  assert_default_array::<U10000, 157>();
  assert_default_array::<U16383, 256>();
  assert_default_array::<U16384, 256>();
  assert_default_array::<U32767, 512>();
  assert_default_array::<U32768, 512>();
  assert_default_array::<U65535, 1024>();
  assert_default_array::<U65536, 1024>();
}

/// Each wide alias is the type of its width with the default storage.
#[test]
fn aliases_are_defaults() {
  macro_rules! assert_defaults {
    ($($alias:ident = $integer:ident<$bits:ident>),+ $(,)?) => {$(
      assert_eq!(TypeId::of::<$alias>(), TypeId::of::<$integer<$bits>>());
    )+};
  }
  assert_defaults!(
    u192 = Uint<U192>,
    u256 = Uint<U256>,
    u320 = Uint<U320>,
    u384 = Uint<U384>,
    u448 = Uint<U448>,
    u512 = Uint<U512>,
    u768 = Uint<U768>,
    u1024 = Uint<U1024>,
    u2048 = Uint<U2048>,
    u4096 = Uint<U4096>,
    i192 = Int<U192>,
    i256 = Int<U256>,
    i320 = Int<U320>,
    i384 = Int<U384>,
    i448 = Int<U448>,
    i512 = Int<U512>,
    i768 = Int<U768>,
    i1024 = Int<U1024>,
    i2048 = Int<U2048>,
    i4096 = Int<U4096>,
  );
}

/// The limbs of four words whose bytes count from 0 up, for each limb type, with the last limb of
/// the last word left out where a word holds several; and each word is read once in ascending
/// order by both `limbs_of_words` and `limbs_of_words_into`.
#[test]
fn limbs_of_words_read_each_word_once() {
  let words: [u64; 4] =
    array::from_fn(|i| u64::from_le_bytes(array::from_fn(|k| (8 * i + k) as u8)));
  macro_rules! check {
    ($($limb:ident: $count:literal),+ $(,)?) => {$({
      const BYTES: usize = size_of::<$limb>();
      let expected: [$limb; $count] =
        array::from_fn(|i| $limb::from_le_bytes(array::from_fn(|k| (BYTES * i + k) as u8)));

      let reads = Cell::new([0; 4]);
      let next = Cell::new(0usize);
      let mut limbs = [0 as $limb; $count];
      limbs_of_words_into(
        &mut limbs,
        |index| {
          assert_eq!(index, next.get(), "ascending order for {}", stringify!($limb));
          next.set(index + 1);
          let mut counts = reads.get();
          counts[index] += 1;
          reads.set(counts);
          words[index]
        },
        |low| low as $limb,
      );
      assert_eq!(limbs, expected, "limbs_into of {}", stringify!($limb));
      assert_eq!(reads.get(), [1; 4], "reads_into for {}", stringify!($limb));

      let reads = Cell::new([0; 4]);
      let next = Cell::new(0usize);
      let ret = limbs_of_words::<$limb, $count>(
        |index| {
          assert_eq!(index, next.get(), "ascending ret order for {}", stringify!($limb));
          next.set(index + 1);
          let mut counts = reads.get();
          counts[index] += 1;
          reads.set(counts);
          words[index]
        },
        |low| low as $limb,
      );
      assert_eq!(ret, expected, "limbs of {}", stringify!($limb));
      assert_eq!(reads.get(), [1; 4], "reads for {}", stringify!($limb));
    })+};
  }
  check!(u8: 31, u16: 15, u32: 7, u64: 4, u128: 2);
}

/// `limbs_of_words_into` overwrites every limb regardless of dirty prior contents and matches
/// `limbs_of_words`, reading each required 64-bit word once in ascending order across all limb
/// types, lengths, and widening/narrowing word sources.
#[test]
fn limbs_of_words_dirty_destinations() {
  let words: [u64; 4] =
    array::from_fn(|i| u64::from_le_bytes(array::from_fn(|k| (8 * i + k + 1) as u8)));
  macro_rules! check_dirty {
    ($limb:ident, $count:literal, $expected_reads:literal) => {{
      const BYTES: usize = size_of::<$limb>();
      let alt: [$limb; $count] = array::from_fn(|i| {
        let byte = if i.is_multiple_of(2) { 0x55 } else { 0xaa };
        $limb::from_le_bytes([byte; BYTES])
      });
      let expected: [$limb; $count] =
        array::from_fn(|i| $limb::from_le_bytes(array::from_fn(|k| (BYTES * i + k + 1) as u8)));
      let ret_next = Cell::new(0usize);
      let ret = limbs_of_words::<$limb, $count>(
        |index| {
          assert_eq!(
            index,
            ret_next.get(),
            "ret order for [{}; {}]",
            stringify!($limb),
            $count
          );
          ret_next.set(index + 1);
          words[index]
        },
        |low| low as $limb,
      );
      assert_eq!(ret, expected, "ret [{}; {}]", stringify!($limb), $count);
      assert_eq!(
        ret_next.get(),
        $expected_reads,
        "ret reads for [{}; {}]",
        stringify!($limb),
        $count
      );
      for dirty in [[0 as $limb; $count], [$limb::MAX; $count], alt] {
        let next = Cell::new(0usize);
        let mut out = dirty;
        limbs_of_words_into(
          &mut out,
          |index| {
            assert_eq!(
              index,
              next.get(),
              "order for [{}; {}]",
              stringify!($limb),
              $count
            );
            next.set(index + 1);
            words[index]
          },
          |low| low as $limb,
        );
        assert_eq!(out, ret, "dirty [{}; {}]", stringify!($limb), $count);
        assert_eq!(
          next.get(),
          $expected_reads,
          "reads for [{}; {}]",
          stringify!($limb),
          $count
        );
      }
    }};
  }
  check_dirty!(u8, 0, 0);
  check_dirty!(u8, 1, 1);
  check_dirty!(u8, 7, 1);
  check_dirty!(u8, 8, 1);
  check_dirty!(u8, 9, 2);
  check_dirty!(u8, 31, 4);
  check_dirty!(u16, 0, 0);
  check_dirty!(u16, 1, 1);
  check_dirty!(u16, 4, 1);
  check_dirty!(u16, 5, 2);
  check_dirty!(u16, 15, 4);
  check_dirty!(u32, 0, 0);
  check_dirty!(u32, 1, 1);
  check_dirty!(u32, 2, 1);
  check_dirty!(u32, 3, 2);
  check_dirty!(u32, 7, 4);
  check_dirty!(u64, 0, 0);
  check_dirty!(u64, 1, 1);
  check_dirty!(u64, 4, 4);
  check_dirty!(u128, 0, 0);
  check_dirty!(u128, 1, 2);
  check_dirty!(u128, 2, 4);

  // Widening (`32 -> 64` limbs, zero- and sign-extended) and narrowing (`128 -> 64` limbs) casts
  // on 4096-bit `u64` arrays: returning `limbs_of_words` matches `limbs_of_words_into` on dirty
  // destinations.
  let half: [u64; 32] = array::from_fn(|i| 0xb579_ae53_69bd_7200u64 + i as u64);
  let double: [u64; 128] = array::from_fn(|i| 0x1122_3344_5566_7700u64 + i as u64);
  let alt64: [u64; 64] = array::from_fn(|i| {
    if i.is_multiple_of(2) {
      0x5555_5555_5555_5555
    } else {
      0xaaaa_aaaa_aaaa_aaaa
    }
  });
  for fill in [0u64, u64::MAX] {
    let ret = limbs_of_words::<u64, 64>(
      |index| half.get(index).copied().unwrap_or(fill),
      |low| low as u64,
    );
    for dirty in [[0u64; 64], [u64::MAX; 64], alt64] {
      let mut out = dirty;
      limbs_of_words_into(
        &mut out,
        |index| half.get(index).copied().unwrap_or(fill),
        |low| low as u64,
      );
      assert_eq!(out, ret);
    }
  }
  let ret_narrow = limbs_of_words::<u64, 64>(|index| double[index], |low| low as u64);
  for dirty in [[0u64; 64], [u64::MAX; 64], alt64] {
    let mut out = dirty;
    limbs_of_words_into(&mut out, |index| double[index], |low| low as u64);
    assert_eq!(out, ret_narrow);
  }

  // Filled word readers across every limb width, zero/partial/exact/truncating word counts, and
  // both zero and ones fills: returning `limbs_of_words_filled` matches `limbs_of_words_filled_into`
  // on dirty destinations and matches `limbs_of_words` on the extended word source without reading
  // past `count`.
  macro_rules! check_filled {
    ($limb:ident, $n:literal, $counts:expr) => {{
      const BYTES: usize = size_of::<$limb>();
      let alt: [$limb; $n] = array::from_fn(|i| {
        let byte = if i.is_multiple_of(2) { 0x55 } else { 0xaa };
        $limb::from_le_bytes([byte; BYTES])
      });
      for count in $counts {
        for fill_ones in [false, true] {
          let fill_word = if fill_ones { u64::MAX } else { 0 };
          let expected = limbs_of_words::<$limb, $n>(
            |index| {
              if index < count {
                words[index]
              } else {
                fill_word
              }
            },
            |low| low as $limb,
          );
          let ret_next = Cell::new(0usize);
          let ret = limbs_of_words_filled::<$limb, $n>(
            |index| {
              assert!(
                index < count,
                "ret read past count {} for [{}; {}]",
                count,
                stringify!($limb),
                $n
              );
              assert_eq!(
                index,
                ret_next.get(),
                "ret filled order for [{}; {}]",
                stringify!($limb),
                $n
              );
              ret_next.set(index + 1);
              words[index]
            },
            count,
            fill_ones,
            |low| low as $limb,
          );
          assert_eq!(
            ret,
            expected,
            "filled ret [{}; {}] count={} fill_ones={}",
            stringify!($limb),
            $n,
            count,
            fill_ones
          );
          for dirty in [[0 as $limb; $n], [$limb::MAX; $n], alt] {
            let next = Cell::new(0usize);
            let mut out = dirty;
            limbs_of_words_filled_into(
              &mut out,
              |index| {
                assert!(
                  index < count,
                  "into read past count {} for [{}; {}]",
                  count,
                  stringify!($limb),
                  $n
                );
                assert_eq!(
                  index,
                  next.get(),
                  "into filled order for [{}; {}]",
                  stringify!($limb),
                  $n
                );
                next.set(index + 1);
                words[index]
              },
              count,
              fill_ones,
              |low| low as $limb,
            );
            assert_eq!(
              out,
              ret,
              "filled dirty [{}; {}] count={} fill_ones={}",
              stringify!($limb),
              $n,
              count,
              fill_ones
            );
            assert_eq!(
              next.get(),
              ret_next.get(),
              "filled reads [{}; {}] count={}",
              stringify!($limb),
              $n,
              count
            );
          }
        }
      }
    }};
  }
  check_filled!(u8, 0, [0, 1]);
  check_filled!(u8, 3, [0, 1, 2]);
  check_filled!(u8, 10, [0, 1, 2, 4]);
  check_filled!(u16, 0, [0, 1]);
  check_filled!(u16, 5, [0, 1, 2, 4]);
  check_filled!(u32, 0, [0, 1]);
  check_filled!(u32, 5, [0, 1, 2, 3, 4]);
  check_filled!(u64, 0, [0, 1]);
  check_filled!(u64, 3, [0, 1, 2, 3, 4]);
  check_filled!(u128, 0, [0, 1]);
  check_filled!(u128, 2, [0, 1, 2, 3, 4]);
  check_filled!(u128, 3, [0, 1, 2, 3, 4]);

  for fill_ones in [false, true] {
    let fill_word = if fill_ones { u64::MAX } else { 0 };
    let expected = limbs_of_words::<u64, 64>(
      |index| half.get(index).copied().unwrap_or(fill_word),
      |low| low as u64,
    );
    let ret =
      limbs_of_words_filled::<u64, 64>(|index| half[index], 32, fill_ones, |low| low as u64);
    assert_eq!(ret, expected);
    for dirty in [[0u64; 64], [u64::MAX; 64], alt64] {
      let mut out = dirty;
      limbs_of_words_filled_into(
        &mut out,
        |index| half[index],
        32,
        fill_ones,
        |low| low as u64,
      );
      assert_eq!(out, ret);
    }
  }
  let ret_narrow_filled =
    limbs_of_words_filled::<u64, 64>(|index| double[index], 128, false, |low| low as u64);
  assert_eq!(ret_narrow_filled, ret_narrow);
  for dirty in [[0u64; 64], [u64::MAX; 64], alt64] {
    let mut out = dirty;
    limbs_of_words_filled_into(
      &mut out,
      |index| double[index],
      128,
      false,
      |low| low as u64,
    );
    assert_eq!(out, ret_narrow_filled);
  }
}
