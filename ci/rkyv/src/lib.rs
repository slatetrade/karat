//! A consumer that selects the format of the surrounding archive.

#![no_std]

use core::mem::{align_of, offset_of, size_of};

use karat::{
  Decimal, FixedHash, Scaled, Uint,
  typenum::{U2, U9, U101},
};
use rkyv::{Archive, Archived, Deserialize, Serialize};

#[derive(Archive, Deserialize, Serialize, Debug, PartialEq)]
pub struct Entry {
  id: FixedHash<U101, [u64; 2]>,
  price: Scaled<Decimal<U2, U2, i16>>,
  lots: [Uint<U9>; 2],
  sequence: u64,
  count: usize,
}

const WIDTH: usize = if cfg!(feature = "pointer_width_16") {
  2
} else if cfg!(feature = "pointer_width_64") {
  8
} else {
  4
};

const SEQUENCE: usize = if cfg!(feature = "unaligned") { 21 } else { 24 };
const COUNT: usize = SEQUENCE + 8;

const _: () = {
  assert!(size_of::<Archived<FixedHash<U101, [u64; 2]>>>() == 13);
  assert!(size_of::<Archived<usize>>() == WIDTH);
  assert!(align_of::<ArchivedEntry>() == if cfg!(feature = "unaligned") { 1 } else { 8 });
  assert!(offset_of!(ArchivedEntry, id) == 0);
  assert!(offset_of!(ArchivedEntry, price) == 13);
  assert!(offset_of!(ArchivedEntry, lots) == 17);
  assert!(offset_of!(ArchivedEntry, sequence) == SEQUENCE);
  assert!(offset_of!(ArchivedEntry, count) == COUNT);
  assert!(
    size_of::<ArchivedEntry>()
      == if cfg!(feature = "unaligned") {
        COUNT + WIDTH
      } else {
        40
      }
  );
};

#[cfg(test)]
mod tests;
