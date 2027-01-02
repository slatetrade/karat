# 0.1.0

The first release of `karat`, a `no_std`, compile-time-checked numeric and fixed-width
primitive library.

## Integers (fixed-width and nonzero)

- `Uint<Bits, Repr>` and `Int<Bits, Repr>`: arbitrary-width unsigned and two's-complement integers
  (0–65,536 bits in default storage, unlimited with explicit storage), aliases `u0`–`u1024`,
  `i0`–`i1024`, `u2048`, `u4096`, `i2048`, `i4096`, `Limbs`, and the compile-time `n!` macro.
- Full native-integer arithmetic parity: checked, overflowing, strict, saturating, wrapping,
  carrying, borrowing, and widening operations; exact and Euclidean division, next/previous
  multiples, funnel shifts, bit manipulation, `midpoint`, integer roots, `ilog`/`ilog2`/`ilog10`,
  and subquadratic multiplication and division.
- `Wrapping<T>` and `Saturating<T>` wrappers, decimal/radix/hex text parsing and formatting
  (`QuantityText`, `FixedHexText`), and generic traits in `karat::traits` (`FixedInteger`,
  `ConstFixedInteger`, `IntegerBits`, `IntegerMath`, `IntegerBytes`, `FixedNonZero`).
- `NonZeroUint<Bits, Repr>`, `NonZeroInt<Bits, Repr>`, and `NonZeroOf<T>` (`NonZeroU1`–`NonZeroU4096`,
  `NonZeroI1`–`NonZeroI4096`) with `Option` niche optimization on native and heap storages and
  panic-free division and remainder.

## Decimals

- `Decimal<Integral, Fraction, Repr>`: exact fixed-point decimals up to 307 signed digits (308 with
  explicit `u1024`), `const` parsing and `dec!` literals, no `NaN`, infinity, or negative zero.
- `Scaled<D>`: fixed-unit computation preserving parsed trailing fractional zeros on display while
  comparing and hashing strictly by numeric value.
- `Rounded<D, P>`: policy-rounded decimals over eight `RoundingMode` strategies (`Up`, `Down`,
  `Ceiling`, `Floor`, `HalfUp`, `HalfDown`, `HalfEven`, `Up05`).
- `DynamicDecimal<Digits, Repr>` and `GrowableDecimal<D = U4096>`: run-time signed `i32` scale with
  compile-time digit capacity up to 307/308 fixed digits (`aliases::{D18, D28, D38, D76, D100, D307}`)
  or 1,048,576 `Growable` digits; bounded parsing (`DecimalLimits`), exact `+`, `-`, `*`,
  `%`, unary `-`, `Sum`, and compound assignments; explicit exact or rounded division, rescaling,
  quantization, and exact/shortest/rounded binary-float conversions via `traits::VariableScale`
  and `traits::ConstVariableScale`.
- `maths` feature: dependency-free `no_std` roots, powers, exponentials, logarithms, trigonometric
  functions, and constants.

## Floats

- `Float<Exponent, Significand, Encoding, Repr>`: nine binary formats (`aliases::{f16, f128}`,
  `bf16`, `f80`, `f8e4m3`, `f8e5m2`, `f6e2m3`, `f6e3m2`, `f4e2m1`) across `Ieee`, `X87`, `NanOnly`,
  and `FiniteOnly` encodings.
- Bit inspection, classification, total ordering, and once-rounded `const` arithmetic (`+`, `-`,
  `*`, `/`, `sqrt`, `mul_add`, `midpoint`, `scalbn`, `rem`, `remainder`, `div_euclid`, `rem_euclid`,
  `Sum`, `Product`) in every `RoundingMode`, plus IEEE 754 `FloatExceptions` status APIs.
- With `maths`, IEEE 754 elementary, inverse, hyperbolic, power, root, `compound`, `hypot`, and
  `recip_sqrt` functions on `Float`, `f32`, and `f64`, each rounded once.
- Zero-allocation shortest and precision formatting, arbitrary-length text parsing, 21 mathematical
  constants, single-rounding conversions with every float and arbitrary-width integer, and slice views.

## Bytes, bits, and hashes

- `FixedBits<Bits, Repr>` (`b0`–`b4096`): fixed-width bit sets and bit-level operations.
- `FixedBytes<Bits, Repr>` (`B8`–`B2048`, `ByteWidthOf`, `FixedBytesN`, `FixedBytesArray`, `b!`)
  and `FixedHash<Bits, Repr>` (`H1`–`H2048`, `HashBytes`, `HashBytesArray`, `h!`, `Abbr`):
  big-endian wire-ordered byte arrays and strongly typed digests with big-, little-, and
  native-endian byte conversions, `web3` domain aliases, and optional `eip55` and `bs58` codecs.

