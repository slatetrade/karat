//! The digits of [`Uint`] in a base: the trait [`UnsignedDigits`], the constructors from digits in
//! bytes that `digit_methods!` emits as inherent `const fn`s of every inline storage, and the
//! methods over every storage, which read digits in `u64` from an iterator and write them.
//!
//! Two stems, each with one role. A `radix`, from 2 to 256, has its digits in bytes: the
//! constructors read them from a slice, also in constant contexts. A `base`, from 2 up, has its
//! digits in `u64`: the constructors read them from an iterator, and `to_base_le` writes them as
//! one. A constructor returns `None` for a digit that is not below its base and
//! for a value outside the width; no digits are zero, and zeros above the value are read. A radix
//! or a base outside its range panics, reporting the caller, before any digit is read.
//!
//! A reader stores its result only after validation. A wide input can take
//! one temporary block of working space. An output iterator owns its
//! quotient, inline or in one private allocation for a nonzero heap input.

use core::iter::FusedIterator;

use super::{Uint, traits::Sealed};
use crate::{
  int::output,
  layout::Token,
  width::{FitsBits, UintCore, UintRepr},
};

/// Panics with `message` unless `radix` is from 2 to `max`, reporting the caller.
#[inline]
#[track_caller]
pub(crate) const fn check_radix(radix: u32, max: u32, message: &str) {
  if radix < 2 || radix > max {
    panic!("{}", message);
  }
}

/// Panics with `message` unless `base` is at least 2, reporting the caller.
#[inline]
#[track_caller]
pub(crate) const fn check_base(base: u64, message: &str) {
  if base < 2 {
    panic!("{}", message);
  }
}

/// The number of digits of `base` that a writer reserves for a value of `bit_len` significant
/// bits, `ceil(bit_len / floor(log2(base)))`: at least the number of its digits, as `base^count`
/// is at least `2^bit_len`. Requires `base >= 2`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
fn digit_capacity(bit_len: u32, base: u64) -> usize {
  // A count that `usize` does not hold belongs to a value that no memory holds, and the
  // allocation then fails as it does for any such capacity.
  usize::try_from(bit_len.div_ceil(base.ilog2())).unwrap_or(usize::MAX)
}

/// An owned, low-end cursor. Binary groups read the original words,
/// other bases replace the quotient only when a fresh group is needed.
struct BaseDigits<I: UintCore> {
  state: Option<I::DigitState>,
  base: u64,
  bits: u32,
  offset: u32,
  words: usize,
  power: u64,
  width: u32,
  chunk: u64,
  left: u32,
}

impl<I: UintCore> BaseDigits<I> {
  fn new(value: &I, base: u64, bits: u32) -> Self {
    let (power, width) = if base.is_power_of_two() {
      (0, base.ilog2())
    } else {
      output::chunk_of(base)
    };
    Self {
      state: (bits != 0).then(|| value.digit_state(Token::new())),
      base,
      bits,
      offset: 0,
      words: bits.div_ceil(64) as usize,
      power,
      width,
      chunk: 0,
      left: 0,
    }
  }
}

impl<I: UintCore> Iterator for BaseDigits<I> {
  type Item = u64;

  #[inline]
  fn next(&mut self) -> Option<u64> {
    let state = self.state.as_mut()?;
    if self.power == 0 {
      if self.offset >= self.bits {
        return None;
      }
      let digit = output::group_bits(self.offset, self.width, |i| {
        I::digit_word(state, i, Token::new())
      });
      self.offset = self.offset.saturating_add(self.width);
      return Some(digit);
    }
    if self.left == 0 {
      if self.words == 0 {
        return None;
      }
      (self.words, self.chunk) = I::take_chunk(state, self.words, self.power, Token::new());
      self.left = self.width;
    }
    // Zero digits inside a nonfinal group retain their positions.
    if self.words == 0 && self.chunk == 0 {
      return None;
    }
    let digit = self.chunk % self.base;
    self.chunk /= self.base;
    self.left -= 1;
    Some(digit)
  }
}

impl<I: UintCore> FusedIterator for BaseDigits<I> {}

/// A fixed quotient lives in the inline twin. A spilling call keeps the
/// quotient in its work block or in the returned base-digit buffer.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(super) const fn fixed<I>(heap: bool, max_bytes: usize) -> bool {
  size_of::<I>() <= max_bytes
    && (!Token::with_heap(heap).place().is_heap() || size_of::<I>() <= crate::WORK_STACK)
}

