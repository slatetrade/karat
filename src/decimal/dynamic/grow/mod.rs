//! Guarded variable-length decimal coefficient storage and [`DynamicDecimal`] rows over
//! [`Growable`].

use core::{
  fmt::{self, Formatter},
  hash::{Hash, Hasher},
};
#[cfg(feature = "rand")]
use std::borrow::Cow;

use typenum::{B1, IsLessOrEqual, NonZero, U1048576, Unsigned};

use super::{DynamicDecimal, DynamicDecimalError};
use crate::{
  int::{self, work::WorkBuf},
  width::Canonical,
};

pub(crate) mod add;
pub(crate) mod convert;
pub(crate) mod div;
pub(crate) mod exact;
pub(crate) mod mul;
pub(crate) mod ops;
pub(crate) mod order;
pub(crate) mod pow;
pub(crate) mod rem;
pub(crate) mod round;
pub(crate) mod text;
pub(crate) mod words;

use self::words::{fits_decimal, format_mag_digits, space, trim_slice};

/// A signed [`DynamicDecimal`] whose coefficient grows on demand in guarded `u64` words up to `D`
/// decimal digits (defaulting to [`U4096`](typenum::U4096), maximum
/// [`U1048576`](typenum::U1048576)).
///
/// Small values occupy only the words they need and zero requires no heap allocation.
/// Multiplication, multi-word division, reading and writing text and counting digits take time
/// that grows quadratically with the live word count, and so does a check against the limit for a
/// coefficient of as many bits as `10^D`, so choose a digit budget `D` sized to the workload.
///
/// `GrowableDecimal` implements [`VariableScale`](crate::traits::VariableScale) and exact standard
/// operators (`+`, `-`, `*`, `%`, unary `-`, compound assignments, and `Sum`), while intentionally
/// omitting `Copy`, [`ConstVariableScale`](crate::traits::ConstVariableScale), and `/`.
///
/// ```compile_fail,E0369
/// use karat::GrowableDecimal;
///
/// let a = <GrowableDecimal>::one();
/// let b = <GrowableDecimal>::one();
/// let _ = a / b;
/// ```
///
/// ```compile_fail,E0277
/// use karat::{GrowableDecimal, traits::ConstVariableScale};
///
/// fn need_const<T: ConstVariableScale>() {}
/// need_const::<GrowableDecimal>();
/// ```
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub type GrowableDecimal<D = typenum::U4096> = DynamicDecimal<D, Growable>;

/// Signed owned coefficient storage that grows on demand in guarded `u64` words.
///
/// Small values occupy only the words they need, and zero may hold no heap allocation at all.
/// Every nonzero magnitude lives in a single guarded heap block so that under the `zeroize` feature
/// all initialized words — including unused reserve capacity — are wiped before being freed, on
/// return and on unwinding.
///
/// `Growable` has no public constructor; construct values through
/// [`DynamicDecimal<D, Growable>`](DynamicDecimal) methods such as `from_le_words`, `zero`, `one`,
/// or `parse`. On machines with 16-bit pointers one block holds at most 32,767 bytes, so an
/// operation on tens of thousands of digits can be refused there, or panic where it has no way to
/// refuse.
///
/// Invalid budgets, `Copy`, and direct construction are rejected at compile time:
///
/// ```compile_fail,E0599
/// use karat::{DynamicDecimal, Growable, typenum::U0};
///
/// let _ = DynamicDecimal::<U0, Growable>::zero();
/// ```
///
/// ```compile_fail,E0599
/// use karat::{
///   DynamicDecimal, Growable,
///   typenum::{Add1, U1048576},
/// };
///
/// let _ = DynamicDecimal::<Add1<U1048576>, Growable>::zero();
/// ```
///
/// ```compile_fail,E0599
/// use karat::{
///   DynamicDecimal, Growable,
///   typenum::{B0, B1, UInt, UTerm},
/// };
///
/// type NonCanonicalOne = UInt<UInt<UTerm, B0>, B1>;
/// let _ = DynamicDecimal::<NonCanonicalOne, Growable>::zero();
/// ```
///
/// ```compile_fail,E0277
/// use karat::Growable;
///
/// fn need_copy<T: Copy>() {}
/// need_copy::<Growable>();
/// ```
pub struct Growable {
  negative: bool,
  used: usize,
  words: WorkBuf<u64>,
}

