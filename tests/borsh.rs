//! Integration tests for the `borsh` (`1`, `no_std` + `alloc`) feature.
#![cfg(feature = "borsh")]

use std::collections::HashMap;

use ::borsh::{
  BorshDeserialize, BorshSerialize,
  io::{self, ErrorKind},
};
use karat::{
  B160, B256, Decimal, FixedBits, FixedBytes, FixedHash, H1, H160, H256, HalfEven, Int, NonZeroI1,
  NonZeroI7, NonZeroI256, NonZeroInt, NonZeroU1, NonZeroU7, NonZeroU256, NonZeroUint, Rounded,
  RoundingMode, Saturating, Scaled, Uint, Wrapping, b0, b256, b4096, dec, h, i0, i1, i7, i256,
  i320, i4096,
  traits::{BytesRepr, FitsBits, FitsBytes, Layout, Storage, UintRepr},
  typenum::{
    U0, U1, U2, U4, U8, U9, U10, U12, U16, U18, U32, U60, U64, U128, U197, U256, U308, U4096,
  },
  u0, u1, u7, u256, u320, u1024, u4096,
  web3::{Address, Pubkey},
};

#[path = "borsh/dynamic.rs"]
mod dynamic;
#[path = "borsh/floats.rs"]
mod floats;

fn round_trip<T>(value: &T) -> Vec<u8>
where
  T: BorshSerialize + BorshDeserialize + PartialEq + core::fmt::Debug,
{
  let encoded = ::borsh::to_vec(value).expect("borsh serialize");
  assert_eq!(
    ::borsh::object_length(value).expect("object_length"),
    encoded.len()
  );
  let decoded = ::borsh::from_slice::<T>(&encoded).expect("borsh deserialize");
  assert_eq!(&decoded, value);
  encoded
}

fn assert_invalid_data<T: BorshDeserialize + core::fmt::Debug>(bytes: &[u8]) {
  let err = ::borsh::from_slice::<T>(bytes).expect_err("expected InvalidData");
  assert_eq!(err.kind(), ErrorKind::InvalidData);
}

