//! The text of the floats: the shortest decimal of a number, from a table for the formats of 8 bits
//! or fewer, and its layout, which is that of `f32` and `f64` in core.

use core::{
  fmt::{self, Formatter},
  num::FpCategory,
};

use super::{
  Float,
  format::{FloatLayout, FloatRepr, Spec},
  round, word,
};
use crate::{
  format::{Parts, ascii, pad, signed_exponent_text, write_parts},
  int::{self, unsigned::b64},
  layout::Token,
};

/// The most digits of a shortest decimal, those of [`f128`](crate::aliases::f128).
const MAX_DIGITS: usize = 36;

/// The bytes of the longest exponent, `e-4966`.
const EXPONENT_LEN: usize = 6;

/// The shortest decimal of a number, `digits * 10^exponent`, without zeros at the end of its digits.
#[derive(Clone, Copy)]
pub(crate) struct Shortest {
  pub(crate) digits: u128,
  pub(crate) exponent: i32,
}

/// The shortest decimal of the number whose bits below the sign are `magnitude`, not zero.
pub(crate) const fn shortest<F: Spec>(magnitude: u128) -> Shortest {
  if F::BITS <= 8 {
    let Entry { digits, exponent } = F::SHORTEST[magnitude as usize];
    Shortest {
      digits: digits as u128,
      exponent: exponent as i32,
    }
  } else {
    compute::<F>(magnitude)
  }
}

/// [`shortest`] by the kernel.
pub(super) const fn compute<F: Spec>(magnitude: u128) -> Shortest {
  if F::BITS <= u32::BITS {
    let (digits, exponent) = word::small::shortest::<F>(magnitude as u32);
    strip_zeros(digits as u128, exponent)
  } else {
    let (digits, exponent) = word::wide::shortest::<F>(magnitude);
    strip_zeros(digits, exponent)
  }
}

/// The digits in a half of [`split`].
const HALF: usize = 19;

/// `10^19`, whose top bit is set, as `div_2by1` asks.
const TEN_19: u64 = 10u64.pow(HALF as u32);

/// The digits of `digits` above its last 19, and those 19. Requires `digits < 10^38`.
const fn split(digits: u128) -> (u64, u64) {
  const RECIPROCAL: u64 = b64::reciprocal(TEN_19);
  b64::div_2by1((digits >> 64) as u64, digits as u64, TEN_19, RECIPROCAL)
}

/// `digits * 10^exponent` without the zeros at the end of `digits`. Requires
/// `0 < digits < 10^38`.
pub(super) const fn strip_zeros(digits: u128, mut exponent: i32) -> Shortest {
  let (high, low) = split(digits);
  // The last digits of a short decimal are all zeros.
  let mut half = if low == 0 {
    exponent += HALF as i32;
    high
  } else {
    low
  };
  let mut power = 1;
  while half.is_multiple_of(10) {
    half /= 10;
    power *= 10;
    exponent += 1;
  }
  let digits = if low == 0 {
    half as u128
  } else {
    high as u128 * (TEN_19 / power) as u128 + half as u128
  };
  Shortest { digits, exponent }
}

/// One entry of the table of a format of at most 8 bits: a [`Shortest`] in four bytes.
#[derive(Clone, Copy)]
pub struct Entry {
  digits: u16,
  exponent: i8,
}

/// The shortest decimals of the numbers of `F`, by their bits below the sign. The entries of the
/// patterns that are no nonzero number are zero and not read.
pub(super) const fn shortest_table<F: Spec, const N: usize>() -> [Entry; N] {
  let mut table = [Entry {
    digits: 0,
    exponent: 0,
  }; N];
  let mut magnitude = 0;
  while magnitude < N {
    let category = round::unpack::<F>(magnitude as u128).category;
    if matches!(category, FpCategory::Subnormal | FpCategory::Normal) {
      let Shortest { digits, exponent } = compute::<F>(magnitude as u128);
      table[magnitude] = Entry {
        digits: digits as u16,
        exponent: exponent as i8,
      };
    }
    magnitude += 1;
  }
  table
}

/// How a number is written.
#[derive(Clone, Copy)]
enum Notation {
  /// `Display`: positional.
  Positional,
  /// `Debug`: positional with a fraction digit, or scientific for a very small or large number.
  General,
  /// `LowerExp`: scientific, with `e`.
  LowerExp,
  /// `UpperExp`: scientific, with `E`.
  UpperExp,
}

