//! Byte-order conversions (`le`, `ne`, copy buffers, integer bridges, and `const` forms) for
//! [`FixedBytes`], [`FixedHash`], and [`FixedBits`] across whole-byte and partial widths and
//! inline and heap storages.

use std::panic::{AssertUnwindSafe, catch_unwind};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::rc::Rc;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;

use karat::{
  FixedBits, FixedBytes, FixedHash, TryFromSliceError, Uint,
  traits::{
    BitWidth, ByteArray, BytesRepr, FitsBytes, FixedByteSeq, FromByteArray, LimbArray, WholeBytes,
  },
  typenum::{
    U0, U1, U5, U7, U8, U12, U16, U24, U32, U64, U128, U129, U160, U161, U255, U256, U264, U520,
    U8192, U16384,
  },
};
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;

struct SplitMix64(u64);

impl SplitMix64 {
  const fn new(seed: u64) -> Self {
    Self(seed)
  }

  fn next_u64(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = self.0;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }

  fn fill_bytes(&mut self, dst: &mut [u8]) {
    let mut chunks = dst.chunks_exact_mut(8);
    for chunk in &mut chunks {
      chunk.copy_from_slice(&self.next_u64().to_le_bytes());
    }
    let rem = chunks.into_remainder();
    if !rem.is_empty() {
      let tail = self.next_u64().to_le_bytes();
      rem.copy_from_slice(&tail[..rem.len()]);
    }
  }
}

fn rev_array<const M: usize>(be: &[u8; M]) -> [u8; M] {
  let mut out = [0u8; M];
  for (dst, &src) in out.iter_mut().zip(be.iter().rev()) {
    *dst = src;
  }
  out
}

fn rev_vec(be: &[u8]) -> Vec<u8> {
  be.iter().rev().copied().collect()
}

fn top_byte_mask(bits: u32) -> u8 {
  match bits % 8 {
    0 => 0xff,
    rem => (1u8 << rem) - 1,
  }
}

fn for_each_whole_pattern<const M: usize>(seed: u64, mut f: impl FnMut([u8; M])) {
  // All zeros.
  f([0u8; M]);
  // All ones.
  f([0xffu8; M]);
  if M > 0 {
    // Single 1 bit in the first byte.
    let mut first_hi = [0u8; M];
    first_hi[0] = 0x80;
    f(first_hi);

    let mut first_lo = [0u8; M];
    first_lo[0] = 0x01;
    f(first_lo);

    // Single 1 bit in the last byte.
    let mut last = [0u8; M];
    last[M - 1] = 0x01;
    f(last);
  }
  let mut rng = SplitMix64::new(seed ^ (M as u64).wrapping_mul(0x517c_c1b7_2722_0a95));
  for _ in 0..3 {
    let mut pat = [0u8; M];
    rng.fill_bytes(&mut pat);
    f(pat);
  }
}

fn for_each_partial_pattern<const M: usize>(bits: u32, seed: u64, mut f: impl FnMut([u8; M])) {
  let mask = top_byte_mask(bits);
  // All zeros.
  f([0u8; M]);
  // All active bits set.
  let mut all_ones = [0xffu8; M];
  all_ones[0] &= mask;
  f(all_ones);
  // Single 1 bit in the first byte (highest active bit and lowest bit of byte 0).
  let mut first_hi = [0u8; M];
  first_hi[0] = 1u8 << ((bits - 1) % 8);
  f(first_hi);
  let mut first_lo = [0u8; M];
  first_lo[0] = 0x01;
  f(first_lo);
  // Single 1 bit in the last byte.
  let mut last = [0u8; M];
  last[M - 1] = 0x01;
  f(last);
  // Seeded patterns masked to the active bits.
  let mut rng = SplitMix64::new(seed ^ u64::from(bits).wrapping_mul(0x9e37_79b9_7f4a_7c15));
  for _ in 0..3 {
    let mut pat = [0u8; M];
    rng.fill_bytes(&mut pat);
    pat[0] &= mask;
    f(pat);
  }
}

#[inline(never)]
fn check_trait_whole<T, const M: usize>(be: [u8; M])
where
  T: FixedByteSeq + core::fmt::Debug,
  T::Bits: WholeBytes,
  u8: LimbArray<T::Bits, Array = [u8; M]>,
{
  let le = rev_array(&be);
  let ne = if cfg!(target_endian = "big") { be } else { le };

  let from_be = T::from_be_bytes(be);
  let from_le = T::from_le_bytes(le);
  let checked_le = T::checked_from_le_bytes(le).expect("whole-byte LE array must succeed");
  let from_ne = T::from_ne_bytes(ne);
  let checked_ne = T::checked_from_ne_bytes(ne).expect("whole-byte NE array must succeed");

  assert_eq!(from_le, from_be);
  assert_eq!(checked_le, from_be);
  assert_eq!(from_ne, from_be);
  assert_eq!(checked_ne, from_be);

  assert_eq!(from_be.to_le_bytes(), le);
  assert_eq!(from_be.to_ne_bytes(), ne);

  let mut buf = [0xa5u8; M];
  from_be.copy_le_bytes_to(&mut buf);
  assert_eq!(buf, le);

  let mut buf2 = [0x5au8; M];
  assert_eq!(from_be.try_copy_le_bytes_to(&mut buf2), Ok(()));
  assert_eq!(buf2, le);
}

#[inline(never)]
fn check_trait_partial<T, const M: usize>(be: [u8; M])
where
  T: FixedByteSeq + core::fmt::Debug,
  u8: LimbArray<T::Bits, Array = [u8; M]>,
{
  let le = rev_array(&be);
  let ne = if cfg!(target_endian = "big") { be } else { le };

  let from_be = T::checked_from_be_bytes(be).expect("masked BE array must succeed");
  let from_le = T::checked_from_le_bytes(le).expect("masked LE array must succeed");
  let from_ne = T::checked_from_ne_bytes(ne).expect("masked NE array must succeed");

  assert_eq!(from_le, from_be);
  assert_eq!(from_ne, from_be);
  assert_eq!(from_be.to_le_bytes(), le);
  assert_eq!(from_be.to_ne_bytes(), ne);

  let mut buf = [0xa5u8; M];
  from_be.copy_le_bytes_to(&mut buf);
  assert_eq!(buf, le);

  let mut buf2 = [0x5au8; M];
  assert_eq!(from_be.try_copy_le_bytes_to(&mut buf2), Ok(()));
  assert_eq!(buf2, le);

  let rem = T::BITS % 8;
  for bit in rem..8 {
    let mut bad_le = le;
    bad_le[M - 1] |= 1u8 << bit;
    assert_eq!(T::checked_from_le_bytes(bad_le), None);

    let mut bad_ne = ne;
    if cfg!(target_endian = "big") {
      bad_ne[0] |= 1u8 << bit;
    } else {
      bad_ne[M - 1] |= 1u8 << bit;
    }
    assert_eq!(T::checked_from_ne_bytes(bad_ne), None);
  }
}

#[inline(never)]
fn check_uint_and_bits_le<B, R, const M: usize>(be: [u8; M])
where
  B: BitWidth + FitsBytes<R> + WholeBytes,
  R: BytesRepr + Eq + core::fmt::Debug,
  u8: LimbArray<B, Array = [u8; M]>,
  Uint<B>: FromByteArray<Bytes = [u8; M]>,
{
  let le = rev_array(&be);
  let fb = <FixedBytes<B, R> as FixedByteSeq>::from_be_bytes(be);
  let fh = <FixedHash<B, R> as FixedByteSeq>::from_be_bytes(be);

  let u_from_be_as_le = <Uint<B> as FromByteArray>::from_le_bytes(be);
  let u_from_le_as_le = <Uint<B> as FromByteArray>::from_le_bytes(le);

  // Equation 1: x.to_uint_le() == Uint::from_le_bytes(x.to_be_bytes())
  assert_eq!(fb.to_uint_le(), u_from_be_as_le);
  assert_eq!(fh.to_uint_le(), u_from_be_as_le);

  // Equation 2: x.to_uint_be() == Uint::from_le_bytes(x.to_le_bytes())
  assert_eq!(fb.to_uint_be(), u_from_le_as_le);
  assert_eq!(fh.to_uint_be(), u_from_le_as_le);

  // Round-trips through Uint and FixedBits.
  assert_eq!(FixedBytes::<B, R>::from_uint_le(fb.to_uint_le()), fb);
  assert_eq!(FixedHash::<B, R>::from_uint_le(fh.to_uint_le()), fh);

  let bits_le = fb.to_fixed_bits_le();
  assert_eq!(bits_le, FixedBits::from_uint(u_from_be_as_le));
  assert_eq!(fh.to_fixed_bits_le(), bits_le);
  assert_eq!(FixedBytes::<B, R>::from_fixed_bits_le(bits_le), fb);
  assert_eq!(FixedHash::<B, R>::from_fixed_bits_le(bits_le), fh);
}

