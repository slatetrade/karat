use karat::{AtomicF6E2M3, f6e2m3};

fn main() {
  let cell = AtomicF6E2M3::new(f6e2m3::ONE);
  let _ = cell.as_bits();
}
