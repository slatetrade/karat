//! Rounding modes and the rule that applies them.

use core::{cmp::Ordering, fmt};

/// How to round a value that lies between two representable results.
///
/// [`Decimal::round_to`](crate::Decimal::round_to) rounds to fewer fraction digits,
/// [`Decimal::quantize`](crate::Decimal::quantize) rounds to a multiple of a step,
/// [`Decimal::div_round`](crate::Decimal::div_round) rounds a quotient,
/// [`Decimal::round_significant`](crate::Decimal::round_significant) rounds to a number of
/// significant digits, and [`Decimal::round_from_f64`](crate::Decimal::round_from_f64) and
/// [`Decimal::shortest_from_f64`](crate::Decimal::shortest_from_f64), with their `f32` forms, round
/// a float to the fraction digits of a type. The conversions and the roundings of
/// [`Float`](crate::Float) take a mode too, and round in base 2. Each takes the mode as an
/// argument; there is no default mode. In every mode, a value that is already representable is
/// returned unchanged, and a negative value that rounds to zero gives zero, which has no sign. A
/// [`Float`](crate::Float) keeps its sign: it rounds to `-0`.
///
/// The modes are those of Java's `RoundingMode` without `UNNECESSARY`, whose part an exact
/// conversion such as [`try_convert`](crate::Decimal::try_convert) plays, and all eight of the
/// General Decimal Arithmetic specification. Rounded to no fraction digits:
///
/// | Value | `Up` | `Down` | `Ceiling` | `Floor` | `HalfUp` | `HalfDown` | `HalfEven` | `Up05` |
/// |---|---|---|---|---|---|---|---|---|
/// | 5.5 | 6 | 5 | 6 | 5 | 6 | 5 | 6 | 6 |
/// | 2.5 | 3 | 2 | 3 | 2 | 3 | 2 | 2 | 2 |
/// | 1.6 | 2 | 1 | 2 | 1 | 2 | 2 | 2 | 1 |
/// | 1.1 | 2 | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
/// | 1.0 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
/// | 0.1 | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 1 |
/// | -0.1 | -1 | 0 | 0 | -1 | 0 | 0 | 0 | -1 |
/// | -1.0 | -1 | -1 | -1 | -1 | -1 | -1 | -1 | -1 |
/// | -1.1 | -2 | -1 | -1 | -2 | -1 | -1 | -1 | -1 |
/// | -1.6 | -2 | -1 | -1 | -2 | -2 | -2 | -2 | -1 |
/// | -2.5 | -3 | -2 | -2 | -3 | -3 | -2 | -2 | -2 |
/// | -5.5 | -6 | -5 | -5 | -6 | -6 | -5 | -6 | -6 |
///
/// ```
/// use karat::{
///   Decimal, RoundingMode,
///   typenum::{U0, U1},
/// };
///
/// let value: Decimal<U1, U1> = "-2.5".parse()?;
/// let rounded: Decimal<U1, U0> = value.round_to(RoundingMode::HalfEven)?;
/// assert_eq!(rounded.to_string(), "-2");
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
///
/// Rounding twice can give another result than rounding once, unless the first rounding is
/// [`Up05`](Self::Up05):
///
/// ```
/// use karat::{
///   Decimal, RoundingMode,
///   typenum::{U1, U2, U3},
/// };
///
/// let value: Decimal<U1, U3> = "2.449".parse()?;
/// let twice: Decimal<U1, U2> = value.round_to(RoundingMode::HalfUp)?;
/// let twice: Decimal<U1, U1> = twice.round_to(RoundingMode::HalfUp)?;
/// assert_eq!(twice.to_string(), "2.5");
///
/// let first: Decimal<U1, U2> = value.round_to(RoundingMode::Up05)?;
/// assert_eq!(first.to_string(), "2.44");
/// let then: Decimal<U1, U1> = first.round_to(RoundingMode::HalfUp)?;
/// let once: Decimal<U1, U1> = value.round_to(RoundingMode::HalfUp)?;
/// assert_eq!(then, once);
/// assert_eq!(once.to_string(), "2.4");
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundingMode {
  /// Away from zero.
  Up,
  /// Toward zero, which truncates.
  Down,
  /// Toward positive infinity.
  Ceiling,
  /// Toward negative infinity.
  Floor,
  /// To the nearer result; a tie goes away from zero.
  HalfUp,
  /// To the nearer result; a tie goes toward zero.
  HalfDown,
  /// To the nearer result; a tie goes to the even one, which is the result whose last digit is
  /// even for [`round_to`](crate::Decimal::round_to), [`div_round`](crate::Decimal::div_round) and
  /// a float read with a mode, the result whose last kept digit is even for
  /// [`round_significant`](crate::Decimal::round_significant), the multiple with the even quotient
  /// for [`quantize`](crate::Decimal::quantize), and for a [`Float`](crate::Float) the result whose
  /// last bit is 0. Also known as banker's rounding.
  HalfEven,
  /// Away from zero if the last digit of the result rounded toward zero is 0 or 5, and toward zero
  /// otherwise: `ROUND_05UP` of the General Decimal Arithmetic specification. The digit is the last
  /// kept one for [`round_to`](crate::Decimal::round_to),
  /// [`round_significant`](crate::Decimal::round_significant) and a float read with a mode, the
  /// last digit of the quotient for [`div_round`](crate::Decimal::div_round), and the last decimal
  /// digit of the number of steps for [`quantize`](crate::Decimal::quantize).
  ///
  /// A result that is not exact thus never ends in 0 or 5, so rounding it again to fewer digits, in
  /// any mode, gives what rounding the exact value once gives. This holds for the roundings at a
  /// power of ten: `round_to`, `div_round`, `round_significant`, the two readings of a float, and
  /// `quantize` with a step `10^-k`. This makes it the mode for an intermediate result that a later
  /// step rounds again.
  ///
  /// In base 2, as a [`Float`](crate::Float) rounds, the last digit is a bit, and the rule reads:
  /// away from zero if it is 0. An inexact result is then always odd, which is known as rounding
  /// to odd.
  Up05,
}

