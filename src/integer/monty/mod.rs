//! Reduced unsigned integers sharing an odd modulus.

use core::{fmt, hash::Hash, marker::PhantomData, ops};

use crate::{
  Uint,
  traits::{FitsBits, FixedInteger, IntegerBytes, UintRepr, UnsignedFixedInteger},
};

mod arithmetic;
mod operators;
#[cfg(all(test, not(any(karat_test_floats, karat_test_storage))))]
mod tests;

/// Parameters shared by a chain of operations on [`Monty`] values with one odd modulus.
///
/// Use [`ModularOps`](crate::traits::ModularOps) for a single sum or product. Use [`Monty`] when
/// intermediate values stay in the same ring. In the 256-bit benchmark, a chain of products
/// took 0.41 times as long as repeated `mul_mod` calls. For squares the ratio was 0.26.
///
/// For a public exponent with the base already in Montgomery form, `Monty::pow` and
/// `Monty::pow_le_words` scan exponents of at most 64 bits bit by bit, and longer exponents with a
/// sliding window whose table of up to 16 residues lies on the stack within the table budget (64 KiB
/// by default, 1 KiB on bare metal), also for elements in a heap storage. For a single power from a
/// plain integer, [`pow_mod`](crate::traits::ModularOps::pow_mod) avoids separate encoding and
/// decoding and scales its window across wider moduli.
///
/// Construct parameters once with `MontyParams::<U>::checked_new(m)` or, for a known odd
/// modulus, `MontyParams::<U>::new(m)`. `U` is an inline [`Uint`]. The parameters hold the
/// modulus, the reduced radix and its reduced square, plus the negated low-limb inverse and
/// the modulus length. The radix is `2^Bits` even in a wider storage. Cloning copies all three
/// integers. Equality and hashing use only the modulus.
///
/// ```
/// use karat::{MontyParams, u7};
///
/// let p = MontyParams::<u7>::new(u7::new(101));
/// let c = p.encode(&u7::new(40));
/// let mut x = p.encode(&u7::new(30));
/// x = x.square() + c;
/// assert_eq!(x.to_uint(), u7::new(31));
/// assert!(MontyParams::<u7>::checked_new(u7::new(12)).is_none());
/// ```
///
/// Keep the parameters alive while any value borrows them. A named modulus can instead use
/// [`ConstMonty`]. For heap integers use the parameters of the corresponding inline array
/// and `encode_stored`. Parameters themselves may be boxed or shared by the caller.
///
/// **Timing.** Both forms are variable-time, including comparison, reduction, inversion and
/// exponentiation. They implement no `subtle` traits. Use public inputs only. For secrets use
/// a library with constant-time arithmetic such as `crypto-bigint`.
#[derive(Clone)]
pub struct MontyParams<I> {
  modulus: I,
  one: I,
  r2: I,
  neg_inv: u128,
  len: usize,
}

impl<I> MontyParams<I> {
  /// The odd modulus shared by the values in this ring.
  #[inline]
  #[must_use]
  pub const fn modulus(&self) -> &I {
    &self.modulus
  }
}

impl<I: fmt::Debug> fmt::Debug for MontyParams<I> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("MontyParams")
      .field("modulus", &self.modulus)
      .finish_non_exhaustive()
  }
}

