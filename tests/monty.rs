//! The public ring interface, with ordinary arithmetic and BigUint as independent oracles.

use std::{
  collections::hash_map::DefaultHasher,
  hash::{Hash, Hasher},
  panic::catch_unwind,
};

use karat::{
  ConstMonty, Monty, MontyParams, Uint, monty_modulus,
  traits::{FitsBits, MontyOps},
  typenum::{Sum, U, U1, U7, U64, U127, U128, U200, U1024, U2048, U4096},
  u0, u7, u256, u512,
};
use num_bigint::BigUint;

monty_modulus!(Mod101, u7, u7::new(101));
type F = ConstMonty<Mod101, u7>;

const P: MontyParams<u7> = MontyParams::<u7>::new(u7::new(101));
const X: Monty<'static, u7> = P.encode(&u7::new(30));
const Y: Monty<'static, u7> = P.encode(&u7::new(40));
const A: F = F::from_uint(&u7::new(30));
const B: F = F::from_uint(&u7::new(40));

#[test]
fn constants_and_the_trivial_ring() {
  const OPS: [u7; 10] = [
    X.add(&Y).to_uint(),
    X.sub(&Y).to_uint(),
    X.mul(&Y).to_uint(),
    X.neg().to_uint(),
    X.double().to_uint(),
    X.halve().to_uint(),
    X.square().to_uint(),
    X.inv().unwrap().to_uint(),
    X.pow_le_words(&[3, 0]).to_uint(),
    X.checked_add(&X).unwrap().to_uint(),
  ];
  const NAMED: [u7; 10] = [
    A.add(&B).to_uint(),
    A.sub(&B).to_uint(),
    A.mul(&B).to_uint(),
    A.neg().to_uint(),
    A.double().to_uint(),
    A.halve().to_uint(),
    A.square().to_uint(),
    A.inv().unwrap().to_uint(),
    A.pow_le_words(&[3, 0]).to_uint(),
    A.add(&A).to_uint(),
  ];
  const _: () = assert!(P.zero().is_zero() && P.one().is_one());
  const _: () = assert!(F::ZERO.is_zero() && F::ONE.is_one());
  const _: () = assert!(X.checked_mul(&Y).is_some() && X.checked_sub(&Y).is_some());
  const _: () = assert!(MontyParams::<u0>::checked_new(u0::ZERO).is_none());
  type Empty = Uint<U<0>, [u32; 2]>;
  assert!(MontyParams::<Empty>::checked_new(Empty::ZERO).is_none());
  assert_eq!(
    OPS.map(|x| x.value()),
    [70, 91, 89, 71, 60, 15, 92, 64, 33, 60]
  );
  assert_eq!(NAMED, OPS);
  assert_eq!(F::PARAMS.modulus(), &u7::new(101));
  assert_eq!(F::one(), F::ONE);
  assert_eq!(F::zero(), F::ZERO);
  assert_eq!(size_of::<F>(), size_of::<u7>());
  let p = MontyParams::<Uint<U1>>::new(Uint::<U1>::ONE);
  let z = p.zero();
  assert_eq!(p.one(), z);
  assert!(z.is_one() && z.is_zero());
  assert_eq!(z.inv(), Some(z));
  assert_eq!(z.pow(&u0::ZERO), z);
  assert_eq!(p.encode(&Uint::<U1>::ONE), z);
  assert_eq!(P.zero().pow_le_words(&[]), P.one());
  assert_eq!(P.zero().pow(&u0::ZERO), P.one());
  assert!(P.zero().inv().is_none());
  let q = MontyParams::<u7>::new(u7::new(15));
  assert!(q.encode(&u7::new(6)).inv().is_none());
  assert_eq!(q.encode(&u7::new(7)).inv().unwrap().to_uint().value(), 13);
}

fn hash(x: impl Hash) -> u64 {
  let mut h = DefaultHasher::new();
  x.hash(&mut h);
  h.finish()
}

#[test]
fn parameters_are_keyed_by_the_modulus() {
  let modulus = u256::from_limbs([17, 0, 0, 1]);
  let p = MontyParams::<u256>::new(modulus);
  let cloned = p.clone();
  assert_eq!(cloned, p);
  assert_eq!(cloned.encode(&u256::ONE), p.one());
  assert_eq!(hash(&cloned), hash(modulus));
  assert_ne!(p, MontyParams::<u256>::new(u256::from_limbs([17, 0, 0, 2])));

  let keys = std::collections::HashSet::from([cloned]);
  assert!(keys.contains(&MontyParams::<u256>::new(modulus)));
}

