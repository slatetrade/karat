//! Exact finite decimal numbers whose scale is carried at run time.

use core::marker::PhantomData;

pub use error::DynamicDecimalError;
#[cfg(all(feature = "schemars", target_has_atomic = "ptr"))]
pub(crate) use format::longest_text;
#[cfg(any(
  feature = "pyo3",
  all(feature = "wasm", target_arch = "wasm32", target_os = "unknown")
))]
pub(crate) use format::text_room;
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) use grow::words::{scaled_bits, with_scaled};
#[cfg(any(feature = "std", feature = "alloc"))]
pub use grow::{Growable, GrowableDecimal};
pub use parse::DecimalLimits;
#[cfg(feature = "async-graphql")]
pub(crate) use parse::reads_text;
#[cfg(feature = "zeroize")]
pub(crate) use rows::{RowDigits, dynamic_array_shapes, dynamic_rows};
#[cfg(any(
  feature = "borsh",
  feature = "parity-scale-codec",
  feature = "rkyv",
  feature = "rand"
))]
pub(crate) use traits::sealed::FixedRow;
#[cfg(any(
  feature = "borsh",
  feature = "num-traits",
  feature = "parity-scale-codec",
  feature = "rand"
))]
pub(crate) use traits::sealed::Sealed;
pub use traits::{ConstVariableScale, VariableScale};

/// Returns `true` when `T` uses the dynamically growable `Growable` storage.
#[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
#[inline]
pub(crate) const fn is_growable<T: VariableScale>() -> bool {
  T::IS_GROWABLE
}

use crate::layout::DigitCount;

mod add;
#[cfg(feature = "bigdecimal")]
mod bigdecimal;
mod convert;
mod digits;
mod div;
mod error;
mod exact;
mod fixed;
mod float;
mod format;
#[cfg(any(feature = "std", feature = "alloc"))]
mod grow;
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
mod heap;
mod integer;
mod lens;
mod mul;
mod ops;
mod order;
mod parse;
mod pow;
mod rem;
mod round;
mod rows;
#[cfg(feature = "rust-decimal")]
mod rust_decimal;
#[cfg(feature = "serde")]
mod serde;
mod significant;
mod storage;
mod sum;
mod tick;
mod traits;
mod words;

