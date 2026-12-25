//! The arithmetic wrappers [`Wrapping`] and [`Saturating`].
//!
//! Each wrapper fixes an overflow policy in its type, with the shape, public field and names of
//! [`core::num::Wrapping`] and [`core::num::Saturating`], and `#[repr(transparent)]` so that it has
//! the exact layout of `T`. Beyond the standard library's traits, each wrapper implements [`From`]
//! both ways with [`Uint`] and [`Int`], [`Borrow`], [`BorrowMut`], [`AsRef`] and [`AsMut`],
//! [`FromStr`], [`LowerExp`](fmt::LowerExp) and [`UpperExp`](fmt::UpperExp), compile-time literals
//! through [`n!`](crate::n), zero-copy views over references, slices, arrays, `Vec`s and heap
//! slices, and transparent `Serialize` and `Deserialize` with the `serde` feature.

use core::{
  borrow::{Borrow, BorrowMut},
  fmt,
  iter::{Product, Sum},
  ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Div, DivAssign,
    Mul, MulAssign, Neg, Not, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign,
  },
  str::FromStr,
};

use typenum::{IsGreater, NonZero, True, U1};

use super::{
  ConstFixedInteger, FixedInteger, Int, IntegerBits, IntegerByteOrder, SaturatingOps,
  SignedFixedInteger, Uint, UnsignedMath, WrappingOps,
  arithmetic::{domain, signed_inline_one, signed_one, unsigned_inline_one, unsigned_one},
  cast::ones_below,
};
use crate::{
  layout::Token,
  width::{FitsBits, IntCore, IntRepr, IntReprMut, UintCore, UintRepr, UintReprMut},
};