#[test]
fn identity_is_the_modulus_and_the_residue() {
  let p = MontyParams::<u7>::new(u7::new(101));
  let q = MontyParams::<u7>::new(u7::new(101));
  let x = p.encode(&u7::new(7));
  let y = q.encode(&u7::new(108));
  assert_eq!(x, y);
  assert_eq!(hash(x), hash(y));
  assert!(core::ptr::eq((x * y).params(), &p));
  assert_eq!(x.checked_mul(&y).unwrap().to_uint().value(), 49);
  assert_eq!(x.checked_sub(&y), Some(p.zero()));
  assert_eq!(x.checked_add(&y).unwrap().to_uint().value(), 14);
  assert_eq!(format!("{x:+05}"), "+0007");
  assert_eq!(format!("{X:?}"), "Monty { value: 30, modulus: 101 }");
  assert_eq!(format!("{A:?}"), "ConstMonty { value: 30, modulus: 101 }");
  assert_eq!(format!("{A}"), "30");
  assert_eq!(hash(A), hash(F::from_uint(&u7::new(30))));

  let left = MontyParams::<u7>::new(u7::new(3));
  let right = MontyParams::<u7>::new(u7::new(7));
  // Both encoded ones have the bits of 2. Neither the bits nor the lifetime proves identity.
  assert_ne!(left.one(), right.one());
  assert_ne!(left.zero(), right.zero());
  assert_eq!(left.one().checked_add(&right.one()), None);
  assert_eq!(left.zero().checked_sub(&right.zero()), None);
  assert_eq!(left.zero().checked_mul(&right.one()), None);
  assert!(catch_unwind(|| left.one() + right.one()).is_err());
  assert!(catch_unwind(|| left.zero() - right.zero()).is_err());
  assert!(catch_unwind(|| left.zero() * right.one()).is_err());
  assert!(catch_unwind(|| left.zero().add(&right.one())).is_err());
  assert!(catch_unwind(|| left.zero().sub(&right.zero())).is_err());
  assert!(catch_unwind(|| left.one().mul(&right.zero())).is_err());
  assert!(catch_unwind(|| MontyParams::<u7>::new(u7::ZERO)).is_err());
  assert!(catch_unwind(|| MontyParams::<u7>::new(u7::new(6))).is_err());

  // The low-limb inverses agree, even though the moduli do not.
  let small = MontyParams::<u256>::new(u256::from_limbs([17, 0, 0, 0]));
  let large = MontyParams::<u256>::new(u256::from_limbs([17, 0, 0, 1]));
  assert_ne!(small.zero(), large.zero());
  assert!(small.one().checked_mul(&large.one()).is_none());
  assert!(catch_unwind(|| small.one() * large.one()).is_err());
}

#[test]
fn operators_on_values_and_references() {
  macro_rules! check {
    ($a:expr, $b:expr) => {{
      let (a, b) = ($a, $b);
      let (ar, br) = (&a, &b);
      for z in [a + b, ar + b, a + br, ar + br] {
        assert_eq!(z.to_uint().value(), 70);
      }
      for z in [a - b, ar - b, a - br, ar - br] {
        assert_eq!(z.to_uint().value(), 91);
      }
      for z in [a * b, ar * b, a * br, ar * br] {
        assert_eq!(z.to_uint().value(), 89);
      }
      for z in [-a, -ar] {
        assert_eq!(z.to_uint().value(), 71);
      }
    }};
  }
  check!(A, B);
  check!(X, Y);
}

fn sweep<D: FitsBits<u16>>() {
  let count = 1u64 << D::U32;
  let uint = |v: u64| Uint::<D, u16>::new(v as u16);
  let limit = if cfg!(miri) { count.min(8) } else { count };
  for a in 0..limit {
    // Odd multiplication permutes the encodings, so both inputs and candidate moduli
    // traverse the entire width in a linear sweep.
    let raw = (109 * a + 53) & (count - 1);
    assert_eq!(
      MontyParams::<Uint<D, u16>>::checked_new(uint(raw)).is_some(),
      raw % 2 == 1
    );
    let m = raw | 1;
    let p = MontyParams::<Uint<D, u16>>::new(uint(m));
    let b = count - 1 - a;
    let x = p.encode(&uint(a));
    let y = p.encode(&uint(b));
    let value = |z: Monty<'_, Uint<D, u16>>| u64::from(z.to_uint().value());
    assert_eq!(value(x), a % m);
    assert_eq!(value(x + y), (a + b) % m);
    assert_eq!(value(x - y), (a + m - b % m) % m);
    assert_eq!(value(x * y), (a * b) % m);
    assert_eq!(value(-x), (m - a % m) % m);
    assert_eq!(value(x.double()), (2 * a) % m);
    assert_eq!(value(x.halve()), (a % m + (a % m % 2) * m) / 2);
    assert_eq!(value(x.square()), a * a % m);
  }
}