/// An unsigned residue borrowing [`MontyParams`]. See those parameters for costs and timing.
///
/// The stored value is the unique representative of `x * 2^Bits` below the modulus. Arithmetic
/// stays in this form until `to_uint`. `Display` writes the ordinary representative and `Debug`
/// shows it with the modulus. Equality and hashing include both the modulus and the residue.
/// Distinct parameter objects for the same modulus work together. The result borrows the left
/// operand's parameters.
///
/// The second integer type `I` is the inline counterpart of `U`. It need only be named when
/// storing the residue in a pointer. With `zeroize` an inline or boxed value can be wiped in
/// place without changing its parameters.
///
/// # Panics
///
/// `+`, `-` and `*` panic if the moduli differ. The corresponding `checked_add`, `checked_sub`
/// and `checked_mul` return `None` instead.
///
/// ```
/// use karat::{Monty, MontyParams, u256};
///
/// fn next<'m>(x: Monty<'m, u256>, c: Monty<'m, u256>) -> Option<Monty<'m, u256>> {
///   x.square().checked_add(&c)
/// }
///
/// let p = MontyParams::<u256>::new(u256::from(101u8));
/// let x = p.encode(&u256::from(30u8));
/// assert_eq!(next(x, p.one()).unwrap().to_uint(), u256::from(93u8));
/// ```
///
/// The result cannot outlive its parameters.
///
/// ```compile_fail
/// use karat::{Monty, MontyParams, u7};
/// fn escaped() -> Monty<'static, u7> {
///   let p = MontyParams::<u7>::new(u7::new(101));
///   p.one()
/// }
/// ```
pub struct Monty<'m, U, I = U> {
  value: U,
  params: &'m MontyParams<I>,
}

impl<'m, U, I> Monty<'m, U, I> {
  /// The parameter set borrowed by this element.
  #[inline]
  #[must_use]
  pub const fn params(&self) -> &'m MontyParams<I> {
    self.params
  }
}

/// A modulus named by a type, for [`ConstMonty`]. Use [`monty_modulus!`](crate::monty_modulus)
/// or provide a constant reference to parameters built with `MontyParams::new`.
/// `I` is the inline [`Uint`], including its exact storage.
pub trait MontyModulus<I: 'static>: 'static {
  /// The checked parameters for every element with this modulus and inline integer.
  const PARAMS: &'static MontyParams<I>;
}

/// Define a type that names an odd modulus for [`ConstMonty`](crate::ConstMonty).
///
/// Give an optional visibility, a name, an inline `Uint` type and a constant expression of
/// that type. A zero or even modulus is rejected when the declaration is compiled.
///
/// ```
/// use karat::{ConstMonty, monty_modulus, u256};
///
/// monty_modulus!(pub Mod97, u256, u256::from_limbs([97, 0, 0, 0]));
/// type R = ConstMonty<Mod97, u256>;
/// assert_eq!(R::from_uint(&u256::from(100u8)).to_uint(), u256::from(3u8));
/// ```
///
/// ```compile_fail
/// use karat::{monty_modulus, u7};
/// monty_modulus!(Even, u7, u7::new(100));
/// ```
#[macro_export]
macro_rules! monty_modulus {
  ($vis:vis $name:ident, $uint:ty, $modulus:expr $(,)?) => {
    #[doc = concat!("The Montgomery modulus named by `", stringify!($name), "`.")]
    $vis enum $name {}
    impl $crate::traits::MontyModulus<$uint> for $name {
      const PARAMS: &'static $crate::MontyParams<$uint> =
        &$crate::MontyParams::<$uint>::new($modulus);
    }
    const _: &$crate::MontyParams<$uint> =
      <$name as $crate::traits::MontyModulus<$uint>>::PARAMS;
  };
}

/// An unsigned residue modulo a compile-time constant named by `M`.
///
/// Use [`monty_modulus!`](crate::monty_modulus) to name the modulus. The element has the
/// layout of `U` alone. Distinct modulus types cannot be mixed. Equality and hashing use the
/// unique reduced encoding. Formatting, arithmetic and timing are as for [`Monty`] and
/// [`MontyParams`]. Inline and boxed values support `zeroize` when enabled.
///
/// ```
/// use karat::{ConstMonty, monty_modulus, u7};
///
/// monty_modulus!(Mod101, u7, u7::new(101));
/// type F = ConstMonty<Mod101, u7>;
/// const A: F = F::from_uint(&u7::new(30));
/// const A2: F = A.square();
/// let b = F::from_uint(&u7::new(40));
/// assert_eq!((A2 + A * b - b).to_uint(), u7::new(40));
/// ```
///
/// ```compile_fail
/// use karat::{ConstMonty, monty_modulus, u7};
/// monty_modulus!(A, u7, u7::new(101));
/// monty_modulus!(B, u7, u7::new(103));
/// let _ = ConstMonty::<A, u7>::ONE + ConstMonty::<B, u7>::ONE;
/// ```
#[repr(transparent)]
pub struct ConstMonty<M, U> {
  value: U,
  // A subtype must not acquire a different modulus through variance.
  marker: PhantomData<fn(M) -> M>,
}

