//! Native row table, array-length capacity proofs, and shared inline/heap helpers for
//! [`DynamicDecimal`](super::DynamicDecimal) storages.
//!
//! Native storages (`i8..=i128`, `u8..=u128`) are emitted by [`dynamic_rows!`]. Fixed-width
//! full-limb arrays (`[u32; N]` for `N = 1..=32`, `[u64; N]` for `N = 1..=16`) and their heap
//! pointer wrappers share generic implementations over `const N: usize` gated by [`RowDigits`]
//! and [`FillsRepr`](crate::width::FillsRepr).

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

  /// Type-level `rkyv` archive byte length (`size_of::<A>() + 4`).
  #[cfg(feature = "rkyv")]
  type WireLen: crate::archive::Pack<u8>;
}

/// Lists every native integer storage row (`i8..=i128`, `u8..=u128`).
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
}

macro_rules! impl_row_digits {
  ($($bound:ident, $int:ident, $limb:ident, $n:literal, $cap:ident;)+) => {$(
    impl_row_digits!(@row $bound, $int, $limb, $n, $cap);
  )+};
  (@row layout, $int:ident, $limb:ident, $n:literal, $_cap:ident) => {
    impl<D, B, R> RowDigits<R, $int<B, [$limb; $n]>> for D
    where
      (D, U0): Layout<R>,
    {
      const DIGITS: u32 = <(D, U0) as LayoutDigits<R>>::DIGITS;

      #[cfg(feature = "rkyv")]
      type WireLen = typenum::U<{ core::mem::size_of::<[$limb; $n]>() + 4 }>;
    }
  };
  (@row cap, $int:ident, $limb:ident, $n:literal, $cap:ident) => {
    impl<D, B, R> RowDigits<R, $int<B, [$limb; $n]>> for D
    where
      D: Unsigned + Canonical + NonZero + IsLessOrEqual<typenum::consts::$cap, Output = B1>,
    {
      const DIGITS: u32 = D::U32;

      #[cfg(feature = "rkyv")]
      type WireLen = typenum::U<{ core::mem::size_of::<[$limb; $n]>() + 4 }>;
    }
  };
}

impl_row_digits! {
  // Full-width signed `[u32; N]` arrays (32..=1024 bits).
  cap, Int, u32, 1, U9;
  cap, Int, u32, 2, U18;
  cap, Int, u32, 3, U28;
  cap, Int, u32, 4, U38;
  cap, Int, u32, 5, U47;
  cap, Int, u32, 6, U57;
  cap, Int, u32, 7, U67;
  cap, Int, u32, 8, U76;
  cap, Int, u32, 9, U86;
  cap, Int, u32, 10, U96;
  cap, Int, u32, 11, U105;
  cap, Int, u32, 12, U115;
  cap, Int, u32, 13, U124;
  cap, Int, u32, 14, U134;
  cap, Int, u32, 15, U144;
  cap, Int, u32, 16, U153;
  cap, Int, u32, 17, U163;
  cap, Int, u32, 18, U173;
  cap, Int, u32, 19, U182;
  cap, Int, u32, 20, U192;
  cap, Int, u32, 21, U201;
  cap, Int, u32, 22, U211;
  cap, Int, u32, 23, U221;
  cap, Int, u32, 24, U230;
  cap, Int, u32, 25, U240;
  cap, Int, u32, 26, U250;
  cap, Int, u32, 27, U259;
  cap, Int, u32, 28, U269;
  cap, Int, u32, 29, U279;
  cap, Int, u32, 30, U288;
  cap, Int, u32, 31, U298;
  cap, Int, u32, 32, U307;

  // Full-width unsigned `[u32; N]` arrays (32..=1024 bits).
  cap, Uint, u32, 1, U9;
  cap, Uint, u32, 2, U19;
  cap, Uint, u32, 3, U28;
  cap, Uint, u32, 4, U38;
  cap, Uint, u32, 5, U48;
  cap, Uint, u32, 6, U57;
  cap, Uint, u32, 7, U67;
  cap, Uint, u32, 8, U77;
  cap, Uint, u32, 9, U86;
  cap, Uint, u32, 10, U96;
  cap, Uint, u32, 11, U105;
  cap, Uint, u32, 12, U115;
  cap, Uint, u32, 13, U125;
  cap, Uint, u32, 14, U134;
  cap, Uint, u32, 15, U144;
  cap, Uint, u32, 16, U154;
  cap, Uint, u32, 17, U163;
  cap, Uint, u32, 18, U173;
  cap, Uint, u32, 19, U183;
  cap, Uint, u32, 20, U192;
  cap, Uint, u32, 21, U202;
  cap, Uint, u32, 22, U211;
  cap, Uint, u32, 23, U221;
  cap, Uint, u32, 24, U231;
  cap, Uint, u32, 25, U240;
  cap, Uint, u32, 26, U250;
  cap, Uint, u32, 27, U260;
  cap, Uint, u32, 28, U269;
  cap, Uint, u32, 29, U279;
  cap, Uint, u32, 30, U288;
  cap, Uint, u32, 31, U298;
  cap, Uint, u32, 32, U308;

  // Full-width `[u64; N]` arrays not covered by `Layout` (64 and 128 bits).
  cap, Int, u64, 1, U18;
  cap, Int, u64, 2, U38;
  cap, Uint, u64, 1, U19;
  cap, Uint, u64, 2, U38;

  // Full-width signed `[u64; N]` arrays covered by `Layout` (192..=1024 bits).
  layout, Int, u64, 3, U57;
  layout, Int, u64, 4, U76;
  layout, Int, u64, 5, U96;
  layout, Int, u64, 6, U115;
  layout, Int, u64, 7, U134;
  layout, Int, u64, 8, U153;
  layout, Int, u64, 9, U173;
  layout, Int, u64, 10, U192;
  layout, Int, u64, 11, U211;
  layout, Int, u64, 12, U230;
  layout, Int, u64, 13, U250;
  layout, Int, u64, 14, U269;
  layout, Int, u64, 15, U288;
  layout, Int, u64, 16, U307;

  // Full-width unsigned `[u64; N]` arrays covered by `Layout` (192..=1024 bits, including 308).
  layout, Uint, u64, 3, U57;
  layout, Uint, u64, 4, U77;
  layout, Uint, u64, 5, U96;
  layout, Uint, u64, 6, U115;
  layout, Uint, u64, 7, U134;
  layout, Uint, u64, 8, U154;
  layout, Uint, u64, 9, U173;
  layout, Uint, u64, 10, U192;
  layout, Uint, u64, 11, U211;
  layout, Uint, u64, 12, U231;
  layout, Uint, u64, 13, U250;
  layout, Uint, u64, 14, U269;
  layout, Uint, u64, 15, U288;
  layout, Uint, u64, 16, U308;
}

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

pub(crate) use dynamic_array_shapes;
pub(crate) use dynamic_rows;
pub(super) use row_op;
