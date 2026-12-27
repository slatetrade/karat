use ::num_bigint::{BigInt, BigUint};
use typenum::{U3, U4, U5, U6, U8, U10, U11, U13, U14, U15, U197, U307, U308, Unsigned};

use super::*;
use crate::{
  aliases,
  bigint::{bit_patterns_by, floats::Words},
  i1024, u1024,
};

fn accepts<T: ArchiveValue>(bytes: &[u8], valid: bool) {
  let raw = access::<T>(bytes);
  assert_eq!(raw.checked().is_ok(), valid);
  assert_eq!(raw.try_to_native().is_ok(), valid);
  assert_eq!(low::deserialize::<T, Failure>(raw).is_ok(), valid);
}

#[test]
fn all_small_widths() {
  // Interpret all the bytes as a machine integer first. A valid signed pattern fits the
  // narrower range without masking the high bits or recovering the sign from that width.
  macro_rules! widths {
    ($uint:ty, $int:ty; $($b:ty),+) => {
      for n in 0..=<$uint>::MAX {
        if !tier().is_full() && n > 8 && n < <$uint>::MAX - 8 && n % 31 != 0 {
          continue;
        }
        let le = n.to_le_bytes();
        let be = n.to_be_bytes();
        let x = i32::from(n as $int);
        $({
          let max = 1i32 << (<$b>::U32 - 1);
          let signed = (-max..max).contains(&x);
          let unsigned = i32::from(n) < 2 * max;
          accepts::<Uint<$b>>(&le, unsigned);
          accepts::<Int<$b>>(&le, signed);
          accepts::<NonZeroUint<$b>>(&le, unsigned && n != 0);
          accepts::<NonZeroInt<$b>>(&le, signed && x != 0);
          accepts::<FixedBits<$b>>(&le, unsigned);
          accepts::<FixedBytes<$b>>(&be, unsigned);
          accepts::<FixedHash<$b>>(&be, unsigned);
          if signed {
            let value = access::<Int<$b>>(&le).try_to_native().unwrap();
            assert_eq!(i32::from(value.value()), x);
            assert_eq!(encode(&value), le);
          }
          if unsigned {
            let value = access::<Uint<$b>>(&le).try_to_native().unwrap();
            assert_eq!(value.value(), n);
            assert_eq!(encode(&value), le);
          }
        })+
      }
    };
  }
  widths!(u8, i8; U1, U2, U3, U4, U5, U6, U7, U8);
  widths!(u16, i16; U9, U10, U11, U12, U13, U14, U15, U16);
  accepts::<NonZeroUint<U0>>(&[], false);
  accepts::<NonZeroInt<U0>>(&[], false);
  accepts::<Uint<U0>>(&[], true);
  accepts::<Int<U0>>(&[], true);
}

#[test]
fn tags_float_bits_and_scales() {
  macro_rules! float {
    ($t:ty, $bits:expr, $valid:expr) => {{
      let bits = $bits;
      let bytes = bits.to_le_bytes();
      let raw = access::<$t>(&bytes);
      assert_eq!(raw.checked().is_ok(), $valid);
      if $valid {
        let value = raw.try_to_native().unwrap();
        assert_eq!(value.to_bits(), bits);
        assert_eq!(encode(&value), bytes);
        assert_eq!(raw.partial_cmp(&value), value.partial_cmp(&value));
      } else {
        assert!(raw.try_to_native().is_err());
      }
    }};
  }

  for tag in 0..=u8::MAX {
    assert_eq!(
      access::<RoundingMode>(&[tag]).try_to_native().ok(),
      MODES.get(usize::from(tag)).copied()
    );
    float!(crate::f4e2m1, tag, tag < 16);
    float!(crate::f6e2m3, tag, tag < 64);
    float!(crate::f6e3m2, tag, tag < 64);
    float!(crate::f8e4m3, tag, true);
    float!(crate::f8e5m2, tag, true);
  }
  for bits in 0..=u16::MAX {
    if !tier().is_full() && bits != u16::MAX && bits % 59 != 0 {
      continue;
    }
    float!(aliases::f16, bits, true);
    float!(crate::bf16, bits, true);
    let [lo, hi] = bits.to_le_bytes();
    accepts::<Price>(&[lo, hi], (bits as i16).unsigned_abs() < 10_000);
    let field = [0x85, 0xff, lo, hi];
    let raw = access::<Scaled<Price>>(&field);
    assert_eq!(raw.checked().unwrap().scale(), bits);
    let back = raw.try_to_native().unwrap();
    assert_eq!(back.scale(), bits);
    assert_eq!(encode(&back), field);
  }
  for bits in [0u128, 1, 1 << 127, (0x7fff << 112) | 7, u128::MAX] {
    float!(aliases::f128, bits, true);
  }
  for bits in [0u128, 1, 1 << 63, 1 << 64, 3 << 63, 1 << 79, (1 << 80) - 1] {
    let data = bits.to_le_bytes();
    let bytes = &data[..10];
    let value = access::<crate::f80>(bytes).try_to_native().unwrap();
    assert_eq!(value.to_bits(), bits);
    assert_eq!(encode(&value), bytes);
  }
}

