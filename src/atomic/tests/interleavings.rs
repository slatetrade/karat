//! The atomics under loom, which runs each case in every order of its threads' steps, and lets a
//! load read the older values that its ordering allows.
//!
//! loom treats `SeqCst` as `AcqRel`, and its weak exchange fails only where the values differ.

use core::sync::atomic::Ordering;

use std::{sync::Arc, vec, vec::Vec};

use loom::{sync::atomic::AtomicBool, thread};
use typenum::{U0, U1, U2, U3, U4, U5, U8, U9, U10, U11, U12, U24, U48, Unsigned};

use crate::{Atomic, AtomicValue, Decimal, Int, Uint, u3};

/// The type of a row, and the numbers that its models compute with.
trait Value: AtomicValue + Copy + Send + Sync + 'static {
  /// The value of the number `x`.
  fn of(x: i128) -> Self;

  /// The number of the value. Two cells hold the same bits exactly when their numbers are equal, so
  /// a value outside the range of the type shows.
  fn number(self) -> i128;
}

/// One read-modify-write of an atomic, and what it does to the value in the cell.
#[derive(Clone, Copy)]
struct Step<T: Value> {
  /// Runs it: `Ok` with the value before it, or `Err` with the value that it refuses to change.
  run: fn(&Atomic<T>, Ordering) -> Result<T, T>,
  /// The number that it writes over the given one, or `None` where it refuses.
  model: fn(i128) -> Option<i128>,
}

impl<T: Value> Step<T> {
  /// Runs the step, and gives the numbers of what it returns.
  fn run(self, atom: &Atomic<T>, order: Ordering) -> Result<i128, i128> {
    (self.run)(atom, order).map(T::number).map_err(T::number)
  }
}

/// What the steps return and what they leave in the cell, for each order of them, and every number
/// that the cell holds on the way.
fn outcomes<T: Value, const N: usize>(
  start: i128,
  steps: &[Step<T>; N],
  orders: &[[usize; N]],
) -> (Vec<([Result<i128, i128>; N], i128)>, Vec<i128>) {
  let mut held = vec![start];
  let mut outcomes = Vec::new();
  for order in orders {
    let mut current = start;
    let mut results = [Ok(start); N];
    for &index in order {
      results[index] = match (steps[index].model)(current) {
        Some(next) => {
          let before = current;
          current = next;
          held.push(next);
          Ok(before)
        }
        None => Err(current),
      };
    }
    outcomes.push((results, current));
  }
  (outcomes, held)
}

/// One thread runs the first step and this one the second, and a third reads the cell once
/// meanwhile. The two results and the last value are those of one of the two orders, and the read
/// sees a value that one of them holds.
fn check_one_order<T: Value>(start: i128, steps: [Step<T>; 2]) {
  let (outcomes, held) = outcomes(start, &steps, &[[0, 1], [1, 0]]);
  loom::model(move || {
    let atom = Arc::new(Atomic::<T>::from(T::of(start)));
    let [step0, step1] = steps;
    let other = {
      let atom = Arc::clone(&atom);
      thread::spawn(move || step0.run(&atom, Ordering::Relaxed))
    };
    // The reader starts last. loom finds the other orders of an exchange from the last access of
    // the cell alone, and the load of a loop would hide a read that came before it.
    let reader = {
      let atom = Arc::clone(&atom);
      thread::spawn(move || atom.load(Ordering::Relaxed).number())
    };
    let second = step1.run(&atom, Ordering::Relaxed);
    let results = [other.join().unwrap(), second];
    let seen = reader.join().unwrap();
    let last = atom.load(Ordering::Relaxed).number();
    assert!(held.contains(&seen), "a read saw {seen:?}");
    assert!(
      outcomes.contains(&(results, last)),
      "{results:?} and {last:?} come from no order of the steps"
    );
  });
}

