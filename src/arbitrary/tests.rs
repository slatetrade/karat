//! Tests of the `arbitrary` impls: values read from bytes, the bytes they read against
//! `size_hint`, and short and empty data.

use std::{string::String, vec, vec::Vec};

use ::arbitrary::{Arbitrary, Unstructured};
use num_bigint::BigInt;
use typenum::{U0, U1};

use crate::{
  B8, B32, B160, B256, B520, B2048, Decimal, FixedByteSeq, FixedBytes, FixedHash, H1, H20, H160,
  H256, H520, HalfEven, Rounded, RoundingMode,
  layout::{InlineStorage, Layout, LayoutDigits, Storage},
  sample::{
    MODES,
    tests::{SAMPLES, SplitMix, big, check_bytes_values, check_values, for_each_type, samples},
  },
};

/// Bytes that take the longest path for `digits` digits, then bytes that stay unread: the
/// digit-wise branch, all the digits, the first `5` and the others `7`, the last of them zeroed,
/// and a minus sign, which only a signed storage reads.
fn longest(digits: u32) -> Vec<u8> {
  let several = digits >= 2;
  let mut bytes = vec![1];
  if several {
    push_choice(&mut bytes, digits - 1, digits);
  }
  bytes.push(4);
  bytes.extend(core::iter::repeat_n(7, digits as usize - 1));
  bytes.push(0);
  if several {
    push_choice(&mut bytes, 1, digits);
  }
  bytes.extend([1, 0xa5, 0x5a, 0xff]);
  bytes
}

/// Pushes the bytes that answer `answer` to a choice among `count` values: one byte, or for more
/// than 256 values two, the higher first, as `int_in_range` reads them.
fn push_choice(bytes: &mut Vec<u8>, answer: u32, count: u32) {
  if count > 256 {
    bytes.push((answer >> 8) as u8);
  }
  bytes.push(answer as u8);
}

/// The value that [`longest`] gives for `digits` digits.
fn longest_value(digits: u32, signed: bool) -> BigInt {
  let text = if digits >= 2 {
    let mut text = String::from("5");
    text.extend(core::iter::repeat_n('7', digits as usize - 2));
    text.push('0');
    text
  } else {
    String::from("4")
  };
  let magnitude: BigInt = text.parse().expect("digits");
  if signed { -magnitude } else { magnitude }
}

/// Reads a decimal from `bytes` and returns it with the number of bytes it read.
fn read<I, F, R>(bytes: &[u8]) -> (Decimal<I, F, R>, usize)
where
  R: Storage,
  (I, F): Layout<R>,
{
  let mut data = Unstructured::new(bytes);
  let value = <Decimal<I, F, R> as Arbitrary<'_>>::arbitrary(&mut data).expect("reading succeeds");
  (value, bytes.len() - data.len())
}

/// Checks the impl for `Decimal<I, F, R>`: the bounds of `size_hint`, which the shortest and the
/// longest paths read exactly; every prefix of the longest path and empty data; and values read
/// from random bytes, each within the bounds.
fn check_bytes<I, F, R>(
  name: &str,
  repr: fn(Decimal<I, F, R>) -> R,
  from_repr: fn(R) -> Option<Decimal<I, F, R>>,
) where
  R: InlineStorage,
  (I, F): Layout<R>,
{
  let digits = <(I, F) as LayoutDigits<R>>::DIGITS;
  // The number of digits and the number of zeros are each a choice among the digits: no byte for
  // one digit, one byte, and two for more than 256 digits.
  let choice_bytes = usize::from(digits >= 2) + usize::from(digits > 256);
  let (lower, upper) = <Decimal<I, F, R> as Arbitrary<'_>>::size_hint(0);
  let upper = upper.expect("an upper bound");
  assert_eq!(lower, 2, "{name}");
  assert_eq!(
    upper,
    digits as usize + 2 + 2 * choice_bytes + usize::from(R::SIGNED),
    "{name}"
  );

  let pattern = longest(digits);
  let (value, count) = read::<I, F, R>(&pattern);
  assert_eq!(
    count, upper,
    "{name}: the longest path reads the upper bound"
  );
  assert_eq!(big(repr(value)), longest_value(digits, R::SIGNED), "{name}");

  let (value, count) = read::<I, F, R>(&[0, 0, 0xff, 0xff]);
  assert_eq!(
    count, lower,
    "{name}: the edge value zero reads the lower bound"
  );
  assert_eq!(big(repr(value)), BigInt::ZERO, "{name}");

  for len in 0..=upper {
    let (value, count) = read::<I, F, R>(&pattern[..len]);
    assert_eq!(from_repr(repr(value)), Some(value), "{name}: {len} bytes");
    assert!(count <= len, "{name}: {len} bytes");
  }
  let (value, count) = read::<I, F, R>(&[]);
  assert_eq!((big(repr(value)), count), (BigInt::ZERO, 0), "{name}");

  // Enough bytes that every value reads all it needs.
  let draws = samples(digits);
  let mut source = SplitMix(0xa4b1_0001);
  let bytes: Vec<u8> = (0..draws * upper)
    .map(|_| source.next_u64() as u8)
    .collect();
  let mut data = Unstructured::new(&bytes);
  let values: Vec<Decimal<I, F, R>> = (0..draws)
    .map(|_| {
      let before = data.len();
      let value =
        <Decimal<I, F, R> as Arbitrary<'_>>::arbitrary(&mut data).expect("reading succeeds");
      let count = before - data.len();
      assert!(
        lower <= count && count <= upper,
        "{name}: {count} bytes for {value:?}"
      );
      value
    })
    .collect();
  check_values(name, &values, repr, from_repr);
}

