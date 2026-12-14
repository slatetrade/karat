//! Integration tests for the `num-traits` (`0.2`, `no_std`) feature.
#![cfg(feature = "num-traits")]

use ::num_traits::{
  AsPrimitive, Bounded, CheckedAdd, CheckedDiv, CheckedEuclid, CheckedMul, CheckedNeg, CheckedRem,
  CheckedShl, CheckedShr, CheckedSub, ConstOne, ConstZero, Euclid, FromPrimitive, Num, One, Pow,
  Saturating as NumSaturating, SaturatingAdd, SaturatingMul, SaturatingSub, Signed, ToPrimitive,
  Unsigned, WrappingAdd, WrappingMul, WrappingNeg, WrappingShl, WrappingShr, WrappingSub, Zero,
};
use karat::{
  Decimal, Down, Floor, HalfEven, HalfUp, Int, ParseErrorKind, Rounded, Saturating, Scaled, Uint,
  Up, Wrapping, dec, i0, i1, i7, i200, i256, i1024, n,
  typenum::{U0, U2, U8, U10, U64, U256, U307, U308},
  u0, u1, u7, u200, u256, u1024, u2048,
};

fn assert_generic_unsigned_ring<T>(a: T, b: T, sum: T, prod: T)
where
  T: Unsigned
    + Bounded
    + CheckedAdd
    + CheckedSub
    + CheckedMul
    + CheckedDiv
    + CheckedRem
    + CheckedNeg
    + NumSaturating
    + SaturatingAdd
    + SaturatingSub
    + SaturatingMul
    + ToPrimitive
    + FromPrimitive
    + core::fmt::Debug
    + Clone,
{
  let mut z = T::zero();
  assert!(z.is_zero());
  assert!(!T::one().is_zero());
  assert!(T::one().is_one());
  z.set_one();
  assert!(z.is_one());
  z.set_zero();
  assert!(z.is_zero());

  assert_eq!(CheckedAdd::checked_add(&a, &b), Some(sum.clone()));
  assert_eq!(CheckedSub::checked_sub(&sum, &b), Some(a.clone()));
  assert_eq!(CheckedMul::checked_mul(&a, &b), Some(prod.clone()));
  assert_eq!(CheckedDiv::checked_div(&prod, &b), Some(a.clone()));
  assert_eq!(CheckedRem::checked_rem(&prod, &b), Some(T::zero()));
  assert_eq!(CheckedDiv::checked_div(&a, &T::zero()), None);
  assert_eq!(CheckedRem::checked_rem(&a, &T::zero()), None);
  assert_eq!(CheckedNeg::checked_neg(&T::zero()), Some(T::zero()));
  assert_eq!(CheckedNeg::checked_neg(&T::one()), None);

  assert_eq!(
    NumSaturating::saturating_add(T::max_value(), T::one()),
    T::max_value()
  );
  assert_eq!(
    NumSaturating::saturating_sub(T::min_value(), T::one()),
    T::min_value()
  );
  assert_eq!(
    SaturatingAdd::saturating_add(&T::max_value(), &T::one()),
    T::max_value()
  );
  assert_eq!(
    SaturatingSub::saturating_sub(&T::min_value(), &T::one()),
    T::min_value()
  );
  assert_eq!(
    SaturatingMul::saturating_mul(&T::max_value(), &T::max_value()),
    T::max_value()
  );
}

fn assert_generic_signed_ring<T>(pos: T, neg: T)
where
  T: Signed
    + Bounded
    + CheckedAdd
    + CheckedSub
    + CheckedMul
    + CheckedDiv
    + CheckedRem
    + CheckedNeg
    + NumSaturating
    + SaturatingAdd
    + SaturatingSub
    + SaturatingMul
    + ToPrimitive
    + FromPrimitive
    + core::fmt::Debug
    + Clone,
{
  let zero = T::zero();
  let one = T::one();
  let neg_one = -one.clone();

  assert!(pos.is_positive());
  assert!(!pos.is_negative());
  assert!(!neg.is_positive());
  assert!(neg.is_negative());
  assert!(!zero.is_positive());
  assert!(!zero.is_negative());

  assert_eq!(pos.signum(), one);
  assert_eq!(neg.signum(), neg_one);
  assert_eq!(zero.signum(), zero);
  assert_eq!(neg.abs(), pos);
  assert_eq!(pos.abs(), pos);
  assert_eq!(
    pos.abs_sub(&neg),
    CheckedSub::checked_sub(&pos, &neg).unwrap()
  );
  assert_eq!(neg.abs_sub(&pos), zero);
  assert_eq!(pos.abs_sub(&pos), zero);
}

