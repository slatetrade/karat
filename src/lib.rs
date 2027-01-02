//! Exact decimal, fixed-width integer, binary floating-point, and fixed-width byte primitives for
//! Rust.
//!
//! Three decimal types cover different scale models:
//!
//! - [`Decimal<Integral, Fraction, Repr>`](Decimal) is a fixed-point decimal whose unit
//!   `10^-Fraction` is fixed in the type; text depends only on value.
//! - [`Scaled<D>`](Scaled) pairs a fixed [`Decimal`] with a minimum displayed scale for text that
//!   must preserve trailing fraction zeros.
//! - [`DynamicDecimal<Digits, Repr>`](DynamicDecimal) fixes coefficient digit capacity `Digits` at
//!   compile time and carries a signed `i32` scale with each value at run time (with aliases in
//!   [`aliases`], generic trait [`traits::VariableScale`], and heap-backed `Growable` /
//!   `GrowableDecimal` storage up to 1,048,576 digits under `std` or `alloc`).
//!
//! # Fixed-point decimals
//!
//! [`Decimal<Integral, Fraction, Repr>`](Decimal) stores the value `c / 10^Fraction` as an integer
//! coefficient `c` of type `Repr`, with `|c| <= 10^(Integral + Fraction) - 1`. The digit counts are
//! [`typenum`] numbers, so capacity is checked during type checking: a type holds up to 307 digits,
//! or 308 in an explicit `u1024`, and no value can be created for a type with more digits or with a
//! `Repr` that cannot hold its digits. `Repr` defaults to the smallest signed integer that holds
//! the digits; an unsigned `Repr`, such as `u64` for up to 19 digits, gives a type whose values are
//! never negative.
//!
//! ```
//! use karat::{
//!   Decimal,
//!   typenum::{U8, U10, U12},
//! };
//!
//! type Price = Decimal<U10, U8>; // 18 digits, stored in an `i64`
//! type Quantity = Decimal<U12, U8>; // 20 digits, stored in an `i128`
//!
//! let price: Price = "64250.5".parse()?;
//! let quantity: Quantity = "0.0015".parse()?;
//!
//! // The product type, `Decimal<U22, U16>`, is computed by the compiler; nothing is rounded.
//! let notional = price.widening_mul(&quantity);
//! assert_eq!(notional.to_string(), "96.37575");
//!
//! // Sums are checked against the decimal range, not only the storage range.
//! assert_eq!(Price::MAX.checked_add(&price), None);
//! # Ok::<(), karat::ParseError>(())
//! ```
//!
//! Every operation is exact: it returns the exact result or reports failure, and nothing rounds,
//! truncates, saturates or wraps unless asked to. The operators `+`, `-`, `+=` and `-=` between two
//! values of one type, and `Sum`, are exact too: where [`checked_add`](Decimal::checked_add) and
//! [`checked_sub`](Decimal::checked_sub) return `None`, for a result outside the range of the type,
//! they panic, in every build, and [`saturating_add`](Decimal::saturating_add) and
//! [`saturating_sub`](Decimal::saturating_sub) return the limit that the result passes. Rounding
//! is asked for by name: [`trunc`](Decimal::trunc), [`floor`](Decimal::floor) and
//! [`ceil`](Decimal::ceil) round to an integer in their own direction, [`to_f64`](Decimal::to_f64)
//! and [`to_f32`](Decimal::to_f32) round to the nearest float, and the other roundings take an
//! explicit [`RoundingMode`]: [`round_to`](Decimal::round_to) converts to fewer fraction digits,
//! [`quantize`](Decimal::quantize) rounds to a multiple of a step,
//! [`div_round`](Decimal::div_round) divides into any decimal type and
//! [`round_significant`](Decimal::round_significant) rounds to a number of significant digits,
//! while [`is_multiple_of`](Decimal::is_multiple_of) checks a value against a step without rounding
//! it. A value also gives its parts, such as [`fract`](Decimal::fract) and
//! [`is_integer`](Decimal::is_integer), and its digits, such as
//! [`significant_digits`](Decimal::significant_digits). Parsing accepts decimal and exponent
//! notation with `_` separators, including every form that `f64` parses, and rejects infinity, NaN,
//! a negative number for an unsigned storage and digits that do not fit; formatting writes the
//! shortest exact text, and engineering notation under `{:#e}`. [`dec!`] writes a value in the
//! source as a literal, which `parse` reads when the crate is compiled, so a literal that the type
//! does not hold fails to compile. See [`Decimal`] for the details.
//!
//! Every fixed decimal type ([`Decimal`] and [`Scaled`]) has the constants `INTEGRAL`, `FRACTION`
//! and `DIGITS`, its digit counts, and every fixed decimal over an inline storage has `SIGNED`,
//! whether its storage is signed. (A [`DynamicDecimal`] carries its scale at run time instead, so
//! it exposes `DIGITS` and `SIGNED` through [`traits::VariableScale`] and
//! [`traits::ConstVariableScale`], not `INTEGRAL` or `FRACTION`.) Generic code reaches the fixed
//! decimal constants and methods through traits of [`traits`] in two layers, the general one for
//! every storage and the const one for every inline storage. The general layer, [`FixedDecimal`],
//! with the digit counts, the queries, the arithmetic, the operators `+` and `-` on values, `Sum`
//! and the functions `zero`, `max_value` and `min_value`, [`SignedFixedDecimal`] and
//! [`UnsignedFixedDecimal`], for each sign, and [`DecimalOne`], with `one`, requires `Clone` but
//! not `Copy`; over an inline storage, its functions return the inherent constants `ZERO`, `MAX`,
//! `MIN` and `ONE`. The const layer, [`ConstFixedDecimal`] and [`ConstDecimalOne`], adds `Copy`,
//! the assignments `+=` and `-=` of [`DecimalAssign`] and these constants, which a generic
//! `const fn` can read.
//! [`WideningMul`], [`WidenTo`], [`ConvertTo`] and [`DivRound`] have the methods between fixed decimal
//! types, and [`DecimalFloat`] the conversions with `f64`, `f32` and every [`Float`] — the exact
//! binary value rounded in any [`RoundingMode`], the shortest text that identifies the float in
//! its own format, and [`FloatSource`] into any float. Code generic over the storage adds
//! the bound `Decimal<I, F, R>: FixedDecimal`. The trait methods are not `const`, so constant
//! contexts call the inherent `const fn`s.
//!
//! # The scale of a text
//!
//! Choosing between the three decimal types depends on where the unit lives:
//!
//! - `Decimal<U8, U2>`: the coefficient's unit is always `0.01`, fixed in the type; `0.00100000`
//!   reads into a matching fixed decimal as `0.001` and writes back as `0.001`.
//! - [`Scaled<D>`](Scaled): keeps a fixed [`Decimal`] unit alongside a minimum displayed scale, the
//!   number of fraction digits that the text showed, for code that must write trailing zeros back
//!   while still computing at `D`'s fixed unit.
//! - [`DynamicDecimal<U18>`](DynamicDecimal): the coefficient's unit `10^(-scale)` travels with
//!   each value as a signed `i32` scale. Arithmetic keeps the promised scale or fails rather than
//!   silently stripping trailing zeros or rounding.
//!
//! [`Scaled<D>`](Scaled) reads the grammar of [`parse`](Decimal::parse), writes at least as many
//! fraction digits as its scale, and compares, orders and hashes by value only. Every fixed
//! decimal trait is implemented for it over any decimal, so generic code takes a `Scaled` and a
//! bare decimal alike: a sum takes the larger scale, an exact product the sum of the scales, and a
//! value rounded into another type or a quotient the fraction digits of its target type. Code
//! generic over the decimal `D` adds the bound `Scaled<D>: FixedDecimal`.
//!
//! ```
//! use karat::{
//!   Decimal, Scaled,
//!   traits::FixedDecimal,
//!   typenum::{U8, U10},
//! };
//!
//! type Price = Scaled<Decimal<U10, U8>>;
//!
//! let price: Price = "64250.50000".parse()?;
//! assert_eq!(price.to_string(), "64250.50000");
//! assert_eq!(price.scale(), 5);
//!
//! // The scale is presentation only, and a sum takes the larger one.
//! assert_eq!(price, "64250.5".parse()?);
//! let tick: Price = "0.10".parse()?;
//! assert_eq!(price.checked_add(&tick).unwrap().to_string(), "64250.60000");
//! # Ok::<(), karat::ParseError>(())
//! ```
//!
//! # Run-time-scaled decimals
//!
//! [`DynamicDecimal<Digits, Repr>`](DynamicDecimal) represents `coefficient * 10^(-scale)` with a
//! compile-time coefficient digit limit `Digits` (`1..=307` signed, or `308` with explicit
//! unsigned 1024-bit storage on fixed storages; up to `1,048,576` digits with the
//! heap-backed `Growable` storage and `GrowableDecimal<D = U4096>` alias under `std` or `alloc`,
//! where zero allocates nothing) and a run-time `i32` scale. Common signed fixed capacities have
//! aliases in [`aliases`] (`D18`, `D28`, `D38`, `D76`, `D100`, `D307`), kept out of the crate
//! root; generic code operates over every validated inline, fixed heap, and growable storage via
//! [`traits::VariableScale`] and [`traits::ConstVariableScale`]. Operators `+`, `-`, `*`, `%`,
//! unary `-`, `Sum`, and their compound assignments are exact and panic in every build on failure
//! before mutating any operand; division (`/` and `/=`) is omitted so callers request exact
//! division (`div_exact`, `div_exact_at`) or explicit rounding (`div_round`, `div_significant`,
//! `quantize`, `rescale`). See [`DynamicDecimal`] for the full scale, parsing, formatting, float,
//! and error contracts.
//!
//! Prices in the same currency with mixed decimal places, summed at the finest input scale and
//! quantized explicitly onto a tick:
//!
//! ```
//! use karat::{DynamicDecimalError, RoundingMode::HalfEven, aliases::D28};
//!
//! fn basket(
//!   quotes: &[&str; 3],
//!   tick: &str,
//! ) -> Result<(Option<D28>, D28, D28), DynamicDecimalError> {
//!   let step = D28::parse(tick)?;
//!   let prices = [
//!     D28::parse(quotes[0])?,
//!     D28::parse(quotes[1])?,
//!     D28::parse(quotes[2])?,
//!   ];
//!   let best = prices.iter().copied().min();
//!   let total = D28::try_sum(&prices)?;
//!   let rounded = total.quantize(&step, HalfEven)?;
//!   Ok((best, total, rounded))
//! }
//!
//! let (best, total, rounded) = basket(&["101.2", "101.25", "101.2050"], "0.05")?;
//! assert_eq!(best, Some(D28::parse("101.20")?));
//! assert_eq!(total.scale(), 4);
//! assert_eq!(total.to_string(), "303.6550");
//! assert_eq!(rounded.scale(), 2);
//! assert_eq!(rounded.to_string(), "303.65");
//! # Ok::<(), DynamicDecimalError>(())
//! ```
//!
//! Unsigned token amounts whose decimal places arrive with account metadata (use
//! `DynamicDecimal<U78, u320>` to cover every `uint256` balance):
//!
//! ```
//! use karat::{DynamicDecimal, DynamicDecimalError, typenum::U38};
//!
//! type Amount = DynamicDecimal<U38, u128>;
//!
//! fn balance(raw: u64, decimals: u8) -> Result<Amount, DynamicDecimalError> {
//!   Amount::from_parts(u128::from(raw), i32::from(decimals))
//! }
//!
//! for (raw, decimals, expected) in [
//!   (1_250_000_u64, 6_u8, "1.250000"),
//!   (12_u64, 8_u8, "0.00000012"),
//!   (1_u64, 18_u8, "0.000000000000000001"),
//! ] {
//!   let amount = balance(raw, decimals)?;
//!   assert_eq!(amount.to_string(), expected);
//!   assert_eq!(amount.into_parts(), (u128::from(raw), i32::from(decimals)));
//! }
//! # Ok::<(), DynamicDecimalError>(())
//! ```
//!
//! When an entire column shares one scale, store the scale once, widen `i64` coefficients before
//! summing (even `10^6 * 2^63 < 10^25`, well inside `i128` and [`aliases::D38`]), and construct
//! the validated decimal once at the boundary:
//!
//! ```
//! use karat::{DynamicDecimalError, aliases::D38};
//!
//! fn total(
//!   column: impl IntoIterator<Item = i64>,
//!   scale: i32,
//! ) -> Result<D38, DynamicDecimalError> {
//!   let coefficient: i128 = column.into_iter().map(i128::from).sum();
//!   D38::from_parts(coefficient, scale)
//! }
//!
//! let sum = total(core::iter::repeat_n(125_i64, 1_000_000), 3)?;
//! assert_eq!(sum.to_string(), "125000.000");
//! assert_eq!(sum.into_parts(), (125_000_000, 3));
//! # Ok::<(), DynamicDecimalError>(())
//! ```
//!
//! Equality ignores scale while `into_parts` preserves it; negative values are refused on
//! conversion to unsigned types; and exact division retains at least `s - t` places:
//!
//! ```
//! use karat::{DynamicDecimal, DynamicDecimalError, aliases::D18, typenum::U18};
//!
//! let short = D18::parse("1.5")?;
//! let padded = D18::parse("1.50")?;
//! assert_eq!(short, padded);
//! assert_ne!(short.into_parts(), padded.into_parts());
//!
//! let negative = D18::parse("-1.50")?;
//! assert_eq!(
//!   negative.to_precision::<DynamicDecimal<U18, u64>>(),
//!   Err(DynamicDecimalError::Negative)
//! );
//!
//! let half = D18::parse("1.00")?.div_exact(&D18::parse("2")?)?;
//! assert_eq!(half.to_string(), "0.50");
//! assert_eq!(half.into_parts(), (50, 2));
//! # Ok::<(), DynamicDecimalError>(())
//! ```
//!
//! For PostgreSQL `NUMERIC` storage preserving `(coefficient, scale)`, see
//! [`postgres-types`](#optional-postgres-types-integration); for migrating existing code from
//! `rust_decimal` or `bigdecimal`, see
//! [the optional adapters](#optional-rust_decimal-and-bigdecimal-adapters).
//!
//! # Wide storage
//!
//! Up to 38 digits, `Repr` is a native integer. Beyond that, up to 307 digits, it is one of the
//! wide integers of this crate, aliases of [`Uint`] and [`Int`] that store 64-bit limbs, every 64
//! bits from 192 to 1024: the signed [`i192`], [`i256`], [`i320`], [`i384`], [`i448`], [`i512`],
//! [`i576`], [`i640`], [`i704`], [`i768`], [`i832`], [`i896`], [`i960`] and [`i1024`] hold 57, 76,
//! 96, 115, 134, 153, 173, 192, 211, 230, 250, 269, 288 and 307 digits, and the unsigned [`u192`],
//! [`u256`], [`u320`], [`u384`], [`u448`], [`u512`], [`u576`], [`u640`], [`u704`], [`u768`],
//! [`u832`], [`u896`], [`u960`] and [`u1024`] hold 57, 77, 96, 115, 134, 154, 173, 192, 211, 231,
//! 250, 269, 288 and 308. So any uint256 amount, which has at most 78 digits, fits a `u320`. The
//! 308th digit is available only with an explicit `u1024`, as in `Decimal<U308, U0, u1024>`; the
//! default storage stops at 307 digits, and so does the product of
//! [`widening_mul`](Decimal::widening_mul) but for two unsigned operands, which have a product of up to
//! 308 digits: the product of any two decimals of at most 512 bits has a type, and a product with
//! more digits fails to compile.
//!
//! A wide coefficient is built from its limbs, least significant first, and
//! [`from_repr`](Decimal::from_repr) returns `None` when it is out of range. Parsing decimal text
//! with an exponent gives the same value:
//!
//! ```
//! use karat::{
//!   Decimal,
//!   typenum::{U18, U60},
//!   u320,
//! };
//!
//! // Any uint256 amount of a token with 18 decimals.
//! type TokenAmount = Decimal<U60, U18, u320>;
//!
//! // The raw amount 2^64 + 5 as the four limbs of a uint256, with a fifth limb of zero.
//! let raw: [u64; 4] = [5, 1, 0, 0];
//! let [l0, l1, l2, l3] = raw;
//! let amount = TokenAmount::from_repr(u320::from_limbs([l0, l1, l2, l3, 0])).unwrap();
//! assert_eq!(amount.to_string(), "18.446744073709551621");
//! assert_eq!("18446744073709551621e-18".parse::<TokenAmount>()?, amount);
//! # Ok::<(), karat::ParseError>(())
//! ```
//!
//! With the `std` or the `alloc` feature, the storage of a decimal can also be a wide integer of
//! 192 to 1024 bits whose limbs are in a `Box`, an `Rc` or an `Arc`, and with the `triomphe`
//! feature in a `triomphe::Arc`: `Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>` has the size of a
//! pointer. Such a decimal has the general layer of the traits, the conversions, the formats, serde
//! and the generators, and no constants, no `const fn`s and no literal. It computes in its inline
//! storage, the wide integer of the same width and sign, and allocates only the values that it
//! returns: in a `Box`, an assignment and an operator with an owned operand store into the
//! allocation, and in a shared pointer every result is a new allocation. See
//! [Heap storages](Decimal#heap-storages).
//!
//! # Integers
//!
//! [`Uint<Bits, Repr>`](Uint) and [`Int<Bits, Repr>`](Int) are integers of `Bits` bits, unsigned
//! and in two's complement, stored in `Repr`, which holds at least `Bits` bits: a native integer,
//! `u8` to `u128` for `Uint` and `i8` to `i128` for `Int`, which holds the value itself, or an
//! array of limbs, least significant first, `[u64; N]`, `[u32; N]`, `[u16; N]`, `[u8; N]` or
//! `[u128; N]`. Zero bits hold only zero, in every storage. Without `Repr`, the storage is the
//! default that [`BitWidth`] gives for 0 to 65536 bits: the zero-sized `[u64; 0]` for zero bits,
//! the smallest native integer that holds 1 to 128 bits, and above 128 bits
//! [`Limbs<Bits>`](Limbs), `[u64; ceil(Bits / 64)]`, so `Uint<U7>` is `Uint<U7, u8>` and
//! `Uint<U200>` is `Uint<U200, [u64; 4]>`. `[u64; N]` is the storage of the wide aliases,
//! `[u32; N]` computes with native 64-bit intermediates, and `[u8; N]` has alignment 1 and holds
//! the little-endian bytes of the value on every target. `[u128; N]` has the layout of an array of
//! `u128`, for memory shared with code that stores 128-bit words. Its arithmetic works on the
//! 64-bit halves of each limb, as no wider native integer exists; its speed relative to `[u64; N]`
//! depends on the operation, the width and the target (formatting a value of a few limbs is several
//! times slower), so choose it for layout, not for speed. The module [`aliases`] names `u0` to
//! `u1024` and `i0` to `i1024`, but for the native widths 8, 16, 32, 64 and 128, in the default
//! storage: `[u64; 0]` for zero bits, so that [`u0`] and [`i0`] take no space, the smallest native
//! integer that holds 1 to 127 bits, such as [`u7`] for `Uint<U7, u8>`, and `[u64; ceil(N / 64)]`
//! for 129 to 1024 bits, such as [`u144`] for `Uint<U144, [u64; 3]>`. It also names `u2048`,
//! `u4096`, `i2048` and `i4096`, which fill their limbs. The non-zero integers have the aliases
//! `NonZeroUN` and `NonZeroIN` for the same widths, such as [`NonZeroU7`] for
//! `NonZeroUint<U7, NonZero<u8>>`, except zero bits, which hold no value that is not zero, and the
//! native widths, whose names `core::num` has, and [`FixedBits`] has the eighteen lowercase aliases
//! [`b0`] to [`b4096`], the native widths [`b8`] to [`b128`] included. Any other width or storage
//! is written out, such as `Uint<U8192>` or `Uint<U24, [u8; 3]>`, and a width that `typenum` has no
//! constant for is computed, as in `Uint<Sum<U1024, U476>>` for 1500 bits.
//! [`FitsBits`] relates a width to the storages that hold it, [`FillsRepr`] to the storages that it
//! fills, and [`Limbs<Bits, L>`](Limbs) names the array of limbs of type `L` that holds it.
//!
//! With the `std` or the `alloc` feature, the storage can also be an array of limbs in a `Box`,
//! `Box<[L; N]>`, such as `Uint<U4096, Box<[u64; 64]>>`, which keeps the value off the stack, or
//! shared and read-only in an `Rc` or, on a target with atomic pointers, an `Arc`; with the
//! `triomphe` feature, on such a target, in a `triomphe::Arc`. Such an integer is not `Copy`, and
//! has the traits of the general layer below but not the constants and the `const fn`s (see
//! [Heap storages](Uint#heap-storages) and [Working space](#working-space)).
//!
//! Each type has the constants `BITS`, `ZERO`, `MIN` and `MAX`, and `ONE` from one bit for `Uint`
//! and from two bits for `Int`. In a native integer, its `const fn` constructors are `new`, which
//! panics if the value does not fit in `Bits` bits, and `try_new`, which returns [`TryNewError`]
//! instead, and `value` returns the value; for `Int` over a native integer, `to_bits`, `from_bits`
//! and `try_from_bits` convert with the `Bits`-bit two's-complement pattern in the unsigned native
//! integer of the same size. In an array, they are `from_limbs`, for a width that
//! fills its limbs, `checked_from_limbs`, which checks that the limbs hold a value of `Bits` bits,
//! and `checked_from_limbs_slice` with its wrapping, overflowing, saturating and strict forms,
//! which read a slice of limbs of any length, and `to_limbs` and `as_limbs` return the limbs. Its
//! `const fn` queries are `is_zero` and `is_one`, and for `Int` also `is_negative` and
//! `is_positive`. Values compare, hash and format by their numeric value, alike in every storage.
//! Their text is that of the native integers at the width: `from_str_radix`, a `const fn` for the
//! radixes 2 to 36, and `FromStr` parse it with the native error, [`core::num::ParseIntError`],
//! [`n!`] writes an integer literal in decimal, `0x`, `0o` or `0b` with `_` separators in the
//! source, checked at compile time and typed by its context or `as Type`, `Display` writes
//! decimal, the radix formats `{:b}`, `{:o}`, `{:x}` and `{:X}` write a negative
//! `Int` in the two's complement of its `Bits` bits, and the exponent formats `{:e}` and `{:E}`
//! round half to even at a precision (see [Text](Uint#text)). Their bytes are the low `BYTES` bytes
//! of the storage, in two's complement for `Int`: `to_le_bytes`, `to_be_bytes` and `to_ne_bytes`
//! return an array whose length is part of its type, up to 8192 bits, which `checked_from_le_bytes`
//! and the other orders read back, and at a width of whole bytes, a [`WholeBytes`], `from_le_bytes`
//! and the others; slices of any length convert back in the checked, wrapping, overflowing,
//! saturating and strict forms, `copy_le_bytes_to` and `copy_be_bytes_to` write the bytes to a
//! buffer at any width, and at a width of whole bytes `swap_bytes`, `to_be`, `to_le`, `from_be` and
//! `from_le` convert the byte order as the native integers do, by value rather than by layout (see
//! [Bytes](Uint#bytes)).
//!
//! Each type also has the arithmetic of the native integers at its width, as `const fn`s:
//! addition, subtraction, multiplication, negation, division, remainder and exponentiation in the
//! `checked_*`, `wrapping_*`, `overflowing_*`, `saturating_*` and `strict_*` forms that the native
//! integers have, the Euclidean, rounded and exact division, the next multiple, the square root
//! and the root of any degree, the logarithms, the midpoint, the absolute difference, the greatest
//! common divisor, the least common multiple and its checked form, and (for `Uint` except at one
//! bit) the extended greatest common divisor,
//! `carrying_mul` and `carrying_mul_add`, the low and the high half of `self * rhs + carry + add`,
//! whose low half for `Int` is the `Uint` of the same width, the mixed addition and subtraction
//! with the integer of the same width and the other sign in the `checked_*`, `wrapping_*`,
//! `saturating_*`, `overflowing_*` and `strict_*` forms (`add_signed`, `sub_signed` and
//! `checked_signed_diff` for `Uint`, and `add_unsigned` and `sub_unsigned` for `Int`),
//! `carrying_add`, `borrowing_sub`, `is_multiple_of`, the next power of two, `inv_ring` (the
//! inverse modulo `2^Bits`),
//! Montgomery's product and square `mul_redc` and `square_redc` (with `checked_mul_redc` and
//! `checked_square_redc`) for `Uint`, the arithmetic modulo a modulus (`reduce_mod`, `add_mod`,
//! `sub_mod`, `neg_mod`, `mul_mod`, `pow_mod` and `inv_mod`, each with a `checked_*` form, with a
//! modulus counted by its magnitude) for `Uint` and `Int`, `abs` and its forms, `unsigned_abs`,
//! `signum`, `checked_isqrt`, and `carrying_add` and `borrowing_sub`, whose flag is an overflow of
//! the range, for `Int`, and the operators `+`, `-`, `*`, `/` and `%`, which panic or wrap on
//! overflow as the native integers do (see [Overflow](Uint#overflow)): `/` and `%` panic on a zero
//! divisor and on overflow in every build. Addition, subtraction, multiplication, exact division
//! and the shifts, and negation for `Int`, also have the `unchecked_*` form, as `const unsafe fn`s
//! whose caller guarantees that the `checked_*` method would return `Some`. `widening_mul`, for
//! every storage, returns the exact product of two integers of any widths and storages whose
//! widths sum to at most 65536 bits, in the integer of the sum of the widths, in its default
//! storage: the product of two `u256` is a `u512`. The bit operations of the native integers work
//! at the width too: the counts of ones and zeros, the highest and the lowest one, the bit
//! reversal, the rotations, the shifts in every form, the unbounded and the exact shifts, a bit
//! read and written by its index, bit fields extracted from the native integers (`extract_u8` to
//! `extract_i128`, bounded by [`FieldOf`]), and the casts between `Uint` and `Int` of the same
//! width, with
//! the operators `!`, `&`, `|`, `^`, `<<` and `>>`; a shift amount is bounded by `Bits`, and
//! `bitand`, `bitor`, `bitxor` and `not` do the bitwise operations as `const fn`s for constant
//! contexts.
//!
//! Use [`ModularOps`] for a single sum or product. For a chain with one odd modulus, [`Monty`]
//! borrows [`MontyParams`] and [`ConstMonty`] uses a modulus type named by [`monty_modulus!`].
//! See [`MontyParams`] for when to use `pow_mod` and [`MontyOps`] for generic code.
//!
//! The integers convert between any widths and signs with the casts of the native integers, still
//! unstable: `checked_cast`, `wrapping_cast`, `saturating_cast`, `strict_cast` and the `unsafe`
//! `unchecked_cast` into a `Uint`, an `Int` or a native integer, the checked, strict and unchecked
//! ones also into a non-zero integer, `widen` into an integer of the same sign that is at least as
//! wide and `truncate`, with its checked and saturating forms, into one that is at most as wide,
//! the widths compared at compile time, and the checked, saturating and strict casts between
//! `Uint` and `Int` of the same width (see [Conversions](Uint#conversions)). With the native
//! integers, `From` converts into a karat integer whose width holds every value of the native
//! integer, and `TryFrom` converts a `usize` or an `isize` into any width and a karat integer into
//! each native integer, with the error of the native conversions, [`core::num::TryFromIntError`];
//! `bool` converts both ways. `PartialEq` and `PartialOrd` compare the integers with each native
//! integer, both ways, as integers, whatever the widths and the signs; a comparison of a native
//! integer with an expression whose type is inferred from it, such as `n == m.into()`, then needs
//! the type named. The integers convert to `f64` and `f32` as `as` converts the native integers,
//! to the nearest float, and by `From` where the float holds every value of the width. From a
//! float, `const fn`s truncate toward zero, checked, saturating or strict, as the unstable native
//! conversions do, round with a [`RoundingMode`], or take only an integer, with the error
//! [`FromFloatError`] (see [Floats](Uint#floats)). The same conversions exist with every
//! [`Float`], generic over the format, and as `const fn`s for [`aliases::f128`].
//!
//! All traits are in [`traits`], and `use karat::*` brings none of them into scope.
//! Generic code reaches the same items through traits, each with one implementation for every
//! storage of a kind and for the ten fixed-width native integers (`u8` to `u128` and `i8` to
//! `i128`; `usize` and `isize` are omitted because their bit width varies with the target), in two
//! layers. The general layer, [`FixedInteger`], with `BITS`, `SIGNED`, `is_zero`, `is_one`, the
//! operators, the text and the functions `zero`, `min_value`, `max_value` and `from_str_radix`,
//! and [`IntegerOne`], with `one`, requires `Clone` but not `Copy`, and needs of the storage only
//! its storage trait and `Clone`: its functions `zero`, `min_value`, `max_value` and `one` compute
//! the values of the inherent constants `ZERO`, `MIN`, `MAX` and `ONE`. [`IntegerAssign`] adds the
//! compound assignments, for a storage that holds the value in place. The const layer,
//! [`ConstFixedInteger`] and [`ConstIntegerOne`], adds `Copy` and these constants, which a generic
//! `const fn` can read.
//! [`UnsignedFixedInteger`] and [`SignedFixedInteger`] have the methods of each sign, the families
//! [`OverflowingOps`], [`CheckedOps`], [`WrappingOps`], [`SaturatingOps`], [`StrictOps`] and
//! [`UncheckedOps`] the arithmetic, [`IntegerMath`], [`ExtendedGcd`], [`UnsignedMath`] and
//! [`SignedMath`] the functions without an overflow prefix, [`ModularOps`] the arithmetic modulo a
//! modulus, [`IntegerBits`], [`UnsignedBits`] and [`SignedBits`] the
//! bit operations, [`IntegerBytes`], [`ByteArray`], [`FromByteArray`] and [`IntegerByteOrder`] the
//! bytes, [`CheckedCastFrom`], [`BoundedCastFrom`], [`WidenFrom`] and [`TruncateFrom`], which the
//! target implements, the casts, also those with the native integers and the non-zero integers,
//! [`IntegerFloat`] the conversions with the floats, and [`NativeInteger`], [`ArrayInteger`] and
//! [`FromLimbs`] the construction of each kind. The bound `B: BitWidth` gives `Uint<B>` and
//! `Int<B>` [`FixedInteger`], [`IntegerAssign`] and [`ConstFixedInteger`], the sign traits, the
//! families, the math traits ([`ExtendedGcd`] for `Int<B>` at every width and for `Uint<B>` except
//! at one bit), [`ModularOps`], the bit traits, [`IntegerBytes`], the casts and [`IntegerFloat`];
//! [`IntegerOne`] and [`ConstIntegerOne`] with a width that holds one; and [`IntegerByteOrder`]
//! with `B: WholeBytes`. On `u8` to `u128` and `i8` to `i128`, a value receiver
//! (`x.checked_add(1)`) continues to call the standard library's inherent method; with a trait
//! imported, a reference
//! receiver (`r: &u8`) resolves to the `&self` trait method first (`(*r).checked_add(1)` or
//! destructuring `|&x|` calls the inherent method, and a qualified path disambiguates when
//! `num-traits` or `num-integer` is also in scope; see
//! [Method resolution on native integers](FixedInteger#method-resolution-on-native-integers)). The
//! trait methods are not `const`, so constant contexts call the inherent `const fn`s of [`Uint`]
//! and [`Int`], which a concrete type reaches without importing a trait.
//!
//! ```
//! use karat::{
//!   Int, RoundingMode, Uint, i7, i256, n,
//!   traits::{BitWidth, CheckedCastFrom, CheckedOps, FixedInteger},
//!   typenum::{U7, U24, U200},
//!   u7,
//! };
//!
//! // A width that fills its limbs takes any bit pattern: -1 has every bit set.
//! let minus_one = i256::from_limbs([u64::MAX; 4]);
//! assert!(minus_one.is_negative() && i256::MIN < minus_one);
//!
//! // Another width checks the limbs, which a slice of any length also holds.
//! type U200x4 = Uint<U200, [u64; 4]>;
//! assert_eq!(U200x4::MAX.to_limbs(), [u64::MAX, u64::MAX, u64::MAX, 0xff]);
//! assert_eq!(U200x4::checked_from_limbs([0, 0, 0, 0x100]), None);
//! assert_eq!(U200x4::saturating_from_limbs_slice(&[u64::MAX; 5]), U200x4::MAX);
//! assert_eq!(Int::<U7, [u64; 1]>::MIN.to_string(), "-64");
//!
//! // Three bytes, least significant first, hold the same value as one 64-bit limb.
//! let bytes = Uint::<U24, [u8; 3]>::from_limbs([1, 2, 3]);
//! let word = Uint::<U24, [u64; 1]>::checked_from_limbs([0x03_02_01]).unwrap();
//! assert_eq!(bytes.to_string(), word.to_string());
//!
//! // 7 bits in the default storage, a `u8`, which the alias `u7` names, and 200 bits in four
//! // 64-bit limbs.
//! const SMALL: u7 = u7::new(100);
//! assert_eq!(SMALL.value(), 100);
//! assert!(Uint::<U7>::try_new(128).is_err());
//! assert_eq!(Uint::<U200>::MAX, U200x4::MAX);
//!
//! // The arithmetic of 7 bits, which wraps at 128.
//! assert_eq!(SMALL + u7::new(27), u7::MAX);
//! assert_eq!(SMALL.checked_add(&u7::new(28)), None);
//! assert_eq!(SMALL.wrapping_add(&u7::new(28)), u7::ZERO);
//! assert_eq!(SMALL / u7::new(7), u7::new(14));
//! assert_eq!(SMALL.checked_rem(&u7::ZERO), None);
//! assert_eq!(SMALL.checked_add_signed(&i7::new(-3)), Some(u7::new(97)));
//! assert_eq!(SMALL.isqrt(), u7::new(10));
//! assert_eq!(SMALL.gcd(&u7::new(42)), u7::new(2));
//!
//! // The bits of 7 bits: 100 is `0b110_0100`.
//! assert_eq!(SMALL.count_ones(), 3);
//! assert_eq!(SMALL << 1u32, u7::new(72));
//! assert_eq!(SMALL.checked_shl(7), None);
//! assert_eq!(u7::extract_u16(0x0640, 4), SMALL);
//! assert_eq!(i7::new(-5).to_bits(), 0x7b);
//! assert_eq!(i7::from_bits(0x7b), i7::new(-5));
//!
//! // The text of 7 bits, in which 128 overflows.
//! assert_eq!(format!("{SMALL:#b} {SMALL:x} {SMALL:e}"), "0b1100100 64 1e2");
//! assert_eq!(u7::from_str_radix("64", 16), Ok(SMALL));
//! assert_eq!(n!(0x64 as u7), SMALL);
//! assert_eq!(SMALL.checked_add(&n!(27)), Some(u7::MAX));
//! assert!("128".parse::<u7>().is_err());
//!
//! // The bytes of 7 bits, and of 24, a whole number of bytes, in reverse order.
//! assert_eq!(SMALL.to_le_bytes(), [100]);
//! assert_eq!(Uint::<U24>::new(0x01_0203).swap_bytes(), Uint::<U24>::new(0x03_0201));
//!
//! // The casts of 7 bits, the conversions with the native integers and the comparisons with them.
//! assert_eq!(SMALL.widen::<u64>(), 100);
//! assert_eq!(SMALL.checked_cast::<Int<U7>>(), None);
//! assert_eq!(u7::checked_cast_from(200u64), None);
//! assert_eq!(u64::try_from(SMALL), Ok(100));
//! assert!(SMALL < 128u8 && 300u16 > SMALL && SMALL == 100);
//!
//! // The conversions of 7 bits with the floats.
//! assert_eq!(SMALL.to_f64(), 100.0);
//! assert_eq!(u7::round_from_f64(99.5, RoundingMode::HalfEven), Ok(SMALL));
//! assert_eq!(u7::checked_from_f32(128.5), None);
//!
//! // Generic code over the width alone.
//! fn zero_values<B: BitWidth>(values: &[Int<B>]) -> usize {
//!   values.iter().filter(|value| value.is_zero()).count()
//! }
//! assert_eq!(zero_values(&[Int::<U7>::ZERO, Int::<U7>::MIN]), 1);
//! assert_eq!(zero_values(&[Int::<U200>::ZERO; 3]), 3);
//!
//! fn total<B: BitWidth>(values: &[Uint<B>]) -> Option<Uint<B>> {
//!   values.iter().try_fold(Uint::<B>::ZERO, |sum, value| sum.checked_add(value))
//! }
//! assert_eq!(total(&[u7::new(100), u7::new(27)]), Some(u7::MAX));
//! assert_eq!(total(&[Uint::<U200>::MAX, Uint::<U200>::MAX]), None);
//! ```
//!
//! [`NonZeroUint<Bits, Repr>`](NonZeroUint) and [`NonZeroInt<Bits, Repr>`](NonZeroInt) are the
//! integers of `Bits` bits that are not zero, as the native `NonZero` integers are at the native
//! widths. `Repr` is the storage of a value that is not zero, the [`NonZero`](UintRepr::NonZero)
//! of a storage of the integer: the native `NonZero` of a native storage, such as
//! `core::num::NonZero<u8>`, whose niche gives `Option` the size of the integer, or the array
//! itself. Without `Repr`, the storage is that of the default storage, so `NonZeroUint<U7>` holds a
//! `NonZero<u8>`, and [`NonZeroOf<T>`](NonZeroOf) names the non-zero integer of the integer `T`, as
//! in `NonZeroOf<u7>` or `NonZeroOf<u8>` (`core::num::NonZero<u8>`). In each storage, `new` makes a
//! value of the integer of the same width and
//! storage, returning `None` for zero, `new_unchecked`, a `const unsafe fn`, leaves that check to
//! the caller, and `get` returns it; `from_str_radix` and `FromStr` parse a value as the integer
//! does, with the error of the kind `Zero` for zero, as the native `NonZero` integers do, [`n!`]
//! writes a non-zero literal at compile time (rejecting zero), the
//! formats write what the integer writes, and at a width of whole bytes the byte order is that of
//! the integer. The non-zero integers have the methods of the native `NonZero` integers at the
//! width as `const fn`s, such as `checked_mul`, `ilog2` and `cast_signed`, the division and the
//! remainder of a [`Uint`] by a [`NonZeroUint`], which cannot panic, `|`, and the negation of a
//! [`NonZeroInt`]. They convert as the native `NonZero` integers do: `TryFrom` converts the integer
//! of the same width and storage into a non-zero integer, with the error of the kind `Zero` for
//! zero, and the conversions with the native `NonZero` integers go by the directions of the
//! integers with the native integers. The casts take them as sources, into any integer, and as
//! targets of the casts that check, which return `None` for zero, and of `widen` from a non-zero
//! integer (see [Conversions](NonZeroUint#conversions)). Generic code reaches them, and
//! [`core::num::NonZero`] of `u8` to `u128` and `i8` to `i128`, through traits in two layers, as
//! for the integers: [`FixedNonZero`], [`UnsignedNonZero`], [`SignedNonZero`] and
//! [`NonZeroLimits`], which every storage and native `NonZero` implements, and
//! [`ConstNonZeroLimits`], with the constants `MIN` and `MAX`; [`IntegerNonZero`] relates an
//! integer (`Uint`, `Int`, or `u8` to `u128` and `i8` to `i128`) to its non-zero integer, and
//! [`IntegerByteOrder`] gives all of them that are whole bytes wide the byte order, as it gives the
//! integers.
//!
//! ```
//! use karat::{NonZeroOf, NonZeroUint, n, typenum::U7, u7};
//!
//! let parts = NonZeroUint::<U7>::new(u7::new(4)).unwrap();
//! const PARTS: NonZeroUint<U7> = n!(4);
//! assert_eq!(PARTS, parts);
//! assert_eq!(u7::new(100) / parts, u7::new(25));
//! assert_eq!(parts.checked_mul(&parts).map(|square| square.get()), Some(u7::new(16)));
//! assert_eq!(NonZeroOf::<u7>::new(u7::ZERO), None);
//! assert_eq!(size_of::<Option<NonZeroOf<u7>>>(), 1);
//!
//! // The conversions and the casts, into and from a non-zero integer.
//! assert_eq!(NonZeroOf::<u7>::try_from(u7::new(4)), Ok(parts));
//! assert_eq!(u7::ZERO.checked_cast::<NonZeroOf<u7>>(), None);
//! assert_eq!(parts.widen::<u64>(), 4);
//! ```
//!
//! [`Wrapping<T>`](Wrapping) and [`Saturating<T>`](Saturating) fix an overflow policy in the type,
//! with `#[repr(transparent)]` and a public field (`pub T`) matching [`core::num::Wrapping`] and
//! [`core::num::Saturating`]. Over [`Uint`] and [`Int`] for every storage, their operators and
//! `Sum`/`Product` folds wrap or saturate in every build regardless of `overflow-checks` (compound
//! assignments accept both wrappers and bare integers, as in `w += x`, and preserve the heap
//! allocation and working-space contracts on `Box` and shared pointers); for the native integers,
//! `core::num`'s wrappers provide the operators. Beyond `core::num`, they implement `From` both
//! ways with `Uint` and `Int`, `Borrow`/`BorrowMut`/`AsRef`/`AsMut`, `FromStr`, `LowerExp` and
//! `UpperExp` (`Debug` writes `T` directly), [`n!`] literals, zero-copy `const fn` views over
//! references, slices and arrays (`from_ref`, `from_mut`, `from_slice`, `from_slice_mut`,
//! `from_array_ref`, `from_array_mut`, `as_inner_slice`, `as_inner_slice_mut`, `as_inner_array`,
//! `as_inner_array_mut`) and `std`/`alloc` in-place conversions of `Vec`, `Box<[T]>`, `Rc<[T]>`
//! and `Arc<[T]>` (`from_vec`, `into_inner_vec`, `from_boxed_slice`, `into_inner_boxed_slice`,
//! `from_rc_slice`, `into_inner_rc_slice`, `from_arc_slice`, `into_inner_arc_slice`), and
//! transparent `Serialize` and `Deserialize` under `serde`.
//!
//! ```
//! use karat::{Saturating, Wrapping, i7, n, u7};
//!
//! let mut w: Wrapping<u7> = n!(127);
//! w += u7::ONE;
//! assert_eq!(w, Wrapping(u7::ZERO));
//! assert_eq!(-Wrapping(u7::ONE), Wrapping(u7::MAX));
//! assert_eq!(Saturating(i7::MIN) / Saturating(i7::new(-1)), Saturating(i7::MAX));
//!
//! let mut values = [u7::new(120), u7::MAX];
//! for item in Wrapping::from_slice_mut(&mut values) {
//!   *item += u7::new(10);
//! }
//! assert_eq!(values, [u7::new(2), u7::new(9)]);
//! ```
//!
//! [`FixedBits<Bits, Repr>`](FixedBits) is a fixed-width array of `Bits` bits with
//! `#[repr(transparent)]` over [`Uint<Bits, Repr>`](Uint) and no numeric arithmetic: for hashes,
//! keys, masks, digests and bit vectors over any inline or heap storage of `Uint` (with the
//! eighteen lowercase aliases [`b0`] to [`b4096`], distinct from `typenum`'s uppercase type-level
//! bits [`typenum::B0`] and [`typenum::B1`]). Its `const fn` bridge (`from_uint`, `as_uint`,
//! `as_uint_mut`), `into_uint`, `From`, `Borrow`/`BorrowMut`/`AsRef`/`AsMut`, and the same
//! zero-copy reference, slice, array, `Vec` and heap-slice views as `Wrapping` and `Saturating`
//! cross with `Uint` without cloning or allocating, `Ord` compares in big-endian byte order and
//! `Hash` matches `Uint`, `!`, `&`, `|` and `^` work at `Bits` bits, and `<<` and `>>` by `u32`
//! shift bits out and zeros in, producing `ZERO` for any shift of `Bits` or more without
//! overflowing. It provides bit queries, rotations, `reverse_bits`, byte arrays, slices and
//! `swap_bytes`, [`n!`] literals, fixed-width hexadecimal text (`0x` plus `2 * BYTES` digits on
//! `Display` and `Debug`, raw digits on `LowerHex` and `UpperHex`, all honouring width, fill and
//! alignment, parsed by `FromStr` with [`ParseBitsError`]), and under `serde` that same
//! fixed-width `0x` string in every format alongside `serde::{fixed_hex, be_bytes, le_bytes}`.
//!
//! ```
//! use karat::{FixedBits, ParseBitsError, Uint, b32, b256, n, typenum::U12};
//!
//! const MASK: b256 = n!(0xff);
//! assert_eq!((MASK >> 8u32), b256::ZERO);
//! assert_eq!(FixedBits::from_ref(&Uint::<U12>::MAX).to_string(), "0x0fff");
//!
//! let word: b32 = "0xdeadbeef".parse()?;
//! assert_eq!(word.swap_bytes().to_string(), "0xefbeadde");
//! assert_eq!(format!("{word:_>12}"), "__0xdeadbeef");
//! assert_eq!("0x1000".parse::<FixedBits<U12>>(), Err(ParseBitsError::Overflow));
//! # Ok::<(), ParseBitsError>(())
//! ```
//!
//! [`FixedBytes<Bits, Repr>`](FixedBytes) models big-endian wire-ordered binary data of arbitrary
//! bit width `Bits` (`0..=65536` with the optimal default storage from [`ByteWidth`], plus
//! byte-count aliases [`ByteWidthOf<N>`](ByteWidthOf), [`FixedBytesN<N>`](FixedBytesN), and
//! [`FixedBytesArray<N>`](FixedBytesArray) via [`ByteCount`] and uppercase aliases [`B8`] through
//! [`B2048`], omitting `B0` and `B1` so `typenum::B0` and `typenum::B1` never collide), and [`FixedHash<Bits, Repr>`](FixedHash) wraps
//! it with `#[repr(transparent)]` for strongly typed digests, addresses, keys, signatures, and
//! Kademlia DHT identifiers (with aliases [`H1`] through [`H2048`], [`HashBytes<N>`](HashBytes),
//! [`HashBytesArray<N>`](HashBytesArray), and curated domain aliases in [`web3`]). Native
//! registers (`u8` to `u128`) back `1..=128` bits, MSB-first `[u64; Bits / 64]` backs 64-bit
//! multiples above 128 bits, and wire-order `[u8; ceil(Bits / 8)]` (`align = 1`, zero padding)
//! backs non-64-bit multiples up to 8192 bits, with selectable native, array, and heap (`Box`,
//! `Rc`, `Arc`, `triomphe::Arc`) storages. Bitwise operators, logical shifts, concatenation,
//! splitting, zero-padding, branchless equality (`ct_eq`), `into_nonzero`, Kademlia
//! `xor_distance` and `common_prefix_len`, lossless `0x` fixed-width hex formatting, explicit
//! zero-allocation abbreviated formatting ([`Abbr`]), strict `FromStr` parsing
//! ([`ParseBytesError`]), `const fn try_from_hex_str` / `from_hex_str`, compile-time [`b!`] and
//! [`h!`] literals, exact-length slice conversion ([`TryFromSliceError`]), explicit big- and
//! little-endian conversions with [`Uint`] and [`FixedBits`], and `Deref`/`DerefMut` on filled
//! `[u8; N]`
//! storages ([`FillsBytes`]) all keep unused bits above `Bits` canonically zero.
//!
//! # Working space
//!
//! Some operations on wide numbers, such as a division, need working space: memory beside their
//! operands and their result. Working space that is longer than a limit, [`WORK_STACK`], can go to
//! the heap. These rules about memory are part of the interface:
//!
//! - With no feature that brings an allocator, such as `std`, `alloc` or `triomphe`, karat takes
//!   nothing from the heap. An inherent `const fn` takes nothing from it in any build.
//! - The working space of the operations named below stays on the stack without `std` and `alloc`,
//!   and with `karat_work_stack = "max"`.
//! - Under the default limit of a target, it stays there for integers whose storage holds at most
//!   256 bits. The arithmetic of decimals of a fixed width takes no working space from the heap.
//! - An operation on integers holds at most one block of working space from the heap at a time, and
//!   frees it before it returns, also where it fails or unwinds. The iterator of `to_base_le` can
//!   keep a copy of a heap integer in a block of its own, and that of `to_base_be` the digits.
//! - A method or an operator of integers or of decimals of a fixed width that fails builds no
//!   result, and one that changes a value in place leaves it as it was when it panics. `Sum` and
//!   `Product` can have begun their result when they fail.
//! - A lower limit never puts more working space on the stack than the default one.
//! - An integration with another crate can take more from the heap, and can build a value that it
//!   then refuses. The conversion of a decimal into an integer in a heap storage can take one block
//!   of working space.
//!
//! The rules do not speak of `GrowableDecimal`: the docs of `Growable` say what it takes in this
//! release. Every other figure on the memory that an operation takes, wherever the docs of this
//! crate give it, describes this release too: the numbers of arrays and blocks, the lengths at
//! which an algorithm changes, the widths at which working space goes to the heap, and the bytes of
//! a result that lie on the stack on its way to its block. These can change in any release, and so
//! can the speed of an operation.
//!
//! Wide-integer multiplication, division, remainder, exponentiation, roots, `ilog`, `ilog10`,
//! decimal and exponent formatting, collected digit output, integer parsing and digit input,
//! greatest common divisor, least common multiple, extended greatest common divisor, `inv_ring`,
//! the Montgomery products (`mul_redc`, `square_redc`, and their checked forms), and the
//! arithmetic modulo a modulus of [`ModularOps`] allocate working space
//! ("scratch" and "working space" refer to the same temporary buffers) on the heap when a closed
//! byte bound exceeds [`WORK_STACK`], `std` or `alloc` is enabled, and either the call is on a
//! heap storage (`Box`, `Rc`, `Arc`, or `triomphe::Arc`) or the `small-stack` feature is enabled
//! for an operator, trait, or non-`const` `widening_mul` call on an inline array storage `[L; N]`.
//! The fixed arrays for one-limb logarithm bases in the table below stay on the stack.
//! At most one temporary block is allocated per call and freed before returning (including on
//! `None`, before `lcm`'s overflow panic, or on unwinding), while short operands whose need fits
//! in a local stack buffer of at most 1024 bytes (capped at `WORK_STACK`, whose documentation
//! gives the exception on 16-bit targets) allocate nothing. An allocation failure ends as an
//! allocation of the standard collections does: the program aborts where it links the standard
//! library, and panics where it does not. On a target whose largest allocation, `isize::MAX`
//! bytes, is smaller than the working space of a call, the call computes as it does without `std`
//! or `alloc`.
//!
//! A product or a power of the checked and the saturating methods, such as `checked_mul`, or of
//! [`Saturating`] multiplies nothing, and takes no working space, where the bit lengths of its
//! operands prove that it overflows, as they do for nearly every overflow in a storage of more than
//! 8 limbs.
//!
//! Without `std` or `alloc` (including with `triomphe` alone), and for inherent `const fn`s, native
//! integers, fixed [`Decimal`] / [`Scaled`] types, and fixed-capacity [`DynamicDecimal`] types,
//! working space stays on the stack. With `std` or `alloc` there is one exception: the conversion
//! of a decimal into an integer in a heap storage. The stack budget is `WORK_STACK`, or the target
//! default under `"0"` and `"max"`. Stack-only products compute short operands of a wide
//! storage in a local buffer of at most 1024 bytes and at most the budget, and the others in their
//! arrays where these fit the budget, and by rows where they do not. The other stack-only
//! operations keep short operands in a buffer of 1024 bytes at any limit, and the others in their
//! arrays. Where the fast arrays exceed the budget, a power can use plain products in three
//! arrays for an unsigned base or four for a signed base. `inv_ring`, `mul_redc` and `square_redc`
//! use plain forms taking zero, zero and two arrays where their fast forms of three, five and
//! five arrays exceed the budget.
//! Text conversion of a [`Float`] takes at most 2,112 bytes at every limit. The largest case is
//! an [`f80`] or an [`aliases::f128`] written with a precision or read near a rounding midpoint.
//!
//! [`WORK_STACK`] defaults to `1024` bytes (1 KiB) on `target_os = "none"` and
//! `target_os = "espidf"`, and `65_536` bytes (64 KiB) elsewhere, and can be overridden at build
//! time via `--cfg karat_work_stack="..."` with `"0"`, `"256"`, `"512"`, `"1k"`, `"2k"`, `"4k"`,
//! `"8k"`, `"16k"`, `"32k"`, `"64k"`, `"128k"`, `"256k"`, or `"max"` (`usize::MAX`) in `RUSTFLAGS`
//! or `.cargo/config.toml`:
//!
//! ```toml
//! [target.thumbv7em-none-eabihf]
//! rustflags = ["--cfg", 'karat_work_stack="2k"']
//! ```
//!
//! Because `rustc` does not reject an unknown cfg value in `RUSTFLAGS`, an application can assert
//! the expected byte limit with `const _: () = assert!(karat::WORK_STACK == 2048);`. Setting
//! `karat_work_stack` in `RUSTFLAGS` follows the same convention as `getrandom`'s backend cfg
//! (including if `rustc` begins checking `--cfg` arguments in other crates of a build).
//!
//! Enabling `small-stack` obeys Cargo feature unification across the build graph: if any crate
//! turns `small-stack` on with `std` or `alloc`, trait, operator, and non-`const` `widening_mul`
//! calls on **every** crate's inline array integers above `WORK_STACK` place working space on the
//! heap, with the same exception for the fixed logarithm arrays.
//! Libraries should leave `small-stack` off and let the binary choose it. Code whose working space
//! must stay on the stack can call the inherent `const fn` methods or set
//! `karat_work_stack = "max"`. At every limit a `GrowableDecimal`, the conversion of a decimal into
//! an integer in a heap storage, and an integration with another crate can still take a block from
//! the heap. A power computes at the width of its storage, so a power of an integer in a wider
//! storage can take the working space of that width.
//!
//! Results returned by value can cross the stack. The boxed result builder can stage one array
//! of at most `min(512, WORK_STACK)` bytes, including padding. It writes larger results in their
//! allocation. The heap storage docs list the operations that use it for
//! [integers](Uint#heap-storages) and for [`FixedBytes` and `FixedHash`](FixedBytes#heap-storages).
//! Small digit buffers, recursive calls and the writer's own frames also contribute to stack use.
//! In this release, these are the most working-space arrays (where `N` is the storage's limb
//! count), and the widths at which they go to the heap under the two default limits, for limbs of
//! 64 bits:
//!
//! | Operation | Working space (at most) | Results | Heap spill (64 KiB) | Heap spill (1 KiB) |
//! |---|---|---|---|---|
//! | `Uint` product | 4 arrays from 32 limbs | 1 | never (up to 65536 bits) | above 2048 bits |
//! | `Int` product | 6 arrays from 32 limbs | 1 | never (up to 65536 bits) | from 2048 bits |
//! | `Uint` carrying product | 5 arrays on heap storage, 3 inline | 2 | never (up to 65536 bits) | from 2048 bits on heap storage, above 2688 bits inline |
//! | `Int` carrying product | 7 arrays from 32 limbs | 2 | never (up to 65536 bits) | from 2048 bits |
//! | `widening_mul` | 6 arrays of the combined width from 63 words | 1 inline | never | from 4032 physical bits combined |
//! | `Uint` power | 3 arrays, 6 from 32 limbs | 1 | never (up to 65536 bits) | from 2048 bits |
//! | `Int` power | 4 arrays, 7 from 32 limbs | 1 | never (up to 65536 bits) | from 2048 bits |
//! | `isqrt`, `nth_root(2)` and checked forms | 2 arrays (3 from 171 limbs) | 1 | never (up to 65536 bits) | above 4096 bits |
//! | `nth_root`, `checked_nth_root` for higher degrees | 4 arrays (6 from 63 limbs) | 1 | never (up to 65536 bits) | above 2048 bits |
//! | `ilog10`, `checked_ilog10` | 1 array (3 from 32 limbs, 5 from 63) | 0 | never (up to 65536 bits) | above 3968 bits |
//! | `ilog`, `checked_ilog`, one-limb base other than ten, storage up to 1024 bits | 2 stack arrays (256 bytes total at most) | 0 | never | never |
//! | `ilog`, `checked_ilog` otherwise (ten uses `ilog10`) | 2 arrays (3 from 17 limbs, 5 from 63) | 0 | never (up to 65536 bits) | above 3968 bits |
//! | `Display`, `Debug`, `LowerExp`, `UpperExp` | 2 arrays (8 from 32 limbs) | 0 | never (up to 65536 bits) | above 2496 bits |
//! | `to_str_radix` | 1 array (2 for signed fixed conversion, 8 from 32 limbs) | 1 string | never (up to 65536 bits) | above 2432 bits |
//! | `to_radix_be`, `to_radix_le` | 1 array (8 from 32 limbs) | 1 vector | never (up to 65536 bits) | above 2368 bits |
//! | `to_base_be` | fixed quotient up to 512 bits, 8 arrays from 32 limbs for bases through 256, otherwise none | 1 vector if nonempty | never (up to 65536 bits) | above 2368 bits |
//! | `to_base_le` | none | 1 private copy if nonempty | never | never |
//! | `FromStr`, `from_str_radix`, `checked_from_radix_be/le` | 1 array (8 from 750 limbs) | 1 | never (up to 65536 bits) | above 8192 bits |
//! | `checked_from_base_be` | 1 array | 1 | never (up to 65536 bits) | above 8192 bits |
//! | `checked_from_base_le` | 2 arrays (1 for powers of two) | 1 | never (up to 65536 bits) | above 4096 bits (8192 for powers of two) |
//! | serde integer byte output and sequence input | one byte per 8 bits, rounded up | 0–1 | never | never (up to 8192 bits) |
//! | Quotient, including rounded or exact, or both parts | 3 arrays (4 from 128 limbs) | 1–2 | never (up to 65536 bits) | above 2688 bits |
//! | Remainder, `reduce_mod`, `next_multiple_of`, `is_multiple_of` | 3 arrays (5 from 128 limbs) | 0–1 | never (up to 65536 bits) | above 2688 bits |
//! | `gcd`, `lcm`, `checked_lcm` | 4 arrays (5 from 128 limbs, 6 from 658; 0 up to 128 bits) | 1 | never (up to 65536 bits) | above 2048 bits |
//! | `extended_gcd` | 5 arrays (6 from 32 limbs, 9 from 566; 0 up to 128 bits) | 3 | above 58240 bits | above 1600 bits |
//! | `inv_ring` | 3 arrays (0 below 180 limbs; plain fallback: 0) | 1 | never (up to 65536 bits) | above 11456 bits |
//! | `mul_redc`, `checked_mul_redc` | 5 arrays (0 below 32 limbs; plain fallback: 0) | 1 | never (up to 65536 bits) | above 1984 bits |
//! | `square_redc`, `checked_square_redc` | 5 arrays (2 below 43 limbs; plain fallback: 2) | 1 | never (up to 65536 bits) | above 2688 bits |
//! | `neg_mod`, `checked_neg_mod` | 3 arrays (4 from 128 limbs; 0 below 2 limbs) | 1 | never (up to 65536 bits) | above 2688 bits |
//! | `add_mod`, `sub_mod` (and checked forms) | 4 arrays (5 from 128 limbs; 0 below 2 limbs) | 1 | never (up to 65536 bits) | above 2048 bits |
//! | `mul_mod`, `checked_mul_mod` | 4 arrays (5 from 32 limbs, 7 from 64; 0 at 1 limb) | 1 | never (up to 65536 bits) | above 1984 bits |
//! | `inv_mod`, `checked_inv_mod` | 6 arrays (7 from 32 limbs, 10 from 566; 0 up to 128 bits) | 1 | above 52416 bits | above 1344 bits |
//! | `pow_mod`, `checked_pow_mod` | `K + 10` arrays (`K` in `1..=64` by budget; 0 at 0 limbs; up to 18 fixed arrays up to 1024 bits for odd full-width moduli) | 1 | above 7040 up to 8192 bits, above 12480 up to 16384, above 20160 | above 256 bits |
//!
//! Roots of magnitudes that fit in 128 bits use no working space. A square root divides the
//! input in halves, extending the high root with one division and at most one correction.
//! Higher degrees refine the root of the high bits with one or two Newton steps per level
//! and at most one final power comparison. A short root at a large degree is found by
//! trying its bits from the top. When the faster kernels exceed the stack budget, the stack-only
//! forms use two arrays for square roots and four for higher roots. A short operand can still
//! fit the local buffer above a spill width.
//!
//! [`ilog2`](Uint::ilog2), logarithms with a power-of-two base and logarithms decided by their
//! bounds take no working space. Base ten uses bounds from the highest set bit and switches to
//! binary powering at 32 limbs (16 with 128-bit limbs). For other one-limb bases, storages of
//! at most 1024 bits multiply by the largest power of the base that fits in a limb, then by the
//! base itself. Their two fixed arrays stay on the stack even on heap storages and at limit zero.
//!
//! For bases other than ten the binary path requires more than 1024 significant bits. A base of
//! more than one limb also requires the value to reach the same limb threshold as for ten.
//! The leading 64 bits of each operand narrow the bounds, with the precision for a one-limb
//! base chosen from the two bit lengths. At most one exact power comparison remains. Short
//! operands of wider storages and the stack-only fallback use successive products over the
//! significant limbs. The five-array form starts at 63 limbs (31 with 128-bit limbs) once the
//! binary path applies. With 64-bit limbs the array bound passes 1 KiB above 2688 bits, but
//! through 62 limbs the comparison still fits the local buffer.
//!
//! Integer output in power-of-two bases takes no working space. Decimal formatting and
//! collected byte digits need no work allocation for magnitudes through 128 bits. From 32
//! significant working words, conversion by divide and conquer can use eight arrays of the original
//! storage. The words have 64 bits for limbs through 64 bits and 128 bits for larger limbs.
//! Narrow storage must also hold 32 full working words. If the tree exceeds the stack budget,
//! a stack-only call can use repeated division. Where a fixed quotient fits the stack policy,
//! `to_radix_be` and `to_radix_le` use it through 1024 storage bits, `to_str_radix` and
//! `to_base_be` through 512. Signed fixed conversion also takes the magnitude, at most
//! 64 bytes. Other plain `to_base_be` calls divide in the returned buffer itself.
//! `to_base_le` owns its quotient, with a private allocation for a nonzero heap integer
//! even with `triomphe` alone. The table excludes fixed byte buffers
//! of at most 309 bytes and any allocations by the destination, such as `to_string`.
//!
//! Integer text and byte slices are read at most twice. Leading zeros do not increase the
//! working space. Power-of-two radixes pack into the result without a work block. For other
//! radixes, a prefix fitting in 128 bits needs no work block either. A large input can use
//! divide and conquer from 750 storage limbs (375 for 128-bit limbs) when its significant
//! digits can reach that length. On the stack the plain reader uses the result itself.
//! A failed read never allocates a result, but a comparison near the limit can still take
//! temporary working space. An inherent `const fn` and an integer literal always use the stack.
//!
//! Base iterators are consumed once. A nonbinary stream can take a work block after its
//! accumulator or weight exceeds 128 bits. Binary streams use four fixed 64-bit words before
//! needing a wider region. A little-endian stream defers advancing the weight across zeros.
//!
//! Most other operations take more arrays at the same lengths for limbs of 64 bits and fewer,
//! and at about half those lengths for limbs of 128 bits. The last thresholds of `gcd`, `lcm`,
//! `checked_lcm`, `extended_gcd` and `inv_mod`, where the half-GCD steps start, go by the limb.
//! These are 658 limbs of 64 bits for the first three and 566 for the other two, 1160 and 768 of
//! 32 bits, and 329 and 283 of 128 bits. Limbs of 8 and 16 bits take none of these steps, and so at
//! most 5, 6 and 7 arrays.
//!
//! The arithmetic modulo a modulus takes the same working space on `Int` as on `Uint`. `K`, the
//! entries of the window table of `pow_mod`, halves where the table alone would pass the budget, at
//! 64 KiB above 8192 and above 16384 bits, so the widths just above these stay on the stack.
//!
//! [`MontyParams`] holds three inline integers plus the low inverse and length. Its constructor
//! uses stack working space up to that of `mul_mod`. Products, squares and decoding on [`Monty`]
//! and [`ConstMonty`] use the result itself. Powers scan exponents of at most 64 bits bit by bit
//! and longer exponents with a sliding window whose table of up to 16 residues lies on the stack
//! within the table budget (64 KiB by default, 1 KiB on bare metal), also for elements in a heap
//! storage, taking no heap working space. Inversion uses the working space of `inv_mod`. Each heap
//! element stores just its own residue in the pointer.
//!
//! A carrying product returns both halves. At most one small boxed half is staged. Above the
//! row-product threshold a contiguous product may take two arrays of work before the split.
//! Signed products, powers, `gcd` and `extended_gcd` read magnitudes without full-width stack
//! copies, and heap `gcd`, `extended_gcd`, modular (`add_mod`, `sub_mod`, `neg_mod`, `mul_mod`,
//! `pow_mod`, `inv_mod`) and Montgomery (`inv_ring`, `mul_redc`, `square_redc`) operations
//! write their results directly into their allocations. Above `min(512, WORK_STACK)` bytes,
//! checked, strict and borrowed `+`, `-`, `*`, `-x` and `pow`, `checked_lcm`, `inv_mod`,
//! negative-exponent `pow_mod` and integer parsers decide before allocating or compute inside the
//! working space, without an extra result array on the stack. Operators that keep an owned box,
//! and compound assignments, change the box in place; when input and output overlap (products,
//! divisions, remainders and consuming powers), they compute into working space and copy the
//! result back, leaving the operand unchanged on a panic.
//! [`widening_mul`](Uint::widening_mul) reads each operand in 64-bit words. For two array
//! operands of at most 1024 bits each, it can borrow u64 words directly. With matching limbs
//! of another size it can pack both inputs in at most 256 stack bytes when `WORK_STACK` allows.
//! The array count for larger products uses the combined width, including padding, and either
//! operand can select heap work.
//! The signed gcd family can still hold two operand magnitudes on the stack
//! beside their working space. `Sum` and `Product` folds of heap integers keep one accumulator
//! across all items (reusing the first owned box in place) and products at most one working-space
//! block.
//!
//! Division normalizes the borrowed magnitudes directly in working space. A one-limb divisor
//! or a dividend below the divisor needs no scratch. Divisibility returns a boolean. When no
//! quotient is requested, schoolbook division leaves its digits in the normalized dividend.
//! Division by halves needs a separate slice for those digits, at most one array. Above
//! `min(512, WORK_STACK)` bytes, exact division and the next multiple hold an unvalidated result
//! in working space until the check succeeds. Paired division stages at most one box.
//!
//! # Floats
//!
//! [`Float<Exponent, Significand, Encoding, Repr>`](Float) represents binary floating-point
//! numbers of nine standard formats, each with an alias: [`aliases::f16`], [`bf16`],
//! [`aliases::f128`], [`f80`], [`f8e4m3`], [`f8e5m2`], [`f6e2m3`], [`f6e3m2`] and [`f4e2m1`].
//! Seven aliases are re-exported at the crate root; [`aliases::f16`] and [`aliases::f128`] live in
//! [`aliases`] alone so that `use karat::*` never shadows Rust's primitive `f16` and `f128`.
//! `Encoding` is [`Ieee`], [`X87`], [`NanOnly`] or [`FiniteOnly`], and `Repr` is an unsigned
//! native integer (`u8` to `u128`) or an array of unsigned limbs (`[u8; N]` to `[u128; N]`), by
//! default the smallest unsigned native integer that holds the format's bits. Every storage
//! provides the format and value constants, the bits (`to_bits`, `from_bits`, `try_from_bits` and
//! `wrapping_from_bits`), the byte arrays in little-, big- and native-endian order, and IEEE 754
//! classification (`is_nan` to `is_canonical`, `classify`, and `class` returning [`FloatClass`])
//! as `const fn`s, and the single bound `(E, M, C): BinaryFormat` gives generic code every
//! constant in the default storage but `NAN`, the mathematical constants, `INFINITY` and
//! `NEG_INFINITY`, which also need `C: NanEncoding` or `C: InfinityEncoding`.
//! Every storage also provides the sign and the order as `const fn`s, with `PartialEq` and
//! `PartialOrd`, and the traits [`BinaryFloat`], [`FloatNan`] and [`FloatInfinity`] for generic
//! code, implemented for `f32` and `f64` too. Each storage
//! converts from `f32`, `f64` and [`aliases::f128`] in five forms, to the nearest value, rounded
//! in a mode, saturating, checked and exact, and to them, rounds to an integral value in every
//! mode, and steps to the next value up and down, as `const fn`s. A conversion rounds the exact
//! value once, and so does one between any two formats through [`aliases::f128`], which holds
//! every value of every format. [`FloatSource`] converts any float, any native integer or its
//! [`core::num::NonZero`], any [`Uint`], [`Int`] and non-zero integer, and any [`Decimal`] and
//! [`Scaled`] into any float with one rounding; [`DynamicDecimal`] converts with `f32`, `f64`, and
//! every [`Float`] through its explicit exact, shortest, and rounded methods (see
//! [Floats](DynamicDecimal#floats)). [`FloatWidenFrom`] widens a float into the formats
//! that hold every value of its own,
//! checked by the compiler, and [`IntFromFloat`] takes a float into a native integer, or a
//! [`Uint`] or an [`Int`], truncated. The formats that have NaNs add, subtract, multiply, divide
//! and take square roots, with the operators to nearest, ties to even, and with `add_round`,
//! `sub_round`, `mul_round`, `div_round` and `sqrt_round` in every [`RoundingMode`], each result
//! rounded once; `mul_add` and `mul_add_round` multiply and add with one rounding; they have exact
//! and Euclidean remainders, and the mathematical constants, such as
//! [`Float::PI`]; [`FloatNan`] has the arithmetic for generic code. The status forms, such as
//! `div_status`, return a result with the exceptions of IEEE 754 that it raised, as
//! [`FloatExceptions`]. With the `maths` feature these formats have the mathematical functions of
//! IEEE 754 too, from `exp` to `atanh`, `const fn`s that round the exact value once, in every
//! [`RoundingMode`] (see [Mathematical functions](Float#mathematical-functions)). `Display`,
//! `Debug` and the exponent formats write the shortest digits that identify a value in its own
//! format, laid out as those of `f32` and `f64`: an [`aliases::f16`] nearest to 0.1 writes `0.1`.
//! With a precision they write the exact value, rounded once, half to even. `parse` and `FromStr`
//! read a text of any length, rounded once to nearest, and `round_from_str` in every
//! [`RoundingMode`]; a text that cannot be read is a [`ParseFloatError`]. Where a format fills its
//! storage, `from_bits_slice` and `as_bits_slice` view a slice of bits as floats and back without a
//! copy (see [Views](Float#views)).
//!
//! In a database a format of at most 16 bits is a number in [a column of floats](db#floats), and
//! [`CanonicalText`](db::CanonicalText) holds the text of any format.
//!
//! ```
//! use karat::{FloatClass, aliases::f16, bf16, f80};
//!
//! assert_eq!(f16::MAX.to_bits(), 0x7bff);
//! assert_eq!(bf16::ONE.to_le_bytes(), [0x80, 0x3f]);
//! let one_bytes = f80::ONE.to_le_bytes();
//! assert_eq!(f80::from_le_bytes(one_bytes).class(), FloatClass::PositiveNormal);
//! ```
//!
//! [`FloatSlice`] converts whole slices between any two floats, `f32` and `f64` included, as in
//! `weights.cast_from_slice(&floats)`. Each element is what the conversion of the single value
//! gives.
//!
//! # Atomics
//!
//! [`Atomic<T>`](Atomic) provides lock-free atomic integers for [`Uint`] and [`Int`] of 1 to 64
//! bits over a native storage, backed by core's `AtomicU8` to `AtomicU64` and `AtomicI8` to
//! `AtomicI64` wherever `target_has_atomic` holds for that width, with the aliases [`AtomicUint`],
//! [`AtomicInt`], `AtomicU1` to `AtomicU63` and `AtomicI1` to `AtomicI63` (omitting 8, 16, 32 and
//! 64). The cell stores the integer's own representation, so `as_ptr` points to the integer.
//! Bitwise operations, full-width `fetch_add`/`fetch_sub`, and `fetch_max`/`fetch_min` on a storage
//! of 32 bits or more are the cell's own methods; partial-width wrapping arithmetic, partial-width
//! unsigned `fetch_nand`, `fetch_max`/`fetch_min` on a storage of 8 or 16 bits, and
//! `fetch_checked_*`/`fetch_saturating_*` use compare-and-swap loops. With the `portable-atomic`
//! feature, 65 to 128 bits (`AtomicU65` to `AtomicU127`, `AtomicI65` to `AtomicI127`, and
//! `u128`/`i128` storages), and the widths at which core has no compare-and-swap on the target, are
//! in `portable-atomic`'s cells, which may take a global lock (reported by `is_lock_free`); on some
//! targets the final binary has to choose how that crate provides them, as [`Atomic`] describes.
//! [`AtomicDecimal`] provides atomic [`Decimal`] cells over native storages with `fetch_max`,
//! `fetch_min`, `fetch_checked_*` and `fetch_saturating_*` bounded by the decimal type's range.
//! [`AtomicFloat`], with an alias for each format (`AtomicF16`, `AtomicBf16`, `AtomicF80`,
//! `AtomicF128`, `AtomicF8E4M3`, `AtomicF8E5M2`, `AtomicF6E2M3`, `AtomicF6E3M2`, and
//! `AtomicF4E2M1`), holds a [`Float`], and [`AtomicF32`] and [`AtomicF64`] hold the native floats,
//! with `fetch_add`, `fetch_sub`, `fetch_max`, `fetch_min`, `fetch_neg` and `fetch_abs`.
//! `AtomicF80` and `AtomicF128` need the `portable-atomic` feature. [`AtomicBits`] provides atomic [`FixedBits`], sets of flags, with
//! `fetch_and`, `fetch_or`, `fetch_xor` and `fetch_nand`, and with `bit_set`, `bit_clear` and
//! `bit_toggle`, which change one bit and return its previous value. [`Atomic::get_mut`] and
//! [`Atomic::get_mut_slice`] lend the values in atomics, [`Atomic::from_mut`] and
//! [`Atomic::from_mut_slice`] lend values as atomics where the alignments agree, and
//! [`Atomic::from_ptr`] makes an atomic of a pointer, as core's do. With the `serde` feature,
//! `Atomic<T>` serializes and deserializes as `T`. With `schemars` it has the schema of `T`, and
//! with `zeroize` a wipe leaves a zero in it.
//!
//! ```
//! use core::sync::atomic::Ordering;
//!
//! use karat::{AtomicI12, AtomicU7, i12, u7};
//!
//! let hits = AtomicU7::new(u7::new(127));
//! assert_eq!(hits.fetch_add(u7::new(1), Ordering::Relaxed), u7::new(127));
//! assert_eq!(hits.load(Ordering::Relaxed), u7::ZERO);
//! assert_eq!(
//!   AtomicI12::new(i12::MAX).fetch_checked_add(i12::ONE, Ordering::AcqRel),
//!   Err(i12::MAX)
//! );
//! ```
//!
//! # `typenum`
//!
//! The crate re-exports [`typenum`], so no direct dependency is needed. Digit counts are written
//! as its constants, such as `typenum::U8`, or as `typenum::U<8>`. The constants are not
//! re-exported at the crate root, which keeps the root namespace to this crate's own items.
//!
//! # `no_std`
//!
//! The crate is `no_std` without the `std` feature, which is a default feature. The `std` and the
//! `alloc` features are independent: either one gives the heap storages and the forms that return
//! a `Vec` or a `String`, such as `to_str_radix` and `to_radix_be`, and `alloc` gives them to a
//! `no_std` build, through the `alloc` crate. Without `std` or `alloc`, nothing allocates working
//! space on the heap; the crate allocates only in the heap storages, in
//! [working space](#working-space) that goes to the heap, in the iterators of `to_base_le` and
//! `to_base_be`, in those forms, in the boxed iterator that the `quickcheck` feature returns from
//! shrinking, as the `quickcheck` trait requires, and in integrations with other crates. With no
//! feature it never allocates.
//!
//! # Stack
//!
//! An operation on an inline wide integer keeps its result and copies of its operands on the
//! stack, and its working space too wherever the build does not move it to the heap, so the stack
//! that a thread or a task needs grows with the widths that it computes. In a heap storage (`Box`,
//! `Rc`, `Arc`, `triomphe::Arc`), a method or an operator that fails builds no result: sums,
//! products, and powers known not to fit before calculation allocate nothing at all, while
//! operations refused only after calculation (next multiple, exact division, least common multiple,
//! inverse, or products and powers at the border) can take temporary working space from the heap
//! for the call. Results above `min(512, WORK_STACK)` bytes are built directly in their allocation
//! or inside working space without staging an extra result array on the stack, owned operands and
//! compound assignments update a `Box` in place (leaving the target unchanged on a panic), and
//! `Sum` and `Product` keep one accumulator (and products at most one working-space block) across
//! all items.
//! The tables below give, for the main operations at each width, the deepest stack that one call
//! took as measured by CI on `2027-01-02` from the frame sizes that the compiler reports, on
//! `thumbv6m-none-eabi`, `thumbv7em-none-eabihf` and
//! `riscv32imc-unknown-none-elf` (the largest of the three) and on `x86_64-unknown-linux-gnu`. A
//! cycle that halves its operands counts for `ceil(log2(limbs)) + 1` levels. For integer conversion
//! the job follows the larger child down to 32 groups on input and 16 on output, separately counting
//! the arithmetic inside each level. Formatting rows stop where `core::fmt` calls the sink
//! through `&mut dyn Write`. A thread that formats needs the sink's own frames on top of them.
//!
#![doc = include_str!("stack.md")]
//!
//! # `serde`
//!
//! The `serde` feature implements `Serialize` and `Deserialize` for [`Decimal`], [`Scaled`],
//! [`DynamicDecimal`], [`RoundingMode`], the integers [`Uint`], [`Int`], [`NonZeroUint`] and
//! [`NonZeroInt`], their [`Wrapping`] and [`Saturating`] wrappers, [`FixedBits`], [`FixedBytes`],
//! [`FixedHash`], [`Atomic`], which is written and read as its value, and every [`Float`]. The
//! impls are written against `serde_core`, whose traits `serde` re-exports. The feature enables
//! `serde_core` without its default features and works without an allocator. Integer text and byte
//! helpers follow the [working-space limits](#working-space) when `std` or `alloc` is enabled.
//!
//! A fixed [`Decimal`] is written as a string, the text that `Display` writes, and read from a
//! string in the syntax of [`parse`](Decimal::parse), in every format, human-readable or binary.
//! Reading rejects a number, so a decimal never passes through a binary floating-point value, which
//! would change `16.7` to the nearest `f64`. Nor is the coefficient written alone: it depends on
//! the number of fraction digits, and read back into a type with another number it would be off by
//! a power of ten. A [`Scaled`] is written as its text with its scale and read with the scale of
//! the text, in the same way, and a [`DynamicDecimal`] is written via `collect_str` as its exact
//! `Display` string and read only from a string under its default parser limits, preserving both
//! coefficient and scale in human-readable and binary formats alike. A rounding mode is written as
//! its lowercase name, such as `"halfeven"`, and read from a name of any case, with the words of a
//! half mode, and `up` and `05` of `up05`, optionally separated.
//!
//! An integer is written in a form that depends only on its width, its sign and its value, in every
//! format and every storage: up to 128 bits as a number, through the method of the smallest native
//! integer of its sign that holds the width, and above 128 bits as its decimal text. In a
//! human-readable format, a value of up to 64 or of more than 128 bits reads from any integer that
//! the format gives and from a decimal string, and one of 65 to 128 bits from a 128-bit integer, as
//! `u128` reads; in other formats each class reads through its own method. A non-zero integer is
//! written and read as its integer, and zero does not read. [`FixedBits`], [`FixedBytes`], and
//! [`FixedHash`] are written and read as fixed-width `0x` lowercase hexadecimal strings (`0x`
//! followed by `2 * BYTES` digits) in every format, human-readable or binary, and are also
//! accepted by `karat::serde::{fixed_hex, raw_bytes, hex_no_prefix}` (with
//! `karat::serde::{be_bytes, le_bytes}` also accepting [`FixedBits`],
//! `karat::serde::{eip55, eip55_strict}` accepting `FixedHash<U160, R>` under the `eip55` feature,
//! and `karat::serde::base58` accepting [`FixedBytes`] and [`FixedHash`] under the `bs58` feature).
//! The forms, the formats and the limits are in [`serde`](Uint#serde).
//!
//! A float is written in a form that depends only on its format: [`f80`] and [`aliases::f128`] as
//! their shortest text, read from a string alone, since a number arrives as an `f64`, which holds
//! fewer digits, and the formats of 16 bits or fewer as the `f32` that holds the value, read from
//! a number, rounded to the nearest value, or from a string. A number whose rounded value is
//! beyond the finite range is an error. JSON has no infinity and no NaN;
//! `karat::serde::float_text` writes their names. The forms and the limits are in
//! [`serde`](Float#serde).
//!
//! No error that karat builds names the rejected input. When it reads a [`Decimal`], a [`Scaled`],
//! or a [`DynamicDecimal`], every input but a string, such as a number, gets the fixed message
//! `expected a decimal value as a string`, when it reads an integer, every input but an integer or
//! a decimal string gets `expected an integer`, when it reads a [`FixedBits`], a [`FixedBytes`]
//! or a [`FixedHash`], every input but a string gets `expected a hexadecimal string`, and a float
//! gets `expected a floating-point number`, or a fixed message that asks for a string where only a
//! string is read; the fixed
//! message also replaces an error that the format builds from karat's description of the expected
//! input. An error that a format builds without that description, such as ciborium's type errors,
//! passes through as the format wrote it, and so does every other error of the format, such as the
//! end of the input, an I/O error or a missing field. A string that does not parse as a fixed
//! decimal reports its [`ParseError`], one that does not parse as a [`DynamicDecimal`] reports its
//! [`DynamicDecimalError`], an integer that does not fit reports std's error, a number that a
//! float does not take gets the text of its [`FromFloatError`], and a string that of its
//! [`ParseFloatError`], and a
//! [`FixedBits`] string that fails the fixed-width hexadecimal grammar reports the prefix, length,
//! digit or overflow error. A [`FixedBytes`] or [`FixedHash`] string reports its
//! [`ParseBytesError`], such as `hexadecimal string does not match the width` or
//! `hexadecimal string sets bits above the bit width`. This covers numbers, bit arrays, byte
//! sequences and hashes only: reading a rounding mode reports the rejected name and the accepted
//! ones.
//!
//! # Stored values
//!
//! The module [`db`] gives a fixed [`Decimal`] or an integer one form for a column, a key or a
//! file: [`OrderedBytes`](db::OrderedBytes), bytes of a fixed length that sort as the values do,
//! [`CanonicalText`](db::CanonicalText), the one text of a value, which reads in no other spelling,
//! and [`Coefficient`](db::Coefficient), the coefficient of a fixed decimal as an integer. The
//! form depends on the type and the value, and never on the storage. What is no form of the type
//! reads as a [`DbError`](db::DbError). The module needs no feature and no allocator.
//! `CanonicalText` holds a [`Float`] of every format too. A [`DynamicDecimal`] carries a run-time
//! scale and uses PostgreSQL `NUMERIC` directly under
//! [`postgres-types`](#optional-postgres-types-integration) rather than these fixed-width wrappers.
//!
//! # `arbitrary`, `proptest` and `quickcheck`
//!
//! The `arbitrary`, `proptest` and `quickcheck` features implement the `Arbitrary` trait of each
//! crate for [`Decimal`], [`Scaled`], [`DynamicDecimal`] (including `GrowableDecimal`), [`Rounded`],
//! [`Float`], [`RoundingMode`], [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
//! [`FixedBytes`], [`FixedHash`], [`Wrapping`], and [`Saturating`], for fuzzing and property tests.
//! All three draw each family the same way.
//!
//! A fixed [`Decimal`] is an edge value with probability 1/8: zero, one unit in the last place,
//! one when `Integral` is nonzero, `MAX`, or a coefficient of `10^k`, `10^k - 1`, `5 * 10^k` or
//! `15 * 10^k` for a uniform `k`, the last two being rounding ties. Otherwise the number of
//! digits of its coefficient is uniform between one and `Integral + Fraction`, and the coefficient
//! is uniform among the numbers with that many digits, so small amounts, values with few fraction
//! digits and values of full width are all common. With probability 1/4, a uniform number of its
//! trailing digits, fewer than all of them, is then zero, which makes values on a coarser step,
//! such as `64250.50`, frequent. A signed storage gives a nonzero value either sign with equal
//! probability. A [`Scaled`] draws its inner decimal together with a displayed scale uniform in
//! `0..=FRACTION` with probability 7/8, else in `FRACTION..=FRACTION + 8` (capped at `u16::MAX`).
//! A [`DynamicDecimal`] draws digits the same way (for `GrowableDecimal`, capped at `min(DIGITS,
//! 100)`, or `min(DIGITS, 1000)` with probability 1/8) with a scale uniform in `0..=DIGITS` with
//! probability 7/8 and in `-DIGITS..=2 * DIGITS` otherwise (for `GrowableDecimal`, with
//! `min(DIGITS, 100)` in place of `DIGITS`); extreme `i32` scales are left to
//! [`from_parts`](traits::VariableScale::from_parts) so two drawn values can still be added without
//! immediately hitting `OutOfRange`.
//!
//! [`Uint`] and [`Int`] draw zero at 0 bits with no choices read. Otherwise, with probability 1/8
//! they draw an edge value uniform among those that fit (`0`, `1`, `MAX`, plus `MIN` and `-1` for
//! [`Int`], and `2^k`, `2^k - 1`, `2^k + 1`, picking a multiple of 64 for `k` half of the time
//! above 64 bits where one fits, and either sign for [`Int`] where both fit); with probability 1/8
//! above 64 bits they draw each 64-bit word independently as zero, all ones, or uniform (one third
//! each) to exercise long carries; and otherwise they pick a uniform bit length in `1..=Bits`
//! (`1..=Bits - 1` for the magnitude of an [`Int`] of two bits or more, then either sign) with the
//! top bit set and lower bits uniform. [`NonZeroUint`] and [`NonZeroInt`] use the same draw and map
//! zero to `1` (or `-1` at one signed bit). [`Wrapping<T>`](Wrapping) and
//! [`Saturating<T>`](Saturating) delegate to `T`.
//!
//! A float, too, is drawn the same way by all three. With probability 1/8 it is an edge value of
//! its format, with either sign: zero, the smallest or the largest subnormal number, the smallest
//! normal one, one, the largest number, or the default NaN or the infinity of a format that has
//! them. Otherwise its bits are uniform, so that every encoding of the format can occur. The
//! exponent of a number is then uniform over the whole range of the format, so two numbers of
//! [`f80`] or [`aliases::f128`] are rarely of similar size. Half of the uniform patterns of [`f80`]
//! would be encodings that the x87 does not support; seven in eight patterns get the integer bit
//! that their exponent asks for, and a pseudo-denormal is one of the edge values.
//!
//! The `arbitrary` feature reads each choice through `Unstructured::int_in_range`: zero bytes for
//! one value, one byte for up to 256 values, two bytes for up to 65,536 values, and so on. Once
//! the input runs out, every choice is the first one, so empty data gives zero (or `1` / `-1` for
//! non-zero integers, `+0` for floats, `Down` for `RoundingMode`). The same holds for the
//! `proptest` feature under `RngAlgorithm::PassThrough`, whose generator returns zeros once its
//! seed is used up. `int_in_range` maps the bytes to a choice by their remainder, which makes the
//! choices only nearly uniform. As for `arbitrary` itself, which bytes give which value is not
//! stable and may change in any release.
//!
//! ```
//! # #[cfg(feature = "arbitrary")]
//! # {
//! use arbitrary::{Arbitrary, Unstructured};
//! use karat::{
//!   Decimal,
//!   typenum::{U8, U10},
//! };
//!
//! type Price = Decimal<U10, U8>;
//!
//! // Bytes from a fuzzer.
//! let bytes = [3, 17, 4, 2, 9, 9, 1, 3, 5, 8, 0, 6];
//! let price = Price::arbitrary(&mut Unstructured::new(&bytes)).unwrap();
//! assert_eq!(price.to_string().parse(), Ok(price));
//! # }
//! ```
//!
//! The `proptest` and `quickcheck` features shrink a failing fixed decimal by decimal truncation:
//! they try zero, then the magnitude of a negative value, then the value truncated toward zero to
//! its first digit, its first two digits, and so on, and continue from the first candidate that
//! fails. They stop at a failing value none of whose candidates fail, which is not necessarily the
//! smallest failing value. [`Scaled`] shrinks its inner decimal first and then its displayed scale
//! toward zero. [`DynamicDecimal`] and `GrowableDecimal` try zero at scale 0, the positive
//! magnitude of a negative value, the same coefficient at scale 0, and then prefixes of `1, 2, ...`
//! digits with the scale lowered by the dropped digits. A rounding mode shrinks toward
//! [`RoundingMode::Down`], which truncates.
//!
//! For [`Uint`] and [`Int`], `quickcheck` yields `quickcheck`'s own integer sequence (`0`, then
//! `|x|` for a value below `-1` when it fits, then `x - x/2`, `x - x/4`, ... toward `x`,
//! terminating cleanly at `MIN`), while `proptest` performs an overflow-free binary search toward
//! zero (by magnitude for [`Int`], keeping its sign), converging to the exact failing threshold.
//! Each step halves what is left, and `proptest` stops after `max_shrink_iters` steps, 1,024 by
//! default, so integers of more than about a thousand bits need a higher limit to get there.
//! `quickcheck` has no such limit and starts over from each value that fails: a test that fails
//! from some value on runs about `Bits² / 4` more times, 16,000 at 256 bits and 4 million at 4,096,
//! so `proptest` is the better choice for very wide integers.
//! [`NonZeroUint`] and [`NonZeroInt`] use the same shrinking without zero, toward `1` or `-1`, and
//! [`Wrapping`] and [`Saturating`] delegate to their inner type.
//! [`FixedBits`], [`FixedBytes`], and [`FixedHash`] draw structured boundary values (`ZERO`,
//! `!ZERO`, single-bit flags, `0x55..`/`0xaa..`, and leading/trailing zero-byte prefixes) with
//! probability 1/8 and uniform canonical bits or bytes with probability 7/8, shrinking by clearing
//! trailing non-zero bytes and bits toward zero. The `proptest` feature enables the `std` feature
//! of `proptest` and adds the module `karat::proptest`, with the strategies and value trees for
//! decimals (`Decimal`, `Scaled`, `DynamicDecimal`, `Rounded`), integers (`Uint`, `Int`), bits,
//! bytes, hashes, and floats.
//!
//! They shrink a failing float toward zero, and a number toward few significant bits and toward
//! one. They try `+0`; for a NaN the default NaN, and for an infinity `+∞` and the largest number
//! of its sign; for a number the highest set bit of its significand alone, the two highest, and so
//! on, then its magnitude, and then the exponent 0 and exponents ever nearer to its own. `proptest`
//! does not try a value again that has passed, and `quickcheck` starts over from each value that
//! fails. The value that they stop at is not necessarily the simplest one that fails.
//!
//! ```
//! # #[cfg(feature = "proptest")]
//! # {
//! use karat::{
//!   Decimal, RoundingMode,
//!   typenum::{U8, U10},
//! };
//! use proptest::prelude::*;
//!
//! type Price = Decimal<U10, U8>;
//!
//! proptest!(|(price in any::<Price>(), mode in any::<RoundingMode>())| {
//!   let tick: Price = "0.01".parse().unwrap();
//!   if let Ok(rounded) = price.quantize(&tick, mode) {
//!     prop_assert!(rounded.is_multiple_of(&tick));
//!   }
//! });
//! # }
//! ```
//!
//! ```
//! # #[cfg(feature = "proptest")]
//! # {
//! use karat::bf16;
//! use proptest::prelude::*;
//!
//! // Every number of `bf16` is an `f32`, and comes back from it.
//! proptest!(|(x in any::<bf16>())| {
//!   prop_assume!(!x.is_nan());
//!   prop_assert_eq!(bf16::from_f32(x.to_f32()).to_bits(), x.to_bits());
//! });
//! # }
//! ```
//!
//! The `quickcheck` feature boxes the iterator that shrinking returns, as the `quickcheck` trait
//! requires.
//!
//! ```
//! # #[cfg(feature = "quickcheck")]
//! # {
//! use karat::{
//!   Decimal,
//!   typenum::{U8, U10},
//! };
//! use quickcheck::QuickCheck;
//!
//! type Price = Decimal<U10, U8>;
//!
//! fn cancels(price: Price) -> bool {
//!   price.checked_add(&-price) == Some(Price::ZERO)
//! }
//!
//! QuickCheck::new().quickcheck(cancels as fn(Price) -> bool);
//! # }
//! ```
//!
//! The three frameworks use `std`, so these features need a target that has it, and none of them
//! turns on the `std` or the `alloc` feature of this crate.
//!
//! # Optional Web3 codecs (`eip55` and `bs58`)
//!
//! The `eip55` and `bs58` features are pure `no_std` and turn on neither `std` nor `alloc`:
//!
//! - `eip55` enables Keccak-256 EIP-55 mixed-case address encoding (`to_eip55` returning a
//!   stack-allocated `Eip55Address`, plus `to_eip55_string` under `std` or `alloc`) and strict or
//!   lenient parsing (`from_eip55_str`, `from_eip55_str_lenient`, `ParseEip55Error`) on
//!   `FixedHash<U160, R>`, plus `karat::serde::{eip55, eip55_strict}` when `serde` is also enabled.
//! - `bs58` enables Base58 formatting (`fmt_base58` returning `Base58Display`, plus
//!   `to_base58_string` under `std` or `alloc`) and exact-width big-endian parsing
//!   (`from_base58_str`, `ParseBase58Error`) on [`FixedBytes`] and [`FixedHash`], plus
//!   `karat::serde::base58` when `serde` is also enabled. This is plain Base58, without the version
//!   and the checksum of Base58Check, which the addresses of Bitcoin and Tron have.
//!
//! Only the functions and the modules of `eip55` check the EIP-55 checksum of an address:
//! `FromStr`, [`h!`] and the default of `serde` read digits of either case.
//!
//! # Static rounding policy (`Rounded`) and optional `maths`
//!
//! [`Rounded<D, P>`](Rounded) wraps a [`Decimal`] or [`Scaled`] decimal with a type-level
//! [`RoundingPolicy`] (`P` in [`Up`], [`Down`], [`Ceiling`], [`Floor`], [`HalfUp`], [`HalfDown`],
//! [`HalfEven`], [`Up05`]) to opt into closed rounding `*`, `/`, `%`, `Product`, and compound
//! assignments under `P::MODE`.
//!
//! The `maths` feature is pure `no_std` with zero external dependencies and turns on neither `std`
//! nor `alloc`. It adds `sqrt`, `powi`, `powu`, `powd`, `powf`, `exp`, `exp_m1`, `ln`, `log10`,
//! `log2`, `sin`, `cos`, `tan`, `sin_cos`, and mathematical constants (`checked_pi`, `checked_tau`,
//! `checked_e`, `checked_ln2`, `checked_ln10`, `checked_sqrt2`) across all 1–308 digits and every storage on
//! [`Decimal`], [`Scaled`], [`Rounded`], and via the sealed `DecimalMaths` trait. Those of
//! [`Float`] are described [there](Float#mathematical-functions), with the sealed trait
//! `FloatMaths`, which has them for `f32` and `f64` too.
//!
//! Every function returns the exact result, rounded once under the mode. An evaluation has a proved
//! bound of its error, and where the bound leaves more than one rounding, the function is evaluated
//! again with twice the precision, up to 5,120 bits, about 1,000 more than any known operand needs.
//! All of it is on the stack, and a repeated evaluation, which few operands take, uses up to about
//! four times the stack of the longest first one.
//!
//! # Optional `num-traits` and `rand` integrations
//!
//! Both `num-traits` (`0.2`) and `rand` (`0.10`) are pure `no_std` optional features that turn on
//! neither `std` nor `alloc`; `std` forwards `num-traits?/std` and `rand?/std`, and `alloc`
//! forwards `rand?/alloc`.
//!
//! ## `num-traits`
//!
//! Every trait is implemented over every storage, inline and heap, but for the constants of
//! `ConstZero` and `ConstOne` and the casts of `AsPrimitive`, which need an inline one:
//!
//! - [`Uint`] and [`Int`] have `Zero`, `ConstZero`, `One`, `ConstOne`, `Bounded`, `Num`, `Unsigned`
//!   or `Signed`, `Checked*`, `Euclid`, `CheckedEuclid`, `Saturating`, `Saturating*`, `Wrapping*`,
//!   `Pow<u32>`, `ToPrimitive`, `FromPrimitive`, and `AsPrimitive` in both directions, also between
//!   widths and signs.
//! - [`Wrapping`] and [`Saturating`] over them have `Zero`, `ConstZero`, `One`, `ConstOne`,
//!   `Bounded`, `Num`, `Unsigned` or `Signed`, the wrapping or the saturating arithmetic,
//!   `Pow<u32>`, `ToPrimitive`, and `FromPrimitive`.
//! - Bare [`Decimal`] and [`Scaled`] have the traits that do not require an in-type `*`: `Zero`,
//!   `ConstZero`, `Bounded`, `CheckedAdd`, `CheckedSub`, `CheckedNeg`, `Saturating`,
//!   `SaturatingAdd`, `SaturatingSub`, `ToPrimitive`, and `FromPrimitive`.
//! - [`Rounded`] adds `One`, `ConstOne`, `Num`, `Unsigned` or `Signed`, `CheckedMul`, `CheckedDiv`,
//!   `CheckedRem`, and `SaturatingMul`, and with the `maths` feature `Pow<u32>`, which rounds the
//!   exact power once under the policy. The free functions `num_traits::pow` and
//!   `num_traits::checked_pow` multiply [`Rounded`] values, and so round at each step.
//! - [`DynamicDecimal`] implements `One` (and `ConstOne` on inline storages), `CheckedAdd`,
//!   `CheckedSub`, `CheckedMul`, `CheckedRem`, and `CheckedNeg` on signed rows. `Zero` and
//!   `ConstZero` are intentionally omitted because `0 @ 0` is not an additive identity across
//!   scales (`1e2 + 0` requires three digits and fails at `D = 2`); `CheckedDiv`, `Num`, `Signed`,
//!   `Saturating*`, `ToPrimitive`, and `FromPrimitive` are likewise omitted so rounding and
//!   division remain explicit.
//! - [`Float`] has `Bounded`, `TotalOrder`, `ToPrimitive`, `FromPrimitive`, `NumCast`, and
//!   `AsPrimitive` in both directions, also between two formats. The formats whose encoding has a
//!   NaN add `Zero`, `ConstZero`, `One`, `ConstOne`, `Num`, `Signed`, `Inv`, `MulAdd`,
//!   `MulAddAssign`, `Euclid`, and `FloatConst`: the operators, methods and constants of [`Float`]
//!   under the names of the traits. The free function `num_traits::pow` multiplies, and so rounds
//!   at each step. With the `maths` feature these formats have `Pow<i32>` and `Pow` by a float of
//!   their own type, the exact power rounded once, and those with infinities `FloatCore`. With
//!   `std` besides, the latter have `num_traits::Float` too, and through it `Real`.
//!
//! `One`, `Num`, `Unsigned` and `Signed` are on the types that hold one: they need 1 bit for
//! [`Uint`], 2 for [`Int`], and one integral digit for [`Rounded`]. On [`Float`] they need a format
//! with arithmetic.
//!
//! `Num::from_str_radix` takes a radix from 2 to 36 for the integers. 10 is the only radix of
//! [`Rounded`] and [`Float`], and any other is an error: [`ParseErrorKind::InvalidSyntax`] for the
//! first and [`ParseFloatErrorKind::UnsupportedRadix`] for the second.
//!
//! Where `MulAdd` is in scope, `x.mul_add(a, b)` on a [`Float`] is the method of the trait, which
//! takes its operands by value. `Float::mul_add(&x, &a, &b)` is that of the type, with the same
//! result. It is the same with `FloatCore` and `num_traits::Float`: in the scope of the second,
//! `x.powf(y)` takes `y` by value.
//!
//! These traits are left out:
//!
//! - `NumCast` is on [`Float`] alone. It converts through `ToPrimitive`, whose widest integers have
//!   128 bits, so a wider value would lose digits or be refused. The casts of this crate, such as
//!   [`CheckedCastFrom`] and [`WidenFrom`], take every width. A [`Float`] rounds a native number
//!   once, but a source that needs more than a 128-bit integer or an `f64` is cut or rounded on
//!   the way. [`Float::round_from`] rounds its source once.
//! - `FloatCore` and `num_traits::Float` are on [`Float`] alone, and need the `maths` feature: both
//!   have `powi`, which rounds the exact power once. The second needs `std` too, since `num-traits`
//!   has it only with `std` or `libm`. [`f8e4m3`] has neither, because it has no infinity, from
//!   which a search for a minimum starts.
//! - `Unsigned` and the `Checked*`, `Wrapping*` and `Saturating*` traits are not on [`Float`], as
//!   they are not on `f32`: an overflow gives an infinity or a NaN.
//! - `WrappingShl` and `WrappingShr` are not on [`Wrapping`]. They require shifts by a `usize`, and
//!   those of the wrapper take a `u32`.
//! - `Zero` and `ConstZero` are not on [`FixedBits`], [`FixedBytes`] and [`FixedHash`]. They
//!   require `Add`, which bits and bytes do not have.
//!
//! These conversions change the value, and the other ones give the exact value or `None`:
//!
//! | Conversion | Of or into | Rule | Example |
//! |---|---|---|---|
//! | `ToPrimitive::to_i8` to `to_usize` | [`Decimal`], [`Scaled`], [`Rounded`], [`Float`] | drops the fraction, whatever the policy | 9.99 is 9; -0.99 is 0, also as a `u8` |
//! | `ToPrimitive::to_f32`, `to_f64` | every type but [`Float`] | the nearest float, or `None` where that is infinite | 0.1 is `0.1f64` |
//! | `ToPrimitive::to_f32`, `to_f64` | [`Float`] | the nearest float, an infinity beyond its range, and never `None` | the largest [`f80`] is `f64::INFINITY` |
//! | `FromPrimitive::from_f32`, `from_f64` | [`Uint`], [`Int`] | drops the fraction | 42.75 is 42; -0.9 is 0 |
//! | `FromPrimitive::from_f32`, `from_f64` | [`Decimal`], [`Scaled`] | rounds the exact value of the float `HalfEven` | with two fraction digits, `1.005f64`, which is below 1.005, is 1.00, and 0.004 is 0.00 |
//! | `FromPrimitive::from_f32`, `from_f64` | [`Rounded`] | rounds the exact value of the float under the policy | with two fraction digits, 1.125 is 1.13 under [`Up`] |
//! | `AsPrimitive` | [`Uint`], [`Int`] | wraps, and from a float saturates, as `as` does | 300 is 44 as a [`u7`]; NaN is 0 |
//! | `AsPrimitive` | [`Float`] | into an integer drops the fraction and saturates, as `as` does; into a float gives the nearest value, as [`Float::cast`] does | 300 is 255 as a `u8`; NaN is 0 |
//! | `FromPrimitive`, `NumCast` | [`Float`] | the nearest value, ties to even; beyond the range an infinity, or `None` in a format without infinities; `None` too for an infinity or a NaN that the format does not have | 65520 is an infinity in an [`f16`](aliases::f16); 465 is `None` in an [`f8e4m3`] |
//!
//! These methods panic. The others do not, and the operators that a trait requires panic as they do
//! without it:
//!
//! | Method | On | Panics where |
//! |---|---|---|
//! | `Num::from_str_radix` | [`Uint`], [`Int`], [`Wrapping`], [`Saturating`] | the radix is not from 2 to 36 |
//! | `Euclid::div_euclid`, `rem_euclid`, `div_rem_euclid` | [`Uint`], [`Int`] | the divisor is zero, or `MIN` is divided by -1 |
//! | `Pow::pow` | [`Uint`], [`Int`] | the power is out of range and `overflow-checks` is on; it wraps otherwise |
//! | `Signed::abs` | [`Int`] | the value is `MIN` and `overflow-checks` is on; it is `MIN` otherwise |
//! | `Signed::abs_sub` | [`Int`] | the difference is out of range and `overflow-checks` is on; it wraps otherwise |
//! | `Signed::abs_sub` | [`Rounded`] | the difference is out of range, in every build |
//! | `Pow::pow` | [`Rounded`] | the rounded power is out of range, in every build |
//! | `clamp` of `FloatCore` and `num_traits::Float` | [`Float`] | the minimum is above the maximum, or one of them is a NaN, in every build |
//! | `integer_decode` of `FloatCore` and `num_traits::Float` | [`Float`] | a number of an [`f128`](aliases::f128) has more than 64 significant bits, as 0.1 has; `num_rational::Ratio::from_float` and the hash of `ordered_float::OrderedFloat` call it |
//!
//! ## `rand`
//!
//! `StandardUniform` samples [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`],
//! [`FixedBytes`], [`FixedHash`], [`Decimal`], [`Wrapping`], [`Saturating`], and [`Rounded`]: each
//! value of the type has the same probability, for a decimal each one from `MIN` to `MAX`. The
//! samplers of the module `karat::rand` (`UniformUint`, `UniformInt`, `UniformDecimal`,
//! `UniformDynamicDecimal`, `UniformWrapping`, `UniformSaturating`, and `UniformRounded`) sample a
//! range of the integers, the decimals (including [`DynamicDecimal`] and `GrowableDecimal`) and
//! their wrappers, also without a bias, for `Uniform` and `random_range`. An empty range is an
//! error of `Uniform` and a panic of `random_range`, as for the native integers.
//!
//! For [`DynamicDecimal`] and `GrowableDecimal`, a range brings both bounds to `max(low.scale(),
//! high.scale())` exactly, samples every multiple of that unit uniformly without a bias, and
//! returns the result at that scale; a bound that has more than `D` digits at that scale gives
//! `Error::NonFinite`. `StandardUniform` is intentionally omitted for [`DynamicDecimal`] and
//! `GrowableDecimal` because a run-time `i32` scale has no useful distribution over every value —
//! use explicit ranges instead.
//!
//! A [`Float`] is sampled as `rand` samples an `f32`, in every format and storage.
//! `StandardUniform` gives one of the multiples of `2^-n` from 0 to `1 - 2^-n`, each with the same
//! probability, `OpenClosed01` one from `2^-n` to 1, and `Open01` one of the odd multiples between
//! 0 and 1. `n` is the precision of the format, or less where the format has no number so small:
//!
//! | | [`f16`](aliases::f16) | [`bf16`] | [`f80`] | [`f128`](aliases::f128) | [`f8e4m3`] | [`f8e5m2`] | [`f6e2m3`] | [`f6e3m2`] | [`f4e2m1`] |
//! |---|---|---|---|---|---|---|---|---|---|
//! | `n` | 11 | 8 | 64 | 113 | 4 | 3 | 3 | 3 | 1 |
//!
//! With few bits the grid is coarse, and the mean of `StandardUniform`, `1/2 - 2^-(n + 1)`, is
//! visibly below one half: 0.4375 for three bits, and 0.25 for an [`f4e2m1`], whose samples are 0
//! and 0.5.
//!
//! A range of floats, whose sampler is `UniformFloat`, takes a number that is uniform between the
//! ends and rounds it into the format, so it reaches the small values too. `low..high` rounds
//! toward negative infinity: a value comes as often as the gap above it is wide, and `high` never
//! comes. `low..=high` rounds to nearest, ties to even, and each end comes with half a gap. A zero
//! is `+0`.
//!
//! A bound that is a NaN or an infinity is the error `NonFinite` of `Uniform` and a panic of
//! `random_range`, and so is a range whose width is an infinity in [`f128`](aliases::f128), such as
//! that from `MIN` to `MAX` of [`f80`].
//!
//! One state of a generator gives the same value in every storage of a type, and the same [`Float`]
//! on every target. The sequence can change in any release.
//!
//! # Optional `alloy-rlp` integration
//!
//! With `alloy-rlp` 0.3, [`Uint`], [`NonZeroUint`] and a [`Wrapping`] or [`Saturating`] of a
//! [`Uint`] encode as Ethereum scalars, most significant byte first, with no leading zero.
//! Zero is the empty string (`0x80`). [`FixedBytes`], [`FixedHash`] and [`FixedBits`] keep all
//! `BYTES` in big-endian order. A single byte below `0x80` stands alone in either encoding.
//! The dependency links `alloc` in `no_std`. The feature does nothing without atomic pointers.
//! Give `encode` room for `length()` bytes. A fixed-capacity `BufMut` can panic if it fills up.
//!
//! `Decodable::decode` consumes exactly one string on success and leaves the input unchanged on
//! **every** error, including a malformed header. It reports `LeadingZero` for a padded scalar,
//! `Overflow` for excess bits, `UnexpectedLength` for the wrong fixed length, and
//! `Custom("non-zero integer cannot be zero")` for an empty nonzero scalar.
//!
//! ```
//! # #[cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr"))]
//! # {
//! use alloy_rlp::{Decodable, encode};
//! use karat::{FixedBits, u256};
//! assert_eq!(encode(u256::ONE), [1]);
//! assert_eq!(encode(FixedBits::from_uint(u256::ONE)).len(), 33);
//! let mut input = &[0x80, 1][..];
//! assert_eq!(u256::decode(&mut input).unwrap(), u256::ZERO);
//! assert_eq!(input, &[1]);
//! # }
//! ```
//!
//! # Optional `subtle` integration
//!
//! Karat's arithmetic, parsing and text formatting are **not constant-time**. The traits of
//! `subtle` 2 do not make them so. They work in `no_std` without an allocator. Builds with debug
//! assertions can scan for a nonzero limb and are outside the timing claim.
//!
//! [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`], [`FixedBytes`] and
//! [`FixedHash`] implement `ConstantTimeEq`. [`Uint`] also implements `ConstantTimeGreater` and
//! `ConstantTimeLess`. Each operation visits the whole storage in an order fixed by its type.
//! Check the optimized instructions for the compiler and target you use. Neither the compiler
//! nor the processor guarantees constant time.
//!
//! [`Uint`], [`NonZeroUint`], [`FixedBits`], [`FixedBytes`] and [`FixedHash`] implement
//! `ConditionallySelectable` when `Copy`. Signed integers omit it because `subtle` would also
//! give them `ConditionallyNegatable`, whose variable-time negation panics at `MIN` with overflow
//! checks even for a false choice. Use `cast_unsigned` to select between unsigned bit patterns.
//!
//! The inherent `ct_eq` of byte strings and hashes returns `bool`. Name the trait for a `Choice`.
//! For generic storage, `a.ct_eq(b)` is ambiguous with both `FixedByteSeq` and `ConstantTimeEq`.
//!
//! ```
//! # #[cfg(feature = "subtle")]
//! # {
//! use karat::{B256, H256};
//! use subtle::{Choice, ConstantTimeEq};
//! let bytes = B256::ZERO;
//! let hash = H256::ZERO;
//! let a: Choice = ConstantTimeEq::ct_eq(&bytes, &bytes);
//! let b: Choice = ConstantTimeEq::ct_eq(&hash, &hash);
//! assert!(bool::from(a & b));
//! # }
//! ```
//!
//! # Optional `num-bigint` integration
//!
//! `num-bigint` 0.5 links `alloc` in `no_std`. Owned and borrowed integers convert exactly.
//! `BigInt` takes either sign by `From`. `BigUint` takes unsigned values by `From` and signed ones
//! by `TryFrom`. Both accept the nonzero types too. [`Uint`] and [`Int`] take either big integer
//! by `TryFrom`, checking its bit count before copying digits. Out-of-range values give the same
//! [`TryFromIntError`](core::num::TryFromIntError) as a native integer conversion. For a
//! [`Decimal`] convert its coefficient, and for a [`Float`] its bits.
//!
//! ```
//! # #[cfg(feature = "num-bigint")]
//! # {
//! use karat::{i7, u7};
//! use num_bigint::BigInt;
//! let n = BigInt::from(i7::MIN);
//! assert_eq!(i7::try_from(&n), Ok(i7::MIN));
//! assert_eq!(u7::try_from(n), Err(u8::try_from(-1i8).unwrap_err()));
//! # }
//! ```
//!
//! # Optional `rkyv` integration
//!
//! **An archive that passes `rkyv::access` can still hold an invalid price. Call `checked()?`
//! before using it.** Access checks the structure. `ArchivedValue::checked` checks the value
//! without allocating. `ArchivedValue::try_to_native` and `rkyv` deserialization check it too.
//!
//! ```
//! # #[cfg(feature = "rkyv")]
//! # {
//! use karat::{ArchiveError, Decimal, typenum::U2};
//! use rkyv::{Archived, api::low::access, rancor::Failure};
//!
//! type Price = Decimal<U2, U2, i16>;
//! // This passes access. The coefficient 10,000 is too large for a four-digit price.
//! let bad = access::<Archived<Price>, Failure>(&[0x10, 0x27]).unwrap();
//! assert_eq!(bad.checked().unwrap_err(), ArchiveError::Coefficient);
//! assert_eq!(bad.try_to_native(), Err(ArchiveError::Coefficient));
//!
//! fn exceeds(raw: &Archived<Price>, limit: Price) -> Result<bool, ArchiveError> {
//!   let price = raw.checked()?;
//!   Ok(price > limit)
//! }
//! assert!(exceeds(bad, Price::ZERO).is_err());
//! let good = access::<Archived<Price>, Failure>(&[0xd2, 0x04]).unwrap();
//! assert_eq!(*good, Price::from_repr(1234).unwrap());
//! assert!(exceeds(good, Price::ZERO).unwrap());
//! # }
//! ```
//!
//! Put the archive or checked view on the left when comparing with a native value. For
//! `raw: &Archived<Price>`, write `*raw == expected` or `raw.checked()? > limit`. The `?`
//! propagates a validation error. This direction lets a native `price` determine the type of
//! `text.parse()` in `price == text.parse().unwrap()`.
//!
//! `rkyv` 0.8 with bytecheck works in `no_std` without an allocator via `rkyv::api::low`.
//! `alloc` and `std` independently forward to the dependency and make its high-level API
//! available. The feature uses zerocopy derives internally. It enables neither the native
//! `zerocopy` integration nor a particular archive format setting.
//!
//! Every field has alignment one. Integers, fixed bytes, hashes, bits, fixed-storage decimals,
//! scales and rounding modes have the same bytes as Borsh and SCALE. Integers and [`FixedBits`]
//! use `ceil(BITS / 8)` little-endian bytes. High bits are zero or copies of the sign. The
//! nonzero types also reject zero. [`FixedBytes`] and [`FixedHash`] use that many big-endian
//! bytes. Zero bits take no bytes. [`Decimal`] uses its full inline coefficient width,
//! little-endian, and checks the digit bound. [`Scaled<Decimal>`](Scaled) adds a little-endian
//! `u16`. Fixed-width [`DynamicDecimal`] writes its full-width little-endian coefficient, in two's
//! complement if its storage is signed, followed by `scale: i32` little-endian, checks the digit
//! bound on validation, exposes `CheckedValue::scale()`, and compares and hashes by numeric value
//! in agreement with the native `Ord` and `Hash` (so `1.5` and `1.50` compare equal and hash
//! identically). One `(coefficient, scale)` pair has one encoding, whereas equal numeric values can
//! have different bytes (`1.5` and `1.50`): call
//! [`normalize()`](traits::VariableScale::normalize) before bytes are hashed, signed, or compared.
//! `GrowableDecimal` is intentionally omitted because an `ArchivedValue` has a fixed width and
//! holds no pointer; archive its text or its `borsh` bytes instead. [`RoundingMode`] takes one
//! byte, 0 through 7 in declaration order.
//!
//! [`Float`] preserves the exact encoding, including NaN payloads and all x87 encodings,
//! in `ceil(BITS / 8)` little-endian bytes with zero high bits. Borsh rejects NaNs and normalizes
//! x87 pseudo-denormals, while `rkyv` preserves both for the same bit-exact round trips as
//! `f32` and `f64`.
//!
//! [`Rounded`], [`Wrapping`] and [`Saturating`] take exactly the bytes of an archivable karat
//! value inside them.
//! Among fixed storages, limb size, excess capacity and heap ownership change no bytes (the
//! variable-length encoding of `Growable` is not that of a fixed storage). Changing a decimal's
//! coefficient width changes its layout. A shared pointer is read back as a fresh value.
//! Serializing a wide field can use stack space proportional to its archived width.
//!
//! Choose the schema and frame each record separately. `access` locates the root at the end
//! of the buffer. Other fields can depend on the format settings of `rkyv`. A checked borrow
//! offers native comparisons, formatting, and ordering and hashing where the native type
//! supports them. Raw archives have only partial comparisons and debug formatting. They
//! cannot serve directly as ordered or hashed keys and have no setter through `Seal`.
//!
//! # Optional `parity-scale-codec` integration
//!
//! For every fixed storage, SCALE (`parity-scale-codec` 3, `no_std` with `alloc`) uses the Borsh
//! layout below. Integers of 8, 16, 32, 64 and 128 bits match the native SCALE integers.
//! [`FixedBits`] is little-endian, [`FixedBytes`] and [`FixedHash`] big-endian. A [`Scaled`]
//! decimal appends its two-byte little-endian scale, and fixed-width [`DynamicDecimal`] appends
//! its four-byte little-endian `i32` scale. `GrowableDecimal` uses SCALE's encoding of
//! `(bool, Vec<u8>, i32)` (`sign: u8`, magnitude byte length as `Compact<u32>`, minimal
//! little-endian magnitude bytes with a non-zero last byte, and `scale: i32` little-endian),
//! differing from Borsh in the length prefix alone; decoding checks the sign, digit capacity, and
//! `input.remaining_len()` before allocating. When the input length is unknown, the memory that is
//! taken grows with the bytes that arrive and not with the length that the input claims: in this
//! release at most 4 KiB, or three times the bytes that have arrived if that is more. For
//! [`DynamicDecimal`] (fixed and `Growable`), one `(coefficient, scale)` pair has one encoding,
//! whereas equal numeric values can have different bytes (`1.5` and `1.50`): call
//! [`normalize()`](traits::VariableScale::normalize) before bytes are hashed, signed, or compared.
//! [`Float`] is excluded because `Encode` cannot reject a NaN.
//! There is no `Compact` implementation. Convert an unsigned value of at most 128 bits to a
//! native unsigned integer first for compact encoding.
//!
//! Every fixed storage supports `Encode`, `Decode`, `DecodeWithMemTracking` and `MaxEncodedLen`;
//! `GrowableDecimal` implements `Encode`, `Decode` and `DecodeWithMemTracking` without
//! `MaxEncodedLen`.
//! Karat implements `EncodeLike<Self>` only, even when two storages give identical bytes.
//! For a fixed storage, the reader checks padding, sign extension, nonzero values and decimal
//! bounds before allocating the result; the block of a `GrowableDecimal` grows as its bytes arrive.
//! A boxed value counts toward the depth limit even if the box holds zero bytes. `using_encoded`
//! can use a stack buffer the size of the inline storage, or a heap block for a long
//! `GrowableDecimal`. Use `encode_to` to stream wide integers. For untrusted collections, bound the
//! element count separately, especially for zero-bit values that consume no input.
//!
//! ```
//! # #[cfg(feature = "parity-scale-codec")]
//! # {
//! use karat::{Int, typenum::U9};
//! use parity_scale_codec::{Decode, Encode};
//! assert_eq!(Int::<U9>::MIN.encode(), [0, 0xff]);
//! assert!(Int::<U9>::decode(&mut &[0, 1][..]).is_err());
//! # }
//! ```
//!
//! # Optional `ndarray` integration
//!
//! `ndarray` 0.17 links `alloc` in `no_std`. The feature does nothing without atomic pointers.
//! Arrays can hold any `Clone` element. `ScalarOperand` lets [`Uint`], [`Int`], [`Decimal`],
//! [`Scaled`], [`DynamicDecimal`] (including `GrowableDecimal`), [`Rounded`], [`Wrapping`],
//! [`Saturating`] and [`Float`] appear on the right of an elementwise operator. The element must
//! support that operator. For decimal multiplication choose a rounding policy with [`Rounded`].
//!
//! ```
//! # #[cfg(all(feature = "ndarray", target_has_atomic = "ptr"))]
//! # {
//! use karat::{Decimal, HalfEven, Rounded, dec, typenum::{U2, U8}};
//! use ndarray::arr1;
//! type Price = Rounded<Decimal<U8, U2>, HalfEven>;
//! let prices = arr1(&[Price::new(dec!(1.25)), Price::new(dec!(1.75))]);
//! let half = Price::new(dec!(0.50));
//! assert_eq!((&prices * half)[0], Price::new(dec!(0.62)));
//! # }
//! ```
//!
//! Enable `num-traits` too for `sum` (which needs `Zero` and addition) and `dot` (which also
//! needs `One`, `Copy`, subtraction, multiplication and division).
//!
//! ```
//! # #[cfg(all(feature = "ndarray", feature = "num-traits", target_has_atomic = "ptr"))]
//! # {
//! use karat::{Uint, typenum::U16};
//! let a = ndarray::arr1(&[Uint::<U16>::new(3), Uint::<U16>::new(4)]);
//! assert_eq!(a.sum().value(), 7);
//! assert_eq!(a.dot(&a).value(), 25);
//! # }
//! ```
//!
//! # Optional `defmt` integration
//!
//! On bare metal (`target_os = "none"`), the `defmt` feature implements `defmt::Format` from
//! `defmt` 1. On every other target the feature turns nothing on. The final program supplies
//! the logger and linker configuration. The feature needs no allocator.
//!
//! [`Uint`], [`Int`] and their nonzero forms use the smallest native integer of the same sign
//! that holds the type, from 8 to 128 bits. The host can apply hints such as `{:#x}`.
//! [`Wrapping`] and [`Saturating`] pass the formatter to the inner value.
//!
//! Wider integers, [`Decimal`], [`Scaled`], [`DynamicDecimal`] (including `GrowableDecimal`),
//! [`Rounded`], [`FixedBytes`], [`FixedHash`], [`FixedBits`], [`Float`], [`RoundingMode`] and the
//! errors available without other features (including [`DynamicDecimalError`]) send their
//! `Display` text through `Display2Format`. These values are formatted on the device, so host
//! hints have no effect. Hashes retain the full `0x`-prefixed text.
//!
//! ```text
//! use defmt::{Format, Formatter};
//! use karat::u24;
//!
//! fn write_count(count: &u24, fmt: Formatter<'_>) {
//!   count.format(fmt);
//! }
//! ```
//!
//! # Optional `borsh` and `schemars` integrations
//!
//! Both `borsh` (`1`) and `schemars` (`1`) are `no_std` + `alloc` optional features that turn on
//! neither `std` nor `alloc` of this crate (`std` weakly forwards `borsh?/std` and
//! `schemars?/std`). Because `schemars` requires atomic pointers, its dependency and
//! implementations are enabled only on `cfg(target_has_atomic = "ptr")`.
//!
//! - `borsh` implements `BorshSerialize` and `BorshDeserialize` across all inline and heap
//!   storages (fixed-size and length-prefix-free for every fixed storage; canonical and
//!   length-prefixed for `GrowableDecimal`):
//!   - [`FixedBytes`] and [`FixedHash`] encode as exact `BYTES` big-endian wire bytes (`0` bytes
//!     at zero bits), matching `[u8; 20]` and `[u8; 32]` byte-for-byte, and reject non-zero unused
//!     high bits on decode.
//!   - [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], and [`FixedBits`] encode as exact
//!     `BYTES` little-endian bytes (`0` bytes at zero bits), validating unused high bits and
//!     rejecting zero on non-zero types.
//!   - [`Decimal`] encodes as the canonical little-endian coefficient of `R::Inline` and validates
//!     `|c| <= 10^(Integral + Fraction) - 1`; [`Scaled`] appends `scale: u16` in little-endian.
//!   - Fixed-width [`DynamicDecimal`] encodes as the full-width little-endian coefficient, in two's
//!     complement if its storage is signed, followed by `scale: i32` little-endian (constant size)
//!     and validates `|c| <= 10^DIGITS - 1`. `GrowableDecimal` encodes canonically as Borsh's
//!     `(bool, Vec<u8>, i32)`: `sign: u8` (`0` or `1`), `len: u32` little-endian byte length of
//!     the minimal little-endian magnitude (with a non-zero last byte, and zero encoded as
//!     `sign = 0, len = 0`), the magnitude bytes, and `scale: i32` little-endian; decoding refuses
//!     invalid signs, sign `1` on zero, trailing zero bytes, lengths above what `DIGITS` requires
//!     before allocating, and out-of-range magnitudes as `InvalidData`. The memory that is taken
//!     grows with the bytes that arrive and not with the length that the input claims: in this
//!     release at most 4 KiB, or three times the bytes that have arrived if that is more. One
//!     `(coefficient, scale)` pair has one encoding, whereas equal numeric values can have
//!     different bytes (`1.5` and `1.50`): call
//!     [`normalize()`](traits::VariableScale::normalize) before bytes are hashed, signed, or
//!     compared.
//!   - [`Float`] encodes as the `ceil(BITS / 8)` little-endian bytes of its encoding, as `borsh`
//!     writes an `f32`. A NaN is refused in both directions, as that of an `f32` is, so a value has
//!     one encoding: a pseudo-denormal of [`f80`] is written as the normal number of its value, and
//!     does not read. Only `+0` and `-0`, which are equal, have one each.
//!   - [`Rounded`], [`Wrapping`], and [`Saturating`] delegate transparently to their inner values,
//!     and [`RoundingMode`] encodes as a deterministic single-byte tag (`0..=7`).
//!   - For fixed storages, only the storage of a value takes a heap block, once its bytes have
//!     passed every check. There are two exceptions: the number of a [`Scaled`] is built before its
//!     scale is read, and a value whose heap storage is larger than `min(512, WORK_STACK)` bytes
//!     can take a block for its bytes before they are read, and then a second one for itself. The
//!     storage of a `GrowableDecimal` grows as its bytes arrive. A block is freed if a check fails.
//!     A collection of values of zero bits, which write no bytes, is refused, as `borsh` refuses
//!     one of `()`.
//! - `schemars` implements `JsonSchema` aligned with karat's canonical `serde` serialization
//!   output regardless of `generator.contract()`:
//!   - [`Decimal`] and [`Scaled`] emit `"type": "string"` with exact decimal patterns, in which a
//!     `Scaled` may show zeros beyond the fraction digits of its type, `"x-rust-type"`,
//!     `"x-karat-digits"`, and distinct signed/unsigned schema names and IDs. The pattern of a
//!     `Scaled` does not count the zeros at the end: a text of more than 65535 fraction digits
//!     passes it and does not read.
//!   - [`DynamicDecimal`] and `GrowableDecimal` emit `"type": "string"` with a description, a
//!     pattern matching every canonical `serde` (`Display`) string including exponent notation,
//!     `"maxLength"` equal to the longest `Display` text (`max(41, DIGITS + 13)` for signed rows,
//!     one less for unsigned rows), `"x-rust-type": "karat::DynamicDecimal"`, `"x-karat-digits"`,
//!     and distinct signed/unsigned schema names (`DynamicDecimal_{D}`,
//!     `UnsignedDynamicDecimal_{D}`) and IDs; `GrowableDecimal<D>` shares the name, ID,
//!     description, `"x-rust-type"`, and schema of signed `DynamicDecimal<D, _>`. Up to 1000
//!     digits the pattern bounds them on each side of the point, and above that not at all. The
//!     only texts that pass it and do not read have more than `DIGITS` digits on the two sides
//!     together, an exponent of ten digits whose scale is no `i32`, or, above 1000 digits, more
//!     than `DIGITS` of them.
//!   - [`FixedBits`], [`FixedBytes`], and [`FixedHash`] emit `"type": "string"` matching `"^0x$"`
//!     at zero bits or `"^0x[0-9a-fA-F]*$"`, with the first digits bounded for a width that is no
//!     multiple of 8, and exact `minLength` / `maxLength`.
//!   - [`Uint`], [`Int`], [`NonZeroUint`], and [`NonZeroInt`] emit `"type": "integer"` with exact
//!     `minimum` / `maximum` up to 64 bits (and `not: {"const": 0}` on signed non-zero from 2
//!     bits, `[-1, -1]` at 1 bit, and `false` at 0 bits for non-zero), `"type": "integer"` with
//!     `"format": "uint128"` / `"int128"` for 65–128 bits, and `"type": "string"` decimal patterns
//!     above 128 bits. Above 64 bits a schema bounds the number of digits, and not the value.
//!   - [`Float`] emits `"type": "number"` with `"format": "float"` for a format of 16 bits or
//!     fewer, bounded by the numbers that JSON has for its largest and its smallest value, and
//!     `"type": "string"` with a pattern for [`f80`] and [`f128`](aliases::f128). JSON writes a NaN
//!     and an infinity of the former as `null`, which does not pass and does not read. The pattern
//!     bounds the exponent, and not the value.
//!   - [`Rounded`], [`Wrapping`], and [`Saturating`] delegate transparently, and [`RoundingMode`]
//!     emits its lowercase string enum.
//!   - [`Atomic`] has the schema of its value.
//!
//! # Optional `postgres-types` integration
//!
//! With the `postgres-types` (`0.2`) feature, the crates `postgres` and `tokio-postgres` write and
//! read the types of this crate in every storage: fixed [`Decimal`], [`Scaled`], [`Rounded`],
//! [`DynamicDecimal`], and `GrowableDecimal` values as `NUMERIC`, integers as `SMALLINT`,
//! `INTEGER`, `BIGINT` or `NUMERIC`, floats of at most 16 bits as `REAL` or `DOUBLE PRECISION`,
//! bytes, hashes and bits as `BYTEA`, arrays of each, and the forms of the module [`db`]. Its
//! docs say [what each type writes and reads](db#postgresql), what the server does with the
//! columns, and how to declare them.
//!
//! For [`DynamicDecimal`], an unconstrained `NUMERIC` column preserves `(coefficient, scale)`
//! verbatim for scales `0..=16383` (while a column declared with a scale, such as `NUMERIC(10, 2)`,
//! still rounds inside the server). The binary wire codec can be exercised directly without a
//! client driver; the live `postgres::Client` round-trip test lives in
//! `ci/db/tests/postgres_types.rs`:
//!
//! ```
//! # #[cfg(feature = "postgres-types")]
//! # {
//! use bytes::BytesMut;
//! use karat::aliases::{D18, D76};
//! use postgres_types::{FromSql, IsNull, ToSql, Type};
//!
//! let price = D76::parse("12.3400")?;
//! assert!(<D76 as ToSql>::accepts(&Type::NUMERIC));
//! assert!(!<D76 as ToSql>::accepts(&Type::FLOAT8));
//!
//! let mut wire = BytesMut::new();
//! assert!(matches!(
//!   price.to_sql_checked(&Type::NUMERIC, &mut wire)?,
//!   IsNull::No
//! ));
//!
//! let back = D76::from_sql(&Type::NUMERIC, &wire)?;
//! assert_eq!(back.into_parts(), price.into_parts());
//! assert_eq!(back.scale(), 4);
//! assert_eq!(back.to_string(), "12.3400");
//!
//! let narrow = D18::from_sql(&Type::NUMERIC, &wire)?;
//! assert_eq!(narrow.into_parts(), (123_400, 4));
//! # }
//! # Ok::<(), Box<dyn std::error::Error + Sync + Send>>(())
//! ```
//!
//! `postgres-types` links the standard library, and the feature turns on neither `std` nor `alloc`
//! of this crate. In this release, an integer magnitude of more than 4119 bits written as a
//! `NUMERIC` takes at most one heap block for its groups, and a `GrowableDecimal` of more than 1024
//! bits at most two blocks of working space. Text conversions follow the
//! [working-space limits](#working-space). The driver owns its buffer and boxes errors.
//!
//! # Optional `sqlx` integration
//!
//! The crate `sqlx` (`0.9`) writes and reads the types of this crate in every storage, with one
//! feature for each database: `sqlx-postgres`, as [the module `db`](db#postgresql) says,
//! `sqlx-mysql` for [MySQL and MariaDB](db#mysql-and-mariadb), and `sqlx-sqlite` for
//! [SQLite](db#sqlite), which has no type for a decimal; and `sqlx-any` for the driver
//! [`Any`](db#any). The feature `sqlx` alone gives what is the same in every driver of `sqlx`:
//! [`FixedBytes`], [`FixedHash`] and [`FixedBits`] as bytes, and the forms
//! [`OrderedBytes`](db::OrderedBytes) and [`CanonicalText`](db::CanonicalText).
//!
//! With each of the four features that name a driver, a [`Float`] of at most 16 bits is a number in
//! [a column of floats](db#floats), and SQL computes with it.
//!
//! `sqlx` links the standard library. No feature turns on `std` or `alloc` of this crate, nor a
//! runtime, TLS or the macros of `sqlx`. In this release, bytes and texts take at most one heap
//! block of their own on their way to the driver, and a `NUMERIC` of PostgreSQL takes what it takes
//! with [`postgres-types`](#optional-postgres-types-integration).
//!
//! # Optional `diesel` integration
//!
//! The crate `diesel` (`2`) writes and reads the types of this crate in every storage, with one
//! feature for each database: `diesel-postgres`, `diesel-mysql`, `diesel-mariadb` and
//! `diesel-sqlite`. Its values have the types that a schema names, as
//! [the module `db`](db#in-a-schema-and-in-a-query-of-diesel) says, which begins with a `sum` that
//! reads as another amount. The feature `diesel` alone gives these types to the values, and the
//! feature of a database writes and reads them.
//!
//! The feature of a database links the standard library, and none turns on `std` or `alloc` of this
//! crate. None but `diesel-sqlite` links the library of its database: `diesel` has no backend for
//! SQLite without it, so that of the system is linked, or the one that the feature `bundled` of
//! `libsqlite3-sys` builds. In this release, beside the storage of a value and the buffer of
//! `diesel`, bytes take at most one heap block, and so do a text on SQLite and an integer of more
//! than 4119 bits in a `Numeric`. A `GrowableDecimal` of more than 1024 bits takes at most two in a
//! `Numeric` of PostgreSQL.
//!
//! # Optional `zeroize` integration
//!
//! The `zeroize` (`1`, `default-features = false`) feature is pure `no_std` and turns on neither
//! `std` nor `alloc`; `alloc` weakly forwards `zeroize?/alloc`, and `std` weakly forwards
//! `zeroize?/std`.
//!
//! - Implements `zeroize::Zeroize` across all mutable inline storages (`u8`..`u128`,
//!   `i8`..`i128`, `[L; N]`) and `Box<[L; N]>` heap storages (wiping the boxed array in place
//!   without reallocating or dropping the `Box`):
//!   - [`Uint`] and [`FixedBits`] (`R:` [`UintReprMut`]), [`Int`] (`R:` [`IntReprMut`]),
//!     [`FixedBytes`] and [`FixedHash`] (`R:` [`BytesReprMut`]), and [`Decimal`] (`R:`
//!     [`MutableStorage`]).
//!   - [`Monty`] and [`ConstMonty`], which retain their modulus and become zero in that ring.
//!   - [`Scaled`] (zeroizing both its inner decimal and its `scale`), [`DynamicDecimal`] (over
//!     mutable inline, `Box`, and `Growable` storages, zeroizing both coefficient and `scale` in
//!     place to `0 @ 0`, with `Growable` wiping its buffer on replacement, error, unwind,
//!     and drop), [`Rounded`], [`Wrapping`], [`Saturating`], [`db::OrderedBytes`],
//!     [`db::CanonicalText`], and [`db::Coefficient`] (whenever their inner type implements
//!     `zeroize::Zeroize`).
//!   - [`Float`] in every storage, which becomes `+0`, and a slice of floats: `weights.zeroize()`.
//!   - [`Atomic`], through an exclusive reference. The write is not atomic, and need not be: the
//!     reference proves that no other thread has the atomic.
//!   - Every implementing type automatically works with `zeroize::Zeroizing<T>` for automatic
//!     zeroization on drop (`ZeroizeOnDrop`).
//! - [`NonZeroUint`], [`NonZeroInt`], shared immutable heap storages (`Rc`, `Arc`, and
//!   `triomphe::Arc`), [`MontyParams`], and [`RoundingMode`] intentionally do not implement
//!   `zeroize::Zeroize`: zero is no value of a non-zero integer or a modulus, a shared block can
//!   be written only by its sole owner, and `RoundingMode` holds no secret data.
//! - A heap block that karat allocates for itself is zeroed before it is freed, on return and on
//!   unwinding, without another allocation: the working space of wide arithmetic, where it is on
//!   the heap (see [Working space](#working-space)), that of a `GrowableDecimal`, temporary integer
//!   byte buffers in serde, the digits held by `to_base_be`, the private heap copy held by
//!   `to_base_le`, the groups of a long integer that is written as a `NUMERIC`, and the bytes of a
//!   value that `diesel` copies into its buffer. This also covers karat's temporary buffers for
//!   Python conversions, excluding Python's own objects. On SQLite `diesel` takes that block, or
//!   that of a text, as it is, and does not zero it. A buffer that an operation returns is the
//!   caller's.
//! - **Nothing on the stack is zeroed:** not the working space that stays there, which is all of it
//!   up to [`WORK_STACK`], and at every width in a `const fn` and in an inline storage without
//!   `small-stack`; not the copies of operands or results staged on the stack, including a small
//!   result moved into a `Box`. A value that is moved, or dropped outside
//!   `Zeroizing`, leaves its bytes where they were, and so does an operand that an operation takes
//!   by value.
//! - **The feature does not make an operation safe for a key.** The time that karat's operations
//!   take depends on the values, whatever is zeroed after them. For keys, use `crypto-bigint`.
//!
//! ```
//! # #[cfg(feature = "zeroize")]
//! # {
//! use karat::{Decimal, Scaled, typenum::{U8, U10}, u256};
//! use zeroize::{Zeroize, Zeroizing};
//!
//! // Zeroed where it is, now and again when it is dropped.
//! let mut value = Zeroizing::new(u256::from(0xdead_beef_u64));
//! value.zeroize();
//! assert!(value.is_zero());
//!
//! let mut amount: Scaled<Decimal<U10, U8>> = "123.4500".parse().unwrap();
//! amount.zeroize();
//! assert!(amount.value().is_zero());
//! assert_eq!(amount.scale(), 0);
//! # }
//! ```
//!
//! # Optional `bytemuck` integration
//!
//! The `bytemuck` (`1`, `default-features = false`) feature is pure `no_std` and turns on neither
//! `std` nor `alloc`; `alloc` weakly forwards `bytemuck?/extern_crate_alloc`, and `std` weakly
//! forwards `bytemuck?/extern_crate_std`. It makes a slice of values a slice of bytes, and bytes a
//! slice of values, without a copy. The traits are on the inline storages:
//!
//! | Type | From bytes and to bytes: `Pod` | To bytes only: `NoUninit` | All zero bytes: `Zeroable` |
//! |---|---|---|---|
//! | [`Uint`], [`Int`], [`FixedBits`] | a width that fills the storage | - | every width |
//! | [`Float`] | a format that fills the storage | - | every format |
//! | [`Atomic`] | - | - | yes |
//! | [`FixedBytes`], [`FixedHash`] | a width that fills the storage, over `u8` or `[u8; N]` | - | every width |
//! | [`Decimal`] | with a check of the range: `CheckedBitPattern`, `NoUninit` | - | yes |
//! | [`NonZeroUint`], [`NonZeroInt`] | - | every width | - |
//! | The `Option` of these two over a native storage | a width that fills the storage | - | every width |
//! | [`Scaled`] | - | - | yes |
//! | [`DynamicDecimal`] over `i32`, `u32` or `[u32; N]` | with a check of the range: `CheckedBitPattern`, `NoUninit` | - | yes |
//! | [`DynamicDecimal`] over another inline storage | - | - | yes |
//! | [`Wrapping`], [`Saturating`] | as the type inside | - | as the type inside |
//! | [`Rounded`] | with the check of the type inside: `CheckedBitPattern`, `NoUninit` | - | as the type inside |
//!
//! [`Wrapping`], [`Saturating`], [`FixedBits`], [`FixedHash`] and [`Rounded`] are also a
//! `TransparentWrapper` of the type inside, over every storage, heap storages among them.
//!
//! - **The bytes of an integer or a decimal are the memory of its storage, in the byte order of the
//!   target,** as those of a `u64` are. An array of limbs starts with the least significant limb on
//!   every target.
//! - **For a file or a wire, choose a storage of bytes, or convert.** An integer over `[u8; N]` is
//!   its little-endian bytes on every target, and can stand at any address. `to_le_bytes` and
//!   `to_be_bytes` convert a value of any storage.
//! - **A byte sequence or a hash is cast over a storage of bytes alone,** where its memory is its
//!   big-endian bytes on every target. An [`H160`] has one by default. The storage of an [`H256`]
//!   is four words, each in the byte order of the target, so its memory is not the hash on a
//!   little-endian target, and a cast of it does not compile. A file of 32-byte hashes is a slice
//!   of [`HashBytesArray<32>`](HashBytesArray).
//! - **Read a decimal with the functions of `bytemuck::checked`,** which have the names of those
//!   without a check. They lend the bytes in place too, and refuse them, as
//!   `CheckedCastError::InvalidBitPattern`, if the coefficient, or one of a slice, is out of the
//!   range of the type. A [`Rounded`] is read with the check of the type inside.
//! - **A [`DynamicDecimal`] is its coefficient and then its scale, an `i32`.** Over `i32`, `u32` and
//!   `[u32; N]` the two fill its memory, so a slice of them is cast in place, 16 bytes for each
//!   value of 28 digits over `[u32; 3]`. Over the other storages it has padding, whose bytes cannot
//!   be lent: write its text or the two parts that
//!   [`into_parts`](traits::VariableScale::into_parts) returns, or use the `borsh` or the `rkyv`
//!   feature.
//! - **Read the other types through their storage.** Some bytes are no value of theirs: the byte
//!   `0x80` is no [`u7`]. Cast the bytes to the storage and check each value: with
//!   [`Uint::try_new`] or [`Uint::checked_from_limbs`] at a width below that of the storage, with
//!   [`Float::try_from_bits`] in such a format, or with [`NonZeroUint::new`].
//! - **Write an integer below the width of its storage through the storage too,** `value()` or
//!   `as_limbs()`, or with the `zerocopy` feature: `bytes_of` does not take a [`u7`].
//! - **Write several decimals or non-zero integers as a slice,** with `cast_slice`. `bytemuck` has
//!   no `NoUninit` for an array of a type that is not `Pod`, so `bytes_of` does not take one.
//!
//! ```
//! # #[cfg(feature = "bytemuck")]
//! # {
//! use karat::{
//!   Decimal, DynamicDecimal, H160, Int, dec,
//!   typenum::{U8, U10, U28, U96},
//!   u256,
//! };
//!
//! // Eight integers are 32 limbs, in place.
//! let mut table = [u256::ZERO; 8];
//! let limbs: &mut [u64] = bytemuck::cast_slice_mut(&mut table);
//! limbs[4] = 7;
//! assert_eq!(table[1], u256::from(7_u64));
//!
//! // The bytes of a file are addresses, whatever the target and the address of the bytes.
//! let file = [0x11_u8; 60];
//! let addresses: &[H160] = bytemuck::cast_slice(&file);
//! assert_eq!(addresses, [H160::repeat_byte(0x11); 3]);
//!
//! // A decimal is written as its coefficient, and read with a check of its range.
//! type Price = Decimal<U10, U8>;
//! let prices = [dec!(64250.5 as Price), dec!(-0.25 as Price)];
//! let bytes: &[u8] = bytemuck::cast_slice(&prices);
//! assert_eq!(bytes[..8], 6_425_050_000_000_i64.to_ne_bytes());
//! let read = bytemuck::checked::try_cast_slice::<u8, Price>(bytes);
//! assert_eq!(read, Ok(&prices[..]));
//! // `i64::MAX` has 19 digits, and a price has 18.
//! assert!(bytemuck::checked::try_cast::<i64, Price>(i64::MAX).is_err());
//!
//! // A run-time decimal over limbs of 32 bits is its coefficient and then its scale.
//! type Compact = DynamicDecimal<U28, Int<U96, [u32; 3]>>;
//! let amounts: [Compact; 2] = ["1.50".parse().unwrap(), "3".parse().unwrap()];
//! let words: &[u32] = bytemuck::cast_slice(&amounts);
//! assert_eq!(words, [150, 0, 0, 2, 3, 0, 0, 0]);
//! assert!(bytemuck::checked::try_cast_slice::<u32, Compact>(words).is_ok());
//! # }
//! ```
//!
//! # Optional `zerocopy` integration
//!
//! The `zerocopy` (`0.8`, `default-features = false`, with its derives) feature is pure `no_std`
//! and turns on neither `std` nor `alloc`; `alloc` weakly forwards `zerocopy?/alloc`, and `std`
//! weakly forwards `zerocopy?/std`. It gives the bytes of a value, and does not read values from
//! bytes:
//!
//! - [`Uint`], [`Int`], [`NonZeroUint`], [`NonZeroInt`], [`FixedBits`], [`Decimal`], [`Float`],
//!   [`Rounded`], [`Wrapping`] and [`Saturating`] have `IntoBytes`, `Immutable` and `KnownLayout`
//!   over every inline storage and at every width, and `Unaligned` over `u8`, `i8` and `[u8; N]`.
//!   So a `#[repr(C)]` struct with such fields can derive them.
//! - [`DynamicDecimal`] (over inline storages) and [`Scaled`] derive `Immutable` and `KnownLayout`,
//!   and do **not** implement `IntoBytes`: `zerocopy`'s derive refuses a generic struct that may
//!   have padding. For byte-slice access over padding-free `DynamicDecimal` storages, use
//!   [`bytemuck`](#optional-bytemuck-integration).
//! - **No type of this crate has `FromBytes`, `FromZeros` or `TryFromBytes`.** `zerocopy` has its
//!   traits implemented by its derives alone, and a derive cannot ask that the width fill the
//!   storage: it would read the byte `0x80` as a [`u7`] of 128. Read the storage, and make the
//!   value of it with [`Uint::from_limbs`], or with a constructor that checks it, such as
//!   [`Uint::checked_from_limbs`], [`Uint::try_new`], [`Float::try_from_bits`],
//!   [`Decimal::from_repr`] or [`NonZeroUint::new`]. The `bytemuck` feature reads the widths that
//!   fill their storage.
//! - **The bytes are the memory of the storage, in the byte order of the target,** as with
//!   [`bytemuck`](#optional-bytemuck-integration).
//! - **[`FixedBytes`] and [`FixedHash`] have none of the traits.** Over words, such as those of an
//!   [`H256`], their memory is not their bytes on a little-endian target, and a derive cannot leave
//!   these storages out. A struct holds their bytes, as `[u8; 20]` for an [`H160`], and
//!   `to_be_bytes` and `from_be_bytes` convert.
//!
//! ```
//! # #[cfg(feature = "zerocopy")]
//! # {
//! use karat::{
//!   Decimal, H160, dec,
//!   typenum::{U8, U10},
//!   u256,
//! };
//! use zerocopy::{FromBytes, Immutable, IntoBytes};
//!
//! type Fee = Decimal<U10, U8>;
//!
//! #[derive(Immutable, IntoBytes)]
//! #[repr(C)]
//! struct Transfer {
//!   amount: u256,
//!   fee: Fee,
//!   to: [u8; 20],
//!   index: [u8; 4],
//! }
//!
//! let to = H160::repeat_byte(0x11);
//! let transfer = Transfer {
//!   amount: u256::from(7_u64),
//!   fee: dec!(0.25),
//!   to: to.to_be_bytes(),
//!   index: [0, 0, 0, 1],
//! };
//! let bytes = transfer.as_bytes();
//! assert_eq!(bytes[40..60], [0x11; 20]);
//!
//! // The way back goes through the storage.
//! let limbs = <[u64; 4]>::read_from_bytes(&bytes[..32]).unwrap();
//! assert_eq!(u256::from_limbs(limbs), transfer.amount);
//! let coefficient = i64::read_from_bytes(&bytes[32..40]).unwrap();
//! assert_eq!(Fee::from_repr(coefficient), Some(transfer.fee));
//! assert_eq!(H160::from_be_bytes(transfer.to), to);
//! # }
//! ```
//!
//! # Optional `alloy-primitives` and `async-graphql` integrations
//!
//! - `alloy-primitives` (`1`, `no_std` + `alloc`, `default-features = false`,
//!   `target_has_atomic = "ptr"`, `std` weakly forwarding `alloy-primitives?/std`) turns on
//!   neither `std` nor `alloc` of this crate, but links `alloc` itself, so a `no_std` program needs
//!   a global allocator. It implements lossless bidirectional `From` conversions across all inline
//!   and heap storages:
//!   - [`Uint`] <-> `alloy_primitives::Uint<BITS, LIMBS>`, [`Int`] <->
//!     `alloy_primitives::Signed<BITS, LIMBS>`, and [`FixedBits`] <->
//!     `alloy_primitives::ruint::Bits<BITS, LIMBS>` for all matching `(Bits, BITS, LIMBS)` widths
//!     where `Const<BITS>: ToUInt` and `Const<LIMBS>: ToUInt` (`0..=1024` plus powers of two and
//!     `2^k - 1` up to `65536`).
//!   - [`FixedBytes`] and [`FixedHash`] <-> `alloy_primitives::FixedBytes<N>` for every matching
//!     byte width `Bits == 8 * N` (including `karat::web3::Selector` <->
//!     `alloy_primitives::Selector` and `karat::web3::BlockNonce` <-> `alloy_primitives::B64`).
//!   - `FixedHash<U160, R>` (`H160` / `karat::web3::Address`) <-> `alloy_primitives::Address`, and
//!     `FixedBytes<U2048, R>` (`B2048` / `karat::web3::Bloom` / `karat::web3::BoxedBloom`) <->
//!     `alloy_primitives::Bloom`.
//! - `async-graphql` (`7`, `default-features = false`) implements `TypeName`, `ScalarType`,
//!   `InputType`, and `OutputType` (compatible with `async-graphql/boxed-trait`) across all
//!   `Send + Sync` storages (inline, `Box`, `Arc`, `triomphe::Arc`) with collision-free GraphQL
//!   scalar names without turning on `std` or `alloc` of this crate:
//!   - [`FixedHash`] (`H{BITS}`), [`FixedBytes`] (`B{BITS}`), and [`FixedBits`] (`Bits{BITS}`):
//!     accept both `Value::String` (`0x`-prefixed or bare fixed-width hex) and `Value::Binary`
//!     (exact `BYTES` big-endian wire bytes), and always emit `Value::String("0x...")` (`"0x"` at
//!     zero bits).
//!   - [`Uint`] (`U{BITS}`), [`Int`] (`I{BITS}`), [`NonZeroUint`] (`NonZeroU{BITS}`), and
//!     [`NonZeroInt`] (`NonZeroI{BITS}`): accept decimal or `0x`-prefixed hexadecimal
//!     `Value::String` and exact integer `Value::Number` (rejecting floats); emit `Value::Number`
//!     when the type fits signed 32-bit GraphQL `Int` (`Uint`/`NonZeroUint` `<= 31` bits,
//!     `Int`/`NonZeroInt` `<= 32` bits) and decimal `Value::String` for wider types.
//!   - [`Decimal`] (`Decimal_{I}_{F}` / `UnsignedDecimal_{I}_{F}`) and [`Scaled`]
//!     (`ScaledDecimal_{I}_{F}` / `UnsignedScaledDecimal_{I}_{F}`): accept exact `Value::String`
//!     and exact integer `Value::Number` (rejecting floats) and always emit exact `Value::String`.
//!   - [`DynamicDecimal`] (including `GrowableDecimal`; `DynamicDecimal_{D}` /
//!     `UnsignedDynamicDecimal_{D}`): accept `Value::String` only (rejecting all
//!     `Value::Number`) and always emit exact `Value::String`.
//!   - [`Rounded`], [`Wrapping`], and [`Saturating`]: delegate transparently to their inner type,
//!     with its name and its `Description`.
//!
//! ```
//! # #[cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr"))]
//! # {
//! use karat::web3::{Address, U256, h, n};
//!
//! let addr: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
//! let alloy_addr = alloy_primitives::Address::from(addr);
//! assert_eq!(Address::from(alloy_addr), addr);
//!
//! // `into`, because `alloy_primitives::U256::from` is a function of the type, for other types.
//! let value: U256 = n!(1_000_000_000_000_000_000);
//! let wei: alloy_primitives::U256 = value.into();
//! assert_eq!(U256::from(wei), value);
//! # }
//! ```
//!
//! ```
//! # #[cfg(feature = "async-graphql")]
//! # {
//! use async_graphql::{InputType, OutputType, ScalarType, Value};
//! use karat::{Decimal, H160, h, typenum::{U8, U10}, u256};
//!
//! assert_eq!(<H160 as InputType>::type_name(), "H160");
//! assert_eq!(<u256 as OutputType>::type_name(), "U256");
//! assert_eq!(<Decimal<U10, U8> as InputType>::type_name(), "Decimal_10_8");
//!
//! let addr: H160 = h!("0xd8da6bf26964af9d7eed9e03e53415d37aa96045");
//! assert_eq!(
//!   <H160 as ScalarType>::parse(Value::String(addr.to_string())).unwrap(),
//!   addr
//! );
//! # }
//! ```
//!
//! # Optional `rust_decimal` and `bigdecimal` adapters
//!
//! Neither feature turns on `std`, `alloc`, `serde`, or `num-bigint` of this crate (`std` weakly
//! forwards `rust_decimal?/std` and `bigdecimal?/std`). Both provide borrowed bidirectional
//! `TryFrom` conversions on every [`traits::VariableScale`] [`DynamicDecimal`] storage, preserving
//! the exact signed coefficient and decimal scale without rounding or normalizing. See the
//! `TryFrom` implementations on [`DynamicDecimal`] for full error conditions and explicit
//! rescaling before export.
//!
//! Convert values through `TryFrom`, never raw bytes: the wire representations are unrelated, and
//! the 16 bytes of a `rust_decimal::Decimal` read as a 16-byte [`DynamicDecimal`] are another
//! number, without an error.
//!
//! - `rust-decimal` (`1`, `default-features = false`, pure `no_std`): exchanges 96-bit
//!   coefficients and scales `0..=28` with `rust_decimal::Decimal` without allocating temporary
//!   storage. Because `rust_decimal::Decimal` reaches `2^96 - 1` (29 digits), use
//!   [`aliases::D38`] to cover all inputs and [`aliases::D76`] to multiply two arbitrary inputs
//!   exactly. Port `set_scale` by rebuilding with
//!   [`from_parts`](traits::VariableScale::from_parts) and use
//!   [`rescale`](traits::VariableScale::rescale) to preserve numeric value up to explicit
//!   rounding.
//!
//! ```
//! # #[cfg(feature = "rust-decimal")]
//! # {
//! use karat::{DynamicDecimalError, RoundingMode, aliases::D38};
//! use rust_decimal::Decimal as Old;
//!
//! fn invoice(
//!   net: Old,
//!   tax_percent: Old,
//!   installments: u32,
//! ) -> Result<(Old, Old), DynamicDecimalError> {
//!   let net = D38::try_from(&net)?;
//!   let percent = D38::try_from(&tax_percent)?;
//!   let count = D38::from_integer(&installments)?;
//!   let hundred = D38::from_parts(100, 0)?;
//!   let rule = RoundingMode::HalfEven;
//!
//!   let tax = net.try_mul(&percent)?.div_round(&hundred, 2, rule)?;
//!   let due = net.try_add(&tax)?.rescale(2, rule)?;
//!   let part = due.div_round(&count, 2, RoundingMode::Down)?;
//!   let paid = part.try_mul(&count)?;
//!   let last = part.try_add(&due.try_sub(&paid)?)?;
//!
//!   Ok((Old::try_from(&part)?, Old::try_from(&last)?))
//! }
//!
//! let (part, last) = invoice(Old::new(1000, 2), Old::new(5, 0), 4)?;
//! assert_eq!(part.to_string(), "2.62");
//! assert_eq!(last.to_string(), "2.64");
//! # }
//! # Ok::<(), karat::DynamicDecimalError>(())
//! ```
//!
//! - `bigdecimal` (`0.4`, `default-features = false`): exchanges exact integer coefficients and
//!   signed `i32` scales with `bigdecimal::BigDecimal` using `bigdecimal::num_bigint` without
//!   touching text or karat's `num-bigint` 0.5 feature, keeping scratch on the stack for every
//!   fixed storage. Use `rescale(t, RoundingMode::Down)` for `with_scale(t)`, `rescale(t, mode)`
//!   for `with_scale_round`, `normalize()` for `normalized()`, and `div_exact` to reject repeating
//!   quotients; specify precision explicitly at each dividing call.
//!
//! ```
//! # #[cfg(feature = "bigdecimal")]
//! # {
//! use bigdecimal::BigDecimal as Old;
//! use core::num::NonZeroU32;
//! use karat::{DynamicDecimalError, RoundingMode::HalfEven, aliases::D100};
//!
//! fn ratio(
//!   revenue: &Old,
//!   units: &Old,
//!   digits: NonZeroU32,
//! ) -> Result<Old, DynamicDecimalError> {
//!   let revenue = D100::try_from(revenue)?;
//!   let units = D100::try_from(units)?;
//!   let price = revenue.div_significant(&units, digits, HalfEven)?;
//!   Old::try_from(&price)
//! }
//!
//! let revenue: Old = "12.3400".parse().unwrap();
//! let units: Old = "3".parse().unwrap();
//! let p = NonZeroU32::new(6).unwrap();
//! let average = ratio(&revenue, &units, p)?;
//! assert_eq!(average.fractional_digit_count(), 5);
//! assert_eq!(average, "4.11333".parse::<Old>().unwrap());
//!
//! let original = D100::try_from(&revenue)?;
//! let cents = original.rescale_exact(2)?;
//! assert_eq!(cents, original);
//! assert_eq!(original.scale(), 4);
//! assert_eq!(cents.scale(), 2);
//! # }
//! # Ok::<(), karat::DynamicDecimalError>(())
//! ```
//!
//! # JavaScript through `wasm-bindgen`
//!
//! On `wasm32-unknown-unknown` the `wasm` feature adds `karat::traits::WasmValue`. Take
//! `wasm_bindgen::JsValue` in a JavaScript export, read it with `T::from_js(&input)?` and
//! write a value with `value.to_js()`. A `Result<JsValue, karat::wasm::WasmError>` throws
//! a JavaScript `Error` on failure without exposing the value.
//!
//! Integers use bigints even for one bit. Decimals use strings, [`Scaled`] treats its scale as
//! a minimum, and a [`DynamicDecimal`] keeps its own. Reading a [`Rounded`] is exact too. Byte
//! and bit arrays use `Uint8Array`, and hashes use prefixed hex of either case without checking
//! EIP-55. With `eip55`, use `H160::from_js_eip55` or `H160::from_js_eip55_lenient` to check an
//! address. Small floats use numbers that fit exactly, [`f80`] and [`aliases::f128`] their
//! big-endian bytes.
//! With `bs58`, [`FixedBytes`] and [`FixedHash`] read and write plain Base58 strings through
//! `from_js_base58` and `to_js_base58`.
//! The `karat::wasm` module describes the limits and raw float encodings. The bindings link
//! `alloc` and are dependencies only on the JavaScript target.
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/slatetrade/karat/main/art/logo-slate.png"
)]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs)]

