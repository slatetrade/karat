//! The generator and the shrinking of the floats that the `arbitrary`, `proptest` and `quickcheck`
//! features share, beside `crate::sample`, which holds those of the decimals and the [`Source`] of
//! the random choices.
//!
//! A float is an edge value of its format with probability 1/8, with either sign. Otherwise its
//! bits are uniform, so that every encoding can occur. With uniform bits, half of the `X87`
//! encodings would be unsupported and read as NaN, so seven in eight of those have the integer bit
//! that their exponent asks for.

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use core::num::FpCategory;

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use super::round::{self, Unpacked};
use super::{
  Float,
  format::{Encoding, FloatLayout, FloatRepr, Spec},
  word,
};
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
use crate::RoundingMode;
use crate::{layout::Token, sample::Source};

/// Returns a float drawn from `source` as the module describes.
pub(crate) fn float<E, M, C, R>(source: &mut impl Source) -> Float<E, M, C, R>
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  Float::wrap(R::from_word(bits::<(E, M, C)>(source), Token::new()))
}

/// The most choices that [`float`] draws: the first one, the bytes of a pattern, and for `X87` what
/// becomes of its integer bit. An edge value takes two.
#[cfg(feature = "arbitrary")]
pub(crate) const fn choices<E, M, C, R>() -> usize
where
  R: FloatRepr,
  (E, M, C): FloatLayout<R>,
{
  let bytes = <(E, M, C) as Spec>::BITS.div_ceil(8) as usize;
  let x87 = matches!(<(E, M, C) as Spec>::ENCODING, Encoding::X87);
  1 + bytes + x87 as usize
}

/// The bits of a float of the format `F`, drawn as the module describes.
pub(super) fn bits<F: Spec>(source: &mut impl Source) -> u128 {
  if source.below(8) != 0 {
    return pattern::<F>(source);
  }
  let (edges, count) = edges::<F>();
  // One choice for the value and its sign.
  let choice = source.below(2 * count);
  let sign = if choice.is_multiple_of(2) {
    0
  } else {
    word::neg_zero::<F>()
  };
  sign | edges[(choice / 2) as usize]
}

/// The edge values of `F` without their signs, zero first, and how many there are.
fn edges<F: Spec>() -> ([u128; 9], u32) {
  let mut edges = [
    word::zero::<F>(),
    word::min_positive_subnormal::<F>(),
    word::max_subnormal::<F>(),
    word::min_positive::<F>(),
    word::one::<F>(),
    word::max::<F>(),
    0,
    0,
    0,
  ];
  let count = match F::ENCODING {
    Encoding::FiniteOnly => 6,
    Encoding::NanOnly => {
      edges[6] = word::nan::<F>();
      7
    }
    Encoding::Ieee => {
      edges[6] = word::nan::<F>();
      edges[7] = word::infinity::<F>();
      8
    }
    Encoding::X87 => {
      edges[6] = word::nan::<F>();
      edges[7] = word::infinity::<F>();
      // A pseudo-denormal, which has the value of the smallest normal number.
      edges[8] = 1 << (F::SIGNIFICAND_BITS - 1);
      9
    }
  };
  (edges, count)
}

/// Uniform bits, the most significant byte first, so that a source that runs out leaves the low
/// bits zero.
fn pattern<F: Spec>(source: &mut impl Source) -> u128 {
  let mut bits = 0u128;
  for _ in 0..F::BITS.div_ceil(8) {
    bits = (bits << 8) | u128::from(source.below(256));
  }
  bits &= u128::MAX >> (128 - F::BITS);
  // The integer bit that the exponent asks for, in seven of eight patterns.
  if matches!(F::ENCODING, Encoding::X87) && source.below(8) != 0 {
    let integer = 1u128 << (F::SIGNIFICAND_BITS - 1);
    let field = (bits >> F::SIGNIFICAND_BITS) & ((1 << F::EXPONENT_BITS) - 1);
    if field == 0 {
      bits &= !integer;
    } else {
      bits |= integer;
    }
  }
  bits
}

