use karat::{Atomic, Uint, typenum::U8};

fn main() {
  let _: Option<&Atomic<Uint<U8, [u8; 1]>>> = None;
}
