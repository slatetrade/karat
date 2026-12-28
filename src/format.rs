//! The formatting and fixed-width hexadecimal parsing that the decimals, the floats, the integers
//! and the bit arrays share: the layout of a decimal or a float from its parts, the padding that
//! the integer formats of the standard library apply, written by hand so that a text can be written
//! in parts without a buffer of its size, the radix and exponent formats of the integers stored in
//! limbs, and the fixed-width hexadecimal writer and reader.

use core::fmt::{self, Alignment, Formatter, Write};

use crate::ParseBitsError;

/// Zeros written in chunks, so padding and precision need no buffer of their size.
pub(crate) const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The digits of the radix formats, in lowercase and in uppercase.
const DIGITS: [&[u8; 16]; 2] = [b"0123456789abcdef", b"0123456789ABCDEF"];

/// The bytes of the exponent of the exponent formats: the marker and at most 10 digits, which hold
/// the exponent of an integer of fewer than `2^32` bits, below `1.3 * 10^9`.
const EXPONENT_LEN: usize = 11;

/// Writes the digits of the unsigned integer in `limbs`, least significant limb first, in the
/// radix `2^shift`, binary for 1, octal for 3 and hexadecimal for 4, in uppercase if `upper`, as
/// the radix formats of the native integers write them: the digits from the highest one down, `0`
/// for zero, `+` with the `+` flag, the prefix `0b`, `0o` or `0x` with `#`, and the width as
/// [`pad`] pads it; the precision is ignored. The digits are read from the limbs a few bits at a
/// time and written through a buffer of 64 bytes, whatever their number.
pub(crate) fn write_pow2<L: Copy + Into<u128>>(
  limbs: &[L],
  negative_width: Option<u32>,
  shift: u32,
  upper: bool,
  f: &mut Formatter<'_>,
) -> fmt::Result {
  let limb_bits = 8 * size_of::<L>() as u64;
  // The number of bits up to the highest one, and of the digits that hold them, one for zero.
  // A negative integer has its top logical bit set. The storage may
  // continue its sign through the rest of the last limb and beyond it.
  let bit_len = match negative_width {
    Some(bits) => u64::from(bits),
    None => match limbs.iter().rposition(|&limb| limb.into() != 0) {
      Some(top) => {
        top as u64 * limb_bits + u64::from(u128::BITS - limbs[top].into().leading_zeros())
      }
      None => 0,
    },
  };
  let count = bit_len.div_ceil(u64::from(shift)).max(1);
  let prefix = match (f.alternate(), shift) {
    (false, _) => "",
    (true, 1) => "0b",
    (true, 3) => "0o",
    (true, _) => "0x",
  };
  let sign = f.sign_plus().then_some('+');
  let digits = DIGITS[usize::from(upper)];
  // A count beyond `usize` exceeds every width, so the saturated length pads nothing either.
  let len = usize::try_from(count).unwrap_or(usize::MAX);
  pad(f, sign, prefix, len, |f| {
    let mut buf = [0; 64];
    let mut remaining = count;
    while remaining > 0 {
      let chunk = remaining.min(64) as usize;
      for slot in &mut buf[..chunk] {
        remaining -= 1;
        let at = remaining * u64::from(shift);
        let width = u64::from(shift).min(bit_len - at) as u32;
        *slot = digits[digit_at(limbs, at, width)];
      }
      f.write_str(ascii(&buf[..chunk])?)?;
    }
    Ok(())
  })
}

