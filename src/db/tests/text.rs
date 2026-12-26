//! The texts of [`CanonicalText`]: the spellings that do not read; every short text, by counting;
//! every storage, against the definition of the text; the longest text; and the flags of the
//! format.

use core::{
  fmt::Debug,
  str::{self, FromStr},
};
use std::{
  collections::BTreeSet,
  format,
  string::{String, ToString},
};

use num_bigint::{BigInt, Sign};
use typenum::{
  U0, U1, U2, U4, U7, U8, U12, U18, U60, U63, U64, U65, U128, U256, U307, U308, U1024,
};

use super::{
  Check, check_all_integers, check_decimals, check_heap_storages, of_coefficient, samples,
};
use crate::{
  Decimal, FixedDecimal, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded, Saturating, Uint,
  Wrapping,
  bigint::{self, tier},
  db::{CanonicalText, DbError, OrderedValue, TextValue, text::decimal_digits},
  u320, u1024,
};

/// Asserts that `value` writes `text`, and that `text` reads as `value`.
#[inline(never)]
#[track_caller]
fn assert_text<T>(value: T, text: &str)
where
  T: TextValue + PartialEq + Debug,
{
  let stored = CanonicalText(value);
  assert_eq!(stored.to_string(), text);
  assert_eq!(text.parse(), Ok(stored));
}

/// Asserts that `text` does not read as a `T`, with `error`.
#[inline(never)]
#[track_caller]
fn assert_refused<T>(text: &str, error: DbError)
where
  T: TextValue + PartialEq + Debug,
{
  assert_eq!(text.parse::<CanonicalText<T>>(), Err(error), "{text:?}");
}

/// Checks texts that do not read, written `Type: Error text .., ..;`.
macro_rules! assert_refusals {
  ($($ty:ty: $($error:ident $($text:literal)+),+;)+) => {$($($(
    assert_refused::<$ty>($text, DbError::$error);
  )+)+)+};
}

#[test]
fn other_texts_do_not_read() {
  assert_refusals! {
    Decimal<U12, U8>:
      NotCanonical "1.50" "+1.5" "01.5" "1." ".5" "1.5e0" "15e-1" "1_0" "0.0" "00" "-0" "-0.0"
        "-1.50",
      Malformed "" " " "1 " " 1" "1,5" "+" "-" "." "1e" "--1" "0x10" "1.2.3",
      NotANumber "NaN" "-nan" "sNaN1",
      Infinity "inf" "+inf" "-Infinity",
      OutOfRange "1000000000000" "-1000000000000" "1e999",
      Inexact "0.000000001" "-1.000000001";
    Decimal<U12, U8, u128>:
      NotCanonical "1.50" "+1.5",
      Negative "-1" "-0" "-0.0",
      OutOfRange "1000000000000",
      Inexact "0.000000001";
    Int<U7>:
      NotCanonical "+1" "01" "00" "-0" "-01",
      Malformed "" "-" " 1" "1 " "1.0" "1e0" "1_0" "NaN" "-+1" "1000x",
      OutOfRange "64" "-65" "1000";
    Uint<U7>:
      NotCanonical "+1" "01",
      Negative "-1" "-0" "-1000",
      Malformed "1.0" "1000x",
      OutOfRange "128";
    NonZeroInt<U7>:
      Zero "0" "-0",
      NotCanonical "+1",
      OutOfRange "64" "-65";
    NonZeroUint<U7>:
      Zero "0" "00",
      Negative "-1",
      OutOfRange "128",
      Malformed "x";
    Uint<U256>:
      OutOfRange "115792089237316195423570985008687907853269984665640564039457584007913129639936",
      NotCanonical
        "0115792089237316195423570985008687907853269984665640564039457584007913129639935",
      Malformed "100000000000000000000000000000000000000000000000000000000000000000000000000000x",
      Negative "-1";
    Int<U256>:
      OutOfRange "57896044618658097711785492504343953926634992332820282019728792003956564819968"
        "-57896044618658097711785492504343953926634992332820282019728792003956564819969",
      NotCanonical "-00";
  }
}

