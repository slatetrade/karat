use karat::{Atomic, Decimal, Scaled, typenum::U2};

fn main() {
  let _: Option<&Atomic<Scaled<Decimal<U2, U2>>>> = None;
}