// `std` names the standard library with the `std` feature, and the `alloc` crate in a `no_std`
// build with the `alloc` feature, so that heap code spells its paths through `std` in every build
// that has a heap. Unit tests and `async-graphql` (whose `#[Scalar]` expansion references
// `::std::*` items that `alloc` does not provide) always link the standard library.
#[cfg(all(
  not(feature = "std"),
  not(test),
  not(feature = "async-graphql"),
  feature = "alloc"
))]
extern crate alloc as std;

#[cfg(any(feature = "std", test, feature = "async-graphql"))]
extern crate std;

// A test module excludes the other two parts, so a plain cargo test includes all three.
#[cfg(all(
  test,
  any(
    all(karat_test_integers, karat_test_floats),
    all(karat_test_integers, karat_test_storage),
    all(karat_test_floats, karat_test_storage)
  )
))]
compile_error!("choose at most one karat test part");

#[cfg(test)]
#[cfg_attr(
  any(karat_test_integers, karat_test_floats, karat_test_storage),
  allow(dead_code, reason = "each part uses a subset of the shared oracles")
)]
mod bigint;

/// The examples of the README, as doc tests.
#[cfg(all(doctest, any(feature = "std", feature = "alloc")))]
#[doc = include_str!("../README.md")]
struct Readme;

