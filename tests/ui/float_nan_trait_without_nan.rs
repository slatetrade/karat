fn nan<T: karat::traits::FloatNan>() -> T {
  T::NAN
}

fn main() {
  let _ = nan::<karat::f6e2m3>();
}
