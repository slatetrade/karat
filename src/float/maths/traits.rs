//! The sealed generic trait [`FloatMaths`].

use super::{
  super::{
    Float, FloatNan,
    format::{FloatLayout, FloatRepr, NanEncoding},
  },
  algebraic, finish,
};
use crate::{RoundingMode, layout::Token};

/// Mathematical functions of the binary floating-point types whose encoding has NaNs: every
/// [`Float`] with a [`NanEncoding`] ([`Ieee`](crate::Ieee), [`X87`](crate::X87) and
/// [`NanOnly`](crate::NanOnly)).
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
/// ```
///
/// This trait is sealed and cannot be implemented outside this crate.
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub trait FloatMaths: FloatNan {
  /// Returns `sqrt(self^2 + other^2)`, the exact value rounded once with `mode`.
  ///
  /// It overflows only where the exact value does. An infinity and anything but a signaling NaN
  /// give `+∞`, and otherwise the first NaN operand comes back quieted. A zero gives the magnitude
  /// of the other operand, `+0` for two. An unsupported [`X87`](crate::X87) operand gives the
  /// default NaN.
  #[must_use]
  fn hypot_round(&self, other: &Self, mode: RoundingMode) -> Self;

  /// Returns `sqrt(self^2 + other^2)`, the exact value rounded once to nearest, ties to even.
  ///
  /// See [`hypot_round`](Self::hypot_round) for the rules on overflow, NaNs, infinities, zeros and
  /// unsupported [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn hypot(&self, other: &Self) -> Self {
    self.hypot_round(other, RoundingMode::HalfEven)
  }

  /// Returns `1 / sqrt(self)`, the exact value rounded once with `mode`.
  ///
  /// A zero gives the infinity of its sign, whatever the mode, or the NaN with that sign in a
  /// format without infinities, and positive infinity gives `+0`. Any other negative value,
  /// negative infinity included, gives the default NaN. A NaN comes back quieted. An unsupported
  /// [`X87`](crate::X87) operand gives the default NaN.
  #[must_use]
  fn recip_sqrt_round(&self, mode: RoundingMode) -> Self;

  /// Returns `1 / sqrt(self)`, the exact value rounded once to nearest, ties to even.
  ///
  /// See [`recip_sqrt_round`](Self::recip_sqrt_round) for the rules on zeros, infinities, negative
  /// values, NaNs and unsupported [`X87`](crate::X87) operands.
  #[must_use]
  #[inline]
  fn recip_sqrt(&self) -> Self {
    self.recip_sqrt_round(RoundingMode::HalfEven)
  }
}

impl<E, M, C, R> FloatMaths for Float<E, M, C, R>
where
  C: NanEncoding,
  (E, M, C): FloatLayout<R>,
  R: FloatRepr,
{
  #[inline]
  fn hypot_round(&self, other: &Self, mode: RoundingMode) -> Self {
    let (x, y) = (self.repr.word(Token::new()), other.repr.word(Token::new()));
    let bits = finish::<(E, M, C)>(algebraic::hypot::<(E, M, C)>(x, y), mode);
    Self::wrap(R::from_word(bits, Token::new()))
  }

  #[inline]
  fn recip_sqrt_round(&self, mode: RoundingMode) -> Self {
    let x = self.repr.word(Token::new());
    let bits = finish::<(E, M, C)>(algebraic::recip_sqrt::<(E, M, C)>(x), mode);
    Self::wrap(R::from_word(bits, Token::new()))
  }
}
