//! Integer input in logical most-significant-first order. A scan borrows
//! its source and records only the significant prefix and its boundary.

use core::num::ParseIntError;

use super::parse_errors;

/// Word `index` from the low end of a byte field, zero padded above
/// the field. A storage may request more words than the field holds.
#[inline]
pub(crate) const fn byte_word(bytes: &[u8], big_endian: bool, index: usize) -> u64 {
  let offset = index.saturating_mul(8);
  if offset >= bytes.len() {
    return 0;
  }
  let mut word = [0; 8];
  if big_endian {
    let end = bytes.len() - offset;
    let rest = bytes.split_at(end).0;
    if let Some(full) = rest.last_chunk::<8>() {
      return u64::from_be_bytes(*full);
    }
    word.split_at_mut(8 - end).1.copy_from_slice(rest);
    u64::from_be_bytes(word)
  } else {
    let rest = bytes.split_at(offset).1;
    if let Some(full) = rest.first_chunk::<8>() {
      return u64::from_le_bytes(*full);
    }
    word.split_at_mut(rest.len()).0.copy_from_slice(rest);
    u64::from_le_bytes(word)
  }
}

#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
pub(crate) const LEAF: usize = 32;

/// The upper bound is exclusive at 2^exponent, except for a negative
/// signed magnitude, for which the power itself is representable.
#[derive(Clone, Copy)]
pub(crate) struct Limit {
  pub(crate) exponent: u32,
  pub(crate) inclusive: bool,
  pub(crate) negative: bool,
}

impl Limit {
  pub(crate) const fn new(bits: u32, signed: bool, negative: bool) -> Self {
    Self {
      exponent: if signed { bits.saturating_sub(1) } else { bits },
      inclusive: negative && bits != 0,
      negative,
    }
  }

  pub(crate) const fn capacity(self) -> u32 {
    self.exponent + self.inclusive as u32
  }

  pub(crate) const fn accepts(self, width: u64, single: bool) -> bool {
    width <= self.exponent as u64 || (self.inclusive && width == self.exponent as u64 + 1 && single)
  }

  pub(crate) const fn scalar(self, value: u128) -> bool {
    self.accepts(
      (128 - value.leading_zeros()) as u64,
      value.is_power_of_two(),
    )
  }

  pub(crate) const fn overflow(self) -> ParseIntError {
    parse_errors::overflow(self.negative)
  }
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
  Text,
  Literal,
  Big,
  Little,
}

#[derive(Clone, Copy)]
pub(crate) struct Input<'a> {
  pub(crate) bytes: &'a [u8],
  pub(crate) radix: u32,
  pub(crate) kind: Kind,
}

/// Positions are in logical order. `end` excludes the first invalid byte.
/// A count above the supplied cap proves overflow without reading a suffix.
#[derive(Clone, Copy)]
pub(crate) struct Scan {
  pub(crate) start: usize,
  pub(crate) end: usize,
  pub(crate) count: u64,
  pub(crate) any: bool,
  pub(crate) scalar: Option<u128>,
  first: u32,
  single: bool,
}

impl Scan {
  /// Check the count before multiplying. Literal validation can have
  /// visited a whole token even if the first few digits already overflow.
  pub(crate) const fn fits_binary(self, shift: u32, limit: Limit) -> bool {
    if self.count == 0 {
      return true;
    }
    self.count <= limit.capacity().div_ceil(shift) as u64
      && limit.accepts(
        (self.count - 1) * shift as u64 + (32 - self.first.leading_zeros()) as u64,
        self.single,
      )
  }
}

pub(crate) const SKIP: u32 = 256;
pub(crate) const INVALID: u32 = 257;

/// A single range check covers malformed bytes and digits too large
/// for the radix. The sentinel exceeds every text radix.
pub(crate) const ASCII_DIGIT: [u8; 256] = {
  let mut digits = [u8::MAX; 256];
  let mut i = 0;
  while i < digits.len() {
    if let Some(d) = (i as u8 as char).to_digit(36) {
      digits[i] = d as u8;
    }
    i += 1;
  }
  digits
};

impl<'a> Input<'a> {
  pub(crate) const fn text(bytes: &'a [u8], radix: u32, separated: bool) -> Self {
    Self {
      bytes,
      radix,
      kind: if separated { Kind::Literal } else { Kind::Text },
    }
  }

