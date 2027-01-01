//! The generators and shrinking chains of the decimals, `FixedBytes` and `FixedHash` that the
//! `arbitrary`, `proptest` and `quickcheck` features share. Those of the integers and `FixedBits`
//! are in [`integer`], those of `Scaled` and the run-time decimals in [`dynamic`], and those of the
//! floats in `crate::float::sample`. The features differ only in where the random choices come
//! from, a [`Source`].
//!
//! A coefficient is an edge value with probability 1/8. Otherwise it is built digit by digit: its
//! number of digits is uniform in `1..=D`, where `D = Integral + Fraction`, its first digit is
//! uniform in `1..=9`, or in `0..=9` for a single digit, and each other digit is uniform in
//! `0..=9`, so the coefficient is uniform among the numbers with that many digits. A uniform
//! coefficient would instead almost always have `D` digits. With probability 1/4, a uniform number
//! of its trailing digits, fewer than all of them, is then set to zero, which makes values on a
//! coarser step, such as `64250.50`, and exact multiples frequent. A signed storage gives a
//! nonzero coefficient either sign.

use core::convert::Infallible;
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use core::marker::PhantomData;

use crate::{
  BytesRepr, FitsBytes,
  bytes::repr::BytesCore,
  integer::byte_count,
  layout::{DigitBuf, InlineCore, InlineStorage, Layout, LayoutDigits, Storage, Token},
  rounding::RoundingMode,
};
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use crate::{Decimal, FixedBytes};

pub(crate) mod integer;

/// A source of random choices: the bytes of `arbitrary`, or the random number generator of
/// `proptest` or `quickcheck`.
pub(crate) trait Source {
  /// Returns a value in `0..n`. Requires `1 <= n <= 512`.
  fn below(&mut self, n: u32) -> u32;

  /// Returns a value in `0..n` for any `n >= 1`.
  fn below_wide(&mut self, n: u32) -> u32 {
    if n <= 512 {
      self.below(n)
    } else {
      let mut bits = 0u32;
      for _ in 0..4 {
        bits = (bits << 8) | self.below(256);
      }
      ((u64::from(bits) * u64::from(n)) >> 32) as u32
    }
  }

  /// Returns a uniform byte in `0..=255`.
  fn byte(&mut self) -> u8 {
    self.below(256) as u8
  }
}

/// Every rounding mode. `Down` comes first, so that shrinking moves toward it: it truncates, which
/// separates a failure of the division or quantization from one of the rounding rule.
pub(crate) static MODES: [RoundingMode; 8] = [
  RoundingMode::Down,
  RoundingMode::Up,
  RoundingMode::Ceiling,
  RoundingMode::Floor,
  RoundingMode::HalfUp,
  RoundingMode::HalfDown,
  RoundingMode::HalfEven,
  RoundingMode::Up05,
];

/// Returns a rounding mode chosen uniformly.
#[cfg(any(feature = "arbitrary", feature = "quickcheck"))]
pub(crate) fn mode(source: &mut impl Source) -> RoundingMode {
  MODES[source.below(MODES.len() as u32) as usize]
}

/// Returns a coefficient in the range of `Decimal<I, F, R>`, drawn as the module describes, in the
/// inline storage of `R`, in which the generator computes.
pub(crate) fn coefficient<I, F, R>(source: &mut impl Source) -> R::Inline
where
  R: Storage,
  (I, F): Layout<R>,
{
  generate(
    source,
    <(I, F) as LayoutDigits<R>>::DIGITS,
    <(I, F) as LayoutDigits<R>>::FRACTION,
  )
}

/// Returns a coefficient of at most `digits` digits, `fraction` of them fraction digits. Requires
/// `fraction <= digits` and `R` to hold `10^digits`, as the storage of a layout does.
fn generate<R: InlineStorage>(source: &mut impl Source, digits: u32, fraction: u32) -> R {
  let magnitude: R = if source.below(8) == 0 {
    edge(source, digits, fraction)
  } else {
    digit_wise(source, digits)
  };
  // Only a signed storage negates a nonzero value, so only a signed storage draws a sign.
  match magnitude.checked_neg(Token::new()) {
    Some(negated) if !magnitude.is_zero(Token::new()) && source.below(2) == 1 => negated,
    _ => magnitude,
  }
}

