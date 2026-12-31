//! Tests of the `quickcheck` impls: values drawn from a seeded generator, shrinking, and the impl
//! of a rounding mode.

use std::{vec, vec::Vec};

use ::quickcheck::{Arbitrary, Gen};
use num_bigint::BigInt;
use typenum::{U0, U18, U307, U308};

use crate::{
  B8, B32, B160, B256, B520, B2048, Decimal, FixedByteSeq, FixedBytes, FixedHash, H1, H20, H160,
  H256, H520, RoundingMode, i1024,
  layout::{InlineStorage, Layout, LayoutDigits},
  sample::{
    MODES,
    tests::{
      SAMPLES, big, bytes_candidates, candidates, check_bytes_values, check_values, for_each_type,
      samples,
    },
  },
  u1024,
};

/// A generator with a fixed seed.
fn seeded() -> Gen {
  Gen::from_size_and_seed(100, 0x9c4e_0001)
}

/// `shrink` yields the candidates of the value, a finite number of them, and never the value.
fn check_shrink<I, F, R>(value: Decimal<I, F, R>)
where
  R: InlineStorage + 'static,
  I: 'static,
  F: 'static,
  (I, F): Layout<R>,
{
  let digits = <(I, F) as LayoutDigits<R>>::DIGITS as usize;
  let shrunk: Vec<Decimal<I, F, R>> = value.shrink().take(digits + 2).collect();
  assert!(shrunk.len() <= digits + 1, "{value:?}");
  assert!(!shrunk.contains(&value), "{value:?}");
  let shrunk: Vec<BigInt> = shrunk
    .into_iter()
    .map(|candidate| big(candidate.repr))
    .collect();
  assert_eq!(shrunk, candidates(&big(value.repr)), "{value:?}");
}

macro_rules! check_type {
  ($t:ty) => {{
    let mut g = seeded();
    let values: Vec<$t> = (0..samples(<$t>::DIGITS))
      .map(|_| <$t as Arbitrary>::arbitrary(&mut g))
      .collect();
    check_values(stringify!($t), &values, <$t>::into_repr, <$t>::from_repr);
    // The values that `samples` adds above 256 digits are for the digit counts alone: shrinking
    // takes the first `SAMPLES`, as for every type.
    for &value in values.iter().take(SAMPLES) {
      check_shrink(value);
    }
  }};
}

#[test]
fn drawn_values_cover_digits_signs_and_edges_and_shrink() {
  for_each_type!(check_type);
}

/// `shrink` of a coefficient of 308 digits, or of 307 with a sign, yields its 308 candidates, past
/// the 255th.
#[test]
fn shrinking_yields_every_candidate_of_308_digits() {
  let unsigned = Decimal::<U308, U0, u1024>::MAX;
  check_shrink(unsigned);
  assert_eq!(unsigned.shrink().count(), 308);
  let signed = Decimal::<U0, U307, i1024>::MIN;
  check_shrink(signed);
  assert_eq!(signed.shrink().count(), 308);
}

type D = Decimal<U18, U0, i64>;

/// Shrinks `start` as `quickcheck` does: moves to the first candidate that fails and starts over
/// from its candidates. The value of 18 digits becomes simpler at most 18 times, by losing its sign
/// once or digits otherwise, and each value has at most 19 candidates, so a chain that never ends
/// fails the bound instead of hanging.
fn shrink_greedy(start: D, fails: fn(D) -> bool) -> D {
  let mut value = start;
  let mut candidates = value.shrink();
  let mut tests = 0;
  while let Some(candidate) = candidates.next() {
    tests += 1;
    assert!(tests <= 19 * 19, "{tests} tests from {start:?}");
    if fails(candidate) {
      value = candidate;
      candidates = value.shrink();
    }
  }
  value
}

#[test]
fn greedy_shrinking_ends_on_a_value_whose_candidates_pass() {
  let large: fn(D) -> bool = |value| value.into_repr().unsigned_abs() >= 100_000;
  let shrink = |start| shrink_greedy(D::from_repr(start).unwrap(), large).into_repr();
  assert_eq!(shrink(123_456_789), 123_456);
  assert_eq!(shrink(-123_456_789), 123_456);
  assert_eq!(shrink(D::MAX.into_repr()), 999_999);

  let failures: [fn(D) -> bool; 3] = [
    large,
    |value| value.is_negative(),
    |value| value.into_repr() % 2 != 0,
  ];
  let mut g = seeded();
  for _ in 0..SAMPLES {
    let start = D::arbitrary(&mut g);
    for fails in failures {
      if fails(start) {
        let end = shrink_greedy(start, fails);
        assert!(fails(end), "{end:?}, shrunk from {start:?}");
        assert!(end.shrink().all(|candidate| !fails(candidate)), "{end:?}");
      }
    }
  }
}

