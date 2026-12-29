use karat::{
  DynamicDecimal, DynamicDecimalError, Int, Uint,
  aliases::{D18, D28, D38, D76, D307},
  traits::VariableScale,
  typenum::{U2, U18, U28, U38, U96, U160, U308, U1024},
  u1024,
};
use num_bigint::BigUint;

fn biguint_words(n: &BigUint) -> Vec<u64> {
  if *n == BigUint::from(0_u32) {
    Vec::new()
  } else {
    n.to_u64_digits()
  }
}

#[test]
fn const_word_bridge_native_and_array() {
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;

  const NATIVE: D38 = match D38::from_words_le(true, &[0, 1, 0, 0], -7) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const NATIVE_LEN: usize = NATIVE.magnitude_len();
  const NATIVE_COPY: (usize, [u64; 3]) = {
    let mut buf = [0xCAFE_BABE_DEAD_BEEF_u64; 3];
    match NATIVE.copy_magnitude_to(&mut buf) {
      Ok(n) => (n, buf),
      Err(_) => panic!("fits"),
    }
  };
  assert_eq!(NATIVE_LEN, 2);
  assert_eq!(NATIVE_COPY.0, 2);
  assert_eq!(NATIVE_COPY.1, [0, 1, 0xCAFE_BABE_DEAD_BEEF]);
  assert!(NATIVE.is_negative());
  assert_eq!(NATIVE.scale(), -7);
  assert_eq!(NATIVE.into_parts().0, -(1_i128 << 64));

  const COMPACT: Compact28 = match Compact28::from_words_le(true, &[0x1234_5678_9ABC_DEF0, 5], 4) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const COMPACT_LEN: usize = COMPACT.magnitude_len();
  const COMPACT_COPY: [u64; 2] = {
    let mut buf = [0; 2];
    match COMPACT.copy_magnitude_to(&mut buf) {
      Ok(2) => buf,
      _ => panic!("fits"),
    }
  };
  assert_eq!(COMPACT_LEN, 2);
  assert_eq!(COMPACT_COPY, [0x1234_5678_9ABC_DEF0, 5]);
  assert!(COMPACT.is_negative());
  assert_eq!(COMPACT.scale(), 4);

  const WIDE: Wide32 = match Wide32::from_words_le(true, &[0, 1, 0], 11) {
    Ok(v) => v,
    Err(_) => panic!("valid"),
  };
  const WIDE_LEN: usize = WIDE.magnitude_len();
  assert_eq!(WIDE_LEN, 2);
  assert!(WIDE.is_negative());
  assert_eq!(WIDE.scale(), 11);
}

