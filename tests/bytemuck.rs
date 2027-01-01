//! Integration tests for the `bytemuck` (`1`, `no_std`) feature.
#![cfg(feature = "bytemuck")]

use core::fmt::Debug;

use ::bytemuck::{
  AnyBitPattern, CheckedBitPattern, NoUninit, Pod, PodCastError, PodInOption, TransparentWrapper,
  Zeroable, ZeroableInOption, bytes_of, bytes_of_mut, cast, cast_slice, cast_slice_mut,
  checked::{self, CheckedCastError},
  from_bytes, pod_read_unaligned, try_cast, try_cast_slice, try_from_bytes,
};
#[cfg(target_has_atomic = "8")]
use karat::AtomicU7;
use karat::{
  B8, B160, B256, Decimal, Down, DynamicDecimal, FixedBits, FixedBytes, FixedBytesArray, FixedHash,
  Float, H8, H160, H256, HalfEven, HashBytesArray, Int, NonZeroI7, NonZeroI256, NonZeroInt,
  NonZeroU7, NonZeroU256, NonZeroUint, Rounded, RoundingMode, Saturating, Scaled, Uint, Wrapping,
  X87, aliases, b0, b8, b256, bf16, dec, f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80, i0, i7, i256,
  traits::VariableScale,
  typenum::{
    Prod, U0, U2, U8, U9, U10, U12, U15, U16, U18, U20, U24, U28, U32, U33, U38, U64, U76, U96,
    U128, U200, U256,
  },
  u0, u7, u192, u256,
};

type Price = Decimal<U10, U8>;
/// 28 digits and their scale in 16 bytes.
type Compact = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
type BoxedUint = Uint<U256, Box<[u64; 4]>>;

/// Bytes at an address at which every storage can be read. A cast checks the address, so it would
/// also read bytes that ask for no alignment and happen to have it, which Miri reports.
#[repr(align(16))]
struct Aligned<const N: usize>([u8; N]);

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
  // At a width that fills the storage.
  assert!(implements!(Uint<U8>: Pod));
  assert!(implements!(u256: Pod));
  assert!(implements!(Uint<U256, [u128; 2]>: Pod));
  assert!(implements!(Uint<U24, [u8; 3]>: Pod));
  assert!(implements!(u0: Pod));
  assert!(implements!(Int<U128>: Pod));
  assert!(implements!(i256: Pod));
  assert!(implements!(b256: Pod));
  assert!(implements!(Wrapping<u256>: Pod));
  assert!(implements!(Saturating<i256>: Pod));
  assert!(implements!(Option<NonZeroUint<U64>>: Pod));
  assert!(implements!(Option<NonZeroInt<U8>>: Pod));
  // 33 limbs, a length for which `bytemuck` has no impl without its `min_const_generics`.
  assert!(implements!(Uint<Prod<U33, U64>, [u64; 33]>: Pod));
  // With `Pod`, by the impls of `bytemuck`. The next constant denies these traits to other types,
  // which says something only if the probe finds them here.
  assert!(implements!(u256: AnyBitPattern));
  assert!(implements!(u256: CheckedBitPattern));
  assert!(implements!(u256: NoUninit));
  assert!(implements!(NonZeroUint<U64>: PodInOption));

  // The formats that fill their storage, and at every width the zero bytes.
  assert!(implements!(aliases::f16: Pod));
  assert!(implements!(bf16: Pod));
  assert!(implements!(aliases::f128: Pod));
  assert!(implements!(f8e4m3: Pod));
  assert!(implements!(f8e5m2: Pod));
  assert!(implements!(Float<U15, U64, X87, [u8; 10]>: Pod));
  assert!(implements!(f80: Zeroable));
  assert!(implements!(f6e2m3: Zeroable));

  // Of the byte sequences, those over bytes.
  assert!(implements!(B8: Pod));
  assert!(implements!(H8: Pod));
  assert!(implements!(B160: Pod));
  assert!(implements!(H160: Pod));
  assert!(implements!(FixedBytesArray<32>: Pod));
  assert!(implements!(HashBytesArray<32>: Pod));

  // With a check of the range.
  assert!(implements!(Price: CheckedBitPattern));
  assert!(implements!(Decimal<U2, U2, u16>: CheckedBitPattern));
  assert!(implements!(Decimal<U20, U20>: CheckedBitPattern));
  assert!(implements!(Decimal<U20, U20, u192>: CheckedBitPattern));
  assert!(implements!(Rounded<Price, Down>: CheckedBitPattern));
  // Over 32 bits, and over limbs of 32 bits, a run-time decimal has no padding.
  assert!(implements!(DynamicDecimal<U9, i32>: CheckedBitPattern));
  assert!(implements!(DynamicDecimal<U2, u32>: CheckedBitPattern));
  assert!(implements!(Compact: CheckedBitPattern));
  assert!(implements!(DynamicDecimal<U76, Uint<U256, [u32; 8]>>: CheckedBitPattern));
  assert!(implements!(DynamicDecimal<U9, i32>: NoUninit));
  assert!(implements!(DynamicDecimal<U2, u32>: NoUninit));
  assert!(implements!(Compact: NoUninit));
  assert!(implements!(DynamicDecimal<U76, Uint<U256, [u32; 8]>>: NoUninit));

  // At every width.
  assert!(implements!(u7: Zeroable));
  assert!(implements!(Int<U200>: Zeroable));
  assert!(implements!(FixedBits<U12>: Zeroable));
  assert!(implements!(FixedBytes<U12>: Zeroable));
  assert!(implements!(FixedHash<U20>: Zeroable));
  assert!(implements!(H256: Zeroable));
  assert!(implements!(Price: Zeroable));
  assert!(implements!(Price: NoUninit));
  assert!(implements!(Decimal<U20, U20>: NoUninit));
  assert!(implements!(Scaled<Price>: Zeroable));
  assert!(implements!(Compact: Zeroable));
  assert!(implements!(DynamicDecimal<U2, i8>: Zeroable));
  assert!(implements!(aliases::D18: Zeroable));
  assert!(implements!(aliases::D38: Zeroable));
  assert!(implements!(aliases::D307: Zeroable));
  assert!(implements!(Rounded<Price, Down>: Zeroable));
  assert!(implements!(Rounded<Price, Down>: NoUninit));
  assert!(implements!(NonZeroU7: NoUninit));
  assert!(implements!(NonZeroInt<U200>: NoUninit));
  assert!(implements!(NonZeroU7: ZeroableInOption));
  assert!(implements!(NonZeroI7: ZeroableInOption));

  #[cfg(target_has_atomic = "8")]
  assert!(implements!(AtomicU7: Zeroable));

  // In every storage.
  assert!(implements!(Wrapping<BoxedUint>: TransparentWrapper<BoxedUint>));
  assert!(implements!(Saturating<u7>: TransparentWrapper<u7>));
  assert!(implements!(FixedBits<U256, Box<[u64; 4]>>: TransparentWrapper<BoxedUint>));
  assert!(implements!(H160: TransparentWrapper<B160>));
  assert!(implements!(Rounded<Price, HalfEven>: TransparentWrapper<Price>));
};

