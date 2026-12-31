//! Static rounding-policy wrapper [`Rounded<D, P>`](Rounded).
//!
//! [`Rounded<D, P>`](Rounded) wraps a [`Decimal`] or [`Scaled`] decimal with a type-level
//! [`RoundingPolicy`] `P` so that `*`, `/`, `*=`, `/=`, `Product`, and (under the `maths` feature)
//! mode-free mathematical methods apply `P::MODE` without passing a [`RoundingMode`] at each call
//! site.

use core::{
  borrow::{Borrow, BorrowMut},
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
  iter::{Product, Sum},
  marker::PhantomData,
  ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Rem, RemAssign, Sub, SubAssign},
  str::FromStr,
};

use super::{
  Decimal, DecimalOne, DivideError, FixedDecimal, Scaled, SignedFixedDecimal, ops::overflow,
};
#[cfg(feature = "maths")]
use super::{DecimalMaths, MathsError};
use crate::{
  int::unsigned::b64,
  layout::{InlineCore, Layout, MutableStorage, Storage, Token},
  rounding::{RoundingMode, RoundingPolicy},
};

/// A decimal wrapped with a static type-level rounding policy `P`.
///
/// Bare [`Decimal`] and [`Scaled`] values intentionally omit `*`, `/`, and `%` operators because
/// nothing rounds silently. `Rounded<D, P>` opts into closed rounding arithmetic under the
/// [`RoundingPolicy`] `P` (one of [`Up`](crate::Up), [`Down`](crate::Down),
/// [`Ceiling`](crate::Ceiling), [`Floor`](crate::Floor), [`HalfUp`](crate::HalfUp),
/// [`HalfDown`](crate::HalfDown), [`HalfEven`](crate::HalfEven), or [`Up05`](crate::Up05)).
///
/// # Representation and invariants
///
/// - `Rounded<D, P>` is `#[repr(transparent)]` over `D` with a zero-sized `PhantomData<fn() -> P>`
///   marker, so it has the exact size, alignment, and ABI of `D`, and adds no validity invariant
///   beyond `D`.
/// - [`PartialEq`], [`Eq`], [`PartialOrd`], [`Ord`], and [`Hash`] delegate directly to `D`,
///   upholding the [`Borrow<D>`] contract.
/// - `Rounded<D, P>` intentionally does **not** implement `Deref<Target = D>`: dereferencing to
///   `D` would let method calls silently leave the policy wrapper and collide with wrapper methods.
///   Use [`as_inner`](Self::as_inner), [`as_inner_mut`](Self::as_inner_mut),
///   [`into_inner`](Self::into_inner), [`Borrow`], or [`AsRef`] instead.
///
/// # Operators
///
/// Over [`Decimal<I, F, R>`](Decimal) and [`Scaled<Decimal<I, F, R>>`](Scaled) for every storage
/// (inline and heap, across all 1–308 digits):
///
/// - `+`, `-`, `+=`, `-=`, unary `-` (for signed storages), and [`Sum`] are exact and panic on
///   overflow in every build, whatever `overflow-checks` is.
/// - `*` and `*=` round the exact product once to `Fraction` digits under `P::MODE` and panic on
///   overflow.
/// - `/` and `/=` round the exact quotient once to `Fraction` digits under `P::MODE` and panic on
///   a zero divisor or overflow.
/// - `%` and `%=` compute the exact truncated remainder (same sign as the dividend) and panic on a
///   zero divisor.
/// - [`Product`] starts from one and multiplies step by step under `P::MODE`.
/// - With the `maths` feature, `checked_powu` and `try_powu` round the exact power once under
///   `P::MODE`, and so does the trait `Pow<u32>` of `num-traits`, with that feature too. The free
///   functions `num_traits::pow` and `num_traits::checked_pow` multiply `Rounded` values and so
///   round at each step, as [`Product`] does, and each squaring doubles the error before it: with
///   two fraction digits and `HalfEven`, `1.06^120` is `1088.19`, and `778.35` by steps.
/// - Non-panicking [`checked_add`](Self::checked_add), [`checked_sub`](Self::checked_sub),
///   [`checked_mul`](Self::checked_mul), [`checked_div`](Self::checked_div), and
///   [`checked_rem`](Self::checked_rem) return `None` on overflow or division by zero without
///   allocating on heap storages.
///
/// Binary operators are implemented for all four value/reference combinations — `(R, R)`,
/// `(R, &R)`, `(&R, R)`, and `(&R, &R)` — and compound assignments for `Self`, `&Self`, the
/// unwrapped decimal `D`, and `&D` over every [`MutableStorage`].
///
/// ```
/// use karat::{
///   Decimal, HalfEven, Rounded, dec,
///   typenum::{U2, U10},
/// };
///
/// type Cents = Rounded<Decimal<U10, U2>, HalfEven>;
///
/// let a = Cents::new(dec!(1.25));
/// let b = Cents::new(dec!(2.50));
/// assert_eq!((a * b).to_string(), "3.12");
/// assert_eq!((b / a).to_string(), "2");
/// assert_eq!(a.checked_div(&Cents::new(dec!(0))), None);
/// ```
#[cfg_attr(
  feature = "zerocopy",
  derive(
    zerocopy::Immutable,
    zerocopy::IntoBytes,
    zerocopy::KnownLayout,
    zerocopy::Unaligned
  )
)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Numeric)
)]
#[repr(transparent)]
pub struct Rounded<D, P> {
  inner: D,
  _policy: PhantomData<fn() -> P>,
}

impl<D, P> Rounded<D, P> {
  /// Wraps `inner` with the rounding policy `P`.
  #[must_use]
  #[inline]
  pub const fn new(inner: D) -> Self {
    Self {
      inner,
      _policy: PhantomData,
    }
  }

  /// Returns a shared reference to the wrapped value.
  #[must_use]
  #[inline]
  pub const fn as_inner(&self) -> &D {
    &self.inner
  }

  /// Returns a mutable reference to the wrapped value.
  #[must_use]
  #[inline]
  pub const fn as_inner_mut(&mut self) -> &mut D {
    &mut self.inner
  }
}

