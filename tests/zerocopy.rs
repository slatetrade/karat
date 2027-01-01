//! Integration tests for the `zerocopy` (`0.8`, `no_std`) feature.
#![cfg(feature = "zerocopy")]

use ::zerocopy::{
  FromBytes, FromZeros, Immutable, IntoBytes, KnownLayout, TryFromBytes, Unaligned,
};
use karat::{
  Decimal, Down, DynamicDecimal, FixedBits, FixedBytesArray, Float, H160, H256, Int, NonZeroI7,
  NonZeroU256, NonZeroUint, Rounded, RoundingMode, Saturating, Scaled, Uint, Wrapping, X87, b256,
  bf16, dec, f6e2m3, f8e4m3, f80, i7, i256,
  typenum::{U2, U8, U9, U10, U12, U15, U18, U20, U28, U32, U64, U76, U96, U200, U256},
  u0, u7, u256,
};

type Price = Decimal<U10, U8>;
type Nonce = NonZeroUint<U32, [u8; 4]>;

/// The record of a user, without padding.
#[derive(Immutable, IntoBytes, KnownLayout)]
#[repr(C)]
struct Record {
  amount: u256,
  prices: [Price; 2],
  index: i32,
  nonce: Nonce,
}

/// `little` on a little-endian target, and `big` on a big-endian one.
fn by_target<const N: usize>(little: [u8; N], big: [u8; N]) -> [u8; N] {
  if cfg!(target_endian = "little") {
    little
  } else {
    big
  }
}

/// Whether a type implements a trait, as a constant: that of `Probe` exists only for a type that
/// does, and comes before that of `Otherwise`, which exists for every type.
macro_rules! implements {
  ($type:ty: $bound:path) => {{
    #[allow(dead_code)]
    trait Otherwise {
      const IMPLEMENTED: bool = false;
    }

    impl<T> Otherwise for T {}

    #[allow(dead_code)]
    struct Probe<T>(core::marker::PhantomData<T>);

    #[allow(dead_code)]
    impl<T: $bound> Probe<T> {
      const IMPLEMENTED: bool = true;
    }

    <Probe<$type>>::IMPLEMENTED
  }};
}

// What the types implement.
const _: () = {
  // At every width, over every inline storage.
  assert!(implements!(u7: IntoBytes));
  assert!(implements!(u0: IntoBytes));
  assert!(implements!(Int<U200>: IntoBytes));
  assert!(implements!(Uint<U256, [u128; 2]>: IntoBytes));
  assert!(implements!(NonZeroI7: IntoBytes));
  assert!(implements!(NonZeroU256: IntoBytes));
  assert!(implements!(FixedBits<U12>: IntoBytes));
  assert!(implements!(Price: IntoBytes));
  assert!(implements!(Decimal<U20, U20>: IntoBytes));
  assert!(implements!(bf16: IntoBytes));
  assert!(implements!(f80: IntoBytes));
  assert!(implements!(Rounded<Price, Down>: IntoBytes));
  assert!(implements!(Wrapping<u7>: IntoBytes));
  assert!(implements!(Saturating<i7>: IntoBytes));
  assert!(implements!(u256: Immutable));
  assert!(implements!(Price: Immutable));
  assert!(implements!(u256: KnownLayout));
  assert!(implements!(Price: KnownLayout));
  assert!(implements!(bf16: KnownLayout));

  // `Scaled` and inline `DynamicDecimal` derive `Immutable` and `KnownLayout` (no `IntoBytes`).
  assert!(implements!(Scaled<Price>: Immutable));
  assert!(implements!(Scaled<Price>: KnownLayout));
  assert!(implements!(DynamicDecimal<U9, i32>: Immutable));
  assert!(implements!(DynamicDecimal<U9, i32>: KnownLayout));
  assert!(implements!(DynamicDecimal<U18, i64>: Immutable));
  assert!(implements!(DynamicDecimal<U18, i64>: KnownLayout));
  assert!(implements!(DynamicDecimal<U28, Int<U96, [u32; 3]>>: Immutable));
  assert!(implements!(DynamicDecimal<U28, Int<U96, [u32; 3]>>: KnownLayout));
  assert!(implements!(DynamicDecimal<U76, Int<U256>>: Immutable));
  assert!(implements!(DynamicDecimal<U76, Int<U256>>: KnownLayout));

  // Over a storage of bytes.
  assert!(implements!(u7: Unaligned));
  assert!(implements!(Uint<U256, [u8; 32]>: Unaligned));
  assert!(implements!(f8e4m3: Unaligned));
  assert!(implements!(Float<U15, U64, X87, [u8; 10]>: Unaligned));

  // The next constant denies these traits to the types, which says something only if the probe
  // finds them on a storage.
  assert!(implements!([u64; 4]: TryFromBytes));
  assert!(implements!([u64; 4]: FromZeros));
  assert!(implements!([u64; 4]: FromBytes));
};

