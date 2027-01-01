use core::fmt::Debug;

use typenum::{Sum, U8, U15, U32, U80, U128, U800, U8192, U65535, U65536, U100000};

use super::*;
use crate::{Float, X87};

fn canonical<T: Field + Debug + Eq>(bytes: &[u8]) {
  let value = low::from_bytes::<T, Failure>(bytes).unwrap();
  round_trip(value, bytes);
}

#[test]
fn native_storages() {
  macro_rules! native {
    ($($bits:ty, $u:ty, $i:ty);+) => {$({
      let word = <$u>::MAX / 3;
      round_trip(Uint::<$bits, $u>::new(word), &word.to_le_bytes());
      round_trip(Int::<$bits, $i>::MIN, &<$i>::MIN.to_le_bytes());
      round_trip(Uint::<U7, $u>::new(42), &[42]);
      round_trip(Int::<U7, $i>::new(-37), &[0xdb]);
      canonical::<NonZeroUint<U7, core::num::NonZero<$u>>>(&[42]);
      canonical::<NonZeroInt<U7, core::num::NonZero<$i>>>(&[0xdb]);
      canonical::<FixedBits<U7, $u>>(&[42]);
      canonical::<FixedBytes<U7, $u>>(&[42]);
      canonical::<FixedHash<U7, $u>>(&[42]);
      let value = Float::<U2, U1, crate::FiniteOnly, $u>::from_bits(13);
      assert_eq!(encode(&value), [13]);
      let raw = access::<Float<U2, U1, crate::FiniteOnly, $u>>(&[13]);
      assert_eq!(raw.try_to_native().unwrap().to_bits(), 13);
    })+};
  }
  native!(U8, u8, i8; U16, u16, i16; U32, u32, i32; U64, u64, i64; U128, u128, i128);
  canonical::<Uint<U0, u128>>(&[]);
  canonical::<Int<U0, i8>>(&[]);
  canonical::<FixedBits<U0>>(&[]);
  canonical::<FixedBytes<U0>>(&[]);
  canonical::<FixedHash<U0>>(&[]);
}

fn limbs<R>()
where
  Uint<U101, R>: Field + Eq + Debug,
  Int<U101, R>: Field + Ord + Debug,
  NonZeroUint<U101, R>: Field + Eq + Debug,
  NonZeroInt<U101, R>: Field + Eq + Debug,
  FixedBits<U101, R>: Field + Eq + Debug,
  FixedBytes<U101, R>: Field + Eq + Debug,
  FixedHash<U101, R>: Field + Eq + Debug,
{
  // Three chunks, with a partial last byte. The top three spare bits of the negative
  // value must stay set even when storage capacity extends well above the wire width.
  let le = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
  let mut negative = le;
  negative[12] = 0xf0;
  let mut be = le;
  be.reverse();
  canonical::<Uint<U101, R>>(&le);
  canonical::<Int<U101, R>>(&negative);
  canonical::<NonZeroUint<U101, R>>(&le);
  canonical::<NonZeroInt<U101, R>>(&negative);
  canonical::<FixedBits<U101, R>>(&le);
  canonical::<FixedBytes<U101, R>>(&be);
  canonical::<FixedHash<U101, R>>(&be);
  assert!(
    access::<Int<U101, R>>(&le).checked().unwrap()
      > access::<Int<U101, R>>(&negative).checked().unwrap()
  );
}

#[test]
fn limb_sizes_and_heap_ownership() {
  macro_rules! storage {
    ($($array:ty),+) => {$({
      limbs::<$array>();
      let pattern = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
      type Extended = Float<U15, U64, X87, $array>;
      let float = low::from_bytes::<Extended, Failure>(&pattern).unwrap();
      assert_eq!(encode(&float), pattern);
      #[cfg(any(feature = "alloc", feature = "std"))]
      {
        limbs::<std::boxed::Box<$array>>();
        limbs::<std::rc::Rc<$array>>();
        #[cfg(target_has_atomic = "ptr")]
        limbs::<std::sync::Arc<$array>>();
      }
      #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
      limbs::<triomphe::Arc<$array>>();
    })+};
  }
  storage!([u8; 14], [u16; 7], [u32; 4], [u64; 2], [u128; 1]);
  let number = 0x000d_0c0b_0a09_0807_0605_0403_0201_u128;
  let bytes = encode(&Uint::<U101, u128>::new(number));
  let words = low::from_bytes::<Uint<U101, [u64; 2]>, Failure>(&bytes).unwrap();
  assert_eq!(words.as_limbs(), &[number as u64, (number >> 64) as u64]);
  assert_eq!(encode(&words), bytes);
}