/// Intentionally wrapping arithmetic on `T`.
///
/// `Wrapping<T>` has the shape and the name of [`core::num::Wrapping`], with `#[repr(transparent)]`
/// and a public field so `Wrapping(x)` constructs it (including in `const` contexts) and `.0`
/// reads, lends or moves the inner value; it does not implement `Deref`.
///
/// # Operators
///
/// Over [`Uint<B, R>`](Uint) and [`Int<B, R>`](Int) for every storage, `Wrapping<T>` provides the
/// operators of `T` with wrapping overflow semantics in every build, regardless of
/// `overflow-checks`:
///
/// | Operator | Meaning on `Wrapping` |
/// |---|---|
/// | `+`, `-`, `*` | [`wrapping_add`], [`wrapping_sub`], [`wrapping_mul`] |
/// | `/` | [`wrapping_div`]: `MIN / -1` is `MIN`; a zero divisor panics |
/// | `%` | [`wrapping_rem`]: `MIN % -1` is zero; a zero divisor panics |
/// | unary `-` | [`wrapping_neg`], for both `Uint` and `Int` |
/// | `!`, `&`, `\|`, `^` | bitwise complement, AND, OR and XOR of `T` |
/// | `<<`, `>>` | by `u32` or `&u32`: [`wrapping_shl`], [`wrapping_shr`] (shift modulo `Bits`) |
/// | [`Sum`], [`Product`] | wrapping folds of values and references (`Product` needs `1`) |
///
/// Each binary operator is implemented for all four value and reference combinations — `(W, W)`,
/// `(W, &W)`, `(&W, W)` and `(&W, &W)` — and each compound assignment (`+=`, `-=`, `*=`, `/=`,
/// `%=`, `&=`, `|=`, `^=`) for a wrapper, a reference to a wrapper, a bare integer `T`, and a
/// reference `&T` (`w += x` and `w += &x`, over mutable storages `R: UintReprMut` or
/// `R: IntReprMut`). Shifts implement `<<=` and `>>=` for `u32` and `&u32`. For the native integers
/// (`u8` to `u128` and `i8` to `i128`), use [`core::num::Wrapping`] (rename one import if both are
/// brought into the same scope).
///
/// Because operators are implemented over the storage traits to preserve the heap allocation
/// contract, code generic over `T` bounds the operator it uses in a `where` clause (such as
/// `where Wrapping<T>: Add<Output = Wrapping<T>>`), or calls `T`'s [`WrappingOps`] methods
/// directly. Beside an operator of a wrapper, an [`n!`](crate::n) literal names its type with `as`,
/// as in `w + n!(5 as Wrapping<u256>)`, because a wrapper implements both `Add<Self>` and
/// `Add<&Self>`.
///
/// # Heap storages
///
/// Over a `Box` storage, an operator on two references allocates once; an operator with an owned
/// operand reuses that operand's allocation (the left one when both are owned) and frees any other
/// owned operand; compound assignments write in place without allocating; `Sum` and `Product` of
/// values reuse the first item's allocation; nothing is allocated before a zero-divisor panic; and
/// `*`, `/`, `%`, `Product` and [`pow`](Self::pow) obey [`WORK_STACK`](crate::WORK_STACK).
///
/// # Traits beyond `core::num::Wrapping`
///
/// - `From<T>` and `From<Wrapping<Uint<B, R>>> for Uint<B, R>` (and the same for [`Int`]);
/// - [`Borrow<T>`], [`BorrowMut<T>`], [`AsRef<T>`] and [`AsMut<T>`];
/// - [`FromStr`], [`LowerExp`](fmt::LowerExp) and [`UpperExp`](fmt::UpperExp) (while
///   [`Debug`](fmt::Debug) writes the inner value directly without `Wrapping(..)`, matching
///   `core::num::Wrapping`);
/// - compile-time integer literals through [`n!`](crate::n) whenever `T` supports them;
/// - zero-copy views over references, slices, arrays, `Vec`s and heap slices;
/// - transparent `Serialize` and `Deserialize` under the `serde` feature (the helper modules of
///   `karat::serde` take the integer itself).
///
/// # Differences from `core::num::Wrapping`
///
/// - The inherent methods take `&self` and are not `const fn`: in a constant, call the method of
///   the integer, as in `Wrapping(x.wrapping_pow(2))`. None of them needs an unstable feature.
/// - A shift amount is a `u32` or a `&u32`, not a `usize`, and wraps modulo `Bits` where `Bits` is
///   not a power of two as well.
/// - [`Product`] needs a width that holds 1, one bit for [`Uint`] and two for [`Int`], and the
///   methods of the byte order need whole bytes.
/// - The operators are those over [`Uint`] and [`Int`], with none over the native integers.
/// - Over a heap storage the wrapper is not `Copy`, as the integer is not.
/// - A panic of an operator reports the line of the caller, not one in the standard library.
///
/// # Zero-copy views
///
/// Because `Wrapping<T>` is `#[repr(transparent)]` over `T` and adds no invariant or destructor of
/// its own, it has the exact layout and valid values of `T`. [`from_ref`](Self::from_ref),
/// [`from_mut`](Self::from_mut), [`from_slice`](Self::from_slice),
/// [`from_slice_mut`](Self::from_slice_mut), [`from_array_ref`](Self::from_array_ref),
/// [`from_array_mut`](Self::from_array_mut), [`as_inner_slice`](Self::as_inner_slice),
/// [`as_inner_slice_mut`](Self::as_inner_slice_mut), [`as_inner_array`](Self::as_inner_array) and
/// [`as_inner_array_mut`](Self::as_inner_array_mut) view references, slices and arrays of `T` as
/// `Wrapping<T>` and back in `const` and run-time code without copying (`&w.0` and `&mut w.0`
/// borrow a single inner value directly). With the `std` or `alloc` feature,
/// [`from_vec`](Self::from_vec), [`into_inner_vec`](Self::into_inner_vec),
/// [`from_boxed_slice`](Self::from_boxed_slice),
/// [`into_inner_boxed_slice`](Self::into_inner_boxed_slice),
/// [`from_rc_slice`](Self::from_rc_slice) and [`into_inner_rc_slice`](Self::into_inner_rc_slice) —
/// and on targets with atomic pointers [`from_arc_slice`](Self::from_arc_slice) and
/// [`into_inner_arc_slice`](Self::into_inner_arc_slice) — convert heap-allocated collections in
/// place without reallocating or copying.
///
/// ```
/// use core::ops::Add;
///
/// use karat::{Wrapping, i7, n, u7, u256};
///
/// let mut w = Wrapping(u7::MAX);
/// w += u7::ONE;
/// assert_eq!(w, Wrapping(u7::ZERO));
/// assert_eq!(-Wrapping(u7::ONE), Wrapping(u7::MAX));
/// assert_eq!(Wrapping(i7::MIN) / Wrapping(i7::new(-1)), Wrapping(i7::MIN));
/// assert_eq!(Wrapping(i7::MIN) % Wrapping(i7::new(-1)), Wrapping(i7::ZERO));
/// assert_eq!(Wrapping(u7::ONE) << 7, Wrapping(u7::ONE));
///
/// let mut values = [u7::new(120), u7::MAX];
/// for item in Wrapping::from_slice_mut(&mut values) {
///   *item += u7::new(10);
/// }
/// assert_eq!(values, [u7::new(2), u7::new(9)]);
///
/// const FIVE: Wrapping<u256> = n!(5);
/// assert_eq!(FIVE + n!(10 as Wrapping<u256>), n!(15 as Wrapping<u256>));
///
/// fn step<T>(a: Wrapping<T>, b: Wrapping<T>) -> Wrapping<T>
/// where
///   Wrapping<T>: Add<Output = Wrapping<T>>,
/// {
///   a + b
/// }
/// assert_eq!(step(Wrapping(u7::MAX), Wrapping(u7::new(2))), Wrapping(u7::ONE));
/// ```
///
/// [`wrapping_add`]: WrappingOps::wrapping_add
/// [`wrapping_sub`]: WrappingOps::wrapping_sub
/// [`wrapping_mul`]: WrappingOps::wrapping_mul
/// [`wrapping_div`]: WrappingOps::wrapping_div
/// [`wrapping_rem`]: WrappingOps::wrapping_rem
/// [`wrapping_neg`]: WrappingOps::wrapping_neg
/// [`wrapping_shl`]: WrappingOps::wrapping_shl
/// [`wrapping_shr`]: WrappingOps::wrapping_shr
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Wrapping<T>(
  /// The wrapped value.
  pub T,
);

