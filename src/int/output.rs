//! Shared radix conversion parameters and consumers of little-endian chunks.

use core::fmt::{self, Formatter};

use crate::format::{self, DecimalSource};

/// The tree pays for its powers from 32 significant working words.
pub(crate) const TREE_WORDS: usize = 32;
pub(crate) const LEAF: usize = 16;

/// Two decimal digits, including a leading zero, in display order.
pub(crate) const DECIMAL_PAIRS: [[u8; 2]; 100] = {
  let mut pairs = [[0; 2]; 100];
  let mut i = 0;
  while i < pairs.len() {
    pairs[i] = [b'0' + i as u8 / 10, b'0' + i as u8 % 10];
    i += 1;
  }
  pairs
};

#[inline]
const fn pair(x: u32, buf: &mut [u8], at: usize) {
  let [a, b] = DECIMAL_PAIRS[x as usize];
  buf[at] = a;
  buf[at + 1] = b;
}

#[inline]
const fn four(x: u32, buf: &mut [u8], at: usize) {
  pair(x / 100, buf, at);
  pair(x % 100, buf, at + 2);
}

/// Writes a word at the end of `buf`, which must hold its digits. Only the
/// leading pair may lose a zero, and zero itself occupies one byte.
#[inline]
pub(crate) const fn decimal_word(mut x: u64, buf: &mut [u8]) -> usize {
  let mut start = buf.len();
  // At most two divisions in u64, even where each is a library call.
  while x > u32::MAX as u64 {
    let q = x / 100_000_000;
    let low = (x - q * 100_000_000) as u32;
    start -= 8;
    four(low / 10_000, buf, start);
    four(low % 10_000, buf, start + 4);
    x = q;
  }
  let mut x = x as u32;
  while x >= 10_000 {
    start -= 4;
    four(x % 10_000, buf, start);
    x /= 10_000;
  }
  if x >= 100 {
    start -= 2;
    pair(x % 100, buf, start);
    x /= 100;
  }
  if x < 10 {
    start -= 1;
    buf[start] = b'0' + x as u8;
  } else {
    start -= 2;
    pair(x, buf, start);
  }
  start
}

/// The largest power of two at most floor(2k/3), for k >= 2. Thus each
/// child has at least a third of the slots and neither has more than 2k/3.
pub(crate) const fn low_span(k: usize) -> usize {
  1 << (k - k.div_ceil(3)).ilog2()
}

/// All chunks below the top have exactly `width` digits, including zero chunks.
pub(crate) trait ChunkSink {
  type Result;
  fn write<L: Copy + Into<u128>>(&mut self, chunks: &[L], width: u32) -> Self::Result;
}

pub(crate) struct Decimal<'a, 'b> {
  pub(crate) f: &'a mut Formatter<'b>,
  pub(crate) negative: bool,
  pub(crate) marker: Option<u8>,
}

impl Decimal<'_, '_> {
  pub(crate) fn bytes(&mut self, digits: &[u8]) -> fmt::Result {
    match self.marker {
      Some(marker) => format::write_integer_exp(self.f, self.negative, digits, marker),
      None => self
        .f
        .pad_integral(!self.negative, "", format::ascii(digits)?),
    }
  }

  pub(crate) fn scalar(&mut self, x: u128) -> fmt::Result {
    let mut bytes = [0; 39];
    let start = super::u128::write_digits(x, &mut bytes);
    self.bytes(&bytes[start..])
  }

  /// Two separate arrays also work on targets where their combined
  /// length would exceed the maximum size of a single object.
  pub(crate) fn parts<L: Copy + Into<u128>>(
    &mut self,
    low: &[L],
    high: &[L],
    width: u32,
  ) -> fmt::Result {
    let count = low.len() + high.len();
    let top = high
      .last()
      .or_else(|| low.last())
      .copied()
      .expect("a nonzero chunk");
    let top: u128 = top.into();
    let len = (count as u32 - 1) * width + top.ilog10() + 1;
    let digits = Chunks {
      low,
      high,
      width,
      len,
    };
    if let Some(marker) = self.marker {
      return format::write_integer_exp_from(self.f, self.negative, &digits, marker);
    }
    let sign = if self.negative {
      Some('-')
    } else {
      self.f.sign_plus().then_some('+')
    };
    format::pad(
      self.f,
      sign,
      "",
      usize::try_from(len).unwrap_or(usize::MAX),
      |f| digits.write_range(f, 0, len),
    )
  }
}

impl ChunkSink for Decimal<'_, '_> {
  type Result = fmt::Result;

  fn write<L: Copy + Into<u128>>(&mut self, chunks: &[L], width: u32) -> fmt::Result {
    self.parts(chunks, &[], width)
  }
}

