use core::fmt::Debug;
use std::vec::Vec;

use typenum::{
  U0, U1, U2, U3, U4, U5, U6, U7, U8, U9, U10, U11, U12, U13, U14, U15, U16, U32, U64, U128, U197,
  U256, U308, U2048, U4096,
};

use super::*;
use crate::{
  HalfEven,
  bigint::{MODES, floats::Words},
  i256, u1024, u4096,
};

type Small = Decimal<U2, U2, i16>;

mod bounds;
mod dynamic;

fn check<T: EncodeLike + MaxEncodedLen + DecodeWithMemTracking>(bytes: &[u8]) -> Option<T> {
  let mut rest = bytes;
  let value = T::decode(&mut rest).ok()?;
  let len = bytes.len() - rest.len();
  assert_eq!(rest, &bytes[len..]);
  assert_eq!(T::encoded_fixed_size(), Some(len));
  assert_eq!(T::max_encoded_len(), len);
  assert_eq!(value.size_hint(), len);
  assert_eq!(value.encoded_size(), len);
  value.using_encoded(|encoded| assert_eq!(encoded, &bytes[..len]));
  assert_eq!(value.encode(), bytes[..len]);
  Some(value)
}

fn round_trip<T: EncodeLike + MaxEncodedLen + DecodeWithMemTracking + Eq + Debug>(
  value: T,
  bytes: &[u8],
) {
  assert_eq!(value.encode(), bytes);
  for end in 0..bytes.len() {
    assert!(check::<T>(&bytes[..end]).is_none());
  }
  let mut input = bytes.to_vec();
  input.extend([0x88, 0x99]);
  assert_eq!(check::<T>(&input), Some(value));
}

#[test]
fn native_bytes() {
  macro_rules! native {
    ($($width:ty, $u:ty, $i:ty);+ $(;)?) => {$({
      for n in [0, 1, 0x81, <$u>::MAX / 3, <$u>::MAX] {
        round_trip(Uint::<$width>::new(n), &n.encode());
        let s = n as $i;
        round_trip(Int::<$width>::new(s), &s.encode());
      }
    })+};
  }
  native!(U8, u8, i8; U16, u16, i16; U32, u32, i32; U64, u64, i64; U128, u128, i128);
  round_trip(Uint::<U0>::ZERO, &[]);
  round_trip(Int::<U0>::ZERO, &[]);
  round_trip(FixedBits::<U0>::ZERO, &[]);
  round_trip(FixedHash::<U0>::ZERO, &[]);
  round_trip(FixedBytes::<U0>::ZERO, &[]);
  assert!(check::<NonZeroUint<U0>>(&[]).is_none());
  assert!(check::<NonZeroInt<U0>>(&[]).is_none());
}

fn short(bytes: &[u8]) {
  let _ = check::<RoundingMode>(bytes);
  let _ = check::<Int<U7>>(bytes);
  let _ = check::<Uint<U9>>(bytes);
  let _ = check::<NonZeroUint<U9>>(bytes);
  let _ = check::<NonZeroInt<U9>>(bytes);
  let _ = check::<FixedBits<U9>>(bytes);
  let _ = check::<FixedHash<U9>>(bytes);
  let _ = check::<FixedBytes<U9>>(bytes);
  let _ = check::<Small>(bytes);
  let _ = check::<Scaled<Small>>(bytes);
  let _ = check::<Rounded<Small, HalfEven>>(bytes);
  let _ = check::<Wrapping<Int<U9>>>(bytes);
  let _ = check::<Saturating<Uint<U9>>>(bytes);
}

#[test]
fn every_short_input() {
  short(&[]);
  for n in 0..=u8::MAX {
    short(&[n]);
    assert_eq!(
      check::<RoundingMode>(&[n]),
      MODES.get(usize::from(n)).copied()
    );
  }
  for n in 0..=u16::MAX {
    let le = n.to_le_bytes();
    short(&le);
    assert_eq!(
      check::<Small>(&le).is_some(),
      (n as i16).unsigned_abs() < 10_000
    );
    assert_eq!(
      check::<NonZeroUint<U9>>(&le).is_some(),
      (1..512).contains(&n)
    );
    let signed = n as i16;
    assert_eq!(
      check::<NonZeroInt<U9>>(&le).is_some(),
      signed != 0 && (-256..256).contains(&signed)
    );
  }
}

