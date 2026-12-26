//! The traits of `num-traits` on [`Float`]: the conversions of the small formats against those of
//! `num-traits` and of the compiler for the same value in an `f64`; the rules and the wide formats
//! as literals; and every method against the inherent item of its name.

use core::fmt::Debug;

use ::num_traits::{
  AsPrimitive, Bounded, ConstOne, ConstZero, Euclid, FloatConst, FromPrimitive, Inv, MulAdd,
  MulAddAssign, Num, One, Signed, ToPrimitive, Zero, float::TotalOrder,
};
use karat::{
  Decimal, Float, ParseFloatErrorKind, RoundingMode, X87,
  aliases::{f16, f128},
  bf16, dec, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80,
  typenum::{U2, U15, U20, U64},
  u2048,
};

/// Fails to compile if `$ty` implements `$trait`: `item` then belongs to two impls, and nothing
/// says which is meant.
macro_rules! assert_not_implemented {
  ($($ty:ty: $trait:path;)+) => {$(
    const _: fn() = || {
      trait Once<A> {
        fn item() {}
      }
      impl<T: ?Sized> Once<()> for T {}
      impl<T: ?Sized + $trait> Once<u8> for T {}
      let _ = <$ty as Once<_>>::item;
    };
  )+};
}

assert_not_implemented! {
  // No arithmetic without a NaN.
  f6e2m3: Zero;
  f6e3m2: Num;
  f4e2m1: FloatConst;
  // An overflow is an infinity or a NaN.
  f16: ::num_traits::Unsigned;
  f16: ::num_traits::PrimInt;
  // It has no infinity, from which a search for a minimum could start.
  f8e4m3: ::num_traits::float::FloatCore;
  // No functions without a NaN.
  f6e2m3: ::num_traits::Pow<i32>;
}

#[cfg(feature = "std")]
assert_not_implemented! {
  f8e4m3: ::num_traits::Float;
}

/// What the encodings of the largest exponent field are.
#[derive(Clone, Copy)]
enum Top {
  InfinityAndNan,
  Nan,
  Numbers,
}

/// The value of the encoding `bits` of a format with `exponent` and `significand` bits, which an
/// `f64` holds, from the definition of the format.
fn value_of(bits: u32, exponent: u32, significand: u32, top: Top) -> f64 {
  let fraction = bits & ((1 << significand) - 1);
  let field = (bits >> significand) & ((1 << exponent) - 1);
  let last = field == (1 << exponent) - 1;
  let magnitude = match top {
    Top::InfinityAndNan if last && fraction == 0 => f64::INFINITY,
    Top::InfinityAndNan if last => f64::NAN,
    Top::Nan if last && fraction == (1 << significand) - 1 => f64::NAN,
    _ => {
      // A subnormal number has the exponent of the smallest normal one, and no leading bit.
      let leading = if field == 0 { 0 } else { 1 << significand };
      let bias = (1i32 << (exponent - 1)) - 1;
      let power = field.max(1) as i32 - bias - significand as i32;
      f64::from(leading | fraction) * f64::from_bits(((1023 + power) as u64) << 52)
    }
  };
  if bits >> (exponent + significand) == 0 {
    magnitude
  } else {
    -magnitude
  }
}

/// Asserts that `$x`, whose value is the `f64` `$value`, converts into each integer as that does.
macro_rules! assert_integers {
  ($x:ident, $value:ident; $($to:ident $int:ident)+) => {$(
    assert_eq!(ToPrimitive::$to(&$x), ToPrimitive::$to(&$value), "{} of {}", stringify!($to), $value);
    let cast: $int = $x.as_();
    assert_eq!(cast, $value as $int, "{} as {}", $value, stringify!($int));
  )+};
}

