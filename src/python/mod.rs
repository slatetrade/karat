//! # Exact Python values with `pyo3`
//!
//! Enable the `pyo3` feature of karat for [`FromPyObject`](trait@pyo3::FromPyObject) and
//! [`IntoPyObject`](trait@pyo3::IntoPyObject). The latter takes an owned value or a reference.
//! PyO3 0.30 links `std` even when karat has neither `std` nor `alloc`. The extension chooses
//! whether to enable PyO3's `macros` and a stable ABI such as `abi3-py39`.
//!
//! | Rust type | Written as | Also read from |
//! |---|---|---|
//! | `Uint`, `Int`, `NonZeroUint`, `NonZeroInt` | `int` | an object with `__index__` |
//! | `Decimal`, `Scaled` | `decimal.Decimal`, keeping the zeros of `Scaled` | `int` |
//! | `Rounded`, `Wrapping`, `Saturating` | as the value | as the value |
//! | `FixedBytes`, `FixedBits` | `bytes`, most significant first | `bytearray` |
//! | `FixedHash` | `str` with `0x` and lowercase hex digits | `bytes` of the exact length |
//! | `Float` up to 16 bits | `float`, exact values only | |
//! | `f80`, `f128` | `bytes`, most significant first | |
//!
//! Reading never rounds, wraps or saturates. Integers and decimals reject `bool`, `float` and
//! `str`. To read text, call `decimal.Decimal` in Python or parse it in Rust. For integer inputs
//! other than `int`, Python's index protocol runs once. A decimal must be finite. An unsigned
//! decimal rejects even a negative zero. A signed decimal reads it as zero. The decimal context
//! has no effect on either conversion.
//!
//! A positive exponent gives a scale of zero. A `Scaled` can keep up to 65535 places, including
//! trailing zeros. Writing fails if its scale is smaller than the number of places the value
//! needs. Small floats preserve both zeros and any infinity the format has. They refuse NaNs
//! in both directions. The two wide formats preserve every bit, even of a signaling NaN.
//! Bytes must fill exactly the width rounded up to whole bytes, with any spare high bits zero.
//!
//! A wrong type gives `TypeError`, including a failed `__index__`. A number outside the range
//! gives `OverflowError`. Other invalid values, including inexact ones, give `ValueError`.
//! Reading a decimal takes linear time and Python space in its coefficient digits. Karat's
//! temporary heap buffers are wiped with `zeroize`. This excludes the stack and all Python
//! objects, including temporary integers, bytes and strings.
//!
//! The extension needs CPython 3.9 or later at build time. PyO3 0.30 supports a single
//! interpreter per extension. Its threads share one lookup of `decimal.Decimal`.
//!
//! An extension can register a function on a module without enabling macros.
//!
//! ```no_run
//! use karat::{Decimal, Scaled, typenum::{U8, U10}};
//! use pyo3::{prelude::*, types::PyCFunction};
//!
//! type Price = Scaled<Decimal<U10, U8>>;
//!
//! fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
//!   let price = PyCFunction::new_closure(module.py(), Some(c"price"), None, |args, _| {
//!     let (amount,): (Price,) = args.extract()?;
//!     Ok::<_, PyErr>(amount)
//!   })?;
//!   module.add_function(price)
//! }
//! ```

mod codec;
#[cfg(feature = "pyo3")]
mod convert;
#[cfg(test)]
mod tests;
