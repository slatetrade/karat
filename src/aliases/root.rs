//! The aliases of [`super`] that the crate root re-exports: every alias of the module but `f16`,
//! `f128`, and `D18` through `D307`.

use typenum::{
  U, U0, U1, U2, U3, U4, U5, U7, U8, U15, U16, U20, U24, U32, U40, U48, U56, U64, U72, U80, U88,
  U96, U104, U112, U120, U128, U160, U192, U224, U256, U264, U320, U384, U448, U512, U520, U768,
  U1024, U2048, U4096,
};

use crate::{
  FiniteOnly, FixedBits, FixedBytes, FixedHash, Float, Int, NanOnly, NonZeroInt, NonZeroUint, Uint,
  X87,
};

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

/// A 0-bit bit array, stored in `[u64; 0]`: it holds only `0x` and is zero-sized.
pub type b0 = FixedBits<U0, [u64; 0]>;

/// A 1-bit bit array, stored in a `u8`.
pub type b1 = FixedBits<U1, u8>;

/// An 8-bit bit array, stored in a `u8`.
pub type b8 = FixedBits<U8, u8>;

/// A 16-bit bit array, stored in a `u16`.
pub type b16 = FixedBits<U16, u16>;

/// A 32-bit bit array, stored in a `u32`.
pub type b32 = FixedBits<U32, u32>;

/// A 64-bit bit array, stored in a `u64`.
pub type b64 = FixedBits<U64, u64>;

/// A 128-bit bit array, stored in a `u128`.
pub type b128 = FixedBits<U128, u128>;

/// A 160-bit (20-byte) bit array, stored in `[u64; 3]`.
pub type b160 = FixedBits<U160, [u64; 3]>;

/// A 192-bit (24-byte) bit array, stored in `[u64; 3]`.
pub type b192 = FixedBits<U192, [u64; 3]>;

/// A 256-bit (32-byte) bit array, stored in `[u64; 4]`.
pub type b256 = FixedBits<U256, [u64; 4]>;

/// A 320-bit (40-byte) bit array, stored in `[u64; 5]`.
pub type b320 = FixedBits<U320, [u64; 5]>;

/// A 384-bit (48-byte) bit array, stored in `[u64; 6]`.
pub type b384 = FixedBits<U384, [u64; 6]>;

/// A 448-bit (56-byte) bit array, stored in `[u64; 7]`.
pub type b448 = FixedBits<U448, [u64; 7]>;

/// A 512-bit (64-byte) bit array, stored in `[u64; 8]`.
pub type b512 = FixedBits<U512, [u64; 8]>;

/// A 768-bit (96-byte) bit array, stored in `[u64; 12]`.
pub type b768 = FixedBits<U768, [u64; 12]>;

/// A 1024-bit (128-byte) bit array, stored in `[u64; 16]`.
pub type b1024 = FixedBits<U1024, [u64; 16]>;

/// A 2048-bit (256-byte) bit array, stored in `[u64; 32]`.
pub type b2048 = FixedBits<U2048, [u64; 32]>;

/// A 4096-bit (512-byte) bit array, stored in `[u64; 64]`.
pub type b4096 = FixedBits<U4096, [u64; 64]>;

/// An 8-bit (1-byte) big-endian byte sequence, stored in a `u8`.
pub type B8 = FixedBytes<U8, u8>;

/// A 16-bit (2-byte) big-endian byte sequence, stored in a `u16`.
pub type B16 = FixedBytes<U16, u16>;

/// A 24-bit (3-byte) big-endian byte sequence, stored in a `u32`.
pub type B24 = FixedBytes<U24, u32>;

/// A 32-bit (4-byte) big-endian byte sequence, stored in a `u32`.
pub type B32 = FixedBytes<U32, u32>;

/// A 40-bit (5-byte) big-endian byte sequence, stored in a `u64`.
pub type B40 = FixedBytes<U40, u64>;

