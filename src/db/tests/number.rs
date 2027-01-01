//! What each type makes of each kind of number that a server sends, as literals; every amount of
//! two decimals as a float, under every policy; and every coefficient of small types.

use core::{
  any::type_name,
  fmt::{self, Display},
};
use std::{
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

use num_bigint::BigInt;
use typenum::{U0, U1, U2, U4, U7, U8, U10, U11, U12, U30, U31, U256, U308};

use super::{hex, of_coefficient};
use crate::{
  Ceiling, Decimal, Down, FixedDecimal, Floor, HalfDown, HalfEven, HalfUp, Int, NonZeroInt,
  NonZeroUint, Rounded, RoundingPolicy, Scaled, Uint, Up, Up05,
  aliases::f16,
  bf16,
  bigint::tier,
  db::{
    Coefficient, CoefficientValue, DbError,
    number::{FromNumber, Number},
  },
  f4e2m1, f6e2m3, f8e4m3, u1024,
};

/// Asserts that a `T` reads `number` as the value with the text `expected`, or refuses it so.
#[inline(never)]
#[track_caller]
fn assert_reads<T: FromNumber + Display>(number: Number<'_>, expected: Result<&str, DbError>) {
  let read = T::from_number(number).map(|value| value.to_string());
  let expected = expected.map(String::from);
  assert_eq!(read, expected, "{number:?} as {}", type_name::<T>());
}

/// A number, written `Kind(value)`, a `NUMERIC` by the hexadecimal digits of its wire form.
macro_rules! number {
  (Numeric($wire:expr)) => {
    Number::Numeric(&hex($wire))
  };
  ($kind:ident($value:expr)) => {
    Number::$kind($value)
  };
}

/// What a type makes of a number: the text of its value, or the error.
macro_rules! reading {
  ($text:literal) => {
    Ok($text)
  };
  ($error:ident) => {
    Err(DbError::$error)
  };
}

/// Checks readings, written `Type: Kind(value) => "text", Kind(value) => Error, ..;`.
macro_rules! assert_readings {
  ($($ty:ty: $($kind:ident($value:expr) => $reading:tt),+;)+) => {$($(
    assert_reads::<$ty>(number!($kind($value)), reading!($reading));
  )+)+};
}

#[test]
fn decimals_read_decimals_alone() {
  assert_readings! {
    Decimal<U2, U2>:
      Int(12) => UnexpectedType,
      Uint(12) => UnexpectedType,
      Numeric("0001 0000 0000 0002 000c") => "12",
      Numeric("0002 0000 4000 0001 0001 1388") => "-1.5",
      Numeric("0002 0000 0000 0003 0001 0032") => Inexact,
      Numeric("0001 0000 0000 0000 0064") => OutOfRange,
      Numeric("0000 0000 c000 0000") => NotANumber,
      Numeric("0000 0000 d000 0020") => Infinity,
      Numeric("0000 0000 f000 0020") => Infinity,
      Numeric("0001 0000 0000 0000") => Malformed,
      Text("12.00") => "12",
      Text("-1.5") => "-1.5",
      Text("1.005") => Inexact,
      Text("100") => OutOfRange,
      Text("NaN") => NotANumber,
      Text("Infinity") => Infinity,
      Text("-Infinity") => Infinity,
      Text("1,5") => Malformed,
      Text("") => Malformed,
      Real(1.5) => UnexpectedType,
      Double(1.5) => UnexpectedType;
    Decimal<U2, U2, u16>:
      Numeric("0002 0000 4000 0001 0001 1388") => Negative,
      Text("-1.5") => Negative;
    Scaled<Decimal<U2, U2>>:
      Int(12) => UnexpectedType,
      Uint(12) => UnexpectedType,
      Numeric("0002 0000 0000 0002 0001 1388") => "1.50",
      Numeric("0002 0000 0000 0005 0001 1388") => "1.50000",
      Numeric("0002 0000 0000 0003 0001 0032") => Inexact,
      Text("1.50") => "1.50",
      Text("1.50000") => "1.50000",
      Text("1.005") => Inexact,
      Real(1.5) => UnexpectedType,
      Double(1.5) => UnexpectedType;
  }
}

#[test]
fn rounded_decimals_read_decimals_and_floats() {
  assert_readings! {
    Rounded<Decimal<U2, U2>, HalfEven>:
      Int(12) => UnexpectedType,
      Uint(12) => UnexpectedType,
      Numeric("0002 0000 0000 0003 0001 0032") => "1",
      Numeric("0002 0000 0000 0003 0001 092e") => "1.24",
      Numeric("0002 0000 0000 0003 0063 26de") => OutOfRange,
      Numeric("0000 0000 c000 0000") => NotANumber,
      Text("1.005") => "1",
      Text("1.235") => "1.24",
      Text("99.995") => OutOfRange,
      Text("NaN") => NotANumber,
      Text("-Infinity") => Infinity,
      Text("1,5") => Malformed,
      // The nearest floats of both sizes are below 2.675.
      Real(2.675) => "2.68",
      Double(2.675) => "2.68",
      Double(99.995) => OutOfRange,
      Double(-1e300) => OutOfRange,
      Real(f32::NAN) => NotANumber,
      Double(f64::NAN) => NotANumber,
      Real(f32::INFINITY) => Infinity,
      Double(f64::NEG_INFINITY) => Infinity;
    Rounded<Decimal<U2, U2>, Up>:
      Real(0.01) => "0.01",
      Double(0.01) => "0.01",
      Double(0.001) => "0.01",
      Text("0.001") => "0.01";
    // Below zero, an unsigned type holds only what rounds to zero.
    Rounded<Decimal<U2, U2, u16>, HalfEven>:
      Numeric("0001 ffff 4000 0003 000a") => "0",
      Numeric("0002 0000 4000 0001 0001 1388") => Negative,
      Text("-0.001") => "0",
      Text("-1.5") => Negative,
      Text("-100") => Negative,
      Double(-0.001) => "0",
      Double(-1.5) => Negative,
      Double(-1e300) => Negative;
    Rounded<Decimal<U2, U2, u16>, Up>:
      Numeric("0001 ffff 4000 0003 000a") => Negative,
      Text("-0.001") => Negative,
      Real(-0.001) => Negative;
    // The scale of the number, or the fraction digits of the type for one that shows no scale or
    // is rounded.
    Rounded<Scaled<Decimal<U2, U2>>, HalfEven>:
      Int(1) => UnexpectedType,
      Uint(1) => UnexpectedType,
      Numeric("0002 0000 0000 0001 0001 1388") => "1.5",
      Numeric("0002 0000 0000 0003 0001 0032") => "1.00",
      Text("1.5") => "1.5",
      Text("1.500") => "1.500",
      Text("1.005") => "1.00",
      Real(1.5) => "1.50",
      Double(1.5) => "1.50",
      Double(f64::NAN) => NotANumber;
  }
}

/// A float reads the nearest value, ties to even, and one beyond its range is an error in every
/// format, also where the conversion would give a NaN or the largest value.
#[test]
fn floats_read_floats_and_integers() {
  assert_readings! {
    f16:
      Int(2049) => "2048",
      Int(2051) => "2052",
      Int(-65519) => "-65500",
      Int(65520) => OutOfRange,
      Uint(7) => "7",
      Uint(u64::MAX) => OutOfRange,
      Numeric("0001 0000 0000 0000 0001") => UnexpectedType,
      Text("1.5") => UnexpectedType,
      Real(0.1) => "0.1",
      Double(0.1) => "0.1",
      // A little above a middle, on which an `f32` in between would put it.
      Double(1.0004882812509095) => "1.001",
      Real(65519.0) => "65500",
      Real(65520.0) => OutOfRange,
      Double(-1e300) => OutOfRange,
      Double(-1e-300) => "-0",
      Real(-0.0) => "-0",
      Real(f32::INFINITY) => "inf",
      Double(f64::NEG_INFINITY) => "-inf",
      Real(f32::NAN) => "NaN",
      Double(f64::NAN) => "NaN";
    bf16:
      // A little above a middle, on which an `f64` in between would put it.
      Int(4_629_700_416_936_869_889) => "4650000000000000000",
      Uint(4_629_700_416_936_869_889) => "4650000000000000000",
      Int(i64::MIN) => "-9220000000000000000",
      Uint(u64::MAX) => "18500000000000000000",
      // The coefficient of 2.5 with eight fraction digits is a number like another.
      Int(250_000_000) => "250000000",
      Double(3.4e38) => OutOfRange;
    // No infinity.
    f8e4m3:
      Int(1000) => OutOfRange,
      Real(464.0) => "450",
      Real(465.0) => OutOfRange,
      Real(f32::INFINITY) => Infinity,
      Double(f64::NEG_INFINITY) => Infinity,
      Double(f64::NAN) => "NaN";
    // No NaN either.
    f6e2m3:
      Int(-8) => OutOfRange,
      Double(7.7) => "7.5",
      Double(7.75) => OutOfRange,
      Real(f32::NAN) => NotANumber,
      Double(f64::INFINITY) => Infinity;
    f4e2m1:
      Int(6) => "6",
      Int(7) => OutOfRange,
      Double(-0.3) => "-0.5";
  }
}

#[test]
fn integers_read_whole_numbers_alone() {
  assert_readings! {
    Uint<U7>:
      Int(5) => "5",
      Int(0) => "0",
      Int(127) => "127",
      Int(128) => OutOfRange,
      Int(-1) => Negative,
      Uint(127) => "127",
      Uint(128) => OutOfRange,
      Uint(u64::MAX) => OutOfRange,
      Numeric("0001 0000 0000 0002 000c") => "12",
      Numeric("0002 0000 0000 0001 0001 1388") => Inexact,
      Numeric("0001 0000 0000 0000 0080") => OutOfRange,
      Numeric("0001 0000 4000 0000 0040") => Negative,
      Numeric("0000 0000 c000 0000") => NotANumber,
      Numeric("0000 0000 d000 0020") => Infinity,
      Text("12") => "12",
      Text("12.00") => "12",
      Text("12.") => "12",
      Text("1.5") => Inexact,
      Text("128") => OutOfRange,
      Text("128.0") => OutOfRange,
      Text("-1") => Negative,
      Text("-0") => Negative,
      Text("NaN") => NotANumber,
      Text("Infinity") => Infinity,
      Text("-Infinity") => Infinity,
      Text("") => Malformed,
      Text(".0") => Malformed,
      Text("1.x") => Malformed,
      Text("1.0.0") => Malformed,
      Text("1e1") => Malformed,
      Real(5.0) => UnexpectedType,
      Double(5.0) => UnexpectedType;
    Int<U7>:
      Int(63) => "63",
      Int(-64) => "-64",
      Int(64) => OutOfRange,
      Int(-65) => OutOfRange,
      Uint(63) => "63",
      Uint(64) => OutOfRange,
      Numeric("0001 0000 4000 0000 0040") => "-64",
      Text("-64.0") => "-64",
      Text("-65") => OutOfRange,
      Real(5.0) => UnexpectedType,
      Double(5.0) => UnexpectedType;
    NonZeroUint<U7>:
      Int(5) => "5",
      Int(0) => Zero,
      Int(-1) => Negative,
      Int(128) => OutOfRange,
      Uint(0) => Zero,
      Numeric("0001 0000 0000 0002 000c") => "12",
      Numeric("0000 0000 0000 0002") => Zero,
      Text("12.00") => "12",
      Text("0") => Zero,
      Text("0.00") => Zero,
      Real(5.0) => UnexpectedType,
      Double(5.0) => UnexpectedType;
    NonZeroInt<U7>:
      Int(-1) => "-1",
      Int(0) => Zero,
      Int(64) => OutOfRange,
      Uint(0) => Zero,
      Numeric("0000 0000 0000 0000") => Zero,
      Text("-1") => "-1",
      Text("0") => Zero,
      Real(5.0) => UnexpectedType,
      Double(5.0) => UnexpectedType;
    Uint<U256>:
      Int(i64::MAX) => "9223372036854775807",
      Int(i64::MIN) => Negative,
      Uint(u64::MAX) => "18446744073709551615";
    Int<U256>:
      Int(i64::MIN) => "-9223372036854775808",
      Uint(u64::MAX) => "18446744073709551615";
    Uint<U0>:
      Int(0) => "0",
      Int(1) => OutOfRange;
    Int<U0>:
      Uint(0) => "0",
      Int(-1) => OutOfRange;
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_read_as_the_inline_ones() {
  use std::boxed::Box;

  use crate::NonZeroOf;

  type Boxed = Decimal<U2, U2, Int<U256, Box<[u64; 4]>>>;
  type BoxedUint = Uint<U256, Box<[u64; 4]>>;

  assert_readings! {
    Boxed:
      Int(12) => UnexpectedType,
      Numeric("0002 0000 4000 0001 0001 1388") => "-1.5",
      Text("-1.5") => "-1.5",
      Text("1.005") => Inexact;
    Rounded<Boxed, HalfEven>:
      Text("-1.235") => "-1.24",
      Text("99.995") => OutOfRange,
      Double(2.675) => "2.68";
    BoxedUint:
      Int(5) => "5",
      Uint(128) => "128",
      Int(-1) => Negative,
      Text("12.00") => "12";
    NonZeroOf<BoxedUint>:
      Int(5) => "5",
      Int(0) => Zero,
      Text("0") => Zero;
  }
}

/// A text can show more fraction digits than the scale of a `Scaled` counts.
#[test]
fn a_scale_has_sixteen_bits() {
  type Scale2 = Scaled<Decimal<U2, U2>>;

  let text = format!("1.5{}", "0".repeat(65_535));
  let number = Number::Text(&text);
  assert_eq!(Scale2::from_number(number), Err(DbError::ScaleTooLarge));
  assert_eq!(
    Rounded::<Scale2, Up>::from_number(number).map(Rounded::into_inner),
    Err(DbError::ScaleTooLarge)
  );
  assert_reads::<Decimal<U2, U2>>(number, Ok("1.5"));
  let number = Number::Text(&text[..text.len() - 1]);
  let read = Scale2::from_number(number).map(|value| value.scale());
  assert_eq!(read, Ok(65_535));
}

/// A float that was written as an amount of two decimals reads as that amount under every policy,
/// though its binary value is beside it.
#[test]
fn amounts_come_back_from_floats() {
  type Amount = Decimal<U2, U2>;

  #[inline(never)]
  fn check<P: RoundingPolicy>() {
    let step = if tier().is_miri() { 997 } else { 1 };
    for cents in (0..10_000).step_by(step) {
      let text = format!("{}.{:02}", cents / 100, cents % 100);
      let amount: Amount = text.parse().expect("an amount");
      for number in [
        Number::Real(text.parse().expect("a float")),
        Number::Double(text.parse().expect("a float")),
      ] {
        let read = Rounded::<Amount, P>::from_number(number).map(Rounded::into_inner);
        assert_eq!(read, Ok(amount), "{number:?}, {:?}", P::MODE);
      }
    }
  }

  check::<Up>();
  check::<Down>();
  check::<Ceiling>();
  check::<Floor>();
  check::<HalfUp>();
  check::<HalfDown>();
  check::<HalfEven>();
  check::<Up05>();
}

/// The decimal whose coefficient `number` is.
fn read_units<T: CoefficientValue>(number: Number<'_>) -> Result<T, DbError> {
  Coefficient::<T>::from_number(number).map(Coefficient::into_inner)
}

/// A decimal that is read as its coefficient.
struct Units<T>(T);

impl<T: CoefficientValue> FromNumber for Units<T> {
  fn from_number(number: Number<'_>) -> Result<Self, DbError> {
    read_units(number).map(Self)
  }
}

impl<T: Display> Display for Units<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.0.fmt(f)
  }
}

#[test]
fn coefficients_read_whole_numbers_without_a_scale() {
  assert_readings! {
    Units<Decimal<U10, U8>>:
      Int(250_000_000) => "2.5",
      Int(-500_000_000) => "-5",
      Int(12) => "0.00000012",
      Int(999_999_999_999_999_999) => "9999999999.99999999",
      Int(1_000_000_000_000_000_000) => OutOfRange,
      Int(i64::MIN) => OutOfRange,
      Uint(250_000_000) => "2.5",
      Uint(u64::MAX) => OutOfRange,
      Numeric("0002 0002 0000 0000 0074 1388") => "116.5",
      Numeric("0001 0000 0000 0000 000c") => "0.00000012",
      Numeric("0001 0000 0000 0008 000c") => UnexpectedType,
      Numeric("0002 0002 0000 0008 0017 0bb8") => UnexpectedType,
      Numeric("0000 0000 0000 0000") => "0",
      Numeric("0000 0000 0000 0008") => UnexpectedType,
      Numeric("0000 0000 c000 0000") => NotANumber,
      Numeric("0000 0000 d000 0020") => Infinity,
      Text("11650000000") => "116.5",
      Text("12.00000000") => UnexpectedType,
      Text("12.") => UnexpectedType,
      Text("2.5") => UnexpectedType,
      Text("1000000000000000000") => OutOfRange,
      Text("12x") => Malformed,
      Text("") => Malformed,
      Text("NaN") => NotANumber,
      Text("-Infinity") => Infinity,
      Real(12.0) => UnexpectedType,
      Double(12.0) => UnexpectedType;
    Units<Decimal<U10, U8, u64>>:
      Int(250_000_000) => "2.5",
      Int(-1) => Negative,
      Numeric("0001 0000 4000 0000 0001") => Negative,
      Text("-1") => Negative;
    Units<Rounded<Decimal<U10, U8>, Up>>:
      Int(250_000_000) => "2.5",
      Text("0.1") => UnexpectedType;
    // 19 and 20 digits, of which an `i64` and a `u64` hold a part.
    Units<Decimal<U11, U8>>:
      Int(i64::MAX) => "92233720368.54775807",
      Int(i64::MIN) => "-92233720368.54775808",
      Uint(u64::MAX) => OutOfRange,
      Numeric("0005 0004 0000 0000 039a 0d2c 0170 1565 16b0") => "92233720368.54775808";
    Units<Decimal<U12, U8>>:
      Uint(u64::MAX) => "184467440737.09551615",
      Text("99999999999999999999") => "999999999999.99999999",
      Text("100000000000000000000") => OutOfRange;
  }
}

/// A minus is negative before a zero too, which the signed integer that reads it does not keep.
#[test]
fn coefficients_of_unsigned_types_refuse_a_minus() {
  assert_readings! {
    Units<Decimal<U10, U8, u64>>:
      Text("-0") => Negative,
      Text("-000") => Negative,
      Text("-5") => Negative,
      Text("-x") => Malformed,
      Text("0") => "0",
      Text("000") => "0";
    Units<Decimal<U0, U308, u1024>>:
      Text("-0") => Negative,
      Text("-000") => Negative,
      Text("-5") => Negative,
      Text("-x") => Malformed,
      Text("0") => "0",
      Text("000") => "0";
    Units<Rounded<Decimal<U10, U8, u64>, Up>>:
      Text("-0") => Negative,
      Text("-000") => Negative,
      Text("-x") => Malformed,
      Text("0") => "0",
      Text("000") => "0";
    Units<Rounded<Decimal<U0, U308, u1024>, Up>>:
      Text("-0") => Negative,
      Text("-000") => Negative,
      Text("-x") => Malformed,
      Text("0") => "0",
      Text("000") => "0";
    Units<Decimal<U10, U8>>:
      Text("-0") => "0",
      Text("-000") => "0";
    Units<Decimal<U31, U8>>:
      Text("-0") => "0",
      Text("-000") => "0";
    Units<Rounded<Decimal<U10, U8>, Up>>:
      Text("-0") => "0";
  }
}

/// The digits on both sides of the 38 that an `i128` holds, and the most that a decimal has.
#[test]
fn long_coefficients() {
  let nines = "9".repeat(308);
  let one = format!("1{}", "0".repeat(308));
  assert_reads::<Units<Decimal<U30, U8>>>(
    Number::Text(&nines[..38]),
    Ok(&format!("{}.99999999", &nines[..30])),
  );
  assert_reads::<Units<Decimal<U30, U8>>>(Number::Text(&one[..39]), Err(DbError::OutOfRange));
  assert_reads::<Units<Decimal<U31, U8>>>(
    Number::Text(&format!("-{}", &nines[..39])),
    Ok(&format!("-{}.99999999", &nines[..31])),
  );
  assert_reads::<Units<Decimal<U31, U8>>>(Number::Text(&one[..40]), Err(DbError::OutOfRange));
  assert_reads::<Units<Decimal<U0, U308, u1024>>>(Number::Text(&nines), Ok(&format!("0.{nines}")));
  assert_reads::<Units<Decimal<U0, U308, u1024>>>(Number::Text(&one), Err(DbError::OutOfRange));
  assert_reads::<Units<Decimal<U0, U308, u1024>>>(Number::Int(-1), Err(DbError::Negative));
}

/// The wire form of the integer `value` as a `NUMERIC` that shows `scale` fraction digits.
fn wire_of(value: i64, scale: u16) -> Vec<u8> {
  let mut groups = Vec::new();
  let mut rest = value.unsigned_abs();
  while rest > 0 {
    groups.insert(0, (rest % 10_000) as u16);
    rest /= 10_000;
  }
  let weight = groups.len().saturating_sub(1) as u16;
  // A server ends with a group that is not zero.
  while groups.last() == Some(&0) {
    groups.pop();
  }
  let sign = if value < 0 { 0x4000 } else { 0 };
  let header = [groups.len() as u16, weight, sign, scale];
  header
    .into_iter()
    .chain(groups)
    .flat_map(u16::to_be_bytes)
    .collect()
}

/// Every coefficient of a type of at most four digits, and those beside them, from each kind of
/// number that holds one, and from none that shows a scale.
#[test]
fn every_coefficient_of_small_types_from_a_server() {
  #[inline(never)]
  fn check<T: CoefficientValue + FixedDecimal>() {
    let limit = 10i64.pow(T::DIGITS);
    for coefficient in -limit..=limit {
      let expected = if coefficient.abs() == limit && (T::SIGNED || coefficient > 0) {
        Err(DbError::OutOfRange)
      } else if coefficient < 0 && !T::SIGNED {
        Err(DbError::Negative)
      } else {
        Ok(of_coefficient::<T>(&BigInt::from(coefficient)))
      };
      let read = read_units::<T>;
      let text = coefficient.to_string();
      assert_eq!(read(Number::Int(coefficient)), expected, "{text}");
      assert_eq!(read(Number::Text(&text)), expected, "{text}");
      assert_eq!(
        read(Number::Numeric(&wire_of(coefficient, 0))),
        expected,
        "{text}"
      );
      if let Ok(unsigned) = u64::try_from(coefficient) {
        assert_eq!(read(Number::Uint(unsigned)), expected, "{text}");
      }
      let scaled = wire_of(coefficient, 2);
      assert_eq!(
        read(Number::Numeric(&scaled)),
        Err(DbError::UnexpectedType),
        "{text}"
      );
      let scaled = format!("{text}.00");
      assert_eq!(
        read(Number::Text(&scaled)),
        Err(DbError::UnexpectedType),
        "{text}"
      );
    }
  }

  check::<Decimal<U1, U0>>();
  check::<Decimal<U0, U2, u8>>();
  if tier().is_miri() {
    return;
  }
  check::<Decimal<U2, U1>>();
  check::<Decimal<U2, U2>>();
  check::<Decimal<U0, U4, u16>>();
  check::<Decimal<U2, U2, u1024>>();
}

#[test]
fn numeric_chunk_carry_and_storage_width() {
  use crate::{layout::Token, width::UintCore};

  fn read<T: UintCore>(bits: u32) -> Option<T> {
    let scale = 10u64.pow(16);
    let chunks = [(scale, scale - 1), (10_000, 1)];
    T::checked_from_chunks(12, chunks.into_iter(), bits, Token::new())
  }

  let value = 1_299_999_999_999_999_990_001u128;
  let bits = value.ilog2() + 1;
  assert_eq!(read::<u128>(bits), Some(value));
  assert_eq!(read::<u128>(bits - 1), None);
  assert_eq!(read::<[u8; 16]>(bits), Some(value.to_le_bytes()));
  assert_eq!(read::<[u8; 16]>(bits - 1), None);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type Heap = std::boxed::Box<[u8; 16]>;
    assert_eq!(*read::<Heap>(bits).unwrap(), value.to_le_bytes());
    assert!(read::<Heap>(bits - 1).is_none());
  }
}