impl Growable {
  /// Returns zero with no heap allocation.
  #[inline]
  pub(crate) fn zero() -> Self {
    Self {
      negative: false,
      used: 0,
      words: WorkBuf::default(),
    }
  }

  /// Returns `1` in a single guarded word.
  #[inline]
  pub(crate) fn one() -> Result<Self, DynamicDecimalError> {
    let mut words = space(1)?;
    words[0] = 1;
    Ok(Self {
      negative: false,
      used: 1,
      words,
    })
  }

  /// Wraps `(negative, used, words)`, trimming high zero words. Zero has no sign and keeps no
  /// block: `words` is freed.
  #[inline]
  pub(crate) fn from_parts_raw(negative: bool, used: usize, words: WorkBuf<u64>) -> Self {
    let mut out = Self {
      negative,
      used,
      words,
    };
    out.trim();
    if out.used == 0 {
      return Self::zero();
    }
    out
  }

  /// Borrows the live little-endian magnitude words (`words[..used]`).
  #[inline]
  pub(crate) fn live(&self) -> &[u64] {
    &self.words[..self.used]
  }

  /// Returns the current guarded word capacity of this coefficient.
  #[inline]
  pub(crate) fn capacity(&self) -> usize {
    self.words.len()
  }

  /// Negates a nonzero coefficient in place without reallocating.
  #[inline]
  pub(crate) fn negate_in_place(&mut self) {
    if self.used != 0 {
      self.negative = !self.negative;
    }
  }

  /// Overwrites `self` with `(negative, live)`, reusing existing guarded capacity when sufficient
  /// and clearing obsolete digits, or swapping in a guarded replacement block when growing.
  pub(crate) fn store_live(
    &mut self,
    negative: bool,
    live: &[u64],
  ) -> Result<(), DynamicDecimalError> {
    let live = trim_slice(live);
    let old_used = self.used;
    if live.is_empty() {
      self.clear_range(0, old_used);
      self.used = 0;
      self.negative = false;
      return Ok(());
    }
    if self.words.len() >= live.len() {
      self.words[..live.len()].copy_from_slice(live);
      self.clear_range(live.len(), old_used);
      self.used = live.len();
      self.negative = negative;
      return Ok(());
    }
    let mut replacement = space(live.len())?;
    replacement.copy_from_slice(live);
    core::mem::swap(&mut self.words, &mut replacement);
    self.used = live.len();
    self.negative = negative;
    Ok(())
  }

  /// Replaces `self` with a validated owned `next`, retaining `self`'s larger guarded reserve when
  /// shrinking and moving `next`'s block directly when growing.
  pub(crate) fn assign_from_owned(&mut self, next: Self) {
    let old_used = self.used;
    if next.used == 0 {
      self.clear_range(0, old_used);
      self.used = 0;
      self.negative = false;
      return;
    }
    if self.words.len() >= next.used {
      self.words[..next.used].copy_from_slice(next.live());
      self.clear_range(next.used, old_used);
      self.used = next.used;
      self.negative = next.negative;
      return;
    }
    *self = next;
  }

  /// Removes logical high zero words without shrinking physical capacity, and clears `negative`
  /// when the magnitude becomes zero.
  #[inline]
  pub(crate) fn trim(&mut self) {
    while self.used > 0 && self.words[self.used - 1] == 0 {
      self.used -= 1;
    }
    if self.used == 0 {
      self.negative = false;
    }
  }

  /// Clears obsolete words in `from..to`, wiping them when `zeroize` is enabled.
  #[inline]
  fn clear_range(&mut self, from: usize, to: usize) {
    if from >= to {
      return;
    }
    #[cfg(feature = "zeroize")]
    ::zeroize::Zeroize::zeroize(&mut self.words[from..to]);
    #[cfg(not(feature = "zeroize"))]
    self.words[from..to].fill(0);
  }

  /// Returns `true` if this coefficient is zero.
  #[inline]
  pub(crate) fn is_zero(&self) -> bool {
    self.used == 0
  }

