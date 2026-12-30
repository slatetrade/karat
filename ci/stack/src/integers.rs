//! The probes of `Uint` and `Int` in their default storages from 64 to 65536 bits: in the inline
//! build through the inherent `const fn`s (`inherent`) and through the operators and the traits
//! (`operators`); in the heap build on `Box` storages from 256 bits (`box`), and in the
//! `small-stack` build through the inline operators and traits with `alloc`.

// Only the pointer crosses either boundary for a box. Any inline array in
// the builder stays in the measured chain. Ordinary + also measures overflow
// forwarding and is tracked separately.
macro_rules! linear_rows {
  ($family:literal, $path:literal, $bits:literal, $ty:ty, $keep:literal) => {
    probe!($family, $path, "wrapping_add", $bits, l $keep, p $keep;
      fn(a: &$ty, b: &$ty) <$ty as WrappingOps>::wrapping_add(a, b));
    probe!($family, $path, "saturating_sub", $bits, l $keep, p $keep;
      fn(a: &$ty, b: &$ty) <$ty as karat::traits::SaturatingOps>::saturating_sub(a, b));
    probe!($family, $path, "overflowing_neg", $bits, l $keep, p $keep;
      fn(a: &$ty) <$ty as karat::traits::OverflowingOps>::overflowing_neg(a));
    probe!($family, $path, "mask", $bits, l $keep, p $keep;
      fn(a: &$ty) <$ty as IntegerBits>::isolate_highest_one(a));
    probe!($family, $path, "not", $bits, l $keep, p $keep; fn(a: &$ty) !a);
    probe!($family, $path, "xor", $bits, l $keep, p $keep; fn(a: &$ty, b: &$ty) a ^ b);
    probe!($family, $path, "shr", $bits, l $keep, p $keep;
      fn(a: &$ty, n: u32) <$ty as IntegerBits>::unbounded_shr(a, n));
    probe!($family, $path, "rotate", $bits, l $keep, p $keep;
      fn(a: &$ty, n: u32) <$ty as IntegerBits>::rotate_left(a, n));
    probe!($family, $path, "reverse", $bits, l $keep, p $keep;
      fn(a: &$ty) <$ty as IntegerBits>::reverse_bits(a));
    probe!($family, $path, "swap_bytes", $bits, l $keep, p $keep;
      fn(a: &$ty) <$ty as karat::traits::IntegerByteOrder>::swap_bytes(a));
    probe!($family, $path, "midpoint", $bits, l $keep, p $keep;
      fn(a: &$ty, b: &$ty) <$ty as IntegerMath>::midpoint(a, b));
    probe!($family, $path, "abs_diff", $bits, l $keep, p $keep;
      fn(a: &$ty, b: &$ty) <$ty as IntegerMath>::abs_diff(a, b));
  };
}

macro_rules! linear {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $keep:literal) => {
    linear_rows!("uint", $path, $bits, $u, $keep);
    linear_rows!("int", $path, $bits, $i, $keep);
    probe!("uint", $path, "carrying_add", $bits, l $keep, p $keep;
      fn(a: &$u, b: &$u, c: bool)
        <$u as karat::traits::UnsignedFixedInteger>::carrying_add(a, b, c));
    probe!("int", $path, "borrowing_sub", $bits, l $keep, p $keep;
      fn(a: &$i, b: &$i, c: bool)
        <$i as karat::traits::SignedFixedInteger>::borrowing_sub(a, b, c));
    probe!("uint", $path, "add_signed", $bits, l $keep, p $keep;
      fn(a: &$u, b: &$i) <$u as karat::traits::UnsignedFixedInteger>::overflowing_add_signed(a, b));
    probe!("int", $path, "sub_unsigned", $bits, l $keep, p $keep;
      fn(a: &$i, b: &$u) <$i as karat::traits::SignedFixedInteger>::checked_sub_unsigned(a, b));
    probe!("int", $path, "unsigned_abs", $bits, l $keep, p $keep;
      fn(a: &$i) <$i as karat::traits::SignedFixedInteger>::unsigned_abs(a));
    probe!("int", $path, "signum", $bits, l $keep, p $keep;
      fn(a: &$i) <$i as karat::traits::SignedFixedInteger>::signum(a));
    probe!("int", $path, "bound", $bits, l $keep, p $keep;
      fn() <$i as FixedInteger>::min_value());
  };
}