/// The kinds of edge value, as magnitudes in units of `10^-Fraction`. A kind with an exponent `k`
/// draws it after the kind.
#[derive(Clone, Copy)]
enum Edge {
  /// Zero.
  Zero,
  /// One unit in the last place.
  Ulp,
  /// One, `10^Fraction`, for a layout with an integral digit.
  One,
  /// The largest magnitude, `10^D - 1`.
  Max,
  /// `10^k`, for `k` in `0..D`.
  Power,
  /// `10^k - 1`, which is `k` nines, for `k` in `0..D`.
  Nines,
  /// `5 * 10^k`, for `k` in `0..D`: halfway between the multiples zero and `10^(k + 1)`, so a tie
  /// whose quotient toward zero is even.
  Five,
  /// `15 * 10^k`, for `k` in `0..D - 1`: halfway between `10^(k + 1)` and `2 * 10^(k + 1)`, a tie
  /// whose quotient toward zero is odd, which `HalfEven` rounds away from zero.
  Fifteen,
}

impl Edge {
  /// Every kind, in the order in which a choice indexes the kinds that apply.
  const ALL: [Self; 8] = [
    Self::Zero,
    Self::Ulp,
    Self::One,
    Self::Max,
    Self::Power,
    Self::Nines,
    Self::Five,
    Self::Fifteen,
  ];

  /// Returns `true` if the values of the kind fit `digits` digits, `fraction` of them fraction
  /// digits.
  const fn applies(self, digits: u32, fraction: u32) -> bool {
    match self {
      Self::One => fraction < digits,
      Self::Fifteen => digits >= 2,
      _ => true,
    }
  }
}

/// Returns an edge magnitude: a kind chosen uniformly among those that apply, then its exponent
/// chosen uniformly.
fn edge<R: InlineStorage>(source: &mut impl Source, digits: u32, fraction: u32) -> R {
  let mut kinds = [Edge::Zero; Edge::ALL.len()];
  let mut count = 0;
  for kind in Edge::ALL {
    if kind.applies(digits, fraction) {
      kinds[count] = kind;
      count += 1;
    }
  }
  match kinds[source.below(count as u32) as usize] {
    Edge::Zero => small(0),
    Edge::Ulp => small(1),
    Edge::One => small::<R>(1).mul_pow10(fraction, Token::new()),
    Edge::Max => nines(digits),
    Edge::Power => small::<R>(1).mul_pow10(source.below(digits), Token::new()),
    Edge::Nines => nines(source.below(digits)),
    Edge::Five => small::<R>(5).mul_pow10(source.below(digits), Token::new()),
    Edge::Fifteen => small::<R>(15).mul_pow10(source.below(digits - 1), Token::new()),
  }
}

/// Returns a magnitude whose number of digits is uniform in `1..=digits` and which is uniform among
/// the numbers with that many digits, with a uniform number of its trailing digits, fewer than
/// all, set to zero with probability 1/4.
fn digit_wise<R: InlineStorage>(source: &mut impl Source, digits: u32) -> R {
  let len = 1 + source.below(digits) as usize;
  // The bytes from `len` on are not digits: only the first `len` are written and read.
  let mut buf = DigitBuf::<R>::default();
  // A first digit of zero would leave a longer number fewer digits.
  let first = if len >= 2 {
    1 + source.below(9)
  } else {
    source.below(10)
  };
  buf[0] = b'0' + first as u8;
  for digit in &mut buf[1..len] {
    *digit = b'0' + source.below(10) as u8;
  }
  if source.below(4) == 0 {
    // At most `len - 1` zeros, which keep the first digit and so the number of digits.
    let zeros = source.below(len as u32) as usize;
    buf[len - zeros..len].fill(b'0');
  }
  small::<R>(0).push_digits(&buf, 0, len, Token::new())
}

/// `value` in the storage `R`.
fn small<R: InlineStorage>(value: u8) -> R {
  value.convert(Token::new())
}