// Ordinary `fn`: stable Rust rejects moving a field out of a generic value in a `const fn`
// (E0493) when the generic type may have a destructor.
impl<D, P> Rounded<D, P> {
  /// Consumes the wrapper and returns the inner value.
  #[must_use]
  #[inline]
  pub fn into_inner(self) -> D {
    self.inner
  }
}

impl<D, P: RoundingPolicy> Rounded<D, P> {
  /// Returns the [`RoundingMode`] fixed by the policy `P`.
  #[must_use]
  #[inline]
  pub const fn mode() -> RoundingMode {
    P::MODE
  }
}

impl<D: Clone, P> Clone for Rounded<D, P> {
  #[inline]
  fn clone(&self) -> Self {
    Self::new(self.inner.clone())
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.inner.clone_from(&source.inner);
  }
}

impl<D: Copy, P> Copy for Rounded<D, P> {}

impl<D: Default, P> Default for Rounded<D, P> {
  #[inline]
  fn default() -> Self {
    Self::new(D::default())
  }
}

impl<D: PartialEq, P> PartialEq for Rounded<D, P> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    self.inner == other.inner
  }
}

impl<D: Eq, P> Eq for Rounded<D, P> {}

impl<D: PartialOrd, P> PartialOrd for Rounded<D, P> {
  #[inline]
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    self.inner.partial_cmp(&other.inner)
  }
}

impl<D: Ord, P> Ord for Rounded<D, P> {
  #[inline]
  fn cmp(&self, other: &Self) -> Ordering {
    self.inner.cmp(&other.inner)
  }
}

impl<D: Hash, P> Hash for Rounded<D, P> {
  #[inline]
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.inner.hash(state);
  }
}

impl<D: fmt::Display, P> fmt::Display for Rounded<D, P> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.inner, f)
  }
}

impl<D: fmt::Debug, P> fmt::Debug for Rounded<D, P> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(&self.inner, f)
  }
}

impl<D: fmt::LowerExp, P> fmt::LowerExp for Rounded<D, P> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::LowerExp::fmt(&self.inner, f)
  }
}

impl<D: fmt::UpperExp, P> fmt::UpperExp for Rounded<D, P> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::UpperExp::fmt(&self.inner, f)
  }
}

impl<D: FromStr, P> FromStr for Rounded<D, P> {
  type Err = D::Err;

  #[inline]
  fn from_str(s: &str) -> Result<Self, Self::Err> {
    D::from_str(s).map(Self::new)
  }
}

impl<D, P> From<D> for Rounded<D, P> {
  #[inline]
  fn from(value: D) -> Self {
    Self::new(value)
  }
}

impl<I, F, R, P> From<Rounded<Decimal<I, F, R>, P>> for Decimal<I, F, R> {
  #[inline]
  fn from(value: Rounded<Self, P>) -> Self {
    value.inner
  }
}

impl<D, P> From<Rounded<Scaled<D>, P>> for Scaled<D> {
  #[inline]
  fn from(value: Rounded<Self, P>) -> Self {
    value.inner
  }
}

impl<D, P> Borrow<D> for Rounded<D, P> {
  #[inline]
  fn borrow(&self) -> &D {
    &self.inner
  }
}

impl<D, P> BorrowMut<D> for Rounded<D, P> {
  #[inline]
  fn borrow_mut(&mut self) -> &mut D {
    &mut self.inner
  }
}

impl<D, P> AsRef<D> for Rounded<D, P> {
  #[inline]
  fn as_ref(&self) -> &D {
    &self.inner
  }
}

impl<D, P> AsMut<D> for Rounded<D, P> {
  #[inline]
  fn as_mut(&mut self) -> &mut D {
    &mut self.inner
  }
}

#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<D: serde_core::Serialize, P> serde_core::Serialize for Rounded<D, P> {
  #[inline]
  fn serialize<S: serde_core::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    self.inner.serialize(serializer)
  }
}

#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
impl<'de, D: serde_core::Deserialize<'de>, P> serde_core::Deserialize<'de> for Rounded<D, P> {
  #[inline]
  fn deserialize<De: serde_core::Deserializer<'de>>(deserializer: De) -> Result<Self, De::Error> {
    D::deserialize(deserializer).map(Self::new)
  }
}

/// The sign and the magnitude of a coefficient, in 16 limbs, which hold every one: it is at most
/// `10^308 - 1`, below `2^1024`.
#[cfg(any(
  feature = "maths",
  feature = "diesel-postgres",
  feature = "postgres-types",
  feature = "sqlx-postgres"
))]
pub(crate) fn extract_coeff_mag_sign<C: InlineCore>(coeff: C) -> (bool, [u64; 16]) {
  (
    coeff.is_negative(Token::new()),
    coeff.magnitude(Token::new()),
  )
}

/// The sign and the magnitude of the coefficient of a [`Decimal`], without allocating.
#[cfg(feature = "maths")]
pub(super) fn extract_mag_sign<I, F, R>(d: &Decimal<I, F, R>) -> (bool, [u64; 16])
where
  R: Storage,
{
  extract_coeff_mag_sign(d.repr.twin(Token::new()))
}

/// [`from_magnitude`] for the 16 limbs in which the maths functions hold a coefficient.
#[cfg(feature = "maths")]
pub(super) fn from_mag_sign_inline<I, F, R>(
  neg: bool,
  mag: &[u64; 16],
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  from_magnitude::<I, F, R, 16>(neg, mag)
}

/// Exact 1024x1024 -> 2048-bit unsigned schoolbook multiplication with zero extra scratch.
#[cfg(feature = "maths")]
pub(super) fn mul_wide_16(a: &[u64; 16], b: &[u64; 16]) -> [u64; 32] {
  let mut la = 16;
  while la > 0 && a[la - 1] == 0 {
    la -= 1;
  }
  let mut lb = 16;
  while lb > 0 && b[lb - 1] == 0 {
    lb -= 1;
  }
  let mut prod = [0u64; 32];
  for i in 0..la {
    let ai = a[i] as u128;
    if ai == 0 {
      continue;
    }
    let mut carry = 0u128;
    for j in 0..lb {
      let sum = ai * (b[j] as u128) + (prod[i + j] as u128) + carry;
      prod[i + j] = sum as u64;
      carry = sum >> 64;
    }
    prod[i + lb] = carry as u64;
  }
  prod
}