impl RoundingMode {
  /// Returns `true` if this value is of type `Up`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_up(&self) -> bool {
    matches!(self, Self::Up)
  }

  /// Returns `true` if this value is of type `Down`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_down(&self) -> bool {
    matches!(self, Self::Down)
  }

  /// Returns `true` if this value is of type `Ceiling`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_ceiling(&self) -> bool {
    matches!(self, Self::Ceiling)
  }

  /// Returns `true` if this value is of type `Floor`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_floor(&self) -> bool {
    matches!(self, Self::Floor)
  }

  /// Returns `true` if this value is of type `HalfUp`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_half_up(&self) -> bool {
    matches!(self, Self::HalfUp)
  }

  /// Returns `true` if this value is of type `HalfDown`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_half_down(&self) -> bool {
    matches!(self, Self::HalfDown)
  }

  /// Returns `true` if this value is of type `HalfEven`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_half_even(&self) -> bool {
    matches!(self, Self::HalfEven)
  }

  /// Returns the string representation of the rounding mode.
  #[inline(always)]
  pub const fn as_str(&self) -> &'static str {
    match self {
      Self::Up => "up",
      Self::Down => "down",
      Self::Ceiling => "ceiling",
      Self::Floor => "floor",
      Self::HalfUp => "halfup",
      Self::HalfDown => "halfdown",
      Self::HalfEven => "halfeven",
      Self::Up05 => "up05",
    }
  }

  /// Returns `true` if this value is of type `Up05`. Returns `false` otherwise
  #[must_use]
  #[inline]
  pub const fn is_up05(&self) -> bool {
    matches!(self, Self::Up05)
  }
}

impl fmt::Display for RoundingMode {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self.as_str(), f)
  }
}

mod sealed {
  /// Seals [`RoundingPolicy`](super::RoundingPolicy) so only this crate's policy markers implement
  /// it.
  pub trait SealedRoundingPolicy {}
}

