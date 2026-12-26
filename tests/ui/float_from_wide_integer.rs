use karat::{
  Int, Uint,
  aliases::f16,
  f6e2m3,
  typenum::{U4, U12, U13},
};

fn main() {
  // `From` converts into a float a width whose every value it holds, and `round_from` rounds a
  // wider one.
  let _ = f16::from(Uint::<U12>::new(1));
  let _ = f16::from(Int::<U13>::new(1));
  let _ = f6e2m3::from(Uint::<U4>::new(1));
}
