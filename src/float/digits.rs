//! The exact decimal digits of a number `significand * 2^exponent`, shared by precision formatting
//! and parsing: all of them, nineteen at a time, from the first one down, in one buffer that the
//! caller lends and that holds the number itself.

use core::cmp::Ordering;

use super::power;
use crate::int::unsigned::b64;

/// The limbs of a buffer for a number whose exponent is at most [`SHORT_EXPONENT`] in magnitude.
pub(super) const SHORT_LIMBS: usize = 8;

/// The limbs of a buffer for a number of any format.
pub(super) const LONG_LIMBS: usize = 264;

/// The largest magnitude of an exponent for [`SHORT_LIMBS`].
pub(super) const SHORT_EXPONENT: u32 = 320;

/// The digits of a chunk, the most that a limb holds.
pub(super) const CHUNK: u32 = 19;

/// `10^19`, whose top bit is set, as `div_2by1` asks.
pub(super) const TEN_19: u64 = 10u64.pow(CHUNK);

/// The reciprocal of [`TEN_19`].
pub(super) const TEN_19_RECIPROCAL: u64 = b64::reciprocal(TEN_19);

/// The digits of a number that are not taken yet.
pub(super) struct Digits<'a> {
  /// The number, in `limbs[..len]`, with its binary point `fraction` bits up and nothing before the
  /// point; or, for a number of one or more, chunks of [`CHUNK`] digits in `limbs[next..]`, the
  /// first digits first.
  limbs: &'a mut [u64],
  len: usize,
  fraction: u32,
  next: usize,
  /// The digits at hand, as an integer, and how many they are.
  chunk: u64,
  left: u32,
  first: i32,
}

impl<'a> Digits<'a> {
  /// The digits of `significand * 2^exponent`. Requires a significand of 1 to 116 bits, an exponent
  /// from -16610 to 16383, a number of at least `2^-16500`, and [`LONG_LIMBS`] limbs, or
  /// [`SHORT_LIMBS`] for an exponent of at most [`SHORT_EXPONENT`] in magnitude.
  pub(super) const fn new(limbs: &'a mut [u64], significand: u128, exponent: i32) -> Self {
    debug_assert!(significand != 0, "zero has no first digit");
    // An odd significand, so that what is left below the point is never zero.
    let zeros = significand.trailing_zeros();
    let significand = significand >> zeros;
    let exponent = exponent + zeros as i32;
    let length = (u128::BITS - significand.leading_zeros()) as i32;
    let mut digits = Self {
      next: limbs.len(),
      limbs,
      len: 1,
      fraction: 0,
      chunk: 0,
      left: 0,
      first: 0,
    };
    digits.limbs[0] = significand as u64;
    if length > 64 {
      digits.limbs[1] = (significand >> 64) as u64;
      digits.len = 2;
    }
    // The digits after the point that make the number, or its first digits, an integer.
    let places = if length > -exponent {
      // One or more: an integer once its digits after the point, as many as its bits there, stand
      // before it.
      let places = if exponent < 0 { -exponent } else { 0 };
      digits.times_power_of_five(places as u32);
      if exponent > 0 {
        digits.shift_left(exponent as u32);
      }
      digits.split();
      digits.chunk = digits.limbs[digits.next];
      digits.next += 1;
      places
    } else {
      // Below one: moved up until 18 or 19 digits stand before the point, or all of them.
      let wanted = 17 - power::floor_log10_pow2(exponent + length - 1);
      let places = if wanted < -exponent {
        wanted
      } else {
        -exponent
      };
      digits.times_power_of_five(places as u32);
      digits.fraction = (-exponent - places) as u32;
      digits.chunk = digits.take_whole();
      places
    };
    digits.left = digits.chunk.ilog10() + 1;
    let after = CHUNK * (digits.limbs.len() - digits.next) as u32;
    digits.first = (digits.left + after) as i32 - 1 - places;
    digits
  }

  /// The exponent of the first digit: the number is at least `10^first` and less than
  /// `10^(first + 1)`.
  pub(super) const fn first(&self) -> i32 {
    self.first
  }

  /// Takes the next digits: their integer and how many they are, at most `most` and none at the
  /// end. The last digits can be zeros. Requires `1 <= most <= 19`.
  pub(super) const fn take(&mut self, most: u32) -> (u64, u32) {
    if self.left == 0 && !self.load() {
      return (0, 0);
    }
    if most >= self.left {
      let taken = (self.chunk, self.left);
      self.chunk = 0;
      self.left = 0;
      return taken;
    }
    let power = 10u64.pow(self.left - most);
    let taken = self.chunk / power;
    self.chunk %= power;
    self.left -= most;
    (taken, most)
  }

