//! Integration tests for the `zeroize` (`1`, `no_std`) feature.
#![cfg(feature = "zeroize")]

use core::sync::atomic::Ordering;

use ::zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
use karat::{
  AtomicDecimal, AtomicI7, AtomicU48, B8, B32, B64, B128, B160, B256, B2048, Decimal, Down,
  FixedBits, FixedBytes, FixedHash, Float, H1, H32, H64, H128, H160, H256, H512, H2048, HalfEven,
  Int, MontyParams, NonZeroI1, NonZeroI7, NonZeroI256, NonZeroI4096, NonZeroInt, NonZeroU1,
  NonZeroU7, NonZeroU256, NonZeroU4096, NonZeroUint, Rounded, RoundingMode, Saturating, Scaled,
  Uint, Up, Wrapping, X87,
  aliases::{f16, f128},
  b0, b1, b8, b32, b64, b128, b256, b4096, bf16,
  db::{CanonicalText, Coefficient, OrderedBytes},
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80, i0, i1, i7, i256, i1024, i4096,
  traits::{BytesReprMut, IntReprMut, MutableStorage, UintReprMut},
  typenum::{
    U0, U1, U7, U8, U9, U10, U12, U15, U16, U18, U20, U24, U32, U60, U64, U100, U128, U197, U200,
    U207, U256, U308, U4096,
  },
  u0, u1, u7, u48, u256, u320, u1024, u4096,
  web3::{Address, Pubkey},
};

/// Asserts at compile time that `T` implements `ZeroizeOnDrop`.
fn assert_zeroize_on_drop<T: ZeroizeOnDrop>(_: &T) {}

/// Generic zeroize helpers verifying minimal trait bounds (no `FitsBits`, `FitsBytes`, or `Layout`
/// required).
fn wipe_uint<B, R: UintReprMut>(value: &mut Uint<B, R>) {
  value.zeroize();
}

fn wipe_int<B, R: IntReprMut>(value: &mut Int<B, R>) {
  value.zeroize();
}

fn wipe_fixed_bits<B, R: UintReprMut>(value: &mut FixedBits<B, R>) {
  value.zeroize();
}

fn wipe_fixed_bytes<B, R: BytesReprMut>(value: &mut FixedBytes<B, R>) {
  value.zeroize();
}

fn wipe_fixed_hash<B, R: BytesReprMut>(value: &mut FixedHash<B, R>) {
  value.zeroize();
}

fn wipe_decimal<I, F, R: MutableStorage>(value: &mut Decimal<I, F, R>) {
  value.zeroize();
}

fn wipe_scaled<D: Zeroize>(value: &mut Scaled<D>) {
  value.zeroize();
}

fn wipe_rounded<D: Zeroize, P>(value: &mut Rounded<D, P>) {
  value.zeroize();
}

fn wipe_wrapping<T: Zeroize>(value: &mut Wrapping<T>) {
  value.zeroize();
}

fn wipe_saturating<T: Zeroize>(value: &mut Saturating<T>) {
  value.zeroize();
}

fn wipe_ordered_bytes<T: Zeroize>(value: &mut OrderedBytes<T>) {
  value.zeroize();
}

fn wipe_canonical_text<T: Zeroize>(value: &mut CanonicalText<T>) {
  value.zeroize();
}

fn wipe_coefficient<T: Zeroize>(value: &mut Coefficient<T>) {
  value.zeroize();
}

/// Autoref probe confirming whether a type implements `zeroize::Zeroize` without relying on
/// compiler-version-sensitive diagnostic snapshots.
struct ZeroizeProbe<T>(core::marker::PhantomData<T>);

trait ImplementsZeroize {
  fn implements_zeroize(&self) -> bool;
}

impl<T: Zeroize> ImplementsZeroize for ZeroizeProbe<T> {
  fn implements_zeroize(&self) -> bool {
    true
  }
}

trait DoesNotImplementZeroize {
  fn implements_zeroize(&self) -> bool;
}

impl<T> DoesNotImplementZeroize for &ZeroizeProbe<T> {
  fn implements_zeroize(&self) -> bool {
    false
  }
}

macro_rules! implements_zeroize {
  ($ty:ty) => {{
    let probe = &crate::ZeroizeProbe::<$ty>(core::marker::PhantomData);
    probe.implements_zeroize()
  }};
}