// What they must not: each row would let safe code make a value that its type does not have, make
// another value than the bytes stand for, or read a byte that is not initialized.
const _: () = {
  // The byte 0x80 is no `u7`.
  assert!(!implements!(u7: AnyBitPattern));
  assert!(!implements!(u7: CheckedBitPattern));
  assert!(!implements!(i7: AnyBitPattern));
  assert!(!implements!(Uint<U200>: AnyBitPattern));
  assert!(!implements!(FixedBits<U12>: AnyBitPattern));
  assert!(!implements!(FixedBytes<U12>: AnyBitPattern));
  assert!(!implements!(FixedHash<U20>: AnyBitPattern));
  assert!(!implements!(FixedBytes<U12, [u8; 2]>: AnyBitPattern));
  assert!(!implements!(Wrapping<u7>: AnyBitPattern));
  // The bits above the encoding are zero.
  assert!(!implements!(f80: AnyBitPattern));
  assert!(!implements!(f6e2m3: AnyBitPattern));
  assert!(!implements!(f6e3m2: AnyBitPattern));
  assert!(!implements!(f4e2m1: AnyBitPattern));
  // The words of these are in the order of the target, and their bytes in that of the wire.
  assert!(!implements!(B256: AnyBitPattern));
  assert!(!implements!(B256: NoUninit));
  assert!(!implements!(H256: AnyBitPattern));
  assert!(!implements!(H256: NoUninit));
  assert!(!implements!(FixedBytes<U16>: AnyBitPattern));
  assert!(!implements!(FixedBytes<U16>: NoUninit));
  // An `i16` holds more than four digits.
  assert!(!implements!(Decimal<U2, U2>: AnyBitPattern));
  assert!(!implements!(Rounded<Decimal<U2, U2>, Down>: AnyBitPattern));
  // The compiler lays a `Scaled` out as it likes, and bytes are no pointer: no check helps there.
  assert!(!implements!(Scaled<Price>: CheckedBitPattern));
  assert!(!implements!(Decimal<U20, U20, BoxedUint>: CheckedBitPattern));
  // Zero is no non-zero integer, and an array has no niche for `None`.
  assert!(!implements!(NonZeroUint<U8>: Zeroable));
  assert!(!implements!(NonZeroU256: Zeroable));
  assert!(!implements!(NonZeroI256: Zeroable));
  assert!(!implements!(NonZeroU256: ZeroableInOption));
  assert!(!implements!(NonZeroU7: PodInOption));
  assert!(!implements!(NonZeroI7: PodInOption));
  // Zero bits hold no value but zero.
  assert!(!implements!(NonZeroUint<U0, [u64; 0]>: NoUninit));
  // A `Scaled` has padding.
  assert!(!implements!(Scaled<Price>: NoUninit));
  // So has a run-time decimal: before its scale over 8 and 16 bits, and behind it over 64 and 128.
  assert!(!implements!(DynamicDecimal<U2, i8>: NoUninit));
  assert!(!implements!(DynamicDecimal<U2, i8>: CheckedBitPattern));
  assert!(!implements!(DynamicDecimal<U2, u16>: NoUninit));
  assert!(!implements!(DynamicDecimal<U2, u16>: CheckedBitPattern));
  assert!(!implements!(aliases::D18: NoUninit));
  assert!(!implements!(aliases::D18: CheckedBitPattern));
  assert!(!implements!(DynamicDecimal<U18, u64>: NoUninit));
  assert!(!implements!(aliases::D38: NoUninit));
  assert!(!implements!(aliases::D38: CheckedBitPattern));
  assert!(!implements!(aliases::D76: NoUninit));
  assert!(!implements!(aliases::D76: CheckedBitPattern));
  // Where it has none, its coefficient still has a range.
  assert!(!implements!(DynamicDecimal<U9, i32>: AnyBitPattern));
  assert!(!implements!(Compact: AnyBitPattern));
  // An atomic is a cell.
  #[cfg(target_has_atomic = "8")]
  assert!(!implements!(AtomicU7: NoUninit));
  // Bytes are no pointer.
  assert!(!implements!(BoxedUint: Zeroable));
  assert!(!implements!(BoxedUint: NoUninit));
  assert!(!implements!(FixedHash<U256, Box<[u64; 4]>>: Zeroable));
  assert!(!implements!(NonZeroUint<U256, Box<[u64; 4]>>: NoUninit));
  assert!(!implements!(DynamicDecimal<U76, Int<U256, Box<[u32; 8]>>>: Zeroable));
  assert!(!implements!(DynamicDecimal<U76, Int<U256, Box<[u32; 8]>>>: NoUninit));
  #[cfg(any(feature = "std", feature = "alloc"))]
  assert!(!implements!(karat::GrowableDecimal: Zeroable));
  #[cfg(any(feature = "std", feature = "alloc"))]
  assert!(!implements!(karat::GrowableDecimal: NoUninit));
  // An enum without a fixed representation.
  assert!(!implements!(RoundingMode: Zeroable));
  assert!(!implements!(RoundingMode: NoUninit));
};