#[test]
fn fixed_bytes_and_fixed_hash_wire_format() {
  // Exact big-endian wire compatibility with `[u8; 20]` and `[u8; 32]`.
  let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let raw_addr: [u8; 20] = addr.to_be_bytes();
  let encoded_addr = round_trip(&addr);
  assert_eq!(encoded_addr, ::borsh::to_vec(&raw_addr).unwrap());
  assert_eq!(encoded_addr.len(), 20);
  assert_eq!(round_trip(addr.as_fixed_bytes()), encoded_addr);

  let pk: Pubkey = h!("0x0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20");
  let raw_pk: [u8; 32] = pk.to_be_bytes();
  let encoded_pk = round_trip(&pk);
  assert_eq!(encoded_pk, ::borsh::to_vec(&raw_pk).unwrap());
  assert_eq!(encoded_pk.len(), 32);

  // Cross-storage equivalence on 256 bits (`[u64; 4]`, `[u8; 32]`, `[u128; 2]`).
  let b_u64 = B256::from_be_bytes(raw_pk);
  let b_u8 = FixedBytes::<U256, [u8; 32]>::from_be_bytes(raw_pk);
  let b_u128 = FixedBytes::<U256, [u128; 2]>::from_be_bytes(raw_pk);
  let enc_u64 = round_trip(&b_u64);
  assert_eq!(enc_u64, round_trip(&b_u8));
  assert_eq!(enc_u64, round_trip(&b_u128));
  assert_eq!(
    ::borsh::from_slice::<FixedBytes<U256, [u8; 32]>>(&enc_u64).unwrap(),
    b_u8
  );
  assert_eq!(
    ::borsh::from_slice::<B160>(&encoded_addr).unwrap(),
    *addr.as_fixed_bytes()
  );
  assert_eq!(::borsh::from_slice::<H160>(&encoded_addr).unwrap(), addr);
  assert_eq!(::borsh::from_slice::<H256>(&encoded_pk).unwrap(), pk);

  // Zero-bit edge cases: 0 bytes on the wire.
  let fb0 = FixedBytes::<U0>::ZERO;
  let fh0 = FixedHash::<U0>::ZERO;
  assert_eq!(round_trip(&fb0), Vec::<u8>::new());
  assert_eq!(round_trip(&fh0), Vec::<u8>::new());
  assert_invalid_data::<FixedBytes<U0>>(&[0x00]);
  assert_invalid_data::<FixedHash<U0>>(&[0x00]);

  // Partial widths: valid canonical values pass, set upper bits fail with `InvalidData`.
  let fb1_zero = FixedBytes::<U1>::ZERO;
  let fb1_one = FixedBytes::<U1>::try_from_slice(&[0x01]).unwrap();
  assert_eq!(round_trip(&fb1_zero), vec![0x00]);
  assert_eq!(round_trip(&fb1_one), vec![0x01]);
  assert_invalid_data::<FixedBytes<U1>>(&[0x02]);
  assert_invalid_data::<FixedBytes<U1>>(&[0xff]);
  assert_invalid_data::<H1>(&[0x02]);
  assert_eq!(round_trip(&H1::from_fixed_bytes(fb1_one)), vec![0x01]);

  let fb12: FixedBytes<U12> = "0x0abc".parse().unwrap();
  assert_eq!(round_trip(&fb12), vec![0x0a, 0xbc]);
  assert_invalid_data::<FixedBytes<U12>>(&[0x1a, 0xbc]);
  assert_invalid_data::<FixedHash<U12>>(&[0x80, 0x00]);

  // Partial-width multi-word (`U197`: 25 bytes, top 3 bits of MSB byte must be zero).
  let mut bytes_197 = [0xa5u8; 25];
  bytes_197[0] = 0x1f;
  let fb197 = FixedBytes::<U197, [u64; 4]>::try_from_slice(&bytes_197).unwrap();
  assert_eq!(round_trip(&fb197), bytes_197.to_vec());
  bytes_197[0] = 0x20;
  assert_invalid_data::<FixedBytes<U197, [u64; 4]>>(&bytes_197);

  // Truncated and trailing inputs.
  assert_invalid_data::<H160>(&encoded_addr[..19]);
  assert_invalid_data::<H256>(&encoded_pk[..31]);
  let mut trailing = encoded_addr.clone();
  trailing.push(0);
  assert_invalid_data::<H160>(&trailing);

  // 4096 bits, 512 bytes.
  let wide_bytes: Vec<u8> = (0..512u32)
    .map(|i| (i as u8).wrapping_mul(37).wrapping_add(11))
    .collect();
  let fb4096 = FixedBytes::<U4096>::try_from_slice(&wide_bytes).unwrap();
  let fh4096 = FixedHash::<U4096>::from_fixed_bytes(fb4096);
  assert_eq!(round_trip(&fb4096), wide_bytes);
  assert_eq!(round_trip(&fh4096), wide_bytes);
  assert_invalid_data::<FixedBytes<U4096>>(&wide_bytes[..511]);
  assert_invalid_data::<FixedHash<U4096>>(&wide_bytes[..511]);
}

