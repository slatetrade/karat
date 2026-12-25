//! Atomic sets of flags, [`Atomic`](crate::Atomic) over [`FixedBits`](crate::FixedBits), against
//! the operators of `u128`.

use core::{
  any::TypeId,
  sync::atomic::Ordering::{self, AcqRel, Acquire, Relaxed, Release, SeqCst},
};

use std::{
  format,
  panic::{AssertUnwindSafe, catch_unwind},
  thread,
  vec::Vec,
};
use typenum::{U1, U7, U8, U12, U16, U24, U33, U48, U64};
#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
use typenum::{U100, U128};

use super::basics::check_basic_ops;
use crate::{
  Atomic, AtomicBits, FixedBits, Uint,
  bigint::{Tier, tier},
};

const ALL_ORDERS: [Ordering; 5] = [Relaxed, Acquire, Release, AcqRel, SeqCst];

/// All zeros, all ones and two mixed patterns, cut to the width.
const fn patterns(ones: u128) -> [u128; 4] {
  [
    0,
    ones,
    0xaaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa_aaaa & ones,
    0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c834 & ones,
  ]
}

/// The text of the panic of `f`, or `None` where it returns.
fn panic_text<R>(f: impl FnOnce() -> R) -> Option<&'static str> {
  let payload = catch_unwind(AssertUnwindSafe(f)).err()?;
  Some(
    payload
      .downcast_ref::<&'static str>()
      .copied()
      .unwrap_or("not a literal"),
  )
}

macro_rules! check_flags {
  ($($name:ident: $bits:ty, $raw:ident;)+) => {$(
    #[inline(never)]
    fn $name() {
      type T = FixedBits<$bits, $raw>;
      type A = Atomic<T>;

      const WIDTH: u32 = T::BITS;
      const ONES: u128 = u128::MAX >> (128 - WIDTH);

      // The numbers are those of the whole cell: a bit above the width would show.
      let of = |x: u128| T::from_uint(Uint::<$bits, $raw>::new(x as $raw));
      let cell = |atomic: &A| atomic.load(Relaxed).as_uint().repr as u128;

      for x in patterns(ONES) {
        for index in 0..WIDTH {
          let bit = 1u128 << index;
          let before = x & bit != 0;

          let atomic = A::new(of(x));
          assert_eq!(atomic.bit_set(index, AcqRel), before, "set {index} of {x:#x}");
          assert_eq!(cell(&atomic), x | bit, "set {index} of {x:#x}");

          let atomic = A::new(of(x));
          assert_eq!(atomic.bit_clear(index, AcqRel), before, "clear {index} of {x:#x}");
          assert_eq!(cell(&atomic), x & !bit, "clear {index} of {x:#x}");

          let atomic = A::new(of(x));
          assert_eq!(atomic.bit_toggle(index, AcqRel), before, "toggle {index} of {x:#x}");
          assert_eq!(cell(&atomic), x ^ bit, "toggle {index} of {x:#x}");
        }

        for v in patterns(ONES) {
          let atomic = A::new(of(x));
          assert_eq!(atomic.fetch_and(of(v), AcqRel), of(x));
          assert_eq!(cell(&atomic), x & v, "{x:#x} and {v:#x}");

          let atomic = A::new(of(x));
          assert_eq!(atomic.fetch_or(of(v), AcqRel), of(x));
          assert_eq!(cell(&atomic), x | v, "{x:#x} or {v:#x}");

          let atomic = A::new(of(x));
          assert_eq!(atomic.fetch_xor(of(v), AcqRel), of(x));
          assert_eq!(cell(&atomic), x ^ v, "{x:#x} xor {v:#x}");

          let atomic = A::new(of(x));
          assert_eq!(atomic.fetch_nand(of(v), AcqRel), of(x));
          assert_eq!(cell(&atomic), !(x & v) & ONES, "{x:#x} nand {v:#x}");
        }
      }

      // An index out of range panics before the write, and leaves the cell as it is.
      let x = patterns(ONES)[3];
      for index in [WIDTH, 128, u32::MAX] {
        let atomic = A::new(of(x));
        let texts = [
          panic_text(|| atomic.bit_set(index, AcqRel)),
          panic_text(|| atomic.bit_clear(index, AcqRel)),
          panic_text(|| atomic.bit_toggle(index, AcqRel)),
        ];
        assert_eq!(texts, [Some("bit index out of range"); 3], "index {index}");
        assert_eq!(cell(&atomic), x, "index {index}");
      }

      let atomic = A::new(T::ZERO);
      for order in ALL_ORDERS {
        assert!(!atomic.bit_set(0, order));
        assert!(atomic.bit_toggle(0, order));
        assert!(!atomic.bit_clear(0, order));
        for method in [A::fetch_and, A::fetch_or, A::fetch_xor, A::fetch_nand] {
          let _ = method(&atomic, T::ZERO, order);
        }
        atomic.store(T::ZERO, Relaxed);
      }
    }
  )+};
}

