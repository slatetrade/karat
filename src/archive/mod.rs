//! An archive that passes `rkyv::access` can still hold an invalid price. Call `checked()?`
//! before relying on a value. Deserialization and `try_to_native` perform the same checks.

use core::{cmp::Ordering, fmt, hash::Hasher, marker::PhantomData};

use rkyv::{
  Archive, Deserialize, Place, Portable, Serialize,
  bytecheck::CheckBytes,
  munge::munge,
  rancor::{Fallible, Source},
};
use zerocopy::IntoBytes;

use crate::layout::Token;
pub(crate) use pack::Pack;

mod bytes;
mod decimal;
mod float;
mod integer;
mod mode;
mod pack;
mod view;
mod wrappers;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

/// Why archived bytes cannot represent the requested value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ArchiveError {
  /// The byte count differs from the width of the field.
  #[error("incorrect archived field length")]
  Length,
  /// Unused bits do not have the required zero or sign extension.
  #[error("noncanonical high bits in archived value")]
  HighBits,
  /// All bits of a nonzero integer are zero.
  #[error("zero in an archived nonzero integer")]
  Zero,
  /// The decimal coefficient exceeds the range of the declared digits.
  #[error("archived decimal coefficient out of range")]
  Coefficient,
  /// An unrecognized rounding mode.
  #[error("invalid archived rounding mode")]
  Mode,
}

impl ArchiveError {
  /// Whether the field has the wrong length.
  #[must_use]
  pub const fn is_length(&self) -> bool {
    matches!(self, Self::Length)
  }

  /// Whether the high bits are invalid.
  #[must_use]
  pub const fn is_high_bits(&self) -> bool {
    matches!(self, Self::HighBits)
  }

  /// Whether a nonzero integer was zero.
  #[must_use]
  pub const fn is_zero(&self) -> bool {
    matches!(self, Self::Zero)
  }

  /// Whether the coefficient was out of range.
  #[must_use]
  pub const fn is_coefficient(&self) -> bool {
    matches!(self, Self::Coefficient)
  }

  /// Whether the rounding mode was unknown.
  #[must_use]
  pub const fn is_mode(&self) -> bool {
    matches!(self, Self::Mode)
  }
}

/// A karat value with a fixed-size, alignment-one archive. This trait is sealed.
///
/// In storage-generic code use a bound such as `Uint<B, R>: ArchiveValue`. It includes the
/// type-level calculation of the byte count at widths beyond the native byte-array table.
/// The archive of that integer is [`ArchivedValue<Uint<B, R>>`](crate::ArchivedValue).
/// Use `T: ArchiveValue<Order = Ordering> + Ord` to sort [`CheckedValue`]s.
///
/// Wrappers only accept other karat archive values. A foreign field could contain a pointer.
///
/// ```compile_fail
/// fn accepts<T: rkyv::Archive>() {}
/// accepts::<karat::Wrapping<u64>>();
/// ```
pub trait ArchiveValue: Codec {
  /// `Ordering` for exact values and modes, `Option<Ordering>` for floats. A mode only
  /// uses the result for equality.
  type Order: Into<Option<Ordering>>;
}

#[doc(hidden)]
impl<T: Codec> ArchiveValue for T {
  type Order = T::Comparison;
}

// Only the blanket impl above relates the two types. An equality on the supertrait
// would also define Comparison through Order, making the projections recursive.
const fn order<T: Codec>(value: T::Comparison) -> <T as ArchiveValue>::Order {
  value
}

/// Seals `ArchiveValue`. Only the writer and checked borrows may call operations whose
/// arguments must be canonical. Token prevents calls from a downstream generic bound.
pub trait Codec: Sized {
  /// Byte count, independent of the capacity of the storage.
  type Len: Pack<u8>;
  /// Only floating-point comparisons can be unordered on checked inputs.
  type Comparison: Into<Option<Ordering>>;

  /// Fill exactly one field, in wire order.
  fn write_field(&self, out: Place<Bytes<Self>>, token: Token);
  /// Check the length before inspecting high bits, a coefficient or a tag.
  fn validate_field(bytes: &[u8], token: Token) -> Result<(), ArchiveError>;
  /// Materialize a validated field.
  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError>;
  /// Compare two validated fields.
  fn compare_fields(a: &[u8], b: &[u8], token: Token) -> Self::Comparison;
  /// Compare a validated field with the native value.
  fn compare_value(a: &[u8], b: &Self, token: Token) -> Self::Comparison;
  /// Hash a validated field as its native type does.
  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
    core::hash::Hash::hash(bytes, state);
  }
  /// Format a validated field without constructing a heap storage.
  fn fmt_field(bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, token: Token) -> fmt::Result;
}

type Bytes<T> = <<T as Codec>::Len as Pack<u8>>::Out;

fn format_value<T: fmt::Debug + fmt::Display>(
  value: &T,
  debug: bool,
  f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
  if debug {
    fmt::Debug::fmt(value, f)
  } else {
    fmt::Display::fmt(value, f)
  }
}

