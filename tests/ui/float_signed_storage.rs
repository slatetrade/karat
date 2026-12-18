use karat::{
  Float, Ieee,
  typenum::{U5, U10},
};

fn main() {
  let _ = Float::<U5, U10, Ieee, i16>::ZERO;
}