/// Every encoding of each format whose values an `f64` holds.
macro_rules! small_formats {
  ($($test:ident: $format:ident $repr:ident, $exponent:literal $significand:literal $top:ident;)+) => {$(
    #[test]
    fn $test() {
      for bits in 0..1u32 << (1 + $exponent + $significand) {
        let x = $format::from_bits(bits as $repr);
        let value = value_of(bits, $exponent, $significand, Top::$top);
        assert_integers!(x, value;
          to_isize isize to_i8 i8 to_i16 i16 to_i32 i32 to_i64 i64 to_i128 i128
          to_usize usize to_u8 u8 to_u16 u16 to_u32 u32 to_u64 u64 to_u128 u128);
        let single = ToPrimitive::to_f32(&x).unwrap();
        let double = ToPrimitive::to_f64(&x).unwrap();
        if value.is_nan() {
          assert!(single.is_nan() && double.is_nan(), "{bits:#x}");
        } else {
          assert_eq!(single.to_bits(), (value as f32).to_bits(), "{bits:#x}");
          assert_eq!(double.to_bits(), value.to_bits(), "{bits:#x}");
        }
        let as_single: f32 = x.as_();
        let as_double: f64 = x.as_();
        if value.is_nan() {
          assert!(as_single.is_nan() && as_double.is_nan(), "{bits:#x}");
        } else {
          assert_eq!(as_single.to_bits(), (value as f32).to_bits(), "{bits:#x}");
          assert_eq!(as_double.to_bits(), value.to_bits(), "{bits:#x}");
        }
      }
    }
  )+};
}

small_formats! {
  f16_converts_as_its_value: f16 u16, 5 10 InfinityAndNan;
  bf16_converts_as_its_value: bf16 u16, 8 7 InfinityAndNan;
  f8e4m3_converts_as_its_value: f8e4m3 u8, 4 3 Nan;
  f8e5m2_converts_as_its_value: f8e5m2 u8, 5 2 InfinityAndNan;
  f6e2m3_converts_as_its_value: f6e2m3 u8, 2 3 Numbers;
  f6e3m2_converts_as_its_value: f6e3m2 u8, 3 2 Numbers;
  f4e2m1_converts_as_its_value: f4e2m1 u8, 2 1 Numbers;
}

/// The formats that no native float holds: literals, computed with exact numbers.
#[test]
fn wide_formats_into_the_natives() {
  macro_rules! rows {
    ($($format:ident $bits:literal: $($to:ident $expected:expr),+;)+) => {$($(
      let x = $format::from_bits($bits);
      assert_eq!(ToPrimitive::$to(&x), $expected, "{} of {:#x}", stringify!($to), x.to_bits());
    )+)+};
  }
  rows! {
    // -128.9, whose integer -128 is in range, and -129.
    f80 0xc006_80e6_6666_6666_6666: to_i8 Some(-128), to_i64 Some(-128), to_u8 None;
    f80 0xc006_8100_0000_0000_0000: to_i8 None, to_i16 Some(-129);
    // 2^100, which 64 bits do not hold, and -2^127, the least `i128`.
    f80 0x4063_8000_0000_0000_0000:
      to_i64 None, to_i128 Some(1 << 100), to_u64 None, to_u128 Some(1 << 100);
    f80 0xc07e_8000_0000_0000_0000: to_i64 None, to_i128 Some(i128::MIN), to_u128 None;
    f128 0xc07e_0000_0000_0000_0000_0000_0000_0001: to_i128 None;
    // The largest values below 2^128, and 2^128.
    f80 0x407e_ffff_ffff_ffff_ffff: to_i128 None, to_u128 Some(u128::MAX << 64);
    f128 0x407e_ffff_ffff_ffff_ffff_ffff_ffff_ffff: to_i128 None, to_u128 Some(u128::MAX << 15);
    f80 0x407f_8000_0000_0000_0000: to_u128 None;
    // Just below 2^64.
    f128 0x403e_ffff_ffff_ffff_ffff_ffff_ffff_fffe:
      to_i64 None, to_i128 Some((1 << 64) - 1), to_u64 Some(u64::MAX);
    // -0.875, a pseudo-denormal, an unnormal and an infinity.
    f80 0xbffe_e000_0000_0000_0000: to_i8 Some(0), to_u8 Some(0), to_u128 Some(0);
    f80 0x0000_8000_0000_0000_0000: to_u8 Some(0), to_f64 Some(0.0);
    f80 0xbfff_0000_0000_0000_0000: to_i8 None, to_u128 None;
    f80 0xffff_8000_0000_0000_0000: to_i128 None, to_f32 Some(f32::NEG_INFINITY);
    // 1 + 2^-24 and a little more: through an `f64`, a tie that gives 1.
    f80 0x3fff_8000_0080_0000_0001: to_f32 Some(1.0 + f32::EPSILON);
    f128 0x3fff_0000_0100_0000_0000_0000_0000_0001: to_f32 Some(1.0 + f32::EPSILON);
    // `MAX` and `MIN`, beyond every `f64`.
    f80 0x7ffe_ffff_ffff_ffff_ffff: to_u128 None, to_f64 Some(f64::INFINITY);
    f128 0xfffe_ffff_ffff_ffff_ffff_ffff_ffff_ffff:
      to_i128 None, to_f32 Some(f32::NEG_INFINITY), to_f64 Some(f64::NEG_INFINITY);
  }
}

