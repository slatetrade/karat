//! Tests of `arbitrary::Arbitrary` for [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`],
//! [`FixedBits`], [`Wrapping`], and [`Saturating`].

use std::{vec, vec::Vec};

use ::arbitrary::{Arbitrary, MaxRecursionReached, Unstructured, size_hint};
use typenum::{NonZero, U0, U1, U7, U8, U63, U64, U65, U100, U128, U256, U4096};

#[cfg(any(feature = "std", feature = "alloc"))]
use crate::ArrayInteger;
use crate::{
  BytesRepr, FitsBits, FitsBytes, FixedBits, FixedByteSeq, FixedBytes, FixedInteger, FixedNonZero,
  Int, IntRepr, IntegerBytes, NonZeroInt, NonZeroIntRepr, NonZeroUint, NonZeroUintRepr, Saturating,
  Uint, UintRepr, Wrapping,
  sample::{
    integer::tests::{
      INT_SAMPLES, assert_canonical_int, assert_canonical_uint, check_int_values, check_uint_values,
    },
    tests::SplitMix,
  },
};

/// Checks `Uint<B, R>`: `size_hint` bounds what is read below and above across random draws,
/// empty data gives zero, short prefixes stay canonical, and drawn values hit all edges.
#[inline(never)]
fn check_arbitrary_uint<B, R>(name: &str)
where
  B: FitsBits<R>,
  R: UintRepr + Clone,
{
  let (lower, upper) = <Uint<B, R> as Arbitrary<'_>>::size_hint(0);
  let upper = upper.expect("upper bound");

  if B::U32 == 0 {
    assert_eq!((lower, upper), (0, 0), "{name}");
    let mut data = Unstructured::new(&[0xff]);
    let v = Uint::<B, R>::arbitrary(&mut data).unwrap();
    assert!(v.is_zero(), "{name}");
    assert_eq!(data.len(), 1, "{name}: U0 reads 0 bytes");
    return;
  }

  // Empty data gives zero.
  let mut empty = Unstructured::new(&[]);
  let zero = Uint::<B, R>::arbitrary(&mut empty).unwrap();
  assert!(zero.is_zero(), "{name}: empty data gives zero");

  // Shortest path checks exact lower bound.
  let shortest_bytes = if B::U32 == 1 {
    // Bit-length branch (`1`) with `len = 1` reads 0 extra bytes -> 1 byte total.
    &[1u8, 0xff, 0xff, 0xff][..]
  } else {
    // Edge branch (`0`) + `Zero` (`0`) -> 2 bytes total.
    &[0u8, 0u8, 0xff, 0xff][..]
  };
  let mut shortest = Unstructured::new(shortest_bytes);
  let v = Uint::<B, R>::arbitrary(&mut shortest).unwrap();
  assert_canonical_uint(&v);
  assert_eq!(
    shortest_bytes.len() - shortest.len(),
    lower,
    "{name}: shortest path"
  );

  // Prefix sweep (including empty slice) always produces canonical values.
  let mut rng = SplitMix(0xa4b1_1001 ^ u64::from(B::U32));
  let prefix_raw: Vec<u8> = (0..upper.min(96)).map(|_| rng.next_u64() as u8).collect();
  for len in 0..=prefix_raw.len() {
    let mut u = Unstructured::new(&prefix_raw[..len]);
    let val = Uint::<B, R>::arbitrary(&mut u).unwrap();
    assert_canonical_uint(&val);
    assert!(len - u.len() <= len);
  }

  // Random sweep: every draw stays within `lower..=upper` and covers all edges and lengths.
  let raw: Vec<u8> = (0..INT_SAMPLES * upper)
    .map(|_| rng.next_u64() as u8)
    .collect();
  let mut data = Unstructured::new(&raw);
  let mut min_used = usize::MAX;
  let mut max_used = 0usize;
  let values: Vec<Uint<B, R>> = (0..INT_SAMPLES)
    .map(|_| {
      let before = data.len();
      let v = Uint::<B, R>::arbitrary(&mut data).unwrap();
      let used = before - data.len();
      assert!(
        lower <= used && used <= upper,
        "{name}: read {used} bytes, outside {lower}..={upper}"
      );
      min_used = min_used.min(used);
      max_used = max_used.max(used);
      v
    })
    .collect();
  assert_eq!(min_used, lower, "{name}: lower bound not reached");
  assert!(max_used <= upper, "{name}: exceeded upper bound");
  check_uint_values(name, &values);
}