/// The coefficient of the magnitude `magnitude`, negated if `negative`, or `None` if it is outside
/// the range of `Decimal<I, F, R>`, as every negative value but zero is for an unsigned storage.
pub(super) fn from_magnitude<I, F, R, const M: usize>(
  negative: bool,
  magnitude: &[u64; M],
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let coeff = R::Inline::checked_read_limbs(magnitude, false, Token::new())?;
  if !coeff.within_layout::<(I, F), R>(Token::new()) {
    return None;
  }
  let coeff = if negative {
    coeff.checked_neg(Token::new())?
  } else {
    coeff
  };
  Some(Decimal::from_coeff(coeff))
}

/// The most fraction digits whose power of ten a 64-bit limb holds.
const LIMB_DIGITS: u32 = u64::MAX.ilog10();

/// The fewest 64-bit limbs that hold every magnitude of `digits` decimal digits, up to the 616 of
/// the product of two coefficients of 308.
const fn limbs_of_digits(digits: u32) -> usize {
  b64::significant_limbs(&b64::max_magnitude::<32>(digits))
}

/// Calls `$function::<I, F, R, M>` for the `M` of [`limbs_of_digits`], the narrowest intermediate
/// that holds `$digits` digits. The digits are constants of the type, and so is the choice: a build
/// compiles the one call that the type takes. Stable Rust computes no constant argument from a
/// generic type, so the calls are written out.
macro_rules! in_limbs_of {
  (
    @match $digits:expr, $function:ident::<$I:ident, $F:ident, $R:ident>$args:tt;
    $($limbs:literal)+
  ) => {
    match const { limbs_of_digits($digits) } {
      $($limbs => $function::<$I, $F, $R, $limbs>$args,)+
      _ => unreachable!("32 limbs hold 616 digits"),
    }
  };
  ($digits:expr, $function:ident::<$I:ident, $F:ident, $R:ident>$args:tt) => {
    in_limbs_of!(
      @match $digits, $function::<$I, $F, $R>$args;
      1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32
    )
  };
}

/// The quotient of a division by `divisor`, given with its remainder, or one more where `mode`
/// rounds the magnitude of a quotient, negative if `negative`, away from zero.
fn round_quotient<const M: usize>(
  (quotient, remainder): ([u64; M], [u64; M]),
  divisor: &[u64; M],
  negative: bool,
  mode: RoundingMode,
) -> [u64; M] {
  if b64::rounds_away(&quotient, &remainder, divisor, negative, mode) {
    // Rounding away needs a remainder, so the divisor is at least 2 and the quotient at most half
    // of the dividend: one more does not overflow.
    b64::overflowing_add(&quotient, &b64::one()).0
  } else {
    quotient
  }
}

/// `lhs * rhs` in units of the last digit, `lhs * rhs / power` for the coefficients, rounded once
/// under `mode`, in `M` limbs, which hold the exact product. `power` is `10^FRACTION`.
#[inline]
fn mul_round_in<I, F, R, const M: usize>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  power: &[u64; 16],
  mode: RoundingMode,
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let negative = lhs.is_negative(Token::new()) != rhs.is_negative(Token::new());
  let product: [u64; M] = b64::mul(&lhs.magnitude(Token::new()), &rhs.magnitude(Token::new()));
  let divisor: [u64; M] = b64::resize(power);
  // A power of ten that a limb holds divides by its reciprocal, which is a constant.
  let division = if Decimal::<I, F, R>::FRACTION <= LIMB_DIGITS {
    b64::div_rem_pow10(&product, Decimal::<I, F, R>::FRACTION)
  } else {
    b64::div_rem(&product, &divisor)
  };
  from_magnitude::<I, F, R, M>(
    negative,
    &round_quotient(division, &divisor, negative, mode),
  )
}

/// Computes `lhs * rhs` rounded once under `mode` to the type `Decimal<I, F, R>`, returning the
/// inline coefficient or `None` on overflow.
pub(crate) fn mul_round_coeff<I, F, R>(
  lhs: R::Inline,
  rhs: R::Inline,
  mode: RoundingMode,
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let power: [u64; 16] = const { b64::pow10(Decimal::<I, F, R>::FRACTION) };
  // The magnitudes are below `10^DIGITS`, so their product is below `10^(2 * DIGITS)`, as the power
  // of ten is, which is at most `10^DIGITS`.
  in_limbs_of!(
    2 * Decimal::<I, F, R>::DIGITS,
    mul_round_in::<I, F, R>(&lhs, &rhs, &power, mode)
  )
}

/// `lhs / rhs` in units of the last digit, `lhs * power / rhs` for the coefficients, rounded once
/// under `mode`, in `M` limbs, which hold the scaled dividend and the divisor. `power` is
/// `10^FRACTION`, and `rhs` is not zero.
#[inline]
fn div_round_in<I, F, R, const M: usize>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  power: &[u64; 16],
  mode: RoundingMode,
) -> Option<Decimal<I, F, R::Inline>>
where
  R: Storage,
  (I, F): Layout<R>,
{
  let negative = lhs.is_negative(Token::new()) != rhs.is_negative(Token::new());
  let dividend: [u64; M] = b64::mul(&lhs.magnitude(Token::new()), &b64::resize(power));
  let divisor: [u64; M] = rhs.magnitude(Token::new());
  let division = b64::div_rem(&dividend, &divisor);
  from_magnitude::<I, F, R, M>(
    negative,
    &round_quotient(division, &divisor, negative, mode),
  )
}

/// Computes `lhs / rhs` rounded once under `mode` to the type `Decimal<I, F, R>`, returning the
/// inline coefficient or [`DivideError`].
pub(super) fn div_round_coeff<I, F, R>(
  lhs: R::Inline,
  rhs: R::Inline,
  mode: RoundingMode,
) -> Result<Decimal<I, F, R::Inline>, DivideError>
where
  R: Storage,
  (I, F): Layout<R>,
{
  if rhs.is_zero(Token::new()) {
    return Err(DivideError::DivisionByZero);
  }
  let power: [u64; 16] = const { b64::pow10(Decimal::<I, F, R>::FRACTION) };
  // The magnitude of the dividend times the power of ten is below `10^(DIGITS + FRACTION)`, and the
  // magnitude of the divisor below `10^DIGITS`.
  in_limbs_of!(
    Decimal::<I, F, R>::DIGITS + Decimal::<I, F, R>::FRACTION,
    div_round_in::<I, F, R>(&lhs, &rhs, &power, mode)
  )
  .ok_or(DivideError::OutOfRange)
}

