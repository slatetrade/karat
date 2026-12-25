fn infinity<C: karat::InfinityEncoding>() {}
fn storage<R: karat::FloatRepr>() {}

fn main() {
  infinity::<karat::NanOnly>();
  storage::<i16>();
}
