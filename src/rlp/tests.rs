use core::fmt::Debug;
use std::vec;

use alloy_rlp::encode;
use typenum::{
  U0, U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16, U128, U256, U440,
  U448, U2048, U4096,
};

use super::*;
use crate::{bigint::floats::Words, u0, u7, u256, u4096};

fn check<T: Decodable + Encodable>(input: &[u8]) -> Result<T> {
  let mut rest = input;
  let result = T::decode(&mut rest);
  match &result {
    Ok(value) => {
      let used = input.len() - rest.len();
      assert_eq!(value.length(), used);
      assert_eq!(encode(value), input[..used]);
      assert_eq!(rest, &input[used..]);
    }
    Err(_) => assert_eq!(rest, input),
  }
  result
}

fn round_trip<T: Encodable + Decodable + Debug + Eq>(value: T, bytes: &[u8]) {
  assert_eq!(encode(&value), bytes);
  assert_eq!(value.length(), bytes.len());
  let mut two = bytes.to_vec();
  two.extend_from_slice(&[0x81, 0x80]);
  assert_eq!(check::<T>(&two), Ok(value));
}

fn reject<T: Decodable + Encodable + Debug>(bytes: &[u8], error: Error) {
  assert_eq!(check::<T>(bytes).unwrap_err(), error);
}

fn short(bytes: &[u8]) {
  let mut native = bytes;
  assert_eq!(
    check::<Uint<U16>>(bytes).map(|n| n.value()),
    u16::decode(&mut native)
  );
  let mut fixed = bytes;
  assert_eq!(
    check::<FixedBytes<U16>>(bytes).is_ok(),
    <[u8; 2]>::decode(&mut fixed).is_ok()
  );
  let _ = check::<u0>(bytes);
  let _ = check::<NonZeroUint<U7>>(bytes);
  let _ = check::<FixedBits<U7>>(bytes);
  let _ = check::<FixedHash<U1>>(bytes);
  let _ = check::<Wrapping<u7>>(bytes);
  let _ = check::<Saturating<Uint<U9>>>(bytes);
}

#[test]
fn every_short_input() {
  short(&[]);
  for first in 0..=u8::MAX {
    short(&[first]);
    for second in 0..=u8::MAX {
      short(&[first, second]);
    }
  }
}

#[test]
fn every_small_scalar_and_fixed_string() {
  macro_rules! widths {
    ($($bits:ty),+) => {$({
      type Number = Uint<$bits>;
      for n in 0..=Number::MAX.value() {
        let value = Number::new(n);
        round_trip(value, &encode(n));
        let be = n.to_be_bytes();
        let string = encode(&be[..]);
        round_trip(FixedBits::from_uint(value), &string);
        let bytes = FixedBytes::<$bits>::try_from_slice(&be).unwrap();
        round_trip(bytes, &string);
        round_trip(FixedHash::from_fixed_bytes(bytes), &string);
      }
    })+};
  }
  widths!(
    U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16
  );
  round_trip(u0::ZERO, &[0x80]);
  reject::<NonZeroUint<U0>>(&[0x80], Error::Custom("non-zero integer cannot be zero"));
  round_trip(FixedBits::<U0>::ZERO, &[0x80]);
  round_trip(FixedBytes::<U0>::ZERO, &[0x80]);
  round_trip(FixedHash::<U0>::ZERO, &[0x80]);
  round_trip(Uint::<U128>::MAX, &encode(u128::MAX));
}

#[test]
fn scalars_have_no_padding() {
  round_trip(NonZeroUint::<U7>::new(u7::ONE).unwrap(), &[1]);
  round_trip(Wrapping(u256::ONE), &[1]);
  round_trip(Saturating(u256::ZERO), &[0x80]);
  round_trip(FixedBits::from_uint(Uint::<U9>::ONE), &[0x82, 0, 1]);
  round_trip(FixedBytes::<U8>::ZERO, &[0]);
  round_trip(FixedHash::<U8>::repeat_byte(0xff), &[0x81, 0xff]);
  reject::<Uint<U16>>(&[0], Error::LeadingZero);
  reject::<u7>(&[0x82, 0, 1], Error::LeadingZero);
  reject::<u7>(&[0x81, 0x80], Error::Overflow);
  reject::<u0>(&[1], Error::Overflow);
  reject::<Uint<U9>>(&[0x82, 2, 0], Error::Overflow);
  reject::<NonZeroUint<U9>>(&[0], Error::LeadingZero);
  reject::<NonZeroUint<U9>>(&[0x80], Error::Custom("non-zero integer cannot be zero"));
  reject::<FixedBytes<U9>>(&[0x82, 2, 0], Error::Overflow);
  reject::<FixedHash<U9>>(&[0x82, 2, 0], Error::Overflow);
  reject::<FixedBits<U9>>(&[0x82, 2, 0], Error::Overflow);
  reject::<FixedHash<U9>>(&[1], Error::UnexpectedLength);
  reject::<FixedBits<U9>>(&[0x83, 0, 0, 0], Error::UnexpectedLength);
  reject::<FixedBytes<U0>>(&[0], Error::UnexpectedLength);
}

