//! Tests for the methods of the storages and for [`FloatMaths`]: every function of the list against
//! the function itself.

use typenum::{U2, U3, U4, U5, U7, U8, U10, U15, U64, U112};

use super::{
  super::{
    BF16, F8E4M3, F8E5M2, F16, F32, F64, F80, F128, StoragePattern, arithmetic::parity_pairs,
  },
  rounded,
};
use crate::{
  BinaryFloat, Float, FloatMaths, Ieee, NanOnly, RoundingMode, X87,
  bigint::MODES,
  float::{
    format::{Binary32, Binary64},
    maths::{
      self,
      methods::{float_functions, float_pairs},
    },
  },
};

/// The second operand of a function that has one: `$value`, or a small integer from the bits `$y`.
macro_rules! second {
  ($operand:ident, $y:ident, $value:expr) => {
    $value
  };
  ($operand:ident, $integer:ty, $y:ident, $value:expr) => {
    <$integer>::from($y as i8)
  };
}

/// Compares the methods and the items of the trait with the function itself, for the operands `$x`
/// and `$y`, which `$a` and `$b` hold as floats. `$float` is the type with the methods, or the
/// trait for a type that has none.
macro_rules! compare_functions {
  ([$float:ident, $format:ident, $x:ident, $y:ident, $a:ident, $b:ident, $bits:ident] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    let value = maths::$module::$function::<$format>(
      $x $(, second!($operand $(, $integer)?, $y, $y))?
    );
    let expected = rounded::<$format>(value);
    assert_eq!(stringify!($round), concat!(stringify!($function), "_round"));
    for (index, mode) in MODES.into_iter().enumerate() {
      let method =
        $float::$round(&$a $(, second!($operand $(, $integer)?, $y, &$b))?, mode);
      assert_eq!($bits(method), expected[index], stringify!($round));
      let item =
        FloatMaths::$round(&$a $(, second!($operand $(, $integer)?, $y, &$b))?, mode);
      assert_eq!($bits(item), expected[index], stringify!($round));
      if matches!(mode, RoundingMode::HalfEven) {
        let method =
          $float::$function(&$a $(, second!($operand $(, $integer)?, $y, &$b))?);
        assert_eq!($bits(method), expected[index], stringify!($function));
        let item =
          FloatMaths::$function(&$a $(, second!($operand $(, $integer)?, $y, &$b))?);
        assert_eq!($bits(item), expected[index], stringify!($function));
      }
    }
  )+};
}

/// As [`compare_functions`], for the functions that give two numbers.
macro_rules! compare_pairs {
  ([$float:ident, $format:ident, $x:ident, $a:ident, $bits:ident] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal;
  )+) => {$(
    let (first, second) = maths::$module::$function::<$format>($x);
    let expected = [rounded::<$format>(first), rounded::<$format>(second)];
    assert_eq!(stringify!($round), concat!(stringify!($function), "_round"));
    let check = |(first, second), index: usize, name: &str| {
      let results = [$bits(first), $bits(second)];
      assert_eq!(results, expected.map(|results| results[index]), "{name}");
    };
    for (index, mode) in MODES.into_iter().enumerate() {
      check($float::$round(&$a, mode), index, stringify!($round));
      check(FloatMaths::$round(&$a, mode), index, stringify!($round));
      if matches!(mode, RoundingMode::HalfEven) {
        check($float::$function(&$a), index, stringify!($function));
        check(FloatMaths::$function(&$a), index, stringify!($function));
      }
    }
  )+};
}

/// Compares the methods that give the exceptions too with the function itself, rounded with them,
/// for the operands of [`compare_functions`].
macro_rules! compare_statuses {
  ([$float:ident, $format:ident, $x:ident, $y:ident, $a:ident, $b:ident, $bits:ident] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal
      $(, $operand:ident $(: $integer:ty)?)?;
  )+) => {$(
    let value = maths::$module::$function::<$format>(
      $x $(, second!($operand $(, $integer)?, $y, $y))?
    );
    assert_eq!(stringify!($status), concat!(stringify!($function), "_status"));
    for mode in MODES {
      let (result, raised) =
        $float::$status(&$a $(, second!($operand $(, $integer)?, $y, &$b))?, mode);
      let expected = maths::finish_status::<$format>(value, mode);
      assert_eq!(($bits(result), raised), expected, stringify!($status));
    }
  )+};
}