/// A type-level rounding policy fixing a [`RoundingMode`] in [`Rounded`](crate::Rounded).
///
/// The eight unit marker types — [`Up`], [`Down`], [`Ceiling`], [`Floor`], [`HalfUp`],
/// [`HalfDown`], [`HalfEven`], and [`Up05`] — each implement this trait with their corresponding
/// [`RoundingMode`] variant.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait RoundingPolicy: sealed::SealedRoundingPolicy {
  /// The [`RoundingMode`] applied by this policy.
  const MODE: RoundingMode;
}

macro_rules! rounding_policies {
  ($($(#[doc = $doc:literal])+ $name:ident => $mode:ident),+ $(,)?) => {$(
    $(#[doc = $doc])+
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct $name;

    impl sealed::SealedRoundingPolicy for $name {}

    impl RoundingPolicy for $name {
      const MODE: RoundingMode = RoundingMode::$mode;
    }
  )+};
}

rounding_policies! {
  /// Rounding policy for [`RoundingMode::Up`] (away from zero).
  Up => Up,
  /// Rounding policy for [`RoundingMode::Down`] (toward zero).
  Down => Down,
  /// Rounding policy for [`RoundingMode::Ceiling`] (toward positive infinity).
  Ceiling => Ceiling,
  /// Rounding policy for [`RoundingMode::Floor`] (toward negative infinity).
  Floor => Floor,
  /// Rounding policy for [`RoundingMode::HalfUp`] (nearest, ties away from zero).
  HalfUp => HalfUp,
  /// Rounding policy for [`RoundingMode::HalfDown`] (nearest, ties toward zero).
  HalfDown => HalfDown,
  /// Rounding policy for [`RoundingMode::HalfEven`] (nearest, ties to even; banker's rounding).
  HalfEven => HalfEven,
  /// Rounding policy for [`RoundingMode::Up05`] (away from zero if the last kept digit is 0 or 5).
  Up05 => Up05,
}

/// Returns `true` if `mode` rounds a quotient one step away from zero.
///
/// The quotient is that of a division rounded toward zero, so the exact value lies between it and
/// the next quotient away from zero. `negative` is the sign of the dividend, which the quotient
/// loses when it is zero. `remainder_is_zero` tells whether the division is exact. `half` compares
/// the magnitude of the remainder `r` with its distance to the divisor `d`, `|r|` with `d - |r|`,
/// which is twice the remainder against the divisor without overflow: `Less` puts the value nearer
/// the quotient, `Greater` nearer the next one, and `Equal` halfway between. `quotient_is_odd` is
/// the parity of the quotient's magnitude. `quotient_ends_in_0_or_5` tells whether the last decimal
/// digit of the quotient's magnitude is 0 or 5; only [`RoundingMode::Up05`] reads it.
///
/// For a divisor `10^k`, `half` is what decimal implementations read from the first dropped digit
/// and whether any later dropped digit is nonzero; the comparison works for any divisor, which
/// `quantize` needs.
#[inline(always)]
pub(crate) const fn increments(
  mode: RoundingMode,
  negative: bool,
  remainder_is_zero: bool,
  half: Ordering,
  quotient_is_odd: bool,
  quotient_ends_in_0_or_5: bool,
) -> bool {
  if remainder_is_zero {
    return false;
  }
  match mode {
    RoundingMode::Up => true,
    RoundingMode::Down => false,
    RoundingMode::Ceiling => !negative,
    RoundingMode::Floor => negative,
    RoundingMode::HalfUp => !matches!(half, Ordering::Less),
    RoundingMode::HalfDown => matches!(half, Ordering::Greater),
    RoundingMode::HalfEven => match half {
      Ordering::Less => false,
      Ordering::Equal => quotient_is_odd,
      Ordering::Greater => true,
    },
    RoundingMode::Up05 => quotient_ends_in_0_or_5,
  }
}

#[cfg(all(test, not(any(karat_test_floats, karat_test_storage))))]
mod tests;
