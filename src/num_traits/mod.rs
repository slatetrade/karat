//! `num-traits` (`0.2`, `no_std`) implementations for karat's numeric types.
//!
//! - [`Uint`](crate::Uint) and [`Int`](crate::Int) implement the identity, bound, checked,
//!   Euclidean, saturating, wrapping, exponentiation, and primitive conversion traits across every
//!   inline and heap storage, with `ConstZero`, `ConstOne`, and `AsPrimitive` on inline `Copy`
//!   storages.
//! - [`Wrapping`](crate::Wrapping) and [`Saturating`](crate::Saturating) forward the identity,
//!   bound, numeric, sign, wrapping/saturating arithmetic, exponentiation, and primitive
//!   conversion traits. `WrappingShl` and `WrappingShr` are omitted on `karat::Wrapping` because
//!   its shift operators accept `u32` shift counts rather than `usize`.
//! - Bare [`Decimal`](crate::Decimal) and [`Scaled`](crate::Scaled) implement every trait that
//!   does not require closed in-type `*`, `/`, or `%` (`Zero`, `ConstZero`, `Bounded`,
//!   `CheckedAdd`, `CheckedSub`, `CheckedNeg`, `Saturating`, `SaturatingAdd`, `SaturatingSub`,
//!   `ToPrimitive`, and `FromPrimitive`).
//! - [`Rounded`](crate::Rounded) adds the closed-ring traits (`One`, `ConstOne`, `Num`, `Signed`,
//!   `Unsigned`, `CheckedMul`, `CheckedDiv`, `CheckedRem`, `SaturatingMul`, and `Pow<u32>`) under
//!   its static rounding policy `P`, independent of the `maths` feature.
//! - [`FixedBits`](crate::FixedBits), [`FixedBytes`](crate::FixedBytes), and
//!   [`FixedHash`](crate::FixedHash) intentionally omit `Zero` and `ConstZero` because
//!   `num_traits::Zero` requires `core::ops::Add<Self, Output = Self>`, which these non-numeric
//!   bit and byte containers deliberately do not implement.

mod decimal;
mod integer;
mod wrappers;