#[inline]
pub(crate) fn decimal_fraction_scale<I, F, R>() -> u16
where
  (I, F): Layout<R>,
{
  u16::try_from(Decimal::<I, F, R>::FRACTION).unwrap_or(u16::MAX)
}

// ============================================================================
// Checked arithmetic on `Rounded<Decimal<I, F, R>, P>`
// ============================================================================

impl<I, F, R, P> Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  /// Adds two values, returning `None` if the sum is outside the range of the type.
  #[must_use]
  #[inline]
  pub fn checked_add(&self, rhs: &Self) -> Option<Self> {
    let sum = FixedDecimal::checked_add(&self.inner.to_inline(), &rhs.inner.to_inline())?;
    Some(Self::new(Decimal::from_inline(sum)))
  }

  /// Subtracts `rhs` from `self`, returning `None` if the difference is outside the range of the
  /// type.
  #[must_use]
  #[inline]
  pub fn checked_sub(&self, rhs: &Self) -> Option<Self> {
    let diff = FixedDecimal::checked_sub(&self.inner.to_inline(), &rhs.inner.to_inline())?;
    Some(Self::new(Decimal::from_inline(diff)))
  }

  /// Returns the exact remainder of `self` divided by `rhs`, or `None` if `rhs` is zero.
  #[must_use]
  #[inline]
  pub fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    let rem = FixedDecimal::checked_rem(&self.inner.to_inline(), &rhs.inner.to_inline())?;
    Some(Self::new(Decimal::from_inline(rem)))
  }
}

impl<I, F, R, P> Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  /// Multiplies two values, rounding the exact product once under `P::MODE`, or returns `None` if
  /// the rounded product is outside the range of the type.
  #[must_use]
  #[inline]
  pub fn checked_mul(&self, rhs: &Self) -> Option<Self> {
    let prod = mul_round_coeff::<I, F, R>(
      self.inner.repr.twin(Token::new()),
      rhs.inner.repr.twin(Token::new()),
      P::MODE,
    )?;
    Some(Self::new(Decimal::from_inline(prod)))
  }

  /// Divides `self` by `rhs`, rounding the exact quotient once under `P::MODE`, or returns `None`
  /// if `rhs` is zero or the rounded quotient is outside the range of the type.
  #[must_use]
  #[inline]
  pub fn checked_div(&self, rhs: &Self) -> Option<Self> {
    let quot = div_round_coeff::<I, F, R>(
      self.inner.repr.twin(Token::new()),
      rhs.inner.repr.twin(Token::new()),
      P::MODE,
    )
    .ok()?;
    Some(Self::new(Decimal::from_inline(quot)))
  }
}

// ============================================================================
// Checked arithmetic on `Rounded<Scaled<Decimal<I, F, R>>, P>`
// ============================================================================

impl<I, F, R, P> Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  /// Adds two values, returning `None` if the sum is outside the range of the decimal. The sum
  /// takes the larger of the two scales.
  #[must_use]
  #[inline]
  pub fn checked_add(&self, rhs: &Self) -> Option<Self> {
    let sum = FixedDecimal::checked_add(
      &self.inner.value().to_inline(),
      &rhs.inner.value().to_inline(),
    )?;
    let scale = self.inner.scale().max(rhs.inner.scale());
    Some(Self::new(Scaled::new(Decimal::from_inline(sum), scale)))
  }

  /// Subtracts `rhs` from `self`, returning `None` if the difference is outside the range of the
  /// decimal. The difference takes the larger of the two scales.
  #[must_use]
  #[inline]
  pub fn checked_sub(&self, rhs: &Self) -> Option<Self> {
    let diff = FixedDecimal::checked_sub(
      &self.inner.value().to_inline(),
      &rhs.inner.value().to_inline(),
    )?;
    let scale = self.inner.scale().max(rhs.inner.scale());
    Some(Self::new(Scaled::new(Decimal::from_inline(diff), scale)))
  }

  /// Returns the exact remainder of `self` divided by `rhs`, or `None` if `rhs` is zero. The
  /// remainder takes the larger of the two scales.
  #[must_use]
  #[inline]
  pub fn checked_rem(&self, rhs: &Self) -> Option<Self> {
    let rem = FixedDecimal::checked_rem(
      &self.inner.value().to_inline(),
      &rhs.inner.value().to_inline(),
    )?;
    let scale = self.inner.scale().max(rhs.inner.scale());
    Some(Self::new(Scaled::new(Decimal::from_inline(rem), scale)))
  }
}

impl<I, F, R, P> Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  P: RoundingPolicy,
{
  /// Multiplies two values, rounding once under `P::MODE`, or returns `None` on overflow. The
  /// result takes the fraction digits of the decimal as its scale.
  #[must_use]
  #[inline]
  pub fn checked_mul(&self, rhs: &Self) -> Option<Self> {
    let prod = mul_round_coeff::<I, F, R>(
      self.inner.value().repr.twin(Token::new()),
      rhs.inner.value().repr.twin(Token::new()),
      P::MODE,
    )?;
    let scale = decimal_fraction_scale::<I, F, R>();
    Some(Self::new(Scaled::new(Decimal::from_inline(prod), scale)))
  }

  /// Divides `self` by `rhs`, rounding once under `P::MODE`, or returns `None` on division by zero
  /// or overflow. The result takes the fraction digits of the decimal as its scale.
  #[must_use]
  #[inline]
  pub fn checked_div(&self, rhs: &Self) -> Option<Self> {
    let quot = div_round_coeff::<I, F, R>(
      self.inner.value().repr.twin(Token::new()),
      rhs.inner.value().repr.twin(Token::new()),
      P::MODE,
    )
    .ok()?;
    let scale = decimal_fraction_scale::<I, F, R>();
    Some(Self::new(Scaled::new(Decimal::from_inline(quot), scale)))
  }
}

// ============================================================================
// Operators on `Rounded<Decimal<I, F, R>, P>` and `Rounded<Scaled<Decimal<I, F, R>>, P>`
// ============================================================================

