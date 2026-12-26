//! The sets of flags under loom, at three bits.

use super::*;
use crate::FixedBits;

type T = FixedBits<U3, u8>;

impl Value for T {
  fn of(x: i128) -> Self {
    T::from_uint(Uint::<U3, u8>::new(x as u8))
  }

  fn number(self) -> i128 {
    i128::from(self.as_uint().value())
  }
}

fn nand(x: i128, v: i128) -> i128 {
  !(x & v) & 7
}

/// A step whose result no check reads: `check_fence` looks at the other thread's flag alone.
macro_rules! orders {
  ($method:ident($($operand:expr),+)) => {
    Step::<T> {
      run: |atom, order| {
        atom.$method($($operand),+, order);
        Ok(T::ZERO)
      },
      model: |x| Some(x),
    }
  };
}

#[test]
fn fetch_nand() {
  check_one_order(
    5,
    [
      step!(writes fetch_nand(3), nand),
      step!(writes fetch_nand(6), nand),
    ],
  );
  check_three(
    5,
    [
      step!(writes fetch_nand(3), nand),
      step!(writes fetch_nand(6), nand),
      step!(writes fetch_nand(7), nand),
    ],
  );
  check_fence(7, orders!(fetch_nand(T::ZERO)), Ordering::AcqRel);
  check_fence(1, orders!(fetch_nand(T::of(1))), Ordering::AcqRel);
}

#[test]
fn the_other_methods_pass_their_ordering_on() {
  for (start, step) in [
    // The value stays.
    (1, orders!(fetch_and(T::of(7)))),
    (1, orders!(fetch_or(T::ZERO))),
    (1, orders!(fetch_xor(T::ZERO))),
    (2, orders!(bit_set(1))),
    (0, orders!(bit_clear(1))),
    // It changes.
    (3, orders!(fetch_and(T::of(1)))),
    (0, orders!(fetch_or(T::of(1)))),
    (0, orders!(fetch_xor(T::of(1)))),
    (0, orders!(bit_set(1))),
    (2, orders!(bit_clear(1))),
    (0, orders!(bit_toggle(1))),
  ] {
    check_fence(start, step, Ordering::AcqRel);
  }
}
