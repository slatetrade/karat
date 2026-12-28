//! The parser of the floats, for a text of any length. A text is read once. The product of its
//! first digits with a power of five gives the number within a few units of its 128th bit, which
//! tells in nearly every case between which two boundaries of the format it lies; where a boundary
//! is that near, the text is compared with the exact digits of that one boundary. What comes out
//! rounds as the number does, once and in any mode.

use core::{cmp::Ordering, num::FpCategory};

use super::{
  FloatExceptions,
  digits::{CHUNK, Digits, LONG_LIMBS, SHORT_EXPONENT, SHORT_LIMBS},
  error::{ParseFloatError, ParseFloatErrorKind},
  format::Spec,
  power::{self, Approximation},
  round::{self, Converted, Outcome, Unpacked},
};
use crate::{FromFloatError, RoundingMode};

/// The digits of a number in a text, without the zeros around them.
#[derive(Clone, Copy)]
struct Number<'a> {
  /// The text from the first digit that is not zero to the last one, a point among them or not:
  /// empty for zero.
  digits: &'a [u8],
  /// The exponent of the first digit.
  first: i128,
}

/// Reads the digits, the point and the exponent of a number, or `None` for any other text: at
/// least one digit, at most one point among or beside the digits, and after `e` or `E` and an
/// optional sign at least one digit.
const fn scan(text: &[u8]) -> Option<Number<'_>> {
  // The digits read, and of them those before the point and the zeros before the first other one.
  let mut count: usize = 0;
  let mut whole = None;
  let mut zeros: usize = 0;
  let (mut start, mut end) = (0, 0);
  let mut i = 0;
  while i < text.len() {
    let byte = text[i];
    if byte.is_ascii_digit() {
      if byte != b'0' {
        if end == 0 {
          start = i;
          zeros = count;
        }
        end = i + 1;
      }
      count += 1;
    } else if byte == b'.' && whole.is_none() {
      whole = Some(count);
    } else {
      break;
    }
    i += 1;
  }
  if count == 0 {
    return None;
  }
  let exponent = match read_exponent(text.split_at(i).1) {
    Some(exponent) => exponent,
    None => return None,
  };
  let whole = match whole {
    Some(whole) => whole,
    None => count,
  };
  Some(Number {
    digits: text.split_at(end).0.split_at(start).1,
    // A text has fewer than `2^63` bytes and the exponent at most 64 bits, so nothing overflows.
    first: whole as i128 - zeros as i128 - 1 + exponent,
  })
}

/// Reads what follows the digits: nothing, or an exponent, which saturates at 64 bits, where no
/// number of digits brings it back into a range.
const fn read_exponent(text: &[u8]) -> Option<i128> {
  let (negative, digits) = match text {
    [] => return Some(0),
    [b'e' | b'E', b'-', digits @ ..] => (true, digits),
    [b'e' | b'E', b'+', digits @ ..] | [b'e' | b'E', digits @ ..] => (false, digits),
    _ => return None,
  };
  if digits.is_empty() {
    return None;
  }
  let mut exponent: u64 = 0;
  let mut i = 0;
  while i < digits.len() {
    if !digits[i].is_ascii_digit() {
      return None;
    }
    exponent = exponent
      .saturating_mul(10)
      .saturating_add((digits[i] - b'0') as u64);
    i += 1;
  }
  Some(if negative {
    -(exponent as i128)
  } else {
    exponent as i128
  })
}

/// The digits of a [`Number`], in pieces.
struct Pieces<'a> {
  digits: &'a [u8],
  next: usize,
}

impl Pieces<'_> {
  /// Takes the next digits: their integer and how many they are, at most `most`, which is at most
  /// 19.
  const fn take(&mut self, most: u32) -> (u64, u32) {
    let (mut value, mut taken) = (0, 0);
    while taken < most && self.next < self.digits.len() {
      if most - taken >= 8
        && self.digits.len() - self.next >= 8
        && let Some(group) = crate::int::input::decimal_eight_at(self.digits, self.next)
      {
        value = value * 100_000_000 + group;
        taken += 8;
        self.next += 8;
        continue;
      }
      let byte = self.digits[self.next];
      if byte != b'.' {
        value = value * 10 + (byte - b'0') as u64;
        taken += 1;
      }
      self.next += 1;
    }
    (value, taken)
  }

  /// Returns `true` if digits are left, the last of which is not zero.
  const fn has_more(&self) -> bool {
    self.next < self.digits.len()
  }
}