pub use typenum;

// The aliases except `f16`, `f128`, and `D18`..`D307`, so `use karat::*` does not shadow
// primitive floats or short single-letter-plus-digits names.
#[doc(no_inline)]
pub use aliases::root::*;

#[cfg(feature = "rkyv")]
#[cfg_attr(docsrs, doc(cfg(feature = "rkyv")))]
pub use archive::{ArchiveError, ArchivedValue, CheckedValue};

#[cfg(feature = "bytemuck")]
#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
pub use self::bytemuck::DynamicDecimalBits;

#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
#[doc(no_inline)]
pub use aliases::atomic::*;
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
  #[doc(no_inline)]
  pub use aliases::atomic::*;
}
#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
pub use atomic::{Atomic, AtomicBits, AtomicDecimal, AtomicFloat, AtomicInt, AtomicUint};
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
  pub use atomic::{Atomic, AtomicBits, AtomicDecimal, AtomicFloat, AtomicInt, AtomicUint};
}
pub use bytes::{
  ByteWidthOf, FixedBytes, FixedBytesArray, FixedBytesN, ParseBytesError, TryFromSliceError,
};
#[cfg(feature = "maths")]
#[cfg_attr(docsrs, doc(cfg(feature = "maths")))]
pub use decimal::MathsError;
pub use decimal::{
  ConvertError, Decimal, DecimalLimits, DivideError, DynamicDecimal, DynamicDecimalError,
  ParseError, ParseErrorKind, QuantizeError, Rounded, Scaled,
};
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use decimal::{Growable, GrowableDecimal};
pub use float::{
  FiniteOnly, Float, FloatClass, FloatExceptions, Ieee, NanOnly, ParseFloatError,
  ParseFloatErrorKind, X87,
};
pub use hash::{Abbr, FixedHash, HashBytes, HashBytesArray};
#[cfg(feature = "bs58")]
#[cfg_attr(docsrs, doc(cfg(feature = "bs58")))]
pub use hash::{Base58Display, ParseBase58Error};
#[cfg(feature = "eip55")]
#[cfg_attr(docsrs, doc(cfg(feature = "eip55")))]
pub use hash::{Eip55Address, ParseEip55Error};
pub use integer::{
  ConstMonty, FixedBits, FromFloatError, Int, Monty, MontyParams, NonZeroInt, NonZeroOf,
  NonZeroUint, ParseBitsError, Saturating, TryNewError, Uint, Wrapping,
};
pub use number_text::{ParseNumberError, ParseNumberErrorKind};
pub use rounding::{Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, RoundingMode, Up, Up05};
pub use width::Limbs;