macro_rules! check_type {
  ($t:ty) => {
    check_bytes(stringify!($t), <$t>::into_repr, <$t>::from_repr)
  };
}

#[test]
fn decimals_from_bytes() {
  for_each_type!(check_type);
}

/// With a single digit, the number of digits and the number of trailing zeros read no byte.
#[test]
fn single_digits_from_bytes() {
  for (bytes, signed, unsigned) in [
    (&[1, 4, 0, 1, 0xff][..], -4, 4),
    (&[1, 9, 2, 0, 0xff][..], 9, 9),
    (&[0, 3, 1, 0xff][..], -9, 9),
  ] {
    let (value, _) = read::<U1, U0, i8>(bytes);
    assert_eq!(value.into_repr(), signed, "{bytes:?}");
    let (value, _) = read::<U1, U0, u8>(bytes);
    assert_eq!(value.into_repr(), unsigned, "{bytes:?}");
  }
  check_size_of_single_digits::<i8>(4);
  check_size_of_single_digits::<u8>(3);
}

fn check_size_of_single_digits<R>(upper: usize)
where
  R: Storage,
  (U1, U0): Layout<R>,
{
  assert_eq!(
    <Decimal<U1, U0, R> as Arbitrary<'_>>::size_hint(0),
    (2, Some(upper))
  );
  let (_, count) = read::<U1, U0, R>(&longest(1));
  assert_eq!(count, upper);
}