#[test]
fn all_encodings_through_sixteen_bits() {
  macro_rules! widths {
    ($($bits:literal),*) => { $(sweep::<U<$bits>>();)* };
  }
  widths!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16);
}

#[test]
fn every_small_triple() {
  let max = if cfg!(miri) { 7 } else { 15 };
  type Tiny = Uint<U<4>>;
  for m in (1..=max).step_by(2) {
    let p = MontyParams::<Tiny>::new(Tiny::new(m));
    for a in 0..=max {
      let x = p.encode(&Tiny::new(a));
      let inverse = (0..m).find(|b| a * b % m == 1 % m);
      assert_eq!(x.inv().map(|y| y.to_uint().value()), inverse);
      for b in 0..=max {
        let y = p.encode(&Tiny::new(b));
        assert_eq!((x + y).to_uint().value(), (a + b) % m);
        assert_eq!((x - y).to_uint().value(), (a + m - b % m) % m);
        assert_eq!((x * y).to_uint().value(), a * b % m);
        let power = (0..b).fold(1 % m, |v, _| v * a % m);
        assert_eq!(x.pow(&Tiny::new(b)).to_uint().value(), power);
      }
    }
  }
}

#[test]
fn carry_above_a_full_limb() {
  type Byte = Uint<U<8>>;
  let p = MontyParams::<Byte>::new(Byte::new(251));
  // The encoding of 49 is 245. Both the sum and the even representative need nine bits.
  let x = p.encode(&Byte::new(49));
  assert_eq!((x + x).to_uint().value(), 98);
  assert_eq!(x.halve().to_uint().value(), 150);
  assert_eq!((p.zero() - x).to_uint().value(), 202);
}

fn big<T: karat::traits::IntegerBytes>(x: T) -> BigUint {
  let mut bytes = vec![0; T::BYTES];
  x.copy_le_bytes_to(&mut bytes);
  BigUint::from_bytes_le(&bytes)
}

fn generic<E: MontyOps>(x: &E, y: &E, a: &BigUint, b: &BigUint, m: &BigUint) {
  let value = |z: E| big(z.to_uint());
  let r = a % m;
  assert_eq!(big(x.to_uint()), r);
  assert_eq!(x.is_zero(), r == BigUint::from(0u8));
  assert_eq!(x.is_one(), r == BigUint::from(1u8) % m);
  assert_eq!(value(<E as MontyOps>::add(x, y)), (a + b) % m);
  assert_eq!(value(<E as MontyOps>::sub(x, y)), (a + m - b % m) % m);
  assert_eq!(value(<E as MontyOps>::mul(x, y)), a * b % m);
  assert_eq!(value(<E as MontyOps>::neg(x)), (m - &r) % m);
  assert_eq!(value(x.square()), a * a % m);
  assert_eq!(value(x.double()), (a << 1usize) % m);
  let half = if r.bit(0) { &r + m } else { r } >> 1usize;
  assert_eq!(value(x.halve()), half);
  assert_eq!(x.inv().map(value), a.modinv(m));
  let exponent = Uint::<U64>::new(65537);
  let expected = a.modpow(&BigUint::from(65537u32), m);
  assert_eq!(value(x.pow(&exponent)), expected);
  assert_eq!(value(x.pow_le_words(&[65537, 0])), expected);
  assert_eq!(
    value(x.clone() * y.clone() + x.square()),
    (a * b + a * a) % m
  );
}

// The same stream supplies dense limbs and long runs, independent of the storage under test.
fn samples(bits: u32, mut check: impl FnMut(&BigUint, &BigUint, &BigUint)) {
  let radix = BigUint::from(1u8) << bits;
  let max = &radix - 1u8;
  let mid = &radix >> 1usize;
  check(&max, &(&max - 1u8), &max);
  check(&(&max - 1u8), &(&max - 2u8), &max);
  check(&max, &mid, &(&mid + 1u8));
  check(&(&mid + 1u8), &max, &(&mid - 1u8));
  check(&max, &(&mid - 1u8), &BigUint::from(101u8));
  if cfg!(miri) {
    return;
  }
  let mut seed = 0x5edb_1073_94c8_b27du64;
  let mut draw = |runs| {
    let mut bytes = vec![0; bits.div_ceil(8) as usize];
    for byte in &mut bytes {
      seed ^= seed << 13;
      seed ^= seed >> 7;
      seed ^= seed << 17;
      *byte = if runs && seed & 3 != 0 {
        if seed & 4 == 0 { 0 } else { 255 }
      } else {
        (seed >> 32) as u8
      };
    }
    BigUint::from_bytes_le(&bytes) & &max
  };
  for i in 0..if cfg!(debug_assertions) { 3 } else { 12 } {
    let a = draw(i % 2 == 1);
    let b = draw(i % 3 == 2);
    let m = draw(i % 3 == 0) | BigUint::from(1u8);
    check(&a, &b, &m);
  }
}

