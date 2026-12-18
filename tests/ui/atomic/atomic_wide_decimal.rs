use karat::{
  Atomic, Decimal,
  typenum::{U18, U60},
};

fn main() {
  let _: Option<&Atomic<Decimal<U60, U18, karat::u320>>> = None;
}