/// Intentionally saturating arithmetic on `T`.
///
/// `Saturating<T>` has the shape and the name of [`core::num::Saturating`], with
/// `#[repr(transparent)]` and a public field so `Saturating(x)` constructs it (including in `const`
/// contexts) and `.0` reads, lends or moves the inner value; it does not implement `Deref`.
///
/// # Operators
///
/// Over [`Uint<B, R>`](Uint) and [`Int<B, R>`](Int) for every storage, `Saturating<T>` clamps
/// arithmetic results that pass the range of `Bits` bits to `MIN` or `MAX` in every build:
///
/// | Operator | Meaning on `Saturating` |
/// |---|---|
/// | `+`, `-`, `*` | [`saturating_add`], [`saturating_sub`], [`saturating_mul`] |
/// | `/` | [`saturating_div`]: `MIN / -1` is `MAX`; a zero divisor panics |
/// | `%` | plain `%` of `T`: panics on zero divisor and `MIN % -1`, as in `core::num` |
/// | unary `-` | [`saturating_neg`], for `Int` alone (`-Saturating(MIN)` is `Saturating(MAX)`) |
/// | `!`, `&`, `\|`, `^` | bitwise complement, AND, OR and XOR of `T` |
/// | `<<`, `>>` | not implemented, matching `core::num::Saturating` |
/// | [`Sum`], [`Product`] | step-by-step saturating folds (`Product` needs a width holding `1`) |
///
/// Each binary operator is implemented for all four value and reference combinations — `(S, S)`,
/// `(S, &S)`, `(&S, S)` and `(&S, &S)` — and each compound assignment (`+=`, `-=`, `*=`, `/=`,
/// `%=`, `&=`, `|=`, `^=`) for a wrapper, a reference to a wrapper, a bare integer `T`, and a
/// reference `&T` (`s += x` and `s += &x`, over mutable storages `R: UintReprMut` or
/// `R: IntReprMut`). For the native integers (`u8` to `u128` and `i8` to `i128`), use
/// [`core::num::Saturating`] (rename one import if both are brought into the same scope).
///
/// Code generic over `T` bounds the operator it uses in a `where` clause (such as
/// `where Saturating<T>: Add<Output = Saturating<T>>`), or calls `T`'s [`SaturatingOps`] methods
/// directly. Beside an operator of a wrapper, an [`n!`](crate::n) literal names its type with `as`,
/// as in `s + n!(5 as Saturating<u256>)`.
///
/// # Heap storages
///
/// Over a `Box` storage, an operator on two references allocates once (including when clamping to a
/// bound); an operator with an owned operand stores its result or clamped bound in that operand's
/// allocation (the left one when both are owned); compound assignments write in place without
/// allocating; `Sum` and `Product` of values reuse the first item's allocation; nothing is
/// allocated before a division or remainder panic; and `*`, `/`, `%`, `Product` and
/// [`pow`](Self::pow) obey [`WORK_STACK`](crate::WORK_STACK).
///
/// # Traits beyond `core::num::Saturating`
///
/// - `From<T>` and `From<Saturating<Uint<B, R>>> for Uint<B, R>` (and the same for [`Int`]);
/// - [`Borrow<T>`], [`BorrowMut<T>`], [`AsRef<T>`] and [`AsMut<T>`];
/// - [`FromStr`], [`LowerExp`](fmt::LowerExp) and [`UpperExp`](fmt::UpperExp) (while
///   [`Debug`](fmt::Debug) writes the inner value directly without `Saturating(..)`, matching
///   `core::num::Saturating`);
/// - compile-time integer literals through [`n!`](crate::n) whenever `T` supports them;
/// - zero-copy views over references, slices, arrays, `Vec`s and heap slices;
/// - transparent `Serialize` and `Deserialize` under the `serde` feature (the helper modules of
///   `karat::serde` take the integer itself).
///
/// # Differences from `core::num::Saturating`
///
/// - The inherent methods take `&self` and are not `const fn`: in a constant, call the method of
///   the integer, as in `Saturating(x.saturating_pow(2))`.
/// - [`Product`] needs a width that holds 1, one bit for [`Uint`] and two for [`Int`], and the
///   methods of the byte order need whole bytes.
/// - The operators are those over [`Uint`] and [`Int`], with none over the native integers.
/// - Over a heap storage the wrapper is not `Copy`, as the integer is not.
/// - A panic of an operator reports the line of the caller, not one in the standard library.
///
/// # Zero-copy views
///
/// Because `Saturating<T>` is `#[repr(transparent)]` over `T` and adds no invariant or destructor
/// of its own, it has the exact layout and valid values of `T`. [`from_ref`](Self::from_ref),
/// [`from_mut`](Self::from_mut), [`from_slice`](Self::from_slice),
/// [`from_slice_mut`](Self::from_slice_mut), [`from_array_ref`](Self::from_array_ref),
/// [`from_array_mut`](Self::from_array_mut), [`as_inner_slice`](Self::as_inner_slice),
/// [`as_inner_slice_mut`](Self::as_inner_slice_mut), [`as_inner_array`](Self::as_inner_array) and
/// [`as_inner_array_mut`](Self::as_inner_array_mut) view references, slices and arrays of `T` as
/// `Saturating<T>` and back in `const` and run-time code without copying (`&s.0` and `&mut s.0`
/// borrow a single inner value directly). With the `std` or `alloc` feature,
/// [`from_vec`](Self::from_vec), [`into_inner_vec`](Self::into_inner_vec),
/// [`from_boxed_slice`](Self::from_boxed_slice),
/// [`into_inner_boxed_slice`](Self::into_inner_boxed_slice),
/// [`from_rc_slice`](Self::from_rc_slice) and [`into_inner_rc_slice`](Self::into_inner_rc_slice) —
/// and on targets with atomic pointers [`from_arc_slice`](Self::from_arc_slice) and
/// [`into_inner_arc_slice`](Self::into_inner_arc_slice) — convert heap-allocated collections in
/// place without reallocating or copying.
///
/// ```
/// use core::ops::Add;
///
/// use karat::{Saturating, i7, n, u7, u256};
///
/// let mut s = Saturating(u7::new(100));
/// s += u7::new(50);
/// assert_eq!(s, Saturating(u7::MAX));
/// assert_eq!(-Saturating(i7::MIN), Saturating(i7::MAX));
/// assert_eq!(Saturating(i7::MIN) / Saturating(i7::new(-1)), Saturating(i7::MAX));
///
/// let mut values = [u7::new(100), u7::new(50)];
/// for item in Saturating::from_slice_mut(&mut values) {
///   *item += u7::new(40);
/// }
/// assert_eq!(values, [u7::MAX, u7::new(90)]);
///
/// const TEN: Saturating<u256> = n!(10);
/// assert_eq!(TEN - n!(25 as Saturating<u256>), n!(0 as Saturating<u256>));
///
/// fn clamp_sum<T>(a: Saturating<T>, b: Saturating<T>) -> Saturating<T>
/// where
///   Saturating<T>: Add<Output = Saturating<T>>,
/// {
///   a + b
/// }
/// assert_eq!(clamp_sum(Saturating(u7::MAX), Saturating(u7::ONE)), Saturating(u7::MAX));
/// ```
///
/// [`saturating_add`]: SaturatingOps::saturating_add
/// [`saturating_sub`]: SaturatingOps::saturating_sub
/// [`saturating_mul`]: SaturatingOps::saturating_mul
/// [`saturating_div`]: SaturatingOps::saturating_div
/// [`saturating_neg`]: SignedFixedInteger::saturating_neg
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Saturating<T>(
  /// The wrapped value.
  pub T,
);