/// The `shift` bits of `limbs` from bit `index` up, at most 4, read as one digit: a digit across
/// two limbs, as an octal digit can be, takes its top bits from the next limb, and the bits past
/// the last limb are zeros.
fn digit_at<L: Copy + Into<u128>>(limbs: &[L], index: u64, shift: u32) -> usize {
  let limb_bits = 8 * size_of::<L>() as u64;
  let (limb, offset) = ((index / limb_bits) as usize, (index % limb_bits) as u32);
  let read = |k: usize| limbs.get(k).map_or(0, |&limb| limb.into());
  let mut bits = read(limb) >> offset;
  // The shift is below `limb_bits`, as `offset` is above `limb_bits - shift`, and above zero.
  if u64::from(offset + shift) > limb_bits {
    bits |= read(limb + 1) << (limb_bits as u32 - offset);
  }
  (bits & ((1 << shift) - 1)) as usize
}

/// Writes the integer whose magnitude has the decimal digits `digits`, without leading zeros (zero
/// is a single `0`), negative if `negative`, in scientific notation with `marker`, `e` or `E`, as
/// the exponent formats of the native integers write it, padded as [`pad`] pads it. The mantissa
/// is the first digit and, after a point, the other digits without their trailing zeros, or with a
/// precision `p`, exactly `p` digits: zeros added to fill them, or the digits rounded half to even
/// on the first dropped digit and whether a later one is not zero, which can carry into the
/// exponent, as `999` at a precision of 1 gives `1.0e3`. The exponent is the number of digits
/// after the first. The added zeros are written in chunks. The input is the decimal text of
/// an integer with fewer than `2^32` bits.
pub(crate) fn write_integer_exp(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &[u8],
  marker: u8,
) -> fmt::Result {
  debug_assert!(!digits.is_empty());
  write_integer_exp_from(f, negative, digits, marker)
}

/// A nonempty decimal magnitude, indexed from the most significant digit.
/// A stream can exceed usize on a target with 16-bit pointers.
pub(crate) trait DecimalSource {
  fn digits(&self) -> u32;
  fn digit(&self, index: u32) -> u8;
  /// The last digit different from `byte` in the first `end` digits.
  fn last_other(&self, end: u32, byte: u8) -> Option<u32>;
  fn write_range(&self, f: &mut Formatter<'_>, start: u32, end: u32) -> fmt::Result;
}

impl DecimalSource for [u8] {
  fn digits(&self) -> u32 {
    self.len() as u32
  }

  fn digit(&self, index: u32) -> u8 {
    self[index as usize]
  }

  fn last_other(&self, end: u32, byte: u8) -> Option<u32> {
    self[..end as usize]
      .iter()
      .rposition(|&d| d != byte)
      .map(|i| i as u32)
  }