// The modules of the crate name the traits from the root.
pub(crate) use traits::*;

/// Clamps a byte limit to `usize::MAX` on 16-bit targets so `WORK_STACK` compiles without
/// overflowing `usize`.
#[cfg(target_pointer_width = "16")]
const fn cap_work_stack(bytes: u32) -> usize {
  if bytes > u16::MAX as u32 {
    usize::MAX
  } else {
    bytes as usize
  }
}

/// Converts a byte limit to `usize` on 32-bit and 64-bit targets.
#[cfg(not(target_pointer_width = "16"))]
const fn cap_work_stack(bytes: u32) -> usize {
  bytes as usize
}

/// The target default working-space budget in bytes when `karat_work_stack` is not set.
const DEFAULT_WORK_STACK: usize = if cfg!(any(target_os = "none", target_os = "espidf")) {
  1024
} else {
  cap_work_stack(65_536)
};

/// The stack budget in bytes for working space that can move to the heap, set by
/// `--cfg karat_work_stack="..."`.
///
/// The default is `1024` (1 KiB) on `target_os = "none"` and `target_os = "espidf"`, and `65_536`
/// (64 KiB) on every other target. Supported `--cfg karat_work_stack="..."` values are `"0"`,
/// `"256"`, `"512"`, `"1k"`, `"2k"`, `"4k"`, `"8k"`, `"16k"`, `"32k"`, `"64k"`, `"128k"`,
/// `"256k"`, and `"max"` (`usize::MAX`). The defaults are those of this release: code that relies
/// on a limit sets it, and can assert it as below.
///
/// A call can take the heap with `std` or `alloc`: one on a heap storage, or, with the
/// `small-stack` feature, an operator, a trait method or the non-`const` `widening_mul` on an
/// inline array storage. Where the closed-form byte bound of its working space exceeds
/// `WORK_STACK`, it allocates that space on the heap and frees it before returning. An exception
/// is `ilog` or `checked_ilog` with a one-limb base other than ten in storage up to 1024 bits.
/// Its two arrays always stay on the stack and together take at most 256 bytes. On a target
/// with 16-bit pointers, the divisions, powers, roots, logarithms, the gcd family and arithmetic
/// modulo a modulus do not keep to `"256"` and `"512"`: a call within the limit can take its
/// working space from a local buffer of 1024 bytes. An inherent `const fn`, and every call without
/// `std` or `alloc`, computes on the stack at any limit. The signed gcd
/// family can also hold two operand magnitudes on the stack at every limit. Checked, strict,
/// borrowed-operator, exact-division, next-multiple, `checked_lcm`, `inv_mod`, negative-exponent
/// `pow_mod` and parsed results of heap storages above `min(512, WORK_STACK)` bytes decide before
/// allocating or compute inside the working space rather than holding an extra result array on the
/// stack. Operators that keep an owned box, and compound assignments, change it in place and leave
/// the target unchanged on a panic. `Sum` and `Product` folds keep one accumulator across all
/// items (reusing the first owned box in place), and products at most one working-space block.
///
/// The boxed result builder for integers, [`FixedBytes`] and [`FixedHash`] may stage one array
/// of up to 512 bytes, including padding.
/// At `"256"` the cap is 256 bytes. At `"0"` it fills every nonempty result in its allocation.
/// This bounds the array payload. The entire call chain can take more stack.
///
/// ```
/// if cfg!(any(target_os = "none", target_os = "espidf")) {
///   assert_eq!(karat::WORK_STACK, 1024);
/// } else {
///   assert_eq!(karat::WORK_STACK, 65_536);
/// }
/// ```
///
/// A binary or library that relies on a lower limit can assert the configured value at compile
/// time:
///
/// ```ignore
/// // Built with RUSTFLAGS='--cfg karat_work_stack="4k"'
/// const _: () = assert!(karat::WORK_STACK == 4096);
/// ```
pub const WORK_STACK: usize = if cfg!(karat_work_stack = "0") {
  0
} else if cfg!(karat_work_stack = "256") {
  256
} else if cfg!(karat_work_stack = "512") {
  512
} else if cfg!(karat_work_stack = "1k") {
  1024
} else if cfg!(karat_work_stack = "2k") {
  2048
} else if cfg!(karat_work_stack = "4k") {
  4096
} else if cfg!(karat_work_stack = "8k") {
  8192
} else if cfg!(karat_work_stack = "16k") {
  16_384
} else if cfg!(karat_work_stack = "32k") {
  32_768
} else if cfg!(karat_work_stack = "64k") {
  cap_work_stack(65_536)
} else if cfg!(karat_work_stack = "128k") {
  cap_work_stack(131_072)
} else if cfg!(karat_work_stack = "256k") {
  cap_work_stack(262_144)
} else if cfg!(karat_work_stack = "max") {
  usize::MAX
} else {
  DEFAULT_WORK_STACK
};

