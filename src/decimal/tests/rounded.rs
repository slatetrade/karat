//! The products and the quotients of [`Rounded`](crate::Rounded), which round once to the fraction
//! digits of their type, against exact integers in `num-bigint`: in every mode, for every storage
//! at its digit limit, for every signed one at the fewest digits that need it, and at the splits of
//! the digits that take another path. The products take every number of 64-bit limbs from 1 to 32,
//! and so do the scaled dividends of the quotients.
//!
//! Each type checks in a function of its own, whose frame holds the values of that type alone, as
//! the tests of the operators do.

use std::{vec, vec::Vec};

use num_bigint::{BigInt, Sign};
use typenum::{
  U0, U1, U2, U4, U9, U10, U18, U19, U20, U38, U39, U57, U58, U60, U76, U77, U96, U115, U134, U153,
  U154, U173, U192, U211, U230, U231, U250, U269, U287, U288, U289, U307, U308,
};

use super::super::rounded::{div_round_coeff, mul_round_coeff};
use crate::{
  Decimal, DivideError, InlineStorage, Layout, RoundingMode,
  bigint::{self, MODES, Value, tier},
  i192, i256, i320, i384, i448, i512, i576, i640, i704, i768, i832, i896, i960, i1024, u192, u256,
  u320, u384, u448, u512, u576, u640, u704, u768, u832, u896, u960, u1024,
};

/// The coefficients at which a type of `digits` digits, `fraction` of them after the point, is
/// checked:
///
/// - one unit of the last digit, and `2^(fraction + 1)` units, by which an odd coefficient of few
///   digits divides halfway between two results;
/// - half of one, whose product with an odd coefficient lies halfway between two results;
/// - the limits, which are odd, and give the widest intermediates;
/// - in an optimized build also zero, one, the values beside the limits, and more negative values.
fn coefficients(digits: u32, fraction: u32, signed: bool) -> Vec<BigInt> {
  let max = bigint::pow10(digits) - 1u8;
  let (one, half) = (bigint::pow10(fraction), bigint::pow10(fraction) / 2u8);
  let mut values = vec![
    BigInt::from(1u8),
    BigInt::from(1u8) << (fraction + 1),
    half.clone(),
    max.clone(),
  ];
  if signed {
    values.extend([BigInt::from(-1), -max.clone()]);
  }
  if tier().is_full() || !signed {
    values.push(&max - 1u8);
  }
  if tier().is_full() {
    values.extend([BigInt::ZERO, one.clone(), &max / 3u8]);
    if signed {
      values.extend([-half, -one, -(&max - 1u8), BigInt::from(-25)]);
    }
  }
  values.retain(|value| value.magnitude() <= max.magnitude());
  values.sort();
  values.dedup();
  values
}

/// `numerator / denominator`, rounded once with `mode`, or `None` outside the range up to `max`,
/// from `-max` for a signed storage and from zero for an unsigned one. Requires a `denominator`
/// that is not zero.
fn rounded(
  numerator: &BigInt,
  denominator: &BigInt,
  max: &BigInt,
  signed: bool,
  mode: RoundingMode,
) -> Option<BigInt> {
  // The oracle takes a positive divisor.
  let value = if denominator.sign() == Sign::Minus {
    bigint::round(&-numerator, &-denominator, mode)
  } else {
    bigint::round(numerator, denominator, mode)
  };
  let min = if signed { -max } else { BigInt::ZERO };
  (min <= value && value <= *max).then_some(value)
}

/// Checks the product and the quotient of every pair of the [`coefficients`] of
/// `Decimal<I, F, R>`, in every mode.
#[inline(never)]
fn check<I, F, R>()
where
  R: Value + InlineStorage,
  (I, F): Layout<R>,
{
  let (digits, fraction) = (Decimal::<I, F, R>::DIGITS, Decimal::<I, F, R>::FRACTION);
  let (max, one) = (bigint::pow10(digits) - 1u8, bigint::pow10(fraction));
  let values: Vec<(R, BigInt)> = coefficients(digits, fraction, R::SIGNED)
    .into_iter()
    .map(|value| (R::from_big(&value).expect("in range"), value))
    .collect();
  for (a, x) in &values {
    for (b, y) in &values {
      let (product, scaled) = (x * y, x * &one);
      for mode in MODES {
        assert_eq!(
          mul_round_coeff::<I, F, R>(*a, *b, mode).map(|value| value.repr.to_big()),
          rounded(&product, &one, &max, R::SIGNED, mode),
          "{x} * {y} at {digits} digits, {fraction} of them after the point, {mode:?}"
        );
        let expected = if y.sign() == Sign::NoSign {
          Err(DivideError::DivisionByZero)
        } else {
          rounded(&scaled, y, &max, R::SIGNED, mode).ok_or(DivideError::OutOfRange)
        };
        assert_eq!(
          div_round_coeff::<I, F, R>(*a, *b, mode).map(|value| value.repr.to_big()),
          expected,
          "{x} / {y} at {digits} digits, {fraction} of them after the point, {mode:?}"
        );
      }
    }
  }
}

