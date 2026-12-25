//! Atomic wrappers for karat's fixed-width integers and decimals.

use core::{fmt, marker::PhantomData, sync::atomic::Ordering};

use typenum::Sum;

use crate::{BitWidth, Decimal, DigitCount, Int, Uint, layout::Token};

mod cell;
mod decimal;
mod integer;
#[cfg(feature = "serde")]
mod serde;

#[cfg(test)]
mod tests;

mod sealed {
  use core::sync::atomic::Ordering;

  use crate::layout::Token;

  /// An atomic cell of a native integer `Raw`, with the operations of every cell: core's atomics
  /// of 8 to 64 bits and `portable-atomic`'s of 128 bits implement it.
  pub trait RawCell: Sized {
    /// The integer in the cell.
    type Raw: Copy;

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
    /// Whether the cell's operations take no lock.
    fn is_lock_free() -> bool;
  }

  /// Seals [`AtomicValue`](super::AtomicValue): the cell of a value type, and the conversions
  /// between a value and the cell's integer, which is the value's own storage.
  ///
  /// A bound `T: AtomicValue` makes these methods callable from any crate, so each takes a
  /// [`Token`]: `from_raw` requires a valid storage of `T`.
  pub trait AtomicCell: Sized {
    /// The cell that holds a value.
    type Cell: RawCell;

    /// The storage of `self`.
    fn into_raw(self, token: Token) -> <Self::Cell as RawCell>::Raw;

    /// The value whose storage is `raw`. Requires `raw` to be a valid storage of `Self`.
    fn from_raw(raw: <Self::Cell as RawCell>::Raw, token: Token) -> Self;
  }

  /// Implemented only for the `typenum` numbers that are not zero: an atomic integer has at least
  /// one bit.
  #[diagnostic::on_unimplemented(
    message = "an atomic integer needs at least one bit",
    label = "`Bits` is zero",
    note = "zero bits hold one value, which needs no atomic"
  )]
  pub trait AtomicBits {}

  impl<U, B> AtomicBits for typenum::UInt<U, B> {}
}

/// A value type that [`Atomic`] can hold on this target.
///
/// Implemented for [`Uint<B, R>`](Uint) and [`Int<B, R>`](Int) with `B >= 1` and for
/// [`Decimal<I, F, R>`](Decimal), over a native storage `R` of 8 to 64 bits (`u8` to `u64` and
/// `i8` to `i64`) whenever the target supports compare-and-swap at that width
/// (`target_has_atomic`), and over `u128` and `i128` with the `portable-atomic` feature on targets
/// with atomic pointers (`target_has_atomic = "ptr"`).
///
/// Generic code working with `Atomic<T>` bounds `T: AtomicValue`.
///
/// This trait is sealed and cannot be implemented outside this crate.
#[diagnostic::on_unimplemented(
  message = "`{Self}` has no atomic in karat",
  label = "not a type that `Atomic` holds on this target",
  note = "`Atomic` holds `Uint` and `Int` of at least one bit and `Decimal`, over a native storage, `u8` to `u64` and `i8` to `i64` on a target with compare-and-swap at that width, and `u128` and `i128` with the `portable-atomic` feature on a target with atomic pointers"
)]
pub trait AtomicValue: sealed::AtomicCell {}

