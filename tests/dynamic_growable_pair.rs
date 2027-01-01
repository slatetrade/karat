//! Integration tests for [`Growable`] coefficient storage and [`DynamicDecimal<D, Growable>`]
//! constructors, parts, word bridge, cloning, and zeroize behavior.
#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  collections::hash_map::DefaultHasher,
  hash::{Hash, Hasher},
};

use karat::{
  DynamicDecimal, DynamicDecimalError, Growable,
  typenum::{U1, U20, U309, U4096, U1048576},
};
use num_bigint::BigUint;

fn hash_of<T: Hash>(value: &T) -> u64 {
  let mut h = DefaultHasher::new();
  value.hash(&mut h);
  h.finish()
}

fn biguint_to_le_words(n: &BigUint) -> Vec<u64> {
  n.to_u64_digits()
}

#[test]
fn budgets_defaults_parts_and_sign_predicates() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;
  type GMax = DynamicDecimal<U1048576, Growable>;

  assert_eq!(G1::DIGITS, 1);
  const { assert!(G1::SIGNED) };
  assert_eq!(G309::DIGITS, 309);
  assert_eq!(G4096::DIGITS, 4096);
  assert_eq!(GMax::DIGITS, 1_048_576);

  let z = GMax::default();
  assert!(z.is_zero());
  assert!(!z.is_negative());
  assert!(!z.is_positive());
  assert_eq!(z.scale(), 0);
  assert_eq!(z.magnitude_len(), 0);
  assert_eq!(format!("{:?}", z.as_repr()), "0");

  let one = GMax::one();
  assert!(!one.is_zero());
  assert!(one.is_positive());
  assert!(!one.is_negative());
  assert_eq!(one.scale(), 0);
  assert_eq!(one.magnitude_len(), 1);
  let mut word = [0_u64; 1];
  assert_eq!(one.copy_magnitude_to(&mut word), Ok(1));
  assert_eq!(word, [1]);
  assert_eq!(format!("{:?}", one.as_repr()), "1");

  // Tiny value under maximum budget U1048576 stays 1 word.
  let tiny = GMax::from_le_words(&[42, 0, 0, 0], true, -7).unwrap();
  assert!(tiny.is_negative());
  assert!(!tiny.is_positive());
  assert!(!tiny.is_zero());
  assert_eq!(tiny.scale(), -7);
  assert_eq!(tiny.magnitude_len(), 1);
  assert_eq!(format!("{:?}", tiny.as_repr()), "-42");
  assert_eq!(
    format!("{tiny:?}"),
    "DynamicDecimal { coefficient: -42, scale: -7 }"
  );

  // Negative zero clears sign and keeps scale without allocating words.
  let neg_zero = G1::from_le_words(&[0, 0], true, i32::MIN).unwrap();
  assert!(neg_zero.is_zero());
  assert!(!neg_zero.is_negative());
  assert_eq!(neg_zero.scale(), i32::MIN);
  assert_eq!(neg_zero.magnitude_len(), 0);
}

