use karat::traits::{ConstFixedDecimal, FixedDecimal};

// `FixedDecimal` does not require `Copy`, so `into_repr`, which takes the value, moves it.
fn repr_and_value<T: FixedDecimal>(value: T) -> (T::Repr, T) {
  (value.into_repr(), value)
}

// A clone keeps the value.
fn repr_and_clone<T: FixedDecimal>(value: T) -> (T::Repr, T) {
  (value.clone().into_repr(), value)
}

// `ConstFixedDecimal` requires `Copy`.
fn repr_and_copy<T: ConstFixedDecimal>(value: T) -> (T::Repr, T) {
  (value.into_repr(), value)
}

fn main() {}
