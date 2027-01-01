//! Tests for `proptest` implementations on [`DynamicDecimal`], `GrowableDecimal`, and [`Scaled`].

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
use typenum::{U60, U100, U320, U4096};

use super::{DynamicDecimalStrategy, DynamicDecimalValueTree, ScaledStrategy, ScaledValueTree};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::GrowableDecimal;
use crate::{
  Decimal, DynamicDecimal, Int, Scaled, Uint, proptest::tests::draw, traits::VariableScale,
};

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
    check_dynamic_proptest::<U4096, crate::Growable>(if cfg!(miri) { 4 } else { 32 });
  }
}

/// Drives a `ValueTree` to a minimal failing value for `fails` (returning `true` on failure).
fn shrink_to_minimal<T: ValueTree>(mut tree: T, fails: impl Fn(&T::Value) -> bool) -> T::Value {
  assert!(fails(&tree.current()), "starting value must fail");
  let mut steps = 0usize;
  loop {
    steps += 1;
    assert!(steps <= 10_000, "shrink loop must terminate");
    if tree.simplify() {
      while !fails(&tree.current()) {
        if !tree.complicate() {
          return tree.current();
        }
      }
    } else {
      return tree.current();
    }
  }
}

#[test]
fn dynamic_proptest_shrink_to_three_sig_digits() {
  type D18 = DynamicDecimal<U18, i64>;

  // Deterministic shrink on `significant_digits() > 2`: `-987654 @ 2` shrinks to `987 @ 0`.
  let det = shrink_to_minimal(
    DynamicDecimalValueTree::new(D18::from_parts(-987_654, 2).unwrap()),
    |v| v.significant_digits() > 2,
  );
  assert_eq!(det.into_parts(), (987, 0));
  assert_eq!(det.significant_digits(), 3);

  // Random proptest on `coefficient_digits() > 2`: every failing value shrinks to 3 digits at
  // scale 0 and non-negative sign.
  let mut r = runner();
  let err = r
    .run(&any::<D18>(), |v| {
      if v.coefficient_digits() > 2 {
        Err(TestCaseError::fail("too many coefficient digits"))
      } else {
        Ok(())
      }
    })
    .expect_err("must find a failing value with > 2 coefficient digits");

  match err {
    TestError::Fail(_, minimal) => {
      assert_eq!(minimal.coefficient_digits(), 3);
      assert!(!minimal.is_negative());
      assert_eq!(minimal.scale(), 0);
    }
    TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let g_det = shrink_to_minimal(
      DynamicDecimalValueTree::new(GrowableDecimal::<U4096>::parse("-987654e-2").unwrap()),
      |v| v.significant_digits() > 2,
    );
    assert_eq!(g_det.significant_digits(), 3);
    assert_eq!(g_det.scale(), 0);
    assert!(!g_det.is_negative());
    assert_eq!(g_det.to_string(), "987");

    let mut r = runner();
    let err = r
      .run(&any::<GrowableDecimal<U4096>>(), |v| {
        if v.coefficient_digits() > 2 {
          Err(TestCaseError::fail("too many coefficient digits"))
        } else {
          Ok(())
        }
      })
      .expect_err("must find a failing growable decimal");
    match err {
      TestError::Fail(_, minimal) => {
        assert_eq!(minimal.coefficient_digits(), 3);
        assert!(!minimal.is_negative());
        assert_eq!(minimal.scale(), 0);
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

fn tuple_runner() -> TestRunner {
  TestRunner::new_with_rng(
    Config {
      cases: 1024,
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::deterministic_rng(RngAlgorithm::ChaCha),
  )
}

#[test]
fn dynamic_proptest_tuple_shrinks_both() {
  type D18 = DynamicDecimal<U18, i64>;

  // Restoring the parent after the last passing candidate must return `true` from `complicate`
  // so `proptest` re-tests the parent and lets a tuple advance to the next field.
  let mut tree = DynamicDecimalValueTree::new(D18::from_parts(123, 0).unwrap());
  assert!(tree.simplify());
  assert_eq!(tree.current().into_parts(), (0, 0));
  assert!(tree.complicate());
  assert_eq!(tree.current().into_parts(), (1, -2));
  assert!(tree.complicate());
  assert_eq!(tree.current().into_parts(), (12, -1));
  assert!(tree.complicate());
  assert_eq!(tree.current().into_parts(), (123, 0));
  assert!(!tree.simplify());
  assert!(!tree.complicate());
  assert_eq!(tree.current().into_parts(), (123, 0));

  let err = tuple_runner()
    .run(&(any::<D18>(), any::<D18>()), |(a, b)| {
      if a.coefficient_digits() >= 3 && b.coefficient_digits() >= 3 {
        Err(TestCaseError::fail("both have at least 3 digits"))
      } else {
        Ok(())
      }
    })
    .expect_err("must find a failing DynamicDecimal pair");

  match err {
    TestError::Fail(_, (a, b)) => {
      assert_eq!(a.coefficient_digits(), 3);
      assert!(!a.is_negative());
      assert_eq!(a.scale(), 0);
      assert_eq!(b.coefficient_digits(), 3);
      assert!(!b.is_negative());
      assert_eq!(b.scale(), 0);
    }
    TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type G100 = GrowableDecimal<U100>;

    let err = tuple_runner()
      .run(&(any::<G100>(), any::<G100>()), |(a, b)| {
        if a.coefficient_digits() >= 3 && b.coefficient_digits() >= 3 {
          Err(TestCaseError::fail("both have at least 3 digits"))
        } else {
          Ok(())
        }
      })
      .expect_err("must find a failing GrowableDecimal pair");

    match err {
      TestError::Fail(_, (a, b)) => {
        assert_eq!(a.coefficient_digits(), 3);
        assert!(!a.is_negative());
        assert_eq!(a.scale(), 0);
        assert_eq!(b.coefficient_digits(), 3);
        assert!(!b.is_negative());
        assert_eq!(b.scale(), 0);
      }
      TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
    }
  }
}

#[test]
fn scaled_proptest_tuple_shrinks_both() {
  type D = Decimal<U10, U8>;
  type S = Scaled<D>;

  // Restoring `prev` when `scale_lo >= prev` must return `true` from `complicate` so `proptest`
  // re-tests the last failing scale and lets a tuple advance to the next field.
  let mut tree = ScaledValueTree::new(super::super::DecimalValueTree::<U10, U8, i64>::new(0), 5);
  assert!(tree.simplify());
  assert_eq!(tree.current().scale(), 0);
  assert!(tree.complicate());
  assert_eq!(tree.current().scale(), 3);
  assert!(tree.complicate());
  assert_eq!(tree.current().scale(), 4);
  assert!(tree.complicate());
  assert_eq!(tree.current().scale(), 5);
  assert!(!tree.simplify());
  assert!(!tree.complicate());
  assert_eq!(tree.current().scale(), 5);

  // Fails when both values have at least 3 coefficient digits and both scales are at least
  // `bound`, so neither value nor scale can go to zero.
  for bound in [3_u16, 4, 5] {
    let err = tuple_runner()
      .run(&(any::<S>(), any::<S>()), |(a, b)| {
        if a.value().into_repr().unsigned_abs() >= 100
          && b.value().into_repr().unsigned_abs() >= 100
          && a.scale() >= bound
          && b.scale() >= bound
        {
          Err(TestCaseError::fail("both exceed value and scale bounds"))
        } else {
          Ok(())
        }
      })
      .expect_err("must find a failing Scaled pair");

    match err {
      TestError::Fail(_, (a, b)) => {
        assert!((100..1_000).contains(&a.value().into_repr()), "{a:?}");
        assert_eq!(a.scale(), bound);
        assert!((100..1_000).contains(&b.value().into_repr()), "{b:?}");
        assert_eq!(b.scale(), bound);
      }
      TestError::Abort(reason) => panic!("unexpected abort: {reason}"),
    }
  }
}

#[test]
fn a_used_up_seed_draws_zero_at_scale_zero() {
  type D18 = DynamicDecimal<U18, i64>;
  type S = Scaled<Decimal<U10, U8>>;
  // By parts: `==` ignores the scale.
  assert_eq!(draw::<D18>(&[]).into_parts(), (0, 0));
  assert_eq!(draw::<S>(&[]).into_parts(), (Decimal::<U10, U8>::ZERO, 0));

  // Words that are not zero, and then the end of the seed.
  let seed = [0xff; 5];
  let _ = draw::<D18>(&seed);
  let _ = draw::<S>(&seed);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    let growable = draw::<GrowableDecimal<U4096>>(&[]);
    assert!(growable.is_zero());
    assert_eq!(growable.scale(), 0);
    let _ = draw::<GrowableDecimal<U4096>>(&seed);
  }
}

#[test]
fn a_done_scaled_tree_keeps_the_last_failing_scale() {
  let mut tree = ScaledValueTree::new(super::super::DecimalValueTree::<U10, U8, i64>::new(0), 5);
  assert!(tree.simplify());
  assert_eq!(tree.current().scale(), 0);
  // Zero has failed too, and nothing is simpler.
  assert!(!tree.simplify());
  assert!(!tree.complicate());
  assert_eq!(tree.current().scale(), 0);
}