#[test]
fn numeric_group_limit_precedes_trailing_zero_removal() {
  use crate::db::pg_wire::PgNumeric;
  let mut groups = vec![0; 32_769];
  groups[0] = 1;
  let last = PgNumeric::integer(&groups[..32_768], true).unwrap();
  let mut wire = Vec::new();
  last.write_wire(|bytes| wire.extend_from_slice(bytes));
  assert_eq!(wire, hex("0001 7fff 4000 0000 0001"));
  assert_eq!(
    PgNumeric::integer(&groups, false).err(),
    Some(DbError::OutOfRange)
  );
}

#[test]
fn fraction_syntax_precedes_exactness_and_integer_range() {
  assert_readings! {
    Uint<U8>:
      Text("+000255.000") => "255",
      Text("255.") => "255",
      Text("-999.1") => Inexact,
      Text("999x.1") => Inexact,
      Text("999x.1x") => Malformed,
      Text("-0.0") => Negative,
      Text("256x.0") => Malformed,
      Text("256.0") => OutOfRange;
    NonZeroInt<U8>:
      Text("-00.0") => Zero,
      Text("-00.1") => Inexact;
  }
  let mut text = format!("999.1{}", "0".repeat(65_537));
  assert_reads::<Int<U8>>(Number::Text(&text), Err(DbError::Inexact));
  text.push('x');
  assert_reads::<Int<U8>>(Number::Text(&text), Err(DbError::Malformed));
}

