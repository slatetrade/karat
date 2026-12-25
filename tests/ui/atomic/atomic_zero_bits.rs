use karat::{Atomic, Uint, typenum::U0};

fn main() {
  let _: Option<&Atomic<Uint<U0, u8>>> = None;
}