  /// Compares what is left with half a unit of the last digit taken, or before the first digit with
  /// half of `10^(first + 1)`.
  pub(super) const fn compare_half(&mut self) -> Ordering {
    if self.left == 0 && !self.load() {
      return Ordering::Less;
    }
    let half = 5 * 10u64.pow(self.left - 1);
    if self.chunk < half {
      Ordering::Less
    } else if self.chunk > half || self.has_more() {
      Ordering::Greater
    } else {
      Ordering::Equal
    }
  }

  /// Returns `true` if a digit after those at hand is not zero.
  const fn has_more(&self) -> bool {
    let mut i = self.next;
    while i < self.limbs.len() {
      if self.limbs[i] != 0 {
        return true;
      }
      i += 1;
    }
    self.fraction > 0
  }

  /// Brings the next digits to hand, or returns `false` if there are none.
  const fn load(&mut self) -> bool {
    if self.next < self.limbs.len() {
      self.chunk = self.limbs[self.next];
      self.next += 1;
      self.left = CHUNK;
      return true;
    }
    if self.fraction == 0 {
      return false;
    }
    // Ten to the power of `step` is a factor of `5^step` and the point `step` bits lower.
    let step = if self.fraction < CHUNK {
      self.fraction
    } else {
      CHUNK
    };
    self.scale(5u64.pow(step));
    self.fraction -= step;
    self.chunk = self.take_whole();
    self.left = step;
    true
  }

  /// Multiplies the number by `factor`.
  const fn scale(&mut self, factor: u64) {
    let carry = b64::scale_assign(self.limbs.split_at_mut(self.len).0, factor);
    self.push(carry);
  }

  /// Adds a limb above the number, unless it is zero.
  const fn push(&mut self, limb: u64) {
    if limb != 0 {
      self.limbs[self.len] = limb;
      self.len += 1;
    }
  }

  /// Takes the zero limbs off the top of the number.
  const fn trim(&mut self) {
    while self.len > 0 && self.limbs[self.len - 1] == 0 {
      self.len -= 1;
    }
  }

  /// Multiplies the number by `5^exponent`, twenty-seven factors at a time, the most that a limb
  /// holds.
  const fn times_power_of_five(&mut self, mut exponent: u32) {
    while exponent > 0 {
      let step = if exponent < 27 { exponent } else { 27 };
      self.scale(5u64.pow(step));
      exponent -= step;
    }
  }

  /// Multiplies the number by `2^shift`.
  const fn shift_left(&mut self, shift: u32) {
    let whole = (shift / u64::BITS) as usize;
    let mut i = self.len;
    while i > 0 {
      i -= 1;
      self.limbs[i + whole] = self.limbs[i];
    }
    while i < whole {
      self.limbs[i] = 0;
      i += 1;
    }
    self.len += whole;
    let bits = shift % u64::BITS;
    if bits > 0 {
      let carry = b64::shl_assign(self.limbs.split_at_mut(self.len).0, bits);
      self.push(carry);
    }
  }

  /// Splits the integer in `limbs[..len]` into chunks of 19 digits, in place: the chunks grow down
  /// from the end of the buffer while the integer shrinks.
  const fn split(&mut self) {
    while self.len > 0 {
      let mut remainder = 0;
      let mut i = self.len;
      while i > 0 {
        i -= 1;
        (self.limbs[i], remainder) =
          b64::div_2by1(remainder, self.limbs[i], TEN_19, TEN_19_RECIPROCAL);
      }
      self.trim();
      self.next -= 1;
      debug_assert!(self.next >= self.len, "the chunks meet the number");
      self.limbs[self.next] = remainder;
    }
  }

  /// Takes the integer before the binary point off the number. Requires it to be below `2^64`.
  const fn take_whole(&mut self) -> u64 {
    let limb = (self.fraction / u64::BITS) as usize;
    let bits = self.fraction % u64::BITS;
    if limb >= self.len {
      return 0;
    }
    let mut whole = self.limbs[limb] >> bits;
    self.limbs[limb] &= (1 << bits) - 1;
    if bits > 0 && limb + 1 < self.len {
      whole |= self.limbs[limb + 1] << (u64::BITS - bits);
      self.limbs[limb + 1] = 0;
    }
    self.trim();
    whole
  }
}