#[test]
fn uint_int_and_fixed_bits_wire_format() {
  // Native-width compatibility with Borsh's built-in primitives (little-endian).
  assert_eq!(
    round_trip(&Uint::<U8>::new(0xab)),
    ::borsh::to_vec(&0xabu8).unwrap()
  );
  assert_eq!(
    round_trip(&Uint::<U16>::new(0x1234)),
    ::borsh::to_vec(&0x1234u16).unwrap()
  );
  assert_eq!(
    round_trip(&Uint::<U32>::new(0x1234_5678)),
    ::borsh::to_vec(&0x1234_5678u32).unwrap()
  );
  assert_eq!(
    round_trip(&Uint::<U64>::new(0x0102_0304_0506_0708)),
    ::borsh::to_vec(&0x0102_0304_0506_0708u64).unwrap()
  );
  assert_eq!(
    round_trip(&Uint::<U128>::new(
      0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10
    )),
    ::borsh::to_vec(&0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10u128).unwrap()
  );
  assert_eq!(
    round_trip(&Int::<U8>::new(-42)),
    ::borsh::to_vec(&(-42i8)).unwrap()
  );
  assert_eq!(
    round_trip(&Int::<U16>::new(-1234)),
    ::borsh::to_vec(&(-1234i16)).unwrap()
  );
  assert_eq!(
    round_trip(&Int::<U32>::new(-123_456)),
    ::borsh::to_vec(&(-123_456i32)).unwrap()
  );
  assert_eq!(
    round_trip(&Int::<U64>::new(i64::MIN)),
    ::borsh::to_vec(&i64::MIN).unwrap()
  );
  assert_eq!(
    round_trip(&Int::<U128>::new(i128::MIN)),
    ::borsh::to_vec(&i128::MIN).unwrap()
  );

  // Zero-bit types: 0 wire bytes.
  assert_eq!(round_trip(&u0::ZERO), Vec::<u8>::new());
  assert_eq!(round_trip(&i0::ZERO), Vec::<u8>::new());
  assert_eq!(round_trip(&b0::ZERO), Vec::<u8>::new());
  assert_invalid_data::<u0>(&[0]);
  assert_invalid_data::<i0>(&[0]);
  assert_invalid_data::<b0>(&[0]);

  // 1-bit and 7-bit partial widths.
  assert_eq!(round_trip(&u1::ZERO), vec![0x00]);
  assert_eq!(round_trip(&u1::ONE), vec![0x01]);
  assert_invalid_data::<u1>(&[0x02]);
  assert_invalid_data::<u1>(&[0xff]);

  assert_eq!(round_trip(&i1::ZERO), vec![0x00]);
  assert_eq!(round_trip(&i1::MIN), vec![0xff]);
  assert_invalid_data::<i1>(&[0x01]);
  assert_invalid_data::<i1>(&[0x7f]);
  assert_invalid_data::<i1>(&[0x80]);
  assert_invalid_data::<i1>(&[0xfe]);

  assert_eq!(round_trip(&u7::MAX), vec![0x7f]);
  assert_invalid_data::<u7>(&[0x80]);
  assert_invalid_data::<u7>(&[0xff]);

  assert_eq!(round_trip(&i7::MAX), vec![0x3f]);
  assert_eq!(round_trip(&i7::MIN), vec![0xc0]);
  assert_eq!(round_trip(&i7::new(-1)), vec![0xff]);
  assert_invalid_data::<i7>(&[0x40]);
  assert_invalid_data::<i7>(&[0x7f]);
  assert_invalid_data::<i7>(&[0x80]);
  assert_invalid_data::<i7>(&[0xbf]);

  // 12-bit little-endian wire format (`FixedBits` matches `Uint`).
  let u12_val = Uint::<U12>::new(0x0abc);
  let fb12_val = FixedBits::from_uint(u12_val);
  assert_eq!(round_trip(&u12_val), vec![0xbc, 0x0a]);
  assert_eq!(round_trip(&fb12_val), vec![0xbc, 0x0a]);
  assert_invalid_data::<Uint<U12>>(&[0xbc, 0x1a]);
  assert_invalid_data::<FixedBits<U12>>(&[0xbc, 0x1a]);
  assert_invalid_data::<Int<U12>>(&[0x00, 0x08]);
  assert_eq!(round_trip(&Int::<U12>::MIN), vec![0x00, 0xf8]);

  // Cross-storage equivalence on 256 bits (`[u64; 4]`, `[u8; 32]`, `[u32; 8]`, `[u128; 2]`).
  let raw_le: [u8; 32] = core::array::from_fn(|i| (i as u8).wrapping_mul(13).wrapping_add(5));
  let u256_a = u256::from_le_bytes(raw_le);
  let u256_b = Uint::<U256, [u8; 32]>::from_le_bytes(raw_le);
  let u256_c = Uint::<U256, [u32; 8]>::from_le_bytes(raw_le);
  let u256_d = Uint::<U256, [u128; 2]>::from_le_bytes(raw_le);
  assert_eq!(round_trip(&u256_a), raw_le.to_vec());
  assert_eq!(round_trip(&u256_b), raw_le.to_vec());
  assert_eq!(round_trip(&u256_c), raw_le.to_vec());
  assert_eq!(round_trip(&u256_d), raw_le.to_vec());
  assert_eq!(round_trip(&b256::from_uint(u256_a)), raw_le.to_vec());

  let i256_a = i256::from_le_bytes(raw_le);
  let i256_b = Int::<U256, [u8; 32]>::from_le_bytes(raw_le);
  assert_eq!(round_trip(&i256_a), raw_le.to_vec());
  assert_eq!(round_trip(&i256_b), raw_le.to_vec());

  // 4096 bits, 512 bytes, which are written in pieces.
  let wide_le: Vec<u8> = (0..512u32)
    .map(|i| (i as u8).wrapping_mul(29).wrapping_add(3))
    .collect();
  let u4096_val = u4096::checked_from_le_slice(&wide_le).unwrap();
  let i4096_val = i4096::checked_from_le_slice(&wide_le).unwrap();
  let b4096_val = b4096::from_uint(u4096_val);
  assert_eq!(round_trip(&u4096_val), wide_le);
  assert_eq!(round_trip(&i4096_val), wide_le);
  assert_eq!(round_trip(&b4096_val), wide_le);
  assert_invalid_data::<u4096>(&wide_le[..511]);
  assert_invalid_data::<i4096>(&wide_le[..511]);
  assert_invalid_data::<b4096>(&wide_le[..511]);
}

