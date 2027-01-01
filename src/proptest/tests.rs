//! Tests of the `proptest` impls: values drawn by the strategy, the shrinking protocol of the
//! value tree, a failing run, and the strategy of a rounding mode.

use core::{fmt::Debug, marker::PhantomData};
use std::{
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

use ::proptest::{
  arbitrary::{Arbitrary, any},
  prop_assert,
  strategy::{Strategy, ValueTree},
  test_runner::{Config, RngAlgorithm, TestError, TestRng, TestRunner},
};
use num_bigint::{BigInt, Sign};
use typenum::{U0, U8, U10, U18, U307, U308};

use super::{
  DecimalStrategy, DecimalValueTree, FixedBytesStrategy, FixedBytesValueTree, FixedHashStrategy,
  FixedHashValueTree, FloatStrategy, FloatValueTree, Runner,
};
use crate::{
  B8, B32, B160, B256, B520, B2048, Decimal, FixedByteSeq, FixedBytes, FixedHash, H1, H20, H160,
  H256, H520, HalfEven, Rounded, RoundingMode, bf16, i1024,
  layout::{InlineStorage, Layout, LayoutDigits},
  sample::{
    Chain, MODES, Source,
    tests::{
      SAMPLES, big, bytes_candidates, candidates, check_bytes_values, check_values, for_each_type,
      samples,
    },
  },
  u1024,
};

/// A runner with a fixed seed that writes no failure to a file.
fn runner() -> TestRunner {
  TestRunner::new_with_rng(
    Config {
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::deterministic_rng(RngAlgorithm::ChaCha),
  )
}

macro_rules! check_type {
  ($t:ty) => {{
    let mut runner = runner();
    let strategy = any::<$t>();
    let values: Vec<$t> = (0..samples(<$t>::DIGITS))
      .map(|_| strategy.new_tree(&mut runner).expect("a tree").current())
      .collect();
    check_values(stringify!($t), &values, <$t>::into_repr, <$t>::from_repr);
  }};
}

#[test]
fn drawn_values_cover_digits_signs_and_edges() {
  for_each_type!(check_type);
}

/// The most tests that shrinking a value of `Decimal<I, F, R>` takes, `(D + 2)^2`: the value
/// becomes simpler at most `D` times, by losing its sign once or digits otherwise, so there are at
/// most `D + 1` levels; each tries at most `D + 1` candidates; and the tree also tests the start
/// and the value it returns to at the end. The shrinking loops below check the bound as they go,
/// so that a chain that never ends fails instead of hanging.
fn max_tests<I, F, R>() -> usize
where
  (I, F): Layout<R>,
{
  let digits = <(I, F) as LayoutDigits<R>>::DIGITS as usize;
  (digits + 2).pow(2)
}

/// Drives `tree` as the runner does, testing `fails` on each value it moves to, and returns the
/// value it ends on with the number of tests.
fn shrink_tree<I, F, R>(
  mut tree: DecimalValueTree<I, F, R>,
  fails: fn(&BigInt) -> bool,
) -> (R, usize)
where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let mut tests = 0;
  loop {
    tests += 1;
    assert!(tests <= max_tests::<I, F, R>(), "{tests} tests");
    assert_eq!(tree.current(), Decimal::from_coeff(tree.current));
    if fails(&big(tree.current)) {
      if !tree.simplify() {
        break;
      }
    } else if !tree.complicate() {
      break;
    }
  }
  (tree.current, tests)
}

/// Shrinks `start` as `quickcheck` does: tries the candidates of the value in order, and moves to
/// the first that fails, starting over from its candidates.
fn shrink_greedy<I, F, R>(start: R, fails: fn(&BigInt) -> bool) -> R
where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let mut value = start;
  let mut index = 0;
  let mut tests = 0;
  while let Some(candidate) = Chain::<I, F, R, R>::new(value).get(index) {
    tests += 1;
    assert!(tests <= max_tests::<I, F, R>(), "{tests} tests");
    if fails(&big(candidate)) {
      value = candidate;
      index = 0;
    } else {
      index += 1;
    }
  }
  value
}