/// Asserts that types have the fixed representation that their casts stand on. The lint refuses a
/// struct that is neither `#[repr(transparent)]` nor `#[repr(C)]` as an argument of such a
/// function. Without its attribute a type would mostly keep its size, so no cast would show it.
macro_rules! have_a_fixed_representation {
  ($($type:ty),+ $(,)?) => {$(
    const _: () = {
      #[deny(improper_ctypes_definitions)]
      extern "C" fn _argument(_: $type) {}
    };
  )+};
}

have_a_fixed_representation!(
  Uint<U8>,
  Int<U8>,
  FixedBits<U8>,
  B8,
  H8,
  NonZeroUint<U8, [u8; 1]>,
  NonZeroInt<U8, [u8; 1]>,
  Decimal<U2, U0, i8>,
  f8e4m3,
  Rounded<Decimal<U2, U0, i8>, Down>,
  Wrapping<u8>,
  Saturating<u8>,
  DynamicDecimal<U9, i32>,
  Compact,
);

// A `Scaled` has none. If the lint did not find that, the lines above would say nothing.
const _: () = {
  #[expect(improper_ctypes_definitions)]
  extern "C" fn _argument(_: Scaled<Price>) {}
};

#[test]
fn an_integer_is_the_bytes_of_its_storage() {
  let word = Uint::<U32>::new(0x0102_0304);
  assert_eq!(bytes_of(&word), by_target([4, 3, 2, 1], [1, 2, 3, 4]));
  let negative = Int::<U16>::new(-2);
  assert_eq!(bytes_of(&negative), by_target([0xfe, 0xff], [0xff, 0xfe]));

  // The limbs have one order on every target, and the bytes of a limb have that of the target.
  let limbs = [0x0706_0504_0302_0100, 0x0f0e_0d0c_0b0a_0908];
  let expected = by_target(
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12, 11, 10, 9, 8],
  );
  let unsigned = Uint::<U128, [u64; 2]>::from_limbs(limbs);
  assert_eq!(bytes_of(&unsigned), expected);
  assert_eq!(bytes_of(&FixedBits::from_uint(unsigned)), expected);
  let signed = Int::<U128, [u64; 2]>::from_limbs(limbs);
  assert_eq!(bytes_of(&signed), expected);

  // Limbs of one byte are the integer in little-endian order on every target.
  let bytes = Uint::<U24, [u8; 3]>::from_limbs([1, 2, 3]);
  assert_eq!(bytes_of(&bytes), [1, 2, 3]);
  assert_eq!(bytes.to_le_bytes(), [1, 2, 3]);
}

#[test]
fn every_pattern_of_a_full_width_is_a_value() {
  for byte in 0..=u8::MAX {
    assert_eq!(cast::<u8, Uint<U8>>(byte).value(), byte);
    assert_eq!(cast::<u8, Int<U8>>(byte).value(), byte as i8);
    assert_eq!(cast::<u8, b8>(byte).into_uint().value(), byte);
    assert_eq!(cast::<u8, B8>(byte).to_be_bytes(), [byte]);
    assert_eq!(cast::<u8, H8>(byte).to_be_bytes(), [byte]);
    assert_eq!(cast::<u8, Wrapping<Int<U8>>>(byte).0.value(), byte as i8);

    let option = cast::<u8, Option<NonZeroUint<U8>>>(byte);
    assert_eq!(option.is_none(), byte == 0);
    assert_eq!(option.map_or(0, |value| value.get().value()), byte);
    assert_eq!(cast::<Option<NonZeroUint<U8>>, u8>(option), byte);

    let option = cast::<u8, Option<NonZeroInt<U8>>>(byte);
    assert_eq!(option.is_none(), byte == 0);
    assert_eq!(option.map_or(0, |value| value.get().value()), byte as i8);
    assert_eq!(cast::<Option<NonZeroInt<U8>>, u8>(option), byte);
  }

  let options: &[Option<NonZeroUint<U64>>] = cast_slice(&[0_u64, 7]);
  let seven = NonZeroUint::<U64>::new(Uint::<U64>::new(7));
  assert_eq!(options, [None, seven]);
}

