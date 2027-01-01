//! Public bounds and the distinction between structural and numeric validation.

#![cfg(feature = "rkyv")]

use core::{cmp::Ordering, mem::align_of};
use karat::{
  ArchiveError, ArchivedValue, CheckedValue, Decimal, DynamicDecimal, FixedBits, FixedBytes,
  FixedHash, Float, HalfEven, Int, NonZeroInt, NonZeroUint, Rounded, RoundingMode, Saturating,
  Scaled, Uint, Wrapping, X87,
  traits::{ArchiveValue, VariableScale},
  typenum::{U0, U1, U2, U7, U9, U12, U15, U18, U28, U64, U76, U96, U101, U256},
};
use rkyv::{
  Archive, Archived, Deserialize, Serialize,
  api::low::{self, LowSerializer},
  rancor::Failure,
  ser::{allocator::SubAllocator, writer::Buffer},
};

type Price = Decimal<U2, U2, i16>;

fn read<T: ArchiveValue>(bytes: &[u8]) -> &ArchivedValue<T> {
  let raw = low::access::<ArchivedValue<T>, Failure>(bytes).unwrap();
  assert_eq!(align_of::<ArchivedValue<T>>(), 1);
  assert_eq!(size_of::<ArchivedValue<T>>(), bytes.len());
  assert_eq!(raw.as_bytes(), bytes);
  raw
}

fn write<'a, T>(value: &T, storage: &'a mut [u8]) -> Buffer<'a>
where
  T: Serialize<LowSerializer<Buffer<'a>, SubAllocator<'static>, Failure>>,
{
  low::to_bytes_in_with_alloc::<_, _, Failure>(value, Buffer::from(storage), SubAllocator::empty())
    .unwrap()
}

#[test]
fn archive_public_bounds() {
  fn check<B, R>(value: Uint<B, R>, storage: &mut [u8])
  where
    Uint<B, R>: ArchiveValue,
  {
    let output = write(&value, storage);
    let raw: &Archived<Uint<B, R>> = read::<Uint<B, R>>(&output);
    let view: CheckedValue<'_, Uint<B, R>> = raw.checked().unwrap();
    assert!(view == value && *raw == value);
    let copy = low::from_bytes::<Uint<B, R>, Failure>(&output).unwrap();
    assert!(view == copy);
  }

  check(Uint::<U7>::MAX, &mut [0; 1]);
  check(Uint::<U101, [u32; 4]>::MAX, &mut [0; 13]);

  fn compare<T: ArchiveValue<Order = Ordering> + Ord>(a: &[u8], b: &[u8]) -> Ordering {
    read::<T>(a)
      .checked()
      .unwrap()
      .cmp(&read::<T>(b).checked().unwrap())
  }
  assert_eq!(compare::<Int<U7>>(&[0xff], &[0]), Ordering::Less);

  fn decimal<I, F, R>(bytes: &[u8]) -> Result<Decimal<I, F, R>, Failure>
  where
    Decimal<I, F, R>: ArchiveValue,
  {
    low::from_bytes(bytes)
  }
  assert_eq!(
    decimal::<U2, U2, i16>(&[0x85, 0xff]).unwrap(),
    Price::from_repr(-123).unwrap()
  );

  fn wrappers<T: ArchiveValue, P>() {
    fn accepts<V, O>()
    where
      V: ArchiveValue<Order = O> + Archive<Archived = ArchivedValue<V>>,
      O: Into<Option<Ordering>>,
    {
    }
    accepts::<Wrapping<T>, T::Order>();
    accepts::<Saturating<T>, T::Order>();
    accepts::<Rounded<T, P>, T::Order>();
  }
  enum Policy {}
  let _: <RoundingMode as ArchiveValue>::Order = Ordering::Equal;
  let _: <karat::bf16 as ArchiveValue>::Order = None::<Ordering>;
  wrappers::<Price, Policy>();
  wrappers::<RoundingMode, Policy>();
  wrappers::<karat::bf16, Policy>();
}

#[test]
fn archive_preserves_native_parse_inference() {
  let price = Price::from_repr(-123).unwrap();
  let text = "-1.23";
  assert!(price == text.parse().unwrap());
  assert!(price < "0".parse().unwrap());
  assert_eq!(Scaled::new(price, 4), text.parse().unwrap());
}