/// Implements transparent formatting, `FromStr`, `From`, `Borrow`, `BorrowMut`, `AsRef` and `AsMut`
/// for a wrapper type.
macro_rules! wrapper_traits {
  ($wrapper:ident: $($format:ident),+ $(,)?) => {
    $(
      impl<T: fmt::$format> fmt::$format for $wrapper<T> {
        #[inline]
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          fmt::$format::fmt(&self.0, f)
        }
      }
    )+

    impl<T: FromStr> FromStr for $wrapper<T> {
      type Err = T::Err;

      #[inline]
      fn from_str(src: &str) -> Result<Self, Self::Err> {
        T::from_str(src).map(Self)
      }
    }

    impl<T> From<T> for $wrapper<T> {
      #[inline]
      fn from(value: T) -> Self {
        Self(value)
      }
    }

    impl<B, R> From<$wrapper<Uint<B, R>>> for Uint<B, R> {
      #[inline]
      fn from(value: $wrapper<Self>) -> Self {
        value.0
      }
    }

    impl<B, R> From<$wrapper<Int<B, R>>> for Int<B, R> {
      #[inline]
      fn from(value: $wrapper<Self>) -> Self {
        value.0
      }
    }

    impl<T> Borrow<T> for $wrapper<T> {
      #[inline]
      fn borrow(&self) -> &T {
        &self.0
      }
    }

    impl<T> BorrowMut<T> for $wrapper<T> {
      #[inline]
      fn borrow_mut(&mut self) -> &mut T {
        &mut self.0
      }
    }

    impl<T> AsRef<T> for $wrapper<T> {
      #[inline]
      fn as_ref(&self) -> &T {
        &self.0
      }
    }

    impl<T> AsMut<T> for $wrapper<T> {
      #[inline]
      fn as_mut(&mut self) -> &mut T {
        &mut self.0
      }
    }
  };
}

