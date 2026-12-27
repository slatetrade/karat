//! Concrete callers instantiate the formatters in an rlib. Only a final executable needs
//! to provide the logger.

#![no_std]
#![cfg(target_os = "none")]

#[cfg(feature = "alloc")]
extern crate alloc as std;

use defmt::{Format, Formatter};
use karat::{
  Decimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded,
  Saturating, Scaled, Uint, Wrapping,
  typenum::{U0, U1, U2, U8, U9, U16, U17, U32, U33, U64, U65, U128, U129, U256},
};

macro_rules! probes {
  ($($name:ident: $ty:ty),+ $(,)?) => {$(
    pub fn $name(value: &$ty, fmt: Formatter<'_>) {
      <$ty as Format>::format(value, fmt);
    }
  )+};
}

// Include both sides of each native width boundary and storage wider than the value.
probes!(
  unsigned_zero: Uint<U0>,
  signed_zero: Int<U0>,
  unsigned_one: Uint<U1>,
  signed_one: Int<U1>,
  unsigned_8: Uint<U8>,
  signed_8: Int<U8>,
  unsigned_9: Uint<U9, [u32; 3]>,
  signed_9: Int<U9, [u32; 3]>,
  unsigned_16: Uint<U16>,
  signed_16: Int<U16>,
  unsigned_17: Uint<U17>,
  signed_17: Int<U17>,
  unsigned_32: Uint<U32>,
  signed_32: Int<U32>,
  unsigned_33: Uint<U33>,
  signed_33: Int<U33>,
  unsigned_64: Uint<U64>,
  signed_64: Int<U64>,
  unsigned_65: Uint<U65, [u8; 9]>,
  signed_65: Int<U65, [u8; 9]>,
  unsigned_128: Uint<U128>,
  signed_128: Int<U128>,
  unsigned_129: Uint<U129>,
  signed_129: Int<U129>,
  nonzero_unsigned: NonZeroUint<U9>,
  nonzero_signed: NonZeroInt<U9>,
  wide_nonzero_unsigned: NonZeroUint<U256>,
  wide_nonzero_signed: NonZeroInt<U256>,
);

type Price = Decimal<U8, U2>;

probes!(
  decimal: Price,
  scaled: Scaled<Price>,
  rounded: Rounded<Price, HalfEven>,
  rounded_scaled: Rounded<Scaled<Price>, HalfEven>,
  wrapping: Wrapping<Uint<U33>>,
  saturating: Saturating<Int<U129>>,
  wrapping_str: Wrapping<defmt::Str>,
  saturating_str: Saturating<defmt::Str>,
  bytes: FixedBytes<U9>,
  hash: FixedHash<U256>,
  bits: FixedBits<U65>,
  float: karat::bf16,
  mode: karat::RoundingMode,
  parse_decimal: karat::ParseError,
  convert: karat::ConvertError,
  divide: karat::DivideError,
  quantize: karat::QuantizeError,
  parse_float: karat::ParseFloatError,
  from_float: karat::FromFloatError,
  try_new: karat::TryNewError,
  parse_bits: karat::ParseBitsError,
  parse_bytes: karat::ParseBytesError,
  try_from_slice: karat::TryFromSliceError,
  database: karat::db::DbError,
);

#[cfg(feature = "alloc")]
probes!(
  boxed_integer: Uint<U9, std::boxed::Box<[u32; 3]>>,
  shared_integer: Int<U256, std::rc::Rc<[u64; 4]>>,
  boxed_decimal: Decimal<U8, U2, Int<U256, std::boxed::Box<[u64; 4]>>>,
  shared_hash: FixedHash<U256, std::rc::Rc<[u8; 32]>>,
);
