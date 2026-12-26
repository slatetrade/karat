use karat::{
  Ieee,
  traits::FloatLayout,
  typenum::{U15, U112},
};

struct Local;

impl FloatLayout<Local> for (U15, U112, Ieee) {}

fn main() {}
