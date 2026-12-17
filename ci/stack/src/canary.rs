//! The canaries: functions whose frames and calls the analysis knows in advance, so that each cell
//! tests its method on its target and level apart from karat's code.

use core::{hint::black_box, mem::MaybeUninit};

/// Holds 2048 bytes and calls `inner`, after which it reads them again, so that they stay in its
/// frame across the call.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__outer")]
#[inline(never)]
fn outer() {
  let mut bytes = MaybeUninit::<[u8; 2048]>::uninit();
  black_box(bytes.as_mut_ptr());
  inner();
  black_box(bytes.as_ptr());
}

/// Holds 1024 bytes and calls nothing.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__inner")]
#[inline(never)]
fn inner() {
  let mut bytes = MaybeUninit::<[u8; 1024]>::uninit();
  black_box(bytes.as_mut_ptr());
}

/// Enters `recurse`, which calls itself.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__recursive")]
#[inline(never)]
fn recursive(depth: u32) -> u32 {
  recurse(black_box(depth))
}

/// Holds 64 bytes and calls itself with one less until `depth` is zero. It is not exported, as a
/// kernel of karat is not, so its call to itself stays in its own section, where the assembler may
/// resolve it without a relocation.
#[inline(never)]
fn recurse(depth: u32) -> u32 {
  let mut bytes = MaybeUninit::<[u8; 64]>::uninit();
  black_box(bytes.as_mut_ptr());
  let below = if depth == 0 { 0 } else { recurse(depth - 1) };
  black_box(bytes.as_ptr());
  below.wrapping_add(depth)
}

/// Enters `ping`, which calls `pong`, which calls `ping`.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__mutual")]
#[inline(never)]
fn mutual(depth: u32) -> u32 {
  ping(black_box(depth))
}

/// Holds 32 bytes and calls `pong` with one less until `depth` is zero.
#[inline(never)]
fn ping(depth: u32) -> u32 {
  let mut bytes = MaybeUninit::<[u8; 32]>::uninit();
  black_box(bytes.as_mut_ptr());
  let below = if depth == 0 { 0 } else { pong(depth - 1) };
  black_box(bytes.as_ptr());
  below.wrapping_add(1)
}

/// Holds 48 bytes and calls `ping` with one less until `depth` is zero.
#[inline(never)]
fn pong(depth: u32) -> u32 {
  let mut bytes = MaybeUninit::<[u8; 48]>::uninit();
  black_box(bytes.as_mut_ptr());
  let below = if depth == 0 { 0 } else { ping(depth - 1) };
  black_box(bytes.as_ptr());
  below.wrapping_add(2)
}

/// Calls `target` through a pointer that the optimizer cannot see, and uses the result after the
/// call, so that the call is not a tail call.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__indirect")]
#[inline(never)]
fn indirect(value: u32) -> u32 {
  let callee = black_box(target as fn(u32) -> u32);
  callee(black_box(value)).wrapping_add(1)
}

/// The callee of `indirect`.
#[inline(never)]
fn target(value: u32) -> u32 {
  value.rotate_left(5)
}

/// Calls `tail_target` last, with nothing of its own frame alive, so that the compiler may branch
/// to it after removing its frame.
// SAFETY: no other symbol of the build has this name.
#[unsafe(export_name = "karat_probe__canary__tail")]
#[inline(never)]
fn tail(value: u32) -> u32 {
  tail_target(black_box(value).wrapping_mul(3))
}

/// Holds 1536 bytes.
#[inline(never)]
fn tail_target(value: u32) -> u32 {
  let mut bytes = MaybeUninit::<[u8; 1536]>::uninit();
  black_box(bytes.as_mut_ptr());
  value ^ 1
}
