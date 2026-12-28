//! Atomic wrappers for karat's fixed-width integers, sets of flags, decimals and floats.

use core::{fmt, marker::PhantomData, sync::atomic::Ordering};

use typenum::Sum;

use crate::{
  BinaryFormat, BitWidth, Decimal, DigitCount, FixedBits, Float, Ieee, Int, Uint, layout::Token,
};

/// Calls the row macro `$rows` for each width at which core has no compare-and-swap on the target
/// and `portable-atomic` has it in this build.
///
/// `cfg_has_atomic_8!` also expands where the type has only `load` and `store`, so each row needs
/// `cfg_has_atomic_cas!` as well.
macro_rules! portable_rows {
  ($rows:ident) => {
    #[cfg(all(feature = "portable-atomic", not(target_has_atomic = "8")))]
    portable_atomic::cfg_has_atomic_cas! { portable_atomic::cfg_has_atomic_8! {
      $rows!(@portable u8 AtomicU8, i8 AtomicI8);
    } }
    #[cfg(all(feature = "portable-atomic", not(target_has_atomic = "16")))]
    portable_atomic::cfg_has_atomic_cas! { portable_atomic::cfg_has_atomic_16! {
      $rows!(@portable u16 AtomicU16, i16 AtomicI16);
    } }
    #[cfg(all(feature = "portable-atomic", not(target_has_atomic = "32")))]
    portable_atomic::cfg_has_atomic_cas! { portable_atomic::cfg_has_atomic_32! {
      $rows!(@portable u32 AtomicU32, i32 AtomicI32);
    } }
    #[cfg(all(feature = "portable-atomic", not(target_has_atomic = "64")))]
    portable_atomic::cfg_has_atomic_cas! { portable_atomic::cfg_has_atomic_64! {
      $rows!(@portable u64 AtomicU64, i64 AtomicI64);
    } }
    // The row of 128 bits that is written out in each file has the opposite gate.
    #[cfg(all(feature = "portable-atomic", not(target_has_atomic = "ptr")))]
    portable_atomic::cfg_has_atomic_cas! { portable_atomic::cfg_has_atomic_128! {
      $rows!(@portable u128 AtomicU128, i128 AtomicI128);
    } }
  };
}
pub(crate) use portable_rows;

#[cfg(not(all(test, loom)))]
mod casts;
mod cell;
mod decimal;
mod float;
mod integer;
#[cfg(all(feature = "schemars", target_has_atomic = "ptr"))]
mod schemars;
#[cfg(feature = "serde")]
mod serde;
#[cfg(all(feature = "zeroize", not(all(test, loom))))]
mod zeroize;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
mod tests;

mod sealed {
  use core::sync::atomic::Ordering;

  use crate::{layout::Token, view::atomic::PlainBits};

  /// An atomic cell of a native integer `Raw`, with the operations of every cell: core's atomics
  /// of 8 to 64 bits, and `portable-atomic`'s of 128 bits and of the widths that core lacks on
  /// the target, implement it.
  pub trait RawCell: Sized {
    /// The integer in the cell.
    type Raw: Copy + core::ops::Not<Output = Self::Raw>;

    /// A cell that holds `raw`.
    fn new(raw: Self::Raw) -> Self;
    /// The cell's `load`.
    fn load(&self, order: Ordering) -> Self::Raw;
    /// The cell's `store`.
    fn store(&self, raw: Self::Raw, order: Ordering);
    /// The cell's `swap`.
    fn swap(&self, raw: Self::Raw, order: Ordering) -> Self::Raw;
    /// The cell's `compare_exchange`.
    fn compare_exchange(
      &self,
      current: Self::Raw,
      new: Self::Raw,
      success: Ordering,
      failure: Ordering,
    ) -> Result<Self::Raw, Self::Raw>;
    /// The cell's `compare_exchange_weak`.
    fn compare_exchange_weak(
      &self,
      current: Self::Raw,
      new: Self::Raw,
      success: Ordering,
      failure: Ordering,
    ) -> Result<Self::Raw, Self::Raw>;
    /// Zeroes the integer in the cell with a write that the compiler keeps.
    #[cfg(all(feature = "zeroize", not(all(test, loom))))]
    fn wipe(&mut self);
    /// The cell's `fetch_xor`.
    fn fetch_xor(&self, raw: Self::Raw, order: Ordering) -> Self::Raw;
    /// The cell's `fetch_and`.
    fn fetch_and(&self, raw: Self::Raw, order: Ordering) -> Self::Raw;
    /// Whether the cell's operations take no lock.
    fn is_lock_free() -> bool;
  }