macro_rules! check_whole_storage_fn {
  ($fn_name:ident, $width:ty, $repr:ty, $bytes:expr, $seed:expr) => {
    #[inline(never)]
    fn $fn_name() {
      for_each_whole_pattern::<$bytes>($seed, |be| {
        let le = rev_array(&be);
        let ne = if cfg!(target_endian = "big") { be } else { le };

        // Inherent `FixedBytes` methods.
        let b_be = FixedBytes::<$width, $repr>::from_be_bytes(be);
        let b_le = FixedBytes::<$width, $repr>::from_le_bytes(le);
        let b_chk_le = FixedBytes::<$width, $repr>::checked_from_le_bytes(le)
          .expect("whole-byte LE array must succeed");
        let b_ne = FixedBytes::<$width, $repr>::from_ne_bytes(ne);
        let b_chk_ne = FixedBytes::<$width, $repr>::checked_from_ne_bytes(ne)
          .expect("whole-byte NE array must succeed");
        assert_eq!(b_le, b_be);
        assert_eq!(b_chk_le, b_be);
        assert_eq!(b_ne, b_be);
        assert_eq!(b_chk_ne, b_be);
        assert_eq!(b_be.to_le_bytes(), le);
        assert_eq!(b_be.to_ne_bytes(), ne);
        if cfg!(target_endian = "big") {
          assert_eq!(b_be.to_ne_bytes(), b_be.to_be_bytes());
        } else {
          assert_eq!(b_be.to_ne_bytes(), b_be.to_le_bytes());
        }

        let mut buf = [0xa5u8; $bytes];
        b_be.copy_le_bytes_to(&mut buf);
        assert_eq!(buf, le);
        let mut buf2 = [0x5au8; $bytes];
        assert_eq!(b_be.try_copy_le_bytes_to(&mut buf2), Ok(()));
        assert_eq!(buf2, le);

        // Inherent `FixedHash` methods.
        let h_be = FixedHash::<$width, $repr>::from_be_bytes(be);
        let h_le = FixedHash::<$width, $repr>::from_le_bytes(le);
        let h_chk_le = FixedHash::<$width, $repr>::checked_from_le_bytes(le)
          .expect("whole-byte LE hash array must succeed");
        let h_ne = FixedHash::<$width, $repr>::from_ne_bytes(ne);
        let h_chk_ne = FixedHash::<$width, $repr>::checked_from_ne_bytes(ne)
          .expect("whole-byte NE hash array must succeed");
        assert_eq!(h_le, h_be);
        assert_eq!(h_chk_le, h_be);
        assert_eq!(h_ne, h_be);
        assert_eq!(h_chk_ne, h_be);
        assert_eq!(h_be.to_le_bytes(), le);
        assert_eq!(h_be.to_ne_bytes(), ne);

        let mut hbuf = [0xa5u8; $bytes];
        h_be.copy_le_bytes_to(&mut hbuf);
        assert_eq!(hbuf, le);
        let mut hbuf2 = [0x5au8; $bytes];
        assert_eq!(h_be.try_copy_le_bytes_to(&mut hbuf2), Ok(()));
        assert_eq!(hbuf2, le);

        // Generic `FixedByteSeq` forms and `to_uint_le` / `from_uint_le` / `FixedBits` bridges.
        check_trait_whole::<FixedBytes<$width, $repr>, $bytes>(be);
        check_trait_whole::<FixedHash<$width, $repr>, $bytes>(be);
        check_uint_and_bits_le::<$width, $repr, $bytes>(be);
      });
    }
  };
}

macro_rules! check_partial_storage_fn {
  ($fn_name:ident, $width:ty, $repr:ty, $bits:expr, $bytes:expr, $seed:expr) => {
    #[inline(never)]
    fn $fn_name() {
      let rem = $bits % 8;
      for_each_partial_pattern::<$bytes>($bits, $seed, |be| {
        let le = rev_array(&be);
        let ne = if cfg!(target_endian = "big") { be } else { le };

        // Inherent `FixedBytes` methods.
        let b_be = FixedBytes::<$width, $repr>::checked_from_be_bytes(be)
          .expect("masked BE array must succeed");
        let b_le = FixedBytes::<$width, $repr>::checked_from_le_bytes(le)
          .expect("masked LE array must succeed");
        let b_ne = FixedBytes::<$width, $repr>::checked_from_ne_bytes(ne)
          .expect("masked NE array must succeed");
        assert_eq!(b_le, b_be);
        assert_eq!(b_ne, b_be);
        assert_eq!(b_be.to_le_bytes(), le);
        assert_eq!(b_be.to_ne_bytes(), ne);

        let mut buf = [0xa5u8; $bytes];
        b_be.copy_le_bytes_to(&mut buf);
        assert_eq!(buf, le);
        let mut buf2 = [0x5au8; $bytes];
        assert_eq!(b_be.try_copy_le_bytes_to(&mut buf2), Ok(()));
        assert_eq!(buf2, le);

        // Inherent `FixedHash` methods.
        let h_be = FixedHash::<$width, $repr>::checked_from_be_bytes(be)
          .expect("masked BE hash array must succeed");
        let h_le = FixedHash::<$width, $repr>::checked_from_le_bytes(le)
          .expect("masked LE hash array must succeed");
        let h_ne = FixedHash::<$width, $repr>::checked_from_ne_bytes(ne)
          .expect("masked NE hash array must succeed");
        assert_eq!(h_le, h_be);
        assert_eq!(h_ne, h_be);
        assert_eq!(h_be.to_le_bytes(), le);
        assert_eq!(h_be.to_ne_bytes(), ne);

        let mut hbuf = [0xa5u8; $bytes];
        h_be.copy_le_bytes_to(&mut hbuf);
        assert_eq!(hbuf, le);
        let mut hbuf2 = [0x5au8; $bytes];
        assert_eq!(h_be.try_copy_le_bytes_to(&mut hbuf2), Ok(()));
        assert_eq!(hbuf2, le);

        // Reject every unused bit at or above `Bits` in the last byte of LE (and NE), one at a time.
        for bit in rem..8 {
          let mut bad_le = le;
          bad_le[$bytes - 1] |= 1u8 << bit;
          assert_eq!(
            FixedBytes::<$width, $repr>::checked_from_le_bytes(bad_le),
            None
          );
          assert_eq!(
            FixedHash::<$width, $repr>::checked_from_le_bytes(bad_le),
            None
          );

          let mut bad_ne = ne;
          if cfg!(target_endian = "big") {
            bad_ne[0] |= 1u8 << bit;
          } else {
            bad_ne[$bytes - 1] |= 1u8 << bit;
          }
          assert_eq!(
            FixedBytes::<$width, $repr>::checked_from_ne_bytes(bad_ne),
            None
          );
          assert_eq!(
            FixedHash::<$width, $repr>::checked_from_ne_bytes(bad_ne),
            None
          );
        }

        // Generic `FixedByteSeq` forms.
        check_trait_partial::<FixedBytes<$width, $repr>, $bytes>(be);
        check_trait_partial::<FixedHash<$width, $repr>, $bytes>(be);
      });
    }
  };
}

// ---------------------------------------------------------------------------
// 1. Whole bytes: 0, 8, 16, 24, 64, 128, 160, 256, 264, 520, 8192 bits
// ---------------------------------------------------------------------------

check_whole_storage_fn!(whole_u0_bytes, U0, [u8; 0], 0, 0x0001);
check_whole_storage_fn!(whole_u0_words, U0, [u64; 0], 0, 0x0002);

