use core::{
  fmt::Debug,
  hash::{Hash, Hasher},
  mem::align_of,
};
use std::{format, vec, vec::Vec};

use rkyv::{
  Archive, Serialize,
  api::low::{self, LowSerializer},
  rancor::Failure,
  ser::{allocator::SubAllocator, writer::Buffer},
};
use typenum::{U0, U1, U2, U7, U9, U12, U16, U18, U19, U28, U38, U64, U76, U96, U101, U256};

use super::{ArchiveError, ArchiveValue, ArchivedValue};
use crate::{
  Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt,
  NonZeroUint, Rounded, RoundingMode, Saturating, Scaled, Uint, VariableScale, Wrapping,
  bigint::{MODES, tier},
};

mod patterns;
mod storage;

type Price = Decimal<U2, U2, i16>;

trait Field:
  ArchiveValue
  + Archive<Archived = ArchivedValue<Self>>
  + for<'a> Serialize<LowSerializer<Buffer<'a>, SubAllocator<'static>, Failure>>
{
}
impl<T> Field for T where
  T: ArchiveValue
    + Archive<Archived = ArchivedValue<T>>
    + for<'a> Serialize<LowSerializer<Buffer<'a>, SubAllocator<'static>, Failure>>
{
}

fn encode<T: Field>(value: &T) -> Vec<u8> {
  let mut bytes = vec![0xa5; size_of::<ArchivedValue<T>>()];
  let out = low::to_bytes_in_with_alloc::<_, _, Failure>(
    value,
    Buffer::from(bytes.as_mut_slice()),
    SubAllocator::empty(),
  )
  .unwrap();
  assert_eq!(out.len(), size_of::<ArchivedValue<T>>());
  bytes
}

fn access<T: ArchiveValue>(bytes: &[u8]) -> &ArchivedValue<T> {
  assert_eq!(align_of::<ArchivedValue<T>>(), 1);
  assert_eq!(size_of::<ArchivedValue<T>>(), bytes.len());
  low::access::<ArchivedValue<T>, Failure>(bytes).unwrap()
}

fn round_trip<T: Field + Debug + Eq>(value: T, expected: &[u8]) {
  let bytes = encode(&value);
  assert_eq!(bytes, expected);
  let raw = access::<T>(&bytes);
  assert_eq!(raw.as_bytes(), expected);
  assert_eq!(*raw, value);
  let view = raw.checked().unwrap();
  assert_eq!(view.as_bytes(), expected);
  assert_eq!(view, value);
  assert_eq!(view.try_to_native().unwrap(), value);
  assert_eq!(low::deserialize::<T, Failure>(raw).unwrap(), value);
  assert_eq!(low::from_bytes::<T, Failure>(&bytes).unwrap(), value);
}

#[test]
fn golden_bytes() {
  round_trip(Uint::<U12>::new(0xabc), &[0xbc, 0x0a]);
  round_trip(FixedBits::from_uint(Uint::<U12>::new(0xabc)), &[0xbc, 0x0a]);
  round_trip(
    FixedBytes::<U12>::try_from_slice(&[0xa, 0xbc]).unwrap(),
    &[0xa, 0xbc],
  );
  round_trip(
    FixedHash::<U12>::try_from_slice(&[0xa, 0xbc]).unwrap(),
    &[0xa, 0xbc],
  );
  round_trip(Wrapping(Int::<U9>::new(-129)), &[0x7f, 0xff]);
  round_trip(Saturating(NonZeroInt::<U1>::MIN), &[0xff]);
  let price = Price::from_repr(-123).unwrap();
  round_trip(price, &[0x85, 0xff]);
  let scaled = Scaled::new(price, 513);
  round_trip(Rounded::<_, HalfEven>::new(scaled), &[0x85, 0xff, 1, 2]);
  let dyn_val = DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap();
  let dyn_expected = [0xc7, 0xcf, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00];
  round_trip(dyn_val, &dyn_expected);
  let dyn_checked = access::<DynamicDecimal<U9, i32>>(&dyn_expected)
    .checked()
    .unwrap();
  assert_eq!(dyn_checked.scale(), 2);
  assert_eq!(
    dyn_checked.try_to_native().unwrap().into_parts(),
    (-12_345, 2)
  );
  let dyn_zero = DynamicDecimal::<U9, i32>::from_parts(0, -3).unwrap();
  let dyn_zero_expected = [0x00, 0x00, 0x00, 0x00, 0xfd, 0xff, 0xff, 0xff];
  round_trip(dyn_zero, &dyn_zero_expected);
  let dyn_zero_checked = access::<DynamicDecimal<U9, i32>>(&dyn_zero_expected)
    .checked()
    .unwrap();
  assert_eq!(dyn_zero_checked.scale(), -3);
  assert_eq!(
    dyn_zero_checked.try_to_native().unwrap().into_parts(),
    (0, -3)
  );
  for (tag, value) in MODES.into_iter().enumerate() {
    round_trip(value, &[tag as u8]);
  }
}

