//! The aliases of [`super`] that the crate root re-exports: every alias of the module but `f16`
//! and `f128`.

use typenum::{U, U0, U1, U2, U3, U4, U5, U7, U8, U15, U64, U2048, U4096};

use crate::{FiniteOnly, Float, Int, NanOnly, NonZeroInt, NonZeroUint, Uint, X87};

native_alias_table!(native_aliases);

wide_alias_table!(wide_aliases);

/// An unsigned 0-bit integer, stored in `[u64; 0]`: it holds only 0 and is zero-sized.
pub type u0 = Uint<U0, [u64; 0]>;

/// A signed 0-bit integer, stored in `[u64; 0]`: it holds only 0 and is zero-sized.
pub type i0 = Int<U0, [u64; 0]>;

/// A 2048-bit unsigned integer, stored in 32 64-bit limbs.
pub type u2048 = Uint<U2048, [u64; 32]>;

/// A 4096-bit unsigned integer, stored in 64 64-bit limbs.
pub type u4096 = Uint<U4096, [u64; 64]>;

/// A 2048-bit signed integer, stored in 32 64-bit limbs in two's complement.
pub type i2048 = Int<U2048, [u64; 32]>;

/// A 4096-bit signed integer, stored in 64 64-bit limbs in two's complement.
pub type i4096 = Int<U4096, [u64; 64]>;

/// A non-zero unsigned 2048-bit integer, stored in `[u64; 32]`.
pub type NonZeroU2048 = NonZeroUint<U2048, [u64; 32]>;

/// A non-zero unsigned 4096-bit integer, stored in `[u64; 64]`.
pub type NonZeroU4096 = NonZeroUint<U4096, [u64; 64]>;

/// A non-zero signed 2048-bit integer, stored in `[u64; 32]` in two's complement.
pub type NonZeroI2048 = NonZeroInt<U2048, [u64; 32]>;

/// A non-zero signed 4096-bit integer, stored in `[u64; 64]` in two's complement.
pub type NonZeroI4096 = NonZeroInt<U4096, [u64; 64]>;

/// A bfloat16 floating-point number: 1 sign, 8 exponent and 7 significand bits (precision 8),
/// stored in a `u16`, with the exponent range of `f32`.
///
/// Bias 127; largest finite `(2 - 2^-7) * 2^127` (about `3.39e38`), smallest normal `2^-126`,
/// smallest subnormal `2^-133`. Has infinities and NaNs, quiet when the top significand bit is
/// set.
pub type bf16 = Float<U8, U7>;

/// An x87 double-extended floating-point number (Intel SDM vol. 1 §4.2.2, §8.2.2): 1 sign, 15
/// exponent and 64 significand bits with an explicit integer bit `J` at bit 63 (precision 64),
/// stored in a `u128` (x86-64's 16-byte `long double` layout).
///
/// Bias 16383; largest finite `(2 - 2^-63) * 2^16383`, smallest normal `2^-16382`, smallest
/// subnormal `2^-16445`. Has infinities (`exponent = 32767, J = 1, F = 0`) and NaNs (`exponent =
/// 32767, J = 1, F != 0`, quiet when bit 62 is set). Pseudo-denormals (`exponent = 0, J = 1`) read
/// as the normal value `1.F * 2^-16382` and are not canonical; unnormals (`1 <= exponent <= 32766,
/// J = 0`), pseudo-infinities (`exponent = 32767, J = 0, F = 0`) and pseudo-NaNs (`exponent =
/// 32767, J = 0, F != 0`) are unsupported encodings that behave as signaling NaNs and are not
/// canonical.
///
/// For other C layouts, use `Float<U15, U64, X87, [u8; 10]>` for the packed 10-byte layout or
/// `Float<U15, U64, X87, [u32; 3]>` for the 12-byte i386 System V layout.
pub type f80 = Float<U15, U64, X87>;

/// An OCP OFP8 E4M3 (revision 1.0) floating-point number: 1 sign, 4 exponent and 3 significand
/// bits (precision 4), stored in a `u8`.
///
/// Bias 7; largest finite `448` (`0x7e`), smallest normal `2^-6`, smallest subnormal `2^-9`. Has
/// no infinity and one quiet NaN per sign (`S.1111.111`, `0x7f` and `0xff`) with a zero payload.
pub type f8e4m3 = Float<U4, U3, NanOnly>;

/// An OCP OFP8 E5M2 (revision 1.0) floating-point number: 1 sign, 5 exponent and 2 significand
/// bits (precision 3), stored in a `u8`.
///
/// Bias 15; largest finite `57344` (`0x7b`), smallest normal `2^-14`, smallest subnormal `2^-16`.
/// Has infinities (`S.11111.00`), signaling NaNs (`S.11111.01`) and quiet NaNs (`S.11111.10` and
/// `S.11111.11`).
pub type f8e5m2 = Float<U5, U2>;

/// An OCP MX FP6 E2M3 (v1.0) floating-point number: 1 sign, 2 exponent and 3 significand bits
/// (precision 4), stored in the low 6 bits of a `u8`.
///
/// Bias 1; largest finite `7.5` (`0x1f`), smallest normal `1`, smallest subnormal `0.125`. Has no
/// infinity and no NaN.
pub type f6e2m3 = Float<U2, U3, FiniteOnly>;

/// An OCP MX FP6 E3M2 (v1.0) floating-point number: 1 sign, 3 exponent and 2 significand bits
/// (precision 3), stored in the low 6 bits of a `u8`.
///
/// Bias 3; largest finite `28` (`0x1f`), smallest normal `0.25`, smallest subnormal `0.0625`. Has
/// no infinity and no NaN.
pub type f6e3m2 = Float<U3, U2, FiniteOnly>;

/// An OCP MX FP4 E2M1 (v1.0) floating-point number: 1 sign, 2 exponent and 1 significand bit
/// (precision 2), stored in the low 4 bits of a `u8`.
///
/// Bias 1; largest finite `6` (`0x7`), smallest normal `1`, smallest subnormal `0.5`. Has no
/// infinity and no NaN.
pub type f4e2m1 = Float<U2, U1, FiniteOnly>;