check_whole_storage_fn!(whole_u8_native, U8, u8, 1, 0x0008);
check_whole_storage_fn!(whole_u8_bytes, U8, [u8; 1], 1, 0x0009);
check_whole_storage_fn!(whole_u8_words, U8, [u64; 1], 1, 0x000a);

check_whole_storage_fn!(whole_u16_native, U16, u16, 2, 0x0010);
check_whole_storage_fn!(whole_u16_bytes, U16, [u8; 2], 2, 0x0011);
check_whole_storage_fn!(whole_u16_words, U16, [u64; 1], 2, 0x0012);

check_whole_storage_fn!(whole_u24_native, U24, u32, 3, 0x0018);
check_whole_storage_fn!(whole_u24_bytes, U24, [u8; 3], 3, 0x0019);
check_whole_storage_fn!(whole_u24_words, U24, [u64; 1], 3, 0x001a);

check_whole_storage_fn!(whole_u64_native, U64, u64, 8, 0x0040);
check_whole_storage_fn!(whole_u64_bytes, U64, [u8; 8], 8, 0x0041);
check_whole_storage_fn!(whole_u64_words, U64, [u64; 1], 8, 0x0042);

check_whole_storage_fn!(whole_u128_native, U128, u128, 16, 0x0080);
check_whole_storage_fn!(whole_u128_bytes, U128, [u8; 16], 16, 0x0081);
check_whole_storage_fn!(whole_u128_words, U128, [u64; 2], 16, 0x0082);

check_whole_storage_fn!(whole_u160_bytes, U160, [u8; 20], 20, 0x00a0);
check_whole_storage_fn!(whole_u160_words, U160, [u64; 3], 20, 0x00a1);

check_whole_storage_fn!(whole_u256_bytes, U256, [u8; 32], 32, 0x0100);
check_whole_storage_fn!(whole_u256_words, U256, [u64; 4], 32, 0x0101);

check_whole_storage_fn!(whole_u264_bytes, U264, [u8; 33], 33, 0x0108);
check_whole_storage_fn!(whole_u264_words, U264, [u64; 5], 33, 0x0109);

check_whole_storage_fn!(whole_u520_bytes, U520, [u8; 65], 65, 0x0208);
check_whole_storage_fn!(whole_u520_words, U520, [u64; 9], 65, 0x0209);

check_whole_storage_fn!(whole_u8192_bytes, U8192, [u8; 1024], 1024, 0x2000);
check_whole_storage_fn!(whole_u8192_words, U8192, [u64; 128], 1024, 0x2001);

