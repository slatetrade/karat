//! Exact truncating remainder (`try_rem`, `checked_rem`) and bounded modular exponentiation
//! kernels for [`DynamicDecimal`].

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use std::sync::Arc;
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, rc::Rc};

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
use triomphe::Arc as TriompheArc;
use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use super::{
  DynamicDecimal, DynamicDecimalError,
  div::{low_half_u32, low_half_u64, widen2_u32, widen2_u64},
  lens::with_lens,
  rows::{RowDigits, dynamic_array_shapes, dynamic_rows, row_op},
  storage::{
    load_signed_u32_small, load_signed_u64_small, load_small_u32, load_small_u64,
    load_unsigned_u32_small, load_unsigned_u64_small, pack_b32, pack_b64, pack_u32_small,
    pack_u64_small, unit_u32, unit_u64,
  },
};
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use crate::integer::{ArrayInteger, FromLimbs};
use crate::{
  Int, Uint, int,
  layout::Layout,
  width::{Canonical, FillsRepr},
};

/// Isolated `[u64; 4]` remainder `(a * 10^gap) % b` when `a * 10^gap` exceeds `u128`.
#[inline(never)]
const fn rem_scaled_u128_wide(a: u128, b: u128, gap: u32) -> u128 {
  let a4 = [a as u64, (a >> 64) as u64, 0, 0];
  let num = int::unsigned::b64::mul_pow10(&a4, gap);
  if b <= u64::MAX as u128 {
    int::unsigned::b64::div_rem_limb(&num, b as u64).1 as u128
  } else {
    let b4 = [b as u64, (b >> 64) as u64, 0, 0];
    let r = int::unsigned::b64::div_rem(&num, &b4).1;
    (r[0] as u128) | ((r[1] as u128) << 64)
  }
}

/// Isolated 256-bit modular product `(x * y) % m` when `x * y` overflows `u128`.
#[inline(never)]
const fn mod_product_u128_wide(x: u128, y: u128, m: u128) -> u128 {
  let prod4 = int::unsigned::b64::short_product::<4>(
    &[x as u64, (x >> 64) as u64],
    &[y as u64, (y >> 64) as u64],
    false,
  );
  if m <= u64::MAX as u128 {
    int::unsigned::b64::div_rem_limb(&prod4, m as u64).1 as u128
  } else {
    let m4 = [m as u64, (m >> 64) as u64, 0, 0];
    let r = int::unsigned::b64::div_rem(&prod4, &m4).1;
    (r[0] as u128) | ((r[1] as u128) << 64)
  }
}

/// Exact modular product `(x * y) % m` for `x, y < m`.
#[inline]
const fn mod_product_u128(x: u128, y: u128, m: u128) -> u128 {
  match x.checked_mul(y) {
    Some(p) => p % m,
    None => mod_product_u128_wide(x, y, m),
  }
}