#[test]
fn archive_checked_price_in_parent() {
  #[derive(Archive, Serialize, Deserialize, Debug, PartialEq, PartialOrd)]
  #[rkyv(compare(PartialEq, PartialOrd), derive(Debug))]
  struct Event {
    kind: u8,
    price: Price,
    quantity: NonZeroUint<U7>,
  }

  let event = Event {
    kind: 9,
    price: Price::from_repr(-123).unwrap(),
    quantity: NonZeroUint::<U7>::MAX,
  };
  let mut storage = [0; 4];
  let mut bytes = write(&event, &mut storage);
  assert_eq!(&*bytes, &[9, 0x85, 0xff, 127]);
  let raw = low::access::<ArchivedEvent, Failure>(&bytes).unwrap();
  assert_eq!(event, *raw);
  assert_eq!(raw.partial_cmp(&event), Some(Ordering::Equal));
  let higher = Event {
    price: Price::ZERO,
    ..event
  };
  assert_eq!(higher.partial_cmp(raw), Some(Ordering::Greater));
  assert_eq!(raw.partial_cmp(&higher), Some(Ordering::Less));
  assert!(raw.price.checked().unwrap() < Price::ZERO);
  assert_eq!(low::from_bytes::<Event, Failure>(&bytes).unwrap(), event);

  bytes[1..3].copy_from_slice(&10_000i16.to_le_bytes());
  let bad = low::access::<ArchivedEvent, Failure>(&bytes).unwrap();
  assert_eq!(bad.price.checked().unwrap_err(), ArchiveError::Coefficient);
  assert_eq!(bad.price.try_to_native(), Err(ArchiveError::Coefficient));
  assert_eq!(bad.partial_cmp(&event), None);
  assert_ne!(*bad, event);
  assert!(low::from_bytes::<Event, Failure>(&bytes).is_err());
  bytes[1..].fill(0);
  assert!(
    low::access::<ArchivedEvent, Failure>(&bytes)
      .unwrap()
      .price
      .checked()
      .is_ok()
  );
  assert!(low::from_bytes::<Event, Failure>(&bytes).is_err());
}

#[test]
fn archive_every_pattern_is_readable() {
  fn invalid<T: ArchiveValue>(bytes: &[u8], error: ArchiveError) {
    let a = read::<T>(bytes);
    let b = read::<T>(bytes);
    assert_eq!(a.checked().unwrap_err(), error);
    assert_eq!(a.try_to_native().err(), Some(error));
    assert!(low::deserialize::<T, Failure>(a).is_err());
    assert_ne!(a, b);
    assert_eq!(format!("{a:?}"), "<invalid karat value>");
  }
  invalid::<Uint<U7>>(&[128], ArchiveError::HighBits);
  invalid::<Int<U7>>(&[0x40], ArchiveError::HighBits);
  invalid::<Int<U7>>(&[0xbf], ArchiveError::HighBits);
  invalid::<NonZeroUint<U0>>(&[], ArchiveError::Zero);
  invalid::<NonZeroInt<U0>>(&[], ArchiveError::Zero);
  invalid::<NonZeroInt<U1>>(&[0], ArchiveError::Zero);
  invalid::<FixedBits<U7>>(&[0x80], ArchiveError::HighBits);
  invalid::<FixedBytes<U12>>(&[16, 0], ArchiveError::HighBits);
  invalid::<FixedHash<U12>>(&[16, 0], ArchiveError::HighBits);
  invalid::<Price>(&[0, 128], ArchiveError::Coefficient);
  invalid::<Rounded<Scaled<Price>, HalfEven>>(&[0, 128, 0, 0], ArchiveError::Coefficient);
  invalid::<Wrapping<Saturating<Uint<U7>>>>(&[0xff], ArchiveError::HighBits);
  invalid::<karat::f4e2m1>(&[16], ArchiveError::HighBits);
  invalid::<RoundingMode>(&[8], ArchiveError::Mode);
  let malformed = read::<Uint<U7>>(&[0xff]);
  let zero = Uint::<U7>::ZERO;
  let valid = read::<Uint<U7>>(&[0]);
  assert_eq!(malformed.partial_cmp(&zero), None);
  assert_eq!(valid.partial_cmp(malformed), None);
  assert_eq!(malformed.partial_cmp(valid), None);
}