#[test]
fn wide_formats_as_the_native_floats() {
  macro_rules! rows {
    ($($format:ident $bits:literal => $single:literal, $double:literal;)+) => {$(
      let x = $format::from_bits($bits);
      let (single, double): (f32, f64) = (x.as_(), x.as_());
      assert_eq!(
        (single.to_bits(), double.to_bits()),
        ($single, $double),
        "{:#x}",
        x.to_bits()
      );
    )+};
  }
  rows! {
    f80 0x3fff_8000_0080_0000_0001 => 0x3f80_0001, 0x3ff0_0000_1000_0000;
    f128 0x3fff_0000_0100_0000_0000_0000_0000_0001 => 0x3f80_0001, 0x3ff0_0000_1000_0000;
    f80 0x3ffb_cccc_cccc_cccc_cccd => 0x3dcc_cccd, 0x3fb9_9999_9999_999a;
    f80 0x7ffe_ffff_ffff_ffff_ffff => 0x7f80_0000, 0x7ff0_0000_0000_0000;
  }
}

/// A format with infinities takes every number, and another one only those that it holds after the
/// rounding: `FromPrimitive`, `cast`, which is `NumCast`, and `as_`.
#[test]
fn from_the_natives() {
  macro_rules! rows {
    ($($from:ident $n:expr => $($format:ident $expected:expr, $cast:literal),+;)+) => {$($(
      let x = <$format as FromPrimitive>::$from($n);
      assert_eq!(x.map(|x| x.to_bits()), $expected, "{} of {}", stringify!($format), $n);
      let x: Option<$format> = ::num_traits::cast($n);
      assert_eq!(x.map(|x| x.to_bits()), $expected, "{} cast from {}", stringify!($format), $n);
      let x: $format = $n.as_();
      assert_eq!(x.to_bits(), $cast, "{} as {}", $n, stringify!($format));
    )+)+};
  }
  rows! {
    // The limits of the formats, a tie at each, and the first number beyond.
    from_u16 464u16 => f8e4m3 Some(0x7e), 0x7e;
    from_i16 -465i16 => f8e4m3 None, 0xff;
    from_u16 61439u16 => f8e5m2 Some(0x7b), 0x7b;
    from_u16 61440u16 => f8e5m2 Some(0x7c), 0x7c;
    from_u32 65519u32 => f16 Some(0x7bff), 0x7bff;
    from_i32 -65520i32 => f16 Some(0xfc00), 0xfc00;
    from_i8 7i8 => f6e2m3 Some(0x1e), 0x1e, f4e2m1 None, 0x7;
    from_i8 -8i8 => f6e2m3 None, 0x3f, f6e3m2 Some(0x38), 0x38;
    from_u8 30u8 => f6e3m2 None, 0x1f;
    // Rounded to nearest, ties to even.
    from_i32 257i32 => bf16 Some(0x4380), 0x4380;
    from_i32 259i32 => bf16 Some(0x4382), 0x4382;
    from_f64 0.1f64 => f16 Some(0x2e66), 0x2e66, f8e4m3 Some(0x1d), 0x1d, f6e2m3 Some(0x01), 0x01,
      f80 Some(0x3ffb_cccc_cccc_cccc_d000), 0x3ffb_cccc_cccc_cccc_d000;
    // A fraction, a zero with its sign, and what a format can lack.
    from_f32 0.5f32 => f16 Some(0x3800), 0x3800, f4e2m1 Some(0x1), 0x1;
    from_f64 -0.0f64 => f16 Some(0x8000), 0x8000, f6e2m3 Some(0x20), 0x20;
    from_f64 f64::INFINITY => f16 Some(0x7c00), 0x7c00, f8e4m3 None, 0x7f, f6e2m3 None, 0x1f;
    from_f32 f32::NEG_INFINITY => bf16 Some(0xff80), 0xff80, f8e4m3 None, 0xff;
    from_f64 f64::NAN => f16 Some(0x7e00), 0x7e00, f8e4m3 Some(0x7f), 0x7f, f6e2m3 None, 0x00;
    from_f64 1e300f64 => f8e5m2 Some(0x7c), 0x7c, f8e4m3 None, 0x7f, f6e3m2 None, 0x1f;
    // Large `f64` values with a fraction: keeps the lower side of `INTEGERS` at `2^53`.
    from_f64 16777216.5f64 => f80 Some(0x4017_8000_0040_0000_0000), 0x4017_8000_0040_0000_0000,
      f128 Some(0x4017_0000_0080_0000_0000_0000_0000_0000),
      0x4017_0000_0080_0000_0000_0000_0000_0000;
    from_f64 4503599627370495.5f64 => f80 Some(0x4032_ffff_ffff_ffff_f800),
      0x4032_ffff_ffff_ffff_f800, f128 Some(0x4032_ffff_ffff_ffff_f000_0000_0000_0000),
      0x4032_ffff_ffff_ffff_f000_0000_0000_0000;
    // Each of these is rounded twice through an `f64`, or refused above 64 bits.
    from_u64 (1u64 << 60) + (1 << 52) + 1 => bf16 Some(0x5d81), 0x5d81;
    from_i64 i64::MAX => f80 Some(0x403d_ffff_ffff_ffff_fffe), 0x403d_ffff_ffff_ffff_fffe,
      f128 Some(0x403d_ffff_ffff_ffff_fffc_0000_0000_0000),
      0x403d_ffff_ffff_ffff_fffc_0000_0000_0000;
    from_i128 i128::MIN => f128 Some(0xc07e_0000_0000_0000_0000_0000_0000_0000),
      0xc07e_0000_0000_0000_0000_0000_0000_0000;
    from_u128 u128::MAX - (1 << 16) => f128 Some(0x407e_ffff_ffff_ffff_ffff_ffff_ffff_fffe),
      0x407e_ffff_ffff_ffff_ffff_ffff_ffff_fffe;
    from_u128 (1u128 << 100) + 1 => f128 Some(0x4063_0000_0000_0000_0000_0000_0000_1000),
      0x4063_0000_0000_0000_0000_0000_0000_1000;
  }
}

