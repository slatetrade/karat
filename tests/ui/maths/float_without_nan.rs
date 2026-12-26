use karat::f6e2m3;

fn main() {
  // A format without NaN has no mathematical functions, as the root of a negative number has no
  // result in it.
  let _ = f6e2m3::ONE.recip_sqrt();
}