#[test]
fn archive_offsets_truncation_and_empty_arrays() {
  let empty = read::<Int<U0, [u128; 4]>>(&[]);
  assert_eq!(empty.try_to_native().unwrap(), Int::<U0, [u128; 4]>::ZERO);
  assert_eq!(write(&[Uint::<U0>::ZERO; 3], &mut []).len(), 0);
  assert!(low::access::<[Archived<Uint<U0>>; 3], Failure>(&[]).is_ok());
  type Id = FixedBytes<U101, [u128; 1]>;
  let expected = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
  let id = Id::try_from_slice(&expected).unwrap();
  let mut data = [0x99; 28];
  for off in 0..16 {
    let bytes = write(&id, &mut data[off..]);
    assert_eq!(&*bytes, &expected);
    assert_eq!(read::<Id>(&bytes).checked().unwrap(), id);
  }
  for end in 0..expected.len() {
    assert!(low::access::<Archived<Id>, Failure>(&expected[..end]).is_err());
    assert!(
      low::to_bytes_in_with_alloc::<_, _, Failure>(
        &id,
        Buffer::from(&mut data[..end]),
        SubAllocator::empty()
      )
      .is_err()
    );
  }
  assert_eq!(
    low::access::<Archived<Id>, Failure>(&data)
      .unwrap()
      .as_bytes(),
    &expected
  );
  assert_eq!(
    low::access::<Archived<Uint<U7>>, Failure>(&[3, 4])
      .unwrap()
      .as_bytes(),
    &[4]
  );
  let mut field = [0x80];
  let seal = low::access_mut::<Archived<Uint<U7>>, Failure>(&mut field).unwrap();
  assert!(seal.checked().is_err());
}

#[test]
fn archive_native_and_borrowed_order() {
  let neg = read::<Int<U9>>(&[0x7f, 0xff]);
  let pos = read::<Int<U9>>(&[0x80, 0]);
  let minus = Int::<U9>::new(-129);
  assert_eq!(*neg, minus);
  assert!(pos.checked().unwrap() > minus);
  assert!(*pos > minus);
  assert!(neg < pos);
  assert_eq!(
    neg.checked().unwrap().cmp(&pos.checked().unwrap()),
    Ordering::Less
  );
  assert_eq!(format!("{}", neg.checked().unwrap()), "-129");
  let a = read::<Scaled<Price>>(&[0x85, 0xff, 4, 0])
    .checked()
    .unwrap();
  let b = read::<Scaled<Price>>(&[0x85, 0xff, 2, 0])
    .checked()
    .unwrap();
  assert_eq!(a.cmp(&b), Ordering::Equal);
  assert_eq!(a.scale(), 4);
  assert_eq!(format!("{a}"), "-1.2300");
  assert_eq!(format!("{b}"), "-1.23");
  let raw = read::<RoundingMode>(&[7]);
  let mode = raw.checked().unwrap();
  assert_eq!(*raw, RoundingMode::Up05);
  assert_eq!(mode, RoundingMode::Up05);
  assert_eq!(format!("{mode}"), "up05");
  let bits = read::<FixedBits<U12>>(&[0xbc, 0x0a]).checked().unwrap();
  assert_eq!(format!("{bits}"), "0x0abc");
  assert_eq!(
    format!("{:?}", read::<FixedHash<U12>>(&[0x0a, 0xbc])),
    "0x0abc"
  );
}

#[test]
fn archive_float_with_spare_limbs() {
  use karat::{Ieee, typenum::U8};

  type Wide = Float<U8, U7, Ieee, [u32; 8]>;
  let raw = read::<Wide>(&[0xc0, 0x3f]);
  let two = read::<Wide>(&[0, 0x40]);
  let value = raw.checked().unwrap();
  assert!(raw < two);
  assert!(value > Wide::ONE);
  assert_eq!(format!("{value}"), "1.5");
  assert_eq!(format!("{raw:?}"), "1.5");
  let native: Wide = value.try_to_native().unwrap();
  assert_eq!(native.to_bits(), [0x3fc0, 0, 0, 0, 0, 0, 0, 0]);
  assert_eq!(&*write(&native, &mut [0; 2]), &[0xc0, 0x3f]);
}

