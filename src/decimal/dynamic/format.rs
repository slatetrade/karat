//! Exact decimal, scientific, engineering, and debug formatting for [`DynamicDecimal`].
//!
//! Default [`Display`](fmt::Display) output preserves both coefficient and scale so that parsing
//! the formatted string recovers identical parts. Explicit precision acts as a minimum fraction
//! digit count and never rounds or truncates.

use core::fmt::{self, Formatter};
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::U0;

use super::{
  DynamicDecimal,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{load_small_u32, load_small_u64},
  traits::sealed,
};
use crate::{
  Int, Uint,
  decimal::format::write as write_fixed_decimal,
  format::{Parts, ascii, signed_exponent_text, write_parts},
  int,
  layout::Layout,
  width::FillsRepr,
};

/// Formats `marker` (`b'e'` or `b'E'`), optional `'-'`, and the unsigned decimal digits of a
/// widened `i64` exponent into a 12-byte buffer.
///
/// Uses [`signed_exponent_text`] whenever `exponent` fits in `i32`, and `int::i64::write_digits`
/// when subtracting `i32::MIN` or engineering adjustment pushes the exponent just outside `i32`.
pub(crate) fn exponent_text(
  buf: &mut [u8; 12],
  marker: u8,
  exponent: i64,
) -> Result<&str, fmt::Error> {
  if let Ok(exp32) = i32::try_from(exponent) {
    return signed_exponent_text(buf, marker, exp32);
  }
  let mut start = int::i64::write_digits(exponent, buf);
  if exponent < 0 {
    start -= 1;
    buf[start] = b'-';
  }
  start -= 1;
  buf[start] = marker;
  ascii(&buf[start..])
}

/// The length of the longest `Display` text of a coefficient of up to `digits` digits, with its sign.
#[cfg(any(
  feature = "pyo3",
  all(feature = "schemars", target_has_atomic = "ptr"),
  all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")
))]
pub(crate) const fn longest_text(digits: u32) -> u32 {
  // `-<digits>e-2147483647`, or `-0.` and 38 digits.
  if digits > 28 { digits + 13 } else { 41 }
}

/// Returns the room that the `Display` text of `value` needs at most. It counts no digits, which
/// can take a power of ten as long as a growable coefficient.
#[cfg(any(
  feature = "pyo3",
  all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")
))]
pub(crate) fn text_room<T: super::VariableScale>(value: &T) -> usize {
  // A word has at most 20 digits.
  let digits = (20 * value.magnitude_len() as u32).min(T::DIGITS);
  longest_text(digits) as usize
}

/// Formats a decimal pair `(negative, digits, scale)` for [`Display`](fmt::Display).
///
/// `digits` must be nonempty ASCII decimal digits without leading zeros (`b"0"` for zero, with
/// `negative == false`). For `0 <= scale <= max(38, digits.len() + 6)`, emits plain decimal
/// notation with at least `max(scale, precision)` fraction digits. Otherwise emits the whole
/// coefficient followed by `'e'` and `-scale`, avoiding unbounded zero expansion while preserving
/// exact parts in default formatting.
pub(crate) fn format_pair(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &[u8],
  scale: i32,
) -> fmt::Result {
  if digits.is_empty() {
    return Err(fmt::Error);
  }
  let shifted = (digits.len() as i64).saturating_add(6);
  let max_plain = if shifted > 38 { shifted } else { 38 };
  if scale >= 0
    && (scale as i64) <= max_plain
    && let Ok(frac) = usize::try_from(scale)
  {
    let min_fraction = frac.max(f.precision().unwrap_or(0));
    return write_fixed_decimal(f, negative, digits, frac, min_fraction);
  }

  let sign = if negative {
    Some('-')
  } else if f.sign_plus() {
    Some('+')
  } else {
    None
  };
  let mut exp_buf = [0u8; 12];
  let exponent = exponent_text(&mut exp_buf, b'e', -(scale as i64))?;
  let parts = Parts {
    sign,
    integral: ascii(digits)?,
    integral_zeros: 0,
    leading_zeros: 0,
    fraction: "",
    trailing_zeros: f.precision().unwrap_or(0),
    exponent: Some(exponent),
  };
  write_parts(f, &parts)
}

/// Formats a decimal pair `(negative, digits, scale)` in scientific (`{:e}`/`{:E}`) or
/// engineering (`{:#e}`/`{:#E}`) notation, retaining all trailing coefficient zeros.
pub(crate) fn format_exp(
  f: &mut Formatter<'_>,
  negative: bool,
  digits: &[u8],
  scale: i32,
  marker: u8,
) -> fmt::Result {
  if digits.is_empty() {
    return Err(fmt::Error);
  }
  let raw_exp = (digits.len() as i64) - 1 - (scale as i64);
  let shift = if f.alternate() {
    raw_exp.rem_euclid(3)
  } else {
    0
  };
  let exp = raw_exp - shift;
  let integral_len = 1 + shift as usize;
  let (integral, rest) = digits.split_at(integral_len.min(digits.len()));
  // Zero stays `"0"` rather than emitting leading zeros `"00"` or `"000"` in engineering mode.
  let integral_zeros = if digits == b"0" {
    0
  } else {
    integral_len - integral.len()
  };
  let trailing_zeros = f
    .precision()
    .map_or(0, |precision| precision.saturating_sub(rest.len()));

  let sign = if negative {
    Some('-')
  } else if f.sign_plus() {
    Some('+')
  } else {
    None
  };
  let mut exp_buf = [0u8; 12];
  let exponent = exponent_text(&mut exp_buf, marker, exp)?;
  let parts = Parts {
    sign,
    integral: ascii(integral)?,
    integral_zeros,
    leading_zeros: 0,
    fraction: ascii(rest)?,
    trailing_zeros,
    exponent: Some(exponent),
  };
  write_parts(f, &parts)
}