  pub(crate) const fn raw(bytes: &'a [u8], radix: u32, be: bool) -> Self {
    Self {
      bytes,
      radix,
      kind: if be { Kind::Big } else { Kind::Little },
    }
  }

  #[inline]
  pub(crate) const fn string(
    bytes: &'a [u8],
    radix: u32,
    bits: u32,
    signed: bool,
  ) -> Result<(Self, Limit), ParseIntError> {
    let (negative, digits) = match bytes {
      [] => return Err(parse_errors::EMPTY),
      [b'+' | b'-'] => return Err(parse_errors::INVALID_DIGIT),
      [b'+', tail @ ..] => (false, tail),
      [b'-', tail @ ..] if signed => (true, tail),
      digits => (false, digits),
    };
    Ok((
      Self::text(digits, radix, false),
      Limit::new(bits, signed, negative),
    ))
  }

  #[cfg(any(
    test,
    feature = "std",
    feature = "alloc",
    not(target_pointer_width = "16")
  ))]
  pub(crate) const fn is_raw(self) -> bool {
    matches!(self.kind, Kind::Big | Kind::Little)
  }

  pub(crate) const fn decimal_text(self) -> bool {
    self.radix == 10 && matches!(self.kind, Kind::Text)
  }

  /// Keep padding out of the first group. Even a single leading zero
  /// could turn a full group into two, costing another array product.
  #[inline]
  pub(crate) const fn plain_start(self, known: Option<Scan>) -> usize {
    if let Some(scan) = known {
      return scan.start;
    }
    let mut i = 0;
    while i < self.bytes.len() {
      let padding = match self.kind {
        Kind::Text => self.bytes[i] == b'0',
        Kind::Literal => matches!(self.bytes[i], b'0' | b'_'),
        Kind::Big => self.bytes[i] == 0,
        Kind::Little => self.bytes[self.bytes.len() - 1 - i] == 0,
      };
      if !padding {
        break;
      }
      i += 1;
    }
    i
  }

  #[inline]
  pub(crate) const fn digit(self, pos: usize) -> u32 {
    let d = match self.kind {
      Kind::Big => self.bytes[pos] as u32,
      Kind::Little => self.bytes[self.bytes.len() - 1 - pos] as u32,
      Kind::Text | Kind::Literal => {
        let b = self.bytes[pos];
        if matches!(self.kind, Kind::Literal) && b == b'_' {
          return SKIP;
        }
        if b.is_ascii_digit() {
          (b - b'0') as u32
        } else {
          let letter = (b | 32).wrapping_sub(b'a');
          if letter >= 26 {
            return INVALID;
          }
          letter as u32 + 10
        }
      }
    };
    if d < self.radix { d } else { INVALID }
  }

  /// Validate a byte before counting it. A later invalid byte cannot
  /// override overflow of the valid prefix. On a spilling call retain a
  /// scalar while it fits, so short inputs never need a work block.
  pub(crate) const fn scan<const SCALAR: bool>(self, cap: u64) -> Scan {
    let mut s = Scan {
      start: 0,
      end: 0,
      count: 0,
      any: false,
      first: 0,
      single: false,
      scalar: if SCALAR { Some(0) } else { None },
    };
    let mut swar = self.decimal_text();
    if swar {
      while s.end + 8 <= self.bytes.len()
        && u64::from_le_bytes([
          self.bytes[s.end],
          self.bytes[s.end + 1],
          self.bytes[s.end + 2],
          self.bytes[s.end + 3],
          self.bytes[s.end + 4],
          self.bytes[s.end + 5],
          self.bytes[s.end + 6],
          self.bytes[s.end + 7],
        ]) == 0x3030_3030_3030_3030
      {
        s.any = true;
        s.end += 8;
      }
    }
    while s.end < self.bytes.len() {
      if swar && s.count != 0 && (!SCALAR || s.scalar.is_none()) {
        while s.end + 8 <= self.bytes.len() && cap - s.count >= 8 {
          let word = u64::from_le_bytes([
            self.bytes[s.end],
            self.bytes[s.end + 1],
            self.bytes[s.end + 2],
            self.bytes[s.end + 3],
            self.bytes[s.end + 4],
            self.bytes[s.end + 5],
            self.bytes[s.end + 6],
            self.bytes[s.end + 7],
          ]);
          let digits = word.wrapping_sub(0x3030_3030_3030_3030);
          if (digits | word.wrapping_add(0x4646_4646_4646_4646)) & 0x8080_8080_8080_8080 != 0 {
            swar = false;
            break;
          }
          if digits != 0 {
            s.single = false;
          }
          s.end += 8;
          s.count += 8;
        }
        if s.end == self.bytes.len() {
          break;
        }
      }
      let d = self.digit(s.end);
      if d == INVALID {
        break;
      }
      s.end += 1;
      if d == SKIP {
        continue;
      }
      s.any = true;
      if s.count == 0 {
        if d == 0 {
          continue;
        }
        s.first = d;
        s.single = d.is_power_of_two();
        s.start = s.end - 1;
      } else if d != 0 {
        s.single = false;
      }
      s.count += 1;
      if s.count > cap {
        break;
      }
      if SCALAR && let Some(x) = s.scalar {
        s.scalar = match x.checked_mul(self.radix as u128) {
          Some(product) => product.checked_add(d as u128),
          None => None,
        };
      }
    }
    if s.count == 0 {
      s.start = s.end;
    }
    s
  }

  /// Read up to `width` digits. On an invalid byte, pos stays on that
  /// byte and the pending group still participates in the range check.
  #[inline]
  pub(crate) const fn group<const DECIMAL: bool>(
    self,
    pos: &mut usize,
    end: usize,
    width: u32,
  ) -> (u64, u32) {
    let mut chunk = 0u64;
    let mut count = 0;
    if DECIMAL {
      while width - count >= 8 && end - *pos >= 8 {
        let Some(group) = decimal_eight_at(self.bytes, *pos) else {
          break;
        };
        chunk = chunk * 100_000_000 + group;
        count += 8;
        *pos += 8;
      }
    }
    while count < width && *pos < end {
      if DECIMAL {
        let d = self.bytes[*pos].wrapping_sub(b'0');
        if d > 9 {
          break;
        }
        chunk = chunk * 10 + d as u64;
      } else {
        let d = self.digit(*pos);
        if d == INVALID {
          break;
        }
        if d == SKIP {
          *pos += 1;
          continue;
        }
        chunk = chunk * self.radix as u64 + d as u64;
      }
      count += 1;
      *pos += 1;
    }
    (chunk, count)
  }
}