/// Every method of `FromPrimitive`, `cast` and `as_`, against the conversions of the format.
#[test]
fn every_native_goes_through_its_own_conversion() {
  macro_rules! check {
    ($format:ident $infinities:literal: $($from:ident $native:ident)+) => {$(
      let few = [0u8, 1, 5, 99].map(|n| -> $native { n.as_() });
      for n in few.into_iter().chain([$native::MIN, $native::MAX]) {
        let rounded = $format::round_from(n, RoundingMode::HalfEven);
        let checked = $format::checked_from(n, RoundingMode::HalfEven);
        let expected = if $infinities { Some(rounded) } else { checked }.map(|x| x.to_bits());
        let x = <$format as FromPrimitive>::$from(n);
        assert_eq!(x.map(|x| x.to_bits()), expected, "{} of {n}", stringify!($format));
        let x: Option<$format> = ::num_traits::cast(n);
        assert_eq!(x.map(|x| x.to_bits()), expected, "{} cast from {n}", stringify!($format));
        let x: $format = n.as_();
        assert_eq!(x.to_bits(), rounded.to_bits(), "{n} as {}", stringify!($format));
      }
    )+};
    ($($format:ident $infinities:literal),+) => {$(
      check!($format $infinities:
        from_isize isize from_i8 i8 from_i16 i16 from_i32 i32 from_i64 i64 from_i128 i128
        from_usize usize from_u8 u8 from_u16 u16 from_u32 u32 from_u64 u64 from_u128 u128
        from_f32 f32 from_f64 f64);
    )+};
  }
  check!(f16 true, bf16 true, f80 true, f128 true, f8e5m2 true);
  check!(f8e4m3 false, f6e2m3 false, f6e3m2 false, f4e2m1 false);
}