#[test]
fn uint_and_int_inline_zeroize() {
  // Zero-bit widths across multiple limb array types.
  let mut zu0 = u0::ZERO;
  zu0.zeroize();
  assert_eq!(zu0, u0::ZERO);

  let mut zi0 = i0::ZERO;
  zi0.zeroize();
  assert_eq!(zi0, i0::ZERO);

  let mut zu0_bytes = Uint::<U0, [u8; 0]>::ZERO;
  zu0_bytes.zeroize();
  assert_eq!(zu0_bytes, Uint::<U0, [u8; 0]>::ZERO);

  let mut zi0_u128 = Int::<U0, [u128; 0]>::ZERO;
  zi0_u128.zeroize();
  assert_eq!(zi0_u128, Int::<U0, [u128; 0]>::ZERO);

  // Native primitive storages, including 1-bit and partial-width signed negative values whose
  // sign-extended unused bits are all 1.
  let mut v_u1 = u1::ONE;
  v_u1.zeroize();
  assert_eq!(v_u1, u1::ZERO);

  let mut v_u7 = u7::MAX;
  v_u7.zeroize();
  assert_eq!(v_u7, u7::ZERO);

  let mut v_u8 = Uint::<U8>::new(0xab);
  v_u8.zeroize();
  assert_eq!(v_u8, Uint::<U8>::ZERO);

  let mut v_u16 = Uint::<U16>::new(0x1234);
  v_u16.zeroize();
  assert_eq!(v_u16, Uint::<U16>::ZERO);

  let mut v_u32 = Uint::<U32>::new(0xdead_beef);
  v_u32.zeroize();
  assert_eq!(v_u32, Uint::<U32>::ZERO);

  let mut v_u64 = Uint::<U64>::new(0x0123_4567_89ab_cdef);
  v_u64.zeroize();
  assert_eq!(v_u64, Uint::<U64>::ZERO);

  let mut v_u128 = Uint::<U128>::MAX;
  v_u128.zeroize();
  assert_eq!(v_u128, Uint::<U128>::ZERO);

  let mut v_i1 = i1::MIN;
  v_i1.zeroize();
  assert_eq!(v_i1, i1::ZERO);
  assert_eq!(v_i1.to_bits(), 0);

  let mut v_i7 = i7::new(-1);
  v_i7.zeroize();
  assert_eq!(v_i7, i7::ZERO);
  assert_eq!(v_i7.to_bits(), 0);

  let mut v_i8 = Int::<U8>::MIN;
  v_i8.zeroize();
  assert_eq!(v_i8, Int::<U8>::ZERO);

  let mut v_i16 = Int::<U16>::MIN;
  v_i16.zeroize();
  assert_eq!(v_i16, Int::<U16>::ZERO);

  let mut v_i32 = Int::<U32>::MIN;
  v_i32.zeroize();
  assert_eq!(v_i32, Int::<U32>::ZERO);

  let mut v_i64 = Int::<U64>::MIN;
  v_i64.zeroize();
  assert_eq!(v_i64, Int::<U64>::ZERO);

  let mut v_i128 = Int::<U128>::MIN;
  v_i128.zeroize();
  assert_eq!(v_i128, Int::<U128>::ZERO);

  // All five inline limb array types (`u8`, `u16`, `u32`, `u64`, `u128`) and partial widths.
  let mut u24_b8 = Uint::<U24, [u8; 3]>::from_limbs([0x12, 0x34, 0x56]);
  u24_b8.zeroize();
  assert_eq!(u24_b8.to_limbs(), [0u8; 3]);

  let mut u32_b16 = Uint::<U32, [u16; 2]>::from_limbs([0xabcd, 0xef01]);
  u32_b16.zeroize();
  assert_eq!(u32_b16.to_limbs(), [0u16; 2]);

  let mut u64_b32 = Uint::<U64, [u32; 2]>::from_limbs([0x1234_5678, 0x9abc_def0]);
  u64_b32.zeroize();
  assert_eq!(u64_b32.to_limbs(), [0u32; 2]);

  let mut u200 = Uint::<U200, [u64; 4]>::checked_from_limbs([1, 2, 3, 0xff]).unwrap();
  u200.zeroize();
  assert_eq!(u200.to_limbs(), [0u64; 4]);

  let mut i200 = Int::<U200, [u64; 4]>::checked_from_limbs([u64::MAX; 4]).unwrap();
  i200.zeroize();
  assert_eq!(i200.to_limbs(), [0u64; 4]);

  let mut i7_wide = Int::<U7, [u64; 1]>::checked_from_limbs([u64::MAX]).unwrap();
  i7_wide.zeroize();
  assert_eq!(i7_wide.to_limbs(), [0u64; 1]);

  let mut u256_b128 = Uint::<U256, [u128; 2]>::from_limbs([u128::MAX, 0xdead_beef]);
  u256_b128.zeroize();
  assert_eq!(u256_b128.to_limbs(), [0u128; 2]);

  // 4096-bit wide integers.
  let mut wide_u = u4096::MAX;
  wide_u.zeroize();
  assert_eq!(wide_u, u4096::ZERO);
  assert_eq!(wide_u.to_limbs(), [0u64; 64]);

  let mut wide_i = -i4096::ONE;
  wide_i.zeroize();
  assert_eq!(wide_i, i4096::ZERO);
  assert_eq!(wide_i.to_limbs(), [0u64; 64]);

  // `Zeroizing<T>`, `ZeroizeOnDrop`, arrays, slices, and `Option`.
  let mut secret = Zeroizing::new(u256::MAX);
  assert_zeroize_on_drop(&secret);
  assert!(!secret.is_zero());
  secret.zeroize();
  assert!(secret.is_zero());

  let mut arr = [u256::MAX; 4];
  arr.zeroize();
  assert_eq!(arr, [u256::ZERO; 4]);

  let mut slice_buf = [i256::MIN, -i256::ONE, i256::MAX];
  slice_buf.iter_mut().zeroize();
  assert_eq!(slice_buf, [i256::ZERO; 3]);

  let mut opt = Some(i256::MIN);
  opt.zeroize();
  assert_eq!(opt, None);
}