macro_rules! exercise {
  ($ty:ty) => {{
    type W = $ty;
    samples(W::BITS, |a, b, m| {
      let read = |v: &BigUint| W::checked_from_le_slice(&v.to_bytes_le()).unwrap();
      let p = MontyParams::<W>::new(read(m));
      let x = p.encode(&read(a));
      let y = p.encode(&read(b));
      generic(&x, &y, a, b, m);
      assert_eq!(big(x.square().to_uint()), a * a % m);
      assert_eq!(x.inv().map(|z| big(z.to_uint())), a.modinv(m));
    });
  }};
}

#[test]
fn partial_and_padded_widths() {
  exercise!(Uint<U127>);
  exercise!(Uint<U128>);
  exercise!(Uint<U200, [u64; 4]>);
  if !cfg!(miri) {
    exercise!(Uint<U200, [u8; 25]>);
    exercise!(Uint<U200, [u16; 13]>);
    exercise!(Uint<U200, [u32; 7]>);
    exercise!(Uint<U200, [u128; 2]>);
    exercise!(Uint<U200, [u64; 8]>);
    exercise!(Uint<U<255>, [u64; 4]>);
    exercise!(u256);
    exercise!(Uint<U<257>, [u64; 5]>);
  }
}

#[test]
fn square_and_length_boundaries() {
  exercise!(Uint<U<320>, [u64; 5]>);
  if cfg!(miri) {
    return;
  }
  exercise!(u512);
  exercise!(Uint<U<1023>>);
  exercise!(Uint<U1024>);
  exercise!(Uint<Sum<U1024, U1>, [u64; 17]>);
  exercise!(Uint<U<336>, [u8; 42]>);
  exercise!(Uint<U<344>, [u8; 43]>);
  exercise!(Uint<U<352>, [u8; 44]>);
  exercise!(Uint<U2048>);
  exercise!(Uint<U4096>);
}

#[test]
#[cfg(not(any(miri, target_arch = "wasm32", target_pointer_width = "16")))]
fn short_modulus_in_the_widest_default_storage() {
  std::thread::Builder::new()
    .stack_size(16 * 1024 * 1024)
    .spawn(|| {
      type W = Uint<karat::typenum::U65536>;
      let p = MontyParams::<W>::new(W::from(101u8));
      let x = p.encode(&W::MAX);
      let y = p.encode(&W::from(91u8));
      let expected = ((BigUint::from(1u8) << 65536usize) - 1u8) * 91u8 % 101u8;
      assert_eq!(big((x * y).to_uint()), expected);
    })
    .unwrap()
    .join()
    .unwrap();
}

#[test]
fn arbitrary_width_public_exponents() {
  let p = MontyParams::<u7>::new(u7::new(101));
  let x = p.encode(&u7::new(30));
  for bit in [0usize, 1, 6, 7, 63, 64, 65, 127, 128, 255, 256, 511] {
    let mut words = [0u64; 9];
    words[bit / 64] = 1 << (bit % 64);
    words[0] |= 1;
    let e = (BigUint::from(1u8) << bit) | BigUint::from(1u8);
    let wide = u512::checked_from_le_slice(&e.to_bytes_le()).unwrap();
    let expected = BigUint::from(30u8).modpow(&e, &BigUint::from(101u8));
    assert_eq!(big(x.pow(&wide).to_uint()), expected);
    assert_eq!(big(x.pow_le_words(&words).to_uint()), expected);
    assert_eq!(big(A.pow(&wide).to_uint()), expected);
    assert_eq!(big(A.pow_le_words(&words).to_uint()), expected);
  }
  let e = Uint::<U200, [u8; 25]>::MAX;
  let expected = BigUint::from(30u8).modpow(&big(e), &BigUint::from(101u8));
  assert_eq!(big(x.pow(&e).to_uint()), expected);
}