check_flags! {
  flags_1: U1, u8;
  flags_7: U7, u8;
  flags_8: U8, u8;
  flags_12: U12, u16;
  flags_16: U16, u16;
  flags_12_in_32: U12, u32;
  flags_33: U33, u64;
  flags_64: U64, u64;
}

#[test]
fn flags_of_every_storage() {
  flags_1();
  flags_7();
  flags_8();
  flags_12();
  flags_16();
  flags_12_in_32();
  flags_33();
  flags_64();
}

#[cfg(all(feature = "portable-atomic", target_has_atomic = "ptr"))]
#[test]
fn flags_of_128_bits() {
  check_flags! {
    flags_100: U100, u128;
    flags_128: U128, u128;
  }
  flags_100();
  flags_128();
}

macro_rules! check_basics {
  ($($name:ident: $bits:ty;)+) => {$(
    #[test]
    fn $name() {
      type A = AtomicBits<$bits>;
      let of = |x: u64| FixedBits::from_uint(Uint::<$bits>::new(x as _));
      check_basic_ops(A::new, A::into_inner, A::as_ptr, A::is_always_lock_free, of(0), of(5), of(2));
    }
  )+};
}

check_basics! {
  basics_8: U7;
  basics_16: U12;
  basics_32: U24;
  basics_64: U48;
}

#[test]
fn threads_change_their_own_bits() {
  let (threads, toggles) = match tier() {
    Tier::Miri => (2, 9),
    Tier::Debug => (8, 2_001),
    Tier::Full => (8, 100_001),
  };
  let flags = AtomicBits::<U12>::new(FixedBits::ZERO);
  thread::scope(|scope| {
    for index in 0..threads {
      let flags = &flags;
      scope.spawn(move || {
        for turn in 0..toggles {
          assert_eq!(
            flags.bit_toggle(index, Relaxed),
            turn % 2 == 1,
            "bit {index}, turn {turn}"
          );
        }
      });
    }
  });
  assert_eq!(flags.load(SeqCst).as_uint().repr, (1 << threads) - 1);
}

#[test]
fn one_thread_wins_each_bit() {
  let (threads, sets) = match tier() {
    Tier::Miri => (2, 1),
    Tier::Debug => (8, 50),
    Tier::Full => (8, 2_000),
  };
  let flags: Vec<AtomicBits<U64>> = (0..sets).map(|_| AtomicBits::<U64>::default()).collect();
  let mut won: Vec<(usize, u32)> = thread::scope(|scope| {
    let handles: Vec<_> = (0..threads)
      .map(|_| {
        scope.spawn(|| {
          let mut won = Vec::new();
          for (set, flags) in flags.iter().enumerate() {
            won.extend(
              (0..64)
                .filter(|&index| !flags.bit_set(index, AcqRel))
                .map(|index| (set, index)),
            );
          }
          won
        })
      })
      .collect();
    handles
      .into_iter()
      .flat_map(|handle| handle.join().unwrap())
      .collect()
  });
  won.sort_unstable();
  let every: Vec<(usize, u32)> = (0..sets)
    .flat_map(|set| (0..64).map(move |index| (set, index)))
    .collect();
  assert_eq!(won, every);
}

#[test]
fn the_alias_the_layout_and_constants() {
  assert_eq!(
    TypeId::of::<AtomicBits<U12>>(),
    TypeId::of::<Atomic<FixedBits<U12, u16>>>()
  );
  assert_eq!(size_of::<AtomicBits<U12>>(), 2);
  assert_eq!(size_of::<AtomicBits<U12, u32>>(), 4);
  assert_eq!(align_of::<AtomicBits<U48>>(), 8);

  static FLAGS: AtomicBits<U12> = AtomicBits::<U12>::new(FixedBits::ZERO);
  assert!(!FLAGS.bit_set(11, AcqRel));
  assert_eq!(format!("{FLAGS:?}"), "0x0800");

  const INNER: FixedBits<U12> = {
    let flags = AtomicBits::<U12>::new(FixedBits::from_uint(Uint::<U12>::MAX));
    assert!(AtomicBits::<U12>::is_always_lock_free());
    flags.into_inner()
  };
  assert_eq!(INNER.as_uint().repr, 0xfff);
}

/// A set of flags is written and read as its value is, as hexadecimal text.
#[cfg(feature = "serde")]
#[test]
fn flags_in_serde() {
  let flags = AtomicBits::<U12>::new(FixedBits::ZERO);
  flags.bit_set(11, Relaxed);
  let json = serde_json::to_string(&flags).unwrap();
  assert_eq!(json, "\"0x0800\"");
  let back: AtomicBits<U12> = serde_json::from_str(&json).unwrap();
  assert_eq!(back.load(Relaxed).as_uint().repr, 0x800);
  assert!(serde_json::from_str::<AtomicBits<U12>>("\"0x1000\"").is_err());
}
