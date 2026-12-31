//! Scratch-length selection for fixed-width limb-array kernels.

/// Selects a literal length `K` equal to `$n` over the wide range of the limb type (`3..=16`
/// for `u64`, `5..=32` for `u32`), binding `const $k: usize = $len;` so stable Rust can form
/// `{ K + 1 }` or `{ 2 * K }` scratch arrays without generic const expressions.
macro_rules! with_lens {
  (u64, $($args:tt)*) => {
    with_lens!(@ [3 4 5 6 7 8 9 10 11 12 13 14 15 16] $($args)*)
  };
  (u32, $($args:tt)*) => {
    with_lens!(@ [5 6 7 8 9 10 11 12 13 14 15 16 17 18
                  19 20 21 22 23 24 25 26 27 28 29 30 31 32] $($args)*)
  };
  (@ [$($len:literal)+] $n:ident, |$k:ident| $body:expr $(,)?) => {{
    $(if const { $n == $len } {
      const $k: usize = $len;
      $body
    } else)+ { unreachable!() }
  }};
}

pub(super) use with_lens;
