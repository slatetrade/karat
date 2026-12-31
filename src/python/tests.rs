use typenum::{U0, U2, U7, U8, U10, U12, U16, U64, U65, U128, U129};

use super::codec::{Error, decimal, format, hash, integer_bits, native, read_number, write_number};
use crate::{
  Decimal, FixedHash, Int, Scaled, Uint, aliases::f16, bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2,
};

#[test]
fn native_integers() {
  assert_eq!(native::<i64>(&Int::<U0>::ZERO), Ok(0));
  assert_eq!(native::<u64>(&Uint::<U0>::ZERO), Ok(0));
  for bits in 0..=u16::MAX {
    assert_eq!(native::<u64>(&Uint::<U16>::new(bits)), Ok(u64::from(bits)));
    let signed = bits as i16;
    assert_eq!(
      native::<i64>(&Int::<U16>::new(signed)),
      Ok(i64::from(signed))
    );
  }
  for n in -64i8..64 {
    let x = Int::<U7, [u8; 16]>::checked_from_le_slice(&n.to_le_bytes()).unwrap();
    assert_eq!(native::<i128>(&x), Ok(i128::from(n)));
  }
  assert_eq!(native::<u64>(&Uint::<U64>::MAX), Ok(u64::MAX));
  assert_eq!(native::<i128>(&Int::<U65>::MIN), Ok(-(1i128 << 64)));
  assert_eq!(native::<u128>(&Uint::<U128>::MAX), Ok(u128::MAX));
  assert_eq!(native::<i128>(&Int::<U128>::MIN), Ok(i128::MIN));
  assert_eq!(native::<i64>(&Int::<U65>::MIN), Err(Error::Range));
  assert_eq!(native::<u128>(&Uint::<U129>::MAX), Err(Error::Range));
}

#[test]
fn decimal_integer_bound() {
  let mut power = ::num_bigint::BigUint::ONE;
  for digits in 0..=308 {
    let bits = (&power - 1u8).bits();
    assert!((bits..=bits + 1).contains(&u64::from(integer_bits(digits))));
    power *= 10u8;
  }
  assert_eq!(integer_bits(0), 0);
  assert_eq!(integer_bits(308), 1024);
}

#[test]
fn bounded_output() {
  let x = Scaled::new(Decimal::<U2, U2>::from_repr(-1230).unwrap(), 4);
  assert_eq!(format(&mut [0; 8], &x).unwrap(), b"-12.3000");
  assert_eq!(format(&mut [0; 7], &x), Err(Error::Invalid));
  let hash = FixedHash::<U12>::try_from_slice(&[1, 255]).unwrap();
  assert_eq!(format(&mut [0xaa; 12], &hash).unwrap(), b"0x01ff");
  assert_eq!(format(&mut [], &hash), Err(Error::Invalid));
}

#[test]
fn decimal_spellings() {
  type Price = Decimal<U10, U8>;
  type Quote = Scaled<Price>;
  let x = decimal::<Quote>(b"-1.200E-5").unwrap();
  assert_eq!(x.value().into_repr(), -1200);
  assert_eq!(x.scale(), 8);
  assert_eq!(decimal::<Quote>(b"1.2e3").unwrap().scale(), 0);
  assert_eq!(decimal::<Quote>(b"-0.00").unwrap().scale(), 2);
  assert_eq!(decimal::<Quote>(b"0E-65535").unwrap().scale(), u16::MAX);
  assert_eq!(decimal::<Quote>(b"0E-65536"), Err(Error::Scale));
  assert_eq!(decimal::<Price>(b"-0E-999999"), Ok(Price::ZERO));
  assert_eq!(decimal::<Price>(b"1E+999999"), Err(Error::Range));
  assert_eq!(decimal::<Price>(b"1E-999999"), Err(Error::Inexact));
  assert_eq!(decimal::<Decimal<U2, U0, u8>>(b"-0"), Err(Error::Negative));
  assert_eq!(decimal::<Price>(b"-sNaN123"), Err(Error::NonFinite));
  assert_eq!(decimal::<Price>(b""), Err(Error::Invalid));
  assert_eq!(decimal::<Price>(b"x"), Err(Error::Invalid));
  assert_eq!(decimal::<Price>(&[0xff]), Err(Error::Invalid));
}

#[test]
fn hash_spelling() {
  type H = FixedHash<U12>;
  let expected = H::try_from_slice(&[10, 188]).unwrap();
  for text in ["0x0abc", "0X0abc", "0x0AbC", "0X0ABC"] {
    let value = hash::<H>(text.as_bytes()).unwrap();
    assert_eq!(value, expected);
    assert_eq!(format(&mut [0; 6], &value).unwrap(), b"0x0abc");
  }
  assert_eq!(hash::<H>(b"0x1000"), Err(Error::HighBits));
  assert_eq!(hash::<H>(b"0XFaBC"), Err(Error::HighBits));
  for text in ["0x0ab!", "0xabc", "0y0abc", "0X0ABG"] {
    assert_eq!(hash::<H>(text.as_bytes()), Err(Error::Hex));
  }
  assert_eq!(hash::<H>(&[0xff]), Err(Error::Hex));
}

// These powers are all normal in binary64. Multiplying by an integer significand with
// at most eleven bits gives the exact value, including for a subnormal of the small format.
fn number(raw: u32, e: u32, m: u32) -> f64 {
  let sign = if raw >> (e + m) == 0 { 1.0 } else { -1.0 };
  let max = (1 << e) - 1;
  let exp = (raw >> m) & max;
  let unit = 1 << m;
  let frac = raw & (unit - 1);
  if exp == max {
    match (e, m) {
      (5, 10) | (8, 7) | (5, 2) if frac == 0 => return sign * f64::INFINITY,
      (5, 10) | (8, 7) | (5, 2) => return f64::NAN,
      (4, 3) if frac == 7 => return f64::NAN,
      _ => {}
    }
  }
  let power = 1023 + exp.max(1) - max / 2 - m;
  let significand = if exp == 0 { frac } else { unit + frac };
  sign * f64::from(significand) * f64::from_bits(u64::from(power) << 52)
}

#[test]
fn small_floats() {
  macro_rules! all {
    ($float:ty, $e:literal, $m:literal) => {
      for raw in 0..1u32 << (1 + $e + $m) {
        let n = number(raw, $e, $m);
        let bits = raw as _;
        let written = write_number(&<$float>::from_bits(bits));
        if n.is_nan() {
          assert_eq!(written, Err(Error::Nan));
          assert_eq!(read_number::<$float>(n), Err(Error::Nan));
        } else {
          assert_eq!(written.unwrap().to_bits(), n.to_bits());
          assert_eq!(read_number::<$float>(n).unwrap().to_bits(), bits);
        }
      }
    };
  }
  all!(f4e2m1, 2, 1);
  all!(f6e2m3, 2, 3);
  all!(f6e3m2, 3, 2);
  all!(f8e4m3, 4, 3);
  all!(f8e5m2, 5, 2);
  all!(bf16, 8, 7);
  all!(f16, 5, 10);
  assert_eq!(read_number::<f16>(0.1), Err(Error::Inexact));
  assert_eq!(read_number::<f16>(-65505.0), Err(Error::Range));
  assert_eq!(read_number::<f16>(65505.0), Err(Error::Range));
  assert_eq!(read_number::<f4e2m1>(f64::INFINITY), Err(Error::Infinity));
}
