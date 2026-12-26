struct Local;

impl karat::traits::FloatSource for Local {}
impl karat::traits::IntFromFloat for Local {}
impl karat::traits::FloatWidenFrom<Local> for f32 {}

fn main() {}