#[test]
fn slices_are_cast_in_place() {
  let mut limbs = [1, 0, 0, 0, u64::MAX, u64::MAX, u64::MAX, u64::MAX];
  let values: &[u256] = cast_slice(&limbs);
  assert_eq!(values, [u256::ONE, u256::MAX]);
  assert_eq!(values.as_ptr().cast::<u64>(), limbs.as_ptr());

  let values: &mut [u256] = cast_slice_mut(&mut limbs);
  values[1] = u256::from_limbs([5, 6, 7, 8]);
  assert_eq!(limbs, [1, 0, 0, 0, 5, 6, 7, 8]);

  let minus_one = i256::from_limbs([u64::MAX; 4]);
  let mut values = [i256::ZERO; 2];
  cast_slice_mut::<i256, u8>(&mut values)[32..].fill(0xff);
  assert_eq!(values, [i256::ZERO, minus_one]);
  bytes_of_mut(&mut values[0]).fill(0xff);
  assert_eq!(values, [minus_one; 2]);

  let bytes = Aligned([0xff; 64]);
  assert_eq!(cast_slice::<u8, u256>(&bytes.0), [u256::MAX; 2]);
  assert_eq!(from_bytes::<b256>(&bytes.0[32..]).into_uint(), u256::MAX);
}

#[test]
fn a_cast_that_does_not_fit_is_refused() {
  let bytes = Aligned([0x11; 40]);
  let value = u256::from_limbs([0x1111_1111_1111_1111; 4]);
  assert_eq!(try_from_bytes::<u256>(&bytes.0[..32]), Ok(&value));
  assert_eq!(
    try_from_bytes::<u256>(&bytes.0[1..33]),
    Err(PodCastError::TargetAlignmentGreaterAndInputNotAligned)
  );
  assert_eq!(
    try_from_bytes::<u256>(&bytes.0[..31]),
    Err(PodCastError::SizeMismatch)
  );
  assert_eq!(
    try_cast_slice::<u8, u256>(&bytes.0[1..33]),
    Err(PodCastError::TargetAlignmentGreaterAndInputNotAligned)
  );
  assert_eq!(
    try_cast_slice::<u8, u256>(&bytes.0),
    Err(PodCastError::OutputSliceWouldHaveSlop)
  );
  assert_eq!(
    try_cast::<u256, u192>(value),
    Err(PodCastError::SizeMismatch)
  );

  // A copy asks for no alignment, and neither does a storage of bytes.
  assert_eq!(pod_read_unaligned::<u256>(&bytes.0[1..33]), value);
  let values: &[Uint<U256, [u8; 32]>] = cast_slice(&bytes.0[1..33]);
  assert_eq!(values, [Uint::<U256, [u8; 32]>::from_limbs([0x11; 32])]);
}

#[test]
fn zero_bits_are_no_bytes() {
  assert!(bytes_of(&u0::ZERO).is_empty());
  assert_eq!(cast::<[u64; 0], u0>([]), u0::ZERO);
  assert_eq!(cast::<[u64; 0], i0>([]), i0::ZERO);
  assert_eq!(cast::<[u64; 0], b0>([]), b0::ZERO);
  assert_eq!(cast::<[u8; 0], FixedHash<U0>>([]), FixedHash::<U0>::ZERO);
  // Three values are no bytes, and no bytes are no value.
  assert!(cast_slice::<u0, u8>(&[u0::ZERO; 3]).is_empty());
  assert!(cast_slice::<u8, FixedBytes<U0>>(&[]).is_empty());
}

#[test]
fn zero_bytes_are_zero() {
  fn check<T: Zeroable + PartialEq + Debug>(zero: T) {
    assert_eq!(T::zeroed(), zero);
  }

  check(u7::ZERO);
  check(i7::ZERO);
  check(Uint::<U200>::ZERO);
  check(Int::<U200, [u8; 25]>::ZERO);
  check(FixedBits::<U12>::ZERO);
  check(FixedBytes::<U12>::ZERO);
  check(H160::ZERO);
  check(H256::ZERO);
  check(Price::ZERO);
  check(Decimal::<U20, U20>::ZERO);
  check(Rounded::<Price, HalfEven>::new(Price::ZERO));
  check(Wrapping(u7::ZERO));
  check(Saturating(i7::ZERO));
  check(None::<NonZeroU7>);
  check(None::<NonZeroI7>);

  let scaled = Scaled::<Price>::zeroed();
  assert_eq!(*scaled.value(), Price::ZERO);
  assert_eq!(scaled.scale(), 0);
}