#[test]
fn archive_float_encodings_survive() {
  type Half = Float<karat::typenum::U5, karat::typenum::U10>;
  let nan = read::<Half>(&[1, 0x7e]);
  let value = nan.try_to_native().unwrap();
  assert_eq!(value.to_bits(), 0x7e01);
  assert_eq!(&*write(&value, &mut [0; 2]), &[1, 0x7e]);
  assert_ne!(*nan, value);
  assert_eq!(nan.partial_cmp(&value), None);
  assert_eq!(format!("{nan:?}"), format!("{value:?}"));
  assert_eq!(format!("{}", nan.checked().unwrap()), format!("{value}"));
  let positive = read::<Half>(&[0, 0]);
  let negative = read::<Half>(&[0, 128]);
  assert_eq!(positive, negative);
  assert_eq!(negative.try_to_native().unwrap().to_bits(), 0x8000);
  type Extended = Float<U15, U64, X87, [u8; 10]>;
  let pseudo = [1, 0, 0, 0, 0, 0, 0, 128, 0, 0];
  let normal = [1, 0, 0, 0, 0, 0, 0, 128, 1, 0];
  assert_eq!(read::<Extended>(&pseudo), read::<Extended>(&normal));
  assert_eq!(
    read::<Extended>(&pseudo).try_to_native().unwrap().to_bits(),
    pseudo
  );
  let unsupported = [1, 0, 0, 0, 0, 0, 0, 0, 1, 0];
  let raw = read::<Extended>(&unsupported);
  assert_eq!(raw.try_to_native().unwrap().to_bits(), unsupported);
  assert_eq!(raw.partial_cmp(raw), None);
}

#[test]
fn archive_owned_results() {
  const fn twice<T>(view: CheckedValue<'_, T>) -> [CheckedValue<'_, T>; 2] {
    [view, view]
  }

  let bytes = [3; 13];
  let inline = low::from_bytes::<Uint<U101>, Failure>(&bytes).unwrap();
  assert_eq!(&*write(&inline, &mut [0; 13]), &bytes);
  for view in twice(read::<Uint<U101>>(&bytes).checked().unwrap()) {
    assert!(core::ptr::eq(view.as_bytes(), &bytes[..]));
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use karat::typenum::{U4, U192};
    type Shared = Uint<U101, std::rc::Rc<[u64; 2]>>;
    let value = low::from_bytes::<Shared, Failure>(&bytes).unwrap();
    assert_eq!(&*write(&value, &mut [0; 13]), &bytes);
    for view in twice(read::<Shared>(&bytes).checked().unwrap()) {
      assert_eq!(view, value);
    }
    type Heap = Decimal<U4, U2, Int<U192, Box<[u64; 3]>>>;
    let mut field = [0xff; 24];
    field[0] = 0x85;
    let price = low::from_bytes::<Heap, Failure>(&field).unwrap();
    assert_eq!(format!("{price}"), "-1.23");
    let stored = rkyv::to_bytes::<Failure>(&price).unwrap();
    assert_eq!(stored.as_slice(), &field);
    assert_eq!(rkyv::from_bytes::<Heap, Failure>(&stored).unwrap(), price);
    assert!(rkyv::from_bytes::<Heap, Failure>(&[0x7f; 24]).is_err());
  }
}

#[test]
fn archive_parent_alignment() {
  #[derive(Archive, Serialize, Deserialize)]
  struct Record {
    sequence: u64,
    values: [Uint<U9>; 2],
  }

  let value = Record {
    sequence: 7,
    values: [Uint::<U9>::MAX, Uint::<U9>::ZERO],
  };
  let mut aligned = rkyv::util::Align([0; 32]);
  let bytes = write(&value, &mut aligned.0);
  assert_eq!(&bytes[8..12], &[0xff, 1, 0, 0]);
  assert!(low::access::<ArchivedRecord, Failure>(&bytes).is_ok());
  let mut other = rkyv::util::Align([0; 33]);
  let odd = &mut other.0[1..=bytes.len()];
  odd.copy_from_slice(&bytes);
  assert_eq!(
    low::access::<ArchivedRecord, Failure>(odd).is_ok(),
    align_of::<ArchivedRecord>() == 1
  );
}

