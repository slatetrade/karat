//! Tests of the shared integer generator and shrinking chains in [`super`].

use std::{collections::BTreeSet, vec, vec::Vec};

use num_bigint::{BigInt, Sign};
use typenum::{U0, U1, U7, U8, U63, U64, U65, U100, U128, U256, U4096};

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use super::bits_shrink_candidate;
use super::{bits, int, nonzero_int_generate, nonzero_uint_generate, uint};
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use crate::sample::tests::{bytes_candidates, bytes_simplicity};
use crate::{
  ArrayInteger, FitsBits, FixedBits, FixedByteSeq, FixedBytes, FixedInteger, Int, IntRepr,
  IntegerBits, IntegerBytes, NativeInteger, Uint, UintRepr, bigint,
  layout::Token,
  sample::{
    self, Source,
    tests::{SAMPLES, SplitMix},
  },
  width::{IntCore, UintCore},
};

/// Number of samples drawn for integer distribution tests.
pub(crate) const INT_SAMPLES: usize = SAMPLES;

/// Checks that a drawn `Uint` value is canonical: `fits_bits` holds, and `checked_from_limbs` /
/// `try_new` gives the exact same value back.
pub(crate) fn assert_canonical_uint_array<B, L, const N: usize>(v: &Uint<B, [L; N]>)
where
  B: FitsBits<[L; N]>,
  [L; N]: crate::InlineUintRepr,
  Uint<B, [L; N]>: ArrayInteger<Array = [L; N]> + PartialEq + core::fmt::Debug,
{
  let limbs = v.to_limbs();
  assert_eq!(
    Uint::<B, [L; N]>::checked_from_limbs(limbs).as_ref(),
    Some(v)
  );
}

/// Checks canonicality for an `Int` over `[L; N]`.
pub(crate) fn assert_canonical_int_array<B, L, const N: usize>(v: &Int<B, [L; N]>)
where
  B: FitsBits<[L; N]>,
  [L; N]: crate::InlineIntRepr,
  Int<B, [L; N]>: ArrayInteger<Array = [L; N]> + PartialEq + core::fmt::Debug,
{
  let limbs = v.to_limbs();
  assert_eq!(
    Int::<B, [L; N]>::checked_from_limbs(limbs).as_ref(),
    Some(v)
  );
}

/// Checks canonicality for any `Uint<B, R>` or `Int<B, R>` with a native storage via
/// `try_new(value())`.
pub(crate) fn assert_canonical_native<T: NativeInteger + PartialEq + core::fmt::Debug>(v: T) {
  assert_eq!(T::try_new(v.value()), Ok(v));
}

/// Converts any `Uint<B, R>` to `BigInt` via its 64-bit words.
pub(crate) fn uint_to_big<B: FitsBits<R>, R: UintRepr>(v: &Uint<B, R>) -> BigInt {
  let words = B::U32.div_ceil(64) as usize;
  let limbs: Vec<u64> = (0..words).map(|i| v.repr.word(i, Token::new())).collect();
  bigint::from_limbs(&limbs, false)
}

/// Converts any `Int<B, R>` to `BigInt` via its 64-bit words (two's complement).
pub(crate) fn int_to_big<B: FitsBits<R>, R: IntRepr>(v: &Int<B, R>) -> BigInt {
  let words = B::U32.div_ceil(64) as usize;
  if words == 0 {
    return BigInt::ZERO;
  }
  let limbs: Vec<u64> = (0..words).map(|i| v.repr.word(i, Token::new())).collect();
  let val = bigint::from_limbs(&limbs, true);
  let total_bits = (words as u32) * 64;
  if B::U32 < total_bits {
    // Verify sign extension matches logical `B::U32` range.
    let min = bigint::min(B::U32, true);
    let max = bigint::max(B::U32, true);
    assert!(
      val >= min && val <= max,
      "Int<U{}> value {val} out of range [{min}, {max}]",
      B::U32
    );
  }
  val
}

