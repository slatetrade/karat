//! The atomic floats under loom, over every cell width and for `f32` and `f64`.

use rustc_apfloat::ieee;

use super::*;
use crate::{Float, Ieee};

macro_rules! floats {
  ($($row:ident: $ty:ty, $raw:ident, $oracle:ident;)+) => {$(
    mod $row {
      use rustc_apfloat::Float as _;

      use super::*;

      type T = $ty;
      type Oracle = ieee::$oracle;

      const SIGN: i128 = 1i128 << (Oracle::BITS - 1);

      impl Value for T {
        fn of(x: i128) -> Self {
          T::from_bits(x as $raw)
        }

        fn number(self) -> i128 {
          i128::from(self.to_bits())
        }
      }

      fn num(n: u128) -> i128 {
        Oracle::from_u128(n).value.to_bits() as i128
      }

      fn add(x: i128, v: i128) -> i128 {
        (Oracle::from_bits(x as u128) + Oracle::from_bits(v as u128))
          .value
          .to_bits() as i128
      }

      fn sub(x: i128, v: i128) -> i128 {
        (Oracle::from_bits(x as u128) - Oracle::from_bits(v as u128))
          .value
          .to_bits() as i128
      }

      fn max(x: i128, v: i128) -> i128 {
        if Oracle::from_bits(x as u128) < Oracle::from_bits(v as u128) {
          v
        } else {
          x
        }
      }

      fn min(x: i128, v: i128) -> i128 {
        if Oracle::from_bits(x as u128) > Oracle::from_bits(v as u128) {
          v
        } else {
          x
        }
      }

      #[test]
      fn fetch_add() {
        check_one_order(
          num(1),
          [
            step!(writes fetch_add(num(1)), add),
            step!(writes fetch_add(num(2)), add),
          ],
        );
        check_three(
          num(1),
          [
            step!(writes fetch_add(num(1)), add),
            step!(writes fetch_add(num(2)), add),
            step!(writes fetch_add(num(3)), add),
          ],
        );
        check_fence(num(1), step!(writes fetch_add(0), add), Ordering::AcqRel);
        check_fence(
          num(1),
          step!(writes fetch_add(num(1)), add),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_sub() {
        check_one_order(
          num(7),
          [
            step!(writes fetch_sub(num(1)), sub),
            step!(writes fetch_sub(num(2)), sub),
          ],
        );
        check_three(
          num(7),
          [
            step!(writes fetch_sub(num(1)), sub),
            step!(writes fetch_sub(num(2)), sub),
            step!(writes fetch_sub(num(3)), sub),
          ],
        );
        check_fence(num(1), step!(writes fetch_sub(0), sub), Ordering::AcqRel);
        check_fence(
          num(7),
          step!(writes fetch_sub(num(1)), sub),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_max() {
        check_one_order(
          num(1) | SIGN,
          [
            step!(writes fetch_max(num(3)), max),
            step!(writes fetch_max(num(2)), max),
          ],
        );
        check_three(
          num(1) | SIGN,
          [
            step!(writes fetch_max(num(1)), max),
            step!(writes fetch_max(num(2)), max),
            step!(writes fetch_max(num(3)), max),
          ],
        );
        check_fence(
          num(3),
          step!(writes fetch_max(num(1)), max),
          Ordering::AcqRel,
        );
        check_fence(
          num(1),
          step!(writes fetch_max(num(3)), max),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_min() {
        check_one_order(
          num(1),
          [
            step!(writes fetch_min(num(3) | SIGN), min),
            step!(writes fetch_min(num(2) | SIGN), min),
          ],
        );
        check_three(
          num(1),
          [
            step!(writes fetch_min(num(1) | SIGN), min),
            step!(writes fetch_min(num(2) | SIGN), min),
            step!(writes fetch_min(num(3) | SIGN), min),
          ],
        );
        check_fence(
          num(1),
          step!(writes fetch_min(num(3)), min),
          Ordering::AcqRel,
        );
        check_fence(
          num(3),
          step!(writes fetch_min(num(1)), min),
          Ordering::AcqRel,
        );
      }

      #[test]
      fn fetch_neg() {
        let neg = Step {
          run: |atom: &Atomic<T>, order: Ordering| Ok(atom.fetch_neg(order)),
          model: |x| Some(x ^ SIGN),
        };
        check_one_order(num(1), [neg, neg]);
        check_fence(num(1), neg, Ordering::AcqRel);
      }

      #[test]
      fn fetch_abs() {
        let abs = Step {
          run: |atom: &Atomic<T>, order: Ordering| Ok(atom.fetch_abs(order)),
          model: |x| Some(x & !SIGN),
        };
        let neg = Step {
          run: |atom: &Atomic<T>, order: Ordering| Ok(atom.fetch_neg(order)),
          model: |x| Some(x ^ SIGN),
        };
        check_one_order(num(1) | SIGN, [abs, neg]);
        check_fence(num(1), abs, Ordering::AcqRel);
        check_fence(num(1) | SIGN, abs, Ordering::AcqRel);
      }
    }
  )+};
}

floats! {
  float_u8: Float<U5, U2, Ieee, u8>, u8, Float8E5M2;
  float_u16: Float<U5, U10, Ieee, u16>, u16, Half;
  float_u32: Float<U5, U10, Ieee, u32>, u32, Half;
  float_u64: Float<U5, U10, Ieee, u64>, u64, Half;
  native_f32: f32, u32, Single;
  native_f64: f64, u64, Double;
}
