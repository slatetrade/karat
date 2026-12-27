use std::string::String;

use num_bigint::BigUint;
use typenum::{Sum, U0, U1, U9, U12, U256, U512, U131072};

use super::{E, MAX_BITS};
use crate::{
  B256, B512, BytesRepr, FitsBytes, FixedBytes, bigint,
  wasm::base58::{decode, encode, limit},
};

const TOKEN: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
const SIGNATURE: &str =
  "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";

fn check<B: FitsBytes<R>, R: BytesRepr>(value: &FixedBytes<B, R>, text: &str) {
  let bytes = text.as_bytes();
  let got = decode::<B, R>(bytes.len() as f64, |i| Ok(u16::from(bytes[i as usize]))).unwrap();
  assert_eq!(&got, value);
  encode(value, |s| {
    assert_eq!(s, text);
    Ok(())
  })
  .unwrap();
}

fn reference(bytes: &[u8]) -> String {
  const ALPHABET: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  let zeros = bytes.iter().take_while(|&&x| x == 0).count();
  let mut text = "1".repeat(zeros);
  if zeros < bytes.len() {
    for digit in BigUint::from_bytes_be(bytes).to_radix_be(58) {
      text.push(char::from(ALPHABET[usize::from(digit)]));
    }
  }
  text
}

#[test]
fn solana_vectors() {
  check(&B256::ZERO, "11111111111111111111111111111111");
  let token =
    B256::from_hex_str("0x06ddf6e1d765a193d9cbe146ceeb79ac1cb485ed5f5b37913a8cf5857eff00a9");
  check(&token, TOKEN);
  check(
    &B512::from_hex_str(concat!(
      "0xe069ef2fbe487298f22ffecbed57a45de555160d7152f1f9c3269cde05e428fc",
      "aa5e622f727c45cbd5446af507ae6394cab8e3a4e0787289698822583b479c0f"
    )),
    SIGNATURE,
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use crate::FixedByteSeq;
    type Boxed = FixedBytes<U256, std::boxed::Box<[u8; 32]>>;
    let mut bytes = [0; 32];
    token.copy_be_bytes_to(&mut bytes);
    check(
      &<Boxed as FixedByteSeq>::try_from_slice(&bytes).unwrap(),
      TOKEN,
    );
  }
}

#[test]
fn longest_text() {
  assert_eq!(limit(0), Ok(0));
  assert_eq!(limit(1), Ok(1));
  assert_eq!(limit(9), Ok(3));
  assert_eq!(limit(256), Ok(44));
  assert_eq!(limit(512), Ok(88));
  assert_eq!(limit(91_859), Ok(15_682));
  assert_eq!(limit(120_815), Ok(20_624));
  assert_eq!(limit(MAX_BITS), Ok(22375));
  assert_eq!(limit(MAX_BITS + 1), Err(E::Width));
  assert_eq!(limit(u32::MAX), Err(E::Width));
  if bigint::tier().is_miri() {
    return;
  }
  let radix = BigUint::from(58u8);
  let one = BigUint::from(1u8);
  assert!(radix.pow(15_681) < &one << 91_859usize);
  assert!(radix.pow(20_624) > &one << 120_815usize);

  // The target doubles at each step, so at most one multiplication by 58 is needed.
  // With a leading zero the suffix has the previous whole byte width.
  let mut power = one;
  let mut digits = 0u32;
  let mut previous = 0u32;
  let end = if bigint::tier().is_full() {
    MAX_BITS
  } else {
    4096
  };
  for bits in 1..=end {
    if power.bits() <= u64::from(bits) {
      power *= 58u8;
      digits += 1;
    }
    let expected = digits.max(1 + previous);
    assert_eq!(limit(bits), Ok(expected), "{bits} bits");
    if bits % 8 == 0 {
      previous = expected;
    }
  }
}

macro_rules! small {
  ($bits:literal) => {{
    let bits: u32 = $bits;
    let n = bits.div_ceil(8) as usize;
    let step = if bigint::tier().is_full() || bits <= 8 {
      1
    } else {
      127
    };
    for value in (0..1u32 << bits).step_by(step) {
      let be = value.to_be_bytes();
      let bytes = &be[4 - n..];
      let expected = reference(bytes);
      let field = FixedBytes::<typenum::U<$bits>, u16>::try_from_slice(bytes).unwrap();
      check(&field, &expected);
    }
  }};
}

#[test]
fn small_patterns() {
  check(&FixedBytes::<U0>::ZERO, "");
  // With nine bits the magnitude needs at most two digits, but 00 ff needs three.
  check(&FixedBytes::<U9>::from_hex_str("0x00ff"), "15Q");
  small!(1);
  small!(2);
  small!(3);
  small!(4);
  small!(5);
  small!(6);
  small!(7);
  small!(8);
  small!(9);
  small!(10);
  small!(11);
  small!(12);
  small!(13);
  small!(14);
  small!(15);
  small!(16);
}

