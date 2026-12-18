//! Multi-threaded contention tests for the partial-width compare-and-swap loops of
//! [`Atomic`](crate::Atomic).

use core::sync::atomic::Ordering;

use std::{thread, vec::Vec};

use crate::{
  AtomicI7, AtomicI12, AtomicU7, AtomicU10,
  bigint::{Tier, tier},
  i7, i12, u7, u10,
};

fn thread_params() -> (usize, usize) {
  match tier() {
    Tier::Miri => (2, 8),
    Tier::Debug => (4, 2_000),
    Tier::Full => (8, 100_000),
  }
}

#[test]
fn concurrent_fetch_add_u7() {
  let (threads, iters) = thread_params();
  let total = threads * iters;
  let atom = AtomicU7::new(u7::ZERO);

  let counts: Vec<[usize; 128]> = thread::scope(|scope| {
    let handles: Vec<_> = (0..threads)
      .map(|_| {
        scope.spawn(|| {
          let mut seen = [0usize; 128];
          for _ in 0..iters {
            let prev = atom.fetch_add(u7::new(1), Ordering::Relaxed);
            seen[usize::from(prev.value())] += 1;
          }
          seen
        })
      })
      .collect();
    handles.into_iter().map(|h| h.join().unwrap()).collect()
  });

  assert_eq!(atom.load(Ordering::SeqCst).value(), (total % 128) as u8);
  let mut combined = [0usize; 128];
  for local in counts {
    for (dst, src) in combined.iter_mut().zip(local) {
      *dst += src;
    }
  }
  for (r, &count) in combined.iter().enumerate() {
    assert_eq!(count, (total + 127 - r) / 128, "remainder {r}");
  }
}

#[test]
fn concurrent_fetch_sub_i12() {
  let (threads, iters) = thread_params();
  let total = (threads * iters) as u128;
  let atom = AtomicI12::new(i12::ZERO);

  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..iters {
          atom.fetch_sub(i12::new(1), Ordering::Relaxed);
        }
      });
    }
  });

  let raw = (0u128.wrapping_sub(total)) & 0xfff;
  let expected = if raw >= 0x800 {
    (raw as i16) - 0x1000
  } else {
    raw as i16
  };
  assert_eq!(atom.load(Ordering::SeqCst).value(), expected);
}

#[test]
fn concurrent_fetch_checked_add_u10() {
  let (threads, _) = thread_params();
  let atom = AtomicU10::new(u10::ZERO);

  let oks: usize = thread::scope(|scope| {
    let handles: Vec<_> = (0..threads)
      .map(|_| {
        scope.spawn(|| {
          let mut count = 0usize;
          while atom
            .fetch_checked_add(u10::new(1), Ordering::AcqRel)
            .is_ok()
          {
            count += 1;
          }
          count
        })
      })
      .collect();
    handles.into_iter().map(|h| h.join().unwrap()).sum()
  });

  assert_eq!(oks, 1023);
  assert_eq!(atom.load(Ordering::SeqCst), u10::MAX);
}

#[test]
fn concurrent_fetch_saturating_add_i7() {
  let (threads, iters) = thread_params();
  let atom = AtomicI7::new(i7::ZERO);

  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..iters {
          atom.fetch_saturating_add(i7::new(3), Ordering::Relaxed);
        }
      });
    }
  });

  let expected = (3 * threads * iters).min(63) as i8;
  assert_eq!(atom.load(Ordering::SeqCst).value(), expected);
}

#[test]
fn concurrent_fetch_nand_u7() {
  let (threads, iters) = thread_params();
  let total = threads * iters;
  let atom = AtomicU7::new(u7::new(5));

  thread::scope(|scope| {
    for _ in 0..threads {
      scope.spawn(|| {
        for _ in 0..iters {
          atom.fetch_nand(u7::new(0x7f), Ordering::Relaxed);
        }
      });
    }
  });

  let expected = if total % 2 == 0 { 5 } else { 122 };
  assert_eq!(atom.load(Ordering::SeqCst).value(), expected);
}