/// Stack budget, in bytes, of the stack-only products, for their arrays and their buffer, of
/// `overflowing_pow`, `inv_ring`, `mul_redc` and `square_redc`, for the choice between the arrays
/// of their fast form and the fewer of their plain form and whether a buffer larger than the fewer
/// is used, and of the window table of `pow_mod`. Under `"0"` and `"max"`, it falls back to the
/// target default (`1024` on bare-metal/ESP-IDF, `65_536` elsewhere) because stack-only paths still
/// run without a heap or inside `const` evaluation.
pub(crate) const TABLE_BUDGET: usize =
  if cfg!(any(karat_work_stack = "0", karat_work_stack = "max")) {
    DEFAULT_WORK_STACK
  } else {
    WORK_STACK
  };

/// The short buffer, in bytes, of the operations that can take the heap: a kibibyte, or
/// `WORK_STACK` where that is less, so that a low limit moves their short working space to the heap
/// too.
#[cfg(any(
  all(test, not(any(karat_test_floats, karat_test_storage))),
  feature = "std",
  feature = "alloc"
))]
pub(crate) const LOCAL_WORK: usize = if WORK_STACK < 1024 { WORK_STACK } else { 1024 };

pub mod aliases;
#[cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr")))
)]
mod alloy;
#[cfg(feature = "arbitrary")]
#[cfg_attr(docsrs, doc(cfg(feature = "arbitrary")))]
mod arbitrary;
#[cfg(feature = "rkyv")]
#[cfg_attr(docsrs, doc(cfg(feature = "rkyv")))]
mod archive;
#[cfg(any(
  target_has_atomic = "8",
  target_has_atomic = "16",
  target_has_atomic = "32",
  target_has_atomic = "64"
))]
mod atomic;
// Core has no compare-and-swap here, and `portable-atomic` may have it.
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
  mod atomic;
}
#[cfg(feature = "borsh")]
#[cfg_attr(docsrs, doc(cfg(feature = "borsh")))]
mod borsh;
#[cfg(feature = "bytemuck")]
#[cfg_attr(docsrs, doc(cfg(feature = "bytemuck")))]
mod bytemuck;
mod bytes;
pub mod db;
mod decimal;
#[cfg(all(feature = "defmt", target_os = "none"))]
#[cfg_attr(docsrs, doc(cfg(all(feature = "defmt", target_os = "none"))))]
mod defmt;
mod float;
mod format;
#[cfg(feature = "async-graphql")]
#[cfg_attr(docsrs, doc(cfg(feature = "async-graphql")))]
mod graphql;
mod hash;
mod int;
mod integer;
mod layout;
#[cfg(feature = "maths")]
mod maths;
#[cfg(all(feature = "ndarray", target_has_atomic = "ptr"))]
#[cfg_attr(docsrs, doc(cfg(all(feature = "ndarray", target_has_atomic = "ptr"))))]
mod ndarray;
#[cfg(feature = "num-bigint")]
#[cfg_attr(docsrs, doc(cfg(feature = "num-bigint")))]
mod num_bigint;
#[cfg(feature = "num-traits")]
#[cfg_attr(docsrs, doc(cfg(feature = "num-traits")))]
mod num_traits;
mod number_text;
#[cfg(feature = "proptest")]
#[cfg_attr(docsrs, doc(cfg(feature = "proptest")))]
pub mod proptest;
#[cfg(any(
  feature = "pyo3",
  all(test, not(any(karat_test_integers, karat_test_floats)))
))]
#[cfg_attr(docsrs, doc(cfg(feature = "pyo3")))]
pub mod python;
#[cfg(feature = "quickcheck")]
mod quickcheck;
#[cfg(feature = "rand")]
#[cfg_attr(docsrs, doc(cfg(feature = "rand")))]
pub mod rand;
#[cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr"))]
#[cfg_attr(
  docsrs,
  doc(cfg(all(feature = "alloy-rlp", target_has_atomic = "ptr")))
)]
mod rlp;
pub mod rounding;
#[cfg(any(feature = "arbitrary", feature = "proptest", feature = "quickcheck"))]
mod sample;
#[cfg(feature = "parity-scale-codec")]
#[cfg_attr(docsrs, doc(cfg(feature = "parity-scale-codec")))]
mod scale;
#[cfg(all(feature = "schemars", target_has_atomic = "ptr"))]
#[cfg_attr(docsrs, doc(cfg(all(feature = "schemars", target_has_atomic = "ptr"))))]
mod schemars;
#[cfg(feature = "serde")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde")))]
pub mod serde;
#[cfg(feature = "subtle")]
#[cfg_attr(docsrs, doc(cfg(feature = "subtle")))]
mod subtle;
pub mod traits;
mod view;
#[cfg(feature = "wasm")]
#[cfg_attr(docsrs, doc(cfg(feature = "wasm")))]
pub mod wasm;
pub mod web3;
mod width;
#[cfg(feature = "zeroize")]
#[cfg_attr(docsrs, doc(cfg(feature = "zeroize")))]
mod zeroize;

/// The items that the expansions of [`dec!`], [`n!`], [`b!`] and [`h!`] name from the crate that
/// calls them. They are not part of the API, and may change in any release.
#[doc(hidden)]
pub mod __private {
  pub use core::{concat, primitive::str, stringify};

  pub use crate::{
    bytes::{BytesLiteral, HashLiteral},
    decimal::{DecimalLiteral, LiteralText},
    integer::IntegerLiteral,
  };

  /// A value of type `T`. The expansions of `dec!`, `n!`, `b!` and `h!` with `as Type` give their
  /// value the type through this struct, outside the block whose items would shadow a name in the
  /// type.
  pub struct Typed<T> {
    /// The value.
    pub value: T,
  }
}
