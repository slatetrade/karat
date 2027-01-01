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
//! | `DynamicDecimal`, `GrowableDecimal` | `decimal.Decimal`, with the same coefficient and exponent | `int` |
//! | `Rounded`, `Wrapping`, `Saturating` | as the value | as the value |
//! | `FixedBytes`, `FixedBits` | `bytes`, most significant first | `bytearray` |
//! | `FixedHash` | `str` with `0x` and lowercase hex | either case or exact-length `bytes` |
//! | `Float` up to 16 bits | `float`, exact values only | |
//! | `f80`, `f128` | `bytes`, most significant first | |
//!
//! A hash accepts `0x` or `0X` and hexadecimal digits in either case. To verify the EIP-55
//! checksum that this conversion ignores, enable `eip55` and call `H160::from_eip55_str` on a
//! `&str` argument.
//!
//! `Rounded<T, P>`, `Wrapping<T>` and `Saturating<T>` use the PyO3 conversions of `T`, or of
//! `&T` for a borrowed write. A wrapped native integer follows PyO3's own rules for that integer.
//!
//! Reading never rounds, wraps or saturates. Karat integers and decimals reject `bool`, `float` and
//! `str`. To read text, call `decimal.Decimal` in Python or parse it in Rust. For integer inputs
//! other than `int`, Python's index protocol runs once. If `__index__` returns a `bool`, CPython
//! 3.9 leaves it for karat to reject with `TypeError`, while 3.10 and later can convert it to
//! `0` or `1` with a `DeprecationWarning`.
//!
//! A decimal must be finite. An unsigned decimal rejects even a negative zero. A signed decimal
//! reads it as zero. Context precision and traps have no effect on either conversion.
//!
//! The scale of a `Scaled` is a minimum. Writing keeps all the digits the value needs and pads
//! with zeros up to the scale. Reading back gives the number of fractional places Python shows,
//! so `1.25` at scale 1 reads back at scale 2. A positive exponent gives a scale of zero.
//!
//! A `DynamicDecimal` keeps the coefficient and the exponent of the Python value:
//! `Decimal("1.50")` has the scale 2 and `Decimal("1E+3")` the scale -3, and both are written
//! back as they were; an `int` is read at the scale 0.
//!
//! Where Python has no compiled `_decimal`, its `decimal` is `_pydecimal`, which passes numbers
//! through `int`. Beyond the digits that Python allows the text of an `int`, 4300 unless
//! `sys.set_int_max_str_digits` changes it, that module raises `ValueError`, and so do these
//! conversions: on writing a longer coefficient, with the zeros that its text has in front, on
//! reading a longer `int`, and on reading a `Decimal` whose exponent has more digits.
//! Reading calls `Decimal.__str__` on the base class, but in `_pydecimal` a subclass can still
//! intercept access to the private attributes that hold its value.
//!
//! Small floats preserve both zeros and any infinity the format has. They refuse NaNs
//! in both directions. The two wide formats preserve every bit, even of a signaling NaN.
//! Bytes must fill exactly the width rounded up to whole bytes, with any spare high bits zero.
//!
//! A wrong type gives `TypeError`, including a missing `__index__` or a non-integer result.
//! A number outside the range or a scale above 65535 for `Scaled` gives `OverflowError`, even
//! for zero with 65536 places, as do more digits than a `DynamicDecimal` holds and a scale
//! outside `i32`. On a 32-bit Python, whose exponents are shorter, a value that Python cannot
//! hold is an `OverflowError` on writing. Other invalid values, including inexact ones, give
//! `ValueError`.
//!
//! Exceptions raised in Python by `__index__` keep their tracebacks, even for `TypeError`.
//! Warnings turned into errors also propagate. A native index method that raises a plain
//! `TypeError` without a Python traceback is indistinguishable from a protocol error and
//! gets the same fixed message.
//!
//! For a fixed exponent, reading a decimal takes linear time and Python space in its coefficient
//! digits. In this release the time of a `GrowableDecimal` grows with their square, as for a text.
//!
//! Karat's temporary heap buffers are wiped with `zeroize`. This excludes the stack and all Python
//! objects, including temporary integers, bytes and strings.
//!
//! The extension needs CPython 3.9 or later at build time. PyO3 0.30 supports a single
//! interpreter per extension. Its threads share the cached `decimal.Decimal` and `_operator.index`.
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
#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;
