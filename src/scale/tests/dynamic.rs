//! SCALE codec tests for [`DynamicDecimal`] and `GrowableDecimal`.

use std::vec::Vec;

#[cfg(any(feature = "std", feature = "alloc"))]
use parity_scale_codec::Encode;
use parity_scale_codec::{Decode, DecodeWithMemTracking, EncodeLike, MaxEncodedLen};
use typenum::{U2, U9, U18, U19, U28, U38, U64, U76, U96, U256};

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

  // `-1.50` from `DynamicDecimal<U9, i64>` has the 12 bytes of `DynamicDecimal<U18, i64>`:
  // width follows the storage, not the digit bound.
  let expected_150_i64 = [
    0x6a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00,
  ];
  assert_eq!(
    round_trip_fixed(&DynamicDecimal::<U9, i64>::parse("-1.50").unwrap(), 12),
    expected_150_i64
  );
  assert_eq!(
    round_trip_fixed(&DynamicDecimal::<U18, i64>::parse("-1.50").unwrap(), 12),
    expected_150_i64
  );

  // Equal bytes across `i64`, `Int<U64, [u32; 2]>`, `Int<U64, [u64; 1]>`, and their `Box`.
  assert_eq!(
    round_trip_fixed(
      &DynamicDecimal::<U18, Int<U64, [u32; 2]>>::parse("-1.50").unwrap(),
      12
    ),
    expected_150_i64
  );
  assert_eq!(
    round_trip_fixed(
      &DynamicDecimal::<U18, Int<U64, [u64; 1]>>::parse("-1.50").unwrap(),
      12
    ),
    expected_150_i64
  );
  let multi_i64 = round_trip_fixed(
    &DynamicDecimal::<U18, i64>::parse("-123456789012.345").unwrap(),
    12,
  );
  assert_eq!(
    round_trip_fixed(
      &DynamicDecimal::<U18, Int<U64, [u32; 2]>>::parse("-123456789012.345").unwrap(),
      12
    ),
    multi_i64
  );
  assert_eq!(
    round_trip_fixed(
      &DynamicDecimal::<U18, Int<U64, [u64; 1]>>::parse("-123456789012.345").unwrap(),
      12
    ),
    multi_i64
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::boxed::Box;

    assert_eq!(
      round_trip_fixed(
        &DynamicDecimal::<U18, Int<U64, Box<[u32; 2]>>>::parse("-1.50").unwrap(),
        12
      ),
      expected_150_i64
    );
    assert_eq!(
      round_trip_fixed(
        &DynamicDecimal::<U18, Int<U64, Box<[u64; 1]>>>::parse("-1.50").unwrap(),
        12
      ),
      expected_150_i64
    );
    assert_eq!(
      round_trip_fixed(
        &DynamicDecimal::<U18, Int<U64, Box<[u32; 2]>>>::parse("-123456789012.345").unwrap(),
        12
      ),
      multi_i64
    );
    assert_eq!(
      round_trip_fixed(
        &DynamicDecimal::<U18, Int<U64, Box<[u64; 1]>>>::parse("-123456789012.345").unwrap(),
        12
      ),
      multi_i64
    );
  }

  // One coefficient over `[u32; 3]` whose twelve bytes all differ (`0x01..=0x0c`), scale `2`.
  let distinct = DynamicDecimal::<U28, Int<U96, [u32; 3]>>::from_le_words(
    &[0x0807_0605_0403_0201, 0x0c0b_0a09],
    false,
    2,
  )
  .unwrap();
  assert_eq!(
    round_trip_fixed(&distinct, 16),
    [
      0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x02, 0x00, 0x00,
      0x00,
    ]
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
fn heap_and_growable_round_trips() {
  use std::{boxed::Box, rc::Rc};

  use typenum::{U100, U4096, U1048576};

  use crate::GrowableDecimal;

  exercise_fixed::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(36);
  exercise_fixed::<DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>>(36);
  #[cfg(target_has_atomic = "ptr")]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>>(36);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>>(36);

  assert_eq!(GrowableDecimal::<U100>::encoded_fixed_size(), None);

  fn round_trip_growable<D>(value: &GrowableDecimal<D>) -> Vec<u8>
  where
    GrowableDecimal<D>: VariableScale<Repr = crate::Growable> + EncodeLike + DecodeWithMemTracking,
  {
    let bytes = value.encode();
    assert_eq!(value.size_hint(), bytes.len());
    assert_eq!(value.encoded_size(), bytes.len());
    value.using_encoded(|encoded| assert_eq!(encoded, bytes.as_slice()));
    for end in 0..bytes.len() {
      let mut slice = &bytes[..end];
      assert!(GrowableDecimal::<D>::decode(&mut slice).is_err());
    }
    let mut with_tail = bytes.clone();
    with_tail.extend([0xaa, 0xbb]);
    let mut rest = with_tail.as_slice();
    let decoded = GrowableDecimal::<D>::decode(&mut rest).expect("scale growable decode");
    assert_eq!(rest, &[0xaa, 0xbb]);
    assert_eq!(decoded.into_parts(), value.clone().into_parts());
    bytes
  }

  // Golden bytes for SCALE `Growable` (`(bool, Vec<u8>, i32)` with `Compact<u32>` length).
  let v150 = GrowableDecimal::<U100>::parse("-1.50").unwrap();
  assert_eq!(
    round_trip_growable(&v150),
    [0x01, 0x04, 0x96, 0x02, 0x00, 0x00, 0x00]
  );
  let v = GrowableDecimal::<U100>::parse("-123.45").unwrap();
  assert_eq!(
    round_trip_growable(&v),
    [0x01, 0x08, 0x39, 0x30, 0x02, 0x00, 0x00, 0x00]
  );
  let z = GrowableDecimal::<U100>::from_le_words(&[], false, -3).unwrap();
  assert_eq!(
    round_trip_growable(&z),
    [0x00, 0x00, 0xfd, 0xff, 0xff, 0xff]
  );

  // Bytes written by `GrowableDecimal<U18>` read back identically as `GrowableDecimal<U4096>`.
  let g18 = GrowableDecimal::<U18>::parse("-1234567890123456.78").unwrap();
  let g18_bytes = g18.encode();
  let mut g18_slice = g18_bytes.as_slice();
  let g4096 = GrowableDecimal::<U4096>::decode(&mut g18_slice).unwrap();
  assert!(g18_slice.is_empty());
  assert_eq!(g4096.into_parts(), g18.into_parts());

  // Bytes match SCALE's own `(bool, Vec<u8>, i32)` encoding across compact-length boundaries.
  for (idx, &byte_len) in [0usize, 1, 63, 64, 16_383, 16_384].iter().enumerate() {
    let negative = byte_len > 0 && idx % 2 == 1;
    let scale = (idx as i32) * 5 - 7;
    let mut mag_bytes: Vec<u8> = (0..byte_len)
      .map(|i| ((i * 37 + idx * 13 + 1) & 0xff) as u8)
      .collect();
    if let Some(last) = mag_bytes.last_mut() {
      *last |= 0x80;
    }
    let words: Vec<u64> = mag_bytes
      .chunks(8)
      .map(|chunk| {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        u64::from_le_bytes(buf)
      })
      .collect();
    let val = GrowableDecimal::<U1048576>::from_le_words(&words, negative, scale).unwrap();
    let expected = (negative, mag_bytes, scale).encode();
    let encoded = val.encode();
    assert_eq!(encoded, expected);
    assert_eq!(val.size_hint(), expected.len());
    assert_eq!(val.encoded_size(), expected.len());
    val.using_encoded(|wire| assert_eq!(wire, expected.as_slice()));

    let mut with_tail = encoded.clone();
    with_tail.extend([0xaa, 0xbb]);
    let mut rest = with_tail.as_slice();
    let decoded = GrowableDecimal::<U1048576>::decode(&mut rest).expect("tuple-match decode");
    assert_eq!(rest, &[0xaa, 0xbb]);
    assert_eq!(decoded.into_parts(), val.into_parts());

    let mut truncated = &encoded[..encoded.len() - 1];
    assert!(GrowableDecimal::<U1048576>::decode(&mut truncated).is_err());
  }

  for scale in SCALES {
    let zs = GrowableDecimal::<U100>::from_le_words(&[], false, scale).unwrap();
    round_trip_growable(&zs);

    let max_text = "9".repeat(100);
    let max_base = GrowableDecimal::<U100>::parse(&max_text).unwrap();
    let max_s = GrowableDecimal::<U100>::from_parts(max_base.into_parts().0, scale).unwrap();
    round_trip_growable(&max_s);

    let min_text = std::format!("-{max_text}");
    let min_base = GrowableDecimal::<U100>::parse(&min_text).unwrap();
    let min_s = GrowableDecimal::<U100>::from_parts(min_base.into_parts().0, scale).unwrap();
    round_trip_growable(&min_s);
  }

  let big =
    GrowableDecimal::<U4096>::parse(&std::format!("-123456789{}", "0".repeat(200))).unwrap();
  round_trip_growable(&big);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_multi_chunk_round_trip() {
  use parity_scale_codec::{Compact, CompactLen, DecodeLimit, MemTrackingInput};
  use typenum::U1048576;

  use crate::GrowableDecimal;

  // 625 words = 5,000 bytes > 4,096-byte initial cap (~12,041 decimal digits).
  let words: Vec<u64> = (0..625u64)
    .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    .collect();
  let v = GrowableDecimal::<U1048576>::from_le_words(&words, true, -17).unwrap();
  let bytes = v.encode();
  assert!(bytes.len() > 1 + 2 + 4096 + 4);

  let mut slice = bytes.as_slice();
  let mut reader = MemTrackingInput::new(&mut slice, 625 * 8 + 1);
  let decoded = GrowableDecimal::<U1048576>::decode(&mut reader).expect("multi-chunk decode");
  assert_eq!(reader.used_mem(), 625 * 8);
  assert!(slice.is_empty());
  assert_eq!(decoded.into_parts(), v.into_parts());

  // Chunk (256 B) and initial-cap (4,096 B) boundary lengths.
  for (idx, &byte_len) in [255usize, 256, 257, 4_095, 4_096, 4_097].iter().enumerate() {
    let word_count = byte_len.div_ceil(8);
    let expected_mem = word_count * size_of::<u64>();
    let top_bytes = ((byte_len - 1) % 8) + 1;
    let top_mask = if top_bytes == 8 {
      u64::MAX
    } else {
      (1u64 << (top_bytes * 8)) - 1
    };
    let top_msb = 1u64 << ((top_bytes - 1) * 8);
    let mut mag: Vec<u64> = (0..word_count as u64)
      .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xa5a5_5a5a_1234_5678)
      .collect();
    mag[word_count - 1] = (mag[word_count - 1] & top_mask) | top_msb;

    let negative = idx % 2 == 1;
    let scale = (idx as i32) * 3 - 5;
    let val = GrowableDecimal::<U1048576>::from_le_words(&mag, negative, scale).unwrap();
    let encoded = val.encode();
    let compact_len = Compact::<u32>::compact_len(&(byte_len as u32));
    let header_len = 1 + compact_len;
    assert_eq!(encoded.len(), header_len + byte_len + 4);
    assert_eq!(val.size_hint(), encoded.len());
    assert_eq!(val.encoded_size(), encoded.len());
    assert_eq!(
      &encoded[1..header_len],
      Compact(byte_len as u32).encode().as_slice()
    );
    val.using_encoded(|wire| assert_eq!(wire, encoded.as_slice()));

    let mut slice = encoded.as_slice();
    assert!(GrowableDecimal::<U1048576>::decode_with_depth_limit(0, &mut slice).is_err());
    let mut slice = encoded.as_slice();
    assert!(GrowableDecimal::<U1048576>::decode_with_depth_limit(1, &mut slice).is_ok());

    let mut slice = encoded.as_slice();
    let mut tight = MemTrackingInput::new(&mut slice, expected_mem);
    assert!(GrowableDecimal::<U1048576>::decode(&mut tight).is_err());

    let mut slice = encoded.as_slice();
    let mut reader = MemTrackingInput::new(&mut slice, expected_mem + 1);
    let decoded = GrowableDecimal::<U1048576>::decode(&mut reader).expect("boundary decode");
    assert_eq!(reader.used_mem(), expected_mem);
    assert!(slice.is_empty());
    assert_eq!(decoded.into_parts(), val.into_parts());

    let mut truncated = &encoded[..encoded.len() - 1];
    assert!(GrowableDecimal::<U1048576>::decode(&mut truncated).is_err());
    let mut trailing_zero = encoded.clone();
    trailing_zero[header_len + byte_len - 1] = 0;
    let mut tz_slice = trailing_zero.as_slice();
    assert!(GrowableDecimal::<U1048576>::decode(&mut tz_slice).is_err());
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn growable_refusals_and_memory_tracking() {
  use std::{boxed::Box, vec};

  use parity_scale_codec::{Compact, DecodeLimit, Error, Input, MemTrackingInput};
  use typenum::{U100, U1048576};

  use crate::GrowableDecimal;

  struct UnknownLen<'a>(&'a [u8]);

  impl Input for UnknownLen<'_> {
    fn remaining_len(&mut self) -> Result<Option<usize>, Error> {
      Ok(None)
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), Error> {
      self.0.read(into)
    }
  }

  // Header, non-canonical compact length, remaining_len, and single-chunk trailing-zero refusals
  // charge 0 bytes; digit-range refusals charge only the words packed before `fits_decimal`.
  fn refused<D>(bytes: &[u8], expected_mem: usize)
  where
    GrowableDecimal<D>: VariableScale + DecodeWithMemTracking,
  {
    let mut slice = bytes;
    let mut reader = MemTrackingInput::new(&mut slice, usize::MAX);
    assert!(GrowableDecimal::<D>::decode(&mut reader).is_err());
    assert_eq!(reader.used_mem(), expected_mem);
  }

  // Invalid sign, negative zero, non-canonical compact length (1 in 2-byte form), trailing zero
  // byte, len > max, len == u32::MAX, mag == 10^D.
  refused::<U100>(&[2, 0, 0, 0, 0, 0], 0);
  refused::<U100>(&[1, 0, 0, 0, 0, 0], 0);
  refused::<U100>(&[0x01, 0x05, 0x00, 0x96, 0x02, 0x00, 0x00, 0x00], 0);
  refused::<U100>(&[0, 0x04, 0, 0, 0, 0, 0], 0);
  refused::<U100>(&[0, 0x08, 1, 0, 0, 0, 0, 0], 0);
  refused::<U2>(&[0, 0x08, 1, 1, 0, 0, 0, 0], 0);
  refused::<U100>(&[0, 0x03, 0xff, 0xff, 0xff, 0xff], 0);
  refused::<U1048576>(&[0, 0x03, 0xff, 0xff, 0xff, 0xff], 0);
  refused::<U2>(&[0, 0x04, 0x64, 0, 0, 0, 0], 8);

  let mut ten18 = vec![0u8, 0x20];
  ten18.extend_from_slice(&1_000_000_000_000_000_000u64.to_le_bytes());
  ten18.extend_from_slice(&0i32.to_le_bytes());
  refused::<U18>(&ten18, 8);

  // Known `remaining_len()`: a short slice claiming 100,000 bytes (even with > 256 bytes present)
  // is refused before the first allocation, charging 0 bytes and 0 depth.
  let mut short = vec![0u8];
  Compact(100_000u32).encode_to(&mut short);
  short.extend_from_slice(&[1u8; 300]);
  refused::<U1048576>(&short, 0);
  let mut short_slice = short.as_slice();
  assert!(GrowableDecimal::<U1048576>::decode_with_depth_limit(0, &mut short_slice).is_err());

  // Unknown `remaining_len()` (`Ok(None)`): valid values decode and a false length still caps its
  // first allocation at 4 KiB before EOF.
  let valid_bytes = GrowableDecimal::<U100>::parse("-1.50").unwrap().encode();
  let mut unknown_valid = UnknownLen(valid_bytes.as_slice());
  let decoded_unknown = GrowableDecimal::<U100>::decode(&mut unknown_valid).unwrap();
  assert_eq!(
    decoded_unknown.into_parts(),
    GrowableDecimal::<U100>::parse("-1.50")
      .unwrap()
      .into_parts()
  );
  let mut unknown_short = UnknownLen(short.as_slice());
  let mut unknown_reader = MemTrackingInput::new(&mut unknown_short, 4096 + 1);
  assert!(GrowableDecimal::<U1048576>::decode(&mut unknown_reader).is_err());
  assert_eq!(unknown_reader.used_mem(), 4096);

  // Zero allocates nothing: depth 0 and memory limit 0 succeed.
  let z_bytes = GrowableDecimal::<U100>::from_le_words(&[], false, 5)
    .unwrap()
    .encode();
  let mut s = z_bytes.as_slice();
  assert!(GrowableDecimal::<U100>::decode_with_depth_limit(0, &mut s).is_ok());
  let mut s = z_bytes.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 0);
  assert!(GrowableDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 0);

  // Valid 1-word growable value charges 8 bytes (`1 * size_of::<u64>()`) and 1 depth level.
  let one_word = GrowableDecimal::<U100>::parse("-123.45").unwrap().encode();
  let mut s = one_word.as_slice();
  assert!(GrowableDecimal::<U100>::decode_with_depth_limit(0, &mut s).is_err());
  let mut s = one_word.as_slice();
  assert!(GrowableDecimal::<U100>::decode_with_depth_limit(1, &mut s).is_ok());
  let mut s = one_word.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 8);
  assert!(GrowableDecimal::<U100>::decode(&mut r).is_err());
  let mut s = one_word.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 9);
  assert!(GrowableDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 8);

  // Valid 2-word growable value (`10^20`) charges 16 bytes.
  let two_words = GrowableDecimal::<U100>::parse("100000000000000000000")
    .unwrap()
    .encode();
  let mut s = two_words.as_slice();
  let mut r = MemTrackingInput::new(&mut s, 17);
  assert!(GrowableDecimal::<U100>::decode(&mut r).is_ok());
  assert_eq!(r.used_mem(), 16);

  // Valid 257-byte growable value (33 words, spanning two 256-byte read chunks) charges exactly
  // the 33 words it keeps (`33 * size_of::<u64>() == 264` bytes).
  let mut mag257: Vec<u64> = (0..33u64)
    .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    .collect();
  mag257[32] = 0x7f;
  let val257 = GrowableDecimal::<U1048576>::from_le_words(&mag257, false, 4).unwrap();
  let bytes257 = val257.encode();
  assert_eq!(bytes257.len(), 1 + 2 + 257 + 4);
  let exact_mem = 33 * size_of::<u64>();
  let mut s = bytes257.as_slice();
  assert!(GrowableDecimal::<U1048576>::decode_with_depth_limit(0, &mut s).is_err());
  let mut s = bytes257.as_slice();
  assert!(GrowableDecimal::<U1048576>::decode_with_depth_limit(1, &mut s).is_ok());
  let mut s = bytes257.as_slice();
  let mut r = MemTrackingInput::new(&mut s, exact_mem);
  assert!(GrowableDecimal::<U1048576>::decode(&mut r).is_err());
  let mut s = bytes257.as_slice();
  let mut r = MemTrackingInput::new(&mut s, exact_mem + 1);
  let decoded257 = GrowableDecimal::<U1048576>::decode(&mut r).expect("257-byte decode");
  assert_eq!(r.used_mem(), exact_mem);
  assert_eq!(decoded257.into_parts(), val257.into_parts());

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

    use typenum::U100;

    use crate::GrowableDecimal;

    agrees(&DynamicDecimal::<U76, Int<U256, Box<[u64; 4]>>>::parse("-42.50").unwrap());

    // `GrowableDecimal` uses `Compact<u32>` length in SCALE vs fixed `u32` in Borsh.
    let v150 = GrowableDecimal::<U100>::parse("-1.50").unwrap();
    assert_eq!(
      ::borsh::to_vec(&v150).unwrap(),
      [0x01, 0x01, 0x00, 0x00, 0x00, 0x96, 0x02, 0x00, 0x00, 0x00]
    );
    assert_eq!(v150.encode(), [0x01, 0x04, 0x96, 0x02, 0x00, 0x00, 0x00]);
  }
}
