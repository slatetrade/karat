//! The reader of a decimal's text for every storage, strict and with each rounding mode: numbers of
//! many digits, at a tie and just beside one, against exact integers in `num-bigint`; and the
//! spellings and the errors as literals.
//!
//! Each type checks in a function of its own, whose frame holds the values of that type alone, as
//! the tests of the operators do.

use core::iter;
use std::{format, string::String, vec, vec::Vec};

use num_bigint::{BigInt, Sign};
use typenum::{U0, U1, U2, U4, U8, U9, U10, U18, U19, U38, U58, U77, U154, U289, U308};

use super::super::parse::read;
use crate::{
  Decimal, InlineStorage, Layout, ParseErrorKind, RoundingMode,
  bigint::{self, MODES, Value, floats::Words, tier},
  i256, i1024, u256, u512, u1024,
};

/// What a text reads as: the coefficient, the scale of the text and whether the decimal is the
/// number of the text, or why it does not read.
type Reading<C> = Result<(C, Option<u16>, bool), ParseErrorKind>;

/// Strict reading, and reading with each mode.
fn every_mode() -> impl Iterator<Item = Option<RoundingMode>> {
  iter::once(None).chain(MODES.map(Some))
}

/// What [`read`] makes of `text` for the storage `R`.
fn read_big<I, F, R>(text: &str, mode: Option<RoundingMode>) -> Reading<BigInt>
where
  R: Value + InlineStorage,
  (I, F): Layout<R>,
{
  match read::<I, F, R>(text.as_bytes(), mode) {
    Ok((value, scale, exact)) => Ok((value.repr.to_big(), scale, exact)),
    Err(error) => Err(error.kind()),
  }
}

/// The definition: the number with the digits `integral` before its point and `fraction` after it,
/// negated if `negative`, times `10^F`, rounded to an integer.
fn expected<I, F, R>(
  negative: bool,
  integral: &str,
  fraction: &str,
  mode: Option<RoundingMode>,
) -> Reading<BigInt>
where
  R: Value + InlineStorage,
  (I, F): Layout<R>,
{
  let digits: BigInt = format!("{integral}{fraction}").parse().expect("digits");
  let number = digits * bigint::pow10(Decimal::<I, F, R>::FRACTION);
  let number = if negative { -number } else { number };
  let unit = bigint::pow10(fraction.len() as u32);
  let exact = (&number % &unit).sign() == Sign::NoSign;
  // Without a mode, a number beyond the range is reported before one with too many digits.
  let coefficient = bigint::round(&number, &unit, mode.unwrap_or(RoundingMode::Down));
  let zero = coefficient.sign() == Sign::NoSign;
  if negative && !R::SIGNED && (mode.is_none() || !zero) {
    Err(ParseErrorKind::Negative)
  } else if *coefficient.magnitude() >= *bigint::pow10(Decimal::<I, F, R>::DIGITS).magnitude() {
    Err(ParseErrorKind::OutOfRange)
  } else if mode.is_none() && !exact {
    Err(ParseErrorKind::Inexact)
  } else {
    let scale = exact.then_some(fraction.len() as u16);
    Ok((coefficient, scale, exact))
  }
}

/// The spellings of the number with the digits `integral` before its point and `fraction` after it:
/// as they are, with separators, and with an exponent and the point after all digits, before all of
/// them and before the last one. The scale of each is the number of digits in `fraction`.
fn spellings(integral: &str, fraction: &str) -> [String; 5] {
  let separated = |digits: &str| {
    let digits: Vec<String> = digits.chars().map(String::from).collect();
    digits.join("_")
  };
  let digits = format!("{integral}{fraction}");
  let (start, last) = digits.split_at(digits.len() - 1);
  [
    format!("{integral}.{fraction}"),
    format!("{}.{}", separated(integral), separated(fraction)),
    format!("{digits}e-{}", fraction.len()),
    format!(".{digits}E{}", integral.len()),
    format!("{start}.{last}e{}", 1 - fraction.len() as i64),
  ]
}