#[test]
fn uint_identities_bounds_num_and_ops() {
  // Zero-bit unsigned integer (`u0`): only 0 exists.
  assert_eq!(<u0 as ConstZero>::ZERO, u0::ZERO);
  assert!(<u0 as Zero>::zero().is_zero());
  assert_eq!(<u0 as Bounded>::min_value(), u0::ZERO);
  assert_eq!(<u0 as Bounded>::max_value(), u0::ZERO);
  assert_eq!(
    CheckedAdd::checked_add(&u0::ZERO, &u0::ZERO),
    Some(u0::ZERO)
  );
  assert_eq!(
    CheckedSub::checked_sub(&u0::ZERO, &u0::ZERO),
    Some(u0::ZERO)
  );
  assert_eq!(
    CheckedMul::checked_mul(&u0::ZERO, &u0::ZERO),
    Some(u0::ZERO)
  );
  assert_eq!(CheckedDiv::checked_div(&u0::ZERO, &u0::ZERO), None);
  assert_eq!(CheckedRem::checked_rem(&u0::ZERO, &u0::ZERO), None);
  assert_eq!(CheckedNeg::checked_neg(&u0::ZERO), Some(u0::ZERO));
  assert_eq!(CheckedShl::checked_shl(&u0::ZERO, 0), None);
  assert_eq!(CheckedShr::checked_shr(&u0::ZERO, 0), None);
  assert_eq!(WrappingShl::wrapping_shl(&u0::ZERO, 5), u0::ZERO);
  assert_eq!(WrappingShr::wrapping_shr(&u0::ZERO, 5), u0::ZERO);
  assert_eq!(ToPrimitive::to_u64(&u0::ZERO), Some(0u64));
  assert_eq!(<u0 as FromPrimitive>::from_u64(0), Some(u0::ZERO));
  assert_eq!(<u0 as FromPrimitive>::from_u64(1), None);

  // 1-bit unsigned integer (`u1`).
  assert_eq!(<u1 as ConstZero>::ZERO, u1::ZERO);
  assert_eq!(<u1 as ConstOne>::ONE, u1::ONE);
  assert_eq!(<u1 as Bounded>::min_value(), u1::ZERO);
  assert_eq!(<u1 as Bounded>::max_value(), u1::ONE);
  assert_eq!(<u1 as Num>::from_str_radix("1", 2).unwrap(), u1::ONE);
  assert!(<u1 as Num>::from_str_radix("2", 10).is_err());

  // Sub-byte (`u7`), native (`Uint<U64, u64>`), and multi-limb (`u200`, `u256`, `[u8; 32]`).
  assert_generic_unsigned_ring(u7::new(7), u7::new(9), u7::new(16), u7::new(63));
  assert_generic_unsigned_ring(
    Uint::<U64, u64>::new(12),
    Uint::<U64, u64>::new(5),
    Uint::<U64, u64>::new(17),
    Uint::<U64, u64>::new(60),
  );
  assert_generic_unsigned_ring(
    n!(11 as u200),
    n!(13 as u200),
    n!(24 as u200),
    n!(143 as u200),
  );
  assert_generic_unsigned_ring(
    n!(100 as u256),
    n!(25 as u256),
    n!(125 as u256),
    n!(2500 as u256),
  );

  type U256Bytes = Uint<U256, [u8; 32]>;
  assert_generic_unsigned_ring(
    n!(3 as U256Bytes),
    n!(7 as U256Bytes),
    n!(10 as U256Bytes),
    n!(21 as U256Bytes),
  );

  // `Num::from_str_radix` across radices.
  assert_eq!(<u7 as Num>::from_str_radix("1111111", 2).unwrap(), u7::MAX);
  assert_eq!(<u7 as Num>::from_str_radix("7f", 16).unwrap(), u7::MAX);
  assert_eq!(<u7 as Num>::from_str_radix("3j", 36).unwrap(), u7::MAX);
  assert!(<u7 as Num>::from_str_radix("80", 16).is_err());
  assert!(<u7 as Num>::from_str_radix("-1", 10).is_err());
  assert_eq!(
    <u256 as Num>::from_str_radix("ff", 16).unwrap(),
    n!(255 as u256)
  );

  // Checked shifts, wrapping ops, Euclid, CheckedEuclid, and all 4 `Pow<u32>` forms.
  let v = u7::new(100);
  assert_eq!(CheckedShl::checked_shl(&u7::ONE, 6), Some(u7::new(64)));
  assert_eq!(CheckedShl::checked_shl(&u7::ONE, 7), None);
  assert_eq!(CheckedShr::checked_shr(&u7::new(64), 6), Some(u7::ONE));
  assert_eq!(CheckedShr::checked_shr(&u7::new(64), 7), None);

  assert_eq!(WrappingAdd::wrapping_add(&u7::MAX, &u7::ONE), u7::ZERO);
  assert_eq!(WrappingSub::wrapping_sub(&u7::ZERO, &u7::ONE), u7::MAX);
  assert_eq!(
    WrappingMul::wrapping_mul(&u7::new(64), &u7::new(2)),
    u7::ZERO
  );
  assert_eq!(WrappingNeg::wrapping_neg(&u7::ONE), u7::MAX);
  assert_eq!(WrappingShl::wrapping_shl(&u7::ONE, 7), u7::ONE);
  assert_eq!(WrappingShr::wrapping_shr(&u7::new(64), 7), u7::new(64));

  assert_eq!(Euclid::div_euclid(&v, &u7::new(9)), u7::new(11));
  assert_eq!(Euclid::rem_euclid(&v, &u7::new(9)), u7::ONE);
  assert_eq!(
    Euclid::div_rem_euclid(&v, &u7::new(9)),
    (u7::new(11), u7::ONE)
  );
  assert_eq!(
    CheckedEuclid::checked_div_euclid(&v, &u7::new(9)),
    Some(u7::new(11))
  );
  assert_eq!(
    CheckedEuclid::checked_rem_euclid(&v, &u7::new(9)),
    Some(u7::ONE)
  );
  assert_eq!(
    CheckedEuclid::checked_div_rem_euclid(&v, &u7::new(9)),
    Some((u7::new(11), u7::ONE))
  );
  assert_eq!(CheckedEuclid::checked_div_euclid(&v, &u7::ZERO), None);
  assert_eq!(CheckedEuclid::checked_rem_euclid(&v, &u7::ZERO), None);
  assert_eq!(CheckedEuclid::checked_div_rem_euclid(&v, &u7::ZERO), None);

  let base = n!(3 as u256);
  let exp = 4u32;
  let expected = n!(81 as u256);
  assert_eq!(Pow::pow(base, exp), expected);
  assert_eq!(Pow::pow(base, &exp), expected);
  assert_eq!(Pow::pow(&base, exp), expected);
  assert_eq!(Pow::pow(&base, &exp), expected);
}