#[test]
fn fixed_bits_fixed_bytes_and_fixed_hash_inline_zeroize() {
  // `FixedBits`: zero-bit, 1-bit, partial width, native, array limbs, and 4096-bit.
  let mut fb0 = b0::ZERO;
  fb0.zeroize();
  assert_eq!(fb0, b0::ZERO);

  let mut fb1 = b1::from_uint(u1::ONE);
  fb1.zeroize();
  assert_eq!(fb1, b1::ZERO);

  let mut fb12 = FixedBits::<U12>::from_uint(Uint::<U12>::MAX);
  fb12.zeroize();
  assert_eq!(fb12, FixedBits::<U12>::ZERO);

  let mut fb8 = b8::from_uint(Uint::<U8>::MAX);
  fb8.zeroize();
  assert_eq!(fb8, b8::ZERO);

  let mut fb32 = b32::from_uint(Uint::<U32>::MAX);
  fb32.zeroize();
  assert_eq!(fb32, b32::ZERO);

  let mut fb64 = b64::from_uint(Uint::<U64>::MAX);
  fb64.zeroize();
  assert_eq!(fb64, b64::ZERO);

  let mut fb128 = b128::from_uint(Uint::<U128>::MAX);
  fb128.zeroize();
  assert_eq!(fb128, b128::ZERO);

  let mut fb200 = FixedBits::<U200, [u64; 4]>::from_uint(Uint::<U200, [u64; 4]>::MAX);
  fb200.zeroize();
  assert_eq!(fb200.as_uint().to_limbs(), [0u64; 4]);

  let mut fb256 = Zeroizing::new(b256::from_uint(u256::MAX));
  assert_zeroize_on_drop(&fb256);
  fb256.zeroize();
  assert_eq!(*fb256, b256::ZERO);

  let mut fb4096 = b4096::from_uint(u4096::MAX);
  fb4096.zeroize();
  assert_eq!(fb4096, b4096::ZERO);

  // `FixedBytes`: zero-bit, 1-bit, partial widths, native registers, all word types, and 4096-bit.
  let mut bytes0 = FixedBytes::<U0>::ZERO;
  bytes0.zeroize();
  assert_eq!(bytes0, FixedBytes::<U0>::ZERO);

  let mut bytes1 = FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap();
  bytes1.zeroize();
  assert_eq!(bytes1, FixedBytes::<U1>::ZERO);

  let mut bytes12 = FixedBytes::<U12>::from_hex_str("0x0fff");
  bytes12.zeroize();
  assert_eq!(bytes12, FixedBytes::<U12>::ZERO);

  let mut b8_val = B8::repeat_byte(0xff);
  b8_val.zeroize();
  assert_eq!(b8_val, B8::ZERO);

  let mut b32_val = B32::repeat_byte(0xaa);
  b32_val.zeroize();
  assert_eq!(b32_val, B32::ZERO);

  let mut b64_val = B64::repeat_byte(0x55);
  b64_val.zeroize();
  assert_eq!(b64_val, B64::ZERO);

  let mut b128_val = B128::repeat_byte(0xcc);
  b128_val.zeroize();
  assert_eq!(b128_val, B128::ZERO);

  let mut b160_val = B160::repeat_byte(0xef);
  b160_val.zeroize();
  assert_eq!(b160_val, B160::ZERO);

  let mut b256_val = B256::repeat_byte(0xde);
  b256_val.zeroize();
  assert_eq!(b256_val, B256::ZERO);

  let mut b256_u8 = FixedBytes::<U256, [u8; 32]>::repeat_byte(0x11);
  b256_u8.zeroize();
  assert_eq!(b256_u8, FixedBytes::<U256, [u8; 32]>::ZERO);

  let mut b256_u16 = FixedBytes::<U256, [u16; 16]>::repeat_byte(0x22);
  b256_u16.zeroize();
  assert_eq!(b256_u16, FixedBytes::<U256, [u16; 16]>::ZERO);

  let mut b256_u32 = FixedBytes::<U256, [u32; 8]>::repeat_byte(0x33);
  b256_u32.zeroize();
  assert_eq!(b256_u32, FixedBytes::<U256, [u32; 8]>::ZERO);

  let mut b256_u128 = FixedBytes::<U256, [u128; 2]>::repeat_byte(0x44);
  b256_u128.zeroize();
  assert_eq!(b256_u128, FixedBytes::<U256, [u128; 2]>::ZERO);

  let mut raw_197 = [0xa5u8; 25];
  raw_197[0] = 0x1f;
  let mut b197 = FixedBytes::<U197, [u64; 4]>::try_from_slice(&raw_197).unwrap();
  b197.zeroize();
  assert_eq!(b197, FixedBytes::<U197, [u64; 4]>::ZERO);

  let mut b2048 = Zeroizing::new(B2048::repeat_byte(0xab));
  assert_zeroize_on_drop(&b2048);
  b2048.zeroize();
  assert_eq!(*b2048, B2048::ZERO);

  let mut b4096_val = FixedBytes::<U4096>::repeat_byte(0x77);
  b4096_val.zeroize();
  assert_eq!(b4096_val, FixedBytes::<U4096>::ZERO);

  // `FixedHash`: zero-bit, 1-bit, partial width, native, Web3 aliases, and 4096-bit.
  let mut h0 = FixedHash::<U0>::ZERO;
  h0.zeroize();
  assert_eq!(h0, FixedHash::<U0>::ZERO);

  let mut h1 = H1::try_from_slice(&[0x01]).unwrap();
  h1.zeroize();
  assert_eq!(h1, H1::ZERO);

  let mut h12 = FixedHash::<U12>::from_hex_str("0x0abc");
  h12.zeroize();
  assert_eq!(h12, FixedHash::<U12>::ZERO);

  let mut h32 = H32::repeat_byte(0xaa);
  h32.zeroize();
  assert_eq!(h32, H32::ZERO);

  let mut h64 = H64::repeat_byte(0x55);
  h64.zeroize();
  assert_eq!(h64, H64::ZERO);

  let mut h128 = H128::repeat_byte(0x99);
  h128.zeroize();
  assert_eq!(h128, H128::ZERO);

  let mut addr = Zeroizing::new(Address::repeat_byte(0xde));
  assert_zeroize_on_drop(&addr);
  addr.zeroize();
  assert_eq!(*addr, H160::ZERO);

  let mut pk = Zeroizing::new(Pubkey::repeat_byte(0xad));
  assert_zeroize_on_drop(&pk);
  pk.zeroize();
  assert_eq!(*pk, H256::ZERO);

  let mut h512 = H512::repeat_byte(0xbe);
  h512.zeroize();
  assert_eq!(h512, H512::ZERO);

  let mut h2048 = H2048::repeat_byte(0xef);
  h2048.zeroize();
  assert_eq!(h2048, H2048::ZERO);

  let mut h4096 = FixedHash::<U4096>::repeat_byte(0x88);
  h4096.zeroize();
  assert_eq!(h4096, FixedHash::<U4096>::ZERO);
}

