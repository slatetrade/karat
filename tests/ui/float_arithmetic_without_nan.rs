use karat::{RoundingMode, f6e2m3};

fn main() {
  // A format without NaN has no arithmetic, as an invalid operation has no result in it.
  let _ = f6e2m3::ONE + f6e2m3::ONE;
  let _ = f6e2m3::ONE.add_round(&f6e2m3::ONE, RoundingMode::HalfEven);
}