/// Reads eight consecutive ASCII digits, or `None` if a separator or
/// another non-digit occurs. Requires eight bytes starting at `i`.
#[inline]
pub(crate) const fn decimal_eight_at(b: &[u8], i: usize) -> Option<u64> {
  decimal_eight(u64::from_le_bytes([
    b[i],
    b[i + 1],
    b[i + 2],
    b[i + 3],
    b[i + 4],
    b[i + 5],
    b[i + 6],
    b[i + 7],
  ]))
}

/// Reads nineteen already-validated ASCII decimal digits starting at `i`.
#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
#[inline]
pub(crate) const fn decimal_nineteen_at(b: &[u8], i: usize) -> u64 {
  let hi = u64::from_le_bytes([
    b[i],
    b[i + 1],
    b[i + 2],
    b[i + 3],
    b[i + 4],
    b[i + 5],
    b[i + 6],
    b[i + 7],
  ])
  .wrapping_sub(0x3030_3030_3030_3030);
  let lo = u64::from_le_bytes([
    b[i + 8],
    b[i + 9],
    b[i + 10],
    b[i + 11],
    b[i + 12],
    b[i + 13],
    b[i + 14],
    b[i + 15],
  ])
  .wrapping_sub(0x3030_3030_3030_3030);
  let last =
    (b[i + 16] - b'0') as u64 * 100 + (b[i + 17] - b'0') as u64 * 10 + (b[i + 18] - b'0') as u64;
  join_eight(hi) * 100_000_000_000 + join_eight(lo) * 1000 + last
}

/// All eight lanes are ASCII digits exactly when neither biased
/// expression has a high bit. At the first bad byte, the valid lower
/// bytes can have propagated neither a carry nor a borrow into it.
#[inline]
const fn decimal_eight(word: u64) -> Option<u64> {
  let digits = word.wrapping_sub(0x3030_3030_3030_3030);
  if (digits | word.wrapping_add(0x4646_4646_4646_4646)) & 0x8080_8080_8080_8080 != 0 {
    return None;
  }
  Some(join_eight(digits))
}