#[test]
fn nonzero_integers_wire_format() {
  assert_eq!(round_trip(&NonZeroU1::MIN), vec![0x01]);
  assert_invalid_data::<NonZeroU1>(&[0x00]);
  assert_invalid_data::<NonZeroU1>(&[0x02]);

  assert_eq!(round_trip(&NonZeroI1::MIN), vec![0xff]);
  assert_invalid_data::<NonZeroI1>(&[0x00]);
  assert_invalid_data::<NonZeroI1>(&[0x01]);
  assert_invalid_data::<NonZeroI1>(&[0xfe]);

  let nzu7 = NonZeroU7::new(u7::new(42)).unwrap();
  assert_eq!(round_trip(&nzu7), vec![42]);
  assert_invalid_data::<NonZeroU7>(&[0x00]);
  assert_invalid_data::<NonZeroU7>(&[0x80]);

  let nzi7 = NonZeroI7::new(i7::new(-5)).unwrap();
  assert_eq!(round_trip(&nzi7), vec![0xfb]);
  assert_invalid_data::<NonZeroI7>(&[0x00]);
  assert_invalid_data::<NonZeroI7>(&[0x40]);
  assert_invalid_data::<NonZeroI7>(&[0xbf]);

  // Zero-bit non-zero types hold no value and always reject `&[]`.
  assert_invalid_data::<NonZeroUint<U0>>(&[]);
  assert_invalid_data::<NonZeroInt<U0>>(&[]);

  // Wide 256-bit and 4096-bit non-zero integers.
  let nzu256 = NonZeroU256::new(u256::from(12345u64)).unwrap();
  assert_eq!(round_trip(&nzu256), round_trip(&nzu256.get()));
  assert_invalid_data::<NonZeroU256>(&[0u8; 32]);

  let nzi256 = NonZeroI256::new(i256::from(-12345i64)).unwrap();
  assert_eq!(round_trip(&nzi256), round_trip(&nzi256.get()));
  assert_invalid_data::<NonZeroI256>(&[0u8; 32]);

  let wide_nzu = NonZeroUint::<U4096>::new(u4096::ONE).unwrap();
  let wide_nzi = NonZeroInt::<U4096>::new(i4096::MIN).unwrap();
  assert_eq!(round_trip(&wide_nzu), round_trip(&wide_nzu.get()));
  assert_eq!(round_trip(&wide_nzi), round_trip(&wide_nzi.get()));
  assert_invalid_data::<NonZeroUint<U4096>>(&[0u8; 512]);
  assert_invalid_data::<NonZeroInt<U4096>>(&[0u8; 512]);
}

/// Every byte string of the length of a type of a partial width reads as the value that writes it,
/// or not at all.
#[test]
fn every_byte_string_of_a_partial_width() {
  fn check<T, const BYTES: usize>(values: impl Iterator<Item = T>)
  where
    T: BorshSerialize + BorshDeserialize + PartialEq + core::fmt::Debug,
  {
    let written: HashMap<Vec<u8>, T> = values
      .map(|value| (::borsh::to_vec(&value).unwrap(), value))
      .collect();
    let mut read = 0;
    for wire in 0..1u32 << (8 * BYTES) {
      let wire = &wire.to_le_bytes()[..BYTES];
      match written.get(wire) {
        Some(value) => {
          assert_eq!(&::borsh::from_slice::<T>(wire).unwrap(), value);
          read += 1;
        }
        None => assert_invalid_data::<T>(wire),
      }
    }
    assert_eq!(read, written.len());
  }

  check::<u7, 1>((0..128).map(u7::new));
  check::<i7, 1>((-64..64).map(i7::new));
  check::<Uint<U12>, 2>((0..4096).map(Uint::<U12>::new));
  check::<Int<U12>, 2>((-2048..2048).map(Int::<U12>::new));
  check::<FixedBytes<U12>, 2>(
    (0..4096u16).map(|value| FixedBytes::<U12>::try_from_slice(&value.to_be_bytes()).unwrap()),
  );
}

