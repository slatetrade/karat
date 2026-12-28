use core::fmt::Debug;

use ::subtle::ConditionallyNegatable;
use typenum::{U0, U7, U8, U9, U16, U65, U128, U197, U256};

use super::*;
use crate::{FitsBits, bigint::floats::Words, i0, i7, u0, u7};

// If the trait applies, both impls supply item and its type argument is ambiguous.
macro_rules! assert_not_implemented {
  ($($ty:ty: $bound:path;)+) => {$(
    const _: fn() = || {
      trait Once<A> {
        fn item() {}
      }
      impl<T> Once<()> for T {}
      impl<T: $bound> Once<u8> for T {}
      let _ = <$ty as Once<_>>::item;
    };
  )+};
}

assert_not_implemented! {
  i7: ConditionallySelectable;
  Int<U256>: ConditionallySelectable;
  NonZeroInt<U7>: ConditionallySelectable;
  NonZeroInt<U256>: ConditionallySelectable;
  Int<U256>: ConditionallyNegatable;
  NonZeroInt<U256>: ConditionallyNegatable;
  Uint<U256>: ConditionallyNegatable;
  NonZeroUint<U256>: ConditionallyNegatable;
  FixedBits<U256>: ConditionallyNegatable;
  FixedBytes<U256>: ConditionallyNegatable;
  FixedHash<U256>: ConditionallyNegatable;
}

fn equality<T: ConstantTimeEq + Eq>(a: &T, b: &T) {
  assert!(bool::from(a.ct_eq(a)));
  assert_eq!(bool::from(a.ct_eq(b)), a == b);
  assert_eq!(bool::from(b.ct_ne(a)), a != b);
}

fn select<T: ConstantTimeEq + ConditionallySelectable + Debug + Eq>(a: T, b: T) {
  equality(&a, &b);
  for (bit, expected) in [(0, a), (1, b)] {
    let choice = Choice::from(bit);
    assert_eq!(T::conditional_select(&a, &b, choice), expected);
    let mut x = a;
    x.conditional_assign(&b, choice);
    assert_eq!(x, expected);
    let mut y = b;
    let mut x = a;
    T::conditional_swap(&mut x, &mut y, choice);
    assert_eq!(x, expected);
    assert_eq!(y, if bit == 0 { b } else { a });
  }
}

fn order<T: ConstantTimeLess + Ord>(a: &T, b: &T) {
  equality(a, b);
  assert_eq!(bool::from(a.ct_gt(b)), a > b);
  assert_eq!(bool::from(a.ct_lt(b)), a < b);
  assert_eq!(bool::from(b.ct_gt(a)), b > a);
  assert_eq!(bool::from(b.ct_lt(a)), b < a);
}

#[test]
fn native_and_empty() {
  order(&u0::ZERO, &u0::ZERO);
  equality(&i0::ZERO, &i0::ZERO);
  select(FixedBytes::<U0>::ZERO, FixedBytes::<U0>::ZERO);
  select(u7::ZERO, u7::MAX);
  equality(&i7::MIN, &i7::MAX);
  select(i7::MIN.cast_unsigned(), i7::MAX.cast_unsigned());
  equality(&NonZeroInt::<U7>::MIN, &NonZeroInt::<U7>::MAX);
  select(NonZeroUint::<U128>::MIN, NonZeroUint::<U128>::MAX);
  equality(&Int::<U128>::MIN, &Int::<U128>::MAX);
  select(FixedBits::<U9>::ZERO, FixedBits::from_uint(Uint::<U9>::MAX));
  let a = FixedBytes::<U9>::ZERO;
  let b = FixedBytes::<U9>::try_from_slice(&[1, 0]).unwrap();
  let inherent: bool = a.ct_eq(&b);
  assert!(!inherent);
  select(a, b);
  select(
    FixedHash::from_fixed_bytes(a),
    FixedHash::from_fixed_bytes(b),
  );
}

#[test]
fn every_byte_pair_and_every_short_word() {
  for word in 0..=u16::MAX {
    let [a, b] = word.to_be_bytes();
    let x = Uint::<U8>::new(a);
    let y = Uint::<U8>::new(b);
    order(&x, &y);
    select(x, y);
    equality(&Int::<U8>::new(a as i8), &Int::<U8>::new(b as i8));
    let x = Uint::<U16, [u8; 2]>::from_limbs([b, a]);
    let y = Uint::<U16, [u8; 2]>::from_limbs([a, b]);
    order(&x, &y);
    select(x, y);
  }
}

#[test]
fn highest_difference_wins() {
  type U = Uint<U65, [u64; 4]>;
  let low = U::checked_from_limbs([u64::MAX, 0, 0, 0]).unwrap();
  let high = U::checked_from_limbs([0, 1, 0, 0]).unwrap();
  order(&low, &high);
  order(&high, &high);
  select(low, high);
  select(
    NonZeroUint::<U65, [u64; 4]>::new(low).unwrap(),
    NonZeroUint::<U65, [u64; 4]>::new(high).unwrap(),
  );

  let mut rng = Words::new(821);
  for bit in 0..256 {
    let raw: [u64; 4] = core::array::from_fn(|_| rng.next());
    let mut other = raw;
    other[bit / 64] ^= 1 << (bit % 64);
    let a = Uint::<U256>::from_limbs(raw);
    let b = Uint::<U256>::from_limbs(other);
    order(&a, &b);
    select(a, b);
    equality(
      &Int::<U256>::from_limbs(raw),
      &Int::<U256>::from_limbs(other),
    );
    select(FixedBits::from_uint(a), FixedBits::from_uint(b));
    select(
      FixedHash::<U256>::from_be_bytes(a.to_be_bytes::<32>()),
      FixedHash::<U256>::from_be_bytes(b.to_be_bytes::<32>()),
    );
  }
}

