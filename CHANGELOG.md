# UNRELEASED

BREAKING CHANGES

- With `std` or `alloc`, serde's integer byte helpers can take a temporary block above
  `WORK_STACK` on heap storage or with `small-stack`. A borrowed input needs no byte buffer.
- A wide integer reader can allocate one temporary block of working space under `WORK_STACK`,
  even if the input eventually fails its range check. Only success allocates a result.
- For a nonzero heap integer, `to_base_le` now allocates a private copy. Wide integer
  formatting and collected output can also allocate one block of working space under the
  same limits as arithmetic.
- The `postgres-types` integration reports `DbError`, which gains `UnexpectedType` and
  `ScaleTooLarge` (with `is_unexpected_type` and `is_scale_too_large`), in place of `PgNumericError`
  and `TryFromSliceError`. `PgNumericError` is removed.
- The traits are in the new module `karat::traits` and no longer at the root:
  `use karat::traits::FixedDecimal`. `use karat::*` brings types, aliases and macros alone into
  scope, so it no longer hides the methods of a native number behind a reference, such as
  `x.max(0.0)` for `x: &f32`.

FEATURES

- `Growing` coefficient storage and `GrowingDecimal<D = U4096>` (`DynamicDecimal<D, Growing>`,
  under `std` or `alloc`, up to 1,048,576 digits): guarded on-demand `u64` word storage (zero uses
  no allocation, wiped on replacement/error/unwind under `zeroize`) implementing `VariableScale`
  with word import/export, bounded parsing and all four formats, digit counts, normalization,
  ordering, hashing, rescaling/rounding, exact linear and product arithmetic, nonnegative integer
  powers, multi-word division (`div_round`, `checked_div`, `div_exact_at`, `div_exact`,
  `checked_div_exact`, `div_significant`), remainders and ticks (`try_rem`, `checked_rem`,
  `quantize`, `is_multiple_of`), precision/fixed/integer/binary-float conversions, exact standard
  operators (`+`, `-`, `*`, `%`, unary `-`, compound assignments with owned buffer reuse, `Sum`),
  and generic `serde`, `num-traits`, `rust-decimal`, and `bigdecimal` integrations.
- `Float`: the arithmetic of the formats that have NaNs: `add_round`, `sub_round` and `mul_round`,
  `const fn`s of every storage that round the exact result once in any `RoundingMode`; `+`, `-`,
  `*` and their assignments, to nearest, ties to even; `midpoint`, the exact mean rounded once;
  `Sum`, from `-0`, and `Product`, which round at every step. The first NaN operand comes back
  quieted, and an invalid operation gives the default NaN. `FloatNan` has the methods and the
  operators for generic code, and for `f32` and `f64`.
- `Float`'s `Display`, `Debug`, `LowerExp` and `UpperExp` support a precision: they write the exact
  value rounded once, half to even, to any number of digits, without an allocation.
- `Float`, the bridge with the integers of any width: `Uint`, `Int`, `NonZeroUint` and `NonZeroInt`
  of every storage, and the native `NonZero` integers, are `FloatSource`s, and `Uint` and `Int`
  implement `IntFromFloat`. On `Uint` and `Int`, and through `IntegerFloat`, `round_from_float`,
  `exact_from_float`, `checked_from_float`, `saturating_from_float` and `strict_from_float` take a
  float of any format, and `to_f128` gives the nearest `f128`; as `const fn`s, `round_from_f128`
  and its neighbors take an `f128`. Each rounds the exact value once: with `Up05`, into an integer
  by the last decimal digit, and into a float by the last bit. `From` converts a `Uint` and an
  `Int` into each `Float` that holds every value of the width.
- With the `arbitrary`, `proptest` and `quickcheck` features, every `Float` implements the
  `Arbitrary` trait of the crate: an edge value of its format one time in eight, with either sign,
  and otherwise uniform bits, so that every encoding can occur; seven in eight patterns of `f80` get
  the integer bit that their exponent asks for. `proptest` and `quickcheck` shrink a float toward
  zero, and a number by keeping its highest set bits and by moving its exponent toward 0.
  `karat::proptest` gains `FloatStrategy` and `FloatValueTree`.
- `Atomic<T>` for `FixedBits` over a native storage, a set of flags, with the alias
  `AtomicBits<Bits, Repr>`: `bit_set`, `bit_clear` and `bit_toggle` change one bit and return its
  previous value, and panic on an index out of range; `fetch_and`, `fetch_or`, `fetch_xor` and
  `fetch_nand` return the previous flags. Over `u128` with the `portable-atomic` feature.
- `Rounded<Decimal<I, F, R>, P>` and `Rounded<Scaled<Decimal<I, F, R>>, P>` read PostgreSQL `REAL`
  and `DOUBLE PRECISION` columns by the shortest text of the float, rounded once under `P`.
- `OrderedBytes<T>` and `CanonicalText<T>` hold `Rounded<T, P>`, `Wrapping<T>` and `Saturating<T>`
  whenever they hold `T`, with `From` back to the wrapper; reading neither rounds nor wraps nor
  saturates.
- `Coefficient<T>` in `karat::db` is the coefficient of a decimal as an integer: `to_i64` for a
  type of at most 18 digits, and `try_from_i64` for one of any number.
- With the `postgres-types` feature, the forms of `karat::db`: `OrderedBytes` as `BYTEA`,
  `CanonicalText` as `TEXT` or `VARCHAR`, and `Coefficient` as `INT8`, which also reads `INT2`,
  `INT4` and a `NUMERIC` without a scale, as the `sum` of a `BIGINT` column is one.
- `Float`:
  - `parse`, `FromStr`, `round_from_str`, `saturating_from_str`, `checked_from_str` and
    `exact_from_str` read the texts that `f64` reads, of any length and with any exponent, and
    round once, in any `RoundingMode`; all but `FromStr` are `const fn`s of every storage, and
    `BinaryFloat` has them for `f32` and `f64` too. They allocate nothing. The error is
    `ParseFloatError`, whose `kind` is a `ParseFloatErrorKind`.
  - The formats with NaNs, and `FloatNan`, have 21 mathematical constants, `PI` to
    `FRAC_2_SQRT_PI`, named as in `core::f64::consts`, each rounded once to nearest.
  - `to_degrees` and `to_radians`, for the formats with NaNs.
- `Float`: division, square root, remainders and powers of two for the formats that have NaNs:
  `div_round` and `sqrt_round`, which round the exact result once in any `RoundingMode`, `/`, `/=`,
  `recip` and `sqrt`, to nearest, ties to even; `%`, `%=` and `rem`, the exact remainder of the
  division toward zero, and `remainder`, that of the division to nearest; `div_euclid` and
  `rem_euclid`, each the exact value rounded once; `scalbn` and `scalbn_round`, `ilogb` and
  `frexp`. `FloatNan` has them for generic code, `rem` as `%`, and for `f32` and `f64`.
- `Float`: `mul_add_round` and `mul_add`, `self * a + b` with one rounding, in any `RoundingMode`
  and to nearest, ties to even, as `const fn`s of every storage of the formats that have NaNs, and
  through `FloatNan` for `f32` and `f64`. A zero times an infinity is invalid whatever the addend
  is.
- `Float`: the exceptions of IEEE 754: `FloatExceptions` holds invalid, divide by zero, overflow,
  underflow and inexact, and `add_status`, `sub_status`, `mul_status`, `div_status`, `rem_status`,
  `remainder_status`, `sqrt_status`, `mul_add_status`, `scalbn_status`, `round_to_integral_status`,
  `round_from_status` with its `f32`, `f64` and `f128` forms, `round_to_f32_status`,
  `round_to_f64_status` and `round_from_str_status` return them with the result of the plain form.
  Underflow is decided after rounding.
- With the `num-traits` feature, `Float` implements `Bounded`, `TotalOrder`, `ToPrimitive`,
  `FromPrimitive`, `NumCast`, and `AsPrimitive` (both ways with the native numbers, and between two
  formats) in every format and storage, and in the formats whose encoding has NaNs `Zero`,
  `ConstZero`, `One`, `ConstOne`, `Num`, `Signed`, `Inv`, `MulAdd`, `MulAddAssign`, `Euclid`, and
  `FloatConst`. `FromPrimitive` and `NumCast` return `None` where the format does not have the
  value. `Num::from_str_radix` takes the radix 10 alone: any other is the new
  `ParseFloatErrorKind::UnsupportedRadix`. With the `maths` feature too, the formats with NaNs have
  `Pow<i32>` and `Pow` by themselves, and those with infinities `FloatCore`, and with `std`
  `num_traits::Float`. Their `integer_decode` panics for an `f128` with more than 64 significant
  bits, which its `u64` cannot hold.
- With the `rand` feature, `Float` is sampled in every format and storage:
  - `StandardUniform`, `OpenClosed01`, and `Open01` sample `Float` in every format and storage as
    they sample an `f32`: the multiples of `2^-n` in the interval, each with the same probability,
    where `n` is the precision of the format, or less where the format has no number so small.
  - `UniformFloat` samples a range of `Float`: a number on an even grid between the ends, as `rand`
    does for an `f64`, rounded into the format toward negative infinity for `low..high`, which never
    gives `high`, and to nearest for `low..=high`. A bound that is not finite and a width that is an
    infinity in `f128` are `Error::NonFinite`.
  - One state of a generator gives the same value in every storage of a type, and the same `Float`
    on every target. The sequence can change in any release.
- `Float`: with the `serde` feature, `Float` implements `Serialize` and `Deserialize`, in a form
  that depends only on its format: the formats of 16 bits or fewer as the `f32` that holds the
  value, read from any number of a human-readable data format, rounded to the nearest value, ties
  to even, or from a string; `f80` and `f128` as their shortest text, read from a string alone,
  since a number arrives as an `f64`, which holds fewer digits than they do. A number whose rounded
  value is beyond the finite range is an error, and so is an infinity or a NaN that the format does
  not have. JSON writes `null` for an infinity and a NaN of the former, as for an `f32`.
  `karat::serde::float_text` writes every float, `f32` and `f64` included, as its text, with `NaN`
  and `inf` by name, and `karat::serde::float_bits` as the integer of its bits, which keeps every
  encoding. No error that karat builds names the input.
- With the `borsh` feature, `Float` writes the `ceil(BITS / 8)` little-endian bytes of its
  encoding, as `borsh` does an `f32`, and refuses a NaN in both directions. A pseudo-denormal of
  `f80` is written as the normal number of its value, and does not read.
- With the `schemars` feature, `Float` is a `number` between the numbers that JSON has for the ends
  of its range, in the formats of 16 bits or fewer, and a `string` with a pattern in `f80` and
  `f128`; `Atomic<T>` has the schema of its value.
- With the `zeroize` feature, `Float` implements `DefaultIsZeroes` in every storage (and a slice of
  floats is wiped too), becoming `+0`, and `Atomic<T>` implements `Zeroize`.
- `Atomic<T>` for `Float` over a native storage, with the alias
  `AtomicFloat<Exponent, Significand, Encoding, Repr>` and one for each format, `AtomicF16` to
  `AtomicF4E2M1`, and for `f32` and `f64`, `AtomicF32` and `AtomicF64`: `fetch_add` and
  `fetch_sub`, rounded to nearest, for the floats that have a NaN; `fetch_max` and `fetch_min`,
  which order `-0` below `+0` and pass over a NaN; `fetch_neg` and `fetch_abs`; and `as_bits`, the
  cell itself, where the format fills its storage. The exchanges compare bits. `AtomicF80` and
  `AtomicF128` need the `portable-atomic` feature.
- `Atomic<T>`: the casts of core's atomics, as `const fn`s: `get_mut` and `get_mut_slice` lend the
  values in atomics, `from_mut` and `from_mut_slice` lend values as atomics, and `from_ptr` makes
  an atomic of a pointer. `from_mut` and `from_mut_slice` exist where a value is aligned as its
  atomic is: not for 128 bits, and not for 64 bits on 32-bit x86 Linux, for example.
- `Float`, the bridge with the decimals: `Decimal` and `Scaled` of every storage are
  `FloatSource`s, so `T::round_from(&x, mode)` gives any float, and `to_f128` the nearest `f128`.
  `round_from_float` reads the exact binary value of a float of any format, as `round_from_f128`
  does in a `const fn`, and `from_float_shortest` its shortest text; each rounds once.
  `DecimalFloat` has them, for generic code, for `Scaled` and for the heap storages.
- `FloatSlice`: conversions between slices of any two floats, `f32` and `f64` included:
  `cast_from_slice`, `round_from_slice` and `saturating_from_slice` write into a slice, and with
  the `std` or the `alloc` feature `cast_to_vec` returns a `Vec`. Each element is what the
  conversion of the single value gives.
- `Float`: views without a copy, where the format fills its storage: `from_bits_slice`,
  `from_bits_slice_mut`, `as_bits_slice` and `as_bits_slice_mut` as `const fn`s, and with the `std`
  or the `alloc` feature `from_bits_vec` and `into_bits_vec`, which keep the allocation. `f80` has
  them over `[u8; 10]` and `[u16; 5]` and not over its default `u128`, and `f6e2m3`, `f6e3m2` and
  `f4e2m1` have none.
- With the `bytemuck` feature: `Pod` for `Float` in a format that fills its storage, which `f80`
  does over `[u8; 10]` and `[u16; 5]` and not over `u128`; `Zeroable` for `Float` in every format
  and storage, and for `Atomic`.
- With the `zerocopy` feature: `IntoBytes`, `Immutable`, `KnownLayout` and, over a storage of
  bytes, `Unaligned` for `Float` over every storage.
- Optional `sqlx` (`0.9`, `default-features = false`) integration across all inline and heap
  storages, with the errors of `karat::db`:
  - The feature `sqlx`: `FixedBytes`, `FixedHash`, `FixedBits` and `OrderedBytes` as bytes, and
    `CanonicalText` as text, in every driver of `sqlx`. A `NULL` is an error for a type that is no
    `Option`, in SQLite too.
  - The feature `sqlx-postgres`: what `postgres-types` writes and reads, and their arrays, in the
    binary format and, but for bytes, in the text format of `raw_sql`.
  - The feature `sqlx-mysql`, for MySQL and MariaDB: decimals of at most 65 digits, 30 of them after
    the point, as `DECIMAL`, integers in the integer type of their width and from 65 bits on as
    `DECIMAL`, to 215 bits or 216 with a sign, and `Coefficient` as `BIGINT`. `Rounded` also reads
    `FLOAT` and `DOUBLE`, by the shortest text of the float.
  - The features `sqlx-sqlite` and `sqlx-any`, for SQLite and for the driver `Any`: integers to 63
    bits, or 64 with a sign, and `Coefficient` as native integers, and `Rounded` read from a float.
    A decimal has no type there, since SQLite has none: store it as `OrderedBytes`,
    `CanonicalText` or `Coefficient`.
  - With each feature that names a driver, `Float` of at most 16 bits in a column of floats, written
    as an `f32`, and read, rounded once, from a float of either size, and on SQLite and through
    `Any` from an integer too. A number beyond the range of the format is an error on reading, and
    so is a NaN or an infinity on writing where the server has no value for it. `f80` and `f128`
    have no column type: their `CanonicalText` does.
- `CanonicalText<T>` also holds a `Float` of every format, as the text that `{:e}` writes, in at
  most 44 characters. A NaN has no text there: a driver refuses to write it, and it does not read.
- With the `postgres-types` feature, `Float` of at most 16 bits maps to `REAL` and
  `DOUBLE PRECISION`, and their arrays, which hold each of its values. Reading rounds once, and a
  number beyond the range of the format is an error.
- Optional `diesel` (`2`, `default-features = false`) integration across all inline and heap
  storages, with the errors of `karat::db`:
  - The feature `diesel`: `AsExpression` and `Queryable`, a decimal as `Numeric`, an integer as
    `SmallInt`, `Integer`, `BigInt` and `Numeric`, `FixedBytes`, `FixedHash`, `FixedBits` and
    `OrderedBytes` as `Binary`, `CanonicalText` as `Text`, and `Coefficient` as `BigInt`.
  - The feature `diesel-postgres`: the decimals, integers, bytes and texts that `postgres-types`
    writes and reads, and their arrays, but no floats. An integer for a column that does not hold
    all of its values does not compile.
  - The features `diesel-mysql` and `diesel-mariadb`: decimals and integers of at most 65 digits,
    `TinyInt` and the four `Unsigned` types, bytes and texts.
  - The feature `diesel-sqlite`: integers to 64 bits, bytes and texts, and a `Rounded` from a float.
    A decimal has no type there, and holding one does not compile.
