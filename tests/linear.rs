//! Public heap rows against exact integers, including every padding limb.

#![cfg(any(feature = "std", feature = "alloc"))]

use karat::{
  Int, Uint,
  traits::{
    ArrayInteger, CheckedOps, FixedInteger, IntegerBits, IntegerBytes, IntegerMath, OverflowingOps,
    SaturatingOps, SignedFixedInteger, UnsignedFixedInteger, WrappingOps,
  },
  typenum::{U0, U1, U65, U256, U257, U960, U1023, U1024, U65536},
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
    + IntegerBits
    + OverflowingOps
    + SaturatingOps
    + UnsignedFixedInteger<Signed = I>,
  I: FixedInteger
    + ArrayInteger
    + IntegerBytes
    + IntegerBits
    + IntegerMath<Magnitude = U>
    + SignedFixedInteger<Unsigned = U>
    + OverflowingOps
    + WrappingOps
    + CheckedOps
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

  let mut seed = 0x2e97_5017_dcec_6519u64;
  let mut values = vec![
    min.clone(),
    max.clone(),
    BigInt::from(0u8),
    wrap(&BigInt::from(-1i8)),
    wrap(&BigInt::from(1u8)),
  ];
  for _ in 0..if cfg!(miri) { 1 } else { 6 } {
    let mut bytes = vec![0; bits.div_ceil(8) as usize];
    for b in &mut bytes {
      seed ^= seed << 13;
      seed ^= seed >> 7;
      seed ^= seed << 17;
      *b = seed as u8;
    }
    values.push(wrap(&BigInt::from_signed_bytes_le(&bytes)));
  }
  for x in &values {
    let a = I::checked_from_le_slice(&x.to_signed_bytes_le()).unwrap();
    let raw = x & &mask;
    let u = U::checked_from_le_slice(&raw.to_signed_bytes_le()).unwrap();
    let (negated, borrow) = u.overflowing_neg();
    assert_eq!(unsigned(negated), (-&raw) & &mask);
    assert_eq!(borrow, raw.sign() == Sign::Plus);
    assert_eq!(signed(a.wrapping_neg()), wrap(&-x));
    assert_eq!(
      unsigned(a.unsigned_abs()),
      if x < &BigInt::from(0u8) {
        -x
      } else {
        x.clone()
      }
    );
    for n in [
      0,
      1,
      7,
      16,
      63,
      64,
      127,
      bits.saturating_sub(1),
      bits,
      u32::MAX,
    ] {
      assert_eq!(a.checked_shl(n).is_some(), n < bits);
      assert_eq!(a.checked_shr(n).is_some(), n < bits);
      assert_eq!(unsigned(u.unbounded_shr(n)), &raw >> n.min(bits));
      assert_eq!(signed(a.unbounded_shr(n)), x >> n.min(bits));
      assert_eq!(signed(a.unbounded_shl(n)), wrap(&(x << n.min(bits))));
      if bits != 0 {
        let k = n % bits;
        let rotated = (&raw >> k) | (&raw << (bits - k));
        assert_eq!(signed(a.rotate_right(n)), wrap(&rotated));
        let left = (&raw << k) | (&raw >> (bits - k));
        assert_eq!(unsigned(u.rotate_left(n)), left & &mask);
      }
    }

    for y in &values {
      let b = I::checked_from_le_slice(&y.to_signed_bytes_le()).unwrap();
      let pattern = y & &mask;
      let v = U::checked_from_le_slice(&pattern.to_signed_bytes_le()).unwrap();
      let sum = x + y;
      let diff = x - y;
      assert_eq!(signed(a.midpoint(&b)), &sum / 2u8);
      assert_eq!(
        unsigned(a.abs_diff(&b)),
        if x < y { -&diff } else { diff.clone() }
      );
      assert_eq!(
        signed(a.saturating_add(&b)),
        sum.clone().clamp(min.clone(), max.clone())
      );
      assert_eq!(
        signed(a.saturating_sub(&b)),
        diff.clone().clamp(min.clone(), max.clone())
      );
      let (out, flag) = a.overflowing_add(&b);
      assert_eq!((signed(out), flag), (wrap(&sum), sum < min || sum > max));
      let (out, flag) = a.borrowing_sub(&b, true);
      let exact = diff - 1u8;
      assert_eq!(
        (signed(out), flag),
        (wrap(&exact), exact < min || exact > max)
      );
      let plus = x + &pattern;
      let minus = x - &pattern;
      assert_eq!(
        a.checked_add_unsigned(&v).map(signed),
        (plus <= max).then_some(plus)
      );
      assert_eq!(
        a.checked_sub_unsigned(&v).map(signed),
        (minus >= min).then_some(minus)
      );
      let delta = &raw - &pattern;
      let total = &raw + &pattern;
      assert_eq!(
        unsigned(u.saturating_add(&v)),
        total.clone().min(mask.clone())
      );
      assert_eq!(
        unsigned(u.saturating_sub(&v)),
        delta.clone().max(0u8.into())
      );
      let (out, flag) = u.carrying_add(&v, true);
      assert_eq!(
        (unsigned(out), flag),
        ((&total + 1u8) & &mask, total >= mask)
      );
      assert_eq!(
        u.checked_signed_diff(&v).map(signed),
        (min <= delta && delta <= max).then_some(delta)
      );
      let mixed = &raw + y;
      let fits = mixed.sign() != Sign::Minus && mixed <= mask;
      assert_eq!(
        u.checked_add_signed(&b).map(unsigned),
        fits.then_some(mixed.clone())
      );
      assert_eq!(
        unsigned(u.saturating_add_signed(&b)),
        mixed.clamp(0u8.into(), mask.clone())
      );
      let (out, flag) = u.overflowing_sub_signed(&b);
      let exact = &raw - y;
      assert_eq!(
        (unsigned(out), flag),
        (&exact & &mask, exact.sign() == Sign::Minus || exact > mask)
      );
    }
  }
}