/// The length prefix of a collection drives as many reads as it says, so `borsh` refuses elements
/// that read no bytes, in a storage that takes memory too.
#[test]
fn a_collection_of_values_without_bytes_is_refused() {
  let prefix = 1000u32.to_le_bytes();
  assert_invalid_data::<Vec<Uint<U0, u8>>>(&prefix);
  assert_invalid_data::<Vec<Uint<U0, [u64; 1]>>>(&prefix);
  assert_invalid_data::<Vec<Int<U0, i8>>>(&prefix);
  assert_invalid_data::<Vec<FixedBits<U0, u8>>>(&prefix);
  assert_invalid_data::<Vec<FixedBytes<U0, u8>>>(&prefix);
  assert_invalid_data::<Vec<FixedHash<U0, [u64; 1]>>>(&prefix);
  assert_invalid_data::<Vec<Wrapping<Uint<U0, u8>>>>(&prefix);
  assert_invalid_data::<Vec<Saturating<Int<U0, i8>>>>(&prefix);
  assert_invalid_data::<Vec<Rounded<Uint<U0, u8>, HalfEven>>>(&prefix);
  assert_invalid_data::<Vec<NonZeroUint<U0>>>(&prefix);
  assert_invalid_data::<Vec<Uint<U0, u64>>>(&[0xff; 4]);

  let error = ::borsh::to_vec(&vec![Uint::<U0, u8>::ZERO; 3]).unwrap_err();
  assert_eq!(error.kind(), ErrorKind::InvalidData);

  // Elements of a bit or more read, and so does a zero-bit value beside something else.
  round_trip(&vec![Wrapping(u1::ONE), Wrapping(u1::ZERO)]);
  round_trip(&vec![(u0::ZERO, 7u8), (u0::ZERO, 8)]);
}