  /// Returns `true` if this coefficient is strictly negative.
  #[inline]
  pub(crate) fn is_negative(&self) -> bool {
    self.negative && self.used != 0
  }

  /// Returns `true` if this coefficient is strictly positive.
  #[inline]
  pub(crate) fn is_positive(&self) -> bool {
    !self.negative && self.used != 0
  }

  /// Wipes the entire initialized word extent and metadata in place.
  #[cfg(feature = "zeroize")]
  #[inline]
  pub(crate) fn zeroize_all(&mut self) {
    ::zeroize::Zeroize::zeroize(&mut self.words[..]);
    ::zeroize::Zeroize::zeroize(&mut self.used);
    ::zeroize::Zeroize::zeroize(&mut self.negative);
  }

  /// Wire-format chunk size in bytes (32 `u64` words) for streaming `Growable` codecs.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  const WIRE_CHUNK: usize = 256;

  /// The most words of the first block of a `Growable` magnitude (512 `u64` words = 4 KiB). Later
  /// blocks hold at most twice the words that have arrived.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  const WIRE_INIT_WORDS: usize = 512;

  /// Builds the coefficient of ASCII `digits` without a leading zero.
  #[cfg(any(
    feature = "diesel-mariadb",
    feature = "diesel-mysql",
    feature = "diesel-postgres",
    feature = "diesel-sqlite",
    feature = "postgres-types",
    feature = "sqlx-any",
    feature = "sqlx-mysql",
    feature = "sqlx-postgres",
    feature = "sqlx-sqlite"
  ))]
  pub(crate) fn from_digits(negative: bool, digits: &[u8]) -> Result<Self, DynamicDecimalError> {
    let count = u32::try_from(digits.len()).map_err(|_| DynamicDecimalError::OutOfRange)?;
    let (words, used) = text::append19(digits, 0, digits.len(), count)?;
    Ok(Self::from_parts_raw(negative, used, words))
  }

  /// Allocates `n` zeroed `u64` words wrapped in a guarded [`WorkBuf`].
  #[cfg(feature = "rand")]
  #[inline]
  pub(crate) fn alloc_words(n: usize) -> Result<WorkBuf<u64>, DynamicDecimalError> {
    space(n)
  }

  /// Exact maximum minimal byte length of a `digits`-digit unsigned decimal integer
  /// (`10^digits - 1`) for every `1 <= digits <= 1_048_576`.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  #[inline]
  const fn max_mag_bytes(digits: u32) -> u32 {
    words::pow10_bits(digits).div_ceil(8) as u32
  }

  /// Minimal little-endian byte length of a trimmed `u64` magnitude slice (`0` for empty/zero).
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  #[inline]
  pub(crate) fn mag_byte_len(live: &[u64]) -> usize {
    let Some(&top) = live.last() else {
      return 0;
    };
    let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
    (live.len() - 1) * 8 + top_bytes
  }

  /// Packs little-endian `bytes` into `dst` (`dst.len() == bytes.len().div_ceil(8)`).
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  #[inline]
  fn pack_le_bytes(bytes: &[u8], dst: &mut [u64]) {
    for (slot, chunk) in dst.iter_mut().zip(bytes.chunks(8)) {
      let mut word = [0u8; 8];
      word[..chunk.len()].copy_from_slice(chunk);
      *slot = u64::from_le_bytes(word);
    }
  }

  /// Streams a `Growable` decimal's canonical wire encoding (`sign: u8`, codec-specific byte length
  /// via `write_len`, `len` LE magnitude bytes, `scale: i32` LE) in 256-byte chunks through
  /// `write`.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  pub(crate) fn write_wire<S: ?Sized, E>(
    &self,
    state: &mut S,
    scale: i32,
    mut write_len: impl FnMut(&mut S, u32) -> Result<(), E>,
    mut write: impl FnMut(&mut S, &[u8]) -> Result<(), E>,
  ) -> Result<(), E> {
    let live = self.live();
    let sign = u8::from(self.is_negative());
    let byte_len = Self::mag_byte_len(live);
    write(state, &[sign])?;
    write_len(state, byte_len as u32)?;
    if let Some((&top, init)) = live.split_last() {
      let mut chunk = [0u8; Self::WIRE_CHUNK];
      let mut pos = 0usize;
      for &word in init {
        chunk[pos..pos + 8].copy_from_slice(&word.to_le_bytes());
        pos += 8;
        if pos == chunk.len() {
          write(state, &chunk)?;
          pos = 0;
        }
      }
      let top_bytes = 8 - (top.leading_zeros() / 8) as usize;
      chunk[pos..pos + top_bytes].copy_from_slice(&top.to_le_bytes()[..top_bytes]);
      write(state, &chunk[..pos + top_bytes])?;
    }
    write(state, &scale.to_le_bytes())
  }

  /// Reads and validates a `Growable` decimal's canonical wire encoding from `state` in 256-byte
  /// stack chunks, packing each chunk straight into guarded `u64` words.
  ///
  /// `read_len` decodes the codec-specific length prefix (`u32` LE for `borsh`, `Compact<u32>`
  /// for SCALE). After validating the sign and digit-capacity length bound, `check_len` may reject
  /// lengths exceeding known remaining input before any allocation occurs. The first allocation
  /// holds `min(total_words, 512)` words and subsequent growths double capacity up to
  /// `total_words`, with both blocks alive while the words are copied, so a false length takes at
  /// most 4 KiB, or three times the bytes that have arrived if that is more. Before each allocation
  /// or growth, `charge` receives the newly added byte count.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec"))]
  pub(crate) fn read_wire<S, E>(
    state: &mut S,
    max_digits: u32,
    mut read_len: impl FnMut(&mut S) -> Result<u32, E>,
    mut check_len: impl FnMut(&mut S, usize) -> Result<(), E>,
    mut read: impl FnMut(&mut S, &mut [u8]) -> Result<(), E>,
    mut charge: impl FnMut(&mut S, usize) -> Result<(), E>,
    mut invalid: impl FnMut(&'static str) -> E,
  ) -> Result<(Self, i32), E> {
    let mut sign_buf = [0u8; 1];
    read(state, &mut sign_buf)?;
    let sign = sign_buf[0];
    if sign > 1 {
      return Err(invalid("invalid growable decimal sign"));
    }
    let len = read_len(state)?;
    if len == 0 {
      if sign != 0 {
        return Err(invalid("negative sign on zero growable decimal"));
      }
      let mut scale_buf = [0u8; 4];
      read(state, &mut scale_buf)?;
      return Ok((Self::zero(), i32::from_le_bytes(scale_buf)));
    }
    if len > Self::max_mag_bytes(max_digits) {
      return Err(invalid("growable decimal length exceeds digit capacity"));
    }
    let byte_len = usize::try_from(len)
      .map_err(|_| invalid("growable decimal length exceeds platform limit"))?;
    check_len(state, byte_len)?;
    let total_words = byte_len.div_ceil(8);
    if total_words
      .checked_mul(size_of::<u64>())
      .is_none_or(|bytes| bytes > isize::MAX as usize)
    {
      return Err(invalid("growable decimal exceeds allocation limits"));
    }

    let mut chunk = [0u8; Self::WIRE_CHUNK];
    let mut words = WorkBuf::<u64>::default();
    let mut offset = 0usize;
    let mut word_offset = 0usize;
    while offset < byte_len {
      let take = (byte_len - offset).min(Self::WIRE_CHUNK);
      read(state, &mut chunk[..take])?;
      if offset + take == byte_len && chunk[take - 1] == 0 {
        return Err(invalid(
          "non-canonical trailing zero byte in growable decimal",
        ));
      }
      let chunk_words = take.div_ceil(8);
      let next_words = word_offset + chunk_words;
      if words.len() < next_words {
        let next_cap = if words.is_empty() {
          total_words.min(Self::WIRE_INIT_WORDS)
        } else {
          words.len().saturating_mul(2).min(total_words)
        }
        .max(next_words);
        charge(state, (next_cap - words.len()) * size_of::<u64>())?;
        words::ensure(&mut words, word_offset, next_cap)
          .map_err(|_| invalid("growable decimal exceeds allocation limits"))?;
      }
      Self::pack_le_bytes(&chunk[..take], &mut words[word_offset..next_words]);
      offset += take;
      word_offset = next_words;
    }

    let mut scale_buf = [0u8; 4];
    read(state, &mut scale_buf)?;
    if !fits_decimal(&words[..total_words], max_digits)
      .map_err(|_| invalid("decimal coefficient out of range"))?
    {
      return Err(invalid("decimal coefficient out of range"));
    }
    Ok((
      Self::from_parts_raw(sign == 1, total_words, words),
      i32::from_le_bytes(scale_buf),
    ))
  }

  /// Returns `words + self` in the block of `words`, which has room for the sum.
  #[cfg(feature = "rand")]
  pub(crate) fn add_to(&self, mut words: WorkBuf<u64>) -> Self {
    let negative = add::add_in_place(false, &mut words, self.is_negative(), self.live());
    Self::from_parts_raw(negative, words.len(), words)
  }

  /// Returns `value - 1`, in the block of an owned `value` where that has room.
  #[cfg(feature = "rand")]
  pub(crate) fn less_one(value: Cow<'_, Self>) -> Result<Self, DynamicDecimalError> {
    if value.is_positive() && value.live() == [1] {
      return Ok(Self::zero());
    }
    let (used, negative) = (value.used, !value.is_positive());
    // Below zero the magnitude grows, past its words where all of their bits are set.
    let need = used + usize::from(negative && value.live().iter().all(|&word| word == u64::MAX));
    let mut words = match value {
      Cow::Owned(value) if value.words.len() >= need => value.words,
      value => {
        let mut words = space(need)?;
        words[..used].copy_from_slice(value.live());
        words
      }
    };
    let negative = add::add_in_place(negative, &mut words[..need], true, &[1]);
    Ok(Self::from_parts_raw(negative, need, words))
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl Clone for Growable {
  /// Copies the live word prefix into independent guarded storage without retaining dead reserve.
  fn clone(&self) -> Self {
    if self.used == 0 {
      return Self::zero();
    }
    let mut words = space(self.used).expect("existing growable coefficient fits allocation limits");
    words.copy_from_slice(self.live());
    Self {
      negative: self.negative,
      used: self.used,
      words,
    }
  }

  /// Copies `source` into `self`, reusing existing capacity when sufficient and clearing obsolete
  /// digits, or swapping in a guarded replacement block when growing.
  fn clone_from(&mut self, source: &Self) {
    let old_used = self.used;
    if source.used == 0 {
      self.clear_range(0, old_used);
      self.used = 0;
      self.negative = false;
      return;
    }
    if self.words.len() >= source.used {
      self.words[..source.used].copy_from_slice(source.live());
      self.clear_range(source.used, old_used);
      self.used = source.used;
      self.negative = source.negative;
      return;
    }
    let mut replacement =
      space(source.used).expect("existing growable coefficient fits allocation limits");
    replacement.copy_from_slice(source.live());
    core::mem::swap(&mut self.words, &mut replacement);
    self.used = source.used;
    self.negative = source.negative;
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl PartialEq for Growable {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.negative == other.negative && self.live() == other.live()
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl Eq for Growable {}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl Hash for Growable {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.negative.hash(state);
    let live = self.live();
    live.len().hash(state);
    for &word in live {
      word.hash(state);
    }
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl fmt::Debug for Growable {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    let live = self.live();
    if live.is_empty() {
      return f.write_str("0");
    }
    if self.negative {
      f.write_str("-")?;
    }
    if live.len() == 1 {
      let mut buf = [0_u8; 20];
      let start = int::u64::write_digits(live[0], &mut buf);
      let text = core::str::from_utf8(&buf[start..]).map_err(|_| fmt::Error)?;
      return f.write_str(text);
    }
    let (digits, start) = format_mag_digits(live).map_err(|_| fmt::Error)?;
    let text = core::str::from_utf8(&digits[start..]).map_err(|_| fmt::Error)?;
    f.write_str(text)
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Maximum number of decimal coefficient digits, including trailing zeros.
  pub const DIGITS: u32 = D::U32;

  /// `Growable` is always signed.
  pub const SIGNED: bool = true;

  /// Returns `0` at scale `0` without allocating.
  #[must_use]
  #[inline]
  pub fn zero() -> Self {
    Self::from_valid_parts(Growable::zero(), 0)
  }

  /// Returns `1` at scale `0`.
  #[must_use]
  #[inline]
  pub fn one() -> Self {
    Self::from_valid_parts(
      Growable::one().expect("single word fits allocation limits"),
      0,
    )
  }

  /// Validates that `|coefficient| <= 10^DIGITS - 1` and pairs it with `scale`, reusing the
  /// supplied [`Growable`] allocation on success.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `10^DIGITS - 1`.
  pub fn from_parts(mut coefficient: Growable, scale: i32) -> Result<Self, DynamicDecimalError> {
    coefficient.trim();
    if !fits_decimal(coefficient.live(), Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    Ok(Self::from_valid_parts(coefficient, scale))
  }

  /// Builds a growable decimal from already-validated `(coefficient, scale)` parts.
  #[cfg(any(feature = "borsh", feature = "parity-scale-codec", feature = "rand"))]
  #[inline]
  pub(crate) fn from_validated_growable(coefficient: Growable, scale: i32) -> Self {
    Self::from_valid_parts(coefficient, scale)
  }

  /// Moves both the growable coefficient and the scale out of `self`.
  #[must_use]
  #[inline]
  pub fn into_parts(self) -> (Growable, i32) {
    (self.coefficient, self.scale)
  }

  /// Returns `true` if the value is zero at any scale.
  #[must_use]
  #[inline]
  pub fn is_zero(&self) -> bool {
    self.coefficient.is_zero()
  }

  /// Returns `true` if the value is strictly less than zero.
  #[must_use]
  #[inline]
  pub fn is_negative(&self) -> bool {
    self.coefficient.is_negative()
  }

  /// Returns `true` if the value is strictly greater than zero.
  #[must_use]
  #[inline]
  pub fn is_positive(&self) -> bool {
    self.coefficient.is_positive()
  }

  /// Builds a value from unsigned little-endian `u64` `magnitude` words, a `negative` sign flag,
  /// and `scale`.
  ///
  /// Trailing zero words are ignored, an empty or all-zero slice clears `negative` and yields
  /// zero at `scale` without allocating, and out-of-range magnitudes are rejected before
  /// allocating result storage.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::OutOfRange`] if the trimmed magnitude exceeds `10^DIGITS - 1`.
  pub fn from_le_words(
    magnitude: &[u64],
    negative: bool,
    scale: i32,
  ) -> Result<Self, DynamicDecimalError> {
    let trimmed = trim_slice(magnitude);
    if trimmed.is_empty() {
      return Ok(Self::from_valid_parts(Growable::zero(), scale));
    }
    if !fits_decimal(trimmed, Self::DIGITS)? {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let mut words = space(trimmed.len())?;
    words.copy_from_slice(trimmed);
    Ok(Self::from_valid_parts(
      Growable::from_parts_raw(negative, trimmed.len(), words),
      scale,
    ))
  }

  /// Returns the minimal number of little-endian `u64` words required to hold `|coefficient|`.
  ///
  /// Zero requires `0` words.
  #[must_use]
  #[inline]
  pub fn magnitude_len(&self) -> usize {
    self.coefficient.live().len()
  }

  /// Copies the minimal little-endian `u64` words of `|coefficient|` into `words` and returns
  /// the number of words written without touching any trailing elements.
  ///
  /// # Errors
  ///
  /// Returns [`DynamicDecimalError::BufferTooSmall`] without modifying `words` if
  /// `words.len() < self.magnitude_len()`.
  #[inline]
  pub fn copy_magnitude_to(&self, words: &mut [u64]) -> Result<usize, DynamicDecimalError> {
    let live = self.coefficient.live();
    if words.len() < live.len() {
      return Err(DynamicDecimalError::BufferTooSmall);
    }
    words[..live.len()].copy_from_slice(live);
    Ok(live.len())
  }
}

#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<D> Default for DynamicDecimal<D, Growable>
where
  D: Unsigned + Canonical + NonZero + IsLessOrEqual<U1048576, Output = B1>,
{
  /// Returns `0` at scale `0`.
  #[inline]
  fn default() -> Self {
    Self::zero()
  }
}