/// Checks numbers whose digits up to the last one of the type are zeros, nines, the first ones
/// beyond the range, and random ones that end in each digit, followed by digits that round to
/// either side and by ties.
#[inline(never)]
fn check<I, F, R>()
where
  R: Value + InlineStorage,
  (I, F): Layout<R>,
{
  let digits = Decimal::<I, F, R>::DIGITS as usize;
  let zeros = "0".repeat(digits);
  let mut kept = vec![zeros.clone(), "9".repeat(digits), format!("1{zeros}")];
  let mut words = Words::new(digits as u64);
  for last in '0'..='9' {
    let mut number: String = (1..digits)
      .map(|_| char::from(b'0' + (words.next() % 10) as u8))
      .collect();
    number.push(last);
    kept.push(number);
  }
  let mut below = vec!["", "5", "49", "00009"];
  if !tier().is_miri() {
    below.extend([
      "0",
      "000",
      "50",
      "51",
      "99999999999999999999",
      "5000000000000000000000000000001",
      "4999999999999999999999999999999",
    ]);
  }
  for number in &kept {
    let (integral, places) = number.split_at(number.len() - Decimal::<I, F, R>::FRACTION as usize);
    for below in &below {
      let fraction = format!("{places}{below}");
      let texts = spellings(integral, &fraction);
      for mode in every_mode() {
        let positive = expected::<I, F, R>(false, integral, &fraction, mode);
        let negative = expected::<I, F, R>(true, integral, &fraction, mode);
        for text in &texts {
          assert_eq!(
            read_big::<I, F, R>(text, mode),
            positive,
            "{text}, {mode:?}"
          );
          let text = format!("-{text}");
          assert_eq!(
            read_big::<I, F, R>(&text, mode),
            negative,
            "{text}, {mode:?}"
          );
        }
      }
    }
  }
}

macro_rules! check {
  ($($repr:ident: ($integral:ident, $fraction:ident)),+ $(,)?) => {
    $(check::<$integral, $fraction, $repr>();)+
  };
}

/// Native and wide storages, signed and unsigned, most of them at their digit limit, with and
/// without integral digits, and up to the 308 digits of the widest type.
#[test]
fn numbers_round_once_in_every_storage() {
  check!(i8: (U1, U1), u8: (U0, U2));
  if tier().is_miri() {
    return;
  }
  check!(
    i16: (U4, U0),
    i64: (U10, U8),
    u64: (U10, U9),
    i128: (U19, U19),
    u128: (U38, U0),
    i256: (U58, U18),
    u256: (U0, U77),
    u512: (U154, U0),
    i1024: (U289, U18),
    u1024: (U0, U308),
    u1024: (U308, U0),
  );
}

/// Asserts what `text` reads as with two integral and two fraction digits, over a signed and over
/// an unsigned storage.
#[track_caller]
fn assert_reads(
  text: &str,
  mode: Option<RoundingMode>,
  signed: Reading<i32>,
  unsigned: Reading<i32>,
) {
  let big = |reading: Reading<i32>| {
    reading.map(|(coefficient, scale, exact)| (BigInt::from(coefficient), scale, exact))
  };
  assert_eq!(
    read_big::<U2, U2, i16>(text, mode),
    big(signed),
    "{text}, {mode:?}"
  );
  assert_eq!(
    read_big::<U2, U2, u16>(text, mode),
    big(unsigned),
    "{text}, {mode:?}, unsigned"
  );
}