/// An atomic [`Uint`], [`Int`] or [`Decimal`], which threads change through a shared reference.
///
/// `Atomic<T>` wraps the atomic cell for `T`'s native storage. The aliases [`AtomicUint`],
/// [`AtomicInt`] and [`AtomicDecimal`] name `Atomic<Uint<Bits, Repr>>`, `Atomic<Int<Bits, Repr>>`
/// and `Atomic<Decimal<Integral, Fraction, Repr>>`, and [`aliases`](crate::aliases) provides width
/// aliases from `AtomicU1` to `AtomicU63` and `AtomicI1` to `AtomicI63` (and `65` to `127` with
/// `portable-atomic`, omitting the native widths 8, 16, 32, 64 and 128). Each row exists wherever
/// its target gate holds.
///
/// Each storage has its own `const fn` `new`, so a path that leaves the type to inference, such as
/// `Atomic::new(value)`, is ambiguous (E0034): name it, as `AtomicU7::new(value)` does, or write
/// `Atomic::from(value)`.
///
/// # Types and targets
///
/// | `T` | Cell | Exists where |
/// |---|---|---|
/// | `Uint<B, u8>`, `Int<B, i8>`, `Decimal<I, F, u8>`, `Decimal<I, F, i8>` | `AtomicU8`, `AtomicI8` | `target_has_atomic = "8"` |
/// | `Uint<B, u16>`, `Int<B, i16>`, `Decimal<I, F, u16>`, `Decimal<I, F, i16>` | `AtomicU16`, `AtomicI16` | `target_has_atomic = "16"` |
/// | `Uint<B, u32>`, `Int<B, i32>`, `Decimal<I, F, u32>`, `Decimal<I, F, i32>` | `AtomicU32`, `AtomicI32` | `target_has_atomic = "32"` |
/// | `Uint<B, u64>`, `Int<B, i64>`, `Decimal<I, F, u64>`, `Decimal<I, F, i64>` | `AtomicU64`, `AtomicI64` | `target_has_atomic = "64"` |
/// | `Uint<B, u128>`, `Int<B, i128>`, `Decimal<I, F, u128>`, `Decimal<I, F, i128>` | `portable_atomic::AtomicU128`, `portable_atomic::AtomicI128` | `all(feature = "portable-atomic", target_has_atomic = "ptr")` |
///
/// Core gates its atomic types on `target_has_atomic_load_store` and their read-modify-writes on
/// `target_has_atomic`, but `target_has_atomic_load_store` is unstable outside core. Every row of
/// `Atomic` is therefore gated on `target_has_atomic`: on `thumbv6m-none-eabi`, which lacks
/// compare-and-swap, karat provides no atomics; on `thumbv7em-none-eabihf`, there are no 64-bit
/// atomics. Zero-bit integers, non-zero integers, array and heap storages, wide decimals,
/// [`Scaled`](crate::Scaled) and native integers are not admitted.
///
/// ## 128 bits
///
/// The `portable-atomic` feature turns on `portable-atomic` with its `fallback` feature and
/// nothing else (`std` forwards weakly to `portable-atomic`'s `std` feature). On x86-64 its
/// run-time detection uses `cmpxchg16b` where the CPU supports it; AArch64 and other 64-bit
/// targets with a native double-word instruction use it; any other target uses
/// `portable-atomic`'s global locks, which `is_lock_free` reports as `false`. A lock-based atomic
/// is not lock-free, so using one from a signal handler or an interrupt handler can deadlock
/// against the code it interrupted.
///
/// karat needs `portable-atomic` 1.14 or later, and its manifest asks only for `1`: an older
/// version that a lock file holds either does not compile with karat or has a bug in a 128-bit
/// operation.
///
/// karat never enables `portable-atomic`'s `critical-section` feature or its `unsafe-assume-*`
/// options, which belong to the final binary. On a target without atomic pointers, such as
/// `thumbv6m-none-eabi`, the feature adds nothing, also where a binary enables one of those: karat
/// depends on `portable-atomic`, and gates its 128-bit cells, on `target_has_atomic = "ptr"`.
/// Wherever core provides a cell, karat keeps core's cell regardless of features, so with
/// `portable-atomic` enabled `thumbv7em-none-eabihf` gains `Atomic<Uint<U100>>` while still having
/// no atomic of 33 to 64 bits.
///
/// # Representation
///
/// `Atomic<T>` is `#[repr(transparent)]` over the underlying cell, which stores `T`'s own native
/// storage: a partial width sits in the low `Bits` bits, zero-extended for [`Uint`] and
/// sign-extended for [`Int`].
///
/// `Atomic<T>` has the size and the bit patterns of `T`, and the alignment of the cell, which is
/// its size: on some 32-bit targets that is more than `T`'s. `as_ptr` returns a `*mut T`, which is
/// always aligned for `T`; a `*mut T` need not be aligned for `Atomic<T>`.
///
/// # The cell's methods and loops
///
/// Every method maintains the zero- or sign-extension invariant in the cell:
///
/// | Operation | Implementation |
/// |---|---|
/// | `load`, `store`, `swap`, `compare_exchange`, `compare_exchange_weak` | the cell's own method |
/// | `fetch_and`, `fetch_or`, `fetch_xor` | the cell's own method: operands are already extended and the result stays so |
/// | `fetch_max`, `fetch_min` | compare-and-swap loop on a storage of 8 or 16 bits; the cell's own method on a wider one, where zero- and sign-extended values order as the integer does |
/// | `fetch_add`, `fetch_sub` (wrapping at `Bits`) | the cell's own method at a full width (`Bits == storage::BITS`); compare-and-swap loop at a partial width |
/// | `fetch_nand` | the cell's own method for `Int` (any width) and full-width `Uint`; compare-and-swap loop for partial-width `Uint` |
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
///   of a partial-width `Uint`, `fetch_max` and `fetch_min` on a storage of 8 or 16 bits, and the
///   saturating forms) load and fail with `Ordering::Relaxed`.
/// - Checked forms (`fetch_checked_add` and `fetch_checked_sub`) can return what they read
///   without writing, so they load and fail with the strongest failure ordering allowed by
///   `order` (`Release` to `Relaxed`, `AcqRel` to `Acquire`, others unchanged).
/// - Saturating forms, and `fetch_max` and `fetch_min` in their loop, perform the exchange also
///   where the value does not change, so that they order as a single read-modify-write.
///
/// # Checked and saturating forms
///
/// `fetch_checked_add` and `fetch_checked_sub` return `Ok(previous)` if the result fits in `Bits`
/// bits, or `Err(current)` leaving the value unchanged on overflow. `fetch_saturating_add` and
/// `fetch_saturating_sub` clamp the result to the type's bounds and return the previous value.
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
  // (`Uint`) or sign-extended (`Int`) into the cell's high bits. Every method writes a value of
  // `T`, so every read is one.
  cell: <T as sealed::AtomicCell>::Cell,
  value: PhantomData<T>,
}

/// An atomic [`Uint`]: `AtomicUint<U7>` is `Atomic<Uint<U7, u8>>`.
pub type AtomicUint<Bits, Repr = <Bits as BitWidth>::Unsigned> = Atomic<Uint<Bits, Repr>>;

/// An atomic [`Int`]: `AtomicInt<U7>` is `Atomic<Int<U7, i8>>`.
pub type AtomicInt<Bits, Repr = <Bits as BitWidth>::Signed> = Atomic<Int<Bits, Repr>>;

/// An atomic [`Decimal`]: `AtomicDecimal<U10, U8>` is `Atomic<Decimal<U10, U8, i64>>`.
pub type AtomicDecimal<Integral, Fraction, Repr = <Sum<Integral, Fraction> as DigitCount>::Signed> =
  Atomic<Decimal<Integral, Fraction, Repr>>;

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
  /// Returns `Ok(previous)` if the exchange succeeded, or `Err(actual)` otherwise.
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
  /// Unlike [`compare_exchange`](Self::compare_exchange), this method is allowed to spuriously
  /// fail even when the comparison succeeds.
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
  /// Always `true` for core's cells, and `portable-atomic`'s answer for 128 bits.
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