## Atomics

- `Atomic<T>`, `AtomicUint`, `AtomicInt`, `AtomicDecimal`, `AtomicFloat`, and `AtomicBits` over
  native storages: aliases `AtomicU1`–`AtomicU63`, `AtomicI1`–`AtomicI63` (and 65–127 bits with
  `portable-atomic`), `AtomicF16`–`AtomicF4E2M1`, `AtomicF32`, and `AtomicF64`.
- Compare-and-swap, checked/saturating/min/max/arithmetic fetch operations, bit-flag toggles, and
  exclusive slice conversions (`get_mut`, `from_mut`).

## Modular arithmetic

- `ModularOps` on `Uint` and `Int` modulo any nonzero modulus (`add_mod`, `sub_mod`, `neg_mod`,
  `mul_mod`, `pow_mod`, `inv_mod`), Montgomery `mul_redc` and `square_redc` on `Uint`, and GCD,
  LCM, and extended GCD over subquadratic half-GCD steps.
- `Monty` and `ConstMonty` for chains under one odd modulus borrowed from `MontyParams` or defined
  with `monty_modulus!`.

## Storages

- Native integers (`u8`–`u128`, `i8`–`i128`), inline limb arrays (`[u8/u16/u32/u64/u128; N]`), heap
  storages (`Box`, `Rc`, `Arc`, `triomphe::Arc`) under `std` or `alloc`, and on-demand
  `Growable` storage for `DynamicDecimal` (zero allocates nothing).
- A method or an operator of integers or of decimals of a fixed width that fails builds no result
  (sums, products, and powers known not to fit before calculation allocate nothing at all;
  operations refused only after calculation—such as next multiple, exact division, LCM, inverse, or
  border products and powers—can take temporary heap working space for the call). Results above
  `min(512, WORK_STACK)` bytes build directly in place or inside working space; owned operands and
  compound assignments update `Box` in place without mutating on panic; `Sum` and `Product` keep one
  accumulator (and products at most one working-space block).
- Compile-time `--cfg karat_work_stack="..."` (`WORK_STACK`) and `small-stack` bound temporary
  stack working space across bare-metal and hosted targets.

## Features and third parties

- Independent `std` and `alloc` tiers (no optional dependency feature enables either tier),
  `small-stack`, `maths`, `triomphe`, `portable-atomic`, `eip55`, and `bs58`.
- Serialization, schemas, and wire codecs: `serde`, `borsh` (fixed storages and canonical
  variable-length `GrowableDecimal`), `rkyv` (`ArchivedValue`, including fixed-width
  `DynamicDecimal`), `parity-scale-codec` (fixed storages with the bytes of Borsh and
  `MaxEncodedLen`, `GrowableDecimal` with a compact length), `alloy-rlp`, `schemars` (including
  `DynamicDecimal` and `GrowableDecimal`), `bytemuck`, `zerocopy`, `async-graphql`, and `wasm`.
- Numerics, sampling, and security: `num-traits`, `num-bigint`, `rand` (including
  `UniformDynamicDecimal` ranges for `DynamicDecimal` and `GrowableDecimal`), `arbitrary`,
  `proptest`, `quickcheck` (covering `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`,
  `FixedBytes`, `FixedHash`, `Wrapping`, `Saturating`, `Decimal`, `Scaled`, `DynamicDecimal`,
  `GrowableDecimal`, `Rounded`, `RoundingMode`, and `Float`), `subtle`, `zeroize` (including
  `karat::db` wrappers and wiping internal scratch and `Growable` buffers), `ndarray` (including
  `DynamicDecimal` and `GrowableDecimal` `ScalarOperand`), `alloy-primitives`, `rust-decimal`, and
  `bigdecimal`.
- Databases and interop: `karat::db::{OrderedBytes, CanonicalText, Coefficient}`, `postgres-types`,
  `sqlx` (`sqlx-postgres`, `sqlx-mysql`, `sqlx-sqlite`, `sqlx-any`), `diesel` (`diesel-postgres`,
  `diesel-mysql`, `diesel-mariadb`, `diesel-sqlite`), `defmt` (including `DynamicDecimal`,
  `GrowableDecimal`, and `DynamicDecimalError`), and `pyo3`. PostgreSQL, MySQL, MariaDB, `pyo3`,
  `async-graphql`, and `wasm` take `DynamicDecimal` and `GrowableDecimal` too.