#[test]
fn decimal_scaled_rounded_wrappers_and_rounding_mode() {
  type Price = Decimal<U10, U8>;
  type Small = Decimal<U2, U2, i16>;
  type Volume = Decimal<U10, U9, u64>;
  type FracOnly = Decimal<U0, U4>;
  type IntOnly = Decimal<U4, U0>;
  type WideSigned = Decimal<U60, U18, i320>;
  type MaxUnsigned = Decimal<U308, U0, u1024>;

  // Native signed & unsigned decimals: wire bytes equal canonical LE coefficient.
  let price: Price = dec!(-64250.5);
  assert_eq!(
    round_trip(&price),
    ::borsh::to_vec(&price.into_repr()).unwrap()
  );
  assert_eq!(
    round_trip(&Price::MIN),
    ::borsh::to_vec(&Price::MIN.into_repr()).unwrap()
  );
  assert_eq!(
    round_trip(&Price::MAX),
    ::borsh::to_vec(&Price::MAX.into_repr()).unwrap()
  );

  let small: Small = dec!(-99.99);
  assert_eq!(round_trip(&small), ::borsh::to_vec(&(-9999i16)).unwrap());
  // Out-of-range coefficients rejected with `InvalidData`.
  assert_invalid_data::<Small>(&::borsh::to_vec(&10000i16).unwrap());
  assert_invalid_data::<Small>(&::borsh::to_vec(&(-10000i16)).unwrap());
  assert_invalid_data::<Small>(&::borsh::to_vec(&i16::MAX).unwrap());
  assert_invalid_data::<Small>(&::borsh::to_vec(&i16::MIN).unwrap());

  let vol: Volume = "9999999999.999999999".parse().unwrap();
  assert_eq!(round_trip(&vol), ::borsh::to_vec(&vol.into_repr()).unwrap());
  assert_invalid_data::<Volume>(&::borsh::to_vec(&10_000_000_000_000_000_000u64).unwrap());
  assert_invalid_data::<Volume>(&::borsh::to_vec(&u64::MAX).unwrap());

  // `I == 0` and `F == 0`.
  let frac_only: FracOnly = dec!(-0.1234);
  assert_eq!(
    round_trip(&frac_only),
    ::borsh::to_vec(&(-1234i16)).unwrap()
  );
  assert_invalid_data::<FracOnly>(&::borsh::to_vec(&10000i16).unwrap());

  let int_only: IntOnly = dec!(9999);
  assert_eq!(round_trip(&int_only), ::borsh::to_vec(&9999i16).unwrap());
  assert_invalid_data::<IntOnly>(&::borsh::to_vec(&10000i16).unwrap());

  // Wide decimals (320-bit signed/unsigned and 308-digit 1024-bit unsigned).
  let wide: WideSigned = "-123456789012345678901234567890.000000000000000001"
    .parse()
    .unwrap();
  assert_eq!(
    round_trip(&wide),
    ::borsh::to_vec(&wide.into_repr()).unwrap()
  );
  assert_invalid_data::<WideSigned>(&::borsh::to_vec(&i320::MAX).unwrap());
  assert_invalid_data::<WideSigned>(&::borsh::to_vec(&i320::MIN).unwrap());

  let wide_unsigned: Decimal<U60, U18, u320> = "18.446744073709551621".parse().unwrap();
  assert_eq!(
    round_trip(&wide_unsigned),
    ::borsh::to_vec(&wide_unsigned.into_repr()).unwrap()
  );
  assert_invalid_data::<Decimal<U60, U18, u320>>(&::borsh::to_vec(&u320::MAX).unwrap());

  let max308 = MaxUnsigned::MAX;
  assert_eq!(
    round_trip(&max308),
    ::borsh::to_vec(&max308.into_repr()).unwrap()
  );
  assert_invalid_data::<MaxUnsigned>(&::borsh::to_vec(&u1024::MAX).unwrap());

  // `Scaled<D>`: `D` bytes + `scale: u16` LE, accepting all `0..=65535`.
  for scale in [0u16, 2, 8, 256, u16::MAX] {
    let s = Scaled::new(price, scale);
    let encoded = ::borsh::to_vec(&s).unwrap();
    let mut expected = ::borsh::to_vec(&price).unwrap();
    expected.extend_from_slice(&scale.to_le_bytes());
    assert_eq!(encoded, expected);
    let decoded = ::borsh::from_slice::<Scaled<Price>>(&encoded).unwrap();
    assert_eq!(decoded.value(), s.value());
    assert_eq!(decoded.scale(), s.scale());
  }
  // `Scaled` rejects invalid inner decimal and truncated scale.
  let mut bad_scaled = ::borsh::to_vec(&10000i16).unwrap();
  bad_scaled.extend_from_slice(&2u16.to_le_bytes());
  assert_invalid_data::<Scaled<Small>>(&bad_scaled);
  let mut short_scaled = ::borsh::to_vec(&small).unwrap();
  short_scaled.push(0);
  assert_invalid_data::<Scaled<Small>>(&short_scaled);

  // `Rounded<D, P>`, `Wrapping<T>`, and `Saturating<T>` are wire-transparent.
  let r = Rounded::<Price, HalfEven>::new(price);
  assert_eq!(round_trip(&r), ::borsh::to_vec(&price).unwrap());
  let rs = Rounded::<Scaled<Price>, HalfEven>::new(Scaled::new(price, 12));
  let rs_bytes = ::borsh::to_vec(&rs).unwrap();
  let rs_decoded = ::borsh::from_slice::<Rounded<Scaled<Price>, HalfEven>>(&rs_bytes).unwrap();
  assert_eq!(rs_decoded.as_inner().value(), &price);
  assert_eq!(rs_decoded.as_inner().scale(), 12);

  let w = Wrapping(u256::from(999u64));
  let s = Saturating(i7::new(-17));
  assert_eq!(round_trip(&w), ::borsh::to_vec(&w.0).unwrap());
  assert_eq!(round_trip(&s), ::borsh::to_vec(&s.0).unwrap());

  // `RoundingMode`: explicit tags `0..=7`, rejecting `>= 8` and empty input.
  let modes = [
    (RoundingMode::Up, 0u8),
    (RoundingMode::Down, 1),
    (RoundingMode::Ceiling, 2),
    (RoundingMode::Floor, 3),
    (RoundingMode::HalfUp, 4),
    (RoundingMode::HalfDown, 5),
    (RoundingMode::HalfEven, 6),
    (RoundingMode::Up05, 7),
  ];
  for (mode, tag) in modes {
    assert_eq!(round_trip(&mode), vec![tag]);
  }
  assert_invalid_data::<RoundingMode>(&[]);
  for bad in 8u8..=u8::MAX {
    assert_invalid_data::<RoundingMode>(&[bad]);
  }
}

#[test]
fn sequential_stream_decoding() {
  let addr: Address = h!("0x000102030405060708090a0b0c0d0e0f10111213");
  let qty: u256 = u256::from(1_000_000u64);
  let price: Scaled<Decimal<U10, U8>> = Scaled::new(dec!(42.5), 4);
  let mode = RoundingMode::HalfEven;

  let mut stream = Vec::new();
  addr.serialize(&mut stream).unwrap();
  qty.serialize(&mut stream).unwrap();
  price.serialize(&mut stream).unwrap();
  mode.serialize(&mut stream).unwrap();

  let mut cursor: &[u8] = &stream;
  assert_eq!(Address::deserialize(&mut cursor).unwrap(), addr);
  assert_eq!(u256::deserialize(&mut cursor).unwrap(), qty);
  let decoded_price = Scaled::<Decimal<U10, U8>>::deserialize(&mut cursor).unwrap();
  assert_eq!(decoded_price.value(), price.value());
  assert_eq!(decoded_price.scale(), 4);
  assert_eq!(RoundingMode::deserialize(&mut cursor).unwrap(), mode);
  assert!(cursor.is_empty());
}

