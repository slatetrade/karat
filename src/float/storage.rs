//! The storage trait implementations and inherent `const fn`s of [`Float`] for each native
//! unsigned integer and array of unsigned limbs.

use super::{
  Float,
  format::{FloatCore, FloatLayout, FloatRepr, FloatValues, Spec, Values},
  word,
};
use crate::int;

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
      /// Returns the bit pattern of the float in its storage, with every bit at index
      /// [`BITS`](Self::BITS) or above cleared.
      #[must_use]
      #[inline]
      pub const fn to_bits(&self) -> $repr {
        self.repr
      }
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