/// A wrapper has the text of the value in it, and reading applies no policy to it.
#[test]
fn wrappers_have_the_text_of_their_value() {
  type Price = Rounded<Decimal<U12, U8>, HalfEven>;

  let price: Price = "1.50".parse().expect("a price");
  assert_text(price, "1.5");
  assert_text(Wrapping(Uint::<U7>::new(5)), "5");
  assert_text(Saturating(Int::<U7>::new(-64)), "-64");
  assert_refusals! {
    Price:
      Inexact "1.000000005",
      NotCanonical "1.50";
    Wrapping<Uint<U7>>:
      OutOfRange "128",
      Negative "-1";
    Saturating<Int<U7>>:
      OutOfRange "64" "-65";
  }

  assert_eq!(CanonicalText::<Price>::MAX_LEN, 22);
  assert_eq!(CanonicalText::<Wrapping<Uint<U7>>>::MAX_LEN, 3);
  assert_eq!(Price::from(CanonicalText(price)), price);
  let count = Wrapping(Uint::<U7>::new(5));
  assert_eq!(<Wrapping<Uint<U7>>>::from(CanonicalText(count)), count);
  let level = Saturating(Int::<U7>::new(-5));
  assert_eq!(<Saturating<Int<U7>>>::from(CanonicalText(level)), level);
}

/// Reads every text of up to four symbols, of which a number has fourteen: those that read are the
/// ones of `texts` that are short enough, and each writes itself.
#[inline(never)]
fn read_every_text<T>(texts: impl Iterator<Item = String>)
where
  T: TextValue + PartialEq + Debug,
{
  let longest = if tier().is_miri() { 2 } else { 4 };
  let texts: BTreeSet<String> = texts.filter(|text| text.len() <= longest).collect();
  let mut read = BTreeSet::new();
  for symbols in bigint::digit_sequences(b"0123456789.-+e_ n", longest) {
    let text = str::from_utf8(&symbols).expect("ASCII");
    if let Ok(stored) = text.parse::<CanonicalText<T>>() {
      assert_eq!(stored.to_string(), text);
      read.insert(stored.to_string());
    }
  }
  assert_eq!(read, texts);
}

#[test]
fn every_short_text_is_counted() {
  let tenths = |n: i32| {
    let sign = if n < 0 { "-" } else { "" };
    let magnitude = n.unsigned_abs();
    let (whole, frac) = (magnitude / 10, magnitude % 10);
    if frac == 0 {
      format!("{sign}{whole}")
    } else {
      format!("{sign}{whole}.{frac}")
    }
  };
  read_every_text::<Decimal<U1, U1>>((-99..=99).map(tenths));
  read_every_text::<Decimal<U1, U1, u8>>((0..=99).map(tenths));
  read_every_text::<Int<U7>>((-64i8..=63).map(|n| n.to_string()));
  read_every_text::<Uint<U7>>((0u8..=127).map(|n| n.to_string()));
  read_every_text::<NonZeroInt<U7>>((-64i8..=63).filter(|&n| n != 0).map(|n| n.to_string()));
  read_every_text::<NonZeroUint<U7>>((1u8..=127).map(|n| n.to_string()));
}

/// The canonical text of a decimal of `fraction` fraction digits whose coefficient is
/// `coefficient`, by the definition: the integral digits, one at least, and the fraction digits up
/// to the last one that is not zero, after a point.
fn decimal_text(coefficient: &BigInt, fraction: u32) -> String {
  let fraction = fraction as usize;
  let mut digits = coefficient.magnitude().to_string();
  while digits.len() <= fraction {
    digits.insert(0, '0');
  }
  let (integral, places) = digits.split_at(digits.len() - fraction);
  let sign = match coefficient.sign() {
    Sign::Minus => "-",
    _ => "",
  };
  match places.trim_end_matches('0') {
    "" => format!("{sign}{integral}"),
    places => format!("{sign}{integral}.{places}"),
  }
}

/// `text` with a zero before its first digit.
fn padded(text: &str) -> String {
  match text.strip_prefix('-') {
    Some(digits) => format!("-0{digits}"),
    None => format!("0{text}"),
  }
}

