//! Integration tests for `borsh` serialization of [`DynamicDecimal`] and `GrowableDecimal`.

use ::borsh::{BorshDeserialize, BorshSerialize, io::ErrorKind};
use karat::{
  DynamicDecimal, Int, Uint,
  traits::VariableScale,
  typenum::{U2, U9, U18, U19, U28, U38, U64, U76, U96, U256},
};

const SCALES: [i32; 5] = [0, 2, -3, i32::MIN, i32::MAX];

fn round_trip_parts<T>(value: &T, expected_len: Option<usize>) -> Vec<u8>
where
  T: VariableScale + BorshSerialize + BorshDeserialize,
  T::Repr: PartialEq + core::fmt::Debug,
{
  let encoded = ::borsh::to_vec(value).expect("borsh serialize");
  if let Some(len) = expected_len {
    assert_eq!(encoded.len(), len);
  }
  assert_eq!(
    ::borsh::object_length(value).expect("object_length"),
    encoded.len()
  );
  let decoded = ::borsh::from_slice::<T>(&encoded).expect("borsh deserialize");
  assert_eq!(decoded.into_parts(), value.clone().into_parts());

  // Truncated and trailing inputs must fail.
  if !encoded.is_empty() {
    assert!(::borsh::from_slice::<T>(&encoded[..encoded.len() - 1]).is_err());
  }
  let mut trailing = encoded.clone();
  trailing.push(0);
  assert_invalid_data::<T>(&trailing);

  encoded
}

fn assert_invalid_data<T: BorshDeserialize + core::fmt::Debug>(bytes: &[u8]) {
  let err = ::borsh::from_slice::<T>(bytes).expect_err("expected InvalidData");
  assert_eq!(err.kind(), ErrorKind::InvalidData);
}

fn exercise_fixed<T>(expected_len: usize)
where
  T: VariableScale + BorshSerialize + BorshDeserialize,
  T::Repr: PartialEq + core::fmt::Debug,
{
  let max_text = "9".repeat(T::DIGITS as usize);
  let min_text = format!("-{max_text}");
  for scale in SCALES {
    // Zero at every scale.
    let zero = T::default().rescale_exact(scale).unwrap();
    round_trip_parts(&zero, Some(expected_len));

    // Small positive with scale.
    let pos = T::parse("123.450").unwrap().rescale_exact(3).unwrap();
    let _ = round_trip_parts(&pos, Some(expected_len));

    // Largest coefficient at every scale.
    let max_val = T::parse(&max_text).unwrap().rescale_exact(0).unwrap();
    let max_at_scale = T::from_parts(max_val.into_parts().0, scale).unwrap();
    round_trip_parts(&max_at_scale, Some(expected_len));

    // Smallest negative coefficient at every scale for signed rows.
    if T::SIGNED {
      let min_val = T::parse(&min_text).unwrap();
      let min_at_scale = T::from_parts(min_val.into_parts().0, scale).unwrap();
      round_trip_parts(&min_at_scale, Some(expected_len));
    }
  }

  // Trailing zeros preserve exact (coefficient, scale), not just numeric equality.
  let a = T::parse("1.5").unwrap();
  let b = T::parse("1.500").unwrap();
  let ea = round_trip_parts(&a, Some(expected_len));
  let eb = round_trip_parts(&b, Some(expected_len));
  assert_ne!(ea, eb);
}

#[test]
fn dynamic_fixed_round_trips() {
  exercise_fixed::<DynamicDecimal<U9, i32>>(8);
  exercise_fixed::<DynamicDecimal<U18, i64>>(12);
  exercise_fixed::<DynamicDecimal<U38, i128>>(20);
  exercise_fixed::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(16);
  exercise_fixed::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(36);
  exercise_fixed::<DynamicDecimal<U19, u64>>(12);
  exercise_fixed::<DynamicDecimal<U28, Uint<U96, [u32; 3]>>>(16);
}