/// Checks canonicality of any `Uint<B, R>` via `fits_bits` and checked big-endian byte round-trip.
pub(crate) fn assert_canonical_uint<B: FitsBits<R>, R: UintRepr + Clone>(v: &Uint<B, R>) {
  assert!(
    v.repr.fits_bits(B::U32, Token::new()),
    "Uint<U{}> not canonical: {v:?}",
    B::U32
  );
  let mut buf = vec![0u8; Uint::<B, R>::BYTES];
  v.copy_be_bytes_to(&mut buf);
  assert_eq!(Uint::<B, R>::checked_from_be_slice(&buf).as_ref(), Some(v));
}

/// Checks canonicality of any `Int<B, R>` via `fits_bits` and checked big-endian byte round-trip.
pub(crate) fn assert_canonical_int<B: FitsBits<R>, R: IntRepr + Clone>(v: &Int<B, R>) {
  assert!(
    v.repr.fits_bits(B::U32, Token::new()),
    "Int<U{}> not canonical: {v:?}",
    B::U32
  );
  let mut buf = vec![0u8; Int::<B, R>::BYTES];
  v.copy_be_bytes_to(&mut buf);
  assert_eq!(Int::<B, R>::checked_from_be_slice(&buf).as_ref(), Some(v));
}

/// Checks distribution properties for a batch of drawn `Uint<B, R>` values:
/// canonicality, all applicable edges (`0`, `1`, `MAX`, powers of two, `2^k - 1`, `2^k + 1`),
/// and short + long bit lengths.
pub(crate) fn check_uint_values<B: FitsBits<R>, R: UintRepr + Clone>(
  name: &str,
  values: &[Uint<B, R>],
) {
  let bits = B::U32;
  let mut seen = BTreeSet::new();
  let mut short_len = false;
  let mut long_len = false;
  let mut saw_pow2 = false;
  let mut saw_pow2_m1 = false;
  let mut saw_pow2_p1 = false;
  let max = bigint::max(bits, false);
  for v in values {
    assert_canonical_uint(v);
    let big = uint_to_big(v);
    assert!(
      big >= BigInt::ZERO && big <= max,
      "{name}: {big} out of range"
    );
    if bits >= 1 {
      let blen = v.highest_one().map_or(0, |h| h + 1);
      if blen <= (bits / 4).max(1) {
        short_len = true;
      }
      if blen >= (bits * 3 / 4).max(1) {
        long_len = true;
      }
      if v.count_ones() == 1 {
        saw_pow2 = true;
      }
      if blen > 0 && v.count_ones() == blen {
        saw_pow2_m1 = true;
      }
      if bits >= 2 && blen >= 2 && v.count_ones() == 2 && v.bit(0) {
        saw_pow2_p1 = true;
      }
    }
    if bits <= 256 {
      seen.insert(big);
    } else if v.is_zero() || big == BigInt::from(1u8) || big == max {
      seen.insert(big);
    }
  }
  if bits == 0 {
    assert!(
      values.iter().all(|v| v.is_zero()),
      "{name}: U0 must be zero"
    );
    return;
  }
  assert!(seen.contains(&BigInt::ZERO), "{name}: missing 0");
  assert!(seen.contains(&BigInt::from(1u8)), "{name}: missing 1");
  assert!(seen.contains(&max), "{name}: missing MAX");
  assert!(saw_pow2, "{name}: missing 2^k");
  assert!(saw_pow2_m1, "{name}: missing 2^k - 1");
  if bits >= 2 {
    assert!(saw_pow2_p1, "{name}: missing 2^k + 1");
  }
  assert!(
    short_len && long_len,
    "{name}: missing short/long bit lengths"
  );
}