#[test]
fn header_errors_and_cursor() {
  for (bytes, error) in [
    (&[][..], Error::InputTooShort),
    (&[0xc0], Error::UnexpectedList),
    (&[0xc1], Error::InputTooShort),
    (&[0x81, 0], Error::NonCanonicalSingleByte),
    (&[0xb8, 55], Error::NonCanonicalSize),
    (&[0xb9, 0, 56], Error::LeadingZero),
    (&[0xb9, 1], Error::InputTooShort),
    (&[0xf8, 56], Error::InputTooShort),
  ] {
    reject::<u256>(bytes, error);
    reject::<FixedHash<U256>>(bytes, error);
  }
  let huge = [0xbf, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
  let error = Header::decode_bytes(&mut &huge[..], false).unwrap_err();
  reject::<u256>(&huge, error);
}

fn truncations<T: Decodable + Encodable>(bytes: &[u8]) {
  for end in 0..bytes.len() {
    assert!(matches!(
      check::<T>(&bytes[..end]),
      Err(Error::InputTooShort)
    ));
  }
  assert!(check::<T>(bytes).is_ok());
}

#[test]
fn string_length_boundaries_and_truncations() {
  for len in [
    0, 1, 2, 31, 32, 33, 54, 55, 56, 57, 254, 255, 256, 257, 511, 512, 513, 65535, 65536,
  ] {
    let mut payload = vec![0x81u8; len];
    if len > 1 {
      payload[len - 1] = 0x34;
    }
    let bytes = encode(payload.as_slice());
    if len <= 512 {
      truncations::<u4096>(&bytes);
    } else {
      reject::<u4096>(&bytes, Error::Overflow);
    }
    macro_rules! fixed_len {
      ($bits:ty, $n:literal) => {
        if len == $n {
          truncations::<FixedBytes<$bits>>(&bytes);
          truncations::<FixedHash<$bits>>(&bytes);
          truncations::<FixedBits<$bits>>(&bytes);
        } else {
          reject::<FixedBytes<$bits>>(&bytes, Error::UnexpectedLength);
          reject::<FixedBits<$bits>>(&bytes, Error::UnexpectedLength);
        }
      };
    }
    fixed_len!(U440, 55);
    fixed_len!(U448, 56);
    fixed_len!(U2048, 256);
    fixed_len!(U4096, 512);
  }
}

#[test]
fn random_prefixes() {
  let mut rng = Words::new(812);
  let mut bytes = [0; 530];
  for i in 0..2048 {
    for chunk in bytes.chunks_mut(8) {
      chunk.copy_from_slice(&rng.next().to_le_bytes()[..chunk.len()]);
    }
    let input = &bytes[..i % (bytes.len() + 1)];
    let _ = check::<u4096>(input);
    let _ = check::<Uint<U9, [u128; 2]>>(input);
    let _ = check::<NonZeroUint<U256>>(input);
    let _ = check::<FixedBytes<U256, [u16; 16]>>(input);
    let _ = check::<FixedHash<U9>>(input);
    let _ = check::<FixedBits<U9>>(input);
  }
}

#[test]
fn storages_agree() {
  let payload: [u8; 32] = core::array::from_fn(|i| i as u8 + 1);
  let bytes = encode(payload);
  let value = u256::from_be_bytes(payload);
  round_trip(value, &bytes);
  round_trip(FixedBits::from_uint(value), &bytes);
  round_trip(NonZeroUint::<U256>::new(value).unwrap(), &bytes);
  round_trip(FixedHash::<U256>::from_be_bytes(payload), &bytes);
  fn same<R: UintRepr + BytesRepr>(bytes: &[u8])
  where
    U256: FitsBits<R> + FitsBytes<R>,
  {
    assert!(check::<Uint<U256, R>>(bytes).is_ok());
    assert!(check::<FixedBits<U256, R>>(bytes).is_ok());
    assert!(check::<FixedHash<U256, R>>(bytes).is_ok());
    assert!(check::<FixedBytes<U256, R>>(bytes).is_ok());
  }
  same::<[u8; 32]>(&bytes);
  same::<[u16; 16]>(&bytes);
  same::<[u32; 8]>(&bytes);
  same::<[u64; 4]>(&bytes);
  same::<[u128; 2]>(&bytes);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    same::<std::boxed::Box<[u32; 8]>>(&bytes);
    same::<std::rc::Rc<[u128; 2]>>(&bytes);
    same::<std::sync::Arc<[u8; 32]>>(&bytes);
  }
  #[cfg(feature = "triomphe")]
  same::<triomphe::Arc<[u64; 4]>>(&bytes);
}