#[test]
fn dynamic_fixed_golden_bytes() {
  // `-123.45` as `DynamicDecimal<U9, i32>`: coeff `-12345` LE (`0xffff_cfc7`) + scale `2` LE.
  let v = DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap();
  let expected = [0xc7, 0xcf, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00];
  assert_eq!(round_trip_parts(&v, Some(8)), expected);

  // `0` at scale `-3`.
  let z = DynamicDecimal::<U9, i32>::from_parts(0, -3).unwrap();
  let expected_z = [0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff];
  assert_eq!(round_trip_parts(&z, Some(8)), expected_z);

  // `-123.45` as `DynamicDecimal<U28, Int<U96, [u32; 3]>>`: 12-byte LE two's complement + scale 2.
  let w = DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-123.45").unwrap();
  let expected_w = [
    0xc7, 0xcf, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00,
  ];
  assert_eq!(round_trip_parts(&w, Some(16)), expected_w);

  // `12345e3` as unsigned `DynamicDecimal<U19, u64>`: 8-byte LE + scale `-3`.
  let u = DynamicDecimal::<U19, u64>::from_parts(12_345, -3).unwrap();
  let expected_u = [
    0x39, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff,
  ];
  assert_eq!(round_trip_parts(&u, Some(12)), expected_u);

  // `-1.50` from `DynamicDecimal<U9, i64>` has the 12 bytes of `DynamicDecimal<U18, i64>`:
  // width follows the storage, not the digit bound.
  let expected_150_i64 = [
    0x6a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00,
  ];
  let d9_i64 = DynamicDecimal::<U9, i64>::parse("-1.50").unwrap();
  let d18_i64 = DynamicDecimal::<U18, i64>::parse("-1.50").unwrap();
  assert_eq!(round_trip_parts(&d9_i64, Some(12)), expected_150_i64);
  assert_eq!(round_trip_parts(&d18_i64, Some(12)), expected_150_i64);

  // Equal bytes across `i64`, `Int<U64, [u32; 2]>`, `Int<U64, [u64; 1]>`, and their `Box`.
  let d18_u32 = DynamicDecimal::<U18, Int<U64, [u32; 2]>>::parse("-1.50").unwrap();
  let d18_u64 = DynamicDecimal::<U18, Int<U64, [u64; 1]>>::parse("-1.50").unwrap();
  assert_eq!(round_trip_parts(&d18_u32, Some(12)), expected_150_i64);
  assert_eq!(round_trip_parts(&d18_u64, Some(12)), expected_150_i64);
  let multi_i64 = round_trip_parts(
    &DynamicDecimal::<U18, i64>::parse("-123456789012.345").unwrap(),
    Some(12),
  );
  assert_eq!(
    round_trip_parts(
      &DynamicDecimal::<U18, Int<U64, [u32; 2]>>::parse("-123456789012.345").unwrap(),
      Some(12)
    ),
    multi_i64
  );
  assert_eq!(
    round_trip_parts(
      &DynamicDecimal::<U18, Int<U64, [u64; 1]>>::parse("-123456789012.345").unwrap(),
      Some(12)
    ),
    multi_i64
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let d18_box_u32 = DynamicDecimal::<U18, Int<U64, Box<[u32; 2]>>>::parse("-1.50").unwrap();
    let d18_box_u64 = DynamicDecimal::<U18, Int<U64, Box<[u64; 1]>>>::parse("-1.50").unwrap();
    assert_eq!(round_trip_parts(&d18_box_u32, Some(12)), expected_150_i64);
    assert_eq!(round_trip_parts(&d18_box_u64, Some(12)), expected_150_i64);
    assert_eq!(
      round_trip_parts(
        &DynamicDecimal::<U18, Int<U64, Box<[u32; 2]>>>::parse("-123456789012.345").unwrap(),
        Some(12)
      ),
      multi_i64
    );
    assert_eq!(
      round_trip_parts(
        &DynamicDecimal::<U18, Int<U64, Box<[u64; 1]>>>::parse("-123456789012.345").unwrap(),
        Some(12)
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
  let expected_distinct = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x02, 0x00, 0x00, 0x00,
  ];
  assert_eq!(round_trip_parts(&distinct, Some(16)), expected_distinct);
}

#[test]
fn dynamic_fixed_refusals() {
  // Coefficient == 10^9 on `DynamicDecimal<U9, i32>`.
  let mut bytes = [0u8; 8];
  bytes[..4].copy_from_slice(&1_000_000_000i32.to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U9, i32>>(&bytes);

  // Coefficient == -10^9 on `DynamicDecimal<U9, i32>`.
  bytes[..4].copy_from_slice(&(-1_000_000_000i32).to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U9, i32>>(&bytes);

  // `i32::MIN` is out of range for `U9`.
  bytes[..4].copy_from_slice(&i32::MIN.to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U9, i32>>(&bytes);

  // Unsigned `10^19` is out of range for `DynamicDecimal<U19, u64>`.
  let mut ubytes = [0u8; 12];
  ubytes[..8].copy_from_slice(&10_000_000_000_000_000_000u64.to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U19, u64>>(&ubytes);

  // Out-of-range wide `[u64; 4]` coefficient.
  let mut wide = [0x7fu8; 36];
  wide[32..].copy_from_slice(&0i32.to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(&wide);

  // Out-of-range small `i8` (`100` on `U2`).
  assert_invalid_data::<DynamicDecimal<U2, i8>>(&[100, 0, 0, 0, 0]);
  assert_invalid_data::<DynamicDecimal<U2, i8>>(&[(-100i8) as u8, 0, 0, 0, 0]);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_heap_and_growable_round_trips() {
  use std::rc::Rc;

  use karat::{
    GrowableDecimal,
    typenum::{U100, U4096},
  };

  exercise_fixed::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(36);
  exercise_fixed::<DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>>(36);
  #[cfg(target_has_atomic = "ptr")]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>>(36);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  exercise_fixed::<DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>>(36);

  // Out-of-range heap coefficient is refused as `InvalidData`.
  let mut bad = [0x7fu8; 36];
  bad[32..].copy_from_slice(&0i32.to_le_bytes());
  assert_invalid_data::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(&bad);

  // `GrowableDecimal<U100>`: scales, zero with scale, max/min, trailing zeros.
  for scale in SCALES {
    let z = GrowableDecimal::<U100>::from_le_words(&[], false, scale).unwrap();
    round_trip_parts(&z, Some(9));

    let max_text = "9".repeat(100);
    let max_base = GrowableDecimal::<U100>::parse(&max_text).unwrap();
    let max_at_scale = GrowableDecimal::<U100>::from_parts(max_base.into_parts().0, scale).unwrap();
    round_trip_parts(&max_at_scale, None);

    let min_text = format!("-{max_text}");
    let min_base = GrowableDecimal::<U100>::parse(&min_text).unwrap();
    let min_at_scale = GrowableDecimal::<U100>::from_parts(min_base.into_parts().0, scale).unwrap();
    round_trip_parts(&min_at_scale, None);
  }
  let g1 = GrowableDecimal::<U100>::parse("1.5").unwrap();
  let g2 = GrowableDecimal::<U100>::parse("1.500").unwrap();
  assert_ne!(round_trip_parts(&g1, None), round_trip_parts(&g2, None));

  // Multi-word `GrowableDecimal<U4096>`.
  let big = GrowableDecimal::<U4096>::parse(&format!("-123456789{}", "0".repeat(400))).unwrap();
  round_trip_parts(&big, None);

  // Sequential stream decoding of fixed + growable values.
  let a = DynamicDecimal::<U9, i32>::from_parts(-42, 3).unwrap();
  let b = GrowableDecimal::<U100>::parse("-123.450").unwrap();
  let c = GrowableDecimal::<U100>::from_le_words(&[], false, -7).unwrap();
  let mut stream = Vec::new();
  a.serialize(&mut stream).unwrap();
  b.serialize(&mut stream).unwrap();
  c.serialize(&mut stream).unwrap();
  let mut cursor: &[u8] = &stream;
  assert_eq!(
    DynamicDecimal::<U9, i32>::deserialize_reader(&mut cursor)
      .unwrap()
      .into_parts(),
    a.into_parts()
  );
  assert_eq!(
    GrowableDecimal::<U100>::deserialize_reader(&mut cursor)
      .unwrap()
      .into_parts(),
    b.into_parts()
  );
  assert_eq!(
    GrowableDecimal::<U100>::deserialize_reader(&mut cursor)
      .unwrap()
      .into_parts(),
    c.into_parts()
  );
  assert!(cursor.is_empty());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_growable_golden_bytes() {
  use karat::{
    GrowableDecimal,
    typenum::{U100, U4096, U1048576},
  };

  // `-1.50` -> sign=1, len=1 LE, mag=0x96, scale=2 LE.
  let v150 = GrowableDecimal::<U100>::parse("-1.50").unwrap();
  let expected_150 = [0x01, 0x01, 0x00, 0x00, 0x00, 0x96, 0x02, 0x00, 0x00, 0x00];
  assert_eq!(round_trip_parts(&v150, Some(10)), expected_150);

  // `-123.45` -> sign=1, len=2 LE, mag=0x3039 LE (`[0x39, 0x30]`), scale=2 LE.
  let v = GrowableDecimal::<U100>::parse("-123.45").unwrap();
  let expected = [
    0x01, 0x02, 0x00, 0x00, 0x00, 0x39, 0x30, 0x02, 0x00, 0x00, 0x00,
  ];
  assert_eq!(round_trip_parts(&v, Some(11)), expected);

  // `0` at scale `-3` -> sign=0, len=0 LE, no mag bytes, scale=-3 LE.
  let z = GrowableDecimal::<U100>::from_le_words(&[], false, -3).unwrap();
  let expected_z = [0x00, 0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff];
  assert_eq!(round_trip_parts(&z, Some(9)), expected_z);

  // Bytes written by `GrowableDecimal<U18>` read back identically as `GrowableDecimal<U4096>`.
  let g18 = GrowableDecimal::<U18>::parse("-1234567890123456.78").unwrap();
  let g18_bytes = ::borsh::to_vec(&g18).unwrap();
  let g4096 = ::borsh::from_slice::<GrowableDecimal<U4096>>(&g18_bytes).unwrap();
  assert_eq!(g4096.into_parts(), g18.into_parts());

  // Bytes match Borsh's own `(bool, Vec<u8>, i32)` encoding across compact/length boundaries.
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
    let expected = ::borsh::to_vec(&(negative, mag_bytes, scale)).unwrap();
    assert_eq!(round_trip_parts(&val, Some(expected.len())), expected);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_growable_refusals() {
  use ::borsh::io::{self, Read};
  use karat::{
    GrowableDecimal,
    typenum::{U100, U1048576},
  };

  /// Reader tracking how many bytes were pulled before refusal.
  struct CountingReader<'a> {
    data: &'a [u8],
    read_bytes: usize,
  }

  impl Read for CountingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
      let n = self.data.len().min(buf.len());
      buf[..n].copy_from_slice(&self.data[..n]);
      self.data = &self.data[n..];
      self.read_bytes += n;
      Ok(n)
    }
  }

  // 1. Invalid sign (> 1).
  assert_invalid_data::<GrowableDecimal<U100>>(&[2, 0, 0, 0, 0, 0, 0, 0, 0]);
  assert_invalid_data::<GrowableDecimal<U100>>(&[0xff, 1, 0, 0, 0, 1, 0, 0, 0, 0]);

  // 2. Sign 1 on zero (`len == 0`).
  assert_invalid_data::<GrowableDecimal<U100>>(&[1, 0, 0, 0, 0, 0, 0, 0, 0]);

  // 3. Trailing zero byte in magnitude (single zero byte and multi-byte ending in 0).
  assert_invalid_data::<GrowableDecimal<U100>>(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
  assert_invalid_data::<GrowableDecimal<U100>>(&[0, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0]);

  // 4. Length above `max_mag_bytes(D)` (`U2` allows at most 1 byte; `len == 2` rejected before
  //    reading payload).
  let mut r = CountingReader {
    data: &[0, 2, 0, 0, 0, 1, 1, 0, 0, 0, 0],
    read_bytes: 0,
  };
  let err = GrowableDecimal::<U2>::deserialize_reader(&mut r).unwrap_err();
  assert_eq!(err.kind(), ErrorKind::InvalidData);
  assert_eq!(r.read_bytes, 5);

  // 5. `len == u32::MAX` allocates nothing and stops after the 5-byte header.
  let mut r_max = CountingReader {
    data: &[0, 0xff, 0xff, 0xff, 0xff],
    read_bytes: 0,
  };
  let err_max = GrowableDecimal::<U100>::deserialize_reader(&mut r_max).unwrap_err();
  assert_eq!(err_max.kind(), ErrorKind::InvalidData);
  assert_eq!(r_max.read_bytes, 5);

  // Even on maximum budget `U1048576` (`max_mag_bytes == 435_412`), `u32::MAX` is refused upfront.
  let mut r_huge = CountingReader {
    data: &[0, 0xff, 0xff, 0xff, 0xff],
    read_bytes: 0,
  };
  let err_huge = GrowableDecimal::<U1048576>::deserialize_reader(&mut r_huge).unwrap_err();
  assert_eq!(err_huge.kind(), ErrorKind::InvalidData);
  assert_eq!(r_huge.read_bytes, 5);

  // 6. Magnitude == 10^D (fits within `max_mag_bytes`, exceeds 10^D - 1).
  // `U2`: 100 = 0x64 (1 byte == max_mag_bytes(2)).
  assert_invalid_data::<GrowableDecimal<U2>>(&[0, 1, 0, 0, 0, 0x64, 0, 0, 0, 0]);
  // `U18`: 10^18 fits in 8 bytes == max_mag_bytes(18).
  let mut ten18 = vec![0u8, 8, 0, 0, 0];
  ten18.extend_from_slice(&1_000_000_000_000_000_000u64.to_le_bytes());
  ten18.extend_from_slice(&0i32.to_le_bytes());
  assert_invalid_data::<GrowableDecimal<U18>>(&ten18);

  // 7. Short input promising `len = 100_000` on `GrowableDecimal<U1048576>` stops at EOF in chunk 1.
  let mut short = vec![0u8];
  short.extend_from_slice(&100_000u32.to_le_bytes());
  short.extend_from_slice(&[1u8; 10]);
  assert!(::borsh::from_slice::<GrowableDecimal<U1048576>>(&short).is_err());
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn dynamic_growable_multi_chunk_round_trip() {
  use karat::{GrowableDecimal, typenum::U1048576};

  // 625 words = 5,000 bytes > 4,096-byte initial cap (~12,041 decimal digits).
  let words: Vec<u64> = (0..625u64)
    .map(|i| i.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    .collect();
  let v = GrowableDecimal::<U1048576>::from_le_words(&words, true, -17).unwrap();
  let encoded = round_trip_parts(&v, None);
  // Header (5) + payload (> 4096) + scale (4).
  assert!(encoded.len() > 5 + 4096 + 4);

  // Chunk (256 B) and initial-cap (4,096 B) boundary lengths.
  for (idx, &byte_len) in [255usize, 256, 257, 4_095, 4_096, 4_097].iter().enumerate() {
    let word_count = byte_len.div_ceil(8);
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
    let encoded = round_trip_parts(&val, Some(byte_len + 9));
    assert_eq!(&encoded[1..5], &(byte_len as u32).to_le_bytes());

    let mut trailing_zero = encoded.clone();
    trailing_zero[5 + byte_len - 1] = 0;
    assert_invalid_data::<GrowableDecimal<U1048576>>(&trailing_zero);
  }
}