#[test]
fn modes_from_bytes() {
  assert_eq!(<RoundingMode as Arbitrary<'_>>::size_hint(0), (1, Some(1)));
  for (index, &mode) in MODES.iter().enumerate() {
    let bytes = [index as u8, 0xff];
    let mut data = Unstructured::new(&bytes);
    assert_eq!(
      <RoundingMode as Arbitrary<'_>>::arbitrary(&mut data).unwrap(),
      mode
    );
    assert_eq!(data.len(), 1, "one byte for {mode:?}");
  }
  let mut empty = Unstructured::new(&[]);
  assert_eq!(
    <RoundingMode as Arbitrary<'_>>::arbitrary(&mut empty).unwrap(),
    RoundingMode::Down
  );
  let mut source = SplitMix(0xa4b1_0002);
  let bytes: Vec<u8> = (0..SAMPLES).map(|_| source.next_u64() as u8).collect();
  let mut data = Unstructured::new(&bytes);
  let modes: Vec<RoundingMode> = (0..SAMPLES)
    .map(|_| <RoundingMode as Arbitrary<'_>>::arbitrary(&mut data).unwrap())
    .collect();
  assert!(MODES.iter().all(|mode| modes.contains(mode)));
}

/// Checks `Arbitrary` for a `FixedBytes` / `FixedHash` type: exact `size_hint` `(lower, upper)`
/// achieved by shortest and longest paths, every prefix and empty slice produces canonical values,
/// and random bytes hit all structured boundaries within `[lower, upper]` bytes per draw.
#[inline(never)]
fn check_arbitrary_bytes<T>(name: &str)
where
  T: FixedByteSeq + for<'a> Arbitrary<'a>,
{
  let bits = T::BITS;
  let byte_len = T::BYTES;
  let (lower, upper) = T::size_hint(0);
  let upper = upper.expect("upper bound");

  if bits == 0 {
    assert_eq!((lower, upper), (0, 0), "{name}");
    let mut data = Unstructured::new(&[0xff]);
    let val = T::arbitrary(&mut data).unwrap();
    assert_eq!(val, T::zero(), "{name}");
    assert_eq!(data.len(), 1, "{name}: U0 reads 0 bytes");
    return;
  }

  assert_eq!(lower, 2, "{name}");

  // Shortest path: edge branch (`0`), edge kind `Zero` (`0`).
  let mut shortest = Unstructured::new(&[0, 0, 0xff, 0xff]);
  let val = T::arbitrary(&mut shortest).unwrap();
  assert_eq!(val, T::zero(), "{name}");
  assert_eq!(4 - shortest.len(), lower, "{name}: shortest path");

  // Longest path: `LeadingZeroBytes` (`0, 5, 0..0, payload`) for `byte_len >= 2`, or
  // `SingleBit` (`0, 2, 0`) for `byte_len == 1`.
  let mut longest_input = if byte_len >= 2 {
    let mut v = vec![0u8, 5u8];
    if byte_len - 1 > 256 {
      v.push(0);
    }
    if byte_len > 2 {
      v.push(0);
    }
    v.extend(core::iter::repeat_n(0x42u8, byte_len - 1));
    v
  } else if bits >= 2 {
    vec![0u8, 2u8, 0u8]
  } else {
    vec![0u8, 0u8]
  };
  longest_input.extend([0xaa, 0xbb, 0xcc]);
  let mut u_long = Unstructured::new(&longest_input);
  let _ = T::arbitrary(&mut u_long).unwrap();
  assert_eq!(
    longest_input.len() - u_long.len(),
    upper,
    "{name}: longest path reads exact upper bound"
  );

  // Every prefix (including empty `&[]`) yields a canonical value.
  let mut buf = vec![0u8; byte_len];
  for len in 0..=upper.min(64) {
    let mut u = Unstructured::new(&longest_input[..len]);
    let val = T::arbitrary(&mut u).unwrap();
    val.copy_be_bytes_to(&mut buf);
    assert_eq!(T::try_from_slice(&buf).as_ref(), Ok(&val), "{name}: {len}");
  }

  // Random bytes draw values within `[lower, upper]` bytes and cover all boundaries.
  let mut rng = SplitMix(0xa4b1_f100 ^ u64::from(bits));
  let raw: Vec<u8> = (0..SAMPLES * upper).map(|_| rng.next_u64() as u8).collect();
  let mut data = Unstructured::new(&raw);
  let values: Vec<T> = (0..SAMPLES)
    .map(|_| {
      let before = data.len();
      let val = T::arbitrary(&mut data).unwrap();
      let used = before - data.len();
      assert!(
        lower <= used && used <= upper,
        "{name}: used {used} outside {lower}..={upper}"
      );
      val
    })
    .collect();
  check_bytes_values(name, &values);
}

#[test]
fn fixed_bytes_and_fixed_hash_from_arbitrary_bytes() {
  use typenum::{U7, U12};

  check_arbitrary_bytes::<FixedBytes<U0>>("FixedBytes<U0>");
  check_arbitrary_bytes::<FixedHash<U0>>("FixedHash<U0>");
  check_arbitrary_bytes::<FixedBytes<U1>>("FixedBytes<U1>");
  check_arbitrary_bytes::<H1>("H1");
  check_arbitrary_bytes::<FixedBytes<U7>>("FixedBytes<U7>");
  check_arbitrary_bytes::<B8>("B8");
  check_arbitrary_bytes::<FixedBytes<U12>>("FixedBytes<U12>");
  check_arbitrary_bytes::<H20>("H20");
  check_arbitrary_bytes::<B32>("B32");
  check_arbitrary_bytes::<B160>("B160");
  check_arbitrary_bytes::<H160>("H160");
  check_arbitrary_bytes::<B256>("B256");
  check_arbitrary_bytes::<H256>("H256");
  check_arbitrary_bytes::<B520>("B520");
  check_arbitrary_bytes::<H520>("H520");
  check_arbitrary_bytes::<B2048>("B2048");
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn fixed_bytes_and_hash_heap_arbitrary() {
  use std::{boxed::Box, rc::Rc};

  use typenum::U256;

  use crate::{BytesRepr, FitsBytes, web3::BoxedBloom};

  fn check_heap<B: FitsBytes<R>, R: BytesRepr>(name: &str) {
    check_arbitrary_bytes::<FixedBytes<B, R>>(name);
    check_arbitrary_bytes::<FixedHash<B, R>>(name);
  }

  check_arbitrary_bytes::<BoxedBloom>("BoxedBloom");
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

#[test]
fn rounded_size_hints_report_the_recursion_limit() {
  use std::boxed::Box;

  type R = Rounded<Box<u8>, HalfEven>;
  // `Box` guards its depth, and a depth of 100 is beyond the limit of `arbitrary`.
  assert!(<R as Arbitrary<'_>>::try_size_hint(100).is_err());
  assert_eq!(<R as Arbitrary<'_>>::size_hint(100), (0, None));
  let hint = <R as Arbitrary<'_>>::size_hint(0);
  assert_eq!(<R as Arbitrary<'_>>::try_size_hint(0).ok(), Some(hint));
  assert_eq!(hint, <Box<u8> as Arbitrary<'_>>::size_hint(0));
}