#[test]
fn int_identities_bounds_num_signed_and_ops() {
  // Zero-bit (`i0`) and 1-bit (`i1`, holds only -1 and 0).
  assert_eq!(<i0 as ConstZero>::ZERO, i0::ZERO);
  assert_eq!(<i0 as Bounded>::min_value(), i0::ZERO);
  assert_eq!(<i0 as Bounded>::max_value(), i0::ZERO);
  assert_eq!(<i1 as ConstZero>::ZERO, i1::ZERO);
  assert_eq!(<i1 as Bounded>::min_value(), i1::new(-1));
  assert_eq!(<i1 as Bounded>::max_value(), i1::ZERO);
  assert_eq!(CheckedNeg::checked_neg(&i1::new(-1)), None);
  assert_eq!(CheckedNeg::checked_neg(&i1::ZERO), Some(i1::ZERO));

  // Signed ring (`i7`, `Int<U64, i64>`, `i200`, `i256`).
  assert_generic_signed_ring(i7::new(15), i7::new(-15));
  assert_generic_signed_ring(Int::<U64, i64>::new(42), Int::<U64, i64>::new(-42));
  assert_generic_signed_ring(n!(12345 as i200), n!(-12345 as i200));
  assert_generic_signed_ring(n!(99999 as i256), n!(-99999 as i256));

  assert_eq!(<i7 as ConstZero>::ZERO, i7::ZERO);
  assert_eq!(<i7 as ConstOne>::ONE, i7::ONE);
  assert_eq!(<i7 as Bounded>::min_value(), i7::MIN);
  assert_eq!(<i7 as Bounded>::max_value(), i7::MAX);
  assert_eq!(<i7 as Num>::from_str_radix("-40", 16).unwrap(), i7::MIN);
  assert_eq!(<i7 as Num>::from_str_radix("3f", 16).unwrap(), i7::MAX);
  assert!(<i7 as Num>::from_str_radix("40", 16).is_err());

  // `MIN / -1` and `CheckedNeg(MIN)` overflow -> `None`.
  let neg_one = i7::new(-1);
  assert_eq!(CheckedNeg::checked_neg(&i7::MIN), None);
  assert_eq!(CheckedDiv::checked_div(&i7::MIN, &neg_one), None);
  assert_eq!(CheckedRem::checked_rem(&i7::MIN, &neg_one), None);
  assert_eq!(CheckedEuclid::checked_div_euclid(&i7::MIN, &neg_one), None);
  assert_eq!(CheckedEuclid::checked_rem_euclid(&i7::MIN, &neg_one), None);
  assert_eq!(
    CheckedEuclid::checked_div_rem_euclid(&i7::MIN, &neg_one),
    None
  );

  // Euclidean division with negative dividend: -7 = (-2) * 4 + 1.
  let neg_seven = i7::new(-7);
  let four = i7::new(4);
  assert_eq!(Euclid::div_euclid(&neg_seven, &four), i7::new(-2));
  assert_eq!(Euclid::rem_euclid(&neg_seven, &four), i7::ONE);
  assert_eq!(
    Euclid::div_rem_euclid(&neg_seven, &four),
    (i7::new(-2), i7::ONE)
  );
  assert_eq!(
    CheckedEuclid::checked_div_rem_euclid(&neg_seven, &four),
    Some((i7::new(-2), i7::ONE))
  );

  // Wrapping & saturating ops on signed bounds.
  assert_eq!(WrappingNeg::wrapping_neg(&i7::MIN), i7::MIN);
  assert_eq!(WrappingAdd::wrapping_add(&i7::MAX, &i7::ONE), i7::MIN);
  assert_eq!(WrappingSub::wrapping_sub(&i7::MIN, &i7::ONE), i7::MAX);
  assert_eq!(WrappingMul::wrapping_mul(&i7::MIN, &neg_one), i7::MIN);
  assert_eq!(WrappingShl::wrapping_shl(&i7::ONE, 7), i7::ONE);
  assert_eq!(WrappingShr::wrapping_shr(&i7::new(-8), 1), i7::new(-4));
  assert_eq!(SaturatingAdd::saturating_add(&i7::MAX, &i7::ONE), i7::MAX);
  assert_eq!(SaturatingSub::saturating_sub(&i7::MIN, &i7::ONE), i7::MIN);
  assert_eq!(SaturatingMul::saturating_mul(&i7::MIN, &neg_one), i7::MAX);
  assert_eq!(NumSaturating::saturating_add(i7::MAX, i7::ONE), i7::MAX);
  assert_eq!(NumSaturating::saturating_sub(i7::MIN, i7::ONE), i7::MIN);

  // All 4 `Pow<u32>` forms on `Int`.
  let base = n!(-3 as i256);
  let exp = 3u32;
  let expected = n!(-27 as i256);
  assert_eq!(Pow::pow(base, exp), expected);
  assert_eq!(Pow::pow(base, &exp), expected);
  assert_eq!(Pow::pow(&base, exp), expected);
  assert_eq!(Pow::pow(&base, &exp), expected);
}

