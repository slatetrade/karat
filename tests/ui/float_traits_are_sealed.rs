use core::ops::Neg;

#[derive(Clone, Copy, Default, PartialEq, PartialOrd)]
struct MyFloat;

impl Neg for MyFloat {
  type Output = Self;

  fn neg(self) -> Self {
    self
  }
}

impl karat::BinaryFloat for MyFloat {}

fn main() {}