/// A 48-bit (6-byte) big-endian byte sequence, stored in a `u64`.
pub type B48 = FixedBytes<U48, u64>;

/// A 56-bit (7-byte) big-endian byte sequence, stored in a `u64`.
pub type B56 = FixedBytes<U56, u64>;

/// A 64-bit (8-byte) big-endian byte sequence, stored in a `u64`.
pub type B64 = FixedBytes<U64, u64>;

/// A 72-bit (9-byte) big-endian byte sequence, stored in a `u128`.
pub type B72 = FixedBytes<U72, u128>;

/// An 80-bit (10-byte) big-endian byte sequence, stored in a `u128`.
pub type B80 = FixedBytes<U80, u128>;

/// An 88-bit (11-byte) big-endian byte sequence, stored in a `u128`.
pub type B88 = FixedBytes<U88, u128>;

/// A 96-bit (12-byte) big-endian byte sequence, stored in a `u128`.
pub type B96 = FixedBytes<U96, u128>;

/// A 104-bit (13-byte) big-endian byte sequence, stored in a `u128`.
pub type B104 = FixedBytes<U104, u128>;

/// A 112-bit (14-byte) big-endian byte sequence, stored in a `u128`.
pub type B112 = FixedBytes<U112, u128>;

/// A 120-bit (15-byte) big-endian byte sequence, stored in a `u128`.
pub type B120 = FixedBytes<U120, u128>;

/// A 128-bit (16-byte) big-endian byte sequence, stored in a `u128`.
pub type B128 = FixedBytes<U128, u128>;

/// A 160-bit (20-byte) big-endian byte sequence, stored in `[u8; 20]` (`align = 1`, zero padding).
pub type B160 = FixedBytes<U160, [u8; 20]>;

/// A 192-bit (24-byte) big-endian byte sequence, stored in `[u64; 3]`.
pub type B192 = FixedBytes<U192, [u64; 3]>;

/// A 224-bit (28-byte) big-endian byte sequence, stored in `[u8; 28]` (`align = 1`, zero padding).
pub type B224 = FixedBytes<U224, [u8; 28]>;

/// A 256-bit (32-byte) big-endian byte sequence, stored in `[u64; 4]`.
pub type B256 = FixedBytes<U256, [u64; 4]>;

/// A 264-bit (33-byte) big-endian byte sequence, stored in `[u8; 33]` (`align = 1`, zero padding).
pub type B264 = FixedBytes<U264, [u8; 33]>;

/// A 320-bit (40-byte) big-endian byte sequence, stored in `[u64; 5]`.
pub type B320 = FixedBytes<U320, [u64; 5]>;

/// A 384-bit (48-byte) big-endian byte sequence, stored in `[u64; 6]`.
pub type B384 = FixedBytes<U384, [u64; 6]>;

/// A 448-bit (56-byte) big-endian byte sequence, stored in `[u64; 7]`.
pub type B448 = FixedBytes<U448, [u64; 7]>;

/// A 512-bit (64-byte) big-endian byte sequence, stored in `[u64; 8]`.
pub type B512 = FixedBytes<U512, [u64; 8]>;

/// A 520-bit (65-byte) big-endian byte sequence, stored in `[u8; 65]` (`align = 1`, zero padding).
pub type B520 = FixedBytes<U520, [u8; 65]>;

/// A 768-bit (96-byte) big-endian byte sequence, stored in `[u64; 12]`.
pub type B768 = FixedBytes<U768, [u64; 12]>;

/// A 1024-bit (128-byte) big-endian byte sequence, stored in `[u64; 16]`.
pub type B1024 = FixedBytes<U1024, [u64; 16]>;

/// A 2048-bit (256-byte) big-endian byte sequence, stored in `[u64; 32]`.
pub type B2048 = FixedBytes<U2048, [u64; 32]>;

/// A 1-bit fixed hash, stored in a `u8`.
pub type H1 = FixedHash<U1, u8>;