/// The first (most significant) digit occupies the low byte.
#[inline]
const fn join_eight(digits: u64) -> u64 {
  // Adjacent digits give two-digit lanes, then four and eight.
  let pairs = (digits * 10 + (digits >> 8)) & 0x00ff_00ff_00ff_00ff;
  let quads = (pairs * 100 + (pairs >> 16)) & 0x0000_ffff_0000_ffff;
  (quads & 0xffff) * 10_000 + (quads >> 32)
}

/// A complete big-endian group of raw digits. A byte at least 128
/// sets its own high bit, and adding 118 sets it for 10 through 127.
/// No valid lower byte carries into its neighbor.
#[inline]
pub(crate) const fn raw_decimal_group(group: &[u8; 19]) -> Option<u64> {
  const BIAS: u64 = 0x7676_7676_7676_7676;
  let (pairs, tail) = group.as_chunks::<8>();
  let hi = u64::from_le_bytes(pairs[0]);
  let lo = u64::from_le_bytes(pairs[1]);
  let bad = hi | lo | hi.wrapping_add(BIAS) | lo.wrapping_add(BIAS);
  if bad & 0x8080_8080_8080_8080 != 0 || tail[0] > 9 || tail[1] > 9 || tail[2] > 9 {
    return None;
  }
  let last = tail[0] as u64 * 100 + tail[1] as u64 * 10 + tail[2] as u64;
  Some(join_eight(hi) * 100_000_000_000 + join_eight(lo) * 1000 + last)
}

/// Eight ASCII hex digits, most significant first. The high bits of
/// each pair of biased sums differ only inside the corresponding range.
/// Fold case only for letters, since 0x10 | 0x20 would pass as '0'.
/// Mask to seven bits to prevent carries and check the high bits separately.
#[inline]
pub(crate) const fn hex_eight(word: u64) -> Option<u32> {
  let ascii = word & 0x7f7f_7f7f_7f7f_7f7f;
  let digit = (ascii + 0x5050_5050_5050_5050) ^ (ascii + 0x4646_4646_4646_4646);
  let folded = ascii | 0x2020_2020_2020_2020;
  let letter = (folded + 0x1f1f_1f1f_1f1f_1f1f) ^ (folded + 0x1919_1919_1919_1919);
  if (word | !(digit | letter)) & 0x8080_8080_8080_8080 != 0 {
    return None;
  }
  // The low nibble of a letter is 1..=6. Bit six distinguishes it
  // from a decimal digit. Join adjacent nibbles, then bytes, then pairs.
  let digits = (word & 0x0f0f_0f0f_0f0f_0f0f) + ((word >> 6) & 0x0101_0101_0101_0101) * 9;
  let pairs = (digits | (digits >> 4)) & 0x00ff_00ff_00ff_00ff;
  let quads = (pairs | (pairs >> 8)) & 0x0000_ffff_0000_ffff;
  Some((quads | (quads >> 16)) as u32)
}

/// The power and digit count of one working word, 64 or 128 bits.
#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
#[derive(Clone, Copy)]
pub(crate) struct Group {
  pub(crate) power: u128,
  pub(crate) width: u32,
}

#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
#[derive(Clone, Copy)]
pub(crate) struct Plan {
  pub(crate) group: Group,
  pub(crate) scan: Scan,
  /// Upper bound on the significant width of an accepted value.
  pub(crate) bits: u32,
}

#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
impl Group {
  /// One more significant digit would force at least C^ceil(M/log2_floor(C)).
  pub(crate) const fn cap(self, limit: Limit) -> u64 {
    limit.capacity().div_ceil(self.power.ilog2()) as u64 * self.width as u64
  }

  pub(crate) const fn slots(self, scan: Scan) -> usize {
    scan.count.div_ceil(self.width as u64) as usize
  }
}

/// One group at the same boundary at which the streaming API checks
/// overflow. Invalid digits stop the iterator immediately, even in a group.
#[derive(Clone, Copy)]
pub(crate) struct Chunk {
  pub(crate) scale: u64,
  pub(crate) value: u64,
}