#[test]
fn error_kinds_and_lengths() {
  use super::Codec;
  use crate::layout::Token;

  for error in [
    ArchiveError::Length,
    ArchiveError::HighBits,
    ArchiveError::Zero,
    ArchiveError::Coefficient,
    ArchiveError::Mode,
  ] {
    assert_eq!(error.is_length(), error == ArchiveError::Length);
    assert_eq!(error.is_high_bits(), error == ArchiveError::HighBits);
    assert_eq!(error.is_zero(), error == ArchiveError::Zero);
    assert_eq!(error.is_coefficient(), error == ArchiveError::Coefficient);
    assert_eq!(error.is_mode(), error == ArchiveError::Mode);
  }
  fn wrong<T: Codec>() {
    for bytes in [&[][..], &[0; 5]] {
      assert_eq!(
        T::validate_field(bytes, Token::new()),
        Err(ArchiveError::Length)
      );
    }
  }
  wrong::<Uint<U7>>();
  wrong::<FixedBytes<U12>>();
  wrong::<Price>();
  wrong::<Scaled<Price>>();
  wrong::<DynamicDecimal<U9, i32>>();
  wrong::<crate::bf16>();
  wrong::<RoundingMode>();
}

// Record both the boundaries and the kinds of writes. Hashing a byte slice and a u64
// can look identical to a hasher which only collects the byte stream.
#[derive(Default)]
struct Calls(Vec<(u8, Vec<u8>)>);

impl Hasher for Calls {
  fn finish(&self) -> u64 {
    0
  }

  fn write(&mut self, bytes: &[u8]) {
    self.0.push((0, bytes.to_vec()));
  }

  fn write_u64(&mut self, word: u64) {
    self.0.push((1, word.to_le_bytes().to_vec()));
  }

  fn write_usize(&mut self, n: usize) {
    self.0.push((2, n.to_le_bytes().to_vec()));
  }
}

fn trace(value: &impl Hash) -> Vec<(u8, Vec<u8>)> {
  let mut calls = Calls::default();
  value.hash(&mut calls);
  calls.0
}

fn same<T: Field + Eq + Hash + Debug + core::fmt::Display>(value: T) {
  let bytes = encode(&value);
  let raw = access::<T>(&bytes);
  let checked = raw.checked().unwrap();
  assert_eq!(trace(&checked), trace(&value));
  assert_eq!(format!("{checked:>17}"), format!("{value:>17}"));
  assert_eq!(format!("{raw:?}"), format!("{value:?}"));
  assert_eq!(format!("{checked:?}"), format!("{value:?}"));
  round_trip(value, &bytes);
}

