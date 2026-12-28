use core::fmt::LowerHex;
use std::{format, string::String, vec};

use num_bigint::{BigInt, Sign};
use typenum::{U1, U7, U8, U9, U12, U65, U129, U256, U65536, U131072};

use super::{E, codec};
use crate::{FixedBits, FixedBytes, FixedHash, Int, IntegerBytes, Uint, bigint};

fn read<T: IntegerBytes>(s: &str) -> Result<T, E> {
  codec::integer(s.len() as u32, |i| Ok(s.as_bytes()[i as usize]))
}

fn pattern<T: LowerHex>(x: &T, bits: u32) -> String {
  codec::pattern(x, bits, |s| Ok(String::from(s))).unwrap()
}

// The same raw bits identify two mathematical values. The full byte pattern of a
// negative value extends the sign, while the output hex stops at the declared width.
macro_rules! small {
  ($bits:literal) => {{
    type B = typenum::U<$bits>;
    type Unsigned = Uint<B, u16>;
    type Signed = Int<B, i16>;
    let bits: u32 = $bits;
    let n = bits.div_ceil(8) as usize;
    let modulus = 1u32 << bits;
    let step = if bigint::tier().is_full() || bits <= 8 {
      1
    } else if bigint::tier().is_miri() {
      2053
    } else {
      31
    };
    for p in (0..modulus)
      .step_by(step)
      .chain([modulus / 2 - 1, modulus / 2, modulus - 1])
    {
      let signed = if p < modulus / 2 {
        p as i32
      } else {
        p as i32 - modulus as i32
      };
      let extended = (signed as u32) & ((1 << (8 * n)) - 1);
      let u = read::<Unsigned>(&format!("{p:x}")).unwrap();
      let i = read::<Signed>(&format!("{extended:x}")).unwrap();
      assert_eq!(u32::from(u.value()), p);
      assert_eq!(i32::from(i.value()), signed);
      let hex = format!("0x{p:x}");
      assert_eq!(pattern(&Unsigned::new(p as u16), bits), hex);
      assert_eq!(pattern(&Signed::new(signed as i16), bits), hex);

      let be = p.to_be_bytes();
      let bytes = &be[4 - n..];
      let hash =
        codec::hash::<FixedHash<B, u16>>(&format!("0X{p:0width$X}", width = 2 * n)).unwrap();
      assert_eq!(
        hash.as_fixed_bytes(),
        &FixedBytes::<B, u16>::try_from_slice(bytes).unwrap()
      );
      assert_eq!(codec::check_bytes(bytes, bits), Ok(()));
      let field = FixedBits::<B, u16>::checked_from_be_slice(bytes).unwrap();
      assert_eq!(u32::from(field.as_uint().value()), p);
    }
  }};
}

