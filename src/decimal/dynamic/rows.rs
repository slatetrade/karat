//! Row table and capacity proofs for validated fixed-width [`DynamicDecimal`](super::DynamicDecimal)
//! storages.
//!
//! One macro lists every native storage and every full-width `u32` and `u64` limb array storage
//! through 1024 bits, carrying concrete sign, integer wrapper, bit width, limb type, limb module,
//! literal counts (`N`, `N + 1`, `2 * N`), capacity bound kind (`layout` vs `cap`), and digit cap.

use typenum::{B1, IsLessOrEqual, NonZero, U0, Unsigned};

use crate::{
  Int, Uint,
  layout::{Layout, LayoutDigits},
  width::Canonical,
};

/// Proves that `Self` is a valid decimal digit capacity for the fixed-width array or pointer
/// storage `R` whose inline integer type is `A`, carrying its `u32` digit count.
pub trait RowDigits<R, A> {
  /// Maximum number of decimal digits in `|coefficient|`.
  const DIGITS: u32;
}

macro_rules! dynamic_rows {
  (@natives $callback:ident) => {
    $callback! {
      signed, i8, 8, U2;
      signed, i16, 16, U4;
      signed, i32, 32, U9;
      signed, i64, 64, U18;
      signed, i128, 128, U38;
      unsigned, u8, 8, U2;
      unsigned, u16, 16, U4;
      unsigned, u32, 32, U9;
      unsigned, u64, 64, U19;
      unsigned, u128, 128, U38;
    }
  };
  (@arrays $callback:ident) => {
    dynamic_rows!(@arrays_with $callback, );
  };
  (@arrays_with $callback:ident, $($prefix:tt)*) => {
    $callback! {
      $($prefix)*
      // Full-width signed `[u32; N]` arrays (32..=1024 bits).
      cap, signed, Int, U32, 32, u32, b32, small, 1, 2, 2, U9;
      cap, signed, Int, U64, 64, u32, b32, small, 2, 3, 4, U18;
      cap, signed, Int, U96, 96, u32, b32, small, 3, 4, 6, U28;
      cap, signed, Int, U128, 128, u32, b32, small, 4, 5, 8, U38;
      cap, signed, Int, U160, 160, u32, b32, wide, 5, 6, 10, U47;
      cap, signed, Int, U192, 192, u32, b32, wide, 6, 7, 12, U57;
      cap, signed, Int, U224, 224, u32, b32, wide, 7, 8, 14, U67;
      cap, signed, Int, U256, 256, u32, b32, wide, 8, 9, 16, U76;
      cap, signed, Int, U288, 288, u32, b32, wide, 9, 10, 18, U86;
      cap, signed, Int, U320, 320, u32, b32, wide, 10, 11, 20, U96;
      cap, signed, Int, U352, 352, u32, b32, wide, 11, 12, 22, U105;
      cap, signed, Int, U384, 384, u32, b32, wide, 12, 13, 24, U115;
      cap, signed, Int, U416, 416, u32, b32, wide, 13, 14, 26, U124;
      cap, signed, Int, U448, 448, u32, b32, wide, 14, 15, 28, U134;
      cap, signed, Int, U480, 480, u32, b32, wide, 15, 16, 30, U144;
      cap, signed, Int, U512, 512, u32, b32, wide, 16, 17, 32, U153;
      cap, signed, Int, U544, 544, u32, b32, wide, 17, 18, 34, U163;
      cap, signed, Int, U576, 576, u32, b32, wide, 18, 19, 36, U173;
      cap, signed, Int, U608, 608, u32, b32, wide, 19, 20, 38, U182;
      cap, signed, Int, U640, 640, u32, b32, wide, 20, 21, 40, U192;
      cap, signed, Int, U672, 672, u32, b32, wide, 21, 22, 42, U201;
      cap, signed, Int, U704, 704, u32, b32, wide, 22, 23, 44, U211;
      cap, signed, Int, U736, 736, u32, b32, wide, 23, 24, 46, U221;
      cap, signed, Int, U768, 768, u32, b32, wide, 24, 25, 48, U230;
      cap, signed, Int, U800, 800, u32, b32, wide, 25, 26, 50, U240;
      cap, signed, Int, U832, 832, u32, b32, wide, 26, 27, 52, U250;
      cap, signed, Int, U864, 864, u32, b32, wide, 27, 28, 54, U259;
      cap, signed, Int, U896, 896, u32, b32, wide, 28, 29, 56, U269;
      cap, signed, Int, U928, 928, u32, b32, wide, 29, 30, 58, U279;
      cap, signed, Int, U960, 960, u32, b32, wide, 30, 31, 60, U288;
      cap, signed, Int, U992, 992, u32, b32, wide, 31, 32, 62, U298;
      cap, signed, Int, U1024, 1024, u32, b32, wide, 32, 33, 64, U307;

      // Full-width unsigned `[u32; N]` arrays (32..=1024 bits).
      cap, unsigned, Uint, U32, 32, u32, b32, small, 1, 2, 2, U9;
      cap, unsigned, Uint, U64, 64, u32, b32, small, 2, 3, 4, U19;
      cap, unsigned, Uint, U96, 96, u32, b32, small, 3, 4, 6, U28;
      cap, unsigned, Uint, U128, 128, u32, b32, small, 4, 5, 8, U38;
      cap, unsigned, Uint, U160, 160, u32, b32, wide, 5, 6, 10, U48;
      cap, unsigned, Uint, U192, 192, u32, b32, wide, 6, 7, 12, U57;
      cap, unsigned, Uint, U224, 224, u32, b32, wide, 7, 8, 14, U67;
      cap, unsigned, Uint, U256, 256, u32, b32, wide, 8, 9, 16, U77;
      cap, unsigned, Uint, U288, 288, u32, b32, wide, 9, 10, 18, U86;
      cap, unsigned, Uint, U320, 320, u32, b32, wide, 10, 11, 20, U96;
      cap, unsigned, Uint, U352, 352, u32, b32, wide, 11, 12, 22, U105;
      cap, unsigned, Uint, U384, 384, u32, b32, wide, 12, 13, 24, U115;
      cap, unsigned, Uint, U416, 416, u32, b32, wide, 13, 14, 26, U125;
      cap, unsigned, Uint, U448, 448, u32, b32, wide, 14, 15, 28, U134;
      cap, unsigned, Uint, U480, 480, u32, b32, wide, 15, 16, 30, U144;
      cap, unsigned, Uint, U512, 512, u32, b32, wide, 16, 17, 32, U154;
      cap, unsigned, Uint, U544, 544, u32, b32, wide, 17, 18, 34, U163;
      cap, unsigned, Uint, U576, 576, u32, b32, wide, 18, 19, 36, U173;
      cap, unsigned, Uint, U608, 608, u32, b32, wide, 19, 20, 38, U183;
      cap, unsigned, Uint, U640, 640, u32, b32, wide, 20, 21, 40, U192;
      cap, unsigned, Uint, U672, 672, u32, b32, wide, 21, 22, 42, U202;
      cap, unsigned, Uint, U704, 704, u32, b32, wide, 22, 23, 44, U211;
      cap, unsigned, Uint, U736, 736, u32, b32, wide, 23, 24, 46, U221;
      cap, unsigned, Uint, U768, 768, u32, b32, wide, 24, 25, 48, U231;
      cap, unsigned, Uint, U800, 800, u32, b32, wide, 25, 26, 50, U240;
      cap, unsigned, Uint, U832, 832, u32, b32, wide, 26, 27, 52, U250;
      cap, unsigned, Uint, U864, 864, u32, b32, wide, 27, 28, 54, U260;
      cap, unsigned, Uint, U896, 896, u32, b32, wide, 28, 29, 56, U269;
      cap, unsigned, Uint, U928, 928, u32, b32, wide, 29, 30, 58, U279;
      cap, unsigned, Uint, U960, 960, u32, b32, wide, 30, 31, 60, U288;
      cap, unsigned, Uint, U992, 992, u32, b32, wide, 31, 32, 62, U298;
      cap, unsigned, Uint, U1024, 1024, u32, b32, wide, 32, 33, 64, U308;

      // Full-width `[u64; N]` arrays not covered by `Layout` (64 and 128 bits).
      cap, signed, Int, U64, 64, u64, b64, small, 1, 2, 2, U18;
      cap, signed, Int, U128, 128, u64, b64, small, 2, 3, 4, U38;
      cap, unsigned, Uint, U64, 64, u64, b64, small, 1, 2, 2, U19;
      cap, unsigned, Uint, U128, 128, u64, b64, small, 2, 3, 4, U38;

      // Full-width signed `[u64; N]` arrays covered by `Layout` (192..=1024 bits).
      layout, signed, Int, U192, 192, u64, b64, wide, 3, 4, 6, U57;
      layout, signed, Int, U256, 256, u64, b64, wide, 4, 5, 8, U76;
      layout, signed, Int, U320, 320, u64, b64, wide, 5, 6, 10, U96;
      layout, signed, Int, U384, 384, u64, b64, wide, 6, 7, 12, U115;
      layout, signed, Int, U448, 448, u64, b64, wide, 7, 8, 14, U134;
      layout, signed, Int, U512, 512, u64, b64, wide, 8, 9, 16, U153;
      layout, signed, Int, U576, 576, u64, b64, wide, 9, 10, 18, U173;
      layout, signed, Int, U640, 640, u64, b64, wide, 10, 11, 20, U192;
      layout, signed, Int, U704, 704, u64, b64, wide, 11, 12, 22, U211;
      layout, signed, Int, U768, 768, u64, b64, wide, 12, 13, 24, U230;
      layout, signed, Int, U832, 832, u64, b64, wide, 13, 14, 26, U250;
      layout, signed, Int, U896, 896, u64, b64, wide, 14, 15, 28, U269;
      layout, signed, Int, U960, 960, u64, b64, wide, 15, 16, 30, U288;
      layout, signed, Int, U1024, 1024, u64, b64, wide, 16, 17, 32, U307;

      // Full-width unsigned `[u64; N]` arrays covered by `Layout` (192..=1024 bits, including 308).
      layout, unsigned, Uint, U192, 192, u64, b64, wide, 3, 4, 6, U57;
      layout, unsigned, Uint, U256, 256, u64, b64, wide, 4, 5, 8, U77;
      layout, unsigned, Uint, U320, 320, u64, b64, wide, 5, 6, 10, U96;
      layout, unsigned, Uint, U384, 384, u64, b64, wide, 6, 7, 12, U115;
      layout, unsigned, Uint, U448, 448, u64, b64, wide, 7, 8, 14, U134;
      layout, unsigned, Uint, U512, 512, u64, b64, wide, 8, 9, 16, U154;
      layout, unsigned, Uint, U576, 576, u64, b64, wide, 9, 10, 18, U173;
      layout, unsigned, Uint, U640, 640, u64, b64, wide, 10, 11, 20, U192;
      layout, unsigned, Uint, U704, 704, u64, b64, wide, 11, 12, 22, U211;
      layout, unsigned, Uint, U768, 768, u64, b64, wide, 12, 13, 24, U231;
      layout, unsigned, Uint, U832, 832, u64, b64, wide, 13, 14, 26, U250;
      layout, unsigned, Uint, U896, 896, u64, b64, wide, 14, 15, 28, U269;
      layout, unsigned, Uint, U960, 960, u64, b64, wide, 15, 16, 30, U288;
      layout, unsigned, Uint, U1024, 1024, u64, b64, wide, 16, 17, 32, U308;
    }
  };
}

