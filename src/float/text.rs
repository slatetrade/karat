//! The text of the floats: the shortest decimal of a number, from a table for the formats of 8 bits
//! or fewer, the exact digits rounded once to a precision, and their layout, which is that of `f32`
//! and `f64` in core.

use core::{
  cmp::Ordering,
  fmt::{self, Formatter, Write as _},
  num::FpCategory,
};

use super::{
  Float,
  digits::{CHUNK, Digits, LONG_LIMBS, SHORT_EXPONENT, SHORT_LIMBS, TEN_19, TEN_19_RECIPROCAL},
  format::{FloatLayout, FloatRepr, Spec},
  round, word,
};
use crate::{
  format::{Parts, ZEROS, ascii, exp_body_len, pad, signed_exponent_text, write_parts},
  int::{self, unsigned::b64},
  layout::Token,
};

/// The most digits of a shortest decimal, those of [`f128`](crate::aliases::f128).
pub(super) const MAX_DIGITS: usize = 36;

/// The bytes of the longest exponent, `e-4966`.
pub(super) const EXPONENT_LEN: usize = 6;

/// The shortest decimal of a number, `digits * 10^exponent`,
/// without zeros at the end of its digits.
#[derive(Clone, Copy)]
pub struct Shortest {
  pub(crate) digits: u128,
  pub(crate) exponent: i32,
}

