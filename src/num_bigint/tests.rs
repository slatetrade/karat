use typenum::{
  U0, U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16, U31, U32, U33, U63,
  U64, U65, U127, U128, U129, U197, U256, U4096,
};

use super::*;
use crate::bigint::{bit_patterns_of, floats::Words, from_limbs, max, min};

#[test]
fn all_small_integers() {
  let below = u8::try_from(-1i8).unwrap_err();
  macro_rules! widths {
    ($($bits:ty),+) => {$({
      type U = Uint<$bits>;
      type S = Int<$bits>;
      for n in 0..=U::MAX.value() {
        let x = U::new(n);
        let big = BigUint::from(n);
        assert_eq!(BigUint::from(x), big);
        assert_eq!(BigInt::from(&x), BigInt::from(n));
        assert_eq!(U::try_from(&big), Ok(x));
        assert_eq!(U::try_from(BigInt::from(n)), Ok(x));
      }
      for n in S::MIN.value()..=S::MAX.value() {
        let x = S::new(n);
        let big = BigInt::from(n);
        assert_eq!(BigInt::from(x), big);
        assert_eq!(S::try_from(&big), Ok(x));
        let expected = BigUint::try_from(n).map_err(|_| below);
        assert_eq!(BigUint::try_from(&x), expected);
      }
    })+};
  }
  widths!(
    U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16
  );
}

#[test]
fn exact_limits_and_error_direction() {
  let below = u8::try_from(-1i8).unwrap_err();
  let above = u8::try_from(u16::MAX).unwrap_err();
  macro_rules! limits {
    ($($bits:ty),+) => {$({
      type S = Int<$bits>;
      type U = Uint<$bits>;
      let low = min(S::BITS, true);
      let high = max(S::BITS, true);
      let top = max(U::BITS, false);
      assert_eq!(S::try_from(&low), Ok(S::MIN));
      assert_eq!(S::try_from(&high), Ok(S::MAX));
      assert_eq!(U::try_from(&top), Ok(U::MAX));
      assert_eq!(BigInt::from(&S::MIN), low);
      assert_eq!(BigInt::from(&S::MAX), high);
      assert_eq!(BigInt::from(U::MAX), top);
      assert_eq!(U::try_from(-BigInt::ONE), Err(below));
      assert_eq!(S::try_from(&low - 1u8), Err(below));
      assert_eq!(S::try_from(&high + 1u8), Err(above));
      assert_eq!(U::try_from(&top + 1u8), Err(above));
      assert_eq!(S::try_from(high.magnitude()), Ok(S::MAX));
      assert_eq!(S::try_from(high.magnitude() + 1u8), Err(above));
      assert_eq!(U::try_from(top.magnitude().clone()), Ok(U::MAX));
      assert_eq!(U::try_from(top.magnitude() + 1u8), Err(above));
    })+};
  }
  limits!(
    U0, U1, U7, U8, U9, U15, U16, U31, U32, U33, U63, U64, U65, U127, U128, U129, U197, U256, U4096
  );

  let huge = BigUint::ONE << 1_000_000usize;
  assert_eq!(Uint::<U7>::try_from(&huge), Err(above));
  assert_eq!(Int::<U65>::try_from(-BigInt::from(huge)), Err(below));
}

#[test]
fn nonzero_owned_and_borrowed() {
  let u = NonZeroUint::<U65>::MAX;
  let positive = max(65, false);
  assert_eq!(BigUint::from(u), *positive.magnitude());
  assert_eq!(BigUint::from(&u), *positive.magnitude());
  assert_eq!(BigInt::from(u), positive);
  assert_eq!(BigInt::from(&u), positive);
  let i = NonZeroInt::<U128>::MIN;
  assert_eq!(BigInt::from(i), min(128, true));
  assert_eq!(BigInt::from(&i), min(128, true));
  let below = u8::try_from(-1i8).unwrap_err();
  assert_eq!(BigUint::try_from(i), Err(below));
  assert_eq!(BigUint::try_from(&i), Err(below));
  let i = NonZeroInt::<U9>::MAX;
  assert_eq!(BigUint::try_from(i), Ok(BigUint::from(255u8)));
  assert_eq!(BigUint::try_from(Int::<U9>::MAX), Ok(BigUint::from(255u8)));
}

#[test]
fn rejection_precedes_conversion() {
  let huge = BigUint::ONE << 1_000_000usize;
  let below = u8::try_from(-1i8).unwrap_err();
  let above = u8::try_from(u16::MAX).unwrap_err();
  for signed in [true, false] {
    for (negative, error) in [(true, below), (false, above)] {
      let result = read::<u16, ()>(&huge, negative, signed, 9, |_| panic!("copied large input"));
      assert_eq!(result, Err(error));
    }
  }
  let too_negative = BigUint::from(257u16);
  assert_eq!(
    read::<u16, ()>(&too_negative, true, true, 9, |_| panic!("copied past MIN")),
    Err(below)
  );
}

#[test]
fn checked_reader_errors_keep_the_direction() {
  for (negative, error) in [
    (true, u8::try_from(-1i8).unwrap_err()),
    (false, u8::try_from(u16::MAX).unwrap_err()),
  ] {
    let result = read::<u16, ()>(&BigUint::ONE, negative, true, 9, |_| None);
    assert_eq!(result, Err(error));
  }
}

#[test]
fn mixed_limbs_and_long_runs() {
  let mut rng = Words::new(42);
  let mut samples = bit_patterns_of::<u64, 4>(&[64, 129, 197, 256]);
  for _ in 0..256 {
    samples.push(core::array::from_fn(|_| rng.next()));
    samples.push([rng.next(), 0, 0, rng.next()]);
    samples.push([0, 0, u64::MAX, rng.next()]);
  }
  for raw in samples {
    let signed = from_limbs(&raw, true);
    let unsigned = from_limbs(&raw, false);
    let s = Int::<U256>::from_limbs(raw);
    let u = Uint::<U256>::from_limbs(raw);
    assert_eq!(Int::<U256>::try_from(&signed), Ok(s));
    assert_eq!(Uint::<U256>::try_from(&unsigned), Ok(u));
    assert_eq!(BigInt::from(s), signed);
    assert_eq!(BigUint::from(&u), *unsigned.magnitude());
    macro_rules! storage {
      ($r:ty) => {{
        let s = Int::<U256, $r>::try_from(&signed).unwrap();
        let u = Uint::<U256, $r>::try_from(unsigned.magnitude()).unwrap();
        assert_eq!(BigInt::from(s), signed);
        assert_eq!(BigInt::from(u), unsigned);
      }};
    }
    storage!([u8; 32]);
    storage!([u16; 17]);
    storage!([u32; 8]);
    storage!([u128; 2]);
    #[cfg(any(feature = "std", feature = "alloc"))]
    {
      storage!(std::boxed::Box<[u64; 4]>);
      storage!(std::rc::Rc<[u16; 16]>);
      #[cfg(target_has_atomic = "ptr")]
      storage!(std::sync::Arc<[u8; 32]>);
    }
    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    storage!(triomphe::Arc<[u128; 2]>);
  }
}
