use karat::{f8e4m3, f8e5m2};

fn main() {
  // `widen` takes a target that holds every value of the source.
  let _ = f8e4m3::ONE.widen::<f8e5m2>();
  let _: f8e4m3 = f8e5m2::ONE.widen();
}
