use karat::{bf16, f8e4m3, f8e5m2};

fn main() {
  // `From` exists only where every value converts exactly, and not between two formats of `Float`.
  let _ = bf16::from(1u16);
  let _ = f8e4m3::from(1u8);
  let _ = f8e5m2::from(f8e4m3::ONE);
}
