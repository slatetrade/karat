//! Bounded exact parsing for [`DynamicDecimal`].
//!
//! Input syntax matches [`Decimal::parse`](crate::Decimal::parse) verbatim through
//! `crate::decimal::parse::scan`, while scale calculation and digit counting preserve trailing
//! zeros and keep `scan_pair` independent of coefficient storage for reuse across fixed and
//! growing representations.

use core::str::FromStr;
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  rows::dynamic_rows,
  storage::{
    finish_b32, finish_b64, finish_u128, pack_b32, pack_b64, pack_u32_small, pack_u64_small,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::FromLimbs;
use crate::{
  Int, Uint,
  decimal::{ParseErrorKind, parse as fixed_parse},
  int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Explicit caller limits enforced by [`VariableScale::parse_with_limits`](crate::traits::VariableScale::parse_with_limits).
///
/// The effective byte limit is `min(max_bytes, max(4096, DIGITS + 32))`: callers may tighten the
/// input ceiling below the type's default, but never raise it above that ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimalLimits {
  /// Maximum total input length in bytes, including sign, decimal point, underscores, and
  /// exponent.
  pub max_bytes: u32,
  /// Maximum number of coefficient digits after leading zeros, counting zero as one digit.
  pub max_digits: u32,
  /// Maximum inclusive absolute scale `|scale|`, enforced even when the value is zero.
  pub max_abs_scale: u32,
}

/// Internal unrestricted limits used by `parse`, keeping type capacity errors as `OutOfRange`.
pub(crate) const UNRESTRICTED: DecimalLimits = DecimalLimits {
  max_bytes: u32::MAX,
  max_digits: u32::MAX,
  max_abs_scale: u32::MAX,
};

/// Validated byte span and scale produced by [`scan_pair`].
#[derive(Clone, Copy)]
pub(crate) struct ScannedPair {
  /// Sign of a nonzero coefficient (`false` whenever `is_zero` is `true`).
  pub(crate) negative: bool,
  /// `true` when every mantissa digit is `'0'`.
  pub(crate) is_zero: bool,
  /// Byte index of the first nonzero mantissa digit, or `end` when `is_zero` is `true`.
  pub(crate) start: usize,
  /// Byte index immediately after the mantissa (before `'e'`/`'E'` or at end of input).
  pub(crate) end: usize,
  /// Exact number of coefficient digits after leading zeros (`1` when `is_zero` is `true`).
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub(crate) digits: u32,
  /// Exact signed scale `fraction_digits - exponent`.
  pub(crate) scale: i32,
}

/// Returns the type's default maximum input length in bytes: `max(4096, digits + 32)`.
#[inline]
pub(crate) const fn default_byte_limit(digits: u32) -> u32 {
  let padded = digits.saturating_add(32);
  if padded > 4096 { padded } else { 4096 }
}

/// Validates input bytes against `limits` and `max_type_digits`, returning the exact mantissa
/// byte range and signed `i32` scale without touching any coefficient storage.
///
/// Checks run in priority order: byte limit, empty, syntax, non-finite, leading `-` on unsigned,
/// `i32` scale bounds, caller absolute scale limit, caller coefficient digit limit, and type
/// digit capacity.
pub(crate) const fn scan_pair(
  bytes: &[u8],
  max_type_digits: u32,
  signed: bool,
  limits: DecimalLimits,
) -> Result<ScannedPair, DynamicDecimalError> {
  let type_ceiling = default_byte_limit(max_type_digits);
  let byte_limit = if limits.max_bytes < type_ceiling {
    limits.max_bytes
  } else {
    type_ceiling
  };
  if bytes.len() as u64 > byte_limit as u64 {
    return Err(DynamicDecimalError::LimitExceeded);
  }

  // Whole-input syntax check via the fixed decimal scanner. `Ok`, `OutOfRange`, and `Inexact` all
  // certify valid finite syntax; its scale and digit bounds are discarded.
  if let Err(err) = fixed_parse::scan(bytes, 1, 0, true) {
    match err.kind() {
      ParseErrorKind::Empty => return Err(DynamicDecimalError::Empty),
      ParseErrorKind::InvalidSyntax => return Err(DynamicDecimalError::InvalidSyntax),
      ParseErrorKind::NotFinite => return Err(DynamicDecimalError::NotFinite),
      ParseErrorKind::OutOfRange | ParseErrorKind::Inexact => {}
      _ => return Err(DynamicDecimalError::InvalidSyntax),
    }
  }

  let len = bytes.len();
  let negative = bytes[0] == b'-';
  if negative && !signed {
    return Err(DynamicDecimalError::Negative);
  }

  let mut pos = if negative || bytes[0] == b'+' { 1 } else { 0 };
  let mut seen_point = false;
  let mut has_nonzero = false;
  let mut first_nonzero = 0_usize;
  let mut coeff_digits = 0_u64;
  let mut frac_digits = 0_u64;

  while pos < len {
    let byte = bytes[pos];
    if byte == b'e' || byte == b'E' {
      break;
    }
    if byte == b'.' {
      seen_point = true;
    } else if byte.is_ascii_digit() {
      if seen_point {
        frac_digits += 1;
      }
      if has_nonzero {
        coeff_digits += 1;
      } else if byte != b'0' {
        has_nonzero = true;
        first_nonzero = pos;
        coeff_digits = 1;
      }
    }
    pos += 1;
  }

  let mantissa_end = pos;
  if !has_nonzero {
    coeff_digits = 1;
    first_nonzero = mantissa_end;
  }

  let mut exp_neg = false;
  let mut exp_mag = 0_u64;
  if pos < len {
    // `bytes[pos]` is `b'e'` or `b'E'`.
    pos += 1;
    if pos < len && (bytes[pos] == b'+' || bytes[pos] == b'-') {
      exp_neg = bytes[pos] == b'-';
      pos += 1;
    }
    while pos < len {
      let byte = bytes[pos];
      if byte.is_ascii_digit() {
        exp_mag = exp_mag
          .saturating_mul(10)
          .saturating_add((byte - b'0') as u64);
      }
      pos += 1;
    }
  }

  let exponent = if exp_neg {
    -(exp_mag as i128)
  } else {
    exp_mag as i128
  };
  let scale_wide = frac_digits as i128 - exponent;
  if scale_wide < i32::MIN as i128 || scale_wide > i32::MAX as i128 {
    return Err(DynamicDecimalError::ScaleOutOfRange);
  }
  let scale = scale_wide as i32;

  if scale.unsigned_abs() > limits.max_abs_scale {
    return Err(DynamicDecimalError::LimitExceeded);
  }
  if coeff_digits > limits.max_digits as u64 {
    return Err(DynamicDecimalError::LimitExceeded);
  }
  if coeff_digits > max_type_digits as u64 {
    return Err(DynamicDecimalError::OutOfRange);
  }

  Ok(ScannedPair {
    negative: if has_nonzero { negative } else { false },
    is_zero: !has_nonzero,
    start: first_nonzero,
    end: mantissa_end,
    #[cfg(any(feature = "std", feature = "alloc"))]
    digits: coeff_digits as u32,
    scale,
  })
}

/// Scans and parses a `u128`-backed dynamic decimal pair (`DIGITS <= 38`).
#[inline]
const fn read_pair_u128(
  bytes: &[u8],
  max_digits: u32,
  signed: bool,
  limits: DecimalLimits,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let scanned = match scan_pair(bytes, max_digits, signed, limits) {
    Ok(scanned) => scanned,
    Err(err) => return Err(err),
  };
  if scanned.is_zero {
    return Ok((false, 0, scanned.scale));
  }
  let magnitude = int::u128::push_digits(0, bytes, scanned.start, scanned.end);
  finish_u128(
    scanned.negative,
    magnitude,
    scanned.scale as i64,
    signed,
    max_mag,
  )
}

/// Scans and parses a wide `u32` limb-array dynamic decimal pair.
#[inline]
const fn read_pair_b32<const N: usize>(
  bytes: &[u8],
  max_digits: u32,
  signed: bool,
  limits: DecimalLimits,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let scanned = match scan_pair(bytes, max_digits, signed, limits) {
    Ok(scanned) => scanned,
    Err(err) => return Err(err),
  };
  if scanned.is_zero {
    return Ok(([0; N], scanned.scale));
  }
  let magnitude = int::unsigned::b32::push_digits(&[0; N], bytes, scanned.start, scanned.end);
  match finish_b32(
    scanned.negative,
    &magnitude,
    scanned.scale as i64,
    signed,
    max_mag,
  ) {
    Ok((neg, scale)) => Ok((pack_b32(neg, &magnitude), scale)),
    Err(err) => Err(err),
  }
}

/// Scans and parses a wide `u64` limb-array dynamic decimal pair.
#[inline]
const fn read_pair_b64<const N: usize>(
  bytes: &[u8],
  max_digits: u32,
  signed: bool,
  limits: DecimalLimits,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let scanned = match scan_pair(bytes, max_digits, signed, limits) {
    Ok(scanned) => scanned,
    Err(err) => return Err(err),
  };
  if scanned.is_zero {
    return Ok(([0; N], scanned.scale));
  }
  let magnitude = int::unsigned::b64::push_digits(&[0; N], bytes, scanned.start, scanned.end);
  match finish_b64(
    scanned.negative,
    &magnitude,
    scanned.scale as i64,
    signed,
    max_mag,
  ) {
    Ok((neg, scale)) => Ok((pack_b64(neg, &magnitude), scale)),
    Err(err) => Err(err),
  }
}

macro_rules! impl_native_parse {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Parses a finite decimal string under the type's default byte ceiling, preserving the
      /// exact coefficient and scale without normalizing or rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError`] if the input exceeds the byte ceiling, is empty, has
      /// invalid syntax, is non-finite, has a leading `-` for an unsigned type, has a scale
      /// outside `i32`, or has more than `DIGITS` coefficient digits.
      #[inline]
      pub const fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
        Self::parse_with_limits(text, UNRESTRICTED)
      }

      /// Parses a finite decimal string with explicit [`DecimalLimits`], preserving the exact
      /// coefficient and scale without normalizing or rounding.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError`] on byte-limit, syntax, sign, scale, custom-limit, or
      /// type-capacity failure.
      #[inline]
      pub const fn parse_with_limits(
        text: &str,
        limits: DecimalLimits,
      ) -> Result<Self, DynamicDecimalError> {
        match read_pair_u128(text.as_bytes(), Self::DIGITS, Self::SIGNED, limits, Self::MAX_MAG) {
          Ok((negative, magnitude, scale)) => Ok(Self::from_valid_parts(
            impl_native_parse!(@pack $sign $repr, negative, magnitude),
            scale,
          )),
          Err(err) => Err(err),
        }
      }
    }

    impl<D> FromStr for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      type Err = DynamicDecimalError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
      }
    }
  )+};
  (@pack signed $repr:ident, $neg:expr, $mag:expr) => {
    if $neg {
      (0 as $repr).wrapping_sub($mag as $repr)
    } else {
      $mag as $repr
    }
  };
  (@pack unsigned $repr:ident, $neg:expr, $mag:expr) => {{
    let _ = $neg;
    $mag as $repr
  }};
}