  fn write_range(&self, f: &mut Formatter<'_>, start: u32, end: u32) -> fmt::Result {
    f.write_str(ascii(&self[start as usize..end as usize])?)
  }
}

/// Round once, before computing the padding. A carry changes at most one
/// non-nine digit and replaces the remaining kept digits with zeros.
pub(crate) fn write_integer_exp_from<D: DecimalSource + ?Sized>(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &D,
  marker: u8,
) -> fmt::Result {
  let count = digits.digits();
  let mut exponent = count - 1;
  let mut lead = digits.digit(0);
  let mut end = count;
  let mut bumped = None;
  let mut zeros = 0;
  match f.precision() {
    None => end = digits.last_other(count, b'0').map_or(1, |i| i + 1),
    Some(p) if p as u64 >= u64::from(exponent) => zeros = p - exponent as usize,
    Some(p) => {
      end = p as u32 + 1;
      let next = digits.digit(end);
      let up = next > b'5'
        || (next == b'5'
          && (digits.digit(end - 1) & 1 != 0 || digits.last_other(count, b'0') > Some(end)));
      if up {
        match digits.last_other(end, b'9') {
          None => {
            lead = b'1';
            exponent += 1;
            end = 1;
            zeros = p;
          }
          Some(0) => {
            lead += 1;
            end = 1;
            zeros = p;
          }
          Some(i) => {
            bumped = Some(digits.digit(i) + 1);
            end = i;
            zeros = p - i as usize;
          }
        }
      }
    }
  }
  let fraction_len = f
    .precision()
    .unwrap_or_else(|| usize::try_from(end - 1).unwrap_or(usize::MAX));
  let mut buf = [0; EXPONENT_LEN];
  let text = exponent_text(&mut buf, marker, exponent)?;
  let sign = if negative {
    Some('-')
  } else {
    f.sign_plus().then_some('+')
  };
  pad(f, sign, "", exp_body_len(fraction_len, text.len()), |f| {
    f.write_char(char::from(lead))?;
    if fraction_len > 0 {
      f.write_char('.')?;
      digits.write_range(f, 1, end)?;
      if let Some(digit) = bumped {
        f.write_char(char::from(digit))?;
      }
      write_zeros(f, zeros)?;
    }
    f.write_str(text)
  })
}

/// The length of the text of an exponent format after its sign: the lead digit, the point and the
/// `fraction_len` digits after it if there are any, and the `exponent_len` bytes of the marker and
/// the exponent. It saturates at `usize::MAX`, as the standard library saturates the length of a
/// formatted number: the largest precision, `u16::MAX`, is `usize::MAX` on a 16-bit target, where
/// no width exceeds the saturated length, so nothing is padded.
pub(crate) const fn exp_body_len(fraction_len: usize, exponent_len: usize) -> usize {
  let point_and_fraction = if fraction_len > 0 {
    fraction_len.saturating_add(1)
  } else {
    0
  };
  point_and_fraction
    .saturating_add(1)
    .saturating_add(exponent_len)
}

/// Writes `marker` and the decimal digits of `exponent`, which has at most 10 of them, to the end
/// of `buf`, and returns them as a string.
fn exponent_text(
  buf: &mut [u8; EXPONENT_LEN],
  marker: u8,
  mut exponent: u32,
) -> Result<&str, fmt::Error> {
  let mut start = EXPONENT_LEN;
  loop {
    start -= 1;
    buf[start] = b'0' + (exponent % 10) as u8;
    exponent /= 10;
    if exponent == 0 {
      break;
    }
  }
  start -= 1;
  buf[start] = marker;
  ascii(&buf[start..])
}

/// Writes `sign`, the ASCII `prefix` and a body of `len` bytes, which `body` writes, padded to the
/// width of `f` as `Formatter::pad_integral` pads an integer: with the `0` flag, zeros between the
/// prefix and the body, written in chunks; otherwise the fill of `f` on the side that its alignment
/// gives, right by default, and for the center half of it before the text and the rest after.
/// The caller decides the sign and the prefix, such as `+` for the `+` flag and `0x` for `#`.
pub(crate) fn pad(
  f: &mut Formatter<'_>,
  sign: Option<char>,
  prefix: &str,
  len: usize,
  body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
  pad_with(f, sign, prefix, f.sign_aware_zero_pad(), len, body)
}

/// Writes `sign`, `prefix` and a body of `len` bytes padded to the width of `f`, inserting zeros
/// between `prefix` and `body` only when `zero_pad` is `true` and otherwise padding with the fill
/// and alignment of `f`.
fn pad_with(
  f: &mut Formatter<'_>,
  sign: Option<char>,
  prefix: &str,
  zero_pad: bool,
  len: usize,
  body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
  let text_len = usize::from(sign.is_some())
    .saturating_add(prefix.len())
    .saturating_add(len);
  let padding = match f.width() {
    Some(width) => width.saturating_sub(text_len),
    None => 0,
  };
  if padding == 0 {
    write_prefix(f, sign, prefix)?;
    return body(f);
  }

  if zero_pad {
    write_prefix(f, sign, prefix)?;
    write_zeros(f, padding)?;
    return body(f);
  }

  let (before, after) = match f.align() {
    Some(Alignment::Left) => (0, padding),
    Some(Alignment::Center) => (padding / 2, padding - padding / 2),
    Some(Alignment::Right) | None => (padding, 0),
  };
  let fill = f.fill();
  write_fill(f, fill, before)?;
  write_prefix(f, sign, prefix)?;
  body(f)?;
  write_fill(f, fill, after)
}

/// Writes the `2 * ceil(bits / 8)` hexadecimal digits of `bits` bits, most significant first, in
/// uppercase if `upper` and lowercase otherwise, reading 64-bit words from `word` with bits from
/// `bits` up masked to zero, and streaming through a 64-byte stack buffer regardless of width.
/// Zero bits write no digits. Formatter width, fill and alignment are ignored.
pub(crate) fn write_fixed_hex_digits(
  bits: u32,
  upper: bool,
  word: impl Fn(usize) -> u64,
  f: &mut Formatter<'_>,
) -> fmt::Result {
  let bits = u64::from(bits);
  // The digits still to write, two for each byte of the width, counted in `u64`, which holds the
  // count of every width below `2^32` bits. Digit `k` holds bits `4k` to `4k + 3`, in word
  // `k / 16`.
  let mut digits = 2 * bits.div_ceil(8);
  let mut buf = [0u8; 64];
  let mut len = 0;
  while digits > 0 {
    let index = (digits - 1) / 16;
    // The bits of the word from `bits` up count as zeros.
    let valid = bits.saturating_sub(64 * index);
    let mask = if valid >= 64 {
      u64::MAX
    } else {
      (1 << valid) - 1
    };
    let current = word(usize::try_from(index).map_err(|_| fmt::Error)?) & mask;
    let in_word = (digits - 16 * index) as usize;
    let mut chunk = [0u8; 16];
    if in_word > 8 {
      chunk[..8].copy_from_slice(&eight_digits((current >> 32) as u32, upper));
    }
    chunk[8..].copy_from_slice(&eight_digits(current as u32, upper));
    let slice = &chunk[16 - in_word..];
    if len + slice.len() > buf.len() {
      f.write_str(ascii(&buf[..len])?)?;
      len = 0;
    }
    buf[len..len + slice.len()].copy_from_slice(slice);
    len += slice.len();
    digits = 16 * index;
  }
  if len > 0 {
    f.write_str(ascii(&buf[..len])?)?;
  }
  Ok(())
}

/// Writes `prefix` and a body of `len` bytes padded to the width, fill and alignment of `f`,
/// ignoring sign and zero-padding flags.
pub(crate) fn pad_fixed(
  f: &mut Formatter<'_>,
  prefix: &str,
  len: usize,
  body: impl FnOnce(&mut Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
  pad_with(f, None, prefix, false, len, body)
}

/// Writes the fixed-width hexadecimal digits of `bits` bits, preceded by `"0x"` when `prefix` is
/// `true`, in uppercase if `upper`, padded to the width, fill and alignment of `f` (ignoring
/// precision and the `+` and `0` flags, since the digits already have fixed width).
pub(crate) fn write_fixed_hex(
  bits: u32,
  prefix: bool,
  upper: bool,
  word: impl Fn(usize) -> u64,
  f: &mut Formatter<'_>,
) -> fmt::Result {
  let count = 2 * u64::from(bits.div_ceil(8));
  // A count beyond `usize` exceeds every width, so the saturated length pads nothing either.
  let len = usize::try_from(count).unwrap_or(usize::MAX);
  let prefix = if prefix { "0x" } else { "" };
  pad_fixed(f, prefix, len, |f| {
    write_fixed_hex_digits(bits, upper, word, f)
  })
}

/// Encodes the eight hexadecimal digits of `x`, most significant nibble first, in uppercase if
/// `upper` and lowercase otherwise.
#[inline]
pub(crate) const fn eight_digits(x: u32, upper: bool) -> [u8; 8] {
  let v = x as u64;
  let v = (v << 16 | v) & 0x0000_ffff_0000_ffff;
  let v = (v << 8 | v) & 0x00ff_00ff_00ff_00ff;
  let v = (v << 4 | v) & 0x0f0f_0f0f_0f0f_0f0f;
  // One in each byte whose digit is a letter.
  let letters = ((v + 0x0606_0606_0606_0606) >> 4) & 0x0101_0101_0101_0101;
  let step = if upper { 7 } else { 39 };
  (v + 0x3030_3030_3030_3030 + letters * step).to_be_bytes()
}

/// The value of `byte` as a hexadecimal digit of either case, or `None` for any other byte, among
/// them a sign, `_`, whitespace and every byte of a character outside ASCII.
#[inline]
pub(crate) fn hex_digit(byte: u8) -> Option<u64> {
  match byte {
    b'0'..=b'9' => Some(u64::from(byte - b'0')),
    b'a'..=b'f' => Some(u64::from(byte - b'a') + 10),
    b'A'..=b'F' => Some(u64::from(byte - b'A') + 10),
    _ => None,
  }
}

/// The 64-bit word at `index` of the value whose hexadecimal digits, most significant first, are
/// `digits`, every one of which [`hex_digit`] reads: the sixteen digits of the word, counted from
/// the end of the text, or as many of them as there are, and zero beyond the digits.
pub(crate) fn hex_word(digits: &[u8], index: usize) -> u64 {
  // The digits of the words below `index` end the text.
  let end = digits.len().saturating_sub(index.saturating_mul(16));
  let chunk = &digits[end.saturating_sub(16)..end];
  if let Some((hi, rest)) = chunk.split_first_chunk::<8>()
    && let Some((lo, [])) = rest.split_first_chunk::<8>()
  {
    let hi = crate::int::input::hex_eight(u64::from_be_bytes(*hi)).unwrap_or(0);
    let lo = crate::int::input::hex_eight(u64::from_be_bytes(*lo)).unwrap_or(0);
    return u64::from(hi) << 32 | u64::from(lo);
  }
  chunk
    .iter()
    .fold(0, |word, &digit| word << 4 | hex_digit(digit).unwrap_or(0))
}

/// Checks `text` against the fixed-width hexadecimal grammar of `bits` bits and returns the slice
/// of digits after the prefix, or the first rule broken, in order: `0x` or `0X` prefix;
/// `2 * ceil(bits / 8)` bytes after the prefix; every byte an ASCII hexadecimal digit of either
/// case; and every bit of the first byte at `bits` or above equal to zero.
pub(crate) fn check_fixed_hex(text: &[u8], bits: u32) -> Result<&[u8], ParseBitsError> {
  let digits = match text {
    [b'0', b'x' | b'X', digits @ ..] => digits,
    _ => return Err(ParseBitsError::Prefix),
  };
  // The digits of the width, counted in `u64`, which holds them and every length of a text, so
  // that no count overflows and no length is cast to `u32`.
  let count = 2 * u64::from(bits.div_ceil(8));
  if digits.len() as u64 != count {
    return Err(ParseBitsError::Length);
  }
  if !digits.iter().all(|&digit| hex_digit(digit).is_some()) {
    return Err(ParseBitsError::InvalidDigit);
  }
  // The first byte holds the bits of the width above its last whole byte, one to eight, and zeros
  // above them. Zero bits have no digits, and so no first byte.
  if let [high, low, ..] = digits {
    let first = hex_digit(*high).unwrap_or(0) << 4 | hex_digit(*low).unwrap_or(0);
    if first >> ((bits - 1) % 8 + 1) != 0 {
      return Err(ParseBitsError::Overflow);
    }
  }
  Ok(digits)
}

fn write_prefix(f: &mut Formatter<'_>, sign: Option<char>, prefix: &str) -> fmt::Result {
  if let Some(sign) = sign {
    f.write_char(sign)?;
  }
  f.write_str(prefix)
}

/// Writes `count` zeros, in chunks.
pub(crate) fn write_zeros(f: &mut Formatter<'_>, mut count: usize) -> fmt::Result {
  while count > 0 {
    let chunk = count.min(ZEROS.len());
    f.write_str(&ZEROS[..chunk])?;
    count -= chunk;
  }
  Ok(())
}

fn write_fill(f: &mut Formatter<'_>, fill: char, count: usize) -> fmt::Result {
  for _ in 0..count {
    f.write_char(fill)?;
  }
  Ok(())
}

/// Views bytes that are always ASCII, such as the digits produced by the integer core, as a string.
pub(crate) const fn ascii(digits: &[u8]) -> Result<&str, fmt::Error> {
  match core::str::from_utf8(digits) {
    Ok(text) => Ok(text),
    Err(_) => Err(fmt::Error),
  }
}

/// The pieces of the text of a decimal or a float, in output order.
pub(crate) struct Parts<'a> {
  pub(crate) sign: Option<char>,
  pub(crate) integral: &'a str,
  /// Zeros after `integral` that the magnitude digits do not contain, as in `100e-156` for the
  /// digit `1` in engineering notation.
  pub(crate) integral_zeros: usize,
  /// Zeros between the decimal point and `fraction` that the magnitude digits do not contain, as
  /// in `0.05` for the digits `5`.
  pub(crate) leading_zeros: usize,
  /// Fraction digits from the magnitude, ending at the last nonzero digit.
  pub(crate) fraction: &'a str,
  /// Zeros after `fraction` requested by the precision, the scale of a [`Scaled`](crate::Scaled),
  /// or `Debug` of a whole float.
  pub(crate) trailing_zeros: usize,
  /// The marker and value of the exponent of scientific notation, as in `e-4`, after the digits.
  pub(crate) exponent: Option<&'a str>,
}

impl Parts<'_> {
  fn fraction_len(&self) -> usize {
    self
      .leading_zeros
      .saturating_add(self.fraction.len())
      .saturating_add(self.trailing_zeros)
  }