pub(crate) struct Stream<I> {
  digits: I,
  base: u64,
  pub(crate) be: bool,
  pub(crate) bits: u32,
  pub(crate) factor: u64,
  width: u32,
  done: bool,
}

/// A scalar prefix and the group that first needs a larger accumulator.
/// For little endian, `gap` counts full groups since the last live weight.
pub(crate) struct Seed {
  pub(crate) value: u128,
  pub(crate) weight: u128,
  pub(crate) gap: u32,
  pub(crate) pending: Option<Chunk>,
}

impl<I: Iterator<Item = u64>> Stream<I> {
  pub(crate) const fn new(digits: I, base: u64, be: bool, bits: u32) -> Self {
    let (factor, width) = super::output::chunk_of(base);
    Self {
      digits,
      base,
      be,
      bits,
      factor,
      width,
      done: false,
    }
  }

  /// A partial last group consumes the first None and must not poll again.
  pub(crate) fn next_chunk(&mut self) -> Result<Option<Chunk>, ()> {
    if self.done {
      return Ok(None);
    }
    let (mut scale, mut value) = (1, 0);
    for _ in 0..self.width {
      let Some(digit) = self.digits.next() else {
        self.done = true;
        break;
      };
      if digit >= self.base {
        return Err(());
      }
      if self.be {
        value = value * self.base + digit;
      } else {
        value += digit * scale;
      }
      scale *= self.base;
    }
    Ok((scale != 1).then_some(Chunk { scale, value }))
  }

  /// Postpone multiplying a little-endian weight until the next
  /// nonzero group. A tail of zeros takes no magnitude operations.
  pub(crate) fn scalar(&mut self) -> Option<Seed> {
    let mut seed = Seed {
      value: 0,
      weight: 1,
      gap: 0,
      pending: None,
    };
    let limit = Limit::new(self.bits, false, false);
    while let Some(chunk) = self.next_chunk().ok()? {
      let next = if self.be {
        if seed.value == 0 && chunk.value == 0 {
          continue;
        }
        seed
          .value
          .checked_mul(chunk.scale as u128)
          .and_then(|n| n.checked_add(chunk.value as u128))
      } else {
        if chunk.value == 0 {
          seed.gap = seed.gap.saturating_add(1);
          continue;
        }
        if self.past_weight(seed.gap) {
          return None;
        }
        while seed.gap != 0 {
          let Some(next) = seed.weight.checked_mul(self.factor as u128) else {
            break;
          };
          seed.weight = next;
          seed.gap -= 1;
        }
        if seed.gap != 0 {
          None
        } else {
          seed
            .weight
            .checked_mul(chunk.value as u128)
            .and_then(|n| n.checked_add(seed.value))
        }
      };
      let Some(value) = next else {
        if self.bits <= 128 {
          return None;
        }
        seed.pending = Some(chunk);
        return Some(seed);
      };
      if !limit.scalar(value) {
        return None;
      }
      seed.value = value;
      if !self.be {
        seed.gap = 1;
      }
    }
    Some(seed)
  }

  /// Every still-pending full group multiplies a positive weight by at
  /// least 2^floor(log2 factor). Saturating the count cannot hide excess.
  pub(crate) const fn past_weight(&self, gap: u32) -> bool {
    gap as u64 * self.factor.ilog2() as u64 >= self.bits as u64
  }

  /// For a binary base, append groups from low positions upward. In
  /// big endian reverse the bits of each group so the whole result can
  /// be reversed once, after its significant length becomes known.
  pub(crate) fn next_bits(&mut self, pos: &mut u32) -> Result<Option<(u32, u64)>, ()> {
    while let Some(chunk) = self.next_chunk()? {
      let width = chunk.scale.trailing_zeros();
      let live = u64::BITS - chunk.value.leading_zeros();
      let start = *pos;
      if self.be {
        let take = if start == 0 { live } else { width };
        if take == 0 {
          continue;
        }
        if take > self.bits - start {
          return Err(());
        }
        *pos += take;
        return Ok(Some((start, chunk.value.reverse_bits() >> (64 - take))));
      }
      if live > self.bits - start {
        return Err(());
      }
      *pos = start.saturating_add(width).min(self.bits);
      if live != 0 {
        return Ok(Some((start, chunk.value)));
      }
    }
    Ok(None)
  }
}

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
