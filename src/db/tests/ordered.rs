//! The bytes of [`OrderedBytes`]: the fixed layout as literals; the bytes that do not read; every
//! string of one byte or two, by counting; every storage, against the definition of the layout; and
//! the buffers.

use core::{fmt::Debug, str::FromStr};
use std::{format, string::ToString, vec, vec::Vec};

use num_bigint::{BigInt, Sign};
use typenum::{
  U0, U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U12, U13, U14, U18, U19, U20, U21, U59, U64, U65,
  U154, U231, U256, U307, U308, Unsigned,
};

use super::{
  Check, check_all_integers, check_decimals, check_heap_storages, hex, of_coefficient, samples,
};
use crate::{
  Decimal, FixedDecimal, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded, Saturating, Uint,
  Wrapping,
  bigint::{self, tier},
  db::{DbError, OrderedBytes, OrderedValue, TextValue, ordered::coefficient_len},
  i256, i1024, u256, u512, u768, u1024,
};

/// Asserts that `value` writes `bytes`, at the start of a longer buffer whose rest stays, and that
/// `bytes` read as `value`.
#[inline(never)]
#[track_caller]
fn assert_bytes<T>(value: T, bytes: &[u8])
where
  T: OrderedValue + PartialEq + Debug,
{
  let stored = OrderedBytes(value);
  assert_eq!(OrderedBytes::<T>::BYTES, bytes.len(), "{stored:?}");
  let mut buf = vec![0xa5; bytes.len() + 3];
  assert_eq!(stored.copy_bytes_to(&mut buf), bytes.len(), "{stored:?}");
  let (head, rest) = buf.split_at(bytes.len());
  assert_eq!(head, bytes, "{stored:?}");
  assert_eq!(rest, [0xa5; 3], "{stored:?}");
  assert_eq!(OrderedBytes::try_from_slice(bytes), Ok(stored));
}

/// Checks values against their bytes, written `Type: text => bytes, ..;`, the text in decimal and
/// the bytes in hexadecimal digits.
macro_rules! assert_layout {
  ($($ty:ty: $($text:expr => $bytes:literal),+;)+) => {$($(
    assert_bytes::<$ty>($text.parse().expect("a value of the type"), &hex($bytes));
  )+)+};
}