/// Emit low groups first. The quotient type and the caller's constant
/// base stay visible through the entire loop. Only the final group can
/// omit leading zeros.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(always)]
fn fixed_digits<I: UintCore>(value: &I, bits: u32, base: u64, mut emit: impl FnMut(u64)) {
  if const { size_of::<I>() <= 8 } || bits <= 64 {
    let mut x = value.word(0, Token::new());
    if const { size_of::<I>() == 8 } && base == 10 && x >= 10u64.pow(19) {
      // A 20-digit word starts with one. Split it off before the
      // fixed-length loop, retaining all 19 lower digits even at 10^19.
      x -= 10u64.pow(19);
      for _ in 0..19 {
        emit(x % 10);
        x /= 10;
      }
      emit(1);
      return;
    }
    while x != 0 {
      emit(x % base);
      x /= base;
    }
    return;
  }
  let (power, width) = output::chunk_of(base);
  let (mut quotient, mut chunk) = value.div_rem_u64(power, Token::new());
  while !quotient.is_zero(Token::new()) {
    for _ in 0..width {
      emit(chunk % base);
      chunk /= base;
    }
    (quotient, chunk) = quotient.div_rem_u64(power, Token::new());
  }
  while chunk != 0 {
    emit(chunk % base);
    chunk /= base;
  }
}

/// For the larger fixed base collectors, keep one inline quotient
/// and carry its live length between divisions. The last word can
/// supply its digits directly, even when it spans two groups.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline(always)]
fn fixed_base<I: UintCore>(value: &I, bits: u32, base: u64, mut emit: impl FnMut(u64)) {
  let mut words = bits.div_ceil(64) as usize;
  let mut quotient = value.digit_state(Token::new());
  let (power, width) = output::chunk_of(base);
  while words > 1 {
    // The dividend exceeds every word-sized power, so the entire
    // remainder group is significant, including any high zeros.
    let (next, mut chunk) = I::take_chunk(&mut quotient, words, power, Token::new());
    for _ in 0..width {
      emit(chunk % base);
      chunk /= base;
    }
    words = next;
  }
  debug_assert!(words == 1);
  let mut last = I::digit_word(&quotient, 0, Token::new());
  while last != 0 {
    emit(last % base);
    last /= base;
  }
}

/// Nonbinary byte digits or text. Each call fixes the alphabet and
/// direction before entering the digit loop.
#[cfg(any(feature = "std", feature = "alloc"))]
#[inline]
pub(super) fn fixed_bytes<I: UintCore, const TEXT: bool>(
  value: &I,
  width: u32,
  radix: u32,
  be: bool,
  negative: bool,
) -> std::vec::Vec<u8> {
  let bits = width - value.leading_zeros_bits(width, Token::new());
  let cap = digit_capacity(bits, radix.into())
    .max(1)
    .saturating_add(usize::from(negative));
  let mut digits = std::vec::Vec::with_capacity(cap);
  let push = |d: u64| {
    digits.push(if TEXT {
      b"0123456789abcdefghijklmnopqrstuvwxyz"[d as usize]
    } else {
      d as u8
    });
  };
  // A runtime radix still gets constant divisions for decimal groups.
  if radix == 10 {
    fixed_digits(value, bits, 10, push);
  } else {
    fixed_digits(value, bits, radix.into(), push);
  }
  if digits.is_empty() {
    digits.push(if TEXT { b'0' } else { 0 });
  }
  if negative {
    digits.push(b'-');
  }
  if be {
    digits.reverse();
  }
  digits
}

/// Fill the returned buffer from the right. After d digits the quotient
/// is below base^(capacity-d), so it fits in the remaining 64-bit words.
/// Every slot stays inside the wipe guard, including unused leading slots.
#[cfg(any(feature = "std", feature = "alloc"))]
fn fill_base<I: UintCore>(value: &I, bits: u32, base: u64, out: &mut [u64]) -> usize {
  if base.is_power_of_two() {
    let shift = base.ilog2();
    for (i, slot) in out.iter_mut().rev().enumerate() {
      *slot = output::group_bits(i as u32 * shift, shift, |j| value.word(j, Token::new()));
    }
    return 0;
  }
  if base <= 256
    && bits.div_ceil(64) as usize >= output::TREE_WORDS
    && let Some(start) = value.base_tree(base as u32, out, Token::with_heap(I::HEAP))
  {
    return start;
  }
  let mut words = bits.div_ceil(64) as usize;
  for (i, slot) in out[..words].iter_mut().enumerate() {
    *slot = value.word(i, Token::new());
  }
  let (power, width) = output::chunk_of(base);
  let mut start = out.len();
  while words != 0 {
    let (len, mut chunk) = crate::int::unsigned::b64::div_rem_chunk_assign(out, words, power);
    words = len;
    for _ in 0..width {
      start -= 1;
      debug_assert!(start >= words);
      out[start] = chunk % base;
      chunk /= base;
      if words == 0 && chunk == 0 {
        break;
      }
    }
  }
  start
}