  /// Seals [`AtomicValue`](super::AtomicValue): the cell of a value type, and the conversions
  /// between a value and the cell's integer, which is the value's own storage.
  ///
  /// A bound `T: AtomicValue` makes these methods callable from any crate, so each takes a
  /// [`Token`]: `from_raw` requires a valid storage of `T`.
  ///
  /// [`PlainBits`] is what the casts between a value and its atomic ask of the value.
  pub trait AtomicCell: PlainBits + Sized {
    /// The cell that holds a value.
    type Cell: RawCell;

    /// The storage of `self`.
    fn into_raw(self, token: Token) -> <Self::Cell as RawCell>::Raw;

    /// The value whose storage is `raw`. Requires `raw` to be a valid storage of `Self`.
    fn from_raw(raw: <Self::Cell as RawCell>::Raw, token: Token) -> Self;
  }

  /// A cell that has the alignment of its integer on this target, by core's
  /// `target_has_atomic_primitive_alignment`.
  ///
  /// It decides where [`Atomic::from_mut`](super::Atomic::from_mut) exists. That the cast is sound
  /// there rests on an assertion in the cast, not on this trait. `portable-atomic`'s cells do not
  /// implement it, since no `cfg` tells it for them.
  #[cfg(not(all(test, loom)))]
  pub trait PrimitiveAlignment {}

  /// Implemented only for the `typenum` numbers that are not zero: an atomic integer or set of
  /// flags has at least one bit.
  #[diagnostic::on_unimplemented(
    message = "an atomic needs at least one bit",
    label = "`Bits` is zero",
    note = "zero bits hold one value, which needs no atomic"
  )]
  pub trait AtLeastOneBit {}

  impl<U, B> AtLeastOneBit for typenum::UInt<U, B> {}
}

/// A value type that [`Atomic`] can hold on this target.
///
/// Implemented for [`Uint<B, R>`](Uint), [`Int<B, R>`](Int) and [`FixedBits<B, R>`](FixedBits)
/// with `B >= 1`, for [`Decimal<I, F, R>`](Decimal) and for [`Float<E, M, C, R>`](Float), over a
/// native storage `R` of 8 to 64 bits (`u8` to `u64` and `i8` to `i64`) whenever the target
/// supports compare-and-swap at that width (`target_has_atomic`), and with the `portable-atomic`
/// feature also over `u128` and `i128` and over the storages of the widths that the target lacks,
/// wherever that crate has the cell; and for `f32` and `f64`, at 32 and 64 bits.
///
/// Generic code working with `Atomic<T>` bounds `T: AtomicValue`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no atomic in karat",
  label = "not a type that `Atomic` holds on this target",
  note = "`Atomic` holds `Uint`, `Int` and `FixedBits` of at least one bit, `Decimal` and `Float`, over a native storage: `u8` to `u64` and `i8` to `i64` on a target with compare-and-swap at that width, and with the `portable-atomic` feature also `u128`, `i128` and the widths that the target lacks; and `f32` and `f64`"
)]
pub trait AtomicValue: sealed::AtomicCell {}

