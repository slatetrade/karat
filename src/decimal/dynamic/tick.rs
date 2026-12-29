//! Single-round tick quantization (`quantize`) and exact tick divisibility (`is_multiple_of`) for
//! [`DynamicDecimal`].

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  div::{quotient_raw_b32, quotient_raw_b64, quotient_raw_u128},
  rem::{rem_magnitude_b32, rem_magnitude_b64, rem_magnitude_u128},
  rows::dynamic_rows,
  storage::{
    finish_b32, finish_b64, finish_u128, load_signed_u32_small, load_signed_u64_small,
    load_unsigned_u32_small, load_unsigned_u64_small, pack_b32, pack_b64, pack_u32_small,
    pack_u64_small,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::{ArrayInteger, FromLimbs};
use crate::{
  Int, RoundingMode, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Single-round tick quantization for `u128`-backed storages.
#[inline]
const fn quantize_u128(
  value: (bool, u128, i32),
  step: (bool, u128, i32),
  mode: RoundingMode,
  signed: bool,
  max_digits: u32,
  max_mag: u128,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = value;
  let (s_neg, s_mag, s_scale) = step;
  if s_mag == 0 || s_neg {
    return Err(DynamicDecimalError::InvalidStep);
  }
  if a_mag == 0 {
    return Ok((false, 0, s_scale));
  }
  let shift = s_scale as i64 - a_scale as i64;
  let q_mag = match quotient_raw_u128(
    a_neg,
    (a_mag, s_mag),
    shift,
    Some(mode),
    max_digits,
    max_mag,
  ) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  if q_mag == 0 {
    return Ok((false, 0, s_scale));
  }
  if q_mag > max_mag {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match q_mag.checked_mul(s_mag) {
    Some(prod) => finish_u128(a_neg, prod, s_scale as i64, signed, max_mag),
    None => Err(DynamicDecimalError::OutOfRange),
  }
}

/// Exact positive-step divisibility test for `u128`-backed storages.
#[inline]
const fn is_multiple_u128(
  value: (bool, u128, i32),
  step: (bool, u128, i32),
  max_digits: u32,
) -> bool {
  let (_, a_mag, a_scale) = value;
  let (s_neg, s_mag, s_scale) = step;
  if s_mag == 0 || s_neg {
    return false;
  }
  if a_mag == 0 {
    return true;
  }
  rem_magnitude_u128(a_mag, a_scale, s_mag, s_scale, max_digits).0 == 0
}

/// Single-round tick quantization for wide `u32` limb storages.
#[inline]
const fn quantize_b32<const N: usize, const N2: usize, const BUF: usize>(
  signed: bool,
  value: (&[u32; N], i32),
  step: (&[u32; N], i32),
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u32; N],
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = value;
  let (s_limbs, s_scale) = step;
  if int::unsigned::b32::is_zero(s_limbs) || (signed && int::signed::b32::is_negative(s_limbs)) {
    return Err(DynamicDecimalError::InvalidStep);
  }
  if int::unsigned::b32::is_zero(a_limbs) {
    return Ok(([0; N], s_scale));
  }
  let a_neg = signed && int::signed::b32::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b32::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let shift = s_scale as i64 - a_scale as i64;
  let q_mag = match quotient_raw_b32::<N, N2, BUF>(
    a_neg,
    (&a_mag, s_limbs),
    shift,
    Some(mode),
    max_digits,
    max_mag,
  ) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  if int::unsigned::b32::is_zero(&q_mag) {
    return Ok(([0; N], s_scale));
  }
  if !int::unsigned::b32::le(&q_mag, max_mag) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let (low, high) = int::unsigned::b32::widening_mul(&q_mag, s_limbs);
  if !int::unsigned::b32::is_zero(&high) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match finish_b32(a_neg, &low, s_scale as i64, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b32(neg, &low), out_scale)),
    Err(err) => Err(err),
  }
}

