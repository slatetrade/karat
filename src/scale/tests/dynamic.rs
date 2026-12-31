//! SCALE codec tests for [`DynamicDecimal`] and `GrowingDecimal`.

use std::vec::Vec;

use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, EncodeLike, MaxEncodedLen};
use typenum::{U2, U9, U18, U19, U28, U38, U76, U96, U256};

use crate::{DynamicDecimal, Int, Uint, VariableScale};

const SCALES: [i32; 5] = [0, 2, -3, i32::MIN, i32::MAX];

fn round_trip_fixed<T>(value: &T, expected_len: usize) -> Vec<u8>
where
  T: VariableScale + EncodeLike + MaxEncodedLen + DecodeWithMemTracking,
  T::Repr: PartialEq + core::fmt::Debug,
{
  assert_eq!(T::encoded_fixed_size(), Some(expected_len));
  assert_eq!(T::max_encoded_len(), expected_len);
  let bytes = value.encode();
  assert_eq!(bytes.len(), expected_len);
  assert_eq!(value.size_hint(), expected_len);
  assert_eq!(value.encoded_size(), expected_len);
  value.using_encoded(|encoded| assert_eq!(encoded, bytes.as_slice()));

  for end in 0..bytes.len() {
    let mut slice = &bytes[..end];
    assert!(T::decode(&mut slice).is_err());
  }

  let mut with_tail = bytes.clone();
  with_tail.extend([0x88, 0x99]);
  let mut rest = with_tail.as_slice();
  let decoded = T::decode(&mut rest).expect("scale decode");
  assert_eq!(rest, &[0x88, 0x99]);
  assert_eq!(decoded.into_parts(), value.clone().into_parts());
  bytes
}

fn exercise_fixed<T>(expected_len: usize)
where
  T: VariableScale + EncodeLike + MaxEncodedLen + DecodeWithMemTracking,
  T::Repr: PartialEq + core::fmt::Debug,
{
  let max_text = "9".repeat(T::DIGITS as usize);
  let min_text = std::format!("-{max_text}");
  for scale in SCALES {
    let zero = T::default().rescale_exact(scale).unwrap();
    round_trip_fixed(&zero, expected_len);

    let max_val = T::parse(&max_text).unwrap();
    let max_at_scale = T::from_parts(max_val.into_parts().0, scale).unwrap();
    round_trip_fixed(&max_at_scale, expected_len);

    if T::SIGNED {
      let min_val = T::parse(&min_text).unwrap();
      let min_at_scale = T::from_parts(min_val.into_parts().0, scale).unwrap();
      round_trip_fixed(&min_at_scale, expected_len);
    }
  }
  let a = T::parse("1.5").unwrap();
  let b = T::parse("1.500").unwrap();
  assert_ne!(
    round_trip_fixed(&a, expected_len),
    round_trip_fixed(&b, expected_len)
  );
}

