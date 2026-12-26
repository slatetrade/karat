//! The rounding test, and the order of the evaluations of one function.

use super::{
  super::{format::Spec, round::Unpacked},
  Approx, number,
};

/// Whether the bits of `limbs` from index `from` up to `to`, which is above it, are all equal.
const fn is_uniform<const N: usize>(limbs: &[u64; N], from: usize, to: usize) -> bool {
  let (mut ones, mut zeros) = (false, false);
  let mut i = from / 64;
  while 64 * i < to {
    let mut mask = u64::MAX;
    if 64 * i < from {
      mask <<= from - 64 * i;
    }
    if 64 * (i + 1) > to {
      mask &= u64::MAX >> (64 * (i + 1) - to);
    }
    ones |= limbs[i] & mask != 0;
    zeros |= !limbs[i] & mask != 0;
    i += 1;
  }
  !(ones && zeros)
}

impl<const N: usize> Approx<N> {
  /// The value for the one rounding to `precision` bits, or `None` if a breakpoint may be within
  /// the error, or on its edge.
  ///
  /// With an error of at most `2^g` units of the last place, and `w` bits below the last one of a
  /// breakpoint, the bits `g + 1` to `w - 1` tell: where they are not all equal, the low `w` bits
  /// are at least `2^(g + 1)` and below `2^w - 2^(g + 1)`, so the exact value is between the same
  /// two breakpoints as this one, and is neither of them. In a subnormal result, fewer numbers are
  /// breakpoints, and all of them are among these.
  pub(in crate::float) const fn unrounded(&self, precision: u32) -> Option<Unpacked> {
    if self.value.is_zero {
      return None;
    }
    let w = 64 * N - precision as usize - 1;
    let units = self.err - self.value.bound(0);
    let g = if units > 0 { units as usize } else { 0 };
    if g + 1 >= w || is_uniform(&self.value.mant, g + 1, w) {
      return None;
    }
    Some(self.top())
  }

  /// As [`unrounded`](Self::unrounded), for the last evaluation of a function: if it does not
  /// decide either, the value stands as it was computed. No operand is known that gets there.
  pub(in crate::float) const fn last(&self, precision: u32) -> Unpacked {
    match self.unrounded(precision) {
      Some(value) => value,
      None => {
        // A cutoff or an exact case that is missing ends here, and could still round well by luck.
        if cfg!(any(debug_assertions, test)) {
          panic!("the last evaluation does not decide the rounding");
        }
        self.top()
      }
    }
  }

  /// The top 128 bits of the value, or the 64 of one limb, with something below them.
  const fn top(&self) -> Unpacked {
    let high = self.value.mant[N - 1] as u128;
    let (significand, length) = if N == 1 {
      (high, 64)
    } else {
      (high << 64 | self.value.mant[N - 2] as u128, 128)
    };
    let exponent = (self.value.exp2 - length) as i32;
    number(self.value.neg, significand, exponent, true)
  }
}

/// The evaluations of the function `$name`, for operands past its special values and cutoffs.
///
/// `$at` evaluates it in a number of limbs, `at<F>` for one that reads the format. The first
/// evaluation has one limb for the formats of up to 32 bits, two for `f64` and `f80`, and three for
/// `f128`. Where it leaves the rounding open, `$exact` gives the result if that is a breakpoint,
/// which no evaluation tells; a function of one operand, which shows that at a glance, asks before,
/// and passes [`never`]. `$again` is what follows: `$small` limbs for the formats of 16 bits or
/// fewer, and for the others ten, but for `f32` two before them.
macro_rules! ladder {
  (
    $name:ident,
    $again:ident,
    $at:ident $(<$format:ident>)?,
    $exact:ident,
    $small:literal,
    ($($x:ident: $t:ty),+)
  ) => {
    const fn $name<F: Spec>($($x: $t),+) -> Unpacked {
      let first = if F::BITS <= 32 {
        $at::<$($format,)? 1>($($x),+).unrounded(F::PRECISION)
      } else if F::PRECISION <= 64 {
        $at::<$($format,)? 2>($($x),+).unrounded(F::PRECISION)
      } else {
        $at::<$($format,)? 3>($($x),+).unrounded(F::PRECISION)
      };
      if let Some(value) = first {
        return value;
      }
      match $exact::<F>($($x),+) {
        Some(value) => value,
        None => $again::<F>($($x),+),
      }
    }

    #[cold]
    #[inline(never)]
    const fn $again<F: Spec>($($x: $t),+) -> Unpacked {
      if F::BITS <= 16 {
        return $at::<$($format,)? $small>($($x),+).last(F::PRECISION);
      }
      if F::BITS == 32
        && let Some(value) = $at::<$($format,)? 2>($($x),+).unrounded(F::PRECISION)
      {
        return value;
      }
      $at::<$($format,)? 10>($($x),+).last(F::PRECISION)
    }
  };
}

/// The function `$name` of one operand: its special values by `$special`, its cutoffs by `$cutoff`,
/// its exact cases by `$exact`, and then the evaluations that [`ladder!`] gives it, of which one
/// limb decides every operand of the formats of 16 bits or fewer.
macro_rules! unary {
  (
    $name:ident,
    $ladder:ident,
    $again:ident,
    $special:ident,
    $cutoff:ident,
    $at:ident $(<$format:ident>)?,
    $exact:ident
  ) => {
    pub(in crate::float) const fn $name<F: Spec>(x: u128) -> Value {
      let x = $crate::float::round::unpack::<F>(x);
      if let Some(value) = $special(&x) {
        return value;
      }
      if let Some(value) = $cutoff::<F>(x) {
        return Value::Number(value);
      }
      if let Some(value) = $exact::<F>(x) {
        return Value::Number(value);
      }
      Value::Number($ladder::<F>(x))
    }

    $crate::float::maths::ladder::ladder!(
      $ladder,
      $again,
      $at $(<$format>)?,
      never,
      1,
      (x: Unpacked)
    );
  };
}

/// The cutoffs, or the exact cases, of a function that has none.
pub(super) const fn never<F: Spec>(_: Unpacked) -> Option<Unpacked> {
  None
}

pub(super) use ladder;
pub(super) use unary;