/// Checks `Int<B, R>`: `size_hint` bounds what is read below and above across random draws,
/// empty data gives zero, short prefixes stay canonical, and drawn values hit all edges.
#[inline(never)]
fn check_arbitrary_int<B, R>(name: &str)
where
  B: FitsBits<R>,
  R: IntRepr + Clone,
{
  let (lower, upper) = <Int<B, R> as Arbitrary<'_>>::size_hint(0);
  let upper = upper.expect("upper bound");

  if B::U32 == 0 {
    assert_eq!((lower, upper), (0, 0), "{name}");
    let mut data = Unstructured::new(&[0xff]);
    let v = Int::<B, R>::arbitrary(&mut data).unwrap();
    assert!(v.is_zero(), "{name}");
    assert_eq!(data.len(), 1, "{name}: I0 reads 0 bytes");
    return;
  }

  let mut empty = Unstructured::new(&[]);
  let zero = Int::<B, R>::arbitrary(&mut empty).unwrap();
  assert!(zero.is_zero(), "{name}: empty data gives zero");

  // Shortest path: edge branch (`0`) + `Zero` (`0`) -> 2 bytes.
  let shortest_bytes = [0u8, 0u8, 0xff, 0xff];
  let mut shortest = Unstructured::new(&shortest_bytes);
  let v = Int::<B, R>::arbitrary(&mut shortest).unwrap();
  assert!(v.is_zero(), "{name}");
  assert_eq!(
    shortest_bytes.len() - shortest.len(),
    lower,
    "{name}: shortest path"
  );

  let mut rng = SplitMix(0xa4b1_2001 ^ u64::from(B::U32));
  let prefix_raw: Vec<u8> = (0..upper.min(96)).map(|_| rng.next_u64() as u8).collect();
  for len in 0..=prefix_raw.len() {
    let mut u = Unstructured::new(&prefix_raw[..len]);
    let val = Int::<B, R>::arbitrary(&mut u).unwrap();
    assert_canonical_int(&val);
  }

  let raw: Vec<u8> = (0..INT_SAMPLES * upper)
    .map(|_| rng.next_u64() as u8)
    .collect();
  let mut data = Unstructured::new(&raw);
  let mut min_used = usize::MAX;
  let values: Vec<Int<B, R>> = (0..INT_SAMPLES)
    .map(|_| {
      let before = data.len();
      let v = Int::<B, R>::arbitrary(&mut data).unwrap();
      let used = before - data.len();
      assert!(
        lower <= used && used <= upper,
        "{name}: read {used} bytes, outside {lower}..={upper}"
      );
      min_used = min_used.min(used);
      v
    })
    .collect();
  assert_eq!(min_used, lower, "{name}: lower bound not reached");
  check_int_values(name, &values);
}

#[test]
fn uint_and_int_arbitrary_size_hint_empty_and_edges() {
  check_arbitrary_uint::<U0, [u64; 0]>("Uint<U0>");
  check_arbitrary_uint::<U1, u8>("Uint<U1>");
  check_arbitrary_uint::<U7, u8>("Uint<U7>");
  check_arbitrary_uint::<U8, u8>("Uint<U8>");
  check_arbitrary_uint::<U63, u64>("Uint<U63>");
  check_arbitrary_uint::<U64, u64>("Uint<U64>");
  check_arbitrary_uint::<U65, u128>("Uint<U65>");
  check_arbitrary_uint::<U65, [u64; 2]>("Uint<U65, [u64; 2]>");
  check_arbitrary_uint::<U100, [u8; 13]>("Uint<U100, [u8; 13]>");
  check_arbitrary_uint::<U128, u128>("Uint<U128>");
  check_arbitrary_uint::<U256, [u64; 4]>("Uint<U256>");
  check_arbitrary_uint::<U4096, [u64; 64]>("Uint<U4096>");

  check_arbitrary_int::<U0, [u64; 0]>("Int<U0>");
  check_arbitrary_int::<U1, i8>("Int<U1>");
  check_arbitrary_int::<U7, i8>("Int<U7>");
  check_arbitrary_int::<U8, i8>("Int<U8>");
  check_arbitrary_int::<U63, i64>("Int<U63>");
  check_arbitrary_int::<U64, i64>("Int<U64>");
  check_arbitrary_int::<U65, i128>("Int<U65>");
  check_arbitrary_int::<U65, [u64; 2]>("Int<U65, [u64; 2]>");
  check_arbitrary_int::<U100, [u8; 13]>("Int<U100, [u8; 13]>");
  check_arbitrary_int::<U128, i128>("Int<U128>");
  check_arbitrary_int::<U256, [u64; 4]>("Int<U256>");
  check_arbitrary_int::<U4096, [u64; 64]>("Int<U4096>");
}