#[test]
fn radix_edges_and_runs() {
  if bigint::tier().is_miri() {
    return;
  }
  for (radix, end) in [(2u8, 255), (58, 43)] {
    let mut power = BigUint::from(1u8);
    for _ in 0..end {
      power *= radix;
      for n in [&power - 1u8, power.clone(), &power + 1u8] {
        let digits = n.to_bytes_be();
        let mut bytes = [0; 32];
        bytes[32 - digits.len()..].copy_from_slice(&digits);
        check(&B256::from_be_bytes(bytes), &reference(&bytes));
      }
    }
  }

  let mut seed = 0xfde2_d149_d88b_2617u64;
  for run in 0..=32 {
    let mut bytes: [u8; 32] = core::array::from_fn(|_| {
      seed ^= seed << 13;
      seed ^= seed >> 7;
      seed ^= seed << 17;
      seed as u8
    });
    for fill in [0, 255] {
      bytes[..run].fill(fill);
      check(&B256::from_be_bytes(bytes), &reference(&bytes));
    }
  }
}

#[test]
fn lengths_before_units() {
  for (size, max) in [(32usize, 44usize), (64, 88)] {
    let mut seen = [false; 89];
    for zeros in 0..=size {
      let mut bytes = [0xff; 64];
      bytes[..zeros].fill(0);
      let bytes = &bytes[..size];
      let expected = reference(bytes);
      seen[expected.len()] = true;
      if size == 32 {
        check(&B256::try_from_slice(bytes).unwrap(), &expected);
      } else {
        check(&B512::try_from_slice(bytes).unwrap(), &expected);
      }
    }
    assert!(seen[size..=max].iter().all(|&present| present));
    for len in 0..=max + 2 {
      let mut visits = 0;
      let unit = |_| {
        visits += 1;
        Ok(u16::from(b'1'))
      };
      let result = if size == 32 {
        decode::<U256, [u64; 4]>(len as f64, unit).map(|_| ())
      } else {
        decode::<U512, [u64; 8]>(len as f64, unit).map(|_| ())
      };
      let expected = if len > max {
        Err(E::TooLong)
      } else if len == size {
        Ok(())
      } else {
        Err(E::Length)
      };
      assert_eq!(result, expected, "{len} characters for {size} bytes");
      assert_eq!(visits, if (size..=max).contains(&len) { len } else { 0 });
    }
  }
  for len in [45.0, 1_073_741_824.0, 4_294_967_328.0] {
    assert_eq!(
      decode::<U256, [u64; 4]>(len, |_| panic!("read a unit")),
      Err(E::TooLong)
    );
  }
  assert_eq!(
    decode::<U0, [u8; 0]>(1.0, |_| panic!("read a unit")),
    Err(E::TooLong)
  );
}

#[test]
fn invalid_text_and_value() {
  for (last, error) in [
    (0x30, E::InvalidBase58),
    (0x4f, E::InvalidBase58),
    (0x49, E::InvalidBase58),
    (0x6c, E::InvalidBase58),
    (0, E::InvalidBase58),
    (0xe9, E::NonAscii),
    (0xd800, E::InvalidUtf16),
    (0xdc00, E::InvalidUtf16),
  ] {
    let result = decode::<U256, [u64; 4]>(44.0, |i| Ok(if i == 43 { last } else { 0x31 }));
    assert_eq!(result, Err(error));
  }
  assert_eq!(
    decode::<U256, [u64; 4]>(44.0, |_| Ok(u16::from(b'z'))),
    Err(E::Length)
  );
  assert_eq!(
    decode::<U12, u16>(3.0, |i| Ok(u16::from(b"2Dd"[i as usize]))),
    Err(E::HighBits)
  );
  assert_eq!(
    decode::<U1, u8>(1.0, |_| Ok(u16::from(b'3'))),
    Err(E::HighBits)
  );
}

#[test]
fn width_limits() {
  type Beyond = Sum<U131072, U1>;
  let result = decode::<Beyond, [u128; 2048]>(0.0, |_| panic!("read a unit"));
  assert!(matches!(result, Err(E::Width)));
  let too_wide = FixedBytes::<Beyond, [u128; 2048]>::ZERO;
  assert_eq!(encode(&too_wide, |_| Ok(())), Err(E::Width));
  if !bigint::tier().is_miri() {
    let wide = FixedBytes::<U131072, [u128; 1024]>::ZERO;
    check(&wide, &"1".repeat(16384));
  }
}
