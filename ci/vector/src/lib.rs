//! One function for each conversion of slices whose instructions a CI step lists. Never run.

#![no_std]

use karat::{aliases::f16, bf16, f8e4m3, traits::FloatSlice};

macro_rules! conversions {
  ($($name:ident: $source:ty => $target:ty;)+) => {$(
    #[inline(never)]
    pub fn $name(target: &mut [$target], source: &[$source]) {
      target.cast_from_slice(source);
    }
  )+};
}

conversions! {
  f32_to_bf16: f32 => bf16;
  f32_to_f16: f32 => f16;
  f32_to_f8e4m3: f32 => f8e4m3;
  bf16_to_f32: bf16 => f32;
  f16_to_f32: f16 => f32;
  f8e4m3_to_f32: f8e4m3 => f32;
}