/// Three threads run one step each. The three results and the last value are those of one of the
/// six orders of the steps.
fn check_three<T: Value>(start: i128, steps: [Step<T>; 3]) {
  let (outcomes, _) = outcomes(
    start,
    &steps,
    &[
      [0, 1, 2],
      [0, 2, 1],
      [1, 0, 2],
      [1, 2, 0],
      [2, 0, 1],
      [2, 1, 0],
    ],
  );
  loom::model(move || {
    let atom = Arc::new(Atomic::<T>::from(T::of(start)));
    let [step0, step1, step2] = steps;
    let handles = [step0, step1].map(|step| {
      let atom = Arc::clone(&atom);
      thread::spawn(move || step.run(&atom, Ordering::Relaxed))
    });
    let last_step = step2.run(&atom, Ordering::Relaxed);
    let [first, second] = handles.map(|handle| handle.join().unwrap());
    let results = [first, second, last_step];
    let last = atom.load(Ordering::Relaxed).number();
    assert!(
      outcomes.contains(&(results, last)),
      "{results:?} and {last:?} come from no order of the steps"
    );
  });
}

/// Raises flag `me`, runs `step`, and reads the other flag.
fn flag_step_flag<T: Value>(
  shared: &(Atomic<T>, [AtomicBool; 2]),
  me: usize,
  step: Step<T>,
  order: Ordering,
) -> bool {
  let (atom, flags) = shared;
  flags[me].store(true, Ordering::Relaxed);
  let _ = step.run(atom, order);
  flags[1 - me].load(Ordering::Relaxed)
}

/// Two threads each raise a flag, run `step` with `order`, and read the other's flag. The later of
/// the two steps reads what the earlier one wrote, so with `AcqRel` one thread sees the other's
/// flag, also where the step leaves the value as it is.
fn check_fence<T: Value>(start: i128, step: Step<T>, order: Ordering) {
  loom::model(move || {
    let flags = [AtomicBool::new(false), AtomicBool::new(false)];
    let shared = Arc::new((Atomic::<T>::from(T::of(start)), flags));
    let other = {
      let shared = Arc::clone(&shared);
      thread::spawn(move || flag_step_flag(&shared, 1, step, order))
    };
    let this_saw = flag_step_flag(&shared, 0, step, order);
    let other_saw = other.join().unwrap();
    assert!(this_saw || other_saw, "neither thread saw the other's flag");
  });
}

/// Another thread raises a flag and stores `bound` with `Release`. `step` is refused at `bound`,
/// and the thread that ran it then sees the flag.
fn check_refused<T: Value>(start: i128, bound: i128, step: Step<T>, order: Ordering) {
  loom::model(move || {
    let shared = Arc::new((Atomic::<T>::from(T::of(start)), AtomicBool::new(false)));
    let other = {
      let shared = Arc::clone(&shared);
      thread::spawn(move || {
        shared.1.store(true, Ordering::Relaxed);
        shared.0.store(T::of(bound), Ordering::Release);
      })
    };
    if let Err(current) = step.run(&shared.0, order) {
      assert_eq!(current, bound);
      assert!(
        shared.1.load(Ordering::Relaxed),
        "refused without the other thread's flag"
      );
    }
    other.join().unwrap();
  });
}

/// The step `$method($v)`; `$model` is a `fn` of the value and the operand.
macro_rules! step {
  (writes $method:ident($v:expr), $model:path) => {
    Step {
      run: |atom: &Atomic<T>, order: Ordering| Ok(atom.$method(T::of($v), order)),
      model: |x| Some($model(x, $v)),
    }
  };
  (checks $method:ident($v:expr), $model:path) => {
    Step {
      run: |atom: &Atomic<T>, order: Ordering| atom.$method(T::of($v), order),
      model: |x| $model(x, $v),
    }
  };
}