#[test]
fn whole_bytes_inline() {
  whole_u0_bytes();
  whole_u0_words();
  whole_u8_native();
  whole_u8_bytes();
  whole_u8_words();
  whole_u16_native();
  whole_u16_bytes();
  whole_u16_words();
  whole_u24_native();
  whole_u24_bytes();
  whole_u24_words();
  whole_u64_native();
  whole_u64_bytes();
  whole_u64_words();
  whole_u128_native();
  whole_u128_bytes();
  whole_u128_words();
  whole_u160_bytes();
  whole_u160_words();
  whole_u256_bytes();
  whole_u256_words();
  whole_u264_bytes();
  whole_u264_words();
  whole_u520_bytes();
  whole_u520_words();
  whole_u8192_bytes();
  whole_u8192_words();
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap_whole {
  use super::*;

  macro_rules! heap_whole_suite {
    ($mod_name:ident, $ptr:ident, $seed_base:expr) => {
      mod $mod_name {
        use super::*;

        check_whole_storage_fn!(u0_bytes, U0, $ptr<[u8; 0]>, 0, $seed_base + 1);
        check_whole_storage_fn!(u0_words, U0, $ptr<[u64; 0]>, 0, $seed_base + 2);
        check_whole_storage_fn!(u8_bytes, U8, $ptr<[u8; 1]>, 1, $seed_base + 3);
        check_whole_storage_fn!(u8_words, U8, $ptr<[u64; 1]>, 1, $seed_base + 4);
        check_whole_storage_fn!(u16_bytes, U16, $ptr<[u8; 2]>, 2, $seed_base + 5);
        check_whole_storage_fn!(u16_words, U16, $ptr<[u64; 1]>, 2, $seed_base + 6);
        check_whole_storage_fn!(u24_bytes, U24, $ptr<[u8; 3]>, 3, $seed_base + 7);
        check_whole_storage_fn!(u24_words, U24, $ptr<[u64; 1]>, 3, $seed_base + 8);
        check_whole_storage_fn!(u64_bytes, U64, $ptr<[u8; 8]>, 8, $seed_base + 9);
        check_whole_storage_fn!(u64_words, U64, $ptr<[u64; 1]>, 8, $seed_base + 10);
        check_whole_storage_fn!(u128_bytes, U128, $ptr<[u8; 16]>, 16, $seed_base + 11);
        check_whole_storage_fn!(u128_words, U128, $ptr<[u64; 2]>, 16, $seed_base + 12);
        check_whole_storage_fn!(u160_bytes, U160, $ptr<[u8; 20]>, 20, $seed_base + 13);
        check_whole_storage_fn!(u160_words, U160, $ptr<[u64; 3]>, 20, $seed_base + 14);
        check_whole_storage_fn!(u256_bytes, U256, $ptr<[u8; 32]>, 32, $seed_base + 15);
        check_whole_storage_fn!(u256_words, U256, $ptr<[u64; 4]>, 32, $seed_base + 16);
        check_whole_storage_fn!(u264_bytes, U264, $ptr<[u8; 33]>, 33, $seed_base + 17);
        check_whole_storage_fn!(u264_words, U264, $ptr<[u64; 5]>, 33, $seed_base + 18);
        check_whole_storage_fn!(u520_bytes, U520, $ptr<[u8; 65]>, 65, $seed_base + 19);
        check_whole_storage_fn!(u520_words, U520, $ptr<[u64; 9]>, 65, $seed_base + 20);
        check_whole_storage_fn!(u8192_bytes, U8192, $ptr<[u8; 1024]>, 1024, $seed_base + 21);
        check_whole_storage_fn!(u8192_words, U8192, $ptr<[u64; 128]>, 1024, $seed_base + 22);

        #[test]
        fn whole_bytes() {
          u0_bytes();
          u0_words();
          u8_bytes();
          u8_words();
          u16_bytes();
          u16_words();
          u24_bytes();
          u24_words();
          u64_bytes();
          u64_words();
          u128_bytes();
          u128_words();
          u160_bytes();
          u160_words();
          u256_bytes();
          u256_words();
          u264_bytes();
          u264_words();
          u520_bytes();
          u520_words();
          u8192_bytes();
          u8192_words();
        }
      }
    };
  }

  heap_whole_suite!(boxed, Box, 0x10_0000);
  heap_whole_suite!(rc, Rc, 0x20_0000);
  #[cfg(target_has_atomic = "ptr")]
  heap_whole_suite!(arc, Arc, 0x30_0000);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
mod triomphe_whole {
  use super::*;

  check_whole_storage_fn!(u0_bytes, U0, TriompheArc<[u8; 0]>, 0, 0x40_0001);
  check_whole_storage_fn!(u0_words, U0, TriompheArc<[u64; 0]>, 0, 0x40_0002);
  check_whole_storage_fn!(u8_bytes, U8, TriompheArc<[u8; 1]>, 1, 0x40_0003);
  check_whole_storage_fn!(u8_words, U8, TriompheArc<[u64; 1]>, 1, 0x40_0004);
  check_whole_storage_fn!(u16_bytes, U16, TriompheArc<[u8; 2]>, 2, 0x40_0005);
  check_whole_storage_fn!(u16_words, U16, TriompheArc<[u64; 1]>, 2, 0x40_0006);
  check_whole_storage_fn!(u24_bytes, U24, TriompheArc<[u8; 3]>, 3, 0x40_0007);
  check_whole_storage_fn!(u24_words, U24, TriompheArc<[u64; 1]>, 3, 0x40_0008);
  check_whole_storage_fn!(u64_bytes, U64, TriompheArc<[u8; 8]>, 8, 0x40_0009);
  check_whole_storage_fn!(u64_words, U64, TriompheArc<[u64; 1]>, 8, 0x40_000a);
  check_whole_storage_fn!(u128_bytes, U128, TriompheArc<[u8; 16]>, 16, 0x40_000b);
  check_whole_storage_fn!(u128_words, U128, TriompheArc<[u64; 2]>, 16, 0x40_000c);
  check_whole_storage_fn!(u160_bytes, U160, TriompheArc<[u8; 20]>, 20, 0x40_000d);
  check_whole_storage_fn!(u160_words, U160, TriompheArc<[u64; 3]>, 20, 0x40_000e);
  check_whole_storage_fn!(u256_bytes, U256, TriompheArc<[u8; 32]>, 32, 0x40_000f);
  check_whole_storage_fn!(u256_words, U256, TriompheArc<[u64; 4]>, 32, 0x40_0010);
  check_whole_storage_fn!(u264_bytes, U264, TriompheArc<[u8; 33]>, 33, 0x40_0011);
  check_whole_storage_fn!(u264_words, U264, TriompheArc<[u64; 5]>, 33, 0x40_0012);
  check_whole_storage_fn!(u520_bytes, U520, TriompheArc<[u8; 65]>, 65, 0x40_0013);
  check_whole_storage_fn!(u520_words, U520, TriompheArc<[u64; 9]>, 65, 0x40_0014);
  check_whole_storage_fn!(u8192_bytes, U8192, TriompheArc<[u8; 1024]>, 1024, 0x40_0015);
  check_whole_storage_fn!(u8192_words, U8192, TriompheArc<[u64; 128]>, 1024, 0x40_0016);

  #[test]
  fn whole_bytes() {
    u0_bytes();
    u0_words();
    u8_bytes();
    u8_words();
    u16_bytes();
    u16_words();
    u24_bytes();
    u24_words();
    u64_bytes();
    u64_words();
    u128_bytes();
    u128_words();
    u160_bytes();
    u160_words();
    u256_bytes();
    u256_words();
    u264_bytes();
    u264_words();
    u520_bytes();
    u520_words();
    u8192_bytes();
    u8192_words();
  }
}

// ---------------------------------------------------------------------------
// 2. Partial widths: 1, 5, 7, 12, 129, 161, 255 bits
// ---------------------------------------------------------------------------

check_partial_storage_fn!(partial_u1_native, U1, u8, 1, 1, 0x5001);
check_partial_storage_fn!(partial_u1_bytes, U1, [u8; 1], 1, 1, 0x5002);
check_partial_storage_fn!(partial_u1_words, U1, [u64; 1], 1, 1, 0x5003);

check_partial_storage_fn!(partial_u5_native, U5, u8, 5, 1, 0x5005);
check_partial_storage_fn!(partial_u5_bytes, U5, [u8; 1], 5, 1, 0x5006);
check_partial_storage_fn!(partial_u5_words, U5, [u64; 1], 5, 1, 0x5007);

check_partial_storage_fn!(partial_u7_native, U7, u8, 7, 1, 0x5008);
check_partial_storage_fn!(partial_u7_bytes, U7, [u8; 1], 7, 1, 0x5009);
check_partial_storage_fn!(partial_u7_words, U7, [u64; 1], 7, 1, 0x500a);

check_partial_storage_fn!(partial_u12_native, U12, u16, 12, 2, 0x500c);
check_partial_storage_fn!(partial_u12_bytes, U12, [u8; 2], 12, 2, 0x500d);
check_partial_storage_fn!(partial_u12_words, U12, [u64; 1], 12, 2, 0x500e);

check_partial_storage_fn!(partial_u129_bytes, U129, [u8; 17], 129, 17, 0x5081);
check_partial_storage_fn!(partial_u129_words, U129, [u64; 3], 129, 17, 0x5082);

check_partial_storage_fn!(partial_u161_bytes, U161, [u8; 21], 161, 21, 0x50a1);
check_partial_storage_fn!(partial_u161_words, U161, [u64; 3], 161, 21, 0x50a2);

check_partial_storage_fn!(partial_u255_bytes, U255, [u8; 32], 255, 32, 0x50ff);
check_partial_storage_fn!(partial_u255_words, U255, [u64; 4], 255, 32, 0x5100);

#[test]
fn partial_widths_inline() {
  partial_u1_native();
  partial_u1_bytes();
  partial_u1_words();
  partial_u5_native();
  partial_u5_bytes();
  partial_u5_words();
  partial_u7_native();
  partial_u7_bytes();
  partial_u7_words();
  partial_u12_native();
  partial_u12_bytes();
  partial_u12_words();
  partial_u129_bytes();
  partial_u129_words();
  partial_u161_bytes();
  partial_u161_words();
  partial_u255_bytes();
  partial_u255_words();
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap_partial {
  use super::*;

  macro_rules! heap_partial_suite {
    ($mod_name:ident, $ptr:ident, $seed_base:expr) => {
      mod $mod_name {
        use super::*;

        check_partial_storage_fn!(u1_bytes, U1, $ptr<[u8; 1]>, 1, 1, $seed_base + 1);
        check_partial_storage_fn!(u5_words, U5, $ptr<[u64; 1]>, 5, 1, $seed_base + 2);
        check_partial_storage_fn!(u7_bytes, U7, $ptr<[u8; 1]>, 7, 1, $seed_base + 3);
        check_partial_storage_fn!(u12_bytes, U12, $ptr<[u8; 2]>, 12, 2, $seed_base + 4);
        check_partial_storage_fn!(u12_words, U12, $ptr<[u64; 1]>, 12, 2, $seed_base + 5);
        check_partial_storage_fn!(u129_bytes, U129, $ptr<[u8; 17]>, 129, 17, $seed_base + 6);
        check_partial_storage_fn!(u129_words, U129, $ptr<[u64; 3]>, 129, 17, $seed_base + 7);
        check_partial_storage_fn!(u161_bytes, U161, $ptr<[u8; 21]>, 161, 21, $seed_base + 8);
        check_partial_storage_fn!(u255_bytes, U255, $ptr<[u8; 32]>, 255, 32, $seed_base + 9);
        check_partial_storage_fn!(u255_words, U255, $ptr<[u64; 4]>, 255, 32, $seed_base + 10);

        #[test]
        fn partial_widths() {
          u1_bytes();
          u5_words();
          u7_bytes();
          u12_bytes();
          u12_words();
          u129_bytes();
          u129_words();
          u161_bytes();
          u255_bytes();
          u255_words();
        }
      }
    };
  }

  heap_partial_suite!(boxed, Box, 0x51_0000);
  heap_partial_suite!(rc, Rc, 0x52_0000);
  #[cfg(target_has_atomic = "ptr")]
  heap_partial_suite!(arc, Arc, 0x53_0000);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
mod triomphe_partial {
  use super::*;

  check_partial_storage_fn!(u1_bytes, U1, TriompheArc<[u8; 1]>, 1, 1, 0x54_0001);
  check_partial_storage_fn!(u5_words, U5, TriompheArc<[u64; 1]>, 5, 1, 0x54_0002);
  check_partial_storage_fn!(u7_bytes, U7, TriompheArc<[u8; 1]>, 7, 1, 0x54_0003);
  check_partial_storage_fn!(u12_bytes, U12, TriompheArc<[u8; 2]>, 12, 2, 0x54_0004);
  check_partial_storage_fn!(u129_bytes, U129, TriompheArc<[u8; 17]>, 129, 17, 0x54_0005);
  check_partial_storage_fn!(u161_bytes, U161, TriompheArc<[u8; 21]>, 161, 21, 0x54_0006);
  check_partial_storage_fn!(u255_words, U255, TriompheArc<[u64; 4]>, 255, 32, 0x54_0007);

  #[test]
  fn partial_widths() {
    u1_bytes();
    u5_words();
    u7_bytes();
    u12_bytes();
    u129_bytes();
    u161_bytes();
    u255_words();
  }
}

// ---------------------------------------------------------------------------
// 3. Wide 16384-bit `to_uint_le` / `from_uint_le` and copy checks
// ---------------------------------------------------------------------------

#[inline(never)]
fn check_u16384_storage<R>()
where
  U16384: FitsBytes<R>,
  R: BytesRepr + Eq + core::fmt::Debug,
{
  let mut patterns: Vec<Vec<u8>> = Vec::with_capacity(6);
  patterns.push(vec![0u8; 2048]);
  patterns.push(vec![0xffu8; 2048]);
  let mut first = vec![0u8; 2048];
  first[0] = 0x80;
  patterns.push(first);
  let mut last = vec![0u8; 2048];
  last[2047] = 0x01;
  patterns.push(last);
  let mut rng = SplitMix64::new(0x1638_4000_b001);
  for _ in 0..2 {
    let mut pat = vec![0u8; 2048];
    rng.fill_bytes(&mut pat);
    patterns.push(pat);
  }

  for be in &patterns {
    let le = rev_vec(be);

    let fb = <FixedBytes<U16384, R> as FixedByteSeq>::try_from_slice(be)
      .expect("2048-byte slice must fit U16384");
    let fh = <FixedHash<U16384, R> as FixedByteSeq>::try_from_slice(be)
      .expect("2048-byte slice must fit U16384 hash");

    // `to_uint_le` against `swap_bytes().to_uint_be()` and round-trip.
    let expected_uint = fb.swap_bytes().to_uint_be();
    assert_eq!(fb.to_uint_le(), expected_uint);
    assert_eq!(fh.to_uint_le(), expected_uint);
    assert_eq!(FixedBytes::<U16384, R>::from_uint_le(fb.to_uint_le()), fb);
    assert_eq!(FixedHash::<U16384, R>::from_uint_le(fh.to_uint_le()), fh);

    let expected_bits = FixedBits::from_uint(expected_uint);
    assert_eq!(fb.to_fixed_bits_le(), expected_bits);
    assert_eq!(fh.to_fixed_bits_le(), expected_bits);
    assert_eq!(
      FixedBytes::<U16384, R>::from_fixed_bits_le(expected_bits),
      fb
    );
    assert_eq!(
      FixedHash::<U16384, R>::from_fixed_bits_le(expected_bits),
      fh
    );

    // Copy LE bytes out at 16384 bits.
    let mut buf = vec![0xa5u8; 2048];
    fb.copy_le_bytes_to(&mut buf);
    assert_eq!(buf, le);
    buf.fill(0x5a);
    assert_eq!(fh.try_copy_le_bytes_to(&mut buf), Ok(()));
    assert_eq!(buf, le);
  }
}

#[test]
fn wide_16384_uint_and_copy() {
  check_u16384_storage::<[u64; 256]>();
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_u16384_storage::<Box<[u64; 256]>>();
    check_u16384_storage::<Rc<[u64; 256]>>();
    #[cfg(target_has_atomic = "ptr")]
    check_u16384_storage::<Arc<[u64; 256]>>();
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check_u16384_storage::<TriompheArc<[u64; 256]>>();
}

// ---------------------------------------------------------------------------
// 4. `FixedBits` native-order conversions and `ne` under `cfg(target_endian)`
// ---------------------------------------------------------------------------

#[inline(never)]
fn check_fixed_bits_whole<B, const M: usize>(seed: u64)
where
  B: BitWidth + WholeBytes,
  Uint<B>: FromByteArray<Bytes = [u8; M]>,
{
  for_each_whole_pattern::<M>(seed, |be| {
    let le = rev_array(&be);
    let fb_be = FixedBits::<B>::from_be_bytes(be);
    let fb_le = FixedBits::<B>::from_le_bytes(le);
    assert_eq!(fb_be, fb_le);

    if cfg!(target_endian = "big") {
      assert_eq!(fb_be.to_ne_bytes(), fb_be.to_be_bytes());
      assert_eq!(FixedBits::<B>::from_ne_bytes(be), fb_be);
      assert_eq!(FixedBits::<B>::checked_from_ne_bytes(be), Some(fb_be));
      if be != le {
        assert_ne!(fb_be.to_ne_bytes(), fb_be.to_le_bytes());
      }
    } else {
      assert_eq!(fb_be.to_ne_bytes(), fb_be.to_le_bytes());
      assert_eq!(FixedBits::<B>::from_ne_bytes(le), fb_be);
      assert_eq!(FixedBits::<B>::checked_from_ne_bytes(le), Some(fb_be));
      if be != le {
        assert_ne!(fb_be.to_ne_bytes(), fb_be.to_be_bytes());
      }
    }
  });
}

#[inline(never)]
fn check_fixed_bits_partial<B, const M: usize>(bits: u32, seed: u64)
where
  B: BitWidth,
  Uint<B>: ByteArray<Bytes = [u8; M]>,
{
  let rem = bits % 8;
  for_each_partial_pattern::<M>(bits, seed, |be| {
    let le = rev_array(&be);
    let fb = FixedBits::<B>::checked_from_be_bytes(be).expect("masked BE bits must succeed");
    let ne = if cfg!(target_endian = "big") { be } else { le };

    assert_eq!(fb.to_ne_bytes(), ne);
    assert_eq!(FixedBits::<B>::checked_from_ne_bytes(ne), Some(fb));
    if cfg!(target_endian = "big") {
      assert_eq!(fb.to_ne_bytes(), fb.to_be_bytes());
    } else {
      assert_eq!(fb.to_ne_bytes(), fb.to_le_bytes());
    }

    for bit in rem..8 {
      let mut bad_ne = ne;
      if cfg!(target_endian = "big") {
        bad_ne[0] |= 1u8 << bit;
      } else {
        bad_ne[M - 1] |= 1u8 << bit;
      }
      assert_eq!(FixedBits::<B>::checked_from_ne_bytes(bad_ne), None);
    }
  });
}

#[test]
fn fixed_bits_native_order() {
  check_fixed_bits_whole::<U0, 0>(0x6000);
  check_fixed_bits_whole::<U8, 1>(0x6008);
  check_fixed_bits_whole::<U16, 2>(0x6010);
  check_fixed_bits_whole::<U24, 3>(0x6018);
  check_fixed_bits_whole::<U64, 8>(0x6040);
  check_fixed_bits_whole::<U128, 16>(0x6080);
  check_fixed_bits_whole::<U160, 20>(0x60a0);
  check_fixed_bits_whole::<U256, 32>(0x6100);
  check_fixed_bits_whole::<U264, 33>(0x6108);
  check_fixed_bits_whole::<U520, 65>(0x6208);
  check_fixed_bits_whole::<U8192, 1024>(0x6200);

  check_fixed_bits_partial::<U1, 1>(1, 0x6301);
  check_fixed_bits_partial::<U5, 1>(5, 0x6305);
  check_fixed_bits_partial::<U7, 1>(7, 0x6307);
  check_fixed_bits_partial::<U12, 2>(12, 0x630c);
  check_fixed_bits_partial::<U129, 17>(129, 0x6381);
  check_fixed_bits_partial::<U161, 21>(161, 0x63a1);
  check_fixed_bits_partial::<U255, 32>(255, 0x63ff);

  // Asymmetric multi-byte check directly verifying `ne` diverges from the opposite order.
  let raw_be = [0x01u8, 0x02, 0x03, 0x04];
  let raw_le = [0x04u8, 0x03, 0x02, 0x01];
  let b32 = FixedBytes::<U32>::from_be_bytes(raw_be);
  let h32 = FixedHash::<U32>::from_be_bytes(raw_be);
  let bits32 = FixedBits::<U32>::from_be_bytes(raw_be);
  if cfg!(target_endian = "big") {
    assert_eq!(b32.to_ne_bytes(), raw_be);
    assert_ne!(b32.to_ne_bytes(), raw_le);
    assert_eq!(h32.to_ne_bytes(), raw_be);
    assert_ne!(h32.to_ne_bytes(), raw_le);
    assert_eq!(bits32.to_ne_bytes(), raw_be);
    assert_ne!(bits32.to_ne_bytes(), raw_le);
  } else {
    assert_eq!(b32.to_ne_bytes(), raw_le);
    assert_ne!(b32.to_ne_bytes(), raw_be);
    assert_eq!(h32.to_ne_bytes(), raw_le);
    assert_ne!(h32.to_ne_bytes(), raw_be);
    assert_eq!(bits32.to_ne_bytes(), raw_le);
    assert_ne!(bits32.to_ne_bytes(), raw_be);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type BoxBits = FixedBits<U256, Box<[u64; 4]>>;
    let mut raw = [0u8; 32];
    for (i, byte) in raw.iter_mut().enumerate() {
      *byte = (i as u8).wrapping_mul(7).wrapping_add(1);
    }
    let rev = rev_array(&raw);
    let expected = if cfg!(target_endian = "big") {
      raw
    } else {
      rev
    };
    let val = BoxBits::from_be_bytes(raw);
    assert_eq!(val.to_ne_bytes(), expected);
    assert_eq!(BoxBits::from_ne_bytes(expected), val);
    assert_eq!(BoxBits::checked_from_ne_bytes(expected), Some(val));
  }
}

// ---------------------------------------------------------------------------
// 5. Copy buffer length checks: short and long panic, error, unchanged buffer
// ---------------------------------------------------------------------------

#[inline(never)]
fn check_copy_errors<T: FixedByteSeq>(value: &T) {
  let len = T::BYTES;
  let sentinel = 0xa5u8;

  if len > 0 {
    let mut short = vec![sentinel; len - 1];
    assert_eq!(
      value.try_copy_le_bytes_to(&mut short),
      Err(TryFromSliceError::Length)
    );
    assert!(short.iter().all(|&b| b == sentinel));

    let panicked = catch_unwind(AssertUnwindSafe(|| {
      value.copy_le_bytes_to(&mut short);
    }))
    .is_err();
    assert!(panicked, "copy_le_bytes_to must panic on short buffer");
    assert!(short.iter().all(|&b| b == sentinel));
  }

  let mut long = vec![sentinel; len + 1];
  assert_eq!(
    value.try_copy_le_bytes_to(&mut long),
    Err(TryFromSliceError::Length)
  );
  assert!(long.iter().all(|&b| b == sentinel));

  let panicked = catch_unwind(AssertUnwindSafe(|| {
    value.copy_le_bytes_to(&mut long);
  }))
  .is_err();
  assert!(panicked, "copy_le_bytes_to must panic on long buffer");
  assert!(long.iter().all(|&b| b == sentinel));
}

#[inline(never)]
fn check_copy_errors_inherent_u16() {
  let b = FixedBytes::<U16, u16>::from_be_bytes([0x12, 0x34]);
  let h = FixedHash::<U16, u16>::from_be_bytes([0x12, 0x34]);

  let mut short = [0xc3u8; 1];
  assert_eq!(
    b.try_copy_le_bytes_to(&mut short),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(short, [0xc3u8; 1]);
  assert!(catch_unwind(AssertUnwindSafe(|| b.copy_le_bytes_to(&mut short))).is_err());
  assert_eq!(short, [0xc3u8; 1]);

  assert_eq!(
    h.try_copy_le_bytes_to(&mut short),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(short, [0xc3u8; 1]);
  assert!(catch_unwind(AssertUnwindSafe(|| h.copy_le_bytes_to(&mut short))).is_err());
  assert_eq!(short, [0xc3u8; 1]);

  let mut long = [0x3cu8; 3];
  assert_eq!(
    b.try_copy_le_bytes_to(&mut long),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(long, [0x3cu8; 3]);
  assert!(catch_unwind(AssertUnwindSafe(|| b.copy_le_bytes_to(&mut long))).is_err());
  assert_eq!(long, [0x3cu8; 3]);

  assert_eq!(
    h.try_copy_le_bytes_to(&mut long),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(long, [0x3cu8; 3]);
  assert!(catch_unwind(AssertUnwindSafe(|| h.copy_le_bytes_to(&mut long))).is_err());
  assert_eq!(long, [0x3cu8; 3]);
}

#[inline(never)]
fn check_copy_errors_inherent_array() {
  let b = FixedBytes::<U160, [u8; 20]>::repeat_byte(0x7e);
  let h = FixedHash::<U256, [u64; 4]>::repeat_byte(0x5d);

  let mut short_b = [0x99u8; 19];
  assert_eq!(
    b.try_copy_le_bytes_to(&mut short_b),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(short_b, [0x99u8; 19]);
  assert!(catch_unwind(AssertUnwindSafe(|| b.copy_le_bytes_to(&mut short_b))).is_err());
  assert_eq!(short_b, [0x99u8; 19]);

  let mut long_b = [0x99u8; 21];
  assert_eq!(
    b.try_copy_le_bytes_to(&mut long_b),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(long_b, [0x99u8; 21]);
  assert!(catch_unwind(AssertUnwindSafe(|| b.copy_le_bytes_to(&mut long_b))).is_err());
  assert_eq!(long_b, [0x99u8; 21]);

  let mut short_h = [0x66u8; 31];
  assert_eq!(
    h.try_copy_le_bytes_to(&mut short_h),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(short_h, [0x66u8; 31]);
  assert!(catch_unwind(AssertUnwindSafe(|| h.copy_le_bytes_to(&mut short_h))).is_err());
  assert_eq!(short_h, [0x66u8; 31]);

  let mut long_h = [0x66u8; 33];
  assert_eq!(
    h.try_copy_le_bytes_to(&mut long_h),
    Err(TryFromSliceError::Length)
  );
  assert_eq!(long_h, [0x66u8; 33]);
  assert!(catch_unwind(AssertUnwindSafe(|| h.copy_le_bytes_to(&mut long_h))).is_err());
  assert_eq!(long_h, [0x66u8; 33]);
}

#[test]
fn copy_le_bytes_errors_and_unchanged_buffers() {
  check_copy_errors_inherent_u16();
  check_copy_errors_inherent_array();

  check_copy_errors(&FixedBytes::<U0>::ZERO);
  check_copy_errors(&FixedHash::<U0>::ZERO);
  check_copy_errors(&FixedBytes::<U8>::from_be_bytes([0xab]));
  check_copy_errors(&FixedBytes::<U12>::checked_from_be_bytes([0x0a, 0xbc]).unwrap());
  check_copy_errors(&FixedHash::<U129>::checked_from_be_bytes([0x01; 17]).unwrap());
  check_copy_errors(&FixedBytes::<U160>::repeat_byte(0x42));
  check_copy_errors(&FixedHash::<U256>::repeat_byte(0x24));
  check_copy_errors(&FixedBytes::<U16384>::ZERO);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_copy_errors(&FixedBytes::<U256, Box<[u64; 4]>>::repeat_byte(0x11));
    check_copy_errors(&FixedHash::<U160, Rc<[u8; 20]>>::repeat_byte(0x22));
    #[cfg(target_has_atomic = "ptr")]
    check_copy_errors(&FixedBytes::<U256, Arc<[u64; 4]>>::repeat_byte(0x33));
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check_copy_errors(&FixedHash::<U256, TriompheArc<[u64; 4]>>::repeat_byte(0x44));
}

// ---------------------------------------------------------------------------
// 6. `const` items for every inline form
// ---------------------------------------------------------------------------

const C_BE_2: [u8; 2] = [0x12, 0x34];
const C_LE_2: [u8; 2] = [0x34, 0x12];
const C_NE_2: [u8; 2] = if cfg!(target_endian = "big") {
  C_BE_2
} else {
  C_LE_2
};

const C_U12_BE_OK: [u8; 2] = [0x0a, 0xbc];
const C_U12_LE_OK: [u8; 2] = [0xbc, 0x0a];
const C_U12_LE_BAD: [u8; 2] = [0xbc, 0x1a];
const C_U12_NE_OK: [u8; 2] = if cfg!(target_endian = "big") {
  C_U12_BE_OK
} else {
  C_U12_LE_OK
};
const C_U12_NE_BAD: [u8; 2] = if cfg!(target_endian = "big") {
  [0x1a, 0xbc]
} else {
  C_U12_LE_BAD
};

// Native inline `FixedBytes` const items (`u16`).
const C_NATIVE_BYTES_FROM_LE: FixedBytes<U16, u16> = FixedBytes::from_le_bytes(C_LE_2);
const C_NATIVE_BYTES_TO_LE: [u8; 2] = C_NATIVE_BYTES_FROM_LE.to_le_bytes();
const C_NATIVE_BYTES_FROM_NE: FixedBytes<U16, u16> = FixedBytes::from_ne_bytes(C_NE_2);
const C_NATIVE_BYTES_TO_NE: [u8; 2] = C_NATIVE_BYTES_FROM_NE.to_ne_bytes();
const C_NATIVE_BYTES_CHK_LE_OK: Option<FixedBytes<U12, u16>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_OK);
const C_NATIVE_BYTES_CHK_LE_BAD: Option<FixedBytes<U12, u16>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_BAD);
const C_NATIVE_BYTES_CHK_NE_OK: Option<FixedBytes<U12, u16>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_OK);
const C_NATIVE_BYTES_CHK_NE_BAD: Option<FixedBytes<U12, u16>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_BAD);

const fn const_native_bytes_copy_le(x: FixedBytes<U16, u16>) -> [u8; 2] {
  let mut buf = [0u8; 2];
  x.copy_le_bytes_to(&mut buf);
  buf
}

type CopyTryResult = (
  [u8; 2],
  Result<(), TryFromSliceError>,
  Result<(), TryFromSliceError>,
);

const fn const_native_bytes_try_copy_le(x: FixedBytes<U16, u16>) -> CopyTryResult {
  let mut ok_buf = [0u8; 2];
  let ok = x.try_copy_le_bytes_to(&mut ok_buf);
  let mut short = [0xa5u8; 1];
  let err = x.try_copy_le_bytes_to(&mut short);
  (ok_buf, ok, err)
}

const C_NATIVE_BYTES_COPY_LE: [u8; 2] = const_native_bytes_copy_le(C_NATIVE_BYTES_FROM_LE);
const C_NATIVE_BYTES_TRY_COPY_LE: CopyTryResult =
  const_native_bytes_try_copy_le(C_NATIVE_BYTES_FROM_LE);

// Native inline `FixedHash` const items (`u16`).
const C_NATIVE_HASH_FROM_LE: FixedHash<U16, u16> = FixedHash::from_le_bytes(C_LE_2);
const C_NATIVE_HASH_TO_LE: [u8; 2] = C_NATIVE_HASH_FROM_LE.to_le_bytes();
const C_NATIVE_HASH_FROM_NE: FixedHash<U16, u16> = FixedHash::from_ne_bytes(C_NE_2);
const C_NATIVE_HASH_TO_NE: [u8; 2] = C_NATIVE_HASH_FROM_NE.to_ne_bytes();
const C_NATIVE_HASH_CHK_LE_OK: Option<FixedHash<U12, u16>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_OK);
const C_NATIVE_HASH_CHK_LE_BAD: Option<FixedHash<U12, u16>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_BAD);
const C_NATIVE_HASH_CHK_NE_OK: Option<FixedHash<U12, u16>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_OK);
const C_NATIVE_HASH_CHK_NE_BAD: Option<FixedHash<U12, u16>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_BAD);

const fn const_native_hash_copy_le(x: FixedHash<U16, u16>) -> [u8; 2] {
  let mut buf = [0u8; 2];
  x.copy_le_bytes_to(&mut buf);
  buf
}

const fn const_native_hash_try_copy_le(x: FixedHash<U16, u16>) -> CopyTryResult {
  let mut ok_buf = [0u8; 2];
  let ok = x.try_copy_le_bytes_to(&mut ok_buf);
  let mut long = [0xa5u8; 3];
  let err = x.try_copy_le_bytes_to(&mut long);
  (ok_buf, ok, err)
}

const C_NATIVE_HASH_COPY_LE: [u8; 2] = const_native_hash_copy_le(C_NATIVE_HASH_FROM_LE);
const C_NATIVE_HASH_TRY_COPY_LE: CopyTryResult =
  const_native_hash_try_copy_le(C_NATIVE_HASH_FROM_LE);

// Array inline `FixedBytes` const items (`[u8; 2]` and `[u64; 1]`).
const C_ARR_U8_BYTES_FROM_LE: FixedBytes<U16, [u8; 2]> = FixedBytes::from_le_bytes(C_LE_2);
const C_ARR_U8_BYTES_TO_LE: [u8; 2] = C_ARR_U8_BYTES_FROM_LE.to_le_bytes();
const C_ARR_U8_BYTES_FROM_NE: FixedBytes<U16, [u8; 2]> = FixedBytes::from_ne_bytes(C_NE_2);
const C_ARR_U8_BYTES_TO_NE: [u8; 2] = C_ARR_U8_BYTES_FROM_NE.to_ne_bytes();
const C_ARR_U8_BYTES_CHK_LE_OK: Option<FixedBytes<U12, [u8; 2]>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_OK);
const C_ARR_U8_BYTES_CHK_LE_BAD: Option<FixedBytes<U12, [u8; 2]>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_BAD);
const C_ARR_U8_BYTES_CHK_NE_OK: Option<FixedBytes<U12, [u8; 2]>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_OK);
const C_ARR_U8_BYTES_CHK_NE_BAD: Option<FixedBytes<U12, [u8; 2]>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_BAD);