/// Formats a `u128`-backed magnitude with `Display` (`marker == None`) or exponent notation.
#[inline]
pub(super) fn write_u128(
  f: &mut Formatter<'_>,
  negative: bool,
  magnitude: u128,
  scale: i32,
  marker: Option<u8>,
) -> fmt::Result {
  let mut buf = [0u8; 39];
  let start = int::u128::write_digits(magnitude, &mut buf);
  let digits = &buf[start..];
  match marker {
    Some(m) => format_exp(f, negative, digits, scale, m),
    None => format_pair(f, negative, digits, scale),
  }
}

/// Wide decimal digit buffer size covering up to 308 digits plus margin.
const MAX_TEXT: usize = 310;

macro_rules! impl_wide_format_kernels {
  ($limb:ident, $mod:ident, $write:ident) => {
    /// Formats a wide limb array with `Display` (`marker == None`) or exponent notation.
    #[inline]
    pub(super) fn $write<const N: usize>(
      f: &mut Formatter<'_>,
      signed: bool,
      limbs: &[$limb; N],
      scale: i32,
      marker: Option<u8>,
    ) -> fmt::Result {
      let mut buf = [0u8; MAX_TEXT];
      let (negative, start) = if signed && int::signed::$mod::is_negative(limbs) {
        let mag = int::signed::$mod::unsigned_abs(limbs);
        (true, int::unsigned::$mod::write_digits_into(&mag, &mut buf))
      } else {
        (
          false,
          int::unsigned::$mod::write_digits_into(limbs, &mut buf),
        )
      };
      let digits = &buf[start..];
      match marker {
        Some(m) => format_exp(f, negative, digits, scale, m),
        None => format_pair(f, negative, digits, scale),
      }
    }
  };
}

impl_wide_format_kernels!(u32, b32, write_b32);
impl_wide_format_kernels!(u64, b64, write_b64);

impl<D, R> fmt::Debug for DynamicDecimal<D, R>
where
  R: fmt::Debug,
{
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    f.debug_struct("DynamicDecimal")
      .field("coefficient", &self.coefficient)
      .field("scale", &self.scale)
      .finish()
  }
}

impl<D, R> fmt::LowerExp for DynamicDecimal<D, R>
where
  Self: sealed::DynamicExp,
{
  /// Writes scientific notation with `e`, or engineering notation with `{:#e}`, keeping all
  /// coefficient digits including trailing zeros.
  #[inline]
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    sealed::DynamicExp::fmt_exp(self, f, b'e')
  }
}

impl<D, R> fmt::UpperExp for DynamicDecimal<D, R>
where
  Self: sealed::DynamicExp,
{
  /// Writes scientific notation with `E`, or engineering notation with `{:#E}`, keeping all
  /// coefficient digits including trailing zeros.
  #[inline]
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    sealed::DynamicExp::fmt_exp(self, f, b'E')
  }
}

macro_rules! impl_native_format {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> fmt::Display for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (negative, magnitude) = impl_native_format!(@load $sign self.coefficient);
        write_u128(f, negative, magnitude, self.scale, None)
      }
    }

    impl<D> sealed::DynamicExp for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      fn fmt_exp(&self, f: &mut Formatter<'_>, marker: u8) -> fmt::Result {
        let (negative, magnitude) = impl_native_format!(@load $sign self.coefficient);
        write_u128(f, negative, magnitude, self.scale, Some(marker))
      }
    }
  )+};
  (@load signed $raw:expr) => {
    ($raw < 0, $raw.unsigned_abs() as u128)
  };
  (@load unsigned $raw:expr) => {
    (false, $raw as u128)
  };
}

macro_rules! impl_fixed_format {
  (
    $(#[$doc_cfg:meta])* $kind:ident, $repr:ty, $inline:ty, $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> fmt::Display for DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_fixed_format!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          write_u128(f, negative, magnitude, self.scale, None)
        } else {
          impl_fixed_format!(@write_wide $mod, f, Self::SIGNED, limbs, self.scale, None)
        }
      }
    }

    impl<D, B, const N: usize> sealed::DynamicExp for DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      fn fmt_exp(&self, f: &mut Formatter<'_>, marker: u8) -> fmt::Result {
        let limbs = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (negative, magnitude) =
            impl_fixed_format!(@load_small $limb, Self::SIGNED, limbs, B::U32);
          write_u128(f, negative, magnitude, self.scale, Some(marker))
        } else {
          impl_fixed_format!(@write_wide $mod, f, Self::SIGNED, limbs, self.scale, Some(marker))
        }
      }
    }
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@write_wide b32, $f:expr, $signed:expr, $limbs:expr, $scale:expr, $marker:expr) => {
    write_b32::<N>($f, $signed, $limbs, $scale, $marker)
  };
  (@write_wide b64, $f:expr, $signed:expr, $limbs:expr, $scale:expr, $marker:expr) => {
    write_b64::<N>($f, $signed, $limbs, $scale, $marker)
  };
}

macro_rules! impl_array_format {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_format!(inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod);
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_format {
  (
    $pointer:ident, [$cfg:meta];
    $($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+
  ) => {$(
    impl_fixed_format!(
      #[cfg_attr(docsrs, doc(cfg($cfg)))]
      heap, $int<B, $pointer<[$limb; N]>>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

dynamic_rows!(@natives impl_native_format);
dynamic_array_shapes!(impl_array_format);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_format, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_array_shapes!(impl_heap_format, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_format,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_array_shapes!(
  impl_heap_format,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