macro_rules! impl_row_digits {
  ($(
    $bound:ident, $sign:ident, $int:ident, $bits_ty:ident, $bits:literal,
    $limb:ident, $mod:ident, $tier:ident, $n:literal, $n1:literal, $n2:literal, $cap:ident;
  )+) => {$(
    impl_row_digits!(@row $bound, $int, $limb, $n, $cap);
  )+};
  (@row layout, $int:ident, $limb:ident, $n:literal, $_cap:ident) => {
    impl<D, B, R> RowDigits<R, $int<B, [$limb; $n]>> for D
    where
      (D, U0): Layout<R>,
    {
      const DIGITS: u32 = <(D, U0) as LayoutDigits<R>>::DIGITS;
    }
  };
  (@row cap, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    impl<D, B, R> RowDigits<R, $int<B, [$limb; $n]>> for D
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      const DIGITS: u32 = D::U32;
    }
  };
}

dynamic_rows!(@arrays impl_row_digits);

/// Lists the four disjoint full-width limb-array storage shapes (`Int`/`Uint` over `u32`/`u64`).
macro_rules! dynamic_array_shapes {
  ($callback:ident) => {
    $callback! {
      signed, Int, u32, b32;
      unsigned, Uint, u32, b32;
      signed, Int, u64, b64;
      unsigned, Uint, u64, b64;
    }
  };
  ($callback:ident, $($prefix:tt)+) => {
    $callback! {
      $($prefix)+
      signed, Int, u32, b32;
      unsigned, Uint, u32, b32;
      signed, Int, u64, b64;
      unsigned, Uint, u64, b64;
    }
  };
}