/// An 8-bit (1-byte) fixed hash, stored in a `u8`.
pub type H8 = FixedHash<U8, u8>;

/// A 16-bit (2-byte) fixed hash, stored in a `u16`.
pub type H16 = FixedHash<U16, u16>;

/// A 20-bit (3-byte) compact fixed hash, stored in a `u32`.
pub type H20 = FixedHash<U20, u32>;

/// A 24-bit (3-byte) fixed hash, stored in a `u32`.
pub type H24 = FixedHash<U24, u32>;

/// A 32-bit (4-byte) fixed hash, stored in a `u32`.
pub type H32 = FixedHash<U32, u32>;

/// A 40-bit (5-byte) fixed hash, stored in a `u64`.
pub type H40 = FixedHash<U40, u64>;

/// A 48-bit (6-byte) fixed hash, stored in a `u64`.
pub type H48 = FixedHash<U48, u64>;

/// A 56-bit (7-byte) fixed hash, stored in a `u64`.
pub type H56 = FixedHash<U56, u64>;

/// A 64-bit (8-byte) fixed hash, stored in a `u64`.
pub type H64 = FixedHash<U64, u64>;

/// A 96-bit (12-byte) fixed hash, stored in a `u128`.
pub type H96 = FixedHash<U96, u128>;

/// A 128-bit (16-byte) fixed hash, stored in a `u128`.
pub type H128 = FixedHash<U128, u128>;

/// A 160-bit (20-byte) fixed hash, stored in `[u8; 20]` (`align = 1`, zero padding).
///
/// As an Ethereum address, it reads digits of either case without a check of their EIP-55 checksum,
/// but for the readers that [`web3::Address`](crate::web3::Address) names.
pub type H160 = FixedHash<U160, [u8; 20]>;

/// A 192-bit (24-byte) fixed hash, stored in `[u64; 3]`.
pub type H192 = FixedHash<U192, [u64; 3]>;

/// A 224-bit (28-byte) fixed hash, stored in `[u8; 28]` (`align = 1`, zero padding).
pub type H224 = FixedHash<U224, [u8; 28]>;

/// A 256-bit (32-byte) fixed hash, stored in `[u64; 4]`.
pub type H256 = FixedHash<U256, [u64; 4]>;

/// A 264-bit (33-byte) fixed hash, stored in `[u8; 33]` (`align = 1`, zero padding).
pub type H264 = FixedHash<U264, [u8; 33]>;

/// A 320-bit (40-byte) fixed hash, stored in `[u64; 5]`.
pub type H320 = FixedHash<U320, [u64; 5]>;

/// A 384-bit (48-byte) fixed hash, stored in `[u64; 6]`.
pub type H384 = FixedHash<U384, [u64; 6]>;

/// A 448-bit (56-byte) fixed hash, stored in `[u64; 7]`.
pub type H448 = FixedHash<U448, [u64; 7]>;

/// A 512-bit (64-byte) fixed hash, stored in `[u64; 8]`.
pub type H512 = FixedHash<U512, [u64; 8]>;

/// A 520-bit (65-byte) fixed hash, stored in `[u8; 65]` (`align = 1`, zero padding).
pub type H520 = FixedHash<U520, [u8; 65]>;

/// A 768-bit (96-byte) fixed hash, stored in `[u64; 12]`.
pub type H768 = FixedHash<U768, [u64; 12]>;

/// A 1024-bit (128-byte) fixed hash, stored in `[u64; 16]`.
pub type H1024 = FixedHash<U1024, [u64; 16]>;

/// A 2048-bit (256-byte) fixed hash, stored in `[u64; 32]`.
pub type H2048 = FixedHash<U2048, [u64; 32]>;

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
/// `S.11111.11`). OFP8 leaves the meaning of the three NaN patterns open; karat reads the top
/// fraction bit as the quiet bit, as IEEE 754 recommends.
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