/// An exact finite decimal number `coefficient * 10^(-scale)` with a compile-time digit capacity
/// `Digits` and a run-time signed `i32` scale.
///
/// # Value, scale, and capacity
///
/// Each value stores an integer coefficient `c` and a signed `i32` scale `s` representing
/// `c * 10^(-s)`. A positive scale counts fractional decimal places (`123400` at scale `4` is
/// `12.3400`), zero scale is an integer, and a negative scale multiplies by a power of ten (`1` at
/// scale `-3` is `1000`, written `1e3`), avoiding unnecessary trailing integral zeros.
///
/// `Digits` is a canonical nonzero [`typenum`] unsigned integer counting the maximum number of
/// decimal digits in `|c|`, **including trailing zeros**. With `M = 10^Digits - 1`, a signed
/// `Repr` holds coefficients in `-M..=M` and an unsigned `Repr` holds coefficients in `0..=M`.
/// Zero keeps its scale and has no sign.
///
/// `Repr` defaults to `<Digits as DigitCount>::Signed`, the smallest signed integer storage for
/// `Digits` digits through `U307` (native integers through 38 digits, then 64-bit limb arrays from
/// 192 to 1024 bits). Because `2^1023 < 10^308 < 2^1024`, a full 308-digit capacity requires an
/// explicit unsigned 1024-bit storage such as `DynamicDecimal<U308, u1024>` or
/// `DynamicDecimal<U308, Uint<U1024, [u32; 32]>>`, whereas signed 1024-bit storage caps at `U307`.
/// Valid inline storages are native integers (`i8`..`i128` and `u8`..`u128`) and full-width
/// [`Int`](crate::Int) / [`Uint`](crate::Uint) arrays of `[u32; N]` (32..=1024 bits) and
/// `[u64; N]` (64..=1024 bits). With `std` or `alloc`, those same arrays may live behind `Box`,
/// `Rc`, or (with atomic pointers) `Arc`, and with `triomphe` (and atomic pointers) behind
/// `triomphe::Arc`. Common signed aliases (`D18`, `D28`, `D38`, `D76`, `D100`, `D307`) live in
/// [`aliases`](crate::aliases).
///
/// Same-type `Eq`, `PartialEq`, `Ord`, `PartialOrd`, and `Hash` compare and hash by **exact
/// numeric value**, ignoring scale: `1.5 == 1.50` and every zero compares and hashes identically
/// regardless of scale. A map or set keyed by `DynamicDecimal` therefore merges `1.5` and `1.50`
/// into one entry; callers that need distinct keys per representation should key by
/// [`into_parts`](VariableScale::into_parts) or [`as_parts`](Self::as_parts) instead. `Default`
/// returns `0` at scale `0`, and `Debug` prints both fields.
///
/// ```
/// use karat::{
///   DynamicDecimal, DynamicDecimalError, Int,
///   typenum::{U18, U28, U96, U308},
///   u1024,
/// };
///
/// type Price = DynamicDecimal<U18>;
///
/// const TICK: Price = match Price::from_parts(25, 2) {
///   Ok(value) => value,
///   Err(_) => panic!("valid coefficient"),
/// };
///
/// assert_eq!(TICK.into_parts(), (25, 2));
/// assert_eq!(TICK.scale(), 2);
/// assert!(TICK.is_positive());
/// assert_eq!(
///   Price::from_parts(1_000_000_000_000_000_000, 0).err(),
///   Some(DynamicDecimalError::OutOfRange)
/// );
///
/// // Compact 96-bit 3x32-bit array storage holds up to 28 digits.
/// type Compact28 = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
/// let compact = Compact28::from_parts(Int::<U96, [u32; 3]>::from_limbs([123, 0, 0]), 2)?;
/// assert_eq!(compact.scale(), 2);
/// assert_eq!(DynamicDecimal::<U308, u1024>::DIGITS, 308);
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// # Arithmetic and scales
///
/// Every exact operation keeps its promised scale or fails; it never silently strips trailing
/// zeros or rounds to fit. Even a scaled zero participates in the output scale: adding `0 @ 5`
/// to `100 @ 2` (`1.00`) gives `100000 @ 5` (`1.00000`), and adding `0` at scale `0` to `1e2`
/// (`1 @ -2`) requires `100 @ 0` and fails when `DIGITS == 2`.
///
/// | Operation | Result scale (`self` at `s`, `rhs` at `t`) |
/// |---|---|
/// | `try_add`, `try_sub`, `+`, `-`, `try_sum`, `Sum` | `max(s, t)` |
/// | `try_rem`, `%` | `max(s, t)` |
/// | `try_mul`, `*` | checked `s + t` |
/// | `try_pow(n)`, `checked_pow(n)` | checked `n * s` (`0` when `n == 0`, checked even on zero) |
/// | `div_exact` | checked `s - t` plus minimum extra places needed to terminate (`s - t` on zero) |
/// | `div_exact_at(target)`, `div_round(rhs, target, mode)` | requested `target` scale |
/// | `div_significant(rhs, digits, mode)` | scale giving `digits` significant digits (`0` on zero) |
/// | `quantize(step, mode)` | `step.scale()` |
///
/// At `Digits = 2` (`M = 99`), `9.9 + 0.1` needs `100` at scale `1` and fails with
/// [`DynamicDecimalError::OutOfRange`] rather than dropping the trailing zero; widen first and
/// rescale explicitly when a coarser unit is intended. Opposite-sign cancellation computes the
/// exact aligned difference before checking `M`, so `1e2 - 99` (`1 @ -2` minus `99 @ 0`)
/// succeeds as `1` at scale `0`.
///
/// ```
/// use karat::{
///   DynamicDecimal, DynamicDecimalError,
///   aliases::D18,
///   typenum::{U2, U18},
/// };
///
/// type D2 = DynamicDecimal<U2, i8>;
///
/// // Equal numeric values can have different (coefficient, scale) pairs.
/// let a = D18::parse("1.5")?;
/// let b = D18::parse("1.50")?;
/// assert_eq!(a, b);
/// assert_ne!(a.into_parts(), b.into_parts());
///
/// // Signed-to-unsigned conversion rejects negative numbers.
/// assert_eq!(
///   D18::parse("-1.50")?.to_precision::<DynamicDecimal<U18, u64>>(),
///   Err(DynamicDecimalError::Negative)
/// );
///
/// // Exact division preserves at least s - t places.
/// let half = D18::parse("1.00")?.div_exact(&D18::parse("2")?)?;
/// assert_eq!(half.to_string(), "0.50");
/// assert_eq!(half.into_parts(), (50, 2));
///
/// // At D = 2, 9.9 + 0.1 fails (100 @ 1 exceeds 99), while 1e2 - 99 cancels to 1 @ 0.
/// assert_eq!(
///   D2::parse("9.9")?.try_add(&D2::parse("0.1")?),
///   Err(DynamicDecimalError::OutOfRange)
/// );
/// let cancelled = D2::parse("1e2")?.try_sub(&D2::parse("99")?)?;
/// assert_eq!(cancelled.into_parts(), (1, 0));
///
/// // Widen before adding, then rescale explicitly back to the target unit.
/// let widened_sum = D2::parse("9.9")?
///   .to_precision::<D18>()?
///   .try_add(&D2::parse("0.1")?.to_precision::<D18>()?)?;
/// let narrowed = widened_sum.rescale_exact(0)?.to_precision::<D2>()?;
/// assert_eq!(narrowed.to_string(), "10");
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// # Errors and panics
///
/// Checked methods (`from_parts`, `parse`, `parse_with_limits`, `try_add`, `try_sub`, `try_mul`,
/// `try_rem`, `try_neg`, `try_pow`, `try_sum`, `rescale`, `rescale_exact`, `round_*`, `div_*`,
/// `quantize`, `to_precision`, `from_le_words`, and integer/float conversions) return
/// [`DynamicDecimalError`]:
///
/// - [`DynamicDecimalError::Empty`], [`DynamicDecimalError::InvalidSyntax`],
///   [`DynamicDecimalError::LimitExceeded`]: input text failed framing, grammar, or caller limits.
/// - [`DynamicDecimalError::NotFinite`]: non-finite text (`NaN`, `inf`, `Infinity`) or non-finite
///   float input.
/// - [`DynamicDecimalError::Negative`]: negative input, difference, or conversion into an
///   unsigned type (including `-0` in text for unsigned types).
/// - [`DynamicDecimalError::OutOfRange`]: coefficient exceeds `10^Digits - 1` or target range.
/// - [`DynamicDecimalError::ScaleOutOfRange`]: scale falls outside `i32` (including on zero).
/// - [`DynamicDecimalError::DivisionByZero`]: zero divisor in remainder or division.
/// - [`DynamicDecimalError::NonTerminating`]: exact division has a repeating decimal expansion.
/// - [`DynamicDecimalError::Inexact`]: requested exact rescaling, exact fixed-scale division,
///   exact integer conversion, or exact/shortest float export would discard nonzero information.
/// - [`DynamicDecimalError::InvalidStep`]: non-positive tick step passed to `quantize`
///   (`is_multiple_of` returns `false` for every step that is zero or negative).
/// - [`DynamicDecimalError::BufferTooSmall`]: output slice passed to
///   [`copy_magnitude_to`](VariableScale::copy_magnitude_to) is shorter than
///   [`magnitude_len`](VariableScale::magnitude_len).
///
/// Standard operators (`+`, `-`, `*`, `%`, unary `-`, `Sum`, and compound assignments `+=`, `-=`,
/// `*=`, `%=`) match their `try_*` counterparts and **panic in every build profile** on any error
/// (overflow, scale overflow, unsigned underflow, or remainder by zero). Compound assignments
/// check and compute before writing back, so a panicking `+=`, `-=`, `*=`, or `%=` leaves `self`
/// completely unchanged, and in a storage of a fixed width it has allocated no result. `/` and `/=`
/// are intentionally omitted so every division chooses exactness or a rounding policy explicitly.
///
/// # Parsing
///
/// `parse` and `FromStr` accept the same finite decimal grammar as
/// [`Decimal::parse`](crate::Decimal::parse): optional leading `+` or `-`, an optional `.` with
/// at least one ASCII digit overall, and an optional `e`/`E` followed by an optional `+`/`-` sign
/// and at least one exponent digit. The integral and fraction digit runs each must start with a
/// digit, after which `_` may appear anywhere in that run, including repeated or trailing (so
/// `5_.5` is accepted, while `_1`, `._5`, and `1._5` are rejected). In the exponent, `_` may
/// appear anywhere after the optional sign as long as at least one digit follows (so `1e+_5` is
/// accepted, while `1e_` and `1e_+5` are rejected). Non-finite spellings (`NaN`, `inf`,
/// `Infinity`) fail with [`DynamicDecimalError::NotFinite`], and unsigned types reject any leading
/// `-`, including `"-0"`.
///
/// Every parse enforces a default input length ceiling of `max(4096, DIGITS + 32)` bytes.
/// [`parse_with_limits`](VariableScale::parse_with_limits) accepts [`DecimalLimits`] with three
/// bounds:
///
/// - `max_bytes`: maximum total UTF-8 byte length (including sign, `.`, `_`, and exponent),
///   capped at `max(4096, DIGITS + 32)` so callers can only tighten the default ceiling;
/// - `max_digits`: maximum coefficient digits after stripping leading zeros (counting zero as `1`
///   digit);
/// - `max_abs_scale`: maximum inclusive `|scale|`, enforced even when the value is zero.
///
/// # Formatting
///
/// Plain `Display` writes the exact decimal representation so reparsing recovers identical
/// `(coefficient, scale)` parts. For `0 <= scale <= max(38, coefficient_digits + 6)` it emits
/// fixed-point notation; for negative scales or scales above that threshold it falls back to
/// `<coefficient>e<-scale>` so extreme scales (such as `1e-2147483647` or `1e2147483648`) never
/// expand gigabytes of zeros.
///
/// `{:e}` and `{:E}` write scientific notation with every digit of the coefficient, trailing zeros
/// too, and an exponent without `+` or leading zeros. A zero keeps its scale there: `0.0000` is
/// `0e-4`. That text also reads back with the same parts. `{:#e}` and `{:#E}` write engineering
/// notation, whose exponent is a multiple of three: it keeps the value, but not always the scale,
/// as `1e1` is `10e0` and `0.0000` is `0e-6`.
///
/// Format precision such as `{:.2}` sets a **minimum** number of fraction digits by padding
/// trailing zeros — it never rounds or truncates, unlike [`round_dp`](VariableScale::round_dp)
/// and [`rescale`](VariableScale::rescale). Explicit zero padding changes the scale that
/// reparsing the formatted text produces.
///
/// ```
/// use karat::{DecimalLimits, DynamicDecimalError, RoundingMode, aliases::D18};
///
/// let limits = DecimalLimits {
///   max_bytes: 16,
///   max_digits: 6,
///   max_abs_scale: 4,
/// };
/// assert_eq!(
///   D18::parse_with_limits("12.3400", limits)?.into_parts(),
///   (123_400, 4)
/// );
/// assert_eq!(
///   D18::parse_with_limits("0.00000", limits),
///   Err(DynamicDecimalError::LimitExceeded)
/// );
///
/// // Underscore separator rules follow the decimal scanner verbatim.
/// assert_eq!(D18::parse("5_.5")?.into_parts(), (55, 1));
/// assert_eq!(D18::parse("1e+_5")?.into_parts(), (1, -5));
/// assert_eq!(D18::parse("1._5"), Err(DynamicDecimalError::InvalidSyntax));
/// assert_eq!(D18::parse("1e_"), Err(DynamicDecimalError::InvalidSyntax));
///
/// // `{:.2}` only pads; use `round_dp` or `rescale` to round.
/// let fine = D18::parse("1.236")?;
/// assert_eq!(format!("{fine:.2}"), "1.236");
/// assert_eq!(format!("{:.4}", D18::parse("1.5")?), "1.5000");
/// assert_eq!(fine.round_dp(2, RoundingMode::HalfEven)?.to_string(), "1.24");
/// assert_eq!(D18::from_parts(12, -3)?.to_string(), "12e3");
/// assert_eq!(format!("{:e}", D18::parse("1.2340")?), "1.2340e0");
/// assert_eq!(format!("{:e}", D18::parse("0.0000")?), "0e-4");
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// # Floats
///
/// Binary floating-point values are dyadic rationals (`m * 2^e`), so `0.1_f64` is not equal to
/// `1 / 10`: its shortest decimal that rounds back to `0.1_f64` is `"0.1"` (`(1, 1)` via
/// `shortest_from_f64`), whereas its exact dyadic value (`exact_from_f64`) has 55 fractional
/// digits (`0.1000000000000000055511151231257827021181583404541015625`), which overflows `D18`
/// and requires at least 55 digits (such as [`D76`](crate::aliases::D76)). Call
/// `round_from_f64` / `round_from_float` when rounding a binary float once to an explicit target
/// scale and [`RoundingMode`](crate::RoundingMode).
///
/// ```
/// use karat::{
///   DynamicDecimalError,
///   aliases::{D18, D76},
/// };
///
/// let short = D18::shortest_from_f64(0.1)?;
/// assert_eq!(short.into_parts(), (1, 1));
/// assert_eq!(short.to_string(), "0.1");
///
/// assert_eq!(
///   D18::exact_from_f64(0.1),
///   Err(DynamicDecimalError::OutOfRange)
/// );
/// let exact = D76::exact_from_f64(0.1)?;
/// assert_eq!(exact.scale(), 55);
/// assert_eq!(
///   exact.to_string(),
///   "0.1000000000000000055511151231257827021181583404541015625"
/// );
/// assert_eq!(exact.exact_to_f64()?.to_bits(), 0.1_f64.to_bits());
/// # Ok::<(), DynamicDecimalError>(())
/// ```
///
/// # Database and `serde`
///
/// - With `postgres-types`, `sqlx-postgres`, or `diesel-postgres`, both fixed-width
///   `DynamicDecimal` and `GrowableDecimal` implement PostgreSQL binary `NUMERIC` (and `NUMERIC[]`
///   / `Option`) codecs for scales `0..=16383`. Negative scales fail with
///   [`DbError::Scale`](crate::db::DbError::Scale), scales above `16383` fail with
///   [`DbError::ScaleTooLarge`](crate::db::DbError::ScaleTooLarge), values with more than 131,072
///   integral digits fail with [`DbError::OutOfRange`](crate::db::DbError::OutOfRange), and
///   `NaN`/`Infinity` are rejected on read. An unscaled `NUMERIC` column preserves
///   `(coefficient, scale)` verbatim; a column declared with a scale such as `NUMERIC(10, 2)`
///   enforces that scale inside PostgreSQL and may round finer values on write without error.
/// - With `sqlx-mysql`, `diesel-mysql`, or `diesel-mariadb`, fixed-width `DynamicDecimal` of at
///   most 65 digits (checked at compile time) and `GrowableDecimal` (checked at run time up to 65
///   digits) encode plain fixed-point MySQL `DECIMAL` text for scales `0..=30` (negative scales
///   fail with [`DbError::Scale`](crate::db::DbError::Scale), scales above `30` with
///   [`DbError::ScaleTooLarge`](crate::db::DbError::ScaleTooLarge)). SQLite (`sqlx-sqlite`,
///   `diesel-sqlite`) and `sqlx-any` are intentionally omitted because SQLite has no decimal type;
///   store values in a text column with `to_string()` and read them back with `parse`.
/// - With `serde`, `DynamicDecimal` serializes as its exact `Display` string through
///   `collect_str` and deserializes from a string only under its default parser limits in both
///   human-readable and binary formats. Any non-string input is rejected with the fixed message
///   `"expected a decimal value as a string"`, and invalid strings report [`DynamicDecimalError`]
///   without echoing the rejected input.
///
/// Of the optional decimal features, `DynamicDecimal` intentionally omits `maths`, `sqlx-sqlite`,
/// `diesel-sqlite`, and `sqlx-any`, `StandardUniform` of `rand`, and `Zero`, `Num`, and `Bounded`
/// of `num-traits`. `GrowableDecimal` additionally omits the fixed-layout traits `rkyv`,
/// `bytemuck`, and `zerocopy`.
///
/// # Compile-time rejections
///
/// Invalid type arguments and direct field construction are rejected at compile time:
///
/// ```compile_fail
/// use karat::{DynamicDecimal, typenum::U0};
///
/// let _ = DynamicDecimal::<U0, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal,
///   typenum::{B0, B1, UInt, UTerm},
/// };
///
/// type NonCanonicalOne = UInt<UInt<UTerm, B0>, B1>;
/// let _ = DynamicDecimal::<NonCanonicalOne, i64>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U29, U96},
/// };
///
/// let _ = DynamicDecimal::<U29, Int<U96, [u32; 3]>>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{DynamicDecimal, i1024, typenum::U308};
///
/// let _ = DynamicDecimal::<U308, i1024>::ZERO;
/// ```
///
/// ```compile_fail
/// use karat::{
///   DynamicDecimal, Int,
///   typenum::{U28, U95},
/// };
///
/// let _ = DynamicDecimal::<U28, Int<U95, [u32; 3]>>::ZERO;
/// ```
///
/// ```compile_fail
/// use core::marker::PhantomData;
/// use karat::{DynamicDecimal, typenum::U18};
///
/// let _ = DynamicDecimal::<U18, i64> {
///   coefficient: 0,
///   scale: 0,
///   digits: PhantomData,
/// };
/// ```
#[cfg_attr(
  feature = "zerocopy",
  derive(zerocopy::Immutable, zerocopy::KnownLayout)
)]
#[cfg_attr(
  feature = "diesel",
  derive(::diesel::expression::AsExpression, ::diesel::deserialize::FromSqlRow),
  diesel(sql_type = ::diesel::sql_types::Numeric)
)]
#[repr(C)]
pub struct DynamicDecimal<Digits = typenum::U38, Repr = <Digits as DigitCount>::Signed> {
  coefficient: Repr,
  scale: i32,
  digits: PhantomData<Digits>,
}