/// Checks `NonZeroUint` and `NonZeroInt`: empty data gives `1` (or `-1` at 1 signed bit),
/// `size_hint` matches, and draws are always non-zero and canonical.
fn check_nonzero<B, Ru, Ri>()
where
  B: FitsBits<Ru::Integer> + FitsBits<Ri::Integer> + NonZero,
  Ru: NonZeroUintRepr,
  Ru::Integer: Clone,
  Ri: NonZeroIntRepr,
  Ri::Integer: Clone,
{
  let (ul, uu) = <NonZeroUint<B, Ru> as Arbitrary<'_>>::size_hint(0);
  let uu = uu.expect("upper");
  let (il, iu) = <NonZeroInt<B, Ri> as Arbitrary<'_>>::size_hint(0);
  let iu = iu.expect("upper");

  let mut empty = Unstructured::new(&[]);
  let u_empty = NonZeroUint::<B, Ru>::arbitrary(&mut empty).unwrap().get();
  assert!(u_empty.is_one());

  let mut empty = Unstructured::new(&[]);
  let i_empty = NonZeroInt::<B, Ri>::arbitrary(&mut empty).unwrap().get();
  if B::U32 == 1 {
    assert_eq!(i_empty, Int::<B, Ri::Integer>::min_value());
  } else {
    assert!(i_empty.is_one());
  }

  let mut rng = SplitMix(0xa4b1_3001 ^ u64::from(B::U32));
  let raw: Vec<u8> = (0..512 * uu.max(iu))
    .map(|_| rng.next_u64() as u8)
    .collect();
  let mut du = Unstructured::new(&raw);
  let mut di = Unstructured::new(&raw);
  for _ in 0..512 {
    let b = du.len();
    let v = NonZeroUint::<B, Ru>::arbitrary(&mut du).unwrap().get();
    let used = b - du.len();
    assert!(ul <= used && used <= uu);
    assert!(!v.is_zero());
    assert_canonical_uint(&v);

    let b = di.len();
    let v = NonZeroInt::<B, Ri>::arbitrary(&mut di).unwrap().get();
    let used = b - di.len();
    assert!(il <= used && used <= iu);
    assert!(!v.is_zero());
    assert_canonical_int(&v);
    if B::U32 == 1 {
      assert_eq!(v, Int::<B, Ri::Integer>::min_value());
    }
  }
}