/// What `text` writes, taken apart as the conversions take a number: a value that `T` rounds in
/// every mode as it rounds the number of the text, and that is a value of `T` exactly if that
/// number is.
const fn read<T: Spec>(text: &[u8]) -> Result<Unpacked, ParseFloatErrorKind> {
  let (negative, unsigned) = match text {
    [] => return Err(ParseFloatErrorKind::Empty),
    [b'-', unsigned @ ..] => (true, unsigned),
    [b'+', unsigned @ ..] => (false, unsigned),
    _ => (false, text),
  };
  let category = match unsigned {
    [b'n' | b'N', b'a' | b'A', b'n' | b'N'] => FpCategory::Nan,
    [b'i' | b'I', b'n' | b'N', b'f' | b'F']
    | [
      b'i' | b'I',
      b'n' | b'N',
      b'f' | b'F',
      b'i' | b'I',
      b'n' | b'N',
      b'i' | b'I',
      b't' | b'T',
      b'y' | b'Y',
    ] => FpCategory::Infinite,
    _ => match scan(unsigned) {
      Some(number) if number.digits.is_empty() => FpCategory::Zero,
      Some(number) => return Ok(locate::<T>(negative, number)),
      None => return Err(ParseFloatErrorKind::Invalid),
    },
  };
  // None of the three has digits.
  Ok(Unpacked {
    category,
    ..of(negative, 0, 0, false)
  })
}

/// The number `significand * 2^exponent`, or a little more if `sticky`.
const fn of(negative: bool, significand: u128, exponent: i32, sticky: bool) -> Unpacked {
  Unpacked {
    category: FpCategory::Normal,
    negative,
    exponent,
    significand,
    sticky,
    signaling: false,
  }
}

/// A value that lies where `number` does among the values of `T` and the middles between them.
const fn locate<T: Spec>(negative: bool, number: Number<'_>) -> Unpacked {
  // At least `10^(MAX_10_EXP + 1)`, which is above `2^(EMAX + 1)` in every format.
  if number.first > T::MAX_10_EXP as i128 {
    return of(negative, 1, T::EMAX + 1, false);
  }
  // Half of the smallest subnormal number.
  let half = T::EMIN - T::PRECISION as i32;
  // Below that half, as half of it is.
  if number.first < power::floor_log10_pow2(half) as i128 {
    return of(negative, 1, half - 1, false);
  }
  let after_first = number.first as i32 + 1;
  let mut pieces = Pieces {
    digits: number.digits,
    next: 0,
  };
  let (high, count) = pieces.take(CHUNK);
  let Approximation {
    significand,
    exponent,
    below,
    above,
    sticky,
  } = if T::BITS <= u32::BITS {
    power::small::approximate(high, after_first - count as i32, pieces.has_more())
  } else {
    let (low, more) = pieces.take(CHUNK);
    let value = high as u128 * 10u64.pow(more) as u128 + low as u128;
    let exponent = after_first - (count + more) as i32;
    power::wide::approximate(value, exponent, pieces.has_more())
  };
  if below == 0 && above == 0 {
    return of(negative, significand, exponent, sticky);
  }
  // The numbers of `PRECISION` bits at this size and the middles between them are the multiples of
  // `2^shift`, in units of the last bit of `significand`. In the subnormal range the values of the
  // format and their middles are some of these.
  let shift = 127 - T::PRECISION;
  let mask = (1 << shift) - 1;
  let rest = significand & mask;
  let multiple = if rest <= below {
    significand >> shift
  } else if mask - rest < above {
    (significand >> shift) + 1
  } else {
    // Between two of them.
    return of(negative, significand, exponent, true);
  };
  let exponent = exponent + shift as i32;
  // A format of up to 32 bits never leaves the short buffer: the first condition is a constant, so
  // that its readings do not link the long one.
  let order = if T::BITS <= u32::BITS || exponent.unsigned_abs() <= SHORT_EXPONENT {
    compare(&mut [0; SHORT_LIMBS], number, multiple, exponent)
  } else {
    compare_long(number, multiple, exponent)
  };
  // The multiple itself, or a quarter of the way to its neighbor.
  let quarters = 4 * multiple;
  let quarters = match order {
    Ordering::Less => quarters - 1,
    Ordering::Equal => quarters,
    Ordering::Greater => quarters + 1,
  };
  of(negative, quarters, exponent - 2, false)
}