/// Shared inline-vs-heap limb access, construction, error propagation, and sign tokens.
macro_rules! row_op {
  (@as_limbs inline, $_repr:ty, $coeff:expr) => {
    $coeff.as_limbs()
  };
  (@as_limbs heap, $repr:ty, $coeff:expr) => {
    <$repr as $crate::integer::ArrayInteger>::as_limbs($coeff)
  };
  (@from_limbs inline, $repr:ty, $limbs:expr) => {
    <$repr>::from_limbs($limbs)
  };
  (@from_limbs heap, $repr:ty, $limbs:expr) => {
    <$repr as $crate::integer::FromLimbs>::from_limbs($limbs)
  };
  (@try [const], $expr:expr) => {
    match $expr {
      Ok(value) => value,
      Err(err) => return Err(err),
    }
  };
  (@try [], $expr:expr) => {
    $expr?
  };
  (@ok [const], $expr:expr) => {
    match $expr {
      Ok(value) => Some(value),
      Err(_) => None,
    }
  };
  (@ok [], $expr:expr) => {
    $expr.ok()
  };
  (@is_signed signed) => {
    true
  };
  (@is_signed unsigned) => {
    false
  };
}

pub(super) use dynamic_array_shapes;
pub(crate) use dynamic_rows;
pub(super) use row_op;