#[test]
fn modes_are_uniform_choices_that_shrink_toward_down() {
  let mut g = seeded();
  let modes: Vec<RoundingMode> = (0..SAMPLES)
    .map(|_| RoundingMode::arbitrary(&mut g))
    .collect();
  assert!(MODES.iter().all(|mode| modes.contains(mode)));
  for (index, &mode) in MODES.iter().enumerate() {
    let shrunk: Vec<RoundingMode> = mode.shrink().collect();
    assert_eq!(shrunk, MODES[..index], "{mode:?}");
  }
}

/// Checks `quickcheck::Arbitrary` generation and shrinking for a `FixedBytes` / `FixedHash` type.
#[inline(never)]
fn check_qc_bytes<T>(name: &str)
where
  T: FixedByteSeq + Arbitrary,
{
  let mut g = seeded();
  let values: Vec<T> = (0..SAMPLES).map(|_| T::arbitrary(&mut g)).collect();
  check_bytes_values(name, &values);

  let mut buf = vec![0u8; T::BYTES];
  let mut cand_buf = vec![0u8; T::BYTES];
  for value in values.iter().take(128) {
    value.copy_be_bytes_to(&mut buf);
    let expected = bytes_candidates(&buf);
    let shrunk: Vec<Vec<u8>> = value
      .shrink()
      .take(T::BYTES + 16)
      .map(|cand| {
        assert_ne!(cand, *value, "{name}: shrink yielded self");
        cand.copy_be_bytes_to(&mut cand_buf);
        assert_eq!(
          T::try_from_slice(&cand_buf).as_ref(),
          Ok(&cand),
          "{name}: non-canonical shrink candidate"
        );
        cand_buf.clone()
      })
      .collect();
    assert_eq!(shrunk, expected, "{name}: {value}");
  }
}

#[test]
fn fixed_bytes_and_hash_quickcheck_and_shrinking() {
  use typenum::{U1, U7, U12};

  check_qc_bytes::<FixedBytes<U0>>("FixedBytes<U0>");
  check_qc_bytes::<FixedHash<U0>>("FixedHash<U0>");
  check_qc_bytes::<FixedBytes<U1>>("FixedBytes<U1>");
  check_qc_bytes::<H1>("H1");
  check_qc_bytes::<FixedBytes<U7>>("FixedBytes<U7>");
  check_qc_bytes::<B8>("B8");
  check_qc_bytes::<FixedBytes<U12>>("FixedBytes<U12>");
  check_qc_bytes::<H20>("H20");
  check_qc_bytes::<B32>("B32");
  check_qc_bytes::<B160>("B160");
  check_qc_bytes::<H160>("H160");
  check_qc_bytes::<B256>("B256");
  check_qc_bytes::<H256>("H256");
  check_qc_bytes::<B520>("B520");
  check_qc_bytes::<H520>("H520");
  check_qc_bytes::<B2048>("B2048");

  // Greedy shrinking converges to a minimal failing value whose candidates all pass.
  let mut value = B32::from_be_bytes([0xde, 0xad, 0xbe, 0xef]);
  let fails = |v: &B32| !v.is_zero();
  let mut cands = value.shrink();
  while let Some(cand) = cands.next() {
    if fails(&cand) {
      value = cand;
      cands = value.shrink();
    }
  }
  assert_eq!(value, B32::from_be_bytes([0x80, 0x00, 0x00, 0x00]));
  assert!(value.shrink().all(|c| !fails(&c)));
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn fixed_bytes_and_hash_heap_quickcheck() {
  use std::{boxed::Box, rc::Rc};

  use typenum::U256;

  use crate::{BytesRepr, FitsBytes, web3::BoxedBloom};

  fn check_heap<B: FitsBytes<R> + 'static, R: BytesRepr + 'static>(name: &str) {
    check_qc_bytes::<FixedBytes<B, R>>(name);
    check_qc_bytes::<FixedHash<B, R>>(name);
  }

  check_qc_bytes::<BoxedBloom>("BoxedBloom");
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
