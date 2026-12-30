use karat::{RoundingMode, bf16};

fn main() {
  let _ = bf16::round_from("1", RoundingMode::Down);
  let _ = bf16::ONE.checked_to_int::<f32>();
}