/// Shrinks a failing value with the tree: it ends on a failing value, every candidate of which
/// passes, within `(D + 2)^2` tests, and on the same value as the greedy shrinking of
/// `quickcheck`.
fn check_shrinking<I, F, R>(tree: DecimalValueTree<I, F, R>, fails: fn(&BigInt) -> bool)
where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let start = tree.current;
  assert!(fails(&big(start)));
  let (end, _) = shrink_tree(tree, fails);
  let end = big(end);
  assert!(fails(&end), "{end}, shrunk from {}, passes", big(start));
  for candidate in candidates(&end) {
    assert!(
      !fails(&candidate),
      "{end} has the failing candidate {candidate}"
    );
  }
  assert_eq!(big(shrink_greedy::<I, F, R>(start, fails)), end);
}

/// Properties that fail on some values, to shrink against.
const FAILURES: [fn(&BigInt) -> bool; 5] = [
  |value| value.magnitude() >= &100_000u32.into(),
  |value| value.sign() == Sign::Minus,
  |value| value % 2u8 != BigInt::ZERO,
  |value| value.to_string().contains('7'),
  |value| value.magnitude() > &1_000u32.into() && value % 3u8 == BigInt::ZERO,
];

macro_rules! check_type_shrinking {
  ($t:ty) => {{
    let mut runner = runner();
    let strategy = any::<$t>();
    for _ in 0..256 {
      let tree = strategy.new_tree(&mut runner).expect("a tree");
      for fails in FAILURES {
        if fails(&big(tree.current)) {
          check_shrinking(tree, fails);
        }
      }
    }
  }};
}

#[test]
fn shrinking_ends_on_a_value_whose_candidates_pass() {
  for_each_type!(check_type_shrinking);
}

/// Fails iff `|c| >= 10^5`.
fn large(value: &BigInt) -> bool {
  FAILURES[0](value)
}

#[test]
fn shrinking_examples() {
  type D = Decimal<U18, U0, i64>;
  let shrink = |start: i64, fails: fn(&BigInt) -> bool| {
    check_shrinking(DecimalValueTree::<U18, U0, i64>::new(start), fails);
    shrink_tree(DecimalValueTree::<U18, U0, i64>::new(start), fails).0
  };
  assert_eq!(shrink(123_456_789, large), 123_456);
  assert_eq!(shrink(-123_456_789, large), 123_456);
  assert_eq!(shrink(-123, FAILURES[1]), -1);
  assert_eq!(shrink(D::MAX.into_repr(), large), 999_999);
}

/// The values that the tree moves to while `fails` holds, from `start`.
fn visits(start: i64, fails: fn(i64) -> bool) -> Vec<i64> {
  let mut tree = DecimalValueTree::<U18, U0, i64>::new(start);
  let mut visited = Vec::new();
  loop {
    visited.push(tree.current);
    assert!(visited.len() <= max_tests::<U18, U0, i64>(), "{visited:?}");
    if fails(tree.current) {
      if !tree.simplify() {
        break;
      }
    } else if !tree.complicate() {
      break;
    }
  }
  visited
}

/// The coefficients that `tree` moves to while `fails` holds, from its start.
fn visited<I, F, R>(
  mut tree: DecimalValueTree<I, F, R>,
  fails: impl Fn(&BigInt) -> bool,
) -> Vec<BigInt>
where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let mut visited = Vec::new();
  loop {
    let value = big(tree.current);
    visited.push(value.clone());
    assert!(
      visited.len() <= max_tests::<I, F, R>(),
      "{} tests",
      visited.len()
    );
    if fails(&value) {
      if !tree.simplify() {
        break;
      }
    } else if !tree.complicate() {
      break;
    }
  }
  visited
}