#[test]
fn decimal_scaled_rounded_and_wrappers_inline_zeroize() {
  // Native signed & unsigned decimals.
  let mut d_i8: Decimal<U1, U1, i8> = "-9.9".parse().unwrap();
  d_i8.zeroize();
  assert!(d_i8.is_zero());

  let mut d_u8: Decimal<U1, U1, u8> = "9.9".parse().unwrap();
  d_u8.zeroize();
  assert!(d_u8.is_zero());

  let mut d_i64: Decimal<U10, U8> = "-123456.789".parse().unwrap();
  d_i64.zeroize();
  assert!(d_i64.is_zero());

  let mut d_u64: Decimal<U10, U9, u64> = "9876543210.123456789".parse().unwrap();
  d_u64.zeroize();
  assert!(d_u64.is_zero());

  let mut d_i128 = Decimal::<U20, U18>::MIN;
  d_i128.zeroize();
  assert!(d_i128.is_zero());

  let mut d_u128 = Decimal::<U20, U18, u128>::MAX;
  d_u128.zeroize();
  assert!(d_u128.is_zero());

  // Wide inline decimals up to 308 digits.
  let mut d_u320 = Decimal::<U60, U18, u320>::MAX;
  d_u320.zeroize();
  assert!(d_u320.is_zero());
  assert_eq!(d_u320.into_repr().to_limbs(), [0u64; 5]);

  let mut d_i1024 = Decimal::<U100, U207, i1024>::MIN;
  d_i1024.zeroize();
  assert!(d_i1024.is_zero());
  assert_eq!(d_i1024.into_repr().to_limbs(), [0u64; 16]);

  let mut d_u1024 = Decimal::<U308, U0, u1024>::MAX;
  d_u1024.zeroize();
  assert!(d_u1024.is_zero());
  assert_eq!(d_u1024.into_repr().to_limbs(), [0u64; 16]);

  // `Scaled<D>`: zeroes BOTH the decimal coefficient AND its presentation `scale`.
  let mut scaled: Scaled<Decimal<U10, U8>> = "12345.67800".parse().unwrap();
  assert_eq!(scaled.scale(), 5);
  scaled.zeroize();
  assert!(scaled.value().is_zero());
  assert_eq!(scaled.scale(), 0);
  assert_eq!(scaled.to_string(), "0");

  let mut max_scale = Scaled::new("-42.5".parse::<Decimal<U10, U8>>().unwrap(), u16::MAX);
  max_scale.zeroize();
  assert!(max_scale.value().is_zero());
  assert_eq!(max_scale.scale(), 0);

  let mut wide_scaled: Scaled<Decimal<U100, U207, i1024>> = "-99.00000000".parse().unwrap();
  assert_eq!(wide_scaled.scale(), 8);
  wide_scaled.zeroize();
  assert!(wide_scaled.value().is_zero());
  assert_eq!(wide_scaled.scale(), 0);

  // `Rounded<D, P>` over bare `Decimal` and over `Scaled<Decimal>`.
  let mut rounded: Rounded<Decimal<U10, U8>, HalfEven> = "-777.125".parse().unwrap();
  rounded.zeroize();
  assert!(rounded.as_inner().is_zero());

  let mut wide_rounded = Rounded::<_, Up>::new(Decimal::<U60, U18, u320>::MAX);
  wide_rounded.zeroize();
  assert!(wide_rounded.as_inner().is_zero());

  let mut rounded_scaled: Rounded<Scaled<Decimal<U10, U8>>, Down> = "88.1000".parse().unwrap();
  assert_eq!(rounded_scaled.as_inner().scale(), 4);
  rounded_scaled.zeroize();
  assert!(rounded_scaled.as_inner().value().is_zero());
  assert_eq!(rounded_scaled.as_inner().scale(), 0);

  // `Wrapping<T>` and `Saturating<T>`.
  let mut w7 = Wrapping(u7::MAX);
  w7.zeroize();
  assert_eq!(w7, Wrapping(u7::ZERO));

  let mut w4096 = Wrapping(i4096::MIN);
  w4096.zeroize();
  assert_eq!(w4096, Wrapping(i4096::ZERO));

  let mut s7 = Saturating(i7::MIN);
  s7.zeroize();
  assert_eq!(s7, Saturating(i7::ZERO));

  let mut s4096 = Saturating(u4096::MAX);
  s4096.zeroize();
  assert_eq!(s4096, Saturating(u4096::ZERO));

  // `Zeroizing` wrappers on decimal and wrapper families.
  let z_dec = Zeroizing::new("-12.34".parse::<Decimal<U10, U8>>().unwrap());
  let z_scaled = Zeroizing::new("12.3400".parse::<Scaled<Decimal<U10, U8>>>().unwrap());
  let z_rounded = Zeroizing::new(Rounded::<_, HalfEven>::new(Decimal::<U10, U8>::MAX));
  let z_wrap = Zeroizing::new(Wrapping(u256::MAX));
  let z_sat = Zeroizing::new(Saturating(i256::MIN));
  assert_zeroize_on_drop(&z_dec);
  assert_zeroize_on_drop(&z_scaled);
  assert_zeroize_on_drop(&z_rounded);
  assert_zeroize_on_drop(&z_wrap);
  assert_zeroize_on_drop(&z_sat);
}

#[test]
fn minimal_bounds_generic_helpers_compile_and_wipe() {
  let mut u = u256::MAX;
  wipe_uint(&mut u);
  assert!(u.is_zero());

  let mut i = i256::MIN;
  wipe_int(&mut i);
  assert!(i.is_zero());

  let mut bits = b256::from_uint(u256::MAX);
  wipe_fixed_bits(&mut bits);
  assert_eq!(bits, b256::ZERO);

  let mut bytes = B256::repeat_byte(0xff);
  wipe_fixed_bytes(&mut bytes);
  assert_eq!(bytes, B256::ZERO);

  let mut hash = H256::repeat_byte(0xaa);
  wipe_fixed_hash(&mut hash);
  assert_eq!(hash, H256::ZERO);

  let mut dec: Decimal<U10, U8> = "-123.45".parse().unwrap();
  wipe_decimal(&mut dec);
  assert!(dec.is_zero());

  let mut scaled: Scaled<Decimal<U10, U8>> = "123.4500".parse().unwrap();
  wipe_scaled(&mut scaled);
  assert!(scaled.value().is_zero());
  assert_eq!(scaled.scale(), 0);

  let mut rounded: Rounded<Decimal<U10, U8>, HalfEven> = "99.5".parse().unwrap();
  wipe_rounded(&mut rounded);
  assert!(rounded.as_inner().is_zero());

  let mut wrapping = Wrapping(u7::MAX);
  wipe_wrapping(&mut wrapping);
  assert_eq!(wrapping, Wrapping(u7::ZERO));

  let mut saturating = Saturating(i7::MIN);
  wipe_saturating(&mut saturating);
  assert_eq!(saturating, Saturating(i7::ZERO));
}

#[test]
fn negative_trait_bounds_inline() {
  // Sanity-check that the probe returns `true` for all ten zeroizable inline families.
  assert!(implements_zeroize!(u7));
  assert!(implements_zeroize!(u256));
  assert!(implements_zeroize!(i7));
  assert!(implements_zeroize!(i256));
  assert!(implements_zeroize!(b256));
  assert!(implements_zeroize!(B256));
  assert!(implements_zeroize!(H256));
  assert!(implements_zeroize!(Decimal<U10, U8>));
  assert!(implements_zeroize!(Scaled<Decimal<U10, U8>>));
  assert!(implements_zeroize!(Rounded<Decimal<U10, U8>, HalfEven>));
  assert!(implements_zeroize!(Wrapping<u256>));
  assert!(implements_zeroize!(Saturating<i256>));

  // `NonZeroUint` and `NonZeroInt` intentionally do NOT implement `Zeroize` because all-zero bits
  // violate their non-zero invariant.
  assert!(!implements_zeroize!(NonZeroU1));
  assert!(!implements_zeroize!(NonZeroU7));
  assert!(!implements_zeroize!(NonZeroU256));
  assert!(!implements_zeroize!(NonZeroU4096));
  assert!(!implements_zeroize!(NonZeroI1));
  assert!(!implements_zeroize!(NonZeroI7));
  assert!(!implements_zeroize!(NonZeroI256));
  assert!(!implements_zeroize!(NonZeroI4096));
  assert!(!implements_zeroize!(NonZeroUint<U256, [u8; 32]>));
  assert!(!implements_zeroize!(NonZeroInt<U256, [u64; 4]>));
  assert!(!implements_zeroize!(Wrapping<NonZeroU7>));
  assert!(!implements_zeroize!(Saturating<NonZeroI7>));
}