#[test]
fn zero_bytes_are_a_run_time_zero_at_the_scale_zero() {
  // `==` looks through the scale, so the parts are compared.
  macro_rules! check {
    ($($type:ty),+ $(,)?) => {$(
      let zero = <$type>::zeroed();
      let (coefficient, scale) = zero.into_parts();
      assert!(<$type>::from_parts(coefficient, scale).is_ok_and(|zero| zero.is_zero()));
      assert_eq!((coefficient, scale), <$type>::ZERO.into_parts());
      assert_eq!(scale, 0);
    )+};
  }

  check!(
    DynamicDecimal<U2, i8>,
    DynamicDecimal<U2, u8>,
    DynamicDecimal<U2, i16>,
    DynamicDecimal<U2, u16>,
    DynamicDecimal<U9, i32>,
    DynamicDecimal<U9, u32>,
    aliases::D18,
    DynamicDecimal<U18, u64>,
    aliases::D38,
    DynamicDecimal<U38, u128>,
    Compact,
    DynamicDecimal<U28, Uint<U96, [u32; 3]>>,
    aliases::D76,
    DynamicDecimal<U76, Uint<U256, [u64; 4]>>,
    aliases::D307,
  );
}

#[test]
fn a_nonzero_integer_is_written_as_its_integer() {
  let limbs = [1_u64, 2, 3, 4];
  let value = NonZeroU256::new(u256::from_limbs(limbs)).unwrap();
  assert_eq!(bytes_of(&value), bytes_of(&limbs));
  // A partial width too: every byte of the storage is there.
  let values = [NonZeroI7::MIN, NonZeroI7::MAX];
  assert_eq!(cast_slice::<NonZeroI7, i8>(&values), [-64, 63]);
}

/// `10^digits - 1` in limbs, least significant first, computed with the native integers.
fn nines<const N: usize>(digits: u32) -> [u64; N] {
  let mut limbs = [0_u64; N];
  for _ in 0..digits {
    let mut carry = 9_u128;
    for limb in &mut limbs {
      let wide = u128::from(*limb) * 10 + carry;
      *limb = wide as u64;
      carry = wide >> 64;
    }
    assert_eq!(carry, 0);
  }
  limbs
}

/// The integer above the one in `limbs`.
fn next_up<const N: usize>(limbs: &[u64; N]) -> [u64; N] {
  let mut limbs = *limbs;
  for limb in &mut limbs {
    *limb = limb.wrapping_add(1);
    if *limb != 0 {
      break;
    }
  }
  limbs
}

/// Coefficients in limbs with a sign. In range are the largest and the smallest one of `digits`
/// digits, and zero. Out of range are the integer above, the one below, and the largest and the
/// smallest value of the storage.
fn signed_limits<const N: usize>(digits: u32) -> ([[u64; N]; 3], [[u64; N]; 4]) {
  let largest = nines::<N>(digits);
  // In two's complement `!x` is `-x - 1`.
  let below = largest.map(|limb| !limb);
  let mut min = [0_u64; N];
  min[N - 1] = 1 << 63;
  let max = min.map(|limb| !limb);
  (
    [largest, [0; N], next_up(&below)],
    [next_up(&largest), below, max, min],
  )
}

/// As [`signed_limits`], without a sign: zero is the smallest coefficient, and the smallest value
/// of the storage.
fn unsigned_limits<const N: usize>(digits: u32) -> ([[u64; N]; 2], [[u64; N]; 2]) {
  let largest = nines::<N>(digits);
  ([largest, [0; N]], [next_up(&largest), [u64::MAX; N]])
}

/// Reads coefficients as values of `D`, each from its bytes and several as a slice: those of
/// `inside` are values, and those of `outside` are refused.
fn check_reads<D, R>(inside: &[R], outside: &[R])
where
  D: CheckedBitPattern + NoUninit + Debug + PartialEq,
  R: NoUninit,
{
  let name = core::any::type_name::<D>();
  let values = checked::try_cast_slice::<u8, D>(cast_slice(inside)).expect(name);
  assert_eq!(values.as_ptr().cast::<R>(), inside.as_ptr(), "{name}");
  let (read, written) = (cast_slice::<D, u8>(values), cast_slice::<R, u8>(inside));
  assert_eq!(read, written, "{name}");
  for (value, coefficient) in values.iter().zip(inside) {
    let read = checked::try_from_bytes::<D>(bytes_of(coefficient));
    assert_eq!(read, Ok(value), "{name}");
  }

  let refused = CheckedCastError::InvalidBitPattern;
  for coefficient in outside {
    let read = checked::try_from_bytes::<D>(bytes_of(coefficient));
    assert_eq!(read, Err(refused), "{name}");
    // Behind a coefficient that is a value, it refuses the slice.
    let slice = [inside[0], *coefficient];
    let read = checked::try_cast_slice::<R, D>(&slice);
    assert_eq!(read, Err(refused), "{name}");
  }
}