/// `ToPrimitive` hands a wider source over cut, and the conversions of its type round it once.
#[test]
fn num_cast_cuts_a_wider_source() {
  // 1 + 2^-63, an `f80`, is 1 as an `f64`.
  let x = f80::from_bits(0x3fff_8000_0000_0000_0001);
  let y: f128 = ::num_traits::cast(x).unwrap();
  assert_eq!(y.to_bits(), f128::ONE.to_bits());
  let y: f128 = x.cast();
  assert_eq!(y.to_bits(), 0x3fff_0000_0000_0000_0002_0000_0000_0000);

  // The integral digits of a decimal, from 2^53 on.
  type Amount = Decimal<U20, U2>;
  let y = <f128 as ::num_traits::NumCast>::from(dec!(9007199254740993.75 as Amount)).unwrap();
  assert_eq!(y.to_bits(), 0x4034_0000_0000_0000_0800_0000_0000_0000);

  // An integer beyond the range of `f64`.
  assert!(<f128 as ::num_traits::NumCast>::from(u2048::MAX).is_none());
}

/// Between two formats of [`Float`], and into and out of a storage of bytes.
#[test]
fn as_primitive_between_floats() {
  fn cast<S: AsPrimitive<T>, T: Copy + 'static>(source: S) -> T {
    source.as_()
  }
  let small: f8e4m3 = cast(f16::from_bits(0x3c01));
  assert_eq!(small.to_bits(), 0x38);
  let beyond: f8e4m3 = cast(f16::MAX);
  assert_eq!(beyond.to_bits(), 0x7f);
  let nan: f6e2m3 = cast(f16::from_bits(0xfe01));
  assert_eq!(nan.to_bits(), 0x00);
  let nan: f16 = cast(f8e4m3::from_bits(0xff));
  assert_eq!(nan.to_bits(), 0xfe00);

  type Packed = Float<U15, U64, X87, [u8; 10]>;
  let packed: Packed = cast(1.0f64);
  assert_eq!(packed.to_le_bytes(), f80::ONE.to_le_bytes());
  let wide: f128 = cast(packed);
  assert_eq!(wide.to_bits(), f128::ONE.to_bits());
  assert_eq!(cast::<Packed, i64>(packed), 1);
  assert_eq!(
    ::num_traits::cast::<u8, Packed>(1).map(|x| x.to_bits()),
    Some(packed.to_bits())
  );
}