/// Generates binary operators in all four `(R, R)`, `(R, &R)`, `(&R, R)`, `(&R, &R)` combinations
/// and compound assignment operators in all four `R`, `&R`, `D`, `&D` combinations for both
/// `Rounded<Decimal<I, F, R>, P>` and `Rounded<Scaled<Decimal<I, F, R>>, P>`.
macro_rules! rounded_binary_op {
  (
    op: $op:ident::$method:ident,
    assign: $assign:ident::$assign_method:ident,
    scale: $scale_kind:ident,
    bounds: [$($extra_bound:tt)*],
    compute: |$a:ident, $b:ident| $body:expr
  ) => {
    // --- Decimal ---
    impl<I, F, R, P> $op for Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $method(mut self, rhs: Self) -> Self {
        let $a = self.inner.to_inline();
        let $b = rhs.inner.to_inline();
        let res = $body;
        self.inner.repr.set_twin(res.repr, Token::new());
        self
      }
    }

    impl<I, F, R, P> $op<&Self> for Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $method(mut self, rhs: &Self) -> Self {
        let $a = self.inner.to_inline();
        let $b = rhs.inner.to_inline();
        let res = $body;
        self.inner.repr.set_twin(res.repr, Token::new());
        self
      }
    }

    impl<I, F, R, P> $op<Rounded<Decimal<I, F, R>, P>> for &Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Rounded<Decimal<I, F, R>, P>;

      #[inline]
      #[track_caller]
      fn $method(self, mut rhs: Rounded<Decimal<I, F, R>, P>) -> Self::Output {
        let $a = self.inner.to_inline();
        let $b = rhs.inner.to_inline();
        let res = $body;
        rhs.inner.repr.set_twin(res.repr, Token::new());
        rhs
      }
    }

    impl<I, F, R, P> $op<&Rounded<Decimal<I, F, R>, P>> for &Rounded<Decimal<I, F, R>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Rounded<Decimal<I, F, R>, P>;

      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Rounded<Decimal<I, F, R>, P>) -> Self::Output {
        let $a = self.inner.to_inline();
        let $b = rhs.inner.to_inline();
        let res = $body;
        Rounded::new(Decimal::from_inline(res))
      }
    }

    impl<I, F, R, P> $assign<&Decimal<I, F, R>> for Rounded<Decimal<I, F, R>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Decimal<I, F, R>) {
        let $a = self.inner.to_inline();
        let $b = rhs.to_inline();
        let res = $body;
        self.inner.repr.set_twin(res.repr, Token::new());
      }
    }

    impl<I, F, R, P> $assign<Decimal<I, F, R>> for Rounded<Decimal<I, F, R>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Decimal<I, F, R>) {
        <Self as $assign<&Decimal<I, F, R>>>::$assign_method(self, &rhs);
      }
    }

    impl<I, F, R, P> $assign<&Self> for Rounded<Decimal<I, F, R>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        <Self as $assign<&Decimal<I, F, R>>>::$assign_method(self, &rhs.inner);
      }
    }

    impl<I, F, R, P> $assign for Rounded<Decimal<I, F, R>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        <Self as $assign<&Decimal<I, F, R>>>::$assign_method(self, &rhs.inner);
      }
    }

    // --- Scaled<Decimal> ---
    impl<I, F, R, P> $op for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $method(mut self, rhs: Self) -> Self {
        let $a = self.inner.value().to_inline();
        let $b = rhs.inner.value().to_inline();
        let res = $body;
        let scale = rounded_binary_op!(
          @scale $scale_kind, I, F, R, self.inner.scale(), rhs.inner.scale()
        );
        self.inner.value_mut().repr.set_twin(res.repr, Token::new());
        self.inner.set_scale(scale);
        self
      }
    }

    impl<I, F, R, P> $op<&Self> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Self;

      #[inline]
      #[track_caller]
      fn $method(mut self, rhs: &Self) -> Self {
        let $a = self.inner.value().to_inline();
        let $b = rhs.inner.value().to_inline();
        let res = $body;
        let scale = rounded_binary_op!(
          @scale $scale_kind, I, F, R, self.inner.scale(), rhs.inner.scale()
        );
        self.inner.value_mut().repr.set_twin(res.repr, Token::new());
        self.inner.set_scale(scale);
        self
      }
    }

    impl<I, F, R, P> $op<Rounded<Scaled<Decimal<I, F, R>>, P>>
      for &Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

      #[inline]
      #[track_caller]
      fn $method(self, mut rhs: Rounded<Scaled<Decimal<I, F, R>>, P>) -> Self::Output {
        let $a = self.inner.value().to_inline();
        let $b = rhs.inner.value().to_inline();
        let res = $body;
        let scale = rounded_binary_op!(
          @scale $scale_kind, I, F, R, self.inner.scale(), rhs.inner.scale()
        );
        rhs.inner.value_mut().repr.set_twin(res.repr, Token::new());
        rhs.inner.set_scale(scale);
        rhs
      }
    }

    impl<I, F, R, P> $op<&Rounded<Scaled<Decimal<I, F, R>>, P>>
      for &Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: Storage,
      $($extra_bound)*
    {
      type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

      #[inline]
      #[track_caller]
      fn $method(self, rhs: &Rounded<Scaled<Decimal<I, F, R>>, P>) -> Self::Output {
        let $a = self.inner.value().to_inline();
        let $b = rhs.inner.value().to_inline();
        let res = $body;
        let scale = rounded_binary_op!(
          @scale $scale_kind, I, F, R, self.inner.scale(), rhs.inner.scale()
        );
        Rounded::new(Scaled::new(Decimal::from_inline(res), scale))
      }
    }

    impl<I, F, R, P> $assign<&Scaled<Decimal<I, F, R>>> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Scaled<Decimal<I, F, R>>) {
        let $a = self.inner.value().to_inline();
        let $b = rhs.value().to_inline();
        let res = $body;
        let scale = rounded_binary_op!(
          @scale $scale_kind, I, F, R, self.inner.scale(), rhs.scale()
        );
        self.inner.value_mut().repr.set_twin(res.repr, Token::new());
        self.inner.set_scale(scale);
      }
    }

    impl<I, F, R, P> $assign<Scaled<Decimal<I, F, R>>> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Scaled<Decimal<I, F, R>>) {
        <Self as $assign<&Scaled<Decimal<I, F, R>>>>::$assign_method(self, &rhs);
      }
    }

    impl<I, F, R, P> $assign<&Self> for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: &Self) {
        <Self as $assign<&Scaled<Decimal<I, F, R>>>>::$assign_method(self, &rhs.inner);
      }
    }

    impl<I, F, R, P> $assign for Rounded<Scaled<Decimal<I, F, R>>, P>
    where
      R: MutableStorage,
      $($extra_bound)*
    {
      #[inline]
      #[track_caller]
      fn $assign_method(&mut self, rhs: Self) {
        <Self as $assign<&Scaled<Decimal<I, F, R>>>>::$assign_method(self, &rhs.inner);
      }
    }
  };
  (@scale max, $I:ident, $F:ident, $R:ident, $sa:expr, $sb:expr) => {
    $sa.max($sb)
  };
  (@scale frac, $I:ident, $F:ident, $R:ident, $_sa:expr, $_sb:expr) => {
    decimal_fraction_scale::<$I, $F, $R>()
  };
}

