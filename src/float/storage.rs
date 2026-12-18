//! The storage trait implementations and inherent `const fn`s of [`Float`] for each native
//! unsigned integer and array of unsigned limbs.

use super::{
  Float,
  format::{BinaryFormat, FloatCore, FloatLayout, FloatRepr, FloatValues, Spec, Values},
  word,
};
use crate::{LimbArray, TryNewError, WholeBytes, int};

/// Panics when `from_bits` receives a storage value with a bit set at index `BITS` or above.
#[cold]
#[track_caller]
pub(crate) const fn bits_out_of_range() -> ! {
  panic!("the bits do not fit in `BITS` bits")
}

macro_rules! float_storage_methods {
  ($repr:ty, $fits:expr, $zero_extend:expr, $write_bytes:expr, $checked_read_bytes:expr, $wrapping_read_bytes:expr) => {
    /// Returns the bit pattern of the float in its storage, with every bit at index
    /// [`BITS`](Self::BITS) or above cleared.
    #[must_use]
    #[inline]
    pub const fn to_bits(&self) -> $repr {
      self.repr
    }

    /// Creates a float from its bit pattern in the storage.
    ///
    /// # Panics
    ///
    /// Panics in every build if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
    #[must_use]
    #[inline]
    #[track_caller]
    pub const fn from_bits(bits: $repr) -> Self {
      if $fits(bits, Self::BITS) {
        Self::wrap(bits)
      } else {
        bits_out_of_range()
      }
    }

    /// Creates a float from its bit pattern in the storage, or returns [`TryNewError`] if any bit
    /// at index [`BITS`](Self::BITS) or above is set in `bits`.
    #[must_use]
    #[inline]
    pub const fn try_from_bits(bits: $repr) -> Result<Self, TryNewError> {
      if $fits(bits, Self::BITS) {
        Ok(Self::wrap(bits))
      } else {
        Err(TryNewError::new(Self::BITS))
      }
    }

    /// Creates a float from the low [`BITS`](Self::BITS) bits of `bits`, clearing every bit at
    /// index `BITS` or above.
    #[must_use]
    #[inline]
    pub const fn wrapping_from_bits(bits: $repr) -> Self {
      Self::wrap($zero_extend(bits, Self::BITS))
    }

    /// Returns the encoding as a byte array in little-endian order: the `ceil(BITS / 8)` low
    /// bytes, with any bits above [`BITS`](Self::BITS) in the most significant byte cleared.
    #[must_use]
    #[inline]
    pub const fn to_le_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, false);
      bytes
    }

    /// Returns the encoding as a byte array in big-endian order: the bytes of
    /// [`to_le_bytes`](Self::to_le_bytes) in reverse order.
    #[must_use]
    #[inline]
    pub const fn to_be_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, true);
      bytes
    }

    /// Returns the encoding as a byte array in the byte order of the target:
    /// [`to_be_bytes`](Self::to_be_bytes) on a big-endian target and
    /// [`to_le_bytes`](Self::to_le_bytes) on a little-endian one.
    #[must_use]
    #[inline]
    pub const fn to_ne_bytes<const L: usize>(&self) -> [u8; L]
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      let mut bytes = [0u8; L];
      $write_bytes(self.repr, &mut bytes, cfg!(target_endian = "big"));
      bytes
    }

    /// Creates a float from its little-endian bytes, or returns `None` if a bit above
    /// [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_le_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, false, Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its big-endian bytes, or returns `None` if a bit above
    /// [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_be_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, true, Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its bytes in the byte order of the target, or returns `None` if a bit
    /// above [`BITS`](Self::BITS) is set in the most significant byte.
    #[must_use]
    #[inline]
    pub const fn checked_from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
    {
      match $checked_read_bytes(&bytes, cfg!(target_endian = "big"), Self::BITS) {
        Some(repr) => Some(Self::wrap(repr)),
        None => None,
      }
    }

    /// Creates a float from its little-endian bytes, for formats whose width is a whole number of
    /// bytes.
    #[must_use]
    #[inline]
    pub const fn from_le_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(&bytes, false, Self::BITS))
    }

    /// Creates a float from its big-endian bytes, for formats whose width is a whole number of
    /// bytes.
    #[must_use]
    #[inline]
    pub const fn from_be_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(&bytes, true, Self::BITS))
    }

    /// Creates a float from its bytes in the byte order of the target, for formats whose width is
    /// a whole number of bytes.
    #[must_use]
    #[inline]
    pub const fn from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Self
    where
      u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
    {
      Self::wrap($wrapping_read_bytes(
        &bytes,
        cfg!(target_endian = "big"),
        Self::BITS,
      ))
    }
  };
}