#[test]
fn native_hash_and_format() {
  same(Uint::<U0>::ZERO);
  same(Int::<U0>::ZERO);
  same(NonZeroUint::<U101>::MAX);
  same(NonZeroInt::<U101>::MIN);
  same(Uint::<U101>::MAX);
  same(Int::<U9>::MIN);
  same(Wrapping(Uint::<U101>::MAX));
  same(Saturating(Int::<U101>::MIN));
  same(FixedBits::from_uint(Uint::<U101>::MAX));
  same(FixedBytes::<U101>::try_from_slice(&[13; 13]).unwrap());
  same(FixedHash::<U101>::try_from_slice(&[13; 13]).unwrap());
  same(RoundingMode::Ceiling);
  same(Decimal::<U2, U2, crate::i256>::MIN);
  same(Scaled::new(Price::MAX, 0));
  same(Rounded::<_, HalfEven>::new(Scaled::new(Price::MIN, 5)));
  let a = encode(&Scaled::new(Price::MIN, 5));
  let b = encode(&Scaled::new(Price::MIN, 2));
  let x = access::<Scaled<Price>>(&a).checked().unwrap();
  let y = access::<Scaled<Price>>(&b).checked().unwrap();
  assert_eq!(x, y);
  assert_eq!(trace(&x), trace(&y));

  // `DynamicDecimal`: archive equality, ordering, hash, display, debug, and `scale()`.
  same(DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap());
  same(DynamicDecimal::<U18, i64>::parse("12e3").unwrap());
  same(DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-99999999999999999999.0001").unwrap());
  same(DynamicDecimal::<U76, Int<U256, [u64; 4]>>::parse("1.2345678901234567890").unwrap());
  same(DynamicDecimal::<U19, u64>::from_parts(12_345, -3).unwrap());
  let d15 = DynamicDecimal::<U9, i32>::from_parts(15, 1).unwrap();
  let d150 = DynamicDecimal::<U9, i32>::from_parts(150, 2).unwrap();
  let b15 = encode(&d15);
  let b150 = encode(&d150);
  assert_ne!(b15, b150);
  let c15 = access::<DynamicDecimal<U9, i32>>(&b15).checked().unwrap();
  let c150 = access::<DynamicDecimal<U9, i32>>(&b150).checked().unwrap();
  assert_eq!(c15, c150);
  assert_eq!(c15.cmp(&c150), core::cmp::Ordering::Equal);
  assert_eq!(c15.scale(), 1);
  assert_eq!(c150.scale(), 2);
  assert_eq!(trace(&c15), trace(&c150));
  assert_eq!(trace(&c15), trace(&d15));
  assert_eq!(trace(&c150), trace(&d150));
  assert_eq!(c15.try_to_native().unwrap().into_parts(), (15, 1));
  assert_eq!(c150.try_to_native().unwrap().into_parts(), (150, 2));

  // Zero at distinct scales compares equal and hashes identically while preserving scale.
  let z0 = encode(&DynamicDecimal::<U9, i32>::from_parts(0, 0).unwrap());
  let z5 = encode(&DynamicDecimal::<U9, i32>::from_parts(0, 5).unwrap());
  let zm = encode(&DynamicDecimal::<U9, i32>::from_parts(0, i32::MIN).unwrap());
  let cz0 = access::<DynamicDecimal<U9, i32>>(&z0).checked().unwrap();
  let cz5 = access::<DynamicDecimal<U9, i32>>(&z5).checked().unwrap();
  let czm = access::<DynamicDecimal<U9, i32>>(&zm).checked().unwrap();
  assert_eq!(cz0, cz5);
  assert_eq!(cz5, czm);
  assert_eq!(trace(&cz0), trace(&cz5));
  assert_eq!(trace(&cz5), trace(&czm));
  assert_eq!(czm.scale(), i32::MIN);
}

#[test]
fn order_across_byte_boundaries() {
  fn pairs<T: Field<Order = core::cmp::Ordering> + Ord + Debug>(values: &[T]) {
    for a in values {
      let left = encode(a);
      let x = access::<T>(&left);
      for b in values {
        let right = encode(b);
        let y = access::<T>(&right);
        let expected = a.cmp(b);
        assert_eq!(x.partial_cmp(y), Some(expected));
        assert_eq!(x.partial_cmp(b), Some(expected));
        assert_eq!(x.checked().unwrap().cmp(&y.checked().unwrap()), expected);
        assert_eq!(x == y, expected.is_eq());
      }
    }
  }
  pairs(&[-256, -129, -128, -1, 0, 1, 127, 128, 255].map(Int::<U9>::new));
  pairs(&[0, 1, 255, 256, 511].map(Uint::<U9>::new));
  pairs(&[Price::MIN, Price::ZERO, Price::MAX]);
  pairs(&[NonZeroInt::<U9>::MIN, NonZeroInt::<U9>::MAX]);
  pairs(&[
    FixedBits::from_uint(Uint::<U9>::new(255)),
    FixedBits::from_uint(Uint::<U9>::new(256)),
  ]);
  pairs(&[Wrapping(Int::<U9>::MIN), Wrapping(Int::<U9>::MAX)]);
  pairs(&[
    FixedHash::<U16>::from_be_bytes([0, 255]),
    FixedHash::<U16>::from_be_bytes([1, 0]),
  ]);
  pairs(&[
    FixedBytes::<U16>::from_be_bytes([0, 255]),
    FixedBytes::<U16>::from_be_bytes([1, 0]),
  ]);
  pairs(&[
    DynamicDecimal::<U9, i32>::from_parts(-999_999_999, i32::MIN).unwrap(),
    DynamicDecimal::<U9, i32>::parse("-10.00").unwrap(),
    DynamicDecimal::<U9, i32>::parse("-1.5").unwrap(),
    DynamicDecimal::<U9, i32>::parse("-1.50").unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(0, -3).unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(0, 5).unwrap(),
    DynamicDecimal::<U9, i32>::parse("1.5").unwrap(),
    DynamicDecimal::<U9, i32>::parse("1.50").unwrap(),
    DynamicDecimal::<U9, i32>::parse("12e3").unwrap(),
    DynamicDecimal::<U9, i32>::from_parts(999_999_999, i32::MAX).unwrap(),
  ]);
}

#[cfg(feature = "borsh")]
#[test]
fn borsh_and_scale_bytes() {
  fn agrees<T: Field + ::borsh::BorshSerialize>(value: &T) {
    assert_eq!(encode(value), ::borsh::to_vec(value).unwrap());
  }
  macro_rules! compare {
    ($($value:expr),+ $(,)?) => {$({
      let value = $value;
      agrees(&value);
      #[cfg(feature = "parity-scale-codec")]
      assert_eq!(encode(&value), parity_scale_codec::Encode::encode(&value));
    })+};
  }
  compare!(
    Uint::<U0>::ZERO,
    Int::<U9>::MIN,
    Uint::<U101, [u64; 4]>::MAX,
    NonZeroUint::<U9>::MAX,
    NonZeroInt::<U9>::MIN,
    FixedBits::from_uint(Uint::<U12>::new(0xabc)),
    FixedBytes::<U16>::from_be_bytes([0x12, 0x34]),
    FixedHash::<U16>::from_be_bytes([0xab, 0xcd]),
    Price::MIN,
    Decimal::<U2, U2, crate::i256>::MIN,
    Decimal::<U2, U2, crate::u256>::MAX,
    Scaled::new(Price::MAX, u16::MAX),
    Rounded::<_, HalfEven>::new(Price::ZERO),
    Wrapping(Uint::<U7>::MAX),
    Saturating(Int::<U9>::MIN),
    DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap(),
    DynamicDecimal::<U18, i64>::from_parts(0, i32::MIN).unwrap(),
    DynamicDecimal::<U38, i128>::parse("12345678901234567890.001").unwrap(),
    DynamicDecimal::<U28, Int<U96, [u32; 3]>>::parse("-123.450").unwrap(),
    DynamicDecimal::<U76, Int<U256, [u64; 4]>>::parse("9876543210.123").unwrap(),
    DynamicDecimal::<U19, u64>::from_parts(12_345, -3).unwrap(),
  );
  for value in MODES {
    compare!(value);
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type Wide = Int<U101, std::boxed::Box<[u16; 7]>>;
    type Shared = Decimal<U2, U2, Int<U256, std::rc::Rc<[u64; 4]>>>;
    type DynBox = DynamicDecimal<U76, Int<U256, std::boxed::Box<[u64; 4]>>>;
    compare!(
      low::from_bytes::<Wide, Failure>(&[0xff; 13]).unwrap(),
      low::from_bytes::<Shared, Failure>(&[0xff; 32]).unwrap(),
      DynBox::parse("-42.50").unwrap(),
    );
  }
}