macro_rules! integers {
  ($($row:ident: $kind:ident<$bits:ident, $raw:ident>;)+) => {$(
    mod $row {
      use super::*;

      type T = $kind<$bits, $raw>;

      const BITS: u32 = <$bits as Unsigned>::U32;
      // The least value, the greatest value, and the value whose bits are all set.
      const L: i128 = if $raw::MIN == 0 { 0 } else { -(1i128 << (BITS - 1)) };
      const H: i128 = L + (1i128 << BITS) - 1;
      const ONES: i128 = if L == 0 { H } else { -1 };

      impl Value for T {
        fn of(x: i128) -> Self {
          T::new(x as $raw)
        }

        fn number(self) -> i128 {
          i128::from(self.value())
        }
      }

      fn wrap(x: i128) -> i128 {
        L + (x - L).rem_euclid(H - L + 1)
      }

      fn add(x: i128, v: i128) -> i128 {
        wrap(x + v)
      }

      fn sub(x: i128, v: i128) -> i128 {
        wrap(x - v)
      }

      fn nand(x: i128, v: i128) -> i128 {
        wrap(!(x & v))
      }

      fn and(x: i128, v: i128) -> i128 {
        x & v
      }

      fn or(x: i128, v: i128) -> i128 {
        x | v
      }

      fn xor(x: i128, v: i128) -> i128 {
        x ^ v
      }

      fn checked_add(x: i128, v: i128) -> Option<i128> {
        (L..=H).contains(&(x + v)).then_some(x + v)
      }

      fn checked_sub(x: i128, v: i128) -> Option<i128> {
        (L..=H).contains(&(x - v)).then_some(x - v)
      }

      fn saturating_add(x: i128, v: i128) -> i128 {
        (x + v).clamp(L, H)
      }

      fn saturating_sub(x: i128, v: i128) -> i128 {
        (x - v).clamp(L, H)
      }

      #[test]
      fn fetch_add() {
        check_one_order(
          H - 1,
          [step!(writes fetch_add(1), add), step!(writes fetch_add(2), add)],
        );
        check_three(
          H - 1,
          [
            step!(writes fetch_add(1), add),
            step!(writes fetch_add(2), add),
            step!(writes fetch_add(3), add),
          ],
        );
        check_fence(H, step!(writes fetch_add(0), add), Ordering::AcqRel);
        check_fence(H - 1, step!(writes fetch_add(1), add), Ordering::AcqRel);
      }

      #[test]
      fn fetch_sub() {
        check_one_order(
          L + 1,
          [step!(writes fetch_sub(1), sub), step!(writes fetch_sub(2), sub)],
        );
        check_three(
          L + 1,
          [
            step!(writes fetch_sub(1), sub),
            step!(writes fetch_sub(2), sub),
            step!(writes fetch_sub(3), sub),
          ],
        );
        check_fence(L, step!(writes fetch_sub(0), sub), Ordering::AcqRel);
        check_fence(L + 1, step!(writes fetch_sub(1), sub), Ordering::AcqRel);
      }

      #[test]
      fn fetch_nand() {
        check_one_order(
          ONES ^ 2,
          [
            step!(writes fetch_nand(3), nand),
            step!(writes fetch_nand(ONES ^ 1), nand),
          ],
        );
        check_three(
          ONES ^ 2,
          [
            step!(writes fetch_nand(3), nand),
            step!(writes fetch_nand(ONES ^ 1), nand),
            step!(writes fetch_nand(ONES), nand),
          ],
        );
        check_fence(ONES, step!(writes fetch_nand(0), nand), Ordering::AcqRel);
        check_fence(1, step!(writes fetch_nand(1), nand), Ordering::AcqRel);
      }

      #[test]
      fn fetch_and() {
        check_fence(1, step!(writes fetch_and(ONES), and), Ordering::AcqRel);
        check_fence(3, step!(writes fetch_and(1), and), Ordering::AcqRel);
      }

      #[test]
      fn fetch_or() {
        check_fence(1, step!(writes fetch_or(0), or), Ordering::AcqRel);
        check_fence(0, step!(writes fetch_or(1), or), Ordering::AcqRel);
      }

      #[test]
      fn fetch_xor() {
        check_fence(1, step!(writes fetch_xor(0), xor), Ordering::AcqRel);
        check_fence(0, step!(writes fetch_xor(1), xor), Ordering::AcqRel);
      }

      #[test]
      fn fetch_max() {
        check_one_order(
          L + 1,
          [
            step!(writes fetch_max(H), i128::max),
            step!(writes fetch_max(H - 2), i128::max),
          ],
        );
        check_three(
          L + 1,
          [
            step!(writes fetch_max(H - 2), i128::max),
            step!(writes fetch_max(H - 1), i128::max),
            step!(writes fetch_max(H), i128::max),
          ],
        );
        check_fence(H - 1, step!(writes fetch_max(L), i128::max), Ordering::AcqRel);
        check_fence(L + 1, step!(writes fetch_max(H), i128::max), Ordering::AcqRel);
      }

      #[test]
      fn fetch_min() {
        check_one_order(
          H - 1,
          [
            step!(writes fetch_min(L), i128::min),
            step!(writes fetch_min(L + 2), i128::min),
          ],
        );
        check_three(
          H - 1,
          [
            step!(writes fetch_min(L + 2), i128::min),
            step!(writes fetch_min(L + 1), i128::min),
            step!(writes fetch_min(L), i128::min),
          ],
        );
        check_fence(L + 1, step!(writes fetch_min(H), i128::min), Ordering::AcqRel);
        check_fence(H - 1, step!(writes fetch_min(L), i128::min), Ordering::AcqRel);
      }

      #[test]
      fn fetch_checked_add() {
        check_one_order(
          H - 3,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
          ],
        );
        check_one_order(
          H - 2,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
          ],
        );
        check_three(
          H - 3,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
            step!(checks fetch_checked_add(1), checked_add),
          ],
        );
        check_fence(
          H,
          step!(checks fetch_checked_add(0), checked_add),
          Ordering::AcqRel,
        );
        check_fence(
          H - 2,
          step!(checks fetch_checked_add(1), checked_add),
          Ordering::AcqRel,
        );
        for order in [Ordering::Acquire, Ordering::AcqRel, Ordering::SeqCst] {
          check_refused(
            H - 1,
            H,
            step!(checks fetch_checked_add(1), checked_add),
            order,
          );
        }
      }

      #[test]
      fn fetch_checked_sub() {
        check_one_order(
          L + 3,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
          ],
        );
        check_one_order(
          L + 2,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
          ],
        );
        check_three(
          L + 3,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
            step!(checks fetch_checked_sub(1), checked_sub),
          ],
        );
        check_fence(
          L,
          step!(checks fetch_checked_sub(0), checked_sub),
          Ordering::AcqRel,
        );
        check_fence(
          L + 2,
          step!(checks fetch_checked_sub(1), checked_sub),
          Ordering::AcqRel,
        );
        for order in [Ordering::Acquire, Ordering::AcqRel, Ordering::SeqCst] {
          check_refused(
            L + 1,
            L,
            step!(checks fetch_checked_sub(1), checked_sub),
            order,
          );
        }
      }

      #[test]
      fn fetch_saturating_add() {
        check_one_order(
          H - 3,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_one_order(
          H - 2,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_three(
          H - 3,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_fence(
          H,
          step!(writes fetch_saturating_add(1), saturating_add),
          Ordering::AcqRel,
        );
        check_fence(
          H - 2,
          step!(writes fetch_saturating_add(1), saturating_add),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_saturating_sub() {
        check_one_order(
          L + 3,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_one_order(
          L + 2,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_three(
          L + 3,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_fence(
          L,
          step!(writes fetch_saturating_sub(1), saturating_sub),
          Ordering::AcqRel,
        );
        check_fence(
          L + 2,
          step!(writes fetch_saturating_sub(1), saturating_sub),
          Ordering::AcqRel,
        );
      }
    }
  )+};
}

macro_rules! decimals {
  ($($row:ident: $integral:ident, $fraction:ident, $raw:ident;)+) => {$(
    mod $row {
      use super::*;

      type T = Decimal<$integral, $fraction, $raw>;

      const H: i128 = 10i128.pow(<$integral as Unsigned>::U32 + <$fraction as Unsigned>::U32) - 1;
      const L: i128 = if $raw::MIN == 0 { 0 } else { -H };

      impl Value for T {
        fn of(x: i128) -> Self {
          T::from_repr(x as $raw).unwrap()
        }

        fn number(self) -> i128 {
          i128::from(self.into_repr())
        }
      }

      fn checked_add(x: i128, v: i128) -> Option<i128> {
        (L..=H).contains(&(x + v)).then_some(x + v)
      }

      fn checked_sub(x: i128, v: i128) -> Option<i128> {
        (L..=H).contains(&(x - v)).then_some(x - v)
      }

      fn saturating_add(x: i128, v: i128) -> i128 {
        (x + v).clamp(L, H)
      }

      fn saturating_sub(x: i128, v: i128) -> i128 {
        (x - v).clamp(L, H)
      }

      #[test]
      fn fetch_max() {
        check_one_order(
          L + 1,
          [
            step!(writes fetch_max(H), i128::max),
            step!(writes fetch_max(H - 2), i128::max),
          ],
        );
        check_three(
          L + 1,
          [
            step!(writes fetch_max(H - 2), i128::max),
            step!(writes fetch_max(H - 1), i128::max),
            step!(writes fetch_max(H), i128::max),
          ],
        );
        check_fence(H - 1, step!(writes fetch_max(L), i128::max), Ordering::AcqRel);
        check_fence(L + 1, step!(writes fetch_max(H), i128::max), Ordering::AcqRel);
      }

      #[test]
      fn fetch_min() {
        check_one_order(
          H - 1,
          [
            step!(writes fetch_min(L), i128::min),
            step!(writes fetch_min(L + 2), i128::min),
          ],
        );
        check_three(
          H - 1,
          [
            step!(writes fetch_min(L + 2), i128::min),
            step!(writes fetch_min(L + 1), i128::min),
            step!(writes fetch_min(L), i128::min),
          ],
        );
        check_fence(L + 1, step!(writes fetch_min(H), i128::min), Ordering::AcqRel);
        check_fence(H - 1, step!(writes fetch_min(L), i128::min), Ordering::AcqRel);
      }

      #[test]
      fn fetch_checked_add() {
        check_one_order(
          H - 3,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
          ],
        );
        check_one_order(
          H - 2,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
          ],
        );
        check_three(
          H - 3,
          [
            step!(checks fetch_checked_add(1), checked_add),
            step!(checks fetch_checked_add(2), checked_add),
            step!(checks fetch_checked_add(1), checked_add),
          ],
        );
        check_fence(
          H,
          step!(checks fetch_checked_add(0), checked_add),
          Ordering::AcqRel,
        );
        check_fence(
          H - 2,
          step!(checks fetch_checked_add(1), checked_add),
          Ordering::AcqRel,
        );
        for order in [Ordering::Acquire, Ordering::AcqRel, Ordering::SeqCst] {
          check_refused(
            H - 1,
            H,
            step!(checks fetch_checked_add(1), checked_add),
            order,
          );
        }
      }

      #[test]
      fn fetch_checked_sub() {
        check_one_order(
          L + 3,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
          ],
        );
        check_one_order(
          L + 2,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
          ],
        );
        check_three(
          L + 3,
          [
            step!(checks fetch_checked_sub(1), checked_sub),
            step!(checks fetch_checked_sub(2), checked_sub),
            step!(checks fetch_checked_sub(1), checked_sub),
          ],
        );
        check_fence(
          L,
          step!(checks fetch_checked_sub(0), checked_sub),
          Ordering::AcqRel,
        );
        check_fence(
          L + 2,
          step!(checks fetch_checked_sub(1), checked_sub),
          Ordering::AcqRel,
        );
        for order in [Ordering::Acquire, Ordering::AcqRel, Ordering::SeqCst] {
          check_refused(
            L + 1,
            L,
            step!(checks fetch_checked_sub(1), checked_sub),
            order,
          );
        }
      }

      #[test]
      fn fetch_saturating_add() {
        check_one_order(
          H - 3,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_one_order(
          H - 2,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_three(
          H - 3,
          [
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(1), saturating_add),
            step!(writes fetch_saturating_add(2), saturating_add),
          ],
        );
        check_fence(
          H,
          step!(writes fetch_saturating_add(1), saturating_add),
          Ordering::AcqRel,
        );
        check_fence(
          H - 2,
          step!(writes fetch_saturating_add(1), saturating_add),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_saturating_sub() {
        check_one_order(
          L + 3,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_one_order(
          L + 2,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_three(
          L + 3,
          [
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(1), saturating_sub),
            step!(writes fetch_saturating_sub(2), saturating_sub),
          ],
        );
        check_fence(
          L,
          step!(writes fetch_saturating_sub(1), saturating_sub),
          Ordering::AcqRel,
        );
        check_fence(
          L + 2,
          step!(writes fetch_saturating_sub(1), saturating_sub),
          Ordering::AcqRel,
        );
      }
    }
  )+};
}

integers! {
  uint3: Uint<U3, u8>;
  int3: Int<U3, i8>;
  uint8: Uint<U8, u8>;
  int8: Int<U8, i8>;
  uint12: Uint<U12, u16>;
  int12: Int<U12, i16>;
  uint24: Uint<U24, u32>;
  int24: Int<U24, i32>;
  uint48: Uint<U48, u64>;
  int48: Int<U48, i64>;
}

decimals! {
  decimal_i8: U1, U0, i8;
  decimal_u8: U1, U0, u8;
  decimal_i16: U2, U2, i16;
  decimal_u16: U4, U0, u16;
  decimal_i32: U5, U4, i32;
  decimal_u32: U9, U0, u32;
  decimal_i64: U10, U8, i64;
  decimal_u64: U11, U8, u64;
}

mod any_type {
  use super::*;

  type T = u3;

  const L: i128 = 0;
  const H: i128 = 7;

  fn put(_: i128, v: i128) -> i128 {
    v
  }

  fn add(x: i128, v: i128) -> i128 {
    (x + v).rem_euclid(H - L + 1)
  }

  fn checked_add(x: i128, v: i128) -> Option<i128> {
    (L..=H).contains(&(x + v)).then_some(x + v)
  }

  macro_rules! exchange {
    ($method:ident($c:expr => $n:expr)) => {
      Step {
        run: |atom: &Atomic<T>, order: Ordering| {
          atom.$method(T::of($c), T::of($n), order, Ordering::Acquire)
        },
        model: |x| (x == $c).then_some($n),
      }
    };
  }

  macro_rules! update_step {
    ($v:expr) => {
      Step {
        run: |atom: &Atomic<T>, order: Ordering| {
          Ok(atom.update(order, Ordering::Relaxed, |x| x.wrapping_add(&T::of($v))))
        },
        model: |x| Some(add(x, $v)),
      }
    };
  }

  macro_rules! try_update_step {
    ($v:expr) => {
      Step {
        run: |atom: &Atomic<T>, order: Ordering| {
          atom.try_update(order, Ordering::Acquire, |x| x.checked_add(&T::of($v)))
        },
        model: |x| checked_add(x, $v),
      }
    };
  }

  #[test]
  fn swap() {
    check_one_order(
      L,
      [step!(writes swap(H), put), step!(writes swap(H - 1), put)],
    );
    check_three(
      L,
      [
        step!(writes swap(H), put),
        step!(writes swap(H - 1), put),
        step!(writes swap(L + 1), put),
      ],
    );
    check_fence(H, step!(writes swap(H), put), Ordering::AcqRel);
    check_fence(L, step!(writes swap(H), put), Ordering::AcqRel);
  }

  #[test]
  fn compare_exchange() {
    check_one_order(
      L,
      [
        exchange!(compare_exchange(L => H)),
        exchange!(compare_exchange(L => H - 1)),
      ],
    );
    check_one_order(
      L,
      [
        exchange!(compare_exchange(L => 1)),
        exchange!(compare_exchange(1 => 2)),
      ],
    );
    check_fence(H, exchange!(compare_exchange(H => H)), Ordering::AcqRel);
    check_fence(L, exchange!(compare_exchange(L => H)), Ordering::AcqRel);
    check_refused(
      L,
      H,
      exchange!(compare_exchange(L => H - 1)),
      Ordering::Relaxed,
    );
  }

  #[test]
  fn compare_exchange_weak() {
    check_one_order(
      L,
      [
        exchange!(compare_exchange_weak(L => H)),
        exchange!(compare_exchange_weak(L => H - 1)),
      ],
    );
    check_one_order(
      L,
      [
        exchange!(compare_exchange_weak(L => 1)),
        exchange!(compare_exchange_weak(1 => 2)),
      ],
    );
    check_fence(
      H,
      exchange!(compare_exchange_weak(H => H)),
      Ordering::AcqRel,
    );
    check_fence(
      L,
      exchange!(compare_exchange_weak(L => H)),
      Ordering::AcqRel,
    );
    check_refused(
      L,
      H,
      exchange!(compare_exchange_weak(L => H - 1)),
      Ordering::Relaxed,
    );
  }

  #[test]
  fn update() {
    check_one_order(H - 1, [update_step!(1), update_step!(2)]);
    check_three(H - 1, [update_step!(1), update_step!(2), update_step!(3)]);
    check_fence(H, update_step!(0), Ordering::AcqRel);
    check_fence(H - 1, update_step!(1), Ordering::AcqRel);
  }

  #[test]
  fn try_update() {
    check_one_order(H - 3, [try_update_step!(1), try_update_step!(2)]);
    check_one_order(H - 2, [try_update_step!(1), try_update_step!(2)]);
    check_three(
      H - 3,
      [
        try_update_step!(1),
        try_update_step!(2),
        try_update_step!(1),
      ],
    );
    check_fence(H, try_update_step!(0), Ordering::AcqRel);
    check_fence(H - 2, try_update_step!(1), Ordering::AcqRel);
    check_refused(H - 1, H, try_update_step!(1), Ordering::Relaxed);
  }

  #[test]
  fn load() {
    let step = Step {
      run: |atom: &Atomic<T>, order: Ordering| {
        let seen = atom.load(order);
        if seen == T::of(H) {
          Err(seen)
        } else {
          Ok(seen)
        }
      },
      model: |_| None,
    };
    check_refused(L, H, step, Ordering::Acquire);
  }

  /// A load and a store are two steps: one of two updates can be lost.
  #[test]
  #[should_panic(expected = "come from no order of the steps")]
  fn a_load_and_a_store_are_not_one_step() {
    let step = Step {
      run: |atom: &Atomic<T>, order: Ordering| {
        let before = atom.load(order);
        atom.store(before.wrapping_add(&T::of(1)), order);
        Ok(before)
      },
      model: |x| Some((x + 1) % 8),
    };
    check_one_order(0, [step, step]);
  }

  /// A relaxed read-modify-write does not synchronize the two threads' flags.
  #[test]
  #[should_panic(expected = "neither thread saw the other's flag")]
  fn a_relaxed_step_shows_no_flag() {
    check_fence(H - 1, step!(writes fetch_add(1), add), Ordering::Relaxed);
  }

  /// `Release` on a checked form loads with `Relaxed`, so refusal does not synchronize the flag.
  #[test]
  #[should_panic(expected = "refused without the other thread's flag")]
  fn a_release_form_shows_no_flag_when_refused() {
    check_refused(
      H - 1,
      H,
      step!(checks fetch_checked_add(1), checked_add),
      Ordering::Release,
    );
  }
}

mod flags;
mod floats;