/// An atomic [`Uint`], [`Int`], [`FixedBits`], [`Decimal`] or [`Float`], or an atomic `f32` or
/// `f64`, which threads change through a shared reference.
///
/// `Atomic<T>` wraps the atomic cell for `T`'s native storage. The aliases [`AtomicUint`],
/// [`AtomicInt`], [`AtomicBits`], [`AtomicDecimal`] and [`AtomicFloat`] name
/// `Atomic<Uint<Bits, Repr>>`, `Atomic<Int<Bits, Repr>>`, `Atomic<FixedBits<Bits, Repr>>`,
/// `Atomic<Decimal<Integral, Fraction, Repr>>` and `Atomic<Float<E, M, C, Repr>>`, and
/// [`aliases`](crate::aliases) provides width aliases from `AtomicU1` to `AtomicU63` and
/// `AtomicI1` to `AtomicI63` (and `65` to `127` with `portable-atomic`, omitting the native widths
/// 8, 16, 32, 64 and 128), format aliases from `AtomicF16` to `AtomicF4E2M1`, and `AtomicF32` and
/// `AtomicF64`. Each row exists wherever its target gate holds.
///
/// Each storage has its own `const fn` `new`, so a path that leaves the type to inference, such as
/// `Atomic::new(value)`, is ambiguous (E0034): name it, as `AtomicU7::new(value)` does, or write
/// `Atomic::from(value)`.
///
/// # Types and targets
///
/// | `T` | Cell | Exists where |
/// |---|---|---|
/// | `Uint<B, u8>`, `Int<B, i8>`, `FixedBits<B, u8>`, `Decimal<I, F, u8>`, `Decimal<I, F, i8>`, `Float<E, M, C, u8>` | `AtomicU8`, `AtomicI8` | `target_has_atomic = "8"`, or `portable-atomic` has 8 bits |
/// | `Uint<B, u16>`, `Int<B, i16>`, `FixedBits<B, u16>`, `Decimal<I, F, u16>`, `Decimal<I, F, i16>`, `Float<E, M, C, u16>` | `AtomicU16`, `AtomicI16` | `target_has_atomic = "16"`, or `portable-atomic` has 16 bits |
/// | `Uint<B, u32>`, `Int<B, i32>`, `FixedBits<B, u32>`, `Decimal<I, F, u32>`, `Decimal<I, F, i32>`, `Float<E, M, C, u32>`, `f32` | `AtomicU32`, `AtomicI32` | `target_has_atomic = "32"`, or `portable-atomic` has 32 bits |
/// | `Uint<B, u64>`, `Int<B, i64>`, `FixedBits<B, u64>`, `Decimal<I, F, u64>`, `Decimal<I, F, i64>`, `Float<E, M, C, u64>`, `f64` | `AtomicU64`, `AtomicI64` | `target_has_atomic = "64"`, or `portable-atomic` has 64 bits |
/// | `Uint<B, u128>`, `Int<B, i128>`, `FixedBits<B, u128>`, `Decimal<I, F, u128>`, `Decimal<I, F, i128>`, `Float<E, M, C, u128>` | `portable_atomic::AtomicU128`, `portable_atomic::AtomicI128` | `portable-atomic` has 128 bits |
///
/// "`portable-atomic` has" a width where the `portable-atomic` feature is on and that crate has
/// compare-and-swap at the width in this build.
///
/// A cell of 8 to 64 bits is core's wherever the target has compare-and-swap at that width, with or
/// without a feature. Core gates its atomic types on `target_has_atomic_load_store` and their
/// read-modify-writes on `target_has_atomic`, but `target_has_atomic_load_store` is unstable
/// outside core, so a cell that has `load` and `store` alone is not used. Where core has no
/// compare-and-swap at a width, the `portable-atomic` feature gives that crate's cell, such as 64
/// bits on `thumbv7em-none-eabihf`.
///
/// On `thumbv6m-none-eabi` and on RISC-V without the A extension, that crate has cells only in a
/// build that turns on its `critical-section` feature or its `unsafe-assume-single-core` option;
/// without them the feature adds nothing there. On AVR and MSP430 it always has them. karat turns
/// on neither of the two: the choice belongs to the final binary.
///
/// Zero-bit integers, non-zero integers, arrays of limbs (for integers and floats), heap storages,
/// wide decimals, [`Scaled`](crate::Scaled) and native integers are not admitted.
///
/// ## Cells of `portable-atomic`
///
/// The `portable-atomic` feature turns on `portable-atomic` with its `fallback` feature and
/// nothing else (`std` forwards weakly to `portable-atomic`'s `std` feature). For 128 bits, its
/// run-time detection on x86-64 uses `cmpxchg16b` where the CPU supports it, and AArch64 and other
/// 64-bit targets with a native double-word instruction use that.
///
/// Any other cell of `portable-atomic`, of 128 bits or of a width that core lacks, may take a
/// global lock or turn interrupts off, and `is_lock_free` is `false` where it takes a lock or a
/// critical section. A cell with a lock can deadlock in a signal handler or an interrupt handler
/// against the code that it interrupted.
///
/// A library that names an atomic on a target without compare-and-swap guards the item with
/// `portable_atomic::cfg_has_atomic_cas!`, since only the final binary decides whether the cell is
/// there.
///
/// # Representation
///
/// `Atomic<T>` is `#[repr(transparent)]` over the underlying cell, which stores `T`'s own native
/// storage: a partial width sits in the low `Bits` bits, zero-extended for [`Uint`],
/// [`FixedBits`] and [`Float`] and sign-extended for [`Int`].
///
/// `Atomic<T>` has the size and the bit patterns of `T`, and the alignment of the cell, which is
/// its size: on some 32-bit targets that is more than `T`'s. `as_ptr` returns a `*mut T`, which is
/// always aligned for `T`; a `*mut T` need not be aligned for `Atomic<T>`.
///
/// # Casts
///
/// As core's atomics do, `Atomic<T>` casts between values and atomics in place, and each function
/// is a `const fn`:
///
/// | Function | Takes | Gives | Exists |
/// |---|---|---|---|
/// | [`get_mut`](Self::get_mut), [`get_mut_slice`](Self::get_mut_slice) | atomics, borrowed exclusively | their values | for every `T` |
/// | [`from_mut`](Self::from_mut), [`from_mut_slice`](Self::from_mut_slice) | values, borrowed exclusively | atomics of them | where `T` is aligned as `Atomic<T>` is |
/// | [`from_ptr`](Self::from_ptr), an `unsafe fn` | a pointer to a value | an atomic of it | for every `T` |
///
/// There is no cast from `&T`: a shared reference to a plain value promises that nobody writes it.
///
/// # The cell's methods and loops
///
/// Every method maintains the zero- or sign-extension invariant in the cell:
///
/// | Operation | Implementation |
/// |---|---|
/// | `load`, `store`, `swap`, `compare_exchange`, `compare_exchange_weak` | the cell's own method |
/// | `fetch_and`, `fetch_or`, `fetch_xor` | the cell's own method: operands are already extended and the result stays so |
/// | `fetch_max`, `fetch_min` | compare-and-swap loop on a storage of 8 or 16 bits; the cell's own method on a wider one, where zero- and sign-extended values order as the integer does; for a float a compare-and-swap loop at every width |
/// | `fetch_add`, `fetch_sub` (wrapping at `Bits`) | the cell's own method at a full width (`Bits == storage::BITS`); compare-and-swap loop at a partial width; for a float a compare-and-swap loop at every width |
/// | `fetch_nand` | the cell's own method for `Int` (any width) and full-width `Uint` and `FixedBits`; compare-and-swap loop for partial-width `Uint` and `FixedBits` |
/// | `fetch_neg`, `fetch_abs` | the cell's own `fetch_xor` and `fetch_and`, on the sign bit |
/// | `bit_set`, `bit_clear`, `bit_toggle` | the cell's own `fetch_or`, `fetch_and` and `fetch_xor`, at every width |
/// | `fetch_checked_add`, `fetch_checked_sub`, `fetch_saturating_add`, `fetch_saturating_sub` | compare-and-swap loop at every width |
///
/// Whether a method of the cell is one instruction depends on the target. For a cell of up to 64
/// bits, x86-64 has one for `swap`, `fetch_add` and `fetch_sub`, and runs a compare-and-swap loop
/// for `fetch_max`, `fetch_min` and `fetch_nand`, and for `fetch_and`, `fetch_or` and `fetch_xor`
/// where the previous value is used; its read-modify-writes of 128 bits are loops or take a lock.
///
/// A partial width computes `fetch_add` and `fetch_sub` by compare-and-swap, which costs about the
/// same as the cell's own method without contention and more under heavy contention on one
/// counter; a counter that many threads update should be a full-width type, such as
/// `Atomic<Uint<U64, u64>>` or core's `AtomicU64`, whose add is one instruction on x86-64 and on
/// AArch64 with LSE.
///
/// # Orderings
///
/// Every method honors core's memory ordering contracts and panics on the same invalid orderings
/// (`load` on `Release` or `AcqRel`, `store` on `Acquire` or `AcqRel`, `compare_exchange` and
/// `compare_exchange_weak` on a failure ordering of `Release` or `AcqRel`, and `try_update` and
/// `update` on a `fetch_order` of `Release` or `AcqRel`).
///
/// For compare-and-swap loops, the successful exchange uses `order`:
///
/// - Operations that always write (`fetch_add` and `fetch_sub` at a partial width, `fetch_nand`
///   of a partial-width `Uint` or `FixedBits`, `fetch_max` and `fetch_min` on a storage of 8 or
///   16 bits, the saturating forms, and `fetch_add`, `fetch_sub`, `fetch_max` and `fetch_min` of a
///   float) load and fail with `Ordering::Relaxed`.
/// - Checked forms (`fetch_checked_add` and `fetch_checked_sub`) can return what they read
///   without writing, so they load and fail with the strongest failure ordering allowed by
///   `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged).
/// - Saturating forms, `fetch_max` and `fetch_min` in their loop, and `fetch_add` and `fetch_sub`
///   of a float perform the exchange also where the value does not change, so that they order as a
///   single read-modify-write.
///
/// # Checked and saturating forms
///
/// `fetch_checked_add` and `fetch_checked_sub` return `Ok(previous)` if the result fits in `Bits`
/// bits, or `Err(current)` leaving the value unchanged on overflow. `fetch_saturating_add` and
/// `fetch_saturating_sub` clamp the result to the type's bounds and return the previous value.
///
/// # Flags
///
/// `Atomic<FixedBits<B, R>>` (aliased by [`AtomicBits`]) is a set of flags. `bit_set`, `bit_clear`
/// and `bit_toggle` change one bit in one step and return its previous value, so of the threads
/// that race to set a bit exactly one finds it clear. `fetch_and`, `fetch_or`, `fetch_xor` and
/// `fetch_nand` change all bits at once and return the previous flags. One bit is read with
/// `flags.load(order).bit(index)`. There is no arithmetic, no maximum and no minimum.
///
/// # Decimals
///
/// `Atomic<Decimal<I, F, R>>` (aliased by [`AtomicDecimal`]) stores the decimal's coefficient in
/// its native cell, preserving the range invariant `|c| <= 10^(I + F) - 1` (or `0 <= c <= 10^(I +
/// F) - 1` for unsigned storages) on every write. `compare_exchange` and `compare_exchange_weak`
/// compare coefficients directly (each value has one encoding and no negative zero), and
/// `fetch_max` and `fetch_min` compare them too, since coefficients order as values: in a
/// compare-and-swap loop on a storage of 8 or 16 bits, and by the cell's own method on a wider one.
/// `fetch_checked_add`, `fetch_checked_sub`, `fetch_saturating_add` and `fetch_saturating_sub` run
/// compare-and-swap loops with the same orderings as the integers (`Release` to `Relaxed` and
/// `AcqRel` to `Acquire` for checked forms; `Relaxed` load/failure and unconditional exchange for
/// saturating forms).
///
/// Atomic decimals intentionally omit wrapping arithmetic (wrapping modulo `2^N` has no meaning
/// for a decimal amount), bitwise operations, and multiplication or division (which require a
/// rounding mode). They are intended for statistics and a last-price cell rather than the
/// authoritative state of an amount.
///
/// ```
/// use core::sync::atomic::Ordering;
///
/// use karat::{
///   AtomicDecimal, Decimal,
///   typenum::{U8, U10},
/// };
///
/// type Price = Decimal<U10, U8>;
///
/// static LAST: AtomicDecimal<U10, U8> = AtomicDecimal::<U10, U8>::new(Price::ZERO);
///
/// let price: Price = "64250.5".parse()?;
/// LAST.store(price, Ordering::Release);
/// assert_eq!(LAST.load(Ordering::Acquire), price);
///
/// // The range of the type bounds the sum, not the 64 bits of the cell.
/// let total = AtomicDecimal::<U10, U8>::new(Price::MAX);
/// assert_eq!(
///   total.fetch_checked_add(price, Ordering::AcqRel),
///   Err(Price::MAX)
/// );
/// assert_eq!(
///   total.fetch_saturating_add(price, Ordering::AcqRel),
///   Price::MAX
/// );
/// # Ok::<(), karat::ParseError>(())
/// ```
///
/// # Floats
///
/// `Atomic<Float<E, M, C, R>>`, aliased by [`AtomicFloat`], and `Atomic<f32>` and `Atomic<f64>`
/// hold the bits of a float. `fetch_add` and `fetch_sub` store what `+` and `-` of the type give,
/// rounded to nearest, for the formats that have a NaN; a [`FiniteOnly`](crate::FiniteOnly) format
/// has no arithmetic. `fetch_max` and `fetch_min` store the maximum and the minimum of
/// [`BinaryFloat`](crate::BinaryFloat), which order `-0` below `+0` and pass over a NaN.
/// `fetch_neg` and `fetch_abs` change the sign bit alone.
///
/// `compare_exchange` and `compare_exchange_weak` compare the bits, so `+0` and `-0` differ, and a
/// NaN equals a NaN of the same bits. `as_bits` gives the cell itself where the format fills its
/// storage.
///
/// The bits of a NaN that an operation on `f32` or `f64` gives are Rust's to choose, and can
/// differ between targets.
///
/// ```
/// use core::sync::atomic::Ordering;
///
/// use karat::{AtomicF16, AtomicF32, aliases::f16};
///
/// static TOTAL: AtomicF32 = AtomicF32::new(0.0);
///
/// TOTAL.fetch_add(0.25, Ordering::Relaxed);
/// assert_eq!(TOTAL.load(Ordering::Relaxed), 0.25);
///
/// // The order is that of the values, not that of the bits.
/// let least = AtomicF16::new(f16::ONE);
/// least.fetch_min(f16::NEG_ONE, Ordering::Relaxed);
/// assert_eq!(least.as_bits().load(Ordering::Relaxed), 0xbc00);
///
/// // An exchange compares the bits: `-0` is not `+0`.
/// let zero = AtomicF16::new(f16::ZERO);
/// let exchanged =
///   zero.compare_exchange(f16::NEG_ZERO, f16::ONE, Ordering::AcqRel, Ordering::Relaxed);
/// assert!(exchanged.is_err());
/// ```
///
/// # Examples
///
/// ```
/// use core::sync::atomic::Ordering;
///
/// use karat::{AtomicI12, AtomicU7, i12, u7};
///
/// static HITS: AtomicU7 = AtomicU7::new(u7::new(0));
///
/// // 7 bits wrap at 128, as `u7` does.
/// HITS.store(u7::new(127), Ordering::Relaxed);
/// assert_eq!(HITS.fetch_add(u7::new(1), Ordering::Relaxed), u7::new(127));
/// assert_eq!(HITS.load(Ordering::Relaxed), u7::ZERO);
///
/// // The checked form leaves the value unchanged when the result does not fit.
/// let level = AtomicI12::new(i12::new(2040));
/// assert_eq!(
///   level.fetch_checked_add(i12::new(10), Ordering::AcqRel),
///   Err(i12::new(2040))
/// );
/// assert_eq!(
///   level.fetch_saturating_add(i12::new(10), Ordering::AcqRel),
///   i12::new(2040)
/// );
/// assert_eq!(level.load(Ordering::Acquire), i12::MAX);
///
/// // The cell holds the integer's own storage.
/// assert_eq!(size_of::<AtomicU7>(), 1);
/// ```
#[repr(transparent)]
pub struct Atomic<T: AtomicValue> {
  // The cell holds the storage of a value of `T`, as `T` holds it: a partial width zero-extended
  // (`Uint`, `FixedBits` and `Float`) or sign-extended (`Int`) into the cell's high bits. Every
  // method writes a value of `T`, so every read is one. With the `bytemuck` feature other crates
  // write zero bytes too, where they are a value of `T`.
  cell: <T as sealed::AtomicCell>::Cell,
  value: PhantomData<T>,
}