macro_rules! impl_array_parse {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_parse!(@row $bound, $int, $limb, $tier, $n, $cap);
  )+};
  (@row layout, $int:ident, $limb:ident, $tier:ident, $n:literal, $cap:ident) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      impl_array_parse!(@body $int, $limb, $tier, $n);
    }

    impl<D, B> FromStr for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      type Err = DynamicDecimalError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
      }
    }
  };
  (@row cap, $int:ident, $limb:ident, $tier:ident, $n:literal, $cap:ident) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_array_parse!(@body $int, $limb, $tier, $n);
    }

    impl<D, B> FromStr for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      type Err = DynamicDecimalError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
      }
    }
  };
  (@body $int:ident, $limb:ident, $tier:ident, $n:literal) => {
    /// Parses a finite decimal string under the type's default byte ceiling, preserving the
    /// exact coefficient and scale without normalizing or rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError`] if the input exceeds the byte ceiling, is empty, has
    /// invalid syntax, is non-finite, has a leading `-` for an unsigned type, has a scale
    /// outside `i32`, or has more than `DIGITS` coefficient digits.
    #[inline]
    pub const fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
      Self::parse_with_limits(text, UNRESTRICTED)
    }

    /// Parses a finite decimal string with explicit [`DecimalLimits`], preserving the exact
    /// coefficient and scale without normalizing or rounding.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError`] on byte-limit, syntax, sign, scale, custom-limit, or
    /// type-capacity failure.
    #[inline]
    pub const fn parse_with_limits(
      text: &str,
      limits: DecimalLimits,
    ) -> Result<Self, DynamicDecimalError> {
      impl_array_parse!(@parse $tier, $int, $limb, $n, text, limits)
    }
  };
  (@parse small, $int:ident, u32, $n:literal, $text:ident, $limits:ident) => {
    match read_pair_u128(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      Self::MAX_MAG,
    ) {
      Ok((negative, magnitude, scale)) => Ok(Self::from_valid_parts(
        $int::<B, [u32; $n]>::from_limbs(pack_u32_small::<$n>(negative, magnitude)),
        scale,
      )),
      Err(err) => Err(err),
    }
  };
  (@parse small, $int:ident, u64, $n:literal, $text:ident, $limits:ident) => {
    match read_pair_u128(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      Self::MAX_MAG,
    ) {
      Ok((negative, magnitude, scale)) => Ok(Self::from_valid_parts(
        $int::<B, [u64; $n]>::from_limbs(pack_u64_small::<$n>(negative, magnitude)),
        scale,
      )),
      Err(err) => Err(err),
    }
  };
  (@parse wide, $int:ident, u32, $n:literal, $text:ident, $limits:ident) => {
    match read_pair_b32::<$n>(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      &Self::MAX_MAG,
    ) {
      Ok((limbs, scale)) => Ok(Self::from_valid_parts(
        $int::<B, [u32; $n]>::from_limbs(limbs),
        scale,
      )),
      Err(err) => Err(err),
    }
  };
  (@parse wide, $int:ident, u64, $n:literal, $text:ident, $limits:ident) => {
    match read_pair_b64::<$n>(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      &Self::MAX_MAG,
    ) {
      Ok((limbs, scale)) => Ok(Self::from_valid_parts(
        $int::<B, [u64; $n]>::from_limbs(limbs),
        scale,
      )),
      Err(err) => Err(err),
    }
  };
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_parse {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_parse!(@row $pointer, [$cfg], $bound, $int, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $int:ident, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_parse!(@body $pointer, $int, $limb, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> FromStr for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      type Err = DynamicDecimalError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
      }
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $int:ident, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_parse!(@body $pointer, $int, $limb, $tier, $n);
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> FromStr for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      type Err = DynamicDecimalError;

      #[inline]
      fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
      }
    }
  };
  (@body $pointer:ident, $int:ident, $limb:ident, $tier:ident, $n:literal) => {
    /// Parses a finite decimal string under the type's default byte ceiling, allocating the heap
    /// coefficient only after every validation check succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError`] without allocating if parsing or validation fails.
    #[inline]
    pub fn parse(text: &str) -> Result<Self, DynamicDecimalError> {
      Self::parse_with_limits(text, UNRESTRICTED)
    }

    /// Parses a finite decimal string with explicit [`DecimalLimits`], allocating the heap
    /// coefficient only after every validation check succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError`] without allocating if parsing or validation fails.
    #[inline]
    pub fn parse_with_limits(
      text: &str,
      limits: DecimalLimits,
    ) -> Result<Self, DynamicDecimalError> {
      let (limbs, scale) = impl_heap_parse!(@read $tier, $limb, $n, text, limits)?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(limbs),
        scale,
      ))
    }
  };
  (@read small, u32, $n:literal, $text:ident, $limits:ident) => {
    read_pair_u128(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      Self::MAX_MAG,
    )
    .map(|(negative, magnitude, scale)| (pack_u32_small::<$n>(negative, magnitude), scale))
  };
  (@read small, u64, $n:literal, $text:ident, $limits:ident) => {
    read_pair_u128(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      Self::MAX_MAG,
    )
    .map(|(negative, magnitude, scale)| (pack_u64_small::<$n>(negative, magnitude), scale))
  };
  (@read wide, u32, $n:literal, $text:ident, $limits:ident) => {
    read_pair_b32::<$n>(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      &Self::MAX_MAG,
    )
  };
  (@read wide, u64, $n:literal, $text:ident, $limits:ident) => {
    read_pair_b64::<$n>(
      $text.as_bytes(),
      Self::DIGITS,
      Self::SIGNED,
      $limits,
      &Self::MAX_MAG,
    )
  };
}

dynamic_rows!(@natives impl_native_parse);
dynamic_rows!(@arrays impl_array_parse);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_parse, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_parse, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_parse,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_parse,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
