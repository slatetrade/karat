//! Exact coefficient-and-scale interchange with `bigdecimal::BigDecimal`.
//!
//! Both conversions borrow their input and preserve every decimal digit and signed `i32` scale
//! without rounding, normalizing, or going through text. Convert values through `TryFrom`, never
//! raw bytes. All fixed-capacity storages use stack scratch buffers exclusively, even when `std`
//! or `alloc` is enabled; only the returned foreign `BigDecimal` allocation escapes on export.
//! An import of more than sixteen words fills the block that the growable value keeps.

use ::bigdecimal::num_bigint::{BigInt, BigUint, Sign};

use super::{DynamicDecimal, DynamicDecimalError, VariableScale};
#[cfg(any(feature = "std", feature = "alloc"))]
use super::{
  grow::words::{fits_decimal, pow10_bits},
  traits::sealed::Sealed,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Growable, int::work::WorkBuf, layout::Token};

/// Maximum little-endian `u64` magnitude words staged on the stack (1024 bits, covering all fixed
/// storages through `u1024`).
const STACK_WORDS: usize = 16;

/// Maximum little-endian `u32` digits staged on the stack (matching `STACK_WORDS`).
const STACK_DIGITS: usize = 32;

/// Lends a zero-initialized slice of `count` little-endian `u64` words to `fill`, keeping buffers
/// through 16 words on the stack and guarding wider buffers with [`WorkBuf`] under `std` or
/// `alloc`.
fn with_words<T>(
  count: usize,
  fill: impl FnOnce(&mut [u64]) -> Result<T, DynamicDecimalError>,
) -> Result<T, DynamicDecimalError> {
  if count <= STACK_WORDS {
    let mut stack = [0_u64; STACK_WORDS];
    return fill(&mut stack[..count]);
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut work = WorkBuf::new(std::vec![0_u64; count]);
    fill(&mut work)
  }
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  {
    Err(DynamicDecimalError::OutOfRange)
  }
}

/// Copies the words of `magnitude` into `dst`, which has as many.
fn copy_words(magnitude: &BigUint, dst: &mut [u64]) -> Result<(), DynamicDecimalError> {
  let words = magnitude.iter_u64_digits();
  if words.len() != dst.len() {
    return Err(DynamicDecimalError::OutOfRange);
  }
  for (slot, word) in dst.iter_mut().zip(words) {
    *slot = word;
  }
  Ok(())
}

/// Splits little-endian `u64` words into little-endian `u32` limbs filling `dst`.
#[inline]
fn write_u32_limbs(words: &[u64], dst: &mut [u32]) {
  for (pair, &word) in dst.chunks_mut(2).zip(words.iter()) {
    pair[0] = word as u32;
    if let Some(hi) = pair.get_mut(1) {
      *hi = (word >> 32) as u32;
    }
  }
}

/// Splits minimal little-endian `u64` magnitude words into little-endian `u32` limbs, dropping
/// only a zero upper half of the highest word, and passes the slice to `build`.
fn with_digits<T>(
  words: &[u64],
  build: impl FnOnce(&[u32]) -> T,
) -> Result<T, DynamicDecimalError> {
  let Some(&last) = words.last() else {
    return Ok(build(&[]));
  };
  let max_digits = words
    .len()
    .checked_mul(2)
    .ok_or(DynamicDecimalError::OutOfRange)?;
  let digit_len = if (last >> 32) == 0 {
    max_digits - 1
  } else {
    max_digits
  };
  if digit_len <= STACK_DIGITS {
    let mut stack = [0_u32; STACK_DIGITS];
    let dst = &mut stack[..digit_len];
    write_u32_limbs(words, dst);
    return Ok(build(dst));
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut work = WorkBuf::new(std::vec![0_u32; digit_len]);
    write_u32_limbs(words, &mut work);
    Ok(build(&work))
  }
  #[cfg(not(any(feature = "std", feature = "alloc")))]
  {
    Err(DynamicDecimalError::OutOfRange)
  }
}

