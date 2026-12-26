//! The maths functions against results that do not come from this crate.
//!
//! Each line of `golden.tsv` holds the fraction digits of the type, a function, its operand or
//! operands, the exact result rounded toward zero, and the half of a unit that holds the part which
//! this drops: no result is a tie. They come from Python's `decimal`, and from a series of its own
//! for the sine and the cosine. At each fraction length, most rows are the operands whose results
//! come nearest to a tie or to a multiple of a unit, on both sides of zero and one, and the others
//! are plain ones.

use karat::{
  Decimal, RoundingMode,
  traits::{DecimalMaths, FixedDecimal},
  typenum::{
    U0, U1, U2, U3, U18, U19, U56, U57, U71, U72, U100, U101, U128, U129, U153, U154, U200, U201,
    U204, U205, U294, U295, U306, U307,
  },
};

use super::ALL_MODES;

const ROWS: &str = include_str!("golden.tsv");

/// A line of `golden.tsv`, without the fraction digits.
struct Row<'a> {
  function: &'a str,
  x: &'a str,
  /// The exponent of a power.
  y: Option<&'a str>,
  /// The result rounded toward zero, with the sign of the exact one: `-0` for a small negative one.
  value: &'a str,
  /// Whether the dropped part is more than half a unit.
  high: bool,
}

impl<'a> Row<'a> {
  /// The fraction digits and the row of `line`.
  fn parse(line: &'a str) -> (u32, Self) {
    let fields: Vec<&str> = line.split('\t').collect();
    let (y, value, half) = match &fields[3..] {
      [value, half] => (None, *value, *half),
      [y, value, half] => (Some(*y), *value, *half),
      _ => panic!("a row of 5 or 6 fields: {line}"),
    };
    assert!(half == "low" || half == "high", "{line}");
    let row = Self {
      function: fields[1],
      x: fields[2],
      y,
      value,
      high: half == "high",
    };
    (fields[0].parse().unwrap(), row)
  }

  /// The text of the result under `mode`, with `fraction` fraction digits.
  fn expected(&self, mode: RoundingMode, fraction: usize) -> String {
    let negative = self.value.starts_with('-');
    let magnitude = self.value.trim_start_matches('-');
    let (whole, part) = magnitude.split_once('.').unwrap_or((magnitude, ""));
    let mut digits = format!("{whole}{part:0<fraction$}").into_bytes();
    let away = match mode {
      RoundingMode::Up => true,
      RoundingMode::Down => false,
      RoundingMode::Ceiling => !negative,
      RoundingMode::Floor => negative,
      RoundingMode::HalfUp | RoundingMode::HalfDown | RoundingMode::HalfEven => self.high,
      RoundingMode::Up05 => matches!(digits.last(), Some(b'0' | b'5')),
    };
    if away {
      for digit in digits.iter_mut().rev() {
        if *digit < b'9' {
          *digit += 1;
          break;
        }
        *digit = b'0';
      }
    }
    let digits = String::from_utf8(digits).unwrap();
    let (whole, part) = digits.split_at(digits.len() - fraction);
    let text = format!("{whole}.{part}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if negative && text != "0" {
      format!("-{text}")
    } else {
      text.to_string()
    }
  }
}

/// Checks the rows of the fraction digits of `D` in every mode, and returns how many there are. A
/// row `powd` has an exponent of the type `D`, and a row `powd0` one of the type `E`.
fn check_rows<D: DecimalMaths, E: FixedDecimal>() -> usize {
  let mut rows = 0;
  for line in ROWS.lines() {
    let (fraction, row) = Row::parse(line);
    if fraction != D::FRACTION {
      continue;
    }
    rows += 1;
    let x: D = row.x.parse().unwrap();
    for mode in ALL_MODES {
      let result = match (row.function, row.y) {
        ("exp", None) => x.try_exp(mode),
        ("exp_m1", None) => x.try_exp_m1(mode),
        ("ln", None) => x.try_ln(mode),
        ("log10", None) => x.try_log10(mode),
        ("log2", None) => x.try_log2(mode),
        ("sin", None) => x.try_sin(mode),
        ("cos", None) => x.try_cos(mode),
        ("tan", None) => x.try_tan(mode),
        ("powi", Some(y)) => x.try_powi(y.parse().unwrap(), mode),
        ("powu", Some(y)) => x.try_powu(y.parse().unwrap(), mode),
        ("powf", Some(y)) => x.try_powf(y.parse().unwrap(), mode),
        ("powd", Some(y)) => x.try_powd(&y.parse::<D>().unwrap(), mode),
        ("powd0", Some(y)) => x.try_powd(&y.parse::<E>().unwrap(), mode),
        _ => panic!("no such function: {line}"),
      };
      let expected = row.expected(mode, fraction as usize);
      assert_eq!(result.unwrap().to_string(), expected, "{mode}: {line}");
      // The pair is the two functions.
      if row.function == "sin" {
        let (sin, _) = x.try_sin_cos(mode).unwrap();
        assert_eq!(sin.to_string(), expected, "sin_cos, {mode}: {line}");
      } else if row.function == "cos" {
        let (_, cos) = x.try_sin_cos(mode).unwrap();
        assert_eq!(cos.to_string(), expected, "sin_cos, {mode}: {line}");
      }
    }
  }
  rows
}

macro_rules! golden {
  ($($name:ident: $fraction:ident, $longer:ident;)+) => {$(
    #[test]
    fn $name() {
      let rows = check_rows::<Decimal<U1, $fraction>, Decimal<U0, $longer>>();
      assert_eq!(rows, 36);
    }
  )+};
}

golden! {
  results_of_2_fraction_digits: U2, U3;
  results_of_18_fraction_digits: U18, U19;
  results_of_56_fraction_digits: U56, U57;
  results_of_71_fraction_digits: U71, U72;
  results_of_100_fraction_digits: U100, U101;
  results_of_128_fraction_digits: U128, U129;
  results_of_153_fraction_digits: U153, U154;
  results_of_200_fraction_digits: U200, U201;
  results_of_204_fraction_digits: U204, U205;
  results_of_294_fraction_digits: U294, U295;
  results_of_306_fraction_digits: U306, U307;
}