#[test]
fn nonzero_wrappers_and_fixed_bits_arbitrary() {
  check_nonzero::<U1, core::num::NonZero<u8>, core::num::NonZero<i8>>();
  check_nonzero::<U7, core::num::NonZero<u8>, core::num::NonZero<i8>>();
  check_nonzero::<U64, core::num::NonZero<u64>, core::num::NonZero<i64>>();
  check_nonzero::<U128, core::num::NonZero<u128>, core::num::NonZero<i128>>();
  check_nonzero::<U256, [u64; 4], [u64; 4]>();

  // `FixedBits` at whole bytes agrees with `FixedBytes` on identical unstructured input.
  fn check_bits_agrees<B, Rb, Ru>()
  where
    B: FitsBytes<Rb> + FitsBits<Ru>,
    Rb: BytesRepr,
    Ru: UintRepr + Clone,
  {
    assert_eq!(
      <FixedBits<B, Ru> as Arbitrary<'_>>::size_hint(0),
      <FixedBytes<B, Rb> as Arbitrary<'_>>::size_hint(0)
    );
    let mut rng = SplitMix(0xa4b1_4001 ^ u64::from(B::U32));
    let raw: Vec<u8> = (0..4096).map(|_| rng.next_u64() as u8).collect();
    let mut u_a = Unstructured::new(&raw);
    let mut u_b = Unstructured::new(&raw);
    let mut fb_buf = vec![0u8; FixedBytes::<B, Rb>::BYTES];
    let mut bits_buf = vec![0u8; FixedBits::<B, Ru>::BYTES];
    for _ in 0..128 {
      let fb = FixedBytes::<B, Rb>::arbitrary(&mut u_a).unwrap();
      let bits = FixedBits::<B, Ru>::arbitrary(&mut u_b).unwrap();
      assert_eq!(u_a.len(), u_b.len(), "consumed bytes differ at U{}", B::U32);
      fb.copy_be_bytes_to(&mut fb_buf);
      bits.as_uint().copy_be_bytes_to(&mut bits_buf);
      assert_eq!(bits_buf, fb_buf, "value differs at U{}", B::U32);
    }
    let mut empty = Unstructured::new(&[]);
    assert!(
      FixedBits::<B, Ru>::arbitrary(&mut empty)
        .unwrap()
        .as_uint()
        .is_zero()
    );
  }

  check_bits_agrees::<U0, [u8; 0], [u64; 0]>();
  check_bits_agrees::<U8, u8, u8>();
  check_bits_agrees::<U64, u64, u64>();
  check_bits_agrees::<U128, u128, u128>();
  check_bits_agrees::<U256, [u8; 32], [u64; 4]>();

  // `Wrapping<T>` and `Saturating<T>` delegate exactly to `T`.
  let raw = [5u8, 17, 42, 99, 13, 240, 7, 11];
  let mut u1 = Unstructured::new(&raw);
  let mut u2 = Unstructured::new(&raw);
  let mut u3 = Unstructured::new(&raw);
  let inner = Uint::<U64>::arbitrary(&mut u1).unwrap();
  let wrapped = Wrapping::<Uint<U64>>::arbitrary(&mut u2).unwrap();
  let saturated = Saturating::<Uint<U64>>::arbitrary(&mut u3).unwrap();
  assert_eq!(wrapped.0, inner);
  assert_eq!(saturated.0, inner);
  assert_eq!(
    <Wrapping<Uint<U64>> as Arbitrary<'_>>::size_hint(0),
    <Uint<U64> as Arbitrary<'_>>::size_hint(0)
  );
  assert_eq!(
    <Saturating<Uint<U64>> as Arbitrary<'_>>::size_hint(0),
    <Uint<U64> as Arbitrary<'_>>::size_hint(0)
  );
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn integer_heap_arbitrary() {
  use std::{boxed::Box, rc::Rc};

  let mut rng = SplitMix(0xa4b1_5001);
  let raw: Vec<u8> = (0..64 * 128).map(|_| rng.next_u64() as u8).collect();
  let mut du = Unstructured::new(&raw);
  let mut di = Unstructured::new(&raw);
  for _ in 0..32 {
    let ub = Uint::<U256, Box<[u64; 4]>>::arbitrary(&mut du).unwrap();
    assert_eq!(
      Uint::<U256, Box<[u64; 4]>>::checked_from_limbs(ub.to_limbs()),
      Some(ub)
    );
    let ir = Int::<U256, Rc<[u64; 4]>>::arbitrary(&mut di).unwrap();
    assert_eq!(
      Int::<U256, Rc<[u64; 4]>>::checked_from_limbs(ir.to_limbs()),
      Some(ir)
    );
  }
  let mut empty = Unstructured::new(&[]);
  let nz_box = NonZeroInt::<U256, Box<[u64; 4]>>::arbitrary(&mut empty).unwrap();
  assert!(nz_box.get().is_one());
  let mut empty = Unstructured::new(&[]);
  let bits_rc = FixedBits::<U256, Rc<[u64; 4]>>::arbitrary(&mut empty).unwrap();
  assert!(bits_rc.as_uint().is_zero());

  #[cfg(target_has_atomic = "ptr")]
  {
    use std::sync::Arc;
    let mut u = Unstructured::new(&raw);
    let v = Uint::<U256, Arc<[u64; 4]>>::arbitrary(&mut u).unwrap();
    assert_canonical_uint(&v);
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    use triomphe::Arc as TriompheArc;
    let mut u = Unstructured::new(&raw);
    let v = Int::<U256, TriompheArc<[u64; 4]>>::arbitrary(&mut u).unwrap();
    assert_canonical_int(&v);
  }
}

#[test]
fn wrapped_size_hints_report_the_recursion_limit() {
  use std::boxed::Box;

  // `Box` guards its depth, and a depth of 100 is beyond the limit of `arbitrary`.
  macro_rules! check {
    ($t:ty) => {{
      assert!(<$t as Arbitrary<'_>>::try_size_hint(100).is_err());
      assert_eq!(<$t as Arbitrary<'_>>::size_hint(100), (0, None));
      let hint = <$t as Arbitrary<'_>>::size_hint(0);
      assert_eq!(<$t as Arbitrary<'_>>::try_size_hint(0).ok(), Some(hint));
      assert_eq!(hint, <Box<u8> as Arbitrary<'_>>::size_hint(0));
    }};
  }
  check!(Wrapping<Box<u8>>);
  check!(Saturating<Box<u8>>);
}

#[test]
fn a_type_recursive_through_wrapping_reports_the_recursion_limit() {
  use std::boxed::Box;

  // Only the size hint is asked for, so the field is never read.
  #[allow(dead_code)]
  enum Tree {
    Leaf,
    Node(Wrapping<Box<Tree>>),
  }

  impl<'a> Arbitrary<'a> for Tree {
    fn arbitrary(u: &mut Unstructured<'a>) -> ::arbitrary::Result<Self> {
      if bool::arbitrary(u)? {
        Arbitrary::arbitrary(u).map(Self::Node)
      } else {
        Ok(Self::Leaf)
      }
    }

    fn size_hint(depth: usize) -> (usize, Option<usize>) {
      Self::try_size_hint(depth).unwrap_or_default()
    }

    fn try_size_hint(depth: usize) -> Result<(usize, Option<usize>), MaxRecursionReached> {
      size_hint::try_recursion_guard(depth, <Wrapping<Box<Self>> as Arbitrary<'a>>::try_size_hint)
    }
  }

  assert!(<Tree as Arbitrary<'_>>::try_size_hint(0).is_err());
}
