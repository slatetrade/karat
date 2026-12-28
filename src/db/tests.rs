//! The adapters of `karat::db` and their error: the bytes in [`ordered`] and the texts in [`text`],
//! each against its definition over `num-bigint`, which shares no code with this crate; and here
//! the types and the values at which both are checked, the types that the adapters do not hold, and
//! the error.

use core::{
  error::Error,
  fmt::{self, Debug},
  str::FromStr,
};
use std::{boxed::Box, format, string::ToString, vec, vec::Vec};

use num_bigint::{BigInt, Sign};
// Only `check_heap!` names it, so it has the `cfg` of that macro.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
use typenum::U59;
use typenum::{
  U0, U1, U2, U4, U5, U7, U8, U9, U10, U12, U18, U19, U21, U39, U58, U63, U64, U65, U77, U78, U96,
  U97, U116, U127, U128, U129, U135, U154, U155, U173, U174, U192, U193, U211, U212, U231, U232,
  U250, U251, U256, U269, U270, U288, U289, U307, U308, U1000, U1024, U4096, Unsigned,
};

use crate::{
  Decimal, FixedDecimal, HalfEven, Int, NonZeroOf, Rounded, Scaled, Uint,
  bigint::{floats::Words, tier},
  db::{CanonicalText, CoefficientValue, DbError, OrderedBytes, OrderedValue, TextValue},
  i192, i256, i320, i384, i448, i512, i576, i640, i704, i768, i832, i896, i960, i1024, u192, u256,
  u320, u384, u448, u512, u576, u640, u704, u768, u832, u896, u960, u1024,
};

mod coefficient;
#[cfg(any(feature = "diesel-mariadb", feature = "diesel-mysql"))]
mod diesel_mysql;
#[cfg(feature = "diesel-postgres")]
mod diesel_postgres;
#[cfg(feature = "postgres-types")]
mod number;
mod ordered;
mod text;

/// The bytes that the hexadecimal digits in `text` write, in which a space can stand between two
/// bytes.
fn hex(text: &str) -> Vec<u8> {
  let digits = text.replace(' ', "");
  (0..digits.len())
    .step_by(2)
    .map(|k| u8::from_str_radix(&digits[k..k + 2], 16).expect("two hexadecimal digits"))
    .collect()
}

/// Fails to compile if `$ty` implements `$trait`: `item` then belongs to two impls, and nothing
/// says which is meant.
macro_rules! assert_not_implemented {
  ($ty:ty: $trait:path) => {
    const _: fn() = || {
      trait Once<A> {
        fn item() {}
      }
      impl<T: ?Sized> Once<()> for T {}
      impl<T: ?Sized + $trait> Once<u8> for T {}
      let _ = <$ty as Once<_>>::item;
    };
  };
}

// Neither form would bring back the scale of the text.
assert_not_implemented!(Scaled<Decimal<U12, U8>>: OrderedValue);
assert_not_implemented!(Scaled<Decimal<U12, U8>>: TextValue);
assert_not_implemented!(Rounded<Scaled<Decimal<U12, U8>>, HalfEven>: OrderedValue);
assert_not_implemented!(Rounded<Scaled<Decimal<U12, U8>>, HalfEven>: TextValue);
// A native integer is stored as the integer of its width.
assert_not_implemented!(u64: OrderedValue);
assert_not_implemented!(u64: TextValue);
// The scale of a coefficient is that of the type, and an integer is stored as itself.
assert_not_implemented!(Scaled<Decimal<U10, U8>>: CoefficientValue);
assert_not_implemented!(Rounded<Scaled<Decimal<U10, U8>>, HalfEven>: CoefficientValue);
assert_not_implemented!(Int<U64>: CoefficientValue);
assert_not_implemented!(i64: CoefficientValue);

/// The checks of one adapter, which the lists of types below run for each type.
trait Check {
  /// Checks the decimal `T`.
  fn decimal<T: OrderedValue + TextValue + FixedDecimal>();

