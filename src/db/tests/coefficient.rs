//! The coefficients of [`Coefficient`]: every one of small types in both directions, the limits of
//! 18 digits, the types beyond them, which only read, and what the integer does not say.

use core::fmt::Debug;

use num_bigint::BigInt;
// Only the heap storages name it.
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::U256;
use typenum::{IsLessOrEqual, LeEq, U0, U1, U2, U4, U8, U10, U11, U12, U17, U18};

use super::of_coefficient;
use crate::{
  Decimal, FixedDecimal, HalfEven, Rounded,
  db::{Coefficient, CoefficientValue, DbError, sealed::FitsCoefficient},
  i256, u1024,
};

/// The value that `text` writes.
fn parsed<T: FixedDecimal>(text: &str) -> T {
  text.parse().expect("a value of the type")
}

/// Asserts that `value` has the coefficient `coefficient`, and that this reads as `value`.
#[inline(never)]
#[track_caller]
fn assert_coefficient<T>(value: T, coefficient: i64)
where
  T: CoefficientValue + PartialEq + Debug,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  let stored = Coefficient(value);
  assert_eq!(stored.to_i64(), coefficient, "{stored:?}");
  assert_eq!(Coefficient::try_from_i64(coefficient), Ok(stored));
}

/// Asserts that `coefficient` does not read as a `T`, with `error`.
#[inline(never)]
#[track_caller]
fn assert_refused<T: CoefficientValue + PartialEq + Debug>(coefficient: i64, error: DbError) {
  let read = Coefficient::<T>::try_from_i64(coefficient);
  assert_eq!(read, Err(error), "{coefficient}");
}

/// Checks every coefficient of the decimal `T`, of at most four digits, and the ones beside them.
#[inline(never)]
fn check_every_coefficient<T>()
where
  T: CoefficientValue + FixedDecimal,
  T::Digits: IsLessOrEqual<U18>,
  LeEq<T::Digits, U18>: FitsCoefficient,
{
  let limit = 10i64.pow(T::DIGITS);
  let min = if T::SIGNED { 1 - limit } else { 0 };
  for coefficient in min..limit {
    assert_coefficient::<T>(of_coefficient(&BigInt::from(coefficient)), coefficient);
  }
  assert_refused::<T>(limit, DbError::OutOfRange);
  let below = if T::SIGNED {
    DbError::OutOfRange
  } else {
    DbError::Negative
  };
  assert_refused::<T>(min - 1, below);
}

#[test]
fn every_coefficient_of_small_types() {
  check_every_coefficient::<Decimal<U1, U0>>();
  check_every_coefficient::<Decimal<U0, U1, u8>>();
  check_every_coefficient::<Decimal<U1, U1>>();
  check_every_coefficient::<Decimal<U0, U2, u8>>();
  check_every_coefficient::<Decimal<U2, U1, i256>>();
  check_every_coefficient::<Decimal<U1, U2, u1024>>();
  check_every_coefficient::<Decimal<U2, U2>>();
  check_every_coefficient::<Decimal<U0, U4, u16>>();
}

/// The coefficient of the largest and the smallest value of 18 digits, in each storage that is
/// used for them, and the first ones beyond.
#[test]
fn the_limits_of_eighteen_digits() {
  const MAX: i64 = 999_999_999_999_999_999;

  macro_rules! check {
    ($($ty:ty: $min:literal => $below:ident;)+) => {$(
      assert_coefficient::<$ty>(<$ty as FixedDecimal>::max_value(), MAX);
      assert_coefficient::<$ty>(<$ty as FixedDecimal>::min_value(), $min);
      assert_refused::<$ty>(MAX + 1, DbError::OutOfRange);
      assert_refused::<$ty>(i64::MAX, DbError::OutOfRange);
      assert_refused::<$ty>($min - 1, DbError::$below);
      assert_refused::<$ty>(i64::MIN, DbError::$below);
    )+};
  }
  check! {
    Decimal<U10, U8>: -999_999_999_999_999_999 => OutOfRange;
    Decimal<U18, U0>: -999_999_999_999_999_999 => OutOfRange;
    Decimal<U1, U17, i128>: -999_999_999_999_999_999 => OutOfRange;
    Decimal<U10, U8, i256>: -999_999_999_999_999_999 => OutOfRange;
    Decimal<U10, U8, u64>: 0 => Negative;
    Decimal<U0, U18, u1024>: 0 => Negative;
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::boxed::Box;

    use crate::{Int, Uint};

    check! {
      Decimal<U10, U8, Int<U256, Box<[u64; 4]>>>: -999_999_999_999_999_999 => OutOfRange;
      Decimal<U10, U8, Uint<U256, Box<[u64; 4]>>>: 0 => Negative;
    }
  }
}

/// A sum can be longer than its rows, so a type of more digits reads, though it does not write.
#[test]
fn more_digits_only_read() {
  let read = Coefficient::<Decimal<U11, U8>>::try_from_i64;
  assert_eq!(
    read(i64::MAX),
    Ok(Coefficient(parsed("92233720368.54775807")))
  );
  assert_eq!(
    read(i64::MIN),
    Ok(Coefficient(parsed("-92233720368.54775808")))
  );
  let read = Coefficient::<Decimal<U12, U8, u1024>>::try_from_i64;
  assert_eq!(
    read(i64::MAX),
    Ok(Coefficient(parsed("92233720368.54775807")))
  );
  assert_eq!(read(-1), Err(DbError::Negative));
}

/// The integer says neither its scale nor what it counts.
#[test]
fn an_integer_shows_no_scale() {
  let total = Coefficient(parsed::<Decimal<U10, U8>>("116.5")).to_i64();
  assert_eq!(total, 11_650_000_000);
  let other = Coefficient::<Decimal<U8, U10>>::try_from_i64(total);
  assert_eq!(other, Ok(Coefficient(parsed("1.165"))));
  let whole = Coefficient::<Decimal<U10, U8>>::try_from_i64(12);
  assert_eq!(whole, Ok(Coefficient(parsed("0.00000012"))));
}

/// A `Rounded` has the coefficient of the decimal in it, and the adapter gives it back.
#[test]
fn rounded_decimals_and_conversions() {
  type Amount = Decimal<U10, U8>;
  type Price = Rounded<Amount, HalfEven>;

  let amount: Amount = parsed("2.5");
  assert_coefficient(amount, 250_000_000);
  assert_coefficient(Price::new(amount), 250_000_000);
  assert_refused::<Price>(1_000_000_000_000_000_000, DbError::OutOfRange);

  assert_eq!(Coefficient::<Amount>::from(amount).into_inner(), amount);
  assert_eq!(Amount::from(Coefficient(amount)), amount);
  let price = Price::new(amount);
  assert_eq!(Price::from(Coefficient(price)), price);
  assert_eq!(Coefficient::<Amount>::default(), Coefficient(Amount::ZERO));
  assert!(Coefficient(amount) > Coefficient(Amount::ZERO));
}