#[test]
fn exact_padding_at_each_width() {
  macro_rules! widths {
    ($native:ty, $signed:ty; $($width:ty),+) => {
      for n in 0..=<$native>::MAX {
        let le = n.to_le_bytes();
        let be = n.to_be_bytes();
        let signed = n as $signed;
        $(
          {
            type U = Uint<$width>;
            type S = Int<$width>;
            let valid = n <= U::MAX.value();
            let signed_valid = (S::MIN.value()..=S::MAX.value()).contains(&signed);
            assert_eq!(check::<U>(&le).map(|v| v.value()), valid.then_some(n));
            assert_eq!(check::<S>(&le).map(|v| v.value()), signed_valid.then_some(signed));
            assert_eq!(check::<FixedBytes<$width>>(&be).is_some(), valid);
            assert_eq!(check::<FixedHash<$width>>(&be).is_some(), valid);
            assert_eq!(check::<FixedBits<$width>>(&le).is_some(), valid);
          }
        )+
      }
    };
  }
  widths!(u8, i8; U1, U2, U3, U4, U5, U6, U7, U8);
  widths!(u16, i16; U9, U10, U11, U12, U13, U14, U15, U16);
}

#[test]
fn coefficients_scales_and_wrappers() {
  let value: Small = "-99.99".parse().unwrap();
  round_trip(value, &(-9999i16).to_le_bytes());
  for scale in [0, 1, 255, 256, u16::MAX] {
    let scaled = Scaled::new(value, scale);
    let mut bytes = (-9999i16).to_le_bytes().to_vec();
    bytes.extend(scale.to_le_bytes());
    round_trip(scaled, &bytes);
    assert_eq!(check::<Scaled<Small>>(&bytes).unwrap().scale(), scale);
    round_trip(Rounded::<_, HalfEven>::new(scaled), &bytes);
  }
  assert!(check::<Scaled<Small>>(&[0x10, 0x27, 0, 0]).is_none());
  type Wide = Decimal<U308, U0, u1024>;
  let mut bytes = Wide::MAX.into_repr().to_le_bytes::<128>().to_vec();
  round_trip(Wide::MAX, &bytes);
  bytes.extend([0xff, 0xff]);
  round_trip(Scaled::new(Wide::MAX, u16::MAX), &bytes);
  assert!(check::<Wide>(&[0xff; 128]).is_none());
  round_trip(Wrapping(Int::<U9>::MIN), &[0, 0xff]);
  round_trip(Saturating(Uint::<U9>::MAX), &[0xff, 1]);
  round_trip(NonZeroInt::<U1>::MIN, &[0xff]);
  round_trip(NonZeroUint::<U1>::MIN, &[1]);
  for (tag, mode) in MODES.into_iter().enumerate() {
    round_trip(mode, &[tag as u8]);
  }
}

#[test]
fn boundaries_and_truncations() {
  let bytes: Vec<_> = (0..514).map(|n| (n * 37 + 11) as u8).collect();
  for len in 0..=bytes.len() {
    let input = &bytes[..len];
    assert_eq!(check::<Uint<U2048>>(input).is_some(), len >= 256);
    assert_eq!(check::<Int<U2048>>(input).is_some(), len >= 256);
    assert_eq!(check::<FixedHash<U2048>>(input).is_some(), len >= 256);
    assert_eq!(check::<FixedBits<U4096>>(input).is_some(), len >= 512);
    assert_eq!(check::<NonZeroInt<U4096>>(input).is_some(), len >= 512);
    assert_eq!(check::<NonZeroUint<U4096>>(input).is_some(), len >= 512);
  }
  round_trip(
    u4096::checked_from_le_slice(&bytes[..512]).unwrap(),
    &bytes[..512],
  );
  round_trip(
    FixedBytes::<U4096>::try_from_slice(&bytes[..512]).unwrap(),
    &bytes[..512],
  );
  round_trip(i256::MIN, &i256::MIN.to_le_bytes::<32>());
}