#[test]
fn integer_to_from_and_as_primitive() {
  // All 14 `ToPrimitive` methods on `Uint` and `Int`.
  let u = n!(42 as u256);
  assert_eq!(ToPrimitive::to_isize(&u), Some(42isize));
  assert_eq!(ToPrimitive::to_i8(&u), Some(42i8));
  assert_eq!(ToPrimitive::to_i16(&u), Some(42i16));
  assert_eq!(ToPrimitive::to_i32(&u), Some(42i32));
  assert_eq!(ToPrimitive::to_i64(&u), Some(42i64));
  assert_eq!(ToPrimitive::to_i128(&u), Some(42i128));
  assert_eq!(ToPrimitive::to_usize(&u), Some(42usize));
  assert_eq!(ToPrimitive::to_u8(&u), Some(42u8));
  assert_eq!(ToPrimitive::to_u16(&u), Some(42u16));
  assert_eq!(ToPrimitive::to_u32(&u), Some(42u32));
  assert_eq!(ToPrimitive::to_u64(&u), Some(42u64));
  assert_eq!(ToPrimitive::to_u128(&u), Some(42u128));
  assert_eq!(
    ToPrimitive::to_f32(&u).map(f32::to_bits),
    Some(42.0f32.to_bits())
  );
  assert_eq!(
    ToPrimitive::to_f64(&u).map(f64::to_bits),
    Some(42.0f64.to_bits())
  );

  // Overflow to `None` in `ToPrimitive` (integers + non-finite floats).
  assert_eq!(ToPrimitive::to_u128(&u256::MAX), None);
  assert_eq!(ToPrimitive::to_i128(&u256::MAX), None);
  assert_eq!(ToPrimitive::to_f32(&u256::MAX), None);
  assert!(ToPrimitive::to_f64(&u256::MAX).is_some());
  assert_eq!(ToPrimitive::to_f64(&u2048::MAX), None);

  let neg = n!(-42 as i256);
  assert_eq!(ToPrimitive::to_i8(&neg), Some(-42i8));
  assert_eq!(ToPrimitive::to_u8(&neg), None);
  assert_eq!(ToPrimitive::to_usize(&neg), None);
  assert_eq!(ToPrimitive::to_isize(&neg), Some(-42isize));
  assert_eq!(
    ToPrimitive::to_f32(&neg).map(f32::to_bits),
    Some((-42.0f32).to_bits())
  );
  assert_eq!(
    ToPrimitive::to_f64(&neg).map(f64::to_bits),
    Some((-42.0f64).to_bits())
  );

  // All 14 `FromPrimitive` methods on `Uint` and `Int`.
  assert_eq!(<u256 as FromPrimitive>::from_isize(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_isize(-1), None);
  assert_eq!(<u256 as FromPrimitive>::from_i8(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_i16(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_i32(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_i64(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_i128(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_usize(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_u8(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_u16(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_u32(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_u64(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_u128(42), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_f32(42.75), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_f64(42.75), Some(u));
  assert_eq!(<u256 as FromPrimitive>::from_f64(-0.0), Some(u256::ZERO));
  assert_eq!(<u256 as FromPrimitive>::from_f64(-1.0), None);
  assert_eq!(<u256 as FromPrimitive>::from_f64(f64::NAN), None);
  assert_eq!(<u256 as FromPrimitive>::from_f64(f64::INFINITY), None);
  assert_eq!(<u256 as FromPrimitive>::from_f32(f32::NEG_INFINITY), None);

  assert_eq!(<i7 as FromPrimitive>::from_i32(-64), Some(i7::MIN));
  assert_eq!(<i7 as FromPrimitive>::from_i32(-65), None);
  assert_eq!(<i7 as FromPrimitive>::from_u8(63), Some(i7::MAX));
  assert_eq!(<i7 as FromPrimitive>::from_u8(64), None);
  assert_eq!(<i7 as FromPrimitive>::from_f64(-12.75), Some(i7::new(-12)));
  assert_eq!(<i7 as FromPrimitive>::from_f32(12.75), Some(i7::new(12)));
  assert_eq!(<i7 as FromPrimitive>::from_f64(-65.0), None);

  // Bidirectional `AsPrimitive` (primitives <-> inline Uint/Int and cross Uint/Int).
  let x: u8 = AsPrimitive::as_(u7::new(127));
  assert_eq!(x, 127u8);
  let y: u7 = AsPrimitive::as_(255u8);
  assert_eq!(y, u7::new(127));
  let z: i7 = AsPrimitive::as_(-129i16);
  assert_eq!(z, i7::new(-1));
  let wide: u256 = AsPrimitive::as_(1000u64);
  assert_eq!(wide, n!(1000 as u256));
  let trunc: u8 = AsPrimitive::as_(n!(0x1234 as u256));
  assert_eq!(trunc, 0x34u8);

  // Float `AsPrimitive` uses `as` semantics (infinity on overflow, saturating float->int).
  let inf: f64 = AsPrimitive::as_(u2048::MAX);
  assert!(inf.is_infinite() && inf.is_sign_positive());
  let f_val: f32 = AsPrimitive::as_(i7::new(-10));
  assert_eq!(f_val.to_bits(), (-10.0f32).to_bits());
  let sat_hi: u7 = AsPrimitive::as_(1000.0f64);
  assert_eq!(sat_hi, u7::MAX);
  let sat_lo: u7 = AsPrimitive::as_(-5.0f32);
  assert_eq!(sat_lo, u7::ZERO);
  let sat_nan: i7 = AsPrimitive::as_(f64::NAN);
  assert_eq!(sat_nan, i7::ZERO);

  // Cross `Uint` / `Int` `AsPrimitive`.
  let u_to_u: u7 = AsPrimitive::as_(n!(130 as u256));
  assert_eq!(u_to_u, u7::new(2));
  let u_to_i: i7 = AsPrimitive::as_(u7::MAX);
  assert_eq!(u_to_i, i7::new(-1));
  let i_to_u: u7 = AsPrimitive::as_(i7::new(-1));
  assert_eq!(i_to_u, u7::MAX);
  let i_to_i: i256 = AsPrimitive::as_(i7::new(-5));
  assert_eq!(i_to_i, n!(-5 as i256));
}

#[test]
fn wrapping_and_saturating_wrappers() {
  // `Wrapping<Uint>` and `Wrapping<Int>`.
  assert_eq!(<Wrapping<u7> as ConstZero>::ZERO, Wrapping(u7::ZERO));
  assert_eq!(<Wrapping<u7> as ConstOne>::ONE, Wrapping(u7::ONE));
  assert_eq!(<Wrapping<u7> as Bounded>::min_value(), Wrapping(u7::ZERO));
  assert_eq!(<Wrapping<u7> as Bounded>::max_value(), Wrapping(u7::MAX));
  assert_eq!(
    <Wrapping<u7> as Num>::from_str_radix("7f", 16).unwrap(),
    Wrapping(u7::MAX)
  );

  let mut w = Wrapping(u7::new(10));
  assert!(!w.is_zero());
  w.set_one();
  assert!(w.is_one());
  w.set_zero();
  assert!(w.is_zero());

  fn require_unsigned<T: Unsigned>(v: T) -> T {
    v
  }
  assert_eq!(require_unsigned(Wrapping(u7::ONE)), Wrapping(u7::ONE));
  assert_eq!(require_unsigned(Saturating(u7::ONE)), Saturating(u7::ONE));

  assert_eq!(
    WrappingAdd::wrapping_add(&Wrapping(u7::MAX), &Wrapping(u7::ONE)),
    Wrapping(u7::ZERO)
  );
  assert_eq!(
    WrappingSub::wrapping_sub(&Wrapping(u7::ZERO), &Wrapping(u7::ONE)),
    Wrapping(u7::MAX)
  );
  assert_eq!(
    WrappingMul::wrapping_mul(&Wrapping(u7::new(64)), &Wrapping(u7::new(2))),
    Wrapping(u7::ZERO)
  );
  assert_eq!(
    WrappingNeg::wrapping_neg(&Wrapping(u7::ONE)),
    Wrapping(u7::MAX)
  );

  // `Signed` on `Wrapping<Int>`: `abs(MIN)` wraps to `MIN`, `abs_sub` never panics.
  let w_min = Wrapping(i7::MIN);
  let w_max = Wrapping(i7::MAX);
  assert_eq!(Signed::abs(&w_min), w_min);
  assert_eq!(Signed::abs(&Wrapping(i7::new(-5))), Wrapping(i7::new(5)));
  assert_eq!(Signed::abs_sub(&w_max, &w_min), w_max - w_min);
  assert_eq!(Signed::abs_sub(&w_min, &w_max), Wrapping(i7::ZERO));
  assert_eq!(Signed::signum(&w_min), Wrapping(i7::new(-1)));
  assert_eq!(Signed::signum(&w_max), Wrapping(i7::ONE));
  assert_eq!(Signed::signum(&Wrapping(i7::ZERO)), Wrapping(i7::ZERO));
  assert!(Signed::is_negative(&w_min));
  assert!(Signed::is_positive(&w_max));

  // `Pow<u32>` on `Wrapping` (wraps on overflow, all 4 forms).
  let wb = Wrapping(u7::new(5));
  let exp = 4u32; // 625 mod 128 = 113
  let expected_w = Wrapping(u7::new(113));
  assert_eq!(Pow::pow(wb, exp), expected_w);
  assert_eq!(Pow::pow(wb, &exp), expected_w);
  assert_eq!(Pow::pow(&wb, exp), expected_w);
  assert_eq!(Pow::pow(&wb, &exp), expected_w);

  // `ToPrimitive` / `FromPrimitive` on `Wrapping`.
  assert_eq!(ToPrimitive::to_u8(&Wrapping(u7::new(77))), Some(77u8));
  assert_eq!(
    <Wrapping<u7> as FromPrimitive>::from_u8(77),
    Some(Wrapping(u7::new(77)))
  );
  assert_eq!(<Wrapping<u7> as FromPrimitive>::from_u8(200), None);

  // `Saturating<Uint>` and `Saturating<Int>`.
  assert_eq!(<Saturating<i7> as ConstZero>::ZERO, Saturating(i7::ZERO));
  assert_eq!(<Saturating<i7> as ConstOne>::ONE, Saturating(i7::ONE));
  assert_eq!(
    <Saturating<i7> as Bounded>::min_value(),
    Saturating(i7::MIN)
  );
  assert_eq!(
    <Saturating<i7> as Bounded>::max_value(),
    Saturating(i7::MAX)
  );
  assert_eq!(
    <Saturating<i7> as Num>::from_str_radix("-10", 16).unwrap(),
    Saturating(i7::new(-16))
  );

  // `Signed` on `Saturating<Int>`: `abs(MIN)` saturates to `MAX`.
  let s_min = Saturating(i7::MIN);
  let s_max = Saturating(i7::MAX);
  assert_eq!(Signed::abs(&s_min), s_max);
  assert_eq!(
    Signed::abs(&Saturating(i7::new(-9))),
    Saturating(i7::new(9))
  );
  assert_eq!(Signed::abs_sub(&s_max, &s_min), s_max);
  assert_eq!(Signed::abs_sub(&s_min, &s_max), Saturating(i7::ZERO));
  assert_eq!(Signed::signum(&s_min), Saturating(i7::new(-1)));
  assert!(Signed::is_negative(&s_min));
  assert!(Signed::is_positive(&s_max));

  assert_eq!(
    NumSaturating::saturating_add(Saturating(u7::new(100)), Saturating(u7::new(50))),
    Saturating(u7::MAX)
  );
  assert_eq!(
    NumSaturating::saturating_sub(Saturating(u7::new(10)), Saturating(u7::new(50))),
    Saturating(u7::ZERO)
  );
  assert_eq!(
    SaturatingAdd::saturating_add(&Saturating(u7::new(100)), &Saturating(u7::new(50))),
    Saturating(u7::MAX)
  );
  assert_eq!(
    SaturatingSub::saturating_sub(&Saturating(u7::new(10)), &Saturating(u7::new(50))),
    Saturating(u7::ZERO)
  );
  assert_eq!(
    SaturatingMul::saturating_mul(&Saturating(u7::new(20)), &Saturating(u7::new(20))),
    Saturating(u7::MAX)
  );

  // `Pow<u32>` on `Saturating` (clamps on overflow, all 4 forms).
  let sb = Saturating(u7::new(5));
  let expected_s = Saturating(u7::MAX);
  assert_eq!(Pow::pow(sb, exp), expected_s);
  assert_eq!(Pow::pow(sb, &exp), expected_s);
  assert_eq!(Pow::pow(&sb, exp), expected_s);
  assert_eq!(Pow::pow(&sb, &exp), expected_s);

  assert_eq!(ToPrimitive::to_i8(&Saturating(i7::new(-33))), Some(-33i8));
  assert_eq!(
    <Saturating<i7> as FromPrimitive>::from_i8(-33),
    Some(Saturating(i7::new(-33)))
  );
  assert_eq!(<Saturating<i7> as FromPrimitive>::from_i8(-100), None);
}

#[test]
fn bare_decimal_and_scaled() {
  type Price = Decimal<U10, U8>;
  type UnsignedDec = Decimal<U10, U2, u64>;
  type PureFrac = Decimal<U0, U2, i8>;
  type HugeUnsigned = Decimal<U308, U0, u1024>;
  type HugeSigned = Decimal<U307, U0, i1024>;

  // Identities and bounds.
  assert_eq!(<Price as ConstZero>::ZERO, Price::ZERO);
  assert!(<Price as Zero>::zero().is_zero());
  assert!(!dec!(0.01 as Price).is_zero());
  assert_eq!(<Price as Bounded>::min_value(), Price::MIN);
  assert_eq!(<Price as Bounded>::max_value(), Price::MAX);
  assert_eq!(<UnsignedDec as Bounded>::min_value(), UnsignedDec::ZERO);
  assert_eq!(<UnsignedDec as Bounded>::max_value(), UnsignedDec::MAX);

  // CheckedAdd / CheckedSub / CheckedNeg.
  let a: Price = dec!(12.75);
  let b: Price = dec!(0.25);
  assert_eq!(CheckedAdd::checked_add(&a, &b), Some(dec!(13 as Price)));
  assert_eq!(CheckedAdd::checked_add(&Price::MAX, &b), None);
  assert_eq!(CheckedSub::checked_sub(&a, &b), Some(dec!(12.5 as Price)));
  assert_eq!(CheckedSub::checked_sub(&Price::MIN, &b), None);
  assert_eq!(CheckedNeg::checked_neg(&a), Some(dec!(-12.75 as Price)));
  assert_eq!(CheckedNeg::checked_neg(&Price::ZERO), Some(Price::ZERO));

  assert_eq!(
    CheckedNeg::checked_neg(&UnsignedDec::ZERO),
    Some(UnsignedDec::ZERO)
  );
  assert_eq!(CheckedNeg::checked_neg(&dec!(0.01 as UnsignedDec)), None);

  // Saturating / SaturatingAdd / SaturatingSub.
  assert_eq!(NumSaturating::saturating_add(Price::MAX, b), Price::MAX);
  assert_eq!(NumSaturating::saturating_sub(Price::MIN, b), Price::MIN);
  assert_eq!(SaturatingAdd::saturating_add(&Price::MAX, &b), Price::MAX);
  assert_eq!(
    SaturatingSub::saturating_sub(&UnsignedDec::ZERO, &dec!(0.01 as UnsignedDec)),
    UnsignedDec::ZERO
  );

  // `ToPrimitive` truncates fractional part toward zero and checks integer bounds.
  let neg_frac: Price = dec!(-129.99999999);
  assert_eq!(ToPrimitive::to_i8(&neg_frac), None);
  assert_eq!(ToPrimitive::to_i16(&neg_frac), Some(-129i16));
  assert_eq!(ToPrimitive::to_i32(&neg_frac), Some(-129i32));
  assert_eq!(ToPrimitive::to_i64(&neg_frac), Some(-129i64));
  assert_eq!(ToPrimitive::to_i128(&neg_frac), Some(-129i128));
  assert_eq!(ToPrimitive::to_isize(&neg_frac), Some(-129isize));
  assert_eq!(ToPrimitive::to_u8(&neg_frac), None);
  assert_eq!(ToPrimitive::to_usize(&neg_frac), None);

  let pos_frac: Price = dec!(12.75);
  assert_eq!(ToPrimitive::to_u8(&pos_frac), Some(12u8));
  assert_eq!(ToPrimitive::to_u16(&pos_frac), Some(12u16));
  assert_eq!(ToPrimitive::to_u32(&pos_frac), Some(12u32));
  assert_eq!(ToPrimitive::to_u64(&pos_frac), Some(12u64));
  assert_eq!(ToPrimitive::to_u128(&pos_frac), Some(12u128));
  assert_eq!(ToPrimitive::to_usize(&pos_frac), Some(12usize));
  assert_eq!(
    ToPrimitive::to_f32(&pos_frac).map(f32::to_bits),
    Some(12.75f32.to_bits())
  );
  assert_eq!(
    ToPrimitive::to_f64(&pos_frac).map(f64::to_bits),
    Some(12.75f64.to_bits())
  );

  // `U0` integral truncates to 0, and `FromPrimitive` accepts only 0 for integers.
  assert_eq!(ToPrimitive::to_i8(&dec!(-0.99 as PureFrac)), Some(0i8));
  assert_eq!(
    <PureFrac as FromPrimitive>::from_i32(0),
    Some(PureFrac::ZERO)
  );
  assert_eq!(<PureFrac as FromPrimitive>::from_i32(1), None);
  assert_eq!(<PureFrac as FromPrimitive>::from_i32(-1), None);
  assert_eq!(
    <PureFrac as FromPrimitive>::from_f64(0.25),
    Some(dec!(0.25 as PureFrac))
  );
  assert_eq!(<PureFrac as FromPrimitive>::from_f64(1.0), None);

  // `to_f32` returns `None` when value overflows `f32` to infinity; `to_f64` always `Some`.
  assert_eq!(ToPrimitive::to_f32(&HugeUnsigned::MAX), None);
  assert!(ToPrimitive::to_f64(&HugeUnsigned::MAX).is_some());
  assert_eq!(ToPrimitive::to_f32(&HugeSigned::MIN), None);
  assert!(ToPrimitive::to_f64(&HugeSigned::MIN).is_some());

  // `FromPrimitive` exact integers and HalfEven float rounding.
  assert_eq!(
    <Price as FromPrimitive>::from_i64(-12345),
    Some(dec!(-12345 as Price))
  );
  assert_eq!(<Price as FromPrimitive>::from_i64(10_000_000_000), None);
  assert_eq!(<UnsignedDec as FromPrimitive>::from_i32(-1), None);
  assert_eq!(
    <UnsignedDec as FromPrimitive>::from_u32(500),
    Some(dec!(500 as UnsignedDec))
  );
  assert_eq!(
    <Decimal<U10, U2> as FromPrimitive>::from_f64(1.125),
    Some(dec!(1.12 as Decimal<U10, U2>))
  );
  assert_eq!(
    <Decimal<U10, U2> as FromPrimitive>::from_f64(1.375),
    Some(dec!(1.38 as Decimal<U10, U2>))
  );
  assert_eq!(
    <Decimal<U10, U2> as FromPrimitive>::from_f32(-0.0),
    Some(Decimal::<U10, U2>::ZERO)
  );
  assert_eq!(<Price as FromPrimitive>::from_f64(f64::NAN), None);
  assert_eq!(<Price as FromPrimitive>::from_f64(f64::INFINITY), None);
  assert_eq!(<Price as FromPrimitive>::from_f32(f32::NEG_INFINITY), None);

  // Bare `Scaled<Decimal>`: scale preservation on checked_neg / saturating / FromPrimitive.
  type SPrice = Scaled<Decimal<U10, U2>>;
  assert_eq!(<SPrice as ConstZero>::ZERO, Scaled::new(Decimal::ZERO, 0));
  assert_eq!(
    <SPrice as Bounded>::min_value(),
    Scaled::new(Decimal::MIN, 0)
  );
  assert_eq!(
    <SPrice as Bounded>::max_value(),
    Scaled::new(Decimal::MAX, 0)
  );
  let sa: SPrice = "1.500".parse().unwrap();
  let sb: SPrice = "0.25".parse().unwrap();
  let sum = CheckedAdd::checked_add(&sa, &sb).unwrap();
  assert_eq!(sum.to_string(), "1.750");
  assert_eq!(sum.scale(), 3);
  let neg = CheckedNeg::checked_neg(&sa).unwrap();
  assert_eq!(neg.to_string(), "-1.500");
  assert_eq!(neg.scale(), 3);
  let sat = SaturatingAdd::saturating_add(&Scaled::new(Decimal::MAX, 0), &sa);
  assert_eq!(sat.scale(), 3);
  assert_eq!(ToPrimitive::to_i32(&sa), Some(1i32));
  let from_i = <SPrice as FromPrimitive>::from_i32(7).unwrap();
  assert_eq!(from_i.scale(), 0);
  assert_eq!(from_i.to_string(), "7");
  let from_f = <SPrice as FromPrimitive>::from_f64(1.25).unwrap();
  assert_eq!(from_f.scale(), 2);
  assert_eq!(from_f.to_string(), "1.25");
}

#[test]
fn rounded_decimal_and_scaled_closed_ring() {
  type R = Rounded<Decimal<U10, U2>, HalfEven>;
  type RUp = Rounded<Decimal<U10, U2>, Up>;
  type RUnsigned = Rounded<Decimal<U10, U2, u64>, HalfUp>;
  type RScaled = Rounded<Scaled<Decimal<U10, U2>>, HalfEven>;
  type RFrac = Rounded<Decimal<U0, U2, i8>, Down>;

  // ConstZero / ConstOne / Zero / One / Bounded.
  assert_eq!(<R as ConstZero>::ZERO, R::new(Decimal::ZERO));
  assert_eq!(<R as ConstOne>::ONE, R::new(Decimal::ONE));
  assert_eq!(<R as Bounded>::min_value(), R::new(Decimal::MIN));
  assert_eq!(<R as Bounded>::max_value(), R::new(Decimal::MAX));
  assert_eq!(<RUnsigned as ConstOne>::ONE, RUnsigned::new(Decimal::ONE));
  assert_eq!(
    <RScaled as ConstZero>::ZERO,
    RScaled::new(Scaled::new(Decimal::ZERO, 0))
  );
  assert_eq!(
    <RScaled as ConstOne>::ONE,
    RScaled::new(Scaled::new(Decimal::ONE, 0))
  );

  // Generic signed & unsigned rings on `Rounded<Decimal>` and `Rounded<Scaled<Decimal>>`.
  assert_generic_signed_ring(R::new(dec!(2.50)), R::new(dec!(-2.50)));
  assert_generic_unsigned_ring(
    RUnsigned::new(dec!(3.00)),
    RUnsigned::new(dec!(2.00)),
    RUnsigned::new(dec!(5.00)),
    RUnsigned::new(dec!(6.00)),
  );
  assert_generic_signed_ring(
    RScaled::new("2.50".parse().unwrap()),
    RScaled::new("-2.50".parse().unwrap()),
  );

  // `Num::from_str_radix`: radix 10 succeeds, non-10 returns `Err(InvalidSyntax)` (never panics).
  assert_eq!(
    <R as Num>::from_str_radix("-12.34", 10).unwrap(),
    R::new(dec!(-12.34))
  );
  for bad_radix in [0u32, 2, 8, 16, 36, 99] {
    let err = <R as Num>::from_str_radix("10", bad_radix).unwrap_err();
    assert_eq!(err.kind(), ParseErrorKind::InvalidSyntax);
    let err_s = <RScaled as Num>::from_str_radix("10", bad_radix).unwrap_err();
    assert_eq!(err_s.kind(), ParseErrorKind::InvalidSyntax);
  }
  let parsed_scaled = <RScaled as Num>::from_str_radix("1.500", 10).unwrap();
  assert_eq!(parsed_scaled.as_inner().scale(), 3);

  // Policy-aware CheckedMul / CheckedDiv / SaturatingMul.
  // 1.25 * 2.50 = 3.125 -> HalfEven: 3.12, Up: 3.13.
  let a_he = R::new(dec!(1.25));
  let b_he = R::new(dec!(2.50));
  assert_eq!(
    CheckedMul::checked_mul(&a_he, &b_he),
    Some(R::new(dec!(3.12)))
  );
  let a_up = RUp::new(dec!(1.25));
  let b_up = RUp::new(dec!(2.50));
  assert_eq!(
    CheckedMul::checked_mul(&a_up, &b_up),
    Some(RUp::new(dec!(3.13)))
  );
  assert_eq!(
    CheckedDiv::checked_div(&R::new(dec!(1.00)), &R::new(dec!(3.00))),
    Some(R::new(dec!(0.33)))
  );
  assert_eq!(
    CheckedDiv::checked_div(&R::new(dec!(1.00)), &R::zero()),
    None
  );
  assert_eq!(
    CheckedRem::checked_rem(&R::new(dec!(-7.50)), &R::new(dec!(2.00))),
    Some(R::new(dec!(-1.50)))
  );

  // SaturatingMul clamps to MAX or MIN according to sign.
  let big = R::new(dec!(1000000.00));
  let neg_big = R::new(dec!(-1000000.00));
  assert_eq!(SaturatingMul::saturating_mul(&big, &big), R::max_value());
  assert_eq!(
    SaturatingMul::saturating_mul(&big, &neg_big),
    R::min_value()
  );
  assert_eq!(
    SaturatingMul::saturating_mul(&neg_big, &neg_big),
    R::max_value()
  );

  // `Pow<u32>` on `Rounded` (all 4 forms, exp 0/1/2/3/5, plus `U0` integral).
  let p_base = R::new(dec!(1.50));
  assert_eq!(Pow::pow(p_base, 0u32), R::one());
  assert_eq!(Pow::pow(p_base, 1u32), p_base);
  assert_eq!(Pow::pow(p_base, 2u32), R::new(dec!(2.25)));
  assert_eq!(Pow::pow(p_base, &3u32), R::new(dec!(3.38))); // 3.375 HalfEven -> 3.38
  assert_eq!(Pow::pow(&p_base, 3u32), R::new(dec!(3.38)));
  assert_eq!(Pow::pow(&p_base, &3u32), R::new(dec!(3.38)));

  // `Decimal<U2, U0>`: 9^2 = 81 must not spuriously overflow.
  type SmallIntDec = Rounded<Decimal<U2, U0>, HalfEven>;
  assert_eq!(
    Pow::pow(SmallIntDec::new(dec!(9)), 2u32),
    SmallIntDec::new(dec!(81))
  );

  // `Decimal<U0, U2, i8>`: 0.50^2 = 0.25 works even when `Integral == 0`.
  assert_eq!(
    Pow::pow(RFrac::new(dec!(0.50)), 2u32),
    RFrac::new(dec!(0.25))
  );
  assert_eq!(
    Pow::pow(RFrac::new(dec!(0.50)), 1u32),
    RFrac::new(dec!(0.50))
  );

  // `Pow<u32>` on `Rounded<Scaled<Decimal>>` scale rules:
  // exp 0 -> 0, exp 1 -> preserved, exp >= 2 -> FRACTION.
  let sp = RScaled::new("1.500".parse().unwrap());
  let sp0 = Pow::pow(&sp, 0u32);
  assert_eq!(sp0.as_inner().scale(), 0);
  assert_eq!(sp0.to_string(), "1");
  let sp1 = Pow::pow(&sp, 1u32);
  assert_eq!(sp1.as_inner().scale(), 3);
  assert_eq!(sp1.to_string(), "1.500");
  let sp2 = Pow::pow(sp, 2u32);
  assert_eq!(sp2.as_inner().scale(), 2);
  assert_eq!(sp2.to_string(), "2.25");

  // `ToPrimitive` / `FromPrimitive` on `Rounded`: floats honor the static policy `P::MODE`.
  type RFloor = Rounded<Decimal<U10, U2>, Floor>;
  type RScaledUp = Rounded<Scaled<Decimal<U10, U2>>, Up>;
  type RScaledFloor = Rounded<Scaled<Decimal<U10, U2>>, Floor>;

  assert_eq!(ToPrimitive::to_i32(&R::new(dec!(-9.99))), Some(-9i32));
  assert_eq!(
    <R as FromPrimitive>::from_i32(-9),
    Some(R::new(dec!(-9.00)))
  );
  assert_eq!(
    <R as FromPrimitive>::from_f64(1.125),
    Some(R::new(dec!(1.12)))
  );
  assert_eq!(
    <RUp as FromPrimitive>::from_f64(1.125),
    Some(RUp::new(dec!(1.13)))
  );
  assert_eq!(
    <RUp as FromPrimitive>::from_f32(1.125),
    Some(RUp::new(dec!(1.13)))
  );
  assert_eq!(
    <RUp as FromPrimitive>::from_f64(-1.125),
    Some(RUp::new(dec!(-1.13)))
  );
  assert_eq!(
    <RFloor as FromPrimitive>::from_f64(1.375),
    Some(RFloor::new(dec!(1.37)))
  );
  assert_eq!(
    <RFloor as FromPrimitive>::from_f32(-1.125),
    Some(RFloor::new(dec!(-1.13)))
  );
  assert_eq!(
    <RFrac as FromPrimitive>::from_f64(0.129),
    Some(RFrac::new(dec!(0.12)))
  );
  assert_eq!(
    <RFrac as FromPrimitive>::from_f32(-0.125),
    Some(RFrac::new(dec!(-0.12)))
  );
  let scaled_up_f64 = <RScaledUp as FromPrimitive>::from_f64(1.125).unwrap();
  assert_eq!(scaled_up_f64.to_string(), "1.13");
  assert_eq!(scaled_up_f64.as_inner().scale(), 2);
  let scaled_up_f32 = <RScaledUp as FromPrimitive>::from_f32(-1.125).unwrap();
  assert_eq!(scaled_up_f32.to_string(), "-1.13");
  assert_eq!(scaled_up_f32.as_inner().scale(), 2);
  let scaled_floor_f64 = <RScaledFloor as FromPrimitive>::from_f64(1.375).unwrap();
  assert_eq!(scaled_floor_f64.to_string(), "1.37");
  assert_eq!(scaled_floor_f64.as_inner().scale(), 2);
  assert_eq!(<RUp as FromPrimitive>::from_f64(f64::NAN), None);
  assert_eq!(<RUp as FromPrimitive>::from_f64(f64::INFINITY), None);
  assert_eq!(<RFloor as FromPrimitive>::from_f32(f32::NEG_INFINITY), None);
  assert_eq!(<RScaledUp as FromPrimitive>::from_f64(f64::NAN), None);
  assert_eq!(<RScaledUp as FromPrimitive>::from_f32(f32::INFINITY), None);
}

#[test]
#[should_panic(expected = "attempt to multiply with overflow")]
fn rounded_zero_integral_pow_zero_panics() {
  type RFrac = Rounded<Decimal<U0, U2, i8>, HalfEven>;
  let _ = Pow::pow(RFrac::new(dec!(0.50)), 0u32);
}

#[test]
#[should_panic(expected = "attempt to multiply with overflow")]
fn rounded_pow_overflow_panics() {
  type SmallIntDec = Rounded<Decimal<U2, U0>, HalfEven>;
  let _ = Pow::pow(SmallIntDec::new(dec!(10)), 2u32);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_num_traits() {
  use std::rc::Rc;

  use karat::typenum::{U18, U60, U320};

  // Heap `Uint` (`Box`, `Rc`, `Arc`, `triomphe::Arc`).
  type BoxU256 = Uint<U256, Box<[u64; 4]>>;
  type RcI256 = Int<U256, Rc<[u64; 4]>>;

  let a = <BoxU256 as FromPrimitive>::from_u64(100).unwrap();
  let b = <BoxU256 as FromPrimitive>::from_u64(25).unwrap();
  let sum = <BoxU256 as FromPrimitive>::from_u64(125).unwrap();
  let prod = <BoxU256 as FromPrimitive>::from_u64(2500).unwrap();
  assert_generic_unsigned_ring(a.clone(), b.clone(), sum, prod);
  assert_eq!(ToPrimitive::to_u64(&a), Some(100u64));
  assert_eq!(
    Euclid::div_rem_euclid(&a, &<BoxU256 as FromPrimitive>::from_u64(7).unwrap()),
    (
      <BoxU256 as FromPrimitive>::from_u64(14).unwrap(),
      <BoxU256 as FromPrimitive>::from_u64(2).unwrap(),
    )
  );
  assert_eq!(
    Pow::pow(&b, 2u32),
    <BoxU256 as FromPrimitive>::from_u64(625).unwrap()
  );
  assert_eq!(
    <BoxU256 as Num>::from_str_radix("ff", 16).unwrap(),
    <BoxU256 as FromPrimitive>::from_u64(255).unwrap()
  );

  // `Rc` signed integer + `Wrapping` / `Saturating` over heap storage.
  let pos = <RcI256 as FromPrimitive>::from_i64(50).unwrap();
  let neg = <RcI256 as FromPrimitive>::from_i64(-50).unwrap();
  assert_generic_signed_ring(pos, neg);
  assert_eq!(
    WrappingAdd::wrapping_add(&Wrapping(BoxU256::max_value()), &Wrapping(BoxU256::one())),
    Wrapping(BoxU256::zero())
  );
  assert_eq!(
    SaturatingAdd::saturating_add(
      &Saturating(BoxU256::max_value()),
      &Saturating(BoxU256::one())
    ),
    Saturating(BoxU256::max_value())
  );

  // Heap `Decimal` & `Rounded<Decimal>` & `Rounded<Scaled<Decimal>>`.
  type BoxDec = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
  type BoxRounded = Rounded<BoxDec, HalfEven>;
  type BoxRoundedScaled = Rounded<Scaled<BoxDec>, HalfEven>;
  let d = <BoxDec as FromPrimitive>::from_u64(12).unwrap();
  assert_eq!(ToPrimitive::to_u64(&d), Some(12u64));
  assert_eq!(CheckedNeg::checked_neg(&d), None);
  assert_eq!(
    CheckedNeg::checked_neg(&BoxDec::zero()),
    Some(BoxDec::zero())
  );

  let r2 = BoxRounded::from_u64(2).unwrap();
  let r3 = BoxRounded::from_u64(3).unwrap();
  let r5 = BoxRounded::from_u64(5).unwrap();
  let r6 = BoxRounded::from_u64(6).unwrap();
  assert_generic_unsigned_ring(r2, r3.clone(), r5, r6);
  assert_eq!(Pow::pow(&r3, 3u32), BoxRounded::from_u64(27).unwrap());

  let rs = <BoxRoundedScaled as Num>::from_str_radix("3.50", 10).unwrap();
  assert_eq!(rs.as_inner().scale(), 2);
  assert_eq!(Pow::pow(&rs, 2u32).to_string(), "12.250000000000000000");

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    type ArcU256 = Uint<U256, Arc<[u64; 4]>>;
    type ArcDec = Decimal<U60, U18, Uint<U320, Arc<[u64; 5]>>>;
    let x = <ArcU256 as FromPrimitive>::from_u64(9).unwrap();
    assert_eq!(
      Pow::pow(&x, 2u32),
      <ArcU256 as FromPrimitive>::from_u64(81).unwrap()
    );
    let ad = Rounded::<ArcDec, HalfEven>::from_u64(4).unwrap();
    assert_eq!(
      Pow::pow(&ad, 2u32),
      Rounded::<ArcDec, HalfEven>::from_u64(16).unwrap()
    );
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    type TriU256 = Uint<U256, triomphe::Arc<[u64; 4]>>;
    type TriDec = Decimal<U60, U18, Uint<U320, triomphe::Arc<[u64; 5]>>>;
    let x = <TriU256 as FromPrimitive>::from_u64(7).unwrap();
    assert_eq!(
      Pow::pow(&x, 2u32),
      <TriU256 as FromPrimitive>::from_u64(49).unwrap()
    );
    let td = Rounded::<TriDec, HalfEven>::from_u64(5).unwrap();
    assert_eq!(
      Pow::pow(&td, 2u32),
      Rounded::<TriDec, HalfEven>::from_u64(25).unwrap()
    );
  }
}