const C_ARR_U64_BYTES_FROM_LE: FixedBytes<U16, [u64; 1]> = FixedBytes::from_le_bytes(C_LE_2);
const C_ARR_U64_BYTES_TO_LE: [u8; 2] = C_ARR_U64_BYTES_FROM_LE.to_le_bytes();
const C_ARR_U64_BYTES_FROM_NE: FixedBytes<U16, [u64; 1]> = FixedBytes::from_ne_bytes(C_NE_2);
const C_ARR_U64_BYTES_TO_NE: [u8; 2] = C_ARR_U64_BYTES_FROM_NE.to_ne_bytes();
const C_ARR_U64_BYTES_CHK_LE_OK: Option<FixedBytes<U12, [u64; 1]>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_OK);
const C_ARR_U64_BYTES_CHK_LE_BAD: Option<FixedBytes<U12, [u64; 1]>> =
  FixedBytes::checked_from_le_bytes(C_U12_LE_BAD);
const C_ARR_U64_BYTES_CHK_NE_OK: Option<FixedBytes<U12, [u64; 1]>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_OK);
const C_ARR_U64_BYTES_CHK_NE_BAD: Option<FixedBytes<U12, [u64; 1]>> =
  FixedBytes::checked_from_ne_bytes(C_U12_NE_BAD);