#[test]
fn decimals_have_the_fixed_layout() {
  assert_layout! {
    Decimal<U12, U8>:
      "0" => "0008800000000000000000",
      "1" => "0008800000000005f5e100",
      "-1" => "00087ffffffffffa0a1f00",
      "64250.5" => "000880000005d7f2d2aa80",
      "-999999999999.99999999" => "00087a9438a1d29cf00001",
      "999999999999.99999999" => "0008856bc75e2d630fffff";
    Decimal<U12, U8, u128>:
      "0" => "0008800000000000000000",
      "1" => "0008800000000005f5e100",
      "999999999999.99999999" => "0008856bc75e2d630fffff";
    Decimal<U12, U8, i256>:
      "-1" => "00087ffffffffffa0a1f00",
      "999999999999.99999999" => "0008856bc75e2d630fffff";
    Decimal<U12, U8, u1024>:
      "1" => "0008800000000005f5e100";
    Decimal<U10, U8>:
      "64250.5" => "0008800005d7f2d2aa80";
    Decimal<U20, U0>:
      "1" => "0000800000000000000001",
      "-1" => "00007fffffffffffffffff";
    Decimal<U1, U0>:
      "-9" => "000077",
      "0" => "000080",
      "9" => "000089";
    Decimal<U1, U1>:
      "-9.9" => "00011d",
      "0" => "000180",
      "9.9" => "0001e3";
    Decimal<U1, U2>:
      "-9.99" => "00027c19",
      "0" => "00028000",
      "9.99" => "000283e7";
    Decimal<U10, U9, u64>:
      "0" => "0009800000000000000000",
      "0.000000001" => "0009800000000000000001",
      "9999999999.999999999" => "0009808ac7230489e7ffff";
    Decimal<U19, U19>:
      "-9999999999999999999.9999999999999999999" => "001334c4b357a5793b85f675ddc000000001",
      "9999999999999999999.9999999999999999999" => "0013cb3b4ca85a86c47a098a223fffffffff";
    Decimal<U21, U18>:
      "-999999999999999999999.999999999999999999" => "00127d0faf016c76bc533ba09aa98000000001",
      "0" => "00128000000000000000000000000000000000",
      "999999999999999999999.999999999999999999" => "001282f050fe938943acc45f65567fffffffff";
    Decimal<U59, U18, u256>:
      "0" => "0012800000000000000000000000000000000000000000000000000000000000000000",
      &format!("{}.{}", "9".repeat(59), "9".repeat(18)) => "\
        001280dd15fe86affad91249ef0eb713f39ebeaa987b6e6fd29fffffffffffffffffff";
    Decimal<U154, U0, u512>:
      &"9".repeat(154) => "\
        000080beeefb584aff8603aafb550ffacfd8fa5ca47e4f88d4537127cbd2fe62145f084544b653355155b6af99\
        d40ae3ffffffffffffffffffffffffffffffffffffff";
    Decimal<U0, U231, u768>:
      &format!("0.{}", "9".repeat(231)) => "\
        00e780a4e4b66b68b65d60f81da84d5617853f14b40a936dcc142fe2c43142c737c8cd2edc52ae43e533299936\
        6be7798ac164f55e07754a9a46451ed68c06126ba51ac651d67fffffffffffffffffffffffffffffffffffffff\
        ffffffffffffffffff";
    Decimal<U307, U0>:
      &format!("-{}", "9".repeat(307)) => "\
        000071c27061a9c5e671aa7e7f0222688dc590a96a1185b7ba58e8e9d1fe4a0559d2ac2500ece74cbaa3223052\
        7598643198be582ed9ed03d77de4726dcf5944909787e5e88d82904d649121abdc2a1ad34350df21ad60c357ca\
        8a180000000000000000000000000000000000000000000000000000000000000000000000000001";
    Decimal<U0, U308, u1024>:
      &format!("0.{}", "9".repeat(308)) => "\
        0134808e679c2f5e44ff8f570f09eaa7ea76485961db50c6d2b886e6ddcc111bca7dc5468df6bef700b5a0aa1c\
        c7680c161008908e2b7cbdd995151387b5e683525a14b104ea78e65cfa1254af49665af3bf5ed748af3a385e92\
        169b0fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
  }
}

#[test]
fn integers_have_the_fixed_layout() {
  assert_layout! {
    Uint<U0>:
      "0" => "";
    Int<U0>:
      "0" => "";
    Uint<U1>:
      "0" => "00",
      "1" => "01";
    Int<U1>:
      "-1" => "7f",
      "0" => "80";
    Uint<U7>:
      "0" => "00",
      "127" => "7f";
    Int<U7>:
      "-64" => "40",
      "-1" => "7f",
      "0" => "80",
      "63" => "bf";
    Uint<U8>:
      "0" => "00",
      "255" => "ff";
    Int<U8>:
      "-128" => "00",
      "-1" => "7f",
      "0" => "80",
      "127" => "ff";
    Uint<U9>:
      "256" => "0100",
      "511" => "01ff";
    Int<U9>:
      "-256" => "7f00",
      "-1" => "7fff",
      "0" => "8000",
      "255" => "80ff";
    Int<U12>:
      "-2048" => "7800",
      "-1" => "7fff",
      "0" => "8000",
      "2047" => "87ff";
    Uint<U12, [u64; 4]>:
      "4095" => "0fff";
    Int<U12, [u64; 4]>:
      "-2048" => "7800",
      "2047" => "87ff";
    Uint<U64>:
      "5" => "0000000000000005",
      "18446744073709551615" => "ffffffffffffffff";
    Int<U64>:
      "-9223372036854775808" => "0000000000000000",
      "-1" => "7fffffffffffffff",
      "0" => "8000000000000000",
      "5" => "8000000000000005",
      "9223372036854775807" => "ffffffffffffffff";
    Uint<U65>:
      "18446744073709551616" => "010000000000000000",
      "36893488147419103231" => "01ffffffffffffffff";
    Int<U65>:
      "-18446744073709551616" => "7f0000000000000000",
      "-1" => "7fffffffffffffffff",
      "0" => "800000000000000000",
      "1" => "800000000000000001",
      "18446744073709551615" => "80ffffffffffffffff";
    Uint<U256>:
      "1" => "0000000000000000000000000000000000000000000000000000000000000001",
      "115792089237316195423570985008687907853269984665640564039457584007913129639935" => "\
        ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    Int<U256>:
      "-57896044618658097711785492504343953926634992332820282019728792003956564819968" => "\
        0000000000000000000000000000000000000000000000000000000000000000",
      "-1" => "7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
      "0" => "8000000000000000000000000000000000000000000000000000000000000000",
      "57896044618658097711785492504343953926634992332820282019728792003956564819967" => "\
        ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    NonZeroUint<U7>:
      "1" => "01",
      "127" => "7f";
    NonZeroInt<U7>:
      "-64" => "40",
      "-1" => "7f",
      "63" => "bf";
    NonZeroUint<U256>:
      "1" => "0000000000000000000000000000000000000000000000000000000000000001";
  }
}

