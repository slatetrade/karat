use core::sync::atomic::Ordering;

use karat::{AtomicF6E2M3, f6e2m3};

fn main() {
  let cell = AtomicF6E2M3::new(f6e2m3::ONE);
  let _ = cell.fetch_add(f6e2m3::ONE, Ordering::Relaxed);
}
