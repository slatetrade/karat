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
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal,
  rows::dynamic_rows,
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_unsigned_u32_small, load_unsigned_u64_small,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::ArrayInteger;
use crate::{
  Int, Uint,
  decimal::format::write as write_fixed_decimal,
  format::{Parts, ascii, signed_exponent_text, write_parts},
  int,
  layout::Layout,
  width::{Canonical, FillsRepr},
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
fn write_u128(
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

/// Formats a wide `u32` limb array with `Display` (`marker == None`) or exponent notation.
#[inline]
fn write_b32<const N: usize, const BUF: usize>(
  f: &mut Formatter<'_>,
  signed: bool,
  limbs: &[u32; N],
  scale: i32,
  marker: Option<u8>,
) -> fmt::Result {
  let mut buf = [0u8; BUF];
  let (negative, start) = if signed && int::signed::b32::is_negative(limbs) {
    let mag = int::signed::b32::unsigned_abs(limbs);
    (true, int::unsigned::b32::write_digits_into(&mag, &mut buf))
  } else {
    (
      false,
      int::unsigned::b32::write_digits_into(limbs, &mut buf),
    )
  };
  let digits = &buf[start..];
  match marker {
    Some(m) => format_exp(f, negative, digits, scale, m),
    None => format_pair(f, negative, digits, scale),
  }
}

/// Formats a wide `u64` limb array with `Display` (`marker == None`) or exponent notation.
#[inline]
fn write_b64<const N: usize, const BUF: usize>(
  f: &mut Formatter<'_>,
  signed: bool,
  limbs: &[u64; N],
  scale: i32,
  marker: Option<u8>,
) -> fmt::Result {
  let mut buf = [0u8; BUF];
  let (negative, start) = if signed && int::signed::b64::is_negative(limbs) {
    let mag = int::signed::b64::unsigned_abs(limbs);
    (true, int::unsigned::b64::write_digits_into(&mag, &mut buf))
  } else {
    (
      false,
      int::unsigned::b64::write_digits_into(limbs, &mut buf),
    )
  };
  let digits = &buf[start..];
  match marker {
    Some(m) => format_exp(f, negative, digits, scale, m),
    None => format_pair(f, negative, digits, scale),
  }
}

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

    impl<D> fmt::LowerExp for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (negative, magnitude) = impl_native_format!(@load $sign self.coefficient);
        write_u128(f, negative, magnitude, self.scale, Some(b'e'))
      }
    }

    impl<D> fmt::UpperExp for DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (negative, magnitude) = impl_native_format!(@load $sign self.coefficient);
        write_u128(f, negative, magnitude, self.scale, Some(b'E'))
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

macro_rules! impl_array_format {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_format!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row layout, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    impl<D, B> fmt::Display for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, None
        )
      }
    }

    impl<D, B> fmt::LowerExp for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, Some(b'e')
        )
      }
    }

    impl<D, B> fmt::UpperExp for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, Some(b'E')
        )
      }
    }
  };
  (
    @row cap, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident, $n:literal,
    $cap:ident
  ) => {
    impl<D, B> fmt::Display for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, None
        )
      }
    }

    impl<D, B> fmt::LowerExp for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, Some(b'e')
        )
      }
    }

    impl<D, B> fmt::UpperExp for DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap,
          f, self.coefficient.as_limbs(), self.scale, Some(b'E')
        )
      }
    }
  };
  (
    @write small, signed, u32, $bits:literal, $_n:literal, $_cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {{
    let (negative, magnitude) = load_signed_u32_small($limbs, $bits);
    write_u128($f, negative, magnitude, $scale, $marker)
  }};
  (
    @write small, unsigned, u32, $_bits:literal, $_n:literal, $_cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {{
    let (negative, magnitude) = load_unsigned_u32_small($limbs);
    write_u128($f, negative, magnitude, $scale, $marker)
  }};
  (
    @write small, signed, u64, $bits:literal, $_n:literal, $_cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {{
    let (negative, magnitude) = load_signed_u64_small($limbs, $bits);
    write_u128($f, negative, magnitude, $scale, $marker)
  }};
  (
    @write small, unsigned, u64, $_bits:literal, $_n:literal, $_cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {{
    let (negative, magnitude) = load_unsigned_u64_small($limbs);
    write_u128($f, negative, magnitude, $scale, $marker)
  }};
  (
    @write wide, $sign:ident, u32, $_bits:literal, $n:literal, $cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {
    write_b32::<$n, { <typenum::consts::$cap as Unsigned>::USIZE + 2 }>(
      $f,
      impl_array_format!(@is_signed $sign),
      $limbs,
      $scale,
      $marker,
    )
  };
  (
    @write wide, $sign:ident, u64, $_bits:literal, $n:literal, $cap:ident,
    $f:expr, $limbs:expr, $scale:expr, $marker:expr
  ) => {
    write_b64::<$n, { <typenum::consts::$cap as Unsigned>::USIZE + 2 }>(
      $f,
      impl_array_format!(@is_signed $sign),
      $limbs,
      $scale,
      $marker,
    )
  };
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_format {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_format!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::Display for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(@write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, None)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::LowerExp for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, Some(b'e')
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::UpperExp for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, Some(b'E')
        )
      }
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::Display for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(@write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, None)
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::LowerExp for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, Some(b'e')
        )
      }
    }

    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> fmt::UpperExp for DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let limbs = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
        impl_array_format!(
          @write $tier, $sign, $limb, $bits, $n, $cap, f, limbs, self.scale, Some(b'E')
        )
      }
    }
  };
}

dynamic_rows!(@natives impl_native_format);
dynamic_rows!(@arrays impl_array_format);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_format, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_format, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_format,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_format,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