/// Asserts that `bytes` do not read as a `T`, with `error`.
#[inline(never)]
#[track_caller]
fn assert_refused<T>(bytes: &[u8], error: DbError)
where
  T: OrderedValue + PartialEq + Debug,
{
  let read = OrderedBytes::<T>::try_from_slice(bytes);
  assert_eq!(read, Err(error), "{bytes:02x?}");
}

/// Checks bytes that do not read, in hexadecimal digits, written `Type: Error bytes .., ..;`.
macro_rules! assert_refusals {
  ($($ty:ty: $($error:ident $($bytes:literal)+),+;)+) => {$($($(
    assert_refused::<$ty>(&hex($bytes), DbError::$error);
  )+)+)+};
}

#[test]
fn other_bytes_do_not_read() {
  assert_refusals! {
    // A byte less and a byte more; another scale in each byte, and the scale little-endian; the
    // first coefficient past each limit, and the last and the first string of the length.
    Decimal<U12, U8>:
      Length "" "00088000000000000000" "000880000000000000000000",
      Scale "0009800000000005f5e100" "0108800000000005f5e100" "0800800000000005f5e100",
      OutOfRange "0008856bc75e2d63100000" "00087a9438a1d29cf00000" "0008ffffffffffffffffff"
        "0008000000000000000000";
    Decimal<U12, U8, u128>:
      Negative "00087fffffffffffffffff",
      OutOfRange "0008856bc75e2d63100000";
    Decimal<U12, U8, u256>:
      Negative "00087fffffffffffffffff",
      OutOfRange "0008856bc75e2d63100000";
    // 10^19, which a `u64` holds, and 2^64 and 2^64 + 1, which it does not.
    Decimal<U10, U9, u64>:
      Negative "00097fffffffffffffffff",
      OutOfRange "0009808ac7230489e80000" "0009810000000000000000" "0009810000000000000001";
    Decimal<U1, U1>:
      OutOfRange "0001e4" "00011c" "000100" "0001ff";
    Uint<U7>:
      Length "" "0000",
      OutOfRange "80" "ff";
    Int<U7>:
      OutOfRange "3f" "c0" "00" "ff";
    Uint<U65>:
      OutOfRange "020000000000000000" "ff0000000000000000";
    Int<U65>:
      OutOfRange "7effffffffffffffff" "810000000000000000" "000000000000000000"
        "ffffffffffffffffff";
    Uint<U0>:
      Length "00";
    Int<U0>:
      Length "80";
    Uint<U64>:
      Length "00000000000000" "000000000000000000";
    NonZeroUint<U7>:
      Zero "00",
      OutOfRange "80";
    NonZeroInt<U7>:
      Zero "80",
      OutOfRange "3f";
    NonZeroUint<U256>:
      Zero "0000000000000000000000000000000000000000000000000000000000000000";
    NonZeroInt<U256>:
      Zero "8000000000000000000000000000000000000000000000000000000000000000";
  }
  // 2^1024, one more than the 128 bytes of the storage hold.
  let mut bytes = vec![0; 131];
  bytes[..3].copy_from_slice(&[0x01, 0x34, 0x81]);
  assert_refused::<Decimal<U0, U308, u1024>>(&bytes, DbError::OutOfRange);
}