/// Checks distribution properties for a batch of drawn `Int<B, R>` values:
/// canonicality, both signs (for `bits >= 2`), all applicable edges (`0`, `1`, `-1`, `MIN`, `MAX`,
/// `±2^k`, `±(2^k - 1)`, `±(2^k + 1)`), and short + long magnitudes.
pub(crate) fn check_int_values<B: FitsBits<R>, R: IntRepr + Clone>(
  name: &str,
  values: &[Int<B, R>],
) {
  let bits = B::U32;
  let mut seen = BTreeSet::new();
  let mut saw_pos = false;
  let mut saw_neg = false;
  let mut short_len = false;
  let mut long_len = false;
  let mut saw_pow2 = false;
  let mut saw_pow2_m1 = false;
  let mut saw_pow2_p1 = false;
  let min = bigint::min(bits, true);
  let max = bigint::max(bits, true);
  for v in values {
    assert_canonical_int(v);
    let big = int_to_big(v);
    assert!(big >= min && big <= max, "{name}: {big} out of range");
    saw_pos |= big.sign() == Sign::Plus;
    saw_neg |= big.sign() == Sign::Minus;
    if bits >= 2 {
      let mag = big.magnitude();
      let blen = mag.bits() as u32;
      if blen > 0 {
        if blen <= ((bits - 1) / 4).max(1) {
          short_len = true;
        }
        if blen >= ((bits - 1) * 3 / 4).max(1) {
          long_len = true;
        }
        let ones = mag.count_ones();
        if ones == 1 {
          saw_pow2 = true;
        }
        if ones == u64::from(blen) {
          saw_pow2_m1 = true;
        }
        if bits >= 3 && blen >= 2 && ones == 2 && mag.bit(0) {
          saw_pow2_p1 = true;
        }
      }
    }
    if bits <= 256 {
      seen.insert(big);
    } else if v.is_zero()
      || big == BigInt::from(1i8)
      || big == BigInt::from(-1i8)
      || big == min
      || big == max
    {
      seen.insert(big);
    }
  }
  if bits == 0 {
    assert!(
      values.iter().all(|v| v.is_zero()),
      "{name}: I0 must be zero"
    );
    return;
  }
  assert!(seen.contains(&BigInt::ZERO), "{name}: missing 0");
  assert!(seen.contains(&BigInt::from(-1i8)), "{name}: missing -1");
  assert!(seen.contains(&min), "{name}: missing MIN");
  assert!(seen.contains(&max), "{name}: missing MAX");
  assert!(saw_neg, "{name}: missing negative values");
  if bits >= 2 {
    assert!(seen.contains(&BigInt::from(1i8)), "{name}: missing 1");
    assert!(saw_pos, "{name}: missing positive values");
    assert!(saw_pow2, "{name}: missing ±2^k");
    assert!(saw_pow2_m1, "{name}: missing ±(2^k - 1)");
    assert!(
      short_len && long_len,
      "{name}: missing short/long magnitudes"
    );
  }
  if bits >= 3 {
    assert!(saw_pow2_p1, "{name}: missing ±(2^k + 1)");
  }
}

fn draw_uint<B: FitsBits<R>, R: UintRepr>(source: &mut impl Source) -> Uint<B, R> {
  Uint::wrap(R::from_inline(&uint::<B, R>(source), Token::new()))
}

fn draw_int<B: FitsBits<R>, R: IntRepr>(source: &mut impl Source) -> Int<B, R> {
  Int::wrap(R::from_inline(&int::<B, R>(source), Token::new()))
}