const fn const_arr_bytes_copy_le(x: FixedBytes<U16, [u64; 1]>) -> [u8; 2] {
  let mut buf = [0u8; 2];
  x.copy_le_bytes_to(&mut buf);
  buf
}

const fn const_arr_bytes_try_copy_le(x: FixedBytes<U16, [u8; 2]>) -> CopyTryResult {
  let mut ok_buf = [0u8; 2];
  let ok = x.try_copy_le_bytes_to(&mut ok_buf);
  let mut short = [0xa5u8; 1];
  let err = x.try_copy_le_bytes_to(&mut short);
  (ok_buf, ok, err)
}

const C_ARR_BYTES_COPY_LE: [u8; 2] = const_arr_bytes_copy_le(C_ARR_U64_BYTES_FROM_LE);
const C_ARR_BYTES_TRY_COPY_LE: CopyTryResult = const_arr_bytes_try_copy_le(C_ARR_U8_BYTES_FROM_LE);

// Array inline `FixedHash` const items (`[u8; 2]` and `[u64; 1]`).
const C_ARR_U8_HASH_FROM_LE: FixedHash<U16, [u8; 2]> = FixedHash::from_le_bytes(C_LE_2);
const C_ARR_U8_HASH_TO_LE: [u8; 2] = C_ARR_U8_HASH_FROM_LE.to_le_bytes();
const C_ARR_U8_HASH_FROM_NE: FixedHash<U16, [u8; 2]> = FixedHash::from_ne_bytes(C_NE_2);
const C_ARR_U8_HASH_TO_NE: [u8; 2] = C_ARR_U8_HASH_FROM_NE.to_ne_bytes();
const C_ARR_U8_HASH_CHK_LE_OK: Option<FixedHash<U12, [u8; 2]>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_OK);
const C_ARR_U8_HASH_CHK_LE_BAD: Option<FixedHash<U12, [u8; 2]>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_BAD);
const C_ARR_U8_HASH_CHK_NE_OK: Option<FixedHash<U12, [u8; 2]>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_OK);
const C_ARR_U8_HASH_CHK_NE_BAD: Option<FixedHash<U12, [u8; 2]>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_BAD);