macro_rules! float_storage {
  ($repr:ident) => {
    impl FloatCore for $repr {
      type Values<F: Spec> = Values<F, $repr>;
    }

    impl FloatRepr for $repr {}

    impl<F: Spec> FloatValues<$repr> for Values<F, $repr> {
      const ZERO: $repr = word::zero::<F>() as $repr;
      const NEG_ZERO: $repr = word::neg_zero::<F>() as $repr;
      const ONE: $repr = word::one::<F>() as $repr;
      const NEG_ONE: $repr = word::neg_one::<F>() as $repr;
      const MAX: $repr = word::max::<F>() as $repr;
      const MIN: $repr = word::min::<F>() as $repr;
      const MIN_POSITIVE: $repr = word::min_positive::<F>() as $repr;
      const MIN_POSITIVE_SUBNORMAL: $repr = word::min_positive_subnormal::<F>() as $repr;
      const MAX_SUBNORMAL: $repr = word::max_subnormal::<F>() as $repr;
      const EPSILON: $repr = word::epsilon::<F>() as $repr;
      const NAN: $repr = word::nan::<F>() as $repr;
      const INFINITY: $repr = word::infinity::<F>() as $repr;
      const NEG_INFINITY: $repr = word::neg_infinity::<F>() as $repr;
    }

    impl<E, M, C> Float<E, M, C, $repr>
    where
      (E, M, C): FloatLayout<$repr>,
    {
      float_storage_methods!(
        $repr,
        int::$repr::fits_bits,
        int::$repr::zero_extend,
        int::$repr::write_bytes,
        int::$repr::checked_read_bytes,
        int::$repr::wrapping_read_bytes
      );
    }
  };
  ([$limb:ident; N], $layer:ident) => {
    impl<const N: usize> FloatCore for [$limb; N] {
      type Values<F: Spec> = Values<F, [$limb; N]>;
    }

    impl<const N: usize> FloatRepr for [$limb; N] {}

    impl<F: Spec, const N: usize> FloatValues<[$limb; N]> for Values<F, [$limb; N]> {
      const ZERO: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::zero::<F>().to_le_bytes(), false, 0);
      const NEG_ZERO: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_zero::<F>().to_le_bytes(), false, 0);
      const ONE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::one::<F>().to_le_bytes(), false, 0);
      const NEG_ONE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_one::<F>().to_le_bytes(), false, 0);
      const MAX: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::max::<F>().to_le_bytes(), false, 0);
      const MIN: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::min::<F>().to_le_bytes(), false, 0);
      const MIN_POSITIVE: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::min_positive::<F>().to_le_bytes(), false, 0);
      const MIN_POSITIVE_SUBNORMAL: [$limb; N] = int::unsigned::$layer::read_bytes(
        &word::min_positive_subnormal::<F>().to_le_bytes(),
        false,
        0,
      );
      const MAX_SUBNORMAL: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::max_subnormal::<F>().to_le_bytes(), false, 0);
      const EPSILON: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::epsilon::<F>().to_le_bytes(), false, 0);
      const NAN: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::nan::<F>().to_le_bytes(), false, 0);
      const INFINITY: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::infinity::<F>().to_le_bytes(), false, 0);
      const NEG_INFINITY: [$limb; N] =
        int::unsigned::$layer::read_bytes(&word::neg_infinity::<F>().to_le_bytes(), false, 0);
    }

    impl<E, M, C, const N: usize> Float<E, M, C, [$limb; N]>
    where
      (E, M, C): FloatLayout<[$limb; N]>,
    {
      /// Returns the bit pattern of the float in its storage, least significant limb first, with
      /// every bit at index [`BITS`](Self::BITS) or above cleared.
      #[must_use]
      #[inline]
      pub const fn to_bits(&self) -> [$limb; N] {
        self.repr
      }

      /// Creates a float from its bit pattern in the storage, least significant limb first.
      ///
      /// # Panics
      ///
      /// Panics in every build if any bit at index [`BITS`](Self::BITS) or above is set in `bits`.
      #[must_use]
      #[inline]
      #[track_caller]
      pub const fn from_bits(bits: [$limb; N]) -> Self {
        if int::unsigned::$layer::fits_bits(&bits, Self::BITS) {
          Self::wrap(bits)
        } else {
          bits_out_of_range()
        }
      }

      /// Creates a float from its bit pattern in the storage, least significant limb first, or
      /// returns [`TryNewError`] if any bit at index [`BITS`](Self::BITS) or above is set in
      /// `bits`.
      #[must_use]
      #[inline]
      pub const fn try_from_bits(bits: [$limb; N]) -> Result<Self, TryNewError> {
        if int::unsigned::$layer::fits_bits(&bits, Self::BITS) {
          Ok(Self::wrap(bits))
        } else {
          Err(TryNewError::new(Self::BITS))
        }
      }

      /// Creates a float from the low [`BITS`](Self::BITS) bits of `bits`, clearing every bit at
      /// index `BITS` or above.
      #[must_use]
      #[inline]
      pub const fn wrapping_from_bits(bits: [$limb; N]) -> Self {
        Self::wrap(int::unsigned::$layer::zero_extend(&bits, Self::BITS))
      }

      /// Returns the encoding as a byte array in little-endian order: the `ceil(BITS / 8)` low
      /// bytes, with any bits above [`BITS`](Self::BITS) in the most significant byte cleared.
      #[must_use]
      #[inline]
      pub const fn to_le_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, false);
        bytes
      }

      /// Returns the encoding as a byte array in big-endian order: the bytes of
      /// [`to_le_bytes`](Self::to_le_bytes) in reverse order.
      #[must_use]
      #[inline]
      pub const fn to_be_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, true);
        bytes
      }

      /// Returns the encoding as a byte array in the byte order of the target:
      /// [`to_be_bytes`](Self::to_be_bytes) on a big-endian target and
      /// [`to_le_bytes`](Self::to_le_bytes) on a little-endian one.
      #[must_use]
      #[inline]
      pub const fn to_ne_bytes<const L: usize>(&self) -> [u8; L]
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        let mut bytes = [0u8; L];
        int::unsigned::$layer::write_bytes(&self.repr, &mut bytes, cfg!(target_endian = "big"));
        bytes
      }

      /// Creates a float from its little-endian bytes, or returns `None` if a bit above
      /// [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_le_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(&bytes, false, Self::BITS) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its big-endian bytes, or returns `None` if a bit above
      /// [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_be_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(&bytes, true, Self::BITS) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its bytes in the byte order of the target, or returns `None` if a
      /// bit above [`BITS`](Self::BITS) is set in the most significant byte.
      #[must_use]
      #[inline]
      pub const fn checked_from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Option<Self>
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
      {
        match int::unsigned::$layer::checked_read_bytes(
          &bytes,
          cfg!(target_endian = "big"),
          Self::BITS,
        ) {
          Some(repr) => Some(Self::wrap(repr)),
          None => None,
        }
      }

      /// Creates a float from its little-endian bytes, for formats whose width is a whole number
      /// of bytes.
      #[must_use]
      #[inline]
      pub const fn from_le_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          false,
          Self::BITS,
        ))
      }

      /// Creates a float from its big-endian bytes, for formats whose width is a whole number of
      /// bytes.
      #[must_use]
      #[inline]
      pub const fn from_be_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          true,
          Self::BITS,
        ))
      }

      /// Creates a float from its bytes in the byte order of the target, for formats whose width
      /// is a whole number of bytes.
      #[must_use]
      #[inline]
      pub const fn from_ne_bytes<const L: usize>(bytes: [u8; L]) -> Self
      where
        u8: LimbArray<<(E, M, C) as BinaryFormat>::Bits, Array = [u8; L]>,
        <(E, M, C) as BinaryFormat>::Bits: WholeBytes,
      {
        Self::wrap(int::unsigned::$layer::wrapping_read_bytes(
          &bytes,
          cfg!(target_endian = "big"),
          Self::BITS,
        ))
      }
    }
  };
}

float_storage!(u8);
float_storage!(u16);
float_storage!(u32);
float_storage!(u64);
float_storage!(u128);
float_storage!([u8; N], b8);
float_storage!([u16; N], b16);
float_storage!([u32; N], b32);
float_storage!([u64; N], b64);
float_storage!([u128; N], b128);