wrapper_traits!(
  Wrapping: Debug, Display, Binary, Octal, LowerHex, UpperHex, LowerExp, UpperExp,
);
wrapper_traits!(
  Saturating: Debug, Display, Binary, Octal, LowerHex, UpperHex, LowerExp, UpperExp,
);

crate::view::transparent_views!(
  impl<T> Wrapping<T> => T;
  doc:
    imports = "Wrapping, u7",
    ty = "Wrapping<u7>",
    inner_ty = "u7",
    a = "u7::new(5)",
    b = "u7::new(9)",
    wrap_a = "Wrapping(u7::new(5))",
    wrap_b = "Wrapping(u7::new(9))"
);

crate::view::transparent_views!(
  impl<T> Saturating<T> => T;
  doc:
    imports = "Saturating, u7",
    ty = "Saturating<u7>",
    inner_ty = "u7",
    a = "u7::new(5)",
    b = "u7::new(9)",
    wrap_a = "Saturating(u7::new(5))",
    wrap_b = "Saturating(u7::new(9))"
);

/// The largest (`max == true`) or smallest (`max == false`) unsigned value of `bits` bits in the
/// inline storage of `R`, built without reading an inherent constant so every storage `R` has the
/// saturating operators.
#[inline]
fn unsigned_inline_limit<R: UintRepr>(bits: u32, max: bool) -> R::Inline {
  if max {
    <R::Inline as UintCore>::from_words(|index| ones_below(bits, index), bits, Token::new())
  } else {
    <R::Inline as UintCore>::zero(Token::new())
  }
}