  /// Checks the integer `T`, of `bits` bits, signed if `signed` and without zero if `nonzero`.
  fn integer<T>(bits: u32, signed: bool, nonzero: bool)
  where
    T: OrderedValue + TextValue + FromStr<Err: Debug> + PartialEq + Debug;
}

/// Runs `$check` for the four integers of each width and pair of storages, written
/// `Bits: storage of Uint, storage of Int;`.
macro_rules! check_integers {
  ($check:ident; $($bits:ty: $unsigned:ty, $signed:ty;)+) => {$(
    $check::integer::<Uint<$bits, $unsigned>>(<$bits>::U32, false, false);
    $check::integer::<Int<$bits, $signed>>(<$bits>::U32, true, false);
    $check::integer::<NonZeroOf<Uint<$bits, $unsigned>>>(<$bits>::U32, false, true);
    $check::integer::<NonZeroOf<Int<$bits, $signed>>>(<$bits>::U32, true, true);
  )+};
}

/// Runs `$check` for decimals and integers over the heap storages of `$pointer`.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
macro_rules! check_heap {
  ($check:ident, $pointer:ident) => {
    $check::decimal::<Decimal<U12, U8, Int<U256, $pointer<[u64; 4]>>>>();
    $check::decimal::<Decimal<U59, U18, Uint<U256, $pointer<[u64; 4]>>>>();
    $check::decimal::<Decimal<U0, U308, Uint<U1024, $pointer<[u64; 16]>>>>();
    check_integers! { $check;
      U256: $pointer<[u64; 4]>, $pointer<[u64; 4]>;
      U65: $pointer<[u8; 9]>, $pointer<[u32; 3]>;
    }
  };
}

/// Runs `C::decimal` for one decimal of each inline storage, and for 39 digits and few digits in a
/// wide storage. Under Miri, stops after the native storages.
fn check_decimals<C: Check>() {
  C::decimal::<Decimal<U1, U1, i8>>();
  C::decimal::<Decimal<U0, U4, i16>>();
  C::decimal::<Decimal<U5, U4, i32>>();
  C::decimal::<Decimal<U10, U8, i64>>();
  C::decimal::<Decimal<U19, U19, i128>>();
  C::decimal::<Decimal<U1, U1, u8>>();
  C::decimal::<Decimal<U2, U2, u16>>();
  C::decimal::<Decimal<U0, U9, u32>>();
  C::decimal::<Decimal<U10, U9, u64>>();
  C::decimal::<Decimal<U19, U19, u128>>();
  if tier().is_miri() {
    return;
  }
  C::decimal::<Decimal<U39, U18, i192>>();
  C::decimal::<Decimal<U58, U18, i256>>();
  C::decimal::<Decimal<U96, U0, i320>>();
  C::decimal::<Decimal<U97, U18, i384>>();
  C::decimal::<Decimal<U116, U18, i448>>();
  C::decimal::<Decimal<U135, U18, i512>>();
  C::decimal::<Decimal<U155, U18, i576>>();
  C::decimal::<Decimal<U174, U18, i640>>();
  C::decimal::<Decimal<U193, U18, i704>>();
  C::decimal::<Decimal<U212, U18, i768>>();
  C::decimal::<Decimal<U232, U18, i832>>();
  C::decimal::<Decimal<U251, U18, i896>>();
  C::decimal::<Decimal<U270, U18, i960>>();
  C::decimal::<Decimal<U0, U307, i1024>>();
  C::decimal::<Decimal<U289, U18, i1024>>();
  C::decimal::<Decimal<U39, U18, u192>>();
  C::decimal::<Decimal<U77, U0, u256>>();
  C::decimal::<Decimal<U78, U18, u320>>();
  C::decimal::<Decimal<U97, U18, u384>>();
  C::decimal::<Decimal<U116, U18, u448>>();
  C::decimal::<Decimal<U0, U154, u512>>();
  C::decimal::<Decimal<U173, U0, u576>>();
  C::decimal::<Decimal<U192, U0, u640>>();
  C::decimal::<Decimal<U211, U0, u704>>();
  C::decimal::<Decimal<U231, U0, u768>>();
  C::decimal::<Decimal<U250, U0, u832>>();
  C::decimal::<Decimal<U269, U0, u896>>();
  C::decimal::<Decimal<U288, U0, u960>>();
  C::decimal::<Decimal<U308, U0, u1024>>();
  C::decimal::<Decimal<U0, U308, u1024>>();
  C::decimal::<Decimal<U21, U18, i192>>();
  C::decimal::<Decimal<U12, U8, i256>>();
  C::decimal::<Decimal<U12, U8, u1024>>();
}