#[test]
fn integer_patterns() {
  assert_eq!(
    <crate::u0 as IntegerBytes>::checked_from_be_slice(&[]),
    Some(crate::u0::ZERO)
  );
  assert_eq!(
    <crate::i0 as IntegerBytes>::checked_from_be_slice(&[]),
    Some(crate::i0::ZERO)
  );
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
fn invalid_integer_digits() {
  assert_eq!(read::<Uint<U7>>(""), Err(E::Conversion));
  assert_eq!(read::<Uint<U7>>("g"), Err(E::Conversion));
  assert_eq!(read::<Uint<U7>>("80"), Err(E::OutOfRange));
  assert_eq!(read::<Int<U7>>("7f"), Err(E::OutOfRange));
  assert_eq!(read::<Int<U7>>("bf"), Err(E::OutOfRange));
  assert_eq!(read::<Int<U7>>("c0").unwrap().value(), -64);
  assert_eq!(read::<Int<U7>>("ff").unwrap().value(), -1);
  assert_eq!(read::<Int<U1>>("01"), Err(E::OutOfRange));
  assert_eq!(read::<Uint<U12>>("1000"), Err(E::OutOfRange));
  assert_eq!(read::<Int<U9>>("ff00").unwrap().value(), -256);
  assert_eq!(read::<Int<U9>>("feff"), Err(E::OutOfRange));
  assert_eq!(read::<Int<U8>>("100"), Err(E::Conversion));
  assert_eq!(
    codec::integer::<Uint<U7>>(3, |_| panic!("read a digit")),
    Err(E::Conversion)
  );
  assert_eq!(
    codec::integer::<Uint<U7>>(1, |_| Err(E::Conversion)),
    Err(E::Conversion)
  );
}

fn wide<T: IntegerBytes + LowerHex>(x: &BigInt, bits: u32) {
  let negative = x.sign() == Sign::Minus;
  let plus_power = |b: usize| {
    if negative {
      x + (BigInt::from(1u8) << b)
    } else {
      x.clone()
    }
  };
  let word = plus_power(T::BYTES * 8);
  let text = word.to_str_radix(16);
  let actual = read::<T>(&text).unwrap();
  let mut bytes = vec![0; T::BYTES];
  assert_eq!(actual.copy_be_bytes_to(&mut bytes), T::BYTES);
  assert_eq!(BigInt::from_bytes_be(Sign::Plus, &bytes), word);
  let expected = plus_power(bits as usize);
  assert_eq!(
    pattern(&actual, bits),
    format!("0x{}", expected.to_str_radix(16))
  );
}

#[test]
fn wide_values() {
  for limbs in bigint::bit_patterns_of::<u64, 4>(&[32, 53, 64, 128, 192, 256]) {
    wide::<Uint<U256>>(&bigint::from_limbs(&limbs, false), 256);
    wide::<Int<U256>>(&bigint::from_limbs(&limbs, true), 256);
  }
  for bit in 0..128u32 {
    let p = BigInt::from(1u8) << bit;
    for x in [&p - 1u8, p.clone(), &p + 1u8] {
      wide::<Uint<U129, [u16; 9]>>(&x, 129);
      wide::<Int<U129, [u32; 5]>>(&(-&x), 129);
    }
  }
  let mut seed = 0xcbf2_9ce4_8422_2325u64;
  for _ in 0..64 {
    let limbs: [u64; 4] = core::array::from_fn(|_| {
      seed ^= seed << 13;
      seed ^= seed >> 7;
      seed ^= seed << 17;
      seed
    });
    let x = bigint::from_limbs(&limbs, false);
    for n in [0usize, 3, 63, 127, 211] {
      let run = (&x >> n) << n;
      wide::<Uint<U256, [u8; 32]>>(&run, 256);
      wide::<Uint<U256, [u128; 2]>>(&(bigint::max(256, false) - &run), 256);
    }
  }
  wide::<Int<U65, [u8; 16]>>(&bigint::min(65, true), 65);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::{boxed::Box, rc::Rc};
    wide::<Uint<U256, Box<[u64; 4]>>>(&bigint::max(256, false), 256);
    wide::<Int<U256, Rc<[u64; 4]>>>(&bigint::min(256, true), 256);
    #[cfg(target_has_atomic = "ptr")]
    wide::<Int<U256, std::sync::Arc<[u64; 4]>>>(&bigint::min(256, true), 256);
    #[cfg(all(target_has_atomic = "ptr", feature = "triomphe"))]
    wide::<Uint<U256, triomphe::Arc<[u64; 4]>>>(&bigint::max(256, false), 256);
  }
  if !bigint::tier().is_miri() {
    wide::<Uint<U65536>>(&bigint::max(65536, false), 65536);
    wide::<Int<U65536>>(&bigint::min(65536, true), 65536);
    wide::<Uint<U131072, [u128; 1024]>>(&bigint::max(131072, false), 131072);
    wide::<Int<U131072, [u128; 1024]>>(&bigint::min(131072, true), 131072);
  }
}