/// Checks [`CanonicalText`] against its definition over `num-bigint`.
struct Texts;

impl Check for Texts {
  #[inline(never)]
  fn decimal<T: OrderedValue + TextValue + FixedDecimal>() {
    let limit = bigint::pow10(T::DIGITS);
    let max = &limit - 1u8;
    let min = if T::SIGNED { -&max } else { BigInt::ZERO };
    let mut longest = 0;
    for coefficient in samples(&min, &max) {
      let text = decimal_text(&coefficient, T::FRACTION);
      assert_text::<T>(of_coefficient(&coefficient), &text);
      assert_refused::<T>(&padded(&text), DbError::NotCanonical);
      let zero = if text.contains('.') { "0" } else { ".0" };
      assert_refused::<T>(&format!("{text}{zero}"), DbError::NotCanonical);
      longest = longest.max(text.len());
    }
    assert_eq!(CanonicalText::<T>::MAX_LEN, longest);
    let below = if T::SIGNED {
      DbError::OutOfRange
    } else {
      DbError::Negative
    };
    assert_refused::<T>(&decimal_text(&limit, T::FRACTION), DbError::OutOfRange);
    assert_refused::<T>(&decimal_text(&-limit, T::FRACTION), below);
  }

  #[inline(never)]
  fn integer<T>(bits: u32, signed: bool, nonzero: bool)
  where
    T: OrderedValue + TextValue + FromStr<Err: Debug> + PartialEq + Debug,
  {
    let min = bigint::min(bits, signed);
    let max = bigint::max(bits, signed);
    let mut longest = 0;
    for value in samples(&min, &max) {
      let text = value.to_string();
      if nonzero && value == BigInt::ZERO {
        assert_refused::<T>(&text, DbError::Zero);
        assert_refused::<T>(&padded(&text), DbError::Zero);
      } else {
        let parsed: T = text.parse().expect("a value of the type");
        assert_text::<T>(parsed, &text);
        assert_refused::<T>(&padded(&text), DbError::NotCanonical);
        longest = longest.max(text.len());
      }
    }
    assert_eq!(CanonicalText::<T>::MAX_LEN, longest);
    let below = if signed {
      DbError::OutOfRange
    } else {
      DbError::Negative
    };
    assert_refused::<T>(&(&max + 1u8).to_string(), DbError::OutOfRange);
    assert_refused::<T>(&(&min - 1u8).to_string(), below);
  }
}

#[test]
fn decimals_of_every_storage() {
  check_decimals::<Texts>();
}

#[test]
fn integers_of_every_storage() {
  check_all_integers::<Texts>();
}

#[test]
fn heap_storages() {
  check_heap_storages::<Texts>();
}