#[test]
fn array_limbs() {
  macro_rules! limbs {
    ($($limb:ty; $n:literal),+) => {$({
      type R = [$limb; $n];
      type U = Uint<U256, R>;
      type S = Int<U256, R>;
      order(&U::ZERO, &U::MAX);
      select(U::ONE, U::MAX);
      equality(&S::MIN, &S::MAX);
      equality(&NonZeroInt::<U256, R>::MIN, &NonZeroInt::<U256, R>::MAX);
      select(FixedBytes::<U256, R>::ZERO, FixedBytes::<U256, R>::repeat_byte(0xff));
      select(FixedHash::<U256, R>::ZERO, FixedHash::<U256, R>::repeat_byte(0x80));
    })+};
  }
  limbs!(u8; 32, u16; 16, u32; 8, u64; 4, u128; 2);
}

fn flip_each_bit<R: UintRepr + IntRepr + BytesRepr>()
where
  U197: FitsBits<R> + FitsBytes<R>,
{
  use crate::{FixedByteSeq, IntegerBytes};

  fn different<T: ConstantTimeEq>(a: &T, b: &T) {
    assert!(bool::from(b.ct_eq(b)));
    assert!(!bool::from(a.ct_eq(b)));
    assert!(bool::from(b.ct_ne(a)));
  }

  // Starting with two set bits keeps both operands nonzero even when one bit is cleared.
  let mut initial = [0u8; 25];
  initial[24] = 3;
  let unsigned = Uint::<U197, R>::checked_from_be_slice(&initial).unwrap();
  let signed = Int::<U197, R>::checked_from_be_slice(&initial).unwrap();
  let nonzero_u =
    NonZeroUint::<U197, <R as UintRepr>::NonZero>::try_from(unsigned.clone()).unwrap();
  let nonzero_i = NonZeroInt::<U197, <R as IntRepr>::NonZero>::try_from(signed.clone()).unwrap();
  let bits = FixedBits::from_uint(unsigned);
  let hash = FixedHash::from_fixed_bytes(FixedBytes::<U197, R>::try_from_slice(&initial).unwrap());
  for bit in 0..197 {
    let mut changed = initial;
    changed[24 - bit / 8] ^= 1 << (bit % 8);
    let u = FixedBits::from_uint(Uint::<U197, R>::checked_from_be_slice(&changed).unwrap());
    // Flipping bit 196 sets the sign, which must extend through the unused storage bits.
    let i = Int::<U197, R>::wrapping_from_be_slice(&changed);
    let h = FixedHash::from_fixed_bytes(FixedBytes::<U197, R>::try_from_slice(&changed).unwrap());
    order(bits.as_uint(), u.as_uint());
    different(&bits, &u);
    different(&signed, &i);
    different(hash.as_fixed_bytes(), h.as_fixed_bytes());
    different(&hash, &h);
    different(
      &nonzero_u,
      &NonZeroUint::<U197, <R as UintRepr>::NonZero>::try_from(u.into_uint()).unwrap(),
    );
    different(
      &nonzero_i,
      &NonZeroInt::<U197, <R as IntRepr>::NonZero>::try_from(i).unwrap(),
    );
  }
}

#[test]
fn partial_top_limb_differences() {
  flip_each_bit::<[u8; 25]>();
  flip_each_bit::<[u16; 13]>();
  flip_each_bit::<[u32; 7]>();
  flip_each_bit::<[u64; 4]>();
  flip_each_bit::<[u128; 2]>();
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_comparisons() {
  macro_rules! heap {
    ($ptr:ident) => {{
      flip_each_bit::<$ptr<[u16; 13]>>();
      type R = $ptr<[u64; 4]>;
      type U = Uint<U256, R>;
      type S = Int<U256, R>;
      let a = U::from($ptr::new([1, 0, 0, 0]));
      let b = U::from($ptr::new([0, 0, 0, 1]));
      order(&a, &b);
      let x = NonZeroUint::<U256, R>::try_from(a.clone()).unwrap();
      let y = NonZeroUint::<U256, R>::try_from(b.clone()).unwrap();
      equality(&x, &y);
      equality(&FixedBits::from_uint(a), &FixedBits::from_uint(b));
      let a = S::from($ptr::new([u64::MAX; 4]));
      let b = S::from($ptr::new([u64::MAX, 0, 0, 0]));
      equality(&a, &b);
      equality(
        &NonZeroInt::<U256, R>::try_from(a).unwrap(),
        &NonZeroInt::<U256, R>::try_from(b).unwrap(),
      );
      let a = FixedBytes::<U256, R>::zero();
      let b = FixedBytes::<U256, R>::repeat_byte(0xf0);
      equality(&a, &b);
      equality(
        &FixedHash::from_fixed_bytes(a),
        &FixedHash::from_fixed_bytes(b),
      );
    }};
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::{boxed::Box, rc::Rc};
    heap!(Box);
    heap!(Rc);
    #[cfg(target_has_atomic = "ptr")]
    {
      use std::sync::Arc;
      heap!(Arc);
    }
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    use triomphe::Arc;
    heap!(Arc);
  }
}