const C_ARR_U64_HASH_FROM_LE: FixedHash<U16, [u64; 1]> = FixedHash::from_le_bytes(C_LE_2);
const C_ARR_U64_HASH_TO_LE: [u8; 2] = C_ARR_U64_HASH_FROM_LE.to_le_bytes();
const C_ARR_U64_HASH_FROM_NE: FixedHash<U16, [u64; 1]> = FixedHash::from_ne_bytes(C_NE_2);
const C_ARR_U64_HASH_TO_NE: [u8; 2] = C_ARR_U64_HASH_FROM_NE.to_ne_bytes();
const C_ARR_U64_HASH_CHK_LE_OK: Option<FixedHash<U12, [u64; 1]>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_OK);
const C_ARR_U64_HASH_CHK_LE_BAD: Option<FixedHash<U12, [u64; 1]>> =
  FixedHash::checked_from_le_bytes(C_U12_LE_BAD);
const C_ARR_U64_HASH_CHK_NE_OK: Option<FixedHash<U12, [u64; 1]>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_OK);
const C_ARR_U64_HASH_CHK_NE_BAD: Option<FixedHash<U12, [u64; 1]>> =
  FixedHash::checked_from_ne_bytes(C_U12_NE_BAD);

const fn const_arr_hash_copy_le(x: FixedHash<U16, [u64; 1]>) -> [u8; 2] {
  let mut buf = [0u8; 2];
  x.copy_le_bytes_to(&mut buf);
  buf
}