/// The core emits only ASCII digits, lowercase letters and a possible minus.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn write_text(text: std::vec::Vec<u8>) -> std::string::String {
  match std::string::String::from_utf8(text) {
    Ok(text) => text,
    Err(_) => not_ascii(),
  }
}

/// Panics on a text that is not ASCII: a bug of this crate, as every byte of the text comes from
/// the alphabet or is a sign.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cold]
fn not_ascii() -> ! {
  panic!("the digits of a text are ASCII")
}

/// Emits the constructors of `Uint` from digits in bytes as inherent `const fn`s of one inline
/// storage, in an impl block whose width relation holds: `$args` is `[layer]` for a native integer
/// and `[group, layer, &]` for an array, as for `byte_methods!`.
// A `const fn` cannot call the rows of a trait, so the functions are written here once for every
// storage.
macro_rules! digit_methods {
  (@layer [$group:ident, $layer:ident, &] $f:ident($($arg:expr),*)) => {
    int::$group::$layer::$f($($arg),*)
  };
  (@layer [$layer:ident] $f:ident($($arg:expr),*)) => {
    int::$layer::$f($($arg),*)
  };
  ($args:tt) => {
    /// Creates an integer from its digits in `radix`, a byte each, most significant first, or
    /// returns `None` if a digit is not below `radix` or the value is above `MAX`. No digits are
    /// zero, and zeros above the value are read, whatever their number. In the radix 256 the
    /// digits are the bytes of the value, as
    /// [`checked_from_be_slice`](Self::checked_from_be_slice) reads them.
    ///
    /// # Panics
    ///
    /// Panics if `radix` is not from 2 to 256, reporting the caller, so in a constant such a
    /// radix fails to compile.
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn checked_from_radix_be(digits: &[u8], radix: u32) -> Option<Self> {
      digits::check_radix(
        radix,
        256,
        "checked_from_radix_be: radix must lie in the range `[2, 256]`",
      );
      match digit_methods!(@layer $args checked_read_digits(digits, true, radix, Self::BITS)) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates an integer from its digits in `radix`, a byte each, least significant first, as
    /// [`checked_from_radix_be`](Self::checked_from_radix_be) does from them in reverse order.
    ///
    /// # Panics
    ///
    /// Panics if `radix` is not from 2 to 256, reporting the caller, so in a constant such a
    /// radix fails to compile.
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn checked_from_radix_le(digits: &[u8], radix: u32) -> Option<Self> {
      digits::check_radix(
        radix,
        256,
        "checked_from_radix_le: radix must lie in the range `[2, 256]`",
      );
      match digit_methods!(@layer $args checked_read_digits(digits, false, radix, Self::BITS)) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }
  };
}

/// The digits of an unsigned integer in a base: [`Uint`] over every storage, and `u8` to `u128`.
///
/// The methods are the inherent items of the same names on [`Uint`], which a concrete type reaches
/// without this trait; the constructors from digits in bytes are also `const fn`s of each inline
/// storage. Two stems, each with one role: a `radix`, from 2 to 256, has its digits in bytes, and a
/// `base`, from 2 up, has its digits in `u64`, read from an iterator and written as one. A
/// constructor returns `None` for a digit that is not below its base and for a value above `MAX`;
/// no digits are zero. The digits of a base have no digit for zero, and those of a radix the one
/// digit 0. A radix or a base outside its range panics, reporting the caller.
///
/// ```
/// use karat::{traits::UnsignedDigits, u7};
///
/// // The value of digits in a base, read back from those of the value.
/// fn again<T: UnsignedDigits>(value: &T, base: u64) -> Option<T> {
///   T::checked_from_base_le(value.to_base_le(base), base)
/// }
///
/// assert_eq!(again(&u7::new(100), 7), Some(u7::new(100)));
/// assert_eq!(u7::new(100).to_base_le(7).collect::<Vec<u64>>(), [2, 0, 2]);
/// assert_eq!(<u7 as UnsignedDigits>::checked_from_radix_be(&[1, 2, 7], 10), Some(u7::new(127)));
/// assert_eq!(<u7 as UnsignedDigits>::checked_from_radix_be(&[1, 2, 8], 10), None);
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "the digits in a base are those of an unsigned integer",
  label = "not a `Uint`",
  note = "an `Int` gives the digits of its magnitude through `unsigned_abs`, and those of its bits through `cast_unsigned`"
)]
pub trait UnsignedDigits: Sealed + Sized {
  /// Creates an integer from its digits in `radix`, a byte each, most significant first, or
  /// returns `None` if a digit is not below `radix` or the value is above `MAX`. No digits are
  /// zero, and zeros above the value are read.
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[must_use]
  #[track_caller]
  fn checked_from_radix_be(digits: &[u8], radix: u32) -> Option<Self>;

