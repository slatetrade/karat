use core::{
  cmp::Ordering,
  fmt,
  hash::{Hash, Hasher},
};

use rkyv::Place;
use typenum::U;

use super::{ArchiveError, Bytes, CheckedValue, Codec, pack::Pack, write_bytes};
use crate::{
  Decimal, DynamicDecimal, FixedDecimal, InlineStorage, Layout, Scaled, Storage, VariableScale,
  decimal::FixedRow,
  layout::{InlineCore, Token},
};

/// Only concrete inline twins appear here. Their integer widths fill the storage, so every
/// pattern is a coefficient, though it might exceed the decimal's declared digits.
pub trait Coefficient: InlineStorage {
  /// Bytes of a coefficient.
  type Len: Pack<u8>;
  /// Bytes of a coefficient followed by a scale.
  type ScaledLen: Pack<u8>;

  /// Write to a slice of exactly the coefficient size.
  fn write_le(&self, dst: &mut [u8]);
  /// Read a full-width coefficient, ignoring a following scale if present.
  fn read_le(bytes: &[u8]) -> Self;
}

macro_rules! coefficients {
  ($kind:ident: $($ty:ty),+ $(,)?) => {$(
    impl Coefficient for $ty {
      type Len = U<{ size_of::<$ty>() }>;
      type ScaledLen = U<{ size_of::<$ty>() + 2 }>;

      coefficients!(@methods $kind);
    }
  )+};
  (@methods native) => {
    fn write_le(&self, dst: &mut [u8]) {
      dst.copy_from_slice(&self.to_le_bytes());
    }

    fn read_le(bytes: &[u8]) -> Self {
      Self::from_le_bytes(core::array::from_fn(|i| bytes[i]))
    }
  };
  (@methods wide) => {
    fn write_le(&self, dst: &mut [u8]) {
      for (part, limb) in dst.chunks_exact_mut(8).zip(self.as_limbs()) {
        part.copy_from_slice(&limb.to_le_bytes());
      }
    }

    fn read_le(bytes: &[u8]) -> Self {
      Self::from_limbs(core::array::from_fn(|i| {
        u64::from_le_bytes(core::array::from_fn(|j| bytes[8 * i + j]))
      }))
    }
  };
}

coefficients!(native: i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);
coefficients!(wide:
  crate::i192, crate::i256, crate::i320, crate::i384, crate::i448, crate::i512, crate::i576,
  crate::i640, crate::i704, crate::i768, crate::i832, crate::i896, crate::i960, crate::i1024,
  crate::u192, crate::u256, crate::u320, crate::u384, crate::u448, crate::u512, crate::u576,
  crate::u640, crate::u704, crate::u768, crate::u832, crate::u896, crate::u960, crate::u1024,
);

fn check<I, F, R>(bytes: &[u8], scaled: bool) -> Result<(), ArchiveError>
where
  (I, F): Layout<R>,
  R: Storage,
  R::Inline: Coefficient,
{
  let width = size_of::<R::Inline>();
  if bytes.len() != width + if scaled { 2 } else { 0 } {
    return Err(ArchiveError::Length);
  }
  // Compare with both limits in the twin. Taking the absolute value could overflow at MIN.
  let coeff = R::Inline::read_le(bytes);
  if !InlineCore::within_layout::<(I, F), R>(&coeff, Token::new()) {
    return Err(ArchiveError::Coefficient);
  }
  Ok(())
}

impl<I, F, R> Codec for Decimal<I, F, R>
where
  (I, F): Layout<R> + Layout<R::Inline>,
  R: Storage,
  R::Inline: Coefficient,
{
  type Len = <R::Inline as Coefficient>::Len;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
    let mut bytes = [0; 128];
    self
      .repr
      .twin(token)
      .write_le(&mut bytes[..size_of::<R::Inline>()]);
    write_bytes::<Self>(out, |i| bytes[i]);
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    check::<I, F, R>(bytes, false)
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    Ok(Self::from_coeff(R::from_twin(
      R::Inline::read_le(bytes),
      token,
    )))
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    R::Inline::read_le(a).cmp(&R::Inline::read_le(b))
  }

  fn compare_value(a: &[u8], b: &Self, token: Token) -> Ordering {
    R::Inline::read_le(a).cmp(&b.repr.twin(token))
  }

  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
    Hash::hash(&R::Inline::read_le(bytes), state);
  }

  fn fmt_field(bytes: &[u8], _: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    let value = Decimal::<I, F, R::Inline>::from_coeff(R::Inline::read_le(bytes));
    fmt::Display::fmt(&value, f)
  }
}

// The last two bytes of a checked Scaled are always present, even for a one-byte coefficient.
const fn scale(bytes: &[u8]) -> u16 {
  u16::from_le_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]])
}