#[test]
fn dynamic_decimal_from_number_and_mysql_format() {
  use crate::{DynamicDecimal, typenum::U18};

  type D18 = DynamicDecimal<U18, i64>;
  type U18Dec = DynamicDecimal<U18, u64>;

  // Binary NUMERIC golden bytes for `12.3400` preserve trailing zeros and scale.
  let wire = hex("0002 0000 0000 0004 000c 0d48");
  let v = D18::from_number(Number::Numeric(&wire)).unwrap();
  assert_eq!(v.into_parts(), (123_400, 4));

  // Text form preserves trailing zeros and scale; NaN/Inf/Int/Real/Double refused.
  assert_eq!(
    D18::from_number(Number::Text("1.50")).unwrap().into_parts(),
    (150, 2)
  );
  assert_eq!(
    D18::from_number(Number::Text("NaN")),
    Err(DbError::NotANumber)
  );
  assert_eq!(
    D18::from_number(Number::Text("-Infinity")),
    Err(DbError::Infinity)
  );
  assert_eq!(
    D18::from_number(Number::Int(1)),
    Err(DbError::UnexpectedType)
  );
  assert_eq!(
    D18::from_number(Number::Real(1.5)),
    Err(DbError::UnexpectedType)
  );
  assert_eq!(
    D18::from_number(Number::Double(1.5)),
    Err(DbError::UnexpectedType)
  );
  assert_eq!(
    U18Dec::from_number(Number::Text("-1.5")),
    Err(DbError::Negative)
  );

  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "sqlx-mysql"
  ))]
  {
    use crate::{VariableScale, db::pg_numeric::dynamic::check_mysql_dynamic, typenum::U65};

    fn format_mysql<T: VariableScale>(value: &T) -> Result<String, DbError> {
      check_mysql_dynamic(value)?;
      Ok(value.to_string())
    }

    assert_eq!(
      format_mysql(&D18::parse("1.50").unwrap()).as_deref(),
      Ok("1.50")
    );
    assert_eq!(
      format_mysql(&D18::parse("-0.005").unwrap()).as_deref(),
      Ok("-0.005")
    );
    assert_eq!(
      format_mysql(&D18::from_parts(0, 2).unwrap()).as_deref(),
      Ok("0.00")
    );
    assert_eq!(
      format_mysql(&D18::parse("1e3").unwrap()),
      Err(DbError::Scale)
    );
    assert_eq!(
      format_mysql(&D18::from_parts(1, 31).unwrap()),
      Err(DbError::ScaleTooLarge)
    );

    type D65 = DynamicDecimal<U65, Int<U256>>;
    let max_text = format!("-{}.{}", "9".repeat(35), "9".repeat(30));
    assert_eq!(max_text.len(), 67);
    let max_mysql = D65::parse(&max_text).unwrap();
    assert_eq!(format_mysql(&max_mysql).as_deref(), Ok(max_text.as_str()));
    #[cfg(feature = "sqlx-mysql")]
    {
      use ::sqlx::{Encode, MySql, encode::IsNull};

      let mut encoded = Vec::new();
      let mut expected = Vec::new();
      assert!(matches!(
        <D65 as Encode<'_, MySql>>::encode_by_ref(&max_mysql, &mut encoded).unwrap(),
        IsNull::No
      ));
      assert!(matches!(
        <&str as Encode<'_, MySql>>::encode(max_text.as_str(), &mut expected).unwrap(),
        IsNull::No
      ));
      assert_eq!(encoded, expected);
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      use crate::{GrowableDecimal, typenum::U4096};
      let big = GrowableDecimal::<U4096>::parse(&"9".repeat(66)).unwrap();
      assert_eq!(format_mysql(&big), Err(DbError::OutOfRange));

      let nines = "9".repeat(65);
      let fits = GrowableDecimal::<U4096>::parse(&nines).unwrap();
      assert_eq!(format_mysql(&fits).as_deref(), Ok(nines.as_str()));

      // 2^256, of five words.
      let wide = GrowableDecimal::<U4096>::from_le_words(&[0, 0, 0, 0, 1], false, 0).unwrap();
      assert_eq!(format_mysql(&wide), Err(DbError::OutOfRange));
    }
  }
}