/// Runs `C::integer` for the four integers of every inline storage and width in the list. Under
/// Miri, stops after the arrays of `U65`.
fn check_all_integers<C: Check>() {
  check_integers! { C;
    U7: u8, i8;
    U9: u16, i16;
    U18: u32, i32;
    U63: u64, i64;
    U64: u64, i64;
    U65: u128, i128;
    U127: u128, i128;
    U128: u128, i128;
    U65: [u8; 9], [u8; 9];
    U65: [u64; 4], [u64; 4];
  }
  if tier().is_miri() {
    return;
  }
  check_integers! { C;
    U129: [u8; 17], [u8; 17];
    U129: [u16; 9], [u16; 9];
    U129: [u32; 5], [u32; 5];
    U129: [u64; 3], [u64; 3];
    U129: [u128; 2], [u128; 2];
    U256: [u8; 32], [u8; 32];
    U256: [u16; 16], [u16; 16];
    U256: [u32; 8], [u32; 8];
    U256: [u64; 4], [u64; 4];
    U256: [u128; 2], [u128; 2];
    U1000: [u64; 16], [u64; 16];
    U1024: [u64; 16], [u64; 16];
    U4096: [u64; 64], [u64; 64];
  }
}

/// Runs `C` for decimals and integers over every heap storage enabled in this build.
fn check_heap_storages<C: Check>() {
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::rc::Rc;
    check_heap!(C, Box);
    check_heap!(C, Rc);
  }
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  {
    use std::sync::Arc;
    check_heap!(C, Arc);
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    use triomphe::Arc;
    check_heap!(C, Arc);
  }
}

/// The value of `T` whose coefficient is `coefficient`, which must be in the range of `T`.
fn of_coefficient<T: FixedDecimal>(coefficient: &BigInt) -> T {
  let text = format!("{coefficient}e-{}", T::FRACTION);
  text.parse().unwrap_or_else(|err| panic!("{text}: {err}"))
}

/// The values at which a type that holds `min` to `max` is checked, in ascending order: the limits,
/// zero, powers of two, at every edge of a byte up to 256 bits and at every edge of a 64-bit limb
/// above, the values next to each of these, and random ones of every length; each also negated.
fn samples(min: &BigInt, max: &BigInt) -> Vec<BigInt> {
  let bits = min.bits().max(max.bits());
  let few = tier().is_miri() || bits > 256;
  let step = if few { 64 } else { 8 };
  let random = if tier().is_miri() { 4 } else { 50 };
  let mut centers = vec![min.clone(), max.clone(), BigInt::ZERO];
  for exp in (0..=bits).step_by(step) {
    centers.push(BigInt::from(1u8) << exp);
    centers.push(BigInt::from(1u8) << (exp + step as u64 - 1));
  }
  let mut words = Words::new(bits);
  for _ in 0..random {
    let bytes: Vec<u8> = (0..=bits / 64)
      .flat_map(|_| words.next().to_le_bytes())
      .collect();
    centers.push(BigInt::from_bytes_le(Sign::Plus, &bytes) >> (words.next() % (bits + 64)));
  }
  let mut values = Vec::new();
  for center in centers {
    for value in [&center - 1u8, &center + 1u8, center] {
      values.extend([-&value, value]);
    }
  }
  values.retain(|value| min <= value && value <= max);
  values.sort();
  values.dedup();
  values
}