- With the `maths` feature, `Float` has mathematical functions for the formats that have NaNs:
  `exp`, `exp2`, `exp10`, `exp_m1`, `exp2_m1`, `exp10_m1`, `ln`, `log2`, `log10`, `ln_1p`,
  `log2_1p`, `log10_1p`, `log`, `powf`, `powi`, `nth_root`, `cbrt`, `compound`, `sin`, `cos`, `tan`,
  `sin_cos`, `sin_pi`, `cos_pi`, `tan_pi`, `sin_cos_pi`, `asin`, `acos`, `atan`, `asin_pi`,
  `acos_pi`, `atan_pi`, `atan2`, `atan2_pi`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`,
  `hypot` and `recip_sqrt`, to nearest, ties to even, and the `_round` form of each, as `exp_round`,
  in every `RoundingMode`. The `_status` form, as `exp_status`, gives the exceptions of IEEE 754
  beside the result. They are `const fn`s of every storage that round the exact value once.
  `FloatMaths` has them for generic code, and for `f32` and `f64`.
- `wasm` lets a Rust web client exchange exact integers, prices, byte arrays, hashes and binary
  floats with JavaScript through `traits::WasmValue`. Invalid inputs return `wasm::WasmError`.
  The `eip55` feature adds checked Ethereum address conversions.
  With `bs58`, `FixedBytes` and `FixedHash` gain `from_js_base58` and `to_js_base58` for plain
  Base58 strings.
- `Uint` and `Int` compute wide square roots by divide and conquer. Other roots refine a
  root of the high bits by Newton's method or find a short root bit by bit. The roots share
  one working space across all steps and follow `WORK_STACK` on heap storages and with
  `small-stack`. The inherent methods of inline integers remain `const fn`s.
- `Uint` and `Int` narrow wide integer logarithms to at most two possible exponents and decide
  between them by comparing one exact power. `ilog10`, `ilog` and their checked forms follow
  `WORK_STACK` on heap storages and with `small-stack`, except that `ilog` and `checked_ilog` for
  one-limb bases other than ten in storage up to 1024 bits keep their two arrays on the stack
  (at most 256 bytes together). `ilog2` needs no working space.
- `Uint` and `Int` convert wide decimal and radix output by divide and conquer. Decimal and
  exponent formatting and collected digits can use one temporary block under `WORK_STACK`.
  Power-of-two radixes read bits directly. `to_base_le` owns one private allocation for a
  nonzero heap integer, and advancing the iterator allocates nothing.
- `Uint`, `Int` and their nonzero forms read integer text with bounded prefix checks. Byte
  digits and text in power-of-two radixes pack directly, and wide inputs in other radixes
  can use divide and conquer. Base iterators are read once. Inline parsing stays `const`.
- Serde reads separated `ruint` digits directly. GraphQL reads signed hexadecimal without
  copying the input, and `CanonicalText` checks integer spelling before allocating a result.
  PostgreSQL integer `NUMERIC` conversion reuses its group buffer for wide magnitudes.
- With `alloy-rlp`, unsigned integers use Ethereum scalar encoding. Fixed bytes, hashes and bits
  retain their full width. A failed read leaves the input unchanged.
- With `subtle`, integers, bits, bytes and hashes implement `ConstantTimeEq`. The unsigned types,
  bits, bytes and hashes support conditional selection when `Copy`, and `Uint` supports ordering.
  Timing depends on the compiler and target. Arithmetic, parsing and text remain variable-time.
- With `num-bigint`, owned and borrowed integers convert exactly to and from `BigUint` and `BigInt`.
  An out-of-range value gives the same `TryFromIntError` as a native integer conversion.
- With `parity-scale-codec`, the fixed Borsh layouts except floats are also SCALE layouts, with
  memory tracking on decode.
- With `ndarray`, integers, decimals, floats and their arithmetic wrappers are scalar right operands.
- With `defmt` on bare metal, integers through 128 bits use native formats. Wider integers,
  decimals, bytes, hashes, bits, floats, rounding modes and errors send their `Display` text.
- With `pyo3`, integers, decimals, bytes, bits, hashes and floats convert to and from Python
  objects without rounding. Hashes accept either case and write lowercase. Arithmetic wrappers
  support any value with the corresponding PyO3 conversion. Exceptions raised in Python by
  `__index__` keep their type and traceback.
- With `rkyv`, integers, decimals, bits, bytes, hashes, floats, rounding modes and their wrappers
  have fixed-width archives. `access` checks the structure. Use `checked()` to validate the value
  in place, or `try_to_native()` or deserialization to check and copy it.
- `Decimal::as_repr` lends the coefficient, `FixedNonZero::as_integer` the integer of a non-zero
  type, and `IntegerBytes::word` reads 64 bits at a time, none of them with a copy of a heap
  storage.
- Heap integers avoid full-width stack copies of wide results for bounds, bit operations,
  shifts, rotations, byte swaps, midpoints, absolute differences, mixed signs and the wrapping,
  overflowing, carrying, borrowing and saturating forms of addition, subtraction and negation.
  Boxes can stage up to `min(512, WORK_STACK)` bytes inline.
- `Monty` and `ConstMonty` keep a `Uint` in Montgomery form across a chain of operations modulo
  one odd integer. Borrow `MontyParams` or name the modulus with `monty_modulus!`. Both implement
  `MontyOps`, including squaring, inversion and powers with a public exponent of any width.
  `MontyParams` can be cloned and uses only the modulus for equality and hashing.
- `QuantityText` and `FixedHexText` read and write hexadecimal quantities and fixed-width hex on
  byte slices without `serde`. `from_prefixed` also reads binary, octal and decimal integers.
  `ParseNumberError` gives the rule and byte index.
- `FixedDecimal::checked_copy_coefficient_le` and `checked_from_coefficient_le` move the coefficient
  of a decimal over any storage to and from little-endian bytes of any length.
- `FixedBytes` and `FixedHash` build heap results in place for byte, hex, integer and bit-array
  constructors, borrowed bitwise operators and shifts, rotations, bit reversals and byte swaps.
  Boxes can stage up to `min(512, WORK_STACK)` bytes inline.
- Heap integers read words, bytes, limbs, floats and other integers straight into their storage.
- Heap integers fill the returned storage for wrapping, overflowing and saturating products
  and powers, both halves of a carrying product, roots and the next power of two. A widening
  product builds its inline result from the operands' words. Signed products and powers
  include any temporary magnitudes in the working-space bound.
- Integer division writes the requested quotient, remainder or pair. Heap results with
  known success follow the box staging limit and the shared-storage placement rules.
  Divisibility needs no result array. Signed division reads magnitudes without full-width
  copies of the operands.
- `gcd` and `extended_gcd` of heap integers write their results in place and read signed
  operands without copies on the stack.
- Modular and Montgomery operations of heap integers write their results in place.
- `pow_mod` with an odd modulus of up to 1024 bits runs on fixed arrays, and `Monty::pow`
  takes windows for exponents of more than 64 bits.
- `DynamicDecimal<Digits, Repr>`, `DynamicDecimalError`, `traits::VariableScale` and
  `traits::ConstVariableScale` pair a compile-time digit capacity with a run-time signed `i32`
  scale over native integer coefficients (`i8` to `i128` and `u8` to `u128`).
- `DynamicDecimal` supports full-width `Int` and `Uint` limb arrays over `[u32; N]` (32 to 1024
  bits) and `[u64; N]` (64 to 1024 bits), up to 307 signed or 308 unsigned digits, with short
  aliases `D18`, `D38`, `D76`, `D100` and `D307` in `karat::aliases`.
- With `std` or `alloc`, `DynamicDecimal` supports heap-allocated limb arrays in `Box`, `Rc`, and
  `Arc` (with `triomphe::Arc` under `triomphe`), retaining caller allocations across `from_parts`
  and `into_parts`; with `zeroize`, valid mutable inline and `Box` `DynamicDecimal` rows wipe
  their coefficient and scale in place.
- `DynamicDecimal` parses finite decimal text with `parse`, `parse_with_limits` (using root
  `DecimalLimits`), and `FromStr`, preserving exact coefficients and scales under bounded input
  length, digit count, and absolute scale limits.
- `DynamicDecimal` implements `Display`, `Debug`, `LowerExp`, and `UpperExp` (including
  engineering `{:#e}`/`{:#E}`), preserving trailing zeros and scale on default display round trips
  without expanding extreme exponents or rounding on precision.
- `DynamicDecimal` implements numeric `PartialEq`, `Eq`, `PartialOrd`, `Ord`, and `Hash`, plus
  `coefficient_digits`, `significant_digits`, `is_integer`, `normalize`, `compare`, `min_ref`, and
  `max_ref`, completing the `VariableScale` supertraits.
- `DynamicDecimal` adds explicit single-pass rounding and scale adjustment via `rescale_exact`,
  `rescale`, `round_integer`, `round_dp`, and `round_significant` across all eight `RoundingMode`
  policies.
- `DynamicDecimal` adds exact addition, subtraction, negation, absolute value, and left-to-right
  summation (`try_add`, `checked_add`, `try_sub`, `checked_sub`, `try_neg`, `checked_neg`, `abs`,
  `try_sum`, and `checked_sum`) aligned to the operands' finest scale without implicit
  normalization.
- `DynamicDecimal` adds exact and single-rounded multiplication (`try_mul`, `checked_mul`,
  `mul_round`) and exact nonnegative integer powers (`try_pow`, `checked_pow`), and exposes the
  28-digit alias `karat::aliases::D28` over `i128`.
- `DynamicDecimal` adds single-rounded and exact division at an explicit scale (`div_round`,
  `checked_div`, and `div_exact_at`) across all storages and `RoundingMode` policies.
- `DynamicDecimal` adds terminating exact division (`div_exact`, `checked_div_exact`) and
  significant-digit division (`div_significant`), detecting non-terminating ratios before scale or
  capacity overflow and adjusting carries to `10^p` before range checks.
- `DynamicDecimal` adds exact truncating remainders (`try_rem`, `checked_rem`) with bounded
  modular exponentiation across extreme scale gaps, plus single-round tick quantization
  (`quantize`) and exact divisibility checks (`is_multiple_of`).
- `DynamicDecimal` exposes exact unsigned little-endian `u64` magnitude word access
  (`from_words_le`, `magnitude_len`, `copy_magnitude_to`) and exact capacity/storage conversions
  (`to_precision`).
- `DynamicDecimal` implements exact `+`, `-`, `*`, `%`, signed unary `-`, and `Sum` across owned
  and borrowed operands (plus `+=`, `-=`, `*=`, and `%=` on inline and `Box` storages), reusing
  owned `Box` allocations on success and panicking without mutation on failure.
- `DynamicDecimal` adds exact conversions with fixed-scale `Decimal` and `Scaled` decimals
  (`from_decimal`, `to_decimal`, `from_scaled`, and `to_scaled`) without rounding.
- `DynamicDecimal` adds sealed `traits::DecimalInteger` and exact integer imports (`from_integer`)
  from primitive integers and `Int`/`Uint` values of any width and storage.
- `DynamicDecimal` adds exact integer exports (`to_integer`) to primitive integers and `Int`/`Uint`
  values of any width and storage, expanding negative scales in target width without rounding.
- With the `rust-decimal` feature, `DynamicDecimal` exchanges exact borrowed coefficient-and-scale
  pairs with `rust_decimal::Decimal` through `TryFrom` across all `VariableScale` storages
  without rounding, normalizing, or allocating temporary storage.
- With the `bigdecimal` feature, `DynamicDecimal` exchanges exact borrowed coefficient-and-scale
  pairs with `bigdecimal::BigDecimal` through `TryFrom` across all `VariableScale` storages
  using `bigdecimal::num_bigint` without rounding, normalizing, or heap scratch on fixed storages.
- `DynamicDecimal` adds exact, shortest, and single-rounded binary floating-point inputs
  (`from_float_exact`, `from_float_shortest`, `round_from_float`, and `const fn` `f64` forms)
  across `f32`, `f64`, and all `karat::Float` formats and storages.
- `DynamicDecimal` adds direct exact, shortest-agreement, and single-rounded binary floating-point
  outputs (`to_float_exact`, `to_float_shortest`, `round_to_float`, and `const fn` `f64` forms)
  across `f32`, `f64`, and all `karat::Float` formats and storages.
- With the `serde` feature, `DynamicDecimal` serializes as its exact `Display` string and
  deserializes only from strings across all formats with redacted errors; with `num-traits`,
  `DynamicDecimal` implements `One`, `ConstOne` (inline rows), `CheckedAdd`, `CheckedSub`,
  `CheckedMul`, `CheckedRem`, and `CheckedNeg` (signed rows).
- With the `postgres-types` feature, fixed-width `DynamicDecimal` implements `FromSql` and `ToSql`
  for PostgreSQL binary `NUMERIC` (and `NUMERIC[]` / `Option`), preserving exact coefficients and
  scales in `0..=16383` without rounding.
- Checked, strict and parsed results of heap integers are computed within the working space, not
  in an extra array on the stack.
- Operators that keep the box of an operand, and compound assignments, change it in place. A panic
  leaves the operand unchanged.
- `Sum` and `Product` of heap integers keep one accumulator, and products one block of working
  space, over all items.

PERFORMANCE

- Integer text and digit-slice parsing (`from_str_radix`, `FromStr`, `n!`, `checked_from_radix_be`
  and `checked_from_radix_le`) avoids limb passes for leading zeros.
- Integers, `Decimal` and `Float` write decimal digits in pairs and split wide magnitudes into
  groups of 19 digits. Radix output over 128-bit limbs splits each chunk into 64-bit pieces.
  `Decimal` over 64-bit and wider storages and `Float` read runs of eight digits at a time.

FIXES

- `mul_redc`, `square_redc`, `checked_mul_redc` and `checked_square_redc` reject width-zero types
  (modulus 0), returning `None` in the checked forms and panicking in the plain forms, as for every
  other zero modulus.
- `Layout` rejects non-canonical `typenum` digit counts with leading zero bits (such as
  `UInt<UTerm, B0>`), preventing `Decimal::ONE` and empty products from exceeding `MAX`.
- GraphQL scalar `is_valid` performs full value validation matching `parse`, so malformed scalar
  arguments are rejected during request validation before any resolver runs.
- `FloatLayout` is sealed against downstream implementations with local storage types.
- An unsigned `Coefficient` refuses the text `-0` as `DbError::Negative` instead of reading zero.

# 0.1.0 (December 26th, 2026)

FEATURES

- `Decimal<Integral, Fraction, Repr>`: exact fixed-point decimal numbers with type-level digit
  counts, stored in a native integer from `i8` to `i128` or from `u8` to `u128` (up to 38 digits),
  or in a wide integer from `i192` to `i1024` or from `u192` to `u1024` (up to 307 digits, or 308 in
  an explicit `u1024`).
  - `const fn` constants and methods for each inline storage: `ZERO`, `ONE`, `MIN`, `MAX`,
    `parse`, `from_repr`, `repr`, `checked_add`, `checked_sub`, `is_zero` and `is_positive`, plus
    `neg`, `abs` and `is_negative` for signed storages.
  - The operators `+`, `-`, `+=` and `-=` between two values of one type, `+` and `-` also between
    two references, and `Sum` for values and references. A result outside the range of the type
    panics in every build, whatever `overflow-checks` is, with the message of the native
    operators; `checked_add` and `checked_sub` return `None` instead. `*` and `/` are the methods
    `exact_mul` and `div_round`.
  - `const fn` `checked_rem`, the exact remainder with the sign of the dividend, and
    `saturating_add` and `saturating_sub`, which return the limit that the result passes.
  - `const fn` `trunc`, `fract`, `floor` and `ceil`, the parts of a value in its type, where
    `floor` and `ceil` report a result out of range as `ConvertError::OutOfRange`, and
    `is_integer`, `order_of_magnitude`, `significant_digits` and `fraction_digits`, the digits of a
    value as `{:e}` and `Display` write them.
  - `exact_mul`, `widen` and `try_convert` between decimal types.
  - The conversions with the floats, for interchange and display, not for arithmetic that must be
    exact. `to_f64` and `to_f32`, `const fn`s of every inline storage, return the nearest float,
    ties to even, rounded once, the float that parsing the text of the decimal gives; like `trunc`,
    `floor` and `ceil`, they round without a `RoundingMode`. `to_f64` never gives an infinity, and a
    subnormal float only for the two smallest values above zero of a type with 308 fraction digits.
    `to_f32` gives the infinity of the sign of the value for a magnitude that rounds to `2^128` or
    more, a subnormal float for one that rounds below `2^-126`, and a zero with the sign of the
    value from `2^-150` down. From a float, each reading is rounded once with a `RoundingMode` to
    the fraction digits of the type: `round_from_f64` and `round_from_f32`, `const fn`s, read the
    exact binary value, and `from_f64_shortest` and `from_f32_shortest` the shortest text that
    parses back to the float, so that `0.1` reads as `0.1`. NaN and the infinities are reported by
    `FromFloatError`, and `-0.0` is zero. The sealed trait `DecimalFloat` gives the six to generic
    code.
  - Exact parsing through `FromStr`, and the shortest exact text through `Display` and `Debug`.
  - Parsing accepts the numeric strings of the General Decimal Arithmetic specification, every
    form that `f64` parses (signs, `.5`, `5.`, exponents) and `_` separators as in Rust literals,
    and reports infinity and NaN as the new `ParseErrorKind::NotFinite`. Exponents of any size are
    applied exactly.
  - `dec!`, a decimal literal checked at compile time, of the type that its context expects or
    names: `dec!(0.01)`, `dec!(-2.5e-3 as Price)`.
  - Scientific notation through `LowerExp` and `UpperExp`, `{:e}` and `{:E}`: the significant
    digits with the point after the first, and the exponent, as in `6.42505e4`, with zero as `0e0`.
    The flags work as for `Display`, but for `#`: `{:#e}` and `{:#E}` write engineering notation,
    as in `12.345678e6`, with an exponent that is a multiple of three and one to three digits
    before the point. The alternate flag has this meaning for a decimal alone: the exponent formats
    of the floats of the standard library and of `Uint` and `Int` ignore it. The precision is the
    minimum number of mantissa fraction digits, so it never rounds, unlike the precision of the
    primitive types and of `Uint` and `Int`.
  - Unsigned storages from `u8` to `u128`, named explicitly (`u64` holds 19 digits, one more than
    `i64`): values are never negative, parsing reports a negative number as
    `ParseErrorKind::Negative`, and `checked_sub` returns `None` below zero. The product of two
    unsigned storages is unsigned, `widen` never converts a signed storage to an unsigned one, and
    `try_convert` reports a negative value as `OutOfRange`.
  - `ParseErrorKind::Negative`, for `-` followed by a finite number read into an unsigned storage,
    whatever its magnitude, `-0` included. `-` alone, a second sign and other invalid text after
    the sign are `InvalidSyntax`, and `-inf` is `NotFinite`. The kind comes after `NotFinite` and
    before `OutOfRange`, as the sign is decided after the syntax and before the value.
  - The wide storages are `i192` to `i1024` and `u192` to `u1024`, every 64 bits, for decimals of up
    to 307 digits, or 308 in an explicit `u1024`, each with the constants, the `const fn`s and
    `dec!`. The product of any two decimals of at most 512 bits has a type. Any uint256 amount fits
    `Decimal<U60, U18, u320>`, and `widen` and `try_convert` convert between native and wide
    storages.
  - The errors `ParseErrorKind`, `ConvertError`, `QuantizeError` and `DivideError` have a
    `const fn` predicate for each variant, such as `is_out_of_range`.
  - The constants `INTEGRAL`, `FRACTION` and `DIGITS`, the digit counts of the type, and over an
    inline storage `SIGNED`, `true` for a signed storage and `false` for an unsigned one, so that
    generic code can derive a display scale or a step from the fraction digits of a type.
  - The sealed traits of a decimal type in two layers, the general one with one implementation
    for every storage and the const one for every inline storage. The general layer requires
    `Clone` but not `Copy`: `FixedDecimal`, with the digit
    counts, `SIGNED`, the storage as `Repr`, `repr`, `from_repr`, `zero`, `max_value`,
    `min_value`, `is_zero`, `is_positive`, `checked_add`, `checked_sub`, `checked_rem`,
    `saturating_add`, `saturating_sub`, `quantize`, `is_multiple_of`, `trunc`, `fract`, `floor`,
    `ceil`, `is_integer`, `order_of_magnitude`, `significant_digits`, `fraction_digits` and
    `round_significant`, `SignedFixedDecimal`,
    which also requires `Neg` and has `is_negative`, `neg` and `abs`, `UnsignedFixedDecimal`, and
    `DecimalOne`, with `one` where `Integral` is nonzero. Over an inline storage, its functions
    `zero`, `max_value`, `min_value` and `one` return the inherent constants `ZERO`, `MAX`, `MIN`
    and `ONE`. The const
    layer also requires `Copy` and has these constants, which a generic `const fn` can read:
    `ConstFixedDecimal`, with `ZERO`, `MAX` and `MIN`, and `ConstDecimalOne`, with `ONE`.
    `FixedDecimal` requires the operators `+` and `-` on values and `Sum`, and `ConstFixedDecimal`
    the assignments `+=` and `-=`. The sealed traits `ExactMul`, `WidenTo`, `ConvertTo` and
    `DivRound` each have one implementation for the decimal types that the inherent method accepts,
    so that generic code does not repeat its bounds. `ExactMul` has the product type as `Output`,
    which implements `FixedDecimal`. Because the implementations are per storage, code generic over
    `Decimal<I, F, R>` adds the bound `Decimal<I, F, R>: FixedDecimal`. The trait methods are not
    `const`; constant contexts use the inherent `const fn`s.
  - `Storage` is an integer type that stores a coefficient, and gives `Clone`, the comparisons and
    the hash. `MutableStorage` is a storage that holds it in place, so that the decimal has `+=`
    and `-=`, and `InlineStorage` one that holds it inline, so that the decimal is `Copy` too.
    `Storage::Inline` is the inline storage of the same width and sign, and `FixedDecimal::Inline`
    the decimal over it: `to_inline` copies a value into it and `from_inline` stores one, so that
    generic code computes in a `Copy` type and stores once. `DecimalAssign` has the assignments,
    and `ConstFixedDecimal` requires it.
- `Scaled<D>`: a decimal with the scale of its text, the number of fraction digits that the text
  showed, for code that must write a text back as it came.
  - A `const fn` `parse` for each inline storage and `FromStr` read the grammar of
    `Decimal::parse` and keep the scale: the fraction digits written, not counting `_`, minus the
    exponent, and at least
    0, which may exceed the fraction digits of the decimal. A scale above 65535 is the new
    `ParseErrorKind::ScaleTooLarge`, which only a text that `Decimal::parse` accepts can give, and
    which `Decimal::parse` never reports. `dec!` reads a literal of a `Scaled` and keeps its scale.
  - `Display` writes at least as many fraction digits as the scale, or the precision where it is
    larger, never rounded and without allocation; with scale 0 it writes what the decimal writes.
    `Debug` shows the scale, while equality, ordering and hashing compare the value only.
  - `const fn` `new`, `value` and `scale`, and `into_value` and `into_parts`; the scale is a `u16`.
    `From` and `Default` give scale 0.
  - The operators `+`, `-`, `+=` and `-=` and `Sum`, as for `Decimal`: their result takes the
    larger scale of its operands, and a sum over an iterator the largest scale of its items.
  - Every decimal trait, implemented once for every decimal that implements it, so that generic
    code takes a `Scaled` and a bare decimal alike: `FixedDecimal`, `DecimalAssign`,
    `ConstFixedDecimal`, the sign traits, `DecimalOne`, `ConstDecimalOne` and `DecimalFloat`, and
    `ExactMul`, `WidenTo`, `ConvertTo` and `DivRound` between `Scaled` types, with no mixed
    implementations. Sums, differences and remainders take the larger scale, also where they
    saturate to a limit, exact products the sum of the scales, saturating at 65535, quantized values
    the scale of the step, widened and exactly converted values their own, values of `round_to` and
    quotients the fraction digits of their target type, and zero, the limits, one and a value made
    from a coefficient scale 0. `trunc`, `floor` and `ceil` give scale 0, `fract` keeps the scale,
    `round_significant` gives the scale that the significant digits of its result need, at most
    65535, and `is_integer` and the digits of a value are those of the value, whatever the scale. A
    value read from the binary value of a float takes the fraction digits of the type, and one read
    from its shortest text the fraction digits of that text, at most those of the type. A concrete
    `Scaled<Decimal<I, F, R>>` needs no bound; code generic over the decimal `D` adds the bound
    `Scaled<D>: FixedDecimal`.
- `RoundingMode`, with the modes `Up`, `Down`, `Ceiling`, `Floor`, `HalfUp`, `HalfDown`,
  `HalfEven` and `Up05`. Rounding happens only where a mode is given, but for `trunc`, `floor` and
  `ceil`, which round in their own direction, and for `to_f64` and `to_f32`, which round to the
  nearest float, for native and wide storages alike:
  - `round_to` converts to any decimal type as `try_convert` does, but rounds dropped fraction
    digits with the mode instead of failing. It reports `OutOfRange` if the rounded value does not
    fit, so a negative value converts to an unsigned storage only when it rounds to zero.
  - `const fn` `quantize` rounds to a multiple of a step of the same type with the mode, and reports
    the new `QuantizeError`: `InvalidStep` for a step that is zero or negative, and `OutOfRange` for
    a multiple outside the range.
  - `div_round` divides by a decimal of any type into any decimal type, rounding the quotient once
    with the mode, and reports the new `DivideError`: `DivisionByZero` for a zero divisor, which
    never gives zero, and `OutOfRange` for a quotient outside the target's range. The intermediate
    is sized at the type level; one of more than 307 digits fails to compile, and 308 is allowed
    only when both storages are unsigned.
  - `const fn` `round_significant` rounds to a number of significant digits with the mode, in the
    type of the value, and reports `OutOfRange` where a carry leaves the range. The count is a
    `NonZero<u32>`, so a count of zero cannot be written.
  - `round_from_f64` and `from_f64_shortest`, and their `f32` forms, round a float once with the
    mode to the fraction digits of a type.
  - `const fn` `is_multiple_of` checks a value against a step without rounding it.
  - `Up05` is the `ROUND_05UP` of the General Decimal Arithmetic: away from zero if the last digit
    of the truncated result is 0 or 5. Its name is `up05` and its predicate `is_up05`.
- The `serde` feature: `Decimal` is written as its text and read from a string, never from a number,
  in every format, `Scaled` likewise with the scale of its text, and `RoundingMode` as its lowercase
  name, read leniently, without allocation in karat. A `Scaled` whose scale is above the fraction
  digits of its decimal is written through `collect_str`, as an integer above 128 bits is, and any
  other through a buffer on the stack, as a `Decimal` is. No error that karat builds names the
  input: every input but a string gets the fixed message `expected a decimal value as a string`,
  which also replaces a format error built from karat's description of the expected input; an error
  that a format builds without karat's description of the expected input passes through as the
  format wrote it, and every other format error keeps its category. The impls use `serde_core`,
  whose traits `serde` re-exports, and the feature enables no feature of any other crate.
- The `serde` feature implements `Serialize` and `Deserialize` for `Uint`, `Int`, `NonZeroUint` and
  `NonZeroInt`, at every width and in every storage, without allocation in karat. A value of up to
  128 bits is written as a number through the method of the smallest native integer of its sign
  that holds the width, `u8` or `i8` from zero to 8 bits up to `u128` or `i128` from 65 to 128, and
  a wider one as its decimal text, in every format; the form depends only on the width, the sign and
  the value. In a human-readable format, a value of up to 64 or of more than 128 bits reads from any
  integer that the format gives and from a decimal string in the syntax of `FromStr`, through the
  format's own description of its values, and a value of 65 to 128 bits from a 128-bit integer, as
  `u128` reads; in other formats each class reads through its own method. As for `u128`, a field of
  65 to 128 bits fails in an untagged enum or a flattened struct. A type above 128 bits reads a JSON
  number outside the 64-bit range only in a build whose serde_json has `arbitrary_precision`; even
  then, not from a `serde_json::Value` when the number is outside the 128-bit range and a 64-bit
  float prints the same digits. Floats never read. A non-zero integer is written as its integer, and
  zero does not read. No error that karat builds names the input; an error that a format builds
  without karat's description of the expected input passes through as the format wrote it.
- The public module `karat::serde`, with helpers for `#[serde(with = "...")]`, each a module with
  the leaves `required`, for a field of the type, and `optional`, for an `Option` of it, which take
  karat's integers and the native integers through a sealed trait: `decimal` writes and reads the
  decimal text at every width; `quantity` Ethereum's JSON-RPC QUANTITY, `0x` and the lowercase
  hexadecimal digits without leading zeros, for unsigned integers, read as go-ethereum's `hexutil`
  decodes a number; `fixed_hex` `0x` and two hexadecimal digits for each byte of the width, a
  negative `Int` as the pattern of its `Bits` bits; `typed` writes the default form and reads only
  that form, by the type in every format: for formats that cannot describe their values, and for
  fields that must not take the other form.
- `karat::serde::be_bytes` and `le_bytes` write and read the bytes of a value, most or least
  significant first, in two's complement for `Int`, up to 8192 bits; `karat::serde::ruint` writes
  the form of ruint's `Uint`, its hexadecimal text in a human-readable format and its big-endian
  bytes in another, and reads everything that ruint 1.21 reads.
- The public module `karat::db`: one form of a decimal or an integer for a column, a key or a file,
  which depends on the type and the value and never on the storage. `OrderedBytes<T>` writes bytes
  of a fixed length, `BYTES`, that sort as the values do, in a fixed layout, and `try_from_slice`
  reads them. `CanonicalText<T>` writes the one canonical text of a value, whatever the flags of the
  format, in at most `MAX_LEN` bytes, and reads no other spelling. Both hold a `Decimal`, a `Uint`,
  an `Int`, a `NonZeroUint` or a `NonZeroInt` in every storage. `DbError` says why a form does not
  read, and `DbError::find` finds it among the sources of another error.
- Heap storages, with the `std` feature or the `alloc` feature: `Uint`, `Int`, `NonZeroUint` and
  `NonZeroInt` in a `Box<[L; N]>`, for limbs `L` from `u8` to `u128`, at every width that the array
  `[L; N]` holds, such as `Uint<U4096, Box<[u64; 64]>>`. The integer has the size of a pointer, is
  not `Copy`, and has no constants and no `const fn`s: its API is the traits, with
  `FixedInteger::zero`, `min_value` and `max_value` and `IntegerOne::one` for the constants. An
  operator on two references allocates its result, a compound assignment of `Uint` or `Int` computes
  in place, and an operator with an owned operand stores its result in the allocation of that
  operand, the left one of two. A method builds only the integers that it returns, none when it
  returns `None` or an error, and one that takes its integer by value, as the casts between the
  signs do, stores its result in that allocation, while a cast, such as `checked_cast`, builds its
  target from the words of the source and frees a source given by value; when `std` or `alloc` is
  enabled, operations whose working space exceeds `WORK_STACK` bytes allocate at most one
  temporary working-space block and free it before returning. `From` moves a `Box<[L; N]>` out of an
  integer, and into one whose width fills the array, without a copy, and `ArrayInteger` reads and
  builds the limbs. serde writes and reads a boxed integer as the inline integer of its width.
  `Rc<[L; N]>` and, on a target with atomic pointers, `Arc<[L; N]>` are storages too, read-only: a
  clone shares the value, a method makes at most one allocation for each integer that it returns and
  a fold one, beside the one temporary block that working space above `WORK_STACK` takes for a call,
  a whole `Product` included; a method that takes a shared integer by value allocates its result and
  gives up its share; and there is no compound assignment.
  The `triomphe` feature adds `triomphe::Arc<[L; N]>`, a storage of the same kind without a weak
  count, on a target with atomic pointers. An integer in an `Arc` or a `triomphe::Arc` is `Send` and
  `Sync`, and one in an `Rc` is neither.
- Runtime working-space placement policy: public `WORK_STACK` constant (`1024` bytes on
  `target_os = "none"` / `"espidf"`, `65_536` bytes elsewhere), configurable via
  `--cfg karat_work_stack="..."` (`"0"`, `"256"`, `"512"`, `"1k"`..`"256k"`, `"max"`), `small-stack`
  feature extending the policy to inline array integers' trait methods and operators when `std` or
  `alloc` is enabled, local stack scratch for short operands, and low-stack basecase fallbacks in
  stack-only product `const` shells when fast working arrays exceed the stack budget. A product or a
  power of the checked and the saturating methods or of `Saturating` multiplies nothing, and takes
  no working space, where the bit lengths of its operands prove that it overflows, as they do for
  nearly every overflow in a storage of more than 8 limbs.
- Heap storages of `Decimal`, with the `std` or the `alloc` feature: a wide integer of 192 to 1024
  bits in a `Box`, an `Rc` or an `Arc` of its limbs, and with the `triomphe` feature in a
  `triomphe::Arc`, as in `Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>`. The decimal has the size
  of a pointer. It has the general trait layer, `FixedDecimal` and the traits beside it, and not
  the const layer: no constants, no `const fn`s and no literal, which comes through `from_inline`.
  It computes in its inline storage and allocates only the values that it returns: none for `None`
  or an error. In a `Box`, `+=`, `-=`, a unary minus and an operator with an owned operand store
  into the allocation; in a shared pointer every result is a new allocation and there is no
  assignment. `exact_mul` returns the product in an inline storage, and `widen` stores it.
  `to_inline` reads a value without a clone.
- The `std` and `alloc` features are independent, and either one gives the heap storages and the
  forms that return a `Vec` or a `String`: `alloc` gives them to a `no_std` build. With no feature
  the crate is `no_std` and does not allocate.
- The `arbitrary`, `proptest` and `quickcheck` features: the `Arbitrary` trait of each crate for
  `Decimal` and `RoundingMode`, for fuzzing and property tests on a target with `std`. One generator
  serves all three: an edge value one time in eight (zero, one unit in the last place, one, `MAX`,
  powers of ten, runs of nines and the rounding ties `5 * 10^k` and `15 * 10^k`), and otherwise a
  number of digits chosen uniformly and then uniform digits, with trailing zeros one time in four,
  so that every magnitude is common. `proptest` and `quickcheck` shrink a decimal by truncating its
  digits and a rounding mode toward `Down`. The `proptest` feature adds `karat::proptest`, with
  `DecimalStrategy` and `DecimalValueTree`, and the `quickcheck` feature allocates only the boxed
  iterator that its trait requires shrinking to return.
- `Uint<Bits, Repr>` and `Int<Bits, Repr>`: integers of any width `Bits`, stored in a native
  integer, `u8` to `u128` for `Uint` and `i8` to `i128` for `Int`, which holds the value itself, or
  in an array of limbs that has at least `Bits` bits, least significant limb first, in two's
  complement for `Int`: `[u64; N]`, `[u32; N]`, `[u16; N]`, `[u8; N]` or `[u128; N]`. `[u8; N]` has
  alignment 1 and holds the little-endian bytes of the value on every target, and `[u128; N]` has
  the layout of an array of `u128` and works on the 64-bit halves of each limb.
  - A default storage for 0 to 65536 bits, so that `Uint<U7>` is `Uint<U7, u8>` and `Uint<U200>` is
    `Uint<U200, [u64; 4]>`: the zero-sized `[u64; 0]` for 0 bits, the smallest native integer from 1
    to 128 bits and `[u64; ceil(Bits / 64)]` above. `BitWidth` names the mapping, and generic code
    adds `B: BitWidth`. More than 65536 bits have no default; such a type names its storage.
  - The module `aliases`, re-exported at the crate root: `u0` to `u1024` and `i0` to `i1024`, but
    for the native widths 8, 16, 32, 64 and 128, in the default storage: `[u64; 0]` for `u0` and
    `i0`, which hold only 0 and take no space, the smallest native integer that holds 1 to 127 bits,
    and `[u64; ceil(N / 64)]` for 129 to 1024 bits, such as `u144` for `Uint<U144, [u64; 3]>`; and
    `u2048`, `u4096`, `i2048` and `i4096`.
  - `ArraySize` maps a `typenum` number of limbs, from 0 to 1024, to an array, its `ArrayType<T>`,
    which implements `AsRef<[T]>` and `AsMut<[T]>`. `LimbArray` and `Limbs<Bits, L = u64>` name the
    array of limbs `L` that holds `Bits` bits, such as `Limbs<U200>` for `[u64; 4]` or
    `Limbs<U24, u8>` for `[u8; 3]`.
  - `const` items and methods: `BITS`, `ZERO`, `MIN` and `MAX`; for a native integer, `new`, which
    panics if the value does not fit in `Bits` bits, so that such a value fails to compile in a
    constant, `try_new`, which returns the new `TryNewError` instead, and `value`; for an array,
    `from_limbs` for a width that fills its limbs, `checked_from_limbs` for any width, which
    returns `None` unless the limbs hold a value of `Bits` bits, `to_limbs`, which takes `&self`
    and returns a copy of the limbs, and `as_limbs`, which borrows them; `is_zero`, plus
    `is_negative` and `is_positive` for `Int`.
  - Zero bits: `Uint<U0, R>` and `Int<U0, R>` hold only 0, in every storage, so `ZERO`, `MIN` and
    `MAX` are 0, `try_new` and `checked_from_limbs` accept only 0, and a value writes no word to a
    hasher and formats as 0. Zero bits fill the arrays of no limbs, `[L; 0]`, which take no space.
  - Numeric `Eq`, `Ord` and `Hash`, where the hash depends only on the value and `Bits`: every
    storage writes the same 64-bit words, a native integer those of a one-limb array. Decimal
    `Display` and `Debug`, the latter also under the hexadecimal flags, and `Default`, which is
    zero.
  - `PartialEq` and `PartialOrd` with each of the twelve native integers, both ways, for every
    storage: `x == n`, `n == x`, `x < n` and `n < x` compare the values as integers, whatever the
    widths and the signs, so that `Int::<U7>::new(-1) < 0u8`, `u7::new(5) == 5i8` and
    `u256::MAX > u128::MAX`, and a literal without a suffix on either side compares as an `i32`.
    They cost inference: in every crate whose build loads karat, one that uses it and one that
    depends on a crate that uses it, a comparison `n == e`, `n < e` or `assert_eq!(n, e)` of a
    native integer `n` with an expression `e` whose type is inferred from `n`, such as
    `n == m.into()`, `n == x.try_into().unwrap()`, `n == s.parse().unwrap()`,
    `n == v.iter().sum()`, `n == Default::default()` or a generic call in that place, no longer
    infers (E0283) and needs the type named, as in `n == u64::from(m)` or
    `n == s.parse::<u64>().unwrap()`, and so does such a comparison of a karat integer. Literals,
    `as`, `From` and the other forms compare as before. Integers of two karat types do not compare:
    a cast converts one to the type of the other.
  - The text of the native integers at the width `Bits`. `from_str_radix`, a `const fn` of every
    storage for the radixes 2 to 36, and `FromStr`, for decimal, read an optional `+`, or `-` for
    `Int`, then ASCII digits and letters of either case below the radix, with no whitespace, `_`
    or prefix, and at zero bits every spelling of zero. They return the error of the native
    integers, `core::num::ParseIntError`, with its kinds in the native order: a byte that is not a
    digit is `InvalidDigit`, unless the digits before it already pass the range of `Bits`, which is
    `PosOverflow` or `NegOverflow`, whatever the storage holds. A radix outside 2 to 36 panics in
    every build, reporting the caller. In a constant, the work grows with the digits and with the
    limbs of the storage: a text or a digit sequence that fills 65536 bits in `[u64; 1024]`, or
    16384 bits in `[u8; 2048]`, can exceed the compiler's default limit for evaluating a constant,
    which may then need `#[allow(long_running_const_eval)]`. Far beyond that limit, as for a text
    that fills 65536 bits, the compiler still warns that the evaluation is taking a long time,
    whatever the level of the lint.
  - `n!`, a compile-time integer literal for `Uint`, `Int`, `NonZeroUint` and `NonZeroInt` over
    every inline storage, for `u8` to `u128` and `i8` to `i128`, and for `Wrapping` and
    `Saturating` of any of them (a heap integer converts from an inline one, as in
    `n!(5 as u256).widen()`). It reads one Rust integer token in decimal or with
    a lowercase `0x`, `0o` or `0b` prefix and `_` separators, with an optional `-` before it, of
    the type that its context expects (including `&Self` method operands such as
    `x.checked_add(&n!(5))`) or that `as` names (`n!(5 as u256)` — no suffix on the token names a
    type, `n!(1.5)` is not a decimal, and beside an operator or a comparison on either side `as
    Type` gives the type). A literal that its type does not hold fails to compile (in a `const` or
    `static` item and with `as Type` when checked, and in a function body without `as Type` when
    code is generated) with `"the literal is not an integer"`, `"the integer literal is negative,
    and the type is unsigned"` (`-0` included), `"the integer literal is out of range of the type"`
    (`0xff` is 255, out of range of `i7` and `Int<U8>`), or `"the integer literal is zero, and the
    type is non-zero"`.
  - The radix formats `Binary`, `Octal`, `LowerHex` and `UpperHex`, which write the digits of a
    `Uint` and the two's complement of the `Bits` bits of an `Int`, whatever the storage holds
    above them, and the exponent formats `LowerExp` and `UpperExp`, whose precision rounds the
    digits after the first half to even, as the native integers do. Every flag works as for the
    native integers, and no format allocates: a native storage writes as its native integer, and
    an array writes its radix digits through a buffer of 64 bytes.
  - The bytes of the native integers at the width `Bits`, as `const fn`s of every storage: `BYTES`,
    `ceil(Bits / 8)`; `to_le_bytes`, `to_be_bytes` and `to_ne_bytes`, which return an array whose
    length is part of its type, `[u8; BYTES]`, inferred so that a wrong length fails to compile, up
    to 8192 bits, where the bits of the last byte above the width are zeros for `Uint` and copies of
    the sign for `Int`, as the storage holds them; `checked_from_le_bytes`, `checked_from_be_bytes`
    and `checked_from_ne_bytes`, which return `None` unless those bits are, and at a width of whole
    bytes, which the new sealed marker `WholeBytes` names, `from_le_bytes`, `from_be_bytes` and
    `from_ne_bytes`, which read every array; `checked_from_le_slice` and `checked_from_be_slice`,
    which read a slice of any length as an unsigned integer for `Uint` and in two's complement for
    `Int`, whose sign is the top bit of its most significant byte, and return `None` if that integer
    is outside the range of `Bits` bits, and `wrapping_from_le_slice` and `wrapping_from_be_slice`,
    which reduce it modulo `2^Bits` into the range; `overflowing_from_le_slice` and
    `overflowing_from_be_slice`, which also return whether the integer is outside the range,
    `saturating_from_le_slice` and `saturating_from_be_slice`, which return `MIN` below the range,
    for a negative slice of `Int`, and `MAX` above it, and `strict_from_le_slice` and
    `strict_from_be_slice`, which panic outside the range in every build, reporting the caller;
    `copy_le_bytes_to` and `copy_be_bytes_to`, which write the bytes to the start of a buffer at any
    width and panic if it is shorter, reporting the caller, and their `checked_*` forms, which
    return `None` and leave it unchanged; and `byte`, which reads the byte at an index and panics
    from `BYTES` up, reporting the caller. The methods that read a value borrow it, and nothing
    allocates.
  - The conversions from slices of limbs, as `const fn`s of every array storage, which read a slice
    of limbs of any length, least significant first, as the slices of bytes read the bytes of its
    limbs: `checked_from_limbs_slice`, unsigned for `Uint` and in two's complement for `Int`,
    whose sign is the top bit of the last limb, which returns `None` if the integer is outside the
    range of `Bits` bits, whatever the length; `wrapping_from_limbs_slice`, which reduces it modulo
    `2^Bits` into the range; `overflowing_from_limbs_slice`, which also returns whether it is
    outside the range; `saturating_from_limbs_slice`, which returns `MIN` below the range and `MAX`
    above it; and `strict_from_limbs_slice`, which panics outside the range in every build,
    reporting the caller.
  - The byte order of the native integers at a width of whole bytes, as `const fn`s of every
    storage: `swap_bytes`, which reverses the bytes, and `to_be`, `to_le`, `from_be` and
    `from_le`, which convert the value to and from an order as the native integers do. For an
    array storage they, `to_ne_bytes` and `from_ne_bytes` convert the value, not a layout: the
    limbs stay least significant first on every target. At another width, a call of the byte order
    or of `from_le_bytes` fails to compile with the diagnostic of `WholeBytes`.
  - The sealed traits of the bytes: `IntegerBytes`, with `BYTES`, `byte`, the copies to a buffer
    and the conversions from a slice, which every storage implements, `ByteArray`, with the arrays
    as the associated type `Bytes`, which generic code reads through `AsRef<[u8]>`, up to 8192
    bits, `FromByteArray`, with the conversions from the arrays of whole bytes, and
    `IntegerByteOrder`, with the byte order of whole bytes. The bound `B: BitWidth` gives `Uint<B>`
    and `Int<B>` `IntegerBytes`, and with `B: WholeBytes` `IntegerByteOrder`.
  - Digits in any base, for `Uint` in every storage, through the new trait `UnsignedDigits`.
    `checked_from_radix_be` and `checked_from_radix_le`, `const fn`s of every inline storage, read
    digits in bytes, most or least significant first, in a radix from 2 to 256, and return `None`
    for a digit that is not below the radix and for a value outside the width; no digits are zero,
    and zeros above the value are read. `checked_from_base_be` and `checked_from_base_le` read
    digits in `u64` from an iterator, in any base from 2. `to_base_le` returns the digits of a
    value as an iterator, least significant first, which divides the value once for each run of
    digits that a `u64` holds and allocates nothing; zero has no digits there. A radix or a base
    outside its range panics, reporting the caller. `Int` has no digit sequences: `unsigned_abs`
    gives those of its magnitude.
  - With the `std` or the `alloc` feature, the forms that return a `Vec` or a `String`.
    `to_radix_be` and `to_radix_le` return the digits of a `Uint` in a radix from 2 to 256 as
    bytes, where zero is the one digit 0, and `to_base_be` its digits in `u64`, most significant
    first. `to_str_radix`, of `Uint`, `Int`, `NonZeroUint` and `NonZeroInt` and in `FixedInteger`
    and `FixedNonZero`, returns the text that `from_str_radix` reads back, in a radix from 2 to 36
    with lowercase letters, with `-` before the digits of a negative value, where the radix formats
    write its bits. `to_le_bytes_vec` and `to_be_bytes_vec`, of `Uint` and `Int` and in
    `IntegerBytes`, return the bytes at any width, and `to_le_bytes_trimmed_vec` and
    `to_be_bytes_trimmed_vec` the shortest bytes that `checked_from_le_slice` and
    `checked_from_be_slice` read back as the value: none for zero, and the shortest two's
    complement of a negative value. Each allocates what it returns and nothing else, in every
    storage.
  - The arithmetic of the native integers at the width `Bits`, as `const fn`s of every storage:
    `overflowing_*`, `checked_*`, `wrapping_*` and `strict_*` addition, subtraction, multiplication
    and negation, and `saturating_*` addition, subtraction and multiplication; `carrying_mul` and
    `carrying_mul_add` for `Uint` and `Int`, which return the low and the high half of
    `self * rhs + carry + add`, the low half of an `Int` as the `Uint` of the same width, and which
    never overflow; `carrying_add` and `borrowing_sub` for `Uint`, and for `Int`, whose flag is an
    overflow of the range; `saturating_neg`, the absolute value as `overflowing_abs`,
    `checked_abs`, `wrapping_abs`, `saturating_abs`, `strict_abs` and `abs`, `unsigned_abs`, which
    returns the `Uint` of the same width, and `signum` for `Int`; `is_one`; and the constant `ONE`
    from one bit for `Uint` and from two bits for `Int`, so that `u0`, `i0` and `i1` have none. The
    strict methods panic on overflow in every build, with the messages of the native integers.
    `widening_mul`, a method of every storage that is not `const`, returns the exact product of two
    integers of any widths and storages whose widths sum to at most 65536 bits, in the integer of
    both widths, in its default storage: `u256` by `u256` is a `u512`.
  - Mixed signed and unsigned arithmetic at the width `Bits`, as `const fn`s of every inline
    storage and in `UnsignedFixedInteger` and `SignedFixedInteger` for every storage: on `Uint`,
    `checked_add_signed`, `overflowing_add_signed`, `wrapping_add_signed`, `saturating_add_signed`,
    `strict_add_signed`, `checked_sub_signed`, `overflowing_sub_signed`, `wrapping_sub_signed`,
    `saturating_sub_signed` and `strict_sub_signed`, taking the `Int` of the same width and storage
    size (`UnsignedFixedInteger::Signed`), and `checked_signed_diff`, returning `Option` of that
    `Int`; on `Int`, `checked_add_unsigned`, `overflowing_add_unsigned`, `wrapping_add_unsigned`,
    `saturating_add_unsigned`, `strict_add_unsigned`, `checked_sub_unsigned`,
    `overflowing_sub_unsigned`, `wrapping_sub_unsigned`, `saturating_sub_unsigned` and
    `strict_sub_unsigned`, taking the `Uint` of the same width and storage size
    (`SignedFixedInteger::Unsigned`). The strict forms panic on overflow in every build with the
    messages of the native integers, reporting the caller, and on a heap storage each method builds
    only the integer that it returns, none for `None` and none before a strict panic.
  - The division and the remainder, rounded toward zero and Euclidean, in the `overflowing_*`,
    `checked_*`, `wrapping_*` and `strict_*` forms, and `saturating_div`, the exponentiation in
    every form, and the integer functions without an overflow prefix, as `const fn`s of every
    storage: `pow`, `div_euclid`, `rem_euclid`, `div_floor`, `div_ceil`, `next_multiple_of` and
    `checked_next_multiple_of`, `div_exact` and `checked_div_exact`, `isqrt`, the root of any degree
    `nth_root` and `checked_nth_root`, rounded toward zero, `ilog`, `ilog2` and `ilog10` and their
    checked forms, `midpoint`, rounded toward zero, `abs_diff`, `gcd`, `lcm` and `checked_lcm`,
    which for `Int` return the `Uint` of the same width, and `extended_gcd`, which returns
    `(gcd, x, y)` with Euclidean Bézout coefficients `x` and `y` in the `Int` of the same width and
    storage size, at every width for `Int` and at every width except one bit for `Uint` (as one
    signed bit holds only -1 and 0); `is_multiple_of` and `next_power_of_two` with its checked and
    wrapping forms for `Uint`, and `checked_isqrt` for `Int`. They compute the results
    of the native integers at the width `Bits`, including `MIN / -1`, which overflows at every
    width, and the powers at zero bits and at one signed bit, which hold no one, so that `pow(0)`
    overflows there. A zero divisor, `MIN / -1` in the strict, Euclidean and rounded division, an
    overflowing `lcm` (which panics with the message of `strict_mul`, after freeing any temporary
    heap working space, as a wrapped multiple divides neither operand), the
    square root or a root of even degree of a negative value, a root of degree zero, and a logarithm
    of a value that is not positive or to a base below 2 panic in every build with the messages of
    the native integers, and every panic reports the caller. `pow`, `next_multiple_of` and
    `next_power_of_two` repeat an overflow in a native operation, as the operators do: `pow` in a
    native exponentiation, so it follows the `overflow-checks` setting of the calling crate also in
    an unoptimized build, its panic reports a line in `core`, and an overflowing `pow` in a constant
    fails to compile in every build. `div_exact` follows the behavior of the native method, which is
    unstable and computes the remainder first: a zero divisor and `MIN / -1` panic with the messages
    of the remainder. An array of limbs divides by the reciprocal of the divisor's top limbs, after
    Möller and Granlund's division by invariant integers, so that `[u64; N]` takes no division of
    two limbs by one. The reciprocals of the powers of ten that a limb holds are constants, which
    the decimal digits of an array divide by. A dividend of as many limbs as its divisor, and fewer
    than half a limb's bits more, divides by one division of its top limbs, and from a divisor and a
    quotient of 64 limbs each (32 for limbs of 128 bits) an array divides by halves, after Burnikel
    and Ziegler. `gcd`, `lcm`, `checked_lcm` and `extended_gcd` run in variable time (binary
    reduction up to 128 bits, Lehmer's cosequence step above, and recursive subquadratic half-GCD
    reduction from 658 limbs of 64 bits for `gcd` and `lcm` and 566 for `extended_gcd`, from 1160
    and 768 limbs of 32 bits and from 329 and 283 of 128 bits, but at no length for limbs of 8 and
    16 bits, moving working space above `WORK_STACK` to the heap like products and divisions).
  - Montgomery's product and square, `mul_redc` and `square_redc`, with `checked_mul_redc` and
    `checked_square_redc`, and `inv_ring`, the inverse modulo `2^Bits`, for `Uint` in every
    storage, as `const fn`s of the inline ones and in `UnsignedMath`. `R` is `2^Bits` whatever the
    storage, `inv` is the negated inverse of the modulus modulo `2^64`, which `inv_ring` of its
    lowest 64 bits gives, checked in every build, and every operand has a defined result, below
    the modulus when `self` is. The product takes CIOS below 2048 bits of 64-bit limbs and the
    faster products with a reduction by rows from there.
  - `ModularOps`, the arithmetic modulo a modulus, for `Uint` and `Int` in every storage, as
    `const fn`s of the inline ones: `reduce_mod`, `add_mod`, `sub_mod`, `neg_mod`, `mul_mod`,
    `pow_mod` and `inv_mod`, with a `checked_*` form of each. A modulus counts by its magnitude
    `|modulus|` (`MIN` included) with every defined result in `0..|modulus|`, where Python and
    `num-bigint` give the residue of a negative modulus its sign, and every operand may be negative
    or at or above `|modulus|`; a zero modulus panics in every build, with the message of the
    native remainder, and the checked forms return `None`; on `Int`, a negative `exp` in `pow_mod`
    raises the modular inverse of `self` to `|exp|`, panicking when no inverse exists while
    `checked_pow_mod` returns `None`; at `|modulus| == 1` every result is zero, and `inv_mod`
    returns `Some(0)`. `inv_mod` reduces by Lehmer's cosequence step, and by subquadratic half-GCD
    from the same lengths as `extended_gcd`. `pow_mod` takes plain products, and no reduction, for
    a power that the lengths of its base and exponent prove to be below the modulus, and otherwise
    Montgomery's reduction with a sliding window for an odd modulus and the power modulo each part
    for an even one. Both move working space above `WORK_STACK` to the heap (`pow_mod` with its
    window table there capped at sixteen times the table budget). Their time depends on the values.
  - `unchecked_add`, `unchecked_sub`, `unchecked_mul`, `unchecked_div_exact`, `unchecked_shl` and
    `unchecked_shr`, and `unchecked_neg` for `Int`, as `const unsafe fn`s of every storage: the
    caller guarantees that the `checked_*` method of the same operation would return `Some`, and the
    behavior is undefined otherwise. In the array storages `unchecked_div_exact` computes the exact
    quotient by Hensel's division, from the low limbs, with no remainder, by halves from a quotient
    and a divisor of 180 limbs each (90 for limbs of 128 bits), or at one limb by the limb's own
    division, and in the native ones the checked quotient, as the native method is unstable.
  - The operators `+`, `-` and `*` in every form of values and references, `+=`, `-=` and `*=` for
    a value and a reference, `-` for `Int`, `Sum`, and `Product` where `ONE` exists, for every
    storage. On overflow they repeat a native overflow, so that `overflow-checks` decides whether
    they panic or wrap, as for the native integers: with a per-package override, an unoptimized
    build follows the setting of this crate, and an optimized build panics only when both crates
    check. A panic reports the expression of the caller, and a panicking compound assignment leaves
    its target unchanged. `abs` handles `MIN` in the same way. An array of limbs multiplies the
    significant limbs of its operands, those of a negative operand's magnitude, by Karatsuba's,
    Toom-3's and Toom-4's algorithms from 32, 96 and 277 limbs (16, 48 and 139 for limbs of 128
    bits), squares by squarings of their own in `pow`, and takes the low half of a product that
    overflows by Mulders' short product.
  - The operators `/` and `%` in every form of values and references, and `/=` and `%=` for a value
    and a reference, for every storage: as the native operators do, they panic on a zero divisor
    and on `MIN / -1` in every build, report the expression of the caller, and leave the target of a
    panicking compound assignment unchanged. `FixedInteger` requires them.
  - The bit operations of the native integers at the width `Bits`, as `const fn`s of every storage:
    `count_ones`, `count_zeros`, `leading_zeros`, `trailing_zeros`, `leading_ones` and
    `trailing_ones`, `highest_one` and `lowest_one`, `isolate_highest_one` and
    `isolate_lowest_one`, `reverse_bits`, `rotate_left` and `rotate_right`, the shifts in the
    `overflowing_*`, `checked_*`, `wrapping_*` and `strict_*` forms, `unbounded_shl` and
    `unbounded_shr`, and `shl_exact` and `shr_exact`, which follow the native methods, still
    unstable (#144336); `bit`, which reads the bit at an index, and `set_bit`, which writes one;
    `bit_width`, `is_power_of_two` and `cast_signed` for `Uint`, and `cast_unsigned` for `Int`, the
    casts reading the bits as the integer of the same width and the other sign in a storage of the
    same size. They compute the results of the native integers at the width `Bits`: the counts and
    indexes ignore the bits of the storage above the width, so the ones of -1 are `Bits`, the
    reversal and the rotations move the `Bits` bits alone, also at a width that is not a whole
    number of bytes, the right shifts of `Int` are arithmetic, a shift amount is a `u32` that
    overflows from `Bits` up, the wrapping shifts take it modulo `Bits`, and at zero bits every
    amount overflows and no rotation takes a remainder by zero. `set_bit` on the sign bit of `Int`
    changes the sign. The strict shifts panic in every build with the messages of the native ones,
    `set_bit` panics on an index of `Bits` or more, and every panic reports the caller.
  - Bit-field extraction from the native integers and raw bit patterns of `Int` over native
    storages: `extract_u8`, `extract_u16`, `extract_u32`, `extract_u64`, `extract_u128`,
    `extract_i8`, `extract_i16`, `extract_i32`, `extract_i64` and `extract_i128` on `Uint` and
    `Int`, as `const fn`s of every inline storage and in `IntegerBits` for every storage, reading
    `Bits` bits from a `u32` bit offset (`start_bit`) unsigned for `Uint` and in two's complement
    for `Int` (`wrapping_cast_from(value.unbounded_shr(start_bit))`). Each method requires
    `Self: FieldOf<Source>`, a public sealed trait that rejects a target wider than its source at
    compile time with a diagnostic, and panics with `"the bit field is outside the source"`,
    reporting the caller, if `start_bit + Bits` exceeds the width of `Source` (building only the
    returned integer on a heap storage, and none before an out-of-range panic). On `Int` over a
    native storage (`i8` to `i128`), the `const fn`s `to_bits`, `from_bits` and `try_from_bits`
    convert with the `Bits`-bit two's-complement pattern in the unsigned native integer of the
    storage's size (zeros above `Bits`, panicking or returning `TryNewError` if any bit at `Bits`
    or above is set), and `cast_unsigned` and `cast_signed` carry the doc aliases `to_bits` and
    `from_bits`.
  - The operators `!`, `&`, `|` and `^` in every form of values and references, and `&=`, `|=` and
    `^=` for a value and a reference, for every storage; they cannot overflow. The operators `<<`
    and `>>`, arithmetic for `Int`, with every primitive integer as the amount, by value and by
    reference, on values and references, and `<<=` and `>>=` with an amount and a reference to one,
    for every storage. An amount that is negative or `Bits` or more, as every amount is at zero
    bits, repeats the overflow of a native shift, so that `overflow-checks` decides whether the
    operator panics, with the message of the native one and reporting the caller, or shifts by the
    amount modulo `Bits`, taken as a mathematical integer, which at a width that is a power of two
    is the mask of the native operators; a panicking compound assignment leaves its target
    unchanged. `FixedInteger` requires the bitwise operators and the shifts by a `u32`, with their
    compound assignments, so that `x << 3` shifts by a `u32` in code bounded by it alone. `bitand`,
    `bitor`, `bitxor` and `not` do the bitwise operations as `const fn`s for constant contexts; they
    take their operands by value, as the methods of the operator traits do, so that method syntax on
    a value calls them also where those traits are in scope.
  - The casts of the native integers, still unstable (#157388, #154330, #154650), between integers
    of any width and sign, as methods of every storage that take the value: `checked_cast`,
    `wrapping_cast`, `saturating_cast`, `strict_cast` and the `unsafe` `unchecked_cast`, whose
    target is a `Uint` or an `Int` of any width and storage or a native integer, and which follow
    `as` and the native casts at every width, so that -1 of 7 bits wraps to 255 in a `u8` and 300 to
    44 in 7 bits; `widen` into an integer of the same sign that is at least as wide, and `truncate`,
    `checked_truncate` and `saturating_truncate` into one that is at most as wide, whose widths and
    signs are compared at compile time, with `usize` and `isize` as in the native tables: of at
    least 16 bits, and no fixed upper bound; and the `const fn`s `checked_cast_signed`,
    `saturating_cast_signed` and `strict_cast_signed` of `Uint` and `checked_cast_unsigned`,
    `saturating_cast_unsigned` and `strict_cast_unsigned` of `Int`, into the integer of the same
    width and the other sign. The strict casts panic in every build with the message of the native
    ones, reporting the caller. The caller of `unchecked_cast` guarantees that `checked_cast` would
    return `Some`, and the behavior is undefined otherwise. Only the casts between the signs are
    `const`: the others are generic over the target, whose trait functions a constant context
    cannot call.
  - The sealed traits `CheckedCastFrom`, `BoundedCastFrom`, `WidenFrom` and `TruncateFrom`, which
    the target implements, with the functions of the casts, such as `checked_cast_from`, for every
    pair of `Uint`, `Int` and the native integers that the casts take, each through one blanket
    implementation: generic code bounded by `T: CheckedCastFrom<S>` takes every pair, and a native
    integer is a target, as in `u8::checked_cast_from(x)`. Their documentation lists the pairs.
    `UnsignedBits` and `SignedBits` have the casts between the signs.
  - The standard conversions with the native integers, by direction: `From` from `u8` to `u128`
    into a `Uint` of at least their width and into an `Int` of more, and from `i8` to `i128` into an
    `Int` of at least their width, which a sealed marker checks with a diagnostic, with the
    `TryFrom` that the standard library derives from it; `TryFrom` from `usize` and `isize` at every
    width; `TryFrom` into each of the twelve native integers at every width, with the error of the
    native conversions, `core::num::TryFromIntError`, of the kind `PosOverflow` above the range and
    `NegOverflow` below it; and `From<bool>` from one bit for `Uint` and from two for `Int`, with
    `TryFrom` into `bool`. A literal without a suffix is an `i32`, so `u256::from(5)` does not
    compile and `u256::from(5u64)` does, while `i256::from(5)` compiles. Between karat integers the
    casts are the conversions: `From` and `TryFrom` there would overlap the standard
    implementations from a type to itself.
  - The conversions with the floats, as `const fn`s of every storage: `to_f64` and `to_f32`, which
    take `&self` and round to the nearest float, ties to even, as `as` converts the native integers,
    with an infinity of the sign of the value for a magnitude that rounds beyond the largest float
    and `+0.0` for zero; `checked_from_f64`, `saturating_from_f64` and `strict_from_f64`, which
    truncate a float toward zero and follow the native `to_int_checked`, `to_int_saturating`, which
    `as` is, and `to_int_strict`, still unstable (#159913): `None` for NaN, an infinity or a
    truncated value outside the range of `Bits` bits, zero for NaN and the bound of the range
    otherwise, and a panic in every build with the message of the native method, reporting the
    caller; `round_from_f64`, which rounds the value of the float to an integer with a
    `RoundingMode`, at every magnitude, so that `HalfEven` rounds to the nearest integer and `0.5`
    to zero, and a negative value that rounds to zero converts; and `exact_from_f64`, which converts
    a float only if it is an integer of the range, `-0.0` included. Each has an `f32` form, which
    converts as the `f64` of the same value does. The new error `FromFloatError`, for the integers
    and the decimals, a `#[non_exhaustive]` enum with a predicate for each kind, reports NaN, the
    infinities, a value above `MAX` and one below `MIN` apart, the rounded value for
    `round_from_f64`, so that `-0.4` converts to zero with `HalfEven`, and a fraction, `Inexact`,
    which only `exact_from_f64` reports, after the range, which it judges on the value itself:
    `255.5` is above 8 unsigned bits and `-0.5` below them. The sealed trait `IntegerFloat` gives
    the conversions to generic code, for every storage, and `B: BitWidth` gives it on `Uint<B>` and
    `Int<B>`. `From` converts a `Uint` of at most 53 bits and an `Int` of at most 54 into `f64`, and
    one of at most 24 and 25 bits into `f32`, which hold every value of such a width, with a
    diagnostic for a wider one, and with the `TryFrom` that the standard library derives from it,
    whose error is `Infallible`; no other `TryFrom` converts between the integers and the floats.
    The conversions compute with the bits of the floats, so they evaluate in constant contexts.
  - The sealed traits `OverflowingOps`, `CheckedOps`, `WrappingOps`, `SaturatingOps`, `StrictOps`,
    `UncheckedOps` and `IntegerOne`, each with one implementation for every storage; `is_one`, the
    operators, their compound assignments and `Sum` on `FixedInteger`, the methods of each sign on
    `UnsignedFixedInteger` and `SignedFixedInteger`, which also requires `Neg` and has
    `unchecked_neg`, and `Product` on `IntegerOne`. The families have the division, the remainder,
    the power and the shifts in their forms, `CheckedOps` also `checked_next_multiple_of` and
    `checked_div_exact`, and `UncheckedOps` also `unchecked_div_exact`, `unchecked_shl` and
    `unchecked_shr`. The sealed traits `IntegerMath`, with the functions without an overflow prefix
    (`gcd`, `lcm` and `checked_lcm` included) and the associated type `Magnitude`, the type of
    `abs_diff`, `gcd`, `lcm` and `checked_lcm`: `Self` for `Uint`, and for `Int` the `Uint` of the
    same width, the type that `SignedFixedInteger::Unsigned` also names; `ExtendedGcd`, requiring
    `IntegerMath`, with `extended_gcd` and the associated type `Coefficient`, the `Int` of the same
    width and storage size (`Int` implements it at every width, and `Uint` at every width except
    one bit); `UnsignedMath`, with `is_multiple_of`, `is_power_of_two`, the next power of two,
    `inv_ring` and the Montgomery products; `SignedMath`, with `checked_isqrt`; and `ModularOps`,
    with the arithmetic modulo a modulus. The sealed traits `IntegerBits`, with the bit methods of
    both kinds, `UnsignedBits`, requiring `UnsignedFixedInteger`, with `bit_width` and `cast_signed`
    into `UnsignedFixedInteger::Signed`, and `SignedBits`, with `cast_unsigned`, which returns the
    `Magnitude` of `IntegerMath`. These need only the storage traits `UintRepr` and `IntRepr`. The
    unsafe methods of the traits have the
    contract of the inherent ones. The bound `B: BitWidth` gives `Uint<B>` and `Int<B>` the
    families and the operators, `ModularOps`, `ExtendedGcd` on `Int<B>` and with
    `B: IsNotEqual<U1, Output = True>` on `Uint<B>`, and `IntegerOne` and `ConstIntegerOne` with
    `B: NonZero` for `Uint<B>` or `B: IsGreater<U1, Output = True>` for `Int<B>`. The sealed storage
    traits `UintReprMut` and `IntReprMut`, which every native integer and array implements and
    `InlineUintRepr` and `InlineIntRepr` now require, bound the compound assignments.
  - Each storage has its own arithmetic methods, so a path to a method that leaves the storage to
    inference, such as `Uint::checked_add(&a, &b)`, is ambiguous (E0034); method syntax or a path
    with the storage, such as `Uint::<U7>::checked_add(&a, &b)`, resolves it. Generic code bounded
    by these traits and by traits of other crates with the same names, such as `is_zero`, `is_one`,
    `zero`, `one`, `min_value`, `max_value`, `ZERO` or `ONE`, names the trait in the path.
  - `FitsBits` and `FillsRepr`, which relate a width to the storages that hold it and to the
    storages that it fills, with compile-time diagnostics, the sealed storage traits `UintRepr` and
    `IntRepr`, and `InlineUintRepr` and `InlineIntRepr` for the storages that hold the value inline.
    `FitsBits` requires the width in canonical form, as every `typenum` constant and operator result
    is, instead of `NonZero`: zero bits fit every storage, and a width written with leading zero
    bits, such as `UInt<UTerm, B0>`, which `typenum` compares by its length rather than its value,
    is rejected. `UintRepr` has the associated type `Signed`, the storage of `Int` of the same size,
    whose `IntRepr::Unsigned` is the storage again, and `BitWidth` states the pair for the default
    storages, so that `cast_signed` of `Uint<B>` is `Int<B>` in code over `B: BitWidth`.
  - The constants `BITS`, `ZERO`, `MIN` and `MAX` are defined once for every storage, so a constant
    whose storage the expected type names resolves: `let x: Uint<U7> = Uint::MAX;`,
    `let y: u256 = Uint::MAX;` and `Uint::MAX` passed for a parameter of a concrete type compile,
    while `Uint::<U7, _>::MAX` with no expected type needs a type annotation (E0283). Each storage
    has constructors of its own, so a constructor that leaves the storage to inference is ambiguous
    (E0034): `Uint::new(5)`, `Uint::from_limbs(..)`, `Uint::checked_from_limbs(..)`,
    `Uint::from_str_radix(..)` and `Uint::from_le_bytes(..)` with only an expected type. Naming
    the width for the default storage, as in `Uint::<U7>::new(5)` or `Uint::<U200>::MAX`, the full
    type, or an alias, as in `u7::new(5)`, resolves it.
  - The sealed traits of an integer type in two layers, each with one implementation for every
    storage of a kind. The general layer requires `Clone` but not `Copy`: `FixedInteger`, with
    `BITS`, `zero`, `min_value`, `max_value`, `is_zero` and `from_str_radix`, and with
    `FromStr<Err = ParseIntError>`, the radix formats and the exponent formats as supertraits, so
    that code bounded by `FromStr<Err = ParseIntError>` takes the native integers and these alike,
    and `IntegerOne`, with `one`. Its functions `zero`, `min_value`, `max_value` and `one` return
    the inherent constants `ZERO`, `MIN`, `MAX` and `ONE`. The const layer also requires `Copy` and
    has these constants, which a generic `const fn` can read: `ConstFixedInteger`, with `ZERO`,
    `MIN` and `MAX`, and `ConstIntegerOne`, with `ONE`. The other traits are
    `UnsignedFixedInteger`, with the associated type `Signed`, the `Int` of the same width in a
    storage of the same size, and `SignedFixedInteger`, with `is_negative`, `is_positive` and the
    unsigned integer of the same width (`Unsigned`), `NativeInteger`, which requires
    `ConstFixedInteger` and has `new`, `try_new` and `value`,
    `ArrayInteger`, with `checked_from_limbs`, `to_limbs` by reference, `as_limbs`, the type of a
    limb as `Limb` and the conversions from slices of limbs, and `FromLimbs`, with `from_limbs`.
    Each mirrors the inherent items for generic code; the bound `B: BitWidth` gives `Uint<B>` and
    `Int<B>` `FixedInteger`, `ConstFixedInteger` and the sign traits. The trait methods are not
    `const`; constant contexts use the inherent `const fn`s.
  - The operators with an owned operand, `Sum`, `Product`, `SaturatingOps`, `UnsignedFixedInteger`,
    `SignedFixedInteger`, `FixedInteger` and `IntegerOne` need only the storage trait, `UintRepr` or
    `IntRepr`, where they needed an inline storage; `FixedInteger`, `IntegerOne` and
    `SignedFixedInteger` also need the storage to be `Clone`. The compound assignments are no longer
    supertraits of `FixedInteger`. They are those of the new `IntegerAssign`, which the integers
    over a storage that holds its value in place implement and which `ConstFixedInteger` requires;
    code bounded by `FixedInteger` or `IntegerOne` alone that assigns adds `IntegerAssign`. In code
    generic over the storage trait, a method call of an operator trait on a value, such as
    `x.not()`, now takes the value, as it does for a concrete integer. `into_limbs` consumes an
    integer in an array and returns its limbs, inherent and in `ArrayInteger`. The functions of the
    cast traits take a borrowed source, as in `u64::checked_cast_from(&x)`, and `clone_from` copies
    into the storage. An array of a type that is not a limb, as in `Uint<U64, [f32; 4]>`, is
    reported as not being a storage, where the compiler overflowed.
- `NonZeroUint<Bits, Repr>` and `NonZeroInt<Bits, Repr>`: the integers of `Bits` bits that are not
  zero, as the native `NonZero` integers are at the native widths.
  - The storage is the native `NonZero` of a native storage, `core::num::NonZero<u8>` to
    `NonZero<u128>` for `NonZeroUint` and `NonZero<i8>` to `NonZero<i128>` for `NonZeroInt`, or an
    array of limbs as for `Uint` and `Int`. The sealed storage traits `NonZeroUintRepr` and
    `NonZeroIntRepr` name them, with the storage of the integer as `Integer`, and
    `UintRepr::NonZero` and `IntRepr::NonZero` name the non-zero storage of each storage. Without
    `Repr`, the storage is that of the default storage of the width, which
    `BitWidth::NonZeroUnsigned` and `BitWidth::NonZeroSigned` name, so `NonZeroUint<U7>` holds a
    `NonZero<u8>` and `NonZeroUint<U200>` a `[u64; 4]`.
  - The size, alignment and ABI of the storage; in a native storage, `Option` takes the niche of
    zero, so `Option<NonZeroUint<U7>>` takes one byte.
  - `const fn` `new`, which takes the `Uint` or the `Int` of the same width and storage and returns
    `None` for zero, `const unsafe fn` `new_unchecked`, which leaves that check to the caller, and
    `get`, and `From` to the integer. The constants `BITS`, and from one bit `MIN` and `MAX`: one
    for `NonZeroUint<U1>`, and -1 for `NonZeroInt<U1>`. Zero bits hold no value that is not zero.
  - The methods of the native `NonZero` integers at the width, as `const fn`s of every storage:
    `leading_zeros`, `trailing_zeros`, `count_ones`, which returns a `core::num::NonZero<u32>`,
    `highest_one`, `lowest_one`, `isolate_highest_one`, `isolate_lowest_one`, `reverse_bits`,
    `rotate_left` and `rotate_right`, which follow the native methods, still unstable (#128281),
    `checked_mul`, `saturating_mul`, `checked_pow` and `saturating_pow`; for `NonZeroUint`
    `checked_add` and `saturating_add` of a `Uint`, which may be zero, `checked_next_power_of_two`,
    `ilog2`, `ilog10`, `midpoint`, `is_power_of_two`, `isqrt`, `div_ceil`, `bit_width` and
    `cast_signed`; and for `NonZeroInt` `is_negative`, `is_positive`, the negation and the
    absolute value in the `checked_*`, `overflowing_*`, `wrapping_*` and `saturating_*` forms,
    `abs`, `unsigned_abs`, which returns a `NonZeroUint`, and `cast_unsigned`. A saturating method
    returns the bound of the range that the result passes, which at one signed bit is -1. `abs` of
    `MIN` repeats a native negation, as the operator `-` does.
  - `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`, `Display` and `Debug` as for
    the integer of the same value, and no `Default`.
  - The text of the native `NonZero` integers: `from_str_radix`, a `const fn` of every storage,
    and `FromStr` parse as the integer of the same width and storage does, then return the error
    of the kind `Zero` for zero, after every error of the integer, so that at zero bits every text
    is an error; `n!` writes a non-zero literal over any inline storage at compile time (rejecting
    zero and `-0`); the radix and exponent formats write what the integer of the same value writes.
  - The byte order of the native `NonZero` integers at a width of whole bytes, as `const fn`s of
    every storage: `swap_bytes`, `to_be`, `to_le`, `from_be` and `from_le`, which compute the byte
    order of the integer of the same value, which is not zero, and follow the native methods, still
    unstable (#128281); for an array storage they convert the value, not a layout.
    `IntegerByteOrder` gives them to generic code.
  - `Uint / NonZeroUint` and `Uint % NonZeroUint`, with `/=` and `%=`, which cannot panic; `|` of
    two non-zero integers and of a non-zero integer and its integer either way, with `|=`; and the
    negation `-` of `NonZeroInt`, which overflows at `MIN` as the native one does. The operators
    work on values and on references for every storage. `Int` has no division by a `NonZeroInt`, as
    `MIN / -1` overflows.
  - `TryFrom` of the `Uint` or the `Int` of the same width and storage, which returns the error of
    the native conversions, `core::num::TryFromIntError`, of the kind `Zero` for zero, as the
    native `NonZero` integers convert from their integers.
  - The standard conversions with the native `NonZero` integers, by the directions of the integers
    with the native integers: `From` from `NonZero<u8>` to `NonZero<u128>` into a `NonZeroUint` of
    at least their width and into a `NonZeroInt` of more, and from `NonZero<i8>` to `NonZero<i128>`
    into a `NonZeroInt` of at least their width, which the marker of the integers checks, with the
    `TryFrom` that the standard library derives from it; `TryFrom` from `NonZero<usize>` and
    `NonZero<isize>` at every width; and `TryFrom` into the `NonZero` of each of the twelve native
    integers at every width, with the errors of the kinds `PosOverflow` and `NegOverflow`. Between
    karat's non-zero integers, the casts are the conversions, as between the integers.
  - The casts with the non-zero integers: `NonZeroUint`, `NonZeroInt` and the native `NonZero`
    integers are sources of every cast, which converts them as the integers of the same values, and
    targets of the casts that check, those of `CheckedCastFrom`, which return `None` for zero,
    where the strict cast panics in every build with the text of the error of the kind `Zero`,
    reporting the caller, and of `WidenFrom` from a non-zero integer of the same sign that is at
    most as wide, as the native `From` converts between the `NonZero` integers. They are not
    targets of the wrapping, saturating and truncating casts, whose value may be zero, nor of
    `widen` from an integer: these fail to compile, with a diagnostic. `NonZero<usize>` and
    `NonZero<isize>` count as 16 bits, as `usize` and `isize` do, and widen into themselves and
    into their integers, which they also truncate into. `NonZeroUint` and `NonZeroInt` have the
    inherent `checked_cast`, `wrapping_cast`, `saturating_cast`, `strict_cast`, the `unsafe`
    `unchecked_cast`, `widen`, `truncate`, `checked_truncate` and `saturating_truncate`, generic
    over the target, as `Uint` and `Int` have them. The caller of `unchecked_cast` into a non-zero
    integer guarantees a value that is not zero, that is, `checked_cast` would return `Some`; the
    cast checks it in every build and panics there, reporting the caller, as no non-zero integer
    of zero exists to return.
  - The sealed traits `FixedNonZero`, with `Integer`, `BITS`, `new`, `get`, `new_unchecked`, which
    checks the value in every build, `from_str_radix` and the methods of both signs, and with
    `FromStr<Err = ParseIntError>`, the radix formats and the exponent formats as supertraits,
    `UnsignedNonZero` and
    `SignedNonZero`, with the methods of each sign, and `NonZeroLimits`, with `min_value` and
    `max_value` from one bit, which need only the storage traits, and `ConstNonZeroLimits`, with
    `MIN` and `MAX`, for a storage whose integer holds the value inline. `IntegerNonZero` and the
    alias `NonZeroOf<T>` name the non-zero integer of an integer, as in `NonZeroOf<u7>`.
  - The module `aliases` names the non-zero integer of each integer alias but `u0` and `i0`, which
    hold no value that is not zero, in the same storage: `NonZeroU1` to `NonZeroU1024` and
    `NonZeroI1` to `NonZeroI1024`, but for the native widths 8, 16, 32, 64 and 128, whose names
    `core::num` has, and `NonZeroU2048`, `NonZeroU4096`, `NonZeroI2048` and `NonZeroI4096`, so that
    `NonZeroU7` is `NonZeroOf<u7>`.
- `Wrapping<T>` and `Saturating<T>`: `#[repr(transparent)]` arithmetic wrappers with a public field
  (`pub T`, no bounds on the struct definitions, and no `Deref`) matching the shape and names of
  `core::num::Wrapping` and `core::num::Saturating`.
  - `Clone`, `Copy`, `Default`, `PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash`; transparent
    `Debug` (writing `T` directly without `Wrapping(..)` or `Saturating(..)`), `Display`, `Binary`,
    `Octal`, `LowerHex`, `UpperHex`, `LowerExp` and `UpperExp`; `FromStr` (`Err = T::Err`);
    `From<T>` and `From<Wrapping<Uint<B, R>>> for Uint<B, R>` and `Int<B, R>` (and the same for
    `Saturating`); `Borrow<T>`, `BorrowMut<T>`, `AsRef<T>` and `AsMut<T>`; compile-time `n!`
    literals whenever `T: IntegerLiteral`; and transparent `Serialize` and `Deserialize` through
    `serde_core` under the `serde` feature.
  - Operators implemented over `UintRepr` / `IntRepr` (and compound assignments over
    `UintReprMut` / `IntReprMut`) for `Uint<B, R>` and `Int<B, R>` (leaving the native integers to
    `core::num`), preserving the heap allocation and `WORK_STACK` working-space contracts on `Box`
    and shared pointers: all four binary value/reference combinations `(W, W)`, `(W, &W)`,
    `(&W, W)`, `(&W, &W)` and all four compound assignment forms (`W`, `&W`, `T`, `&T`) for `+`,
    `-`, `*`, `/` (`wrapping_div` with `MIN / -1 == MIN` on `Wrapping`; `saturating_div` with
    `MIN / -1 == MAX` on `Saturating`; zero divisor panicking with `#[track_caller]` and zero
    allocations before panicking), `%` (`wrapping_rem` with `MIN % -1 == 0` on `Wrapping`; plain
    `%` panicking on zero divisor and `MIN % -1` on `Saturating`), `&`, `|`, `^`, unary `!`, unary
    `-` (on both `Uint` and `Int` for `Wrapping`, and on `Int` alone for `Saturating`), `<<`, `>>`,
    `<<=` and `>>=` by `u32` and `&u32` on `Wrapping` alone, and `Sum` and `Product` of values and
    of references (step-by-step saturating on `Saturating`; `Product` bounded by `B: NonZero` on
    `Uint` and `B: IsGreater<U1, Output = True>` on `Int`).
  - Generic inherent constants and methods bounded only by the trait each calls: `MIN` and `MAX`
    (`ConstFixedInteger`), `BITS` (`FixedInteger`), `count_ones`, `count_zeros`, `leading_zeros`,
    `trailing_zeros`, `rotate_left`, `rotate_right` and `reverse_bits` (`IntegerBits`),
    `swap_bytes`, `to_be`, `to_le`, `from_be` and `from_le` (`IntegerByteOrder`), `pow`
    (`WrappingOps` / `SaturatingOps`), `abs`, `signum`, `is_positive` and `is_negative`
    (`SignedFixedInteger`), `is_power_of_two` (`UnsignedMath`), and `next_power_of_two` on
    `Wrapping` (`UnsignedMath`).
- `FixedBits<Bits, Repr>`: `#[repr(transparent)]` fixed-width bit arrays of `Bits` bits over
  `Uint<Bits, Repr>` (with no bounds on the struct definition, default storage
  `<Bits as BitWidth>::Unsigned`, and no `Deref` or numeric arithmetic), supporting every inline
  and heap storage of `Uint`.
  - Inherent `const fn` bridge `from_uint`, `as_uint` and `as_uint_mut`, runtime `into_uint`,
    `From<Uint<B, R>>` and `From<FixedBits<B, R>> for Uint<B, R>`, `Borrow<Uint<B, R>>`,
    `BorrowMut<Uint<B, R>>`, `AsRef<Uint<B, R>>` and `AsMut<Uint<B, R>>`, and minimal-bound
    `Clone` (with `clone_from`), `Copy`, `Default`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`
    (lexicographical big-endian byte order) and `Hash` (matching `Uint` across storages).
  - Eighteen lowercase aliases re-exported at the crate root and in `aliases`, in the default
    storage of each width: `b0`, `b1`, `b8`, `b16`, `b32`, `b64`, `b128`, `b160`, `b192`, `b256`,
    `b320`, `b384`, `b448`, `b512`, `b768`, `b1024`, `b2048` and `b4096` (distinct from `typenum`'s
    uppercase type-level bits `typenum::B0` and `typenum::B1`), and compile-time `n!` literals over
    every inline storage.
  - Constants `BITS`, `BYTES` and `ZERO` (`R: InlineUintRepr`); `!`, `&`, `|` and `^` in all four
    value and reference combinations and `&=`, `|=` and `^=` by value and by reference
    (`R: UintReprMut`); `<<`, `>>`, `<<=` and `>>=` by `u32` and `&u32` that shift bits out and
    zeros in (producing zero whenever `shift >= Bits` without overflowing or panicking), preserving
    `Uint`'s heap allocation contract on `Box` and shared pointers; bit methods `bit`, `set_bit`,
    `count_ones`, `count_zeros`, `leading_zeros`, `trailing_zeros`, `leading_ones`,
    `trailing_ones`, `highest_one`, `lowest_one`, `reverse_bits`, `rotate_left` and `rotate_right`;
    and byte methods `to_be_bytes`, `to_le_bytes`, `checked_from_be_bytes`,
    `checked_from_le_bytes`, `from_be_bytes`, `from_le_bytes`, `swap_bytes`,
    `checked_from_be_slice`, `checked_from_le_slice`, `copy_be_bytes_to`, `copy_le_bytes_to`,
    `byte`, and (with `std` or `alloc`) `to_be_bytes_vec` and `to_le_bytes_vec`.
  - Fixed-width hexadecimal text and `ParseBitsError` (`#[non_exhaustive]`, with a predicate for
    each of its variants `Prefix`, `Length`, `InvalidDigit` and `Overflow`, which are checked in
    that order): `Display` and `Debug` write `0x` followed by `2 * BYTES` lowercase hexadecimal
    digits (`0x` at zero bits), `LowerHex` and `UpperHex` write the `2 * BYTES` digits (or with `0x`
    under `#`) streaming through a 64-byte stack buffer, all four honour formatter width, fill and
    alignment, and `FromStr` parses `0x` or `0X` followed by `2 * BYTES` hexadecimal digits of
    either case with unused high bits zero.
  - Under the `serde` feature, `Serialize` and `Deserialize` through `serde_core` using the
    fixed-width `0x` hexadecimal string in every format (human-readable and binary alike, rejecting
    non-string inputs with `"expected a hexadecimal string"`), and `FixedBits` support in
    `karat::serde::{fixed_hex, be_bytes, le_bytes}` (`required` and `optional`).
- Zero-copy transparent views on `Wrapping<T>`, `Saturating<T>` (over `T`) and
  `FixedBits<Bits, Repr>` (over `Uint<Bits, Repr>`), with no public bounds on their type
  parameters:
  - `const fn` reference, slice and array views available in every build: `from_ref`, `from_mut`,
    `from_slice`, `from_slice_mut`, `from_array_ref`, `from_array_mut`, `as_inner_slice`,
    `as_inner_slice_mut`, `as_inner_array` and `as_inner_array_mut`.
  - In-place heap collection conversions with the `std` or `alloc` feature, preserving pointer
    address, length, capacity and shared reference/weak counts without reallocating or copying:
    `from_vec`, `into_inner_vec`, `from_boxed_slice`, `into_inner_boxed_slice`, `from_rc_slice`
    and `into_inner_rc_slice`, and on targets with atomic pointers (`target_has_atomic = "ptr"`)
    `from_arc_slice` and `into_inner_arc_slice`.
- `SIGNED: bool` constant and complete integer trait implementations on the ten fixed-width native
  integers (`u8`, `u16`, `u32`, `u64`, `u128`, `i8`, `i16`, `i32`, `i64` and `i128`; `usize` and
  `isize` are omitted because their bit width varies with the target):
  - `FixedInteger::SIGNED` and inherent `Uint::SIGNED` (`false`, for every `R: UintRepr`) and
    `Int::SIGNED` (`true`, for every `R: IntRepr`), distinguishing signed from unsigned integers at
    every width (including zero bits, where `min_value()` and `zero()` are both zero).
  - Native implementations matching `Uint<UN, uN>` and `Int<UN, iN>` identically across
    `FixedInteger`, `IntegerAssign`, `ConstFixedInteger`, `IntegerOne`, `ConstIntegerOne`,
    `NativeInteger` (`Native = Self`, identity `new`/`try_new`/`value`), `UnsignedFixedInteger`
    (`Signed = iN`) / `SignedFixedInteger` (`Unsigned = uN`), `OverflowingOps`, `CheckedOps`,
    `WrappingOps`, `SaturatingOps`, `StrictOps`, `UncheckedOps` (safe overflowing delegation with
    `debug_assert!`), `IntegerMath`, `ExtendedGcd`, `ModularOps`, `UnsignedMath` / `SignedMath`,
    `IntegerBits` (including `extract_u8` to `extract_i128`), `FieldOf<Source>` for all 60 native
    `(target, source)` pairs with `Source::BITS >= Self::BITS`, `UnsignedBits` / `SignedBits`,
    `IntegerBytes`, `ByteArray`, `FromByteArray`, `IntegerByteOrder`, `UnsignedDigits` (on `u8` to
    `u128`) and `IntegerFloat`, automatically enabling `Wrapping<uN>` and `Saturating<iN>`
    trait-bounded inherent constants and methods.
- Non-zero integer trait implementations on `core::num::NonZero` of the ten fixed-width native
  integers (`u8`, `u16`, `u32`, `u64`, `u128`, `i8`, `i16`, `i32`, `i64` and `i128`) and
  `IntegerNonZero` on those ten integers:
  - `core::num::NonZero<u8>` to `NonZero<u128>` implement `FixedNonZero` (`Integer = uN`),
    `UnsignedNonZero` (`Signed = core::num::NonZero<iN>`), `NonZeroLimits` and `ConstNonZeroLimits`,
    and `core::num::NonZero<i8>` to `NonZero<i128>` implement `FixedNonZero` (`Integer = iN`),
    `SignedNonZero` (`Unsigned = core::num::NonZero<uN>`), `NonZeroLimits` and `ConstNonZeroLimits`,
    matching `NonZeroUint<UN, NonZero<uN>>` and `NonZeroInt<UN, NonZero<iN>>` identically. All ten
    implement `IntegerByteOrder` too, whose native methods are still unstable (#128281).
  - `u8` to `u128` and `i8` to `i128` implement `IntegerNonZero` with
    `NonZero = core::num::NonZero<Self>`, so `NonZeroOf<u8>` is `core::num::NonZero<u8>`.
  - `FixedNonZero::new_unchecked` on `core::num::NonZero` checks its value in every build and panics
    on zero (reporting the caller, with no `unsafe` code), matching the generic implementations on
    `NonZeroUint` and `NonZeroInt`.
- `Float<Exponent, Significand, Encoding, Repr>`: binary floating-point numbers of the formats that
  a published standard defines, each with an alias: IEEE 754's binary16 and binary128, `f16` and
  `f128`, bfloat16's `bf16`, the x87 double-extended `f80`, OCP's 8-bit `f8e4m3` and `f8e5m2`, and
  OCP MX's `f6e2m3`, `f6e3m2` and `f4e2m1`. `f16` and `f128` are in `karat::aliases` alone, so that
  `use karat::*` never shadows the primitive types of those names.
  - `Encoding` is `Ieee`, `X87`, `NanOnly` or `FiniteOnly`, which says what special values the
    format has, and `Repr` is an unsigned native integer or an array of unsigned limbs that holds
    the bits, by default the smallest native one: `Float<U15, U64, X87, [u8; 10]>` is the packed x87
    layout. The sealed traits `FloatEncoding`, `NanEncoding`, `InfinityEncoding`, `BinaryFormat`,
    `FloatRepr` and `FloatLayout` relate them; `(E, M, C): BinaryFormat` alone bounds generic code,
    but for `NAN` and the infinities, which also need `C: NanEncoding` or `C: InfinityEncoding`.
  - The constants: those of std's floats (`RADIX`, `MANTISSA_DIGITS`, `DIGITS`, `MIN_EXP`,
    `MAX_EXP`, `MIN_10_EXP` and `MAX_10_EXP`), `BITS`, `EXPONENT_BITS`, `SIGNIFICAND_BITS` and
    `EXPONENT_BIAS`, and the values `ZERO`, `NEG_ZERO`, `ONE`, `NEG_ONE`, `MAX`, `MIN`,
    `MIN_POSITIVE`, `MIN_POSITIVE_SUBNORMAL`, `MAX_SUBNORMAL` and `EPSILON`, with `NAN` where the
    encoding has NaNs and `INFINITY` and `NEG_INFINITY` where it has infinities.
  - As `const fn`s of every storage: the bits, `to_bits`, `from_bits`, `try_from_bits` and
    `wrapping_from_bits`, which drops the bits above the format for C's padded layouts; their bytes
    in the three orders; and IEEE 754's classification, `is_nan` to `is_canonical`, `classify` and
    `class`, which returns the new `FloatClass`. An x87 pseudo-denormal reads as its value, and the
    unnormals, pseudo-infinities and pseudo-NaNs behave as signaling NaNs.
  - The sign, `abs`, `neg`, `copysign` and `signum`, and the order, `total_cmp`, IEEE 754-2019's
    `max` and `min` (`-0` below `+0`, and a number over a NaN, an unsupported x87 encoding included)
    and `maximum` and `minimum`, and `clamp`, as `const fn`s of every storage, with `-`,
    `PartialEq` and `PartialOrd`; and the sealed traits `BinaryFloat`, `FloatNan` and
    `FloatInfinity`, implemented for every `Float` and for `f32` and `f64`, for generic code.
  - The conversions with `f32`, `f64` and `f128`, as `const fn`s of every storage: `from_f64`,
    `round_from_f64` with a `RoundingMode`, `saturating_from_f64`, which never returns an infinity,
    `checked_from_f64` and `exact_from_f64`, and their `f32` and `f128` forms; `to_f32`, `to_f64`,
    `round_to_f32`, `round_to_f64`, and `to_f128`, which is exact for every format, so that a
    conversion between any two formats through it rounds once, also in a constant.
    `round_to_integral` in every mode, `floor`, `ceil`, `trunc`, `round`, `round_ties_even` and
    `fract`, and `next_up` and `next_down`. `BinaryFloat` has the methods on a value for generic
    code, and for `f32` and `f64`. `Up05` rounds to odd in base 2. `FromFloatError::Inexact` reads
    the same for an integer and for a float.
  - Generic conversions: `round_from`, `saturating_from`, `checked_from` and `exact_from` take any
    `FloatSource`, which every `Float`, `f32`, `f64` and the native integers are, into any float,
    `f32` and `f64` included through `BinaryFloat`, and round once; `cast` rounds to nearest;
    `widen` is lossless, for the pairs of formats that `FloatWidenFrom` lists, and copies the bits
    between two storages of one format; `to_int_checked`, `to_int_saturating` and `to_int_strict`
    truncate into a native integer. `From` exists where every value converts exactly: into `f32`
    and `f64` from the formats of 16 bits or fewer; into `f80` and `f128` from `f32`, `f64`, `u8`
    to `u64` and `i8` to `i64`; into `f16` and `bf16` from `u8` and `i8`; and into every `Float`
    from `bool`.
  - `Display`, `Debug`, `LowerExp` and `UpperExp` write the shortest digits that identify a value in
    its own format, the nearest to it of those, with the layout and the flags of `f32` and `f64`:
    `f16` writes `0.1` for the value nearest to 0.1. `{:e}` writes at most 44 characters, for
    `f128`. NaN writes `NaN` without its sign and payload. `BinaryFloat` has the four traits as
    supertraits. A precision is an error for now.
  - Arithmetic and parsing are not in this version.
- The arithmetic methods of `Decimal`, `Uint` and `Int`, inherent and in the traits, take the
  receiver and the operands by reference, as in `a.checked_add(&b)`, so that a call does not copy a
  wide value, while the operators keep the signatures of their standard traits. The casts, between
  any widths and signs, and the bitwise `const fn`s take their operands by value, as the native
  casts and the methods of the operator traits do; a shift amount or a bit index is a `u32`.
- `Storage`, `InlineStorage`, `MutableStorage`, `DigitCount`, `FitsDigits`, `Layout`, `Widen`,
  `WidenRepr` and `Pick`: the type-level capacity and sign checks, with compile-time diagnostics for
  invalid digit counts and storages.
- `Atomic<T>`: atomic `Uint` and `Int` of 1 to 64 bits over a native storage, in core's atomic of
  the storage, `AtomicU8` to `AtomicU64` and `AtomicI8` to `AtomicI64`, wherever the target has
  compare-and-swap at that width. The cell holds the integer's own storage, so `as_ptr` points to
  the integer.
  - core's methods: `new`, `into_inner`, `as_ptr` and `is_always_lock_free` as `const fn`s, `load`,
    `store`, `swap`, `compare_exchange`, `compare_exchange_weak`, `try_update`, `update`,
    `is_lock_free`, and `fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`,
    `fetch_nand`, `fetch_max` and `fetch_min`, wrapping at the width; the cell's own method at a
    full width and for the bitwise operations, compare-and-swap for `fetch_add`, `fetch_sub` and an
    unsigned `fetch_nand` at a partial width, and for `fetch_max` and `fetch_min` on a storage of 8
    or 16 bits.
  - `fetch_checked_add` and `fetch_checked_sub`, which leave the value unchanged when the result
    does not fit, and `fetch_saturating_add` and `fetch_saturating_sub`.
  - `Debug`, `Default`, `From`, and with the `serde` feature `Serialize` and `Deserialize`, as the
    value.
  - The aliases `AtomicUint<Bits, Repr>` and `AtomicInt<Bits, Repr>`, and `AtomicU1` to `AtomicU63`
    and `AtomicI1` to `AtomicI63` but for the native widths, whose names core has.
  - `Decimal` over a native storage, with the alias `AtomicDecimal<Integral, Fraction, Repr>`:
    `fetch_max` and `fetch_min`, and `fetch_checked_add`, `fetch_checked_sub`,
    `fetch_saturating_add` and `fetch_saturating_sub` against the range of the type; no wrapping
    arithmetic and no bit operations. Over `i128` and `u128` with the `portable-atomic` feature.
- The `portable-atomic` feature: `Atomic` of 65 to 128 bits, `Uint<B, u128>` and `Int<B, i128>` in
  `portable-atomic`'s `AtomicU128` and `AtomicI128`, with the aliases `AtomicU65` to `AtomicU127`
  and `AtomicI65` to `AtomicI127`. It turns on `portable-atomic` with its `fallback` feature and
  nothing else, and `std` gives that crate its own `std` feature. Where a target has no 128-bit
  compare-and-swap, `portable-atomic` takes a global lock, which `is_lock_free` reports.
  - The widths at which core has no compare-and-swap on the target too, in that crate's cells: 33 to
    64 bits on `thumbv7em-none-eabihf`, and every width on `thumbv6m-none-eabi`, there in a build
    that turns on `portable-atomic`'s `critical-section` feature or its `unsafe-assume-single-core`
    option. Where core has the cell, the cell is core's with the feature too.
- The section "Stack" of the crate docs: the deepest stack that the main operations of the integers
  and the decimals take at each width, measured on CI on three bare-metal targets and on x86-64, as
  a reference for sizing a stack.
- `FixedBytes<Bits, Repr>`: `#[repr(transparent)]` fixed-width big-endian binary sequences of
  arbitrary `typenum` bit width `Bits` (with zero trait bounds on the struct definition, optimal
  default inline storage `<Bits as ByteWidth>::Repr` for `0..=65536` bits, and selectable native,
  array, and heap `Box` / `Rc` / `Arc` / `triomphe::Arc` storages):
  - `ByteWidth` selects `[u8; 0]` for `0` bits, `u8` to `u128` for `1..=128` bits, `[u64; Bits /
    64]` for 64-bit multiples above 128 bits, `[u8; ceil(Bits / 8)]` (alignment 1, zero padding)
    for non-64-bit multiples in `129..=8192` bits, and `[u64; ceil(Bits / 64)]` above 8192 bits.
  - `BytesRepr`, `BytesReprMut`, `InlineBytesRepr`, `FitsBytes`, `FillsBytes`, `FixedByteSeq`,
    `ConstFixedByteSeq`, `ByteCount`, `ByteWidthOf<const N: usize>`, `FixedBytesN<const N: usize>`
    (`FixedBytesN<20>` identical to `B160` and `FixedBytesN<32>` identical to `B256`),
    `FixedBytesArray<const N: usize>`, and twenty-nine uppercase aliases `B8` through `B2048`
    (omitting `B0` and `B1` to avoid colliding with `typenum::B0` and `typenum::B1`).
  - Canonical zero high-bit invariant on partial widths, storage-independent big-endian `Ord` and
    `Hash` (matching `[u8]` and `[u8; BYTES]`), `Deref` / `DerefMut` / `Borrow` / `BorrowMut` /
    `AsMut` gated strictly on `Bits: FillsBytes<[u8; N]>`, bitwise `!`, `&`, `|`, `^` and logical
    shifts `<<`, `>>` (with in-place `Box` allocation reuse and compound assignments for
    `BytesReprMut`), bit queries, `set_bit` and rotations, `concat`, `split`, `split_at`,
    `left_padding_from`, `right_padding_from`, `repeat_byte`, `as_bytes`, `as_words`,
    `to_be_bytes`, `from_be_bytes`, `checked_from_be_bytes`, `try_from_slice`, `copy_be_bytes_to`,
    `try_copy_be_bytes_to`, `to_vec`, `From` into `Vec<u8>` (in the allocation of a filled
    `Box<[u8; N]>`), explicit big-endian conversions `to_uint_be` / `from_uint_be` and
    `to_fixed_bits_be` / `from_fixed_bits_be`, `into_option`, branchless equality `ct_eq`,
    `const fn try_from_hex_str` / `from_hex_str`, compile-time `b!` literals,
    lossless `0x` fixed-width hex `Display` / `Debug` / `LowerHex` / `UpperHex` / `FromStr`,
    explicit zero-allocation abbreviated formatting `.abbr()` / `.abbr_bytes::<HEAD, TAIL>()`
    (`Abbr`), and the `#[non_exhaustive]` errors `ParseBytesError` and `TryFromSliceError`.
  - The constructors, the paddings, the reads and copies of bytes, the bit queries, `set_bit`, the
    rotations and the reversals are `const fn`s of every inline storage of `FixedBytes` and
    `FixedHash`, and `FixedByteSeq` has them for every storage, `set_bit` for each that is written
    in place. A heap storage reaches those of the bits and of slices through the trait alone.
- `FixedHash<Bits, Repr>`: `#[repr(transparent)]` strong-typed cryptographic hash, digest,
  address, key, signature, and Kademlia DHT identifier wrapper over `FixedBytes<Bits, Repr>` (with
  zero trait bounds on the struct definition, optimal default inline storage `<Bits as
  ByteWidth>::Repr`, and selectable native, array, and heap `Box` / `Rc` / `Arc` / `triomphe::Arc`
  storages):
  - Twenty-five uppercase aliases `H1` through `H2048`, plus byte-count aliases
    `HashBytes<const N: usize>` (`HashBytes<20>` identical to `H160` and `HashBytes<32>` identical
    to `H256`) and `HashBytesArray<const N: usize>`.
  - Explicit `const fn` bridges `from_fixed_bytes`, `as_fixed_bytes`, `as_fixed_bytes_mut`, the
    bridge `into_fixed_bytes`, bidirectional `From` and `Borrow`/`AsRef` with `FixedBytes`, explicit
    big-endian `Uint` / `FixedBits` conversions, `FillsBytes`-gated `Deref` / `DerefMut` /
    `Borrow` / `BorrowMut` / `AsMut` / `From<[u8; N]>` / heap pointer `From`, `FixedByteSeq` /
    `ConstFixedByteSeq`, bitwise and logical shift operators with in-place `Box` reuse,
    `into_option`, branchless `ct_eq`, Kademlia `xor_distance` and allocation-free
    `common_prefix_len`, `const fn try_from_hex_str` / `from_hex_str`, compile-time `h!` literals,
    lossless `Display` / `Debug` / `LowerHex` / `UpperHex` / `FromStr`, and explicit
    zero-allocation `.abbr()` / `.abbr_bytes::<HEAD, TAIL>()` (`Abbr`).
- `pub mod web3`: unconditional zero-dependency curated domain aliases (`Address`, `TxHash`,
  `BlockHash`, `StorageKey`, `Selector`, `BlockNonce`, `Bloom`, `BoxedBloom` under `std`/`alloc`,
  `CompressedPubkey`, `EthSignature`, `Pubkey`, `Signature`, `U256`, `I256`) and macro/type
  re-exports (`b!`, `h!`, `n!`, `dec!`, `FixedBytes`, `FixedHash`, `FixedBytesN`, `HashBytes`).
- Deterministic `serde` (`serde_core`) and property-test/fuzzing generators for `FixedBytes` and
  `FixedHash` across all inline and heap storages (`Box`, `Rc`, `Arc`, `triomphe::Arc`):
  - Default `Serialize` and `Deserialize` write and read `"0x"`-prefixed fixed-width lowercase
    hexadecimal strings identically across all formats (with a direct stack-buffer fast path up to
    520 bits / 65 bytes and streaming `collect_str` above, zero `is_human_readable()` branching,
    and zero heap allocations on deserialization error).
  - Extended `karat::serde::fixed_hex` (`required` and `optional`) to accept `FixedBytes` and
    `FixedHash`, and added `karat::serde::raw_bytes` (big-endian `serialize_bytes` and
    `deserialize_bytes` accepting byte slices/buffers and byte sequences such as JSON arrays) and
    `karat::serde::hex_no_prefix` (bare lowercase hex on write, bare or `0x`/`0X`-prefixed hex on
    read) for `FixedBytes`, `FixedHash`, and `FixedBits`.
  - Implemented `Arbitrary` for `FixedBytes` and `FixedHash` under `arbitrary`, `proptest` (with
    `karat::proptest::{FixedBytesStrategy, FixedBytesValueTree, FixedHashStrategy,
    FixedHashValueTree}`), and `quickcheck`, drawing structured boundary values with probability
    1/8 and uniform canonical bytes with probability 7/8, shrinking trailing non-zero bytes and
    bits toward zero.
- Optional `no_std` Web3 codecs (`eip55` and `bs58`) and their deterministic `karat::serde` helper
  modules:
  - `eip55` (`sha3` with `default-features = false`, `std` weakly forwarding `sha3?/std`):
    stack-allocated `Eip55Address` (`[u8; 42]`, `Copy`, `Eq`, `Ord`, `Hash` matching `str`,
    `Deref<Target = str>`, `Borrow<str>`, `AsRef<str>`, `AsRef<[u8]>`, `Display`, `Debug`),
    `ParseEip55Error` (`Prefix`, `Length`, `InvalidDigit`, `Checksum`), and `to_eip55`,
    `to_eip55_string` (`std`/`alloc`), `from_eip55_str`, and `from_eip55_str_lenient` on
    `FixedHash<U160, R>` across all inline and heap storages with zero heap allocation on error.
  - `bs58` (`bs58` with `default-features = false`, `alloc` and `std` weakly forwarding
    `bs58?/alloc` and `bs58?/std`): `Base58Display`, `ParseBase58Error` (`InvalidCharacter`,
    `Length`, `Overflow`), and `fmt_base58`, `to_base58_string` (`std`/`alloc`), and
    `from_base58_str` on both `FixedBytes<B, R>` and `FixedHash<B, R>` at every width and in every
    build, through stack buffers of the storage's own size, preserving leading `'1'` zero bytes and
    performing zero heap allocation on error.
  - Re-exported `Eip55Address`, `ParseEip55Error`, `Base58Display`, and `ParseBase58Error` at the
    crate root and in `karat::web3`.
  - Added `karat::serde::eip55::{required, optional}`, `karat::serde::eip55_strict::{required,
    optional}`, and `karat::serde::base58::{required, optional}` without `is_human_readable()`
    branching, and without a heap allocation at any width.
- `Rounded<D, P>` static rounding-policy wrapper and sealed `RoundingPolicy` trait (re-exported in
  `pub mod rounding` and at the crate root alongside policy markers `Up`, `Down`, `Ceiling`,
  `Floor`, `HalfUp`, `HalfDown`, `HalfEven`, and `Up05`):
  - `#[repr(transparent)]` over `D` with zero trait bounds on the struct definition, private inner
    field, `const fn` accessors (`new`, `as_inner`, `as_inner_mut`, `mode`), `into_inner`, standard
    forwarding traits (`Borrow`/`BorrowMut`/`AsRef`/`AsMut`, `Clone`, `Copy`, `Default`, `Eq`,
    `Ord`, `Hash`, `Display`, `Debug`, `LowerExp`, `UpperExp`, `FromStr`, `From`), and no `Deref`.
  - Closed rounding arithmetic (`+`, `-`, `*`, `/`, `%`, unary `-`, compound assignments,
    `checked_*`, `Sum`, `Product`) on `Rounded<Decimal<I, F, R>, P>` and
    `Rounded<Scaled<Decimal<I, F, R>>, P>` across all 1..=308 digits and all inline and heap
    storages (`Box` in-place reuse, zero allocation on `None`), plus transparent `serde` and
    `arbitrary` / `proptest` (`RoundedStrategy`, `RoundedValueTree`) / `quickcheck` support.
- Optional pure `no_std` `maths` feature (zero external dependencies, turns on neither `std` nor
  `alloc`) across all 1..=308 digits and all inline and heap storages:
  - `MathsError` (`Domain`, `Overflow`, `NonFiniteExponent`), sealed `DecimalMaths` trait, inherent
    methods on `Decimal` and `Scaled`, and mode-free delegators on `Rounded<D, P>`.
  - Stack-only kernels with zero heap allocation on error: `sqrt`, `powi` / `powu` / `powd` /
    `powf`, `exp` / `exp_m1`, `ln` / `log10` / `log2`, Payne-Hanek `sin` / `cos` / `tan` /
    `sin_cos`, and mathematical constants `try_pi`, `try_tau`, `try_e`, `try_ln2`, `try_ln10`, and
    `try_sqrt2`.
  - Every function returns the exact result, rounded once under the mode. The square root and the
    powers that 2048 bits hold are rounded by an exact remainder, the constants by their next digit,
    and every other result comes from an evaluation with a proved error bound, repeated with twice
    the precision, up to 5,120 bits, until the bound decides the rounding: about 1,000 bits more
    than any known operand needs. A repeated evaluation, which few operands take, uses up to about
    four times the stack of the longest first one.
- Optional pure `no_std` `num-traits` (`0.2`, `default-features = false`, `std` weakly forwarding
  `num-traits?/std`) integration across all inline and heap storages:
  - `Uint` and `Int` implement `Zero`, `ConstZero`, `One`, `ConstOne`, `Bounded`, `Num`,
    `Unsigned` / `Signed`, `Checked*`, `Euclid` (single-pass `div_rem_euclid`), `CheckedEuclid`
    (single-pass `checked_div_rem_euclid`), `Saturating`, `SaturatingAdd` / `Sub` / `Mul`,
    `WrappingAdd` / `Sub` / `Mul` / `Neg` / `Shl` / `Shr`, 4-form `Pow<u32>`, `ToPrimitive`,
    `FromPrimitive`, and bidirectional `AsPrimitive` across native primitives and inline `Uint` /
    `Int` types.
  - `Wrapping` and `Saturating` implement `Zero`, `ConstZero`, `One`, `ConstOne`, `Bounded`,
    `Num`, `Unsigned`, `Signed`, wrapping / saturating arithmetic traits, 4-form `Pow<u32>`,
    `ToPrimitive`, and `FromPrimitive`.
  - Bare `Decimal` and `Scaled` implement the traits that do not require an in-type
    `Mul<Self, Output = Self>` (`Zero`, `ConstZero`, `Bounded`, `CheckedAdd` / `Sub` / `Neg`,
    `Saturating`, `SaturatingAdd` / `Sub`, `ToPrimitive`, and `FromPrimitive`), while
    `Rounded<Decimal, P>` and `Rounded<Scaled<Decimal>, P>` add the closed-ring traits (`One`,
    `ConstOne`, `Num`, `Signed`, `Unsigned`, `CheckedMul` / `Div` / `Rem`, and `SaturatingMul`),
    and with the `maths` feature 4-form `Pow<u32>`, which rounds the exact power once under the
    policy.
  - `NumCast` is on no type, because it converts through `ToPrimitive`, whose widest integers have
    128 bits; `WrappingShl` and `WrappingShr` are not on `Wrapping`, whose shifts take a `u32`; and
    `Zero` is not on `FixedBits`, `FixedBytes`, and `FixedHash`, which have no `Add`.
  - The heap storages keep their allocation contract: a method builds only what it returns, and one
    that takes its operand by value stores the result in the allocation of a `Box`.
- Optional pure `no_std` `rand` (`0.10`, `default-features = false`, `alloc` and `std` weakly
  forwarding `rand?/alloc` and `rand?/std`) integration across all inline and heap storages:
  - `Distribution<T>` for `StandardUniform` on `Uint`, `Int`, `NonZeroUint` (`B: NonZero`),
    `NonZeroInt` (`B: NonZero`), `FixedBits`, `FixedBytes`, `FixedHash`, `Decimal`, `Wrapping`,
    `Saturating`, and `Rounded`, enforcing canonical unused-bit masking and zero RNG draws at zero
    bits.
  - Public `karat::rand` module exposing `UniformUint`, `UniformInt`, `UniformDecimal`,
    `UniformWrapping`, `UniformSaturating`, and `UniformRounded` implementing `SampleUniform` and
    `UniformSampler` with strictly unbiased arbitrary-width bit-masked rejection sampling (handling
    empty ranges, zero bits, `Int<U1>`, single-value ranges, and full `MIN..=MAX` spans without
    overflow or modulo bias).
  - One state of a generator gives the same value in every storage of a type. The sequence can
    change in any release.
- karat no longer depends on `derive_more`.
- Optional `no_std` + `alloc` `borsh` (`1`, `default-features = false`, `std` weakly forwarding
  `borsh?/std`) integration across all inline and heap storages:
  - Fixed-size, length-prefix-free `BorshSerialize` and `BorshDeserialize` with storage-independent
    wire bytes: exact `BYTES` big-endian wire bytes for `FixedBytes` and `FixedHash` (byte-for-byte
    compatible with `[u8; 20]` / `[u8; 32]`), exact `BYTES` little-endian wire bytes for `Uint`,
    `Int`, `NonZeroUint`, `NonZeroInt`, and `FixedBits`, canonical `R::Inline` little-endian
    coefficients for `Decimal`, inner bytes plus `scale: u16` LE for `Scaled`, transparent
    delegation for `Rounded`, `Wrapping`, and `Saturating`, and deterministic `0..=7` `u8` tags for
    `RoundingMode`.
  - Strict validation on decode returning `borsh::io::ErrorKind::InvalidData` (without allocating
    heap storage on error) for non-canonical unused high bits, zero values in non-zero types,
    out-of-range decimal coefficients, unknown rounding mode tags, truncated inputs, and
    collections of values of zero bits, which write no bytes.
- Optional `no_std` + `alloc` `schemars` (`1`, `default-features = false`, target-gated on
  `cfg(target_has_atomic = "ptr")`, `std` weakly forwarding `schemars?/std`) integration across all
  inline and heap storages:
  - `JsonSchema` implementations aligned with karat's canonical `serde` JSON output regardless of
    `generator.contract()`, covering `Decimal` and `Scaled` (exact signed/unsigned patterns,
    `"x-rust-type"`, `"x-karat-digits"`, and collision-free `$defs` names/IDs), `FixedBits` /
    `FixedBytes` / `FixedHash` (`^0x$` at zero bits and `^0x[0-9a-fA-F]*$`, the first digits
    bounded for a partial width, with exact `minLength` / `maxLength`), `Uint` / `Int` /
    `NonZeroUint` / `NonZeroInt` (exact integer bounds up to 64 bits, `uint128`/`int128` for
    65–128 bits and decimal string patterns above 128 bits, both bounded by the number of digits,
    and `false` for zero-bit non-zero types), transparent `Rounded` / `Wrapping` / `Saturating`,
    and the lowercase string enum `RoundingMode`.
- Optional `postgres-types` (`0.2`, `default-features = false`) integration across all inline and
  heap storages, with typed `PgNumericError` reporting. Only an integer of more than 4119 bits that
  is written as a `NUMERIC` takes a heap block of its own, for its digits:
  - `Decimal`, `Scaled`, and `Rounded` map to PostgreSQL `NUMERIC` (and `NUMERIC[]` via blanket
    `Vec`/slice impls): strict decode on `Decimal` and `Scaled` rejecting `NaN`, `±Infinity`,
    negative unsigned values, overflow, and precision loss; `dscale` preservation on `Scaled` (up
    to `16383`); and exact single-rounding across all 8 rounding policies on `Rounded`. A payload
    whose digits go below its `dscale` is malformed for every type.
  - `FixedBytes`, `FixedHash`, and `FixedBits` map to PostgreSQL `BYTEA` (and `BYTEA[]`) as exact
    `BYTES` big-endian wire bytes with strict length and unused high-bit validation.
  - `Uint`, `Int`, `NonZeroUint`, and `NonZeroInt` encode losslessly to `INT2`/`INT4`/`INT8` where
    the width fits (`<= 15`/`31`/`63` unsigned, `<= 16`/`32`/`64` signed) and to binary `NUMERIC`
    at every width, while `FromSql` polymorphically decodes `INT2`, `INT4`, `INT8`, and `NUMERIC`
    at every width with sign, range, integrality, and non-zero validation.
  - `Wrapping` and `Saturating` delegate transparently to their inner types.
- Optional pure `no_std` `zeroize` (`1`, `default-features = false`, `alloc` and `std` weakly
  forwarding `zeroize?/alloc` and `zeroize?/std`) integration:
  - Implements `zeroize::Zeroize` across all mutable inline storages (`u8`..`u128`, `i8`..`i128`,
    `[L; N]`) and `Box<[L; N]>` heap storages (wiping boxed arrays in place without reallocating
    or dropping the `Box`) for `Uint`, `Int`, `FixedBits`, `FixedBytes`, `FixedHash`, `Decimal`,
    `Scaled` (zeroizing both inner decimal and presentation `scale`), `Rounded`, `Wrapping`, and
    `Saturating`, automatically supporting `zeroize::Zeroizing<T>` (`ZeroizeOnDrop`).
  - Intentionally omits `Zeroize` on `NonZeroUint`, `NonZeroInt`, and shared immutable heap
    storages (`Rc`, `Arc`, `triomphe::Arc`).
  - Zeroes each heap block that karat allocates for itself before it is freed, on return and on
    unwinding: the working space of wide arithmetic above `WORK_STACK`, the digits behind
    `to_base_be`, and the groups of a long `NUMERIC`. Nothing on the stack is zeroed, and the
    feature does not make an operation safe for a key: its time depends on the values.
- Optional pure `no_std` `bytemuck` (`1`, `default-features = false`, `alloc` and `std` weakly
  forwarding `bytemuck?/extern_crate_alloc` and `bytemuck?/extern_crate_std`) integration for the
  inline storages:
  - `Pod` for `Uint`, `Int` and `FixedBits` at a width that fills the storage, for `FixedBytes` and
    `FixedHash` at such a width over `u8` and `[u8; N]`, and for the `Option` of a `NonZeroUint` or
    a `NonZeroInt` over a native storage of its width. A narrower width, whose storage has patterns
    that are no value, has only `Zeroable`, and so has a byte sequence over words, whose memory is
    not its bytes on a little-endian target.
  - `Zeroable` for these types at every width and in every inline storage, and for `Decimal` and
    `Scaled`.
  - `NoUninit`, which writes bytes and does not read them, for `Decimal`, `NonZeroUint` and
    `NonZeroInt`.
  - `CheckedBitPattern` for `Decimal`, and for `Rounded` as for the type inside: the functions of
    `bytemuck::checked` read bytes as decimals in place, after a check that each coefficient is in
    the range of the type.
  - `TransparentWrapper` for `Wrapping`, `Saturating`, `FixedBits`, `FixedHash` and `Rounded`, over
    every storage; `Zeroable` and `Pod` for `Wrapping` and `Saturating`, and `Zeroable` and
    `NoUninit` for `Rounded`, as for the type inside.
- Optional pure `no_std` `zerocopy` (`0.8`, `default-features = false`, with its derives, `alloc`
  and `std` weakly forwarding `zerocopy?/alloc` and `zerocopy?/std`) integration: `IntoBytes`,
  `Immutable`, `KnownLayout` and, over a storage of bytes, `Unaligned` for `Uint`, `Int`,
  `NonZeroUint`, `NonZeroInt`, `FixedBits`, `Decimal`, `Rounded`, `Wrapping` and `Saturating` over
  every inline storage. `FromBytes`, `FromZeros` and `TryFromBytes` are left out: a derive, the
  only way to implement them, would accept bytes that are no value of a type whose width does not
  fill its storage. So are `FixedBytes` and `FixedHash`, whose memory is not their bytes over
  words on a little-endian target, which a derive cannot leave out.
- Optional `no_std` + `alloc` `alloy-primitives` (`1`, `default-features = false`, target-gated on
  `cfg(target_has_atomic = "ptr")`, `std` weakly forwarding `alloy-primitives?/std`) lossless
  bidirectional `From` conversions across all inline and heap storages:
  - `Uint<B, R>` <-> `alloy_primitives::Uint<BITS, LIMBS>`, `Int<B, R>` <->
    `alloy_primitives::Signed<BITS, LIMBS>` (with exact top-limb masking and sign-extension on
    partial widths), and `FixedBits<B, R>` <-> `alloy_primitives::ruint::Bits<BITS, LIMBS>`.
  - `FixedBytes<B, R>` and `FixedHash<B, R>` <-> `alloy_primitives::FixedBytes<N>` at every
    matching byte width (including `web3::Selector` <-> `alloy_primitives::Selector` and
    `web3::BlockNonce` <-> `alloy_primitives::B64`).
  - Dedicated wrappers `FixedHash<U160, R>` (`H160` / `web3::Address`) <->
    `alloy_primitives::Address` and `FixedBytes<U2048, R>` (`B2048` / `web3::Bloom` /
    `web3::BoxedBloom`) <-> `alloy_primitives::Bloom`.
- Optional `async-graphql` (`7`, `default-features = false`) collision-free scalar integrations
  across all `Send + Sync` storages (inline, `Box`, `Arc`, `triomphe::Arc`), compatible with
  `async-graphql/boxed-trait` and turning on neither `std` nor `alloc` of this crate:
  - `FixedHash` (`H{BITS}`), `FixedBytes` (`B{BITS}`), and `FixedBits` (`Bits{BITS}`): accept both
    `Value::String` (`0x`-prefixed or bare hex) and `Value::Binary` (exact `BYTES` big-endian wire
    bytes), and emit canonical `Value::String("0x...")` (`"0x"` at zero bits).
  - `Uint` (`U{BITS}`), `Int` (`I{BITS}`), `NonZeroUint` (`NonZeroU{BITS}`), and `NonZeroInt`
    (`NonZeroI{BITS}`): accept decimal or `0x`-prefixed hex `Value::String` and exact integer
    `Value::Number` (rejecting floats); emit `Value::Number` when the type fits signed 32-bit
    GraphQL `Int` (`Uint`/`NonZeroUint` `<= 31` bits, `Int`/`NonZeroInt` `<= 32` bits) and decimal
    `Value::String` for wider types.
  - `Decimal` (`Decimal_{I}_{F}` / `UnsignedDecimal_{I}_{F}`) and `Scaled` (`ScaledDecimal_{I}_{F}`
    / `UnsignedScaledDecimal_{I}_{F}`): accept exact `Value::String` and exact integer
    `Value::Number` (rejecting floats) and always emit exact `Value::String`.
  - `Rounded`, `Wrapping`, and `Saturating`: delegate transparently to their inner type, with its
    name and its `Description`.
- The oldest supported Rust is 1.100.
