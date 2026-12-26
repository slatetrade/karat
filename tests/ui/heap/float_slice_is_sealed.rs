use karat::{
  RoundingMode,
  traits::{BinaryFloat, FloatSlice},
};

struct Weights;

// Only slices of floats implement the trait.
impl FloatSlice for Weights {
  fn cast_from_slice<S: BinaryFloat>(&mut self, _: &[S]) {}

  fn round_from_slice<S: BinaryFloat>(&mut self, _: &[S], _: RoundingMode) {}

  fn saturating_from_slice<S: BinaryFloat>(&mut self, _: &[S], _: RoundingMode) {}

  fn cast_to_vec<T: BinaryFloat>(&self) -> Vec<T> {
    Vec::new()
  }
}

fn main() {}