/// As [`compare_statuses`], for the functions that give two numbers.
macro_rules! compare_pair_statuses {
  ([$float:ident, $format:ident, $x:ident, $a:ident, $bits:ident] $(
    $(#[$rules:meta])+
    $module:ident::$function:ident => $round:ident, $status:ident, $value:literal;
  )+) => {$(
    let (first, second) = maths::$module::$function::<$format>($x);
    assert_eq!(stringify!($status), concat!(stringify!($function), "_status"));
    for mode in MODES {
      let ((sin, cos), raised) = $float::$status(&$a, mode);
      let (first, of_first) = maths::finish_status::<$format>(first, mode);
      let (second, of_second) = maths::finish_status::<$format>(second, mode);
      assert_eq!(($bits(sin), $bits(cos)), (first, second), stringify!($status));
      assert_eq!(raised, of_first | of_second, stringify!($status));
    }
  )+};
}

macro_rules! check_storage {
  ($name:ident, $e:ty, $m:ty, $c:ty, $storage:ty, $pairs:expr) => {
    fn $name(pairs: &[(u128, u128)]) {
      type F = Float<$e, $m, $c, $storage>;
      type S = ($e, $m, $c);
      let float = |bits: u128| <F as BinaryFloat>::from_bits(StoragePattern::from_u128(bits));
      let bits = |value: F| BinaryFloat::to_bits(&value).to_u128();
      #[inline(never)]
      fn results(x: u128, y: u128, a: F, b: F, bits: impl Fn(F) -> u128) {
        float_functions!(compare_functions![F, S, x, y, a, b, bits]);
        float_pairs!(compare_pairs![F, S, x, a, bits]);
      }
      #[inline(never)]
      fn exceptions(x: u128, y: u128, a: F, b: F, bits: impl Fn(F) -> u128) {
        float_functions!(compare_statuses![F, S, x, y, a, b, bits]);
        float_pairs!(compare_pair_statuses![F, S, x, a, bits]);
      }
      for &(x, y) in pairs {
        let (a, b) = (float(x), float(y));
        results(x, y, a, b, bits);
        exceptions(x, y, a, b, bits);
      }
    }
    $name($pairs);
  };
}

/// The items of the trait for `f32` and `f64`, which have no methods of ours.
macro_rules! check_native {
  ($name:ident, $float:ident, $word:ident, $format:ident, $pairs:expr) => {
    #[inline(never)]
    fn $name(pairs: &[(u128, u128)]) {
      let float = |bits: u128| $float::from_bits(bits as $word);
      let bits = |value: $float| u128::from(value.to_bits());
      for &(x, y) in pairs {
        let (a, b) = (float(x), float(y));
        float_functions!(compare_functions![FloatMaths, $format, x, y, a, b, bits]);
        float_pairs!(compare_pairs![FloatMaths, $format, x, a, bits]);
      }
    }
    $name($pairs);
  };
}

#[test]
fn every_item_of_the_native_types() {
  let pairs = parity_pairs(F32, 67);
  check_native!(native_f32, f32, u32, Binary32, &pairs);
  let pairs = parity_pairs(F64, 68);
  check_native!(native_f64, f64, u64, Binary64, &pairs);
}

#[test]
fn every_storage_and_the_trait() {
  let pairs = parity_pairs(F8E4M3, 61);
  check_storage!(e4m3_u8, U4, U3, NanOnly, u8, &pairs);
  check_storage!(e4m3_u8_1, U4, U3, NanOnly, [u8; 1], &pairs);
  let pairs = parity_pairs(F8E5M2, 62);
  check_storage!(e5m2_u8, U5, U2, Ieee, u8, &pairs);
  let pairs = parity_pairs(BF16, 63);
  check_storage!(bf16_u16, U8, U7, Ieee, u16, &pairs);
  let pairs = parity_pairs(F16, 64);
  check_storage!(f16_u16, U5, U10, Ieee, u16, &pairs);
  check_storage!(f16_u32, U5, U10, Ieee, u32, &pairs);
  check_storage!(f16_u64, U5, U10, Ieee, u64, &pairs);
  check_storage!(f16_u8_3, U5, U10, Ieee, [u8; 3], &pairs);
  let pairs = parity_pairs(F80, 65);
  check_storage!(f80_u128, U15, U64, X87, u128, &pairs);
  check_storage!(f80_u8_10, U15, U64, X87, [u8; 10], &pairs);
  check_storage!(f80_u16_5, U15, U64, X87, [u16; 5], &pairs);
  let pairs = parity_pairs(F128, 66);
  check_storage!(f128_u128, U15, U112, Ieee, u128, &pairs);
  check_storage!(f128_u32_4, U15, U112, Ieee, [u32; 4], &pairs);
  check_storage!(f128_u64_2, U15, U112, Ieee, [u64; 2], &pairs);
  check_storage!(f128_u128_1, U15, U112, Ieee, [u128; 1], &pairs);
}