/// A wrapper has the bytes of the value in it, and reading applies no policy to them.
#[test]
fn wrappers_have_the_bytes_of_their_value() {
  assert_layout! {
    Rounded<Decimal<U2, U2>, HalfEven>:
      "1.5" => "00028096",
      "-1.5" => "00027f6a";
    Wrapping<Uint<U64>>:
      "5" => "0000000000000005";
    Saturating<Int<U7>>:
      "-64" => "40";
  }
  assert_refusals! {
    Rounded<Decimal<U2, U2>, HalfEven>:
      Scale "00038096",
      OutOfRange "0002a710";
    Wrapping<Uint<U7>>:
      OutOfRange "80";
    Saturating<Int<U7>>:
      OutOfRange "c0" "3f";
  }

  type Price = Rounded<Decimal<U2, U2>, HalfEven>;
  let price: Price = "1.5".parse().expect("a price");
  assert_eq!(Price::from(OrderedBytes(price)), price);
  let count = Wrapping(Uint::<U7>::new(5));
  assert_eq!(<Wrapping<Uint<U7>>>::from(OrderedBytes(count)), count);
  let level = Saturating(Int::<U7>::new(-5));
  assert_eq!(<Saturating<Int<U7>>>::from(OrderedBytes(level)), level);
}

/// Reads every string of bytes of the decimal `T`, of at most three digits, in ascending order.
/// Those that read are the bytes of the values in ascending order, one string for each value.
#[inline(never)]
fn read_every_string<T: OrderedValue + FixedDecimal>() {
  let len = OrderedBytes::<T>::BYTES - 2;
  let limit = 10i32.pow(T::DIGITS);
  let mut next = if T::SIGNED { 1 - limit } else { 0 };
  for pattern in 0..1u32 << (8 * len) {
    let mut bytes = vec![0, T::FRACTION as u8];
    bytes.extend(&pattern.to_be_bytes()[4 - len..]);
    match OrderedBytes::<T>::try_from_slice(&bytes) {
      Ok(_) => {
        assert_bytes::<T>(of_coefficient(&BigInt::from(next)), &bytes);
        next += 1;
      }
      Err(error) if !T::SIGNED && bytes[2] < 0x80 => assert_eq!(error, DbError::Negative),
      Err(error) => assert_eq!(error, DbError::OutOfRange),
    }
  }
  assert_eq!(next, limit);
}

/// Reads every string of bytes of the integer `T`, of at most 12 bits, in ascending order. Those
/// that read are the bytes of the values in ascending order, one string for each value.
#[inline(never)]
fn read_every_string_of_integer<T>(bits: u32, signed: bool, nonzero: bool)
where
  T: OrderedValue + FromStr<Err: Debug> + PartialEq + Debug,
{
  let len = OrderedBytes::<T>::BYTES;
  let mut next = bigint::min(bits, signed);
  for pattern in 0..1u32 << (8 * len) {
    let bytes = &pattern.to_be_bytes()[4 - len..];
    match OrderedBytes::<T>::try_from_slice(bytes) {
      Ok(_) => {
        let value: T = next.to_string().parse().expect("a value of the type");
        assert_bytes::<T>(value, bytes);
        next += 1;
      }
      Err(DbError::Zero) => {
        assert!(nonzero && next == BigInt::ZERO);
        next += 1;
      }
      Err(error) => assert_eq!(error, DbError::OutOfRange),
    }
  }
  assert_eq!(next, bigint::max(bits, signed) + 1u8);
}

#[test]
fn every_short_string_of_bytes_is_counted() {
  macro_rules! sweep_integers {
    ($($bits:ty),+) => {$(
      read_every_string_of_integer::<Uint<$bits>>(<$bits>::U32, false, false);
      read_every_string_of_integer::<Int<$bits>>(<$bits>::U32, true, false);
    )+};
  }
  macro_rules! sweep_nonzero {
    ($($bits:ty),+) => {$(
      read_every_string_of_integer::<NonZeroUint<$bits>>(<$bits>::U32, false, true);
      read_every_string_of_integer::<NonZeroInt<$bits>>(<$bits>::U32, true, true);
    )+};
  }

  read_every_string::<Decimal<U1, U0>>();
  read_every_string::<Decimal<U1, U0, u8>>();
  read_every_string::<Decimal<U1, U1>>();
  read_every_string::<Decimal<U0, U2, u8>>();
  read_every_string::<Decimal<U1, U1, i1024>>();
  read_every_string::<Decimal<U1, U1, u256>>();
  sweep_integers!(U0, U1, U2, U3, U4, U5, U6, U7, U8);
  sweep_nonzero!(U1, U2, U7, U8);

  if tier().is_miri() {
    return;
  }

  read_every_string::<Decimal<U1, U2>>();
  read_every_string::<Decimal<U3, U0, u16>>();
  read_every_string::<Decimal<U1, U2, u1024>>();
  sweep_integers!(U9, U10, U12);
  sweep_nonzero!(U9);
  read_every_string_of_integer::<Uint<U12, [u8; 2]>>(U12::U32, false, false);
  read_every_string_of_integer::<Int<U12, [u64; 4]>>(U12::U32, true, false);
}

