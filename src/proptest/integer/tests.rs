//! Tests of `proptest::arbitrary::Arbitrary`, strategies, and value trees for [`Uint`], [`Int`],
//! [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`], [`Wrapping`], and [`Saturating`].

use core::fmt::Debug;
use std::{format, vec::Vec};

use ::proptest::{
  arbitrary::any,
  prop_assert,
  strategy::{Strategy, ValueTree},
  test_runner::{Config, RngAlgorithm, TestError, TestRng, TestRunner},
};
use typenum::{U0, U1, U7, U8, U63, U64, U65, U100, U128, U256, U4096};

use super::{
  FixedBitsStrategy, FixedBitsValueTree, IntStrategy, IntValueTree, UintStrategy, UintValueTree,
};
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{
  ArrayInteger, FixedNonZero,
  sample::integer::tests::{assert_canonical_int, assert_canonical_uint},
};
use crate::{
  FitsBits, FixedBits, FixedBytes, FixedInteger, Int, IntRepr, NonZeroInt, NonZeroUint, Saturating,
  Uint, UintRepr, Wrapping,
  proptest::tests::draw,
  sample::integer::tests::{INT_SAMPLES, check_int_values, check_uint_values},
};

fn runner() -> TestRunner {
  TestRunner::new_with_rng(
    Config {
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::deterministic_rng(RngAlgorithm::ChaCha),
  )
}

/// Drives any `ValueTree` against `fails` and returns the final failing value.
fn drive_tree<T: Debug, VT: ValueTree<Value = T>>(
  mut tree: VT,
  max_steps: usize,
  mut fails: impl FnMut(&T) -> bool,
) -> T {
  let mut steps = 0;
  loop {
    steps += 1;
    assert!(steps <= max_steps, "shrinking exceeded {max_steps} steps");
    let cur = tree.current();
    if fails(&cur) {
      if !tree.simplify() {
        return cur;
      }
    } else if !tree.complicate() {
      return tree.current();
    }
  }
}

#[test]
fn public_strategy_and_tree_types_implement_debug_clone_copy() {
  fn assert_traits<T: Debug + Clone + Copy>() {}
  fn assert_no_bounds<B, R>(_: Option<UintValueTree<B, R>>, _: Option<IntValueTree<B, R>>) {}

  assert_no_bounds::<(), ()>(None, None);
  assert_traits::<UintStrategy<U64, u64>>();
  assert_traits::<UintValueTree<U64, u64>>();
  assert_traits::<IntStrategy<U64, i64>>();
  assert_traits::<IntValueTree<U64, i64>>();
  assert_traits::<FixedBitsStrategy<U64, u64>>();
  assert_traits::<FixedBitsValueTree<U64, u64>>();

  assert_eq!(format!("{:?}", any::<Uint<U64>>()), "UintStrategy");
  assert_eq!(format!("{:?}", any::<Int<U64>>()), "IntStrategy");
  assert_eq!(
    format!("{:?}", any::<FixedBits<U64>>()),
    "FixedBitsStrategy"
  );
}

#[test]
fn uint_and_int_strategies_cover_widths_edges_and_canonicality() {
  macro_rules! check_u {
    ($b:ty, $r:ty) => {{
      let mut r = runner();
      let s = any::<Uint<$b, $r>>();
      let vals: Vec<Uint<$b, $r>> = (0..INT_SAMPLES)
        .map(|_| s.new_tree(&mut r).expect("tree").current())
        .collect();
      check_uint_values(stringify!(Uint<$b, $r>), &vals);
    }};
  }
  macro_rules! check_i {
    ($b:ty, $r:ty) => {{
      let mut r = runner();
      let s = any::<Int<$b, $r>>();
      let vals: Vec<Int<$b, $r>> = (0..INT_SAMPLES)
        .map(|_| s.new_tree(&mut r).expect("tree").current())
        .collect();
      check_int_values(stringify!(Int<$b, $r>), &vals);
    }};
  }

  check_u!(U0, [u64; 0]);
  check_u!(U1, u8);
  check_u!(U7, u8);
  check_u!(U8, u8);
  check_u!(U63, u64);
  check_u!(U64, u64);
  check_u!(U65, u128);
  check_u!(U100, [u8; 13]);
  check_u!(U128, u128);
  check_u!(U256, [u64; 4]);
  check_u!(U4096, [u64; 64]);

  check_i!(U0, [u64; 0]);
  check_i!(U1, i8);
  check_i!(U7, i8);
  check_i!(U8, i8);
  check_i!(U63, i64);
  check_i!(U64, i64);
  check_i!(U65, i128);
  check_i!(U100, [u8; 13]);
  check_i!(U128, i128);
  check_i!(U256, [u64; 4]);
  check_i!(U4096, [u64; 64]);
}

#[test]
fn uint_and_int_binary_search_converges_to_exact_threshold() {
  // Unsigned: for "fails iff v >= T", starting from `MAX` must end at `T` exactly.
  fn check_uint_threshold<B: FitsBits<R>, R: UintRepr + Clone>(
    start: Uint<B, R>,
    threshold: Uint<B, R>,
  ) {
    let tree = UintValueTree::<B, R>::new(*start.repr.inline(crate::layout::Token::new()));
    let max_steps = (B::U32 as usize + 4) * 4;
    let end = drive_tree(tree, max_steps, |v| *v >= threshold);
    assert_eq!(
      end,
      threshold,
      "U{} failed to converge to {threshold}",
      B::U32
    );
  }

  // Signed: for positive threshold T >= 0 ("fails iff v >= T", start >= T), ends at T.
  // For negative threshold T < 0 ("fails iff v <= T", start <= T), ends at T.
  fn check_int_threshold<B: FitsBits<R>, R: IntRepr + Clone>(
    start: Int<B, R>,
    threshold: Int<B, R>,
  ) {
    let tree = IntValueTree::<B, R>::new(*start.repr.inline(crate::layout::Token::new()));
    let max_steps = (B::U32 as usize + 4) * 4;
    let neg = start < Int::<B, R>::zero();
    let end = drive_tree(tree, max_steps, |v| {
      if neg {
        *v <= threshold
      } else {
        *v >= threshold
      }
    });
    assert_eq!(
      end,
      threshold,
      "I{} failed to converge to {threshold}",
      B::U32
    );
  }

  // Width 0: only 0 exists.
  check_uint_threshold(Uint::<U0>::ZERO, Uint::<U0>::ZERO);
  check_int_threshold(Int::<U0>::ZERO, Int::<U0>::ZERO);

  // Width 1: unsigned 0 and 1; signed 0 and -1.
  check_uint_threshold(Uint::<U1>::MAX, Uint::<U1>::ZERO);
  check_uint_threshold(Uint::<U1>::MAX, Uint::<U1>::ONE);
  check_int_threshold(Int::<U1>::MIN, Int::<U1>::ZERO);
  check_int_threshold(Int::<U1>::MIN, Int::<U1>::MIN);

  // Width 64: 0, 1, mid, MAX, -1, -mid, MIN.
  for t in [
    0u64,
    1,
    2,
    17,
    1 << 31,
    (1 << 63) - 1,
    u64::MAX - 1,
    u64::MAX,
  ] {
    check_uint_threshold(Uint::<U64>::MAX, Uint::<U64>::new(t));
  }
  for t in [0i64, 1, 2, 42, (1 << 62), i64::MAX - 1, i64::MAX] {
    check_int_threshold(Int::<U64>::MAX, Int::<U64>::new(t));
  }
  for t in [-1i64, -2, -42, -(1 << 62), i64::MIN + 1, i64::MIN] {
    check_int_threshold(Int::<U64>::MIN, Int::<U64>::new(t));
  }

  // Width 256: 0, 1, limb borders (2^64 - 1, 2^64, 2^64 + 1, 2^128), MAX, and negatives + MIN.
  let u256_thresholds = [
    Uint::<U256>::ZERO,
    Uint::<U256>::ONE,
    Uint::<U256>::from_limbs([u64::MAX, 0, 0, 0]),
    Uint::<U256>::from_limbs([0, 1, 0, 0]),
    Uint::<U256>::from_limbs([1, 1, 0, 0]),
    Uint::<U256>::from_limbs([0, 0, 1, 0]),
    Uint::<U256>::MAX,
  ];
  for t in u256_thresholds {
    check_uint_threshold(Uint::<U256>::MAX, t);
  }

  let i256_pos = [
    Int::<U256>::ZERO,
    Int::<U256>::ONE,
    Int::<U256>::from_limbs([u64::MAX, 0, 0, 0]),
    Int::<U256>::from_limbs([0, 1, 0, 0]),
    Int::<U256>::from_limbs([1, 1, 0, 0]),
    Int::<U256>::MAX,
  ];
  for t in i256_pos {
    check_int_threshold(Int::<U256>::MAX, t);
  }
  let i256_neg = [
    -Int::<U256>::ONE,
    -Int::<U256>::from_limbs([u64::MAX, 0, 0, 0]),
    -Int::<U256>::from_limbs([0, 1, 0, 0]),
    -Int::<U256>::from_limbs([1, 1, 0, 0]),
    Int::<U256>::MIN,
  ];
  for t in i256_neg {
    check_int_threshold(Int::<U256>::MIN, t);
  }

  // Calling `complicate` on a fresh tree returns `false` without overflowing at `MAX`/`MIN`,
  // and once `simplify` exhausts at `0`, a subsequent `complicate` also returns `false`.
  let mut fresh_u = UintValueTree::<U64, u64>::new(u64::MAX);
  assert!(!fresh_u.complicate());
  assert_eq!(fresh_u.current(), Uint::<U64>::MAX);

  let mut fresh_i = IntValueTree::<U64, i64>::new(i64::MIN);
  assert!(!fresh_i.complicate());
  assert_eq!(fresh_i.current(), Int::<U64>::MIN);

  let mut one_u = UintValueTree::<U64, u64>::new(1);
  assert!(one_u.simplify());
  assert_eq!(one_u.current(), Uint::<U64>::ZERO);
  assert!(!one_u.simplify());
  assert!(!one_u.complicate());
  assert_eq!(one_u.current(), Uint::<U64>::ZERO);

  let mut neg_one_i = IntValueTree::<U64, i64>::new(-1);
  assert!(neg_one_i.simplify());
  assert_eq!(neg_one_i.current(), Int::<U64>::ZERO);
  assert!(!neg_one_i.simplify());
  assert!(!neg_one_i.complicate());
  assert_eq!(neg_one_i.current(), Int::<U64>::ZERO);
}

#[test]
fn nonzero_fixed_bits_and_wrappers_proptest() {
  // 1-bit `NonZeroInt` always yields -1 and never shrinks to 0.
  let mut r = runner();
  let s_nzi1 = any::<NonZeroInt<U1>>();
  for _ in 0..64 {
    let mut tree = s_nzi1.new_tree(&mut r).expect("tree");
    assert_eq!(tree.current().get(), Int::<U1>::MIN);
    assert!(!tree.simplify());
    assert!(!tree.complicate());
  }

  // `NonZeroUint` and `NonZeroInt` shrink toward `1` / `-1` and never produce zero.
  let res = runner().run(&any::<NonZeroUint<U64>>(), |v| {
    prop_assert!(v.get() < Uint::<U64>::new(100));
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, v)) => assert_eq!(v.get(), Uint::<U64>::new(100)),
    other => panic!("expected Fail(100), got {other:?}"),
  }

  let res = runner().run(&any::<NonZeroInt<U64>>(), |v| {
    prop_assert!(v.get() >= Int::<U64>::new(-50));
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, v)) => assert_eq!(v.get(), Int::<U64>::new(-51)),
    other => panic!("expected Fail(-51), got {other:?}"),
  }

  // `FixedBits` at whole bytes agrees with `FixedBytes` from an identically seeded runner.
  let mut r_a = runner();
  let mut r_b = runner();
  let sb = any::<FixedBytes<U256, [u8; 32]>>();
  let sbits = any::<FixedBits<U256>>();
  let mut b1 = [0u8; 32];
  let mut b2 = [0u8; 32];
  for _ in 0..128 {
    let fb = sb.new_tree(&mut r_a).unwrap().current();
    let bits = sbits.new_tree(&mut r_b).unwrap().current();
    fb.copy_be_bytes_to(&mut b1);
    bits.as_uint().copy_be_bytes_to(&mut b2);
    assert_eq!(b2, b1);
  }

  // `FixedBits` shrinking converges to a single set bit for "non-zero fails".
  let res = runner().run(&any::<FixedBits<U64>>(), |b| {
    prop_assert!(b.as_uint().is_zero());
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, b)) => assert_eq!(b.count_ones(), 1),
    other => panic!("expected Fail with 1 bit set, got {other:?}"),
  }

  // `Wrapping<T>` and `Saturating<T>` shrink identically to `T`.
  let res = runner().run(&any::<Wrapping<Uint<U64>>>(), |w| {
    prop_assert!(w.0 < Uint::<U64>::new(1_000));
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, w)) => assert_eq!(w.0, Uint::<U64>::new(1_000)),
    other => panic!("expected Fail(1000), got {other:?}"),
  }

  let res = runner().run(&any::<Saturating<Int<U64>>>(), |s| {
    prop_assert!(s.0 < Int::<U64>::new(1_000));
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, s)) => assert_eq!(s.0, Int::<U64>::new(1_000)),
    other => panic!("expected Fail(1000), got {other:?}"),
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn integer_heap_proptest() {
  use std::{boxed::Box, rc::Rc};

  let mut r = runner();
  let ub_s = any::<Uint<U256, Box<[u64; 4]>>>();
  let ir_s = any::<Int<U256, Rc<[u64; 4]>>>();
  for _ in 0..32 {
    let ub = ub_s.new_tree(&mut r).unwrap().current();
    assert_eq!(
      Uint::<U256, Box<[u64; 4]>>::checked_from_limbs(ub.to_limbs()),
      Some(ub)
    );
    let ir = ir_s.new_tree(&mut r).unwrap().current();
    assert_eq!(
      Int::<U256, Rc<[u64; 4]>>::checked_from_limbs(ir.to_limbs()),
      Some(ir)
    );
  }

  let res = runner().run(&any::<Uint<U256, Box<[u64; 4]>>>(), |v| {
    assert_canonical_uint(&v);
    prop_assert!(v < Uint::<U256, Box<[u64; 4]>>::checked_from_limbs([500, 0, 0, 0]).unwrap());
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, v)) => {
      assert_eq!(v.to_limbs(), [500, 0, 0, 0]);
    }
    other => panic!("expected Fail(500), got {other:?}"),
  }

  let nz_box = any::<NonZeroInt<U256, Box<[u64; 4]>>>()
    .new_tree(&mut r)
    .unwrap()
    .current();
  assert_canonical_int(&nz_box.get());
  let bits_rc = any::<FixedBits<U256, Rc<[u64; 4]>>>()
    .new_tree(&mut r)
    .unwrap()
    .current();
  assert_canonical_uint(bits_rc.as_uint());
}