  /// The length of the text after the sign.
  fn digits_len(&self) -> usize {
    let point = match self.fraction_len() {
      0 => 0,
      len => len.saturating_add(1),
    };
    self
      .integral
      .len()
      .saturating_add(self.integral_zeros)
      .saturating_add(point)
      .saturating_add(self.exponent.map_or(0, str::len))
  }

  fn write_digits(&self, f: &mut Formatter<'_>) -> fmt::Result {
    f.write_str(self.integral)?;
    write_zeros(f, self.integral_zeros)?;
    if self.fraction_len() > 0 {
      f.write_char('.')?;
      write_zeros(f, self.leading_zeros)?;
      f.write_str(self.fraction)?;
      write_zeros(f, self.trailing_zeros)?;
    }
    if let Some(exponent) = self.exponent {
      f.write_str(exponent)?;
    }
    Ok(())
  }
}

/// Writes `parts` with the width, fill, alignment and `0` flag of `f`, as an integer is padded.
pub(crate) fn write_parts(f: &mut Formatter<'_>, parts: &Parts<'_>) -> fmt::Result {
  pad(f, parts.sign, "", parts.digits_len(), |f| {
    parts.write_digits(f)
  })
}

/// Writes `marker` and `exponent`, as in `e-4`, to the end of `buf` and returns them as a string.
/// Requires `buf` to hold them.
pub(crate) fn signed_exponent_text(
  buf: &mut [u8],
  marker: u8,
  exponent: i32,
) -> Result<&str, fmt::Error> {
  let mut start = buf.len();
  let mut magnitude = exponent.unsigned_abs();
  loop {
    start -= 1;
    buf[start] = b'0' + (magnitude % 10) as u8;
    magnitude /= 10;
    if magnitude == 0 {
      break;
    }
  }
  if exponent < 0 {
    start -= 1;
    buf[start] = b'-';
  }
  start -= 1;
  buf[start] = marker;
  ascii(&buf[start..])
}