struct Chunks<'a, L> {
  low: &'a [L],
  high: &'a [L],
  width: u32,
  len: u32,
}

impl<L: Copy + Into<u128>> Chunks<'_, L> {
  /// Decode the complete group containing `index`, returning its start
  /// counted from the first digit and its length.
  fn group(&self, index: u32, buf: &mut [u8; 39]) -> (u32, usize) {
    let i = (self.len - 1 - index) / self.width;
    let end = self.len - i * self.width;
    let start = end.saturating_sub(self.width);
    let i = i as usize;
    let value = if i < self.low.len() {
      self.low[i]
    } else {
      self.high[i - self.low.len()]
    };
    let n = (end - start) as usize;
    let first = super::u128::write_digits(value.into(), &mut buf[..n]);
    buf[..first].fill(b'0');
    (start, n)
  }
}

impl<L: Copy + Into<u128>> DecimalSource for Chunks<'_, L> {
  fn digits(&self) -> u32 {
    self.len
  }

  fn digit(&self, index: u32) -> u8 {
    let mut buf = [0; 39];
    let (start, _) = self.group(index, &mut buf);
    buf[(index - start) as usize]
  }

  fn last_other(&self, mut end: u32, byte: u8) -> Option<u32> {
    let mut buf = [0; 39];
    while end != 0 {
      let (start, _) = self.group(end - 1, &mut buf);
      if let Some(i) = buf[..(end - start) as usize]
        .iter()
        .rposition(|&d| d != byte)
      {
        return Some(start + i as u32);
      }
      end = start;
    }
    None
  }

  fn write_range(&self, f: &mut Formatter<'_>, mut start: u32, end: u32) -> fmt::Result {
    let mut batch = [0; 128];
    let mut used = 0;
    let mut buf = [0; 39];
    while start < end {
      let (at, n) = self.group(start, &mut buf);
      let stop = end.min(at + n as u32);
      let part = &buf[(start - at) as usize..(stop - at) as usize];
      if used + part.len() > batch.len() {
        f.write_str(format::ascii(&batch[..used])?)?;
        used = 0;
      }
      batch[used..used + part.len()].copy_from_slice(part);
      used += part.len();
      start = stop;
    }
    f.write_str(format::ascii(&batch[..used])?)
  }
}

/// Up to 63 bits of an unsigned value at `offset`. The word reader
/// supplies zeros above the top bit, including a missing high word.
#[inline]
pub(crate) fn group_bits(offset: u32, width: u32, word: impl Fn(usize) -> u64) -> u64 {
  let i = (offset / 64) as usize;
  let shift = offset % 64;
  let mut bits = word(i) >> shift;
  if shift + width > 64 {
    bits |= word(i + 1) << (64 - shift);
  }
  bits & ((1u64 << width) - 1)
}

#[cfg(any(feature = "std", feature = "alloc"))]
mod collected {
  use super::ChunkSink;
  use std::vec::Vec;

  /// Representation of the digits returned to the caller.
  #[derive(Clone, Copy)]
  pub enum OutputKind {
    /// Lowercase text of the magnitude, with an optional minus.
    Text,
    /// Most significant byte digit first.
    Big,
    /// Least significant byte digit first.
    Little,
  }

  pub(crate) struct Bytes {
    data: Vec<u8>,
    kind: OutputKind,
    negative: bool,
    radix: u32,
  }

  impl Bytes {
    pub(crate) fn new(bits: u32, radix: u32, kind: OutputKind, negative: bool) -> Self {
      // radix^count >= 2^bits. The sign consumes one additional byte.
      let count = bits.div_ceil(radix.ilog2()).max(1);
      let cap = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .saturating_add(usize::from(negative));
      Self {
        data: Vec::with_capacity(cap),
        kind,
        negative,
        radix,
      }
    }

    #[inline]
    pub(crate) fn push(&mut self, digit: u8) {
      self.data.push(match self.kind {
        OutputKind::Text => b"0123456789abcdefghijklmnopqrstuvwxyz"[digit as usize],
        _ => digit,
      });
    }

    fn bits(&mut self, bits: u32, word: impl Fn(usize) -> u64) {
      let shift = self.radix.ilog2();
      for i in 0..bits.div_ceil(shift) {
        self.push(super::group_bits(i * shift, shift, &word) as u8);
      }
    }

    pub(crate) fn chunk(&mut self, x: u64, width: u32, last: bool) {
      emit_word(x, self.radix.into(), width, last, |d| self.push(d as u8));
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
      if self.data.is_empty() {
        self.push(0);
      }
      if self.negative {
        self.data.push(b'-');
      }
      if !matches!(self.kind, OutputKind::Little) {
        self.data.reverse();
      }
      self.data
    }
  }

