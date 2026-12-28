//! Fresh results, their flags and every physical padding limb against exact integers.

#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  Int, NonZeroInt, Saturating, Uint, Wrapping,
  traits::{
    ArrayInteger, CheckedOps, FixedInteger, FixedNonZero, IntegerBytes, IntegerMath,
    OverflowingOps, SaturatingOps, SignedFixedInteger, SignedMath, UnsignedFixedInteger,
    UnsignedMath,
  },
  typenum::{U0, U1, U64, U65, U256, U257, U512, U1024, U4096},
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
    + CheckedOps
    + IntegerBytes
    + IntegerMath<Magnitude = U>
    + UnsignedMath
    + OverflowingOps
    + SaturatingOps
    + UnsignedFixedInteger<Signed = I>,
  I: FixedInteger
    + ArrayInteger
    + CheckedOps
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
      if *y == BigInt::ZERO {
        assert!(a.checked_div(&b).is_none());
        assert!(a.checked_rem(&b).is_none());
        assert!(a.checked_next_multiple_of(&b).is_none());
      } else {
        let q = x / y;
        let rem = x % y;
        let overflow = q > max;
        let adjust = rem != BigInt::ZERO;
        let negative = x.sign() != y.sign();
        let floor = &q - u8::from(adjust && negative);
        let ceil = &q + u8::from(adjust && !negative);
        let next = &ceil * y;
        let allowed = min <= next && next <= max;
        assert_eq!(
          a.checked_next_multiple_of(&b).map(signed),
          allowed.then_some(next)
        );
        let (quotient, flag) = a.overflowing_div(&b);
        assert_eq!((signed(quotient), flag), (wrap(&q), overflow));
        let (remainder, flag) = a.overflowing_rem(&b);
        assert_eq!((signed(remainder), flag), (rem.clone(), overflow));
        assert_eq!(signed(a.saturating_div(&b)), q.clone().min(max.clone()));
        if overflow {
          assert!(a.checked_div_exact(&b).is_none());
          assert!(a.checked_rem_euclid(&b).is_none());
        } else {
          let euclidean = if y.sign() == Sign::Minus {
            &ceil
          } else {
            &floor
          };
          assert_eq!(signed(a.div_euclid(&b)), *euclidean);
          assert_eq!(signed(a.rem_euclid(&b)), x - euclidean * y);
          assert_eq!(signed(a.div_floor(&b)), floor);
          assert_eq!(signed(a.div_ceil(&b)), ceil);
          assert_eq!(a.div_exact(&b).map(signed), (!adjust).then_some(q));
        }
      }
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
      if other == BigInt::ZERO {
        assert_eq!(u.is_multiple_of(&b), raw == BigInt::ZERO);
        assert!(u.checked_div(&b).is_none());
      } else {
        let rem = &raw % &other;
        let q = &raw / &other;
        let ceil = &q + u8::from(rem != BigInt::ZERO);
        let next = &ceil * &other;
        assert_eq!(u.is_multiple_of(&b), rem == BigInt::ZERO);
        assert_eq!(unsigned(u.div_ceil(&b)), ceil);
        assert_eq!(
          u.checked_next_multiple_of(&b).map(unsigned),
          (next <= mask).then_some(next)
        );
        assert_eq!(
          u.checked_div_exact(&b).map(unsigned),
          (rem == BigInt::ZERO).then_some(q)
        );
        assert_eq!(unsigned(u.checked_rem(&b).unwrap()), rem);
      }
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

/// The sum of the rounded-up word counts is one greater than the
/// result length. Correct both signs even when the upper carry is absent.
#[test]
fn widening_across_partial_words() {
  macro_rules! pair {
    ($lhs:ty, $rhs:ty) => {{
      let x = (BigInt::from(1u8) << 64usize) - 5u8;
      let y = (BigInt::from(1u8) << 256usize) - 7u8;
      for a in [&x, &-&x] {
        for b in [&y, &-&y] {
          let left = <$lhs>::checked_from_le_slice(&a.to_signed_bytes_le()).unwrap();
          let right = <$rhs>::checked_from_le_slice(&b.to_signed_bytes_le()).unwrap();
          let product = a * b;
          assert_eq!(
            BigInt::from_signed_bytes_le(&words(&left.widening_mul(&right))),
            product
          );
          assert_eq!(
            BigInt::from_signed_bytes_le(&words(&right.widening_mul(&left))),
            product
          );
        }
      }
    }};
  }
  pair!(Int<U65, Box<[u64; 3]>>, Int<U257, [u64; 6]>);
  pair!(Int<U65, [u32; 3]>, Int<U257, Box<[u32; 9]>>);
  pair!(Int<U65, [u128; 1]>, Int<U257, [u128; 3]>);
  pair!(Int<U65, [u16; 5]>, Int<U257, [u64; 5]>);

  type I = Int<U1024, Box<[u64; 16]>>;
  let min = I::min_value();
  let max = I::max_value();
  let q = BigInt::from(1u8) << 1023usize;
  assert_eq!(
    BigInt::from_signed_bytes_le(&words(&min.widening_mul(&max))),
    -&q * (&q - 1u8)
  );
  type U = Uint<U1024, Box<[u64; 16]>>;
  let max = U::max_value();
  assert_eq!(
    BigInt::from_bytes_le(Sign::Plus, &words(&max.widening_mul(&max))),
    ((&q << 1usize) - 1u8).pow(2)
  );
}