#[test]
fn a_decimal_is_read_where_its_coefficient_is_in_range() {
  use karat::typenum::{
    U1, U4, U9, U18, U19, U38, U57, U76, U77, U96, U115, U134, U153, U154, U173, U192, U211, U230,
    U231, U250, U269, U288, U307, U308, U320, U384, U448, U512, U576, U640, U704, U768, U832, U896,
    U960, U1024, Unsigned,
  };

  // At the most digits that the storage holds, as integral and as fraction digits, and at two
  // digits, whose limits are far from those of the storage.
  macro_rules! check {
    ($repr:ty, $widest:ident, $limits:expr) => {
      let limits = $limits;
      let (inside, outside) = limits($widest::U32);
      check_reads::<Decimal<$widest, U0, $repr>, _>(&inside, &outside);
      check_reads::<Decimal<U0, $widest, $repr>, _>(&inside, &outside);
      check_reads::<Rounded<Decimal<$widest, U0, $repr>, Down>, _>(&inside, &outside);
      let (inside, outside) = limits(2);
      check_reads::<Decimal<U1, U1, $repr>, _>(&inside, &outside);
    };
  }

  macro_rules! check_native {
    ($($signed:ident $signed_widest:ident, $unsigned:ident $unsigned_widest:ident);+ $(;)?) => {$(
      check!($signed, $signed_widest, |digits| {
        let largest = $signed::pow(10, digits) - 1;
        (
          [largest, 0, -largest],
          [largest + 1, -largest - 1, $signed::MAX, $signed::MIN],
        )
      });
      check!($unsigned, $unsigned_widest, |digits| {
        let largest = $unsigned::pow(10, digits) - 1;
        ([largest, 0], [largest + 1, $unsigned::MAX])
      });
    )+};
  }

  macro_rules! check_wide {
    ($($limbs:literal $bits:ident: $signed_widest:ident, $unsigned_widest:ident);+ $(;)?) => {$(
      check!(Int<$bits, [u64; $limbs]>, $signed_widest, signed_limits::<$limbs>);
      check!(Uint<$bits, [u64; $limbs]>, $unsigned_widest, unsigned_limits::<$limbs>);
    )+};
  }

  check_native!(i8 U2, u8 U2; i16 U4, u16 U4; i32 U9, u32 U9; i64 U18, u64 U19; i128 U38, u128 U38);
  check_wide!(
    3 U192: U57, U57;
    4 U256: U76, U77;
    5 U320: U96, U96;
    6 U384: U115, U115;
    7 U448: U134, U134;
    8 U512: U153, U154;
    9 U576: U173, U173;
    10 U640: U192, U192;
    11 U704: U211, U211;
    12 U768: U230, U231;
    13 U832: U250, U250;
    14 U896: U269, U269;
    15 U960: U288, U288;
    16 U1024: U307, U308;
  );
}

#[test]
fn a_column_of_decimals_is_read_in_place() {
  let prices = [dec!(64250.5 as Price), Price::MIN, Price::MAX];
  let max = 999_999_999_999_999_999_i64;
  let coefficients = [6_425_050_000_000, -max, max];
  let mut file = Aligned([0; 24]);
  for (bytes, coefficient) in file.0.as_chunks_mut::<8>().0.iter_mut().zip(coefficients) {
    *bytes = coefficient.to_ne_bytes();
  }
  let read = checked::try_cast_slice::<u8, Price>(&file.0);
  assert_eq!(read, Ok(&prices[..]));
  let read = checked::try_from_bytes::<Price>(&file.0[8..16]);
  assert_eq!(read, Ok(&Price::MIN));

  // The address and the length are looked at before the range.
  let read = checked::try_from_bytes::<Price>(&file.0[1..9]);
  let misplaced = PodCastError::TargetAlignmentGreaterAndInputNotAligned;
  assert_eq!(read, Err(CheckedCastError::PodCastError(misplaced)));
  let read = checked::try_cast_slice::<u8, Price>(&file.0[..20]);
  let slop = PodCastError::OutputSliceWouldHaveSlop;
  assert_eq!(read, Err(CheckedCastError::PodCastError(slop)));

  // A copy asks for no alignment.
  let mut shifted = [0; 9];
  shifted[1..].copy_from_slice(&max.to_ne_bytes());
  let read = checked::try_pod_read_unaligned::<Price>(&shifted[1..]);
  assert_eq!(read, Ok(Price::MAX));

  // What is written through the slice is in the file.
  let column = checked::try_cast_slice_mut::<u8, Price>(&mut file.0).unwrap();
  column[1] = Price::ZERO;
  assert_eq!(file.0[8..16], [0; 8]);
}

#[test]
fn a_decimal_is_written_as_its_coefficient_and_read_with_a_check() {
  let prices = [dec!(64250.5 as Price), Price::MIN, Price::MAX, Price::ZERO];
  let coefficients: &[i64] = cast_slice(&prices);
  let max = 999_999_999_999_999_999_i64;
  assert_eq!(coefficients, [6_425_050_000_000, -max, max, 0]);
  for (price, coefficient) in prices.iter().zip(coefficients) {
    assert_eq!(Price::from_repr(*coefficient), Some(*price));
  }
  assert_eq!(Price::from_repr(max + 1), None);

  let wide = dec!(-1 as Decimal<U20, U20>);
  let coefficient = wide.into_repr();
  assert_eq!(bytes_of(&wide), bytes_of(coefficient.as_limbs()));
  let rounded = Rounded::<Price, Down>::new(prices[0]);
  assert_eq!(bytes_of(&rounded), bytes_of(&prices[0]));
}

