//! Tests for `quickcheck` implementations on [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

use core::fmt::Debug;
use std::string::ToString;

use ::quickcheck::{Arbitrary, Gen};
use typenum::{U2, U9, U10, U18, U28, U38, U76, U96, U256};

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{U60, U320, U4096};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::GrowableDecimal;
use crate::{
  Decimal, DynamicDecimal, Int, Scaled, Uint, sample::dynamic::is_simpler, traits::VariableScale,
};

fn check_dynamic_quickcheck<D, R>(draws: usize)
where
  DynamicDecimal<D, R>: VariableScale + Arbitrary,
  <DynamicDecimal<D, R> as VariableScale>::Repr: PartialEq + Debug,
{
  let mut g = Gen::new(64);
  for _ in 0..draws {
    let val = DynamicDecimal::<D, R>::arbitrary(&mut g);
    let reparsed = DynamicDecimal::<D, R>::parse(&val.to_string()).expect("round-trip parse");
    assert_eq!(reparsed.into_parts(), val.clone().into_parts());

    let mut count = 0usize;
    let max_expected = val.coefficient_digits() as usize + 3;
    for cand in val.shrink() {
      count += 1;
      assert!(count <= max_expected);
      assert!(is_simpler(&cand, &val));
      assert_ne!(cand.into_parts(), val.clone().into_parts());
    }
  }
}

#[test]
fn dynamic_quickcheck_shrink_invariants() {
  let draws = if cfg!(miri) { 6 } else { 64 };
  check_dynamic_quickcheck::<U9, i32>(draws);
  check_dynamic_quickcheck::<U9, u32>(draws);
  check_dynamic_quickcheck::<U18, i64>(draws);
  check_dynamic_quickcheck::<U18, u64>(draws);
  check_dynamic_quickcheck::<U38, i128>(draws);
  check_dynamic_quickcheck::<U38, u128>(draws);
  check_dynamic_quickcheck::<U28, Int<U96, [u32; 3]>>(draws);
  check_dynamic_quickcheck::<U28, Uint<U96, [u32; 3]>>(draws);
  check_dynamic_quickcheck::<U76, Int<U256, [u64; 4]>>(draws);
  check_dynamic_quickcheck::<U76, Uint<U256, [u64; 4]>>(draws);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_dynamic_quickcheck::<U76, Int<U256, Box<[u64; 4]>>>(draws);
    check_dynamic_quickcheck::<U4096, crate::Growable>(if cfg!(miri) { 3 } else { 16 });
    let z = GrowableDecimal::<U4096>::zero();
    assert_eq!(z.shrink().count(), 0);
  }
}

#[test]
fn scaled_quickcheck_shrink_invariants() {
  type S = Scaled<Decimal<U10, U2>>;
  type U = Scaled<Decimal<U10, U2, u64>>;

  let mut g = Gen::new(64);
  let draws = if cfg!(miri) { 8 } else { 64 };
  for _ in 0..draws {
    let val = S::arbitrary(&mut g);
    assert!(val.scale() <= 10);
    let mut saw_scale_shrink = false;
    for cand in val.shrink() {
      assert!(cand.value() != val.value() || cand.scale() != val.scale());
      if cand.value() == val.value() {
        assert!(cand.scale() < val.scale());
        saw_scale_shrink = true;
      } else {
        assert!(
          !saw_scale_shrink,
          "value shrinks must precede scale shrinks"
        );
        assert_eq!(cand.scale(), val.scale());
      }
    }
    if val.scale() > 0 {
      assert!(saw_scale_shrink);
    }

    let uval = U::arbitrary(&mut g);
    assert!(uval.scale() <= 10);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type B = Scaled<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>>;
    let bval = B::arbitrary(&mut g);
    assert!(bval.scale() <= 26);
  }
}