/// Compares `number` with `multiple * 2^exponent`, digit by digit, in `limbs`, as [`Digits`] asks
/// for them.
const fn compare(limbs: &mut [u64], number: Number<'_>, multiple: u128, exponent: i32) -> Ordering {
  let mut digits = Digits::new(limbs, multiple, exponent);
  let first = digits.first() as i128;
  if number.first != first {
    return if number.first < first {
      Ordering::Less
    } else {
      Ordering::Greater
    };
  }
  let mut pieces = Pieces {
    digits: number.digits,
    next: 0,
  };
  loop {
    let (expected, count) = digits.take(CHUNK);
    if count == 0 {
      return if pieces.has_more() {
        Ordering::Greater
      } else {
        Ordering::Equal
      };
    }
    let (found, taken) = pieces.take(count);
    // A text that has ended goes on with zeros.
    let found = found * 10u64.pow(count - taken);
    if found != expected {
      return if found < expected {
        Ordering::Less
      } else {
        Ordering::Greater
      };
    }
  }
}

/// [`compare`] in the buffer for every number, which takes 2 KiB of the stack: in a function of
/// its own, so that no other text takes them.
#[inline(never)]
const fn compare_long(number: Number<'_>, multiple: u128, exponent: i32) -> Ordering {
  compare(&mut [0; LONG_LIMBS], number, multiple, exponent)
}

/// What `text` writes in `T`, rounded once with `mode`; an infinity or a NaN that `T` does not
/// have is an error.
const fn convert<T: Spec>(
  text: &str,
  mode: RoundingMode,
) -> Result<(Unpacked, Converted), ParseFloatError> {
  let source = match read::<T>(text.as_bytes()) {
    Ok(source) => source,
    Err(kind) => return Err(ParseFloatError::new(kind)),
  };
  let converted = round::convert::<T>(source, mode);
  match converted.outcome {
    Outcome::Infinite | Outcome::Nan => {
      Err(ParseFloatError::new(ParseFloatErrorKind::Unrepresentable))
    }
    Outcome::Exact | Outcome::Inexact | Outcome::Overflow => Ok((source, converted)),
  }
}

/// The bits of `text` in `T`, rounded once with `mode`.
pub(super) const fn rounded<T: Spec>(
  text: &str,
  mode: RoundingMode,
) -> Result<u128, ParseFloatError> {
  match convert::<T>(text, mode) {
    Ok((_, converted)) => Ok(converted.bits),
    Err(error) => Err(error),
  }
}

/// As [`rounded`], with the exceptions that the conversion raised.
pub(super) const fn status<T: Spec>(
  text: &str,
  mode: RoundingMode,
) -> Result<(u128, FloatExceptions), ParseFloatError> {
  match convert::<T>(text, mode) {
    Ok((source, converted)) => Ok((converted.bits, round::exceptions(&source, &converted))),
    Err(error) => Err(error),
  }
}

/// As [`rounded`], with the limit of the finite range for what lies beyond it.
pub(super) const fn saturating<T: Spec>(
  text: &str,
  mode: RoundingMode,
) -> Result<u128, ParseFloatError> {
  match convert::<T>(text, mode) {
    Ok((_, converted)) => Ok(round::saturate::<T>(converted)),
    Err(error) => Err(error),
  }
}

/// As [`rounded`], with an error for what lies beyond the finite range.
pub(super) const fn checked<T: Spec>(
  text: &str,
  mode: RoundingMode,
) -> Result<u128, ParseFloatError> {
  match convert::<T>(text, mode) {
    Ok((_, converted)) => match round::checked(converted) {
      Some(bits) => Ok(bits),
      None => Err(ParseFloatError::new(ParseFloatErrorKind::Overflow)),
    },
    Err(error) => Err(error),
  }
}

/// The bits of `text` in `T`, which holds it exactly, or an error.
pub(super) const fn exact<T: Spec>(text: &str) -> Result<u128, ParseFloatError> {
  let kind = match read::<T>(text.as_bytes()) {
    Ok(source) => match round::exact::<T>(source) {
      Ok(bits) => return Ok(bits),
      Err(FromFloatError::Nan | FromFloatError::Infinite) => ParseFloatErrorKind::Unrepresentable,
      Err(FromFloatError::PosOverflow | FromFloatError::NegOverflow) => {
        ParseFloatErrorKind::Overflow
      }
      Err(FromFloatError::Inexact) => ParseFloatErrorKind::Inexact,
    },
    Err(kind) => kind,
  };
  Err(ParseFloatError::new(kind))
}