#[test]
fn archive_leaf_bytes_at_odd_addresses() {
  fn check<T>(value: T, expected: &[u8])
  where
    T: ArchiveValue + Eq + core::fmt::Debug,
    T: for<'a> Serialize<LowSerializer<Buffer<'a>, SubAllocator<'static>, Failure>>,
  {
    let mut buffer = rkyv::util::Align([0; 17]);
    let field = write(&value, &mut buffer.0[1..]);
    assert_eq!(&*field, expected);
    let raw = read::<T>(&field);
    assert_eq!(raw.checked().unwrap(), value);
    assert_eq!(low::deserialize::<T, Failure>(raw).unwrap(), value);
  }
  let x = Uint::<U12>::new(0xabc);
  let be = [0x0a, 0xbc];
  check(x, &[0xbc, 0x0a]);
  check(FixedBits::from_uint(x), &[0xbc, 0x0a]);
  check(FixedBytes::<U12>::try_from_slice(&be).unwrap(), &be);
  check(FixedHash::<U12>::try_from_slice(&be).unwrap(), &be);
  check(Int::<U9>::MIN, &[0, 0xff]);
  check(NonZeroInt::<U9>::MIN, &[0, 0xff]);
  check(NonZeroUint::<U9>::MAX, &[0xff, 1]);
  let price = Price::from_repr(-123).unwrap();
  check(price, &[0x85, 0xff]);
  check(Scaled::new(price, 513), &[0x85, 0xff, 1, 2]);
  check(Rounded::<_, HalfEven>::new(price), &[0x85, 0xff]);
  check(Wrapping(Saturating(x)), &[0xbc, 0x0a]);
  check(RoundingMode::HalfEven, &[6]);
  check(Uint::<U0, [u64; 2]>::ZERO, &[]);
  check(
    DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap(),
    &[0xc7, 0xcf, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00],
  );
}

