struct Local;

impl karat::FloatSource for Local {}
impl karat::IntFromFloat for Local {}
impl karat::FloatWidenFrom<Local> for f32 {}

fn main() {}
