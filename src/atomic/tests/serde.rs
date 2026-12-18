//! Tests for `serde` serialization and deserialization of [`Atomic`](crate::Atomic).

use core::sync::atomic::Ordering;

use crate::{AtomicI7, AtomicI63, AtomicU7, AtomicU48, i7, i63, u7, u48};

#[test]
fn serde_round_trip() {
  // AtomicU7
  for raw in [0u8, 1, 42, 127] {
    let val = u7::new(raw);
    let atom = AtomicU7::new(val);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&val).unwrap());
    let back: AtomicU7 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&val).unwrap());
    let back: AtomicU7 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);
  }

  // AtomicI7 explicit negative JSON check.
  let neg = AtomicI7::new(i7::new(-5));
  assert_eq!(serde_json::to_string(&neg).unwrap(), "-5");
  let back: AtomicI7 = serde_json::from_str("-5").unwrap();
  assert_eq!(back.load(Ordering::Relaxed), i7::new(-5));

  // AtomicI63
  for raw in [i63::MIN.value(), -1, 0, 1, i63::MAX.value()] {
    let val = i63::new(raw);
    let atom = AtomicI63::new(val);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&val).unwrap());
    let back: AtomicI63 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&val).unwrap());
    let back: AtomicI63 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);
  }

  // AtomicU48
  for raw in [0u64, 1, 0x1234_5678_9abc, u48::MAX.value()] {
    let val = u48::new(raw);
    let atom = AtomicU48::new(val);
    let json = serde_json::to_string(&atom).unwrap();
    assert_eq!(json, serde_json::to_string(&val).unwrap());
    let back: AtomicU48 = serde_json::from_str(&json).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);

    let bin = postcard::to_stdvec(&atom).unwrap();
    assert_eq!(bin, postcard::to_stdvec(&val).unwrap());
    let back: AtomicU48 = postcard::from_bytes(&bin).unwrap();
    assert_eq!(back.load(Ordering::Relaxed), val);
  }
}