/// Imports a borrowed `bigdecimal::BigDecimal` into any [`VariableScale`] [`DynamicDecimal`],
/// preserving its exact unscaled integer coefficient and signed `i32` scale.
///
/// The input is never cloned, normalized, or formatted as text. Precision and rounding remain
/// explicit at each `DynamicDecimal` call rather than relying on an ambient context: use
/// [`rescale_exact`](VariableScale::rescale_exact) or [`rescale`](VariableScale::rescale) before
/// exporting to request a different coefficient-and-scale pair.
///
/// ```
/// # #[cfg(feature = "bigdecimal")]
/// # {
/// use bigdecimal::BigDecimal as Old;
/// use core::num::NonZeroU32;
/// use karat::{DynamicDecimalError, RoundingMode::HalfEven, aliases::D100};
///
/// fn ratio(revenue: &Old, units: &Old, digits: NonZeroU32) -> Result<Old, DynamicDecimalError> {
///   let revenue = D100::try_from(revenue)?;
///   let units = D100::try_from(units)?;
///   let price = revenue.div_significant(&units, digits, HalfEven)?;
///   Old::try_from(&price)
/// }
///
/// let revenue: Old = "12.3400".parse().unwrap();
/// let units: Old = "3".parse().unwrap();
/// let p = NonZeroU32::new(6).unwrap();
/// let average = ratio(&revenue, &units, p)?;
/// assert_eq!(average.fractional_digit_count(), 5);
/// assert_eq!(average, "4.11333".parse::<Old>().unwrap());
///
/// // Rescale explicitly before export to change the coefficient-and-scale pair.
/// let original = D100::try_from(&revenue)?;
/// let cents = original.rescale_exact(2)?;
/// assert_eq!(cents, original);
/// assert_eq!(original.scale(), 4);
/// assert_eq!(cents.scale(), 2);
/// let exported = Old::try_from(&cents)?;
/// assert_eq!(exported.fractional_digit_count(), 2);
/// assert_eq!(exported, revenue);
/// # }
/// # Ok::<(), karat::DynamicDecimalError>(())
/// ```
///
/// # Errors
///
/// - [`DynamicDecimalError::ScaleOutOfRange`] if the input scale lies outside `i32`, including
///   for zero.
/// - [`DynamicDecimalError::Negative`] if the input is strictly negative and `Self` is unsigned.
/// - [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `10^DIGITS - 1`.
#[cfg_attr(docsrs, doc(cfg(feature = "bigdecimal")))]
impl<D, R> TryFrom<&::bigdecimal::BigDecimal> for DynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Error = DynamicDecimalError;

  fn try_from(value: &::bigdecimal::BigDecimal) -> Result<Self, Self::Error> {
    let (int_val, raw_scale) = value.as_bigint_and_scale();
    let scale = i32::try_from(raw_scale).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    let negative = int_val.sign() == Sign::Minus;
    if negative && !<Self as VariableScale>::SIGNED {
      return Err(DynamicDecimalError::Negative);
    }
    let magnitude = int_val.magnitude();
    let bits = magnitude.bits();
    if bits == 0 {
      return <Self as VariableScale>::from_le_words(&[], false, scale);
    }
    // 10^1000 < 2^3322, so every D-digit magnitude has at most ceil(3322 * D / 1000) bits.
    let max_bits = (u64::from(<Self as VariableScale>::DIGITS) * 3322).div_ceil(1000);
    if bits > max_bits {
      return Err(DynamicDecimalError::OutOfRange);
    }
    let word_count =
      usize::try_from(bits.div_ceil(64)).map_err(|_| DynamicDecimalError::OutOfRange)?;
    // Only a growable row holds so many words, and it keeps the block.
    #[cfg(any(feature = "std", feature = "alloc"))]
    if word_count > STACK_WORDS {
      let digits = <Self as VariableScale>::DIGITS;
      // `max_bits` is a little more than the length of `10^digits`.
      if bits > pow10_bits(digits) {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let mut words = WorkBuf::new(std::vec![0_u64; word_count]);
      copy_words(magnitude, &mut words)?;
      if !fits_decimal(&words, digits)? {
        return Err(DynamicDecimalError::OutOfRange);
      }
      let coefficient = Growable::from_parts_raw(negative, word_count, words);
      return <Self as Sealed>::from_growable(coefficient, scale, Token::new());
    }
    with_words(word_count, |words| {
      copy_words(magnitude, words)?;
      <Self as VariableScale>::from_le_words(words, negative, scale)
    })
  }
}

/// Exports a borrowed [`VariableScale`] [`DynamicDecimal`] into `bigdecimal::BigDecimal`,
/// preserving every coefficient digit and the signed `i32` scale without padding or normalizing.
///
/// To request a different scale on export, call [`rescale_exact`](VariableScale::rescale_exact)
/// or [`rescale`](VariableScale::rescale) before converting.
///
/// # Errors
///
/// - [`DynamicDecimalError::OutOfRange`] if a representation exceeds the scratch buffer limits
///   available in the active build configuration.
#[cfg_attr(docsrs, doc(cfg(feature = "bigdecimal")))]
impl<D, R> TryFrom<&DynamicDecimal<D, R>> for ::bigdecimal::BigDecimal
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Error = DynamicDecimalError;

  fn try_from(value: &DynamicDecimal<D, R>) -> Result<Self, Self::Error> {
    let scale = <DynamicDecimal<D, R> as VariableScale>::scale(value);
    let word_count = <DynamicDecimal<D, R> as VariableScale>::magnitude_len(value);
    if word_count == 0 {
      let bigint = BigInt::from_biguint(Sign::NoSign, BigUint::from_slice(&[]));
      return Ok(::bigdecimal::BigDecimal::new(bigint, i64::from(scale)));
    }
    let sign = if <DynamicDecimal<D, R> as VariableScale>::is_negative(value) {
      Sign::Minus
    } else {
      Sign::Plus
    };
    with_words(word_count, |words| {
      let copied = <DynamicDecimal<D, R> as VariableScale>::copy_magnitude_to(value, words)
        .map_err(|_| DynamicDecimalError::OutOfRange)?;
      with_digits(&words[..copied], |digits| {
        let mag = BigUint::from_slice(digits);
        let bigint = BigInt::from_biguint(sign, mag);
        ::bigdecimal::BigDecimal::new(bigint, i64::from(scale))
      })
    })
  }
}