#[test]
fn dynamic_decimal_long_text_mariadb_scale_and_huge_numeric_header() {
  use crate::{DynamicDecimal, aliases::D76, typenum::U18};

  type D18 = DynamicDecimal<U18, i64>;
  type U18Dec = DynamicDecimal<U18, u64>;

  // PostgreSQL `raw_sql` text forms above `parse`'s byte ceiling.
  let tiny_5000 = format!("0.{}1", "0".repeat(4_999));
  let plus_5000 = format!("+0.{}1", "0".repeat(4_999));
  let neg_16383 = format!("-0.{}1", "0".repeat(16_382));
  let zero_16383 = format!("0.{}", "0".repeat(16_383));
  let neg_zero_5000 = format!("-0.{}", "0".repeat(5_000));
  let big_int_5000 = format!("1{}", "0".repeat(4_999));
  let bad_long = format!("0.{}x", "0".repeat(5_000));

  assert_eq!(
    D18::from_number(Number::Text(&tiny_5000))
      .unwrap()
      .into_parts(),
    (1, 5_000)
  );
  assert_eq!(
    D18::from_number(Number::Text(&plus_5000))
      .unwrap()
      .into_parts(),
    (1, 5_000)
  );
  assert_eq!(
    D18::from_number(Number::Text(&neg_16383))
      .unwrap()
      .into_parts(),
    (-1, 16_383)
  );
  assert_eq!(
    D18::from_number(Number::Text(&zero_16383))
      .unwrap()
      .into_parts(),
    (0, 16_383)
  );
  assert_eq!(
    D18::from_number(Number::Text(&neg_zero_5000))
      .unwrap()
      .into_parts(),
    (0, 5_000)
  );
  assert_eq!(
    U18Dec::from_number(Number::Text(&neg_zero_5000)),
    Err(DbError::Negative)
  );
  assert_eq!(
    D18::from_number(Number::Text(&big_int_5000)),
    Err(DbError::OutOfRange)
  );
  assert_eq!(
    D18::from_number(Number::Text(&bad_long)),
    Err(DbError::Malformed)
  );

  // MariaDB text with 38 fraction digits reads in `D76` (the `0..=30` limit is for writing alone).
  let mariadb_38 = format!("123.{}1", "0".repeat(37));
  let read_38 = D76::from_number(Number::Text(&mariadb_38)).unwrap();
  assert_eq!(read_38.scale(), 38);
  assert_eq!(read_38.to_string(), mariadb_38);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use crate::{
      GrowableDecimal,
      typenum::{U100, U4096},
    };

    type Grow100 = GrowableDecimal<U100>;
    type Grow4096 = GrowableDecimal<U4096>;

    let g_tiny = Grow100::from_number(Number::Text(&tiny_5000)).unwrap();
    assert_eq!(g_tiny.scale(), 5_000);
    assert_eq!(g_tiny.to_string(), "1e-5000");

    let g_neg = Grow100::from_number(Number::Text(&neg_16383)).unwrap();
    assert_eq!(g_neg.scale(), 16_383);
    assert_eq!(g_neg.to_string(), "-1e-16383");

    let g_zero = Grow100::from_number(Number::Text(&zero_16383)).unwrap();
    assert_eq!(g_zero.scale(), 16_383);
    assert_eq!(g_zero.to_string(), "0e-16383");

    assert_eq!(
      Grow100::from_number(Number::Text(&big_int_5000)),
      Err(DbError::OutOfRange)
    );

    // Ten wire bytes promising 131,069 digits (`weight = 0x7FFF`, `first = 1`, `dscale = 0`).
    let huge = hex("0001 7FFF 0000 0000 0001");
    assert_eq!(
      Grow4096::from_number(Number::Numeric(&huge)),
      Err(DbError::OutOfRange)
    );
  }
}