/// The number `bits` taken apart, or `None` for a zero, an infinity and a NaN.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn number<F: Spec>(bits: u128) -> Option<Unpacked> {
  let value = round::unpack::<F>(bits);
  matches!(value.category, FpCategory::Subnormal | FpCategory::Normal).then_some(value)
}

/// The exponent of the leading bit of the number `value`.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn exponent(value: &Unpacked) -> i32 {
  value.exponent + value.significand.ilog2() as i32
}

/// The canonical bits of `value`, which `F` holds exactly, so that no mode rounds it.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn pack<F: Spec>(value: Unpacked) -> u128 {
  round::convert::<F>(value, RoundingMode::Down).bits
}

/// The candidate at `index` for a value that is no canonical number: for a NaN the default one, for
/// an infinity `+∞` and then the largest number of its sign, and for an x87 pseudo-denormal the
/// canonical encoding of its value. `None` past the last one, and for every other value.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn special<F: Spec>(bits: u128, index: u32) -> Option<u128> {
  let value = round::unpack::<F>(bits);
  // `bits` itself is no candidate, so it stands for none.
  let candidates = match (value.category, F::ENCODING) {
    (FpCategory::Nan, Encoding::Ieee | Encoding::X87 | Encoding::NanOnly) => {
      [word::nan::<F>(), bits]
    }
    (FpCategory::Infinite, Encoding::Ieee | Encoding::X87) => {
      let sign = if value.negative {
        word::neg_zero::<F>()
      } else {
        0
      };
      [word::infinity::<F>(), sign | word::max::<F>()]
    }
    (FpCategory::Subnormal | FpCategory::Normal, _) => [pack::<F>(value), bits],
    _ => [bits, bits],
  };
  candidates
    .into_iter()
    .filter(|&candidate| candidate != bits)
    .nth(index as usize)
}

/// The number `bits` with the `count` highest set bits of its significand alone, or `None` if it
/// has no more than those.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn prefix<F: Spec>(bits: u128, count: u32) -> Option<u128> {
  let value = number::<F>(bits)?;
  if value.significand.count_ones() <= count {
    return None;
  }
  // The set bits below the `count` highest: not zero in any round, as there are more than `count`.
  let mut rest = value.significand;
  for _ in 0..count {
    rest ^= 1 << rest.ilog2();
  }
  Some(pack::<F>(Unpacked {
    significand: value.significand ^ rest,
    ..value
  }))
}

/// The magnitude of the negative number `bits`.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
fn positive<F: Spec>(bits: u128) -> Option<u128> {
  let value = number::<F>(bits)?;
  value.negative.then(|| {
    pack::<F>(Unpacked {
      negative: false,
      ..value
    })
  })
}

/// What [`Search::current`] is.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[derive(Clone, Copy, Debug)]
enum Step {
  /// The failing value, before anything has been tried.
  Start,
  /// `+0`.
  Zero,
  /// The candidate of [`special`] at this index.
  Special(u32),
  /// The failing number with this many of its highest set bits.
  Prefix(u32),
  /// The magnitude of a negative failing number.
  Positive,
  /// The failing number with an exponent nearer to 0.
  Exponent,
  /// The failing value again: every candidate for it has passed.
  Done,
}

/// The search for a simpler failing value.
///
/// Its candidates for a failing value are, in order and without the value itself: `+0`; for a NaN
/// the default NaN, for an infinity `+∞` and then the largest number of its sign, and for an
/// [`X87`](crate::X87) pseudo-denormal the canonical encoding of its value; for a number the
/// highest set bit of its significand alone, then its two highest, and so on; the magnitude of a
/// negative number; and the number with the exponent 0 and then with exponents ever nearer to its
/// own, each halfway from the last one.
///
/// When a candidate fails, the search continues from it without trying a value again that has
/// passed, forgetting the passing exponent only when the sign or the significand changes. At its
/// end `current` stands on the failing value again, which is not necessarily the simplest one.
#[cfg(any(feature = "proptest", feature = "quickcheck"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Search {
  /// The last value known to fail.
  failing: u128,
  /// The value to test.
  pub(crate) current: u128,
  step: Step,
  /// The exponent nearest to that of `failing` at which its sign and significand have passed.
  passing: Option<i32>,
  /// Whether the exponent of `failing` has changed since its prefixes were tried.
  moved: bool,
}

