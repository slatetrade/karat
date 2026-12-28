use rkyv::{
  api::low,
  rancor::Failure,
  ser::{allocator::SubAllocator, writer::Buffer},
  util::Align,
};

use super::*;

#[test]
fn fields_keep_their_own_order() {
  let id = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
  let entry = Entry {
    id: FixedHash::<U101, [u64; 2]>::try_from_slice(&id).unwrap(),
    price: Scaled::new(Decimal::<U2, U2, i16>::from_repr(-123).unwrap(), 513),
    lots: [Uint::<U9>::MAX, Uint::<U9>::new(256)],
    sequence: 0x0102_0304_0506_0708,
    count: 0x1234,
  };
  let mut out = Align([0; 64]);
  let bytes = low::to_bytes_in_with_alloc::<_, _, Failure>(
    &entry,
    Buffer::from(&mut out.0),
    SubAllocator::empty(),
  )
  .unwrap();
  assert_eq!(&bytes[..13], &id);
  assert_eq!(&bytes[13..21], &[0x85, 0xff, 1, 2, 0xff, 1, 0, 1]);
  if cfg!(feature = "big_endian") {
    assert_eq!(&bytes[SEQUENCE..COUNT], &entry.sequence.to_be_bytes());
    assert_eq!(
      &bytes[COUNT..COUNT + WIDTH],
      &0x1234u64.to_be_bytes()[8 - WIDTH..]
    );
  } else {
    assert_eq!(&bytes[SEQUENCE..COUNT], &entry.sequence.to_le_bytes());
    assert_eq!(
      &bytes[COUNT..COUNT + WIDTH],
      &0x1234u64.to_le_bytes()[..WIDTH]
    );
  }
  let raw = low::access::<ArchivedEntry, Failure>(&bytes).unwrap();
  assert_eq!(raw.price.checked().unwrap().scale(), 513);
  assert_eq!(low::from_bytes::<Entry, Failure>(&bytes).unwrap(), entry);
  let mut odd = Align([0; 65]);
  let displaced = &mut odd.0[1..=bytes.len()];
  displaced.copy_from_slice(&bytes);
  assert_eq!(
    low::access::<ArchivedEntry, Failure>(displaced).is_ok(),
    cfg!(feature = "unaligned")
  );
}