rounded_binary_op!(
  op: Add::add,
  assign: AddAssign::add_assign,
  scale: max,
  bounds: [Decimal<I, F, R::Inline>: FixedDecimal,],
  compute: |a, b| match FixedDecimal::checked_add(&a, &b) {
    Some(sum) => sum,
    None => overflow::add(),
  }
);

rounded_binary_op!(
  op: Sub::sub,
  assign: SubAssign::sub_assign,
  scale: max,
  bounds: [Decimal<I, F, R::Inline>: FixedDecimal,],
  compute: |a, b| match FixedDecimal::checked_sub(&a, &b) {
    Some(diff) => diff,
    None => overflow::sub(),
  }
);

rounded_binary_op!(
  op: Mul::mul,
  assign: MulAssign::mul_assign,
  scale: frac,
  bounds: [(I, F): Layout<R>, P: RoundingPolicy,],
  compute: |a, b| match mul_round_coeff::<I, F, R>(a.repr, b.repr, P::MODE) {
    Some(prod) => prod,
    None => overflow::mul(),
  }
);

rounded_binary_op!(
  op: Div::div,
  assign: DivAssign::div_assign,
  scale: frac,
  bounds: [(I, F): Layout<R>, P: RoundingPolicy,],
  compute: |a, b| match div_round_coeff::<I, F, R>(a.repr, b.repr, P::MODE) {
    Ok(quot) => quot,
    Err(DivideError::DivisionByZero) => overflow::div_by_zero(),
    Err(DivideError::OutOfRange) => overflow::div(),
  }
);

rounded_binary_op!(
  op: Rem::rem,
  assign: RemAssign::rem_assign,
  scale: max,
  bounds: [Decimal<I, F, R::Inline>: FixedDecimal,],
  compute: |a, b| match FixedDecimal::checked_rem(&a, &b) {
    Some(rem) => rem,
    None => overflow::rem_by_zero(),
  }
);

// ============================================================================
// Unary negation (`Neg`) on signed storages
// ============================================================================

impl<I, F, R, P> Neg for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: SignedFixedDecimal,
{
  type Output = Self;

  #[inline]
  fn neg(mut self) -> Self {
    let negated = SignedFixedDecimal::neg(&self.inner.to_inline());
    self.inner.repr.set_twin(negated.repr, Token::new());
    self
  }
}

impl<I, F, R, P> Neg for &Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: SignedFixedDecimal,
{
  type Output = Rounded<Decimal<I, F, R>, P>;

  #[inline]
  fn neg(self) -> Self::Output {
    let negated = SignedFixedDecimal::neg(&self.inner.to_inline());
    Rounded::new(Decimal::from_inline(negated))
  }
}

impl<I, F, R, P> Neg for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: SignedFixedDecimal,
{
  type Output = Self;

  #[inline]
  fn neg(mut self) -> Self {
    let negated = SignedFixedDecimal::neg(&self.inner.value().to_inline());
    self
      .inner
      .value_mut()
      .repr
      .set_twin(negated.repr, Token::new());
    self
  }
}

impl<I, F, R, P> Neg for &Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: SignedFixedDecimal,
{
  type Output = Rounded<Scaled<Decimal<I, F, R>>, P>;

  #[inline]
  fn neg(self) -> Self::Output {
    let negated = SignedFixedDecimal::neg(&self.inner.value().to_inline());
    Rounded::new(Scaled::new(
      Decimal::from_inline(negated),
      self.inner.scale(),
    ))
  }
}

// ============================================================================
// `Sum` and `Product`
// ============================================================================

impl<I, F, R, P> Sum for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[track_caller]
  fn sum<T: Iterator<Item = Self>>(mut iter: T) -> Self {
    let Some(mut first) = iter.next() else {
      return Self::new(Decimal::from_inline(FixedDecimal::zero()));
    };
    let total = iter.fold(first.inner.to_inline(), |sum, value| {
      sum + value.inner.to_inline()
    });
    first.inner.repr.set_twin(total.repr, Token::new());
    first
  }
}

impl<'a, I, F, R, P> Sum<&'a Self> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[track_caller]
  fn sum<T: Iterator<Item = &'a Self>>(iter: T) -> Self {
    let zero = <Decimal<I, F, R::Inline> as FixedDecimal>::zero();
    let total = iter.fold(zero, |sum, value| sum + value.inner.to_inline());
    Self::new(Decimal::from_inline(total))
  }
}

impl<I, F, R, P> Product for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[track_caller]
  fn product<T: Iterator<Item = Self>>(mut iter: T) -> Self {
    let Some(mut first) = iter.next() else {
      return Self::new(Decimal::from_inline(DecimalOne::one()));
    };
    let mut acc = first.inner.to_inline();
    for item in iter {
      acc = match mul_round_coeff::<I, F, R>(acc.repr, item.inner.to_inline().repr, P::MODE) {
        Some(prod) => prod,
        None => overflow::mul(),
      };
    }
    first.inner.repr.set_twin(acc.repr, Token::new());
    first
  }
}