#[test]
fn named_moduli_with_each_limb() {
  macro_rules! named {
    ($uint:ty) => {{
      type I = $uint;
      monty_modulus!(Marker, I, I::MAX);
      type R = ConstMonty<Marker, I>;
      const X: R = R::from_uint(&I::ONE);
      const Y: R = X.double().square();
      assert_eq!(big(Y.to_uint()), BigUint::from(4u8));
      assert_eq!(R::from_uint(&I::MAX), R::ZERO);
    }};
  }
  named!(Uint<U7, u8>);
  named!(Uint<U7, u16>);
  named!(Uint<U7, u32>);
  named!(Uint<U7, u64>);
  named!(Uint<U7, u128>);
  named!(Uint<U200, [u8; 25]>);
  named!(Uint<U200, [u16; 13]>);
  named!(Uint<U200, [u32; 7]>);
  named!(Uint<U200, [u64; 4]>);
  named!(Uint<U200, [u128; 2]>);
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_values_share_the_inline_parameters() {
  use karat::traits::ArrayInteger;

  monty_modulus!(Mod, u256, u256::from_limbs([101, 0, 0, 0]));
  let p = MontyParams::<u256>::new(u256::from(101u8));
  macro_rules! check {
    ($storage:ty) => {{
      type H = Uint<karat::typenum::U256, $storage>;
      type C = ConstMonty<Mod, H>;
      let a = H::checked_from_limbs([130, 0, 0, 0]).unwrap();
      let b = H::checked_from_limbs([172, 0, 0, 0]).unwrap();
      let x = p.encode_stored(&a);
      let y = p.encode_stored(&b);
      let z = C::from_uint(&a);
      let w = C::from_uint(&b);
      let (aa, bb, m) = (big(a.clone()), big(b.clone()), BigUint::from(101u8));
      generic(&x, &y, &aa, &bb, &m);
      generic(&z, &w, &aa, &bb, &m);
      assert_eq!(big((&x * &y).to_uint()), &aa * &bb % &m);
      assert_eq!(big(x.checked_mul(&y).unwrap().to_uint()), &aa * &bb % &m);
      assert_eq!(big(z.inv().unwrap().to_uint()), aa.modinv(&m).unwrap());
      assert_eq!(big(x.pow(&b).to_uint()), aa.modpow(&bb, &m));
      assert_eq!(big(z.pow_le_words(&[172]).to_uint()), aa.modpow(&bb, &m));
      assert_eq!(x.clone() - &x, p.zero_stored::<$storage>());
      assert_eq!(x.inv().unwrap() * x, p.one_stored::<$storage>());
      assert_eq!(C::zero() + C::one(), C::one());
      assert_eq!(format!("{z}"), "29");
      assert_eq!(format!("{y:?}"), "Monty { value: 71, modulus: 101 }");
    }};
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  check!(Box<[u64; 4]>);
  #[cfg(any(feature = "std", feature = "alloc"))]
  check!(std::rc::Rc<[u64; 4]>);
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  check!(std::sync::Arc<[u64; 4]>);
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  check!(triomphe::Arc<[u64; 4]>);
}

#[cfg(any(feature = "alloc", feature = "std"))]
#[test]
fn wide_boxed_power_and_nonunit() {
  use karat::traits::ArrayInteger;
  type W = Uint<U4096>;
  type H = Uint<U4096, Box<[u64; 64]>>;
  let p = MontyParams::<W>::new(W::MAX);
  let x = H::checked_from_limbs([0xabab_abab_abab_abab; 64]).unwrap();
  let z = p.encode_stored(&x);
  assert!(z.inv().is_none());
  let e = if cfg!(miri) { 3 } else { 91 };
  assert_eq!(
    big(z.pow_le_words(&[e]).to_uint()),
    big(x).modpow(&BigUint::from(e), &big(W::MAX))
  );
}

#[cfg(feature = "zeroize")]
#[test]
fn wiping_leaves_a_zero_in_the_same_ring() {
  use zeroize::Zeroize;
  let mut x = X;
  let p = x.params();
  x.zeroize();
  assert!(core::ptr::eq(x.params(), p));
  assert_eq!(x, p.zero());
  let mut y = A;
  y.zeroize();
  assert_eq!(y, F::ZERO);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::traits::ArrayInteger;
    type H = Uint<karat::typenum::U256, Box<[u64; 4]>>;
    monty_modulus!(Q, u256, u256::MAX);
    let v = H::checked_from_limbs([91, 0, 0, 0]).unwrap();
    let p = MontyParams::<u256>::new(u256::MAX);
    let mut x = p.encode_stored(&v);
    let mut y = ConstMonty::<Q, H>::from_uint(&v);
    x.zeroize();
    y.zeroize();
    assert!(x.is_zero());
    assert!(y.is_zero());
  }
}