#[test]
fn random_prefixes() {
  let mut rng = Words::new(815);
  let mut bytes = [0; 520];
  for i in 0..2048 {
    for chunk in bytes.chunks_mut(8) {
      chunk.copy_from_slice(&rng.next().to_le_bytes());
    }
    let input = &bytes[..i % (bytes.len() + 1)];
    let _ = check::<Uint<U197, [u128; 2]>>(input);
    let _ = check::<Int<U197, [u16; 13]>>(input);
    let _ = check::<NonZeroInt<U256>>(input);
    let _ = check::<FixedBytes<U197, [u32; 7]>>(input);
    let _ = check::<FixedHash<U197>>(input);
    let _ = check::<FixedBits<U197>>(input);
    let _ = check::<Scaled<Small>>(input);
    let _ = check::<u4096>(input);
  }
}

#[cfg(feature = "borsh")]
#[test]
fn borsh_layout() {
  fn same<
    T: ::borsh::BorshSerialize + EncodeLike + MaxEncodedLen + DecodeWithMemTracking + Debug + Eq,
  >(
    value: T,
  ) {
    let bytes = ::borsh::to_vec(&value).unwrap();
    round_trip(value, &bytes);
  }
  same(u4096::MAX);
  same(i256::MIN);
  same(NonZeroInt::<U9>::MIN);
  same(NonZeroUint::<U9>::MAX);
  same(FixedBits::from_uint(Uint::<U16>::new(0xabcd)));
  same(FixedBytes::<U16>::from_be_bytes([0xab, 0xcd]));
  same(FixedHash::<U16>::from_be_bytes([0xab, 0xcd]));
  same(Decimal::<U2, U2, i256>::MIN);
  same(Scaled::new(Small::MAX, u16::MAX));
  same(Rounded::<_, HalfEven>::new(Small::MIN));
  same(Wrapping(Uint::<U16>::new(1234)));
  same(Saturating(Int::<U16>::new(-1234)));
  for mode in MODES {
    same(mode);
  }
}