#[test]
fn fixed_round_trips_and_golden_bytes() {
  exercise_fixed::<DynamicDecimal<U9, i32>>(8);
  exercise_fixed::<DynamicDecimal<U18, i64>>(12);
  exercise_fixed::<DynamicDecimal<U38, i128>>(20);
  exercise_fixed::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(16);
  exercise_fixed::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(36);
  exercise_fixed::<DynamicDecimal<U19, u64>>(12);
  exercise_fixed::<DynamicDecimal<U28, Uint<U96, [u32; 3]>>>(16);

  // Golden bytes match Borsh octet-for-octet.
  let v = DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap();
  assert_eq!(
    round_trip_fixed(&v, 8),
    [0xc7, 0xcf, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00]
  );
  let z = DynamicDecimal::<U9, i32>::from_parts(0, -3).unwrap();
  assert_eq!(
    round_trip_fixed(&z, 8),
    [0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff]
  );

  // Out-of-range refusals.
  let mut bad = [0u8; 8];
  bad[..4].copy_from_slice(&1_000_000_000i32.to_le_bytes());
  assert!(DynamicDecimal::<U9, i32>::decode(&mut &bad[..]).is_err());
  bad[..4].copy_from_slice(&(-1_000_000_000i32).to_le_bytes());
  assert!(DynamicDecimal::<U9, i32>::decode(&mut &bad[..]).is_err());
  bad[..4].copy_from_slice(&i32::MIN.to_le_bytes());
  assert!(DynamicDecimal::<U9, i32>::decode(&mut &bad[..]).is_err());
  assert!(DynamicDecimal::<U2, i8>::decode(&mut &[100u8, 0, 0, 0, 0][..]).is_err());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_and_growing_round_trips() {
  use std::{boxed::Box, rc::Rc};

  use typenum::{U100, U4096};

  use crate::GrowingDecimal;

  exercise_fixed::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(36);
  exercise_fixed::<DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>>(36);
  #[cfg(target_has_atomic = "ptr")]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>>(36);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>>(36);

  assert_eq!(GrowingDecimal::<U100>::encoded_fixed_size(), None);

  fn round_trip_growing<D>(value: &GrowingDecimal<D>) -> Vec<u8>
  where
    GrowingDecimal<D>: VariableScale<Repr = crate::Growing> + EncodeLike + DecodeWithMemTracking,
  {
    let bytes = value.encode();
    assert_eq!(value.size_hint(), bytes.len());
    assert_eq!(value.encoded_size(), bytes.len());
    value.using_encoded(|encoded| assert_eq!(encoded, bytes.as_slice()));
    for end in 0..bytes.len() {
      let mut slice = &bytes[..end];
      assert!(GrowingDecimal::<D>::decode(&mut slice).is_err());
    }
    let mut with_tail = bytes.clone();
    with_tail.extend([0xaa, 0xbb]);
    let mut rest = with_tail.as_slice();
    let decoded = GrowingDecimal::<D>::decode(&mut rest).expect("scale growing decode");
    assert_eq!(rest, &[0xaa, 0xbb]);
    assert_eq!(decoded.into_parts(), value.clone().into_parts());
    bytes
  }

  // Golden bytes match Borsh octet-for-octet.
  let v = GrowingDecimal::<U100>::parse("-123.45").unwrap();
  assert_eq!(
    round_trip_growing(&v),
    [
      0x01, 0x02, 0x00, 0x00, 0x00, 0x39, 0x30, 0x02, 0x00, 0x00, 0x00
    ]
  );
  let z = GrowingDecimal::<U100>::from_le_words(&[], false, -3).unwrap();
  assert_eq!(
    round_trip_growing(&z),
    [0x00, 0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff]
  );

  for scale in SCALES {
    let zs = GrowingDecimal::<U100>::from_le_words(&[], false, scale).unwrap();
    round_trip_growing(&zs);

    let max_text = "9".repeat(100);
    let max_base = GrowingDecimal::<U100>::parse(&max_text).unwrap();
    let max_s = GrowingDecimal::<U100>::from_parts(max_base.into_parts().0, scale).unwrap();
    round_trip_growing(&max_s);

    let min_text = std::format!("-{max_text}");
    let min_base = GrowingDecimal::<U100>::parse(&min_text).unwrap();
    let min_s = GrowingDecimal::<U100>::from_parts(min_base.into_parts().0, scale).unwrap();
    round_trip_growing(&min_s);
  }

  let big = GrowingDecimal::<U4096>::parse(&std::format!("-123456789{}", "0".repeat(200))).unwrap();
  round_trip_growing(&big);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growing_multi_chunk_round_trip() {
  use parity_scale_codec::MemTrackingInput;
  use typenum::U1048576;

  use crate::GrowingDecimal;

  // 625 words = 5,000 bytes > 4,096-byte chunk size (~12,041 decimal digits).
  let words: Vec<u64> = (0..625u64)
    .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    .collect();
  let v = GrowingDecimal::<U1048576>::from_le_words(&words, true, -17).unwrap();
  let bytes = v.encode();
  assert!(bytes.len() > 5 + 4096 + 4);

  let mut slice = bytes.as_slice();
  let mut reader = MemTrackingInput::new(&mut slice, 625 * 8 + 1);
  let decoded = GrowingDecimal::<U1048576>::decode(&mut reader).expect("multi-chunk decode");
  assert!(slice.is_empty());
  assert_eq!(reader.used_mem(), 625 * 8);
  assert_eq!(decoded.into_parts(), v.into_parts());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growing_refusals_and_memory_tracking() {
  use std::{boxed::Box, vec};

  use parity_scale_codec::{DecodeLimit, MemTrackingInput};
  use typenum::{U100, U1048576};

  use crate::GrowingDecimal;

  // Refusals charge 0 bytes of tracked memory.
  fn refused<D>(bytes: &[u8])
  where
    GrowingDecimal<D>: VariableScale + DecodeWithMemTracking,
  {
    let mut slice = bytes;
    let mut reader = MemTrackingInput::new(&mut slice, usize::MAX);
    assert!(GrowingDecimal::<D>::decode(&mut reader).is_err());
    assert_eq!(reader.used_mem(), 0);
  }

  // Invalid sign, negative zero, trailing zero byte, len > max, len == u32::MAX, mag == 10^D.
  refused::<U100>(&[2, 0, 0, 0, 0, 0, 0, 0, 0]);
  refused::<U100>(&[1, 0, 0, 0, 0, 0, 0, 0, 0]);
  refused::<U100>(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
  refused::<U100>(&[0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
  refused::<U2>(&[0, 2, 0, 0, 0, 1, 1, 0, 0, 0, 0]);
  refused::<U100>(&[0, 0xff, 0xff, 0xff, 0xff]);
  refused::<U1048576>(&[0, 0xff, 0xff, 0xff, 0xff]);
  refused::<U2>(&[0, 1, 0, 0, 0, 0x64, 0, 0, 0, 0]);

  let mut ten18 = vec![0u8, 8, 0, 0, 0];
  ten18.extend_from_slice(&1_000_000_000_000_000_000u64.to_le_bytes());
  ten18.extend_from_slice(&0i32.to_le_bytes());
  refused::<U18>(&ten18);

  // Short input claiming 100,000 bytes fails without charging 100,000 bytes.
  let mut short = vec![0u8];
  short.extend_from_slice(&100_000u32.to_le_bytes());
  short.extend_from_slice(&[1u8; 10]);
  let mut short_slice = short.as_slice();
  let mut short_reader = MemTrackingInput::new(&mut short_slice, 4096);
  assert!(GrowingDecimal::<U1048576>::decode(&mut short_reader).is_err());

  // Zero allocates nothing: depth 0 and memory limit 0 succeed.
  let z_bytes = GrowingDecimal::<U100>::from_le_words(&[], false, 5)
    .unwrap()
    .encode();
  let mut s = z_bytes.as_slice();
  assert!(GrowingDecimal::<U100>::decode_with_depth_limit(0, &mut s).is_ok());
  let mut s = z_bytes.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 0);
  assert!(GrowingDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 0);

  // Valid 1-word growing value charges 8 bytes (`1 * size_of::<u64>()`) and 1 depth level.
  let one_word = GrowingDecimal::<U100>::parse("-123.45").unwrap().encode();
  let mut s = one_word.as_slice();
  assert!(GrowingDecimal::<U100>::decode_with_depth_limit(0, &mut s).is_err());
  let mut s = one_word.as_slice();
  assert!(GrowingDecimal::<U100>::decode_with_depth_limit(1, &mut s).is_ok());
  let mut s = one_word.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 8);
  assert!(GrowingDecimal::<U100>::decode(&mut r).is_err());
  let mut s = one_word.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 9);
  assert!(GrowingDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 8);

  // Valid 2-word growing value (`10^20`) charges 16 bytes.
  let two_words = GrowingDecimal::<U100>::parse("100000000000000000000")
    .unwrap()
    .encode();
  let mut s = two_words.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 17);
  assert!(GrowingDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 16);

  // Invalid fixed heap decimal charges 0 memory.
  let bad_heap = [0x7fu8; 36];
  let mut s = bad_heap.as_slice();
  let mut r = MemTrackingInput::new(&mut s, usize::MAX);
  assert!(DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::decode(&mut r).is_err());
  assert_eq!(r.used_mem(), 0);
}

#[cfg(feature = "borsh")]
#[test]
fn dynamic_borsh_agreement() {
  fn agrees<T>(value: &T)
  where
    T: VariableScale + ::borsh::BorshSerialize + EncodeLike + DecodeWithMemTracking,
    T::Repr: PartialEq + core::fmt::Debug,
  {
    let borsh_bytes = ::borsh::to_vec(value).unwrap();
    let scale_bytes = value.encode();
    assert_eq!(scale_bytes, borsh_bytes);
    let mut slice = scale_bytes.as_slice();
    let decoded = T::decode(&mut slice).unwrap();
    assert!(slice.is_empty());
    assert_eq!(decoded.into_parts(), value.clone().into_parts());
  }

  agrees(&DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap());
  agrees(&DynamicDecimal::<U9, i32>::from_parts(0, i32::MIN).unwrap());
  agrees(&DynamicDecimal::<U18, i64>::parse("-999999999999999999e10").unwrap());
  agrees(&DynamicDecimal::<U38, i128>::parse("12345678901234567890.001").unwrap());
  agrees(&DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-123.4500").unwrap());
  agrees(&DynamicDecimal::<U76, Int<U256, [u64; 4]>>::parse("1.23456789").unwrap());
  agrees(&DynamicDecimal::<U19, u64>::from_parts(12_345, -3).unwrap());

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::boxed::Box;

    use typenum::{U100, U4096};

    use crate::GrowingDecimal;

    agrees(&DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("-42.50").unwrap());
    agrees(&GrowingDecimal::<U100>::from_le_words(&[], false, -3).unwrap());
    agrees(&GrowingDecimal::<U100>::parse("-123.450").unwrap());
    agrees(&GrowingDecimal::<U4096>::parse(&std::format!("-{}", "9".repeat(120))).unwrap());
  }
}
