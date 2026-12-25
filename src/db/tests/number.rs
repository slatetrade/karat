//! What each type makes of each kind of number that a server sends, as literals; and every amount
//! of two decimals as a float, under every policy.

use core::{any::type_name, fmt::Display};
use std::{
  format,
  string::{String, ToString},
};

use typenum::{U0, U2, U7, U256};

use super::hex;
use crate::{
  Ceiling, Decimal, Down, Floor, HalfDown, HalfEven, HalfUp, Int, NonZeroInt, NonZeroUint, Rounded,
  RoundingPolicy, Scaled, Uint, Up, Up05,
  bigint::tier,
  db::{
    DbError,
    number::{FromNumber, Number},
  },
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
