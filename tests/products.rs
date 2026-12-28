//! Fresh results, their flags and every physical padding limb against exact integers.

#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  Int, NonZeroInt, Saturating, Uint, Wrapping,
  traits::{
    ArrayInteger, FixedInteger, FixedNonZero, IntegerBytes, IntegerMath, OverflowingOps,
    SaturatingOps, SignedFixedInteger, SignedMath, UnsignedFixedInteger, UnsignedMath,
  },
  typenum::{U0, U1, U64, U65, U256, U257, U4096},
};
use num_bigint::{BigInt, Sign};

fn words<T: ArrayInteger>(value: &T) -> Vec<u8>
where
  T::Array: AsRef<[T::Limb]>,
  T::Limb: Copy + Into<u128>,
{
  let limbs: &[T::Limb] = value.as_limbs().as_ref();
  let mut bytes = Vec::with_capacity(core::mem::size_of_val(limbs));
  for &word in limbs {
    let word: u128 = word.into();
    bytes.extend_from_slice(&word.to_le_bytes()[..size_of::<T::Limb>()]);
  }
  bytes
}

fn check<U, I>()
where
  U: FixedInteger
    + ArrayInteger
    + IntegerBytes
    + IntegerMath<Magnitude = U>
    + UnsignedMath
    + OverflowingOps
    + SaturatingOps
    + UnsignedFixedInteger<Signed = I>,
  I: FixedInteger
    + ArrayInteger
    + IntegerBytes
    + SignedMath
    + IntegerMath<Magnitude = U>
    + SignedFixedInteger<Unsigned = U>
    + OverflowingOps
    + SaturatingOps,
  U::Array: AsRef<[U::Limb]>,
  I::Array: AsRef<[I::Limb]>,
  U::Limb: Copy + Into<u128>,
  I::Limb: Copy + Into<u128>,
{
  let unsigned = |v: U| BigInt::from_bytes_le(Sign::Plus, &words(&v));
  let signed = |v: I| BigInt::from_signed_bytes_le(&words(&v));
  let bits = I::BITS;
  let modulus = BigInt::from(1u8) << bits;
  let sign = &modulus >> 1u32;
  let mask = &modulus - 1u8;
  let min = -&sign;
  let max = &mask - &sign;
  let wrap = |v: &BigInt| ((v & &mask) ^ &sign) - &sign;
  assert_eq!(signed(I::min_value()), min);
  assert_eq!(signed(I::max_value()), max);
  assert_eq!(unsigned(U::max_value()), mask);

  let values = [
    BigInt::ZERO,
    min.clone(),
    max.clone(),
    wrap(&BigInt::from(1)),
    wrap(&BigInt::from(-1)),
    wrap(&BigInt::from(-2)),
    wrap(&BigInt::from(-3)),
    wrap(&BigInt::from(3)),
    wrap(&(-(&sign >> 2usize) + 23u8)),
    wrap(&(&mask / 3u8)),
  ];
  for x in &values {
    let raw = x & &mask;
    let a = I::checked_from_le_slice(&x.to_signed_bytes_le()).unwrap();
    let u = U::checked_from_le_slice(&raw.to_signed_bytes_le()).unwrap();
    assert!(a.checked_nth_root(0).is_none());
    assert_eq!(
      a.checked_isqrt().map(signed),
      (x >= &BigInt::ZERO).then(|| x.sqrt())
    );
    assert_eq!(unsigned(u.isqrt()), raw.sqrt());
    assert_eq!(signed(a.nth_root(1)), *x);
    assert_eq!(signed(a.nth_root(5)), x.nth_root(5));
    let power = if raw == BigInt::ZERO {
      BigInt::from(1u8)
    } else {
      BigInt::from(1u8) << ((&raw - 1u8).bits() as usize)
    };
    assert_eq!(unsigned(u.wrapping_next_power_of_two()), &power & &mask);
    assert_eq!(
      u.checked_next_power_of_two().map(unsigned),
      (power <= mask).then_some(power)
    );

    for exp in [0u32, 1, 2, 3, 5, 17] {
      let z = x.pow(exp);
      let (v, flag) = a.overflowing_pow(exp);
      assert_eq!(signed(v), wrap(&z));
      assert_eq!(flag, z < min || z > max);
      assert_eq!(
        signed(a.saturating_pow(exp)),
        z.clamp(min.clone(), max.clone())
      );
      let z = raw.pow(exp);
      let (v, flag) = u.overflowing_pow(exp);
      assert_eq!(unsigned(v), &z & &mask);
      assert_eq!(flag, z > mask);
      assert_eq!(unsigned(u.saturating_pow(exp)), z.min(mask.clone()));
    }
    for y in &values {
      let b = I::checked_from_le_slice(&y.to_signed_bytes_le()).unwrap();
      let z = x * y;
      let (v, flag) = a.overflowing_mul(&b);
      assert_eq!((signed(v), flag), (wrap(&z), z < min || z > max));
      assert_eq!(
        signed(a.saturating_mul(&b)),
        z.clone().clamp(min.clone(), max.clone())
      );
      let (low, high) = a.carrying_mul_add(&b, &b, &a);
      let full = z + x + y;
      assert_eq!(unsigned(low), &full & &mask);
      assert_eq!(signed(high), full >> bits);
      let other = y & &mask;
      let b = U::checked_from_le_slice(&other.to_signed_bytes_le()).unwrap();
      let z = &raw * &other;
      let (v, flag) = u.overflowing_mul(&b);
      assert_eq!((unsigned(v), flag), (&z & &mask, z > mask));
      assert_eq!(unsigned(u.saturating_mul(&b)), z.clone().min(mask.clone()));
      let (low, high) = u.carrying_mul(&b, &u);
      let full = z + &raw;
      assert_eq!(unsigned(low), &full & &mask);
      assert_eq!(unsigned(high), full >> bits);
    }
  }
}

