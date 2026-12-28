use super::{E, codec};
use crate::{Float, X87, aliases, bf16, bigint, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80};
use typenum::{U15, U64};

// All these finite values, even the subnormals, are normal in binary64 apart from
// zero. Scaling the integer significand by a binary power is exact.
fn number(raw: u32, exponent: u32, fraction: u32) -> f64 {
  let sign = if raw >> (exponent + fraction) == 0 {
    1.0
  } else {
    -1.0
  };
  let last = (1 << exponent) - 1;
  let exp = (raw >> fraction) & last;
  let leading = 1u32 << fraction;
  let tail = raw & (leading - 1);
  if exp == last {
    match (exponent, fraction) {
      (5, 10) | (5, 2) | (8, 7) => {
        return if tail == 0 {
          sign * f64::INFINITY
        } else {
          f64::NAN
        };
      }
      (4, 3) if tail == 7 => return f64::NAN,
      _ => {}
    }
  }
  let bias = last / 2;
  let power = 1023 + exp.max(1) - bias - fraction;
  let significand = if exp == 0 { tail } else { leading + tail };
  sign * f64::from(significand) * f64::from_bits(u64::from(power) << 52)
}

macro_rules! encodings {
  ($float:ty, $e:literal, $m:literal) => {{
    let bits: u32 = 1 + $e + $m;
    let n = bits.div_ceil(8) as usize;
    let count = 1u32 << bits;
    for raw in 0..count {
      if bits == 16 && !bigint::tier().is_full() && raw % 127 > 1 && raw % 256 != 255 {
        continue;
      }
      let value = <$float>::from_bits(raw as _);
      let bytes = raw.to_be_bytes();
      let wire = &bytes[4 - n..];
      let decoded: $float = codec::read_float(wire).unwrap();
      assert_eq!(u32::from(decoded.to_bits()), raw);
      codec::write_float(&value, |got| assert_eq!(got, wire));
      let expected = number(raw, $e, $m);
      if expected.is_nan() {
        assert_eq!(codec::write_number(&value), Err(E::Nan));
      } else {
        assert_eq!(codec::write_number(&value).unwrap().to_bits(), expected.to_bits());
        let read = codec::read_number::<$float>(expected).unwrap();
        assert_eq!(u32::from(read.to_bits()), raw);
        if expected.is_finite() {
          assert!(codec::read_number::<$float>(expected.next_up()).is_err());
          assert!(codec::read_number::<$float>(expected.next_down()).is_err());
        }
      }
    }
  }};
}

#[test]
fn float_patterns() {
  encodings!(f4e2m1, 2, 1);
  encodings!(f6e2m3, 2, 3);
  encodings!(f6e3m2, 3, 2);
  encodings!(f8e4m3, 4, 3);
  encodings!(f8e5m2, 5, 2);
  encodings!(bf16, 8, 7);
  encodings!(aliases::f16, 5, 10);
  assert_eq!(codec::read_number::<aliases::f16>(0.1), Err(E::Inexact));
  assert_eq!(codec::read_number::<bf16>(f64::NAN), Err(E::Nan));
  for inf in [f64::INFINITY, f64::NEG_INFINITY] {
    assert_eq!(codec::read_number::<f8e4m3>(inf), Err(E::Infinity));
    assert_eq!(codec::read_number::<f6e3m2>(inf), Err(E::Infinity));
  }
  for n in [65536.0, -65536.0] {
    assert_eq!(codec::read_number::<aliases::f16>(n), Err(E::OutOfRange));
  }
  let bad: Result<f6e2m3, _> = codec::read_float(&[0x40]);
  assert_eq!(bad, Err(E::HighBits));
  let short: Result<f80, _> = codec::read_float(&[0; 9]);
  assert_eq!(short, Err(E::Length));
}

#[test]
fn extended_bits() {
  for raw in [
    0u128,
    1,
    1 << 63,
    1 << 64,
    1 << 79,
    0x3fff_8000_0000_0000_0001,
    0x7fff_8000_0000_0000_0001,
    0xffff_ffff_ffff_ffff_ffff,
  ] {
    let bytes = raw.to_be_bytes();
    let wire = &bytes[6..];
    let got: f80 = codec::read_float(wire).unwrap();
    assert_eq!(got.to_bits(), raw);
    codec::write_float(&f80::from_bits(raw), |b| assert_eq!(b, wire));
    let packed: Float<U15, U64, X87, [u8; 10]> = codec::read_float(wire).unwrap();
    let mut expected = [0u8; 10];
    expected.copy_from_slice(wire);
    expected.reverse();
    assert_eq!(packed.to_bits(), expected);
  }
  for raw in [
    0,
    1,
    1 << 127,
    (16383u128 << 112) + 1,
    (32767u128 << 112) + 1,
    u128::MAX,
  ] {
    let wire = raw.to_be_bytes();
    let got: aliases::f128 = codec::read_float(&wire).unwrap();
    assert_eq!(got.to_bits(), raw);
    codec::write_float(&aliases::f128::from_bits(raw), |b| assert_eq!(b, &wire));
  }
}