#[test]
fn max_len_has_the_exact_values() {
  assert_eq!(CanonicalText::<Decimal<U12, U8>>::MAX_LEN, 22);
  assert_eq!(CanonicalText::<Decimal<U12, U8, u128>>::MAX_LEN, 21);
  assert_eq!(CanonicalText::<Decimal<U1, U0>>::MAX_LEN, 2);
  assert_eq!(CanonicalText::<Decimal<U2, U0, u8>>::MAX_LEN, 2);
  assert_eq!(CanonicalText::<Decimal<U0, U1>>::MAX_LEN, 4);
  assert_eq!(CanonicalText::<Decimal<U0, U2, u8>>::MAX_LEN, 4);
  assert_eq!(CanonicalText::<Decimal<U1, U1>>::MAX_LEN, 4);
  assert_eq!(CanonicalText::<Decimal<U60, U18, u320>>::MAX_LEN, 79);
  assert_eq!(CanonicalText::<Decimal<U0, U307>>::MAX_LEN, 310);
  assert_eq!(CanonicalText::<Decimal<U307, U0>>::MAX_LEN, 308);
  assert_eq!(CanonicalText::<Decimal<U0, U308, u1024>>::MAX_LEN, 310);
  assert_eq!(CanonicalText::<Decimal<U308, U0, u1024>>::MAX_LEN, 308);

  assert_eq!(CanonicalText::<Uint<U0>>::MAX_LEN, 1);
  assert_eq!(CanonicalText::<Int<U0>>::MAX_LEN, 1);
  assert_eq!(CanonicalText::<Uint<U1>>::MAX_LEN, 1);
  assert_eq!(CanonicalText::<Int<U1>>::MAX_LEN, 2);
  assert_eq!(CanonicalText::<Uint<U4>>::MAX_LEN, 2);
  assert_eq!(CanonicalText::<Int<U4>>::MAX_LEN, 2);
  assert_eq!(CanonicalText::<Uint<U7>>::MAX_LEN, 3);
  assert_eq!(CanonicalText::<Int<U7>>::MAX_LEN, 3);
  assert_eq!(CanonicalText::<Uint<U8>>::MAX_LEN, 3);
  assert_eq!(CanonicalText::<Int<U8>>::MAX_LEN, 4);
  assert_eq!(CanonicalText::<Uint<U63>>::MAX_LEN, 19);
  assert_eq!(CanonicalText::<Int<U63>>::MAX_LEN, 20);
  assert_eq!(CanonicalText::<Uint<U64>>::MAX_LEN, 20);
  assert_eq!(CanonicalText::<Int<U64>>::MAX_LEN, 20);
  assert_eq!(CanonicalText::<Uint<U65>>::MAX_LEN, 20);
  assert_eq!(CanonicalText::<Int<U65>>::MAX_LEN, 21);
  assert_eq!(CanonicalText::<Uint<U128>>::MAX_LEN, 39);
  assert_eq!(CanonicalText::<Int<U128>>::MAX_LEN, 40);
  assert_eq!(CanonicalText::<Uint<U256>>::MAX_LEN, 78);
  assert_eq!(CanonicalText::<Int<U256>>::MAX_LEN, 78);
  assert_eq!(CanonicalText::<Uint<U1024>>::MAX_LEN, 309);
  assert_eq!(CanonicalText::<Int<U1024>>::MAX_LEN, 309);

  assert_eq!(CanonicalText::<NonZeroUint<U256>>::MAX_LEN, 78);
  assert_eq!(CanonicalText::<NonZeroInt<U256>>::MAX_LEN, 78);
}

#[test]
fn digits_of_a_width() {
  // `digits` is the count of `2^bits - 1`, whose next power of ten is `power`.
  let (mut digits, mut power) = (1, BigInt::from(10u8));
  for bits in 0..=4096 {
    if power < BigInt::from(1u8) << bits {
      power *= 10u8;
      digits += 1;
    }
    assert_eq!(decimal_digits(bits), digits, "{bits}");
  }
  // Widths at which `2^bits` is just above a power of ten, so that a logarithm with fewer bits
  // counts one digit too few; and the largest width.
  assert_eq!(decimal_digits(70_777), 21_307);
  assert_eq!(decimal_digits(141_554), 42_613);
  assert_eq!(decimal_digits(6_432_163), 1_936_275);
  assert_eq!(decimal_digits(1_578_339_557), 475_127_551);
  assert_eq!(decimal_digits(3_501_739_887), 1_054_128_744);
  assert_eq!(decimal_digits(u32::MAX), 1_292_913_987);
}

#[test]
fn display_ignores_format_flags() {
  fn assert_ignores_flags<T: TextValue>(value: T, expected: &str) {
    let stored = CanonicalText(value);
    assert_eq!(format!("{stored:.2}"), expected);
    assert_eq!(format!("{stored:>40}"), expected);
    assert_eq!(format!("{stored:+}"), expected);
    assert_eq!(format!("{stored:040}"), expected);
    assert_eq!(format!("{stored:#}"), expected);
  }

  assert_ignores_flags("1.5".parse::<Decimal<U12, U8>>().expect("1.5"), "1.5");
  assert_ignores_flags(
    Uint::<U256>::MAX,
    "115792089237316195423570985008687907853269984665640564039457584007913129639935",
  );
  assert_ignores_flags(Int::<U7>::new(-5), "-5");
  assert_ignores_flags(NonZeroUint::<U7>::MAX, "127");
  assert_ignores_flags(NonZeroInt::<U7>::MIN, "-64");
}