#[test]
fn small_cubes_and_square_roots() {
  type U = Uint<U512, Box<[u64; 8]>>;
  let modulus = BigInt::from(1u8) << 512usize;
  for bit in [128usize, 384, 447, 448, 509, 510, 511] {
    let power = BigInt::from(1u8) << bit;
    for value in [&power - 1u8, power.clone(), &power + 3u8] {
      let x = U::checked_from_le_slice(&value.to_signed_bytes_le()).unwrap();
      let inline = Uint::<U512>::checked_from_le_slice(&value.to_signed_bytes_le()).unwrap();
      let cube = value.pow(3);
      let expected = (&cube % &modulus, cube >= modulus);
      let (product, flag) = x.overflowing_pow(3);
      assert_eq!(
        (BigInt::from_bytes_le(Sign::Plus, &words(&product)), flag),
        expected
      );
      let (product, flag) = OverflowingOps::overflowing_pow(&inline, 3);
      assert_eq!(
        (BigInt::from_bytes_le(Sign::Plus, &words(&product)), flag),
        expected
      );
      assert_eq!(
        BigInt::from_bytes_le(Sign::Plus, &words(&x.isqrt())),
        value.sqrt()
      );
      assert_eq!(
        BigInt::from_bytes_le(Sign::Plus, &words(&IntegerMath::isqrt(&inline))),
        value.sqrt()
      );
    }
  }
}

#[test]
fn wide_word_product_in_either_order() {
  type U = Uint<U4096, Box<[u64; 64]>>;
  let modulus = BigInt::from(1u8) << 4096usize;
  for length in [0usize, 1, 2, 61, 63, 64] {
    let value = (BigInt::from(1u8) << (length * 64)) - 1u8;
    let x = U::checked_from_le_slice(&value.to_signed_bytes_le()).unwrap();
    let inline = Uint::<U4096>::checked_from_le_slice(&value.to_signed_bytes_le()).unwrap();
    for factor in [1u64, 7, u64::MAX] {
      let y = U::from(factor);
      let full = &value * factor;
      let (result, overflow) =
        OverflowingOps::overflowing_mul(&inline, &Uint::<U4096>::from(factor));
      assert_eq!(
        BigInt::from_bytes_le(Sign::Plus, &words(&result)),
        &full % &modulus
      );
      assert_eq!(overflow, full >= modulus);
      for (product, flag) in [x.overflowing_mul(&y), y.overflowing_mul(&x)] {
        assert_eq!(
          BigInt::from_bytes_le(Sign::Plus, &words(&product)),
          &full % &modulus
        );
        assert_eq!(flag, full >= modulus);
      }
    }
  }
  // A physical spare limb can accept the carry even though the
  // logical result has overflowed.
  type P = Uint<U1024, Box<[u64; 17]>>;
  let (low, flag) = P::max_value().overflowing_mul(&P::from(2u8));
  assert!(flag);
  assert_eq!(
    BigInt::from_bytes_le(Sign::Plus, &words(&low)),
    (BigInt::from(1u8) << 1024usize) - 2u8
  );
}

#[test]
fn signed_const_division() {
  type I = Int<U256, [u64; 4]>;
  const TWO: I = I::ONE.wrapping_shl(1);
  const THREE: I = TWO.wrapping_add(&I::ONE);
  const ABOVE: I = I::MIN.wrapping_add(&I::ONE);
  const FLOOR: I = ABOVE.div_floor(&TWO);
  const CEIL: I = ABOVE.div_ceil(&TWO);
  const REM: I = I::MIN.rem_euclid(&THREE);
  const NEXT: Option<I> = I::MAX.checked_next_multiple_of(&TWO);
  const EXACT: Option<I> = I::MIN.div_exact(&TWO);
  assert_eq!(FLOOR, I::MIN.wrapping_shr(1));
  assert_eq!(CEIL, FLOOR.wrapping_add(&I::ONE));
  assert_eq!(REM, I::ONE);
  assert_eq!(NEXT, None);
  assert_eq!(EXACT, Some(FLOOR));
}

#[test]
fn one_word_divisors_at_each_length() {
  type U = Uint<U1024, Box<[u64; 16]>>;
  type I = Int<U1024, Box<[u64; 16]>>;
  for n in 1usize..=16 {
    let mut bytes = [0u8; 128];
    bytes[..8 * n].fill(0xff);
    bytes[8 * n - 1] = 0x71;
    if n > 2 {
      bytes[8..16].fill(0);
    }
    let x = BigInt::from_bytes_le(Sign::Plus, &bytes);
    let u = U::checked_from_le_slice(&bytes).unwrap();
    let i = I::checked_from_le_slice(&(-&x).to_signed_bytes_le()).unwrap();
    for d in [1u64, 2, 7, (1 << 32) + 1, 1 << 63, u64::MAX] {
      let q = &x / d;
      let r = &x % d;
      let v = U::from(d);
      let j = I::from(d);
      assert_eq!(BigInt::from_bytes_le(Sign::Plus, &words(&(&u / &v))), q);
      assert_eq!(BigInt::from_bytes_le(Sign::Plus, &words(&(&u % &v))), r);
      assert_eq!(u.is_multiple_of(&v), r == BigInt::ZERO);
      assert_eq!(BigInt::from_signed_bytes_le(&words(&(&i / &j))), -&q);
      assert_eq!(BigInt::from_signed_bytes_le(&words(&(&i % &j))), -&r);
    }
  }
}
