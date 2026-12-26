fn infinity<C: karat::traits::InfinityEncoding>() {}
fn storage<R: karat::traits::FloatRepr>() {}

fn main() {
  infinity::<karat::NanOnly>();
  storage::<i16>();
}