const fn const_arr_hash_try_copy_le(x: FixedHash<U16, [u8; 2]>) -> CopyTryResult {
  let mut ok_buf = [0u8; 2];
  let ok = x.try_copy_le_bytes_to(&mut ok_buf);
  let mut long = [0xa5u8; 3];
  let err = x.try_copy_le_bytes_to(&mut long);
  (ok_buf, ok, err)
}

const C_ARR_HASH_COPY_LE: [u8; 2] = const_arr_hash_copy_le(C_ARR_U64_HASH_FROM_LE);
const C_ARR_HASH_TRY_COPY_LE: CopyTryResult = const_arr_hash_try_copy_le(C_ARR_U8_HASH_FROM_LE);

#[test]
fn const_inline_forms() {
  assert_eq!(C_NATIVE_BYTES_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_NATIVE_BYTES_TO_LE, C_LE_2);
  assert_eq!(C_NATIVE_BYTES_FROM_NE, C_NATIVE_BYTES_FROM_LE);
  assert_eq!(C_NATIVE_BYTES_TO_NE, C_NE_2);
  assert_eq!(
    C_NATIVE_BYTES_CHK_LE_OK,
    FixedBytes::<U12, u16>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_NATIVE_BYTES_CHK_LE_BAD, None);
  assert_eq!(C_NATIVE_BYTES_CHK_NE_OK, C_NATIVE_BYTES_CHK_LE_OK);
  assert_eq!(C_NATIVE_BYTES_CHK_NE_BAD, None);
  assert_eq!(C_NATIVE_BYTES_COPY_LE, C_LE_2);
  assert_eq!(
    C_NATIVE_BYTES_TRY_COPY_LE,
    (C_LE_2, Ok(()), Err(TryFromSliceError::Length))
  );

  assert_eq!(C_NATIVE_HASH_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_NATIVE_HASH_TO_LE, C_LE_2);
  assert_eq!(C_NATIVE_HASH_FROM_NE, C_NATIVE_HASH_FROM_LE);
  assert_eq!(C_NATIVE_HASH_TO_NE, C_NE_2);
  assert_eq!(
    C_NATIVE_HASH_CHK_LE_OK,
    FixedHash::<U12, u16>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_NATIVE_HASH_CHK_LE_BAD, None);
  assert_eq!(C_NATIVE_HASH_CHK_NE_OK, C_NATIVE_HASH_CHK_LE_OK);
  assert_eq!(C_NATIVE_HASH_CHK_NE_BAD, None);
  assert_eq!(C_NATIVE_HASH_COPY_LE, C_LE_2);
  assert_eq!(
    C_NATIVE_HASH_TRY_COPY_LE,
    (C_LE_2, Ok(()), Err(TryFromSliceError::Length))
  );

  assert_eq!(C_ARR_U8_BYTES_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_ARR_U8_BYTES_TO_LE, C_LE_2);
  assert_eq!(C_ARR_U8_BYTES_FROM_NE, C_ARR_U8_BYTES_FROM_LE);
  assert_eq!(C_ARR_U8_BYTES_TO_NE, C_NE_2);
  assert_eq!(
    C_ARR_U8_BYTES_CHK_LE_OK,
    FixedBytes::<U12, [u8; 2]>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_ARR_U8_BYTES_CHK_LE_BAD, None);
  assert_eq!(C_ARR_U8_BYTES_CHK_NE_OK, C_ARR_U8_BYTES_CHK_LE_OK);
  assert_eq!(C_ARR_U8_BYTES_CHK_NE_BAD, None);

  assert_eq!(C_ARR_U64_BYTES_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_ARR_U64_BYTES_TO_LE, C_LE_2);
  assert_eq!(C_ARR_U64_BYTES_FROM_NE, C_ARR_U64_BYTES_FROM_LE);
  assert_eq!(C_ARR_U64_BYTES_TO_NE, C_NE_2);
  assert_eq!(
    C_ARR_U64_BYTES_CHK_LE_OK,
    FixedBytes::<U12, [u64; 1]>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_ARR_U64_BYTES_CHK_LE_BAD, None);
  assert_eq!(C_ARR_U64_BYTES_CHK_NE_OK, C_ARR_U64_BYTES_CHK_LE_OK);
  assert_eq!(C_ARR_U64_BYTES_CHK_NE_BAD, None);
  assert_eq!(C_ARR_BYTES_COPY_LE, C_LE_2);
  assert_eq!(
    C_ARR_BYTES_TRY_COPY_LE,
    (C_LE_2, Ok(()), Err(TryFromSliceError::Length))
  );

  assert_eq!(C_ARR_U8_HASH_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_ARR_U8_HASH_TO_LE, C_LE_2);
  assert_eq!(C_ARR_U8_HASH_FROM_NE, C_ARR_U8_HASH_FROM_LE);
  assert_eq!(C_ARR_U8_HASH_TO_NE, C_NE_2);
  assert_eq!(
    C_ARR_U8_HASH_CHK_LE_OK,
    FixedHash::<U12, [u8; 2]>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_ARR_U8_HASH_CHK_LE_BAD, None);
  assert_eq!(C_ARR_U8_HASH_CHK_NE_OK, C_ARR_U8_HASH_CHK_LE_OK);
  assert_eq!(C_ARR_U8_HASH_CHK_NE_BAD, None);

  assert_eq!(C_ARR_U64_HASH_FROM_LE.to_be_bytes(), C_BE_2);
  assert_eq!(C_ARR_U64_HASH_TO_LE, C_LE_2);
  assert_eq!(C_ARR_U64_HASH_FROM_NE, C_ARR_U64_HASH_FROM_LE);
  assert_eq!(C_ARR_U64_HASH_TO_NE, C_NE_2);
  assert_eq!(
    C_ARR_U64_HASH_CHK_LE_OK,
    FixedHash::<U12, [u64; 1]>::checked_from_be_bytes(C_U12_BE_OK)
  );
  assert_eq!(C_ARR_U64_HASH_CHK_LE_BAD, None);
  assert_eq!(C_ARR_U64_HASH_CHK_NE_OK, C_ARR_U64_HASH_CHK_LE_OK);
  assert_eq!(C_ARR_U64_HASH_CHK_NE_BAD, None);
  assert_eq!(C_ARR_HASH_COPY_LE, C_LE_2);
  assert_eq!(
    C_ARR_HASH_TRY_COPY_LE,
    (C_LE_2, Ok(()), Err(TryFromSliceError::Length))
  );
}