// What they must not.
const _: () = {
  // The check of a derive is that of the storage, for which every pattern is a value.
  assert!(!implements!(u7: TryFromBytes));
  assert!(!implements!(u7: FromZeros));
  assert!(!implements!(u7: FromBytes));
  assert!(!implements!(Decimal<U2, U2>: TryFromBytes));
  assert!(!implements!(NonZeroU256: TryFromBytes));
  assert!(!implements!(f6e2m3: TryFromBytes));
  assert!(!implements!(Wrapping<u7>: TryFromBytes));
  // A derive has no other rule for a width that fills its storage.
  assert!(!implements!(u256: TryFromBytes));
  assert!(!implements!(u256: FromBytes));
  assert!(!implements!(bf16: FromBytes));
  // The memory of a hash over words is not the hash, and a derive has no bound that tells it from
  // one over bytes.
  assert!(!implements!(H256: IntoBytes));
  assert!(!implements!(H160: IntoBytes));
  assert!(!implements!(FixedBytesArray<32>: IntoBytes));
  // Limbs of eight bytes ask for an alignment.
  assert!(!implements!(u256: Unaligned));
  assert!(!implements!(bf16: Unaligned));
  // A `Scaled` or `DynamicDecimal` may have padding, so `IntoBytes` is not derived.
  assert!(!implements!(Scaled<Price>: IntoBytes));
  assert!(!implements!(Scaled<Price>: Unaligned));
  assert!(!implements!(Scaled<Price>: TryFromBytes));
  assert!(!implements!(DynamicDecimal<U9, i32>: IntoBytes));
  assert!(!implements!(DynamicDecimal<U18, i64>: IntoBytes));
  assert!(!implements!(DynamicDecimal<U28, Int<U96, [u32; 3]>>: IntoBytes));
  assert!(!implements!(DynamicDecimal<U9, i32>: Unaligned));
  assert!(!implements!(DynamicDecimal<U9, i32>: TryFromBytes));
  assert!(!implements!(DynamicDecimal<U9, i32>: FromZeros));
  assert!(!implements!(DynamicDecimal<U9, i32>: FromBytes));
  // A pointer is not its bytes.
  assert!(!implements!(Uint<U256, Box<[u64; 4]>>: IntoBytes));
  // An enum without a fixed representation.
  assert!(!implements!(RoundingMode: IntoBytes));
};

#[test]
fn as_bytes_is_the_memory_of_the_storage() {
  let word = Uint::<U32>::new(0x0102_0304);
  assert_eq!(word.as_bytes(), by_target([4, 3, 2, 1], [1, 2, 3, 4]));
  // A narrower width too: the bits above it are zeros, or copies of the sign.
  assert_eq!(u7::new(5).as_bytes(), [5]);
  assert_eq!(i7::new(-1).as_bytes(), [0xff]);
  assert!(u0::ZERO.as_bytes().is_empty());
  assert!([u0::ZERO; 3][..].as_bytes().is_empty());

  let value = u256::from_limbs([1, 2, 3, 4]);
  let bytes = value.as_bytes();
  assert_eq!(bytes, value.as_limbs().as_bytes());
  assert_eq!(NonZeroU256::new(value).unwrap().as_bytes(), bytes);
  assert_eq!(b256::from_uint(value).as_bytes(), bytes);
  assert_eq!(Wrapping(value).as_bytes(), bytes);
  assert_eq!(Saturating(value).as_bytes(), bytes);

  let price = dec!(64250.5 as Price);
  assert_eq!(price.as_bytes(), 6_425_050_000_000_i64.as_bytes());
  let rounded = Rounded::<Price, Down>::new(price);
  assert_eq!(rounded.as_bytes(), price.as_bytes());

  // One, and the bits of an `f80` in the low half of a `u128`.
  assert_eq!(bf16::ONE.as_bytes(), by_target([0x80, 0x3f], [0x3f, 0x80]));
  assert_eq!(
    f80::ONE.as_bytes(),
    0x3fff_8000_0000_0000_0000_u128.as_bytes()
  );

  assert_eq!([u7::new(1), u7::MAX].as_bytes(), [1, 127]);
}

#[test]
fn a_value_is_written_at_any_address() {
  let mut buffer = [0; 33];
  assert!(u256::MAX.write_to(&mut buffer[1..]).is_ok());
  assert_eq!(buffer[0], 0);
  assert_eq!(buffer[1..], [0xff; 32]);
  assert!(u256::MAX.write_to(&mut buffer).is_err());
}

#[test]
fn a_record_is_the_bytes_of_its_fields() {
  let record = Record {
    amount: u256::from_limbs([1, 2, 3, 4]),
    prices: [dec!(0.25 as Price), dec!(-3 as Price)],
    index: 5,
    nonce: Nonce::new(Uint::<U32, [u8; 4]>::from_limbs([7, 0, 0, 0])).unwrap(),
  };
  let bytes = record.as_bytes();
  assert_eq!(bytes.len(), 56);
  assert_eq!(&bytes[..32], record.amount.as_bytes());
  assert_eq!(&bytes[32..48], record.prices.as_bytes());
  assert_eq!(&bytes[48..52], record.index.as_bytes());
  assert_eq!(bytes[52..], record.nonce.get().to_le_bytes());
}

#[test]
fn values_are_read_through_their_storage() {
  let value = i256::from_limbs([1, 2, 3, u64::MAX]);
  let limbs = <[u64; 4]>::read_from_bytes(value.as_bytes()).unwrap();
  assert_eq!(i256::from_limbs(limbs), value);
  assert_eq!(u7::try_new(0x7f), Ok(u7::MAX));
  assert!(u7::try_new(0x80).is_err());

  let prices = [dec!(0.25 as Price), dec!(-3 as Price)];
  let coefficients = <[i64]>::ref_from_bytes(prices.as_bytes()).unwrap();
  let read: Option<Vec<Price>> = coefficients
    .iter()
    .map(|coefficient| Price::from_repr(*coefficient))
    .collect();
  assert_eq!(read.as_deref(), Some(&prices[..]));
}
