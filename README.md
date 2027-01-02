<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/slatetrade/karat/main/art/logo-white-ink.svg">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/slatetrade/karat/main/art/logo-dark-ink.svg">
  <img alt="Karat" src="https://raw.githubusercontent.com/slatetrade/karat/main/art/logo-slate.png" height="140">
</picture>

<h1>karat</h1>

[![GitHub][github-badge]][github-url]
[![Crates.io][crates-badge]][crates-url]
[![Docs.rs][docs-badge]][docs-url]
[![CI][ci-badge]][ci-url]
[![Coverage][codecov-badge]][codecov-url]
[![License][license-badge]](#license)

**A unified, compile-time-checked numeric and fixed-width primitive suite for Rust.**

Exact fixed-point and run-time-scaled decimals (up to 308 fixed digits or 1,048,576 growable digits),
arbitrary-width integers and non-zero types, selectable inline or off-stack storage, and an
expanding family of fixed-width bit, byte, hash, floating-point, and atomic primitives — built on a
zero-allocation `no_std` core for financial engines, cryptography, protocol codecs, and embedded
systems.



</div>

---

## Overview

`karat` is a numeric foundation built for financial engines, settlement systems, protocol codecs,
and embedded runtimes where silent rounding, hidden heap allocation,
and runtime width mismatches are unacceptable.

- **Type-level dimensions:** Digit counts and bit widths are encoded via
  [`typenum`](https://crates.io/crates/typenum) (re-exported as `karat::typenum`). Storage capacity
  and sign compatibility are checked at compile time — invalid layouts cannot be constructed.
- **Exact by default:** Decimal operations never round silently. Addition and subtraction check
  against the decimal digit bound (not merely storage bits); multiplication widens the result type
  automatically via `widening_mul`; rounding always names an explicit `RoundingMode` (or
  `trunc`/`floor`/`ceil`).
- **Selectable storage:** Store values inline in native integers (`i8`–`i128`, `u8`–`u128`), fixed
  limb arrays (`[u8; N]`, `[u16; N]`, `[u32; N]`, `[u64; N]`, `[u128; N]`), or off-stack in `Box`,
  `Rc`, `Arc`, or `triomphe::Arc` (pointer-sized values with in-place mutation on `Box`).
- **Reference-based arithmetic, standard operators:** Arithmetic methods take operands by reference
  (`a.checked_add(&b)`) to avoid copying wide values, while standard traits (`+`, `-`, `*`, `/`,
  `%`, bitwise, shifts) preserve standard Rust signatures. Inline storage methods are `const fn`.
- **Zero-allocation `no_std` core:** With `default-features = false`, `karat` compiles on bare-metal
  targets with no allocator. `std` and `alloc` are strictly independent.

### Type Families

| Family | Description | Status |
|---|---|---|
| `Decimal<Integral, Fraction, Repr>` | Exact fixed-point decimals up to 307 digits (308 with explicit `u1024`), signed or unsigned storage, `const` parsing & `dec!` literals | Available |
| `Scaled<D>` | Presentation-scale wrapper over `Decimal` preserving input trailing fraction digits while comparing and hashing by value | Available |
| `DynamicDecimal<Digits, Repr>`, `GrowableDecimal<D>` | Run-time-scaled decimals (`c * 10^(-s)` for `i32` `s`) with compile-time digit capacity: inline/heap storage up to 307 digits (308 with explicit `u1024`), `aliases::{D18, D28, D38, D76, D100, D307}`, and heap-backed `Growable` storage up to 1,048,576 digits (`GrowableDecimal<D = U4096>`) | Available |
| `Uint<Bits, Repr>` / `Int<Bits, Repr>` | Arbitrary-width unsigned and two's-complement integers (0–65536 bits default storage, unlimited explicit storage), aliases `u0`–`u1024`, `i0`–`i1024`, `u2048`, `u4096`, `i2048`, `i4096`, `Limbs` | Available |
| `NonZeroUint<Bits, Repr>` / `NonZeroInt<Bits, Repr>` | Non-zero arbitrary-width integers with `Option` niche optimization on native and heap storages, panic-free `Uint / NonZeroUint` division, aliases `NonZeroU1`–`NonZeroU1024`, `NonZeroI1`–`NonZeroI1024`, `NonZeroU2048`, `NonZeroU4096`, `NonZeroI2048`, `NonZeroI4096`, `NonZeroOf` | Available |
| `db::OrderedBytes<T>`, `db::CanonicalText<T>`, `db::Coefficient<T>` | One form of a decimal or an integer for a column, a key or a file: bytes of a fixed length that sort as the values do, the one canonical text, or the coefficient of a decimal as an integer | Available |
| `FixedBits`, `FixedBytes`, `FixedHash` | Fixed-width bit arrays (`b0`–`b4096`), byte arrays (`B8`–`B2048`, `ByteWidthOf`, `FixedBytesN`, `FixedBytesArray`), hashes (`H1`–`H2048`, `HashBytes`, `HashBytesArray`), compile-time literals, and protocol/Web3 codecs (`eip55`, `bs58`, etc.) | Available |
| `ModularOps`, Montgomery products & GCD | Arithmetic modulo any nonzero modulus on `Uint` and `Int`, `mul_redc`/`square_redc` on `Uint`, and GCD, LCM & extended GCD, over subquadratic products, divisions, and half-GCD steps | Available |
| `Monty`, `ConstMonty` | Chains of operations with one odd modulus, borrowed from `MontyParams` or named by `monty_modulus!` | Available |
| `Rounded<D, P>`, `maths` | Policy-rounded decimals and `no_std` transcendental/elementary functions | Available |
| `Float<Exponent, Significand, Encoding, Repr>` | Nine standard binary formats (`aliases::{f16, f128}`, root `bf16`, `f80`, `f8e4m3`, `f8e5m2`, `f6e2m3`, `f6e3m2`, `f4e2m1`): bits, classes, order, arithmetic and square roots in every rounding mode, with `maths` the functions of IEEE 754 from `exp` to `atanh`, exact remainders, conversions with every float and integer that round once, text in both directions, the shortest or at a precision, and the mathematical constants | Available |
| `Atomic<T>`, `AtomicUint`, `AtomicInt`, `AtomicDecimal`, `AtomicFloat`, `AtomicBits` | Atomic integers of 1 to 64 bits (`AtomicU1`–`AtomicU63`, `AtomicI1`–`AtomicI63`), to 128 bits with `portable-atomic` (`AtomicU65`–`AtomicU127`, `AtomicI65`–`AtomicI127`), atomic decimals, sets of flags, and atomic floats (`AtomicF16`, `AtomicBf16`, `AtomicF32`, `AtomicF64`, `AtomicF80`, `AtomicF128`, `AtomicF8E4M3`, `AtomicF8E5M2`, `AtomicF6E2M3`, `AtomicF6E3M2`, `AtomicF4E2M1`) over native storages | Available |

---

## Installation

```sh
cargo add karat
```

karat needs Rust 1.100 or later. A new minor version can raise `rust-version`, a patch release
does not.

For `no_std` without allocation:

```toml
[dependencies]
karat = { version = "0.1", default-features = false }
```

For `no_std` with heap storages and `Vec`/`String` helpers (`alloc`), plus `serde`:

```toml
[dependencies]
karat = { version = "0.1", default-features = false, features = ["alloc", "serde"] }
```

---

## Quick Start

### Exact Fixed-Point Decimals & Compile-Time Literals

```rust
use karat::{
  Decimal, ParseError, Scaled, dec,
  typenum::{U8, U10, U12},
};

type Price = Decimal<U10, U8>;    // 18 digits, stored in `i64`
type Quantity = Decimal<U12, U8>; // 20 digits, stored in `i128`

fn main() -> Result<(), ParseError> {
  const TICK: Price = dec!(0.01);

  let mut price: Price = "64250.5".parse()?;
  let quantity: Quantity = "0.0015".parse()?;

  // Product type `Decimal<U22, U16>` is computed at compile time — nothing is rounded.
  let notional = price.widening_mul(&quantity);
  assert_eq!(notional.to_string(), "96.37575");

  // Checked against the decimal range, not only the backing integer range.
  assert_eq!(Price::MAX.checked_add(&price), None);

  price += TICK;
  assert_eq!(price, dec!(64_250.51));

  // `Scaled<D>` preserves input trailing zeros while comparing strictly by value.
  let quoted: Scaled<Price> = dec!(64_250.50000);
  assert_eq!(quoted.to_string(), "64250.50000");
  assert_eq!(quoted.scale(), 5);
  assert_eq!(quoted, "64250.5".parse()?);

  Ok(())
}
```

### Wide Token Balances & Arbitrary-Width Integers

```rust
use karat::{
  Decimal, NonZeroOf, NonZeroUint, ParseError,
  typenum::{U7, U18, U60},
  u7, u320,
};

// Holds any uint256 balance with 18 fractional digits (78 digits total -> `u320`).
type TokenAmount = Decimal<U60, U18, u320>;

fn main() -> Result<(), ParseError> {
  // Raw amount 1.5 * 10^18 from four little-endian u64 limbs of a uint256.
  let raw = u320::from_limbs([1_500_000_000_000_000_000, 0, 0, 0, 0]);
  let amount = TokenAmount::from_repr(raw).unwrap();
  assert_eq!(amount.to_string(), "1.5");
  assert_eq!("1500000000000000000e-18".parse::<TokenAmount>()?, amount);

  // Sub-byte widths with panic-free non-zero division and zero-cost `Option` niche.
  const SMALL: u7 = u7::new(100);
  let divisor = NonZeroUint::<U7>::new(u7::new(4)).unwrap();
  assert_eq!(SMALL / divisor, u7::new(25));
  assert_eq!(size_of::<Option<NonZeroOf<u7>>>(), 1);
  assert!(SMALL < 128u8 && SMALL == 100);

  Ok(())
}
```

### Off-Stack Heap Storage (`std` or `alloc`)

```rust
use karat::{
  Decimal, ParseError, Uint, dec,
  traits::FixedInteger,
  typenum::{U18, U60, U320, U4096},
  u320,
};

type Amount = Decimal<U60, U18, u320>;
type BoxedAmount = Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>;
type BoxedU4096 = Uint<U4096, Box<[u64; 64]>>;

fn main() -> Result<(), ParseError> {
  let mut total = BoxedAmount::from_inline(dec!(1.5));
  let fee: BoxedAmount = "0.25".parse()?;
  total += &fee; // reuses `total`'s allocation
  let sum = &total + &fee; // allocates a new value
  assert_eq!(sum.to_inline(), dec!(2 as Amount));
  assert_eq!(size_of::<BoxedAmount>(), size_of::<usize>());

  let (a, b) = (BoxedU4096::from(3u64), BoxedU4096::from(5u64));
  let mut acc = BoxedU4096::zero();
  acc += &a; // in place
  let product = &a * &b;
  assert_eq!(acc.to_string(), "3");
  assert_eq!(product.to_string(), "15");

  Ok(())
}
```

---

## Decimal & Scaled

### Which Decimal?

Choose the decimal family by where the scale lives:

- **`Decimal<Integral, Fraction, Repr>`:** the unit `10^-Fraction` is fixed in the type; formatting
  depends only on value and drops trailing zeros.
- **`Scaled<D>`:** computes at a fixed `Decimal` unit while carrying a `u16` minimum display scale
  so parsed trailing zeros round-trip verbatim.
- **`DynamicDecimal<Digits, Repr>` / `GrowableDecimal<D>`:** fixes the coefficient digit capacity at
  compile time and carries a signed `i32` scale with each value at run time; arithmetic keeps its
  promised scale or fails rather than silently rounding or stripping zeros.

```rust
use karat::{
  Decimal, GrowableDecimal, Scaled,
  aliases::D18,
  typenum::{U2, U4, U10},
};

fn main() -> Result<(), Box<dyn core::error::Error>> {
  // Fixed `Decimal`: unit `10^-2` is in the type; `"1.50"` formats as `"1.5"`.
  let fixed: Decimal<U10, U2> = "1.50".parse()?;
  assert_eq!(fixed.to_string(), "1.5");

  // `Scaled`: keeps a fixed `Decimal` unit and preserves parsed trailing zeros on display.
  let scaled: Scaled<Decimal<U10, U4>> = "1.500".parse()?;
  assert_eq!(scaled.to_string(), "1.500");
  assert_eq!(scaled, "1.5".parse()?);

  // `DynamicDecimal`: signed `i32` scale travels with each value; exact division keeps scale.
  let dynamic = D18::parse("1.50")?;
  assert_eq!(dynamic.into_parts(), (150, 2));
  assert_eq!(dynamic.div_exact(&D18::parse("2")?)?.to_string(), "0.75");

  // `GrowableDecimal` grows its heap buffer on demand up to `1_048_576` digits.
  let wide = <GrowableDecimal>::parse("1.25")?.try_pow(20)?;
  assert_eq!(wide.scale(), 40);

  Ok(())
}
```

### Value Model & Storage Capacities

`Decimal<Integral, Fraction, Repr>` represents `c / 10^Fraction`, where the coefficient `c` is
stored in `Repr` with `|c| <= 10^(Integral + Fraction) - 1` (matching SQL
`NUMERIC(Integral + Fraction, Fraction)`). There is no `NaN`, infinity, or negative zero.

When `Repr` is omitted, `karat` selects the smallest signed storage that holds `Integral + Fraction`
digits (up to 307). Wider or unsigned storages can be specified explicitly:

| Storage Width | Signed `Repr` (Max Digits) | Unsigned `Repr` (Max Digits) |
|---|---|---|
| Native (8–128 bit) | `i8` (2), `i16` (4), `i32` (9), `i64` (18), `i128` (38) | `u8` (2), `u16` (4), `u32` (9), `u64` (19), `u128` (38) |
| Wide (192–512 bit) | `i192` (57), `i256` (76), `i320` (96), `i384` (115), `i448` (134), `i512` (153) | `u192` (57), `u256` (77), `u320` (96), `u384` (115), `u448` (134), `u512` (154) |
| Wide (576–1024 bit) | `i576` (173), `i640` (192), `i704` (211), `i768` (230), `i832` (250), `i896` (269), `i960` (288), `i1024` (307) | `u576` (173), `u640` (192), `u704` (211), `u768` (231), `u832` (250), `u896` (269), `u960` (288), `u1024` (308) |

- **Signed storage:** Symmetric `[MIN, MAX]` range with `Neg`.
- **Unsigned storage:** `[0, MAX]` range, no `Neg`, `checked_sub` returns `None` below zero, and
  parsing rejects any negative input (including `-0`) as `ParseErrorKind::Negative`.
- **Layout:** Identical size, alignment, and ABI to `Repr`.

### Arithmetic, Rounding & Conversions

- **Exact operations:** `checked_add`, `checked_sub`, `checked_rem`, `saturating_add`,
  `saturating_sub`, `widening_mul` (widens output type; products of two unsigned operands reach up to
  308 digits, others up to 307), `widen`, and `try_convert` (reports `OutOfRange` or `Inexact`).
- **Operators:** `+`, `-`, `+=`, `-=`, and `Sum` are exact and panic on range overflow in every
  build regardless of `overflow-checks`. `*`, `/`, and `%` are intentionally omitted in favor of
  `widening_mul`, `div_round`, and `checked_rem`.
- **Explicit rounding (`RoundingMode`):** `Up`, `Down`, `Ceiling`, `Floor`, `HalfUp`, `HalfDown`,
  `HalfEven`, and `Up05` (`ROUND_05UP`), used by `round_to`, `quantize`, `div_round`,
  `round_significant`, `round_from_f64`/`f32`, and `shortest_from_f64`/`f32`.
- **Parts & queries:** `as_repr` (borrows the coefficient without copying), `trunc`, `fract`,
  `floor`, `ceil`, `is_integer`, `is_multiple_of`, `order_of_magnitude`, `significant_digits`, and
  `fraction_digits`.
- **Coefficient bytes:** `FixedDecimal::checked_copy_coefficient_le` and
  `checked_from_coefficient_le` move the coefficient over any storage to and from little-endian
  bytes of any length.
- **Parsing & formatting:** `const fn parse`, `FromStr`, and compile-time `dec!(...)` literals
  accept General Decimal Arithmetic strings and Rust `_` separators (`-1.5`, `+.5`, `5.`, `2.5E-3`,
  `1_000`), rejecting `NaN`/infinities as `NotFinite`. `Display` emits shortest exact notation;
  `{:e}`/`{:E}` emit scientific notation; `{:#e}`/`{:#E}` emit engineering notation. Format
  precision zero-pads without rounding.
- **Float interchange:** `to_f64` and `to_f32` round once to nearest-even. `round_from_f64` reads
  exact IEEE 754 binary value; `shortest_from_f64` reads shortest decimal representation (so
  `0.1_f64` reads as `0.1`). The same for every `Float`: `round_from_float`, `shortest_from_float`,
  `to_f128`, and `T::round_from(&decimal, mode)` in any rounding mode.

### `Scaled<D>`

`Scaled<D>` pairs a decimal with a `u16` presentation scale (fraction digits shown in the parsed
text or `dec!` literal). It writes at least `scale` fraction digits while comparing, ordering, and
hashing strictly by numeric value. It implements the full decimal trait hierarchy (`FixedDecimal`,
`ConstFixedDecimal`, `WideningMul`, `WidenTo`, `ConvertTo`, `DivRound`, `DecimalFloat`): sums take
`max(lhs.scale, rhs.scale)`, exact products sum scales (saturating at `65535`), and rounded targets
take the target's `FRACTION`.

### `DynamicDecimal` & `GrowableDecimal`

`DynamicDecimal<Digits, Repr>` stores `coefficient * 10^(-scale)` with a compile-time digit cap
`Digits` and a run-time signed `i32` scale. Fixed storages cover native integers (`i8`–`i128`,
`u8`–`u128`), limb arrays (`[u32; N]`, `[u64; N]` up to 307 signed or 308 explicit unsigned
digits), and heap limb arrays (`Box`, `Rc`, `Arc`, `triomphe::Arc`), with short aliases `D18`,
`D28`, `D38`, `D76`, `D100`, and `D307` in `karat::aliases`. With `std` or `alloc`, `Growable`
(`GrowableDecimal<D = U4096>`) allocates a heap buffer on demand up to `1,048,576` digits
(zero allocates nothing). Generic code uses `traits::VariableScale` and
`traits::ConstVariableScale`; exact `+`, `-`, `*`, `%`, unary `-`, `Sum`, and compound assignments
panic on failure without mutating any operand, while division (`div_exact`, `div_exact_at`,
`div_round`, `div_significant`), `rescale`, `quantize`, and binary-float conversions keep rounding
explicit.

### Generic Trait Layers (Decimals)

Generic code reaches decimals through the traits of the module `karat::traits`.

| Layer | Traits | Scope |
|---|---|---|
| General (`Clone`, no `Copy`) | `FixedDecimal`, `SignedFixedDecimal`, `UnsignedFixedDecimal`, `DecimalOne`, `DecimalAssign` | All storages (inline and heap); provides `zero()`, `min_value()`, `max_value()`, `one()`, arithmetic, and `to_inline`/`from_inline` |
| Const (`Copy` + constants) | `ConstFixedDecimal`, `ConstDecimalOne` | Inline storages only; exposes `ZERO`, `MIN`, `MAX`, `ONE` for generic `const fn` code |
| Cross-type & float | `WideningMul`, `WidenTo`, `ConvertTo`, `DivRound`, `DecimalFloat` | One impl per valid pair; avoids repeating type-level layout bounds |
| Run-time scale | `VariableScale`, `ConstVariableScale`, `DecimalInteger` | All `DynamicDecimal` storages (inline, fixed heap, and `Growable`) |

---

## Integers & Non-Zero

### `Uint<Bits, Repr>` & `Int<Bits, Repr>`

`Uint` (unsigned) and `Int` (two's complement) support any bit width `Bits` in a storage `Repr`
holding at least `Bits` bits:

- **Default storage (`BitWidth`, 0–65536 bits):** `[u64; 0]` for 0 bits (zero-sized), smallest
  native integer for 1–128 bits (`Uint<U7>` = `Uint<U7, u8>`), and `[u64; ceil(Bits / 64)]` for
  129–65536 bits (`Uint<U200>` = `Uint<U200, [u64; 4]>`). Wider widths name an explicit array
  storage.
- **Aliases (`karat::aliases`, re-exported at root):** `u0`–`u1024`, `i0`–`i1024` (excluding native
  widths 8, 16, 32, 64, 128), plus `u2048`, `u4096`, `i2048`, and `i4096`. Non-zero aliases follow
  `NonZeroU1`–`NonZeroU1024`, `NonZeroI1`–`NonZeroI1024`, `NonZeroU2048`, `NonZeroU4096`,
  `NonZeroI2048`, `NonZeroI4096`.
- **Modular arithmetic (`const fn` on inline storages):** `ModularOps` for `Uint` and `Int`
  (`reduce_mod`, `add_mod`, `sub_mod`, `neg_mod`, `mul_mod`, `pow_mod`, `inv_mod`, each with a
  `checked_*` form) takes any modulus but zero, a negative one by its magnitude. Montgomery's
  product and square for `Uint` (`mul_redc`, `square_redc`) take the `inv` that `inv_ring` gives.
  The time of both depends on the values, so neither is for secrets.
- **Chains modulo one odd integer** can share `MontyParams`. Use `ModularOps` for a single sum or
  product. For a chain, use `Monty` to borrow parameters, `ConstMonty` with `monty_modulus!` for
  a named modulus, or `traits::MontyOps` for generic arithmetic. Call `to_uint()` once at the end.
  For odd full-width moduli up to 1024 bits, `pow_mod` runs fixed-array Montgomery windows, and
  `Monty::pow` and `ConstMonty::pow` also take sliding windows above 64-bit exponents. For one
  long power with a wide modulus, prefer `pow_mod`. The crossover depends on the target and
  exponent.
- **Full native integer parity (`const fn` on inline storages):**
  - **Arithmetic:** `checked_*`, `wrapping_*`, `overflowing_*`, `saturating_*`, `strict_*`, and
    `unsafe unchecked_*` forms for add, sub, mul, neg, div, rem, pow; `carrying_add`,
    `borrowing_sub`, `carrying_mul`, `carrying_mul_add`, `widening_mul` (up to 65536-bit product);
    Euclidean/floor/ceil/exact division (`div_euclid`, `rem_euclid`, `div_floor`, `div_ceil`,
    `div_exact`); `isqrt`, `nth_root`, `ilog`, `ilog2`, `ilog10`, `midpoint`, `abs_diff`,
    `next_multiple_of`, `next_power_of_two`. Limb division uses Möller–Granlund invariant
    reciprocals and Hensel exact division. Wide square roots use Zimmermann's divide-and-conquer
    algorithm. Higher roots use Newton refinement from the high bits or a short bit search.
  - **Mixed signs:** `*_add_signed`, `*_sub_signed` & `checked_signed_diff` on `Uint`,
    `*_add_unsigned` & `*_sub_unsigned` on `Int`.
  - **Bitwise & shifts:** `count_ones`, `count_zeros`, `leading_*`, `trailing_*`, `highest_one`,
    `lowest_one`, `isolate_*`, `reverse_bits`, `rotate_left`/`right`, `bit`, `set_bit`, `bit_width`,
    `is_power_of_two`, `cast_signed`/`cast_unsigned`, bounded/unbounded/exact shifts, `const fn`
    `bitand`/`bitor`/`bitxor`/`not`, and operators `!`, `&`, `|`, `^`, `<<`, `>>`.
  - **Bit fields:** `extract_u8`–`extract_i128` into any width up to the source's, checked at
    compile time; `to_bits`, `from_bits` & `try_from_bits` on `Int` over native storages.
  - **Literals:** `n!(0xff)` or `n!(5 as u256)`, checked against `Bits` at compile time.
  - **Text parsing** uses `const fn from_str_radix` (radixes 2–36) and `FromStr` with
    `core::num::ParseIntError`. Integer `Display`, `Debug`, `{:e}` and `{:E}` use divide-and-conquer
    conversion for wide values. `{:b}`, `{:o}`, `{:x}` and `{:X}` read directly from the bits.
    `to_str_radix` requires `std` or `alloc`.
  - `QuantityText` and `FixedHexText` read and write `0x` quantities and fixed-width hex on byte
    slices without `serde`. `QuantityText::from_prefixed` also reads binary, octal and decimal.
    Writers use the caller's buffer. Reads can allocate a heap result, and wide decimal input
    can use temporary space under `WORK_STACK`. `ParseNumberError` gives the rule and byte index.
  - **Bytes & arbitrary-base digits:** `byte`, `word` (64-bit words, zero- or sign-extended without
    index limit), `to_{le,be,ne}_bytes` / `checked_from_*_bytes` (typed arrays up to 8192 bits),
    `from_*_bytes` & `swap_bytes`/`to_be`/`to_le` for `WholeBytes`, slice conversions
    (`checked`/`wrapping`/`overflowing`/`saturating`/`strict_from_*_slice`), `copy_*_bytes_to`,
    `to_*_bytes[_trimmed]_vec` (`std`/`alloc`), and `UnsignedDigits` (`checked_from_radix_{be,le}`,
    `checked_from_base_{be,le}`, `to_base_le`, `to_radix_{be,le}`).
  - **Casts, native interop & floats:** `checked_cast`, `wrapping_cast`, `saturating_cast`,
    `strict_cast`, `unsafe unchecked_cast`, compile-time checked `widen` and `truncate`,
    `From`/`TryFrom` with native integers and `bool`, bidirectional cross-type
    `PartialEq`/`PartialOrd` with all 12 native integers, and `const fn` float conversions
    (`to_f64`/`f32`, `checked`/`saturating`/`strict`/`round`/`exact_from_f64`/`f32`, lossless `From`
    into `f64`/`f32`, the same with an `f128` and, generic, with any `Float`, and `From` into each
    `Float` that holds the width).
- **Wrappers:** `Wrapping<T>` & `Saturating<T>` over these integers, and `FixedBits<Bits, Repr>`, a
  bit array without arithmetic, each with zero-copy views.

> **Note on native integer comparisons:** Because `karat` implements `PartialEq` and `PartialOrd`
> between its integers and all native integer types, expressions whose type was previously inferred
> purely from a native integer comparison (e.g. `n == s.parse().unwrap()`) require an explicit type
> annotation (`n == s.parse::<u64>().unwrap()`).

### `NonZeroUint<Bits, Repr>` & `NonZeroInt<Bits, Repr>`

Non-zero counterparts backed by `core::num::NonZero<N>` for native storages (giving
`Option<NonZeroOf<u7>>` the same size as `u8`), limb arrays, or heap pointers (keeping `Option`
pointer-sized). Supports panic-free `Uint / NonZeroUint` and `Uint % NonZeroUint`, bitwise `|`,
unary `-` on `NonZeroInt`, borrowing the underlying integer via `FixedNonZero::as_integer`, full
native `NonZero` `const fn` methods, `TryFrom`, and checked/widening casts.

### Generic Trait Layers (Integers)

The traits of the integers are in the module `karat::traits`; `Limbs` and `NonZeroOf`, listed with
them, are type aliases at the root.

- **Core:** `FixedInteger`, `IntegerOne`, `IntegerAssign`, `ConstFixedInteger`, `ConstIntegerOne`,
  `UnsignedFixedInteger`, `SignedFixedInteger`, `BitWidth`, `WholeBytes`, `FitsBits`, `FillsRepr`
- **Construction & limbs:** `NativeInteger`, `ArrayInteger`, `FromLimbs`, `ArraySize`, `LimbArray`,
  `Limbs`
- **Operations:** `OverflowingOps`, `CheckedOps`, `WrappingOps`, `SaturatingOps`, `StrictOps`,
  `UncheckedOps`, `IntegerMath`, `UnsignedMath`, `SignedMath`, `ExtendedGcd`, `ModularOps`,
  `IntegerBits`, `UnsignedBits`, `SignedBits`, `IntegerBytes`, `ByteArray`, `FromByteArray`,
  `IntegerByteOrder`, `UnsignedDigits`, `QuantityText`, `FixedHexText`
- **Conversions & Non-Zero:** `CheckedCastFrom`, `BoundedCastFrom`, `WidenFrom`, `TruncateFrom`,
  `IntegerFloat`, `FixedNonZero`, `UnsignedNonZero`, `SignedNonZero`, `NonZeroLimits`,
  `ConstNonZeroLimits`, `IntegerNonZero`, `NonZeroOf`
- **Native integers:** `u8`–`u128` & `i8`–`i128` implement these traits as the full-width `Uint` &
  `Int` do, and their `core::num::NonZero` the non-zero ones.
- **Montgomery form** uses `MontyOps` for both element types and `MontyModulus` for a named modulus.

---

## Storage Model

| Storage | Copy / `const fn` | Layout | Mutation (`+=`, `-=`, etc.) | Requires Feature |
|---|---|---|---|---|
| Native (`u8`–`u128`, `i8`–`i128`) | Yes | Native integer | In place | None |
| Limb array (`[u8/u16/u32/u64/u128; N]`) | Yes | Least significant limb first for integers and decimals, most significant first for `FixedBytes` and `FixedHash` (`[u8; N]` align 1, `[u128; N]` 128-bit ABI) | In place | None |
| `Box<[L; N]>` | No (trait layer) | Pointer-sized (`usize`) | In place for integer, `FixedBytes` and `FixedHash` compound assignments and owned boxes; decimal operators reuse an owned box | `std` or `alloc` |
| `Rc<[L; N]>` / `Arc<[L; N]>` | No (trait layer) | Pointer-sized (`Arc` is `Send + Sync`) | Read-only (allocates result) | `std` or `alloc` |
| `triomphe::Arc<[L; N]>` | No (trait layer) | Pointer-sized, no weak count (`Send + Sync`) | Read-only (allocates result) | `triomphe` (+ atomic ptrs) |
| `Growable` (`GrowableDecimal<D>`) | No (trait layer) | Heap buffer (`0` allocates nothing; up to 1,048,576 digits) | Owned operators and compound assignments reuse a buffer that is long enough | `std` or `alloc` |

Heap storages keep stored values off the stack. A method or an operator of integers or of decimals
of a fixed width that fails builds no result: where a sum, product, or power is known not to fit
before calculation, nothing is allocated at all, while an operation refused only after a calculation
(a next multiple, an exact division, a least common multiple, an inverse, or a product or power at
the border) can take working space from the heap for the length of the call.
The boxed result builder can stage one array of up to
`min(512, WORK_STACK)` bytes inline, including padding, and fills larger boxes directly in their
allocation. The heap storage docs list the operations that use this builder for
[integers][integer-heap] and for [`FixedBytes` and `FixedHash`][bytes-heap]. Division fills just
the requested quotient or remainder. A carrying product or paired division can stage at most one
result. Heap `gcd`, `extended_gcd`, modular (`add_mod`, `sub_mod`, `neg_mod`, `mul_mod`, `pow_mod`,
`inv_mod`) and Montgomery (`inv_ring`, `mul_redc`, `square_redc`) operations write their results
directly in place and read signed operands without full-width stack copies. Above
`min(512, WORK_STACK)` bytes, checked, strict and borrowed `+`, `-`, `*`, `-x` and `pow`, exact
division, the next multiple, `checked_lcm`, `inv_mod`, negative-exponent `pow_mod` and integer
parsers decide before allocating or compute inside working space, and fallible byte fills guard an
unpublished owner or buffer. Integer, `FixedBytes`, `FixedHash`, and `DynamicDecimal` operators
that keep an owned box, and compound assignments, change the box in place, and a panic leaves the
target unchanged. `Sum` and `Product` folds keep one accumulator across all items (reusing the
first owned box in place), and products share at most one working-space block across all items. A
widening product returns the inline integer of the combined width. Other results can cross the
stack by value, such as fallible byte readers and fixed `Decimal` operators. `Monty` and
`ConstMonty` compute on inline limbs and allocate a fresh boxed residue for a boxed result, even
when an operator takes an owned operand.

Multiplication, division, remainder, exponentiation, integer roots, `ilog10`, `ilog`, decimal
formatting, collected digits, the GCD family, and modular and Montgomery arithmetic move working
space larger than `WORK_STACK` onto the heap when `std` or `alloc` is enabled, in one block freed
before return. The default is 1024 bytes on `target_os = "none"` or `"espidf"` and 65,536 bytes
elsewhere, overridable via `--cfg karat_work_stack="..."`. The `small-stack` feature extends
the same limit to inline array integers' operators and trait methods.

For a one-limb base other than ten in storage up to 1024 bits, `ilog` and `checked_ilog` keep their
two arrays on the stack at every limit, using at most 256 bytes together.

`to_base_le` returns an independent iterator. For a nonzero heap integer it makes one private
allocation, wiped on drop with `zeroize`. Iteration itself never allocates. `to_base_be` reserves
one vector for a nonempty result.

Integer readers make at most two passes over a text or digit slice and consume a base iterator once.
The storage width bounds their working space, including on a failed read. Wide readers follow
`WORK_STACK` with at most one temporary block. Inline `const fn` parsers and `n!` use the stack.

The figures in this section describe this release. What karat keeps to in later ones is listed in
the [Working space](https://docs.rs/karat/latest/karat/#working-space) section of the crate docs.

---

## Serde & Testing

### `serde` Feature

Implemented against `serde_core`, whose traits `serde` re-exports. The feature enables no features
of other crates. Integer text and byte helpers follow `WORK_STACK`. A borrowed byte string needs no
temporary buffer.

- **`Decimal`, `Scaled` & `DynamicDecimal`:** Always serialized as strings and deserialized
  strictly from strings (never binary floats) in both human-readable and binary formats.
- **Integers & `NonZero`:** Up to 128 bits as native integers; above 128 bits as decimal strings.
  Error messages never echo rejected input payloads.
- **`karat::serde` field helpers**
  (`#[serde(with = "karat::serde::<helper>::{required,optional}")]`):
  - `decimal` — decimal string at every width (including native integers)
  - `quantity` — Ethereum JSON-RPC `QUANTITY` (`0x`-prefixed minimal lowercase hex)
    for unsigned integers
  - `fixed_hex` — `0x`-prefixed fixed-width hex (2 digits per byte, two's complement for `Int`)
  - `typed` — strict default representation by type across every format
  - `be_bytes` / `le_bytes` — fixed big-endian or little-endian bytes up to 8192 bits
  - `ruint` — wire-compatible with `ruint` 1.21 (hex in human-readable formats,
    big-endian bytes in binary formats)

### Fuzzing & Property Testing

The `arbitrary`, `proptest` (including `karat::proptest::{DecimalStrategy, DecimalValueTree,
ScaledStrategy, ScaledValueTree, DynamicDecimalStrategy, DynamicDecimalValueTree, RoundedStrategy,
RoundedValueTree, UintStrategy, UintValueTree, IntStrategy, IntValueTree, FixedBitsStrategy,
FixedBitsValueTree, FixedBytesStrategy, FixedBytesValueTree, FixedHashStrategy,
FixedHashValueTree, FloatStrategy, FloatValueTree}`), and `quickcheck` features share generators
across `Decimal`, `Scaled`, `DynamicDecimal` (including `GrowableDecimal`), `Rounded`,
`RoundingMode`, `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`,
`FixedHash`, `Wrapping<T>`, `Saturating<T>`, and `Float`. Decimals use a magnitude-balanced
generator (1/8 edge values including rounding ties `5 * 10^k` and `15 * 10^k`, uniform digit-length
sampling, and decimal-truncation shrinking; `GrowableDecimal` caps drawn digits at 100, or 1000 one
time in eight, and `DynamicDecimal` draws bounded scales rather than `i32` extremes). Integers draw
1/8 edge values (`0`, `1`, `MAX`, `MIN`, `-1`, `2^k`, `2^k ± 1` with limb-border exponents), 1/8
word-patterned values above 64 bits, and uniform bit-length values otherwise, shrinking by
`quickcheck` halving or `proptest` binary search. `FixedBits`, `FixedBytes`, and `FixedHash` share
a structured boundary/uniform generator shrinking trailing bytes and bits toward zero, while a
`Float` is an edge value of its format one time in eight and uniform bits otherwise, shrinking
toward zero, few significant bits, and one.

---

## Features

| Feature | Default | Description |
|---|---|---|
| `std` | Yes | Links `std`, provides heap storages and `Vec`/`String` helpers, and turns on the `std` of `thiserror` and of each enabled dependency that has one, except `serde_core` |
| `alloc` | No | Enables heap storages and `Vec`/`String` helpers in `no_std` builds and forwards `alloc` to `bs58`, `bytemuck` (`extern_crate_alloc`), `rand`, `rkyv`, `zerocopy` and `zeroize` when enabled |
| `small-stack` | No | Moves working space above `WORK_STACK` for inline integers' operators and trait methods onto the heap when `std` or `alloc` is enabled |
| `serde` | No | `Serialize` and `Deserialize` via `serde_core` plus `karat::serde` helpers; turns on no tier or dependency features |
| `triomphe` | No | Enables `triomphe::Arc<[L; N]>` read-only heap storage on targets with atomic pointers (no-op elsewhere) |
| `portable-atomic` | No | `Atomic` of 65 to 128 bits, and of the widths that core lacks on a target, through `portable-atomic` |
| `arbitrary` | No | `arbitrary::Arbitrary` for `Decimal`, `Scaled`, `DynamicDecimal` (including `GrowableDecimal`), `Rounded`, `Float`, `RoundingMode`, `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`, `FixedHash`, `Wrapping<T>` and `Saturating<T>` (requires a `std` target) |
| `proptest` | No | `proptest::arbitrary::Arbitrary` and `karat::proptest` strategies for `Decimal`, `Scaled`, `DynamicDecimal` (including `GrowableDecimal`), `Rounded`, `Float`, `RoundingMode`, `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`, `FixedHash`, `Wrapping<T>` and `Saturating<T>` (uses `proptest/std`) |
| `quickcheck` | No | `quickcheck::Arbitrary` for `Decimal`, `Scaled`, `DynamicDecimal` (including `GrowableDecimal`), `Rounded`, `Float`, `RoundingMode`, `Uint`, `Int`, `NonZeroUint`, `NonZeroInt`, `FixedBits`, `FixedBytes`, `FixedHash`, `Wrapping<T>` and `Saturating<T>` |
| `maths` | No | Roots, powers, exponentials, logarithms and trigonometric functions of `Decimal`, `Scaled` and `Rounded`, and of `Float`, `f32` and `f64` these with their inverses and the hyperbolic functions, each rounded once from the exact result, in `no_std` without a dependency |
| `num-traits` | No | The traits of `num-traits` 0.2 for the integers, their `Wrapping` and `Saturating` wrappers, the decimals (including `DynamicDecimal` exact ops and `One`), and the floats; turns on no tier |
| `rand` | No | Uniform sampling with `rand` 0.10: over every value of an integer or a fixed decimal and over ranges of them (plus ranges of `DynamicDecimal` and `GrowableDecimal`, without `StandardUniform`), without a bias, and of floats from 0 to 1 and over ranges; turns on no tier |
| `eip55` | No | EIP-55 mixed-case checksum encoding and strict or lenient parsing of the 160-bit `FixedHash` |
| `bs58` | No | Base58 encoding and exact-width parsing of `FixedBytes` and `FixedHash`, without the version and checksum of Base58Check |
| `borsh` | No | `BorshSerialize` and `BorshDeserialize` of `borsh` 1 in fixed-size encodings (including fixed-width `DynamicDecimal`) plus canonical variable-length `GrowableDecimal`, in `no_std` with `alloc` |
| `rkyv` | No | Fixed-width archives (`ArchivedValue`, including fixed-width `DynamicDecimal`; `GrowableDecimal` is omitted) in `no_std`. After structural validation, use `checked()` to validate and borrow a value or `try_to_native()` to validate and copy it |
| `alloy-rlp` | No | Canonical Ethereum unsigned scalars and fixed byte strings, bits and hashes, in `no_std` with `alloc` on targets with atomic pointers (no-op elsewhere) |
| `subtle` | No | Equality for integers, bytes, bits and hashes without allocation. `Uint` also supports ordering. Selection requires `Copy` and excludes signed integers. Arithmetic, parsing and formatting remain variable-time |
| `num-bigint` | No | Exact integer conversions with `BigUint` and `BigInt` 0.5, in `no_std` with `alloc` |
| `parity-scale-codec` | No | Fixed-width SCALE with the same bytes as Borsh, plus variable-length `GrowableDecimal` without `MaxEncodedLen` (encoded as `(bool, Vec<u8>, i32)` with a `Compact<u32>` length), excluding floats, in `no_std` with `alloc` |
| `ndarray` | No | Scalar right operands for array operators (including `DynamicDecimal` and `GrowableDecimal`), in `no_std` with `alloc` on targets with atomic pointers (no-op elsewhere). Enable `num-traits` too for `sum` and `dot` |
| `defmt` | No | `defmt::Format` on bare metal (`target_os = "none"`, no-op elsewhere). Integers through 128 bits use native formats. Wider integers, decimals (including `DynamicDecimal` and `GrowableDecimal`), floats, bits, bytes, hashes, modes and errors send their `Display` text |
| `pyo3` | No | Exact Python conversions for integers, decimals, bytes, hashes and floats. Links `std`. The extension chooses its ABI |
| `schemars` | No | `JsonSchema` of `schemars` 1 for the forms that `serde` writes (including `DynamicDecimal` and `GrowableDecimal`), in `no_std` with `alloc` on targets with atomic pointers (no-op elsewhere) |
| `postgres-types` | No | PostgreSQL through `postgres` and `tokio-postgres`: decimals (including `DynamicDecimal` and `GrowableDecimal`) as `NUMERIC`, integers, floats of at most 16 bits, bytes, hashes, and the forms of `karat::db`; turns on no tier (requires a `std` target) |
| `sqlx` | No | What is the same in every driver of `sqlx` 0.9: bytes, hashes, bits, and the forms of `karat::db` as bytes and as text; turns on no tier (requires a `std` target) |
| `sqlx-postgres` | No | `sqlx`, and PostgreSQL through it: decimals as `NUMERIC`, integers, floats of at most 16 bits, and the coefficients of `karat::db` |
| `sqlx-mysql` | No | `sqlx`, and MySQL and MariaDB through it: decimals as `DECIMAL`, integers, floats of at most 16 bits, and the coefficients of `karat::db`; turns on the feature `bigdecimal` of `sqlx-mysql` |
| `sqlx-sqlite` | No | `sqlx`, and SQLite through it, with the SQLite that `sqlx` brings along: integers to 64 bits, floats of at most 16 bits, and decimals in the three forms of `karat::db` |
| `sqlx-any` | No | `sqlx`, and what every server has through its driver `Any` |
| `diesel` | No | The types that a value has in a schema of `diesel` 2; one of the next features writes and reads them; turns on no tier |
| `diesel-postgres` | No | `diesel`, and PostgreSQL through it: decimals as `Numeric`, integers, bytes, hashes, arrays, and the forms of `karat::db` (requires a `std` target) |
| `diesel-mysql` | No | `diesel`, and MySQL through it: decimals of at most 65 digits as `Numeric`, every integer type of the server, bytes, hashes, and the forms of `karat::db` (requires a `std` target) |
| `diesel-mariadb` | No | The same for MariaDB, which has a backend of its own in `diesel` |
| `diesel-sqlite` | No | `diesel`, and SQLite through it: integers to 64 bits, bytes, hashes, and decimals in the three forms of `karat::db`; links the library of SQLite (requires a `std` target) |
| `zeroize` | No | `Zeroize` of `zeroize` 1 for mutable inline, `Box`, and `Growable` storages (and `karat::db` wrappers), except non-zero integers, `MontyParams`, and `RoundingMode`, plus zeroing of internal heap working space before freeing |
| `bytemuck` | No | The traits of `bytemuck` 1 for the inline storages: slices of values as slices of bytes and back, without a copy; turns on no tier |
| `zerocopy` | No | `IntoBytes`, `Immutable`, `KnownLayout` and `Unaligned` of `zerocopy` 0.8 for inline storages (`Immutable` and `KnownLayout` only for `DynamicDecimal` and `Scaled`, which may have padding); turns on no tier |
| `alloy-primitives` | No | Lossless `From` conversions both ways between `Uint`, `Int`, `FixedBits`, `FixedBytes`, `FixedHash` and the `alloy-primitives` 1 types of the same width, in `no_std` with `alloc` on targets with atomic pointers (no-op elsewhere) |
| `async-graphql` | No | GraphQL scalars of `async-graphql` 7, with names that do not collide, for the integers, decimals, bits, byte arrays and hashes in `Send + Sync` storages, on hosted targets |
| `wasm` | No | Exact conversions through `traits::WasmValue` on `wasm32-unknown-unknown`. Integers use JavaScript bigints and prices use strings. The bindings link `alloc` without enabling a karat heap tier. |
| `rust-decimal` | No | Exact borrowed `TryFrom` conversions between `DynamicDecimal` and `rust_decimal::Decimal` 1 without rounding, normalizing, or temporary allocation; turns on no tier |
| `bigdecimal` | No | Exact borrowed `TryFrom` conversions between `DynamicDecimal` and `bigdecimal::BigDecimal` 0.4 without rounding, normalizing, or heap scratch on fixed storages; turns on no tier |

`std` and `alloc` are independent tiers — neither enables the other, `small-stack` changes nothing
without `std` or `alloc`, and no optional dependency feature enables `std` or `alloc`.

Of the optional decimal features, `DynamicDecimal` intentionally omits `maths`, and `sqlx-sqlite`,
`diesel-sqlite`, and `sqlx-any` (SQLite has no decimal type; store `to_string()` and read back with
`parse`), `StandardUniform` of `rand` (use ranges with `SampleUniform` instead), and `Zero`, `Num`,
and `Bounded` of `num-traits`. `GrowableDecimal` additionally omits the fixed-layout traits `rkyv`,
`bytemuck`, and `zerocopy`.

The stack that the main operations take at each width, measured on CI on bare-metal targets and
x86-64, is in the [Stack](https://docs.rs/karat/latest/karat/#stack) section of the crate docs.

---

## License

`karat` is dual-licensed under the MIT License or the Apache License (Version 2.0), at your option.

See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT) for details.

Copyright (c) 2026 SlateTrade Authors.

[github-badge]: https://img.shields.io/badge/github-slatetrade%2Fkarat-1E3A5F?style=flat-square&logo=github&logoColor=38BDF8&labelColor=0E1520
[crates-badge]: https://img.shields.io/crates/v/karat?style=flat-square&logo=rust&logoColor=38BDF8&label=crates.io&labelColor=0E1520&color=0EA5E9
[docs-badge]: https://img.shields.io/docsrs/karat?style=flat-square&logo=docsdotrs&logoColor=38BDF8&label=docs.rs&labelColor=0E1520&color=0284C7
[ci-badge]: https://img.shields.io/github/actions/workflow/status/slatetrade/karat/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=38BDF8&label=ci&labelColor=0E1520
[codecov-badge]: https://img.shields.io/codecov/c/github/slatetrade/karat?style=flat-square&logo=codecov&logoColor=2DD4BF&label=coverage&labelColor=0E1520
[license-badge]: https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-2E425B?style=flat-square&labelColor=0E1520

[github-url]: https://github.com/slatetrade/karat
[crates-url]: https://crates.io/crates/karat
[docs-url]: https://docs.rs/karat
[integer-heap]: https://docs.rs/karat/latest/karat/struct.Uint.html#heap-storages
[bytes-heap]: https://docs.rs/karat/latest/karat/struct.FixedBytes.html#heap-storages
[ci-url]: https://github.com/slatetrade/karat/actions/workflows/ci.yml
[codecov-url]: https://app.codecov.io/gh/slatetrade/karat