#[test]
fn a_used_up_seed_draws_zero_or_the_value_next_to_it() {
  assert_eq!(draw::<Uint<U64>>(&[]), Uint::<U64>::ZERO);
  assert_eq!(draw::<Uint<U256>>(&[]), Uint::<U256>::ZERO);
  assert_eq!(draw::<Int<U64>>(&[]), Int::<U64>::ZERO);
  assert!(draw::<FixedBits<U64>>(&[]).as_uint().is_zero());
  assert_eq!(draw::<Wrapping<Uint<U64>>>(&[]).0, Uint::<U64>::ZERO);
  assert_eq!(draw::<Saturating<Int<U64>>>(&[]).0, Int::<U64>::ZERO);
  assert_eq!(draw::<NonZeroUint<U64>>(&[]).get(), Uint::<U64>::ONE);
  assert_eq!(draw::<NonZeroInt<U64>>(&[]).get(), Int::<U64>::ONE);
  // The only non-zero value of one signed bit is -1.
  assert_eq!(draw::<NonZeroInt<U1>>(&[]).get(), Int::<U1>::MIN);

  // Words that are not zero, and then the end of the seed.
  let seed = [0xff; 5];
  let _ = draw::<Uint<U64>>(&seed);
  let _ = draw::<Uint<U256>>(&seed);
  let _ = draw::<Int<U64>>(&seed);
  let _ = draw::<FixedBits<U64>>(&seed);
  let _ = draw::<Wrapping<Uint<U64>>>(&seed);
  let _ = draw::<Saturating<Int<U64>>>(&seed);
  let _ = draw::<NonZeroUint<U64>>(&seed);
  let _ = draw::<NonZeroInt<U64>>(&seed);
  let _ = draw::<NonZeroInt<U1>>(&seed);
}