impl<D, R> DynamicDecimal<D, R> {
  /// Constructs a value from parts whose capacity and sign invariants have already been proved.
  #[inline]
  const fn from_valid_parts(coefficient: R, scale: i32) -> Self {
    Self {
      coefficient,
      scale,
      digits: PhantomData,
    }
  }

  /// Borrows the unscaled integer coefficient.
  #[must_use]
  #[inline]
  pub const fn as_repr(&self) -> &R {
    &self.coefficient
  }

  /// Borrows the unscaled integer coefficient and copies the scale.
  #[must_use]
  #[inline]
  pub const fn as_parts(&self) -> (&R, i32) {
    (&self.coefficient, self.scale)
  }

  /// Returns the signed decimal scale `s`, where the value is `coefficient * 10^(-s)`.
  #[must_use]
  #[inline]
  pub const fn scale(&self) -> i32 {
    self.scale
  }
}

impl<D, R> Clone for DynamicDecimal<D, R>
where
  R: Clone,
{
  #[inline]
  fn clone(&self) -> Self {
    Self {
      coefficient: self.coefficient.clone(),
      scale: self.scale,
      digits: PhantomData,
    }
  }

  #[inline]
  fn clone_from(&mut self, source: &Self) {
    self.coefficient.clone_from(&source.coefficient);
    self.scale = source.scale;
  }
}

impl<D, R> Copy for DynamicDecimal<D, R> where R: Copy {}

#[cfg(feature = "zeroize")]
impl<D, R> DynamicDecimal<D, R>
where
  R: ::zeroize::Zeroize,
{
  /// Zeroes the coefficient and scale in place.
  #[inline]
  pub(crate) fn zeroize_parts(&mut self) {
    ::zeroize::Zeroize::zeroize(&mut self.coefficient);
    ::zeroize::Zeroize::zeroize(&mut self.scale);
  }
}
