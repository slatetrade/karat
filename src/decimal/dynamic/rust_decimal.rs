//! Exact coefficient-and-scale interchange with `rust_decimal::Decimal`.
//!
//! Both conversions borrow their input and preserve the signed unscaled coefficient and decimal
//! scale without rounding, normalizing, or allocating temporary storage. Convert values through
//! `TryFrom`, never raw bytes: the 16 bytes of a `rust_decimal::Decimal` read as a 16-byte
//! [`DynamicDecimal`] are another number, without an error.
//!
//! `rust_decimal::Decimal` represents signed 96-bit magnitudes up to `2^96 - 1`
//! (`79_228_162_514_264_337_593_543_950_335`, 29 decimal digits) at scales `0..=28`. Because its
//! maximum has 29 digits, [`D28`](crate::aliases::D28) cannot import every `rust_decimal::Decimal`
//! value; use [`D38`](crate::aliases::D38) for full input coverage and
//! [`D76`](crate::aliases::D76) when multiplying two arbitrary imported values without rounding.

use super::{DynamicDecimal, DynamicDecimalError, VariableScale};

/// Extracts `(mantissa, scale)` for `rust_decimal::Decimal`, rejecting out-of-range scales before
/// checking that the magnitude fits in 96 bits.
fn rd_parts<D, R>(x: &DynamicDecimal<D, R>) -> Result<(i128, u32), DynamicDecimalError>
where
  DynamicDecimal<D, R>: VariableScale,
{
  let scale = <DynamicDecimal<D, R> as VariableScale>::scale(x);
  let max_scale = ::rust_decimal::Decimal::MAX_SCALE as i32;
  if !(0..=max_scale).contains(&scale) {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let len = <DynamicDecimal<D, R> as VariableScale>::magnitude_len(x);
  if len > 2 {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mut words = [0_u64; 2];
  let _ = <DynamicDecimal<D, R> as VariableScale>::copy_magnitude_to(x, &mut words)
    .map_err(|_| DynamicDecimalError::OutOfRange)?;
  if words[1] > u64::from(u32::MAX) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let mag = u128::from(words[0]) | (u128::from(words[1]) << 64);
  let mantissa = if mag == 0 {
    0_i128
  } else if <DynamicDecimal<D, R> as VariableScale>::is_negative(x) {
    -(mag as i128)
  } else {
    mag as i128
  };
  Ok((mantissa, scale as u32))
}

/// Imports a borrowed `rust_decimal::Decimal` into any [`VariableScale`] [`DynamicDecimal`],
/// preserving its exact unscaled coefficient and scale.
///
/// Trailing zeros are kept even when stripping them would fit within `DIGITS`. Negative zero
/// becomes positive zero at the same scale. Because `rust_decimal::Decimal` reaches `2^96 - 1`
/// (29 digits), use [`D38`](crate::aliases::D38) to accept every value and
/// [`D76`](crate::aliases::D76) to multiply any two imported values without rounding.
///
/// Call [`rescale_exact`](VariableScale::rescale_exact) or [`rescale`](VariableScale::rescale)
/// before exporting if the caller wants a different coefficient-and-scale pair than the exact
/// result stored in the `DynamicDecimal`.
///
/// ```
/// # #[cfg(feature = "rust-decimal")]
/// # {
/// use karat::{DynamicDecimalError, RoundingMode, aliases::D38};
/// use rust_decimal::Decimal as Old;
///
/// fn invoice(
///   net: Old,
///   tax_percent: Old,
///   installments: u32,
/// ) -> Result<(Old, Old), DynamicDecimalError> {
///   let net = D38::try_from(&net)?;
///   let percent = D38::try_from(&tax_percent)?;
///   let count = D38::from_integer(&installments)?;
///   let hundred = D38::from_parts(100, 0)?;
///   let rule = RoundingMode::HalfEven;
///
///   let tax = net.try_mul(&percent)?.div_round(&hundred, 2, rule)?;
///   let due = net.try_add(&tax)?.rescale(2, rule)?;
///   let part = due.div_round(&count, 2, RoundingMode::Down)?;
///   let paid = part.try_mul(&count)?;
///   let last = part.try_add(&due.try_sub(&paid)?)?;
///
///   Ok((Old::try_from(&part)?, Old::try_from(&last)?))
/// }
///
/// let (part, last) = invoice(Old::new(1000, 2), Old::new(5, 0), 4)?;
/// assert_eq!(part.scale(), 2);
/// assert_eq!(last.scale(), 2);
/// assert_eq!(part.mantissa(), 262);
/// assert_eq!(last.mantissa(), 264);
/// assert_eq!(part, Old::new(262, 2));
/// assert_eq!(last, Old::new(264, 2));
///
/// // Export keeps the stored scale; rescale explicitly first to change it.
/// let raw = D38::from_parts(2620, 3)?;
/// assert_eq!(Old::try_from(&raw)?.scale(), 3);
/// let trimmed = raw.rescale_exact(2)?;
/// assert_eq!(Old::try_from(&trimmed)?.scale(), 2);
/// # }
/// # Ok::<(), karat::DynamicDecimalError>(())
/// ```
///
/// # Errors
///
/// - [`DynamicDecimalError::ScaleOutOfRange`] if the scale cannot fit in `i32`.
/// - [`DynamicDecimalError::Negative`] if `value` is strictly negative and `Self` is unsigned.
/// - [`DynamicDecimalError::OutOfRange`] if `|mantissa|` exceeds `10^DIGITS - 1`.
#[cfg_attr(docsrs, doc(cfg(feature = "rust-decimal")))]
impl<D, R> TryFrom<&::rust_decimal::Decimal> for DynamicDecimal<D, R>
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Error = DynamicDecimalError;

  #[inline]
  fn try_from(value: &::rust_decimal::Decimal) -> Result<Self, Self::Error> {
    let scale = i32::try_from(value.scale()).map_err(|_| DynamicDecimalError::ScaleOutOfRange)?;
    let mantissa = value.mantissa();
    let mag = mantissa.unsigned_abs();
    let words = [mag as u64, (mag >> 64) as u64];
    <Self as VariableScale>::from_le_words(&words, mantissa < 0, scale)
  }
}

/// Exports a borrowed [`VariableScale`] [`DynamicDecimal`] into `rust_decimal::Decimal`,
/// preserving its exact unscaled coefficient and scale without rounding or allocating.
///
/// To request a different scale on export (for example, to drop trailing zeros or round a
/// finer-scale value into `0..=28`), call [`rescale_exact`](VariableScale::rescale_exact) or
/// [`rescale`](VariableScale::rescale) before converting.
///
/// # Errors
///
/// - [`DynamicDecimalError::ScaleOutOfRange`] if `value.scale()` is outside `0..=28`, including
///   for zero.
/// - [`DynamicDecimalError::OutOfRange`] if `|coefficient|` exceeds `2^96 - 1`.
#[cfg_attr(docsrs, doc(cfg(feature = "rust-decimal")))]
impl<D, R> TryFrom<&DynamicDecimal<D, R>> for ::rust_decimal::Decimal
where
  DynamicDecimal<D, R>: VariableScale,
{
  type Error = DynamicDecimalError;

  #[inline]
  fn try_from(value: &DynamicDecimal<D, R>) -> Result<Self, Self::Error> {
    let (mantissa, scale) = rd_parts(value)?;
    ::rust_decimal::Decimal::try_from_i128_with_scale(mantissa, scale)
      .map_err(|_| DynamicDecimalError::OutOfRange)
  }
}