macro_rules! assign_ops {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $keep:literal) => {
    probe!("uint", $path, "add_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a += b);
    probe!("uint", $path, "sub_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a -= b);
    probe!("uint", $path, "rsub_owned", $bits, l $keep, p $keep; fn(a: &$u, b: $u) a - b);
    probe!("uint", $path, "xor_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a ^= b);
    probe!("uint", $path, "shl_assign", $bits, l 0, p 0; fn(a: &mut $u, n: u32) *a <<= n);
    probe!("uint", $path, "mul_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a *= b);
    probe!("uint", $path, "div_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a /= b);
    probe!("uint", $path, "rem_assign", $bits, l 0, p 0; fn(a: &mut $u, b: &$u) *a %= b);
    probe!("int", $path, "add_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a += b);
    probe!("int", $path, "sub_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a -= b);
    probe!("int", $path, "rsub_owned", $bits, l $keep, p $keep; fn(a: &$i, b: $i) a - b);
    probe!("int", $path, "neg_owned", $bits, l $keep, p $keep; fn(a: $i) -a);
    probe!("int", $path, "xor_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a ^= b);
    probe!("int", $path, "shl_assign", $bits, l 0, p 0; fn(a: &mut $i, n: u32) *a <<= n);
    probe!("int", $path, "mul_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a *= b);
    probe!("int", $path, "div_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a /= b);
    probe!("int", $path, "rem_assign", $bits, l 0, p 0; fn(a: &mut $i, b: &$i) *a %= b);
  };
}

macro_rules! fold_ops {
  (copied, $path:literal, $bits:literal, $u:ty, $i:ty, $keep:literal) => {
    probe!("uint", $path, "sum_owned", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().copied().sum::<$u>());
    probe!("uint", $path, "sum_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().sum::<$u>());
    probe!("uint", $path, "product_owned", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().copied().product::<$u>());
    probe!("uint", $path, "product_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().product::<$u>());
    probe!("uint", $path, "wrapping_sum", $bits, l $keep, p $keep;
      fn(xs: &[karat::Wrapping<$u>]) xs.iter().sum::<karat::Wrapping<$u>>());
    probe!("int", $path, "sum_owned", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().copied().sum::<$i>());
    probe!("int", $path, "sum_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().sum::<$i>());
    probe!("int", $path, "product_owned", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().copied().product::<$i>());
    probe!("int", $path, "product_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().product::<$i>());
    probe!("int", $path, "wrapping_sum", $bits, l $keep, p $keep;
      fn(xs: &[karat::Wrapping<$i>]) xs.iter().sum::<karat::Wrapping<$i>>());
  };
  (vec, $path:literal, $bits:literal, $u:ty, $i:ty, $keep:literal) => {
    probe!("uint", $path, "sum_owned", $bits, l $keep, p $keep;
      fn(xs: std::vec::Vec<$u>) xs.into_iter().sum::<$u>());
    probe!("uint", $path, "sum_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().sum::<$u>());
    probe!("uint", $path, "product_owned", $bits, l $keep, p $keep;
      fn(xs: std::vec::Vec<$u>) xs.into_iter().product::<$u>());
    probe!("uint", $path, "product_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$u]) xs.iter().product::<$u>());
    probe!("uint", $path, "wrapping_sum", $bits, l $keep, p $keep;
      fn(xs: &[karat::Wrapping<$u>]) xs.iter().sum::<karat::Wrapping<$u>>());
    probe!("int", $path, "sum_owned", $bits, l $keep, p $keep;
      fn(xs: std::vec::Vec<$i>) xs.into_iter().sum::<$i>());
    probe!("int", $path, "sum_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().sum::<$i>());
    probe!("int", $path, "product_owned", $bits, l $keep, p $keep;
      fn(xs: std::vec::Vec<$i>) xs.into_iter().product::<$i>());
    probe!("int", $path, "product_borrowed", $bits, l $keep, p $keep;
      fn(xs: &[$i]) xs.iter().product::<$i>());
    probe!("int", $path, "wrapping_sum", $bits, l $keep, p $keep;
      fn(xs: &[karat::Wrapping<$i>]) xs.iter().sum::<karat::Wrapping<$i>>());
  };
}

// Count only returned integer arrays.
macro_rules! divisions {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $one:literal, $both:literal) => {
    probe!("uint", $path, "multiple", $bits, l 0, p 0;
      fn(a: &$u, b: &$u) <$u as karat::traits::UnsignedMath>::is_multiple_of(a, b));
    #[cfg(feature = "num-traits")]
    probe!("uint", $path, "div_pair", $bits, l $both, p $both;
      fn(a: &$u, b: &$u) <$u as num_traits::Euclid>::div_rem_euclid(a, b));
    #[cfg(feature = "num-traits")]
    probe!("int", $path, "div_pair", $bits, l $both, p $both;
      fn(a: &$i, b: &$i) <$i as num_traits::Euclid>::div_rem_euclid(a, b));
    probe!("int", $path, "floor", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as IntegerMath>::div_floor(a, b));
    probe!("int", $path, "ceil", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as IntegerMath>::div_ceil(a, b));
    probe!("int", $path, "rem_euclid", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as IntegerMath>::rem_euclid(a, b));
    probe!("int", $path, "div_exact", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as CheckedOps>::checked_div_exact(a, b));
    probe!("int", $path, "next_multiple", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as CheckedOps>::checked_next_multiple_of(a, b));
  };
}

macro_rules! gcds {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $one:literal, $three:literal) => {
    probe!("uint", $path, "gcd", $bits, l $one, p $one;
      fn(a: &$u, b: &$u) <$u as IntegerMath>::gcd(a, b));
    probe!("int", $path, "gcd", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as IntegerMath>::gcd(a, b));
    probe!("uint", $path, "extended_gcd", $bits, l $three, p $three;
      fn(a: &$u, b: &$u) <$u as karat::traits::ExtendedGcd>::extended_gcd(a, b));
    probe!("int", $path, "extended_gcd", $bits, l $three, p $three;
      fn(a: &$i, b: &$i) <$i as karat::traits::ExtendedGcd>::extended_gcd(a, b));
  };
}

macro_rules! modular {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $one:literal) => {
    probe!("uint", $path, "inv_ring", $bits, l $one, p $one;
      fn(a: &$u) <$u as karat::traits::UnsignedMath>::inv_ring(a));
    probe!("uint", $path, "mul_redc", $bits, l $one, p $one;
      fn(a: &$u, b: &$u, m: &$u, inv: u64)
        <$u as karat::traits::UnsignedMath>::checked_mul_redc(a, b, m, inv));
    probe!("uint", $path, "square_redc", $bits, l $one, p $one;
      fn(a: &$u, m: &$u, inv: u64)
        <$u as karat::traits::UnsignedMath>::checked_square_redc(a, m, inv));
    probe!("uint", $path, "add_mod", $bits, l $one, p $one;
      fn(a: &$u, b: &$u, m: &$u) <$u as karat::traits::ModularOps>::checked_add_mod(a, b, m));
    probe!("uint", $path, "sub_mod", $bits, l $one, p $one;
      fn(a: &$u, b: &$u, m: &$u) <$u as karat::traits::ModularOps>::checked_sub_mod(a, b, m));
    probe!("uint", $path, "neg_mod", $bits, l $one, p $one;
      fn(a: &$u, m: &$u) <$u as karat::traits::ModularOps>::checked_neg_mod(a, m));
    probe!("uint", $path, "mul_mod", $bits, l $one, p $one;
      fn(a: &$u, b: &$u, m: &$u) <$u as karat::traits::ModularOps>::checked_mul_mod(a, b, m));
    probe!("uint", $path, "pow_mod", $bits, l $one, p $one;
      fn(a: &$u, e: &$u, m: &$u) <$u as karat::traits::ModularOps>::checked_pow_mod(a, e, m));
    probe!("int", $path, "add_mod", $bits, l $one, p $one;
      fn(a: &$i, b: &$i, m: &$i) <$i as karat::traits::ModularOps>::checked_add_mod(a, b, m));
    probe!("int", $path, "sub_mod", $bits, l $one, p $one;
      fn(a: &$i, b: &$i, m: &$i) <$i as karat::traits::ModularOps>::checked_sub_mod(a, b, m));
    probe!("int", $path, "neg_mod", $bits, l $one, p $one;
      fn(a: &$i, m: &$i) <$i as karat::traits::ModularOps>::checked_neg_mod(a, m));
    probe!("int", $path, "mul_mod", $bits, l $one, p $one;
      fn(a: &$i, b: &$i, m: &$i) <$i as karat::traits::ModularOps>::checked_mul_mod(a, b, m));
    probe!("int", $path, "pow_mod", $bits, l $one, p $one;
      fn(a: &$i, e: &$i, m: &$i) {
        if <$i as karat::traits::SignedFixedInteger>::is_negative(e) {
          None
        } else {
          <$i as karat::traits::ModularOps>::checked_pow_mod(a, e, m)
        }
      });
  };
}

macro_rules! products {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $one:literal, $two:literal) => {
    probe!("uint", $path, "wrapping_mul", $bits, l $one, p $one;
      fn(a: &$u, b: &$u) <$u as WrappingOps>::wrapping_mul(a, b));
    probe!("int", $path, "wrapping_mul", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as WrappingOps>::wrapping_mul(a, b));
    probe!("uint", $path, "saturating_mul", $bits, l $one, p $one;
      fn(a: &$u, b: &$u) <$u as karat::traits::SaturatingOps>::saturating_mul(a, b));
    probe!("int", $path, "saturating_mul", $bits, l $one, p $one;
      fn(a: &$i, b: &$i) <$i as karat::traits::SaturatingOps>::saturating_mul(a, b));
    probe!("uint", $path, "carrying_mul", $bits, l $two, p $two;
      fn(a: &$u, b: &$u, c: &$u)
        <$u as karat::traits::UnsignedFixedInteger>::carrying_mul(a, b, c));
    probe!("int", $path, "carrying_mul_add", $bits, l $two, p $two;
      fn(a: &$i, b: &$i, c: &$i, d: &$i)
        <$i as karat::traits::SignedFixedInteger>::carrying_mul_add(a, b, c, d));
    probe!("int", $path, "pow", $bits, l $one, p $one;
      fn(a: &$i, exp: u32) <$i as WrappingOps>::wrapping_pow(a, exp));
    probe!("int", $path, "saturating_pow", $bits, l $one, p $one;
      fn(a: &$i, exp: u32) <$i as karat::traits::SaturatingOps>::saturating_pow(a, exp));
    probe!("uint", $path, "next_power", $bits, l $one, p $one;
      fn(a: &$u) <$u as karat::traits::UnsignedMath>::checked_next_power_of_two(a));
  };
}

macro_rules! text_input {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $local:literal, $keep:literal) => {
    probe!("uint", $path, "parse_radix", $bits, l $local, p $keep;
      fn(text: &str, radix: u32) <$u as FixedInteger>::from_str_radix(text, radix));
    probe!("uint", $path, "parse_binary", $bits, l $local, p $keep;
      fn(text: &str) <$u as FixedInteger>::from_str_radix(text, 2));
    probe!("uint", $path, "from_str", $bits, l $local, p $keep;
      fn(text: &str) text.parse::<$u>());
    probe!("int", $path, "from_str_radix", $bits, l $local, p $keep;
      fn(text: &str, radix: u32) <$i as FixedInteger>::from_str_radix(text, radix));
    probe!("int", $path, "from_str", $bits, l $local, p $keep;
      fn(text: &str) text.parse::<$i>());
    probe!("uint", $path, "parse_nonzero", $bits, l $local, p $keep;
      fn(text: &str) text.parse::<karat::NonZeroOf<$u>>());
    probe!("int", $path, "parse_nonzero", $bits, l $local, p $keep;
      fn(text: &str) text.parse::<karat::NonZeroOf<$i>>());
    probe!("uint", $path, "from_radix_le", $bits, l $local, p $keep;
      fn(digits: &[u8], radix: u32) <$u as UnsignedDigits>::checked_from_radix_le(digits, radix));
    probe!("uint", $path, "from_base_be", $bits, l $local, p $keep;
      fn(digits: &[u64], base: u64) <$u as UnsignedDigits>::checked_from_base_be(digits.iter().copied(), base));
    probe!("uint", $path, "from_base_le", $bits, l $local, p $keep;
      fn(digits: &[u64], base: u64) <$u as UnsignedDigits>::checked_from_base_le(digits.iter().copied(), base));
  };
}

macro_rules! text_output {
  ($path:literal, $bits:literal, $u:ty, $i:ty, $cursor:literal) => {
    probe!("uint", $path, "display", $bits, l 0, p 0;
      fn(a: &$u, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(a, f));
    probe!("uint", $path, "lower_exp", $bits, l 0, p 0;
      fn(a: &$u, f: &mut fmt::Formatter<'_>) fmt::LowerExp::fmt(a, f));
    probe!("int", $path, "display", $bits, l 0, p 0;
      fn(a: &$i, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(a, f));
    probe!("int", $path, "lower_exp", $bits, l 0, p 0;
      fn(a: &$i, f: &mut fmt::Formatter<'_>) fmt::LowerExp::fmt(a, f));
    probe!("int", $path, "lower_hex", $bits, l 0, p 0;
      fn(a: &$i, f: &mut fmt::Formatter<'_>) fmt::LowerHex::fmt(a, f));
    probe!("uint", $path, "base_cursor", $bits, l 0, p $cursor;
      fn(a: &$u, base: u64) a.to_base_le(base));
    probe!("uint", $path, "to_base_le", $bits, l 0, p $cursor;
      fn(a: &$u, base: u64) {
        for digit in a.to_base_le(base) {
          black_box(digit);
        }
      });
    #[cfg(feature = "alloc")]
    probe!("uint", $path, "to_base_be", $bits, l 0, p 0;
      fn(a: &$u, base: u64) a.to_base_be(base));
    #[cfg(feature = "alloc")]
    probe!("uint", $path, "to_radix_be", $bits, l 0, p 0;
      fn(a: &$u, radix: u32) a.to_radix_be(radix));
    #[cfg(feature = "alloc")]
    probe!("uint", $path, "to_radix_le", $bits, l 0, p 0;
      fn(a: &$u, radix: u32) a.to_radix_le(radix));
    #[cfg(feature = "alloc")]
    probe!("uint", $path, "text_3", $bits, l 0, p 0; fn(a: &$u) a.to_str_radix(3));
    #[cfg(feature = "alloc")]
    probe!("uint", $path, "text_16", $bits, l 0, p 0; fn(a: &$u) a.to_str_radix(16));
    #[cfg(feature = "alloc")]
    probe!("int", $path, "text_3", $bits, l 0, p 0; fn(a: &$i) a.to_str_radix(3));
    #[cfg(feature = "alloc")]
    probe!("int", $path, "text_16", $bits, l 0, p 0; fn(a: &$i) a.to_str_radix(16));
  };
}

// An odd half-width base rules out the power-of-two shortcut.
#[cfg(not(feature = "alloc"))]
macro_rules! logarithms {
  ($family:literal, $path:literal, $bits:literal, $ty:ty) => {
    probe!($family, $path, "ilog10", $bits, l 0, p 0;
      fn(a: &$ty) a.ilog10());
    probe!($family, $path, "ilog", $bits, l 0, p 0;
      fn(a: &$ty, base: &$ty) a.ilog(base));
    probe!($family, $path, "ilog_wide", $bits, l 0, p 0;
      fn(a: &$ty) {
        const BASE: $ty = <$ty>::ONE.wrapping_shl($bits / 2 - 1).wrapping_add(&<$ty>::ONE);
        a.ilog(&BASE)
      });
  };
}

// Borrow both operands to exclude construction of a box from the measured chain.
macro_rules! trait_logarithms {
  ($family:literal, $path:literal, $bits:literal, $ty:ty) => {
    probe!($family, $path, "ilog10", $bits, l 0, p 0;
      fn(a: &$ty) <$ty as IntegerMath>::ilog10(a));
    probe!($family, $path, "ilog", $bits, l 0, p 0;
      fn(a: &$ty, base: &$ty) <$ty as IntegerMath>::ilog(a, base));
    probe!($family, $path, "ilog_wide", $bits, l 0, p 0;
      fn(a: &$ty, base: &$ty) {
        if base.leading_zeros() != $bits / 2 || !base.bit(0) {
          return;
        }
        <$ty as IntegerMath>::ilog(a, base)
      });
  };
}

#[cfg(not(feature = "alloc"))]
mod inherent {
  use karat::{
    Int, Uint,
    typenum::{U64, U128, U256, U512, U1024, U2048, U4096, U8192, U16384, U32768, U65536},
  };

  /// The probes of the inherent `const fn`s of one width. No trait is imported here, so each call
  /// is the inherent method.
  macro_rules! widths {
    ($($bits:literal => $u:ty, $i:ty;)+) => {$(
      probe!("uint", "inherent", "add", $bits, l 1, p 1; fn(a: &$u, b: &$u) a.wrapping_add(b));
      probe!("uint", "inherent", "mul", $bits, l 1, p 1; fn(a: &$u, b: &$u) a.wrapping_mul(b));
      probe!("uint", "inherent", "div", $bits, l 1, p 1; fn(a: &$u, b: &$u) a.checked_div(b));
      probe!("uint", "inherent", "rem", $bits, l 1, p 1; fn(a: &$u, b: &$u) a.checked_rem(b));
      probe!("uint", "inherent", "pow", $bits, l 1, p 1; fn(a: &$u, exp: u32) a.wrapping_pow(exp));
      probe!("uint", "inherent", "div_exact", $bits, l 1, p 1;
        fn(a: &$u, b: &$u) a.checked_div_exact(b));
      probe!("uint", "inherent", "isqrt", $bits, l 1, p 1; fn(a: &$u) a.isqrt());
      probe!("uint", "inherent", "nth_root", $bits, l 1, p 1;
        fn(a: &$u, degree: u32) a.nth_root(degree));
      probe!("uint", "inherent", "cube_root", $bits, l 1, p 1;
        fn(a: &$u) a.nth_root(3));
      probe!("uint", "inherent", "large_degree", $bits, l 1, p 1;
        fn(a: &$u) a.nth_root($bits / 2));
      probe!("int", "inherent", "isqrt", $bits, l 1, p 1;
        fn(a: &$i) a.isqrt());
      probe!("int", "inherent", "nth_root", $bits, l 1, p 1;
        fn(a: &$i, degree: u32) a.nth_root(degree));
      probe!("int", "inherent", "cube_root", $bits, l 1, p 1;
        fn(a: &$i) a.nth_root(3));
      logarithms!("uint", "inherent", $bits, $u);
      logarithms!("int", "inherent", $bits, $i);
      probe!("uint", "inherent", "from_str_radix", $bits, l 1, p 1;
        fn(text: &str) <$u>::from_str_radix(text, 10));
      probe!("uint", "inherent", "from_radix_be", $bits, l 1, p 1;
        fn(digits: &[u8]) <$u>::checked_from_radix_be(digits, 10));
      probe!("uint", "inherent", "from_radix_le", $bits, l 1, p 1;
        fn(digits: &[u8], radix: u32) <$u>::checked_from_radix_le(digits, radix));
      probe!("uint", "inherent", "parse_binary", $bits, l 1, p 1;
        fn(text: &str) <$u>::from_str_radix(text, 2));
      probe!("int", "inherent", "from_str_radix", $bits, l 1, p 1;
        fn(text: &str, radix: u32) <$i>::from_str_radix(text, radix));
      probe!("int", "inherent", "mul", $bits, l 1, p 1; fn(a: &$i, b: &$i) a.wrapping_mul(b));
      probe!("int", "inherent", "div", $bits, l 1, p 1; fn(a: &$i, b: &$i) a.checked_div(b));
      probe!("int", "inherent", "rem", $bits, l 1, p 1; fn(a: &$i, b: &$i) a.checked_rem(b));
    )+};
  }

  widths! {
    64 => Uint<U64>, Int<U64>;
    128 => Uint<U128>, Int<U128>;
    256 => Uint<U256>, Int<U256>;
    512 => Uint<U512>, Int<U512>;
    1024 => Uint<U1024>, Int<U1024>;
    2048 => Uint<U2048>, Int<U2048>;
    4096 => Uint<U4096>, Int<U4096>;
    8192 => Uint<U8192>, Int<U8192>;
    16384 => Uint<U16384>, Int<U16384>;
    32768 => Uint<U32768>, Int<U32768>;
    65536 => Uint<U65536>, Int<U65536>;
  }
}

#[cfg(any(not(feature = "alloc"), feature = "small-stack"))]
mod operators {
  use core::{fmt, hint::black_box};

  use karat::{
    Int, Uint,
    traits::{CheckedOps, FixedInteger, IntegerBits, IntegerMath, UnsignedDigits, WrappingOps},
    typenum::{U64, U128, U256, U512, U1024, U2048, U4096, U8192, U16384, U32768, U65536},
  };

  /// The probes of the operators, traits and methods that apply to every storage of one width.
  macro_rules! widths {
    ($($bits:literal => $u:ty, $i:ty;)+) => {$(
      probe!("uint", "operators", "add", $bits, l 1, p 1; fn(a: &$u, b: &$u) a + b);
      probe!("uint", "operators", "mul", $bits, l 1, p 1; fn(a: &$u, b: &$u) a * b);
      probe!("uint", "operators", "div", $bits, l 1, p 1; fn(a: &$u, b: &$u) a / b);
      probe!("uint", "operators", "rem", $bits, l 1, p 1; fn(a: &$u, b: &$u) a % b);
      probe!("uint", "operators", "pow", $bits, l 1, p 1;
        fn(a: &$u, exp: u32) <$u as WrappingOps>::wrapping_pow(a, exp));
      probe!("uint", "operators", "div_exact", $bits, l 1, p 1;
        fn(a: &$u, b: &$u) <$u as CheckedOps>::checked_div_exact(a, b));
      probe!("uint", "operators", "isqrt", $bits, l 1, p 1;
        fn(a: &$u) <$u as IntegerMath>::isqrt(a));
      probe!("uint", "operators", "nth_root", $bits, l 1, p 1;
        fn(a: &$u, degree: u32) <$u as IntegerMath>::nth_root(a, degree));
      probe!("uint", "operators", "cube_root", $bits, l 1, p 1;
        fn(a: &$u) <$u as IntegerMath>::nth_root(a, 3));
      probe!("uint", "operators", "large_degree", $bits, l 1, p 1;
        fn(a: &$u) <$u as IntegerMath>::nth_root(a, $bits / 2));
      probe!("int", "operators", "isqrt", $bits, l 1, p 1;
        fn(a: &$i) <$i as IntegerMath>::isqrt(a));
      probe!("int", "operators", "nth_root", $bits, l 1, p 1;
        fn(a: &$i, degree: u32) <$i as IntegerMath>::nth_root(a, degree));
      probe!("int", "operators", "cube_root", $bits, l 1, p 1;
        fn(a: &$i) <$i as IntegerMath>::nth_root(a, 3));
      trait_logarithms!("uint", "operators", $bits, $u);
      trait_logarithms!("int", "operators", $bits, $i);
      text_output!("operators", $bits, $u, $i, 1);
      text_input!("operators", $bits, $u, $i, 1, 1);
      linear!("operators", $bits, $u, $i, 1);
      assign_ops!("operators", $bits, $u, $i, 1);
      fold_ops!(copied, "operators", $bits, $u, $i, 1);
      products!("operators", $bits, $u, $i, 1, 2);
      divisions!("operators", $bits, $u, $i, 1, 2);
      gcds!("operators", $bits, $u, $i, 1, 3);
      modular!("operators", $bits, $u, $i, 1);
      probe!("uint", "operators", "from_str_radix", $bits, l 1, p 1;
        fn(text: &str) <$u as FixedInteger>::from_str_radix(text, 10));
      probe!("uint", "operators", "from_radix_be", $bits, l 1, p 1;
        fn(digits: &[u8]) <$u as UnsignedDigits>::checked_from_radix_be(digits, 10));
      probe!("int", "operators", "mul", $bits, l 1, p 1; fn(a: &$i, b: &$i) a * b);
      probe!("int", "operators", "div", $bits, l 1, p 1; fn(a: &$i, b: &$i) a / b);
      probe!("int", "operators", "rem", $bits, l 1, p 1; fn(a: &$i, b: &$i) a % b);
    )+};
  }

  /// `widening_mul` doubles the width, so it stops at 32768 bits.
  macro_rules! widening {
    ($($bits:literal => $u:ty;)+) => {$(
      probe!("uint", "operators", "widening_mul", $bits, l 2, p 2;
        fn(a: &$u, b: &$u) a.widening_mul(b));
      probe!("int", "operators", "widening_mul", $bits, l 2, p 2;
        fn(a: &<$u as karat::traits::UnsignedFixedInteger>::Signed,
           b: &<$u as karat::traits::UnsignedFixedInteger>::Signed) a.widening_mul(b));
    )+};
  }

  widths! {
    64 => Uint<U64>, Int<U64>;
    128 => Uint<U128>, Int<U128>;
    256 => Uint<U256>, Int<U256>;
    512 => Uint<U512>, Int<U512>;
    1024 => Uint<U1024>, Int<U1024>;
    2048 => Uint<U2048>, Int<U2048>;
    4096 => Uint<U4096>, Int<U4096>;
    8192 => Uint<U8192>, Int<U8192>;
    16384 => Uint<U16384>, Int<U16384>;
    32768 => Uint<U32768>, Int<U32768>;
    65536 => Uint<U65536>, Int<U65536>;
  }

  widening! {
    64 => Uint<U64>;
    128 => Uint<U128>;
    256 => Uint<U256>;
    512 => Uint<U512>;
    1024 => Uint<U1024>;
    2048 => Uint<U2048>;
    4096 => Uint<U4096>;
    8192 => Uint<U8192>;
    16384 => Uint<U16384>;
    32768 => Uint<U32768>;
  }
}

#[cfg(all(feature = "alloc", not(feature = "small-stack")))]
mod heap {
  use core::{fmt, hint::black_box};
  use std::boxed::Box;

  use karat::{
    Int, Uint,
    traits::{CheckedOps, FixedInteger, IntegerBits, IntegerMath, UnsignedDigits, WrappingOps},
    typenum::{U256, U512, U1024, U2048, U4096, U8192, U16384, U32768, U65536},
  };

  /// The probes of `Box` storages from 256 to 65536 bits.
  macro_rules! widths {
    ($($bits:literal => $u:ty, $i:ty;)+) => {$(
      probe!("uint", "box", "add", $bits, l 0, p 0; fn(a: &$u, b: &$u) a + b);
      probe!("uint", "box", "mul", $bits, l 0, p 0; fn(a: &$u, b: &$u) a * b);
      probe!("uint", "box", "div", $bits, l 0, p 0; fn(a: &$u, b: &$u) a / b);
      probe!("uint", "box", "rem", $bits, l 0, p 0; fn(a: &$u, b: &$u) a % b);
      probe!("uint", "box", "pow", $bits, l 0, p 0;
        fn(a: &$u, exp: u32) <$u as WrappingOps>::wrapping_pow(a, exp));
      probe!("uint", "box", "div_exact", $bits, l 0, p 0;
        fn(a: &$u, b: &$u) <$u as CheckedOps>::checked_div_exact(a, b));
      probe!("uint", "box", "isqrt", $bits, l 0, p 0;
        fn(a: &$u) <$u as IntegerMath>::isqrt(a));
      probe!("uint", "box", "nth_root", $bits, l 0, p 0;
        fn(a: &$u, degree: u32) <$u as IntegerMath>::nth_root(a, degree));
      probe!("uint", "box", "cube_root", $bits, l 0, p 0;
        fn(a: &$u) <$u as IntegerMath>::nth_root(a, 3));
      probe!("uint", "box", "large_degree", $bits, l 0, p 0;
        fn(a: &$u) <$u as IntegerMath>::nth_root(a, $bits / 2));
      probe!("int", "box", "isqrt", $bits, l 0, p 0;
        fn(a: &$i) <$i as IntegerMath>::isqrt(a));
      probe!("int", "box", "nth_root", $bits, l 0, p 0;
        fn(a: &$i, degree: u32) <$i as IntegerMath>::nth_root(a, degree));
      probe!("int", "box", "cube_root", $bits, l 0, p 0;
        fn(a: &$i) <$i as IntegerMath>::nth_root(a, 3));
      trait_logarithms!("uint", "box", $bits, $u);
      trait_logarithms!("int", "box", $bits, $i);
      text_output!("box", $bits, $u, $i, 0);
      text_input!("box", $bits, $u, $i, 0, 0);
      linear!("box", $bits, $u, $i, 0);
      assign_ops!("box", $bits, $u, $i, 0);
      fold_ops!(vec, "box", $bits, $u, $i, 0);
      products!("box", $bits, $u, $i, 0, 0);
      divisions!("box", $bits, $u, $i, 0, 0);
      gcds!("box", $bits, $u, $i, 0, 0);
      modular!("box", $bits, $u, $i, 0);
      probe!("uint", "box", "from_str_radix", $bits, l 0, p 0;
        fn(text: &str) <$u as FixedInteger>::from_str_radix(text, 10));
      probe!("uint", "box", "from_radix_be", $bits, l 0, p 0;
        fn(digits: &[u8]) <$u as UnsignedDigits>::checked_from_radix_be(digits, 10));
      probe!("int", "box", "mul", $bits, l 0, p 0; fn(a: &$i, b: &$i) a * b);
      probe!("int", "box", "div", $bits, l 0, p 0; fn(a: &$i, b: &$i) a / b);
      probe!("int", "box", "rem", $bits, l 0, p 0; fn(a: &$i, b: &$i) a % b);
    )+};
  }

  /// `widening_mul` produces an inline double-width integer, so its probe keeps both arrays.
  macro_rules! widening {
    ($($bits:literal => $u:ty;)+) => {$(
      probe!("uint", "box", "widening_mul", $bits, l 2, p 2;
        fn(a: &$u, b: &$u) a.widening_mul(b));
      probe!("int", "box", "widening_mul", $bits, l 2, p 2;
        fn(a: &<$u as karat::traits::UnsignedFixedInteger>::Signed,
           b: &<$u as karat::traits::UnsignedFixedInteger>::Signed) a.widening_mul(b));
    )+};
  }

  widths! {
    256 => Uint<U256, Box<[u64; 4]>>, Int<U256, Box<[u64; 4]>>;
    512 => Uint<U512, Box<[u64; 8]>>, Int<U512, Box<[u64; 8]>>;
    1024 => Uint<U1024, Box<[u64; 16]>>, Int<U1024, Box<[u64; 16]>>;
    2048 => Uint<U2048, Box<[u64; 32]>>, Int<U2048, Box<[u64; 32]>>;
    4096 => Uint<U4096, Box<[u64; 64]>>, Int<U4096, Box<[u64; 64]>>;
    8192 => Uint<U8192, Box<[u64; 128]>>, Int<U8192, Box<[u64; 128]>>;
    16384 => Uint<U16384, Box<[u64; 256]>>, Int<U16384, Box<[u64; 256]>>;
    32768 => Uint<U32768, Box<[u64; 512]>>, Int<U32768, Box<[u64; 512]>>;
    65536 => Uint<U65536, Box<[u64; 1024]>>, Int<U65536, Box<[u64; 1024]>>;
  }

  widening! {
    256 => Uint<U256, Box<[u64; 4]>>;
    512 => Uint<U512, Box<[u64; 8]>>;
    1024 => Uint<U1024, Box<[u64; 16]>>;
    2048 => Uint<U2048, Box<[u64; 32]>>;
    4096 => Uint<U4096, Box<[u64; 64]>>;
    8192 => Uint<U8192, Box<[u64; 128]>>;
    16384 => Uint<U16384, Box<[u64; 256]>>;
    32768 => Uint<U32768, Box<[u64; 512]>>;
  }
}

mod limb_add {
  use karat::{Uint, traits::WrappingOps, typenum::U65536};

  macro_rules! sample {
    ($op:literal, $limb:ty, $n:literal) => {
      #[cfg(any(not(feature = "alloc"), feature = "small-stack"))]
      probe!("uint", "operators", $op, 65536, l 1, p 1;
        fn(a: &Uint<U65536, [$limb; $n]>, b: &Uint<U65536, [$limb; $n]>)
          WrappingOps::wrapping_add(a, b));
      #[cfg(all(feature = "alloc", not(feature = "small-stack")))]
      probe!("uint", "box", $op, 65536, l 0, p 0;
        fn(a: &Uint<U65536, std::boxed::Box<[$limb; $n]>>,
           b: &Uint<U65536, std::boxed::Box<[$limb; $n]>>) WrappingOps::wrapping_add(a, b));
    };
  }
  sample!("add_l16", u16, 4096);
  sample!("add_l32", u32, 2048);
  sample!("add_l128", u128, 512);
}

// The two packed inputs and the wide-word kernel, at the first tree width
// and at the largest standard width.
mod limb_output {
  use core::fmt;
  use karat::{
    Uint,
    typenum::{U2048, U4096, U65536},
  };

  macro_rules! sample {
    ($op:literal, $bits:literal, $width:ty, $limb:ty, $n:literal) => {
      #[cfg(any(not(feature = "alloc"), feature = "small-stack"))]
      probe!("uint", "operators", $op, $bits, l 0, p 0;
        fn(a: &Uint<$width, [$limb; $n]>, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(a, f));
      #[cfg(all(feature = "alloc", not(feature = "small-stack")))]
      probe!("uint", "box", $op, $bits, l 0, p 0;
        fn(a: &Uint<$width, std::boxed::Box<[$limb; $n]>>, f: &mut fmt::Formatter<'_>) fmt::Display::fmt(a, f));
    };
  }
  sample!("display_l16", 2048, U2048, u16, 128);
  sample!("display_l32", 2048, U2048, u32, 64);
  sample!("display_l128", 4096, U4096, u128, 32);
  sample!("display_l16", 65536, U65536, u16, 4096);
  sample!("display_l32", 65536, U65536, u32, 2048);
  sample!("display_l128", 65536, U65536, u128, 512);
}

mod limb_input {
  use karat::{
    Uint,
    traits::FixedInteger,
    typenum::{U8192, U16384, U32768, U65536},
  };

  macro_rules! sample {
    ($op:literal, $bits:literal, $width:ty, $limb:ty, $n:literal) => {
      #[cfg(any(not(feature = "alloc"), feature = "small-stack"))]
      probe!("uint", "operators", $op, $bits, l 1, p 1;
        fn(s: &str, r: u32) <Uint<$width, [$limb; $n]> as FixedInteger>::from_str_radix(s, r));
      #[cfg(all(feature = "alloc", not(feature = "small-stack")))]
      probe!("uint", "box", $op, $bits, l 0, p 0;
        fn(s: &str, r: u32) <Uint<$width, std::boxed::Box<[$limb; $n]>> as FixedInteger>::from_str_radix(s, r));
    };
  }

  sample!("parse_l16", 8192, U8192, u16, 512);
  sample!("parse_l16", 16384, U16384, u16, 1024);
  sample!("parse_l16", 65536, U65536, u16, 4096);
  sample!("parse_l32", 16384, U16384, u32, 512);
  sample!("parse_l32", 32768, U32768, u32, 1024);
  sample!("parse_l32", 65536, U65536, u32, 2048);
  sample!("parse_l128", 32768, U32768, u128, 256);
  sample!("parse_l128", 65536, U65536, u128, 512);
}