#[test]
fn the_error_is_found_among_the_sources() {
  #[derive(Debug)]
  struct Outer<E>(E);

  impl<E> fmt::Display for Outer<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.write_str("outer")
    }
  }

  impl<E: Error + 'static> Error for Outer<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
      Some(&self.0)
    }
  }

  assert_eq!(DbError::find(&DbError::Scale), Some(DbError::Scale));
  assert_eq!(
    DbError::find(&Outer(Outer(DbError::Length))),
    Some(DbError::Length)
  );
  let boxed: Box<dyn Error + Send + Sync> = Box::new(Outer(DbError::Zero));
  assert_eq!(DbError::find(&*boxed), Some(DbError::Zero));
  assert_eq!(DbError::find(&fmt::Error), None);
  assert_eq!(DbError::find(&Outer(fmt::Error)), None);
}

#[test]
fn each_error_has_one_sentence() {
  let cases = [
    (
      DbError::UnexpectedType,
      "the value has a type that this type does not read",
    ),
    (
      DbError::Malformed,
      "the value is not in the form of its type",
    ),
    (
      DbError::NotCanonical,
      "the text is not the canonical text of its value",
    ),
    (
      DbError::Length,
      "the number of bytes is not that of the type",
    ),
    (DbError::Scale, "the bytes have another scale than the type"),
    (DbError::NotANumber, "the value is not a number"),
    (DbError::Infinity, "the value is an infinity"),
    (
      DbError::Negative,
      "the value is negative, and the type is unsigned",
    ),
    (DbError::Zero, "the value is zero, and the type has no zero"),
    (DbError::Inexact, "the type cannot hold the value exactly"),
    (DbError::OutOfRange, "the value is out of range of the type"),
    (
      DbError::ScaleTooLarge,
      "the scale is larger than the form can hold",
    ),
  ];
  for (error, sentence) in cases {
    assert_eq!(error.to_string(), sentence);
  }
}

#[test]
fn each_error_variant_answers_its_own_predicate_alone() {
  type Case = (DbError, fn(&DbError) -> bool);
  let cases: [Case; 12] = [
    (DbError::UnexpectedType, DbError::is_unexpected_type),
    (DbError::Malformed, DbError::is_malformed),
    (DbError::NotCanonical, DbError::is_not_canonical),
    (DbError::Length, DbError::is_length),
    (DbError::Scale, DbError::is_scale),
    (DbError::NotANumber, DbError::is_not_a_number),
    (DbError::Infinity, DbError::is_infinity),
    (DbError::Negative, DbError::is_negative),
    (DbError::Zero, DbError::is_zero),
    (DbError::Inexact, DbError::is_inexact),
    (DbError::OutOfRange, DbError::is_out_of_range),
    (DbError::ScaleTooLarge, DbError::is_scale_too_large),
  ];
  for (i, (value, _)) in cases.iter().enumerate() {
    for (j, (_, predicate)) in cases.iter().enumerate() {
      assert_eq!(predicate(value), i == j, "{value:?}, predicate {j}");
    }
  }
}

#[test]
fn adapters_convert_to_and_from_their_values() {
  fn round_trip<T: Copy + Eq + Debug + From<OrderedBytes<T>> + From<CanonicalText<T>>>(value: T) {
    let bytes = OrderedBytes::from(value);
    assert_eq!(bytes.into_inner(), value);
    assert_eq!(T::from(bytes), value);
    let text = CanonicalText::from(value);
    assert_eq!(text.into_inner(), value);
    assert_eq!(T::from(text), value);
  }

  round_trip(Decimal::<U12, U8>::ONE);
  round_trip(Uint::<U7>::new(5));
  round_trip(Int::<U7>::new(-5));
  round_trip(NonZeroOf::<Uint<U7>>::MIN);
  round_trip(NonZeroOf::<Int<U7>>::MIN);
}