/// Exact positive-step divisibility test for wide `u32` limb storages (no heap allocation).
#[inline]
const fn is_multiple_b32<const N: usize, const N2: usize>(
  signed: bool,
  value: (&[u32; N], i32),
  step: (&[u32; N], i32),
  max_digits: u32,
) -> bool {
  let (a_limbs, a_scale) = value;
  let (s_limbs, s_scale) = step;
  if int::unsigned::b32::is_zero(s_limbs) || (signed && int::signed::b32::is_negative(s_limbs)) {
    return false;
  }
  if int::unsigned::b32::is_zero(a_limbs) {
    return true;
  }
  let a_neg = signed && int::signed::b32::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b32::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let (rem, _) = rem_magnitude_b32::<N, N2>(&a_mag, a_scale, s_limbs, s_scale, max_digits);
  int::unsigned::b32::is_zero(&rem)
}

/// Single-round tick quantization for wide `u64` limb storages.
#[inline]
const fn quantize_b64<const N: usize, const N2: usize, const BUF: usize>(
  signed: bool,
  value: (&[u64; N], i32),
  step: (&[u64; N], i32),
  mode: RoundingMode,
  max_digits: u32,
  max_mag: &[u64; N],
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = value;
  let (s_limbs, s_scale) = step;
  if int::unsigned::b64::is_zero(s_limbs) || (signed && int::signed::b64::is_negative(s_limbs)) {
    return Err(DynamicDecimalError::InvalidStep);
  }
  if int::unsigned::b64::is_zero(a_limbs) {
    return Ok(([0; N], s_scale));
  }
  let a_neg = signed && int::signed::b64::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b64::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let shift = s_scale as i64 - a_scale as i64;
  let q_mag = match quotient_raw_b64::<N, N2, BUF>(
    a_neg,
    (&a_mag, s_limbs),
    shift,
    Some(mode),
    max_digits,
    max_mag,
  ) {
    Ok(v) => v,
    Err(err) => return Err(err),
  };
  if int::unsigned::b64::is_zero(&q_mag) {
    return Ok(([0; N], s_scale));
  }
  if !int::unsigned::b64::le(&q_mag, max_mag) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  let (low, high) = int::unsigned::b64::widening_mul(&q_mag, s_limbs);
  if !int::unsigned::b64::is_zero(&high) {
    return Err(DynamicDecimalError::OutOfRange);
  }
  match finish_b64(a_neg, &low, s_scale as i64, signed, max_mag) {
    Ok((neg, out_scale)) => Ok((pack_b64(neg, &low), out_scale)),
    Err(err) => Err(err),
  }
}

/// Exact positive-step divisibility test for wide `u64` limb storages (no heap allocation).
#[inline]
const fn is_multiple_b64<const N: usize, const N2: usize>(
  signed: bool,
  value: (&[u64; N], i32),
  step: (&[u64; N], i32),
  max_digits: u32,
) -> bool {
  let (a_limbs, a_scale) = value;
  let (s_limbs, s_scale) = step;
  if int::unsigned::b64::is_zero(s_limbs) || (signed && int::signed::b64::is_negative(s_limbs)) {
    return false;
  }
  if int::unsigned::b64::is_zero(a_limbs) {
    return true;
  }
  let a_neg = signed && int::signed::b64::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b64::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let (rem, _) = rem_magnitude_b64::<N, N2>(&a_mag, a_scale, s_limbs, s_scale, max_digits);
  int::unsigned::b64::is_zero(&rem)
}