/// A float is `+0` after a wipe, all of whose bits are zero, and so is each one of a slice.
#[test]
fn floats_are_zeroized() {
  macro_rules! check {
    ($($format:ty: $zero:expr;)+) => {$(
      for mut value in [<$format>::MAX, <$format>::NEG_ONE, <$format>::NEG_ZERO] {
        value.zeroize();
        assert_eq!(value.to_bits(), $zero);
      }
      let mut values = [<$format>::MIN; 5];
      values[1..4].zeroize();
      let wiped = values.map(|value| value.to_bits() == $zero);
      assert_eq!(wiped, [false, true, true, true, false]);
      assert!(implements_zeroize!($format));
    )+};
  }
  check! {
    f16: 0;
    bf16: 0;
    f80: 0;
    f128: 0;
    f8e4m3: 0;
    f8e5m2: 0;
    f6e2m3: 0;
    f6e3m2: 0;
    f4e2m1: 0;
    Float<U15, U64, X87, [u8; 10]>: [0; 10];
  }

  assert_zeroize_on_drop(&Zeroizing::new(f16::NAN));
}

/// An atomic holds a zero of its type after a wipe.
#[test]
fn atomics_are_zeroized() {
  let mut hits = AtomicU48::new(u48::MAX);
  hits.zeroize();
  assert_eq!(hits.load(Ordering::Relaxed), u48::ZERO);

  // All the bits of the cell are set.
  let mut level = AtomicI7::new(i7::new(-1));
  level.zeroize();
  assert_eq!(level.load(Ordering::Relaxed), i7::ZERO);

  type Price = Decimal<U10, U8>;
  let mut price = AtomicDecimal::<U10, U8>::new(Price::MIN);
  price.zeroize();
  assert_eq!(price.load(Ordering::Relaxed), Price::ZERO);

  #[cfg(feature = "portable-atomic")]
  {
    let mut wide = karat::AtomicU100::new(karat::u100::MAX);
    wide.zeroize();
    assert_eq!(wide.load(Ordering::Relaxed), karat::u100::ZERO);
  }

  assert!(implements_zeroize!(AtomicU48));
  assert_zeroize_on_drop(&Zeroizing::new(hits));
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod heap {
  use std::rc::Rc;
  #[cfg(target_has_atomic = "ptr")]
  use std::sync::Arc;

  use ::zeroize::{Zeroize, Zeroizing};
  use karat::{
    Decimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded,
    Saturating, Scaled, Uint, Wrapping,
    traits::{
      ArrayInteger, ExtendedGcd, FixedByteSeq, FixedDecimal, FixedInteger, FromLimbs, IntegerMath,
      IntegerOne, ModularOps, UnsignedMath, WrappingOps,
    },
    typenum::{U0, U18, U20, U24, U32, U56, U60, U64, U160, U197, U200, U256, U320, U4096},
    web3::BoxedBloom,
  };

  use super::{
    DoesNotImplementZeroize as _, ImplementsZeroize as _, assert_zeroize_on_drop, wipe_decimal,
    wipe_fixed_bytes, wipe_int, wipe_uint,
  };

  #[test]
  fn boxed_storages_zeroize_in_place_without_reallocation() {
    // `Uint` over `Box<[L; N]>` across all five limb types, zero-bit, partial width, and 4096-bit.
    let mut u256_box = Uint::<U256, Box<[u64; 4]>>::from_limbs([1, 2, 3, u64::MAX]);
    let addr = core::ptr::from_ref(u256_box.as_limbs());
    wipe_uint(&mut u256_box);
    assert!(u256_box.is_zero());
    assert_eq!(u256_box.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(u256_box.as_limbs()), addr);

    let mut u4096_box = Uint::<U4096, Box<[u64; 64]>>::from_limbs([u64::MAX; 64]);
    let addr = core::ptr::from_ref(u4096_box.as_limbs());
    u4096_box.zeroize();
    assert!(u4096_box.is_zero());
    assert_eq!(u4096_box.as_limbs(), &[0u64; 64]);
    assert_eq!(core::ptr::from_ref(u4096_box.as_limbs()), addr);

    let mut u200_box = Uint::<U200, Box<[u64; 4]>>::checked_from_limbs([1, 2, 3, 0xff]).unwrap();
    let addr = core::ptr::from_ref(u200_box.as_limbs());
    u200_box.zeroize();
    assert!(u200_box.is_zero());
    assert_eq!(u200_box.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(u200_box.as_limbs()), addr);

    let mut u0_box = <Uint<U0, Box<[u64; 0]>> as FixedInteger>::zero();
    u0_box.zeroize();
    assert!(u0_box.is_zero());

    let mut u24_b8 = Uint::<U24, Box<[u8; 3]>>::from_limbs([0xaa, 0xbb, 0xcc]);
    let addr = core::ptr::from_ref(u24_b8.as_limbs());
    u24_b8.zeroize();
    assert_eq!(u24_b8.as_limbs(), &[0u8; 3]);
    assert_eq!(core::ptr::from_ref(u24_b8.as_limbs()), addr);

    let mut u32_b16 = Uint::<U32, Box<[u16; 2]>>::from_limbs([0x1234, 0x5678]);
    let addr = core::ptr::from_ref(u32_b16.as_limbs());
    u32_b16.zeroize();
    assert_eq!(u32_b16.as_limbs(), &[0u16; 2]);
    assert_eq!(core::ptr::from_ref(u32_b16.as_limbs()), addr);

    let mut u64_b32 = Uint::<U64, Box<[u32; 2]>>::from_limbs([0xdead_beef, 0xcafe_babe]);
    let addr = core::ptr::from_ref(u64_b32.as_limbs());
    u64_b32.zeroize();
    assert_eq!(u64_b32.as_limbs(), &[0u32; 2]);
    assert_eq!(core::ptr::from_ref(u64_b32.as_limbs()), addr);

    let mut u256_b128 = Uint::<U256, Box<[u128; 2]>>::from_limbs([u128::MAX, 0xfeed_face]);
    let addr = core::ptr::from_ref(u256_b128.as_limbs());
    u256_b128.zeroize();
    assert_eq!(u256_b128.as_limbs(), &[0u128; 2]);
    assert_eq!(core::ptr::from_ref(u256_b128.as_limbs()), addr);

    // `Int` over `Box<[u64; N]>`, including negative partial-width values with sign-extended high
    // bits all 1.
    let mut i256_box = Int::<U256, Box<[u64; 4]>>::from_limbs([u64::MAX; 4]);
    let addr = core::ptr::from_ref(i256_box.as_limbs());
    wipe_int(&mut i256_box);
    assert!(i256_box.is_zero());
    assert_eq!(i256_box.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(i256_box.as_limbs()), addr);

    let mut i200_box = Int::<U200, Box<[u64; 4]>>::checked_from_limbs([u64::MAX; 4]).unwrap();
    let addr = core::ptr::from_ref(i200_box.as_limbs());
    i200_box.zeroize();
    assert!(i200_box.is_zero());
    assert_eq!(i200_box.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(i200_box.as_limbs()), addr);

    let mut i4096_box = <Int<U4096, Box<[u64; 64]>> as FixedInteger>::min_value();
    let addr = core::ptr::from_ref(i4096_box.as_limbs());
    i4096_box.zeroize();
    assert!(i4096_box.is_zero());
    assert_eq!(i4096_box.as_limbs(), &[0u64; 64]);
    assert_eq!(core::ptr::from_ref(i4096_box.as_limbs()), addr);

    let mut i0_box = <Int<U0, Box<[u64; 0]>> as FixedInteger>::zero();
    i0_box.zeroize();
    assert!(i0_box.is_zero());

    // `FixedBits` over `Box<[u64; N]>`.
    let mut bits_box = FixedBits::from_uint(Uint::<U256, Box<[u64; 4]>>::from_limbs([0xaa; 4]));
    let addr = core::ptr::from_ref(bits_box.as_uint().as_limbs());
    bits_box.zeroize();
    assert!(bits_box.as_uint().is_zero());
    assert_eq!(bits_box.count_ones(), 0);
    assert_eq!(bits_box.as_uint().as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(bits_box.as_uint().as_limbs()), addr);

    let mut bits4096_box =
      FixedBits::from_uint(Uint::<U4096, Box<[u64; 64]>>::from_limbs([0x55; 64]));
    let addr = core::ptr::from_ref(bits4096_box.as_uint().as_limbs());
    bits4096_box.zeroize();
    assert!(bits4096_box.as_uint().is_zero());
    assert_eq!(bits4096_box.count_ones(), 0);
    assert_eq!(core::ptr::from_ref(bits4096_box.as_uint().as_limbs()), addr);

    // `FixedBytes` and `FixedHash` over `Box<[u8; N]>` and `Box<[u64; N]>`.
    let mut fb256_box = FixedBytes::<U256, Box<[u64; 4]>>::repeat_byte(0xab);
    let addr = core::ptr::from_ref(fb256_box.as_words());
    wipe_fixed_bytes(&mut fb256_box);
    assert!(fb256_box.is_zero());
    assert_eq!(fb256_box.as_words(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(fb256_box.as_words()), addr);

    let mut fb160_box = FixedBytes::<U160, Box<[u8; 20]>>::repeat_byte(0xcd);
    let addr = core::ptr::from_ref(fb160_box.as_words());
    fb160_box.zeroize();
    assert!(fb160_box.is_zero());
    assert_eq!(fb160_box.as_words(), &[0u8; 20]);
    assert_eq!(core::ptr::from_ref(fb160_box.as_words()), addr);

    let mut raw_197 = [0x5au8; 25];
    raw_197[0] = 0x1f;
    let mut fb197_box = FixedBytes::<U197, Box<[u64; 4]>>::try_from_slice(&raw_197).unwrap();
    let addr = core::ptr::from_ref(fb197_box.as_words());
    fb197_box.zeroize();
    assert!(fb197_box.is_zero());
    assert_eq!(fb197_box.as_words(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(fb197_box.as_words()), addr);

    let mut fb0_box = FixedBytes::<U0, Box<[u8; 0]>>::zero();
    fb0_box.zeroize();
    assert!(fb0_box.is_zero());

    let mut bloom = BoxedBloom::repeat_byte(0x7f);
    let addr = core::ptr::from_ref(bloom.as_words());
    bloom.zeroize();
    assert!(bloom.is_zero());
    assert_eq!(bloom.as_words(), &[0u64; 32]);
    assert_eq!(core::ptr::from_ref(bloom.as_words()), addr);

    let mut fh256_box = FixedHash::<U256, Box<[u64; 4]>>::repeat_byte(0xfe);
    let addr = core::ptr::from_ref(fh256_box.as_words());
    fh256_box.zeroize();
    assert!(fh256_box.is_zero());
    assert_eq!(fh256_box.as_words(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(fh256_box.as_words()), addr);

    let mut fh160_box = FixedHash::<U160, Box<[u8; 20]>>::repeat_byte(0x33);
    let addr = core::ptr::from_ref(fh160_box.as_words());
    fh160_box.zeroize();
    assert!(fh160_box.is_zero());
    assert_eq!(fh160_box.as_words(), &[0u8; 20]);
    assert_eq!(core::ptr::from_ref(fh160_box.as_words()), addr);

    let mut fh4096_box = FixedHash::<U4096, Box<[u64; 64]>>::repeat_byte(0x99);
    let addr = core::ptr::from_ref(fh4096_box.as_words());
    fh4096_box.zeroize();
    assert!(fh4096_box.is_zero());
    assert_eq!(fh4096_box.as_words(), &[0u64; 64]);
    assert_eq!(core::ptr::from_ref(fh4096_box.as_words()), addr);

    let mut fh0_box = FixedHash::<U0, Box<[u8; 0]>>::zero();
    fh0_box.zeroize();
    assert!(fh0_box.is_zero());

    // `Decimal`, `Scaled`, and `Rounded` over `Box<[u64; N]>`: verify in-place wipe preserves the
    // exact heap allocation address.
    type BoxDec = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;
    type BoxUnsignedDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;

    let raw_dec = Box::new([0x1234_5678_9abc_def0_u64, 42, 0, 0]);
    let addr = core::ptr::from_ref(&*raw_dec);
    let mut dec_box = BoxDec::from_repr(Int::<U256, Box<[u64; 4]>>::from(raw_dec)).unwrap();
    wipe_decimal(&mut dec_box);
    assert!(dec_box.is_zero());
    let coeff = dec_box.into_repr();
    assert_eq!(coeff.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(coeff.as_limbs()), addr);

    let raw_udec = Box::new([987_654_321u64, 123_456, 0, 0, 0]);
    let addr = core::ptr::from_ref(&*raw_udec);
    let mut udec_box =
      BoxUnsignedDec::from_repr(Uint::<U320, Box<[u64; 5]>>::from(raw_udec)).unwrap();
    udec_box.zeroize();
    assert!(udec_box.is_zero());
    let coeff = udec_box.into_repr();
    assert_eq!(coeff.as_limbs(), &[0u64; 5]);
    assert_eq!(core::ptr::from_ref(coeff.as_limbs()), addr);

    let raw_scaled = Box::new([555_555u64, 777, 0, 0]);
    let addr = core::ptr::from_ref(&*raw_scaled);
    let mut scaled_box = Scaled::new(
      BoxDec::from_repr(Int::<U256, Box<[u64; 4]>>::from(raw_scaled)).unwrap(),
      9,
    );
    scaled_box.zeroize();
    assert!(scaled_box.value().is_zero());
    assert_eq!(scaled_box.scale(), 0);
    let coeff = scaled_box.into_value().into_repr();
    assert_eq!(coeff.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(coeff.as_limbs()), addr);

    let raw_rounded = Box::new([888_888u64, 999, 0, 0]);
    let addr = core::ptr::from_ref(&*raw_rounded);
    let mut rounded_box: Rounded<BoxDec, HalfEven> =
      Rounded::new(BoxDec::from_repr(Int::<U256, Box<[u64; 4]>>::from(raw_rounded)).unwrap());
    rounded_box.zeroize();
    assert!(rounded_box.as_inner().is_zero());
    let coeff = rounded_box.into_inner().into_repr();
    assert_eq!(coeff.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(coeff.as_limbs()), addr);

    let raw_rs = Box::new([111_222u64, 333, 0, 0]);
    let addr = core::ptr::from_ref(&*raw_rs);
    let mut rounded_scaled_box: Rounded<Scaled<BoxDec>, HalfEven> = Rounded::new(Scaled::new(
      BoxDec::from_repr(Int::<U256, Box<[u64; 4]>>::from(raw_rs)).unwrap(),
      6,
    ));
    rounded_scaled_box.zeroize();
    assert!(rounded_scaled_box.as_inner().value().is_zero());
    assert_eq!(rounded_scaled_box.as_inner().scale(), 0);
    let coeff = rounded_scaled_box.into_inner().into_value().into_repr();
    assert_eq!(coeff.as_limbs(), &[0u64; 4]);
    assert_eq!(core::ptr::from_ref(coeff.as_limbs()), addr);

    // `Wrapping` and `Saturating` over `Box<[u64; 4]>`.
    let mut wrap_box = Wrapping(Uint::<U256, Box<[u64; 4]>>::from_limbs([1, 2, 3, 4]));
    let addr = core::ptr::from_ref(wrap_box.0.as_limbs());
    wrap_box.zeroize();
    assert!(wrap_box.0.is_zero());
    assert_eq!(core::ptr::from_ref(wrap_box.0.as_limbs()), addr);

    let mut sat_box = Saturating(Int::<U256, Box<[u64; 4]>>::from_limbs([u64::MAX; 4]));
    let addr = core::ptr::from_ref(sat_box.0.as_limbs());
    sat_box.zeroize();
    assert!(sat_box.0.is_zero());
    assert_eq!(core::ptr::from_ref(sat_box.0.as_limbs()), addr);

    // `Zeroizing<T>` wraps heap-backed values for automatic drop zeroization.
    let z_u4096 = Zeroizing::new(Uint::<U4096, Box<[u64; 64]>>::from_limbs([0xaa; 64]));
    let z_h256 = Zeroizing::new(FixedHash::<U256, Box<[u64; 4]>>::repeat_byte(0xbb));
    let z_dec = Zeroizing::new("123.456".parse::<BoxDec>().unwrap());
    assert_zeroize_on_drop(&z_u4096);
    assert_zeroize_on_drop(&z_h256);
    assert_zeroize_on_drop(&z_dec);
  }

  #[test]
  fn wide_operations_on_boxed_integers() {
    type BoxU4096 = Uint<U4096, Box<[u64; 64]>>;
    type BoxI4096 = Int<U4096, Box<[u64; 64]>>;

    let mut limbs_a = [0u64; 64];
    let mut limbs_b = [0u64; 64];
    let mut limbs_m = [0u64; 64];
    for i in 0..32 {
      limbs_a[i] = 0x1111_2222_3333_4445_u64.wrapping_add(i as u64);
      limbs_b[i] = 0x5555_6666_7777_8889_u64.wrapping_add(i as u64);
      limbs_m[i] = 0x9999_aaaa_bbbb_cccd_u64.wrapping_add((i as u64) << 1);
    }
    limbs_m[0] |= 1;

    let a = BoxU4096::from_limbs(limbs_a);
    let b = BoxU4096::from_limbs(limbs_b);
    let m = BoxU4096::from_limbs(limbs_m);
    let exp = BoxU4096::from(17u64);
    let one = <BoxU4096 as IntegerOne>::one();
    let zero = <BoxU4096 as FixedInteger>::zero();

    let prod = &a * &b;
    assert_eq!(&prod / &b, a);
    assert_eq!(&prod % &b, zero);

    let g = a.gcd(&m);
    let (eg, x, y) = a.extended_gcd(&m);
    assert_eq!(g, eg);
    let _ = (x, y);

    let reduced_base = a.reduce_mod(&m);
    let p = a.pow_mod(&exp, &m);
    let p2 = a.mul_mod(&a, &m);
    let p4 = p2.mul_mod(&p2, &m);
    let p8 = p4.mul_mod(&p4, &m);
    let p16 = p8.mul_mod(&p8, &m);
    assert_eq!(p, p16.mul_mod(&reduced_base, &m));

    // Modular inverse identity: `(v * v^-1) mod m == 1`.
    let coprime = BoxU4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 5;
      l[2] = 2;
      l
    });
    let mod_odd = BoxU4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 3;
      l[2] = 12;
      l
    });
    let inv = coprime.inv_mod(&mod_odd).expect("coprime inverse");
    assert_eq!(coprime.mul_mod(&inv, &mod_odd), one);

    // Montgomery reduction and odd ring inverse.
    let odd_max = <BoxU4096 as FixedInteger>::max_value();
    let ring_inv = odd_max.inv_ring().expect("odd inverse mod 2^4096");
    assert_eq!(odd_max.wrapping_mul(&ring_inv), one);
    let _ = a.mul_redc(&b, &odd_max, 1);
    let _ = a.square_redc(&odd_max, 1);

    // Signed modular arithmetic.
    let sa = -BoxI4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 5;
      l[2] = 2;
      l
    });
    let sm = -BoxI4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 3;
      l[2] = 12;
      l
    });
    let sinv = sa.inv_mod(&sm).expect("signed coprime inverse");
    assert_eq!(sa.mul_mod(&sinv, &sm), <BoxI4096 as IntegerOne>::one());

    // An `lcm` above 4096 bits panics.
    let over_a = BoxU4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 3;
      l[63] = 1;
      l
    });
    let over_b = BoxU4096::from_limbs({
      let mut l = [0u64; 64];
      l[0] = 5;
      l[63] = 1;
      l
    });
    let unwind = std::panic::catch_unwind(|| over_a.lcm(&over_b));
    assert!(unwind.is_err());
  }

  #[test]
  fn negative_trait_bounds_heap() {
    type BoxDec = Decimal<U20, U56, Int<U256, Box<[u64; 4]>>>;
    type RcDec = Decimal<U20, U56, Int<U256, Rc<[u64; 4]>>>;

    // Positive checks for `Box`-backed mutable types.
    assert!(implements_zeroize!(Uint<U256, Box<[u64; 4]>>));
    assert!(implements_zeroize!(Int<U256, Box<[u64; 4]>>));
    assert!(implements_zeroize!(FixedBits<U256, Box<[u64; 4]>>));
    assert!(implements_zeroize!(FixedBytes<U256, Box<[u64; 4]>>));
    assert!(implements_zeroize!(FixedHash<U256, Box<[u64; 4]>>));
    assert!(implements_zeroize!(BoxDec));
    assert!(implements_zeroize!(Scaled<BoxDec>));
    assert!(implements_zeroize!(Rounded<BoxDec, HalfEven>));
    assert!(implements_zeroize!(Wrapping<Uint<U256, Box<[u64; 4]>>>));
    assert!(implements_zeroize!(Saturating<Int<U256, Box<[u64; 4]>>>));

    // Boxed non-zero types must NOT implement `Zeroize`.
    assert!(!implements_zeroize!(NonZeroUint<U256, Box<[u64; 4]>>));
    assert!(!implements_zeroize!(NonZeroInt<U256, Box<[u64; 4]>>));

    // Shared immutable `Rc` storages must NOT implement `Zeroize`.
    assert!(!implements_zeroize!(Uint<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(Int<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedBits<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedBytes<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedHash<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(RcDec));
    assert!(!implements_zeroize!(Scaled<RcDec>));
    assert!(!implements_zeroize!(Rounded<RcDec, HalfEven>));
    assert!(!implements_zeroize!(Wrapping<Uint<U256, Rc<[u64; 4]>>>));
    assert!(!implements_zeroize!(Saturating<Int<U256, Rc<[u64; 4]>>>));
    assert!(!implements_zeroize!(NonZeroUint<U256, Rc<[u64; 4]>>));
    assert!(!implements_zeroize!(NonZeroInt<U256, Rc<[u64; 4]>>));

    // Shared immutable `Arc` storages must NOT implement `Zeroize`.
    #[cfg(target_has_atomic = "ptr")]
    {
      type ArcDec = Decimal<U20, U56, Int<U256, Arc<[u64; 4]>>>;

      assert!(!implements_zeroize!(Uint<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(Int<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(FixedBits<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(FixedBytes<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(FixedHash<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(ArcDec));
      assert!(!implements_zeroize!(Scaled<ArcDec>));
      assert!(!implements_zeroize!(Rounded<ArcDec, HalfEven>));
      assert!(!implements_zeroize!(Wrapping<Uint<U256, Arc<[u64; 4]>>>));
      assert!(!implements_zeroize!(Saturating<Int<U256, Arc<[u64; 4]>>>));
      assert!(!implements_zeroize!(NonZeroUint<U256, Arc<[u64; 4]>>));
      assert!(!implements_zeroize!(NonZeroInt<U256, Arc<[u64; 4]>>));
    }
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
mod triomphe_negative {
  use karat::{
    Decimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded,
    Saturating, Scaled, Uint, Wrapping,
    typenum::{U20, U56, U256},
  };
  use triomphe::Arc as TriompheArc;

  use super::{DoesNotImplementZeroize as _, ImplementsZeroize as _};

  #[test]
  fn triomphe_arc_does_not_implement_zeroize() {
    type TriompheDec = Decimal<U20, U56, Int<U256, TriompheArc<[u64; 4]>>>;

    assert!(implements_zeroize!(Uint<U256, [u64; 4]>));
    assert!(!implements_zeroize!(Uint<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(Int<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedBits<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedBytes<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(FixedHash<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(TriompheDec));
    assert!(!implements_zeroize!(Scaled<TriompheDec>));
    assert!(!implements_zeroize!(Rounded<TriompheDec, HalfEven>));
    assert!(!implements_zeroize!(
      Wrapping<Uint<U256, TriompheArc<[u64; 4]>>>
    ));
    assert!(!implements_zeroize!(
      Saturating<Int<U256, TriompheArc<[u64; 4]>>>
    ));
    assert!(!implements_zeroize!(NonZeroUint<U256, TriompheArc<[u64; 4]>>));
    assert!(!implements_zeroize!(NonZeroInt<U256, TriompheArc<[u64; 4]>>));
  }
}

#[test]
fn db_wrappers_and_excluded_types_zeroize() {
  type Price = Decimal<U10, U8>;

  let mut ordered = OrderedBytes(Price::parse("123.45").unwrap());
  wipe_ordered_bytes(&mut ordered);
  assert_eq!(ordered, OrderedBytes(Price::ZERO));

  let mut text = CanonicalText(Price::parse("-98.76").unwrap());
  wipe_canonical_text(&mut text);
  assert_eq!(text, CanonicalText(Price::ZERO));

  let mut coeff = Coefficient(Price::parse("42.5").unwrap());
  wipe_coefficient(&mut coeff);
  assert_eq!(coeff, Coefficient(Price::ZERO));

  let mut ordered_u256 = OrderedBytes(u256::from(0xdead_beef_u64));
  ordered_u256.zeroize();
  assert_eq!(ordered_u256, OrderedBytes(u256::ZERO));

  let wrapped_ordered = Zeroizing::new(OrderedBytes(Price::parse("1.25").unwrap()));
  assert_zeroize_on_drop(&wrapped_ordered);
  let wrapped_text = Zeroizing::new(CanonicalText(Price::parse("1.25").unwrap()));
  assert_zeroize_on_drop(&wrapped_text);
  let wrapped_coeff = Zeroizing::new(Coefficient(Price::parse("1.25").unwrap()));
  assert_zeroize_on_drop(&wrapped_coeff);

  // Inner types without `Zeroize` keep the wrappers excluded.
  assert!(!implements_zeroize!(OrderedBytes<NonZeroU256>));
  assert!(!implements_zeroize!(CanonicalText<NonZeroU256>));
  assert!(!implements_zeroize!(MontyParams<u256>));
  assert!(!implements_zeroize!(RoundingMode));
}
