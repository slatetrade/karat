//! Exact finite decimal numbers whose scale is carried at run time.

use core::marker::PhantomData;

pub use error::DynamicDecimalError;
pub use parse::DecimalLimits;
#[cfg(feature = "zeroize")]
pub(crate) use rows::dynamic_rows;
#[cfg(feature = "postgres-types")]
pub(crate) use traits::sealed::FixedRow;
pub use traits::{ConstVariableScale, VariableScale};

use crate::layout::DigitCount;

mod add;
#[cfg(feature = "bigdecimal")]
mod bigdecimal;
mod convert;
mod digits;
mod div;
mod error;
mod exact;
mod fixed;
mod float;
mod format;
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
mod heap;
mod integer;
mod mul;
mod ops;
mod order;
mod parse;
mod pow;
mod rem;
mod round;
mod rows;
#[cfg(feature = "rust-decimal")]
mod rust_decimal;
#[cfg(feature = "serde")]
mod serde;
mod significant;
mod storage;
mod sum;
mod tick;
mod traits;
mod words;

/// An exact finite decimal number `coefficient * 10^(-scale)` with a compile-time digit capacity
/// `Digits` and a run-time signed `i32` scale.
///
/// `Digits` is a canonical nonzero [`typenum`] unsigned integer counting the maximum number of
/// decimal digits in the unscaled coefficient, including trailing zeros. With `M = 10^Digits - 1`,
/// a signed `Repr` holds coefficients in `-M..=M` and an unsigned `Repr` holds coefficients in
/// `0..=M`. Zero keeps its scale and has no sign.
///
/// `Repr` defaults to `<Digits as DigitCount>::Signed`, the smallest signed integer storage for
/// `Digits` digits (up to `U307`). Valid inline storages are native integers (`i8` through `i128`
/// and `u8` through `u128`) and full-width [`Int`](crate::Int) / [`Uint`](crate::Uint) limb arrays
/// of `[u32; N]` (32 to 1024 bits) and `[u64; N]` (64 to 1024 bits), including explicit
/// `DynamicDecimal<U308, u1024>` and `DynamicDecimal<U308, Uint<U1024, [u32; 32]>>`. With `std` or
/// `alloc`, those same limb arrays may live behind `Box`, `Rc`, or (with atomic pointers) `Arc`,
/// and with `triomphe` (and atomic pointers) behind `triomphe::Arc`.
///
/// ```
/// use karat::{
///   DynamicDecimal, DynamicDecimalError, Int,
///   typenum::{U18, U28, U96, U308},
///   u1024,
/// };
///
/// type Price = DynamicDecimal<U18>;
///
/// const TICK: Price = match Price::from_parts(25, 2) {
///   Ok(value) => value,
///   Err(_) => panic!("valid coefficient"),
/// };
///
/// assert_eq!(TICK.into_parts(), (25, 2));
/// assert_eq!(TICK.scale(), 2);
/// assert!(TICK.is_positive());
/// assert_eq!(
///   Price::from_parts(1_000_000_000_000_000_000, 0).err(),
///   Some(DynamicDecimalError::OutOfRange)
/// );
///
/// // Compact 96-bit 3x32-bit array storage holds up to 28 digits.
/// type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
/// let compact = Compact28::from_parts(Int::<U96, [u32; 3]>::from_limbs([123, 0, 0]), 2)?;
/// assert_eq!(compact.scale(), 2);
/// assert_eq!(DynamicDecimal::<U308, u1024>::DIGITS, 308);
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// Invalid type arguments and direct field construction are rejected at compile time:
///
/// ```compile_fail
/// use karat::{DynamicDecimal, typenum::U0};
///
/// let _ = DynamicDecimal::<U0, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal,
///   typenum::{B0, B1, UInt, UTerm},
/// };
///
/// type NonCanonicalOne = UInt<UInt<UTerm, B0>, B1>;
/// let _ = DynamicDecimal::<NonCanonicalOne, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U29, U96},
/// };
///
/// let _ = DynamicDecimal::<U29, Int<U96, [u32; 3]>>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{DynamicDecimal, i1024, typenum::U308};
///
/// let _ = DynamicDecimal::<U308, i1024>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U28, U95},
/// };
///
/// let _ = DynamicDecimal::<U28, Int<U95, [u32; 3]>>::ZERO;
/// ```
///
/// ```compile_fail
/// use core::marker::PhantomData;
/// use karat::{DynamicDecimal, typenum::U18};
///
/// let _ = DynamicDecimal::<U18, i64> {
///   coefficient: 0,
///   scale: 0,
///   digits: PhantomData,
/// };
/// ```
#[repr(C)]
pub struct DynamicDecimal<Digits = typenum::U38, Repr = <Digits as DigitCount>::Signed> {
  coefficient: Repr,
  scale: i32,
  digits: PhantomData<Digits>,
}

impl<D, R> DynamicDecimal<D, R> {
  /// Constructs a value from parts whose capacity and sign invariants have already been proved.
  #[inline]
  const fn from_valid_parts(coefficient: R, scale: i32) -> Self {
    Self {
      coefficient,
      scale,
      digits: PhantomData,
    }
  }

  /// Borrows the unscaled integer coefficient.
  #[must_use]
  #[inline]
  pub const fn as_repr(&self) -> &R {
    &self.coefficient
  }

  /// Borrows the unscaled integer coefficient and copies the scale.
  #[must_use]
  #[inline]
  pub const fn as_parts(&self) -> (&R, i32) {
    (&self.coefficient, self.scale)
  }

  /// Returns the signed decimal scale `s`, where the value is `coefficient * 10^(-s)`.
  #[must_use]
  #[inline]
  pub const fn scale(&self) -> i32 {
    self.scale
  }
}

impl<D, R> Clone for DynamicDecimal<D, R>
where
  R: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      coefficient: self.coefficient.clone(),
      scale: self.scale,
      digits: PhantomData,
    }
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.coefficient.clone_from(&source.coefficient);
    self.scale = source.scale;
  }
}

impl<D, R> Copy for DynamicDecimal<D, R> where R: Copy {}

#[cfg(feature = "zeroize")]
impl<D, R> DynamicDecimal<D, R>
where
  R: ::zeroize::Zeroize,
{
  /// Zeroes the coefficient and scale in place.
  #[inline]
  pub(crate) fn zeroize_parts(&mut self) {
    ::zeroize::Zeroize::zeroize(&mut self.coefficient);
    ::zeroize::Zeroize::zeroize(&mut self.scale);
  }
}