  /// Creates an integer from its digits in `radix`, a byte each, least significant first, as
  /// [`checked_from_radix_be`](Self::checked_from_radix_be) does from them in reverse order.
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[must_use]
  #[track_caller]
  fn checked_from_radix_le(digits: &[u8], radix: u32) -> Option<Self>;

  /// Creates an integer from its digits in `base`, most significant first, read to the end of the
  /// iterator, or returns `None` if a digit is not below `base` or the value is above `MAX`. No
  /// digits are zero, and zeros above the value are read.
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller.
  #[must_use]
  #[track_caller]
  fn checked_from_base_be<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self>;

  /// Creates an integer from its digits in `base`, least significant first, as
  /// [`checked_from_base_be`](Self::checked_from_base_be) does from them in reverse order.
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller.
  #[must_use]
  #[track_caller]
  fn checked_from_base_le<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self>;

  /// The digits of the value in `base`, least significant first, without the zeros above the
  /// highest one, so zero has none. For a nonzero heap integer the iterator owns one fresh
  /// allocation. It borrows nothing and advancing it never allocates.
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller, when it is called.
  #[track_caller]
  fn to_base_le(&self, base: u64) -> impl FusedIterator<Item = u64> + use<Self>;

  /// The digits of the value in `base`, most significant first, without the zeros above the
  /// highest one, so zero has none. They are collected in a `Vec`, which a value that is not zero
  /// allocates.
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller, when it is called.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[track_caller]
  fn to_base_be(&self, base: u64) -> impl FusedIterator<Item = u64> + use<Self>;

  /// The digits of the value in `radix`, a byte each, most significant first: the one digit 0 for
  /// zero.
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[track_caller]
  fn to_radix_be(&self, radix: u32) -> std::vec::Vec<u8>;

  /// The digits of the value in `radix`, a byte each, least significant first: the one digit 0
  /// for zero.
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[track_caller]
  fn to_radix_le(&self, radix: u32) -> std::vec::Vec<u8>;
}

// The constructors from a slice pass the original storage's working-space
// policy to the limb layer. The other methods are the inherent ones.
impl<B: FitsBits<R>, R: UintRepr> UnsignedDigits for Uint<B, R> {
  #[inline]
  #[track_caller]
  fn checked_from_radix_be(digits: &[u8], radix: u32) -> Option<Self> {
    check_radix(
      radix,
      256,
      "checked_from_radix_be: radix must lie in the range `[2, 256]`",
    );
    R::checked_read_digits(digits, true, radix, B::U32, Token::with_heap(R::HEAP)).map(Self::wrap)
  }

  #[inline]
  #[track_caller]
  fn checked_from_radix_le(digits: &[u8], radix: u32) -> Option<Self> {
    check_radix(
      radix,
      256,
      "checked_from_radix_le: radix must lie in the range `[2, 256]`",
    );
    R::checked_read_digits(digits, false, radix, B::U32, Token::with_heap(R::HEAP)).map(Self::wrap)
  }

  #[inline]
  #[track_caller]
  fn checked_from_base_be<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self> {
    Self::checked_from_base_be(digits, base)
  }

  #[inline]
  #[track_caller]
  fn checked_from_base_le<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self> {
    Self::checked_from_base_le(digits, base)
  }

