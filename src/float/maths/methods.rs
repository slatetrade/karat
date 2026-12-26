//! The mathematical functions as `const fn`s of each storage of [`Float`](crate::Float).

/// Emits the mathematical functions for a storage impl: each in a given mode, and to nearest, ties
/// to even.
macro_rules! float_maths_methods {
  () => {
    /// Returns `sqrt(self^2 + other^2)`, the exact value rounded once with `mode`.
    ///
    /// It overflows only where the exact value does. An infinity and anything but a signaling NaN
    /// give `+∞`, and otherwise the first NaN operand comes back quieted. A zero gives the
    /// magnitude of the other operand, `+0` for two. An unsupported [`X87`](crate::X87) operand
    /// gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn hypot_round(&self, other: &Self, mode: RoundingMode) -> Self {
      let value = $crate::float::maths::algebraic::hypot::<(E, M, C)>(self.word(), other.word());
      Self::of_word($crate::float::maths::finish::<(E, M, C)>(value, mode))
    }

    /// Returns `sqrt(self^2 + other^2)`, the exact value rounded once to nearest, ties to even.
    ///
    /// See [`hypot_round`](Self::hypot_round) for the rules on overflow, NaNs, infinities, zeros
    /// and unsupported [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn hypot(&self, other: &Self) -> Self {
      self.hypot_round(other, RoundingMode::HalfEven)
    }

    /// Returns `1 / sqrt(self)`, the exact value rounded once with `mode`.
    ///
    /// A zero gives the infinity of its sign, whatever the mode, or the NaN with that sign in a
    /// format without infinities, and positive infinity gives `+0`. Any other negative value,
    /// negative infinity included, gives the default NaN. A NaN comes back quieted. An unsupported
    /// [`X87`](crate::X87) operand gives the default NaN.
    #[must_use]
    #[inline]
    pub const fn recip_sqrt_round(&self, mode: RoundingMode) -> Self {
      let value = $crate::float::maths::algebraic::recip_sqrt::<(E, M, C)>(self.word());
      Self::of_word($crate::float::maths::finish::<(E, M, C)>(value, mode))
    }

    /// Returns `1 / sqrt(self)`, the exact value rounded once to nearest, ties to even.
    ///
    /// See [`recip_sqrt_round`](Self::recip_sqrt_round) for the rules on zeros, infinities,
    /// negative values, NaNs and unsupported [`X87`](crate::X87) operands.
    #[must_use]
    #[inline]
    pub const fn recip_sqrt(&self) -> Self {
      self.recip_sqrt_round(RoundingMode::HalfEven)
    }
  };
}

pub(in crate::float) use float_maths_methods;
