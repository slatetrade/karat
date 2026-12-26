//! The bytes of floats: every byte string of the small formats, against the definition of their
//! encodings, and literals for `f80` and `f128`.

use ::borsh::{from_slice, io::ErrorKind, to_vec};
use karat::{
  Float, X87,
  aliases::{f16, f128},
  bf16, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  typenum::{U15, U64},
};

/// Each format with its bytes and with the magnitudes that are a NaN. A value reads from the bytes
/// that it writes, and nothing reads from any others.
macro_rules! small_formats {
  ($($test:ident: $format:ident $repr:ident $bytes:literal, $is_nan:expr;)+) => {$(
    #[test]
    fn $test() {
      let is_nan: fn(u32) -> bool = $is_nan;
      for word in 0..1u32 << (8 * $bytes) {
        let wire = &word.to_le_bytes()[..$bytes];
        let fits = word >> $format::BITS == 0;
        let number = fits && !is_nan(word & ((1 << ($format::BITS - 1)) - 1));
        let read = from_slice::<$format>(wire).map(|x| u32::from(x.to_bits()));
        assert_eq!(read.ok(), number.then_some(word), "{word:#x}");
        if fits {
          let written = to_vec(&$format::from_bits(word as $repr));
          assert_eq!(written.ok().as_deref(), number.then_some(wire), "{word:#x}");
        }
      }
    }
  )+};
}

small_formats! {
  every_byte_string_of_f16: f16 u16 2, |magnitude| magnitude > 0x7c00;
  every_byte_string_of_bf16: bf16 u16 2, |magnitude| magnitude > 0x7f80;
  every_byte_string_of_f8e4m3: f8e4m3 u8 1, |magnitude| magnitude == 0x7f;
  every_byte_string_of_f8e5m2: f8e5m2 u8 1, |magnitude| magnitude > 0x7c;
  every_byte_string_of_f6e2m3: f6e2m3 u8 1, |_| false;
  every_byte_string_of_f6e3m2: f6e3m2 u8 1, |_| false;
  every_byte_string_of_f4e2m1: f4e2m1 u8 1, |_| false;
}

/// What an encoding of a wide format writes, and that it reads only if that is itself.
#[test]
fn wide_formats() {
  macro_rules! rows {
    ($($format:ident $bytes:literal: $bits:literal => $written:expr;)+) => {$(
      let value = $format::from_bits($bits);
      let wire = |bits: u128| bits.to_le_bytes()[..$bytes].to_vec();
      let written: Option<u128> = $written;
      assert_eq!(to_vec(&value).ok(), written.map(wire), "{:#x}", value.to_bits());
      let read = from_slice::<$format>(&wire($bits)).map(|x| x.to_bits());
      assert_eq!(read.ok(), written.filter(|&bits| bits == $bits), "{:#x}", value.to_bits());
    )+};
  }
  rows! {
    f80 10: 0x3fff_8000_0000_0000_0000 => Some(0x3fff_8000_0000_0000_0000);
    f80 10: 0x8000_0000_0000_0000_0000 => Some(0x8000_0000_0000_0000_0000);
    f80 10: 0x0000_0000_0000_0000_0001 => Some(0x0000_0000_0000_0000_0001);
    f80 10: 0x7ffe_ffff_ffff_ffff_ffff => Some(0x7ffe_ffff_ffff_ffff_ffff);
    f80 10: 0xffff_8000_0000_0000_0000 => Some(0xffff_8000_0000_0000_0000);
    // Pseudo-denormals, whose value is that of a normal number.
    f80 10: 0x0000_8000_0000_0000_0000 => Some(0x0001_8000_0000_0000_0000);
    f80 10: 0x8000_ffff_ffff_ffff_ffff => Some(0x8001_ffff_ffff_ffff_ffff);
    // A quiet NaN, a signaling one, an unnormal, a pseudo-infinity and a pseudo-NaN.
    f80 10: 0x7fff_c000_0000_0000_0000 => None;
    f80 10: 0xffff_8000_0000_0000_0001 => None;
    f80 10: 0x3fff_0000_0000_0000_0000 => None;
    f80 10: 0x7fff_0000_0000_0000_0000 => None;
    f80 10: 0xffff_0000_0000_0000_0001 => None;
    f128 16: 0x8000_0000_0000_0000_0000_0000_0000_0000 =>
      Some(0x8000_0000_0000_0000_0000_0000_0000_0000);
    f128 16: 0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff =>
      Some(0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff);
    f128 16: 0x7fff_0000_0000_0000_0000_0000_0000_0000 =>
      Some(0x7fff_0000_0000_0000_0000_0000_0000_0000);
    f128 16: 0x7fff_8000_0000_0000_0000_0000_0000_0000 => None;
    f128 16: 0xffff_0000_0000_0000_0000_0000_0000_0001 => None;
  }
}

/// The least significant byte comes first, whatever the storage is, and an error says why.
#[test]
fn bytes_and_errors() {
  type Packed = Float<U15, U64, X87, [u8; 10]>;
  assert_eq!(to_vec(&f16::from_bits(0x3c01)).unwrap(), [0x01, 0x3c]);
  let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
  assert_eq!(to_vec(&f80::ONE).unwrap(), one);
  assert_eq!(to_vec(&Packed::ONE).unwrap(), one);
  assert_eq!(from_slice::<Packed>(&one).unwrap(), Packed::ONE);
  let weights = vec![bf16::ONE, bf16::NEG_ZERO, bf16::MAX];
  let wire = to_vec(&weights).unwrap();
  assert_eq!(wire, [3, 0, 0, 0, 0x80, 0x3f, 0x00, 0x80, 0x7f, 0x7f]);
  assert_eq!(from_slice::<Vec<bf16>>(&wire).unwrap(), weights);

  let refused = |error: ::borsh::io::Error, text: &str| {
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(error.to_string(), text);
  };
  refused(
    to_vec(&f16::NAN).unwrap_err(),
    "For portability reasons we do not allow to serialize NaNs.",
  );
  refused(
    from_slice::<f16>(&[0x00, 0x7e]).unwrap_err(),
    "For portability reasons we do not allow to deserialize NaNs.",
  );
  refused(
    from_slice::<f80>(&[0, 0, 0, 0, 0, 0, 0, 0x80, 0, 0]).unwrap_err(),
    "non-canonical encoding of a floating-point number",
  );
  refused(
    from_slice::<f6e2m3>(&[0x40]).unwrap_err(),
    "unused high bits violate bit-width invariant",
  );
  // A byte too few and a byte too many.
  assert_eq!(
    from_slice::<f80>(&one[..9]).unwrap_err().kind(),
    ErrorKind::InvalidData
  );
  assert_eq!(
    from_slice::<f16>(&[0; 3]).unwrap_err().kind(),
    ErrorKind::InvalidData
  );
}