/// The results of the methods of the arithmetic traits, called through the traits.
fn results<T>(x: T, y: T, z: T) -> [T; 14]
where
  T: Copy + Num + Signed + Euclid + Inv<Output = T> + MulAdd<Output = T> + MulAddAssign,
  for<'a> &'a T: Inv<Output = T>,
{
  let mut fused = x;
  fused.mul_add_assign(y, z);
  let (quotient, remainder) = Euclid::div_rem_euclid(&x, &y);
  let (mut zero, mut one) = (x, x);
  zero.set_zero();
  one.set_one();
  [
    zero,
    one,
    T::zero(),
    T::one(),
    Signed::abs(&x),
    Signed::signum(&x),
    Signed::abs_sub(&x, &y),
    Inv::inv(x),
    Inv::inv(&x),
    MulAdd::mul_add(x, y, z),
    fused,
    quotient,
    remainder,
    Euclid::div_euclid(&x, &y) + Euclid::rem_euclid(&x, &y),
  ]
}

/// The answers of the predicates of the traits.
fn answers<T: Num + Signed>(x: T) -> [bool; 4] {
  [x.is_zero(), x.is_one(), x.is_positive(), x.is_negative()]
}

/// The arithmetic traits, against the inherent items, by the bits. No method panics, whatever the
/// operands are.
#[test]
fn arithmetic_is_that_of_the_format() {
  macro_rules! check {
    ($($format:ident)+) => {$({
      let operands = [
        $format::ZERO, $format::NEG_ZERO, $format::ONE, $format::NEG_ONE, $format::MAX, $format::MIN,
        $format::MIN_POSITIVE_SUBNORMAL, $format::EPSILON, $format::NAN,
        $format::round_from(5, RoundingMode::HalfEven), $format::round_from(-3, RoundingMode::HalfEven),
      ];
      let z = $format::round_from(-7, RoundingMode::HalfEven);
      for x in operands {
        for y in operands {
          let difference = if x <= y { $format::ZERO } else { x - y };
          let fused = $format::mul_add(&x, &y, &z);
          let (quotient, remainder) = ($format::div_euclid(&x, &y), $format::rem_euclid(&x, &y));
          let expected = [
            $format::ZERO, $format::ONE, $format::ZERO, $format::ONE, $format::abs(&x),
            $format::signum(&x), difference, $format::recip(&x), $format::recip(&x), fused, fused,
            quotient, remainder, quotient + remainder,
          ];
          assert_eq!(
            results(x, y, z).map(|x| x.to_bits()),
            expected.map(|x| x.to_bits()),
            "{} {x:?} {y:?}",
            stringify!($format)
          );
          assert_eq!(TotalOrder::total_cmp(&x, &y), $format::total_cmp(&x, &y));
        }
        let expected = [
          $format::is_zero(&x),
          x == $format::ONE,
          $format::is_sign_positive(&x),
          $format::is_sign_negative(&x),
        ];
        assert_eq!(answers(x), expected, "{} {x:?}", stringify!($format));
      }
      assert_eq!(<$format as ConstZero>::ZERO.to_bits(), $format::ZERO.to_bits());
      assert_eq!(<$format as ConstOne>::ONE.to_bits(), $format::ONE.to_bits());
    })+};
  }
  check!(f16 bf16 f80 f128 f8e4m3 f8e5m2);

  // The rules that are not those of the integers.
  assert!(Signed::is_positive(&f16::ZERO) && Signed::is_negative(&f16::NEG_ZERO));
  assert!(Zero::is_zero(&f16::NEG_ZERO) && !One::is_one(&f16::NAN));
  assert_eq!(Signed::abs_sub(&f16::NEG_ONE, &f16::ONE).to_bits(), 0x0000);
  assert_eq!(Signed::abs_sub(&f8e4m3::MAX, &f8e4m3::MIN).to_bits(), 0x7f);
}

