fn nan<T: karat::FloatNan>() -> T {
  T::NAN
}

fn main() {
  let _ = nan::<karat::f6e2m3>();
}