macro_rules! check {
  ($($repr:ident: $(($integral:ident, $fraction:ident)),+);+ $(;)?) => {
    $($(check::<$integral, $fraction, $repr>();)+)+
  };
}

/// Without integral digits, each storage at its digit limit: the products of the limits are in
/// range, and the intermediates are the widest of the storage, twice its limbs.
#[test]
fn rounding_at_the_largest_digit_counts() {
  check!(i8: (U0, U2); i64: (U0, U18); u64: (U0, U19); i256: (U0, U76));
  if tier().is_miri() {
    return;
  }
  check!(
    i16: (U0, U4);
    i32: (U0, U9);
    i128: (U0, U38);
    i192: (U0, U57);
    i320: (U0, U96);
    i384: (U0, U115);
    i448: (U0, U134);
    i512: (U0, U153);
    i576: (U0, U173);
    i640: (U0, U192);
    i704: (U0, U211);
    i768: (U0, U230);
    i832: (U0, U250);
    i896: (U0, U269);
    i960: (U0, U288);
    i1024: (U0, U307);
  );
  check!(
    u8: (U0, U2);
    u16: (U0, U4);
    u32: (U0, U9);
    u128: (U0, U38);
    u192: (U0, U57);
    u256: (U0, U77);
    u320: (U0, U96);
    u384: (U0, U115);
    u448: (U0, U134);
    u512: (U0, U154);
    u576: (U0, U173);
    u640: (U0, U192);
    u704: (U0, U211);
    u768: (U0, U231);
    u832: (U0, U250);
    u896: (U0, U269);
    u960: (U0, U288);
    u1024: (U0, U308);
  );
}

/// Each signed storage at the smallest number of digits that needs it, or one more: the product
/// then takes an odd number of limbs from 128 bits up.
#[test]
fn rounding_at_the_smallest_digit_counts() {
  check!(i128: (U1, U19); i192: (U20, U19));
  if tier().is_miri() {
    return;
  }
  check!(
    i8: (U1, U0);
    i16: (U1, U2);
    i32: (U1, U4);
    i64: (U1, U9);
    i128: (U1, U18);
    i192: (U1, U38);
    i256: (U1, U57);
    i320: (U1, U76), (U1, U77);
    i384: (U1, U96);
    i448: (U1, U115);
    i512: (U1, U134);
    i576: (U1, U153), (U1, U154);
    i640: (U1, U173);
    i704: (U1, U192);
    i768: (U1, U211);
    i832: (U1, U230), (U1, U231);
    i896: (U1, U250);
    i960: (U1, U269);
    i1024: (U1, U288);
  );
}

/// With 19 integral digits, storages at their digit limit whose quotients take the numbers of limbs
/// that the other types leave out.
#[test]
fn rounding_with_an_odd_number_of_limbs() {
  if tier().is_miri() {
    return;
  }
  check!(
    i256: (U19, U57);
    i448: (U19, U115);
    i512: (U19, U134);
    i704: (U19, U192);
    i768: (U19, U211);
    i960: (U19, U269);
    i1024: (U19, U288);
  );
}

/// The splits of the digits that take another path: no fraction digits, whose power of ten is one,
/// 19, the most whose power of ten a limb holds, and 20; and a storage much wider than its digits.
#[test]
fn rounding_at_other_splits() {
  check!(i128: (U19, U19), (U18, U20); u320: (U60, U18));
  if tier().is_miri() {
    return;
  }
  check!(
    i8: (U1, U1), (U2, U0);
    u64: (U19, U0), (U10, U9);
    i128: (U38, U0), (U20, U18);
    u256: (U77, U0), (U58, U19);
    i256: (U39, U20);
    i1024: (U307, U0), (U288, U19), (U287, U20), (U1, U1), (U10, U2);
    u1024: (U308, U0), (U289, U19), (U1, U307), (U2, U0);
  );
}