#[test]
fn a_float_is_the_bits_of_its_storage() {
  // One, a NaN with a payload, and `-0`.
  let bits = [0x3f80_u16, 0x7fa5, 0x8000];
  let values: &[bf16] = cast_slice(&bits);
  for (value, bits) in values.iter().zip(bits) {
    assert_eq!(value.to_bits(), bits);
  }
  assert_eq!(cast_slice::<bf16, u16>(values), bits);
  // Zero bytes are `+0`, also in a format that leaves bits of its storage unused.
  assert_eq!(f80::zeroed().to_bits(), 0);
  assert_eq!(f6e2m3::zeroed().to_bits(), 0);
}

#[test]
fn a_byte_sequence_is_in_wire_order() {
  let wire: [u8; 40] = core::array::from_fn(|index| index as u8);
  let addresses: &[H160] = cast_slice(&wire);
  assert_eq!(addresses.len(), 2);
  assert_eq!(addresses[0].to_be_bytes(), wire[..20]);
  assert_eq!(addresses[1].to_be_bytes(), wire[20..]);

  // A sequence of 32 bytes names the storage of bytes, since its default one holds words.
  let wire: [u8; 32] = core::array::from_fn(|index| index as u8);
  let hash = HashBytesArray::<32>::from_be_bytes(wire);
  assert_eq!(bytes_of(&hash), wire);
  assert_eq!(from_bytes::<HashBytesArray<32>>(&wire), &hash);
  assert_eq!(bytes_of(&FixedBytesArray::<32>::from_be_bytes(wire)), wire);
  assert_eq!(H256::from_be_bytes(wire).to_be_bytes(), hash.to_be_bytes());
}

#[test]
fn a_wrapper_wraps_in_place() {
  let mut values = [u256::ONE, u256::MAX];
  let wrapping = Wrapping::<u256>::wrap_slice_mut(&mut values);
  wrapping[1] += Wrapping(u256::ONE);
  assert_eq!(values, [u256::ONE, u256::ZERO]);

  let bytes = B160::repeat_byte(0xab);
  assert_eq!(H160::wrap_ref(&bytes).as_fixed_bytes(), &bytes);
  assert_eq!(b256::peel(b256::wrap(u256::MAX)), u256::MAX);

  let prices = [dec!(0.25 as Price), dec!(-3 as Price)];
  let rounded = Rounded::<Price, HalfEven>::wrap_slice(&prices);
  assert_eq!(rounded[1].as_inner(), &prices[1]);
  assert_eq!(Rounded::<Price, HalfEven>::peel_slice(rounded), prices);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn the_heap_functions_take_the_types() {
  use ::bytemuck::allocation::{TransparentWrapperAlloc, zeroed_vec};
  use karat::traits::FromLimbs;

  let values = vec![BoxedUint::from_limbs([1, 2, 3, 4]); 3];
  let block = values.as_ptr();
  let bits = FixedBits::<U256, Box<[u64; 4]>>::wrap_vec(values);
  assert_eq!(bits.as_ptr().cast::<BoxedUint>(), block);
  assert_eq!(bits[2].as_uint(), &BoxedUint::from_limbs([1, 2, 3, 4]));

  assert_eq!(zeroed_vec::<u256>(5), [u256::ZERO; 5]);
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "8"))]
#[test]
fn a_zeroed_table_of_atomics_loads_zero() {
  use core::sync::atomic::Ordering;

  let cells = ::bytemuck::allocation::zeroed_vec::<AtomicU7>(4);
  for cell in &cells {
    assert_eq!(cell.load(Ordering::Relaxed), u7::ZERO);
  }
}

#[test]
fn a_run_time_decimal_is_its_coefficient_and_then_its_scale() {
  type Nine = DynamicDecimal<U9, i32>;

  let values = [
    Nine::from_parts(-150, 2).unwrap(),
    Nine::from_parts(0, i32::MIN).unwrap(),
    Nine::from_parts(999_999_999, i32::MAX).unwrap(),
  ];
  let mut words = [-150, 2, 0, i32::MIN, 999_999_999, i32::MAX];
  assert_eq!(cast_slice::<Nine, i32>(&values), words);
  let read = checked::try_cast_slice::<i32, Nine>(&words).unwrap();
  assert_eq!(read.as_ptr().cast::<i32>(), words.as_ptr());
  for (read, value) in read.iter().zip(values) {
    assert_eq!(read.into_parts(), value.into_parts());
  }

  // What is written through the slice is in the words.
  let column = checked::try_cast_slice_mut::<i32, Nine>(&mut words).unwrap();
  column[1] = Nine::from_parts(-7, -1).unwrap();
  assert_eq!(words, [-150, 2, -7, -1, 999_999_999, i32::MAX]);

  // `10^28 - 1`, the least significant limb first.
  let largest = [0x0FFF_FFFF, 0x3E25_0261, 0x204F_CE5E];
  let coefficient = Int::<U96, [u32; 3]>::from_limbs(largest);
  let value = Compact::from_parts(coefficient, -4).unwrap();
  let [low, middle, high] = largest;
  let words = [low, middle, high, (-4_i32).cast_unsigned()];
  assert_eq!(size_of::<Compact>(), 16);
  assert_eq!(cast_slice::<Compact, u32>(&[value]), words);

  // A copy asks for no alignment.
  let mut shifted = [0; 17];
  shifted[1..].copy_from_slice(cast_slice(&words));
  let read = checked::try_pod_read_unaligned::<Compact>(&shifted[1..]).unwrap();
  assert_eq!(read.into_parts(), value.into_parts());
}

