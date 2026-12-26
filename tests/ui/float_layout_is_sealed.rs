use karat::{
  FloatLayout, Ieee,
  typenum::{U15, U112},
};

struct Local;

impl FloatLayout<Local> for (U15, U112, Ieee) {}

fn main() {}