#[test]
fn signs_padding_and_shared_results() {
  use std::rc::Rc;

  check::<Uint<U0, Box<[u64; 0]>>, Int<U0, Box<[u64; 0]>>>();
  check::<Uint<U1, Box<[u8; 1]>>, Int<U1, Box<[u8; 1]>>>();
  check::<Uint<U64, Box<[u64; 1]>>, Int<U64, Box<[u64; 1]>>>();
  check::<Uint<U65, Rc<[u32; 5]>>, Int<U65, Rc<[u32; 5]>>>();
  check::<Uint<U257, Box<[u16; 34]>>, Int<U257, Box<[u16; 34]>>>();
  if !cfg!(miri) {
    check::<Uint<U4096, Box<[u64; 64]>>, Int<U4096, Box<[u64; 64]>>>();
  }
}

#[test]
fn one_nonzero_value_and_borrowed_wrappers() {
  type N = NonZeroInt<U1, Box<[u64; 1]>>;
  let x = N::new(Int::<U1, Box<[u64; 1]>>::min_value()).unwrap();
  assert_eq!(x.saturating_mul(&x), x);
  assert_eq!(x.saturating_pow(0), x);
  assert_eq!(x.saturating_pow(3), x);
  type I = Int<U256, Box<[u64; 4]>>;
  let minus_two = I::from(-2i8);
  assert_eq!(minus_two.overflowing_pow(255), (I::min_value(), false));
  assert_eq!(minus_two.overflowing_pow(u32::MAX), (I::zero(), true));
  assert_eq!(minus_two.saturating_pow(u32::MAX), I::min_value());
  assert_eq!(minus_two.saturating_pow(u32::MAX - 1), I::max_value());
  let a = Wrapping(I::min_value());
  let b = Wrapping(I::from(-1i8));
  assert_eq!(&a * &b, a);
  let c = Saturating(I::min_value());
  let d = Saturating(I::from(-1i8));
  assert_eq!((&c * &d).0, I::max_value());
  assert_eq!(c.pow(3).0, I::min_value());
}

#[test]
fn signed_const_products_and_powers() {
  type I = Int<U256, [u64; 4]>;
  type U = Uint<U256, [u64; 4]>;
  const PAIR: (U, I) = I::MIN.carrying_mul_add(&I::ONE, &I::MIN, &I::ONE);
  const POWER: (I, bool) = I::MAX.overflowing_pow(3);
  const PRODUCT: (I, bool) = I::MIN.overflowing_mul(&I::MIN);
  assert_eq!(PAIR, (U::ONE, I::ONE.wrapping_neg()));
  assert_eq!(POWER, (I::MAX, true));
  assert_eq!(PRODUCT, (I::ZERO, true));
}