#[cfg(any(feature = "proptest", feature = "quickcheck"))]
impl Search {
  /// Returns a search that starts from `bits`, a value that fails.
  pub(crate) const fn new(bits: u128) -> Self {
    Self {
      failing: bits,
      current: bits,
      step: Step::Start,
      passing: None,
      moved: false,
    }
  }

  /// Returns `true` if `current` is a candidate, and not the failing value.
  #[cfg(feature = "proptest")]
  pub(crate) const fn is_trying(&self) -> bool {
    !matches!(self.step, Step::Start | Step::Done)
  }

  /// Moves to the next candidate after `current` has passed. Returns `false` if there is none:
  /// `current` is then the failing value.
  pub(crate) fn passed<F: Spec>(&mut self) -> bool {
    self.step = match self.step {
      Step::Start => Step::Zero,
      Step::Zero => Step::Special(0),
      Step::Special(index) => Step::Special(index + 1),
      Step::Prefix(count) => Step::Prefix(count + 1),
      Step::Positive => Step::Exponent,
      Step::Exponent => {
        self.passing = number::<F>(self.current).map(|value| exponent(&value));
        Step::Exponent
      }
      Step::Done => return false,
    };
    self.find::<F>()
  }

  /// Takes `current`, which has failed, as the value to simplify, and moves to its first candidate
  /// that has not passed. Returns `false` if there is none.
  #[cfg(feature = "proptest")]
  pub(crate) fn failed<F: Spec>(&mut self) -> bool {
    self.step = match self.step {
      Step::Start => Step::Zero,
      Step::Zero => Step::Done,
      Step::Special(_) => Step::Special(0),
      // The shorter prefixes have passed.
      Step::Prefix(_) => Step::Positive,
      // No positive value has been tried.
      Step::Positive => Step::Prefix(1),
      Step::Exponent => {
        self.moved = true;
        Step::Exponent
      }
      Step::Done => return false,
    };
    if !matches!(self.step, Step::Exponent) {
      // The sign or the significand is another one, with which no exponent has been tried.
      self.passing = None;
    }
    self.failing = self.current;
    self.find::<F>()
  }

  /// Moves `current` to the first candidate for `failing` from `step` on, or, past the last one,
  /// back to `failing`, and returns whether there was one.
  fn find<F: Spec>(&mut self) -> bool {
    loop {
      let candidate = match self.step {
        Step::Zero => (self.failing != 0).then_some(0),
        Step::Special(index) => special::<F>(self.failing, index),
        Step::Prefix(count) => prefix::<F>(self.failing, count),
        Step::Positive => positive::<F>(self.failing),
        Step::Exponent => self.nearer::<F>(),
        Step::Start | Step::Done => {
          self.current = self.failing;
          return false;
        }
      };
      if let Some(candidate) = candidate {
        self.current = candidate;
        return true;
      }
      self.step = match self.step {
        Step::Special(_) => Step::Prefix(1),
        Step::Prefix(_) => Step::Positive,
        Step::Positive => Step::Exponent,
        // The prefixes have not been tried at the new exponent.
        Step::Exponent if self.moved => {
          self.moved = false;
          Step::Prefix(1)
        }
        Step::Exponent | Step::Zero | Step::Start | Step::Done => Step::Done,
      };
    }
  }

  /// The failing number at the exponent halfway between the last one that passed and its own, or at
  /// 0 before one has, or `None` if none lies between them.
  fn nearer<F: Spec>(&self) -> Option<u128> {
    let value = number::<F>(self.failing)?;
    let own = exponent(&value);
    let target = match self.passing {
      None if own == 0 => return None,
      None => 0,
      Some(passing) => {
        let distance = own - passing;
        if distance.abs() <= 1 {
          return None;
        }
        passing + distance / 2
      }
    };
    Some(pack::<F>(Unpacked {
      exponent: value.exponent + target - own,
      ..value
    }))
  }
}