  #[inline]
  #[track_caller]
  fn to_base_le(&self, base: u64) -> impl FusedIterator<Item = u64> + use<B, R> {
    Self::to_base_le(self, base)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  #[track_caller]
  fn to_base_be(&self, base: u64) -> impl FusedIterator<Item = u64> + use<B, R> {
    Self::to_base_be(self, base)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  #[track_caller]
  fn to_radix_be(&self, radix: u32) -> std::vec::Vec<u8> {
    Self::to_radix_be(self, radix)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[inline]
  #[track_caller]
  fn to_radix_le(&self, radix: u32) -> std::vec::Vec<u8> {
    Self::to_radix_le(self, radix)
  }
}

// One item for every storage: a method that cannot be `const` gains nothing from a copy for each
// storage, and a heap storage has it too. Each computes on the inline storage, and a constructor
// stores the value that it returns, after its last check.
impl<B: FitsBits<R>, R: UintRepr> Uint<B, R> {
  /// Creates an integer from its digits in `base`, most significant first, read to the end of the
  /// iterator, or returns `None` if a digit is not below `base` or the value is above `MAX`. No
  /// digits are zero, and zeros above the value are read, whatever their number. The digits are
  /// gathered in runs that a `u64` holds, so a value of `n` limbs costs about `n` limb operations
  /// for each such run.
  ///
  /// ```
  /// use karat::u7;
  ///
  /// assert_eq!(u7::checked_from_base_be([1, 2, 7], 10), Some(u7::new(127)));
  /// assert_eq!(u7::checked_from_base_be([0, 0, 1, 2, 7], 10), Some(u7::new(127)));
  /// assert_eq!(u7::checked_from_base_be([1, 2, 8], 10), None);
  /// assert_eq!(u7::checked_from_base_be([1, 10], 10), None);
  /// assert_eq!(u7::checked_from_base_be([], 10), Some(u7::ZERO));
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller.
  #[must_use]
  #[inline]
  #[track_caller]
  pub fn checked_from_base_be<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self> {
    check_base(base, "checked_from_base_be: base must be at least 2");
    R::read_base(
      digits.into_iter(),
      base,
      true,
      B::U32,
      Token::with_heap(R::HEAP),
    )
    .map(Self::wrap)
  }

  /// Creates an integer from its digits in `base`, least significant first, as
  /// [`checked_from_base_be`](Self::checked_from_base_be) does from them in reverse order. The
  /// digits are read in the order of the iterator, which needs no end at either side, so
  /// [`to_base_le`](Self::to_base_le) reads back.
  ///
  /// ```
  /// use karat::u7;
  ///
  /// assert_eq!(u7::checked_from_base_le([7, 2, 1], 10), Some(u7::new(127)));
  /// assert_eq!(u7::checked_from_base_le([7, 2, 1, 0, 0], 10), Some(u7::new(127)));
  /// assert_eq!(u7::checked_from_base_le(u7::new(100).to_base_le(3), 3), Some(u7::new(100)));
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller.
  #[must_use]
  #[inline]
  #[track_caller]
  pub fn checked_from_base_le<I: IntoIterator<Item = u64>>(digits: I, base: u64) -> Option<Self> {
    check_base(base, "checked_from_base_le: base must be at least 2");
    R::read_base(
      digits.into_iter(),
      base,
      false,
      B::U32,
      Token::with_heap(R::HEAP),
    )
    .map(Self::wrap)
  }

  /// The digits of the value in `base`, least significant first, without the zeros above the
  /// highest one, so zero has none. The iterator owns its copy, so a function can return the
  /// digits of a local value. A nonzero heap integer takes one private allocation. Zero and
  /// inline integers take none. Advancing never allocates. Powers of two read the bits directly.
  /// Other bases divide once per group of digits that fits a `u64`.
  ///
  /// ```
  /// use karat::{Uint, typenum::U100, u7};
  ///
  /// assert_eq!(u7::new(100).to_base_le(10).collect::<Vec<u64>>(), [0, 0, 1]);
  /// assert_eq!(u7::ZERO.to_base_le(10).count(), 0);
  /// // The 32-bit words of a value of 100 bits, least significant first.
  /// let words: Vec<u64> = Uint::<U100>::MAX.to_base_le(1 << 32).collect();
  /// assert_eq!(words, [0xffff_ffff, 0xffff_ffff, 0xffff_ffff, 0xf]);
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller, when it is called.
  #[inline]
  #[track_caller]
  pub fn to_base_le(&self, base: u64) -> impl FusedIterator<Item = u64> + use<B, R> {
    check_base(base, "to_base_le: base must be at least 2");
    let bits = B::U32 - self.repr.leading_zeros_bits(B::U32, Token::new());
    BaseDigits::new(&self.repr, base, bits)
  }

  /// The digits of the value in `base`, most significant first, without the zeros above the
  /// highest one, so zero has none: those of [`to_base_le`](Self::to_base_le) in reverse order,
  /// collected in a `Vec` of the capacity that they need, which zero does not allocate. Wide
  /// conversions in bases through 256 may also use [working space](crate#working-space). Without
  /// the `std` and the `alloc` features, a caller fills a buffer from `to_base_le` and reads it
  /// backwards.
  ///
  /// ```
  /// use karat::u7;
  ///
  /// assert_eq!(u7::new(100).to_base_be(10).collect::<Vec<u64>>(), [1, 0, 0]);
  /// assert_eq!(u7::ZERO.to_base_be(10).count(), 0);
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `base` is below 2, reporting the caller, when it is called.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[inline]
  #[track_caller]
  pub fn to_base_be(&self, base: u64) -> impl FusedIterator<Item = u64> + use<B, R> {
    check_base(base, "to_base_be: base must be at least 2");
    let bits = B::U32 - self.repr.leading_zeros_bits(B::U32, Token::new());
    let capacity = digit_capacity(bits, base);
    let (digits, start) = if const { fixed::<R::Inline>(R::HEAP, 64) } {
      let mut digits = crate::int::work::WorkBuf::new(std::vec::Vec::with_capacity(capacity));
      let value = self.repr.inline(Token::new());
      if base.is_power_of_two() {
        let shift = base.ilog2();
        for i in 0..capacity {
          digits.push_reserved(output::group_bits(i as u32 * shift, shift, |j| {
            value.word(j, Token::new())
          }));
        }
      } else if const { size_of::<R::Inline>() > 32 } && bits > 64 {
        fixed_base(value, bits, base, |d| digits.push_reserved(d));
      } else {
        fixed_digits(value, bits, base, |d| digits.push_reserved(d));
      }
      (digits, 0)
    } else {
      let mut digits = crate::int::work::WorkBuf::new(std::vec![0; capacity]);
      let start = fill_base(&self.repr, bits, base, &mut digits);
      (digits, start)
    };
    (start..digits.len()).map(move |index| {
      if const { fixed::<R::Inline>(R::HEAP, 64) } {
        digits[digits.len() - 1 - index]
      } else {
        digits[index]
      }
    })
  }

  /// The digits of the value in `radix`, a byte each, most significant first: the one digit 0 for
  /// zero. Mapped through an alphabet of `radix` symbols they are the text of the value, such as
  /// base 58; in the radix 256 they are the bytes of a value that is not zero, without the zeros
  /// above it. The `Vec` is allocated once, with the capacity that the digits need.
  ///
  /// ```
  /// use karat::u7;
  ///
  /// assert_eq!(u7::new(100).to_radix_be(10), [1, 0, 0]);
  /// assert_eq!(u7::ZERO.to_radix_be(10), [0]);
  /// assert_eq!(u7::checked_from_radix_be(&u7::new(100).to_radix_be(58), 58), Some(u7::new(100)));
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  #[track_caller]
  pub fn to_radix_be(&self, radix: u32) -> std::vec::Vec<u8> {
    check_radix(
      radix,
      256,
      "to_radix_be: radix must lie in the range `[2, 256]`",
    );
    if const { fixed::<R::Inline>(R::HEAP, 128) } && !radix.is_power_of_two() {
      return fixed_bytes::<_, false>(self.repr.inline(Token::new()), B::U32, radix, true, false);
    }
    self
      .repr
      .radix_bytes(radix, output::OutputKind::Big, Token::with_heap(R::HEAP))
  }

  /// The digits of the value in `radix`, a byte each, least significant first: the one digit 0
  /// for zero, and those of [`to_radix_be`](Self::to_radix_be) in reverse order.
  ///
  /// ```
  /// use karat::u7;
  ///
  /// assert_eq!(u7::new(100).to_radix_le(10), [0, 0, 1]);
  /// assert_eq!(u7::ZERO.to_radix_le(256), [0]);
  /// ```
  ///
  /// # Panics
  ///
  /// Panics if `radix` is not from 2 to 256, reporting the caller.
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
  #[must_use]
  #[inline]
  #[track_caller]
  pub fn to_radix_le(&self, radix: u32) -> std::vec::Vec<u8> {
    check_radix(
      radix,
      256,
      "to_radix_le: radix must lie in the range `[2, 256]`",
    );
    if const { fixed::<R::Inline>(R::HEAP, 128) } && !radix.is_power_of_two() {
      return fixed_bytes::<_, false>(self.repr.inline(Token::new()), B::U32, radix, false, false);
    }
    self
      .repr
      .radix_bytes(radix, output::OutputKind::Little, Token::with_heap(R::HEAP))
  }
}