#[test]
fn long_texts_read_as_their_short_forms() {
  use crate::{
    DynamicDecimal, DynamicDecimalError, VariableScale,
    typenum::{U18, U76},
  };

  /// `holds` is the most digits that a `T` holds.
  #[inline(never)]
  fn assert_long_texts<T: VariableScale + FromNumber>(holds: usize) {
    for digits in [
      String::new(),
      "7".to_string(),
      "9".repeat(holds),
      "9".repeat(holds + 1),
    ] {
      for sign in ["", "+", "-"] {
        let long = format!("{sign}0.{}{digits}", "0".repeat(5_000));
        let coefficient = if digits.is_empty() { "0" } else { &digits };
        let short = format!("{sign}{coefficient}e-{}", 5_000 + digits.len());
        let expected = match T::parse(&short) {
          Ok(value) => Ok((value.to_string(), value.scale())),
          Err(DynamicDecimalError::OutOfRange) => Err(DbError::OutOfRange),
          Err(DynamicDecimalError::Negative) => Err(DbError::Negative),
          Err(err) => panic!("{short}: {err:?}"),
        };
        let read = T::from_number(Number::Text(&long));
        let read = read.map(|value| (value.to_string(), value.scale()));
        assert_eq!(read, expected, "{sign}{digits} as {}", type_name::<T>());
      }
    }
  }

  assert_long_texts::<DynamicDecimal<U18, i64>>(18);
  assert_long_texts::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(76);
  assert_long_texts::<DynamicDecimal<U308, u1024>>(308);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::{boxed::Box, rc::Rc};

    use crate::{GrowableDecimal, typenum::U400};

    assert_long_texts::<DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>>(76);
    assert_long_texts::<DynamicDecimal<U76, Uint<U256, Rc<[u64; 4]>>>>(76);
    assert_long_texts::<GrowableDecimal<U400>>(400);
    // More digits than a fixed storage holds.
    assert_long_texts::<GrowableDecimal<U400>>(309);
  }
}