#[test]
fn literals_with_and_without_a_mode() {
  use ParseErrorKind::{Empty, Inexact, InvalidSyntax, Negative, NotFinite, OutOfRange};
  use RoundingMode::{Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up, Up05};

  // A number that the type holds, and a rounded one.
  let held = |coefficient: i32, scale: u16| Ok((coefficient, Some(scale), true));
  let rounded = |coefficient: i32| Ok((coefficient, None, false));

  for (text, reading) in [
    ("1.05", held(105, 2)),
    ("1.50000", held(150, 5)),
    ("1e1", held(1000, 0)),
    ("1.005", Err(Inexact)),
    ("5e-3", Err(Inexact)),
    ("1e-3000000000", Err(Inexact)),
    ("12.345e1", Err(OutOfRange)),
  ] {
    assert_reads(text, None, reading, reading);
  }
  for (text, mode, reading) in [
    ("1.05", Up05, held(105, 2)),
    ("1.50000", Up, held(150, 5)),
    ("1e1", Up, held(1000, 0)),
    ("1.005", HalfUp, rounded(101)),
    ("1.005", HalfDown, rounded(100)),
    ("1.005", HalfEven, rounded(100)),
    ("1.005", Up05, rounded(101)),
    ("1.015", HalfEven, rounded(102)),
    ("1.015", Up05, rounded(101)),
    (
      "1.0050000000000000000000000000000000000001",
      HalfDown,
      rounded(101),
    ),
    (
      "1.0050000000000000000000000000000000000001",
      HalfEven,
      rounded(101),
    ),
    (
      "1.0049999999999999999999999999999999999999",
      HalfUp,
      rounded(100),
    ),
    ("5e-3", HalfUp, rounded(1)),
    ("5e-3", HalfEven, rounded(0)),
    (".5e-2", HalfUp, rounded(1)),
    ("0.000_9", HalfUp, rounded(0)),
    ("0.000_9", Up, rounded(1)),
    ("1_0.0_0_5", Up, rounded(1001)),
    ("1_0.0_0_5", Down, rounded(1000)),
    ("1234.5e-2", HalfDown, rounded(1234)),
    ("1234.5e-2", HalfUp, rounded(1235)),
    ("1234.5e-3", HalfUp, rounded(123)),
    ("1234.5e-3", Up, rounded(124)),
    ("99.99499", HalfUp, rounded(9999)),
    ("99.99499", Up, Err(OutOfRange)),
    ("99.995", Down, rounded(9999)),
    ("99.995", HalfUp, Err(OutOfRange)),
    // More than `2^31` places below the point.
    ("1e-3000000000", Up, rounded(1)),
    ("1e-3000000000", HalfUp, rounded(0)),
    ("1e-3000000000", Up05, rounded(1)),
    ("0e-3000000000", Up, Ok((0, None, true))),
  ] {
    assert_reads(text, Some(mode), reading, reading);
  }

  // Below zero, an unsigned storage holds nothing. With a mode it holds what rounds to zero.
  for (text, mode, signed, unsigned) in [
    ("-1.051", Some(Up05), rounded(-106), Err(Negative)),
    ("-1.051", Some(Ceiling), rounded(-105), Err(Negative)),
    ("-1.051", Some(Floor), rounded(-106), Err(Negative)),
    ("-0.001", None, Err(Inexact), Err(Negative)),
    ("-0.001", Some(HalfEven), rounded(0), rounded(0)),
    ("-0.001", Some(Up), rounded(-1), Err(Negative)),
    ("-0.000", None, held(0, 3), Err(Negative)),
    ("-0.000", Some(Up), held(0, 3), held(0, 3)),
    ("-99.995", Some(HalfUp), Err(OutOfRange), Err(Negative)),
    ("-100", None, Err(OutOfRange), Err(Negative)),
    ("-100", Some(Down), Err(OutOfRange), Err(Negative)),
  ] {
    assert_reads(text, mode, signed, unsigned);
  }

  // A scale above 65535 is no scale of a `Scaled`.
  let long = format!("1.{}", "0".repeat(65_536));
  for mode in every_mode() {
    for (text, kind) in [
      ("", Empty),
      ("+", InvalidSyntax),
      (".", InvalidSyntax),
      ("1.005x", InvalidSyntax),
      ("1..005", InvalidSyntax),
      ("0x1", InvalidSyntax),
      ("NaN", NotFinite),
      ("-snan1", NotFinite),
      ("-Infinity", NotFinite),
      ("100", OutOfRange),
      ("1e2", OutOfRange),
    ] {
      assert_reads(text, mode, Err(kind), Err(kind));
    }
    assert_reads(&long, mode, Ok((100, None, true)), Ok((100, None, true)));
    assert_reads(
      &long[..65_537],
      mode,
      Ok((100, Some(65_535), true)),
      Ok((100, Some(65_535), true)),
    );
  }
}
