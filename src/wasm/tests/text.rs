use std::{
  format,
  string::{String, ToString},
};

use super::{E, buffer, codec};
use crate::{
  Decimal, FixedBytes, FixedHash, H160, Scaled, TryFromSliceError, bigint,
  typenum::{U0, U2, U4, U8, U10, U12, U307, U308},
  u1024,
};

fn string(s: &str) -> Result<String, E> {
  Ok(s.to_string())
}

fn units(input: &[u16]) {
  let expected = match String::from_utf16(input) {
    Ok(s) if s.is_ascii() => Ok(s),
    Ok(_) => Err(E::NonAscii),
    Err(_) => Err(E::InvalidUtf16),
  };
  let result = codec::text(
    input.len() as f64,
    65535,
    false,
    |i| Ok(input[i as usize]),
    string,
  );
  assert_eq!(result, expected, "{input:x?}");
}

#[test]
fn strict_units() {
  units(&[]);
  for c in 0..=u16::MAX {
    if !bigint::tier().is_miri() || c < 256 || (0xd7ff..=0xe000).contains(&c) || c == u16::MAX {
      units(&[c]);
    }
  }
  for first in [0x30, 0x80, 0xd7ff, 0xd800, 0xdbff, 0xdc00, 0xdfff, 0xe000] {
    for second in [0, 0x31, 0x80, 0xd800, 0xdbff, 0xdc00, 0xdfff, 0xffff] {
      units(&[first, second]);
      units(&[0x32, first, second, 0x33]);
      units(&[first, second, 0xd800]);
    }
  }
  assert_eq!(
    codec::text(
      513.0,
      513,
      true,
      |i| Ok(if i == 512 { 0xd800 } else { 0x31 }),
      string
    ),
    Err(E::InvalidUtf16)
  );
  assert_eq!(
    codec::text(1.0, 1, true, |_| Err(E::Conversion), string),
    Err(E::Conversion)
  );
}

#[test]
fn decimal_coefficient_and_scale() {
  type Price = Decimal<U10, U8>;
  type Quote = Scaled<Price>;
  type Amount = Decimal<U4, U2, u32>;
  assert_eq!(codec::decimal_limit(10, 8), 27);
  assert_eq!(codec::decimal_limit(0, 308), 318);
  assert_eq!(codec::decimal_limit(308, 65535), 65852);
  for (s, coefficient, scale, spelling) in [
    ("12.3400", 1_234_000_000i64, 4, "12.3400"),
    ("+1_234e-2", 1_234_000_000, 2, "12.34"),
    ("-125e-2", -125_000_000, 2, "-1.25"),
    ("-.00000001", -1, 8, "-0.00000001"),
    ("-0.0", 0, 1, "0.0"),
    ("5.", 500_000_000, 0, "5"),
    ("1.000000000", 100_000_000, 9, "1.000000000"),
    (
      "9999999999.99999999",
      999_999_999_999_999_999,
      8,
      "9999999999.99999999",
    ),
  ] {
    let price = codec::decimal::<Price>(s).unwrap();
    assert_eq!(price.into_repr(), coefficient);
    let quote = codec::decimal::<Quote>(s).unwrap();
    assert_eq!(quote.value().into_repr(), coefficient);
    assert_eq!(quote.scale(), scale);
    assert_eq!(codec::scaled(&quote, string).unwrap(), spelling);
  }
  for (s, expected) in [
    ("", E::InvalidDecimal),
    ("1..2", E::InvalidDecimal),
    ("1\0", E::InvalidDecimal),
    ("NaN", E::NonFinite),
    ("-Infinity", E::NonFinite),
    ("1.000000001", E::Inexact),
    ("1e-999999999999999999999", E::Inexact),
    ("10000000000", E::OutOfRange),
    ("1e99999999999999999999", E::OutOfRange),
  ] {
    assert_eq!(codec::decimal::<Quote>(s), Err(expected));
    assert_eq!(codec::decimal::<Price>(s), Err(expected));
  }
  assert_eq!(codec::decimal::<Amount>("-0.00"), Err(E::Negative));
  assert_eq!(
    codec::decimal::<Decimal<U0, U2>>(".01")
      .unwrap()
      .into_repr(),
    1
  );
  assert_eq!(
    codec::decimal::<Decimal<U2, U0>>("99.0")
      .unwrap()
      .into_repr(),
    99
  );
  let p = codec::decimal::<Price>("1.25").unwrap();
  for (minimum, expected, shown) in [
    (0, "1.25", 2),
    (1, "1.25", 2),
    (2, "1.25", 2),
    (4, "1.2500", 4),
  ] {
    let text = codec::scaled(&Scaled::new(p, minimum), string).unwrap();
    assert_eq!(text, expected);
    let read = codec::decimal::<Quote>(&text).unwrap();
    assert_eq!(read.value(), &p);
    assert_eq!(read.scale(), shown);
  }
  assert_eq!(
    codec::scaled(&Scaled::new(Price::MIN, 0), string).unwrap(),
    "-9999999999.99999999"
  );
  assert_eq!(codec::decimal::<Quote>("0e-65536"), Err(E::ScaleTooLarge));
  assert_eq!(codec::decimal::<Price>("0e-65536").unwrap().into_repr(), 0);
  for scale in [65534u16, 65535] {
    let quote = codec::decimal::<Quote>(&format!("0e-{scale}")).unwrap();
    assert_eq!(quote.scale(), scale);
    let text = codec::scaled(&quote, string).unwrap();
    assert_eq!(text, format!("0.{}", "0".repeat(usize::from(scale))));
  }
  let max = "9".repeat(307);
  assert_eq!(
    codec::decimal::<Decimal<U307, U0>>(&max)
      .unwrap()
      .to_string(),
    max
  );
  let max = "9".repeat(308);
  type Wide = Decimal<U308, U0, u1024>;
  let amount = codec::decimal::<Wide>(&max).unwrap();
  assert_eq!(amount.to_string(), max);
  let large = codec::scaled(&Scaled::new(amount, u16::MAX), string).unwrap();
  assert_eq!(large, format!("{max}.{}", "0".repeat(65535)));
}

