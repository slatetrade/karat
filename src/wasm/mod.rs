//! Exact values for JavaScript through `wasm-bindgen` and `js-sys`.
//!
//! Enable `wasm` and build a `cdylib` for `wasm32-unknown-unknown`. Import
//! `karat::traits::WasmValue`. Take a `JsValue` in each export so the reader sees the original
//! JavaScript type and checks its size before copying. Rust's ordinary types and arithmetic
//! apply between `from_js` and `to_js`. Returning [`WasmError`] throws a JavaScript `Error`
//! with a fixed message that never includes the input.
//!
//! ```no_run
//! # #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
//! # mod client {
//! use karat::{Decimal, Scaled, traits::WasmValue, typenum::{U8, U10}, u256, wasm::WasmError};
//! use wasm_bindgen::prelude::{JsValue, wasm_bindgen};
//!
//! type Price = Scaled<Decimal<U10, U8>>;
//!
//! #[wasm_bindgen]
//! pub fn quote(value: JsValue) -> Result<JsValue, WasmError> {
//!   let price = Price::from_js(&value)?;
//!   price.to_js()
//! }
//!
//! #[wasm_bindgen]
//! pub fn balance(value: JsValue) -> Result<JsValue, WasmError> {
//!   u256::from_js(&value)?.to_js()
//! }
//! # }
//! ```
//!
//! `quote("12.3400")` returns `"12.3400"` and `balance(9007199254740993n)` returns that bigint.
//! Both reject the JavaScript number `1`. Keep an amount in digits or a bigint from the start.
//! Converting an already rounded number to a string or bigint cannot restore the missing digits.
//!
//! # Representations
//!
//! Each type reads and writes one form in every storage. There is no coercion of a boxed
//! primitive or an object with a conversion method.
//!
//! - [`Uint`](crate::Uint) and [`Int`](crate::Int) use primitive bigints at every width. The
//!   value must fit the width and sign. Both zero-bit types hold only `0n`.
//!   [`NonZeroUint`](crate::NonZeroUint) and [`NonZeroInt`](crate::NonZeroInt) also reject zero.
//! - [`Decimal`](crate::Decimal) uses a primitive string in the syntax of
//!   [`Decimal::parse`](crate::Decimal::parse) and writes its shortest exact fixed-point text.
//!   [`Scaled`](crate::Scaled) keeps the scale of the text, including trailing zeros, up to
//!   65535 places. The scale is a minimum. Writing always includes all the fraction digits
//!   the value needs, so `1.25` at scale 0 writes `"1.25"` and reads back at scale 2.
//! - [`DynamicDecimal`](crate::DynamicDecimal) uses a primitive string in the syntax of its
//!   `parse` and writes its `Display` text: `"1.50"` keeps its zero, and a negative scale is
//!   written with an exponent, `"1e3"`.
//! - [`Rounded`](crate::Rounded), [`Wrapping`](crate::Wrapping) and
//!   [`Saturating`](crate::Saturating) delegate to their inner type. Reading never rounds,
//!   wraps or saturates.
//! - [`FixedBytes`](crate::FixedBytes) and [`FixedBits`](crate::FixedBits) use a `Uint8Array`
//!   of exactly `ceil(bits / 8)` bytes, most significant first. All unused high bits must be
//!   zero. Each direction makes a copy.
//! - [`FixedHash`](crate::FixedHash) uses a string with `0x` or `0X` followed by exactly two
//!   hex digits per byte, in either case, with all unused high bits zero. It writes lowercase,
//!   just `"0x"` at zero bits. As in `serde`, the EIP-55 checksum is **not checked**.
//!   With `eip55`, use `H160::from_js_eip55` to require it, `H160::from_js_eip55_lenient`
//!   to allow unchecksummed single-case text too, and `address.to_js_eip55()` to write it.
//!   For bytes use `hash.as_fixed_bytes().to_js()` and
//!   `H256::from_fixed_bytes(B256::from_js(&x)?)`.
//! - With `bs58`, `FixedBytes` and `FixedHash` also have `from_js_base58` and `to_js_base58`
//!   for plain Base58 strings such as Solana addresses and signatures, without a checksum.
//!   Both take time quadratic in the width of the type: microseconds at 64 bytes, but in the
//!   order of a tenth of a second at 65,536 bits. The reader refuses a text that is too long for
//!   the type before it reads a character.
//! - A [`Float`](crate::Float) of 4, 6, 8 or 16 bits uses a primitive number. Only exact values
//!   read, including both signs of zero and infinities where the format has them. NaN fails
//!   in both directions. `f80` and `f128` use a `Uint8Array` of 10 and 16 bytes respectively.
//!   Every format has `from_js_bits` and `to_js_bits` for the exact big-endian encoding, with
//!   unused bits zero. These keep even signaling NaNs and noncanonical x87 encodings.
//!
//! Load an atomic with the ordering the application needs and send its value. Check a
//! replacement before storing it.
//!
//! # Limits and working space
//!
//! - [`MAX_BITS`] bounds the bit width of integers, bit arrays, byte sequences and hashes.
//!   The reader compares a bigint with the limits of its type before formatting any digit.
//! - A decimal with `I` integral and `F` fraction digits takes at most `max(I, 1) + F + 9`
//!   UTF-16 units. The allowance covers a sign, a point and an exponent such as `e-65535`.
//!   For `Scaled` replace `F` with 65535. A `DynamicDecimal` takes at most
//!   `max(4096, DIGITS + 32)` UTF-16 units. A longer spelling fails even when its value fits.
//!   Strings are checked for length before any character read. Inside the limit an unpaired
//!   surrogate is [`InvalidUtf16`](WasmError::InvalidUtf16). All accepted strings are ASCII.
//! - A byte view must be in bounds, attached and backed by an unshared buffer outside this
//!   module's linear memory. Copy shared data under the producer's synchronization first.
//!   Views of other realms, offsets within buffers and Node buffers are supported.
//! - These bounds concern work in the adapter. They assume standard JavaScript built-ins and
//!   working allocators. The engine controls its own integer comparisons, strings and garbage
//!   collection.
//!
//! The bindings link `alloc`. This feature enables neither karat heap tier. With `std` or
//! `alloc`, scratch above 512 bytes uses the heap, wiped with `zeroize`. The returned values,
//! stack and JavaScript copies are outside that guarantee. Without either tier, reserve stack
//! for the values and up to 65,852 bytes of scratch for a long scaled text. On other targets
//! only [`WasmError`] and [`MAX_BITS`] are available.

#[cfg(all(
  feature = "bs58",
  any(
    all(test, not(any(karat_test_integers, karat_test_floats))),
    all(target_arch = "wasm32", target_os = "unknown")
  )
))]
mod base58;
#[cfg(any(
  all(test, not(any(karat_test_integers, karat_test_floats))),
  all(target_arch = "wasm32", target_os = "unknown")
))]
mod buffer;
#[cfg(any(
  all(test, not(any(karat_test_integers, karat_test_floats))),
  all(target_arch = "wasm32", target_os = "unknown")
))]
mod codec;
mod error;
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) mod js;
#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

pub use error::WasmError;

/// Largest bit width of an integer, bit array, byte sequence or hash that the JavaScript
/// bridge reads or writes. This includes every default width and explicit wider storages
/// through 1024 limbs of 128 bits. A larger type returns [`WasmError::Width`] even for zero.
pub const MAX_BITS: u32 = 131_072;
