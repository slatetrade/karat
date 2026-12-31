//! `gcd` and `extended_gcd` across widths, limb types, spare limbs and heap storages against
//! `num-bigint`.

#![cfg(any(feature = "std", feature = "alloc"))]

#[cfg(target_has_atomic = "ptr")]
use std::sync::Arc;

use karat::{
  Int, Uint,
  traits::{
    ArrayInteger, ExtendedGcd, FixedInteger, IntegerBytes, IntegerMath, SignedFixedInteger,
    UnsignedFixedInteger,
  },
  typenum::{U0, U1, U2, U7, U8, U63, U64, U65, U128, U129, U200, U256, U512, U2048, U4096},
};
use num_bigint::{BigInt, Sign};
use num_integer::Integer;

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

fn big_extended_gcd(a: &BigInt, b: &BigInt) -> (BigInt, BigInt, BigInt) {
  if *a == BigInt::ZERO && *b == BigInt::ZERO {
    return (BigInt::ZERO, BigInt::ZERO, BigInt::ZERO);
  }
  let bezout = Integer::extended_gcd(a, b);
  assert_eq!(a * &bezout.x + b * &bezout.y, bezout.gcd);
  (bezout.gcd, bezout.x, bezout.y)
}

fn fibonacci_pair(limit: &BigInt) -> (BigInt, BigInt) {
  let (mut f0, mut f1) = (BigInt::from(1u8), BigInt::from(1u8));
  while &f0 + &f1 <= *limit {
    let next = &f0 + &f1;
    f0 = f1;
    f1 = next;
  }
  (f1, f0)
}

fn check<U, I>()
where
  U: FixedInteger
    + ArrayInteger
    + IntegerBytes
    + IntegerMath<Magnitude = U>
    + ExtendedGcd<Coefficient = I>
    + UnsignedFixedInteger<Signed = I>,
  I: FixedInteger
    + ArrayInteger
    + IntegerBytes
    + IntegerMath<Magnitude = U>
    + ExtendedGcd<Coefficient = I>
    + SignedFixedInteger<Unsigned = U>,
  U::Array: AsRef<[U::Limb]>,
  I::Array: AsRef<[I::Limb]>,
  U::Limb: Copy + Into<u128>,
  I::Limb: Copy + Into<u128>,
{
  let unsigned = |v: U| BigInt::from_bytes_le(Sign::Plus, &words(&v));
  let signed = |v: I| BigInt::from_signed_bytes_le(&words(&v));
  let bits = I::BITS;
  assert!(bits >= 2);
  let modulus = BigInt::from(1u8) << (bits as usize);
  let sign = &modulus >> 1u32;
  let mask = &modulus - 1u8;
  let min = -&sign;
  let max = &sign - 1u8;

  let mut u_vals = Vec::new();
  let mut push_u = |v: BigInt| {
    if v >= BigInt::ZERO && v <= mask && !u_vals.contains(&v) {
      u_vals.push(v);
    }
  };
  push_u(BigInt::ZERO);
  push_u(BigInt::from(1u8));
  push_u(mask.clone());
  push_u(&mask - 1u8);
  let pow2 = BigInt::from(1u8) << ((bits / 2) as usize);
  push_u(pow2.clone());
  if bits >= 16 {
    let shift = ((bits / 2) & !7) as usize;
    let base = BigInt::from(3u8) << shift;
    if &base * 3u8 <= mask {
      push_u(base.clone());
      push_u(&base * 3u8);
    }
    let shifted_five = BigInt::from(5u8) << shift;
    if shifted_five <= mask {
      push_u(shifted_five);
    }
  }
  let (uf1, uf0) = fibonacci_pair(&mask);
  push_u(uf1);
  push_u(uf0);

  if cfg!(miri) && u_vals.len() > 6 {
    u_vals = vec![
      u_vals[0].clone(),
      u_vals[1].clone(),
      u_vals[2].clone(),
      u_vals[4].clone(),
      u_vals[u_vals.len() - 2].clone(),
      u_vals[u_vals.len() - 1].clone(),
    ];
  }

  let u_ints: Vec<U> = u_vals
    .iter()
    .map(|v| U::checked_from_le_slice(&v.to_signed_bytes_le()).unwrap())
    .collect();

  for (i, a) in u_vals.iter().enumerate() {
    for (j, b) in u_vals.iter().enumerate() {
      let g = unsigned(u_ints[i].gcd(&u_ints[j]));
      assert_eq!(g, Integer::gcd(a, b), "Uint<{bits}> gcd({a}, {b})");
      let (eg, ex, ey) = u_ints[i].extended_gcd(&u_ints[j]);
      let (eg, ex, ey) = (unsigned(eg), signed(ex), signed(ey));
      assert_eq!(a * &ex + b * &ey, eg, "Uint<{bits}> bezout({a}, {b})");
      assert_eq!(
        (eg, ex, ey),
        big_extended_gcd(a, b),
        "Uint<{bits}> extended_gcd({a}, {b})"
      );
    }
  }

  let mut i_vals = Vec::new();
  let mut push_i = |v: BigInt| {
    if v >= min && v <= max && !i_vals.contains(&v) {
      i_vals.push(v);
    }
  };
  push_i(BigInt::ZERO);
  push_i(BigInt::from(1u8));
  push_i(BigInt::from(-1i8));
  push_i(min.clone());
  push_i(max.clone());
  if bits >= 3 {
    let spow = BigInt::from(1u8) << ((bits / 2) as usize);
    push_i(spow.clone());
    push_i(-&spow);
  }
  if bits >= 16 {
    let shift = ((bits / 2) & !7) as usize;
    let base = BigInt::from(3u8) << shift;
    if &base * 3u8 <= max {
      push_i(base.clone());
      push_i(-(&base * 3u8));
    }
  }
  let (sf1, sf0) = fibonacci_pair(&max);
  push_i(sf1.clone());
  push_i(-sf1);
  push_i(sf0.clone());
  push_i(-sf0);

  if cfg!(miri) && i_vals.len() > 6 {
    i_vals = vec![
      i_vals[0].clone(),
      i_vals[2].clone(),
      i_vals[3].clone(),
      i_vals[4].clone(),
      i_vals[i_vals.len() - 3].clone(),
      i_vals[i_vals.len() - 1].clone(),
    ];
  }

  let i_ints: Vec<I> = i_vals
    .iter()
    .map(|v| I::checked_from_le_slice(&v.to_signed_bytes_le()).unwrap())
    .collect();

  for (i, a) in i_vals.iter().enumerate() {
    for (j, b) in i_vals.iter().enumerate() {
      let g = unsigned(i_ints[i].gcd(&i_ints[j]));
      assert_eq!(g, Integer::gcd(a, b), "Int<{bits}> gcd({a}, {b})");
      let (eg, ex, ey) = i_ints[i].extended_gcd(&i_ints[j]);
      let (eg, ex, ey) = (unsigned(eg), signed(ex), signed(ey));
      assert_eq!(a * &ex + b * &ey, eg, "Int<{bits}> bezout({a}, {b})");
      assert_eq!(
        (eg, ex, ey),
        big_extended_gcd(a, b),
        "Int<{bits}> extended_gcd({a}, {b})"
      );
    }
  }
}