/// Coefficients in limbs of 32 bits, the least significant first. In range are the largest one of
/// `digits` digits, zero and, with a sign, the smallest one. Out of range are the integers next to
/// them, and the largest and the smallest value of the storage.
fn limits_in_words<const N: usize>(digits: u32, signed: bool) -> (Vec<[u32; N]>, Vec<[u32; N]>) {
  let mut largest = [0_u32; N];
  for _ in 0..digits {
    let mut carry = 9_u64;
    for limb in &mut largest {
      let wide = u64::from(*limb) * 10 + carry;
      *limb = wide as u32;
      carry = wide >> 32;
    }
    assert_eq!(carry, 0);
  }
  let next_up = |mut limbs: [u32; N]| {
    for limb in &mut limbs {
      *limb = limb.wrapping_add(1);
      if *limb != 0 {
        break;
      }
    }
    limbs
  };
  if !signed {
    return (vec![largest, [0; N]], vec![next_up(largest), [u32::MAX; N]]);
  }
  // In two's complement `!x` is `-x - 1`.
  let below = largest.map(|limb| !limb);
  let mut min = [0; N];
  min[N - 1] = 1 << 31;
  let max = min.map(|limb: u32| !limb);
  (
    vec![largest, [0; N], next_up(below)],
    vec![next_up(largest), below, max, min],
  )
}

/// Reads coefficients of `N` limbs, each with a scale behind it, as values of `D`: those of
/// `inside` are values at every scale, and those of `outside` are refused at every scale.
fn check_dynamic_reads<D, const N: usize>((inside, outside): (Vec<[u32; N]>, Vec<[u32; N]>))
where
  D: CheckedBitPattern + NoUninit + VariableScale,
  D::Repr: NoUninit,
{
  let name = core::any::type_name::<D>();
  let refused = CheckedCastError::InvalidBitPattern;
  for scale in [0, 2, -1, i32::MIN, i32::MAX] {
    let memory = |coefficient: &[u32; N]| [&coefficient[..], &[scale.cast_unsigned()]].concat();

    let words: Vec<u32> = inside.iter().flat_map(memory).collect();
    let values = checked::try_cast_slice::<u32, D>(&words).expect(name);
    assert_eq!(cast_slice::<D, u32>(values), words, "{name}");
    for (value, coefficient) in values.iter().zip(&inside) {
      let (read, its_scale) = (*value).into_parts();
      let coefficient = cast_slice::<u32, u8>(coefficient);
      assert_eq!((bytes_of(&read), its_scale), (coefficient, scale), "{name}");
    }

    for coefficient in &outside {
      let words = memory(coefficient);
      let read = checked::try_from_bytes::<D>(cast_slice(&words));
      assert_eq!(read.err(), Some(refused), "{name}");
      // Behind one that is a value, it refuses the slice.
      let words = [memory(&inside[0]), words].concat();
      let read = checked::try_cast_slice::<u32, D>(&words);
      assert_eq!(read.err(), Some(refused), "{name}");
    }
  }
}

#[test]
fn a_run_time_decimal_is_read_where_its_coefficient_is_in_range() {
  use karat::typenum::{U47, U48, U57, U160, U192, U298, U307, U308, U992, U1024, Unsigned};

  // At the most digits that the storage holds, and at two, whose limits are far from those of the
  // storage.
  macro_rules! check {
    ($(
      $limbs:literal: $signed:ty, $signed_widest:ident; $unsigned:ty, $unsigned_widest:ident
    );+ $(;)?) => {$(
      check!(@one $limbs, $signed, $signed_widest, true);
      check!(@one $limbs, $unsigned, $unsigned_widest, false);
    )+};
    (@one $limbs:literal, $repr:ty, $widest:ident, $sign:literal) => {
      let limits = limits_in_words::<$limbs>;
      check_dynamic_reads::<DynamicDecimal<$widest, $repr>, $limbs>(limits($widest::U32, $sign));
      check_dynamic_reads::<DynamicDecimal<U2, $repr>, $limbs>(limits(2, $sign));
    };
  }

  check!(
    1: i32, U9; u32, U9;
    1: Int<U32, [u32; 1]>, U9; Uint<U32, [u32; 1]>, U9;
    3: Int<U96, [u32; 3]>, U28; Uint<U96, [u32; 3]>, U28;
    4: Int<U128, [u32; 4]>, U38; Uint<U128, [u32; 4]>, U38;
    5: Int<U160, [u32; 5]>, U47; Uint<U160, [u32; 5]>, U48;
    6: Int<U192, [u32; 6]>, U57; Uint<U192, [u32; 6]>, U57;
    31: Int<U992, [u32; 31]>, U298; Uint<U992, [u32; 31]>, U298;
    32: Int<U1024, [u32; 32]>, U307; Uint<U1024, [u32; 32]>, U308;
  );
}
