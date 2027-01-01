//! These functions must type-check for an unknown storage using only the public bounds.

use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, EncodeLike, MaxEncodedLen};
use typenum::{U2, U9};

use crate::{
  Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, HalfEven, Int, NonZeroInt,
  NonZeroUint, Rounded, RoundingMode, Saturating, Scaled, Uint, VariableScale, Wrapping,
  traits::{
    BytesRepr, FitsBits, FitsBytes, IntRepr, Layout, NonZeroIntRepr, NonZeroUintRepr, Storage,
    UintRepr,
  },
};

fn codec<T: EncodeLike + MaxEncodedLen + DecodeWithMemTracking>(value: &T) {
  let bytes = value.encode();
  assert_eq!(bytes.len(), T::max_encoded_len());
  let mut input = bytes.as_slice();
  let back = T::decode(&mut input).unwrap();
  assert!(input.is_empty());
  assert_eq!(back.encode(), bytes);
}

fn unsigned<B: FitsBits<R>, R: UintRepr>(value: Uint<B, R>) {
  codec(&value);
  codec(&FixedBits::from_uint(value));
}

fn signed<B: FitsBits<R>, R: IntRepr>(value: &Int<B, R>) {
  codec(value);
}

fn nonzero_unsigned<B: FitsBits<R::Integer>, R: NonZeroUintRepr>(value: &NonZeroUint<B, R>) {
  codec(value);
}

fn nonzero_signed<B: FitsBits<R::Integer>, R: NonZeroIntRepr>(value: &NonZeroInt<B, R>) {
  codec(value);
}

fn bytes<B: FitsBytes<R>, R: BytesRepr>(value: FixedBytes<B, R>) {
  codec(&value);
  codec(&FixedHash::from_fixed_bytes(value));
}

fn decimal<I, F, R>(value: Decimal<I, F, R>)
where
  R: Storage,
  (I, F): Layout<R>,
{
  codec(&value);
  codec(&Scaled::new(value, 17));
}

fn dynamic<D, R>(value: &DynamicDecimal<D, R>)
where
  DynamicDecimal<D, R>: VariableScale,
{
  fn check_bounds<T: EncodeLike + DecodeWithMemTracking>() {}
  check_bounds::<DynamicDecimal<D, R>>();
  let bytes = value.encode();
  let mut input = bytes.as_slice();
  let back = DynamicDecimal::<D, R>::decode(&mut input).unwrap();
  assert!(input.is_empty());
  assert_eq!(back.encode(), bytes);
}

#[test]
fn public_storage_bounds_suffice() {
  unsigned(Uint::<U9>::MAX);
  signed(&Int::<U9>::MIN);
  nonzero_unsigned(&NonZeroUint::<U9>::MAX);
  nonzero_signed(&NonZeroInt::<U9>::MIN);
  bytes(FixedBytes::<U9>::try_from_slice(&[1, 2]).unwrap());
  decimal(Decimal::<U2, U2>::MIN);
  decimal(Decimal::<U2, U2, crate::u256>::MAX);
  dynamic(&DynamicDecimal::<U9, i32>::from_parts(-42, 2).unwrap());
  #[cfg(any(feature = "std", feature = "alloc"))]
  dynamic(&crate::GrowableDecimal::<U9>::parse("-42.50").unwrap());
  codec(&RoundingMode::HalfEven);
}

// Check each direction separately. Encoding needs neither decoding nor a maximum length,
// and the policy is unconstrained even when the inner value is a decimal.
#[test]
fn wrappers_only_need_the_corresponding_inner_trait() {
  fn encoding<V: Encode, P>() {
    fn accepts<T: EncodeLike>() {}
    accepts::<Rounded<V, P>>();
    accepts::<Wrapping<V>>();
    accepts::<Saturating<V>>();
  }
  fn decoding<V: Decode, P>() {
    fn accepts<T: Decode>() {}
    accepts::<Rounded<V, P>>();
    accepts::<Wrapping<V>>();
    accepts::<Saturating<V>>();
  }
  fn tracking<V: DecodeWithMemTracking, P>() {
    fn accepts<T: DecodeWithMemTracking>() {}
    accepts::<Rounded<V, P>>();
    accepts::<Wrapping<V>>();
    accepts::<Saturating<V>>();
  }
  fn maximum<V: MaxEncodedLen, P>() {
    fn accepts<T: MaxEncodedLen>() {}
    accepts::<Rounded<V, P>>();
    accepts::<Wrapping<V>>();
    accepts::<Saturating<V>>();
  }
  type Price = Decimal<U2, U2>;
  encoding::<Price, HalfEven>();
  decoding::<Price, HalfEven>();
  tracking::<Price, HalfEven>();
  maximum::<Price, HalfEven>();
}