impl<'a, I, F, R, P> Product<&'a Self> for Rounded<Decimal<I, F, R>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[track_caller]
  fn product<T: Iterator<Item = &'a Self>>(mut iter: T) -> Self {
    let Some(first) = iter.next() else {
      return Self::new(Decimal::from_inline(DecimalOne::one()));
    };
    let mut acc = first.inner.to_inline();
    for item in iter {
      acc = match mul_round_coeff::<I, F, R>(acc.repr, item.inner.to_inline().repr, P::MODE) {
        Some(prod) => prod,
        None => overflow::mul(),
      };
    }
    Self::new(Decimal::from_inline(acc))
  }
}

impl<I, F, R, P> Sum for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[track_caller]
  fn sum<T: Iterator<Item = Self>>(mut iter: T) -> Self {
    let Some(mut first) = iter.next() else {
      return Self::new(Scaled::new(Decimal::from_inline(FixedDecimal::zero()), 0));
    };
    let mut scale = first.inner.scale();
    let total = iter.fold(first.inner.value().to_inline(), |sum, value| {
      scale = scale.max(value.inner.scale());
      sum + value.inner.value().to_inline()
    });
    first
      .inner
      .value_mut()
      .repr
      .set_twin(total.repr, Token::new());
    first.inner.set_scale(scale);
    first
  }
}

impl<'a, I, F, R, P> Sum<&'a Self> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  #[track_caller]
  fn sum<T: Iterator<Item = &'a Self>>(iter: T) -> Self {
    let zero = <Decimal<I, F, R::Inline> as FixedDecimal>::zero();
    let mut scale = 0u16;
    let total = iter.fold(zero, |sum, value| {
      scale = scale.max(value.inner.scale());
      sum + value.inner.value().to_inline()
    });
    Self::new(Scaled::new(Decimal::from_inline(total), scale))
  }
}

impl<I, F, R, P> Product for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[track_caller]
  fn product<T: Iterator<Item = Self>>(mut iter: T) -> Self {
    let Some(mut first) = iter.next() else {
      return Self::new(Scaled::new(Decimal::from_inline(DecimalOne::one()), 0));
    };
    let mut acc = first.inner.value().to_inline();
    for item in iter {
      acc = match mul_round_coeff::<I, F, R>(acc.repr, item.inner.value().to_inline().repr, P::MODE)
      {
        Some(prod) => prod,
        None => overflow::mul(),
      };
    }
    first
      .inner
      .value_mut()
      .repr
      .set_twin(acc.repr, Token::new());
    first.inner.set_scale(decimal_fraction_scale::<I, F, R>());
    first
  }
}

impl<'a, I, F, R, P> Product<&'a Self> for Rounded<Scaled<Decimal<I, F, R>>, P>
where
  R: Storage,
  (I, F): Layout<R>,
  Decimal<I, F, R::Inline>: DecimalOne,
  P: RoundingPolicy,
{
  #[track_caller]
  fn product<T: Iterator<Item = &'a Self>>(mut iter: T) -> Self {
    let Some(first) = iter.next() else {
      return Self::new(Scaled::new(Decimal::from_inline(DecimalOne::one()), 0));
    };
    let mut acc = first.inner.value().to_inline();
    for item in iter {
      acc = match mul_round_coeff::<I, F, R>(acc.repr, item.inner.value().to_inline().repr, P::MODE)
      {
        Some(prod) => prod,
        None => overflow::mul(),
      };
    }
    Self::new(Scaled::new(
      Decimal::from_inline(acc),
      decimal_fraction_scale::<I, F, R>(),
    ))
  }
}

// ============================================================================
// Mode-free mathematical functions under `feature = "maths"`
// ============================================================================

