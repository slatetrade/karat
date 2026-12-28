//! Each set bit of the byte count contributes one chunk, smallest first. For example,
//! 13 bytes take a byte, a four-byte array and an eight-byte array. The count need not
//! fit in the length table of the native arrays.

use core::ops::{Add, Shr};

use rkyv::{
  Place, Portable, api::low::LowValidator, bytecheck::CheckBytes, munge::munge, rancor::Failure,
  traits::NoUndef,
};
use typenum::{B0, B1, Shright, Sum, U1, U3, U7, UInt, UTerm};
use zerocopy::{FromBytes, Immutable, IntoBytes, Unaligned};

/// With alignment one in both fields, the C layout has neither a gap nor tail padding.
#[derive(Portable, CheckBytes, IntoBytes, Immutable, Unaligned)]
#[bytecheck(crate = rkyv::bytecheck)]
#[repr(C)]
pub struct Join<H, R> {
  head: H,
  rest: R,
}

/// The count in bytes of a bit width. Shift before converting to a machine integer.
pub trait ByteLen {
  /// The rounded-up number of bytes.
  type Count: Pack<u8>;
}

impl<B> ByteLen for B
where
  B: Add<U7>,
  Sum<B, U7>: Shr<U3>,
  Shright<Sum<B, U7>, U3>: Pack<u8>,
{
  type Count = Shright<Sum<B, U7>, U3>;
}

/// A count of chunks of type `C`, starting with `u8` and doubling on each descent.
pub trait Pack<C> {
  /// The contiguous sequence of chunks without length or padding.
  type Out: Portable
    + IntoBytes
    + Immutable
    + Unaligned
    + for<'a> CheckBytes<LowValidator<'a, Failure>>;

  /// Consume the bytes from first to last, once each.
  fn write(out: Place<Self::Out>, next: &mut impl FnMut() -> u8);
}

impl<C> Pack<C> for UTerm {
  type Out = [u8; 0];

  fn write(out: Place<Self::Out>, _: &mut impl FnMut() -> u8) {
    out.write([]);
  }
}

// Only u8 and nested arrays of u8 reach this writer. Join itself needs neither
// NoUndef nor FromBytes. Its two fields are projected separately instead.
fn chunk<C: FromBytes + IntoBytes + NoUndef>(out: Place<C>, next: &mut impl FnMut() -> u8) {
  let mut value: C = zerocopy::FromZeros::new_zeroed();
  for byte in value.as_mut_bytes() {
    *byte = next();
  }
  out.write(value);
}

// Stop at one so even the type of an array twice as large as the last chunk is unnecessary.
impl<C> Pack<C> for U1
where
  C: Portable + IntoBytes + Immutable + Unaligned + NoUndef + FromBytes,
  C: for<'a> CheckBytes<LowValidator<'a, Failure>>,
{
  type Out = C;

  fn write(out: Place<C>, next: &mut impl FnMut() -> u8) {
    chunk::<C>(out, next);
  }
}

impl<U, X, C> Pack<C> for UInt<UInt<U, X>, B0>
where
  UInt<U, X>: Pack<[C; 2]>,
{
  type Out = <UInt<U, X> as Pack<[C; 2]>>::Out;

  fn write(out: Place<Self::Out>, next: &mut impl FnMut() -> u8) {
    <UInt<U, X> as Pack<[C; 2]>>::write(out, next);
  }
}

impl<U, X, C> Pack<C> for UInt<UInt<U, X>, B1>
where
  C: Portable + IntoBytes + Immutable + Unaligned + NoUndef + FromBytes,
  C: for<'a> CheckBytes<LowValidator<'a, Failure>>,
  UInt<U, X>: Pack<[C; 2]>,
{
  type Out = Join<C, <UInt<U, X> as Pack<[C; 2]>>::Out>;

  fn write(out: Place<Self::Out>, next: &mut impl FnMut() -> u8) {
    munge!(let Join { head, rest } = out);
    chunk::<C>(head, next);
    <UInt<U, X> as Pack<[C; 2]>>::write(rest, next);
  }
}