#[test]
fn decimal_cap_boundaries_m_minus_one_and_m_plus_one() {
  type G1 = DynamicDecimal<U1, Growable>;
  type G20 = DynamicDecimal<U20, Growable>;
  type G309 = DynamicDecimal<U309, Growable>;
  type G4096 = DynamicDecimal<U4096, Growable>;

  // D = 1: M = 9 fits, 10 fails.
  assert!(G1::from_le_words(&[9], false, 0).is_ok());
  assert!(G1::from_le_words(&[9], true, 0).is_ok());
  assert_eq!(
    G1::from_le_words(&[10], false, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // D = 20 (crosses 2^64 boundary): 10^20 - 1 fits, 10^20 fails.
  let ten20 = BigUint::from(10_u32).pow(20);
  let m20 = biguint_to_le_words(&(&ten20 - 1_u32));
  let over20 = biguint_to_le_words(&ten20);
  let v20 = G20::from_le_words(&m20, true, 4).unwrap();
  assert_eq!(
    format!("{:?}", v20.as_repr()),
    format!("-{}", "9".repeat(20))
  );
  assert_eq!(
    G20::from_le_words(&over20, false, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // D = 309 (just past fixed 308 ceiling): M = 10^309 - 1 fits, 10^309 fails.
  let ten309 = BigUint::from(10_u32).pow(309);
  let m309 = biguint_to_le_words(&(&ten309 - 1_u32));
  let over309 = biguint_to_le_words(&ten309);
  let v309 = G309::from_le_words(&m309, false, 12).unwrap();
  assert_eq!(format!("{:?}", v309.as_repr()), "9".repeat(309));
  assert_eq!(
    G309::from_le_words(&over309, false, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // D = 4096: M = 10^4096 - 1 fits, 10^4096 fails.
  let ten4096 = BigUint::from(10_u32).pow(4096);
  let m4096 = biguint_to_le_words(&(&ten4096 - 1_u32));
  let over4096 = biguint_to_le_words(&ten4096);
  let v4096 = G4096::from_le_words(&m4096, false, 0).unwrap();
  assert_eq!(v4096.magnitude_len(), m4096.len());
  let mut out = vec![0xdead_beef_u64; m4096.len() + 2];
  assert_eq!(v4096.copy_magnitude_to(&mut out), Ok(m4096.len()));
  assert_eq!(&out[..m4096.len()], m4096.as_slice());
  // Trailing canary words untouched.
  assert_eq!(out[m4096.len()], 0xdead_beef);
  assert_eq!(out[m4096.len() + 1], 0xdead_beef);
  // Short buffer fails without modifying buffer.
  let mut short = vec![0x5a5a_u64; m4096.len() - 1];
  assert_eq!(
    v4096.copy_magnitude_to(&mut short),
    Err(DynamicDecimalError::BufferTooSmall)
  );
  assert!(short.iter().all(|&w| w == 0x5a5a));
  assert_eq!(
    G4096::from_le_words(&over4096, false, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );

  // Owned Growable from a larger budget is validated by from_parts when moving to a smaller D.
  let (big_coeff, _) = v309.into_parts();
  assert_eq!(
    G20::from_parts(big_coeff, 0).err(),
    Some(DynamicDecimalError::OutOfRange)
  );
  let (small_coeff, _) = G4096::from_le_words(&[9], true, 3).unwrap().into_parts();
  let reused = G1::from_parts(small_coeff, 3).unwrap();
  assert_eq!(format!("{:?}", reused.as_repr()), "-9");
  assert_eq!(reused.scale(), 3);
}

#[test]
fn clone_independence_reserve_retention_and_eq_hash() {
  type G4096 = DynamicDecimal<U4096, Growable>;

  let large = G4096::from_le_words(&[1, 2, 3, 4], true, 5).unwrap();
  let small = G4096::from_le_words(&[99], false, 2).unwrap();
  let zero = G4096::zero();

  // Clone is independent.
  let mut a = large.clone();
  assert_eq!(a.as_repr(), large.as_repr());
  assert_eq!(hash_of(a.as_repr()), hash_of(large.as_repr()));

  // Logical shrink via clone_from keeps reserve but matches value/hash of fresh small and zero.
  a.clone_from(&small);
  assert_eq!(a.as_repr(), small.as_repr());
  assert_eq!(hash_of(a.as_repr()), hash_of(small.as_repr()));
  assert_eq!(a.magnitude_len(), 1);
  assert_eq!(a.scale(), 2);
  assert_eq!(large.magnitude_len(), 4);

  // Zero with retained reserve compares and hashes equal to empty zero.
  a.clone_from(&zero);
  assert!(a.is_zero());
  assert_eq!(a.as_repr(), zero.as_repr());
  assert_eq!(hash_of(a.as_repr()), hash_of(zero.as_repr()));

  // Re-growing into retained reserve restores full value cleanly.
  a.clone_from(&large);
  assert_eq!(a.as_repr(), large.as_repr());
  assert_eq!(hash_of(a.as_repr()), hash_of(large.as_repr()));
  assert_eq!(a.scale(), 5);
}

#[cfg(feature = "zeroize")]
#[test]
fn zeroize_wipes_growable_and_decimal() {
  use ::zeroize::Zeroize;

  type G4096 = DynamicDecimal<U4096, Growable>;

  let mut dec = G4096::from_le_words(&[0x1111, 0x2222, 0x3333], true, -9).unwrap();
  dec.zeroize();
  assert!(dec.is_zero());
  assert!(!dec.is_negative());
  assert_eq!(dec.scale(), 0);
  assert_eq!(dec.magnitude_len(), 0);

  let (mut coeff, _) = G4096::from_le_words(&[0xabcd, 0xef01], true, 4)
    .unwrap()
    .into_parts();
  coeff.zeroize();
  assert_eq!(coeff, G4096::zero().into_parts().0);
}