/// `value` in two's complement of `len` bytes, most significant first, with the top bit of the
/// first byte flipped, by the definition.
fn flipped(value: &BigInt, len: usize) -> Vec<u8> {
  let fill = if value.sign() == Sign::Minus { 0xff } else { 0 };
  let shortest = value.to_signed_bytes_be();
  let mut bytes = vec![fill; len - shortest.len()];
  bytes.extend(shortest);
  bytes[0] ^= 0x80;
  bytes
}

/// The bytes of a decimal of `digits` digits, `fraction` of them fraction digits, whose coefficient
/// is `coefficient`, by the definition.
fn decimal_bytes(digits: u32, fraction: u32, coefficient: &BigInt) -> Vec<u8> {
  let bits = (bigint::pow10(digits) - 1u8).bits() + 1;
  let mut bytes = vec![(fraction / 256) as u8, (fraction % 256) as u8];
  bytes.extend(flipped(coefficient, bits.div_ceil(8) as usize));
  bytes
}

/// The bytes of an integer of `bits` bits, one or more, by the definition.
fn integer_bytes(bits: u32, signed: bool, value: &BigInt) -> Vec<u8> {
  let len = bits.div_ceil(8) as usize;
  if signed {
    return flipped(value, len);
  }
  let (_, shortest) = value.to_bytes_be();
  let mut bytes = vec![0; len - shortest.len()];
  bytes.extend(shortest);
  bytes
}

/// Checks [`OrderedBytes`] against its definition over `num-bigint`.
struct Bytes;

impl Check for Bytes {
  #[inline(never)]
  fn decimal<T: OrderedValue + TextValue + FixedDecimal>() {
    let bytes_of = |coefficient: &BigInt| decimal_bytes(T::DIGITS, T::FRACTION, coefficient);
    let limit = bigint::pow10(T::DIGITS);
    let max = &limit - 1u8;
    let min = if T::SIGNED { -&max } else { BigInt::ZERO };
    let mut last = Vec::new();
    for coefficient in samples(&min, &max) {
      let bytes = bytes_of(&coefficient);
      assert!(last < bytes, "{coefficient}");
      assert_bytes::<T>(of_coefficient(&coefficient), &bytes);
      last = bytes;
    }
    assert_refused::<T>(&bytes_of(&limit), DbError::OutOfRange);
    if T::SIGNED {
      assert_refused::<T>(&bytes_of(&-limit), DbError::OutOfRange);
    } else {
      assert_refused::<T>(&bytes_of(&BigInt::from(-1)), DbError::Negative);
    }
  }

  #[inline(never)]
  fn integer<T>(bits: u32, signed: bool, nonzero: bool)
  where
    T: OrderedValue + TextValue + FromStr<Err: Debug> + PartialEq + Debug,
  {
    let min = bigint::min(bits, signed);
    let max = bigint::max(bits, signed);
    let mut last = Vec::new();
    for value in samples(&min, &max) {
      let bytes = integer_bytes(bits, signed, &value);
      assert!(last < bytes, "{value}");
      if nonzero && value == BigInt::ZERO {
        assert_refused::<T>(&bytes, DbError::Zero);
      } else {
        let parsed: T = value.to_string().parse().expect("a value of the type");
        assert_bytes::<T>(parsed, &bytes);
      }
      last = bytes;
    }
    if bits % 8 != 0 {
      assert_refused::<T>(
        &integer_bytes(bits, signed, &(&max + 1u8)),
        DbError::OutOfRange,
      );
      if signed {
        assert_refused::<T>(
          &integer_bytes(bits, signed, &(&min - 1u8)),
          DbError::OutOfRange,
        );
      }
    }
  }
}