/// An atomic [`Uint`]: `AtomicUint<U7>` is `Atomic<Uint<U7, u8>>`.
pub type AtomicUint<Bits, Repr = <Bits as BitWidth>::Unsigned> = Atomic<Uint<Bits, Repr>>;

/// An atomic [`Int`]: `AtomicInt<U7>` is `Atomic<Int<U7, i8>>`.
pub type AtomicInt<Bits, Repr = <Bits as BitWidth>::Signed> = Atomic<Int<Bits, Repr>>;

/// An atomic set of flags: `AtomicBits<U12>` is `Atomic<FixedBits<U12>>`.
///
/// ```
/// use core::sync::atomic::Ordering;
///
/// use karat::{AtomicBits, FixedBits, typenum::U12};
///
/// static FLAGS: AtomicBits<U12> = AtomicBits::<U12>::new(FixedBits::ZERO);
///
/// // Of the threads that set a bit, the one that finds it clear is the first.
/// assert!(!FLAGS.bit_set(2, Ordering::AcqRel));
/// assert!(FLAGS.bit_set(2, Ordering::AcqRel));
/// assert!(FLAGS.load(Ordering::Acquire).bit(2));
///
/// assert!(FLAGS.bit_clear(2, Ordering::AcqRel));
/// assert!(!FLAGS.load(Ordering::Acquire).bit(2));
/// ```
pub type AtomicBits<Bits, Repr = <Bits as BitWidth>::Unsigned> = Atomic<FixedBits<Bits, Repr>>;