#[cfg(feature = "maths")]
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
impl<D, P> Rounded<D, P>
where
  D: DecimalMaths,
  P: RoundingPolicy,
{
  /// Returns the square root of `self`, rounded under `P::MODE`, or `None` on domain error or
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_sqrt(&self) -> Option<Self> {
    self.inner.checked_sqrt(P::MODE).map(Self::new)
  }

  /// Returns the square root of `self`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is negative, or [`MathsError::Overflow`] if the
  /// rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sqrt(&self) -> Result<Self, MathsError> {
    self.inner.try_sqrt(P::MODE).map(Self::new)
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `P::MODE`, or returns `None` on
  /// domain error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powi(&self, exp: i64) -> Option<Self> {
    self.inner.checked_powi(exp, P::MODE).map(Self::new)
  }

  /// Raises `self` to a signed integer power `exp`, rounded under `P::MODE`. A power with the
  /// exponent zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero and `exp < 0`, or [`MathsError::Overflow`] if
  /// the rounded result exceeds the range of `D`, as one does where `D` has no integral digits.
  #[inline]
  pub fn try_powi(&self, exp: i64) -> Result<Self, MathsError> {
    self.inner.try_powi(exp, P::MODE).map(Self::new)
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `P::MODE`, or returns `None`
  /// on overflow.
  #[must_use]
  #[inline]
  pub fn checked_powu(&self, exp: u64) -> Option<Self> {
    self.inner.checked_powu(exp, P::MODE).map(Self::new)
  }

  /// Raises `self` to an unsigned integer power `exp`, rounded under `P::MODE`. A power with the
  /// exponent zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`, as one does
  /// where `D` has no integral digits.
  #[inline]
  pub fn try_powu(&self, exp: u64) -> Result<Self, MathsError> {
    self.inner.try_powu(exp, P::MODE).map(Self::new)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `P::MODE`, or returns `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powd<E, P2>(&self, exp: &Rounded<E, P2>) -> Option<Self>
  where
    E: FixedDecimal,
  {
    self.inner.checked_powd(&exp.inner, P::MODE).map(Self::new)
  }

  /// Raises `self` to a decimal power `exp`, rounded under `P::MODE`. A power with the exponent
  /// zero is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self` is zero with negative `exp`, or negative with a
  /// non-integer `exp`; returns [`MathsError::Overflow`] if the rounded result exceeds the range of
  /// `D`, as one does where `D` has no integral digits.
  #[inline]
  pub fn try_powd<E, P2>(&self, exp: &Rounded<E, P2>) -> Result<Self, MathsError>
  where
    E: FixedDecimal,
  {
    self.inner.try_powd(&exp.inner, P::MODE).map(Self::new)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `P::MODE`, or returns `None` on
  /// non-finite exponent, domain error, or overflow.
  #[must_use]
  #[inline]
  pub fn checked_powf(&self, exp: f64) -> Option<Self> {
    self.inner.checked_powf(exp, P::MODE).map(Self::new)
  }

  /// Raises `self` to an `f64` power `exp`, rounded under `P::MODE`. A power with the exponent zero
  /// is one, `0^0` too.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::NonFiniteExponent`] if `exp` is `NaN` or infinite,
  /// [`MathsError::Domain`] on domain error, or [`MathsError::Overflow`] if the rounded result
  /// exceeds the range of `D`, as one does where `D` has no integral digits.
  #[inline]
  pub fn try_powf(&self, exp: f64) -> Result<Self, MathsError> {
    self.inner.try_powf(exp, P::MODE).map(Self::new)
  }

  /// Returns `e^self`, rounded under `P::MODE`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp(&self) -> Option<Self> {
    self.inner.checked_exp(P::MODE).map(Self::new)
  }

  /// Returns `e^self`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_exp(&self) -> Result<Self, MathsError> {
    self.inner.try_exp(P::MODE).map(Self::new)
  }

  /// Returns `e^self - 1`, rounded under `P::MODE`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_exp_m1(&self) -> Option<Self> {
    self.inner.checked_exp_m1(P::MODE).map(Self::new)
  }

  /// Returns `e^self - 1`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_exp_m1(&self) -> Result<Self, MathsError> {
    self.inner.try_exp_m1(P::MODE).map(Self::new)
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `P::MODE`, or `None` on domain error
  /// or overflow.
  #[must_use]
  #[inline]
  pub fn checked_ln(&self) -> Option<Self> {
    self.inner.checked_ln(P::MODE).map(Self::new)
  }

  /// Returns the natural logarithm `ln(self)`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_ln(&self) -> Result<Self, MathsError> {
    self.inner.try_ln(P::MODE).map(Self::new)
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `P::MODE`, or `None` on domain
  /// error or overflow.
  #[must_use]
  #[inline]
  pub fn checked_log10(&self) -> Option<Self> {
    self.inner.checked_log10(P::MODE).map(Self::new)
  }

  /// Returns the base-10 logarithm `log10(self)`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_log10(&self) -> Result<Self, MathsError> {
    self.inner.try_log10(P::MODE).map(Self::new)
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `P::MODE`, or `None` on domain error
  /// or overflow.
  #[must_use]
  #[inline]
  pub fn checked_log2(&self) -> Option<Self> {
    self.inner.checked_log2(P::MODE).map(Self::new)
  }

  /// Returns the base-2 logarithm `log2(self)`, rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Domain`] if `self <= 0`, or [`MathsError::Overflow`] if the rounded
  /// result exceeds the range of `D`.
  #[inline]
  pub fn try_log2(&self) -> Result<Self, MathsError> {
    self.inner.try_log2(P::MODE).map(Self::new)
  }

  /// Returns `sin(self)` (in radians), rounded under `P::MODE`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin(&self) -> Option<Self> {
    self.inner.checked_sin(P::MODE).map(Self::new)
  }

  /// Returns `sin(self)` (in radians), rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sin(&self) -> Result<Self, MathsError> {
    self.inner.try_sin(P::MODE).map(Self::new)
  }

  /// Returns `cos(self)` (in radians), rounded under `P::MODE`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_cos(&self) -> Option<Self> {
    self.inner.checked_cos(P::MODE).map(Self::new)
  }

  /// Returns `cos(self)` (in radians), rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_cos(&self) -> Result<Self, MathsError> {
    self.inner.try_cos(P::MODE).map(Self::new)
  }

  /// Returns `tan(self)` (in radians), rounded under `P::MODE`, or `None` on overflow.
  #[must_use]
  #[inline]
  pub fn checked_tan(&self) -> Option<Self> {
    self.inner.checked_tan(P::MODE).map(Self::new)
  }

  /// Returns `tan(self)` (in radians), rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if the rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_tan(&self) -> Result<Self, MathsError> {
    self.inner.try_tan(P::MODE).map(Self::new)
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `P::MODE`, or `None` on
  /// overflow.
  #[must_use]
  #[inline]
  pub fn checked_sin_cos(&self) -> Option<(Self, Self)> {
    self
      .inner
      .checked_sin_cos(P::MODE)
      .map(|(s, c)| (Self::new(s), Self::new(c)))
  }

  /// Returns `(sin(self), cos(self))` (in radians), rounded under `P::MODE`.
  ///
  /// # Errors
  ///
  /// Returns [`MathsError::Overflow`] if either rounded result exceeds the range of `D`.
  #[inline]
  pub fn try_sin_cos(&self) -> Result<(Self, Self), MathsError> {
    self
      .inner
      .try_sin_cos(P::MODE)
      .map(|(s, c)| (Self::new(s), Self::new(c)))
  }

  /// Returns `pi` rounded to `D` under `P::MODE`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_pi() -> Option<Self> {
    D::checked_pi(P::MODE).map(Self::new)
  }

  /// Returns `tau = 2 * pi` rounded to `D` under `P::MODE`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_tau() -> Option<Self> {
    D::checked_tau(P::MODE).map(Self::new)
  }

  /// Returns Euler's number `e` rounded to `D` under `P::MODE`, or `None` if it does not fit in
  /// `D`.
  #[must_use]
  #[inline]
  pub fn checked_e() -> Option<Self> {
    D::checked_e(P::MODE).map(Self::new)
  }

  /// Returns `ln(2)` rounded to `D` under `P::MODE`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_ln2() -> Option<Self> {
    D::checked_ln2(P::MODE).map(Self::new)
  }

  /// Returns `ln(10)` rounded to `D` under `P::MODE`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_ln10() -> Option<Self> {
    D::checked_ln10(P::MODE).map(Self::new)
  }

  /// Returns `sqrt(2)` rounded to `D` under `P::MODE`, or `None` if it does not fit in `D`.
  #[must_use]
  #[inline]
  pub fn checked_sqrt2() -> Option<Self> {
    D::checked_sqrt2(P::MODE).map(Self::new)
  }
}
