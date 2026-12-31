use core::{
  fmt,
  num::{NonZero, ParseIntError},
  str::FromStr,
};

use karat::traits::FixedNonZero;

// The seal of `FixedNonZero` holds even for a type with every supertrait and item.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
struct Local;

macro_rules! formats {
  ($($format:ident),+) => {$(
    impl fmt::$format for Local {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("1")
      }
    }
  )+};
}

formats!(Display, Binary, Octal, LowerHex, UpperHex, LowerExp, UpperExp);

impl FromStr for Local {
  type Err = ParseIntError;

  fn from_str(_: &str) -> Result<Self, ParseIntError> {
    Ok(Self)
  }
}

impl FixedNonZero for Local {
  type Integer = u8;

  const BITS: u32 = 1;

  fn new(_: u8) -> Option<Self> {
    Some(Self)
  }

  fn get(self) -> u8 {
    1
  }

  fn as_integer(&self) -> impl core::ops::Deref<Target = u8> {
    &1u8
  }

  unsafe fn new_unchecked(_: u8) -> Self {
    Self
  }

  fn from_str_radix(_: &str, _: u32) -> Result<Self, ParseIntError> {
    Ok(Self)
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  fn to_str_radix(&self, _: u32) -> String {
    String::new()
  }

  fn leading_zeros(&self) -> u32 {
    0
  }

  fn trailing_zeros(&self) -> u32 {
    0
  }

  fn count_ones(&self) -> NonZero<u32> {
    NonZero::<u32>::MIN
  }

  fn highest_one(&self) -> u32 {
    0
  }

  fn lowest_one(&self) -> u32 {
    0
  }

  fn isolate_highest_one(&self) -> Self {
    Self
  }

  fn isolate_lowest_one(&self) -> Self {
    Self
  }

  fn reverse_bits(&self) -> Self {
    Self
  }

  fn rotate_left(&self, _: u32) -> Self {
    Self
  }

  fn rotate_right(&self, _: u32) -> Self {
    Self
  }

  fn checked_mul(&self, _: &Self) -> Option<Self> {
    Some(Self)
  }

  fn checked_pow(&self, _: u32) -> Option<Self> {
    Some(Self)
  }

  fn saturating_mul(&self, _: &Self) -> Self {
    Self
  }

  fn saturating_pow(&self, _: u32) -> Self {
    Self
  }
}

fn main() {}