/// An atomic [`Decimal`]: `AtomicDecimal<U10, U8>` is `Atomic<Decimal<U10, U8, i64>>`.
pub type AtomicDecimal<Integral, Fraction, Repr = <Sum<Integral, Fraction> as DigitCount>::Signed> =
  Atomic<Decimal<Integral, Fraction, Repr>>;

/// An atomic [`Float`]: `AtomicFloat<U5, U10>` is `Atomic<Float<U5, U10>>`, an atomic
/// [`f16`](crate::aliases::f16).
pub type AtomicFloat<
  Exponent,
  Significand,
  Encoding = Ieee,
  Repr = <(Exponent, Significand, Encoding) as BinaryFormat>::Repr,
> = Atomic<Float<Exponent, Significand, Encoding, Repr>>;

/// The strongest failure ordering that `order` allows, for a compare-and-swap whose read the
/// caller may receive without a write.
pub(super) const fn failure_ordering(order: Ordering) -> Ordering {
  match order {
    Ordering::Release => Ordering::Relaxed,
    Ordering::AcqRel => Ordering::Acquire,
    other => other,
  }
}

impl<T: AtomicValue> Atomic<T> {
  /// Loads a value from the atomic.
  ///
  /// # Panics
  ///
  /// Panics if `order` is [`Ordering::Release`] or [`Ordering::AcqRel`].
  #[must_use]
  #[inline]
  pub fn load(&self, order: Ordering) -> T {
    use sealed::RawCell;
    T::from_raw(self.cell.load(order), Token::new())
  }