macro_rules! check_storages {
  ($bits:ty, $limb:ty, $n:literal) => {
    check::<Uint<$bits, [$limb; $n]>, Int<$bits, [$limb; $n]>>();
    check::<Uint<$bits, Box<[$limb; $n]>>, Int<$bits, Box<[$limb; $n]>>>();
    #[cfg(target_has_atomic = "ptr")]
    check::<Uint<$bits, Arc<[$limb; $n]>>, Int<$bits, Arc<[$limb; $n]>>>();
  };
}

#[test]
fn gcd_and_extended_gcd_narrow_widths_and_all_limb_sizes() {
  check_storages!(U2, u8, 1);
  check_storages!(U7, u8, 2);
  check_storages!(U8, u8, 1);
  check_storages!(U63, u16, 4);
  check_storages!(U64, u64, 1);
  check_storages!(U65, u32, 5);
  check_storages!(U128, u128, 1);
  check_storages!(U129, u64, 4);
  check_storages!(U200, u16, 16);
}

#[test]
fn gcd_and_extended_gcd_wide_and_spare_limbs() {
  check_storages!(U256, u64, 4);
  check_storages!(U256, u64, 6);
  check_storages!(U512, u128, 4);
  check_storages!(U512, u128, 6);
  if !cfg!(miri) {
    check_storages!(U2048, u64, 32);
    check_storages!(U4096, u64, 64);
    check_storages!(U4096, u64, 66);
  }
}

#[test]
fn gcd_box_staging_boundaries() {
  check::<Uint<U256, Box<[u8; 255]>>, Int<U256, Box<[u8; 255]>>>();
  check::<Uint<U256, Box<[u8; 256]>>, Int<U256, Box<[u8; 256]>>>();
  check::<Uint<U256, Box<[u8; 257]>>, Int<U256, Box<[u8; 257]>>>();
  if !cfg!(miri) {
    check::<Uint<U512, Box<[u8; 511]>>, Int<U512, Box<[u8; 511]>>>();
    check::<Uint<U512, Box<[u8; 512]>>, Int<U512, Box<[u8; 512]>>>();
    check::<Uint<U512, Box<[u8; 513]>>, Int<U512, Box<[u8; 513]>>>();
  }
}

#[test]
fn zero_and_one_bit_gcd_edges() {
  type U0Box = Uint<U0, Box<[u64; 0]>>;
  type I0Box = Int<U0, Box<[u64; 0]>>;
  let u0 = U0Box::zero();
  let i0 = I0Box::zero();
  assert_eq!(u0.gcd(&u0), u0);
  assert_eq!(
    u0.extended_gcd(&u0),
    (U0Box::zero(), I0Box::zero(), I0Box::zero())
  );
  assert_eq!(i0.gcd(&i0), u0);
  assert_eq!(
    i0.extended_gcd(&i0),
    (U0Box::zero(), I0Box::zero(), I0Box::zero())
  );

  type U1Box = Uint<U1, Box<[u8; 1]>>;
  type I1Box = Int<U1, Box<[u8; 1]>>;
  let u1_zero = U1Box::zero();
  let u1_one = U1Box::max_value();
  assert_eq!(u1_one.gcd(&u1_zero), u1_one);
  assert_eq!(u1_one.gcd(&u1_one), u1_one);
  let i1_zero = I1Box::zero();
  let i1_min = I1Box::min_value();
  assert_eq!(i1_min.gcd(&i1_zero), u1_one);
  assert_eq!(i1_min.gcd(&i1_min), u1_one);
  assert_eq!(
    i1_min.extended_gcd(&i1_zero),
    (U1Box::max_value(), I1Box::min_value(), I1Box::zero())
  );
  assert_eq!(
    i1_zero.extended_gcd(&i1_min),
    (U1Box::max_value(), I1Box::zero(), I1Box::min_value())
  );
  assert_eq!(
    i1_min.extended_gcd(&i1_min),
    (U1Box::max_value(), I1Box::zero(), I1Box::min_value())
  );
}