mod sealed {
  pub trait Sealed {}

  impl<U, I> Sealed for super::Monty<'_, U, I> {}
  impl<M, U> Sealed for super::ConstMonty<M, U> {}
}

/// Arithmetic shared by [`Monty`] and [`ConstMonty`] for every storage.
///
/// One bound gives the methods and the value operators. On inline elements the named
/// operations other than `pow` are also inherent `const fn`s. For constants with wide
/// exponents consider the compiler's `long_running_const_eval` limit. A modulus of one
/// has only the value zero, which is also one and its own inverse.
///
/// ```
/// use karat::{MontyParams, traits::MontyOps, u7};
///
/// fn step<T: MontyOps>(x: &T, y: T) -> T {
///   x.square() + y
/// }
///
/// let p = MontyParams::<u7>::new(u7::new(7));
/// assert_eq!(step(&p.one(), p.one()).to_uint(), u7::new(2));
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait MontyOps:
  sealed::Sealed
  + Sized
  + Clone
  + Eq
  + Hash
  + fmt::Debug
  + fmt::Display
  + ops::Add<Output = Self>
  + ops::Sub<Output = Self>
  + ops::Mul<Output = Self>
  + ops::Neg<Output = Self>
{
  /// The ordinary unsigned integer in the element's storage.
  type Integer: FixedInteger + UnsignedFixedInteger + IntegerBytes;

  /// The ordinary representative in `0..modulus`.
  #[must_use]
  fn to_uint(&self) -> Self::Integer;

  /// Whether this is the additive identity.
  fn is_zero(&self) -> bool;

  /// Whether this is the multiplicative identity.
  fn is_one(&self) -> bool;

  /// The reduced sum.
  ///
  /// # Panics
  ///
  /// Panics if the moduli differ.
  #[must_use]
  #[track_caller]
  fn add(&self, rhs: &Self) -> Self;

  /// The reduced difference.
  ///
  /// # Panics
  ///
  /// Panics if the moduli differ.
  #[must_use]
  #[track_caller]
  fn sub(&self, rhs: &Self) -> Self;

  /// The reduced product.
  ///
  /// # Panics
  ///
  /// Panics if the moduli differ.
  #[must_use]
  #[track_caller]
  fn mul(&self, rhs: &Self) -> Self;

  /// The additive inverse.
  #[must_use]
  fn neg(&self) -> Self;

  /// The sum of this value with itself.
  #[must_use]
  fn double(&self) -> Self;

  /// The unique residue whose double is this value.
  #[must_use]
  fn halve(&self) -> Self;

  /// The square of this value.
  #[must_use]
  fn square(&self) -> Self;

  /// The multiplicative inverse, or `None` if the value and modulus have a common factor.
  #[must_use]
  fn inv(&self) -> Option<Self>;

  /// Raise this value to a public unsigned exponent of any width. A zero exponent gives one.
  #[must_use]
  fn pow<D: FitsBits<T>, T: UintRepr>(&self, exp: &Uint<D, T>) -> Self;

  /// As `pow`, with a public exponent in least-significant-first 64-bit words.
  #[must_use]
  fn pow_le_words(&self, exp: &[u64]) -> Self;
}

#[cfg(feature = "zeroize")]
#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<U: ::zeroize::Zeroize, I> ::zeroize::Zeroize for Monty<'_, U, I> {
  fn zeroize(&mut self) {
    self.value.zeroize();
  }
}

#[cfg(feature = "zeroize")]
#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
impl<M, U: ::zeroize::Zeroize> ::zeroize::Zeroize for ConstMonty<M, U> {
  fn zeroize(&mut self) {
    self.value.zeroize();
  }
}