impl Notation {
  /// Returns `true` if this value is of type `General`. Returns `false` otherwise
  #[must_use]
  #[inline]
  const fn is_general(&self) -> bool {
    matches!(self, Self::General)
  }
}

/// Writes the value of the format `F` whose bits are `bits`.
fn write<F: Spec>(bits: u128, notation: Notation, f: &mut Formatter<'_>) -> fmt::Result {
  let sign = if (bits >> (F::BITS - 1)) & 1 == 1 {
    Some('-')
  } else {
    f.sign_plus().then_some('+')
  };
  match round::unpack::<F>(bits).category {
    FpCategory::Nan => return pad(f, None, "", 3, |f| f.write_str("NaN")),
    FpCategory::Infinite => return pad(f, sign, "", 3, |f| f.write_str("inf")),
    FpCategory::Zero | FpCategory::Subnormal | FpCategory::Normal => {}
  }
  // The digits at a precision are not written yet, and the shortest ones would be wrong there.
  if f.precision().is_some() {
    return Err(fmt::Error);
  }
  let magnitude = bits & (u128::MAX >> (129 - F::BITS));
  let Shortest { digits, exponent } = if magnitude == 0 {
    Shortest {
      digits: 0,
      exponent: 0,
    }
  } else {
    shortest::<F>(magnitude)
  };
  // Zeros, for those at the start of the lower half.
  let mut buffer = [b'0'; MAX_DIGITS];
  let (high, low) = split(digits);
  let mut start = int::u64::write_digits(low, &mut buffer);
  if high != 0 {
    start = int::u64::write_digits(high, &mut buffer[..MAX_DIGITS - HALF]);
  }
  let digits = ascii(&buffer[start..])?;
  // The exponent of the first digit.
  let first = digits.len() as i32 - 1 + exponent;
  let marker = match notation {
    Notation::LowerExp => Some(b'e'),
    Notation::UpperExp => Some(b'E'),
    Notation::General if !(-4..16).contains(&first) => Some(b'e'),
    Notation::Positional | Notation::General => None,
  };
  if let Some(marker) = marker {
    let mut buffer = [0; EXPONENT_LEN];
    let parts = Parts {
      sign,
      integral: &digits[..1],
      integral_zeros: 0,
      leading_zeros: 0,
      fraction: &digits[1..],
      trailing_zeros: 0,
      exponent: Some(signed_exponent_text(&mut buffer, marker, first)?),
    };
    return write_parts(f, &parts);
  }
  // The number of digits before the point, or below zero of the zeros after it.
  let point = first + 1;
  let (integral, leading_zeros, fraction) = if point <= 0 {
    ("0", point.unsigned_abs() as usize, digits)
  } else if exponent >= 0 {
    (digits, 0, "")
  } else {
    let (integral, fraction) = digits.split_at(point as usize);
    (integral, 0, fraction)
  };
  let whole = exponent >= 0;
  let parts = Parts {
    sign,
    integral,
    integral_zeros: if whole { exponent as usize } else { 0 },
    leading_zeros,
    fraction,
    // `Debug` writes an integer with one fraction digit.
    trailing_zeros: usize::from(whole && notation.is_general()),
    exponent: None,
  };
  write_parts(f, &parts)
}

/// Implements the formatting traits of `Float`, each with its notation.
macro_rules! float_text {
  ($($(#[$doc:meta])+ $trait:ident: $notation:expr;)+) => {$(
    $(#[$doc])+
    impl<E, M, C, R> fmt::$trait for Float<E, M, C, R>
    where
      (E, M, C): FloatLayout<R>,
      R: FloatRepr,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write::<(E, M, C)>(self.repr.word(Token::new()), $notation, f)
      }
    }
  )+};
}

float_text! {
  /// Writes the shortest digits that identify the value, positionally: see
  /// [Text](Float#text).
  Display: Notation::Positional;
  /// Writes the shortest digits that identify the value, as `Debug` of `f32` does: see
  /// [Text](Float#text).
  Debug: Notation::General;
  /// Writes the shortest digits that identify the value, with the exponent after `e`: see
  /// [Text](Float#text).
  LowerExp: Notation::LowerExp;
  /// Writes the shortest digits that identify the value, with the exponent after `E`: see
  /// [Text](Float#text).
  UpperExp: Notation::UpperExp;
}