#[test]
fn padded_and_full_heap_results() {
  check::<Uint<U0, Box<[u8; 0]>>, Int<U0, Box<[u8; 0]>>>();
  check::<Uint<U1, Box<[u8; 2]>>, Int<U1, Box<[u8; 2]>>>();
  check::<Uint<U65, Box<[u32; 4]>>, Int<U65, Box<[u32; 4]>>>();
  if !cfg!(miri) {
    check::<Uint<U256, Box<[u64; 4]>>, Int<U256, Box<[u64; 4]>>>();
    check::<Uint<U257, Box<[u128; 4]>>, Int<U257, Box<[u128; 4]>>>();
    check::<Uint<U257, Box<[u64; 5]>>, Int<U257, Box<[u64; 5]>>>();
    check::<Uint<U960, Box<[u64; 15]>>, Int<U960, Box<[u64; 15]>>>();
    check::<Uint<U1023, Box<[u64; 16]>>, Int<U1023, Box<[u64; 16]>>>();
    check::<Uint<U1024, Box<[u64; 16]>>, Int<U1024, Box<[u64; 16]>>>();
    check::<Uint<U1024, Box<[u64; 17]>>, Int<U1024, Box<[u64; 17]>>>();
    check::<Uint<U1024, Box<[u16; 64]>>, Int<U1024, Box<[u16; 64]>>>();
    check::<Uint<U65536, Box<[u64; 1024]>>, Int<U65536, Box<[u64; 1024]>>>();
  }
}

#[test]
fn inline_rows_are_constant_expressions() {
  type I = Int<U256, [u64; 4]>;
  type U = Uint<U256, [u64; 4]>;
  const TOP: U = U::ONE.rotate_right(1);
  const WRAP: (I, bool) = I::MAX.overflowing_add_unsigned(&TOP);
  const MID: I = I::MIN.midpoint(&I::MAX);
  const NEG: I = I::MIN.saturating_neg();
  const BIT: I = {
    let mut x = I::ZERO;
    x.set_bit(255, true);
    x
  };
  assert_eq!(TOP.to_limbs(), [0, 0, 0, 1 << 63]);
  assert_eq!((WRAP.0.to_limbs(), WRAP.1), ([u64::MAX; 4], true));
  assert_eq!(MID, I::ZERO);
  assert_eq!(NEG, I::MAX);
  assert_eq!(BIT, I::MIN);
}
