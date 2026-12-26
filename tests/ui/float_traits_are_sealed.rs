use core::ops::Neg;

#[derive(Clone, Copy, Default, PartialEq, PartialOrd)]
struct MyFloat;

impl Neg for MyFloat {
  type Output = Self;

  fn neg(self) -> Self {
    self
  }
}

macro_rules! write_nothing {
  ($($trait:ident)+) => {$(
    impl core::fmt::$trait for MyFloat {
      fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        Ok(())
      }
    }
  )+};
}

write_nothing!(Debug Display LowerExp UpperExp);

impl karat::traits::BinaryFloat for MyFloat {}

fn main() {}