/// The largest (`max == true`) or smallest (`max == false`) signed value of `bits` bits in the
/// inline storage of `R`, built from its 64-bit words as `cast::limit` builds it.
#[inline]
fn signed_inline_limit<R: IntRepr>(bits: u32, max: bool) -> R::Inline {
  let magnitude = bits.saturating_sub(1);
  <R::Inline as IntCore>::from_words(
    |index| {
      let ones = ones_below(magnitude, index);
      if max { ones } else { !ones }
    },
    bits,
    Token::new(),
  )
}

/// The limit that the product of `lhs` and `rhs`, outside the range of `bits` bits, passes: the
/// largest value if they have the same sign, and the smallest otherwise.
#[inline]
fn signed_product_limit<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  let sign = bits.wrapping_sub(1);
  let same_sign = lhs.bit(sign, bits, Token::new()) == rhs.bit(sign, bits, Token::new());
  signed_inline_limit::<R>(bits, same_sign)
}

#[inline]
fn wrapping_uint_add<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs.overflowing_add_bits(rhs, bits, Token::new()).0
}

#[inline]
fn wrapping_uint_sub<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs.overflowing_sub_bits(rhs, bits, Token::new()).0
}

#[inline]
fn wrapping_uint_mul<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs
    .overflowing_mul_bits(rhs, bits, Token::with_heap(R::HEAP))
    .0
}

/// [`wrapping_uint_mul`] as a step of a fold of products whose steps share `work`.
#[inline]
fn wrapping_uint_mul_in_fold<R: UintRepr>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  bits: u32,
  work: &mut <R::Inline as UintCore>::ProductWork,
) -> R::Inline {
  lhs
    .overflowing_mul_bits_in_fold(rhs, bits, work, Token::with_heap(R::HEAP))
    .0
}

#[inline]
#[track_caller]
fn wrapping_uint_div<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((quotient, _, _)) => quotient,
    None => domain::div_by_zero(),
  }
}

#[inline]
#[track_caller]
fn wrapping_uint_rem<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((_, remainder, _)) => remainder,
    None => domain::rem_by_zero(),
  }
}

#[inline]
fn wrapping_int_add<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs.overflowing_add_bits(rhs, bits, Token::new()).0
}

#[inline]
fn wrapping_int_sub<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs.overflowing_sub_bits(rhs, bits, Token::new()).0
}

#[inline]
fn wrapping_int_mul<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  lhs
    .overflowing_mul_bits(rhs, bits, Token::with_heap(R::HEAP))
    .0
}

/// [`wrapping_int_mul`] as a step of a fold of products whose steps share `work`.
#[inline]
fn wrapping_int_mul_in_fold<R: IntRepr>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  bits: u32,
  work: &mut <R::Inline as IntCore>::ProductWork,
) -> R::Inline {
  lhs
    .overflowing_mul_bits_in_fold(rhs, bits, work, Token::with_heap(R::HEAP))
    .0
}

#[inline]
#[track_caller]
fn wrapping_int_div<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((quotient, _, _)) => quotient,
    None => domain::div_by_zero(),
  }
}

#[inline]
#[track_caller]
fn wrapping_int_rem<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((_, remainder, _)) => remainder,
    None => domain::rem_by_zero(),
  }
}

#[inline]
fn saturating_uint_add<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  let (sum, overflow) = lhs.overflowing_add_bits(rhs, bits, Token::new());
  if overflow {
    unsigned_inline_limit::<R>(bits, true)
  } else {
    sum
  }
}