#[test]
fn archive_dynamic_decimal_access_and_scale() {
  #[derive(Archive, Serialize, Deserialize, Debug, PartialEq, PartialOrd)]
  #[rkyv(compare(PartialEq, PartialOrd), derive(Debug))]
  struct Quote {
    kind: u8,
    price: DynamicDecimal<U9, i32>,
  }

  let quote = Quote {
    kind: 5,
    price: DynamicDecimal::<U9, i32>::from_parts(-12_345, 2).unwrap(),
  };
  let mut storage = [0u8; 9];
  let mut bytes = write(&quote, &mut storage);
  assert_eq!(
    &*bytes,
    &[5, 0xc7, 0xcf, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00]
  );
  let raw = low::access::<ArchivedQuote, Failure>(&bytes).unwrap();
  assert_eq!(quote, *raw);
  let checked = raw.price.checked().unwrap();
  assert_eq!(checked.scale(), 2);
  assert_eq!(format!("{checked}"), "-123.45");
  assert_eq!(checked.try_to_native().unwrap().into_parts(), (-12_345, 2));
  assert_eq!(
    low::from_bytes::<Quote, Failure>(&bytes)
      .unwrap()
      .price
      .into_parts(),
    (-12_345, 2)
  );

  // `1.5 == 1.50` across archive views while retaining distinct scales.
  let mut buf_a = [0u8; 8];
  let a = write(
    &DynamicDecimal::<U9, i32>::from_parts(15, 1).unwrap(),
    &mut buf_a,
  );
  let mut buf_b = [0u8; 8];
  let b = write(
    &DynamicDecimal::<U9, i32>::from_parts(150, 2).unwrap(),
    &mut buf_b,
  );
  let ca = read::<DynamicDecimal<U9, i32>>(&a).checked().unwrap();
  let cb = read::<DynamicDecimal<U9, i32>>(&b).checked().unwrap();
  assert_eq!(ca, cb);
  assert_eq!(ca.cmp(&cb), Ordering::Equal);
  assert_eq!(ca.scale(), 1);
  assert_eq!(cb.scale(), 2);

  // Out-of-range coefficients (`10^9`, `-10^9`, `i32::MIN`): `access` succeeds, `checked()` and
  // `try_to_native()` fail with `ArchiveError::Coefficient`, ordering returns `None`.
  for bad_coeff in [1_000_000_000i32, -1_000_000_000i32, i32::MIN] {
    bytes[1..5].copy_from_slice(&bad_coeff.to_le_bytes());
    let bad = low::access::<ArchivedQuote, Failure>(&bytes).unwrap();
    assert_eq!(bad.price.checked().unwrap_err(), ArchiveError::Coefficient);
    assert_eq!(bad.price.try_to_native(), Err(ArchiveError::Coefficient));
    assert_eq!(bad.partial_cmp(&quote), None);
    assert_ne!(*bad, quote);
    assert_eq!(format!("{:?}", bad.price), "<invalid karat value>");
    assert!(low::from_bytes::<Quote, Failure>(&bytes).is_err());
  }

  // Wide inline and boxed dynamic decimals with out-of-range coefficients fail under `access`.
  let mut wide_bad = [0x7fu8; 36];
  wide_bad[32..].copy_from_slice(&2i32.to_le_bytes());
  let wide_raw = read::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(&wide_bad);
  assert_eq!(wide_raw.checked().unwrap_err(), ArchiveError::Coefficient);
  assert_eq!(wide_raw.try_to_native(), Err(ArchiveError::Coefficient));
  assert!(low::from_bytes::<DynamicDecimal<U76, Int<U256, [u64; 4]>>, Failure>(&wide_bad).is_err());

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    type DynBox = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    let box_raw = read::<DynBox>(&wide_bad);
    assert_eq!(box_raw.checked().unwrap_err(), ArchiveError::Coefficient);
    assert_eq!(box_raw.try_to_native(), Err(ArchiveError::Coefficient));
    assert!(low::from_bytes::<DynBox, Failure>(&wide_bad).is_err());

    let valid_box = DynBox::parse("-123456.7800").unwrap();
    let stored = rkyv::to_bytes::<Failure>(&valid_box).unwrap();
    let checked_box = read::<DynBox>(&stored).checked().unwrap();
    assert_eq!(checked_box.scale(), 4);
    assert_eq!(format!("{checked_box}"), "-123456.7800");
    assert_eq!(
      checked_box.try_to_native().unwrap().into_parts(),
      valid_box.into_parts()
    );
  }

  // `-1.50` from `DynamicDecimal<U9, i64>` has the 12 bytes of `DynamicDecimal<U18, i64>`:
  // width follows the storage, not the digit bound.
  let expected_150_i64 = [
    0x6a, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02, 0x00, 0x00, 0x00,
  ];
  let mut buf12 = [0u8; 12];
  assert_eq!(
    &*write(
      &DynamicDecimal::<U9, i64>::parse("-1.50").unwrap(),
      &mut buf12
    ),
    &expected_150_i64
  );
  assert_eq!(
    &*write(
      &DynamicDecimal::<U18, i64>::parse("-1.50").unwrap(),
      &mut buf12
    ),
    &expected_150_i64
  );
  assert_eq!(
    &*write(
      &DynamicDecimal::<U18, Int<U64, [u32; 2]>>::parse("-1.50").unwrap(),
      &mut buf12
    ),
    &expected_150_i64
  );
  assert_eq!(
    &*write(
      &DynamicDecimal::<U18, Int<U64, [u64; 1]>>::parse("-1.50").unwrap(),
      &mut buf12
    ),
    &expected_150_i64
  );
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    assert_eq!(
      rkyv::to_bytes::<Failure>(
        &DynamicDecimal::<U18, Int<U64, Box<[u32; 2]>>>::parse("-1.50").unwrap()
      )
      .unwrap()
      .as_slice(),
      &expected_150_i64
    );
    assert_eq!(
      rkyv::to_bytes::<Failure>(
        &DynamicDecimal::<U18, Int<U64, Box<[u64; 1]>>>::parse("-1.50").unwrap()
      )
      .unwrap()
      .as_slice(),
      &expected_150_i64
    );
  }

  // One coefficient over `[u32; 3]` whose twelve bytes all differ (`0x01..=0x0c`), scale `2`.
  let distinct = DynamicDecimal::<U28, Int<U96, [u32; 3]>>::from_le_words(
    &[0x0807_0605_0403_0201, 0x0c0b_0a09],
    false,
    2,
  )
  .unwrap();
  let expected_distinct = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x02, 0x00, 0x00, 0x00,
  ];
  let mut buf16 = [0u8; 16];
  let distinct_bytes = write(&distinct, &mut buf16);
  assert_eq!(&*distinct_bytes, &expected_distinct);
  assert_eq!(
    read::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(&distinct_bytes)
      .checked()
      .unwrap()
      .try_to_native()
      .unwrap()
      .into_parts(),
    distinct.into_parts()
  );
}