#[test]
fn decimal_twins() {
  macro_rules! twins {
    ($($signed:ty, $unsigned:ty);+ $(;)?) => {$({
      let width = size_of::<$signed>();
      let mut negative = vec![0xff; width];
      negative[0] = 0x9d;
      let mut positive = vec![0; width];
      positive[0] = 99;
      round_trip(Decimal::<U1, U1, $signed>::MIN, &negative);
      round_trip(Decimal::<U1, U1, $unsigned>::MAX, &positive);
      positive[0] = 100;
      negative[0] = 0x9c;
      assert!(access::<Decimal<U1, U1, $signed>>(&negative).checked().is_err());
      assert!(access::<Decimal<U1, U1, $unsigned>>(&positive).checked().is_err());
    })+};
  }
  twins!(
    i8, u8; i16, u16; i32, u32; i64, u64; i128, u128;
    crate::i192, crate::u192; crate::i256, crate::u256; crate::i320, crate::u320;
    crate::i384, crate::u384; crate::i448, crate::u448; crate::i512, crate::u512;
    crate::i576, crate::u576; crate::i640, crate::u640; crate::i704, crate::u704;
    crate::i768, crate::u768; crate::i832, crate::u832; crate::i896, crate::u896;
    crate::i960, crate::u960; crate::i1024, crate::u1024;
  );
}

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
#[test]
fn heap_coefficients() {
  use typenum::U192;
  macro_rules! heap {
    ($pointer:ty) => {{
      type D = Decimal<U2, U2, Int<U192, $pointer>>;
      type U = Decimal<U2, U2, Uint<U192, $pointer>>;
      let mut bytes = [0xff; 26];
      bytes[..2].copy_from_slice(&(-1234i16).to_le_bytes());
      same(low::from_bytes::<D, Failure>(&bytes[..24]).unwrap());
      canonical::<Scaled<D>>(&bytes);
      canonical::<Rounded<Scaled<D>, HalfEven>>(&bytes);
      bytes[2..].fill(0);
      bytes[..2].copy_from_slice(&1234u16.to_le_bytes());
      canonical::<U>(&bytes[..24]);
    }};
  }
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    heap!(std::boxed::Box<[u64; 3]>);
    heap!(std::rc::Rc<[u64; 3]>);
    #[cfg(target_has_atomic = "ptr")]
    heap!(std::sync::Arc<[u64; 3]>);
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  heap!(triomphe::Arc<[u64; 3]>);
}

#[test]
fn pack_boundaries() {
  type Beyond = Sum<U8192, U1>;
  fn wide<T: Field + Debug + Eq>(count: usize, last: u8) {
    let mut bytes: Vec<_> = (0..count).map(|i| (i % 251) as u8).collect();
    bytes[count - 1] = last;
    canonical::<T>(&bytes);
    for end in [0, 1, count / 2, count - 1] {
      assert!(low::access::<ArchivedValue<T>, Failure>(&bytes[..end]).is_err());
    }
  }
  wide::<Uint<U256>>(32, 0xe3);
  wide::<Uint<U800>>(100, 0xff);
  wide::<Int<U8192>>(1024, 0x81);
  wide::<Uint<Beyond>>(1025, 1);
  wide::<Uint<U65535>>(8192, 0x7f);
  wide::<Uint<U65536>>(8192, 0xff);
  wide::<Uint<U100000, [u64; 2048]>>(12500, 0xff);
  assert_eq!(size_of::<crate::ArchivedValue<Uint<U80, u128>>>(), 10);
}

#[test]
fn chunk_shapes() {
  use super::super::pack::{Join, Pack};
  use typenum::U100;

  type Twice<T> = [T; 2];
  type Four = Twice<Twice<u8>>;
  type Block = Twice<Twice<Twice<Four>>>;
  type HalfKib = Twice<Twice<Twice<Twice<Block>>>>;
  type Page = Twice<Twice<Twice<Twice<HalfKib>>>>;
  fn shape<N: Pack<u8, Out = A>, A>() {}
  shape::<U32, Block>();
  shape::<U100, Join<Four, Join<Block, Twice<Block>>>>();
  shape::<U8192, Page>();
}

#[test]
fn dynamic_storages() {
  const SCALES: [i32; 5] = [0, 2, -3, i32::MIN, i32::MAX];

  fn exercise<T>(expected_len: usize)
  where
    T: Field + VariableScale + Eq + Hash + Debug + core::fmt::Display,
    T::Repr: PartialEq + Debug,
  {
    assert_eq!(size_of::<ArchivedValue<T>>(), expected_len);
    let max_text = "9".repeat(T::DIGITS as usize);
    let min_text = format!("-{max_text}");
    for scale in SCALES {
      let zero = T::default().rescale_exact(scale).unwrap();
      let bytes = encode(&zero);
      let checked = access::<T>(&bytes).checked().unwrap();
      assert_eq!(
        checked.try_to_native().unwrap().into_parts(),
        zero.into_parts()
      );

      let max_base = T::parse(&max_text).unwrap();
      let max_val = T::from_parts(max_base.into_parts().0, scale).unwrap();
      let max_bytes = encode(&max_val);
      let max_checked = access::<T>(&max_bytes).checked().unwrap();
      assert_eq!(
        max_checked.try_to_native().unwrap().into_parts(),
        max_val.clone().into_parts()
      );
      same(max_val);

      if T::SIGNED {
        let min_base = T::parse(&min_text).unwrap();
        let min_val = T::from_parts(min_base.into_parts().0, scale).unwrap();
        let min_bytes = encode(&min_val);
        let min_checked = access::<T>(&min_bytes).checked().unwrap();
        assert_eq!(
          min_checked.try_to_native().unwrap().into_parts(),
          min_val.clone().into_parts()
        );
        same(min_val);
      }
    }
  }

  exercise::<DynamicDecimal<U9, i32>>(8);
  exercise::<DynamicDecimal<U18, i64>>(12);
  exercise::<DynamicDecimal<U38, i128>>(20);
  exercise::<DynamicDecimal<U28, Int<U96, [u32; 3]>>>(16);
  exercise::<DynamicDecimal<U76, Int<U256, [u64; 4]>>>(36);
  exercise::<DynamicDecimal<U19, u64>>(12);
  exercise::<DynamicDecimal<U28, Uint<U96, [u32; 3]>>>(16);

  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    exercise::<DynamicDecimal<U76, Int<U256, std::boxed::Box<[u64; 4]>>>>(36);
    exercise::<DynamicDecimal<U76, Int<U256, std::rc::Rc<[u64; 4]>>>>(36);
    #[cfg(target_has_atomic = "ptr")]
    exercise::<DynamicDecimal<U76, Int<U256, std::sync::Arc<[u64; 4]>>>>(36);
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  exercise::<DynamicDecimal<U76, Int<U256, triomphe::Arc<[u64; 4]>>>>(36);
}