#[test]
fn uint_and_int_cover_all_widths_storages_edges_and_canonicality() {
  macro_rules! check_u_native {
    ($b:ty, $r:ty) => {{
      let mut rng = SplitMix(0x5eed_1001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let values: Vec<Uint<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_uint(&mut rng)).collect();
      for &v in &values {
        assert_canonical_native(v);
      }
      check_uint_values(stringify!(Uint<$b, $r>), &values);
    }};
  }
  macro_rules! check_i_native {
    ($b:ty, $r:ty) => {{
      let mut rng = SplitMix(0x5eed_2001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let values: Vec<Int<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_int(&mut rng)).collect();
      for &v in &values {
        assert_canonical_native(v);
      }
      check_int_values(stringify!(Int<$b, $r>), &values);
    }};
  }
  macro_rules! check_u_array {
    ($b:ty, $r:ty) => {{
      let mut rng = SplitMix(0x5eed_3001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let values: Vec<Uint<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_uint(&mut rng)).collect();
      for v in &values {
        assert_canonical_uint_array(v);
      }
      check_uint_values(stringify!(Uint<$b, $r>), &values);
    }};
  }
  macro_rules! check_i_array {
    ($b:ty, $r:ty) => {{
      let mut rng = SplitMix(0x5eed_4001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let values: Vec<Int<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_int(&mut rng)).collect();
      for v in &values {
        assert_canonical_int_array(v);
      }
      check_int_values(stringify!(Int<$b, $r>), &values);
    }};
  }

  // Native storages across 1, 7, 8, 63, 64, 65, 100, 128 bits.
  check_u_native!(U1, u8);
  check_u_native!(U7, u8);
  check_u_native!(U8, u8);
  check_u_native!(U63, u64);
  check_u_native!(U64, u64);
  check_u_native!(U65, u128);
  check_u_native!(U100, u128);
  check_u_native!(U128, u128);

  check_i_native!(U1, i8);
  check_i_native!(U7, i8);
  check_i_native!(U8, i8);
  check_i_native!(U63, i64);
  check_i_native!(U64, i64);
  check_i_native!(U65, i128);
  check_i_native!(U100, i128);
  check_i_native!(U128, i128);

  // `[u8; N]` and `[u64; N]` arrays across 0, 1, 7, 8, 63, 64, 65, 100, 128, 256, 4096 bits.
  check_u_array!(U0, [u8; 0]);
  check_u_array!(U0, [u64; 0]);
  check_u_array!(U1, [u8; 1]);
  check_u_array!(U7, [u8; 1]);
  check_u_array!(U8, [u8; 1]);
  check_u_array!(U63, [u8; 8]);
  check_u_array!(U64, [u64; 1]);
  check_u_array!(U65, [u8; 9]);
  check_u_array!(U65, [u64; 2]);
  check_u_array!(U100, [u8; 13]);
  check_u_array!(U100, [u64; 2]);
  check_u_array!(U128, [u64; 2]);
  check_u_array!(U256, [u64; 4]);
  check_u_array!(U4096, [u64; 64]);

  check_i_array!(U0, [u8; 0]);
  check_i_array!(U0, [u64; 0]);
  check_i_array!(U1, [u8; 1]);
  check_i_array!(U7, [u8; 1]);
  check_i_array!(U8, [u8; 1]);
  check_i_array!(U63, [u8; 8]);
  check_i_array!(U64, [u64; 1]);
  check_i_array!(U65, [u8; 9]);
  check_i_array!(U65, [u64; 2]);
  check_i_array!(U100, [u8; 13]);
  check_i_array!(U100, [u64; 2]);
  check_i_array!(U128, [u64; 2]);
  check_i_array!(U256, [u64; 4]);
  check_i_array!(U4096, [u64; 64]);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_are_canonical_and_cover_edges() {
  use std::{boxed::Box, rc::Rc};

  macro_rules! check_heap {
    ($b:ty, $r:ty) => {{
      let mut rng_u = SplitMix(0x5eed_5001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let u_vals: Vec<Uint<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_uint(&mut rng_u)).collect();
      for v in &u_vals {
        let limbs = v.to_limbs();
        assert_eq!(Uint::<$b, $r>::checked_from_limbs(limbs).as_ref(), Some(v));
      }
      check_uint_values(stringify!(Uint<$b, $r>), &u_vals);

      let mut rng_i = SplitMix(0x5eed_6001 ^ u64::from(<$b as typenum::Unsigned>::U32));
      let i_vals: Vec<Int<$b, $r>> = (0..INT_SAMPLES).map(|_| draw_int(&mut rng_i)).collect();
      for v in &i_vals {
        let limbs = v.to_limbs();
        assert_eq!(Int::<$b, $r>::checked_from_limbs(limbs).as_ref(), Some(v));
      }
      check_int_values(stringify!(Int<$b, $r>), &i_vals);
    }};
  }

  check_heap!(U0, Box<[u64; 0]>);
  check_heap!(U1, Box<[u8; 1]>);
  check_heap!(U7, Box<[u8; 1]>);
  check_heap!(U65, Box<[u64; 2]>);
  check_heap!(U256, Box<[u64; 4]>);
  check_heap!(U256, Rc<[u64; 4]>);
  check_heap!(U4096, Box<[u64; 64]>);
  check_heap!(U4096, Rc<[u64; 64]>);
}

#[test]
fn nonzero_one_bit_signed_is_always_minus_one_and_never_zero() {
  let mut rng = SplitMix(0x5eed_7001);
  for _ in 0..512 {
    let u1 = nonzero_uint_generate::<u8>(&mut rng, 1);
    assert_eq!(u1, 1);
    let i1 = nonzero_int_generate::<i8>(&mut rng, 1);
    assert_eq!(i1, -1);
    let i1_arr = nonzero_int_generate::<[u8; 1]>(&mut rng, 1);
    assert_eq!(i1_arr, [0xff]);
    let u7 = nonzero_uint_generate::<u8>(&mut rng, 7);
    assert!((1..=127).contains(&u7));
    let i7 = nonzero_int_generate::<i8>(&mut rng, 7);
    assert!(i7 != 0 && (-64..=63).contains(&i7));
  }
}

#[test]
fn fixed_bits_matches_fixed_bytes_from_same_source() {
  fn check_agree<B, Rb, Ru>()
  where
    B: crate::FitsBytes<Rb> + FitsBits<Ru>,
    Rb: crate::BytesRepr,
    Ru: UintRepr + Clone,
  {
    let mut rng_a = SplitMix(0x5eed_8001 ^ u64::from(B::U32));
    let mut rng_b = SplitMix(0x5eed_8001 ^ u64::from(B::U32));
    let mut fb_buf = vec![0u8; FixedBytes::<B, Rb>::BYTES];
    let mut bits_buf = vec![0u8; FixedBits::<B, Ru>::BYTES];
    for _ in 0..512 {
      let fb = FixedBytes::<B, Rb>::wrap(Rb::from_inline(
        &sample::bytes::<B, Rb>(&mut rng_a),
        Token::new(),
      ));
      let bits_val = FixedBits::<B, Ru>::from_uint(Uint::wrap(Ru::from_inline(
        &bits::<B, Ru>(&mut rng_b),
        Token::new(),
      )));
      fb.copy_be_bytes_to(&mut fb_buf);
      bits_val.as_uint().copy_be_bytes_to(&mut bits_buf);
      assert_eq!(bits_buf, fb_buf, "width U{}", B::U32);
    }
  }

  check_agree::<U0, [u8; 0], [u64; 0]>();
  check_agree::<U8, u8, u8>();
  check_agree::<U64, u64, u64>();
  check_agree::<U128, u128, u128>();
  check_agree::<U256, [u8; 32], [u64; 4]>();
  check_agree::<U4096, [u64; 64], [u64; 64]>();
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[test]
fn fixed_bits_shrink_candidates_match_reference() {
  fn check_one<B: FitsBits<R>, R: UintRepr + Clone>(value: &FixedBits<B, R>) {
    let mut raw = vec![0u8; FixedBits::<B, R>::BYTES];
    value.as_uint().copy_be_bytes_to(&mut raw);
    let expected = bytes_candidates(&raw);
    let actual: Vec<Vec<u8>> = (0..)
      .map_while(|i| bits_shrink_candidate(value.as_uint().repr.inline(Token::new()), B::U32, i))
      .map(|inline| {
        let u = Uint::<B, R>::wrap(R::from_inline(&inline, Token::new()));
        let mut buf = vec![0u8; FixedBits::<B, R>::BYTES];
        u.copy_be_bytes_to(&mut buf);
        buf
      })
      .collect();
    assert_eq!(actual, expected, "{value}");
    let orig = bytes_simplicity(&raw);
    let mut prev = None;
    for cand in &actual {
      let s = bytes_simplicity(cand);
      assert!(s < orig, "{cand:?} not simpler than {raw:?}");
      if let Some(p) = prev {
        assert!(p < s, "candidates not strictly ordered");
      }
      prev = Some(s);
    }
  }

  check_one(&FixedBits::<U0>::ZERO);
  check_one(&FixedBits::<U1>::ZERO);
  check_one(&FixedBits::<U1>::from_uint(Uint::<U1>::ONE));
  check_one(&FixedBits::<U8>::from_uint(Uint::<U8>::new(0xa5)));
  check_one(&FixedBits::<U64>::from_uint(Uint::<U64>::new(0x0012_0056)));
  check_one(&FixedBits::<U256>::from_uint(Uint::<U256>::MAX));
}