  /// Stores a value into the atomic.
  ///
  /// # Panics
  ///
  /// Panics if `order` is [`Ordering::Acquire`] or [`Ordering::AcqRel`].
  #[inline]
  pub fn store(&self, value: T, order: Ordering) {
    use sealed::RawCell;
    self.cell.store(value.into_raw(Token::new()), order);
  }

  /// Stores a value into the atomic, returning the previous value.
  #[inline]
  pub fn swap(&self, value: T, order: Ordering) -> T {
    use sealed::RawCell;
    T::from_raw(
      self.cell.swap(value.into_raw(Token::new()), order),
      Token::new(),
    )
  }

  /// Stores a value into the atomic if the current value equals `current`.
  ///
  /// The comparison is of the bits in the cell. Returns `Ok(previous)` if the exchange succeeded,
  /// or `Err(actual)` otherwise.
  ///
  /// # Panics
  ///
  /// Panics if `failure` is [`Ordering::Release`] or [`Ordering::AcqRel`].
  #[inline]
  pub fn compare_exchange(
    &self,
    current: T,
    new: T,
    success: Ordering,
    failure: Ordering,
  ) -> Result<T, T> {
    use sealed::RawCell;
    match self.cell.compare_exchange(
      current.into_raw(Token::new()),
      new.into_raw(Token::new()),
      success,
      failure,
    ) {
      Ok(previous) => Ok(T::from_raw(previous, Token::new())),
      Err(actual) => Err(T::from_raw(actual, Token::new())),
    }
  }