#[test]
fn memory_limits() {
  use parity_scale_codec::{DecodeLimit, MemTrackingInput};

  fn charge<T: DecodeWithMemTracking>(bytes: &[u8], block: Option<usize>) {
    let mut input = bytes;
    assert_eq!(
      T::decode_with_depth_limit(0, &mut input).is_err(),
      block.is_some()
    );
    let mut input = bytes;
    assert!(T::decode_with_depth_limit(1, &mut input).is_ok());

    let cost = block.unwrap_or(0);
    let mut input = bytes;
    let mut reader = MemTrackingInput::new(&mut input, cost + 1);
    assert!(T::decode(&mut reader).is_ok());
    assert_eq!(reader.used_mem(), cost);
    // The limit is exclusive. Even a zero-byte charge reaches a limit of zero.
    let mut input = bytes;
    let mut reader = MemTrackingInput::new(&mut input, cost);
    assert_eq!(T::decode(&mut reader).is_err(), block.is_some());
  }
  charge::<Uint<U0>>(&[], None);
  charge::<FixedBytes<U0>>(&[], None);
  charge::<Uint<U9, [u64; 4]>>(&[1, 0], None);
  charge::<Int<U16>>(&[0, 0], None);
  charge::<FixedBytes<U9>>(&[0, 1], None);
  charge::<Small>(&[0; 2], None);
  charge::<crate::DynamicDecimal<U9, i32>>(&[0; 8], None);
  #[cfg(any(feature = "std", feature = "alloc"))]
  {
    use std::{boxed::Box, rc::Rc};
    type Empty = Uint<U0, Box<[u64; 0]>>;
    type R = Box<[u64; 4]>;
    charge::<Box<[u8; 0]>>(&[], Some(0));
    charge::<Empty>(&[], Some(0));
    // Siblings can share a depth limit of one only if the first box restores the depth.
    charge::<(Wrapping<Empty>, Saturating<Empty>)>(&[], Some(0));
    charge::<Int<U0, Box<[u64; 0]>>>(&[], Some(0));
    charge::<FixedBits<U0, Box<[u64; 0]>>>(&[], Some(0));
    charge::<FixedBytes<U0, Box<[u8; 0]>>>(&[], Some(0));
    charge::<FixedHash<U0, Box<[u8; 0]>>>(&[], Some(0));
    charge::<Uint<U0, R>>(&[], Some(32));
    charge::<Uint<U9, R>>(&[1, 0], Some(32));
    charge::<NonZeroInt<U9, R>>(&[0xff, 0xff], Some(32));
    charge::<FixedBytes<U256, R>>(&[1; 32], Some(32));
    charge::<Scaled<Decimal<U2, U2, Int<U256, R>>>>(&[0; 34], Some(32));
    charge::<crate::DynamicDecimal<typenum::U76, Int<U256, R>>>(&[0; 36], Some(32));
    charge::<Decimal<U2, U2, Uint<U256, Rc<[u64; 4]>>>>(
      &[0; 32],
      Some(size_of::<(usize, usize, [u64; 4])>()),
    );
    charge::<FixedHash<U0, Rc<[u8; 0]>>>(&[], Some(size_of::<(usize, usize)>()));
    charge::<FixedHash<U9, Rc<[u8; 2]>>>(&[0, 1], Some(size_of::<(usize, usize, [u8; 2])>()));
    #[cfg(target_has_atomic = "ptr")]
    {
      type Shared = std::sync::Arc<[u64; 4]>;
      let bytes = Some(size_of::<(usize, usize, [u64; 4])>());
      charge::<Uint<U0, std::sync::Arc<[u8; 0]>>>(&[], Some(size_of::<(usize, usize)>()));
      charge::<Int<U256, Shared>>(&[0; 32], bytes);
      charge::<FixedBytes<U256, Shared>>(&[0; 32], bytes);
    }
    let mut input = &[0u8, 0][..];
    let mut reader = MemTrackingInput::new(&mut input, usize::MAX);
    assert!(NonZeroUint::<U9, R>::decode(&mut reader).is_err());
    assert_eq!(reader.used_mem(), 0);
  }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  {
    type Shared = triomphe::Arc<[u64; 4]>;
    let bytes = Some(size_of::<(usize, [u64; 4])>());
    charge::<Uint<U0, triomphe::Arc<[u8; 0]>>>(&[], Some(size_of::<usize>()));
    charge::<Uint<U256, Shared>>(&[0; 32], bytes);
    charge::<FixedHash<U256, Shared>>(&[0; 32], bytes);
    charge::<Decimal<U2, U2, Int<U256, Shared>>>(&[0; 32], bytes);
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn failed_heap_reads_obey_input_hooks() {
  use std::boxed::Box;

  #[derive(Default)]
  struct Reader {
    depth: usize,
    charged: usize,
    deny_depth: bool,
  }

  impl Input for Reader {
    fn remaining_len(&mut self) -> Result<Option<usize>, Error> {
      Ok(None)
    }

    fn read(&mut self, into: &mut [u8]) -> Result<(), Error> {
      into.fill(0);
      Ok(())
    }

    fn descend_ref(&mut self) -> Result<(), Error> {
      if self.deny_depth {
        return Err("depth".into());
      }
      self.depth += 1;
      Ok(())
    }

    fn ascend_ref(&mut self) {
      self.depth -= 1;
    }

    fn on_before_alloc_mem(&mut self, size: usize) -> Result<(), Error> {
      assert_eq!(self.depth, 1);
      self.charged += size;
      Err("memory".into())
    }
  }

  type Number = Uint<U9, Box<[u64; 4]>>;
  let mut input = Reader {
    deny_depth: true,
    ..Reader::default()
  };
  assert!(Number::decode(&mut input).is_err());
  assert_eq!((input.depth, input.charged), (0, 0));
  input.deny_depth = false;
  assert!(Number::decode(&mut input).is_err());
  assert_eq!((input.depth, input.charged), (0, 32));

  type DynBox = crate::DynamicDecimal<typenum::U76, Int<U256, Box<[u64; 4]>>>;
  let mut dyn_in = Reader {
    deny_depth: true,
    ..Reader::default()
  };
  assert!(DynBox::decode(&mut dyn_in).is_err());
  assert_eq!((dyn_in.depth, dyn_in.charged), (0, 0));
  dyn_in.deny_depth = false;
  assert!(DynBox::decode(&mut dyn_in).is_err());
  assert_eq!((dyn_in.depth, dyn_in.charged), (0, 32));
}
