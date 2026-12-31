use karat::{
  Decimal, Scaled,
  traits::WideningMul,
  typenum::{U0, U1},
};

// The seal of `WideningMul` holds for a `Scaled` with a right-hand side of another crate.
struct Local;

impl WideningMul<Local> for Scaled<Decimal<U1, U0>> {
  type Output = Scaled<Decimal<U1, U0>>;

  fn widening_mul(&self, _: &Local) -> Self::Output {
    *self
  }
}

fn main() {}