macro_rules! impl_native_tick {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, returning
      /// the result at `step.scale()`.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::InvalidStep`] if `step <= 0` (even for `self == 0`), or
      /// [`DynamicDecimalError::OutOfRange`] if the quantized multiple exceeds `DIGITS` digits.
      #[inline]
      pub const fn quantize(
        &self,
        step: &Self,
        mode: RoundingMode,
      ) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_tick!(@load $sign self.coefficient);
        let (s_neg, s_mag) = impl_native_tick!(@load $sign step.coefficient);
        match quantize_u128(
          (a_neg, a_mag, self.scale),
          (s_neg, s_mag, step.scale),
          mode,
          Self::SIGNED,
          Self::DIGITS,
          Self::MAX_MAG,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_tick!(@pack $sign $repr, neg, mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`.
      #[must_use]
      #[inline]
      pub const fn is_multiple_of(&self, step: &Self) -> bool {
        let (a_neg, a_mag) = impl_native_tick!(@load $sign self.coefficient);
        let (s_neg, s_mag) = impl_native_tick!(@load $sign step.coefficient);
        is_multiple_u128(
          (a_neg, a_mag, self.scale),
          (s_neg, s_mag, step.scale),
          Self::DIGITS,
        )
      }
    }
  )+};
  (@load signed $raw:expr) => {
    ($raw < 0, $raw.unsigned_abs() as u128)
  };
  (@load unsigned $raw:expr) => {
    (false, $raw as u128)
  };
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

macro_rules! impl_array_tick {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_array_tick!(@row $bound, $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
  )+};
  (
    @row layout, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal, $n2:literal, $cap:ident
  ) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, [$limb; $n]>>,
    {
      impl_array_tick!(@body $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
    }
  };
  (
    @row cap, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal, $n2:literal, $cap:ident
  ) => {
    impl<D, B> DynamicDecimal<D, $int<B, [$limb; $n]>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_array_tick!(@body $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
    }
  };
  (
    @body $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal, $n2:literal, $cap:ident
  ) => {
    /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, returning
    /// the result at `step.scale()`.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::InvalidStep`] or [`DynamicDecimalError::OutOfRange`].
    #[inline]
    pub const fn quantize(
      &self,
      step: &Self,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      match impl_array_tick!(
        @quantize $tier, $sign, $limb, $bits, $n, $n2, $cap,
        self.coefficient.as_limbs(), self.scale, step.coefficient.as_limbs(), step.scale,
        mode, Self::DIGITS, Self::MAX_MAG
      ) {
        Ok((limbs, out_scale)) => Ok(Self::from_valid_parts(
          $int::<B, [$limb; $n]>::from_limbs(limbs),
          out_scale,
        )),
        Err(err) => Err(err),
      }
    }

    /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`.
    #[must_use]
    #[inline]
    pub const fn is_multiple_of(&self, step: &Self) -> bool {
      impl_array_tick!(
        @is_multiple $tier, $sign, $limb, $bits, $n, $n2,
        self.coefficient.as_limbs(), self.scale, step.coefficient.as_limbs(), step.scale,
        Self::DIGITS
      )
    }
  };
  (
    @quantize small, signed, u32, $bits:literal, $n:literal, $_n2:literal, $_cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (s_neg, s_mag) = load_signed_u32_small($s, $bits);
    match quantize_u128(
      (a_neg, a_mag, $as), (s_neg, s_mag, $ss), $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @quantize small, unsigned, u32, $_bits:literal, $n:literal, $_n2:literal, $_cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (s_neg, s_mag) = load_unsigned_u32_small($s);
    match quantize_u128(
      (a_neg, a_mag, $as), (s_neg, s_mag, $ss), $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @quantize small, signed, u64, $bits:literal, $n:literal, $_n2:literal, $_cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (s_neg, s_mag) = load_signed_u64_small($s, $bits);
    match quantize_u128(
      (a_neg, a_mag, $as), (s_neg, s_mag, $ss), $mode, true, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @quantize small, unsigned, u64, $_bits:literal, $n:literal, $_n2:literal, $_cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (s_neg, s_mag) = load_unsigned_u64_small($s);
    match quantize_u128(
      (a_neg, a_mag, $as), (s_neg, s_mag, $ss), $mode, false, $digits, $max_mag,
    ) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @quantize wide, $sign:ident, u32, $_bits:literal, $n:literal, $n2:literal, $cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    quantize_b32::<$n, $n2, { <typenum::consts::$cap as Unsigned>::USIZE + 2 }>(
      impl_array_tick!(@is_signed $sign),
      ($a, $as),
      ($s, $ss),
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @quantize wide, $sign:ident, u64, $_bits:literal, $n:literal, $n2:literal, $cap:ident,
    $a:expr, $as:expr, $s:expr, $ss:expr, $mode:expr, $digits:expr, $max_mag:expr
  ) => {
    quantize_b64::<$n, $n2, { <typenum::consts::$cap as Unsigned>::USIZE + 2 }>(
      impl_array_tick!(@is_signed $sign),
      ($a, $as),
      ($s, $ss),
      $mode,
      $digits,
      &$max_mag,
    )
  };
  (
    @is_multiple small, signed, u32, $bits:literal, $_n:literal, $_n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (s_neg, s_mag) = load_signed_u32_small($s, $bits);
    is_multiple_u128((a_neg, a_mag, $as), (s_neg, s_mag, $ss), $digits)
  }};
  (
    @is_multiple small, unsigned, u32, $_bits:literal, $_n:literal, $_n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (s_neg, s_mag) = load_unsigned_u32_small($s);
    is_multiple_u128((a_neg, a_mag, $as), (s_neg, s_mag, $ss), $digits)
  }};
  (
    @is_multiple small, signed, u64, $bits:literal, $_n:literal, $_n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (s_neg, s_mag) = load_signed_u64_small($s, $bits);
    is_multiple_u128((a_neg, a_mag, $as), (s_neg, s_mag, $ss), $digits)
  }};
  (
    @is_multiple small, unsigned, u64, $_bits:literal, $_n:literal, $_n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (s_neg, s_mag) = load_unsigned_u64_small($s);
    is_multiple_u128((a_neg, a_mag, $as), (s_neg, s_mag, $ss), $digits)
  }};
  (
    @is_multiple wide, $sign:ident, u32, $_bits:literal, $n:literal, $n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {
    is_multiple_b32::<$n, $n2>(
      impl_array_tick!(@is_signed $sign),
      ($a, $as),
      ($s, $ss),
      $digits,
    )
  };
  (
    @is_multiple wide, $sign:ident, u64, $_bits:literal, $n:literal, $n2:literal,
    $a:expr, $as:expr, $s:expr, $ss:expr, $digits:expr
  ) => {
    is_multiple_b64::<$n, $n2>(
      impl_array_tick!(@is_signed $sign),
      ($a, $as),
      ($s, $ss),
      $digits,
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
macro_rules! impl_heap_tick {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_tick!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $n2:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_tick!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $n2:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_tick!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n, $n2, $cap);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal, $n2:literal, $cap:ident
  ) => {
    /// Rounds `self` once to a multiple of a strictly positive `step` under `mode`, allocating
    /// only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::InvalidStep`] or [`DynamicDecimalError::OutOfRange`] without
    /// allocating.
    #[inline]
    pub fn quantize(
      &self,
      step: &Self,
      mode: RoundingMode,
    ) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let s = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&step.coefficient);
      let (out, out_scale) = impl_array_tick!(
        @quantize $tier, $sign, $limb, $bits, $n, $n2, $cap,
        a, self.scale, s, step.scale, mode, Self::DIGITS, Self::MAX_MAG
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Returns `true` if `step > 0` and `self` is an exact integer multiple of `step`, without
    /// allocating.
    #[must_use]
    #[inline]
    pub fn is_multiple_of(&self, step: &Self) -> bool {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let s = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&step.coefficient);
      impl_array_tick!(
        @is_multiple $tier, $sign, $limb, $bits, $n, $n2,
        a, self.scale, s, step.scale, Self::DIGITS
      )
    }
  };
}

dynamic_rows!(@natives impl_native_tick);
dynamic_rows!(@arrays impl_array_tick);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_tick, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_tick, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_tick,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_tick,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