/// The shortest decimal of the finite number whose bits are `bits`, or zero digits at exponent 0
/// for a zero.
pub(super) const fn shortest_of<F: Spec>(bits: u128) -> Shortest {
  let magnitude = bits & (u128::MAX >> (129 - F::BITS));
  if magnitude == 0 {
    Shortest {
      digits: 0,
      exponent: 0,
    }
  } else {
    shortest::<F>(magnitude)
  }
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

/// The digits of `digits` above its last 19, and those 19. Requires `digits < 10^38`.
const fn split(digits: u128) -> (u64, u64) {
  b64::div_2by1(
    (digits >> 64) as u64,
    digits as u64,
    TEN_19,
    TEN_19_RECIPROCAL,
  )
}

/// `digits * 10^exponent` without the zeros at the end of `digits`. Requires
/// `0 < digits < 10^38`.
pub(super) const fn strip_zeros(digits: u128, mut exponent: i32) -> Shortest {
  let (high, low) = split(digits);
  // The last digits of a short decimal are all zeros.
  let mut half = if low == 0 {
    exponent += CHUNK as i32;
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

/// Sixty-four nines, as `ZEROS` has zeros.
const NINES: &str = "9999999999999999999999999999999999999999999999999999999999999999";

/// Digits on their way out, with the point where it belongs.
struct Output<'a, 'b> {
  f: &'a mut Formatter<'b>,
  /// How many digits still stand before the point; `None` once it is written, and for a text
  /// without one.
  before_point: Option<u32>,
}

impl Output<'_, '_> {
  /// Writes `digits`, and the point after the last one that stands before it.
  fn write(&mut self, digits: &str) -> fmt::Result {
    let count = digits.len() as u32;
    match self.before_point {
      Some(before) if count >= before => {
        self.before_point = None;
        let (whole, fraction) = digits.split_at(before as usize);
        self.f.write_str(whole)?;
        self.f.write_char('.')?;
        self.f.write_str(fraction)
      }
      Some(before) => {
        self.before_point = Some(before - count);
        self.f.write_str(digits)
      }
      None => self.f.write_str(digits),
    }
  }

  /// Writes the `count` digits of `chunk`, the zeros at its start included. Requires
  /// `count <= 19`.
  fn write_chunk(&mut self, chunk: u64, count: u32) -> fmt::Result {
    let mut buffer = [b'0'; CHUNK as usize];
    int::u64::write_digits(chunk, &mut buffer);
    self.write(ascii(&buffer[(CHUNK - count) as usize..])?)
  }

  /// Writes the first `count` digits of `digit` repeated, which is `ZEROS` or `NINES`.
  fn repeat(&mut self, digit: &str, mut count: u32) -> fmt::Result {
    while count > 0 {
      let part = count.min(digit.len() as u32);
      self.write(&digit[..part as usize])?;
      count -= part;
    }
    Ok(())
  }
}

/// The first digits of a number, rounded half to even. Only as many are read as it takes to know
/// whether the rounding carries past the first one, which the length of the text depends on; the
/// others are read while they are written.
struct Rounded<'a, 'b> {
  digits: &'a mut Digits<'b>,
  /// The nines before `held`.
  nines: u32,
  /// Digits that a carry can still change, and how many: not all nines, or none.
  held: (u64, u32),
  /// The digits still to read.
  rest: u32,
  /// Whether every digit is a nine, or none is wanted, and the rounding goes up: to the next power
  /// of ten.
  carries: bool,
}

impl<'a, 'b> Rounded<'a, 'b> {
  /// The first `count` digits.
  fn new(digits: &'a mut Digits<'b>, count: u32) -> Self {
    let mut rounded = Self {
      digits,
      nines: 0,
      held: (0, 0),
      rest: count,
      carries: false,
    };
    while rounded.rest > 0 {
      let (chunk, read) = rounded.read();
      if read == 0 {
        break;
      }
      if chunk == 10u64.pow(read) - 1 {
        rounded.nines += read;
      } else {
        rounded.held = (chunk, read);
        break;
      }
    }
    if rounded.held.1 == 0 {
      rounded.carries = rounded.rounds_up(rounded.nines > 0);
    }
    rounded
  }

  /// The next digits and how many they are, none if the number has no more.
  fn read(&mut self) -> (u64, u32) {
    let (chunk, read) = self.digits.take(self.rest.min(CHUNK));
    self.rest -= read;
    (chunk, read)
  }

  /// Returns `true` if what follows the digits read, all that are wanted or all that the number
  /// has, rounds them up. `odd` is the parity of the last one.
  fn rounds_up(&mut self, odd: bool) -> bool {
    match self.digits.compare_half() {
      Ordering::Less => false,
      Ordering::Equal => odd,
      Ordering::Greater => true,
    }
  }

  /// Writes the digits of a number that does not carry.
  fn write(mut self, out: &mut Output<'_, '_>) -> fmt::Result {
    out.repeat(NINES, self.nines)?;
    let (mut chunk, mut count) = self.held;
    if count > 0 {
      // The nines after the held digits, which a carry turns into zeros.
      let mut nines = 0;
      while self.rest > 0 {
        let (next, read) = self.read();
        if read == 0 {
          break;
        }
        if next == 10u64.pow(read) - 1 {
          nines += read;
        } else {
          out.write_chunk(chunk, count)?;
          out.repeat(NINES, nines)?;
          (chunk, count, nines) = (next, read, 0);
        }
      }
      if self.rounds_up(nines > 0 || chunk % 2 == 1) {
        out.write_chunk(chunk + 1, count)?;
        out.repeat(ZEROS, nines)?;
      } else {
        out.write_chunk(chunk, count)?;
        out.repeat(NINES, nines)?;
      }
    }
    out.repeat(ZEROS, self.rest)
  }
}

/// Writes the rounded digits, or a one followed by `zeros` zeros when the rounding carries.
fn write_rounded(
  rounded: Rounded<'_, '_>,
  carries: bool,
  zeros: u32,
  out: &mut Output<'_, '_>,
) -> fmt::Result {
  if carries {
    out.write("1")?;
    out.repeat(ZEROS, zeros)
  } else {
    rounded.write(out)
  }
}

/// Writes `significand * 2^exponent`, not zero, with `precision` digits after the point, rounded
/// half to even: positional, or scientific with `marker`. Computes in `limbs`, as [`Digits`] does.
fn write_at(
  f: &mut Formatter<'_>,
  limbs: &mut [u64],
  sign: Option<char>,
  significand: u128,
  exponent: i32,
  precision: u16,
  marker: Option<u8>,
) -> fmt::Result {
  let mut digits = Digits::new(limbs, significand, exponent);
  let mut first = digits.first();
  let places = u32::from(precision);
  // How many digits of the number are written; below zero if its first digit stands two places or
  // more after the last one written.
  let wanted = match marker {
    Some(_) => 1 + i32::from(precision),
    None => first + 1 + i32::from(precision),
  };
  if wanted < 0 {
    return write_zero(f, sign, precision, marker);
  }
  let rounded = Rounded::new(&mut digits, wanted as u32);
  let carries = rounded.carries;
  if carries {
    first += 1;
  } else if wanted == 0 {
    return write_zero(f, sign, precision, marker);
  }
  match marker {
    Some(marker) => {
      let mut buffer = [0; EXPONENT_LEN];
      let exponent = signed_exponent_text(&mut buffer, marker, first)?;
      let len = exp_body_len(usize::from(precision), exponent.len());
      pad(f, sign, "", len, |f| {
        let mut out = Output {
          f,
          before_point: (places > 0).then_some(1),
        };
        write_rounded(rounded, carries, places, &mut out)?;
        out.f.write_str(exponent)
      })
    }
    None => {
      // The digits before the point, one zero for a number below one.
      let whole = if first < 0 { 1 } else { first as u32 + 1 };
      let len = whole + if places > 0 { 1 + places } else { 0 };
      // A length beyond `usize` exceeds every width, so the saturated one pads nothing either.
      let len = usize::try_from(len).unwrap_or(usize::MAX);
      pad(f, sign, "", len, |f| {
        let mut out = Output {
          f,
          before_point: None,
        };
        if first < 0 {
          out.write("0.")?;
          out.repeat(ZEROS, first.unsigned_abs() - 1)?;
        } else if places > 0 {
          out.before_point = Some(whole);
        }
        write_rounded(
          rounded,
          carries,
          (first + i32::from(precision)) as u32,
          &mut out,
        )
      })
    }
  }
}

/// [`write_at`] in the buffer for every number, which takes 2 KiB of the stack: in a function of
/// its own, so that no other text takes them.
#[inline(never)]
fn write_long(
  f: &mut Formatter<'_>,
  sign: Option<char>,
  significand: u128,
  exponent: i32,
  precision: u16,
  marker: Option<u8>,
) -> fmt::Result {
  let limbs = &mut [0; LONG_LIMBS];
  write_at(f, limbs, sign, significand, exponent, precision, marker)
}

/// Writes a zero with `precision` digits after the point, and with an exponent after `marker`.
fn write_zero(
  f: &mut Formatter<'_>,
  sign: Option<char>,
  precision: u16,
  marker: Option<u8>,
) -> fmt::Result {
  let mut buffer = [0; EXPONENT_LEN];
  let exponent = match marker {
    Some(marker) => Some(signed_exponent_text(&mut buffer, marker, 0)?),
    None => None,
  };
  let parts = Parts {
    sign,
    integral: "0",
    integral_zeros: 0,
    leading_zeros: 0,
    fraction: "",
    trailing_zeros: usize::from(precision),
    exponent,
  };
  write_parts(f, &parts)
}

/// Writes the value of the format `F` whose bits are `bits`.
fn write<F: Spec>(bits: u128, notation: Notation, f: &mut Formatter<'_>) -> fmt::Result {
  let sign = if (bits >> (F::BITS - 1)) & 1 == 1 {
    Some('-')
  } else {
    f.sign_plus().then_some('+')
  };
  let number = round::unpack::<F>(bits);
  match number.category {
    FpCategory::Nan => return pad(f, None, "", 3, |f| f.write_str("NaN")),
    FpCategory::Infinite => return pad(f, sign, "", 3, |f| f.write_str("inf")),
    FpCategory::Zero | FpCategory::Subnormal | FpCategory::Normal => {}
  }
  if let Some(precision) = f.precision() {
    // The largest precision of core is `u16::MAX`.
    let precision = u16::try_from(precision).map_err(|_| fmt::Error)?;
    let marker = match notation {
      Notation::LowerExp => Some(b'e'),
      Notation::UpperExp => Some(b'E'),
      // `Debug` with a precision never writes an exponent.
      Notation::Positional | Notation::General => None,
    };
    let (significand, exponent) = (number.significand, number.exponent);
    return if significand == 0 {
      write_zero(f, sign, precision, marker)
    } else if F::BITS <= u16::BITS || exponent.unsigned_abs() <= SHORT_EXPONENT {
      let limbs = &mut [0; SHORT_LIMBS];
      write_at(f, limbs, sign, significand, exponent, precision, marker)
    } else {
      write_long(f, sign, significand, exponent, precision, marker)
    };
  }
  let Shortest { digits, exponent } = shortest_of::<F>(bits);
  // Zeros, for those at the start of the lower half.
  let mut buffer = [b'0'; MAX_DIGITS];
  let (high, low) = split(digits);
  let mut start = int::u64::write_digits(low, &mut buffer);
  if high != 0 {
    start = int::u64::write_digits(high, &mut buffer[..MAX_DIGITS - CHUNK as usize]);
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
  /// Writes the shortest digits that identify the value, or with a precision the exact value
  /// rounded to it, positionally: see [Text](Float#text).
  Display: Notation::Positional;
  /// Writes the shortest digits that identify the value, or with a precision the exact value
  /// rounded to it, as `Debug` of `f32` does: see [Text](Float#text).
  Debug: Notation::General;
  /// Writes the shortest digits that identify the value, or with a precision the exact value
  /// rounded to it, with the exponent after `e`: see [Text](Float#text).
  LowerExp: Notation::LowerExp;
  /// Writes the shortest digits that identify the value, or with a precision the exact value
  /// rounded to it, with the exponent after `E`: see [Text](Float#text).
  UpperExp: Notation::UpperExp;
}
