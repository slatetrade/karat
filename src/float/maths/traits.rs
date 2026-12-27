//! The sealed generic trait [`FloatMaths`].

use super::{
  super::{
    Float, FloatNan,
    format::{FloatLayout, FloatRepr, NanEncoding},
  },
  finish,
  methods::{float_functions, float_pairs, operand_type},
};
use crate::{RoundingMode, layout::Token};

/// The second operand of a function of the trait as a function takes it: the bits of a float, or an
/// integer.
macro_rules! operand_word {
  ($operand:ident) => {
    $operand.word(Token::new())
  };
  ($operand:ident, $integer:ty) => {
    $operand
  };
}

/// Makes the functions of the list, each in the form with a mode and in the one to nearest.
macro_rules! declare_functions {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    #[inline]
    fn $round(
      &self
      $(, $operand: operand_type!($($integer)?))?,
      mode: RoundingMode,
    ) -> Self {
      let value = super::$module::$function::<Self::Format>(
        self.word(Token::new()) $(, operand_word!($operand $(, $integer)?))?
      );
      Self::from_word(finish::<Self::Format>(value, mode), Token::new())
    }

    #[doc = concat!(
      "Returns `", $value, "`, the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    fn $function(&self $(, $operand: operand_type!($($integer)?))?) -> Self {
      self.$round($($operand,)? RoundingMode::HalfEven)
    }
  )+};
}

/// Makes the functions that give two numbers, as `declare_functions` does the others.
macro_rules! declare_pairs {
  ([] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal;
  )+) => {$(
    #[doc = concat!("Returns `", $value, "`, each the exact value rounded once with `mode`.")]
    #[doc = ""]
    $(#[$rules])+
    #[must_use]
    #[inline]
    fn $round(&self, mode: RoundingMode) -> (Self, Self) {
      let (first, second) = super::$module::$function::<Self::Format>(self.word(Token::new()));
      let number = |value| Self::from_word(finish::<Self::Format>(value, mode), Token::new());
      (number(first), number(second))
    }

    #[doc = concat!(
      "Returns `", $value, "`, each the exact value rounded once to nearest, ties to even.\n\n",
      "See [`", stringify!($round), "`](Self::", stringify!($round),
      ") for the rules on special operands."
    )]
    #[must_use]
    #[inline]
    fn $function(&self) -> (Self, Self) {
      self.$round(RoundingMode::HalfEven)
    }
  )+};
}

/// Mathematical functions of the binary floating-point types whose encoding has NaNs: every
/// [`Float`] with a [`NanEncoding`] ([`Ieee`](crate::Ieee), [`X87`](crate::X87) and
/// [`NanOnly`](crate::NanOnly)), and `f32` and `f64`.
///
/// Every function returns the exact mathematical value rounded once: with the given mode in the
/// `_round` form, and to nearest, ties to even, in the short one. [`Float`] has the same functions
/// as `const fn`s of every storage, and [says](Float#mathematical-functions) how they compute.
///
/// ```
/// use karat::{aliases::f16, bf16, traits::FloatMaths};
///
/// /// The distance of two points of a plane.
/// fn distance<T: FloatMaths>([ax, ay]: [T; 2], [bx, by]: [T; 2]) -> T {
///   (ax - bx).hypot(&(ay - by))
/// }
///
/// let points = [[1.0, 2.0], [4.0, 6.0]];
/// let [a, b] = points.map(|point| point.map(f16::from_f64));
/// assert!(distance(a, b) == f16::from_f64(5.0));
/// let [a, b] = points.map(|point| point.map(bf16::from_f64));
/// assert!(distance(a, b) == bf16::from_f64(5.0));
/// assert!(distance([1.0, 2.0], [4.0_f64, 6.0]) == 5.0);
/// ```
///
/// # `f32` and `f64`
///
/// These two have the functions through this trait alone: in every mode, with the same bits on
/// every target, and without `std`. (A 32-bit x86 target without SSE2 can quiet a signaling NaN of
/// these two on the way to a function, as Rust documents it.) Those of `std` are faster, but their
/// precision is not specified and can differ from one platform to the next. Call the ones of this
/// trait fully qualified, as in `FloatMaths::exp(&x)`: wherever `std` is linked, `x.exp()` is the
/// function of `std`.
///
/// ```
/// use core::f64::consts::E;
/// use karat::{RoundingMode, traits::FloatMaths};
///
/// assert_eq!(FloatMaths::exp(&1.0_f64), E);
/// // The exact value is between that number and the next.
/// assert_eq!(FloatMaths::exp_round(&1.0_f64, RoundingMode::Up), E.next_up());
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub trait FloatMaths: FloatNan {
  float_functions!(declare_functions![]);
  float_pairs!(declare_pairs![]);
}

impl<E, M, C, R> FloatMaths for Float<E, M, C, R>
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
}

impl FloatMaths for f32 {}

impl FloatMaths for f64 {}