/// `10^count - 1`, which is `count` nines. Requires `R` to hold it, so that its digit buffer holds
/// the nines.
fn nines<R: InlineStorage>(count: u32) -> R {
  let count = count as usize;
  let mut buf = DigitBuf::<R>::default();
  buf[..count].fill(b'9');
  small::<R>(0).push_digits(&buf, 0, count, Token::new())
}

/// Marks a type that produces `Decimal<I, F, R>` values without holding one. The marker of a
/// function returning the decimal is `Send`, `Sync` and covariant whatever `I`, `F` and `R` are.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) type DecimalMarker<I, F, R> = PhantomData<fn() -> Decimal<I, F, R>>;

/// The candidates that shrinking tries in place of a coefficient `v = ±m` of `d` digits, each
/// strictly simpler by `(nonzero, negative, digits)`: zero, then `m` if `v` is negative, then `v`
/// truncated toward zero to its first digit, its first two digits, and so on up to `d - 1` digits.
/// Zero has none. As an iterator, it yields the candidates as decimals.
///
/// It holds the coefficient in its twin `V`, the inline storage of `R`, and computes the candidates
/// there, so that nothing is built in the storage `R` but a candidate that the iterator yields.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) struct Chain<I, F, R, V> {
  value: V,
  digits: u32,
  next: u32,
  decimal: DecimalMarker<I, F, R>,
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl<I, F, R, V> Chain<I, F, R, V>
where
  R: Storage<Inline = V>,
  V: InlineStorage,
{
  /// Returns the candidates for `value`, the twin of a coefficient in the range of
  /// `Decimal<I, F, R>`.
  pub(crate) fn new(value: V) -> Self {
    let mut buf = DigitBuf::<V>::default();
    let start = value.write_digits(&mut buf, Token::new());
    Self {
      value,
      digits: (buf.len() - start) as u32,
      next: 0,
      decimal: PhantomData,
    }
  }

  /// Returns the candidate at `index`, in the inline storage, or `None` past the last one.
  pub(crate) fn get(&self, index: u32) -> Option<V> {
    if self.value.is_zero(Token::new()) {
      return None;
    }
    if index == 0 {
      return Some(small(0));
    }
    let mut truncations = index - 1;
    if self.value.is_negative(Token::new()) {
      if truncations == 0 {
        return self.value.checked_neg(Token::new());
      }
      truncations -= 1;
    }
    // The truncations keep `truncations + 1` digits: `v / 10^k` for `k = d - 1, ..., 1`.
    if truncations + 1 < self.digits {
      Some(
        self
          .value
          .div_rem_pow10(self.digits - 1 - truncations, Token::new())
          .0,
      )
    } else {
      None
    }
  }
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl<I, F, R, V> Clone for Chain<I, F, R, V>
where
  V: Copy,
{
  fn clone(&self) -> Self {
    *self
  }
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl<I, F, R, V> Copy for Chain<I, F, R, V> where V: Copy {}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl<I, F, R, V> Iterator for Chain<I, F, R, V>
where
  R: Storage<Inline = V>,
  V: InlineStorage,
{
  type Item = Decimal<I, F, R>;

  fn next(&mut self) -> Option<Decimal<I, F, R>> {
    let candidate = self.get(self.next)?;
    self.next += 1;
    // A candidate has at most the digits of the value, so it is in the range of the type.
    Some(Decimal::from_coeff(R::from_twin(candidate, Token::new())))
  }
}

/// Returns a canonical inline value of `FixedBytes<B, R>` (and `FixedHash<B, R>`): with
/// probability 1/8 a structured boundary value (`ZERO`, `!ZERO`, single-bit flag `1 << k`,
/// alternating `0x55..` / `0xaa..`, or leading/trailing zero-byte prefix/suffix), and with
/// probability 7/8 uniform `BYTES` bytes with top `8 * BYTES - Bits` bits masked to `0`.
pub(crate) fn bytes<B, R>(source: &mut impl Source) -> R::Inline
where
  B: FitsBytes<R>,
  R: BytesRepr,
{
  bytes_generate::<R::Inline>(source, B::U32)
}

/// Structured boundary kinds for `FixedBytes`, `FixedHash`, and `FixedBits`.
#[derive(Clone, Copy)]
pub(super) enum BytesEdge {
  /// All zero bits (`ZERO`).
  Zero,
  /// All active bits set (`!ZERO`).
  AllOnes,
  /// Single set bit `1 << k` for uniform `k` in `0..Bits`.
  SingleBit,
  /// Alternating nibble pattern `0x55..` masked to `Bits`.
  Alt55,
  /// Alternating nibble pattern `0xaa..` masked to `Bits`.
  AltAa,
  /// Leading zero-byte prefix of `1..BYTES` bytes followed by a non-zero byte and uniform bytes.
  LeadingZeroBytes,
  /// Trailing zero-byte suffix of `1..BYTES` bytes preceded by uniform bytes ending in a non-zero
  /// byte.
  TrailingZeroBytes,
}

impl BytesEdge {
  pub(super) const ALL: [Self; 7] = [
    Self::Zero,
    Self::AllOnes,
    Self::SingleBit,
    Self::Alt55,
    Self::AltAa,
    Self::LeadingZeroBytes,
    Self::TrailingZeroBytes,
  ];

  pub(super) const fn applies(self, byte_len: usize) -> bool {
    match self {
      Self::LeadingZeroBytes | Self::TrailingZeroBytes => byte_len >= 2,
      _ => true,
    }
  }
}

/// Generates a canonical `bits`-bit value in inline storage `V`.
fn bytes_generate<V: BytesCore>(source: &mut impl Source, bits: u32) -> V {
  if bits == 0 {
    return V::zero(Token::new());
  }
  if source.below(8) == 0 {
    bytes_edge(source, bits)
  } else {
    bytes_from_fn(bits, |_| source.byte())
  }
}

/// The value of `bits` bits whose big-endian bytes `byte_at` gives, called once for each from the
/// first one on, with the bits at `bits` and above cleared.
fn bytes_from_fn<V: BytesCore>(bits: u32, mut byte_at: impl FnMut(usize) -> u8) -> V {
  let fill = |bytes: &mut [u8]| {
    for (index, byte) in bytes.iter_mut().enumerate() {
      *byte = byte_at(index);
    }
    if let Some(first) = bytes.first_mut() {
      *first &= u8::MAX >> (bits.wrapping_neg() % 8);
    }
    Ok::<_, Infallible>(())
  };
  let Ok(value) = V::try_from_be_bytes_with(bits, fill, Token::new());
  value
}

/// Generates a structured boundary value of `bits >= 1` bits in inline storage `V`.
fn bytes_edge<V: BytesCore>(source: &mut impl Source, bits: u32) -> V {
  let byte_len = byte_count(bits);
  let mut kinds = [BytesEdge::Zero; BytesEdge::ALL.len()];
  let mut count = 0;
  for kind in BytesEdge::ALL {
    if kind.applies(byte_len) {
      kinds[count] = kind;
      count += 1;
    }
  }
  match kinds[source.below(count as u32) as usize] {
    BytesEdge::Zero => V::zero(Token::new()),
    BytesEdge::AllOnes => V::zero(Token::new()).not_bits(bits, Token::new()),
    BytesEdge::SingleBit => {
      let bit = source.below_wide(bits);
      let target = byte_len - 1 - (bit / 8) as usize;
      let mask = 1u8 << (bit % 8);
      bytes_from_fn(bits, |i| if i == target { mask } else { 0 })
    }
    BytesEdge::Alt55 => bytes_from_fn(bits, |_| 0x55),
    BytesEdge::AltAa => bytes_from_fn(bits, |_| 0xaa),
    BytesEdge::LeadingZeroBytes => {
      let zeros = 1 + source.below_wide((byte_len - 1) as u32) as usize;
      bytes_from_fn(bits, |i| {
        if i < zeros {
          0
        } else if i == zeros {
          1 + source.below(255) as u8
        } else {
          source.byte()
        }
      })
    }
    BytesEdge::TrailingZeroBytes => {
      let zeros = 1 + source.below_wide((byte_len - 1) as u32) as usize;
      let keep = byte_len - zeros;
      let rem = bits % 8;
      bytes_from_fn(bits, |i| {
        if i + 1 < keep {
          source.byte()
        } else if i + 1 == keep {
          if keep == 1 && rem != 0 {
            let max_nonzero = (1u32 << rem) - 1;
            1 + source.below(max_nonzero) as u8
          } else {
            1 + source.below(255) as u8
          }
        } else {
          0
        }
      })
    }
  }
}

/// Marks a type that produces `FixedBytes<B, R>` values without holding one.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) type BytesMarker<B, R> = PhantomData<fn() -> FixedBytes<B, R>>;

/// Returns shrinking candidate `index` for `value` (`bits` active bits), or `None` past the last
/// candidate.
///
/// For a non-zero value with rightmost non-zero big-endian byte at `last_nz`, candidates are in
/// order: `ZERO`, each non-zero prefix `bytes[0..=i]` (`i < last_nz` with `bytes[i] != 0`, zeroing
/// trailing bytes `i + 1..`), and then `value` with trailing set bits of `bytes[last_nz]` cleared
/// (keeping the top `1, 2, ..., popcount(bytes[last_nz]) - 1` set bits of `bytes[last_nz]`).
/// Every candidate is strictly simpler in `(nonzero, last_nz, popcount(bytes[last_nz]))` and
/// strictly reduces `count_ones` toward `ZERO`, preserving zero unused bits above `bits`.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
pub(crate) fn bytes_shrink_candidate<V: BytesCore + Copy>(
  value: &V,
  bits: u32,
  index: usize,
) -> Option<V> {
  if bits == 0 || value.is_zero(Token::new()) {
    return None;
  }
  if index == 0 {
    return Some(V::zero(Token::new()));
  }
  let byte_len = byte_count(bits);
  let tz = value.trailing_zeros_bits(bits, Token::new());
  let last_nz = byte_len - 1 - (tz / 8) as usize;
  let mut seen = 0usize;
  for i in 0..last_nz {
    if value.be_byte_at(i, bits, Token::new()) != 0 {
      seen += 1;
      if seen == index {
        let shift = ((byte_len - 1 - i) * 8) as u32;
        return Some(
          value
            .shr_bits(shift, bits, Token::new())
            .shl_bits(shift, bits, Token::new()),
        );
      }
    }
  }
  let bit_index = index - 1 - seen;
  let last_byte = value.be_byte_at(last_nz, bits, Token::new());
  let ones = last_byte.count_ones() as usize;
  if bit_index + 1 >= ones {
    return None;
  }
  let keep_ones = bit_index + 1;
  let mut rem = last_byte;
  let mut kept = 0u8;
  for _ in 0..keep_ones {
    let bit = 0x80u8 >> rem.leading_zeros();
    kept |= bit;
    rem &= !bit;
  }
  let byte_shift = ((byte_len - 1 - last_nz) * 8) as u32;
  let bit_shift = byte_shift + kept.trailing_zeros();
  Some(
    value
      .shr_bits(bit_shift, bits, Token::new())
      .shl_bits(bit_shift, bits, Token::new()),
  )
}

/// Iterator yielding shrinking candidates of a [`FixedBytes<B, R>`] value toward `ZERO`.
#[cfg(feature = "quickcheck")]
pub(crate) struct BytesChain<B, R, V> {
  value: V,
  next: usize,
  bytes: BytesMarker<B, R>,
}

#[cfg(feature = "quickcheck")]
impl<B, R, V> BytesChain<B, R, V> {
  /// Returns the shrinking iterator for `value` in inline storage `V`.
  pub(crate) fn new(value: V) -> Self {
    Self {
      value,
      next: 0,
      bytes: PhantomData,
    }
  }
}

#[cfg(feature = "quickcheck")]
impl<B, R, V> Iterator for BytesChain<B, R, V>
where
  B: FitsBytes<R>,
  R: BytesRepr + BytesCore<Inline = V>,
  V: BytesCore + Copy,
{
  type Item = FixedBytes<B, R>;

  fn next(&mut self) -> Option<FixedBytes<B, R>> {
    let candidate = bytes_shrink_candidate(&self.value, B::U32, self.next)?;
    self.next += 1;
    Some(FixedBytes::wrap(R::from_inline(&candidate, Token::new())))
  }
}

pub(crate) mod dynamic;

#[cfg(all(test, not(any(karat_test_integers, karat_test_storage))))]
pub(crate) mod tests;