#[test]
fn decimals_of_every_storage() {
  check_decimals::<Bytes>();
}

#[test]
fn integers_of_every_storage() {
  check_all_integers::<Bytes>();
}

#[test]
fn heap_storages() {
  check_heap_storages::<Bytes>();
}

#[test]
fn coefficient_len_matches_definition() {
  for digits in 1..=308 {
    let expected = ((bigint::pow10(digits) - 1u8).bits() + 1).div_ceil(8) as usize;
    assert_eq!(coefficient_len(digits), expected, "{digits}");
  }
}

#[test]
fn bytes_depend_on_the_column_type() {
  let mut buf = [0; 8];
  OrderedBytes(Uint::<U64>::new(5)).copy_bytes_to(&mut buf);
  assert_eq!(
    OrderedBytes::<Int<U64>>::try_from_slice(&buf),
    Ok(OrderedBytes(Int::<U64>::new(-9_223_372_036_854_775_803)))
  );

  let mut buf = [0; 11];
  let min = Decimal::<U12, U8>::MIN;
  OrderedBytes(min).copy_bytes_to(&mut buf);
  assert_eq!(
    OrderedBytes::<Decimal<U13, U8>>::try_from_slice(&buf),
    Ok(OrderedBytes(min.widen()))
  );
  assert_eq!(OrderedBytes::<Decimal<U14, U8>>::BYTES, 12);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn to_bytes_vec_writes_the_ordered_bytes() {
  let price: Decimal<U12, U8> = "64250.5".parse().expect("a value of the type");
  assert_eq!(
    OrderedBytes(price).to_bytes_vec(),
    hex("000880000005d7f2d2aa80")
  );
  assert!(OrderedBytes(Uint::<U0>::ZERO).to_bytes_vec().is_empty());
}

#[test]
#[should_panic(expected = "copy_bytes_to: the buffer is shorter than the bytes of the value")]
fn copy_bytes_to_panics_on_a_short_buffer() {
  let mut buf = [0; 10];
  OrderedBytes(Decimal::<U12, U8>::ZERO).copy_bytes_to(&mut buf);
}

/// The byte writer by the original two steps. Start with the unmodified
/// two's-complement words, then flip the high bit of the first byte.
fn plain_integer_bytes(words: &[u64], len: usize, signed: bool) -> Vec<u8> {
  let mut bytes: Vec<_> = (0..len)
    .rev()
    .map(|i| (words[i / 8] >> (8 * (i % 8))) as u8)
    .collect();
  if signed && let Some(first) = bytes.first_mut() {
    *first ^= 0x80;
  }
  bytes
}

#[test]
fn ordered_integer_bytes_match_plain_writer() {
  if tier().is_miri() {
    return;
  }
  for x in i16::MIN..=i16::MAX {
    let bytes = plain_integer_bytes(&[x as u64], 2, true);
    let value = Int::<typenum::U16>::new(x);
    let mut out = [0; 2];
    assert_eq!(OrderedBytes(value).copy_bytes_to(&mut out), 2);
    assert_eq!(out.as_slice(), bytes.as_slice());
    assert_eq!(
      OrderedBytes::try_from_slice(&bytes),
      Ok(OrderedBytes(value))
    );
  }
  for n in [0i128, -1, 1, i64::MIN as i128, 1i128 << 63, -(1i128 << 64)] {
    let words = [n as u64, (n >> 64) as u64];
    let bytes = plain_integer_bytes(&words, 9, true);
    assert_bytes(
      Int::<U65, [u64; 2]>::checked_from_limbs(words).unwrap(),
      &bytes,
    );
  }
  let words = [0, u64::MAX, 1, 0x8012_3456_789a_bcde];
  assert_bytes(
    i256::from_limbs(words),
    &plain_integer_bytes(&words, 32, true),
  );
  assert_bytes(
    u256::from_limbs(words),
    &plain_integer_bytes(&words, 32, false),
  );
  let long = vec![0u8; 65537];
  assert_refused::<Int<U65>>(&long, DbError::Length);
  assert_refused::<NonZeroUint<U256>>(&long, DbError::Length);
}