/// The inline archive of `T`. **Passing `rkyv::access` does not establish that the bytes
/// represent a value of `T`.** Call `checked()?` before using a price.
///
/// Every bit pattern is readable. `as_bytes()` borrows the original bytes. `checked()` returns a
/// [`CheckedValue`] or an [`ArchiveError`]. `try_to_native()` validates and copies the value.
/// Put the archive on the left when comparing with a native value, as in `*raw == expected`.
/// Comparisons with invalid bytes give `false` for equality and `None` for ordering, even
/// against the same bytes. Debug prints `<invalid karat value>`. Only a checked view offers
/// value display, total ordering and hashing where supported.
///
/// A seal cannot replace the field or expose its bytes mutably.
///
/// ```compile_fail
/// use karat::{ArchivedValue, u7};
/// use rkyv::seal::Seal;
///
/// fn overwrite(field: Seal<'_, ArchivedValue<u7>>) {
///   let _ = field.unseal();
/// }
/// ```
///
/// Raw archives cannot be keys in a hash table.
///
/// ```compile_fail
/// fn key<T: core::hash::Hash + Eq>() {}
/// key::<karat::ArchivedValue<karat::u7>>();
/// ```
pub type ArchivedValue<T> = PackedValue<T, Bytes<T>>;

/// The payload parameter is private to the integration. An arbitrary portable field could
/// have invalid bit patterns, so callers can only name the payload selected by the codec.
#[derive(Portable, CheckBytes)]
#[bytecheck(crate = rkyv::bytecheck)]
#[repr(transparent)]
pub struct PackedValue<T, A> {
  payload: A,
  kind: PhantomData<fn() -> T>,
}

/// A borrow of the validated bytes of `T`. The bytes stay in the archive.
///
/// Compare to a native value with the view on the left, as in `raw.checked()? > limit`.
/// Equality, ordering and hashing follow `T`, including the rules for signed zeros, NaNs
/// and the presentation scale of a decimal. Formatting a wide integer uses the stack space
/// of the inline integer and its digits.
pub struct CheckedValue<'a, T> {
  bytes: &'a [u8],
  kind: PhantomData<fn() -> T>,
}

impl<T> Clone for CheckedValue<'_, T> {
  #[inline]
  fn clone(&self) -> Self {
    *self
  }
}

impl<T> Copy for CheckedValue<'_, T> {}

impl<T: ArchiveValue> ArchivedValue<T> {
  /// Borrows the entire field, including any invalid bits.
  #[must_use]
  pub fn as_bytes(&self) -> &[u8] {
    self.payload.as_bytes()
  }

  /// Validates the value without allocating. The decimal range check reads the inline
  /// coefficient, at most 128 bytes.
  ///
  /// Returns an [`ArchiveError`] if the bytes do not encode a value of `T`.
  pub fn checked(&self) -> Result<CheckedValue<'_, T>, ArchiveError> {
    let bytes = self.as_bytes();
    T::validate_field(bytes, Token::new())?;
    Ok(CheckedValue {
      bytes,
      kind: PhantomData,
    })
  }

  /// Checks the value and copies it into native storage. A heap result owns a fresh allocation.
  pub fn try_to_native(&self) -> Result<T, ArchiveError> {
    self.checked()?.try_to_native()
  }
}

impl<'a, T: ArchiveValue> CheckedValue<'a, T> {
  /// Borrows the validated bytes in archive order.
  #[must_use]
  pub const fn as_bytes(&self) -> &'a [u8] {
    self.bytes
  }

  /// Copies into native storage using the same checked readers as the archive.
  pub fn try_to_native(&self) -> Result<T, ArchiveError> {
    T::read_field(self.bytes, Token::new())
  }
}

impl<T: ArchiveValue, D: Fallible + ?Sized> Deserialize<T, D> for ArchivedValue<T>
where
  D::Error: Source,
{
  fn deserialize(&self, _: &mut D) -> Result<T, D::Error> {
    self.try_to_native().map_err(D::Error::new)
  }
}

// The pack writer calls the producer once per byte, in order. Its count is fixed by the
// native value's type. Only the payload is written, since the other field has size zero.
fn write_bytes<T: Codec>(out: Place<Bytes<T>>, byte: impl Fn(usize) -> u8) {
  let mut i = 0;
  <T::Len as Pack<u8>>::write(out, &mut || {
    let value = byte(i);
    i += 1;
    value
  });
}

macro_rules! archives {
  ($([$($p:ident),+] $ty:ty),+ $(,)?) => {$(
    archives!(one [$($p),+] $ty where ArchiveValue);
  )+};
  (one [$($p:ident),*] $ty:ty $(where $bound:ident)?) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "rkyv")))]
    impl<$($p),*> Archive for $ty $(where Self: $bound)? {
      type Archived = ArchivedValue<Self>;
      type Resolver = ();

      fn resolve(&self, _: (), out: Place<Self::Archived>) {
        munge!(let PackedValue { payload, kind: _ } = out);
        <Self as Codec>::write_field(self, payload, Token::new());
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "rkyv")))]
    impl<$($p,)* S: Fallible + ?Sized> Serialize<S> for $ty $(where Self: $bound)? {
      fn serialize(&self, _: &mut S) -> Result<(), S::Error> {
        Ok(())
      }
    }
  };
}

use crate::{
  Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, Float, Int, NonZeroInt, NonZeroUint,
  Rounded, RoundingMode, Saturating, Scaled, Uint, Wrapping,
};

archives!(
  [B, R] Uint<B, R>,
  [B, R] Int<B, R>,
  [B, R] NonZeroUint<B, R>,
  [B, R] NonZeroInt<B, R>,
  [B, R] FixedBits<B, R>,
  [B, R] FixedBytes<B, R>,
  [B, R] FixedHash<B, R>,
  [I, F, R] Decimal<I, F, R>,
  [D, R] DynamicDecimal<D, R>,
  [I, F, R] Scaled<Decimal<I, F, R>>,
  [T, P] Rounded<T, P>,
  [T] Wrapping<T>,
  [T] Saturating<T>,
  [E, M, C, R] Float<E, M, C, R>,
);
archives!(one [] RoundingMode);