/// A coefficient of 308 digits, or of 307 with a sign, has 308 candidates. When only the start
/// fails, the tree moves to each of them in order, past the 255th, and returns to the start.
#[test]
fn the_tree_walks_every_candidate_of_308_digits() {
  let unsigned = Decimal::<U308, U0, u1024>::MAX.into_repr();
  let signed = Decimal::<U0, U307, i1024>::MIN.into_repr();
  for (start, visits) in [
    (
      big(unsigned),
      visited(
        DecimalValueTree::<U308, U0, u1024>::new(unsigned),
        |value| *value == big(unsigned),
      ),
    ),
    (
      big(signed),
      visited(DecimalValueTree::<U0, U307, i1024>::new(signed), |value| {
        *value == big(signed)
      }),
    ),
  ] {
    let candidates = candidates(&start);
    assert_eq!(candidates.len(), 308, "{start}");
    let mut expected = Vec::from([start.clone()]);
    expected.extend(candidates);
    expected.push(start);
    assert_eq!(visits, expected);
  }
}

/// After the first level the tree skips zero, which it has tried, and when every candidate passes
/// it returns to the parent, which fails.
#[test]
fn the_tree_visits_candidates_in_order() {
  assert_eq!(visits(-123, |value| value != 0), [-123, 0, 123, 1]);
  assert_eq!(
    visits(12_345, |value| value.abs() >= 100),
    [12_345, 0, 1, 12, 123, 1, 12, 123]
  );
  assert_eq!(visits(-5, |value| value < 0), [-5, 0, 5, -5]);
  assert_eq!(visits(0, |_| true), [0]);
}

/// The runner, when it gives up, calls `complicate` until it returns `false`, which must leave the
/// last failing value.
#[test]
fn complicating_until_false_returns_to_the_failing_value() {
  let mut tree = DecimalValueTree::<U18, U0, i64>::new(123_456_789);
  assert!(tree.simplify());
  assert_eq!(tree.current, 0);
  assert!(tree.complicate());
  assert_eq!(tree.current, 1);
  let mut steps = 0;
  while tree.complicate() {
    steps += 1;
    assert!(steps <= 9, "complicate ends");
  }
  assert_eq!(tree.current, 123_456_789);
  assert!(!tree.simplify());
  assert!(!tree.complicate());
  assert_eq!(tree.current, 123_456_789);
}

/// `simplify` and `complicate` may be called again after returning `false`.
#[test]
fn exhausted_trees_stay_put() {
  let mut zero = DecimalValueTree::<U18, U0, i64>::new(0);
  for _ in 0..3 {
    assert!(!zero.simplify());
    assert!(!zero.complicate());
    assert_eq!(zero.current, 0);
  }
  let mut tree = DecimalValueTree::<U18, U0, i64>::new(7);
  assert!(tree.simplify());
  assert_eq!(tree.current, 0);
  // Zero fails, so it becomes the value, which has no candidates.
  assert!(!tree.simplify());
  assert!(!tree.simplify());
  assert!(!tree.complicate());
  assert_eq!(tree.current, 0);
}

#[test]
fn a_failing_run_shrinks_to_six_digits() {
  type D = Decimal<U10, U8, i64>;
  let result = runner().run(&any::<D>(), |value| {
    prop_assert!(value.into_repr().unsigned_abs() < 100_000);
    Ok(())
  });
  match result {
    // A candidate of a negative value is its magnitude, and one of a value with seven or more
    // digits has six, both of which fail.
    Err(TestError::Fail(_, value)) => {
      assert!(
        (100_000..1_000_000).contains(&value.into_repr()),
        "{value:?}"
      );
    }
    result => panic!("expected a failure, got {result:?}"),
  }
}