#[inline]
fn saturating_uint_sub<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  let (difference, overflow) = lhs.overflowing_sub_bits(rhs, bits, Token::new());
  if overflow {
    unsigned_inline_limit::<R>(bits, false)
  } else {
    difference
  }
}

#[inline]
fn saturating_uint_mul<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.checked_mul_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some(product) => product,
    None => unsigned_inline_limit::<R>(bits, true),
  }
}

/// [`saturating_uint_mul`] as a step of a fold of products whose steps share `work`.
#[inline]
fn saturating_uint_mul_in_fold<R: UintRepr>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  bits: u32,
  work: &mut <R::Inline as UintCore>::ProductWork,
) -> R::Inline {
  match lhs.checked_mul_bits_in_fold(rhs, bits, work, Token::with_heap(R::HEAP)) {
    Some(product) => product,
    None => unsigned_inline_limit::<R>(bits, true),
  }
}

#[inline]
#[track_caller]
fn saturating_uint_div<R: UintRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((quotient, _, false)) => quotient,
    Some((_, _, true)) => unsigned_inline_limit::<R>(bits, true),
    None => domain::div_by_zero(),
  }
}

#[inline]
fn saturating_int_add<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  let (sum, overflow) = lhs.overflowing_add_bits(rhs, bits, Token::new());
  if overflow {
    signed_inline_limit::<R>(bits, !rhs.bit(bits.wrapping_sub(1), bits, Token::new()))
  } else {
    sum
  }
}

#[inline]
fn saturating_int_sub<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  let (difference, overflow) = lhs.overflowing_sub_bits(rhs, bits, Token::new());
  if overflow {
    signed_inline_limit::<R>(bits, rhs.bit(bits.wrapping_sub(1), bits, Token::new()))
  } else {
    difference
  }
}

#[inline]
fn saturating_int_mul<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.checked_mul_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some(product) => product,
    None => signed_product_limit::<R>(lhs, rhs, bits),
  }
}

/// [`saturating_int_mul`] as a step of a fold of products whose steps share `work`.
#[inline]
fn saturating_int_mul_in_fold<R: IntRepr>(
  lhs: &R::Inline,
  rhs: &R::Inline,
  bits: u32,
  work: &mut <R::Inline as IntCore>::ProductWork,
) -> R::Inline {
  match lhs.checked_mul_bits_in_fold(rhs, bits, work, Token::with_heap(R::HEAP)) {
    Some(product) => product,
    None => signed_product_limit::<R>(lhs, rhs, bits),
  }
}

#[inline]
#[track_caller]
fn saturating_int_div<R: IntRepr>(lhs: &R::Inline, rhs: &R::Inline, bits: u32) -> R::Inline {
  match lhs.div_rem_bits(rhs, bits, Token::with_heap(R::HEAP)) {
    Some((quotient, _, false)) => quotient,
    Some((_, _, true)) => signed_inline_limit::<R>(bits, true),
    None => domain::div_by_zero(),
  }
}

#[inline]
fn saturating_int_neg<R: IntRepr>(value: &R::Inline, bits: u32) -> R::Inline {
  let (negated, overflow) = value.overflowing_neg_bits(bits, Token::new());
  if overflow {
    signed_inline_limit::<R>(bits, true)
  } else {
    negated
  }
}