fn generic_decimal_round_trip<I, F, R>(d: &Decimal<I, F, R>) -> io::Result<Decimal<I, F, R>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let bytes = ::borsh::to_vec(d)?;
  ::borsh::from_slice(&bytes)
}

fn generic_uint_round_trip<B, R>(x: &Uint<B, R>) -> io::Result<Uint<B, R>>
where
  B: FitsBits<R>,
  R: UintRepr,
{
  let bytes = ::borsh::to_vec(x)?;
  ::borsh::from_slice(&bytes)
}

fn generic_bytes_round_trip<B, R>(x: &FixedBytes<B, R>) -> io::Result<FixedBytes<B, R>>
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  let bytes = ::borsh::to_vec(x)?;
  ::borsh::from_slice(&bytes)
}

fn generic_rounded_round_trip<D, P>(r: &Rounded<D, P>) -> io::Result<Rounded<D, P>>
where
  D: BorshSerialize + BorshDeserialize,
{
  let bytes = ::borsh::to_vec(r)?;
  ::borsh::from_slice(&bytes)
}

#[test]
fn generic_minimal_bounds_borsh() {
  let d: Decimal<U10, U8> = dec!(123.45);
  assert_eq!(generic_decimal_round_trip(&d).unwrap(), d);

  let x = u7::new(77);
  assert_eq!(generic_uint_round_trip(&x).unwrap(), x);

  let b = B160::repeat_byte(0x42);
  assert_eq!(generic_bytes_round_trip(&b).unwrap(), b);

  struct CustomPolicy;
  let r = Rounded::<Decimal<U10, U8>, CustomPolicy>::new(d);
  assert_eq!(generic_rounded_round_trip(&r).unwrap(), r);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_borsh() {
  use std::rc::Rc;

  use karat::{traits::FixedNonZero, typenum::U320};

  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;
  type BoxNzU256 = NonZeroUint<U256, Box<[u64; 4]>>;
  type RcNzI256 = NonZeroInt<U256, Rc<[u64; 4]>>;
  type BoxFb256 = FixedBits<U256, Box<[u64; 4]>>;
  type BoxFby256 = FixedBytes<U256, Box<[u64; 4]>>;
  type RcFh256 = FixedHash<U256, Rc<[u64; 4]>>;
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type RcDec = Decimal<U60, U18, Uint<U320, Rc<[u64; 5]>>>;

  let inline_u = u256::from(0xdead_beef_cafe_babeu64);
  let inline_i = i256::from(-0x1234_5678_9abc_def0i64);
  let inline_fb = b256::from_uint(inline_u);
  let inline_fby = B256::repeat_byte(0xab);
  let inline_fh = H256::from_fixed_bytes(inline_fby);
  let inline_d: Decimal<U60, U18, u320> = "1234567890.000000000000000001".parse().unwrap();

  let box_u: BoxU256 = ::borsh::from_slice(&::borsh::to_vec(&inline_u).unwrap()).unwrap();
  assert_eq!(round_trip(&box_u), ::borsh::to_vec(&inline_u).unwrap());

  let rc_i: RcI256 = ::borsh::from_slice(&::borsh::to_vec(&inline_i).unwrap()).unwrap();
  assert_eq!(round_trip(&rc_i), ::borsh::to_vec(&inline_i).unwrap());

  let box_nzu = BoxNzU256::new(box_u.clone()).unwrap();
  assert_eq!(round_trip(&box_nzu), ::borsh::to_vec(&inline_u).unwrap());
  assert_invalid_data::<BoxNzU256>(&[0u8; 32]);

  let rc_nzi = RcNzI256::new(rc_i.clone()).unwrap();
  assert_eq!(round_trip(&rc_nzi), ::borsh::to_vec(&inline_i).unwrap());
  assert_invalid_data::<RcNzI256>(&[0u8; 32]);

  let box_fb: BoxFb256 = ::borsh::from_slice(&::borsh::to_vec(&inline_fb).unwrap()).unwrap();
  assert_eq!(round_trip(&box_fb), ::borsh::to_vec(&inline_fb).unwrap());

  let box_fby: BoxFby256 = ::borsh::from_slice(&::borsh::to_vec(&inline_fby).unwrap()).unwrap();
  assert_eq!(round_trip(&box_fby), ::borsh::to_vec(&inline_fby).unwrap());

  let rc_fh: RcFh256 = ::borsh::from_slice(&::borsh::to_vec(&inline_fh).unwrap()).unwrap();
  assert_eq!(round_trip(&rc_fh), ::borsh::to_vec(&inline_fh).unwrap());

  let box_dec = BoxDec::from_inline(inline_d);
  let rc_dec = RcDec::from_inline(inline_d);
  let dec_bytes = ::borsh::to_vec(&inline_d).unwrap();
  assert_eq!(round_trip(&box_dec), dec_bytes);
  assert_eq!(round_trip(&rc_dec), dec_bytes);
  assert_invalid_data::<BoxDec>(&::borsh::to_vec(&u320::MAX).unwrap());
  assert_invalid_data::<RcDec>(&::borsh::to_vec(&u320::MAX).unwrap());

  // `Scaled`, `Rounded`, `Wrapping`, `Saturating` over heap storages.
  let box_scaled = Scaled::new(box_dec.clone(), 7);
  let scaled_bytes = ::borsh::to_vec(&box_scaled).unwrap();
  let dec_scaled = ::borsh::from_slice::<Scaled<BoxDec>>(&scaled_bytes).unwrap();
  assert_eq!(dec_scaled.value(), &box_dec);
  assert_eq!(dec_scaled.scale(), 7);

  let rc_rounded = Rounded::<RcDec, HalfEven>::new(rc_dec);
  assert_eq!(round_trip(&rc_rounded), dec_bytes);
  assert_eq!(
    round_trip(&Wrapping(box_u)),
    ::borsh::to_vec(&inline_u).unwrap()
  );
  assert_eq!(
    round_trip(&Saturating(rc_i)),
    ::borsh::to_vec(&inline_i).unwrap()
  );

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;

    type ArcU256 = Uint<U256, Arc<[u64; 4]>>;
    type ArcFh160 = FixedHash<karat::typenum::U160, Arc<[u8; 20]>>;
    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;

    let arc_u: ArcU256 = ::borsh::from_slice(&::borsh::to_vec(&inline_u).unwrap()).unwrap();
    assert_eq!(round_trip(&arc_u), ::borsh::to_vec(&inline_u).unwrap());

    let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
    let arc_addr: ArcFh160 = ::borsh::from_slice(&::borsh::to_vec(&addr).unwrap()).unwrap();
    assert_eq!(round_trip(&arc_addr), ::borsh::to_vec(&addr).unwrap());

    let arc_dec = ArcDec::from_inline(inline_d);
    assert_eq!(round_trip(&arc_dec), dec_bytes);
    assert_invalid_data::<ArcDec>(&::borsh::to_vec(&u320::MAX).unwrap());
  }
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storages_borsh() {
  use karat::{
    traits::FixedNonZero,
    typenum::{U160, U320},
  };

  type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
  type TriNzU256 = NonZeroUint<U256, triomphe::Arc<[u64; 4]>>;
  type TriFh160 = FixedHash<U160, triomphe::Arc<[u8; 20]>>;
  type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;

  let inline_u = u256::from(987_654_321u64);
  let tri_u: TriU256 = ::borsh::from_slice(&::borsh::to_vec(&inline_u).unwrap()).unwrap();
  assert_eq!(round_trip(&tri_u), ::borsh::to_vec(&inline_u).unwrap());

  let tri_nzu = TriNzU256::new(tri_u).unwrap();
  assert_eq!(round_trip(&tri_nzu), ::borsh::to_vec(&inline_u).unwrap());
  assert_invalid_data::<TriNzU256>(&[0u8; 32]);

  let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let tri_addr: TriFh160 = ::borsh::from_slice(&::borsh::to_vec(&addr).unwrap()).unwrap();
  assert_eq!(round_trip(&tri_addr), ::borsh::to_vec(&addr).unwrap());

  let inline_d: Decimal<U60, U18, u320> = "42.125".parse().unwrap();
  let tri_dec = TriDec::from_inline(inline_d);
  assert_eq!(round_trip(&tri_dec), ::borsh::to_vec(&inline_d).unwrap());
  assert_invalid_data::<TriDec>(&::borsh::to_vec(&u320::MAX).unwrap());
}