/// Computes `(remainder_magnitude, max(a_scale, b_scale))` for `u128`-backed operands with
/// `b_mag != 0`.
#[inline]
pub(super) const fn rem_magnitude_u128(
  a_mag: u128,
  a_scale: i32,
  b_mag: u128,
  b_scale: i32,
  max_digits: u32,
) -> (u128, i32) {
  let u = if a_scale >= b_scale { a_scale } else { b_scale };
  if a_mag == 0 {
    return (0, u);
  }
  if a_scale >= b_scale {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap == 0 {
      return (a_mag % b_mag, u);
    }
    if gap >= max_digits as u64 {
      return (a_mag, u);
    }
    let scaled = if gap <= 38 {
      b_mag.checked_mul(int::u128::pow10(gap as u32))
    } else {
      None
    };
    return match scaled {
      Some(d) => (a_mag % d, u),
      None => (a_mag, u),
    };
  }
  if b_mag == 1 {
    return (0, u);
  }
  let gap = (b_scale as i64 - a_scale as i64) as u64;
  if gap <= max_digits as u64 {
    let scaled = if gap <= 38 {
      a_mag.checked_mul(int::u128::pow10(gap as u32))
    } else {
      None
    };
    if let Some(num) = scaled {
      return (num % b_mag, u);
    }
    return (rem_scaled_u128_wide(a_mag, b_mag, gap as u32), u);
  }
  let mut ans = a_mag % b_mag;
  if ans == 0 {
    return (0, u);
  }
  let mut base = 10_u128 % b_mag;
  let mut exp = gap as u32;
  loop {
    if (exp & 1) != 0 {
      ans = mod_product_u128(ans, base, b_mag);
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    base = mod_product_u128(base, base, b_mag);
  }
  (ans, u)
}

/// Remainder of `num % den` for `N`-limb `u32` arrays with nonzero `den`.
#[inline]
const fn rem_limbs_b32<const N: usize>(num: &[u32; N], den: &[u32; N]) -> [u32; N] {
  if int::unsigned::b32::significant_limbs(den) == 1 {
    let mut out = [0_u32; N];
    out[0] = int::unsigned::b32::div_rem_limb(num, den[0]).1;
    out
  } else {
    int::unsigned::b32::div_rem(num, den).1
  }
}

/// Isolated `2N`-limb remainder `(a * 10^gap) % b` for `u32` arrays (`gap <= max_digits`).
#[inline(never)]
const fn rem_scaled_b32_wide<const N: usize, const N2: usize>(
  a: &[u32; N],
  b: &[u32; N],
  gap: u32,
) -> [u32; N] {
  let a2 = widen2_u32::<N, N2>(a);
  let num = int::unsigned::b32::mul_pow10(&a2, gap);
  if int::unsigned::b32::significant_limbs(b) == 1 {
    let mut out = [0_u32; N];
    out[0] = int::unsigned::b32::div_rem_limb(&num, b[0]).1;
    out
  } else {
    let b2 = widen2_u32::<N, N2>(b);
    let r2 = int::unsigned::b32::div_rem(&num, &b2).1;
    low_half_u32::<N, N2>(&r2)
  }
}

/// Isolated `2N`-limb exact modular product `(x * y) % m` for `u32` arrays.
#[inline(never)]
const fn mod_product_b32<const N: usize, const N2: usize>(
  x: &[u32; N],
  y: &[u32; N],
  m: &[u32; N],
) -> [u32; N] {
  let mut prod = [0_u32; N2];
  int::unsigned::b32::multiply_basecase(&mut prod, x, y);
  if int::unsigned::b32::significant_limbs(m) == 1 {
    let mut out = [0_u32; N];
    out[0] = int::unsigned::b32::div_rem_limb(&prod, m[0]).1;
    out
  } else {
    let m2 = widen2_u32::<N, N2>(m);
    let r2 = int::unsigned::b32::div_rem(&prod, &m2).1;
    low_half_u32::<N, N2>(&r2)
  }
}

/// Computes `(remainder_magnitude, max(a_scale, b_scale))` for wide `u32` limb magnitudes with
/// `b_mag != 0`.
#[inline]
const fn rem_magnitude_b32_in<const N: usize, const N2: usize>(
  a_mag: &[u32; N],
  a_scale: i32,
  b_mag: &[u32; N],
  b_scale: i32,
  max_digits: u32,
) -> ([u32; N], i32) {
  let u = if a_scale >= b_scale { a_scale } else { b_scale };
  if int::unsigned::b32::is_zero(a_mag) {
    return ([0; N], u);
  }
  if a_scale >= b_scale {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap == 0 {
      return (rem_limbs_b32(a_mag, b_mag), u);
    }
    if gap >= max_digits as u64 {
      return (*a_mag, u);
    }
    return match int::unsigned::b32::checked_mul_pow10::<N>(b_mag, gap as u32) {
      Some(d) => (rem_limbs_b32(a_mag, &d), u),
      None => (*a_mag, u),
    };
  }
  if matches!(
    int::unsigned::b32::cmp(b_mag, &unit_u32::<N>()),
    core::cmp::Ordering::Equal
  ) {
    return ([0; N], u);
  }
  let gap = (b_scale as i64 - a_scale as i64) as u64;
  if gap <= max_digits as u64 {
    return (rem_scaled_b32_wide::<N, N2>(a_mag, b_mag, gap as u32), u);
  }
  let mut ans = rem_limbs_b32(a_mag, b_mag);
  if int::unsigned::b32::is_zero(&ans) {
    return ([0; N], u);
  }
  let mut ten = [0_u32; N];
  ten[0] = 10;
  let mut base = rem_limbs_b32(&ten, b_mag);
  let mut exp = gap as u32;
  loop {
    if (exp & 1) != 0 {
      ans = mod_product_b32::<N, N2>(&ans, &base, b_mag);
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    base = mod_product_b32::<N, N2>(&base, &base, b_mag);
  }
  (ans, u)
}

/// Computes `(remainder_magnitude, max(a_scale, b_scale))` for wide `u32` limb magnitudes with
/// `b_mag != 0`.
#[inline]
pub(super) const fn rem_magnitude_b32<const N: usize>(
  a_mag: &[u32; N],
  a_scale: i32,
  b_mag: &[u32; N],
  b_scale: i32,
  max_digits: u32,
) -> ([u32; N], i32) {
  with_lens!(u32, N, |K| rem_magnitude_b32_in::<N, { 2 * K }>(
    a_mag, a_scale, b_mag, b_scale, max_digits,
  ))
}

/// Remainder of `num % den` for `N`-limb `u64` arrays with nonzero `den`.
#[inline]
const fn rem_limbs_b64<const N: usize>(num: &[u64; N], den: &[u64; N]) -> [u64; N] {
  if int::unsigned::b64::significant_limbs(den) == 1 {
    let mut out = [0_u64; N];
    out[0] = int::unsigned::b64::div_rem_limb(num, den[0]).1;
    out
  } else {
    int::unsigned::b64::div_rem(num, den).1
  }
}

/// Isolated `2N`-limb remainder `(a * 10^gap) % b` for `u64` arrays (`gap <= max_digits`).
#[inline(never)]
const fn rem_scaled_b64_wide<const N: usize, const N2: usize>(
  a: &[u64; N],
  b: &[u64; N],
  gap: u32,
) -> [u64; N] {
  let a2 = widen2_u64::<N, N2>(a);
  let num = int::unsigned::b64::mul_pow10(&a2, gap);
  if int::unsigned::b64::significant_limbs(b) == 1 {
    let mut out = [0_u64; N];
    out[0] = int::unsigned::b64::div_rem_limb(&num, b[0]).1;
    out
  } else {
    let b2 = widen2_u64::<N, N2>(b);
    let r2 = int::unsigned::b64::div_rem(&num, &b2).1;
    low_half_u64::<N, N2>(&r2)
  }
}

/// Isolated `2N`-limb exact modular product `(x * y) % m` for `u64` arrays.
#[inline(never)]
const fn mod_product_b64<const N: usize, const N2: usize>(
  x: &[u64; N],
  y: &[u64; N],
  m: &[u64; N],
) -> [u64; N] {
  let mut prod = [0_u64; N2];
  int::unsigned::b64::multiply_basecase(&mut prod, x, y);
  if int::unsigned::b64::significant_limbs(m) == 1 {
    let mut out = [0_u64; N];
    out[0] = int::unsigned::b64::div_rem_limb(&prod, m[0]).1;
    out
  } else {
    let m2 = widen2_u64::<N, N2>(m);
    let r2 = int::unsigned::b64::div_rem(&prod, &m2).1;
    low_half_u64::<N, N2>(&r2)
  }
}

/// Computes `(remainder_magnitude, max(a_scale, b_scale))` for wide `u64` limb magnitudes with
/// `b_mag != 0`.
#[inline]
const fn rem_magnitude_b64_in<const N: usize, const N2: usize>(
  a_mag: &[u64; N],
  a_scale: i32,
  b_mag: &[u64; N],
  b_scale: i32,
  max_digits: u32,
) -> ([u64; N], i32) {
  let u = if a_scale >= b_scale { a_scale } else { b_scale };
  if int::unsigned::b64::is_zero(a_mag) {
    return ([0; N], u);
  }
  if a_scale >= b_scale {
    let gap = (a_scale as i64 - b_scale as i64) as u64;
    if gap == 0 {
      return (rem_limbs_b64(a_mag, b_mag), u);
    }
    if gap >= max_digits as u64 {
      return (*a_mag, u);
    }
    return match int::unsigned::b64::checked_mul_pow10::<N>(b_mag, gap as u32) {
      Some(d) => (rem_limbs_b64(a_mag, &d), u),
      None => (*a_mag, u),
    };
  }
  if matches!(
    int::unsigned::b64::cmp(b_mag, &unit_u64::<N>()),
    core::cmp::Ordering::Equal
  ) {
    return ([0; N], u);
  }
  let gap = (b_scale as i64 - a_scale as i64) as u64;
  if gap <= max_digits as u64 {
    return (rem_scaled_b64_wide::<N, N2>(a_mag, b_mag, gap as u32), u);
  }
  let mut ans = rem_limbs_b64(a_mag, b_mag);
  if int::unsigned::b64::is_zero(&ans) {
    return ([0; N], u);
  }
  let mut ten = [0_u64; N];
  ten[0] = 10;
  let mut base = rem_limbs_b64(&ten, b_mag);
  let mut exp = gap as u32;
  loop {
    if (exp & 1) != 0 {
      ans = mod_product_b64::<N, N2>(&ans, &base, b_mag);
    }
    exp >>= 1;
    if exp == 0 {
      break;
    }
    base = mod_product_b64::<N, N2>(&base, &base, b_mag);
  }
  (ans, u)
}

/// Computes `(remainder_magnitude, max(a_scale, b_scale))` for wide `u64` limb magnitudes with
/// `b_mag != 0`.
#[inline]
pub(super) const fn rem_magnitude_b64<const N: usize>(
  a_mag: &[u64; N],
  a_scale: i32,
  b_mag: &[u64; N],
  b_scale: i32,
  max_digits: u32,
) -> ([u64; N], i32) {
  with_lens!(u64, N, |K| rem_magnitude_b64_in::<N, { 2 * K }>(
    a_mag, a_scale, b_mag, b_scale, max_digits,
  ))
}

/// Full truncating remainder for `u128`-backed storages.
#[inline]
pub(super) const fn try_rem_u128(
  lhs: (bool, u128, i32),
  rhs: (bool, u128, i32),
  max_digits: u32,
) -> Result<(bool, u128, i32), DynamicDecimalError> {
  let (a_neg, a_mag, a_scale) = lhs;
  let (_, b_mag, b_scale) = rhs;
  if b_mag == 0 {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let (rem, u) = rem_magnitude_u128(a_mag, a_scale, b_mag, b_scale, max_digits);
  let out_neg = if rem == 0 { false } else { a_neg };
  Ok((out_neg, rem, u))
}

/// Full truncating remainder for wide `u32` limb storages.
#[inline]
pub(super) const fn try_rem_b32<const N: usize>(
  signed: bool,
  lhs: (&[u32; N], i32),
  rhs: (&[u32; N], i32),
  max_digits: u32,
) -> Result<([u32; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b32::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let a_neg = signed && int::signed::b32::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b32::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let b_neg = signed && int::signed::b32::is_negative(b_limbs);
  let b_mag = if b_neg {
    int::signed::b32::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };
  let (rem, u) = rem_magnitude_b32::<N>(&a_mag, a_scale, &b_mag, b_scale, max_digits);
  let out_neg = if int::unsigned::b32::is_zero(&rem) {
    false
  } else {
    a_neg
  };
  Ok((pack_b32(out_neg, &rem), u))
}

/// Full truncating remainder for wide `u64` limb storages.
#[inline]
pub(super) const fn try_rem_b64<const N: usize>(
  signed: bool,
  lhs: (&[u64; N], i32),
  rhs: (&[u64; N], i32),
  max_digits: u32,
) -> Result<([u64; N], i32), DynamicDecimalError> {
  let (a_limbs, a_scale) = lhs;
  let (b_limbs, b_scale) = rhs;
  if int::unsigned::b64::is_zero(b_limbs) {
    return Err(DynamicDecimalError::DivisionByZero);
  }
  let a_neg = signed && int::signed::b64::is_negative(a_limbs);
  let a_mag = if a_neg {
    int::signed::b64::unsigned_abs(a_limbs)
  } else {
    *a_limbs
  };
  let b_neg = signed && int::signed::b64::is_negative(b_limbs);
  let b_mag = if b_neg {
    int::signed::b64::unsigned_abs(b_limbs)
  } else {
    *b_limbs
  };
  let (rem, u) = rem_magnitude_b64::<N>(&a_mag, a_scale, &b_mag, b_scale, max_digits);
  let out_neg = if int::unsigned::b64::is_zero(&rem) {
    false
  } else {
    a_neg
  };
  Ok((pack_b64(out_neg, &rem), u))
}

macro_rules! impl_native_rem {
  ($($sign:ident, $repr:ident, $bits:literal, $cap:ident;)+) => {$(
    impl<D> DynamicDecimal<D, $repr>
    where
      (D, U0): Layout<$repr>,
    {
      /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
      /// carrying the sign of `self` when nonzero.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero.
      #[inline]
      pub const fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let (a_neg, a_mag) = impl_native_rem!(@load $sign self.coefficient);
        let (b_neg, b_mag) = impl_native_rem!(@load $sign rhs.coefficient);
        match try_rem_u128(
          (a_neg, a_mag, self.scale),
          (b_neg, b_mag, rhs.scale),
          Self::DIGITS,
        ) {
          Ok((neg, mag, out_scale)) => Ok(Self::from_valid_parts(
            impl_native_rem!(@pack $sign $repr, neg, mag),
            out_scale,
          )),
          Err(err) => Err(err),
        }
      }

      /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
      #[must_use]
      #[inline]
      pub const fn checked_rem(&self, rhs: &Self) -> Option<Self> {
        match self.try_rem(rhs) {
          Ok(value) => Some(value),
          Err(_) => None,
        }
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

macro_rules! impl_fixed_rem {
  (
    $(#[$doc_cfg:meta])* [$($c:tt)*], $kind:ident, $repr:ty, $inline:ty,
    $limb:ident, $mod:ident
  ) => {
    $(#[$doc_cfg])*
    impl<D, B, const N: usize> DynamicDecimal<D, $repr>
    where
      B: FillsRepr<[$limb; N]>,
      D: RowDigits<$repr, $inline>,
    {
      /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
      /// carrying the sign of `self` when nonzero.
      ///
      /// # Errors
      ///
      /// Returns [`DynamicDecimalError::DivisionByZero`] if `rhs` is zero.
      #[inline]
      pub $($c)* fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
        let a = row_op!(@as_limbs $kind, $repr, &self.coefficient);
        let b = row_op!(@as_limbs $kind, $repr, &rhs.coefficient);
        let (limbs, out_scale) = if const { core::mem::size_of::<[$limb; N]>() <= 16 } {
          let (a_neg, a_mag) = impl_fixed_rem!(@load_small $limb, Self::SIGNED, a, B::U32);
          let (b_neg, b_mag) = impl_fixed_rem!(@load_small $limb, Self::SIGNED, b, B::U32);
          let (neg, mag, out_scale) = row_op!(
            @try [$($c)*],
            try_rem_u128((a_neg, a_mag, self.scale), (b_neg, b_mag, rhs.scale), Self::DIGITS)
          );
          (impl_fixed_rem!(@pack_small $limb, neg, mag), out_scale)
        } else {
          row_op!(
            @try [$($c)*],
            impl_fixed_rem!(
              @rem_wide $mod, Self::SIGNED, (a, self.scale), (b, rhs.scale), Self::DIGITS
            )
          )
        };
        Ok(Self::from_valid_parts(row_op!(@from_limbs $kind, $repr, limbs), out_scale))
      }

      /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
      #[must_use]
      #[inline]
      pub $($c)* fn checked_rem(&self, rhs: &Self) -> Option<Self> {
        row_op!(@ok [$($c)*], self.try_rem(rhs))
      }
    }
  };
  (@load_small u32, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u32($signed, $limbs, $bits)
  };
  (@load_small u64, $signed:expr, $limbs:expr, $bits:expr) => {
    load_small_u64($signed, $limbs, $bits)
  };
  (@pack_small u32, $neg:expr, $mag:expr) => {
    pack_u32_small::<N>($neg, $mag)
  };
  (@pack_small u64, $neg:expr, $mag:expr) => {
    pack_u64_small::<N>($neg, $mag)
  };
  (@rem_wide b32, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr) => {
    try_rem_b32::<N>($signed, $lhs, $rhs, $digits)
  };
  (@rem_wide b64, $signed:expr, $lhs:expr, $rhs:expr, $digits:expr) => {
    try_rem_b64::<N>($signed, $lhs, $rhs, $digits)
  };
}

macro_rules! impl_array_rem {
  ($($_sign:ident, $int:ident, $limb:ident, $mod:ident;)+) => {$(
    impl_fixed_rem!(
      [const], inline, $int<B, [$limb; N]>, $int<B, [$limb; N]>, $limb, $mod
    );
  )+};
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! impl_heap_rem {
  (
    $pointer:ident, [$cfg:meta];
    $(
      $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
      $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
    )+
  ) => {$(
    impl_heap_rem!(@row $pointer, [$cfg], $bound, $sign, $int, $bits, $limb, $tier, $n, $cap);
  )+};
  (
    @row $pointer:ident, [$cfg:meta], layout, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      (D, U0): Layout<$int<B, $pointer<[$limb; $n]>>>,
    {
      impl_heap_rem!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @row $pointer:ident, [$cfg:meta], cap, $sign:ident, $int:ident, $bits:literal,
    $limb:ident, $tier:ident, $n:literal, $cap:ident
  ) => {
    #[cfg_attr(docsrs, doc(cfg($cfg)))]
    impl<D, B> DynamicDecimal<D, $int<B, $pointer<[$limb; $n]>>>
    where
      B: FillsRepr<[$limb; $n]>,
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      impl_heap_rem!(@body $pointer, $sign, $int, $bits, $limb, $tier, $n);
    }
  };
  (
    @body $pointer:ident, $sign:ident, $int:ident, $bits:literal, $limb:ident, $tier:ident,
    $n:literal
  ) => {
    /// Computes the exact truncating remainder `self % rhs` at `max(self.scale(), rhs.scale())`,
    /// allocating only on success.
    ///
    /// # Errors
    ///
    /// Returns [`DynamicDecimalError::DivisionByZero`] without allocating if `rhs` is zero.
    #[inline]
    pub fn try_rem(&self, rhs: &Self) -> Result<Self, DynamicDecimalError> {
      let a = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&self.coefficient);
      let b = <$int<B, $pointer<[$limb; $n]>> as ArrayInteger>::as_limbs(&rhs.coefficient);
      let (out, out_scale) = impl_heap_rem!(
        @rem $tier, $sign, $limb, $bits, $n,
        a, self.scale, b, rhs.scale, Self::DIGITS
      )?;
      Ok(Self::from_valid_parts(
        <$int<B, $pointer<[$limb; $n]>> as FromLimbs>::from_limbs(out),
        out_scale,
      ))
    }

    /// Returns `Some(self % rhs)` or `None` if `rhs` is zero.
    #[must_use]
    #[inline]
    pub fn checked_rem(&self, rhs: &Self) -> Option<Self> {
      self.try_rem(rhs).ok()
    }
  };
  (
    @rem small, signed, u32, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u32_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u32_small($b, $bits);
    match try_rem_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $digits) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @rem small, unsigned, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u32_small($a);
    let (b_neg, b_mag) = load_unsigned_u32_small($b);
    match try_rem_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $digits) {
      Ok((neg, mag, out_scale)) => Ok((pack_u32_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @rem small, signed, u64, $bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_signed_u64_small($a, $bits);
    let (b_neg, b_mag) = load_signed_u64_small($b, $bits);
    match try_rem_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $digits) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @rem small, unsigned, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {{
    let (a_neg, a_mag) = load_unsigned_u64_small($a);
    let (b_neg, b_mag) = load_unsigned_u64_small($b);
    match try_rem_u128((a_neg, a_mag, $as), (b_neg, b_mag, $bs), $digits) {
      Ok((neg, mag, out_scale)) => Ok((pack_u64_small::<$n>(neg, mag), out_scale)),
      Err(err) => Err(err),
    }
  }};
  (
    @rem wide, $sign:ident, u32, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {
    try_rem_b32::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), $digits)
  };
  (
    @rem wide, $sign:ident, u64, $_bits:literal, $n:literal,
    $a:expr, $as:expr, $b:expr, $bs:expr, $digits:expr
  ) => {
    try_rem_b64::<$n>(row_op!(@is_signed $sign), ($a, $as), ($b, $bs), $digits)
  };
}

dynamic_rows!(@natives impl_native_rem);
dynamic_array_shapes!(impl_array_rem);

#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_rem, Box, [any(feature = "std", feature = "alloc")];);
#[cfg(any(feature = "std", feature = "alloc"))]
dynamic_rows!(@arrays_with impl_heap_rem, Rc, [any(feature = "std", feature = "alloc")];);
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_rem,
  Arc, [all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr")];
);
#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
dynamic_rows!(
  @arrays_with impl_heap_rem,
  TriompheArc, [all(feature = "triomphe", target_has_atomic = "ptr")];
);
