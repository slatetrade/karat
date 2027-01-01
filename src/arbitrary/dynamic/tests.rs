//! Tests for `arbitrary` implementations on [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

use core::fmt::Debug;
use std::{string::ToString, vec::Vec};

use ::arbitrary::{Arbitrary, Unstructured};
use typenum::{U0, U2, U9, U10, U18, U28, U38, U76, U96, U256};

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{U60, U320, U4096};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::GrowableDecimal;
use crate::{Decimal, DynamicDecimal, Int, Scaled, Uint, traits::VariableScale};

fn fill_bytes(seed: u64, len: usize) -> Vec<u8> {
  let mut state = seed;
  let mut out = Vec::with_capacity(len);
  for _ in 0..len {
    state = state
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1_442_695_040_888_963_407);
    out.push((state >> 56) as u8);
  }
  out
}

fn check_dynamic_arbitrary<D, R>(draws: usize)
where
  DynamicDecimal<D, R>: VariableScale + for<'a> Arbitrary<'a>,
  <DynamicDecimal<D, R> as VariableScale>::Repr: PartialEq + Debug,
{
  // Empty data produces 0 @ 0.
  let mut empty = Unstructured::new(&[]);
  let zero = DynamicDecimal::<D, R>::arbitrary(&mut empty).expect("empty input succeeds");
  assert_eq!(
    zero.into_parts(),
    DynamicDecimal::<D, R>::zero().into_parts()
  );

  let (lo, hi) = DynamicDecimal::<D, R>::size_hint(0);
  let hi = hi.expect("upper size_hint bound exists");
  assert!(lo <= hi);

  for i in 0..draws {
    let raw = fill_bytes(0xabcd_0000 + i as u64, hi + 16);
    let mut u = Unstructured::new(&raw);
    let val = DynamicDecimal::<D, R>::arbitrary(&mut u).expect("arbitrary succeeds");
    let used = raw.len() - u.len();
    assert!(used >= lo && used <= hi, "used {used} outside {lo}..={hi}");

    let reparsed = DynamicDecimal::<D, R>::parse(&val.to_string()).expect("round-trip parse");
    assert_eq!(reparsed.into_parts(), val.into_parts());
  }
}

fn check_scaled_arbitrary<D>(draws: usize, fraction: u16)
where
  D: crate::traits::FixedDecimal + for<'a> Arbitrary<'a> + PartialEq + Debug,
{
  let mut empty = Unstructured::new(&[]);
  let zero = Scaled::<D>::arbitrary(&mut empty).expect("empty input succeeds");
  assert_eq!(zero.scale(), 0);
  assert_eq!(*zero.value(), D::zero());

  let (lo, hi) = Scaled::<D>::size_hint(0);
  let hi = hi.expect("upper size_hint bound exists");
  assert!(lo <= hi);

  for i in 0..draws {
    let raw = fill_bytes(0xfeed_0000 + i as u64, hi + 16);
    let mut u = Unstructured::new(&raw);
    let val = Scaled::<D>::arbitrary(&mut u).expect("arbitrary succeeds");
    let used = raw.len() - u.len();
    assert!(used >= lo && used <= hi, "used {used} outside {lo}..={hi}");
    assert!(val.scale() <= fraction.saturating_add(8));
  }
}

#[test]
fn dynamic_arbitrary_empty_and_size_hint() {
  let draws = if cfg!(miri) { 8 } else { 128 };
  check_dynamic_arbitrary::<U9, i32>(draws);
  check_dynamic_arbitrary::<U9, u32>(draws);
  check_dynamic_arbitrary::<U18, i64>(draws);
  check_dynamic_arbitrary::<U18, u64>(draws);
  check_dynamic_arbitrary::<U38, i128>(draws);
  check_dynamic_arbitrary::<U38, u128>(draws);
  check_dynamic_arbitrary::<U28, Int<U96, [u32; 3]>>(draws);
  check_dynamic_arbitrary::<U28, Uint<U96, [u32; 3]>>(draws);
  check_dynamic_arbitrary::<U76, Int<U256, [u64; 4]>>(draws);
  check_dynamic_arbitrary::<U76, Uint<U256, [u64; 4]>>(draws);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_dynamic_arbitrary::<U76, Int<U256, Box<[u64; 4]>>>(draws);
    check_dynamic_arbitrary::<U18, crate::Growable>(draws);
    check_dynamic_arbitrary::<U4096, crate::Growable>(if cfg!(miri) { 4 } else { 64 });
    let mut empty = Unstructured::new(&[]);
    let g = GrowableDecimal::<U4096>::arbitrary(&mut empty).unwrap();
    assert_eq!(
      g.into_parts(),
      GrowableDecimal::<U4096>::zero().into_parts()
    );
  }
}

#[test]
fn scaled_arbitrary_empty_and_size_hint() {
  let draws = if cfg!(miri) { 8 } else { 128 };
  check_scaled_arbitrary::<Decimal<U10, U2>>(draws, 2);
  check_scaled_arbitrary::<Decimal<U10, U2, u64>>(draws, 2);
  check_scaled_arbitrary::<Decimal<U10, U0>>(draws, 0);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_scaled_arbitrary::<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>>(draws, 18);
  }
}

#[test]
fn scaled_try_size_hint_agrees_with_size_hint() {
  type S = Scaled<Decimal<U10, U2>>;
  let hint = <S as Arbitrary<'_>>::size_hint(0);
  assert_eq!(<S as Arbitrary<'_>>::try_size_hint(0).ok(), Some(hint));
}