#[test]
fn decimal_limits() {
  type Signed = Decimal<U307, U0, i1024>;
  type UnsignedPrice = Decimal<U308, U0, u1024>;
  let signed = BigInt::from(10).pow(307);
  let unsigned = BigUint::from(10u8).pow(308);
  for delta in [-1i32, 0, 1] {
    let x = &signed + BigInt::from(delta);
    for value in [&x, &(-&x)] {
      let mut bytes = value.to_signed_bytes_le();
      bytes.resize(128, if value < &BigInt::from(0) { 0xff } else { 0 });
      accepts::<Signed>(&bytes, delta < 0);
      if delta < 0 {
        let d = access::<Signed>(&bytes).try_to_native().unwrap();
        assert_eq!(format!("{d}"), format!("{value}"));
        assert_eq!(encode(&d), bytes);
      }
    }
  }
  for value in [&unsigned - 1u8, unsigned.clone(), &unsigned + 1u8] {
    let mut bytes = value.to_bytes_le();
    bytes.resize(128, 0);
    accepts::<UnsignedPrice>(&bytes, value < unsigned);
    if value < unsigned {
      assert_eq!(encode(&UnsignedPrice::MAX), bytes);
    }
  }
  let mut min = [0; 128];
  min[127] = 0x80;
  accepts::<Signed>(&min, false);
  accepts::<UnsignedPrice>(&[0xff; 128], false);
  for x in [
    i16::MIN,
    -10_001,
    -10_000,
    -9999,
    0,
    9999,
    10_000,
    10_001,
    i16::MAX,
  ] {
    accepts::<Price>(&x.to_le_bytes(), x.unsigned_abs() < 10_000);
  }
}

#[test]
fn arbitrary_bytes() {
  let mut rng = Words::new(9031);
  let mut patterns = bit_patterns_by::<u8, 25>(&[64, 128, 192, 197], !tier().is_full());
  for i in 0..if tier().is_full() { 4096 } else { 128 } {
    let mut bytes = core::array::from_fn(|_| rng.next() as u8);
    if i % 4 == 0 {
      let start = i % 25;
      let end = (start + (rng.next() % 25) as usize).min(25);
      bytes[start..end].fill(if i % 8 == 0 { 0xff } else { 0 });
    }
    patterns.push(bytes);
  }
  let limit = BigInt::from(1) << 196usize;
  for le in patterns {
    let x = BigInt::from_signed_bytes_le(&le);
    let signed = x >= -&limit && x < limit;
    let unsigned = le[24] < 32;
    let nonzero = le.iter().any(|&b| b != 0);
    let mut be = le;
    be.reverse();
    accepts::<Uint<U197, [u128; 2]>>(&le, unsigned);
    accepts::<Int<U197, [u16; 13]>>(&le, signed);
    accepts::<NonZeroUint<U197>>(&le, unsigned && nonzero);
    accepts::<NonZeroInt<U197>>(&le, signed && nonzero);
    accepts::<Wrapping<Uint<U197>>>(&le, unsigned);
    accepts::<Saturating<Int<U197>>>(&le, signed);
    accepts::<FixedBytes<U197, [u32; 7]>>(&be, unsigned);
    accepts::<FixedHash<U197>>(&be, unsigned);
    accepts::<FixedBits<U197>>(&le, unsigned);
    let price = i16::from_le_bytes([le[0], le[1]]).unsigned_abs() < 10_000;
    accepts::<Price>(&le[..2], price);
    accepts::<Scaled<Price>>(&le[..4], price);
    accepts::<Rounded<Scaled<Price>, HalfEven>>(&le[..4], price);
    accepts::<RoundingMode>(&le[..1], le[0] < 8);
    accepts::<crate::f4e2m1>(&le[..1], le[0] < 16);
    accepts::<crate::f6e3m2>(&le[..1], le[0] < 64);
    accepts::<crate::f80>(&le[..10], true);
    accepts::<aliases::f128>(&le[..16], true);
    if signed {
      let raw = access::<Int<U197, [u16; 13]>>(&le);
      assert_eq!(format!("{}", raw.checked().unwrap()), format!("{x}"));
      assert_eq!(encode(&raw.try_to_native().unwrap()), le);
    }
  }
}