/// Implements a binary arithmetic operator in all four value/reference combinations and all four
/// compound assignment forms (`W`, `&W`, `T`, `&T`) by computing on the lent inline storages and
/// storing in place on owned operands and mutable targets.
macro_rules! wrapper_binary_operator {
  (
    $(#[$meta:meta])*
    $wrapper:ident<$type:ident: $repr:ident, $repr_mut:ident>;
    $op:ident $method:ident,
    $assign:ident $assign_method:ident,
    $compute:ident
  ) => {
    impl<B: FitsBits<R>, R: $repr> $op for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      $(#[$meta])*
      fn $method(mut self, rhs: Self) -> Self {
        let value = $compute::<R>(
          self.0.repr.inline(Token::new()),
          rhs.0.repr.inline(Token::new()),
          $type::<B, R>::BITS,
        );
        self.0.repr.set_inline(value, Token::new());
        self
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<&$wrapper<$type<B, R>>> for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      $(#[$meta])*
      fn $method(mut self, rhs: &Self) -> Self {
        let value = $compute::<R>(
          self.0.repr.inline(Token::new()),
          rhs.0.repr.inline(Token::new()),
          $type::<B, R>::BITS,
        );
        self.0.repr.set_inline(value, Token::new());
        self
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<$wrapper<$type<B, R>>> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      $(#[$meta])*
      fn $method(self, mut rhs: $wrapper<$type<B, R>>) -> $wrapper<$type<B, R>> {
        let value = $compute::<R>(
          self.0.repr.inline(Token::new()),
          rhs.0.repr.inline(Token::new()),
          $type::<B, R>::BITS,
        );
        rhs.0.repr.set_inline(value, Token::new());
        rhs
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<&$wrapper<$type<B, R>>> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      $(#[$meta])*
      fn $method(self, rhs: &$wrapper<$type<B, R>>) -> $wrapper<$type<B, R>> {
        let value = $compute::<R>(
          self.0.repr.inline(Token::new()),
          rhs.0.repr.inline(Token::new()),
          $type::<B, R>::BITS,
        );
        $wrapper($type::wrap(R::from_inline(value, Token::new())))
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<&$type<B, R>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: &$type<B, R>) {
        let value = $compute::<R>(
          self.0.repr.inline(Token::new()),
          rhs.repr.inline(Token::new()),
          $type::<B, R>::BITS,
        );
        self.0.repr.set_inline(value, Token::new());
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<$type<B, R>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: $type<B, R>) {
        <Self as $assign<&$type<B, R>>>::$assign_method(self, &rhs);
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<&$wrapper<$type<B, R>>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: &Self) {
        <Self as $assign<&$type<B, R>>>::$assign_method(self, &rhs.0);
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: Self) {
        <Self as $assign<&$type<B, R>>>::$assign_method(self, &rhs.0);
      }
    }
  };
}

/// Implements a binary operator and its four compound assignment forms on `$wrapper` by forwarding
/// directly to the inner integer's operator implementations (which already preserve the heap
/// allocation contract).
macro_rules! wrapper_delegate_operator {
  (
    $(#[$meta:meta])*
    $wrapper:ident<$type:ident: $repr:ident, $repr_mut:ident>;
    $op:ident $method:ident,
    $assign:ident $assign_method:ident
  ) => {
    impl<B: FitsBits<R>, R: $repr> $op for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      $(#[$meta])*
      fn $method(self, rhs: Self) -> Self {
        Self($op::$method(self.0, rhs.0))
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<&$wrapper<$type<B, R>>> for $wrapper<$type<B, R>> {
      type Output = Self;

      #[inline]
      $(#[$meta])*
      fn $method(self, rhs: &Self) -> Self {
        Self($op::$method(self.0, &rhs.0))
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<$wrapper<$type<B, R>>> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      $(#[$meta])*
      fn $method(self, rhs: $wrapper<$type<B, R>>) -> $wrapper<$type<B, R>> {
        $wrapper($op::$method(&self.0, rhs.0))
      }
    }

    impl<B: FitsBits<R>, R: $repr> $op<&$wrapper<$type<B, R>>> for &$wrapper<$type<B, R>> {
      type Output = $wrapper<$type<B, R>>;

      #[inline]
      $(#[$meta])*
      fn $method(self, rhs: &$wrapper<$type<B, R>>) -> $wrapper<$type<B, R>> {
        $wrapper($op::$method(&self.0, &rhs.0))
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<&$type<B, R>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: &$type<B, R>) {
        $assign::$assign_method(&mut self.0, rhs);
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<$type<B, R>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: $type<B, R>) {
        $assign::$assign_method(&mut self.0, rhs);
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign<&$wrapper<$type<B, R>>> for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: &Self) {
        $assign::$assign_method(&mut self.0, &rhs.0);
      }
    }

    impl<B: FitsBits<R>, R: $repr_mut> $assign for $wrapper<$type<B, R>> {
      #[inline]
      $(#[$meta])*
      fn $assign_method(&mut self, rhs: Self) {
        $assign::$assign_method(&mut self.0, rhs.0);
      }
    }
  };
}

