//! The traits of the crate, for generic code and for the constants and methods that a type has
//! through one.
//!
//! A concrete type needs few of them: its operations are inherent, and most are `const fn`s. Import
//! a trait by its name:
//!
//! ```
//! use karat::{
//!   Decimal,
//!   traits::FixedDecimal,
//!   typenum::{U2, U8},
//! };
//!
//! fn is_settled<D: FixedDecimal>(balance: &D) -> bool {
//!   balance.is_zero()
//! }
//!
//! assert!(is_settled(&"0.00".parse::<Decimal<U8, U2>>()?));
//! # Ok::<(), karat::ParseError>(())
//! ```
//!
//! # `use karat::traits::*`
//!
//! Many of these traits are implemented for the native numbers too. On a reference to one, Rust
//! finds the method of a trait in scope before the inherent method of the same name: with
//! [`BinaryFloat`] imported and `x: &f32`, `x.max(0.0)` is the trait's method, which takes a
//! reference, and does not compile. `(*x).max(0.0)` calls the inherent one. A glob import brings
//! every such trait into scope; `use karat::*` brings none.

#[cfg(feature = "rkyv")]
#[cfg_attr(docsrs, doc(cfg(feature = "rkyv")))]
pub use crate::archive::ArchiveValue;
#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
pub use crate::atomic::AtomicValue;
#[cfg(all(
  feature = "portable-atomic",
  not(any(
    target_has_atomic = "8",
    target_has_atomic = "16",
    target_has_atomic = "32",
    target_has_atomic = "64"
  ))
))]
portable_atomic::cfg_has_atomic_cas! {
  pub use crate::atomic::AtomicValue;
}
pub use crate::bytes::{
  ByteCount, ByteWidth, BytesRepr, BytesReprMut, ConstFixedByteSeq, FillsBytes, FitsBytes,
  FixedByteSeq, InlineBytesRepr,
};
#[cfg(feature = "maths")]
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub use crate::decimal::DecimalMaths;
pub use crate::decimal::{
  ConstDecimalOne, ConstFixedDecimal, ConstVariableScale, ConvertTo, DecimalAssign, DecimalFloat,
  DecimalOne, DivRound, FixedDecimal, SignedFixedDecimal, UnsignedFixedDecimal, VariableScale,
  WidenTo, WideningMul,
};
#[cfg(feature = "maths")]
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub use crate::float::FloatMaths;
pub use crate::float::{
  BinaryFloat, BinaryFormat, FloatEncoding, FloatInfinity, FloatLayout, FloatNan, FloatRepr,
  FloatSlice, FloatSource, FloatWidenFrom, InfinityEncoding, IntFromFloat, NanEncoding,
};
pub use crate::integer::{
  ArrayInteger, BoundedCastFrom, ByteArray, CheckedCastFrom, CheckedOps, ConstFixedInteger,
  ConstIntegerOne, ConstNonZeroLimits, DecimalInteger, ExtendedGcd, FieldOf, FixedInteger,
  FixedNonZero, FromByteArray, FromLimbs, IntegerAssign, IntegerBits, IntegerByteOrder,
  IntegerBytes, IntegerFloat, IntegerMath, IntegerNonZero, IntegerOne, ModularOps, MontyModulus,
  MontyOps, NativeInteger, NonZeroLimits, OverflowingOps, SaturatingOps, SignedBits,
  SignedFixedInteger, SignedMath, SignedNonZero, StrictOps, TruncateFrom, UncheckedOps,
  UnsignedBits, UnsignedDigits, UnsignedFixedInteger, UnsignedMath, UnsignedNonZero, WidenFrom,
  WrappingOps,
};
pub use crate::layout::{
  DigitCount, DivIntermediate, FitsDigits, InlineStorage, Layout, MutableStorage, Pick, Storage,
  Widen, WidenRepr,
};
pub use crate::number_text::{FixedHexText, QuantityText};
pub use crate::rounding::RoundingPolicy;
#[cfg(all(feature = "wasm", target_arch = "wasm32", target_os = "unknown"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")))
)]
pub use crate::wasm::js::WasmValue;
pub use crate::width::{
  ArraySize, BitWidth, FillsRepr, FitsBits, InlineIntRepr, InlineUintRepr, IntRepr, IntReprMut,
  LimbArray, NonZeroIntRepr, NonZeroUintRepr, UintRepr, UintReprMut, WholeBytes,
};