  /// Small magnitudes need no working space, even in a wide storage.
  pub(crate) fn scalar_bytes(x: u128, negative: bool, radix: u32, kind: OutputKind) -> Vec<u8> {
    let bits = u128::BITS - x.leading_zeros();
    let mut out = Bytes::new(bits, radix, kind, negative);
    if radix.is_power_of_two() {
      out.bits(bits, |i| x.unbounded_shr((i as u32) * 64) as u64);
    } else if x <= u64::MAX as u128 {
      out.chunk(x as u64, 64, true);
    } else {
      out.write(&[x], 128);
    }
    out.finish()
  }

  /// Emits the digits least significant first. An inner group requires
  /// `x < 10^width` and `width <= 38`. The top group ignores `width`.
  #[inline]
  pub(crate) fn emit_decimal(x: u128, width: u32, last: bool, mut emit: impl FnMut(u64)) {
    let mut buf = [b'0'; 39];
    let first = crate::int::u128::write_digits(x, &mut buf);
    let start = if last {
      first
    } else {
      buf.len() - width as usize
    };
    for &digit in buf[start..].iter().rev() {
      emit(u64::from(digit - b'0'));
    }
  }

  /// Requires `radix >= 2`, `width > 0` and `x < radix^width`. Inner decimal
  /// groups have at most 19 digits. A zero at the very top contributes
  /// no digits, so a base iterator for zero stays empty.
  #[inline]
  pub(crate) fn emit_word(
    mut x: u64,
    radix: u64,
    width: u32,
    last: bool,
    mut emit: impl FnMut(u64),
  ) {
    if last && x == 0 {
      return;
    }
    if radix == 10 {
      return emit_decimal(x.into(), width, last, emit);
    }
    let mut left = width;
    while x >= radix {
      let q = x / radix;
      emit(x - q * radix);
      x = q;
      left -= 1;
    }
    emit(x);
    if !last {
      for _ in 1..left {
        emit(0);
      }
    }
  }

  /// Only the globally most significant chunk can omit high zeros.
  fn expand<L: Copy + Into<u128>>(chunks: &[L], width: u32, radix: u64, mut emit: impl FnMut(u64)) {
    let (power, step) = if size_of::<L>() > 8 {
      super::chunk_of(radix)
    } else {
      (0, 0)
    };
    for (i, &chunk) in chunks.iter().enumerate() {
      let last = i + 1 == chunks.len();
      let mut x: u128 = chunk.into();
      let mut left = width;
      if size_of::<L>() > 8 {
        if radix == 10 {
          emit_decimal(x, width, last, &mut emit);
          continue;
        }
        // Each split leaves a nonzero quotient. A wide group can
        // have 2 * step + 1 digits, so a second split may be needed.
        let p = u128::from(power);
        while x > u64::MAX as u128 {
          let q = x / p;
          emit_word((x - q * p) as u64, radix, step, false, &mut emit);
          x = q;
          left -= step;
        }
      }
      emit_word(x as u64, radix, left, last, &mut emit);
    }
  }

  impl ChunkSink for Bytes {
    type Result = ();

    fn write<L: Copy + Into<u128>>(&mut self, chunks: &[L], width: u32) {
      expand(chunks, width, self.radix.into(), |d| self.push(d as u8));
    }
  }

  pub(crate) struct Base<'a> {
    pub(crate) digits: &'a mut [u64],
    pub(crate) base: u64,
  }

  impl ChunkSink for Base<'_> {
    type Result = usize;

    fn write<L: Copy + Into<u128>>(&mut self, chunks: &[L], width: u32) -> usize {
      let mut at = self.digits.len();
      expand(chunks, width, self.base, |d| {
        at -= 1;
        self.digits[at] = d;
      });
      at
    }
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use collected::{Base, Bytes, OutputKind, emit_decimal, emit_word, scalar_bytes};

/// Digits per word for byte radixes. Computing an integer logarithm at
/// run time can cost more than reading or writing the entire group.
pub(crate) const RADIX_WIDTH: [u8; 257] = {
  let mut widths = [0; 257];
  let mut radix = 2;
  while radix < widths.len() {
    widths[radix] = u64::MAX.ilog(radix as u64) as u8;
    radix += 1;
  }
  widths
};

/// Largest whole group that fits in a 64-bit word.
#[inline]
pub(crate) const fn chunk_of(base: u64) -> (u64, u32) {
  if base == 10 {
    (10_000_000_000_000_000_000, 19)
  } else if base >> 32 != 0 {
    (base, 1)
  } else {
    let width = if base <= 256 {
      RADIX_WIDTH[base as usize] as u32
    } else {
      u64::MAX.ilog(base)
    };
    (base.pow(width), width)
  }
}