#[test]
fn words_edges_canaries_odd_u32_and_refusal_order() {
  type D2 = DynamicDecimal<U2, i8>;
  type U2Dec = DynamicDecimal<U2, u8>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
  type CompactU28 = DynamicDecimal<U28, Uint<U96, [u32; 3]>>;
  type Wide32 = DynamicDecimal<U38, Int<U160, [u32; 5]>>;
  type WideU32 = DynamicDecimal<U38, Uint<U160, [u32; 5]>>;

  // Empty and all-zero slices clear minus on zero for both signed and unsigned, keeping scale.
  for slice in [&[][..], &[0][..], &[0, 0, 0, 0][..]] {
    let zs = D2::from_words_le(true, slice, -9).unwrap();
    assert_eq!(zs.into_parts(), (0, -9));
    assert!(!zs.is_negative());
    assert_eq!(zs.magnitude_len(), 0);
    assert_eq!(zs.copy_magnitude_to(&mut []), Ok(0));

    let zu = U2Dec::from_words_le(true, slice, 13).unwrap();
    assert_eq!(zu.into_parts(), (0, 13));
    assert_eq!(zu.magnitude_len(), 0);
    let mut canary = [0xA5A5_5A5A_1111_2222_u64; 2];
    assert_eq!(zu.copy_magnitude_to(&mut canary), Ok(0));
    assert_eq!(canary, [0xA5A5_5A5A_1111_2222; 2]);

    let zw = WideU32::from_words_le(true, slice, i32::MIN).unwrap();
    assert!(zw.is_zero());
    assert_eq!(zw.scale(), i32::MIN);
    assert_eq!(zw.magnitude_len(), 0);
  }

  // [0, 1] = 2^64, with trailing zeros accepted.
  let two64 = D38::from_words_le(false, &[0, 1, 0, 0, 0], 3).unwrap();
  assert_eq!(two64.into_parts(), (1_i128 << 64, 3));
  assert_eq!(two64.magnitude_len(), 2);

  // Short canary buffer is untouched on BufferTooSmall.
  let mut short = [0xDEAD_BEEF_1234_5678_u64; 1];
  assert_eq!(
    two64.copy_magnitude_to(&mut short),
    Err(DynamicDecimalError::BufferTooSmall)
  );
  assert_eq!(short, [0xDEAD_BEEF_1234_5678]);

  let mut empty_buf: [u64; 0] = [];
  assert_eq!(
    two64.copy_magnitude_to(&mut empty_buf),
    Err(DynamicDecimalError::BufferTooSmall)
  );

  // Oversized buffer writes only the used prefix, never padding or sign-extending.
  let neg_two64 = D38::from_words_le(true, &[0, 1], 3).unwrap();
  let mut oversized = [0xFFFF_0000_AAAA_5555_u64; 4];
  assert_eq!(neg_two64.copy_magnitude_to(&mut oversized), Ok(2));
  assert_eq!(
    oversized,
    [0, 1, 0xFFFF_0000_AAAA_5555, 0xFFFF_0000_AAAA_5555]
  );

  // Unsigned rejects negative nonzero BEFORE magnitude/excess overflow.
  assert_eq!(
    U2Dec::from_words_le(true, &[999, 999, 999], 0).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    CompactU28::from_words_le(true, &[0, 1_u64 << 32], 0).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    WideU32::from_words_le(true, &[0, 0, 1_u64 << 32, 7], 0).err(),
    Some(DynamicDecimalError::Negative)
  );
  assert_eq!(
    DynamicDecimal::<U308, u1024>::from_words_le(true, &[1; 20], 0).err(),
    Some(DynamicDecimalError::Negative)
  );

  // Odd u32 lengths reject nonzero unused upper 32 bits and export clean zero high half.
  assert_eq!(
    Compact28::from_words_le(false, &[0, 1_u64 << 32], 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    CompactU28::from_words_le(false, &[0, 1_u64 << 32], 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Wide32::from_words_le(false, &[0, 0, 1_u64 << 32], 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    WideU32::from_words_le(false, &[0, 0, 1_u64 << 32], 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Negative near-M on odd 96-bit and odd 160-bit u32 rows: magnitude export must never leak
  // two's-complement sign bits into the missing upper 32-bit half!
  let m28 = BigUint::from(10_u32).pow(28) - 1_u32;
  let m28_words = biguint_words(&m28);
  assert_eq!(m28_words.len(), 2);
  assert_eq!(m28_words[1] >> 32, 0);
  let neg_m28 = Compact28::from_words_le(true, &m28_words, 2).unwrap();
  assert!(neg_m28.is_negative());
  let mut out28 = [0xDEAD_u64; 3];
  assert_eq!(neg_m28.copy_magnitude_to(&mut out28), Ok(2));
  assert_eq!(&out28[..2], &m28_words[..]);
  assert_eq!(out28[2], 0xDEAD);

  let m28_plus1 = biguint_words(&(&m28 + 1_u32));
  assert_eq!(
    Compact28::from_words_le(false, &m28_plus1, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Compact28::from_words_le(true, &m28_plus1, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // 160-bit odd [u32; 5] holding 38 digits uses 2 words; test near-M and short canary too.
  let m38 = BigUint::from(10_u32).pow(38) - 1_u32;
  let m38_words = biguint_words(&m38);
  let neg_m38 = Wide32::from_words_le(true, &m38_words, -4).unwrap();
  let mut w32_short = [0xBEEF_u64; 1];
  assert_eq!(
    neg_m38.copy_magnitude_to(&mut w32_short),
    Err(DynamicDecimalError::BufferTooSmall)
  );
  assert_eq!(w32_short, [0xBEEF]);
  let mut w32_out = [0xBEEF_u64; 3];
  assert_eq!(neg_m38.copy_magnitude_to(&mut w32_out), Ok(2));
  assert_eq!(&w32_out[..2], &m38_words[..]);
  assert_eq!(w32_out[2], 0xBEEF);

  let m38_plus1 = biguint_words(&(&m38 + 1_u32));
  assert_eq!(
    Wide32::from_words_le(false, &m38_plus1, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Odd 160-bit [u32; 5] at 47 digits (uses 5 u32 limbs -> 3 u64 words with top 32 bits zero!).
  type Wide47 = DynamicDecimal<karat::typenum::U47, Int<U160, [u32; 5]>>;
  let m47 = BigUint::from(10_u32).pow(47) - 1_u32;
  let m47_words = biguint_words(&m47);
  assert_eq!(m47_words.len(), 3);
  assert_eq!(m47_words[2] >> 32, 0);
  let neg_m47 = Wide47::from_words_le(true, &m47_words, 5).unwrap();
  assert!(neg_m47.is_negative());
  assert_eq!(neg_m47.magnitude_len(), 3);
  let mut out47 = [0x7777_u64; 4];
  assert_eq!(neg_m47.copy_magnitude_to(&mut out47), Ok(3));
  assert_eq!(&out47[..3], &m47_words[..]);
  assert_eq!(out47[3], 0x7777);
  // Setting bit 160 on word 2 must fail OutOfRange.
  let mut bad47 = m47_words.clone();
  bad47[2] |= 1_u64 << 32;
  assert_eq!(
    Wide47::from_words_le(false, &bad47, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
}

#[test]
fn wide_307_308_words_and_to_precision() {
  type Max64 = DynamicDecimal<U308, u1024>;
  type Max32 = DynamicDecimal<U308, Uint<U1024, [u32; 32]>>;
  type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;

  let m307 = BigUint::from(10_u32).pow(307) - 1_u32;
  let m307_words = biguint_words(&m307);
  let d307 = D307::from_words_le(true, &m307_words, -12).unwrap();
  assert_eq!(d307.magnitude_len(), m307_words.len());
  let mut out = vec![0x9999_u64; 17];
  assert_eq!(d307.copy_magnitude_to(&mut out), Ok(m307_words.len()));
  assert_eq!(&out[..m307_words.len()], &m307_words[..]);
  assert_eq!(out[16], 0x9999);
  assert_eq!(d307.to_string(), format!("-{}e12", "9".repeat(307)));

  let m308 = BigUint::from(10_u32).pow(308) - 1_u32;
  let m308_words = biguint_words(&m308);
  assert_eq!(m308_words.len(), 16);
  let u64_max = Max64::from_words_le(false, &m308_words, 308).unwrap();
  let u32_max: Max32 = u64_max.to_precision().unwrap();
  assert_eq!(u32_max.scale(), 308);
  assert_eq!(u32_max.to_string(), u64_max.to_string());
  assert_eq!(
    u64_max.to_precision::<D307>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Exceeding 16 words fails OutOfRange.
  let mut seventeen = m308_words.clone();
  seventeen.push(1);
  assert_eq!(
    Max64::from_words_le(false, &seventeen, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  assert_eq!(
    Max32::from_words_le(false, &seventeen, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // to_precision preserves both coefficient and scale (no implicit trailing-zero rescue!).
  let one_twenty = D18::parse("1.20").unwrap();
  assert_eq!(one_twenty.into_parts(), (120, 2));
  let as_d28: D28 = one_twenty.to_precision().unwrap();
  assert_eq!(as_d28.into_parts(), (120, 2));
  let as_compact: Compact28 = as_d28.to_precision().unwrap();
  assert_eq!(as_compact.to_string(), "1.20");
  assert_eq!(as_compact.scale(), 2);
  let as_d76: D76 = as_compact.to_precision().unwrap();
  assert_eq!(as_d76.to_string(), "1.20");
  assert_eq!(as_d76.scale(), 2);

  // D=2 cannot hold 120 @ 2 even though 12 @ 1 has the same value.
  type D2 = DynamicDecimal<U2, i8>;
  assert_eq!(
    one_twenty.to_precision::<D2>().err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Negative nonzero to unsigned gives Negative even when also out of range.
  let neg_big = D38::parse("-12345678901234567890.5").unwrap();
  assert_eq!(
    neg_big.to_precision::<DynamicDecimal<U2, u8>>().err(),
    Some(DynamicDecimalError::Negative)
  );

  // Zero preserves extreme scales across precisions and signed -> unsigned.
  let z = D18::from_parts(0, i32::MIN).unwrap();
  let zu: DynamicDecimal<U2, u8> = z.to_precision().unwrap();
  assert_eq!(zu.into_parts(), (0, i32::MIN));

  // Generic VariableScale round-trip through words & to_precision.
  fn round_trip_generic<A: VariableScale, B: VariableScale>(text: &str) -> B {
    let a = A::parse(text).unwrap();
    let len = a.magnitude_len();
    let mut buf = vec![0xABCD_u64; len + 1];
    assert_eq!(a.copy_magnitude_to(&mut buf).unwrap(), len);
    assert_eq!(buf[len], 0xABCD);
    let b1 = B::from_words_le(a.is_negative(), &buf[..len], a.scale()).unwrap();
    let b2: B = a.to_precision().unwrap();
    assert_eq!(b1, b2);
    assert_eq!(b1.scale(), b2.scale());
    b2
  }

  let g: D76 = round_trip_generic::<D18, D76>("-987654321.1234500");
  assert_eq!(g.to_string(), "-987654321.1234500");
  let g2: DynamicDecimal<U18, u64> = round_trip_generic::<D38, _>("123456.7890");
  assert_eq!(g2.to_string(), "123456.7890");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_words_and_to_precision() {
  use std::rc::Rc;

  use karat::typenum::{U76, U256};

  type BoxedSmall = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
  type RcWide = DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>;
  type BoxedUnsigned = DynamicDecimal<U76, Uint<U256, Box<[u64; 4]>>>;

  let b = BoxedSmall::from_words_le(true, &[0, 1, 0], 6).unwrap();
  assert_eq!(b.magnitude_len(), 2);
  let mut buf = [0x1111_u64; 3];
  assert_eq!(b.copy_magnitude_to(&mut buf), Ok(2));
  assert_eq!(buf, [0, 1, 0x1111]);
  assert_eq!(
    b.copy_magnitude_to(&mut buf[..1]),
    Err(DynamicDecimalError::BufferTooSmall)
  );
  assert_eq!(buf[0], 0);

  let r: RcWide = b.to_precision().unwrap();
  assert!(r.is_negative());
  assert_eq!(r.scale(), 6);
  let back: D38 = r.to_precision().unwrap();
  assert_eq!(back.into_parts(), (-(1_i128 << 64), 6));

  assert_eq!(
    r.to_precision::<BoxedUnsigned>().err(),
    Some(DynamicDecimalError::Negative)
  );
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[test]
fn arc_words_and_to_precision() {
  use std::sync::Arc;

  use karat::typenum::{U76, U256};

  type ArcWide = DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>;
  let a = ArcWide::from_words_le(true, &[42, 7, 0], -3).unwrap();
  let back: D76 = a.to_precision().unwrap();
  assert_eq!(back.scale(), -3);
  assert_eq!(back.magnitude_len(), 2);
  let mut w = [0; 2];
  assert_eq!(back.copy_magnitude_to(&mut w), Ok(2));
  assert_eq!(w, [42, 7]);
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_arc_words_and_to_precision() {
  use karat::typenum::{U76, U256};

  type TriWide = DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>;
  let t = TriWide::from_words_le(false, &[99, 1], 5).unwrap();
  let back: D38 = t.to_precision().unwrap();
  assert_eq!(back.into_parts(), ((1_i128 << 64) + 99, 5));
}