  /// Stores a value into the atomic if the current value equals `current`.
  ///
  /// The comparison is of the bits in the cell. Unlike
  /// [`compare_exchange`](Self::compare_exchange), this method is allowed to spuriously fail even
  /// when the comparison succeeds.
  ///
  /// # Panics
  ///
  /// Panics if `failure` is [`Ordering::Release`] or [`Ordering::AcqRel`].
  #[inline]
  pub fn compare_exchange_weak(
    &self,
    current: T,
    new: T,
    success: Ordering,
    failure: Ordering,
  ) -> Result<T, T> {
    use sealed::RawCell;
    match self.cell.compare_exchange_weak(
      current.into_raw(Token::new()),
      new.into_raw(Token::new()),
      success,
      failure,
    ) {
      Ok(previous) => Ok(T::from_raw(previous, Token::new())),
      Err(actual) => Err(T::from_raw(actual, Token::new())),
    }
  }

  /// Fetches the value, passes it to `f`, and if `f` returns `Some(new)` attempts to store `new`,
  /// retrying in a loop until the exchange succeeds or `f` returns `None`.
  ///
  /// Returns `Ok(previous)` if the value was updated, or `Err(current)` if `f` returned `None`.
  ///
  /// `f` may run more than once, as long as it returns `Some`: where another thread has changed
  /// the value in the meantime, or the weak exchange fails spuriously, it runs again on the value
  /// then read. Only the result of its last run is stored.
  ///
  /// `set_order` is the ordering of the exchange that succeeds, and `fetch_order` that of the
  /// loads: they are the `success` and `failure` orderings of
  /// [`compare_exchange`](Self::compare_exchange). So [`Ordering::Acquire`] as `set_order` makes
  /// the store [`Ordering::Relaxed`], and [`Ordering::Release`] makes the load of a successful
  /// update [`Ordering::Relaxed`].
  ///
  /// # Panics
  ///
  /// Panics if `fetch_order` is [`Ordering::Release`] or [`Ordering::AcqRel`].
  #[inline]
  pub fn try_update(
    &self,
    set_order: Ordering,
    fetch_order: Ordering,
    mut f: impl FnMut(T) -> Option<T>,
  ) -> Result<T, T> {
    use sealed::RawCell;
    let mut current = self.cell.load(fetch_order);
    loop {
      let Some(new) = f(T::from_raw(current, Token::new())) else {
        return Err(T::from_raw(current, Token::new()));
      };
      match self.cell.compare_exchange_weak(
        current,
        new.into_raw(Token::new()),
        set_order,
        fetch_order,
      ) {
        Ok(previous) => return Ok(T::from_raw(previous, Token::new())),
        Err(actual) => current = actual,
      }
    }
  }