#[test]
fn a_failing_tuple_run_shrinks_both_decimals() {
  type D = Decimal<U10, U8, i64>;
  let mut r = TestRunner::new_with_rng(
    Config {
      cases: 1024,
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::deterministic_rng(RngAlgorithm::ChaCha),
  );
  let result = r.run(&(any::<D>(), any::<D>()), |(a, b)| {
    prop_assert!(a.into_repr().unsigned_abs() < 100_000 || b.into_repr().unsigned_abs() < 100_000);
    Ok(())
  });
  match result {
    Err(TestError::Fail(_, (a, b))) => {
      assert!((100_000..1_000_000).contains(&a.into_repr()), "{a:?}");
      assert!((100_000..1_000_000).contains(&b.into_repr()), "{b:?}");
    }
    result => panic!("expected a failure, got {result:?}"),
  }
}

/// A type with none of the traits that derived impls would require of a parameter.
struct Bare;

/// Clones `value` through `Clone` and formats the clone.
fn clone_and_format<T: Clone + Copy + Debug>(value: &T) -> String {
  format!("{:?}", value.clone())
}

#[test]
fn strategy_and_tree_impls_need_no_bounds() {
  let strategy = DecimalStrategy::<Bare, Bare, Bare> {
    decimal: PhantomData,
  };
  assert_eq!(clone_and_format(&strategy), "DecimalStrategy");
  let tree = DecimalValueTree::<Bare, Bare, i64>::new(-5);
  assert_eq!(
    clone_and_format(&tree),
    "DecimalValueTree { parent: -5, current: -5, cursor: None, exhausted: false }"
  );

  let float_strategy = FloatStrategy::<Bare, Bare, Bare, Bare> { float: PhantomData };
  assert_eq!(clone_and_format(&float_strategy), "FloatStrategy");
  let float_tree = FloatValueTree::<Bare, Bare, Bare, Bare>::new(5);
  let float_tree_text = clone_and_format(&float_tree);
  assert!(
    float_tree_text.starts_with("FloatValueTree"),
    "{float_tree_text}"
  );

  let fb_strategy = FixedBytesStrategy::<Bare, Bare> { bytes: PhantomData };
  assert_eq!(clone_and_format(&fb_strategy), "FixedBytesStrategy");
  let fb_tree = FixedBytesValueTree::<Bare, u64>::new(0x1234);
  assert_eq!(
    clone_and_format(&fb_tree),
    "FixedBytesValueTree { parent: 4660, current: 4660, cursor: None, exhausted: false }"
  );
  let fh_strategy = FixedHashStrategy::<Bare, Bare> { inner: fb_strategy };
  assert_eq!(clone_and_format(&fh_strategy), "FixedHashStrategy");
  let fh_tree = FixedHashValueTree { inner: fb_tree };
  assert_eq!(
    clone_and_format(&fh_tree),
    concat!(
      "FixedHashValueTree { inner: FixedBytesValueTree { ",
      "parent: 4660, current: 4660, cursor: None, exhausted: false } }"
    )
  );
}

#[test]
fn modes_are_uniform_choices_that_shrink_to_down() {
  let mut runner = runner();
  let strategy = any::<RoundingMode>();
  let modes: Vec<RoundingMode> = (0..SAMPLES)
    .map(|_| strategy.new_tree(&mut runner).expect("a tree").current())
    .collect();
  assert!(MODES.iter().all(|mode| modes.contains(mode)));
  for _ in 0..64 {
    let mut tree = strategy.new_tree(&mut runner).expect("a tree");
    while tree.simplify() {}
    assert_eq!(tree.current(), RoundingMode::Down);
  }
}

/// The tree and the `quickcheck` impl, shrinking greedily through `shrink`, end on the same value.
#[cfg(feature = "quickcheck")]
#[test]
fn the_tree_ends_where_quickcheck_shrinking_ends() {
  type D = Decimal<U10, U8, i64>;
  let mut runner = runner();
  let strategy = any::<D>();
  let mut compared = [0; FAILURES.len()];
  for _ in 0..SAMPLES {
    let tree = strategy.new_tree(&mut runner).expect("a tree");
    for (index, fails) in FAILURES.into_iter().enumerate() {
      let start = tree.current();
      if !fails(&big(start.into_repr())) {
        continue;
      }
      let mut value = start;
      let mut candidates = ::quickcheck::Arbitrary::shrink(&value);
      let mut tests = 0;
      while let Some(candidate) = candidates.next() {
        tests += 1;
        assert!(tests <= max_tests::<U10, U8, i64>(), "{tests} tests");
        if fails(&big(candidate.into_repr())) {
          value = candidate;
          candidates = ::quickcheck::Arbitrary::shrink(&value);
        }
      }
      assert_eq!(shrink_tree(tree, fails).0, value.into_repr());
      compared[index] += 1;
    }
  }
  assert!(compared.iter().all(|&count| count > 0), "{compared:?}");
}

#[test]
fn fixed_bytes_and_hash_drawn_values_cover_boundaries() {
  use typenum::{U1, U7, U12};

  macro_rules! check_drawn {
    ($t:ty) => {{
      let mut runner = runner();
      let strategy = any::<$t>();
      let values: Vec<$t> = (0..SAMPLES)
        .map(|_| strategy.new_tree(&mut runner).expect("a tree").current())
        .collect();
      check_bytes_values(stringify!($t), &values);
    }};
  }

  check_drawn!(FixedBytes<U0>);
  check_drawn!(FixedHash<U0>);
  check_drawn!(FixedBytes<U1>);
  check_drawn!(H1);
  check_drawn!(FixedBytes<U7>);
  check_drawn!(B8);
  check_drawn!(FixedBytes<U12>);
  check_drawn!(H20);
  check_drawn!(B32);
  check_drawn!(B160);
  check_drawn!(H160);
  check_drawn!(B256);
  check_drawn!(H256);
  check_drawn!(B520);
  check_drawn!(H520);
  check_drawn!(B2048);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn fixed_bytes_and_hash_heap_proptest() {
  use std::{boxed::Box, rc::Rc};

  use typenum::U256;

  use crate::{BytesRepr, FitsBytes, web3::BoxedBloom};

  fn check_heap<B: FitsBytes<R>, R: BytesRepr>(name: &str) {
    let mut runner = runner();
    let fb_strat = any::<FixedBytes<B, R>>();
    let fb_vals: Vec<_> = (0..SAMPLES)
      .map(|_| fb_strat.new_tree(&mut runner).expect("a tree").current())
      .collect();
    check_bytes_values(name, &fb_vals);

    let fh_strat = any::<FixedHash<B, R>>();
    let fh_vals: Vec<_> = (0..SAMPLES)
      .map(|_| fh_strat.new_tree(&mut runner).expect("a tree").current())
      .collect();
    check_bytes_values(name, &fh_vals);
  }

  let mut r = runner();
  let bloom_strat = any::<BoxedBloom>();
  let blooms: Vec<_> = (0..SAMPLES)
    .map(|_| bloom_strat.new_tree(&mut r).expect("a tree").current())
    .collect();
  check_bytes_values("BoxedBloom", &blooms);

  check_heap::<U256, Box<[u64; 4]>>("Box<[u64; 4]>");
  check_heap::<U256, Rc<[u64; 4]>>("Rc<[u64; 4]>");

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    check_heap::<U256, Arc<[u64; 4]>>("Arc<[u64; 4]>");
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    use triomphe::Arc as TriompheArc;
    check_heap::<U256, TriompheArc<[u64; 4]>>("triomphe::Arc<[u64; 4]>");
  }
}

/// Drives a `ValueTree` for `FixedBytes` / `FixedHash` against `fails` on canonical big-endian
/// bytes, returning the final failing bytes and checking the bound, and that no value which has
/// passed comes again.
fn shrink_bytes_tree<T: FixedByteSeq, VT: ValueTree<Value = T>>(
  mut tree: VT,
  fails: fn(&[u8]) -> bool,
) -> Vec<u8> {
  let max_steps = (T::BYTES + 8) * (T::BITS as usize + 2) + 4;
  let mut steps = 0;
  let mut passed = Vec::new();
  let mut buf = vec![0u8; T::BYTES];
  loop {
    steps += 1;
    assert!(steps <= max_steps, "shrinking exceeded {max_steps} steps");
    tree.current().copy_be_bytes_to(&mut buf);
    if fails(&buf) {
      if !tree.simplify() {
        break;
      }
    } else {
      assert!(!passed.contains(&buf), "{buf:?} has passed before");
      passed.push(buf.clone());
      if !tree.complicate() {
        break;
      }
    }
  }
  tree.current().copy_be_bytes_to(&mut buf);
  buf
}

#[test]
fn fixed_bytes_and_hash_shrinking_protocol_and_examples() {
  use typenum::{U1, U12, U32};

  let failures: [fn(&[u8]) -> bool; 4] = [
    |b| b.iter().any(|&x| x != 0),
    |b| b.iter().filter(|&&x| x != 0).count() >= 2,
    |b| b.last().copied().unwrap_or(0) != 0,
    |b| b.iter().map(|x| x.count_ones()).sum::<u32>() >= 3,
  ];

  // Exhaustive shrinking verification on `B32`, `H20`, `H160`, `H256`, and partial `U1`/`U12`.
  macro_rules! check_shrink {
    ($t:ty) => {{
      let mut runner = runner();
      let strategy = any::<$t>();
      for _ in 0..128 {
        let tree = strategy.new_tree(&mut runner).expect("a tree");
        let mut start = vec![0u8; <$t>::BYTES];
        tree.current().copy_be_bytes_to(&mut start);
        for fails in failures {
          if fails(&start) {
            let end = shrink_bytes_tree(tree.clone(), fails);
            assert!(fails(&end), "{end:?} from {start:?} passes");
            for cand in bytes_candidates(&end) {
              assert!(!fails(&cand), "{end:?} has failing candidate {cand:?}");
            }
          }
        }
      }
    }};
  }

  check_shrink!(FixedBytes<U1>);
  check_shrink!(FixedBytes<U12>);
  check_shrink!(H20);
  check_shrink!(B32);
  check_shrink!(H160);
  check_shrink!(H256);

  // Concrete shrinking examples on `B32`.
  let end = shrink_bytes_tree(FixedBytesValueTree::<U32, u32>::new(0xdead_beef), |b| {
    b.iter().any(|&x| x != 0)
  });
  assert_eq!(end, [0x80, 0x00, 0x00, 0x00]);

  let end = shrink_bytes_tree(FixedBytesValueTree::<U32, u32>::new(0x0012_0056), |b| {
    b[3] != 0
  });
  assert_eq!(end, [0x00, 0x12, 0x00, 0x40]);

  // `complicate` until `false` restores failing parent; further calls stay put.
  let mut tree = FixedBytesValueTree::<U32, u32>::new(0xdead_beef);
  assert!(tree.simplify());
  assert_eq!(tree.current(), B32::ZERO);
  while tree.complicate() {}
  assert_eq!(tree.current(), B32::from_be_bytes([0xde, 0xad, 0xbe, 0xef]));
  assert!(!tree.simplify());
  assert!(!tree.complicate());

  // `U0` tree is immediately exhausted.
  let mut z0 = FixedBytesValueTree::<U0, [u8; 0]>::new([]);
  assert!(!z0.simplify());
  assert!(!z0.complicate());
  assert_eq!(z0.current(), FixedBytes::<U0>::ZERO);

  // Real `TestRunner::run` failing run on `H160` shrinks to a minimal non-zero hash.
  let res = runner().run(&any::<H160>(), |h| {
    prop_assert!(h.is_zero());
    Ok(())
  });
  match res {
    Err(TestError::Fail(_, value)) => {
      assert_eq!(value.count_ones(), 1, "shrunk to single set bit: {value}");
    }
    other => panic!("expected failure, got {other:?}"),
  }
}

/// A runner whose generator gives the bytes of `seed` and then zeros for ever.
pub(super) fn used_up_runner(seed: &[u8]) -> TestRunner {
  TestRunner::new_with_rng(
    Config {
      failure_persistence: None,
      ..Config::default()
    },
    TestRng::from_seed(RngAlgorithm::PassThrough, seed),
  )
}

/// The value of `T` that a runner draws from `seed`.
pub(super) fn draw<T: Arbitrary>(seed: &[u8]) -> T {
  any::<T>()
    .new_tree(&mut used_up_runner(seed))
    .expect("a tree")
    .current()
}

/// For 7, the words above `0xffff_fffb` are the incomplete last block, which is refused.
#[test]
fn below_refuses_only_the_last_block_of_words() {
  let seed: Vec<u8> = [0xffff_ffff_u32, 0xffff_fffb, 1]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
  let mut runner = used_up_runner(&seed);
  let mut source = Runner::new(&mut runner);
  assert_eq!(source.below(7), 6);
  assert_eq!(source.below(7), 1);
  assert_eq!(source.below(7), 0);
  assert!(source.reason.is_none());
}

#[test]
fn a_used_up_seed_draws_the_first_choice() {
  type D = Decimal<U10, U8, i64>;
  assert_eq!(draw::<D>(&[]), D::ZERO);
  assert_eq!(draw::<Rounded<D, HalfEven>>(&[]).into_inner(), D::ZERO);
  assert_eq!(draw::<RoundingMode>(&[]), RoundingMode::Down);
  assert_eq!(draw::<B256>(&[]), B256::ZERO);
  assert_eq!(draw::<H160>(&[]), H160::ZERO);
  assert_eq!(draw::<bf16>(&[]).to_bits(), 0);

  // Words that are not zero, and then the end of the seed.
  let seed = [0xff; 5];
  let _ = draw::<D>(&seed);
  let _ = draw::<Rounded<D, HalfEven>>(&seed);
  let _ = draw::<RoundingMode>(&seed);
  let _ = draw::<B256>(&seed);
  let _ = draw::<H160>(&seed);
  let _ = draw::<bf16>(&seed);
}

/// Shrinks 32 trees of `strategy` with the loop of `proptest`'s runner, against a property that
/// every value fails and two that only some values fail. Where `simplify` returns `false`,
/// `complicate` must return `false` and leave the value as it was, compared by its `Debug` text,
/// which shows the scale that `==` ignores.
#[inline(never)]
fn check_done_trees<S>(strategy: S)
where
  S: Strategy,
  S::Tree: Clone,
{
  // Whether a value fails, by the sum of the bytes of its text.
  const FAILS: [fn(u8) -> bool; 3] = [
    |_| true,
    |sum| sum.is_multiple_of(2),
    |sum| !sum.is_multiple_of(2),
  ];
  let text = |tree: &S::Tree| format!("{:?}", tree.current());
  let mut runner = runner();
  for _ in 0..32 {
    let drawn = strategy.new_tree(&mut runner).expect("a tree");
    for fails in FAILS {
      let mut tree = drawn.clone();
      // The runner starts from a value that has failed.
      let mut failed = true;
      let mut steps = 0;
      loop {
        if failed {
          if !tree.simplify() {
            let done = text(&tree);
            assert!(!tree.complicate(), "complicate moves from {done}");
            assert_eq!(text(&tree), done);
            break;
          }
        } else if !tree.complicate() {
          break;
        }
        steps += 1;
        assert!(steps <= 100_000, "no end from {}", text(&drawn));
        failed = fails(text(&tree).bytes().fold(0, u8::wrapping_add));
      }
    }
  }
}

#[test]
fn trees_that_are_done_shrinking_stay_where_they_are() {
  use typenum::U64;

  use crate::{
    DynamicDecimal, FixedBits, Int, NonZeroInt, NonZeroUint, Saturating, Scaled, Uint, Wrapping,
    f80,
  };

  type D = Decimal<U10, U8, i64>;
  check_done_trees(any::<Uint<U64>>());
  check_done_trees(any::<Int<U64>>());
  check_done_trees(any::<NonZeroUint<U64>>());
  check_done_trees(any::<NonZeroInt<U64>>());
  check_done_trees(any::<FixedBits<U64>>());
  check_done_trees(any::<B256>());
  check_done_trees(any::<H160>());
  check_done_trees(any::<Wrapping<Uint<U64>>>());
  check_done_trees(any::<Saturating<Int<U64>>>());
  check_done_trees(any::<D>());
  check_done_trees(any::<Scaled<D>>());
  check_done_trees(any::<Rounded<D, HalfEven>>());
  check_done_trees(any::<bf16>());
  check_done_trees(any::<f80>());
  check_done_trees(any::<DynamicDecimal<U18, i64>>());

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use typenum::U100;

    use crate::GrowableDecimal;

    check_done_trees(any::<GrowableDecimal<U100>>());
  }
}