#[test]
fn bytes_and_hashes() {
  type H = FixedHash<U12>;
  for (s, err) in [
    ("0abc", E::InvalidHex),
    ("xx0abc", E::InvalidHex),
    ("0x00", E::Length),
    ("0x0abG", E::InvalidHex),
    ("0x1000", E::HighBits),
  ] {
    assert_eq!(codec::hash::<H>(s), Err(err));
  }
  for s in ["0x0abc", "0X0ABC", "0X0aBc"] {
    let h = codec::hash::<H>(s).unwrap();
    assert_eq!(
      h.as_fixed_bytes(),
      &FixedBytes::<U12>::try_from_slice(&[10, 188]).unwrap()
    );
    assert_eq!(
      buffer::render(6, format_args!("{h}"), string).unwrap(),
      "0x0abc"
    );
  }
  assert_eq!(
    codec::hash::<FixedHash<U0>>("0X").unwrap().to_string(),
    "0x"
  );
  assert_eq!(codec::slice_error(TryFromSliceError::Length), E::Length);
  assert_eq!(codec::slice_error(TryFromSliceError::Overflow), E::HighBits);
  assert_eq!(codec::check_bytes(&[0], 0), Err(E::Length));
  for bits in 1u32..=16 {
    let n = bits.div_ceil(8) as usize;
    for first in 0..=255u8 {
      let bytes = [first, 0];
      let fits = (u32::from(first) << (8 * (n - 1))) < 1u32 << bits;
      assert_eq!(
        codec::check_bytes(&bytes[..n], bits),
        if fits { Ok(()) } else { Err(E::HighBits) }
      );
    }
  }
  let mixed = "0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaeD";
  let plain = codec::hash::<H160>(mixed).unwrap();
  assert_eq!(plain.to_string(), mixed.to_ascii_lowercase());
}

#[cfg(feature = "eip55")]
#[test]
fn checksummed_address() {
  let checked = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";
  let lower = "0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed";
  let address = H160::from_eip55_str(checked).unwrap();
  assert_eq!(address.to_eip55().as_str(), checked);
  assert_eq!(H160::from_eip55_str_lenient(lower).unwrap(), address);
  for (s, error) in [
    (lower, E::Checksum),
    ("0X5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", E::InvalidHex),
    ("0x", E::Length),
    ("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeg", E::InvalidHex),
  ] {
    assert_eq!(
      H160::from_eip55_str(s).map_err(codec::address_error),
      Err(error)
    );
  }
}

#[test]
fn dynamic_decimal_wasm_codec() {
  use crate::{
    DynamicDecimal, Int, VariableScale,
    typenum::{U18, U76, U256},
  };

  type D18 = DynamicDecimal<U18, i64>;
  type U18Dec = DynamicDecimal<U18, u64>;
  type Wide = DynamicDecimal<U76, Int<U256, [u64; 4]>>;

  assert_eq!(
    codec::dynamic_decimal::<D18>("1.50").unwrap().into_parts(),
    (150, 2)
  );
  assert_eq!(
    codec::dynamic_decimal::<D18>("1e3").unwrap().into_parts(),
    (1, -3)
  );
  assert_eq!(
    codec::dynamic_decimal::<Wide>("-12.3400")
      .unwrap()
      .to_string(),
    "-12.3400"
  );
  assert_eq!(codec::dynamic_decimal::<D18>("NaN"), Err(E::NonFinite));
  assert_eq!(codec::dynamic_decimal::<U18Dec>("-1.0"), Err(E::Negative));
  assert_eq!(
    codec::dynamic_decimal::<D18>("1234567890123456789"),
    Err(E::OutOfRange)
  );
  assert_eq!(
    codec::dynamic_decimal::<D18>("1e-3000000000"),
    Err(E::ScaleTooLarge)
  );
  assert_eq!(codec::dynamic_decimal::<D18>("abc"), Err(E::InvalidDecimal));

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use crate::{GrowableDecimal, typenum::U4096};
    let g = codec::dynamic_decimal::<GrowableDecimal<U4096>>("99.500").unwrap();
    assert_eq!(g.scale(), 3);
    assert_eq!(g.to_string(), "99.500");
  }
}