impl<I, F, R> CheckedValue<'_, Scaled<Decimal<I, F, R>>> {
  /// The minimum number of fraction digits to display, including any beyond the decimal's
  /// fraction count. Comparisons and hashing ignore it.
  #[must_use]
  pub const fn scale(&self) -> u16 {
    scale(self.bytes)
  }
}

impl<I, F, R> Codec for Scaled<Decimal<I, F, R>>
where
  (I, F): Layout<R> + Layout<R::Inline>,
  R: Storage,
  R::Inline: Coefficient,
  Decimal<I, F, R::Inline>: FixedDecimal,
{
  type Len = <R::Inline as Coefficient>::ScaledLen;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, token: Token) {
    let mut bytes = [0; 128 + 2];
    let width = size_of::<R::Inline>();
    self.value().repr.twin(token).write_le(&mut bytes[..width]);
    bytes[width..width + 2].copy_from_slice(&self.scale().to_le_bytes());
    write_bytes::<Self>(out, |i| bytes[i]);
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    check::<I, F, R>(bytes, true)
  }

  fn read_field(bytes: &[u8], token: Token) -> Result<Self, ArchiveError> {
    let value = Decimal::from_coeff(R::from_twin(R::Inline::read_le(bytes), token));
    Ok(Self::new(value, scale(bytes)))
  }

  fn compare_fields(a: &[u8], b: &[u8], token: Token) -> Ordering {
    Decimal::<I, F, R>::compare_fields(a, b, token)
  }

  fn compare_value(a: &[u8], b: &Self, token: Token) -> Ordering {
    Decimal::<I, F, R>::compare_value(a, b.value(), token)
  }

  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, token: Token) {
    Decimal::<I, F, R>::hash_field(bytes, state, token);
  }

  fn fmt_field(bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    let value = Decimal::<I, F, R::Inline>::from_coeff(R::Inline::read_le(bytes));
    super::format_value(&Scaled::new(value, scale(bytes)), debug, f)
  }
}

// The last four bytes of a checked DynamicDecimal are always present.
const fn dynamic_scale(bytes: &[u8]) -> i32 {
  let n = bytes.len();
  i32::from_le_bytes([bytes[n - 4], bytes[n - 3], bytes[n - 2], bytes[n - 1]])
}

impl<D, R> CheckedValue<'_, DynamicDecimal<D, R>> {
  /// The signed decimal scale `s`, where the value is `coefficient * 10^(-s)`. Comparisons and
  /// hashing go by numeric value and ignore scale (`1.5 == 1.50`).
  #[must_use]
  pub const fn scale(&self) -> i32 {
    dynamic_scale(self.bytes)
  }
}

impl<D, R> Codec for DynamicDecimal<D, R>
where
  Self: VariableScale + FixedRow,
{
  type Len = <Self as FixedRow>::ArchiveLen;
  type Comparison = Ordering;

  fn write_field(&self, out: Place<Bytes<Self>>, _: Token) {
    let mut bytes = [0u8; 128 + 4];
    let width = Self::COEFF_BYTES;
    self.write_coeff_le(&mut bytes[..width]);
    bytes[width..width + 4].copy_from_slice(&self.scale().to_le_bytes());
    write_bytes::<Self>(out, |i| bytes[i]);
  }

  fn validate_field(bytes: &[u8], _: Token) -> Result<(), ArchiveError> {
    let width = Self::COEFF_BYTES;
    if bytes.len() != width + 4 {
      return Err(ArchiveError::Length);
    }
    Self::validate_coeff_le(&bytes[..width]).map_err(|_| ArchiveError::Coefficient)
  }

  fn read_field(bytes: &[u8], _: Token) -> Result<Self, ArchiveError> {
    let width = Self::COEFF_BYTES;
    Ok(Self::from_validated_coeff_le(
      &bytes[..width],
      dynamic_scale(bytes),
    ))
  }

  fn compare_fields(a: &[u8], b: &[u8], _: Token) -> Ordering {
    Self::cmp_archive_fields(a, b)
  }

  fn compare_value(a: &[u8], b: &Self, _: Token) -> Ordering {
    Self::cmp_archive_value(a, b)
  }

  fn hash_field<H: Hasher>(bytes: &[u8], state: &mut H, _: Token) {
    Self::hash_archive_field(bytes, state);
  }

  fn fmt_field(bytes: &[u8], debug: bool, f: &mut fmt::Formatter<'_>, _: Token) -> fmt::Result {
    Self::fmt_archive_field(bytes, debug, f)
  }
}

/// `GrowableDecimal` intentionally omits `rkyv::Archive`: an `ArchivedValue` has a fixed width and
/// holds no pointer. Archive a growable decimal's `Display` text or `borsh` bytes instead.
///
/// ```compile_fail,E0277
/// fn accepts<T: rkyv::Archive>() {}
/// accepts::<karat::GrowableDecimal>();
/// ```
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
mod growable_not_archived {}