  /// Fetches the value, applies `f` to it and stores the result, retrying until the exchange
  /// succeeds and returning the previous value.
  ///
  /// `f` may run more than once: where another thread has changed the value in the meantime, or
  /// the weak exchange fails spuriously, it runs again on the value then read. Only the result of
  /// its last run is stored. The two orderings are those of [`try_update`](Self::try_update):
  /// `set_order` that of the exchange that succeeds, and `fetch_order` that of the loads.
  ///
  /// # Panics
  ///
  /// Panics if `fetch_order` is [`Ordering::Release`] or [`Ordering::AcqRel`].
  #[inline]
  pub fn update(&self, set_order: Ordering, fetch_order: Ordering, mut f: impl FnMut(T) -> T) -> T {
    match self.try_update(set_order, fetch_order, |value| Some(f(value))) {
      Ok(previous) | Err(previous) => previous,
    }
  }

  /// `fetch_max` and `fetch_min`, which return the previous value: `pick` gives the maximum or the
  /// minimum of the current value and the operand, and `own` runs the cell's own method for it.
  #[inline]
  fn fetch_extremum(
    &self,
    order: Ordering,
    pick: impl FnMut(T) -> T,
    own: impl FnOnce(&Self) -> T,
  ) -> T {
    // The compiler's own code for a maximum or a minimum of 8 or 16 bits is reported wrong on
    // AArch64 with LSE, older ARM, MIPS and PowerPC (llvm/llvm-project#61880, #61881, #61882 and
    // rust-lang/rust#100650), so those storages run the loop, on every target. The loop stores
    // also where the value does not change, so that `order` holds there too.
    if size_of::<<T::Cell as sealed::RawCell>::Raw>() <= 2 {
      self.update(order, Ordering::Relaxed, pick)
    } else {
      own(self)
    }
  }

  /// Returns `true` if operations on this atomic type are lock-free on the current target.
  ///
  /// Always `true` for core's cells, and `portable-atomic`'s answer for its own.
  #[must_use]
  #[inline]
  pub fn is_lock_free() -> bool {
    use sealed::RawCell;
    <T as sealed::AtomicCell>::Cell::is_lock_free()
  }
}

impl<T: AtomicValue + fmt::Debug> fmt::Debug for Atomic<T> {
  /// Formats the current value loaded with [`Ordering::Relaxed`].
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(&self.load(Ordering::Relaxed), f)
  }
}

impl<T: AtomicValue + Default> Default for Atomic<T> {
  /// Creates an atomic holding `T::default()` (zero).
  #[inline]
  fn default() -> Self {
    Self::from(T::default())
  }
}

impl<T: AtomicValue> From<T> for Atomic<T> {
  #[inline]
  fn from(value: T) -> Self {
    use sealed::RawCell;
    Self {
      cell: <T as sealed::AtomicCell>::Cell::new(value.into_raw(Token::new())),
      value: PhantomData,
    }
  }
}