#[test]
fn bounds_and_the_total_order_are_on_every_format() {
  fn limits<T: Bounded + TotalOrder>() -> (T, T) {
    assert!(T::min_value().total_cmp(&T::max_value()).is_lt());
    (T::min_value(), T::max_value())
  }
  macro_rules! check {
    ($($format:ident)+) => {$(
      let (min, max) = limits::<$format>();
      assert_eq!((min.to_bits(), max.to_bits()), ($format::MIN.to_bits(), $format::MAX.to_bits()));
    )+};
  }
  check!(f16 bf16 f80 f128 f8e4m3 f8e5m2 f6e2m3 f6e3m2 f4e2m1);
}

#[test]
fn constants_are_those_of_the_format() {
  macro_rules! check {
    ($($format:ident)+) => {$(
      check!(@names $format: E FRAC_1_PI FRAC_1_SQRT_2 FRAC_2_PI FRAC_2_SQRT_PI FRAC_PI_2 FRAC_PI_3
        FRAC_PI_4 FRAC_PI_6 FRAC_PI_8 LN_10 LN_2 LOG10_2 LOG10_E LOG2_10 LOG2_E PI SQRT_2 TAU);
    )+};
    (@names $format:ident: $($name:ident)+) => {$(
      assert_eq!(
        <$format as FloatConst>::$name().to_bits(),
        $format::$name.to_bits(),
        "{}::{}",
        stringify!($format),
        stringify!($name)
      );
    )+};
  }
  check!(f16 bf16 f80 f128 f8e4m3 f8e5m2);

  // The quotient of the rounded logarithms, which `num-traits` divides, is 0x42a4.
  assert_eq!(<f16 as FloatConst>::LOG2_10().to_bits(), 0x42a5);
}

/// `c[0] + x * (c[1] + x * (c[2] + ..))`, every step rounded.
fn horner<T: Num + Copy>(coefficients: &[T], x: T) -> T {
  coefficients
    .iter()
    .rev()
    .fold(T::zero(), |sum, &c| sum * x + c)
}

/// One generic function in each format with arithmetic: `0.75 - 1.5 * x + 0.375 * x^2 + 3 * x^3` at
/// 1.25, which is 5.3203125.
#[test]
fn generic_code_runs_in_every_format() {
  macro_rules! check {
    ($($format:ident $expected:literal;)+) => {$(
      let coefficients = [0.75, -1.5, 0.375, 3.0].map($format::from_f64);
      let sum = horner(&coefficients, $format::from_f64(1.25));
      assert_eq!(sum.to_bits(), $expected, "{}", stringify!($format));
    )+};
  }
  check! {
    f16 0x4552;
    bf16 0x40aa;
    f80 0x4001_aa40_0000_0000_0000;
    f128 0x4001_5480_0000_0000_0000_0000_0000_0000;
    f8e4m3 0x4a;
    f8e5m2 0x45;
  }
}

#[test]
fn ten_is_the_only_radix() {
  fn kind<T: Num<FromStrRadixErr = karat::ParseFloatError> + Debug>(
    text: &str,
    radix: u32,
  ) -> ParseFloatErrorKind {
    T::from_str_radix(text, radix).unwrap_err().kind()
  }
  assert_eq!(
    <f16 as Num>::from_str_radix("-1.5e1", 10)
      .unwrap()
      .to_bits(),
    0xcb80
  );
  assert_eq!(
    <f128 as Num>::from_str_radix("inf", 10).unwrap().to_bits(),
    f128::INFINITY.to_bits()
  );
  assert_eq!(
    kind::<f8e4m3>("inf", 10),
    ParseFloatErrorKind::Unrepresentable
  );
  assert_eq!(kind::<f80>("", 10), ParseFloatErrorKind::Empty);
  for radix in [0, 1, 2, 9, 11, 16, 36, 37, u32::MAX] {
    for text in ["1", "ff", "", "1.0"] {
      assert_eq!(
        kind::<f80>(text, radix),
        ParseFloatErrorKind::UnsupportedRadix,
        "{text} {radix}"
      );
    }
  }
}
