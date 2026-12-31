//! Tests for `proptest` implementations on [`DynamicDecimal`], `GrowingDecimal`, and [`Scaled`].

use core::fmt::Debug;
use std::{format, string::ToString};

use ::proptest::{
  arbitrary::any,
  strategy::{Strategy, ValueTree},
  test_runner::{Config, RngAlgorithm, TestCaseError, TestError, TestRng, TestRunner},
};
use typenum::{U2, U8, U9, U10, U18, U28, U38, U76, U96, U256};

#[cfg(any(feature = "std", feature = "alloc"))]
use std::boxed::Box;
#[cfg(any(feature = "std", feature = "alloc"))]
use typenum::{U60, U320, U4096};

use super::{DynamicDecimalStrategy, DynamicDecimalValueTree, ScaledStrategy, ScaledValueTree};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::GrowingDecimal;
use crate::{Decimal, DynamicDecimal, Int, Scaled, Uint, traits::VariableScale};

fn runner() -> TestRunner {
  TestRunner::new_with_rng(
    Config {
      cases: if cfg!(miri) { 16 } else { 128 },
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::deterministic_rng(RngAlgorithm::ChaCha),
  )
}

fn check_dynamic_proptest<D, R>(draws: usize)
where
  DynamicDecimal<D, R>: VariableScale + ::proptest::arbitrary::Arbitrary,
  <DynamicDecimal<D, R> as VariableScale>::Repr: PartialEq + Debug,
{
  let mut r = runner();
  let strat = any::<DynamicDecimal<D, R>>();
  for _ in 0..draws {
    let val = strat.new_tree(&mut r).expect("new_tree").current();
    let reparsed = DynamicDecimal::<D, R>::parse(&val.to_string()).expect("round-trip parse");
    assert_eq!(reparsed.into_parts(), val.into_parts());
  }
}

#[test]
fn dynamic_proptest_roundtrip_and_public_types() {
  let strat: DynamicDecimalStrategy<U18, i64> = any::<DynamicDecimal<U18, i64>>();
  let _copy = strat;
  let _ = format!("{strat:?}");

  let mut r = runner();
  let tree: DynamicDecimalValueTree<U18, i64> = strat.new_tree(&mut r).unwrap();
  let _ = format!("{tree:?}");

  let sstrat: ScaledStrategy<_> = any::<Scaled<Decimal<U10, U2>>>();
  let _scopy = sstrat;
  let _ = format!("{sstrat:?}");
  let stree: ScaledValueTree<_> = sstrat.new_tree(&mut r).unwrap();
  let _ = format!("{stree:?}");

  let draws = if cfg!(miri) { 8 } else { 64 };
  check_dynamic_proptest::<U9, i32>(draws);
  check_dynamic_proptest::<U9, u32>(draws);
  check_dynamic_proptest::<U18, i64>(draws);
  check_dynamic_proptest::<U18, u64>(draws);
  check_dynamic_proptest::<U38, i128>(draws);
  check_dynamic_proptest::<U38, u128>(draws);
  check_dynamic_proptest::<U28, Int<U96, [u32; 3]>>(draws);
  check_dynamic_proptest::<U28, Uint<U96, [u32; 3]>>(draws);
  check_dynamic_proptest::<U76, Int<U256, [u64; 4]>>(draws);
  check_dynamic_proptest::<U76, Uint<U256, [u64; 4]>>(draws);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    check_dynamic_proptest::<U76, Int<U256, Box<[u64; 4]>>>(draws);
    check_dynamic_proptest::<U4096, crate::Growing>(if cfg!(miri) { 4 } else { 32 });
  }
}

#[test]
fn dynamic_proptest_shrink_to_three_sig_digits() {
  type D18 = DynamicDecimal<U18, i64>;

  // Fails for any value with more than 2 significant digits; shrinking must end with 3.
  let mut r = runner();
  let err = r
    .run(&any::<D18>(), |v| {
      if v.significant_digits() > 2 {
        Err(TestCaseError::fail("too many significant digits"))
      } else {
        Ok(())
      }
    })
    .expect_err("must find a failing value with > 2 significant digits");

  match err {
    TestError::Fail(_, minimal) => {
      assert_eq!(minimal.significant_digits(), 3);
      assert!(!minimal.is_negative());
    }
    TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut r = runner();
    let err = r
      .run(&any::<GrowingDecimal<U4096>>(), |v| {
        if v.significant_digits() > 2 {
          Err(TestCaseError::fail("too many significant digits"))
        } else {
          Ok(())
        }
      })
      .expect_err("must find a failing growing decimal");
    match err {
      TestError::Fail(_, minimal) => {
        assert_eq!(minimal.significant_digits(), 3);
        assert!(!minimal.is_negative());
      }
      TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
    }
  }
}

#[test]
fn scaled_proptest_shrinks_value_then_scale() {
  type S = Scaled<Decimal<U10, U8>>;

  // Fails whenever scale >= 4: shrinking must reduce the value to 0 and the scale to exactly 4.
  let mut r = runner();
  let err = r
    .run(&any::<S>(), |v| {
      if v.scale() >= 4 {
        Err(TestCaseError::fail("scale >= 4"))
      } else {
        Ok(())
      }
    })
    .expect_err("must find a failing Scaled with scale >= 4");

  match err {
    TestError::Fail(_, minimal) => {
      assert_eq!(*minimal.value(), Decimal::<U10, U8>::ZERO);
      assert_eq!(minimal.scale(), 4);
    }
    TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let mut r = runner();
    let strat = any::<Scaled<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>>>();
    let val = strat.new_tree(&mut r).unwrap().current();
    assert!(val.scale() <= 26);
  }
}
