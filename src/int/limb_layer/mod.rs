//! The layers for arrays of limbs, written once for every limb type.
//!
//! `limb_layer!` generates, in the module that invokes it, the lower layer for `[Limb; N]`, which
//! reads the array as an unsigned integer, or the upper layer, which reads it as two's complement.
//! `B` denotes the number of bits of a limb, `Limb::BITS`.
//!
//! The lower layer takes, as paths to functions, the three operations that it does not compute
//! from limbs alone:
//!
//! - `carrying_mul_add(a, b, carry, add)` returns `a * b + carry + add` as two limbs, the low one
//!   first. It is at most `2^(2B) - 1`, so it does not overflow.
//! - `div_rem_wide(high, low, divisor)` returns the quotient and the remainder of
//!   `high * 2^B + low` by `divisor`. It requires `high < divisor`, so that the quotient fits a
//!   limb, and fails on a zero divisor as native division does.
//! - `reciprocal(d)` returns `(2^(2B) - 1) / d - 2^B` for a `d` whose top bit is set: the factor by
//!   which the layer divides by `d` with products, after Möller and Granlund, "Improved division by
//!   invariant integers" (2011).
//!
//! Everything else uses the methods of the limb type. The upper layer takes the signed integer of
//! `B` bits and the module of the lower layer for the same limb type.
//!
//! `work_shells!` chooses the working space of the logarithms and the operations modulo a modulus
//! or a power of two.

mod conversion;
pub(crate) use conversion::{chunk_tree, output_rows};
mod monty;
pub(crate) use monty::monty_rows;
mod readers;
#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
pub(crate) use readers::input_tree;
pub(crate) use readers::{input_rows, stream_rows};

/// Stack-array counts handled by `try_region_arrays` and asserted by `with_region`.
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
pub(crate) const REGION_ARRAY_COUNTS: [usize; 15] =
  [1, 3, 4, 5, 6, 7, 8, 11, 12, 13, 15, 19, 27, 43, 75];

/// Returns whether `count` is zero or one of [`REGION_ARRAY_COUNTS`].
#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
pub(crate) const fn is_region_array_count(count: usize) -> bool {
  if count == 0 {
    return true;
  }
  let mut i = 0;
  while i < REGION_ARRAY_COUNTS.len() {
    if REGION_ARRAY_COUNTS[i] == count {
      return true;
    }
    i += 1;
  }
  false
}

/// Writes the shells of one operation of a layer that takes working space, in the module that
/// invokes it, so that every such operation has the same guards:
///
/// - `$shell`, a `const fn`, which declares its working space on the stack;
/// - `$at`, which takes it from the heap where its last parameter, a `Work`, allows that, the
///   arrays pass `WORK_STACK` and an allocation holds the need, and computes on the stack
///   otherwise;
/// - the module `$shell`, with the forms on the stack: `local` computes in a buffer of
///   `LOCAL_LIMBS`, and `on_arrays` in `K` arrays of the storage, each in a frame of its own; `on`
///   chooses between them, `bounded` takes the place of `on` where no such arrays are declared, and
///   `on_stack` chooses between these two, for both shells.
///
/// The invocation gives:
///
/// - `in`: the module of the lower layer, `self` for the lower layer itself;
/// - `entry`: the parameters of both shells, and the statements that return every result that
///   takes no working space and define, for the others, the variables that `body` names;
/// - `body`: those variables, the result, and the computation in `|work, t|`, at the thresholds
///   `t`;
/// - `need`: the limbs of `work` that the computation takes at the thresholds `|t|`;
/// - `bound`: a function that bounds `need` for a storage of `N` limbs at some thresholds;
/// - `arrays`: a function that counts the arrays of `N` limbs that hold `bound` at `THRESHOLDS`,
///   and after it the counts that it gives, the lowest one first, since stable Rust takes no
///   constant argument computed from `N`;
/// - `single`: the computation where neither the buffer nor `K` arrays hold the need, in no object
///   of more than two arrays of the storage, the size of the quotient and the remainder that a
///   division returns;
/// - `budget`, where `TABLE_BUDGET` limits the arrays: the count of the arrays that `single`
///   declares, which take the place of those that pass the budget;
/// - `table`, where `need` counts a table of powers: the variable with the capacity of the table in
///   limbs, zero for a table of one entry. `bounded` sets it to the largest that the buffer holds
///   beside the rest;
/// - `heap`, where the heap's form takes other variables: the statements that define them.
macro_rules! work_shells {
  (
    in $layer:tt;

    $(#[$shell_meta:meta])*
    const fn $shell:ident;

    $(#[$at_meta:meta])*
    fn $at:ident;

    $(place: $place:ident,)?
    entry<const $n:ident: usize>($($param:ident: $param_ty:ty),* $(,)?) { $($entry:tt)* }
    body($($arg:ident: $arg_ty:ty),* $(,)?) -> $ret:ty {
      |$work:ident, $body_t:ident| $body:expr
    }
    need: |$need_t:ident| $need:expr,
    bound: $bound:path,
    arrays: $arrays:path => $least:tt $(, $more:tt)*;
    single: $single:expr,
    $(budget: $plain:tt,)?
    $(table: $table:ident,)?
    $(heap: { $($on_heap:tt)* },)?
  ) => {
    $(#[$shell_meta])*
    pub(crate) const fn $shell<const $n: usize>($($param: $param_ty),*) -> Option<$ret> {
      $(let $place = Work::Stack;)?
      $($entry)*
      Some($shell::on_stack::<$n>(($($arg,)*)))
    }

    $(#[$at_meta])*
    pub(crate) fn $at<const $n: usize>($($param: $param_ty,)* place: Work) -> Option<$ret> {
      $(let $place = place;)?
      $($entry)*
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { $layer::spills($arrays($n), $n) } {
        const {
          assert!($bound($n, $layer::THRESHOLDS) <= $arrays($n).saturating_mul($n))
        };
        $($($on_heap)*)?
        let $need_t = $layer::THRESHOLDS;
        let need = $need;
        if $layer::fits_allocation(need, isize::MAX as usize) {
          return Some($layer::with_work(need, |$work| {
            let $body_t = $layer::THRESHOLDS;
            $body
          }));
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      Some($shell::on_stack::<$n>(($($arg,)*)))
    }

    /// The forms of the working space on the stack, which take the variables of the shells' body as
    /// one tuple.
    mod $shell {
      use super::*;

      /// The body in the local buffer alone, kept in its own frame so that short operands do not
      /// reserve full-width scratch.
      #[inline(never)]
      const fn local<const $n: usize>(
        ($($arg,)*): ($($arg_ty,)*),
        need: usize,
        $body_t: $layer::Thresholds,
      ) -> $ret {
        let mut buffer: [Limb; $layer::LOCAL_LIMBS] = [0; $layer::LOCAL_LIMBS];
        let ($work, _) = buffer.split_at_mut(need);
        $body
      }

      /// The body in `K` arrays of the storage, kept in its own frame so that short operands that
      /// take the local buffer never allocate `[[Limb; N]; K]`.
      #[cfg(not(target_pointer_width = "16"))]
      #[inline(never)]
      const fn on_arrays<const $n: usize, const K: usize>(
        ($($arg,)*): ($($arg_ty,)*),
        $body_t: $layer::Thresholds,
      ) -> $ret {
        let mut arrays: [[Limb; $n]; K] = [[0; $n]; K];
        let $work = arrays.as_flattened_mut();
        $body
      }

      /// The body in `K` arrays of the storage, or, in a storage whose arrays hold more than the
      /// local buffer, in that buffer for operands whose need it holds. `on_stack` checks that `K`
      /// arrays hold every need of the width.
      #[cfg(not(target_pointer_width = "16"))]
      pub(super) const fn on<const $n: usize, const K: usize>(
        ($($arg,)*): ($($arg_ty,)*),
      ) -> $ret {
        if const { K.saturating_mul($n) > $layer::LOCAL_LIMBS } {
          let $need_t = $layer::THRESHOLDS;
          let need = $need;
          if need <= $layer::LOCAL_LIMBS {
            return local::<$n>(($($arg,)*), need, $layer::THRESHOLDS);
          }
        }
        on_arrays::<$n, K>(($($arg,)*), $layer::THRESHOLDS)
      }

      /// The body where no `K` arrays of the storage are declared: in the local buffer at
      /// `THRESHOLDS` where it holds the need, then at `PLAIN`, each with the largest table of
      /// powers that fits beside the rest, and otherwise in single arrays of the storage, or in
      /// none.
      pub(super) const fn bounded<const $n: usize>(($($arg,)*): ($($arg_ty,)*)) -> $ret {
        $(
          // The buffer is worth its stack where the budget holds it, or where the arrays that take
          // its place are larger.
          if const { $layer::buffer_passes_budget($plain, $n) } {
            return $single;
          }
        )?
        // The capacity that the arrays give the table has no meaning in the buffer.
        $(let _ = $table;)?
        let mut plain = false;
        loop {
          let $need_t = if plain { $layer::PLAIN } else { $layer::THRESHOLDS };
          $(
            // Half a capacity holds half the entries, so the halves reach every size of a table.
            let $table = {
              let mut $table = 0;
              if $need <= $layer::LOCAL_LIMBS {
                $table = $layer::LOCAL_LIMBS;
                while $need > $layer::LOCAL_LIMBS {
                  $table /= 2;
                }
              }
              $table
            };
          )?
          let need = $need;
          if need <= $layer::LOCAL_LIMBS {
            return local::<$n>(($($arg,)*), need, $need_t);
          }
          if plain {
            return $single;
          }
          plain = true;
        }
      }

      /// The body on the stack, in the arrays or the local buffer that the forms declare.
      pub(super) const fn on_stack<const $n: usize>(args: ($($arg_ty,)*)) -> $ret {
        #[cfg(target_pointer_width = "16")]
        {
          bounded::<$n>(args)
        }
        #[cfg(not(target_pointer_width = "16"))]
        {
          // The one check of the working space: the arrays hold what any values of the width need.
          // It is made here, where the count of the arrays is chosen, since the compiler may
          // evaluate the constants of `on` for a count that the width never takes.
          const {
            assert!($bound($n, $layer::THRESHOLDS) <= $arrays($n).saturating_mul($n))
          };
          if const { !$layer::arrays_fit_object($arrays($n), $n) } {
            return bounded::<$n>(args);
          }
          $(
            if const { $layer::over_budget($arrays($n), $plain, $n) } {
              return bounded::<$n>(args);
            }
          )?
          $(
            if const { $arrays($n) == $more } {
              return on::<$n, $more>(args);
            }
          )*
          on::<$n, $least>(args)
        }
      }
    }
  };
  (
    in $layer:tt;

    $(#[$shell_meta:meta])*
    const fn $shell:ident;

    $(#[$at_meta:meta])*
    fn $at:ident;

    $(#[$into_meta:meta])*
    fn $into:ident;

    $(place: $place:ident,)?
    entry<const $n:ident: usize>($($param:ident: $param_ty:ty),* $(,)?) { $($entry:tt)* }
    write($($arg:ident: $arg_ty:ty),* $(,)?) {
      |$out:ident, $work:ident, $body_t:ident| $body:expr
    }
    need: |$need_t:ident| $need:expr,
    bound: $bound:path,
    arrays: $arrays:path => $least:tt $(, $more:tt)*;
    single: $single:expr,
    $(budget: $plain:tt,)?
    $(table: $table:ident,)?
    $(heap: { $($on_heap:tt)* },)?
  ) => {
    $(#[$shell_meta])*
    pub(crate) const fn $shell<const $n: usize>($($param: $param_ty),*) -> Option<[Limb; $n]> {
      $(let $place = Work::Stack;)?
      $($entry)*
      Some($shell::on_stack::<$n>(($($arg,)*)))
    }

    $(#[$at_meta])*
    pub(crate) fn $at<const $n: usize>($($param: $param_ty,)* place: Work) -> Option<[Limb; $n]> {
      $(let $place = place;)?
      $($entry)*
      Some($shell::from_into::<$n>(($($arg,)*), place))
    }

    $crate::int::limb_layer::work_shells! {
      in $layer;

      mod $shell;

      $(#[$into_meta])*
      fn $into;

      helpers: $into;

      write<const $n: usize>($($arg: $arg_ty),*) {
        |$out, $work, $body_t| $body
      }
      need: |$need_t| $need,
      bound: $bound,
      arrays: $arrays => $least $(, $more)*;
      single: $single,
      $(budget: $plain,)?
      $(table: $table,)?
      $(heap: { $($on_heap)* },)?
    }
  };
  (
    in $layer:tt;

    $(#[$mod_meta:meta])*
    mod $mod_name:ident;

    $(#[$into_meta:meta])*
    fn $into:ident;

    $(helpers: $helper_into:ident;)?

    write<const $n:ident: usize>($($arg:ident: $arg_ty:ty),* $(,)?) {
      |$out:ident, $work:ident, $body_t:ident| $body:expr
    }
    need: |$need_t:ident| $need:expr,
    bound: $bound:path,
    arrays: $arrays:path => $least:tt $(, $more:tt)*;
    single: $single:expr,
    $(budget: $plain:tt,)?
    $(table: $table:ident,)?
    $(heap: { $($on_heap:tt)* },)?
  ) => {
    $(#[$mod_meta])*
    $(#[$into_meta])*
    pub(crate) fn $into<const $n: usize>(
      $out: &mut [Limb; $n],
      ($($arg,)*): ($($arg_ty,)*),
      place: Work,
    ) {
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { $layer::spills($arrays($n), $n) } {
        const {
          assert!($bound($n, $layer::THRESHOLDS) <= $arrays($n).saturating_mul($n))
        };
        $($($on_heap)*)?
        let $need_t = $layer::THRESHOLDS;
        let need = $need;
        if $layer::fits_allocation(need, isize::MAX as usize) {
          $layer::with_work(need, |$work| {
            let $body_t = $layer::THRESHOLDS;
            $body
          });
          return;
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      $mod_name::on_stack_into::<$n>($out, ($($arg,)*));
    }

    /// The forms of the working space on the stack, which take the variables of the shells' body as
    /// one tuple and write into the caller's zeroed array.
    $(#[$mod_meta])*
    mod $mod_name {
      use super::*;

      /// The body in the local buffer alone, kept in its own frame so that short operands do not
      /// reserve full-width scratch.
      #[inline(never)]
      const fn local_into<const $n: usize>(
        $out: &mut [Limb; $n],
        ($($arg,)*): ($($arg_ty,)*),
        need: usize,
        $body_t: $layer::Thresholds,
      ) {
        let mut buffer: [Limb; $layer::LOCAL_LIMBS] = [0; $layer::LOCAL_LIMBS];
        let ($work, _) = buffer.split_at_mut(need);
        $body
      }

      /// The body in `K` arrays of the storage, kept in its own frame so that short operands that
      /// take the local buffer never allocate `[[Limb; N]; K]`.
      #[cfg(not(target_pointer_width = "16"))]
      #[inline(never)]
      const fn on_arrays_into<const $n: usize, const K: usize>(
        $out: &mut [Limb; $n],
        ($($arg,)*): ($($arg_ty,)*),
        $body_t: $layer::Thresholds,
      ) {
        let mut arrays: [[Limb; $n]; K] = [[0; $n]; K];
        let $work = arrays.as_flattened_mut();
        $body
      }

      /// The body in `K` arrays of the storage, or, in a storage whose arrays hold more than the
      /// local buffer, in that buffer for operands whose need it holds. `on_stack_into` checks that
      /// `K` arrays hold every need of the width.
      #[cfg(not(target_pointer_width = "16"))]
      pub(super) const fn on_into<const $n: usize, const K: usize>(
        $out: &mut [Limb; $n],
        ($($arg,)*): ($($arg_ty,)*),
      ) {
        if const { K.saturating_mul($n) > $layer::LOCAL_LIMBS } {
          let $need_t = $layer::THRESHOLDS;
          let need = $need;
          if need <= $layer::LOCAL_LIMBS {
            local_into::<$n>($out, ($($arg,)*), need, $layer::THRESHOLDS);
            return;
          }
        }
        on_arrays_into::<$n, K>($out, ($($arg,)*), $layer::THRESHOLDS);
      }

      /// The body where no `K` arrays of the storage are declared: in the local buffer at
      /// `THRESHOLDS` where it holds the need, then at `PLAIN`, each with the largest table of
      /// powers that fits beside the rest, and otherwise in single arrays of the storage, or in
      /// none.
      pub(super) const fn bounded_into<const $n: usize>(
        $out: &mut [Limb; $n],
        ($($arg,)*): ($($arg_ty,)*),
      ) {
        $(
          if const { $layer::buffer_passes_budget($plain, $n) } {
            *$out = $single;
            return;
          }
        )?
        $(let _ = $table;)?
        let mut plain = false;
        loop {
          let $need_t = if plain { $layer::PLAIN } else { $layer::THRESHOLDS };
          $(
            let $table = {
              let mut $table = 0;
              if $need <= $layer::LOCAL_LIMBS {
                $table = $layer::LOCAL_LIMBS;
                while $need > $layer::LOCAL_LIMBS {
                  $table /= 2;
                }
              }
              $table
            };
          )?
          let need = $need;
          if need <= $layer::LOCAL_LIMBS {
            local_into::<$n>($out, ($($arg,)*), need, $need_t);
            return;
          }
          if plain {
            *$out = $single;
            return;
          }
          plain = true;
        }
      }

      /// The body on the stack, writing into the caller's zeroed array.
      pub(super) const fn on_stack_into<const $n: usize>(
        $out: &mut [Limb; $n],
        args: ($($arg_ty,)*),
      ) {
        #[cfg(target_pointer_width = "16")]
        {
          bounded_into::<$n>($out, args);
        }
        #[cfg(not(target_pointer_width = "16"))]
        {
          const {
            assert!($bound($n, $layer::THRESHOLDS) <= $arrays($n).saturating_mul($n))
          };
          if const { !$layer::arrays_fit_object($arrays($n), $n) } {
            bounded_into::<$n>($out, args);
            return;
          }
          $(
            if const { $layer::over_budget($arrays($n), $plain, $n) } {
              bounded_into::<$n>($out, args);
              return;
            }
          )?
          $(
            if const { $arrays($n) == $more } {
              on_into::<$n, $more>($out, args);
              return;
            }
          )*
          on_into::<$n, $least>($out, args);
        }
      }

      $crate::int::limb_layer::work_shells!(@helpers [$($helper_into)?] $n ($($arg_ty,)*));
    }
  };
  (@helpers [] $n:ident ($($arg_ty:ty,)*)) => {};
  (@helpers [$helper_into:ident] $n:ident ($($arg_ty:ty,)*)) => {
    /// The body on the stack, returning a fresh array.
    pub(super) const fn on_stack<const $n: usize>(args: ($($arg_ty,)*)) -> [Limb; $n] {
      let mut out = [0; $n];
      on_stack_into::<$n>(&mut out, args);
      out
    }

    /// The body with working space placed according to `place`, returning a fresh array.
    #[inline(never)]
    pub(super) fn from_into<const $n: usize>(
      args: ($($arg_ty,)*),
      place: Work,
    ) -> [Limb; $n] {
      let mut out = [0; $n];
      $helper_into::<$n>(&mut out, args, place);
      out
    }

    #[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
    pub(super) const fn bounded<const $n: usize>(args: ($($arg_ty,)*)) -> [Limb; $n] {
      let mut out = [0; $n];
      bounded_into::<$n>(&mut out, args);
      out
    }
  };
}

/// The two signs share the destination kernels. Keep const callers and
/// the storage trait on the same preflight, including the logical minimum.
macro_rules! division_rows {
  ($u:ident, $signed:literal) => {
    #[inline]
    pub(crate) const fn quotient_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
    ) -> Result<[Limb; N], DivError> {
      match $u::division_part::<N, $signed, false>(lhs, rhs, bits, mode) {
        Ok((q, _)) => Ok(q),
        Err(e) => Err(e),
      }
    }

    #[inline]
    pub(crate) const fn remainder_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
    ) -> Result<[Limb; N], DivError> {
      match $u::division_part::<N, $signed, true>(lhs, rhs, bits, mode) {
        Ok((r, _)) => Ok(r),
        Err(e) => Err(e),
      }
    }

    #[inline]
    pub(crate) const fn exact_division_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Result<Option<[Limb; N]>, DivError> {
      match $u::division_part::<N, $signed, false>(lhs, rhs, bits, DivMode::Truncate) {
        Ok((q, flags)) => Ok(if flags.exact { Some(q) } else { None }),
        Err(e) => Err(e),
      }
    }

    pub(crate) const fn next_multiple_of_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      $u::next_multiple_of_bits_for::<N, $signed>(lhs, rhs, bits)
    }

    #[inline]
    #[track_caller]
    pub(crate) const fn multiple_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      checked: bool,
    ) -> Option<[Limb; N]> {
      $crate::int::accept_multiple(next_multiple_of_bits(lhs, rhs, bits), checked)
    }

    // The layer oracles compare the two results and native overflow flags
    // together, including the defined wrapped quotient for MIN / -1.
    #[cfg(test)]
    const fn test_division_pair<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      match $u::division_pair::<N, $signed>(lhs, rhs, bits, mode) {
        Ok((q, r, _)) => Some((q, r, false)),
        Err(DivError::Zero) => None,
        Err(DivError::Overflow) => Some((*lhs, [0; N], true)),
      }
    }

    #[cfg(test)]
    pub(crate) const fn div_rem_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      test_division_pair(lhs, rhs, bits, DivMode::Truncate)
    }

    #[cfg(test)]
    pub(crate) const fn div_rem_euclid_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      test_division_pair(lhs, rhs, bits, DivMode::Euclid)
    }

    #[cfg(test)]
    const fn test_rounded_quotient<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: RoundingMode,
    ) -> Option<([Limb; N], bool)> {
      match quotient_bits(lhs, rhs, bits, DivMode::Round(mode)) {
        Ok(q) => Some((q, false)),
        Err(DivError::Zero) => None,
        Err(DivError::Overflow) => Some((*lhs, true)),
      }
    }

    #[cfg(test)]
    pub(crate) const fn div_floor_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      test_rounded_quotient(lhs, rhs, bits, RoundingMode::Floor)
    }

    #[cfg(test)]
    pub(crate) const fn div_ceil_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      test_rounded_quotient(lhs, rhs, bits, RoundingMode::Ceiling)
    }

    pub(crate) const fn checked_div_exact_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      match exact_division_bits(lhs, rhs, bits) {
        Ok(q) => q,
        Err(_) => None,
      }
    }
  };
}

/// Generates the lower layer (`unsigned`) or the upper layer (`signed`) for arrays of one limb
/// type in the module that invokes it, as the module documentation describes.
macro_rules! limb_layer {
  (
    unsigned limb: $limb:ident,
    carrying_mul_add: $carrying_mul_add:path,
    div_rem_wide: $div_rem_wide:path,
    reciprocal: $reciprocal:path
  ) => {
    use ::core::{cmp::Ordering, num::ParseIntError};

    use $crate::{
      FromFloatError,
      int::{
        DivError, DivFlags, DivKind, DivMode, DivOperand, DivPlan,
        float::{self, FloatFormat, Leading, Rounded},
        order, parse_errors, slice,
      },
      layout::Work,
      rounding::{self, RoundingMode},
    };

    /// The type of a limb: an unsigned integer of `B` bits.
    type Limb = $limb;

    $crate::int::limb_layer::output_rows!();
    $crate::int::limb_layer::input_rows!();
    $crate::int::limb_layer::monty_rows!();

    /// The exponent of `TEN_POW`: one limb operation scales by at most this many decimal digits.
    const MAX_STEP: u32 = Limb::MAX.ilog10();

    /// `10^MAX_STEP`, the largest power of ten in a limb.
    const TEN_POW: Limb = Limb::pow(10, MAX_STEP);

    /// The most decimal digits that one limb adds to a value: `2^B` is not a power of ten, so it is
    /// below `10^(MAX_STEP + 1)`.
    pub(crate) const DIGITS_PER_LIMB: usize = MAX_STEP as usize + 1;

    /// The powers of ten that a limb holds, as `div_rem_limb_by` takes a divisor: at index `k - 1`,
    /// for each `k` from 1 to `MAX_STEP`, `10^k` shifted left until its top bit is set, the shift,
    /// and the reciprocal of the shifted power. A division by one of them computes no reciprocal.
    const POW10_RECIPROCALS: [(Limb, u32, Limb); MAX_STEP as usize] = {
      let mut table = [(0, 0, 0); MAX_STEP as usize];
      let mut k = 0;
      while k < MAX_STEP {
        let power = Limb::pow(10, k + 1);
        let shift = power.leading_zeros();
        let d = power << shift;
        table[k as usize] = (d, shift, $reciprocal(d));
        k += 1;
      }
      table
    };

    /// The lengths, in limbs, from which each kernel takes its faster form: starting values for
    /// the benchmarks to tune. The tests pass smaller ones, so that every level of every recursion
    /// runs on operands of a few limbs.
    #[derive(Clone, Copy)]
    pub(crate) struct Thresholds {
      pub(crate) karatsuba: usize,
      pub(crate) square_karatsuba: usize,
      pub(crate) low_product: usize,
      pub(crate) toom4: usize,
      pub(crate) square_toom4: usize,
      pub(crate) toom3: usize,
      pub(crate) square_toom3: usize,
      pub(crate) division_halves: usize,
      pub(crate) hensel_halves: usize,
      /// Value length from which decimal and multi-limb bases use binary powering,
      /// subject to the fixed-width cutoff for non-decimal bases.
      pub(crate) log_power: usize,
      /// The modulus's length, in limbs, from which a Montgomery power reduces by the whole
      /// inverse of the modulus rather than by rows of one limb.
      pub(crate) whole_inverse: usize,
      /// Operand length, in limbs, from which `gcd` reduces prefixes by recursive half-GCD steps.
      pub(crate) gcd_long: usize,
      /// Operand length, in limbs, from which `extended_gcd` and `inv_mod` reduce prefixes and
      /// cosequences by recursive half-GCD steps.
      pub(crate) gcdext_long: usize,
      /// Prefix length, in limbs, from which `hgcd` splits recursively rather than looping on
      /// 128-bit prefix steps.
      pub(crate) hgcd: usize,
      /// Matrix entry length, in limbs, from which `2x2` cofactor matrix products use Strassen's
      /// seven-product schedule.
      pub(crate) matrix_strassen: usize,
    }

    /// The thresholds of this limb type: a limb of 128 bits costs four products of 64-bit limbs,
    /// so it takes half the limbs, the same bits, and a narrower limb the same limbs as one of 64
    /// bits.
    ///
    /// `gcd_long` and `gcdext_long` do not scale like the others. A batch of Lehmer's steps takes
    /// about 64 bits off the values whatever the limb is, for one pass of products over them: one
    /// limb of 64 bits, but eight of 8. The matrix products of a half-GCD step cost what the count
    /// of limbs makes them, so the narrower the limb is, the longer are the values from which the
    /// step is the cheaper one. By the count of the products these have 1160 limbs of 32 bits in
    /// `gcd`, and 768 in `extended_gcd` and `inv_mod`, whose cosequence the step takes along. In
    /// limbs of 8 and 16 bits the step is not cheaper below 65536 bits, and `usize::MAX` compiles
    /// it for none of their storages.
    pub(crate) const THRESHOLDS: Thresholds = if Limb::BITS == 128 {
      Thresholds {
        karatsuba: 16,
        square_karatsuba: 22,
        low_product: 21,
        toom4: 139,
        square_toom4: 194,
        toom3: 48,
        square_toom3: 70,
        division_halves: 32,
        hensel_halves: 90,
        log_power: 16,
        whole_inverse: 47,
        gcd_long: 329,
        gcdext_long: 283,
        hgcd: 74,
        matrix_strassen: 10,
      }
    } else {
      Thresholds {
        karatsuba: 32,
        square_karatsuba: 43,
        low_product: 41,
        toom4: 277,
        square_toom4: 388,
        toom3: 96,
        square_toom3: 139,
        division_halves: 64,
        hensel_halves: 180,
        log_power: 32,
        whole_inverse: 94,
        gcd_long: match Limb::BITS {
          64 => 658,
          32 => 1160,
          _ => usize::MAX,
        },
        gcdext_long: match Limb::BITS {
          64 => 566,
          32 => 768,
          _ => usize::MAX,
        },
        hgcd: 148,
        matrix_strassen: 19,
      }
    };

    /// Thresholds that keep every kernel on its basecase path without recursion scratch.
    pub(crate) const PLAIN: Thresholds = Thresholds {
      karatsuba: usize::MAX,
      square_karatsuba: usize::MAX,
      low_product: usize::MAX,
      toom4: usize::MAX,
      square_toom4: usize::MAX,
      toom3: usize::MAX,
      square_toom3: usize::MAX,
      division_halves: usize::MAX,
      hensel_halves: usize::MAX,
      log_power: usize::MAX,
      whole_inverse: usize::MAX,
      gcd_long: usize::MAX,
      gcdext_long: usize::MAX,
      hgcd: usize::MAX,
      matrix_strassen: usize::MAX,
    };

    // `checked_lcm_bound` rests on this order: below `karatsuba` it leaves no room for the halves.
    const _: () = assert!(
      THRESHOLDS.karatsuba <= THRESHOLDS.division_halves.saturating_mul(2)
        && PLAIN.karatsuba <= PLAIN.division_halves.saturating_mul(2)
    );

    /// Returns `true` if `k` contiguous arrays of `n` limbs fit in one target object
    /// (`k * n * LIMB_BYTES <= isize::MAX as usize`).
    #[cfg(not(target_pointer_width = "16"))]
    pub(crate) const fn arrays_fit_object(k: usize, n: usize) -> bool {
      match k.checked_mul(n) {
        Some(limbs) => match limbs.checked_mul(LIMB_BYTES) {
          Some(bytes) => bytes <= isize::MAX as usize,
          None => false,
        },
        None => false,
      }
    }

    /// One.
    pub(crate) const fn one<const N: usize>() -> [Limb; N] {
      let mut one = [0; N];
      one[0] = 1;
      one
    }

    /// Returns `true` if `lhs` and `rhs` are equal.
    pub(crate) const fn eq<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> bool {
      let mut i = 0;
      while i < N {
        if lhs[i] != rhs[i] {
          return false;
        }
        i += 1;
      }
      true
    }

    #[inline]
    pub(crate) const fn is_zero<const N: usize>(value: &[Limb; N]) -> bool {
      let limbs: &[Limb] = value;
      let len = limbs.len();
      if len == 0 {
        return true;
      }
      if limbs[0] != 0 {
        return false;
      }
      let mut i = 0;
      if const { N >= 16 } {
        while i + 8 <= len {
          if (limbs[i]
            | limbs[i + 1]
            | limbs[i + 2]
            | limbs[i + 3]
            | limbs[i + 4]
            | limbs[i + 5]
            | limbs[i + 6]
            | limbs[i + 7])
            != 0
          {
            return false;
          }
          i += 8;
        }
      }
      while i < len {
        if limbs[i] != 0 {
          return false;
        }
        i += 1;
      }
      true
    }

    #[inline]
    pub(crate) const fn is_positive<const N: usize>(value: &[Limb; N]) -> bool {
      !is_zero(value)
    }

    /// Returns `true` if `value` is one, which no limbs hold.
    #[inline]
    pub(crate) const fn is_one<const N: usize>(value: &[Limb; N]) -> bool {
      N > 0 && value[0] == 1 && slice_significant(value) == 1
    }

    /// Compares the unsigned integers formed by the limbs below index `top`. Requires `top <= N`.
    pub(crate) const fn cmp_below<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      top: usize,
    ) -> Ordering {
      let mut i = top;
      while i > 0 {
        i -= 1;
        if lhs[i] != rhs[i] {
          return if lhs[i] < rhs[i] {
            Ordering::Less
          } else {
            Ordering::Greater
          };
        }
      }
      Ordering::Equal
    }

    /// Compares `lhs` and `rhs` from the most significant limb down.
    #[inline]
    pub(crate) const fn cmp<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> Ordering {
      cmp_below(lhs, rhs, N)
    }

    #[inline]
    pub(crate) const fn le<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> bool {
      !matches!(cmp(lhs, rhs), Ordering::Greater)
    }

    /// The bits above the width are copies of the sign bit or zero. The width can be zero
    /// even in a nonempty storage.
    #[inline]
    pub(crate) const fn extend_assign<const N: usize>(
      out: &mut [Limb; N], bits: u32, signed: bool,
    ) {
      let mut i = (bits / Limb::BITS) as usize;
      if i < N {
        let fill = if signed && bit(out, bits.wrapping_sub(1), bits) { Limb::MAX } else { 0 };
        if !bits.is_multiple_of(Limb::BITS) {
          let mask: Limb = (1 << (bits % Limb::BITS)) - 1;
          out[i] = (out[i] & mask) | (fill & !mask);
          i += 1;
        }
        while i < N {
          out[i] = fill;
          i += 1;
        }
      }
    }

    /// The bound of `bits` bits, starting from the repeated fill word and adjusting only the
    /// partial or sign limb and any spare limbs.
    #[inline]
    pub(crate) const fn bound_of_bits<const N: usize>(
      bits: u32,
      signed: bool,
      max: bool,
    ) -> [Limb; N] {
      let low = if signed { bits.saturating_sub(1) } else { bits };
      let mut out = [if max && low != 0 { Limb::MAX } else { 0 }; N];
      if max && low != 0 {
        extend_assign(&mut out, low, false);
      } else if !max && signed && bits != 0 {
        set_bit_assign(&mut out, bits - 1, true, bits, true);
      }
      out
    }

    /// The maximum has ones below the sign bit (or below the width). The signed minimum
    /// has exactly the complementary bits, except at width zero.
    #[inline]
    pub(crate) const fn bound_into<const N: usize>(
      out: &mut [Limb; N], bits: u32, signed: bool, max: bool,
    ) {
      let low = if signed { bits.saturating_sub(1) } else { bits };
      let pivot = (low / Limb::BITS) as usize;
      let fill = if max { Limb::MAX } else { 0 };
      let high = if signed && !max && bits != 0 { Limb::MAX } else { 0 };
      let mut i = 0;
      while i < pivot {
        out[i] = fill;
        i += 1;
      }
      if i < N {
        let mask: Limb = (1 << (low % Limb::BITS)) - 1;
        out[i] = (fill & mask) | (high & !mask);
        i += 1;
        while i < N {
          out[i] = high;
          i += 1;
        }
      }
    }

    #[inline]
    const fn add_sub_word<const SUB: bool>(a: Limb, b: Limb, carry: bool) -> (Limb, bool) {
      let (part, first) = if SUB { a.overflowing_sub(b) } else { a.overflowing_add(b) };
      let (word, second) = if SUB {
        part.overflowing_sub(carry as Limb)
      } else {
        part.overflowing_add(carry as Limb)
      };
      (word, first || second)
    }

    /// Write the low `len` words and return their carry or borrow. On long u64 arrays
    /// each u128 step passes one flag to the next pair. Keep the short fixed loops
    /// and targets without a native 64-bit word on single limbs.
    #[inline]
    const fn add_sub_low<const N: usize, const SUB: bool>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N], len: usize, mut carry: bool,
    ) -> bool {
      debug_assert!(len <= N);
      let mut i = 0;
      if const { usize::BITS == 64 && Limb::BITS == 64 && N >= 16 } {
        while i + 1 < len {
          let a = lhs[i] as u128 | ((lhs[i + 1] as u128) << 64);
          let b = rhs[i] as u128 | ((rhs[i + 1] as u128) << 64);
          let (pair, first) = if SUB { a.overflowing_sub(b) } else { a.overflowing_add(b) };
          let (pair, second) = if SUB {
            pair.overflowing_sub(carry as u128)
          } else {
            pair.overflowing_add(carry as u128)
          };
          out[i] = pair as Limb;
          out[i + 1] = (pair >> 64) as Limb;
          carry = first | second;
          i += 2;
        }
      }
      while i < len {
        (out[i], carry) = add_sub_word::<SUB>(lhs[i], rhs[i], carry);
        i += 1;
      }
      carry
    }

    /// For a range check the high end usually decides the carry without a low-to-high
    /// pass. Subtraction borrows iff `a < b`. Addition carries iff `a > !b` over the same
    /// number of limbs. Equality at every position passes neither flag.
    #[inline]
    const fn carry_into<const N: usize, const SUB: bool>(
      lhs: &[Limb; N], rhs: &[Limb; N], mut top: usize,
    ) -> bool {
      while top > 0 {
        top -= 1;
        let a = lhs[top];
        let b = if SUB { rhs[top] } else { !rhs[top] };
        if a != b {
          return if SUB { a < b } else { a > b };
        }
      }
      false
    }

    /// The borrow out of `0 - value` is set exactly when `!value + 1` has no carry out.
    /// A short fixed chain avoids a search. On longer arrays the first nonzero limb
    /// settles the borrow and the remaining limbs can be complemented independently.
    #[inline]
    const fn negate_into<const N: usize>(
      out: &mut [Limb; N], value: &[Limb; N],
    ) -> bool {
      let mut i = 0;
      if const { N <= (1024 / Limb::BITS) as usize } {
        let mut carry = true;
        while i < N {
          (out[i], carry) = (!value[i]).overflowing_add(carry as Limb);
          i += 1;
        }
        return !carry;
      }
      while i < N && value[i] == 0 {
        out[i] = 0;
        i += 1;
      }
      if i == N {
        return false;
      }
      out[i] = value[i].wrapping_neg();
      i += 1;
      while i < N {
        out[i] = !value[i];
        i += 1;
      }
      true
    }

    /// Overflow at full storage width, or failure to extend from the logical width.
    /// A missing left operand denotes negation, with no incoming borrow.
    /// For signed operands an incoming carry cannot overflow a sum of unlike signs,
    /// nor can an incoming borrow overflow a difference of like signs.
    #[inline]
    pub(crate) const fn add_sub_bits_into<const N: usize, const SUB: bool, const SIGNED: bool>(
      out: &mut [Limb; N], lhs: Option<&[Limb; N]>, rhs: &[Limb; N], carry: bool, bits: u32,
    ) -> bool {
      let flag = match lhs {
        Some(a) => add_sub_low::<N, SUB>(out, a, rhs, N, carry),
        None => {
          debug_assert!(SUB && !carry);
          negate_into(out, rhs)
        }
      };
      let overflow = if SIGNED {
        if bits == 0 {
          carry
        } else {
          let a = match lhs { Some(x) => limbs_fill(x, true), None => 0 };
          ((a != limbs_fill(rhs, true)) == SUB && a != limbs_fill(out, true))
            || !limbs_fit_bits(out, bits, true)
        }
      } else {
        flag || !fits_bits(out, bits)
      };
      extend_assign(out, bits, SIGNED);
      overflow
    }

    /// A sum or difference, optionally just its range check. The low limbs and
    /// the carry into the top limb suffice for both. With a signed left operand,
    /// flipping its sign bit biases the signed range to the unsigned one. With a
    /// signed right operand its unsigned pattern is one modulus too large if negative,
    /// so a carry (borrow for subtraction) then means the result fits.
    #[inline]
    const fn add_sub_order<const N: usize, const SUB: bool, const SIGNED: bool>(
      mut out: Option<&mut [Limb; N]>, lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
      rhs_signed: bool,
    ) -> Ordering {
      if bits == 0 {
        if let Some(out) = out {
          clear(out);
        }
        return Ordering::Equal;
      }
      let top = ((bits - 1) / Limb::BITS) as usize;
      let sign: Limb = 1 << ((bits - 1) % Limb::BITS);
      let mask = sign | (sign - 1);
      let bias = if SIGNED { sign } else { 0 };
      let crossed = match out {
        Some(ref mut dst) => {
          let carry = add_sub_low::<N, SUB>(dst, lhs, rhs, top, false);
          let (word, flag) = add_sub_word::<SUB>((lhs[top] & mask) ^ bias, rhs[top] & mask, carry);
          dst[top] = word ^ bias;
          extend_assign(dst, bits, SIGNED);
          flag || word > mask
        }
        None => {
          let a = (lhs[top] & mask) ^ bias;
          let b = rhs[top] & mask;
          let (word0, flag0) = add_sub_word::<SUB>(a, b, false);
          let crossed0 = flag0 || word0 > mask;
          let (word1, flag1) = add_sub_word::<SUB>(a, b, true);
          let crossed1 = flag1 || word1 > mask;
          if crossed0 == crossed1 {
            crossed0
          } else if carry_into::<N, SUB>(lhs, rhs, top) {
            crossed1
          } else {
            crossed0
          }
        }
      };
      let negative = rhs_signed && rhs[top] & sign != 0;
      if crossed == negative {
        Ordering::Equal
      } else if SUB != negative {
        Ordering::Less
      } else {
        Ordering::Greater
      }
    }

    #[inline]
    pub(crate) const fn mixed_into<const N: usize, const SUB: bool, const SIGNED: bool>(
      out: Option<&mut [Limb; N]>, lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) -> Ordering {
      add_sub_order::<N, SUB, SIGNED>(out, lhs, rhs, bits, !SIGNED)
    }

    /// Returns `true` if `lhs + rhs` (or `lhs - rhs` when `SUB`) fits in `bits` bits, with the
    /// same predicate as the overflow flag of `add_sub_bits_into` for zero carry/borrow.
    #[inline]
    pub(crate) const fn add_sub_fits<const N: usize, const SUB: bool, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> bool {
      add_sub_order::<N, SUB, SIGNED>(None, lhs, rhs, bits, SIGNED).is_eq()
    }

    /// Returns `true` if `-value` fits in `bits` bits, with the same predicate as the overflow
    /// flag of `add_sub_bits_into` for negation.
    #[inline]
    pub(crate) const fn neg_fits<const N: usize, const SIGNED: bool>(
      value: &[Limb; N],
      bits: u32,
    ) -> bool {
      if !SIGNED {
        is_zero(value)
      } else if bits == 0 || limbs_fill(value, true) == 0 {
        true
      } else {
        let top = ((bits - 1) / Limb::BITS) as usize;
        let sign: Limb = 1 << ((bits - 1) % Limb::BITS);
        let mask = sign | (sign - 1);
        if (value[top] & mask) != sign {
          return true;
        }
        zero_limbs(value.split_at(top).0) != top
      }
    }

    /// Writes `lhs + rhs` (or `lhs - rhs` when `SUB`) over all `N` limbs without checking overflow
    /// or extending padding bits; requires the caller to have verified that the result fits in
    /// `bits` bits.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn add_sub_fit_into<const N: usize, const SUB: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) {
      let _ = add_sub_low::<N, SUB>(out, lhs, rhs, N, false);
    }

    /// Writes `-value` over all `N` limbs without checking overflow or extending padding bits;
    /// requires the caller to have verified that `-value` fits in `bits` bits.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn neg_fit_into<const N: usize>(out: &mut [Limb; N], value: &[Limb; N]) {
      let _ = negate_into(out, value);
    }

    /// Allocates `lhs + rhs` (or `lhs - rhs` when `SUB`) directly into a `Box<[Limb; N]>` without
    /// pre-zeroing the buffer; requires the caller to have verified that the result fits in `bits`
    /// bits.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    pub(crate) fn boxed_add_sub_fit<const N: usize, const SUB: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> $crate::std::boxed::Box<[Limb; N]> {
      if const { usize::BITS == 64 && Limb::BITS == 64 && N >= 16 } {
        let mut limbs = $crate::std::vec::Vec::with_capacity(N);
        let mut carry = false;
        let mut i = 0;
        while i + 4 <= N {
          let a0 = lhs[i] as u128 | ((lhs[i + 1] as u128) << 64);
          let b0 = rhs[i] as u128 | ((rhs[i + 1] as u128) << 64);
          let (p0, f0) = if SUB {
            a0.overflowing_sub(b0)
          } else {
            a0.overflowing_add(b0)
          };
          let (p0, s0) = if SUB {
            p0.overflowing_sub(carry as u128)
          } else {
            p0.overflowing_add(carry as u128)
          };
          carry = f0 | s0;
          let a1 = lhs[i + 2] as u128 | ((lhs[i + 3] as u128) << 64);
          let b1 = rhs[i + 2] as u128 | ((rhs[i + 3] as u128) << 64);
          let (p1, f1) = if SUB {
            a1.overflowing_sub(b1)
          } else {
            a1.overflowing_add(b1)
          };
          let (p1, s1) = if SUB {
            p1.overflowing_sub(carry as u128)
          } else {
            p1.overflowing_add(carry as u128)
          };
          carry = f1 | s1;
          limbs.extend_from_slice(&[
            p0 as Limb,
            (p0 >> 64) as Limb,
            p1 as Limb,
            (p1 >> 64) as Limb,
          ]);
          i += 4;
        }
        while i < N {
          let (word, next) = add_sub_word::<SUB>(lhs[i], rhs[i], carry);
          limbs.push(word);
          carry = next;
          i += 1;
        }
        match limbs.into_boxed_slice().try_into() {
          Ok(value) => value,
          Err(_) => panic!("a slice of limbs does not have the length of its array"),
        }
      } else {
        let mut carry = false;
        match lhs
          .iter()
          .zip(rhs.iter())
          .map(move |(&x, &y)| {
            let (word, next) = add_sub_word::<SUB>(x, y, carry);
            carry = next;
            word
          })
          .collect::<$crate::std::boxed::Box<[Limb]>>()
          .try_into()
        {
          Ok(value) => value,
          Err(_) => panic!("a slice of limbs does not have the length of its array"),
        }
      }
    }

    /// Allocates `-value` directly into a `Box<[Limb; N]>` without pre-zeroing the nonzero tail;
    /// requires the caller to have verified that `-value` fits in `bits` bits.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    pub(crate) fn boxed_neg_fit<const N: usize>(
      value: &[Limb; N],
    ) -> $crate::std::boxed::Box<[Limb; N]> {
      let mut i = 0;
      while i < N && value[i] == 0 {
        i += 1;
      }
      if i == N {
        return match $crate::std::vec![0; N].into_boxed_slice().try_into() {
          Ok(value) => value,
          Err(_) => panic!("a slice of limbs does not have the length of its array"),
        };
      }
      let mut limbs = $crate::std::vec::Vec::with_capacity(N);
      limbs.resize(i, 0);
      limbs.push(value[i].wrapping_neg());
      limbs.extend(value[i + 1..].iter().map(|&x| !x));
      match limbs.into_boxed_slice().try_into() {
        Ok(value) => value,
        Err(_) => panic!("a slice of limbs does not have the length of its array"),
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    const BOX_INLINE_BYTES: usize = if $crate::WORK_STACK < 512 {
      $crate::WORK_STACK
    } else {
      512
    };

    const LINEAR_INLINE_BYTES: usize = if $crate::WORK_STACK < 64 {
      $crate::WORK_STACK
    } else {
      64
    };

    /// Adds or subtracts `other` into `acc` in place over all `N` limbs, pairing 64-bit limbs into
    /// `u128` on 64-bit targets. When `RSUB` is true (`SUB` must also be true), computes
    /// `other - acc` into `acc`.
    #[inline]
    const fn add_sub_low_assign<const N: usize, const SUB: bool, const RSUB: bool>(
      acc: &mut [Limb; N],
      other: &[Limb; N],
    ) -> bool {
      debug_assert!(!RSUB || SUB);
      let mut carry = false;
      let mut i = 0;
      if const { usize::BITS == 64 && Limb::BITS == 64 && N >= 16 } {
        while i + 1 < N {
          let x = acc[i] as u128 | ((acc[i + 1] as u128) << 64);
          let y = other[i] as u128 | ((other[i + 1] as u128) << 64);
          let (a, b) = if RSUB { (y, x) } else { (x, y) };
          let (pair, first) = if SUB {
            a.overflowing_sub(b)
          } else {
            a.overflowing_add(b)
          };
          let (pair, second) = if SUB {
            pair.overflowing_sub(carry as u128)
          } else {
            pair.overflowing_add(carry as u128)
          };
          acc[i] = pair as Limb;
          acc[i + 1] = (pair >> 64) as Limb;
          carry = first | second;
          i += 2;
        }
      }
      while i < N {
        let (a, b) = if RSUB { (other[i], acc[i]) } else { (acc[i], other[i]) };
        let (word, next) = add_sub_word::<SUB>(a, b, carry);
        acc[i] = word;
        carry = next;
        i += 1;
      }
      carry
    }

    /// Computes `acc + other`, `acc - other` (`SUB && !RSUB`), or `other - acc` (`SUB && RSUB`) in
    /// place, forwarding overflow before any destructive write so a panic leaves `acc` unchanged.
    #[inline]
    #[track_caller]
    pub(crate) fn forward_add_sub_assign<
      const N: usize,
      const SUB: bool,
      const RSUB: bool,
      const SIGNED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      bits: u32,
    ) {
      if const { N.saturating_mul(LIMB_BYTES) <= LINEAR_INLINE_BYTES } {
        let mut out = [0; N];
        let (lhs, rhs) = if RSUB { (other, &*acc) } else { (&*acc, other) };
        let overflow = add_sub_bits_into::<N, SUB, SIGNED>(&mut out, Some(lhs), rhs, false, bits);
        if overflow {
          if SUB {
            $crate::integer::arithmetic::overflow::forward_sub();
          } else {
            $crate::integer::arithmetic::overflow::forward_add();
          }
        }
        *acc = out;
        return;
      }
      let fits = if RSUB {
        add_sub_fits::<N, SUB, SIGNED>(other, acc, bits)
      } else {
        add_sub_fits::<N, SUB, SIGNED>(acc, other, bits)
      };
      if !fits {
        if SUB {
          $crate::integer::arithmetic::overflow::forward_sub();
        } else {
          $crate::integer::arithmetic::overflow::forward_add();
        }
      }
      let _ = add_sub_low_assign::<N, SUB, RSUB>(acc, other);
      if !fits {
        extend_assign(acc, bits, SIGNED);
      }
    }

    /// Wrapping `acc + other`, `acc - other`, or `other - acc` in place.
    #[inline]
    pub(crate) const fn wrapping_add_sub_assign<
      const N: usize,
      const SUB: bool,
      const RSUB: bool,
      const SIGNED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      bits: u32,
    ) {
      let _ = add_sub_low_assign::<N, SUB, RSUB>(acc, other);
      extend_assign(acc, bits, SIGNED);
    }

    /// Saturating `acc + other`, `acc - other`, or `other - acc` in place.
    #[inline]
    pub(crate) const fn saturating_add_sub_assign<
      const N: usize,
      const SUB: bool,
      const RSUB: bool,
      const SIGNED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      bits: u32,
    ) {
      if const { N.saturating_mul(LIMB_BYTES) <= LINEAR_INLINE_BYTES } {
        let mut out = [0; N];
        let (lhs, rhs) = if RSUB { (other, &*acc) } else { (&*acc, other) };
        saturating_into::<N, SUB, SIGNED>(&mut out, lhs, rhs, bits);
        *acc = out;
        return;
      }
      let order = if RSUB {
        add_sub_order::<N, SUB, SIGNED>(None, other, acc, bits, SIGNED)
      } else {
        add_sub_order::<N, SUB, SIGNED>(None, acc, other, bits, SIGNED)
      };
      if order.is_eq() {
        let _ = add_sub_low_assign::<N, SUB, RSUB>(acc, other);
      } else {
        bound_into(acc, bits, SIGNED, order.is_gt());
      }
    }

    /// Adds `rhs` into `acc` in place at `bits` bits under `mode`.
    #[inline]
    #[track_caller]
    pub(crate) fn sum_assign_step<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      match mode {
        $crate::int::AssignMode::Forward => {
          forward_add_sub_assign::<N, false, false, SIGNED>(acc, rhs, bits);
        }
        $crate::int::AssignMode::Wrapping => {
          wrapping_add_sub_assign::<N, false, false, SIGNED>(acc, rhs, bits);
        }
        $crate::int::AssignMode::Saturating => {
          saturating_add_sub_assign::<N, false, false, SIGNED>(acc, rhs, bits);
        }
      }
    }

    /// Negates `acc` in place, forwarding overflow before any write so a panic leaves `acc`
    /// unchanged.
    #[inline]
    #[track_caller]
    pub(crate) fn forward_neg_assign<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      bits: u32,
    ) {
      if !neg_fits::<N, SIGNED>(acc, bits) {
        $crate::integer::arithmetic::overflow::forward_neg();
        if !SIGNED {
          negate_array_in_place(acc);
          extend_assign(acc, bits, false);
        }
        return;
      }
      if SIGNED {
        negate_array_in_place(acc);
      }
    }

    /// Wrapping negation of `acc` in place.
    #[inline]
    pub(crate) const fn wrapping_neg_assign<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      bits: u32,
    ) {
      negate_array_in_place(acc);
      extend_assign(acc, bits, SIGNED);
    }

    /// Saturating signed negation of `acc` in place (`-MIN` becomes `MAX`).
    #[inline]
    pub(crate) const fn saturating_neg_assign<const N: usize>(acc: &mut [Limb; N], bits: u32) {
      if !neg_fits::<N, true>(acc, bits) {
        bound_into(acc, bits, true, true);
      } else {
        negate_array_in_place(acc);
      }
    }

    /// For long carry chains check the range from the high end before writing.
    /// A fitting sum or difference already has the correct extension in all N limbs.
    #[inline]
    pub(crate) const fn saturating_into<const N: usize, const SUB: bool, const SIGNED: bool>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) {
      // For a few words the carry can select the unsigned maximum without a
      // second result path. Include overflow into padding before clearing it.
      if const { !SIGNED && !SUB && N <= 4 } {
        let carry = add_sub_low::<N, false>(out, lhs, rhs, N, false);
        let mask = ((carry | !fits_bits(out, bits)) as Limb).wrapping_neg();
        let mut i = 0;
        while i < N {
          out[i] |= mask;
          i += 1;
        }
        extend_assign(out, bits, false);
        return;
      }
      if const { N < 16 } {
        if add_sub_bits_into::<N, SUB, SIGNED>(out, Some(lhs), rhs, false, bits) {
          let max = if SIGNED { limbs_fill(lhs, true) == 0 } else { !SUB };
          bound_into(out, bits, SIGNED, max);
        }
        return;
      }
      let order = add_sub_order::<N, SUB, SIGNED>(None, lhs, rhs, bits, SIGNED);
      if order.is_eq() {
        add_sub_low::<N, SUB>(out, lhs, rhs, N, false);
      } else {
        bound_into(out, bits, SIGNED, order.is_gt());
      }
    }

    /// A difference of unsigned operands fits the signed range exactly when
    /// the borrow agrees with the sign bit of the wrapped difference.
    #[inline]
    pub(crate) const fn signed_diff_into<const N: usize>(
      mut out: Option<&mut [Limb; N]>, lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) -> bool {
      if bits == 0 {
        if let Some(dst) = out {
          clear(dst);
        }
        return true;
      }
      let top = ((bits - 1) / Limb::BITS) as usize;
      let low = match out {
        Some(ref mut dst) => add_sub_low::<N, true>(dst, lhs, rhs, top, false),
        None => carry_into::<N, true>(lhs, rhs, top),
      };
      let (word, borrow) = add_sub_word::<true>(lhs[top], rhs[top], low);
      if let Some(dst) = out {
        dst[top] = word;
        extend_assign(dst, bits, true);
      }
      let negative = word >> ((bits - 1) % Limb::BITS) & 1 != 0;
      borrow == negative
    }

    /// Only a sign change needs to propagate into padding. The index is below the width.
    #[inline]
    pub(crate) const fn set_bit_assign<const N: usize>(
      out: &mut [Limb; N], index: u32, set: bool, bits: u32, signed: bool,
    ) {
      debug_assert!(index < bits);
      let word = (index / Limb::BITS) as usize;
      let mask = 1 << (index % Limb::BITS);
      if set {
        out[word] |= mask;
      } else {
        out[word] &= !mask;
      }
      if signed && index == bits - 1 {
        extend_assign(out, bits, true);
      }
    }

    #[inline]
    pub(crate) const fn isolate_into<const N: usize>(
      out: &mut [Limb; N], index: Option<u32>, bits: u32, signed: bool,
    ) {
      clear(out);
      if let Some(index) = index {
        set_bit_assign(out, index, true, bits, signed);
      }
    }

    #[inline]
    pub(crate) const fn extract_into<const N: usize>(
      out: &mut [Limb; N], source: u128, start: u32, bits: u32, signed: bool,
    ) {
      let mut field = source.unbounded_shr(start);
      let mut i = 0;
      while i < N {
        out[i] = field as Limb;
        field = field.unbounded_shr(Limb::BITS);
        i += 1;
      }
      extend_assign(out, bits, signed);
    }

    /// Writes the low width of the complement. Padding is already correct for a signed
    /// nonempty value because the sign bit flips too.
    #[inline]
    pub(crate) const fn not_into<const N: usize>(
      out: &mut [Limb; N], value: &[Limb; N], bits: u32, signed: bool,
    ) {
      let mut i = 0;
      while i < N {
        out[i] = !value[i];
        i += 1;
      }
      if !signed || bits == 0 {
        extend_assign(out, bits, false);
      }
    }

    /// Both reversals discard the padding of the last live word by shifting the
    /// reversed sequence right by the gap. Byte reversal requires a whole byte width.
    #[inline]
    pub(crate) const fn reverse_into<const N: usize, const BYTES: bool>(
      out: &mut [Limb; N], value: &[Limb; N], bits: u32, signed: bool,
    ) {
      let len = bits.div_ceil(Limb::BITS) as usize;
      let gap = bits.wrapping_neg() % Limb::BITS;
      let mut carry = 0;
      let mut i = len;
      while i != 0 {
        i -= 1;
        let word = value[len - 1 - i];
        let reversed = if BYTES { word.swap_bytes() } else { word.reverse_bits() };
        out[i] = (reversed >> gap) | carry;
        if gap != 0 {
          carry = reversed << (Limb::BITS - gap);
        }
      }
      extend_assign(out, bits, signed);
    }

    /// Logical shifts read at most two neighbouring words. For an arithmetic
    /// right shift the source already includes sign padding up to its last limb.
    #[inline]
    pub(crate) const fn shift_into<const N: usize, const LEFT: bool>(
      out: &mut [Limb; N], value: &[Limb; N], amount: u32, bits: u32, signed: bool,
    ) {
      let shift = amount % Limb::BITS;
      let words = amount / Limb::BITS;
      // In a short logical right shift the initial zeros already cover the
      // vacated high limbs. Keep the loop bound constant for unrolling.
      if const { !LEFT && N <= 4 } && !signed {
        clear(out);
        if words as u64 >= N as u64 {
          return;
        }
        let offset = words as usize;
        let mut i = 0;
        while i + offset < N {
          let source = i + offset;
          out[i] = value[source] >> shift;
          if shift != 0 && source + 1 < N {
            out[i] |= value[source + 1] << (Limb::BITS - shift);
          }
          i += 1;
        }
        return;
      }
      if const { LEFT && N <= 4 } {
        clear(out);
        if words as u64 >= N as u64 {
          return;
        }
        let offset = words as usize;
        let mut i = offset;
        while i < N {
          let source = i - offset;
          out[i] = value[source] << shift;
          if shift != 0 && source > 0 {
            out[i] |= value[source - 1] >> (Limb::BITS - shift);
          }
          i += 1;
        }
        extend_assign(out, bits, signed);
        return;
      }
      let whole = if words as u64 >= N as u64 { N } else { words as usize };
      if LEFT {
        let mut i = 0;
        while i < whole {
          out[i] = 0;
          i += 1;
        }
        shift_left_into(out.split_at_mut(whole).1, value, N - whole, shift);
        extend_assign(out, bits, signed);
      } else {
        let fill = limbs_fill(value, signed);
        let mut i = N - whole;
        if i != 0 {
          right_shift_run(out.split_at_mut(i).0, value.split_at(whole).1, fill, shift);
        }
        while i < N {
          out[i] = fill;
          i += 1;
        }
      }
    }

    /// A signed left shift must leave one copy of the original sign. A right
    /// shift, even an arithmetic one, may discard only zeros.
    #[inline]
    pub(crate) const fn shift_is_exact<const N: usize, const LEFT: bool>(
      value: &[Limb; N], rhs: u32, bits: u32, signed: bool,
    ) -> bool {
      if rhs >= bits {
        return false;
      }
      if !LEFT {
        return rhs <= trailing_zeros_bits(value, bits);
      }
      if signed && limbs_fill(value, true) != 0 {
        return rhs < high_ones(value, bits);
      }
      let zeros = leading_zeros_bits(value, bits);
      if signed { rhs < zeros } else { rhs <= zeros }
    }

    #[inline]
    pub(crate) const fn wrapping_shift_into<const N: usize, const LEFT: bool>(
      out: &mut [Limb; N], value: &[Limb; N], rhs: u32, bits: u32, signed: bool,
    ) -> bool {
      if bits == 0 {
        clear(out);
        return true;
      }
      let amount = if rhs < bits { rhs } else { rhs % bits };
      shift_into::<N, LEFT>(out, value, amount, bits, signed);
      rhs >= bits
    }

    /// A nonempty run of consecutive limbs followed by the sign fill or a wrapped limb.
    /// Separating the last word keeps the inner loop independent of the boundary.
    #[inline]
    const fn right_shift_run(out: &mut [Limb], src: &[Limb], next: Limb, shift: u32) {
      debug_assert!(out.len() == src.len() && !src.is_empty());
      if shift == 0 {
        copy_limbs(out, src);
        return;
      }
      let mut i = 0;
      while i + 1 < src.len() {
        out[i] = (src[i] >> shift) | (src[i + 1] << (Limb::BITS - shift));
        i += 1;
      }
      out[i] = (src[i] >> shift) | (next << (Limb::BITS - shift));
    }

    /// Combine the two disjoint spans of a rotation. Only the right-shifted
    /// span can bring high padding down into the result.
    #[inline]
    pub(crate) const fn rotate_into<const N: usize, const LEFT: bool>(
      out: &mut [Limb; N], value: &[Limb; N], n: u32, bits: u32, signed: bool,
    ) {
      let amount = if bits == 0 { 0 } else { n % bits };
      if amount == 0 {
        copy_limbs(out, value);
        return;
      }
      let left = if LEFT { amount } else { bits - amount };
      let right = bits - left;
      let whole = (right / Limb::BITS) as usize;
      let shift = right % Limb::BITS;
      // At full width either sign rotates the same bits. Each word is written
      // once. Short power-of-two arrays need only a mask to wrap the index.
      if bits.is_multiple_of(Limb::BITS) && (bits / Limb::BITS) as u64 == N as u64 {
        if const { N <= 4 && N.is_power_of_two() } {
          let mask = N.wrapping_sub(1);
          let mut i = 0;
          while i < N {
            let at = (i + whole) & mask;
            out[i] = value[at] >> shift;
            if shift != 0 {
              out[i] |= value[(at + 1) & mask] << (Limb::BITS - shift);
            }
            i += 1;
          }
        } else {
          let (lo, hi) = value.split_at(whole);
          let (first, last) = out.split_at_mut(hi.len());
          right_shift_run(first, hi, value[0], shift);
          if whole != 0 {
            right_shift_run(last, lo, hi[0], shift);
          }
        }
        return;
      }
      let len = left.div_ceil(Limb::BITS) as usize;
      shift_into::<N, true>(out, value, left, bits, signed);
      let mut i = 0;
      while i < len {
        let src = i + whole;
        let mut word = value[src] >> shift;
        if shift != 0 && src + 1 < N {
          word |= value[src + 1] << (Limb::BITS - shift);
        }
        if i == len - 1 && !left.is_multiple_of(Limb::BITS) {
          word &= (1 << (left % Limb::BITS)) - 1;
        }
        out[i] |= word;
        i += 1;
      }
    }

    /// `(a & b) + ((a ^ b) >> 1)` gives the floor. Pass each low bit down to the
    /// preceding word. A negative odd sum rounds up by one for truncation toward zero.
    #[inline]
    pub(crate) const fn midpoint_into<const N: usize>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N], signed: bool,
    ) {
      let mut i = 0;
      let mut carry = false;
      while i < N {
        let xor = lhs[i] ^ rhs[i];
        let next = if i + 1 < N {
          lhs[i + 1] ^ rhs[i + 1]
        } else if signed {
          xor >> (Limb::BITS - 1)
        } else {
          0
        };
        let half = (xor >> 1) | (next << (Limb::BITS - 1));
        (out[i], carry) = add_sub_word::<false>(lhs[i] & rhs[i], half, carry);
        i += 1;
      }
      if signed && limbs_fill(out, true) != 0 && (lhs[0] ^ rhs[0]) & 1 != 0 {
        increment(out, 1);
      }
    }

    #[inline]
    pub(crate) const fn abs_diff_into<const N: usize>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N], signed: bool,
    ) {
      let less = if signed && limbs_fill(lhs, true) != limbs_fill(rhs, true) {
        limbs_fill(lhs, true) != 0
      } else {
        matches!(cmp(lhs, rhs), Ordering::Less)
      };
      let (high, low) = if less { (rhs, lhs) } else { (lhs, rhs) };
      add_sub_low::<N, true>(out, high, low, N, false);
    }

    /// Count ones from the high edge of a possibly partial limb. Padding, including
    /// signed padding, contributes no bits.
    #[inline]
    pub(crate) const fn high_ones<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      let mut i = bits.div_ceil(Limb::BITS) as usize;
      let mut gap = bits.wrapping_neg() % Limb::BITS;
      let mut count = 0;
      while i > 0 {
        i -= 1;
        let ones = (value[i] << gap).leading_ones();
        count += ones;
        if ones < Limb::BITS - gap {
          break;
        }
        gap = 0;
      }
      count
    }

    #[inline]
    pub(crate) const fn low_ones<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      let mut i = 0;
      let mut count = 0;
      while count < bits {
        let ones = value[i].trailing_ones();
        if ones >= bits - count {
          return bits;
        }
        count += ones;
        if ones != Limb::BITS {
          break;
        }
        i += 1;
      }
      count
    }

    #[inline]
    pub(crate) const fn signum_into<const N: usize>(out: &mut [Limb; N], value: &[Limb; N]) {
      if limbs_fill(value, true) != 0 {
        let mut i = 0;
        while i < N {
          out[i] = Limb::MAX;
          i += 1;
        }
      } else {
        clear(out);
        if N > 0 {
          out[0] = !is_zero(value) as Limb;
        }
      }
    }

    #[inline]
    pub(crate) const fn magnitude_into<const N: usize>(out: &mut [Limb; N], value: &[Limb; N]) {
      if limbs_fill(value, true) != 0 {
        negate_into(out, value);
      } else {
        copy_limbs(out, value);
      }
    }

    #[inline]
    pub(crate) const fn and_into<const N: usize>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
    ) {
      let mut i = 0;
      while i < N {
        out[i] = lhs[i] & rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn or_into<const N: usize>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
    ) {
      let mut i = 0;
      while i < N {
        out[i] = lhs[i] | rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn xor_into<const N: usize>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
    ) {
      let mut i = 0;
      while i < N {
        out[i] = lhs[i] ^ rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn bitand_assign<const N: usize>(acc: &mut [Limb; N], rhs: &[Limb; N]) {
      let mut i = 0;
      while i < N {
        acc[i] &= rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn bitor_assign<const N: usize>(acc: &mut [Limb; N], rhs: &[Limb; N]) {
      let mut i = 0;
      while i < N {
        acc[i] |= rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn bitxor_assign<const N: usize>(acc: &mut [Limb; N], rhs: &[Limb; N]) {
      let mut i = 0;
      while i < N {
        acc[i] ^= rhs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn not_assign<const N: usize>(acc: &mut [Limb; N], bits: u32, signed: bool) {
      let mut i = 0;
      while i < N {
        acc[i] = !acc[i];
        i += 1;
      }
      if !signed || bits == 0 {
        extend_assign(acc, bits, false);
      }
    }

    /// Shifts `acc` in place: top-down for left shifts and bottom-up for right shifts in blocks of
    /// `64 / LIMB_BYTES` limbs read into a small local array before writing, so all reads precede
    /// writes regardless of shift distance. Up to `LINEAR_INLINE_BYTES`, delegates to the base
    /// shift functions directly. Requires `amount < bits`, or zero for both.
    #[inline]
    pub(crate) const fn shift_assign<const N: usize, const LEFT: bool>(
      acc: &mut [Limb; N],
      amount: u32,
      bits: u32,
      signed: bool,
    ) {
      debug_assert!(
        amount < bits || (amount == 0 && bits == 0),
        "shift amount must be below bit width"
      );
      if const { N.saturating_mul(LIMB_BYTES) <= LINEAR_INLINE_BYTES } {
        if !signed {
          *acc = if LEFT {
            overflowing_shl_bits(acc, amount, bits).0
          } else {
            overflowing_shr_bits(acc, amount, bits).0
          };
        } else {
          let mut out = [0; N];
          wrapping_shift_into::<N, LEFT>(&mut out, acc, amount, bits, true);
          *acc = out;
        }
        return;
      }
      if amount == 0 {
        return;
      }
      const BLOCK: usize = 64 / LIMB_BYTES;
      const BLOCK_PLUS_1: usize = BLOCK + 1;
      let words = amount / Limb::BITS;
      let shift = amount % Limb::BITS;
      let whole = if words as u64 >= N as u64 { N } else { words as usize };
      if LEFT {
        if whole == N {
          clear(acc);
          return;
        }
        if shift == 0 {
          if whole != 0 {
            let mut end = N;
            while end >= whole + BLOCK {
              let dst = end - BLOCK;
              let src = dst - whole;
              let mut buf = [0 as Limb; BLOCK];
              let mut k = 0;
              while k < BLOCK {
                buf[k] = acc[src + k];
                k += 1;
              }
              let mut k = 0;
              while k < BLOCK {
                acc[dst + k] = buf[k];
                k += 1;
              }
              end = dst;
            }
            while end > whole {
              end -= 1;
              acc[end] = acc[end - whole];
            }
          }
        } else {
          let inv = Limb::BITS - shift;
          let mut end = N;
          while end > whole + BLOCK {
            let dst = end - BLOCK;
            let src = dst - whole;
            let mut buf = [0 as Limb; BLOCK_PLUS_1];
            let mut k = 0;
            while k <= BLOCK {
              buf[k] = acc[src - 1 + k];
              k += 1;
            }
            let mut k = 0;
            while k < BLOCK {
              acc[dst + k] = (buf[k + 1] << shift) | (buf[k] >> inv);
              k += 1;
            }
            end = dst;
          }
          while end > whole + 1 {
            end -= 1;
            let src = end - whole;
            acc[end] = (acc[src] << shift) | (acc[src - 1] >> inv);
          }
          acc[whole] = acc[0] << shift;
        }
        let mut j = 0;
        while j < whole {
          acc[j] = 0;
          j += 1;
        }
        extend_assign(acc, bits, signed);
      } else {
        let fill = limbs_fill(acc, signed);
        if whole == N {
          let mut i = 0;
          while i < N {
            acc[i] = fill;
            i += 1;
          }
          return;
        }
        let count = N - whole;
        if shift == 0 {
          if whole != 0 {
            let mut src = whole;
            if const { N >= BLOCK } {
              let limit = const { N.saturating_sub(BLOCK) };
              while src >= whole && src <= limit {
                let dst = src - whole;
                let mut buf = [0 as Limb; BLOCK];
                let mut k = 0;
                while k < BLOCK {
                  buf[k] = acc[src + k];
                  k += 1;
                }
                let mut k = 0;
                while k < BLOCK {
                  acc[dst + k] = buf[k];
                  k += 1;
                }
                src += BLOCK;
              }
            }
            while src >= whole && src < N {
              acc[src - whole] = acc[src];
              src += 1;
            }
          }
        } else {
          let inv = Limb::BITS - shift;
          let mut src = whole;
          if const { N > BLOCK } {
            let limit = const { N.saturating_sub(BLOCK) };
            while src >= whole && src < limit {
              let dst = src - whole;
              let mut buf = [0 as Limb; BLOCK_PLUS_1];
              let mut k = 0;
              while k <= BLOCK {
                buf[k] = acc[src + k];
                k += 1;
              }
              let mut k = 0;
              while k < BLOCK {
                acc[dst + k] = (buf[k] >> shift) | (buf[k + 1] << inv);
                k += 1;
              }
              src += BLOCK;
            }
          }
          let last_src = const { N.saturating_sub(1) };
          while src >= whole && src < last_src {
            acc[src - whole] = (acc[src] >> shift) | (acc[src + 1] << inv);
            src += 1;
          }
          acc[count - 1] = (acc[N - 1] >> shift) | (fill << inv);
        }
        let mut i = count;
        while i < N {
          acc[i] = fill;
          i += 1;
        }
      }
    }

    /// Wrapping shift in place: shifts by `rhs % bits` (or clears at zero bits).
    #[inline]
    pub(crate) const fn wrapping_shift_assign<const N: usize, const LEFT: bool>(
      acc: &mut [Limb; N],
      rhs: u32,
      bits: u32,
      signed: bool,
    ) {
      if bits == 0 {
        clear(acc);
        return;
      }
      let amount = if rhs < bits { rhs } else { rhs % bits };
      shift_assign::<N, LEFT>(acc, amount, bits, signed);
    }

    /// Unbounded shift in place: shifts of `bits` or more fill with zero (or the sign for right
    /// shifts).
    #[inline]
    pub(crate) const fn unbounded_shift_assign<const N: usize, const LEFT: bool>(
      acc: &mut [Limb; N],
      rhs: u32,
      bits: u32,
      signed: bool,
    ) {
      if rhs >= bits {
        let fill = if LEFT { 0 } else { limbs_fill(acc, signed) };
        let mut i = 0;
        while i < N {
          acc[i] = fill;
          i += 1;
        }
        return;
      }
      shift_assign::<N, LEFT>(acc, rhs, bits, signed);
    }

    /// Reverses bytes (`BYTES == true`) or bits (`BYTES == false`) of `acc` within `bits` bits in
    /// place.
    #[inline]
    pub(crate) const fn reverse_assign<const N: usize, const BYTES: bool>(
      acc: &mut [Limb; N],
      bits: u32,
      signed: bool,
    ) {
      let len = bits.div_ceil(Limb::BITS) as usize;
      if len == 0 {
        return;
      }
      let mut lo = 0;
      let mut hi = len - 1;
      while lo < hi {
        let a = if BYTES {
          acc[lo].swap_bytes()
        } else {
          acc[lo].reverse_bits()
        };
        let b = if BYTES {
          acc[hi].swap_bytes()
        } else {
          acc[hi].reverse_bits()
        };
        acc[lo] = b;
        acc[hi] = a;
        lo += 1;
        hi -= 1;
      }
      if lo == hi {
        acc[lo] = if BYTES {
          acc[lo].swap_bytes()
        } else {
          acc[lo].reverse_bits()
        };
      }
      let gap = bits.wrapping_neg() % Limb::BITS;
      if gap != 0 {
        let mut i = 0;
        while i + 1 < len {
          acc[i] = (acc[i] >> gap) | (acc[i + 1] << (Limb::BITS - gap));
          i += 1;
        }
        acc[len - 1] >>= gap;
      }
      extend_assign(acc, bits, signed);
    }

    /// `lhs + rhs` modulo `2^(B * N)`, and whether the sum carried out of the top limb.
    pub(crate) const fn overflowing_add<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_low::<N, false>(&mut out, lhs, rhs, N, false);
      (out, flag)
    }

    /// `lhs + rhs`, or `None` if the sum carries out of the top limb.
    #[inline]
    pub(crate) const fn checked_add<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> Option<[Limb; N]> {
      match overflowing_add(lhs, rhs) {
        (sum, false) => Some(sum),
        (_, true) => None,
      }
    }

    /// `lhs - rhs` modulo `2^(B * N)`, and whether the difference borrowed past the top limb.
    pub(crate) const fn overflowing_sub<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_low::<N, true>(&mut out, lhs, rhs, N, false);
      (out, flag)
    }

    /// `lhs - rhs`, or `None` if `rhs > lhs`.
    #[inline]
    pub(crate) const fn checked_sub<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> Option<[Limb; N]> {
      match overflowing_sub(lhs, rhs) {
        (difference, false) => Some(difference),
        (_, true) => None,
      }
    }

    /// `value * factor + addend` modulo `2^(B * N)`, and the limb that carried out of the top limb.
    const fn mul_add_limb<const N: usize>(
      value: &[Limb; N],
      factor: Limb,
      addend: Limb,
    ) -> ([Limb; N], Limb) {
      let mut product = [0; N];
      let mut carry = addend;
      let mut i = 0;
      while i < N {
        (product[i], carry) = $carrying_mul_add(value[i], factor, carry, 0);
        i += 1;
      }
      (product, carry)
    }

    /// The index of the most significant nonzero limb, or `None` for zero.
    #[inline]
    const fn top_limb<const N: usize>(value: &[Limb; N]) -> Option<usize> {
      let limbs: &[Limb] = value;
      let mut i = limbs.len();
      if i == 0 {
        return None;
      }
      if limbs[i - 1] != 0 {
        return Some(i - 1);
      }
      if const { N >= 16 } {
        while i >= 8 {
          let base = i - 8;
          if (limbs[base]
            | limbs[base + 1]
            | limbs[base + 2]
            | limbs[base + 3]
            | limbs[base + 4]
            | limbs[base + 5]
            | limbs[base + 6]
            | limbs[base + 7])
            == 0
          {
            i = base;
            continue;
          }
          break;
        }
      }
      while i > 0 {
        i -= 1;
        if limbs[i] != 0 {
          return Some(i);
        }
      }
      None
    }

    /// The number of limbs up to the most significant nonzero one, which is 0 for zero.
    pub(crate) const fn significant_limbs<const N: usize>(value: &[Limb; N]) -> usize {
      match top_limb(value) {
        Some(i) => i + 1,
        None => 0,
      }
    }

    /// The limbs of `value` up to the most significant nonzero one, which are none for zero.
    pub(crate) const fn trim<const N: usize>(value: &[Limb; N]) -> &[Limb] {
      value.split_at(significant_limbs(value)).0
    }

    /// The larger of `a` and `b`: `Ord::max` is not `const`.
    pub(crate) const fn larger(a: usize, b: usize) -> usize {
      if a > b { a } else { b }
    }

    /// The smaller of `a` and `b`: `Ord::min` is not `const`.
    const fn smaller(a: usize, b: usize) -> usize {
      if a < b { a } else { b }
    }

    /// The `len` limbs of `slice` from index `at`.
    const fn part(slice: &[Limb], at: usize, len: usize) -> &[Limb] {
      slice.split_at(at).1.split_at(len).0
    }

    /// The `len` limbs of `slice` from index `at`, to write.
    const fn part_mut(slice: &mut [Limb], at: usize, len: usize) -> &mut [Limb] {
      slice.split_at_mut(at).1.split_at_mut(len).0
    }

    /// `acc += x` over their common length, equal; the carry out.
    const fn add_n(acc: &mut [Limb], x: &[Limb]) -> bool {
      debug_assert!(acc.len() == x.len(), "operands differ in length");
      let mut carry = false;
      let mut i = 0;
      while i < x.len() {
        let (partial, first) = acc[i].overflowing_add(x[i]);
        let (limb, second) = partial.overflowing_add(carry as Limb);
        acc[i] = limb;
        carry = first || second;
        i += 1;
      }
      carry
    }

    /// `r = a + b`, `a` as long as `r` and `b` no longer; the carry out.
    const fn add_sum(r: &mut [Limb], a: &[Limb], b: &[Limb]) -> bool {
      debug_assert!(
        a.len() == r.len() && b.len() <= a.len(),
        "invalid slice lengths"
      );
      let mut carry = false;
      let mut i = 0;
      while i < b.len() {
        let (partial, first) = a[i].overflowing_add(b[i]);
        let (limb, second) = partial.overflowing_add(carry as Limb);
        r[i] = limb;
        carry = first || second;
        i += 1;
      }
      while i < r.len() {
        let (limb, next) = a[i].overflowing_add(carry as Limb);
        r[i] = limb;
        carry = next;
        i += 1;
      }
      carry
    }

    /// `acc += x`, the carry through the rest of `acc`; the carry out of `acc`.
    const fn add_assign(acc: &mut [Limb], x: &[Limb]) -> bool {
      debug_assert!(x.len() <= acc.len(), "addend longer than accumulator");
      let mut carry = false;
      let mut i = 0;
      while i < x.len() {
        let (partial, first) = acc[i].overflowing_add(x[i]);
        let (limb, second) = partial.overflowing_add(carry as Limb);
        acc[i] = limb;
        carry = first || second;
        i += 1;
      }
      while i < acc.len() && carry {
        let (limb, next) = acc[i].overflowing_add(1);
        acc[i] = limb;
        carry = next;
        i += 1;
      }
      carry
    }

    /// `acc -= x`, the borrow through the rest of `acc`; the borrow out of `acc`.
    const fn sub_assign(acc: &mut [Limb], x: &[Limb]) -> bool {
      debug_assert!(x.len() <= acc.len(), "subtrahend longer than accumulator");
      let mut borrow = false;
      let mut i = 0;
      while i < x.len() {
        let (partial, first) = acc[i].overflowing_sub(x[i]);
        let (limb, second) = partial.overflowing_sub(borrow as Limb);
        acc[i] = limb;
        borrow = first || second;
        i += 1;
      }
      while i < acc.len() && borrow {
        let (limb, next) = acc[i].overflowing_sub(1);
        acc[i] = limb;
        borrow = next;
        i += 1;
      }
      borrow
    }

    /// `r = |a - b|`, `a` as long as `r` and `b` no longer; whether `a < b`.
    const fn diff_abs(r: &mut [Limb], a: &[Limb], b: &[Limb]) -> bool {
      debug_assert!(
        a.len() == r.len() && b.len() <= a.len(),
        "invalid slice lengths"
      );
      let mut less = false;
      let mut i = a.len();
      while i > 0 {
        i -= 1;
        let y = if i < b.len() { b[i] } else { 0 };
        if a[i] != y {
          less = a[i] < y;
          break;
        }
      }
      let mut borrow = false;
      i = 0;
      while i < r.len() {
        let y = if i < b.len() { b[i] } else { 0 };
        let (left, right) = if less { (y, a[i]) } else { (a[i], y) };
        let (partial, first) = left.overflowing_sub(right);
        let (limb, second) = partial.overflowing_sub(borrow as Limb);
        r[i] = limb;
        borrow = first || second;
        i += 1;
      }
      debug_assert!(!borrow, "the difference borrowed past the top");
      less
    }

    /// `r = x * m` over their common length, equal; the carry limb.
    const fn mul_limb(r: &mut [Limb], x: &[Limb], m: Limb) -> Limb {
      debug_assert!(r.len() == x.len(), "operands differ in length");
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < x.len() {
        (r[i], carry) = $carrying_mul_add(x[i], m, carry, 0);
        i += 1;
      }
      carry
    }

    /// `acc += x * m` over their common length, equal; the carry limb.
    const fn mul_limb_add(acc: &mut [Limb], x: &[Limb], m: Limb) -> Limb {
      debug_assert!(acc.len() == x.len(), "operands differ in length");
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < x.len() {
        (acc[i], carry) = $carrying_mul_add(x[i], m, carry, acc[i]);
        i += 1;
      }
      carry
    }

    /// `acc = acc * m + c`; the carry limb.
    #[cfg(any(
      test,
      feature = "diesel-mariadb",
      feature = "diesel-mysql",
      feature = "diesel-postgres",
      feature = "diesel-sqlite",
      feature = "postgres-types",
      feature = "sqlx-any",
      feature = "sqlx-mysql",
      feature = "sqlx-postgres",
      feature = "sqlx-sqlite"
    ))]
    pub(crate) const fn mul_limb_in_place(acc: &mut [Limb], m: Limb, c: Limb) -> Limb {
      let mut carry = c;
      let mut i = 0;
      while i < acc.len() {
        (acc[i], carry) = $carrying_mul_add(acc[i], m, carry, 0);
        i += 1;
      }
      carry
    }

    /// `acc += c`, the carry through `acc`; the carry out.
    const fn increment(acc: &mut [Limb], c: Limb) -> bool {
      if c == 0 {
        false
      } else {
        add_assign(acc, &[c])
      }
    }

    /// `rp = ap * bp` by schoolbook rows over slices, writing every limb of `rp`. Requires
    /// `ap.len() >= bp.len() >= 1` and `rp.len() == ap.len() + bp.len()`.
    pub(crate) const fn multiply_basecase(rp: &mut [Limb], ap: &[Limb], bp: &[Limb]) {
      let (an, bn) = (ap.len(), bp.len());
      debug_assert!(
        an >= bn && bn >= 1 && rp.len() == an + bn,
        "invalid basecase lengths"
      );
      let carry = mul_limb(rp.split_at_mut(an).0, ap, bp[0]);
      rp[an] = carry;
      let mut j = 1;
      while j < bn {
        let carry = mul_limb_add(part_mut(rp, j, an), ap, bp[j]);
        rp[an + j] = carry;
        j += 1;
      }
    }

    /// Interpolates a Karatsuba product in place in `rp[..2 * n + st]`, which holds `v0` in
    /// `..2 * n` and `vinf` in `2 * n..2 * n + st`, with `vm1` of `2 * n` limbs and its sign
    /// `negative` (GMP's `toom22`).
    const fn interpolate_karatsuba(
      rp: &mut [Limb],
      vm1: &[Limb],
      n: usize,
      st: usize,
      negative: bool,
    ) {
      let (rp_lo, rp_hi) = rp.split_at_mut(2 * n);
      let mut cy = add_n(rp_hi.split_at_mut(n).0, part(rp_lo, n, n)) as i32;
      let (r0, r1) = rp_lo.split_at_mut(n);
      let (r2, r3) = rp_hi.split_at_mut(n);
      let cy2 = cy + add_sum(r1, r2, r0) as i32;
      cy += add_assign(r2, r3) as i32;
      if negative {
        cy += add_n(part_mut(rp, n, 2 * n), vm1) as i32;
      } else {
        cy -= sub_assign(part_mut(rp, n, 2 * n), vm1) as i32;
        if cy < 0 {
          let carried = increment(part_mut(rp, 2 * n, n), cy2 as Limb);
          debug_assert!(cy2 == 1 && carried, "borrow mismatch in Karatsuba");
          return;
        }
      }
      increment(part_mut(rp, 2 * n, st), cy2 as Limb);
      if st > n {
        increment(part_mut(rp, 3 * n, st - n), cy as Limb);
      } else {
        debug_assert!(cy == 0, "unexpected carry in Karatsuba");
      }
    }

    /// `rp = ap * bp` by Karatsuba's algorithm (GMP's `mpn_toom22_mul`). Requires
    /// `ap.len() >= bp.len() > ap.len().div_ceil(2)`, `rp.len() == ap.len() + bp.len()`, and
    /// `scratch` holding at least `multiply_need(ap.len(), bp.len(), t)` limbs.
    const fn karatsuba(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (an, bn) = (ap.len(), bp.len());
      let n = an - an / 2;
      let s = an / 2;
      let tb = bn - n;
      debug_assert!(tb > 0 && tb <= s, "Karatsuba requires bn > ceil(an / 2)");
      let (a0, a1) = ap.split_at(n);
      let (b0, b1) = bp.split_at(n);
      let (r_low, r_high) = rp.split_at_mut(n);
      let negative = diff_abs(r_low, a0, a1) != diff_abs(r_high.split_at_mut(n).0, b0, b1);
      let (vm1, rest) = scratch.split_at_mut(2 * n);
      multiply(vm1, part(rp, 0, n), part(rp, n, n), rest, t);
      multiply(part_mut(rp, 2 * n, s + tb), a1, b1, rest, t);
      multiply(part_mut(rp, 0, 2 * n), a0, b0, rest, t);
      interpolate_karatsuba(rp, vm1, n, s + tb, negative);
    }

    /// `rp = ap * bp` for `bp.len() <= ap.len().div_ceil(2)` by multiplying `bp` by pieces of
    /// `ap`. Requires `ap.len() >= bp.len() >= 1`, `rp.len() == ap.len() + bp.len()`, and
    /// `scratch` holding at least `multiply_need(ap.len(), bp.len(), t)` limbs.
    const fn multiply_pieces(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (an, bn) = (ap.len(), bp.len());
      multiply(rp.split_at_mut(2 * bn).0, ap.split_at(bn).0, bp, scratch, t);
      let mut off = bn;
      while off < an {
        let ln = smaller(bn, an - off);
        let (prod, rest) = scratch.split_at_mut(ln + bn);
        multiply(prod, bp, part(ap, off, ln), rest, t);
        let top = part_mut(rp, off + bn, ln);
        let mut i = 0;
        while i < ln {
          top[i] = prod[bn + i];
          i += 1;
        }
        let carry = add_assign(part_mut(rp, off, bn + ln), prod.split_at(bn).0);
        debug_assert!(!carry, "piecewise multiplication overflowed");
        off += bn;
      }
    }

    /// `rp = ap * bp`. Requires `ap.len() >= 1`, `bp.len() >= 1`, `rp.len() == ap.len() + bp.len()`
    /// and `scratch` holding at least `multiply_need(ap.len(), bp.len(), t)` limbs.
    const fn multiply(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (ap, bp) = if ap.len() < bp.len() {
        (bp, ap)
      } else {
        (ap, bp)
      };
      let (an, bn) = (ap.len(), bp.len());
      debug_assert!(bn >= 1 && rp.len() == an + bn, "invalid multiply lengths");
      if bn < t.karatsuba {
        multiply_basecase(rp, ap, bp);
      } else if an >= t.toom4 && bn > 3 * an.div_ceil(4) {
        toom4(rp, ap, bp, scratch, t);
      } else if an >= t.toom3 && bn > 2 * an.div_ceil(3) {
        toom3(rp, ap, bp, scratch, t);
      } else if bn > an.div_ceil(2) {
        karatsuba(rp, ap, bp, scratch, t);
      } else {
        multiply_pieces(rp, ap, bp, scratch, t);
      }
    }

    /// At least the scratch limbs that `multiply` touches for operands of `an` and `bn` limbs.
    const fn multiply_need(an: usize, bn: usize, t: Thresholds) -> usize {
      let (an, bn) = if an < bn { (bn, an) } else { (an, bn) };
      if bn < t.karatsuba {
        0
      } else if an >= t.toom4 && bn > an.div_ceil(4).saturating_mul(3) {
        let k = an.div_ceil(4);
        let s = an - 3 * k;
        let tb = bn - 3 * k;
        let recursive = larger(
          larger(k.saturating_add(1), multiply_need(k + 1, k + 1, t)),
          larger(multiply_need(k, k, t), multiply_need(s, tb, t)),
        );
        k.saturating_mul(8)
          .saturating_add(8)
          .saturating_add(recursive)
      } else if an >= t.toom3 && bn > an.div_ceil(3).saturating_mul(2) {
        let k = an.div_ceil(3);
        let s = an - 2 * k;
        let tb = bn - 2 * k;
        let recursive = larger(
          multiply_need(k + 1, k + 1, t),
          larger(multiply_need(k, k, t), multiply_need(s, tb, t)),
        );
        k.saturating_mul(6)
          .saturating_add(6)
          .saturating_add(recursive)
      } else if bn > an.div_ceil(2) {
        let n = an - an / 2;
        let s = an / 2;
        let tb = bn - n;
        n.saturating_mul(2)
          .saturating_add(larger(multiply_need(n, n, t), multiply_need(s, tb, t)))
      } else {
        let mut need = multiply_need(bn, bn, t);
        if an >= bn.saturating_mul(2) {
          need = larger(
            need,
            bn.saturating_mul(2)
              .saturating_add(multiply_need(bn, bn, t)),
          );
        }
        let r = an % bn;
        if r > 0 {
          need = larger(
            need,
            r.saturating_add(bn).saturating_add(multiply_need(bn, r, t)),
          );
        }
        need
      }
    }

    /// Shifts `acc` left in place by `bits` bits, returning the bits shifted out of the top.
    /// Requires `0 < bits < B`.
    pub(crate) const fn shl_assign(acc: &mut [Limb], bits: u32) -> Limb {
      debug_assert!(bits > 0 && bits < Limb::BITS, "invalid shift amount");
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < acc.len() {
        let limb = acc[i];
        acc[i] = (limb << bits) | carry;
        carry = limb >> (Limb::BITS - bits);
        i += 1;
      }
      carry
    }

    /// `rp = ap * ap` by schoolbook squaring over slices (GMP's `mpn_sqr_basecase`), writing
    /// every limb of `rp`. Requires `ap.len() >= 1` and `rp.len() == 2 * ap.len()`.
    #[inline]
    const fn square_basecase(rp: &mut [Limb], ap: &[Limb]) {
      let n = ap.len();
      debug_assert!(n >= 1 && rp.len() == 2 * n, "invalid square basecase length");
      if n == 1 {
        (rp[0], rp[1]) = $carrying_mul_add(ap[0], ap[0], 0, 0);
        return;
      }
      let carry = mul_limb(part_mut(rp, 1, n - 1), part(ap, 1, n - 1), ap[0]);
      rp[n] = carry;
      let mut i = 1;
      while i < n - 1 {
        let carry = mul_limb_add(
          part_mut(rp, 2 * i + 1, n - 1 - i),
          part(ap, i + 1, n - 1 - i),
          ap[i],
        );
        rp[n + i] = carry;
        i += 1;
      }
      rp[0] = 0;
      let top = shl_assign(part_mut(rp, 1, 2 * n - 2), 1);
      rp[2 * n - 1] = top;
      let mut carry: Limb = 0;
      i = 0;
      while i < n {
        // `(2^B - 1)^2 + (2^B - 1) + 1 = 2^(2B) - 2^B < 2^(2B)`, so `carry` fits in a limb.
        let (low, high) = $carrying_mul_add(ap[i], ap[i], carry, rp[2 * i]);
        rp[2 * i] = low;
        let (sum, overflow) = rp[2 * i + 1].overflowing_add(high);
        rp[2 * i + 1] = sum;
        carry = overflow as Limb;
        i += 1;
      }
      debug_assert!(carry == 0, "squaring basecase overflowed");
    }

    /// `rp = ap * ap` by Karatsuba's squaring (GMP's `mpn_toom2_sqr`). Requires
    /// `ap.len() >= 2`, `rp.len() == 2 * ap.len()`, and `scratch` holding at least
    /// `square_need(ap.len(), t)` limbs.
    const fn square_karatsuba(rp: &mut [Limb], ap: &[Limb], scratch: &mut [Limb], t: Thresholds) {
      let an = ap.len();
      let n = an - an / 2;
      let s = an / 2;
      let (a0, a1) = ap.split_at(n);
      diff_abs(rp.split_at_mut(n).0, a0, a1);
      let (vm1, rest) = scratch.split_at_mut(2 * n);
      square(vm1, rp.split_at(n).0, rest, t);
      square(part_mut(rp, 2 * n, 2 * s), a1, rest, t);
      square(rp.split_at_mut(2 * n).0, a0, rest, t);
      interpolate_karatsuba(rp, vm1, n, 2 * s, false);
    }

    /// `rp = ap * ap`. Requires `ap.len() >= 1`, `rp.len() == 2 * ap.len()`, and `scratch` holding
    /// at least `square_need(ap.len(), t)` limbs.
    const fn square(rp: &mut [Limb], ap: &[Limb], scratch: &mut [Limb], t: Thresholds) {
      let n = ap.len();
      debug_assert!(n >= 1 && rp.len() == 2 * n, "invalid square lengths");
      if n < t.square_karatsuba {
        square_basecase(rp, ap);
      } else if n >= t.square_toom4 {
        square_toom4(rp, ap, scratch, t);
      } else if n >= t.square_toom3 {
        square_toom3(rp, ap, scratch, t);
      } else {
        square_karatsuba(rp, ap, scratch, t);
      }
    }

    /// At least the scratch limbs that `square` touches for an operand of `n` limbs.
    const fn square_need(n: usize, t: Thresholds) -> usize {
      if n < t.square_karatsuba {
        0
      } else if n >= t.square_toom4 {
        let k = n.div_ceil(4);
        let s = n - 3 * k;
        let recursive = larger(
          larger(k.saturating_add(1), square_need(k + 1, t)),
          larger(square_need(k, t), square_need(s, t)),
        );
        k.saturating_mul(8)
          .saturating_add(8)
          .saturating_add(recursive)
      } else if n >= t.square_toom3 {
        let k = n.div_ceil(3);
        let s = n - 2 * k;
        let recursive = larger(
          square_need(k + 1, t),
          larger(square_need(k, t), square_need(s, t)),
        );
        k.saturating_mul(6)
          .saturating_add(6)
          .saturating_add(recursive)
      } else {
        let h = n - n / 2;
        h.saturating_mul(2)
          .saturating_add(larger(square_need(h, t), square_need(n / 2, t)))
      }
    }

    /// The low `rp.len()` limbs of `ap * bp` by schoolbook rows. Requires
    /// `ap.len() == rp.len()`, `bp.len() == rp.len()` and `rp.len() >= 1`.
    const fn low_product_basecase(rp: &mut [Limb], ap: &[Limb], bp: &[Limb]) {
      let n = rp.len();
      debug_assert!(
        n >= 1 && ap.len() == n && bp.len() == n,
        "invalid low basecase lengths"
      );
      mul_limb(rp, ap, bp[0]);
      let mut j = 1;
      while j < n {
        mul_limb_add(part_mut(rp, j, n - j), ap.split_at(n - j).0, bp[j]);
        j += 1;
      }
    }

    /// The high part's length in Mulders' low product of `n` limbs (GMP's `mpn_dc_mullo_n` split).
    const fn low_product_split(n: usize, t: Thresholds) -> usize {
      let n64 = n as u64;
      let split = if n64 < (t.karatsuba as u64).saturating_mul(36) / 25 {
        n / 2
      } else if n64 < (t.toom3 as u64).saturating_mul(36) / 25 {
        (n64 * 11 / 36) as usize
      } else if n64 < (t.toom4 as u64).saturating_mul(40) / 31 {
        (n64 * 9 / 40) as usize
      } else {
        (n64 * 7 / 39) as usize
      };
      larger(1, split)
    }

    /// The low `rp.len()` limbs of `ap * bp` by Mulders' short product (GMP's `mpn_dc_mullo_n`).
    /// Requires `ap.len() == rp.len()`, `bp.len() == rp.len()`, `rp.len() >= 1`, and `scratch`
    /// holding at least `low_product_need(rp.len(), t)` limbs.
    const fn low_product(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let n = rp.len();
      debug_assert!(
        n >= 1 && ap.len() == n && bp.len() == n,
        "invalid low product lengths"
      );
      if n < t.low_product {
        low_product_basecase(rp, ap, bp);
        return;
      }
      let n1 = low_product_split(n, t);
      let n2 = n - n1;
      let (full, rest) = scratch.split_at_mut(2 * n2);
      multiply(full, ap.split_at(n2).0, bp.split_at(n2).0, rest, t);
      let mut i = 0;
      while i < n {
        rp[i] = full[i];
        i += 1;
      }
      let (low_part, rest) = scratch.split_at_mut(n1);
      low_product(low_part, part(ap, n2, n1), bp.split_at(n1).0, rest, t);
      add_n(part_mut(rp, n2, n1), low_part);
      low_product(low_part, ap.split_at(n1).0, part(bp, n2, n1), rest, t);
      add_n(part_mut(rp, n2, n1), low_part);
    }

    /// At least the scratch limbs that `low_product` touches for operands of `n` limbs.
    const fn low_product_need(n: usize, t: Thresholds) -> usize {
      if n < t.low_product {
        0
      } else {
        let n1 = low_product_split(n, t);
        let n2 = n - n1;
        larger(
          n2.saturating_mul(2)
            .saturating_add(multiply_need(n2, n2, t)),
          n1.saturating_add(low_product_need(n1, t)),
        )
      }
    }

    /// Adds the low `rp.len()` limbs of `a_full[..tail_len] * bp[..rp.len()]` into `rp`, choosing
    /// zero-scratch schoolbook rows for short tails, rectangular `multiply` when its workspace is
    /// smaller than `low_product`, and Mulders `low_product` otherwise. Requires
    /// `1 <= tail_len <= rp.len()`, `a_full.len() == rp.len()`, `bp.len() == rp.len()`, and
    /// `scratch` holding at least `add_low_tail_need(rp.len(), tail_len, t)` limbs.
    const fn add_low_tail(
      rp: &mut [Limb],
      a_full: &[Limb],
      tail_len: usize,
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let len = rp.len();
      debug_assert!(
        tail_len >= 1 && tail_len <= len && a_full.len() == len && bp.len() == len,
        "invalid low tail lengths"
      );
      if tail_len < t.karatsuba || len < t.low_product {
        let mut i = 0;
        while i < tail_len {
          mul_limb_add(part_mut(rp, i, len - i), bp.split_at(len - i).0, a_full[i]);
          i += 1;
        }
        return;
      }
      let rect_need = tail_len
        .saturating_add(len)
        .saturating_add(multiply_need(len, tail_len, t));
      let low_need = len.saturating_add(low_product_need(len, t));
      if rect_need < low_need {
        let (prod, rest) = scratch.split_at_mut(tail_len + len);
        multiply(prod, bp, a_full.split_at(tail_len).0, rest, t);
        add_n(rp, prod.split_at(len).0);
      } else {
        let (low, rest) = scratch.split_at_mut(len);
        low_product(low, a_full, bp, rest, t);
        add_n(rp, low);
      }
    }

    /// At least the scratch limbs that `add_low_tail` touches for `len` result limbs and
    /// `tail_len` significant limbs in the first operand (`1 <= tail_len <= len`).
    const fn add_low_tail_need(len: usize, tail_len: usize, t: Thresholds) -> usize {
      if tail_len < t.karatsuba || len < t.low_product {
        0
      } else {
        let rect_need = tail_len
          .saturating_add(len)
          .saturating_add(multiply_need(len, tail_len, t));
        let low_need = len.saturating_add(low_product_need(len, t));
        smaller(rect_need, low_need)
      }
    }

    /// The low `rp.len()` limbs of `a_full[..an] * bp` by multiplying `bp` by pieces of `a_full`,
    /// where `a_full` has `rp.len()` limbs with zeros above `an`. Requires `bp.len() >= 1`,
    /// `2 * bp.len() <= rp.len()`, `bp.len() <= an <= rp.len()`, `an + bp.len() >= rp.len() + 2`,
    /// `rp` initially zeroed, and `scratch` holding at least
    /// `low_product_pieces_need(rp.len(), an, bp.len(), t)` limbs.
    const fn low_product_pieces(
      rp: &mut [Limb],
      a_full: &[Limb],
      an: usize,
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (n, bn) = (rp.len(), bp.len());
      debug_assert!(
        bn >= 1
          && bn.saturating_mul(2) <= n
          && bn <= an
          && an <= n
          && a_full.len() == n
          && an.saturating_add(bn) >= n.saturating_add(2),
        "invalid piecewise low product lengths"
      );
      multiply(rp.split_at_mut(2 * bn).0, a_full.split_at(bn).0, bp, scratch, t);
      let mut off = bn;
      while n - off >= 2 * bn {
        let (prod, rest) = scratch.split_at_mut(2 * bn);
        multiply(prod, bp, part(a_full, off, bn), rest, t);
        let top = part_mut(rp, off + bn, bn);
        let mut i = 0;
        while i < bn {
          top[i] = prod[bn + i];
          i += 1;
        }
        let carry = add_assign(part_mut(rp, off, 2 * bn), prod.split_at(bn).0);
        debug_assert!(!carry, "piecewise low product carried past chunk");
        off += bn;
      }
      // `an + bn >= n + 2` ensures `an > n - bn >= off`, and `bn <= n - off < 2 * bn`.
      let rem = n - off;
      if rem == bn {
        add_low_tail(
          part_mut(rp, off, bn),
          part(a_full, off, bn),
          an - off,
          bp,
          scratch,
          t,
        );
      } else {
        let lo_len = smaller(bn, an - off);
        debug_assert!(bn + lo_len > rem, "tail product shorter than remainder");
        {
          let (prod, rest) = scratch.split_at_mut(lo_len + bn);
          multiply(prod, bp, part(a_full, off, lo_len), rest, t);
          let top = part_mut(rp, off + bn, rem - bn);
          let mut i = 0;
          while i < rem - bn {
            top[i] = prod[bn + i];
            i += 1;
          }
          add_assign(part_mut(rp, off, rem), prod.split_at(bn).0);
        }
        if an > off + bn {
          let hi_rem = rem - bn;
          add_low_tail(
            part_mut(rp, off + bn, hi_rem),
            part(a_full, off + bn, hi_rem),
            an - (off + bn),
            bp.split_at(hi_rem).0,
            scratch,
            t,
          );
        }
      }
    }

    /// At least the scratch limbs that `low_product_pieces` touches for a low product of `n`
    /// limbs of operands with `an` and `bn` significant limbs (`an >= bn`, `2 * bn <= n`,
    /// `an + bn >= n + 2`).
    const fn low_product_pieces_need(n: usize, an: usize, bn: usize, t: Thresholds) -> usize {
      let mut need = multiply_need(bn, bn, t);
      if n >= bn.saturating_mul(3) {
        need = larger(
          need,
          bn.saturating_mul(2)
            .saturating_add(multiply_need(bn, bn, t)),
        );
      }
      let r = n % bn;
      if r == 0 {
        let off = n - bn;
        need = larger(need, add_low_tail_need(bn, an - off, t));
      } else {
        let off = n - bn - r;
        let lo_len = smaller(bn, an - off);
        need = larger(
          need,
          lo_len
            .saturating_add(bn)
            .saturating_add(multiply_need(bn, lo_len, t)),
        );
        if an > off + bn {
          need = larger(need, add_low_tail_need(r, an - (off + bn), t));
        }
      }
      need
    }

    /// The inverse of 3 modulo `2^B`, for exact division by 3 in Toom interpolation.
    const INVERSE_OF_3: Limb = inverse_of_odd_limb(3);

    /// The inverse of 5 modulo `2^B`, for exact division by 5 in Toom-4 interpolation.
    const INVERSE_OF_5: Limb = inverse_of_odd_limb(5);

    /// `acc = x - acc` over their common length, equal; the borrow out.
    const fn rsub_assign(acc: &mut [Limb], x: &[Limb]) -> bool {
      debug_assert!(acc.len() == x.len(), "operands differ in length");
      let mut borrow = false;
      let mut i = 0;
      while i < x.len() {
        let (partial, first) = x[i].overflowing_sub(acc[i]);
        let (limb, second) = partial.overflowing_sub(borrow as Limb);
        acc[i] = limb;
        borrow = first || second;
        i += 1;
      }
      borrow
    }

    /// Shifts `acc` right in place by `bits` bits, returning the bits shifted out of the bottom.
    /// Requires `0 < bits < B`.
    const fn shr_assign(acc: &mut [Limb], bits: u32) -> Limb {
      debug_assert!(bits > 0 && bits < Limb::BITS, "invalid shift amount");
      if acc.is_empty() {
        return 0;
      }
      let out = acc[0] & (Limb::MAX >> (Limb::BITS - bits));
      let mut i = 0;
      while i < acc.len() {
        let hi = if i + 1 < acc.len() { acc[i + 1] } else { 0 };
        acc[i] = (acc[i] >> bits) | (hi << (Limb::BITS - bits));
        i += 1;
      }
      out
    }

    /// `acc /= d` in place for an odd `d` that divides `acc`, with `inverse` its inverse modulo
    /// `2^B` (GMP's `mpn_divexact_1`).
    const fn divexact_limb(acc: &mut [Limb], d: Limb, inverse: Limb) {
      debug_assert!(
        d & 1 == 1 && d.wrapping_mul(inverse) == 1,
        "invalid exact divisor"
      );
      let mut borrow: Limb = 0;
      let mut i = 0;
      while i < acc.len() {
        let (diff, underflow) = acc[i].overflowing_sub(borrow);
        let q = diff.wrapping_mul(inverse);
        acc[i] = q;
        let (_, high) = $carrying_mul_add(q, d, 0, 0);
        // `high(q * d)` is at most `2^B - 2`, so adding `underflow` stays within `Limb`.
        borrow = high + underflow as Limb;
        i += 1;
      }
      debug_assert!(borrow == 0, "exact division left a borrow");
    }

    /// `acc -= x * m`, the borrow through the rest of `acc`; the borrow out of `acc`. Requires
    /// `x.len() <= acc.len()`.
    const fn mul_limb_sub(acc: &mut [Limb], x: &[Limb], m: Limb) -> bool {
      debug_assert!(x.len() <= acc.len(), "subtrahend longer than accumulator");
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < x.len() {
        let (low, high) = $carrying_mul_add(x[i], m, carry, 0);
        let (diff, borrow) = acc[i].overflowing_sub(low);
        acc[i] = diff;
        // `high == 2^B - 1` occurs only when `low == 0` (`borrow == false`), so `carry` fits.
        carry = high + borrow as Limb;
        i += 1;
      }
      let rest = acc.split_at_mut(x.len()).1;
      if carry == 0 {
        false
      } else if rest.is_empty() {
        true
      } else {
        sub_assign(rest, &[carry])
      }
    }

    /// `acc *= m` in place over its limbs; the carry limb.
    pub(crate) const fn scale_assign(acc: &mut [Limb], m: Limb) -> Limb {
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < acc.len() {
        (acc[i], carry) = $carrying_mul_add(acc[i], m, carry, 0);
        i += 1;
      }
      carry
    }

    /// Adds `coefficient` into `rp` starting at index `at`. Requires `at <= rp.len()`, any limbs
    /// of `coefficient` past `rp` to be zero, and the addition not to carry out of `rp`.
    const fn add_coefficient(rp: &mut [Limb], coefficient: &[Limb], at: usize) {
      debug_assert!(at <= rp.len(), "coefficient offset past product");
      let room = rp.len() - at;
      let used = smaller(coefficient.len(), room);
      let mut i = used;
      while i < coefficient.len() {
        debug_assert!(coefficient[i] == 0, "nonzero coefficient past product");
        i += 1;
      }
      let carry = add_assign(part_mut(rp, at, room), coefficient.split_at(used).0);
      debug_assert!(!carry, "coefficient addition overflowed");
    }

    /// Evaluates a four-part operand `x` of `3 * k + sx` limbs (`1 <= sx <= k`) at `point` (1 or 2)
    /// into `ep` and `|x(-point)|` into `em`, returning whether `x(-point) < 0`. `ep`, `em` and
    /// `tmp` each hold `k + 1` limbs.
    const fn toom4_evaluate_pm(
      ep: &mut [Limb],
      em: &mut [Limb],
      tmp: &mut [Limb],
      x: &[Limb],
      k: usize,
      point: u8,
    ) -> bool {
      let sx = x.len() - 3 * k;
      debug_assert!(
        ep.len() == k + 1 && em.len() == k + 1 && tmp.len() == k + 1 && sx >= 1 && sx <= k,
        "invalid Toom-4 evaluation lengths"
      );
      let (x0, x1, x2, x3) = (
        part(x, 0, k),
        part(x, k, k),
        part(x, 2 * k, k),
        part(x, 3 * k, sx),
      );
      if point == 1 {
        ep[k] = add_sum(ep.split_at_mut(k).0, x0, x2) as Limb;
        tmp[k] = add_sum(tmp.split_at_mut(k).0, x1, x3) as Limb;
      } else {
        let mut i = 0;
        while i < k {
          ep[i] = x2[i];
          i += 1;
        }
        ep[k] = 0;
        let shifted = shl_assign(ep, 2);
        debug_assert!(shifted == 0, "Toom-4 evaluation shift overflowed");
        let carried = add_assign(ep, x0);
        debug_assert!(!carried, "Toom-4 evaluation sum overflowed");
        i = 0;
        while i < sx {
          tmp[i] = x3[i];
          i += 1;
        }
        while i <= k {
          tmp[i] = 0;
          i += 1;
        }
        let shifted = shl_assign(tmp, 2);
        debug_assert!(shifted == 0, "Toom-4 evaluation shift overflowed");
        let carried = add_assign(tmp, x1);
        debug_assert!(!carried, "Toom-4 evaluation sum overflowed");
        let shifted = shl_assign(tmp, 1);
        debug_assert!(shifted == 0, "Toom-4 evaluation shift overflowed");
      }
      let negative = diff_abs(em, ep, tmp);
      let carried = add_assign(ep, tmp);
      debug_assert!(!carried, "Toom-4 evaluation sum overflowed");
      negative
    }

    /// Evaluates `2^3 * a(1/2) = 8 * x0 + 4 * x1 + 2 * x2 + x3` into `e` of `k + 1` limbs for a
    /// four-part operand `x` of `3 * k + sx` limbs.
    const fn toom4_evaluate_half(e: &mut [Limb], x: &[Limb], k: usize) {
      let sx = x.len() - 3 * k;
      debug_assert!(
        e.len() == k + 1 && sx >= 1 && sx <= k,
        "invalid Toom-4 half evaluation lengths"
      );
      let (x0, x1, x2, x3) = (
        part(x, 0, k),
        part(x, k, k),
        part(x, 2 * k, k),
        part(x, 3 * k, sx),
      );
      let mut i = 0;
      while i < k {
        e[i] = x0[i];
        i += 1;
      }
      e[k] = 0;
      let s1 = shl_assign(e, 1);
      let c1 = add_assign(e, x1);
      let s2 = shl_assign(e, 1);
      let c2 = add_assign(e, x2);
      let s3 = shl_assign(e, 1);
      let c3 = add_assign(e, x3);
      debug_assert!(
        s1 == 0 && !c1 && s2 == 0 && !c2 && s3 == 0 && !c3,
        "Toom-4 half evaluation overflowed"
      );
    }

    /// Interpolates a Toom-4 product in place in `rp[..6 * k + st]`, where `rp[..2 * k]` holds
    /// `v0`, `rp[2 * k..4 * k + 2]` holds `v1`, `rp[6 * k..]` holds `vinf`, and `points` holds
    /// `V2`, `VM2`, `VH` and `VM1` back-to-back (`2 * k + 2` limbs each).
    const fn interpolate_toom4(
      rp: &mut [Limb],
      points: &mut [Limb],
      k: usize,
      st: usize,
      neg2: bool,
      neg1: bool,
    ) {
      let m = 2 * k + 2;
      debug_assert!(
        k >= 1 && rp.len() == 6 * k + st && points.len() == 4 * m,
        "invalid Toom-4 interpolation lengths"
      );
      let (v2, pts) = points.split_at_mut(m);
      let (vm2, pts) = pts.split_at_mut(m);
      let (vh, vm1) = pts.split_at_mut(m);
      {
        let (v0, hi) = rp.split_at_mut(2 * k);
        let (v1, hi) = hi.split_at_mut(m);
        let vinf = hi.split_at(2 * k - 2).1;
        // Every subtraction is non-negative and every division exact for values above 4-bit limbs.
        let b1 = if neg1 {
          add_n(vm1, v1)
        } else {
          rsub_assign(vm1, v1)
        };
        let r1 = shr_assign(vm1, 1);
        let b2 = sub_assign(v1, vm1);
        let b3 = if neg2 {
          add_n(vm2, v2)
        } else {
          rsub_assign(vm2, v2)
        };
        let r2 = shr_assign(vm2, 1);
        let b4 = sub_assign(v2, vm2);
        let r3 = shr_assign(vm2, 1);
        debug_assert!(
          !b1 && r1 == 0 && !b2 && !b3 && r2 == 0 && !b4 && r3 == 0,
          "Toom-4 sign elimination overflowed"
        );
        let b5 = sub_assign(v1, v0);
        let b6 = sub_assign(v1, vinf);
        let b7 = sub_assign(v2, v0);
        let b8 = mul_limb_sub(v2, vinf, 64);
        let r4 = shr_assign(v2, 2);
        let b9 = sub_assign(v2, v1);
        debug_assert!(
          !b5 && !b6 && !b7 && !b8 && r4 == 0 && !b9,
          "Toom-4 even interpolation borrowed"
        );
        divexact_limb(v2, 3, INVERSE_OF_3);
        let b10 = sub_assign(v1, v2);
        let b11 = mul_limb_sub(vh, v0, 64);
        let b12 = mul_limb_sub(vh, v1, 16);
        let b13 = mul_limb_sub(vh, v2, 4);
        let b14 = sub_assign(vh, vinf);
        let r5 = shr_assign(vh, 1);
        debug_assert!(
          !b10 && !b11 && !b12 && !b13 && !b14 && r5 == 0,
          "Toom-4 half interpolation borrowed"
        );
        let b15 = sub_assign(vm2, vm1);
        divexact_limb(vm2, 3, INVERSE_OF_3);
        let b16 = sub_assign(vh, vm1);
        divexact_limb(vh, 3, INVERSE_OF_3);
        let c5 = scale_assign(vm1, 5);
        let b17 = sub_assign(vm1, vm2);
        let b18 = sub_assign(vm1, vh);
        divexact_limb(vm1, 3, INVERSE_OF_3);
        let b19 = sub_assign(vm2, vm1);
        divexact_limb(vm2, 5, INVERSE_OF_5);
        let b20 = sub_assign(vh, vm1);
        divexact_limb(vh, 5, INVERSE_OF_5);
        debug_assert!(
          !b15 && !b16 && c5 == 0 && !b17 && !b18 && !b19 && !b20,
          "Toom-4 odd interpolation borrowed"
        );
      }
      // `v0` ends at `2k`, `v1` at `4k + 2` and `vinf` starts at `6k`; zero the gap before adding.
      let mut i = 4 * k + 2;
      while i < 6 * k {
        rp[i] = 0;
        i += 1;
      }
      add_coefficient(rp, vh, k);
      add_coefficient(rp, vm1, 3 * k);
      add_coefficient(rp, v2, 4 * k);
      add_coefficient(rp, vm2, 5 * k);
    }

    /// `rp = ap * bp` by Toom-Cook 4-way (GMP's `mpn_toom44_mul`). Requires
    /// `ap.len() >= bp.len() > 3 * ap.len().div_ceil(4)`, `rp.len() == ap.len() + bp.len()`, and
    /// `scratch` holding at least `multiply_need(ap.len(), bp.len(), t)` limbs.
    const fn toom4(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (an, bn) = (ap.len(), bp.len());
      let k = an.div_ceil(4);
      let (s, tb) = (an - 3 * k, bn - 3 * k);
      debug_assert!(
        s > 0 && s <= k && tb > 0 && tb <= k && rp.len() == an + bn,
        "invalid Toom-4 lengths"
      );
      let m = 2 * k + 2;
      let (points, rest) = scratch.split_at_mut(4 * m);
      let (neg2, neg1) = {
        let (v2, pts) = points.split_at_mut(m);
        let (vm2, pts) = pts.split_at_mut(m);
        let (vh, vm1) = pts.split_at_mut(m);
        let neg2 = {
          let tmp = rest.split_at_mut(k + 1).0;
          let (apx, r1) = rp.split_at_mut(k + 1);
          let (amx, r2) = r1.split_at_mut(k + 1);
          let (bmx, r3) = r2.split_at_mut(k + 1);
          let bpx = part_mut(r3, k - 1, k + 1);
          toom4_evaluate_pm(apx, amx, tmp, ap, k, 2)
            != toom4_evaluate_pm(bpx, bmx, tmp, bp, k, 2)
        };
        multiply(v2, part(rp, 0, k + 1), part(rp, 4 * k + 2, k + 1), rest, t);
        multiply(vm2, part(rp, k + 1, k + 1), part(rp, 2 * k + 2, k + 1), rest, t);
        {
          let (apx, r1) = rp.split_at_mut(k + 1);
          let bpx = part_mut(r1, 3 * k + 1, k + 1);
          toom4_evaluate_half(apx, ap, k);
          toom4_evaluate_half(bpx, bp, k);
        }
        multiply(vh, part(rp, 0, k + 1), part(rp, 4 * k + 2, k + 1), rest, t);
        let neg1 = {
          let tmp = rest.split_at_mut(k + 1).0;
          let (apx, r1) = rp.split_at_mut(k + 1);
          let (amx, r2) = r1.split_at_mut(k + 1);
          let (bmx, r3) = r2.split_at_mut(k + 1);
          let bpx = part_mut(r3, k - 1, k + 1);
          toom4_evaluate_pm(apx, amx, tmp, ap, k, 1)
            != toom4_evaluate_pm(bpx, bmx, tmp, bp, k, 1)
        };
        multiply(vm1, part(rp, k + 1, k + 1), part(rp, 2 * k + 2, k + 1), rest, t);
        (neg2, neg1)
      };
      // `apx` stays below `2k`, `v1` fills `2k..4k + 2` and `bpx` starts at `4k + 2`.
      {
        let (low_rp, high_rp) = rp.split_at_mut(2 * k);
        let (v1, tail_rp) = high_rp.split_at_mut(m);
        multiply(v1, low_rp.split_at(k + 1).0, tail_rp.split_at(k + 1).0, rest, t);
      }
      multiply(rp.split_at_mut(2 * k).0, ap.split_at(k).0, bp.split_at(k).0, rest, t);
      multiply(part_mut(rp, 6 * k, s + tb), part(ap, 3 * k, s), part(bp, 3 * k, tb), rest, t);
      interpolate_toom4(rp, points, k, s + tb, neg2, neg1);
    }

    /// `rp = ap * ap` by Toom-Cook 4-way (GMP's `mpn_toom4_sqr`). Requires `ap.len() >= 10`,
    /// `rp.len() == 2 * ap.len()`, and `scratch` holding at least `square_need(ap.len(), t)` limbs.
    const fn square_toom4(rp: &mut [Limb], ap: &[Limb], scratch: &mut [Limb], t: Thresholds) {
      let n = ap.len();
      let k = n.div_ceil(4);
      let s = n - 3 * k;
      debug_assert!(
        n >= 10 && s > 0 && s <= k && rp.len() == 2 * n,
        "invalid Toom-4 square lengths"
      );
      let m = 2 * k + 2;
      let (points, rest) = scratch.split_at_mut(4 * m);
      {
        let (v2, pts) = points.split_at_mut(m);
        let (vm2, pts) = pts.split_at_mut(m);
        let (vh, vm1) = pts.split_at_mut(m);
        {
          let tmp = rest.split_at_mut(k + 1).0;
          let (apx, r1) = rp.split_at_mut(k + 1);
          toom4_evaluate_pm(apx, r1.split_at_mut(k + 1).0, tmp, ap, k, 2);
        }
        square(v2, rp.split_at(k + 1).0, rest, t);
        square(vm2, part(rp, k + 1, k + 1), rest, t);
        toom4_evaluate_half(rp.split_at_mut(k + 1).0, ap, k);
        square(vh, rp.split_at(k + 1).0, rest, t);
        {
          let tmp = rest.split_at_mut(k + 1).0;
          let (apx, r1) = rp.split_at_mut(k + 1);
          toom4_evaluate_pm(apx, r1.split_at_mut(k + 1).0, tmp, ap, k, 1);
        }
        square(vm1, part(rp, k + 1, k + 1), rest, t);
      }
      {
        let (low_rp, high_rp) = rp.split_at_mut(2 * k);
        square(high_rp.split_at_mut(m).0, low_rp.split_at(k + 1).0, rest, t);
      }
      square(rp.split_at_mut(2 * k).0, ap.split_at(k).0, rest, t);
      square(part_mut(rp, 6 * k, 2 * s), part(ap, 3 * k, s), rest, t);
      interpolate_toom4(rp, points, k, 2 * s, false, false);
    }

    /// Evaluates a three-part operand `x` of `2 * k + sx` limbs (`1 <= sx <= k`) at `point` (`-1`,
    /// `1` or `2`) into `out` (`k + 1` limbs), returning whether `x(-1) < 0` for `point == -1`.
    /// Requires `tmp` to hold `k + 1` limbs when `point == -1`.
    const fn toom3_evaluate(
      out: &mut [Limb],
      tmp: &mut [Limb],
      x: &[Limb],
      k: usize,
      point: i8,
    ) -> bool {
      let sx = x.len() - 2 * k;
      debug_assert!(
        out.len() == k + 1 && sx >= 1 && sx <= k,
        "invalid Toom-3 evaluation lengths"
      );
      let (x0, x1, x2) = (part(x, 0, k), part(x, k, k), part(x, 2 * k, sx));
      if point == 1 {
        out[k] = add_sum(out.split_at_mut(k).0, x0, x1) as Limb;
        let carried = add_assign(out, x2);
        debug_assert!(!carried, "Toom-3 evaluation sum overflowed");
        false
      } else if point == -1 {
        debug_assert!(tmp.len() == k + 1, "invalid Toom-3 temp length");
        tmp[k] = add_sum(tmp.split_at_mut(k).0, x0, x2) as Limb;
        diff_abs(out, tmp, x1)
      } else {
        let mut i = 0;
        while i < sx {
          out[i] = x2[i];
          i += 1;
        }
        while i <= k {
          out[i] = 0;
          i += 1;
        }
        let s1 = shl_assign(out, 1);
        let c1 = add_assign(out, x1);
        let s2 = shl_assign(out, 1);
        let c2 = add_assign(out, x0);
        debug_assert!(
          s1 == 0 && !c1 && s2 == 0 && !c2,
          "Toom-3 evaluation overflowed"
        );
        false
      }
    }

    /// Interpolates a Toom-3 product in place in `rp[..4 * k + st]`, where `rp[..2 * k]` holds
    /// `v0`, `rp[4 * k..]` holds `vinf`, and `points` holds `W0 = vm1`, `W1 = v1` and `W2 = v2`
    /// back-to-back (`2 * k + 2` limbs each), using Bodrato's sequence.
    const fn interpolate_toom3(
      rp: &mut [Limb],
      points: &mut [Limb],
      k: usize,
      st: usize,
      negative: bool,
    ) {
      let m = 2 * k + 2;
      debug_assert!(
        k >= 1 && rp.len() == 4 * k + st && points.len() == 3 * m,
        "invalid Toom-3 interpolation lengths"
      );
      let (w0, pts) = points.split_at_mut(m);
      let (w1, w2) = pts.split_at_mut(m);
      {
        let (v0, hi) = rp.split_at(2 * k);
        let vinf = hi.split_at(2 * k).1;
        // Every subtraction is non-negative and every division exact for values above 3-bit limbs.
        let b1 = if negative {
          add_n(w2, w0)
        } else {
          sub_assign(w2, w0)
        };
        divexact_limb(w2, 3, INVERSE_OF_3);
        let b2 = if negative {
          add_n(w0, w1)
        } else {
          rsub_assign(w0, w1)
        };
        let r1 = shr_assign(w0, 1);
        let b3 = sub_assign(w1, v0);
        let b4 = sub_assign(w2, w1);
        let r2 = shr_assign(w2, 1);
        let b5 = sub_assign(w1, w0);
        let b6 = sub_assign(w1, vinf);
        let b7 = sub_assign(w2, vinf);
        let b8 = sub_assign(w2, vinf);
        let b9 = sub_assign(w0, w2);
        debug_assert!(
          !b1 && !b2 && r1 == 0 && !b3 && !b4 && r2 == 0 && !b5 && !b6 && !b7 && !b8 && !b9,
          "Toom-3 interpolation borrowed"
        );
      }
      let mut i = 2 * k;
      while i < 4 * k {
        rp[i] = 0;
        i += 1;
      }
      add_coefficient(rp, w0, k);
      add_coefficient(rp, w1, 2 * k);
      add_coefficient(rp, w2, 3 * k);
    }

    /// `rp = ap * bp` by Toom-Cook 3-way (GMP's `mpn_toom33_mul`). Requires
    /// `ap.len() >= bp.len() > 2 * ap.len().div_ceil(3)`, `rp.len() == ap.len() + bp.len()`, and
    /// `scratch` holding at least `multiply_need(ap.len(), bp.len(), t)` limbs.
    const fn toom3(
      rp: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (an, bn) = (ap.len(), bp.len());
      let k = an.div_ceil(3);
      let (s, tb) = (an - 2 * k, bn - 2 * k);
      debug_assert!(
        s > 0 && s <= k && tb > 0 && tb <= k && rp.len() == an + bn,
        "invalid Toom-3 lengths"
      );
      let m = 2 * k + 2;
      let (points, rest) = scratch.split_at_mut(3 * m);
      let negative = {
        let (w0, pts) = points.split_at_mut(m);
        let (w1, w2) = pts.split_at_mut(m);
        let neg = {
          let (ea, r1) = rp.split_at_mut(k + 1);
          let (eb, r2) = r1.split_at_mut(k + 1);
          let tmp = r2.split_at_mut(k + 1).0;
          toom3_evaluate(ea, tmp, ap, k, -1) != toom3_evaluate(eb, tmp, bp, k, -1)
        };
        multiply(w0, part(rp, 0, k + 1), part(rp, k + 1, k + 1), rest, t);
        {
          let mut none: [Limb; 0] = [];
          let (ea, r1) = rp.split_at_mut(k + 1);
          let eb = r1.split_at_mut(k + 1).0;
          toom3_evaluate(ea, &mut none, ap, k, 1);
          toom3_evaluate(eb, &mut none, bp, k, 1);
        }
        multiply(w1, part(rp, 0, k + 1), part(rp, k + 1, k + 1), rest, t);
        {
          let mut none: [Limb; 0] = [];
          let (ea, r1) = rp.split_at_mut(k + 1);
          let eb = r1.split_at_mut(k + 1).0;
          toom3_evaluate(ea, &mut none, ap, k, 2);
          toom3_evaluate(eb, &mut none, bp, k, 2);
        }
        multiply(w2, part(rp, 0, k + 1), part(rp, k + 1, k + 1), rest, t);
        neg
      };
      multiply(
        part_mut(rp, 4 * k, s + tb),
        part(ap, 2 * k, s),
        part(bp, 2 * k, tb),
        rest,
        t,
      );
      multiply(rp.split_at_mut(2 * k).0, ap.split_at(k).0, bp.split_at(k).0, rest, t);
      interpolate_toom3(rp, points, k, s + tb, negative);
    }

    /// `rp = ap * ap` by Toom-Cook 3-way (GMP's `mpn_toom3_sqr`). Requires `ap.len() >= 5`,
    /// `rp.len() == 2 * ap.len()`, and `scratch` holding at least `square_need(ap.len(), t)` limbs.
    const fn square_toom3(rp: &mut [Limb], ap: &[Limb], scratch: &mut [Limb], t: Thresholds) {
      let n = ap.len();
      let k = n.div_ceil(3);
      let s = n - 2 * k;
      debug_assert!(
        n >= 5 && s > 0 && s <= k && rp.len() == 2 * n,
        "invalid Toom-3 square lengths"
      );
      let m = 2 * k + 2;
      let (points, rest) = scratch.split_at_mut(3 * m);
      {
        let (w0, pts) = points.split_at_mut(m);
        let (w1, w2) = pts.split_at_mut(m);
        {
          let (ea, r1) = rp.split_at_mut(k + 1);
          toom3_evaluate(ea, r1.split_at_mut(k + 1).0, ap, k, -1);
        }
        square(w0, rp.split_at(k + 1).0, rest, t);
        {
          let mut none: [Limb; 0] = [];
          toom3_evaluate(rp.split_at_mut(k + 1).0, &mut none, ap, k, 1);
        }
        square(w1, rp.split_at(k + 1).0, rest, t);
        {
          let mut none: [Limb; 0] = [];
          toom3_evaluate(rp.split_at_mut(k + 1).0, &mut none, ap, k, 2);
        }
        square(w2, rp.split_at(k + 1).0, rest, t);
      }
      square(part_mut(rp, 4 * k, 2 * s), part(ap, 2 * k, s), rest, t);
      square(rp.split_at_mut(2 * k).0, ap.split_at(k).0, rest, t);
      interpolate_toom3(rp, points, k, 2 * s, false);
    }

    /// At least the scratch that `multiply` and `square` use for operands of at most `n` limbs
    /// each, at the thresholds of `THRESHOLDS`: none below the Karatsuba threshold, and three
    /// times `n` from it. A closed form, which the compiler evaluates for every width that a build
    /// names; the tests check it against every pair of lengths. It saturates where it would leave
    /// `usize`.
    const fn product_bound(n: usize, t: Thresholds) -> usize {
      if n < smaller(t.karatsuba, t.square_karatsuba) {
        0
      } else {
        n.saturating_mul(3)
      }
    }

    /// A trimmed operand with a virtual magnitude for negative inputs.
    #[inline]
    pub(crate) const fn operand_view<const N: usize>(
      value: &[Limb; N], signed: bool,
    ) -> MagSlice<'_, true> {
      if limbs_fill(value, signed) == 0 {
        return MagSlice::plain(trim(value));
      }
      let mut first_nz = 0;
      while first_nz < N && value[first_nz] == 0 {
        first_nz += 1;
      }
      let mut len = first_nz + 1;
      let mut i = N;
      while i > first_nz + 1 {
        if value[i - 1] != Limb::MAX {
          len = i;
          break;
        }
        i -= 1;
      }
      MagSlice {
        limbs: value.split_at(len).0,
        neg: true,
        first_nz,
      }
    }

    /// A negative magnitude needs a contiguous copy only at a recursive kernel.
    /// The full low product reads through N, including the zero extension.
    const fn product_copy_len(a: MagSlice<'_, true>, full: bool, n: usize) -> usize {
      if !a.neg { 0 } else if full { n } else { a.len() }
    }

    const fn product_operand<'a>(
      raw: &'a [Limb], a: MagSlice<'_, true>, copy: &'a mut [Limb],
    ) -> &'a [Limb] {
      if !a.neg {
        return raw;
      }
      // The view has already located the end of the carry chain. Write
      // the magnitude and its padding in one pass.
      debug_assert!(a.first_nz < a.len() && a.len() <= copy.len());
      clear(copy.split_at_mut(a.first_nz).0);
      copy[a.first_nz] = raw[a.first_nz].wrapping_neg();
      let mut i = a.first_nz + 1;
      while i < a.len() {
        copy[i] = !raw[i];
        i += 1;
      }
      clear(copy.split_at_mut(i).1);
      copy
    }

    /// Rows use the magnitude views even on the fallback for an unrepresentable
    /// scratch layout. A missing high half truncates each row at N.
    const fn magnitude_rows<const N: usize>(
      low: &mut [Limb; N], mut high: Option<&mut [Limb; N]>,
      a: MagSlice<'_, true>, b: MagSlice<'_, true>,
    ) -> bool {
      let mut overflow = high.is_none() && a.len().saturating_add(b.len()) >= N.saturating_add(2);
      let mut i = 0;
      while i < a.len() {
        let x = a.limb(i);
        let mut carry = 0;
        let mut j = 0;
        while j < b.len() && i + j < N {
          (low[i + j], carry) = $carrying_mul_add(x, b.limb(j), carry, low[i + j]);
          j += 1;
        }
        if i + j < N {
          low[i + j] = carry;
        } else if let Some(ref mut hi) = high {
          while j < b.len() {
            let k = i + j - N;
            (hi[k], carry) = $carrying_mul_add(x, b.limb(j), carry, hi[k]);
            j += 1;
          }
          hi[i + j - N] = carry;
        } else {
          overflow |= carry != 0;
        }
        i += 1;
      }
      overflow
    }

    /// For a truncated product the kernel needs at most 4N limbs. A split
    /// result needs at most 2N for a contiguous product and 3N scratch.
    /// Each negative input adds at most N to either layout.
    const fn direct_mul_bound(n: usize, wide: bool, signed: bool) -> usize {
      if n < THRESHOLDS.karatsuba {
        return 0;
      }
      let product = if wide {
        n.saturating_mul(2).saturating_add(product_bound(n, THRESHOLDS))
      } else {
        overflowing_mul_bound(n, THRESHOLDS)
      };
      product.saturating_add(if signed { n.saturating_mul(2) } else { 0 })
    }

    const fn direct_mul_arrays(n: usize, wide: bool, signed: bool) -> usize {
      if n < THRESHOLDS.karatsuba { 0 } else { 4 + wide as usize + 2 * signed as usize }
    }

    const fn direct_mul_need(
      a: MagSlice<'_, true>, b: MagSlice<'_, true>, n: usize, wide: bool,
    ) -> usize {
      let (la, lb) = (a.len(), b.len());
      if smaller(la, lb) < THRESHOLDS.karatsuba {
        return 0;
      }
      let sum = la.saturating_add(lb);
      let full = !wide && sum > n.saturating_add(1);
      let kernel = if wide {
        let extra = if sum > n { sum } else { 0 };
        extra.saturating_add(multiply_need(la, lb, THRESHOLDS))
      } else {
        overflowing_mul_need(la, lb, n, THRESHOLDS)
      };
      kernel.saturating_add(product_copy_len(a, full, n))
        .saturating_add(product_copy_len(b, full, n))
    }

    /// Both outputs must be zeroed. Recursive calls overwrite only their live prefixes.
    const fn direct_mul_in<const N: usize>(
      low: &mut [Limb; N], high: Option<&mut [Limb; N]>,
      raw: (&[Limb; N], &[Limb; N]), a: MagSlice<'_, true>, b: MagSlice<'_, true>,
      work: &mut [Limb],
    ) -> bool {
      debug_assert!(work.len() >= direct_mul_need(a, b, N, high.is_some()));
      let (la, lb) = (a.len(), b.len());
      let sum = la + lb;
      let full = high.is_none() && sum > N + 1;
      let (ac, rest) = work.split_at_mut(product_copy_len(a, full, N));
      let (bc, rest) = rest.split_at_mut(product_copy_len(b, full, N));
      let ap = product_operand(raw.0, a, ac);
      let bp = product_operand(raw.1, b, bc);
      if let Some(hi) = high {
        let (x, y) = (ap.split_at(la).0, bp.split_at(lb).0);
        if sum <= N {
          multiply(low.split_at_mut(sum).0, x, y, rest, THRESHOLDS);
        } else {
          let (product, scratch) = rest.split_at_mut(sum);
          multiply(product, x, y, scratch, THRESHOLDS);
          copy_limbs(low, product.split_at(N).0);
          copy_limbs(hi.split_at_mut(sum - N).0, product.split_at(N).1);
        }
        false
      } else {
        overflowing_mul_in_into(low, ap, bp, la, lb, rest, THRESHOLDS)
      }
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn mul_arrays_into<const N: usize, const K: usize>(
      low: &mut [Limb; N], high: Option<&mut [Limb; N]>,
      raw: (&[Limb; N], &[Limb; N]), a: MagSlice<'_, true>, b: MagSlice<'_, true>,
    ) -> bool {
      let mut buf = [[0; N]; K];
      direct_mul_in(low, high, raw, a, b, buf.as_flattened_mut())
    }

    #[inline(never)]
    const fn mul_local_into<const N: usize>(
      low: &mut [Limb; N], high: Option<&mut [Limb; N]>,
      raw: (&[Limb; N], &[Limb; N]), a: MagSlice<'_, true>, b: MagSlice<'_, true>,
    ) -> bool {
      direct_mul_in(low, high, raw, a, b, &mut [0; PRODUCT_LIMBS])
    }

    /// The caller zeroes the destinations before either the rows or the recursive kernel.
    #[inline]
    const fn mul_on_stack<const N: usize, const K: usize>(
      low: &mut [Limb; N], high: Option<&mut [Limb; N]>,
      raw: (&[Limb; N], &[Limb; N]), a: MagSlice<'_, true>, b: MagSlice<'_, true>,
    ) -> bool {
      if const { N < THRESHOLDS.karatsuba } || smaller(a.len(), b.len()) < THRESHOLDS.karatsuba {
        return magnitude_rows(low, high, a, b);
      }
      if const { cfg!(target_pointer_width = "16") || K.saturating_mul(N) > PRODUCT_LIMBS } {
        let need = direct_mul_need(a, b, N, high.is_some());
        if need <= PRODUCT_LIMBS {
          return mul_local_into(low, high, raw, a, b);
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const {
        arrays_fit_object(K, N)
          && K.saturating_mul(N).saturating_mul(LIMB_BYTES) <= $crate::TABLE_BUDGET
      } {
        return mul_arrays_into::<N, K>(low, high, raw, a, b);
      }
      magnitude_rows(low, high, a, b)
    }

    #[inline]
    fn direct_mul<const N: usize, const WIDE: bool, const SIGNED: bool>(
      low: &mut [Limb; N], mut high: Option<&mut [Limb; N]>,
      raw: (&[Limb; N], &[Limb; N]), a: MagSlice<'_, true>, b: MagSlice<'_, true>, place: Work,
    ) -> bool {
      const {
        let capacity = direct_mul_arrays(N, WIDE, SIGNED).saturating_mul(N);
        assert!(direct_mul_bound(N, WIDE, SIGNED) <= capacity);
      }
      debug_assert!(WIDE == high.is_some());
      clear(low);
      if let Some(ref mut hi) = high {
        clear(&mut hi[..]);
      }
      if a.is_zero() || b.is_zero() {
        return false;
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(direct_mul_arrays(N, WIDE, SIGNED), N) }
        && smaller(a.len(), b.len()) >= THRESHOLDS.karatsuba
      {
        let need = direct_mul_need(a, b, N, WIDE);
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| direct_mul_in(low, high, raw, a, b, work));
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      if WIDE {
        if SIGNED {
          mul_on_stack::<N, 7>(low, high, raw, a, b)
        } else {
          mul_on_stack::<N, 5>(low, high, raw, a, b)
        }
      } else {
        debug_assert!(SIGNED);
        mul_on_stack::<N, 6>(low, high, raw, a, b)
      }
    }

    /// Convert a truncated magnitude in place. A nonzero signed result must
    /// keep the requested sign, including the one representable negative minimum.
    const fn finish_product<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], carried: bool, negative: bool, bits: u32, saturate: bool,
    ) -> bool {
      if negative {
        negate_in_place(out);
      }
      let overflow = carried || if SIGNED {
        !limbs_fit_bits(out, bits, true)
          || (limbs_fill(out, true) != 0) != negative && !is_zero(out)
      } else {
        !fits_bits(out, bits)
      };
      if saturate && overflow {
        bound_into(out, bits, SIGNED, !negative);
      } else {
        extend_assign(out, bits, SIGNED);
      }
      overflow
    }

    /// Total products only. A saturation proved by the lengths takes no scratch.
    #[inline]
    pub(crate) fn product_into_at<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
      saturate: bool, place: Work,
    ) -> bool {
      let a = operand_view(lhs, SIGNED);
      let b = operand_view(rhs, SIGNED);
      let negative = a.neg != b.neg;
      if saturate && N >= LENGTHS_FROM && !a.is_zero() && !b.is_zero() {
        let sum = a.bit_length() as u64 + b.bit_length() as u64;
        // At the negative limit equality is possible only for two powers of two.
        if sum >= bits as u64 + 2 || (SIGNED && sum > bits as u64
          && (!negative || a.exponent_of_two().is_none() || b.exponent_of_two().is_none())) {
          bound_into(out, bits, SIGNED, !negative);
          return true;
        }
      }
      let carried = if SIGNED {
        direct_mul::<N, false, true>(out, None, (lhs, rhs), a, b, place)
      } else {
        overflowing_mul_sized_into_at::<N, false>(out, lhs, rhs, a.len(), b.len(), place)
      };
      finish_product::<N, SIGNED>(out, carried, negative, bits, saturate)
    }

    /// Copies a computed magnitude region into zeroed `out`, restores sign if `negative`,
    /// and extends to `bits` bits.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn finish_region_into<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      src: &[Limb],
      negative: bool,
      bits: u32,
    ) {
      copy_limbs(out.split_at_mut(src.len()).0, src);
      if negative {
        negate_in_place(out);
      }
      extend_assign(out, bits, SIGNED);
    }

    /// Decides a checked or forwarded product by operand bit lengths before any result allocation.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn decide_product<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> $crate::int::ProductDecision {
      use $crate::int::ProductDecision;
      let a = operand_view(lhs, SIGNED);
      let b = operand_view(rhs, SIGNED);
      if a.is_zero() || b.is_zero() {
        return ProductDecision::Zero;
      }
      let s = a.bit_length() as u64 + b.bit_length() as u64;
      if !SIGNED {
        if s <= bits as u64 {
          ProductDecision::Fits
        } else if s >= bits as u64 + 2 {
          ProductDecision::Overflows
        } else {
          ProductDecision::Open
        }
      } else if s < bits as u64 {
        ProductDecision::Fits
      } else if s >= bits as u64 + 2 {
        ProductDecision::Overflows
      } else if s == bits as u64 + 1 {
        if a.neg != b.neg && a.exponent_of_two().is_some() && b.exponent_of_two().is_some() {
          ProductDecision::Min
        } else {
          ProductDecision::Overflows
        }
      } else {
        ProductDecision::Open
      }
    }

    const fn magnitude_rows_slice(
      out: &mut [Limb],
      a: MagSlice<'_, true>,
      b: MagSlice<'_, true>,
    ) -> bool {
      let n = out.len();
      let mut overflow = a.len().saturating_add(b.len()) >= n.saturating_add(2);
      let mut i = 0;
      while i < a.len() {
        let x = a.limb(i);
        let mut carry = 0;
        let mut j = 0;
        while j < b.len() && i + j < n {
          (out[i + j], carry) = $carrying_mul_add(x, b.limb(j), carry, out[i + j]);
          j += 1;
        }
        if i + j < n {
          out[i + j] = carry;
        } else {
          overflow |= carry != 0;
        }
        i += 1;
      }
      overflow
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_product_bound(n: usize, signed: bool) -> usize {
      n.saturating_add(direct_mul_bound(n, false, signed))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_product_arrays(n: usize, signed: bool) -> usize {
      1 + direct_mul_arrays(n, false, signed)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_product_need(a: MagSlice<'_, true>, b: MagSlice<'_, true>, n: usize) -> usize {
      let (la, lb) = (a.len(), b.len());
      let rn = smaller(n, la.saturating_add(lb));
      let kernel = if smaller(la, lb) < THRESHOLDS.karatsuba {
        0
      } else if la.saturating_add(lb) <= n {
        multiply_need(la, lb, THRESHOLDS)
          .saturating_add(product_copy_len(a, false, n))
          .saturating_add(product_copy_len(b, false, n))
      } else {
        direct_mul_need(a, b, n, false)
      };
      rn.saturating_add(kernel)
    }

    /// Computes an open product in `work` and passes it to `publish`. Requires nonzero operands.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[track_caller]
    fn open_product_in<const N: usize, const SIGNED: bool, R>(
      body: OpenProductBody<'_, N, SIGNED>,
      work: &mut [Limb],
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let OpenProductBody {
        lhs,
        rhs,
        a,
        b,
        bits,
        checked,
      } = body;
      debug_assert!(
        !a.is_zero() && !b.is_zero(),
        "open_product_in requires nonzero operands"
      );
      let (la, lb) = (a.len(), b.len());
      let rn = smaller(N, la + lb);
      let negative = a.neg != b.neg;
      let (prod, rest) = work.split_at_mut(rn);
      let carried = if smaller(la, lb) < THRESHOLDS.karatsuba {
        magnitude_rows_slice(prod, a, b)
      } else if la + lb <= N {
        let (ac, rest) = rest.split_at_mut(product_copy_len(a, false, N));
        let (bc, scratch) = rest.split_at_mut(product_copy_len(b, false, N));
        let ap = product_operand(lhs, a, ac);
        let bp = product_operand(rhs, b, bc);
        multiply(
          prod,
          ap.split_at(la).0,
          bp.split_at(lb).0,
          scratch,
          THRESHOLDS,
        );
        false
      } else {
        let Some(prod_arr) = prod.first_chunk_mut::<N>() else {
          unreachable!();
        };
        direct_mul_in(prod_arr, None, (lhs, rhs), a, b, rest)
      };
      let (overflow, needs_finish) = if let Some(prod_arr) = prod.first_chunk_mut::<N>() {
        (
          finish_product::<N, SIGNED>(prod_arr, carried, negative, bits, false),
          false,
        )
      } else {
        debug_assert!(!carried);
        let over = if SIGNED {
          let len = slice_significant(prod);
          let trimmed = prod.split_at(len).0;
          let p_bits = slice_bits(trimmed);
          if negative {
            p_bits > bits
              || (p_bits == bits && MagSlice::<false>::plain(trimmed).exponent_of_two().is_none())
          } else {
            p_bits >= bits
          }
        } else {
          slice_bits(prod) > bits
        };
        (over, negative || over)
      };
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_mul();
      }
      Some(publish(prod, needs_finish, negative))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct OpenProductRegion<const SIGNED: bool>;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize, const SIGNED: bool> Region<N> for OpenProductRegion<SIGNED> {
      const ARRAYS: usize = open_product_arrays(N, SIGNED);
      const BOUND: usize = open_product_bound(N, SIGNED);
      const BUDGETED: bool = <Self as Region<N>>::ARRAYS > 1;
      const BUDGET_LIMBS: usize = <Self as Region<N>>::ARRAYS.saturating_mul(N);
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    #[track_caller]
    fn open_product_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, true>,
      b: MagSlice<'_, true>,
      bits: u32,
      checked: bool,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let mut out = [0; N];
      let carried = magnitude_rows(&mut out, None, a, b);
      let negative = a.neg != b.neg;
      let overflow = finish_product::<N, SIGNED>(&mut out, carried, negative, bits, false);
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_mul();
      }
      Some(publish(&out, false, negative))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct OpenProductBody<'a, const N: usize, const SIGNED: bool> {
      lhs: &'a [Limb; N],
      rhs: &'a [Limb; N],
      a: MagSlice<'a, true>,
      b: MagSlice<'a, true>,
      bits: u32,
      checked: bool,
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize, const SIGNED: bool, R, P: FnOnce(&[Limb], bool, bool) -> R>
      RegionBody<P, Option<R>> for OpenProductBody<'_, N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(self, work: &mut [Limb], _: Thresholds, _: usize, publish: P) -> Option<R> {
        open_product_in::<N, SIGNED, R>(self, work, publish)
      }
    }

    /// Computes an open product (where bit lengths did not decide overflow) inside working space,
    /// lending the region to `publish` only when accepted or after overflow forwarding returns.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    #[track_caller]
    pub(crate) fn open_product_at_with<const N: usize, const SIGNED: bool, R>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      checked: bool,
      place: Work,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let a = operand_view(lhs, SIGNED);
      let b = operand_view(rhs, SIGNED);
      match with_region::<N, OpenProductRegion<SIGNED>, _, _, _>(
        place,
        publish,
        |_, _| open_product_need(a, b, N),
        OpenProductBody::<N, SIGNED> {
          lhs,
          rhs,
          a,
          b,
          bits,
          checked,
        },
      ) {
        Ok(out) => out,
        Err(publish) => open_product_single::<N, SIGNED, R>(a, b, bits, checked, publish),
      }
    }

    /// Multiplies `acc` by `rhs` in place using `work`. Requires nonzero operands.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[track_caller]
    fn mul_assign_in_work<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
      work: &mut [Limb],
    ) {
      let (overflow, rn, needs_finish, negative) = {
        let a = operand_view(&*acc, SIGNED);
        let b = operand_view(rhs, SIGNED);
        debug_assert!(
          !a.is_zero() && !b.is_zero(),
          "mul_assign_in_work requires nonzero operands"
        );
        let (la, lb) = (a.len(), b.len());
        let rn = smaller(N, la + lb);
        let negative = a.neg != b.neg;
        let (prod, rest) = work.split_at_mut(rn);
        let carried = if smaller(la, lb) < THRESHOLDS.karatsuba {
          magnitude_rows_slice(prod, a, b)
        } else if la + lb <= N {
          let (ac, rest) = rest.split_at_mut(product_copy_len(a, false, N));
          let (bc, scratch) = rest.split_at_mut(product_copy_len(b, false, N));
          let ap = product_operand(&*acc, a, ac);
          let bp = product_operand(rhs, b, bc);
          multiply(
            prod,
            ap.split_at(la).0,
            bp.split_at(lb).0,
            scratch,
            THRESHOLDS,
          );
          false
        } else {
          let Some(prod_arr) = prod.first_chunk_mut::<N>() else {
            unreachable!();
          };
          direct_mul_in(prod_arr, None, (&*acc, rhs), a, b, rest)
        };
        let (overflow, needs_finish) = if let Some(prod_arr) = prod.first_chunk_mut::<N>() {
          (
            finish_product::<N, SIGNED>(prod_arr, carried, negative, bits, false),
            false,
          )
        } else {
          debug_assert!(!carried);
          let over = if SIGNED {
            let len = slice_significant(prod);
            let trimmed = prod.split_at(len).0;
            let p_bits = slice_bits(trimmed);
            if negative {
              p_bits > bits
                || (p_bits == bits
                  && MagSlice::<false>::plain(trimmed).exponent_of_two().is_none())
            } else {
              p_bits >= bits
            }
          } else {
            slice_bits(prod) > bits
          };
          (over, negative || over)
        };
        (overflow, rn, needs_finish, negative)
      };
      if overflow {
        match mode {
          $crate::int::AssignMode::Forward => {
            $crate::integer::arithmetic::overflow::forward_mul();
          }
          $crate::int::AssignMode::Saturating => {
            bound_into(acc, bits, SIGNED, !negative);
            return;
          }
          $crate::int::AssignMode::Wrapping => {}
        }
      }
      let prod = work.split_at(rn).0;
      copy_limbs(acc.split_at_mut(rn).0, prod);
      clear(acc.split_at_mut(rn).1);
      if needs_finish {
        if negative {
          negate_in_place(acc);
        }
        extend_assign(acc, bits, SIGNED);
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn mul_assign_single<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut out = [0; N];
      let overflow = {
        let a = operand_view(&*acc, SIGNED);
        let b = operand_view(rhs, SIGNED);
        let carried = magnitude_rows(&mut out, None, a, b);
        let negative = a.neg != b.neg;
        finish_product::<N, SIGNED>(
          &mut out,
          carried,
          negative,
          bits,
          matches!(mode, $crate::int::AssignMode::Saturating),
        )
      };
      if overflow && matches!(mode, $crate::int::AssignMode::Forward) {
        $crate::integer::arithmetic::overflow::forward_mul();
      }
      *acc = out;
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    struct MulAssignBody<'a, const N: usize, const SIGNED: bool> {
      rhs: &'a [Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    impl<const N: usize, const SIGNED: bool> RegionBody<&mut [Limb; N], ()>
      for MulAssignBody<'_, N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(self, work: &mut [Limb], _: Thresholds, _: usize, acc: &mut [Limb; N]) {
        mul_assign_in_work::<N, SIGNED>(acc, self.rhs, self.bits, self.mode, work);
      }
    }

    /// Multiplies `acc` by `rhs` in place under `mode`, computing in a working-space region for
    /// wide heap operands so a panicking overflow leaves `acc` unchanged and no width array is
    /// placed on the stack.
    #[inline]
    #[track_caller]
    pub(crate) fn mul_assign_at<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) {
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { N.saturating_mul(LIMB_BYTES) > BOX_INLINE_BYTES } {
        use $crate::int::{AssignMode, ProductDecision};
        match mode {
          AssignMode::Forward => match decide_product::<N, SIGNED>(acc, rhs, bits) {
            ProductDecision::Zero => {
              clear(acc);
              return;
            }
            ProductDecision::Min => {
              bound_into(acc, bits, SIGNED, false);
              return;
            }
            ProductDecision::Overflows => {
              $crate::integer::arithmetic::overflow::forward_mul();
            }
            ProductDecision::Fits | ProductDecision::Open => {}
          },
          AssignMode::Saturating => match decide_product::<N, SIGNED>(acc, rhs, bits) {
            ProductDecision::Zero => {
              clear(acc);
              return;
            }
            ProductDecision::Min => {
              bound_into(acc, bits, SIGNED, false);
              return;
            }
            ProductDecision::Overflows => {
              let negative = SIGNED && (limbs_fill(acc, true) != limbs_fill(rhs, true));
              bound_into(acc, bits, SIGNED, !negative);
              return;
            }
            ProductDecision::Fits | ProductDecision::Open => {}
          },
          AssignMode::Wrapping => {
            if is_zero(acc) || is_zero(rhs) {
              clear(acc);
              return;
            }
          }
        }
        let (a_len, a_neg, a0, b_len, b_neg, b0, need) = {
          let a = operand_view(&*acc, SIGNED);
          let b = operand_view(rhs, SIGNED);
          (
            a.len(),
            a.neg,
            if a.len() > 0 { a.limb(0) } else { 0 },
            b.len(),
            b.neg,
            if b.len() > 0 { b.limb(0) } else { 0 },
            open_product_need(a, b, N),
          )
        };
        if a_len == 1 && b_len == 1 {
          let (lo, hi) = $carrying_mul_add(a0, b0, 0, 0);
          let negative = a_neg != b_neg;
          let mag_bits = if hi != 0 {
            Limb::BITS + (Limb::BITS - hi.leading_zeros())
          } else {
            Limb::BITS - lo.leading_zeros()
          };
          let fits = if !SIGNED {
            mag_bits <= bits
          } else if bits == 0 {
            false
          } else if !negative {
            mag_bits < bits
          } else if mag_bits < bits {
            true
          } else if mag_bits > bits {
            false
          } else {
            let bit = bits - 1;
            if bit < Limb::BITS {
              hi == 0 && lo == (1 as Limb) << bit
            } else {
              lo == 0 && hi == (1 as Limb) << (bit - Limb::BITS)
            }
          };
          if !fits {
            match mode {
              AssignMode::Forward => $crate::integer::arithmetic::overflow::forward_mul(),
              AssignMode::Saturating => {
                bound_into(acc, bits, SIGNED, !negative);
                return;
              }
              AssignMode::Wrapping => {}
            }
          }
          clear(acc);
          if N > 0 {
            acc[0] = lo;
          }
          if N > 1 {
            acc[1] = hi;
          }
          if negative {
            negate_array_in_place(acc);
          }
          extend_assign(acc, bits, SIGNED);
          return;
        }
        if let Err(acc) = with_region::<N, OpenProductRegion<SIGNED>, _, _, _>(
          place,
          acc,
          |_, _| need,
          MulAssignBody::<N, SIGNED> { rhs, bits, mode },
        ) {
          mul_assign_single::<N, SIGNED>(acc, rhs, bits, mode);
        }
        return;
      }
      let mut out = [0; N];
      let overflow = product_into_at::<N, SIGNED>(
        &mut out,
        acc,
        rhs,
        bits,
        matches!(mode, $crate::int::AssignMode::Saturating),
        place,
      );
      if overflow && matches!(mode, $crate::int::AssignMode::Forward) {
        $crate::integer::arithmetic::overflow::forward_mul();
      }
      *acc = out;
    }

    /// Fixed short buffer capacity for product folds (64 bytes, independent of `N`).
    const FOLD_SHORT_LIMBS: usize = 64 / LIMB_BYTES;

    #[cfg(any(feature = "std", feature = "alloc"))]
    const fn owned_product_fold_bound(n: usize, signed: bool) -> usize {
      open_product_bound(n, signed)
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    const fn owned_product_fold_arrays(n: usize, signed: bool) -> usize {
      open_product_arrays(n, signed)
    }

    const fn borrowed_product_fold_bound(n: usize, signed: bool) -> usize {
      n.saturating_mul(2)
        .saturating_add(direct_mul_bound(n, false, signed))
    }

    const fn borrowed_product_fold_arrays(n: usize, signed: bool) -> usize {
      2 + direct_mul_arrays(n, false, signed)
    }

    /// Fixed-size running accumulator used by product folds until a step outgrows
    /// `FOLD_SHORT_LIMBS` limbs.
    enum ShortProductAcc {
      Mag {
        limbs: [Limb; FOLD_SHORT_LIMBS],
        len: usize,
        neg: bool,
      },
      Bound {
        max: bool,
      },
    }

    impl ShortProductAcc {
      #[inline]
      const fn zero() -> Self {
        Self::Mag {
          limbs: [0; FOLD_SHORT_LIMBS],
          len: 0,
          neg: false,
        }
      }

      #[inline]
      const fn from_array<const N: usize, const SIGNED: bool>(value: &[Limb; N]) -> Option<Self> {
        let v = operand_view(value, SIGNED);
        let len = v.len();
        if len > FOLD_SHORT_LIMBS {
          return None;
        }
        let mut limbs = [0 as Limb; FOLD_SHORT_LIMBS];
        v.copy_into(limbs.split_at_mut(len).0);
        Some(Self::Mag {
          limbs,
          len,
          neg: len != 0 && v.neg,
        })
      }

      #[inline]
      const fn write_into_array<const N: usize, const SIGNED: bool>(
        &self,
        out: &mut [Limb; N],
        bits: u32,
      ) {
        match *self {
          Self::Bound { max } => bound_into(out, bits, SIGNED, max),
          Self::Mag { limbs, len, neg } => {
            debug_assert!(len <= N);
            clear(out);
            copy_limbs(out.split_at_mut(len).0, limbs.split_at(len).0);
            if neg {
              negate_array_in_place(out);
            }
            extend_assign(out, bits, SIGNED);
          }
        }
      }

      /// Attempts to multiply `self` by `rhs` inside the fixed short buffer. Returns `true` if
      /// the step completed in place and `false` when the fold must migrate to a full-width
      /// block.
      #[inline]
      #[track_caller]
      fn try_mul_step<const N: usize, const SIGNED: bool>(
        &mut self,
        rhs: &[Limb; N],
        bits: u32,
        mode: $crate::int::AssignMode,
      ) -> bool {
        let b = operand_view(rhs, SIGNED);
        let lb = b.len();
        if lb == 0 {
          *self = Self::zero();
          return true;
        }
        if !b.neg && b.is_one() {
          return true;
        }
        match self {
          Self::Bound { max } => {
            if SIGNED && *max && b.neg && b.is_one() {
              return false;
            }
            let acc_neg = SIGNED && !*max;
            *max = !(acc_neg != b.neg);
            true
          }
          Self::Mag { limbs, len, neg } => {
            let la = *len;
            if la == 0 {
              return true;
            }
            let negative = *neg != b.neg;
            let a_slice = limbs.split_at(la).0;
            let a_bits = slice_bits(a_slice) as u64;
            let b_bits = b.bit_length() as u64;
            let sum = la + lb;
            let length_overflows = if !SIGNED {
              a_bits + b_bits >= bits as u64 + 2
            } else if !negative {
              a_bits + b_bits > bits as u64
            } else {
              a_bits + b_bits >= bits as u64 + 2
                || (a_bits + b_bits == bits as u64 + 1
                  && (MagSlice::<false>::plain(a_slice).exponent_of_two().is_none()
                    || b.exponent_of_two().is_none()))
            };
            if length_overflows && matches!(mode, $crate::int::AssignMode::Saturating) {
              *self = Self::Bound { max: !negative };
              return true;
            }
            if sum > FOLD_SHORT_LIMBS {
              if length_overflows && matches!(mode, $crate::int::AssignMode::Forward) {
                $crate::integer::arithmetic::overflow::forward_mul();
              }
              return false;
            }
            let mut tmp = [0 as Limb; FOLD_SHORT_LIMBS];
            let a_view = MagSlice::<true>::plain(a_slice);
            let carried = magnitude_rows_slice(tmp.split_at_mut(sum).0, a_view, b);
            debug_assert!(!carried);
            let prod_len = slice_significant(tmp.split_at(sum).0);
            let prod_slice = tmp.split_at(prod_len).0;
            let p_bits = slice_bits(prod_slice) as u64;
            let overflow = if !SIGNED {
              p_bits > bits as u64
            } else if negative {
              p_bits > bits as u64
                || (p_bits == bits as u64
                  && MagSlice::<false>::plain(prod_slice)
                    .exponent_of_two()
                    .is_none())
            } else {
              p_bits >= bits as u64
            };
            if overflow {
              match mode {
                $crate::int::AssignMode::Saturating => {
                  *self = Self::Bound { max: !negative };
                  return true;
                }
                $crate::int::AssignMode::Forward => {
                  $crate::integer::arithmetic::overflow::forward_mul();
                }
                $crate::int::AssignMode::Wrapping => {}
              }
              let top_limbs = (bits as usize).div_ceil(Limb::BITS as usize);
              let low = tmp.split_at_mut(top_limbs).0;
              if negative {
                negate_in_place(low);
              }
              let rem = bits % Limb::BITS;
              if rem != 0 {
                let mask = ((1 as Limb) << rem) - 1;
                low[top_limbs - 1] &= mask;
              }
              let wrapped_neg = if SIGNED && bits > 0 {
                let sign_bit = (bits - 1) % Limb::BITS;
                (low[top_limbs - 1] >> sign_bit) & 1 != 0
              } else {
                false
              };
              if wrapped_neg {
                if rem != 0 {
                  let mask = ((1 as Limb) << rem) - 1;
                  low[top_limbs - 1] |= !mask;
                }
                negate_in_place(low);
              }
              clear(tmp.split_at_mut(top_limbs).1);
              let new_len = slice_significant(tmp.split_at(top_limbs).0);
              *limbs = tmp;
              *len = new_len;
              *neg = new_len != 0 && wrapped_neg;
              return true;
            }
            *limbs = tmp;
            *len = prod_len;
            *neg = prod_len != 0 && negative;
            true
          }
        }
      }
    }

    /// Computes `lhs * rhs` at `bits` bits under `mode` into disjoint `dst.0` (whose limbs at
    /// index `*dst.1` and above are zero), using `lhs.1` as an upper bound on nonzero limbs of
    /// unsigned `lhs.0` and `rest` for any signed copies and recursive product scratch when `FAST`
    /// is set.
    #[track_caller]
    fn product_fold_step_in<const N: usize, const SIGNED: bool, const FAST: bool>(
      dst: (&mut [Limb; N], &mut usize),
      lhs: (&[Limb; N], usize),
      rhs: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
      rest: &mut [Limb],
    ) {
      let (dst, dst_dirty) = dst;
      let (lhs, lhs_dirty) = lhs;
      use $crate::int::AssignMode;
      if const { !SIGNED } {
        let la = slice_significant(lhs.split_at(lhs_dirty).0);
        let lb = significant_limbs(rhs);
        if la == 0 || lb == 0 {
          clear(dst.split_at_mut(*dst_dirty).0);
          *dst_dirty = 0;
          return;
        }
        if lb == 1 && rhs[0] == 1 {
          copy_limbs(dst.split_at_mut(la).0, lhs.split_at(la).0);
          if la < *dst_dirty {
            clear(&mut dst[la..*dst_dirty]);
          }
          *dst_dirty = la;
          return;
        }
        if la == 1 && lhs[0] == 1 {
          copy_limbs(dst.split_at_mut(lb).0, rhs.split_at(lb).0);
          if lb < *dst_dirty {
            clear(&mut dst[lb..*dst_dirty]);
          }
          *dst_dirty = lb;
          return;
        }
        let sum = la + lb;
        let max_bits = (sum as u64).saturating_mul(Limb::BITS as u64);
        if sum <= N && max_bits <= bits as u64 {
          if lb == 1 {
            let carried = product_by_limb(dst.split_at_mut(sum).0, lhs.split_at(la).0, rhs[0]);
            debug_assert!(!carried);
          } else if la == 1 {
            let carried = product_by_limb(dst.split_at_mut(sum).0, rhs.split_at(lb).0, lhs[0]);
            debug_assert!(!carried);
          } else if !FAST || smaller(la, lb) < THRESHOLDS.karatsuba {
            let (ap, bp) = if la >= lb {
              (lhs.split_at(la).0, rhs.split_at(lb).0)
            } else {
              (rhs.split_at(lb).0, lhs.split_at(la).0)
            };
            multiply_basecase(dst.split_at_mut(sum).0, ap, bp);
          } else {
            multiply(
              dst.split_at_mut(sum).0,
              lhs.split_at(la).0,
              rhs.split_at(lb).0,
              rest,
              THRESHOLDS,
            );
          }
          if sum < *dst_dirty {
            clear(&mut dst[sum..*dst_dirty]);
          }
          *dst_dirty = sum;
          return;
        }
        if !matches!(mode, AssignMode::Wrapping) {
          let a_bits = slice_bits(lhs.split_at(la).0) as u64;
          let b_bits = slice_bits(rhs.split_at(lb).0) as u64;
          if a_bits + b_bits >= bits as u64 + 2 {
            match mode {
              AssignMode::Forward => $crate::integer::arithmetic::overflow::forward_mul(),
              AssignMode::Saturating => {
                bound_into(dst, bits, false, true);
                *dst_dirty = N;
                return;
              }
              AssignMode::Wrapping => unreachable!(),
            }
          }
        }
        let carried = if lb == 1 {
          let out_len = smaller(N, la + 1);
          let c = product_by_limb(dst.split_at_mut(out_len).0, lhs.split_at(la).0, rhs[0]);
          if out_len < *dst_dirty {
            clear(&mut dst[out_len..*dst_dirty]);
          }
          c
        } else if la == 1 {
          let out_len = smaller(N, lb + 1);
          let c = product_by_limb(dst.split_at_mut(out_len).0, rhs.split_at(lb).0, lhs[0]);
          if out_len < *dst_dirty {
            clear(&mut dst[out_len..*dst_dirty]);
          }
          c
        } else if sum <= N {
          if !FAST || smaller(la, lb) < THRESHOLDS.karatsuba {
            let (ap, bp) = if la >= lb {
              (lhs.split_at(la).0, rhs.split_at(lb).0)
            } else {
              (rhs.split_at(lb).0, lhs.split_at(la).0)
            };
            multiply_basecase(dst.split_at_mut(sum).0, ap, bp);
          } else {
            multiply(
              dst.split_at_mut(sum).0,
              lhs.split_at(la).0,
              rhs.split_at(lb).0,
              rest,
              THRESHOLDS,
            );
          }
          if sum < *dst_dirty {
            clear(&mut dst[sum..*dst_dirty]);
          }
          false
        } else {
          clear(dst.split_at_mut(*dst_dirty).0);
          if !FAST || smaller(la, lb) < THRESHOLDS.karatsuba {
            let (s_arr, s_len, l_arr, l_len) = if la <= lb {
              (lhs, la, rhs, lb)
            } else {
              (rhs, lb, lhs, la)
            };
            overflowing_mul_rows_into(dst, s_arr, l_arr, s_len, l_len)
          } else {
            overflowing_mul_in_into(dst, lhs, rhs, la, lb, rest, THRESHOLDS)
          }
        };
        let overflow = finish_product::<N, false>(
          dst,
          carried,
          false,
          bits,
          matches!(mode, AssignMode::Saturating),
        );
        *dst_dirty = N;
        if overflow && matches!(mode, AssignMode::Forward) {
          $crate::integer::arithmetic::overflow::forward_mul();
        }
        return;
      }

      let a = operand_view(lhs, true);
      let b = operand_view(rhs, true);
      if a.is_zero() || b.is_zero() {
        clear(dst.split_at_mut(*dst_dirty).0);
        *dst_dirty = 0;
        return;
      }
      if !b.neg && b.is_one() {
        copy_limbs(dst, lhs);
        *dst_dirty = N;
        return;
      }
      if !a.neg && a.is_one() {
        copy_limbs(dst, rhs);
        *dst_dirty = N;
        return;
      }
      let negative = a.neg != b.neg;
      if !matches!(mode, AssignMode::Wrapping) {
        let s = a.bit_length() as u64 + b.bit_length() as u64;
        if s >= bits as u64 + 2 {
          match mode {
            AssignMode::Forward => $crate::integer::arithmetic::overflow::forward_mul(),
            AssignMode::Saturating => {
              bound_into(dst, bits, true, !negative);
              *dst_dirty = N;
              return;
            }
            AssignMode::Wrapping => unreachable!(),
          }
        } else if s == bits as u64 + 1 {
          if negative && a.exponent_of_two().is_some() && b.exponent_of_two().is_some() {
            bound_into(dst, bits, true, false);
            *dst_dirty = N;
            return;
          }
          match mode {
            AssignMode::Forward => $crate::integer::arithmetic::overflow::forward_mul(),
            AssignMode::Saturating => {
              bound_into(dst, bits, true, !negative);
              *dst_dirty = N;
              return;
            }
            AssignMode::Wrapping => unreachable!(),
          }
        }
      }
      let (la, lb) = (a.len(), b.len());
      let rn = smaller(N, la + lb);
      let carried = if !FAST || smaller(la, lb) < THRESHOLDS.karatsuba {
        if !a.neg && !b.neg && la + lb <= N {
          let (ap, bp) = if la >= lb {
            (lhs.split_at(la).0, rhs.split_at(lb).0)
          } else {
            (rhs.split_at(lb).0, lhs.split_at(la).0)
          };
          multiply_basecase(dst.split_at_mut(rn).0, ap, bp);
          if rn < *dst_dirty {
            clear(&mut dst[rn..*dst_dirty]);
          }
          false
        } else {
          clear(dst.split_at_mut(*dst_dirty).0);
          let (x, y) = if la <= lb { (a, b) } else { (b, a) };
          magnitude_rows_slice(dst.split_at_mut(rn).0, x, y)
        }
      } else if la + lb <= N {
        if rn < *dst_dirty {
          clear(&mut dst[rn..*dst_dirty]);
        }
        let (ac, r1) = rest.split_at_mut(product_copy_len(a, false, N));
        let (bc, scratch) = r1.split_at_mut(product_copy_len(b, false, N));
        let ap = product_operand(lhs, a, ac);
        let bp = product_operand(rhs, b, bc);
        multiply(
          dst.split_at_mut(rn).0,
          ap.split_at(la).0,
          bp.split_at(lb).0,
          scratch,
          THRESHOLDS,
        );
        false
      } else {
        clear(dst.split_at_mut(*dst_dirty).0);
        direct_mul_in(dst, None, (lhs, rhs), a, b, rest)
      };
      let overflow = finish_product::<N, true>(
        dst,
        carried,
        negative,
        bits,
        matches!(mode, AssignMode::Saturating),
      );
      *dst_dirty = N;
      if overflow && matches!(mode, AssignMode::Forward) {
        $crate::integer::arithmetic::overflow::forward_mul();
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[track_caller]
    fn owned_product_fold_slots<
      const N: usize,
      const SIGNED: bool,
      const FAST: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      slot1: &mut [Limb; N],
      rest: &mut [Limb],
      first_rhs: Item,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut dirty_acc = N;
      let mut dirty_slot1 = 0usize;
      product_fold_step_in::<N, SIGNED, FAST>(
        (slot1, &mut dirty_slot1),
        (acc, dirty_acc),
        first_rhs.borrow(),
        bits,
        mode,
        rest,
      );
      drop(first_rhs);
      let mut active = true;
      for item in iter {
        if active {
          product_fold_step_in::<N, SIGNED, FAST>(
            (acc, &mut dirty_acc),
            (slot1, dirty_slot1),
            item.borrow(),
            bits,
            mode,
            rest,
          );
        } else {
          product_fold_step_in::<N, SIGNED, FAST>(
            (slot1, &mut dirty_slot1),
            (acc, dirty_acc),
            item.borrow(),
            bits,
            mode,
            rest,
          );
        }
        drop(item);
        active = !active;
      }
      if active {
        copy_limbs(acc, slot1);
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn owned_product_fold_heap<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      first_rhs: Item,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut block = $crate::int::work::WorkBuf::new(
        $crate::std::vec![0; owned_product_fold_bound(N, SIGNED)],
      );
      let (slot1_slice, rest) = block.split_at_mut(N);
      let Some(slot1) = slot1_slice.first_chunk_mut::<N>() else {
        unreachable!();
      };
      owned_product_fold_slots::<N, SIGNED, true, _, _>(
        acc, slot1, rest, first_rhs, iter, bits, mode,
      );
    }

    #[cfg(all(any(feature = "std", feature = "alloc"), not(target_pointer_width = "16")))]
    #[inline(never)]
    #[track_caller]
    fn owned_product_fold_stack<
      const N: usize,
      const SIGNED: bool,
      const K: usize,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      first_rhs: Item,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut buf: [[Limb; N]; K] = [[0; N]; K];
      let (slot1_slice, rest) = buf.as_flattened_mut().split_at_mut(N);
      let Some(slot1) = slot1_slice.first_chunk_mut::<N>() else {
        unreachable!();
      };
      owned_product_fold_slots::<N, SIGNED, true, _, _>(
        acc, slot1, rest, first_rhs, iter, bits, mode,
      );
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn owned_product_fold_plain<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      first_rhs: Item,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut slot1 = [0 as Limb; N];
      owned_product_fold_slots::<N, SIGNED, false, _, _>(
        acc,
        &mut slot1,
        &mut [],
        first_rhs,
        iter,
        bits,
        mode,
      );
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[track_caller]
    fn owned_product_fold_long<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      first_rhs: Item,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) {
      const {
        assert!(
          owned_product_fold_bound(N, SIGNED)
            <= owned_product_fold_arrays(N, SIGNED).saturating_mul(N)
        );
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(owned_product_fold_arrays(N, SIGNED), N) } {
        if const { fits_allocation(owned_product_fold_bound(N, SIGNED), isize::MAX as usize) } {
          owned_product_fold_heap::<N, SIGNED, _, _>(acc, first_rhs, iter, bits, mode);
          return;
        }
        owned_product_fold_plain::<N, SIGNED, _, _>(acc, first_rhs, iter, bits, mode);
        return;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      #[cfg(not(target_pointer_width = "16"))]
      if const {
        let k = owned_product_fold_arrays(N, SIGNED);
        arrays_fit_object(k, N)
          && k.saturating_mul(N).saturating_mul(LIMB_BYTES) <= $crate::TABLE_BUDGET
      } {
        if const { owned_product_fold_arrays(N, SIGNED) == 7 } {
          owned_product_fold_stack::<N, SIGNED, 7, _, _>(acc, first_rhs, iter, bits, mode);
        } else if const { owned_product_fold_arrays(N, SIGNED) == 5 } {
          owned_product_fold_stack::<N, SIGNED, 5, _, _>(acc, first_rhs, iter, bits, mode);
        } else {
          owned_product_fold_stack::<N, SIGNED, 1, _, _>(acc, first_rhs, iter, bits, mode);
        }
        return;
      }
      owned_product_fold_plain::<N, SIGNED, _, _>(acc, first_rhs, iter, bits, mode);
    }

    /// Multiplies `acc` (the first owned item) by every remaining item of `iter` at `bits` bits
    /// under `mode`, keeping at most one working-space block across all items.
    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    #[track_caller]
    pub(crate) fn product_fold_owned_at<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      acc: &mut [Limb; N],
      mut iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) {
      let Some(second) = iter.next() else {
        return;
      };
      if const { N.saturating_mul(LIMB_BYTES) <= LINEAR_INLINE_BYTES } {
        mul_assign_at::<N, SIGNED>(acc, second.borrow(), bits, mode, place);
        drop(second);
        for item in iter {
          mul_assign_at::<N, SIGNED>(acc, item.borrow(), bits, mode, place);
          drop(item);
        }
        return;
      }
      if let Some(mut short) = ShortProductAcc::from_array::<N, SIGNED>(acc) {
        if !short.try_mul_step::<N, SIGNED>(second.borrow(), bits, mode) {
          short.write_into_array::<N, SIGNED>(acc, bits);
          owned_product_fold_long::<N, SIGNED, _, _>(acc, second, iter, bits, mode, place);
          return;
        }
        drop(second);
        while let Some(item) = iter.next() {
          if !short.try_mul_step::<N, SIGNED>(item.borrow(), bits, mode) {
            short.write_into_array::<N, SIGNED>(acc, bits);
            owned_product_fold_long::<N, SIGNED, _, _>(acc, item, iter, bits, mode, place);
            return;
          }
          drop(item);
        }
        short.write_into_array::<N, SIGNED>(acc, bits);
        return;
      }
      owned_product_fold_long::<N, SIGNED, _, _>(acc, second, iter, bits, mode, place);
    }

    enum FoldSeed<Item> {
      Short { short: ShortProductAcc, rhs: Item },
      Pair { first: Item, second: Item },
      OwnedFirst(Item),
    }

    struct FoldSlots<'a, const N: usize> {
      slot0: &'a mut [Limb; N],
      slot1: &'a mut [Limb; N],
      rest: &'a mut [Limb],
    }

    #[track_caller]
    fn borrowed_product_fold_slots<
      const N: usize,
      const SIGNED: bool,
      const FAST: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      slots: FoldSlots<'_, N>,
      seed: FoldSeed<Item>,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      let FoldSlots { slot0, slot1, rest } = slots;
      let mut dirty0 = 0usize;
      let mut dirty1 = 0usize;
      let mut active = match seed {
        FoldSeed::Short { short, rhs } => {
          short.write_into_array::<N, SIGNED>(slot0, bits);
          dirty0 = match short {
            ShortProductAcc::Mag {
              len, neg: false, ..
            } if !SIGNED => len,
            _ => N,
          };
          product_fold_step_in::<N, SIGNED, FAST>(
            (slot1, &mut dirty1),
            (slot0, dirty0),
            rhs.borrow(),
            bits,
            mode,
            rest,
          );
          drop(rhs);
          true
        }
        FoldSeed::Pair { first, second } => {
          product_fold_step_in::<N, SIGNED, FAST>(
            (slot1, &mut dirty1),
            (first.borrow(), N),
            second.borrow(),
            bits,
            mode,
            rest,
          );
          drop(first);
          drop(second);
          true
        }
        FoldSeed::OwnedFirst(first) => {
          copy_limbs(slot0, first.borrow());
          dirty0 = N;
          drop(first);
          false
        }
      };
      for item in iter {
        if active {
          product_fold_step_in::<N, SIGNED, FAST>(
            (slot0, &mut dirty0),
            (slot1, dirty1),
            item.borrow(),
            bits,
            mode,
            rest,
          );
        } else {
          product_fold_step_in::<N, SIGNED, FAST>(
            (slot1, &mut dirty1),
            (slot0, dirty0),
            item.borrow(),
            bits,
            mode,
            rest,
          );
        }
        drop(item);
        active = !active;
      }
      let mut ptr = alloc_zero();
      copy_limbs(payload_mut(&mut ptr), if active { slot1 } else { slot0 });
      ptr
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn borrowed_product_fold_heap<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      seed: FoldSeed<Item>,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      let mut block = $crate::int::work::WorkBuf::new(
        $crate::std::vec![0; borrowed_product_fold_bound(N, SIGNED)],
      );
      let (slot0_slice, tail) = block.split_at_mut(N);
      let (slot1_slice, rest) = tail.split_at_mut(N);
      let (Some(slot0), Some(slot1)) = (
        slot0_slice.first_chunk_mut::<N>(),
        slot1_slice.first_chunk_mut::<N>(),
      ) else {
        unreachable!();
      };
      borrowed_product_fold_slots::<N, SIGNED, true, _, _, _>(
        FoldSlots { slot0, slot1, rest },
        seed,
        iter,
        bits,
        mode,
        alloc_zero,
        payload_mut,
      )
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    #[track_caller]
    fn borrowed_product_fold_stack<
      const N: usize,
      const SIGNED: bool,
      const K: usize,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      seed: FoldSeed<Item>,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      let mut buf: [[Limb; N]; K] = [[0; N]; K];
      let (slot0_slice, tail) = buf.as_flattened_mut().split_at_mut(N);
      let (slot1_slice, rest) = tail.split_at_mut(N);
      let (Some(slot0), Some(slot1)) = (
        slot0_slice.first_chunk_mut::<N>(),
        slot1_slice.first_chunk_mut::<N>(),
      ) else {
        unreachable!();
      };
      borrowed_product_fold_slots::<N, SIGNED, true, _, _, _>(
        FoldSlots { slot0, slot1, rest },
        seed,
        iter,
        bits,
        mode,
        alloc_zero,
        payload_mut,
      )
    }

    #[inline(never)]
    #[track_caller]
    fn borrowed_product_fold_plain<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      seed: FoldSeed<Item>,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      let mut slot0 = [0 as Limb; N];
      let mut slot1 = [0 as Limb; N];
      borrowed_product_fold_slots::<N, SIGNED, false, _, _, _>(
        FoldSlots {
          slot0: &mut slot0,
          slot1: &mut slot1,
          rest: &mut [],
        },
        seed,
        iter,
        bits,
        mode,
        alloc_zero,
        payload_mut,
      )
    }

    #[track_caller]
    fn borrowed_product_fold_long<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      seed: FoldSeed<Item>,
      iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      const {
        assert!(
          borrowed_product_fold_bound(N, SIGNED)
            <= borrowed_product_fold_arrays(N, SIGNED).saturating_mul(N)
        );
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(borrowed_product_fold_arrays(N, SIGNED), N) } {
        if const { fits_allocation(borrowed_product_fold_bound(N, SIGNED), isize::MAX as usize) } {
          return borrowed_product_fold_heap::<N, SIGNED, _, _, _>(
            seed,
            iter,
            bits,
            mode,
            alloc_zero,
            payload_mut,
          );
        }
        return borrowed_product_fold_plain::<N, SIGNED, _, _, _>(
          seed,
          iter,
          bits,
          mode,
          alloc_zero,
          payload_mut,
        );
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      #[cfg(not(target_pointer_width = "16"))]
      if const {
        let k = borrowed_product_fold_arrays(N, SIGNED);
        arrays_fit_object(k, N)
          && k.saturating_mul(N).saturating_mul(LIMB_BYTES) <= $crate::TABLE_BUDGET
      } {
        return if const { borrowed_product_fold_arrays(N, SIGNED) == 8 } {
          borrowed_product_fold_stack::<N, SIGNED, 8, _, _, _>(
            seed,
            iter,
            bits,
            mode,
            alloc_zero,
            payload_mut,
          )
        } else if const { borrowed_product_fold_arrays(N, SIGNED) == 6 } {
          borrowed_product_fold_stack::<N, SIGNED, 6, _, _, _>(
            seed,
            iter,
            bits,
            mode,
            alloc_zero,
            payload_mut,
          )
        } else {
          borrowed_product_fold_stack::<N, SIGNED, 2, _, _, _>(
            seed,
            iter,
            bits,
            mode,
            alloc_zero,
            payload_mut,
          )
        };
      }
      borrowed_product_fold_plain::<N, SIGNED, _, _, _>(
        seed,
        iter,
        bits,
        mode,
        alloc_zero,
        payload_mut,
      )
    }

    /// Multiplies items from `iter` at `bits` bits under `mode`, starting in a fixed short buffer,
    /// migrating at most once into one block of working space, and building the result once at
    /// the end.
    #[inline]
    #[track_caller]
    pub(crate) fn product_fold_at_with<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
      P,
    >(
      mut iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
      one_result: impl FnOnce() -> P,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> P {
      let Some(first) = iter.next() else {
        return one_result();
      };
      if let Some(mut short) = ShortProductAcc::from_array::<N, SIGNED>(first.borrow()) {
        drop(first);
        while let Some(item) = iter.next() {
          if !short.try_mul_step::<N, SIGNED>(item.borrow(), bits, mode) {
            return borrowed_product_fold_long::<N, SIGNED, _, _, _>(
              FoldSeed::Short { short, rhs: item },
              iter,
              bits,
              mode,
              place,
              alloc_zero,
              payload_mut,
            );
          }
          drop(item);
        }
        let mut ptr = alloc_zero();
        short.write_into_array::<N, SIGNED>(payload_mut(&mut ptr), bits);
        return ptr;
      }
      if const { !core::mem::needs_drop::<Item>() } {
        let Some(second) = iter.next() else {
          let mut ptr = alloc_zero();
          copy_limbs(payload_mut(&mut ptr), first.borrow());
          return ptr;
        };
        borrowed_product_fold_long::<N, SIGNED, _, _, _>(
          FoldSeed::Pair { first, second },
          iter,
          bits,
          mode,
          place,
          alloc_zero,
          payload_mut,
        )
      } else {
        borrowed_product_fold_long::<N, SIGNED, _, _, _>(
          FoldSeed::OwnedFirst(first),
          iter,
          bits,
          mode,
          place,
          alloc_zero,
          payload_mut,
        )
      }
    }

    /// Inline array product fold returning `[Limb; N]`, using a direct loop up to
    /// `LINEAR_INLINE_BYTES` and `product_fold_at_with` above it.
    #[inline]
    #[track_caller]
    pub(crate) fn product_fold_into_at<
      const N: usize,
      const SIGNED: bool,
      Item: core::borrow::Borrow<[Limb; N]>,
      I: Iterator<Item = Item>,
    >(
      mut iter: I,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) -> [Limb; N] {
      if const { N.saturating_mul(LIMB_BYTES) <= LINEAR_INLINE_BYTES } {
        let Some(first) = iter.next() else {
          return one();
        };
        let mut acc = *first.borrow();
        drop(first);
        for item in iter {
          mul_assign_at::<N, SIGNED>(&mut acc, item.borrow(), bits, mode, place);
          drop(item);
        }
        return acc;
      }
      product_fold_at_with::<N, SIGNED, _, _, [Limb; N]>(
        iter,
        bits,
        mode,
        place,
        one::<N>,
        || [0 as Limb; N],
        |p| p,
      )
    }

    /// A signed addend extends into the high half with all ones. Its
    /// extension and a carry from the low half cancel when both are present.
    #[inline]
    const fn accumulate_pair<const N: usize, const SIGNED: bool>(
      low: &mut [Limb; N], high: &mut [Limb; N], add: &[Limb; N],
    ) {
      let carry = add_n(low, add);
      let negative = limbs_fill(add, SIGNED) != 0;
      if carry != negative {
        if carry {
          increment(high, 1);
        } else {
          decrement(high);
        }
      }
    }

    /// Move the split down to the logical width. Each source in the high
    /// array has index at most the destination, so write high to low.
    const fn split_pair_assign<const N: usize>(
      low: &mut [Limb; N], high: &mut [Limb; N], bits: u32,
    ) {
      let words = (bits / Limb::BITS) as usize;
      if words == N {
        return;
      }
      let shift = bits % Limb::BITS;
      let mut i = N;
      while i != 0 {
        i -= 1;
        let mut word = pair_limb(low, high, i + words) >> shift;
        if shift != 0 {
          word |= pair_limb(low, high, i + words + 1) << (Limb::BITS - shift);
        }
        high[i] = word;
      }
      extend_assign(low, bits, false);
    }

    pub(crate) const fn signed_low<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) -> ([Limb; N], bool) {
      let (a, b) = (operand_view(lhs, true), operand_view(rhs, true));
      let mut low = [0; N];
      let carried = mul_on_stack::<N, 6>(&mut low, None, (lhs, rhs), a, b);
      let overflow = finish_product::<N, true>(&mut low, carried, a.neg != b.neg, bits, false);
      (low, overflow)
    }

    pub(crate) const fn signed_pair<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (a, b) = (operand_view(lhs, true), operand_view(rhs, true));
      let (mut low, mut high) = ([0; N], [0; N]);
      mul_on_stack::<N, 7>(&mut low, Some(&mut high), (lhs, rhs), a, b);
      if a.neg != b.neg {
        negate_pair(&mut low, &mut high);
      }
      (low, high)
    }

    /// `-(low, high)` as one value of `2 * N` limbs. A carry reaches the high half exactly when the
    /// low half is zero, and otherwise the high half is only complemented. As two chains of carries
    /// one after the other, 16 limbs each, LLVM does not compile it for `thumbv6m` at its highest
    /// level.
    const fn negate_pair<const N: usize>(low: &mut [Limb; N], high: &mut [Limb; N]) {
      if is_zero(low) {
        negate_in_place(high);
        return;
      }
      negate_in_place(low);
      let mut i = 0;
      while i < N {
        high[i] = !high[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn add_and_split<const N: usize, const SIGNED: bool>(
      low: &mut [Limb; N], high: &mut [Limb; N],
      extra: (&[Limb; N], Option<&[Limb; N]>), bits: u32,
    ) {
      accumulate_pair::<N, SIGNED>(low, high, extra.0);
      if let Some(add) = extra.1 {
        accumulate_pair::<N, SIGNED>(low, high, add);
      }
      split_pair_assign(low, high, bits);
    }

    #[inline]
    pub(crate) fn carry_into_at<const N: usize, const SIGNED: bool>(
      low: &mut [Limb; N], high: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
      extra: (&[Limb; N], Option<&[Limb; N]>), bits: u32, place: Work,
    ) {
      let a = operand_view(lhs, SIGNED);
      let b = operand_view(rhs, SIGNED);
      direct_mul::<N, true, SIGNED>(low, Some(high), (lhs, rhs), a, b, place);
      if a.neg != b.neg {
        negate_pair(low, high);
      }
      add_and_split::<N, SIGNED>(low, high, extra, bits);
    }

    /// `lhs * rhs` modulo `2^(B * N)` written into zeroed `product`, returning whether the
    /// product is `2^(B * N)` or more, by one row of limb products for each of the `la`
    /// significant limbs of `lhs` over the `lb` of `rhs`, each row stopping at the top limb.
    /// Requires `product` to be zeroed and `la` and `lb` to be the significant limbs.
    const fn overflowing_mul_rows_into<const N: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> bool {
      // The top limbs' product lands at `la + lb - 2`, past the top limb from `la + lb >= N + 2`.
      // A zero operand never gets there: neither length passes `N`.
      let mut overflow = la.saturating_add(lb) >= N.saturating_add(2);
      if const { N <= 4 } {
        let mut i = 0;
        while i < la {
          let mut carry: Limb = 0;
          let mut j = 0;
          while j < lb && i + j < N {
            (product[i + j], carry) = $carrying_mul_add(lhs[i], rhs[j], carry, product[i + j]);
            j += 1;
          }
          if i + lb < N {
            product[i + lb] = carry;
          } else {
            overflow |= carry != 0;
          }
          i += 1;
        }
        return overflow;
      }
      if la == 0 || lb == 0 {
        return false;
      }
      let carry0 = mul_limb(product.split_at_mut(lb).0, rhs.split_at(lb).0, lhs[0]);
      if lb < N {
        product[lb] = carry0;
      } else {
        overflow |= carry0 != 0;
      }
      let mut i = 1;
      while i < la {
        let len = smaller(lb, N - i);
        let carry = mul_limb_add(part_mut(product, i, len), rhs.split_at(len).0, lhs[i]);
        // The carry of row `i` is limb `i + lb`, which no row before it has reached, or, past the
        // top limb, the overflow: a product of `N + 1` limbs carries into limb `N` only there.
        if i + lb < N {
          product[i + lb] = carry;
        } else {
          overflow |= carry != 0;
        }
        i += 1;
      }
      overflow
    }

    /// The limbs of working space that `overflowing_mul_in` uses for operands of `la` and `lb`
    /// significant limbs in a storage of `n` limbs: the scratch of their product where it fits;
    /// one limb more than the storage and the scratch where the product has `n + 1` limbs; the
    /// piecewise low product's scratch where it overflows and the shorter operand is at most half
    /// the storage; and the full-width low product's scratch otherwise.
    const fn overflowing_mul_need(la: usize, lb: usize, n: usize, t: Thresholds) -> usize {
      let sum = la.saturating_add(lb);
      if sum <= n {
        multiply_need(la, lb, t)
      } else if sum == n.saturating_add(1) {
        n.saturating_add(1).saturating_add(multiply_need(la, lb, t))
      } else {
        let (an, bn) = if la < lb { (lb, la) } else { (la, lb) };
        if bn.saturating_mul(2) <= n {
          low_product_pieces_need(n, an, bn, t)
        } else {
          let full_need = sum.saturating_add(multiply_need(la, lb, t));
          let low_need = low_product_need(n, t);
          smaller(full_need, low_need)
        }
      }
    }

    /// At least the limbs that `overflowing_mul_in` uses for operands of a storage of `n` limbs
    /// whose shorter one has at least as many limbs as the Karatsuba threshold: none below the
    /// threshold, and four times `n` from it. A closed form; it saturates.
    const fn overflowing_mul_bound(n: usize, t: Thresholds) -> usize {
      if n < t.karatsuba {
        0
      } else {
        n.saturating_mul(4)
      }
    }

    /// The arrays of the storage that `overflowing_mul`'s fast form uses: none below the
    /// Karatsuba threshold, where every product takes rows, and four from it, which hold
    /// `overflowing_mul_bound`.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn overflowing_mul_fast_arrays(n: usize) -> usize {
      if n < THRESHOLDS.karatsuba { 0 } else { 4 }
    }

    /// The arrays of the storage that `overflowing_mul` declares: none below the Karatsuba
    /// threshold, where every product takes rows, or where its fast arrays exceed `TABLE_BUDGET`,
    /// where the products take the local buffer and rows, and four otherwise, which hold
    /// `overflowing_mul_shell_bound`.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn overflowing_mul_arrays(n: usize) -> usize {
      let fast = overflowing_mul_fast_arrays(n);
      if fast.saturating_mul(n).saturating_mul(LIMB_BYTES) > $crate::TABLE_BUDGET {
        0
      } else {
        fast
      }
    }

    /// Closed-form limb bound for the arrays of `overflowing_mul`: zero where it declares none and
    /// falls back to the local buffer and rows, and `overflowing_mul_bound` otherwise.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn overflowing_mul_shell_bound(n: usize) -> usize {
      if overflowing_mul_arrays(n) == 0 {
        0
      } else {
        overflowing_mul_bound(n, THRESHOLDS)
      }
    }

    /// `lhs * rhs` modulo `2^(B * N)` written into zeroed `product`, returning whether the
    /// product is `2^(B * N)` or more, with `work` holding at least
    /// `overflowing_mul_need(la, lb, N, t)` limbs, written before they are read. Requires `product`
    /// to be zeroed and `la` and `lb`, the significant limbs, to be one or more. The flag comes
    /// from the lengths or from the exact product, never from carries.
    const fn overflowing_mul_in_into<const N: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb],
      rhs: &[Limb],
      la: usize,
      lb: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) -> bool {
      debug_assert!(
        work.len() >= overflowing_mul_need(la, lb, N, t),
        "the working space is short"
      );
      let (ap, bp) = (lhs.split_at(la).0, rhs.split_at(lb).0);
      let sum = la.saturating_add(lb);
      if sum <= N {
        multiply(product.split_at_mut(la + lb).0, ap, bp, work, t);
        false
      } else if sum == N.saturating_add(1) {
        // One limb past the top: the product goes into the working space, and that limb is the
        // flag.
        let (wide, scratch) = work.split_at_mut(N + 1);
        multiply(wide, ap, bp, scratch, t);
        let mut i = 0;
        while i < N {
          product[i] = wide[i];
          i += 1;
        }
        wide[N] != 0
      } else {
        // The top limbs' product lands past the top limb: the product overflows, and its low
        // limbs are the low product of the two operands. Multiply by pieces of the longer operand
        // when the shorter one is at most half the storage instead of padding to full width.
        let (a_full, an, b_full, bn) = if la < lb {
          (rhs, lb, lhs, la)
        } else {
          (lhs, la, rhs, lb)
        };
        if bn.saturating_mul(2) <= N {
          low_product_pieces(product, a_full, an, b_full.split_at(bn).0, work, t);
        } else if sum.saturating_add(multiply_need(la, lb, t)) < low_product_need(N, t) {
          let (wide, scratch) = work.split_at_mut(sum);
          multiply(wide, ap, bp, scratch, t);
          let mut i = 0;
          while i < N {
            product[i] = wide[i];
            i += 1;
          }
        } else {
          low_product(product, lhs, rhs, work, t);
        }
        true
      }
    }

    /// `overflowing_mul_in_into` returning the product array and overflow flag.
    #[cfg(test)]
    const fn overflowing_mul_in<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) -> ([Limb; N], bool) {
      let mut product = [0; N];
      let overflow = overflowing_mul_in_into(&mut product, lhs, rhs, la, lb, work, t);
      (product, overflow)
    }

    /// `overflowing_mul_in_into` with the local buffer alone, kept in its own frame so wide
    /// callers do not reserve full-width scratch when `need <= PRODUCT_LIMBS`.
    #[inline(never)]
    const fn overflowing_mul_local_into<const N: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      need: usize,
    ) -> bool {
      let mut local: [Limb; PRODUCT_LIMBS] = [0; PRODUCT_LIMBS];
      let (work, _) = local.split_at_mut(need);
      overflowing_mul_in_into(product, lhs, rhs, la, lb, work, THRESHOLDS)
    }

    /// `overflowing_mul_in_into` with `K` arrays of the storage as its working space, kept in its
    /// own frame so short operands taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn overflowing_mul_on_arrays_into<const N: usize, const K: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      t: Thresholds,
    ) -> bool {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      overflowing_mul_in_into(product, lhs, rhs, la, lb, work.as_flattened_mut(), t)
    }

    /// `overflowing_mul_in_into` with `K` arrays of the storage as its working space, or, in a
    /// storage whose arrays hold more than the local buffer, with that buffer for operands whose
    /// need it holds. `overflowing_mul_into` checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn overflowing_mul_on_into<const N: usize, const K: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> bool {
      if const { K.saturating_mul(N) > PRODUCT_LIMBS } {
        let need = overflowing_mul_need(la, lb, N, THRESHOLDS);
        if need <= PRODUCT_LIMBS {
          return overflowing_mul_local_into(product, lhs, rhs, la, lb, need);
        }
      }
      overflowing_mul_on_arrays_into::<N, K>(product, lhs, rhs, la, lb, THRESHOLDS)
    }

    /// `overflowing_mul_into` for operands that take the working space where no arrays of the
    /// storage are declared: in the local buffer where it holds the need, and by rows otherwise.
    const fn overflowing_mul_bounded_into<const N: usize>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> bool {
      let need = overflowing_mul_need(la, lb, N, THRESHOLDS);
      if need <= PRODUCT_LIMBS {
        return overflowing_mul_local_into(product, lhs, rhs, la, lb, need);
      }
      overflowing_mul_rows_into(product, lhs, rhs, la, lb)
    }

    /// Low product and overflow, given the two significant lengths. Only a
    /// caller supplying a zero accumulator can set `ZEROED`.
    #[inline]
    const fn overflowing_mul_into<const N: usize, const ZEROED: bool>(
      product: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> bool {
      if const { N < THRESHOLDS.karatsuba } || smaller(la, lb) < THRESHOLDS.karatsuba {
        if const { N > (1024 / Limb::BITS) as usize } {
          if lb == 1 {
            return product_by_limb(product, lhs.split_at(la).0, rhs[0]);
          }
          if la == 1 {
            return product_by_limb(product, rhs.split_at(lb).0, lhs[0]);
          }
        }
        if !ZEROED {
          clear(product);
        }
        return overflowing_mul_rows_into(product, lhs, rhs, la, lb);
      }
      if !ZEROED {
        clear(product);
      }
      #[cfg(target_pointer_width = "16")]
      {
        overflowing_mul_bounded_into(product, lhs, rhs, la, lb)
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The one check of the working space, as in `widening_mul`. The `4` of the call is
        // `overflowing_mul_arrays(N)`.
        const {
          assert!(overflowing_mul_shell_bound(N) <= overflowing_mul_arrays(N).saturating_mul(N))
        };
        // Four arrays past `TABLE_BUDGET`, which leaves none, fall back as those that no object
        // holds do.
        if const { overflowing_mul_arrays(N) == 0 || !arrays_fit_object(4, N) } {
          return overflowing_mul_bounded_into(product, lhs, rhs, la, lb);
        }
        overflowing_mul_on_into::<N, 4>(product, lhs, rhs, la, lb)
      }
    }

    /// `lhs * rhs` modulo `2^(B * N)`, and whether the product is `2^(B * N)` or more. Operands
    /// whose shorter one has fewer significant limbs than the Karatsuba threshold multiply by rows;
    /// the others by the kernels of `multiply`, or by Mulders' low product where the product
    /// passes the top limb by two limbs or more, in working space that this function declares:
    /// four arrays of the storage, or a local buffer for short operands of a wide storage. Where
    /// the four arrays exceed `TABLE_BUDGET`, the local buffer, at most that and at most a
    /// kibibyte, takes the operands whose need it holds, and rows the others.
    pub(crate) const fn overflowing_mul<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], bool) {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      let mut product = [0; N];
      let overflow = overflowing_mul_into::<N, true>(&mut product, lhs, rhs, la, lb);
      (product, overflow)
    }

    /// `lhs * rhs` modulo `2^(B * N)`, and whether the product is `2^(B * N)` or more, placing
    /// working space according to `place`.
    #[inline]
    pub(crate) fn overflowing_mul_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], bool) {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      overflowing_mul_sized_at(lhs, rhs, la, lb, place)
    }

    /// `overflowing_mul_at` for a caller that knows `la` and `lb`, the significant limbs of `lhs`
    /// and `rhs`.
    #[inline]
    fn overflowing_mul_sized_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      place: Work,
    ) -> ([Limb; N], bool) {
      if const { N < THRESHOLDS.karatsuba } || smaller(la, lb) < THRESHOLDS.karatsuba {
        let mut product = [0; N];
        if const { N > (1024 / Limb::BITS) as usize } {
          if lb == 1 {
            let overflow = product_by_limb(&mut product, lhs.split_at(la).0, rhs[0]);
            return (product, overflow);
          }
          if la == 1 {
            let overflow = product_by_limb(&mut product, rhs.split_at(lb).0, lhs[0]);
            return (product, overflow);
          }
        }
        let overflow = overflowing_mul_rows_into(&mut product, lhs, rhs, la, lb);
        return (product, overflow);
      }
      let mut product = [0; N];
      let overflow = overflowing_mul_sized_into_at::<N, true>(
        &mut product, lhs, rhs, la, lb, place,
      );
      (product, overflow)
    }

    /// A single multiplier needs one carry chain and no accumulator.
    /// The carry belongs in the next limb unless the input fills the storage.
    #[inline]
    const fn product_by_limb(out: &mut [Limb], value: &[Limb], factor: Limb) -> bool {
      let (low, high) = out.split_at_mut(value.len());
      let mut carry = 0;
      let mut i = 0;
      while i < value.len() {
        (low[i], carry) = $carrying_mul_add(value[i], factor, carry, 0);
        i += 1;
      }
      if high.is_empty() {
        return carry != 0;
      }
      high[0] = carry;
      clear(high.split_at_mut(1).1);
      false
    }

    /// Select heap scratch only for a recursive product. Shorter products
    /// and the const entry share the same rows and scalar loop.
    #[inline]
    fn overflowing_mul_sized_into_at<const N: usize, const ZEROED: bool>(
      product: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
      la: usize, lb: usize, place: Work,
    ) -> bool {
      if const { N < THRESHOLDS.karatsuba } || smaller(la, lb) < THRESHOLDS.karatsuba {
        if const { N > (1024 / Limb::BITS) as usize } {
          if lb == 1 {
            return product_by_limb(product, lhs.split_at(la).0, rhs[0]);
          }
          if la == 1 {
            return product_by_limb(product, rhs.split_at(lb).0, lhs[0]);
          }
        }
        if !ZEROED {
          clear(product);
        }
        return overflowing_mul_rows_into(product, lhs, rhs, la, lb);
      }
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { spills(overflowing_mul_fast_arrays(N), N) } {
        const {
          assert!(
            overflowing_mul_bound(N, THRESHOLDS)
              <= overflowing_mul_fast_arrays(N).saturating_mul(N)
          )
        };
        let need = overflowing_mul_need(la, lb, N, THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          if !ZEROED {
            clear(product);
          }
          return with_work(need, |work| {
            overflowing_mul_in_into(product, lhs, rhs, la, lb, work, THRESHOLDS)
          });
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      overflowing_mul_into::<N, ZEROED>(product, lhs, rhs, la, lb)
    }

    /// `lhs * rhs` modulo `2^(B * N)`. Requires the product to be representable.
    pub(crate) const fn mul<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      let mut product = [0; N];
      let overflow = overflowing_mul_into::<N, true>(&mut product, lhs, rhs, la, lb);
      debug_assert!(!overflow, "multiplication overflowed");
      product
    }

    /// The arrays of the storage that `widening_mul`'s fast form uses for a storage of `n` limbs:
    /// none below the Karatsuba threshold, and three from it, which hold `product_bound`.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn widening_mul_fast_arrays(n: usize) -> usize {
      if n < THRESHOLDS.karatsuba { 0 } else { 3 }
    }

    /// The arrays of the storage that `widening_mul` declares as its working space for a storage
    /// of `n` limbs: none below the Karatsuba threshold, where every product takes rows, or where
    /// its fast arrays exceed `TABLE_BUDGET`, where the products take the local buffer and rows,
    /// and three otherwise, which hold `widening_mul_shell_bound`.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn widening_mul_arrays(n: usize) -> usize {
      let fast = widening_mul_fast_arrays(n);
      if fast.saturating_mul(n).saturating_mul(LIMB_BYTES) > $crate::TABLE_BUDGET {
        0
      } else {
        fast
      }
    }

    /// Closed-form limb bound for the arrays of `widening_mul`: zero where it declares none and
    /// falls back to the local buffer and rows, and `product_bound` otherwise.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn widening_mul_shell_bound(n: usize) -> usize {
      if widening_mul_arrays(n) == 0 {
        0
      } else {
        product_bound(n, THRESHOLDS)
      }
    }

    /// `lhs * rhs` as `2 * N` limbs in two arrays, the low `N` limbs first, by one row of limb
    /// products for each of the `la` significant limbs of `lhs`, over the `lb` of `rhs`: the limbs
    /// above them are zero and add nothing, and every limb of the product that no row reaches stays
    /// zero. Requires `la` and `lb` to be the significant limbs of `lhs` and `rhs`.
    const fn widening_mul_rows<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> ([Limb; N], [Limb; N]) {
      let mut low = [0; N];
      let mut high = [0; N];
      let mut i = 0;
      while i < la {
        let mut carry: Limb = 0;
        let mut j = 0;
        while j < lb {
          // Limb `i + j` of the product is in `low` below `N`, and in `high` from `N`.
          if i + j < N {
            (low[i + j], carry) = $carrying_mul_add(lhs[i], rhs[j], carry, low[i + j]);
          } else {
            (high[i + j - N], carry) = $carrying_mul_add(lhs[i], rhs[j], carry, high[i + j - N]);
          }
          j += 1;
        }
        // The carry of row `i` is limb `i + lb`, below `2 * N`, which no row before it has
        // reached.
        if i + lb < N {
          low[i + lb] = carry;
        } else {
          high[i + lb - N] = carry;
        }
        i += 1;
      }
      (low, high)
    }

    /// `lhs * rhs` as `2 * N` limbs, computing both the `la + lb`-limb product and its scratch
    /// inside the local buffer and copying the result into separate `[Limb; N]` halves so no
    /// multi-array object is declared. Requires `la >= 1`, `lb >= 1`, and
    /// `la + lb + need <= PRODUCT_LIMBS` with `need >= multiply_need(la, lb, THRESHOLDS)`.
    #[inline(never)]
    const fn widening_mul_local<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      need: usize,
    ) -> ([Limb; N], [Limb; N]) {
      let mut local: [Limb; PRODUCT_LIMBS] = [0; PRODUCT_LIMBS];
      let (prod, rest) = local.split_at_mut(la + lb);
      let (scratch, _) = rest.split_at_mut(need);
      multiply(prod, lhs.split_at(la).0, rhs.split_at(lb).0, scratch, THRESHOLDS);
      let mut low = [0; N];
      let mut high = [0; N];
      let low_len = smaller(la + lb, N);
      let mut i = 0;
      while i < low_len {
        low[i] = prod[i];
        i += 1;
      }
      let mut j = low_len;
      while j < la + lb {
        high[j - N] = prod[j];
        j += 1;
      }
      (low, high)
    }

    /// `lhs * rhs` as `2 * N` limbs, computed in the pair that it returns, with the scratch of
    /// `multiply` in `work`, which holds at least `multiply_need(la, lb, t)` limbs and is written
    /// before it is read. Requires `la` and `lb`, the significant limbs, to be one or more.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn widening_mul_in<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) -> ([Limb; N], [Limb; N]) {
      debug_assert!(
        work.len() >= multiply_need(la, lb, t),
        "the working space is short"
      );
      // The product goes into the result: its two arrays, flattened, hold its limbs, and those
      // above them stay zero. So the working space is the scratch alone.
      let mut product: [[Limb; N]; 2] = [[0; N]; 2];
      let (rp, _) = product.as_flattened_mut().split_at_mut(la + lb);
      multiply(rp, lhs.split_at(la).0, rhs.split_at(lb).0, work, t);
      (product[0], product[1])
    }

    /// `widening_mul_in` with the local buffer alone, kept in its own frame so short operands do
    /// not reserve `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn widening_mul_on_local<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      need: usize,
    ) -> ([Limb; N], [Limb; N]) {
      let mut local: [Limb; PRODUCT_LIMBS] = [0; PRODUCT_LIMBS];
      let (work, _) = local.split_at_mut(need);
      widening_mul_in(lhs, rhs, la, lb, work, THRESHOLDS)
    }

    /// `widening_mul_in` with `K` arrays of the storage as its working space, kept in its own
    /// frame so short operands taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn widening_mul_on_arrays<const N: usize, const K: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      t: Thresholds,
    ) -> ([Limb; N], [Limb; N]) {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      widening_mul_in(lhs, rhs, la, lb, work.as_flattened_mut(), t)
    }

    /// `widening_mul_in` with `K` arrays of the storage as its working space, or, in a storage
    /// whose arrays hold more than the local buffer, with that buffer for operands whose need it
    /// holds. `widening_mul` checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn widening_mul_on<const N: usize, const K: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> ([Limb; N], [Limb; N]) {
      if const { K.saturating_mul(N) > PRODUCT_LIMBS } {
        let need = multiply_need(la, lb, THRESHOLDS);
        if need <= PRODUCT_LIMBS {
          return widening_mul_on_local(lhs, rhs, la, lb, need);
        }
      }
      widening_mul_on_arrays::<N, K>(lhs, rhs, la, lb, THRESHOLDS)
    }

    /// `widening_mul` for operands that take the working space where no arrays of the storage are
    /// declared: the product and its scratch in the local buffer where it holds them, and by rows
    /// otherwise.
    const fn widening_mul_bounded<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
    ) -> ([Limb; N], [Limb; N]) {
      let need = multiply_need(la, lb, THRESHOLDS);
      if la.saturating_add(lb).saturating_add(need) <= PRODUCT_LIMBS {
        return widening_mul_local(lhs, rhs, la, lb, need);
      }
      widening_mul_rows(lhs, rhs, la, lb)
    }

    /// `lhs * rhs` as `2 * N` limbs in two arrays, the low `N` limbs first. It is below
    /// `2^(2 * B * N)`, so it does not overflow. Operands whose shorter one has fewer significant
    /// limbs than the Karatsuba threshold multiply by rows; the others by the kernels of
    /// `multiply`, in working space that this function declares: three arrays of the storage, or a
    /// local buffer for short operands of a wide storage. Where the three arrays exceed
    /// `TABLE_BUDGET`, the local buffer, at most that and at most a kibibyte, takes the operands
    /// whose product and scratch it holds, and rows the others.
    pub(crate) const fn widening_mul<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      #[cfg(target_pointer_width = "16")]
      {
        if smaller(la, lb) < THRESHOLDS.karatsuba {
          return widening_mul_rows(lhs, rhs, la, lb);
        }
        widening_mul_bounded(lhs, rhs, la, lb)
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The arrays hold what any two values of this width need. The check is made once, here,
        // where the count of the arrays is chosen, and for every width that a build names: the
        // function that is given the arrays checks nothing, since the compiler may evaluate its
        // constants for a count that this width never takes. The `3` of the call is
        // `widening_mul_arrays(N)`, which stable Rust cannot pass as a constant argument computed
        // from a generic `N`.
        const {
          assert!(widening_mul_shell_bound(N) <= widening_mul_arrays(N).saturating_mul(N))
        };
        if const { widening_mul_fast_arrays(N) == 0 } || smaller(la, lb) < THRESHOLDS.karatsuba {
          return widening_mul_rows(lhs, rhs, la, lb);
        }
        // Three arrays past `TABLE_BUDGET`, which leaves none, fall back as those that no object
        // holds do.
        if const { widening_mul_arrays(N) == 0 || !arrays_fit_object(3, N) } {
          return widening_mul_bounded(lhs, rhs, la, lb);
        }
        widening_mul_on::<N, 3>(lhs, rhs, la, lb)
      }
    }

    /// `lhs * rhs` as `2 * N` limbs in two arrays, the low `N` limbs first, placing working space
    /// according to `place`.
    pub(crate) fn widening_mul_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if smaller(la, lb) < THRESHOLDS.karatsuba {
        return widening_mul_rows(lhs, rhs, la, lb);
      }
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { spills(widening_mul_fast_arrays(N), N) } {
        const {
          assert!(product_bound(N, THRESHOLDS) <= widening_mul_fast_arrays(N).saturating_mul(N))
        };
        let need = multiply_need(la, lb, THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| {
            widening_mul_in(lhs, rhs, la, lb, work, THRESHOLDS)
          });
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      widening_mul(lhs, rhs)
    }

    /// `value * 10^exp`, or `None` if the product is not representable.
    pub(crate) const fn checked_mul_pow10<const N: usize>(
      value: &[Limb; N],
      mut exp: u32,
    ) -> Option<[Limb; N]> {
      let mut value = *value;
      // Each partial product is at most the full product, so the first carry decides overflow.
      while exp > 0 {
        let step = if exp < MAX_STEP { exp } else { MAX_STEP };
        match mul_add_limb(&value, Limb::pow(10, step), 0) {
          (product, 0) => value = product,
          _ => return None,
        }
        exp -= step;
      }
      Some(value)
    }

    /// `value * 10^exp`. Requires the product to be representable.
    pub(crate) const fn mul_pow10<const N: usize>(value: &[Limb; N], mut exp: u32) -> [Limb; N] {
      let mut value = *value;
      while exp > 0 {
        let step = if exp < MAX_STEP { exp } else { MAX_STEP };
        let (product, carry) = mul_add_limb(&value, Limb::pow(10, step), 0);
        debug_assert!(carry == 0, "multiplication by a power of ten overflowed");
        value = product;
        exp -= step;
      }
      value
    }

    /// `10^exp`. Requires `10^exp` to be representable.
    #[inline]
    pub(crate) const fn pow10<const N: usize>(exp: u32) -> [Limb; N] {
      mul_pow10(&one(), exp)
    }

    /// `10^digits - 1`, the largest magnitude with `digits` decimal digits. Requires `10^digits`
    /// to be representable.
    #[inline]
    pub(crate) const fn max_magnitude<const N: usize>(digits: u32) -> [Limb; N] {
      // `10^digits >= 1`, so nothing borrows.
      overflowing_sub(&pow10(digits), &one()).0
    }

    /// The significant limbs from which `div_rem_limb` divides by the reciprocal of its divisor. A
    /// shorter dividend divides a limb at a time, which costs less than the reciprocal: one
    /// division in the integer of twice the bits for limbs of 8 to 32 bits, one of `half_limbs!`
    /// for limbs of 128 bits, and for limbs of 64 bits a table read and seven products, against the
    /// one division of the limb that a dividend of one limb takes.
    const RECIPROCAL_LIMBS: usize = if Limb::BITS >= 64 { 2 } else { 3 };

    /// The quotient and the remainder of `u1 * 2^B + u0` by `d`, whose top bit is set, with `v` its
    /// reciprocal: two products and at most two corrections, by algorithm 4 of Möller and Granlund.
    /// Requires `u1 < d`, so that the quotient fits a limb.
    #[inline]
    pub(crate) const fn div_2by1(u1: Limb, u0: Limb, d: Limb, v: Limb) -> (Limb, Limb) {
      // `v * u1 + (u1 + 1) * 2^B + u0`, modulo `2^(2B)`: its high limb is the quotient, one above
      // it or, rarely, one below, and the remainder that goes with it, modulo `2^B`, tells which.
      let (low, high) = $carrying_mul_add(v, u1, u0, 0);
      let mut quotient = (high + u1).wrapping_add(1);
      let mut remainder = u0.wrapping_sub(quotient.wrapping_mul(d));
      if remainder > low {
        quotient = quotient.wrapping_sub(1);
        remainder = remainder.wrapping_add(d);
      }
      if remainder >= d {
        quotient += 1;
        remainder -= d;
      }
      (quotient, remainder)
    }

    /// Quotient and remainder of the low `len` limbs of `value`, above which every limb is zero, by
    /// a divisor of one limb that is given as the division takes it: `d`, the divisor shifted left
    /// by `shift` bits, until its top bit is set, and `v`, the reciprocal of `d`. Each quotient
    /// limb takes the two-by-one step or, with no remainder above its limb, one comparison.
    /// Requires `len <= N` and `shift < B`.
    const fn div_rem_limb_by<const N: usize>(
      value: &[Limb; N],
      len: usize,
      d: Limb,
      shift: u32,
      v: Limb,
    ) -> ([Limb; N], Limb) {
      let mut quotient = [0; N];
      // The dividend is shifted with the divisor: the bits that the shift moves out of its top limb
      // start the remainder, which stays below the shifted divisor. A shift of zero moves none, and
      // the shift by `B` bits would overflow.
      let mut remainder = if shift == 0 || len == 0 {
        0
      } else {
        value[len - 1] >> (Limb::BITS - shift)
      };
      let mut i = len;
      while i > 0 {
        i -= 1;
        let mut limb = value[i] << shift;
        if shift > 0 && i > 0 {
          limb |= value[i - 1] >> (Limb::BITS - shift);
        }
        if remainder == 0 {
          // No remainder stands above the limb, so the window is the limb alone, and a divisor
          // whose top bit is set goes into it once or not at all: a comparison in the place of the
          // step's two products. A dividend's top limb comes here whenever the shift moves none of
          // its bits out: always under a divisor that takes no shift, as `10^19` in a `u64`.
          let once = limb >= d;
          quotient[i] = once as Limb;
          remainder = if once { limb - d } else { limb };
        } else {
          (quotient[i], remainder) = div_2by1(remainder, limb, d, v);
        }
      }
      (quotient, remainder >> shift)
    }

    /// Quotient and remainder of `value / divisor`. A zero divisor panics, as native division does.
    pub(crate) const fn div_rem_limb<const N: usize>(
      value: &[Limb; N],
      divisor: Limb,
    ) -> ([Limb; N], Limb) {
      div_rem_limb_below(value, significant_limbs(value), divisor)
    }

    /// `div_rem_limb` of the low `len` limbs of `value`, above which every limb is zero, for a
    /// caller that has counted its significant limbs. Requires `len <= N`.
    const fn div_rem_limb_below<const N: usize>(
      value: &[Limb; N],
      len: usize,
      divisor: Limb,
    ) -> ([Limb; N], Limb) {
      // The reciprocal of zero would shift by `B` bits or index out of its table, and panic with
      // another message.
      if divisor == 0 {
        panic!("attempt to divide by zero");
      }
      if len < RECIPROCAL_LIMBS {
        let mut quotient = [0; N];
        let mut remainder: Limb = 0;
        let mut i = len;
        if i > 0 {
          // The top limb has no remainder above it, so it divides as the limb itself:
          // `div_rem_wide` would divide it in the integer of twice the bits, which for a limb of 64
          // bits is a library call.
          i -= 1;
          quotient[i] = value[i] / divisor;
          remainder = value[i] % divisor;
        }
        while i > 0 {
          i -= 1;
          // `remainder < divisor`, as `div_rem_wide` requires.
          (quotient[i], remainder) = $div_rem_wide(remainder, value[i], divisor);
        }
        return (quotient, remainder);
      }
      let shift = divisor.leading_zeros();
      let d = divisor << shift;
      div_rem_limb_by(value, len, d, shift, $reciprocal(d))
    }

    /// Quotient and remainder of `value / divisor`, a divisor of up to 64 bits, which a limb
    /// narrower than 64 bits does not hold. A zero divisor panics, as native division does.
    #[inline]
    pub(crate) const fn div_rem_chunk<const N: usize>(
      value: &[Limb; N],
      divisor: u64,
    ) -> ([Limb; N], u64) {
      if divisor == 0 {
        panic!("attempt to divide by zero");
      }
      if const { Limb::BITS == 64 && N <= 16 } {
        // The fixed quotient and the shifted input have the same word
        // boundaries. No packing or half-word replacement is needed.
        let len = significant_limbs(value);
        if len <= 1 {
          let low = word(value, 0);
          let mut quotient = [0; N];
          set_word(&mut quotient, 0, low / divisor);
          return (quotient, low % divisor);
        }
        let shift = divisor.leading_zeros();
        let d = (divisor << shift) as Limb;
        let (q, r) = div_rem_limb_by(value, len, d, shift, $reciprocal(d));
        return (q, r as u64);
      }
      let mut quotient = *value;
      let words = mag_slice(value).bit_length().div_ceil(64) as usize;
      let (_, remainder) = div_rem_chunk_assign(&mut quotient, words, divisor);
      (quotient, remainder)
    }

    /// Writes `digit` as the 64-bit word at `index` of `value`, which [`word`] reads, into a value
    /// that is zero there: the half of a limb of 128 bits, or the limbs of the word that `value`
    /// has.
    #[inline]
    const fn set_word<const N: usize>(value: &mut [Limb; N], index: usize, digit: u64) {
      if Limb::BITS == 128 {
        if index / 2 < N {
          value[index / 2] |= ((digit as u128) << (64 * (index % 2))) as Limb;
        }
        return;
      }
      let per_word = (u64::BITS / Limb::BITS) as usize;
      let first = index * per_word;
      let mut k = 0;
      while k < per_word && first + k < N {
        value[first + k] = (digit >> (Limb::BITS * k as u32)) as Limb;
        k += 1;
      }
    }

    /// Quotient and remainder of `value / 10^exp`.
    pub(crate) const fn div_rem_pow10<const N: usize>(
      value: &[Limb; N],
      exp: u32,
    ) -> ([Limb; N], [Limb; N]) {
      // Dividing by the factors of `10^exp` in turn truncates once, as dividing by `10^exp` does.
      // A power of ten that a limb holds divides once, and that division leaves the remainder: no
      // product rebuilds it.
      if N > 0 && exp > 0 && exp <= MAX_STEP {
        let (d, shift, v) = POW10_RECIPROCALS[exp as usize - 1];
        let (quotient, low) = div_rem_limb_by(value, significant_limbs(value), d, shift, v);
        let mut remainder = [0; N];
        remainder[0] = low;
        return (quotient, remainder);
      }
      let mut quotient = *value;
      let mut rest = exp;
      while rest > 0 {
        let step = if rest < MAX_STEP { rest } else { MAX_STEP };
        // The reciprocal of `10^step` is a constant, so the division takes it at every length.
        let (d, shift, v) = POW10_RECIPROCALS[step as usize - 1];
        quotient = div_rem_limb_by(&quotient, significant_limbs(&quotient), d, shift, v).0;
        rest -= step;
      }
      // `quotient * 10^exp <= value`, so neither the product nor the difference overflows.
      let (remainder, borrow) = overflowing_sub(value, &mul_pow10(&quotient, exp));
      debug_assert!(!borrow, "remainder of a division by a power of ten");
      (quotient, remainder)
    }

    /// The reciprocal of the pair `(d1, d0)`, whose top bit is set:
    /// `(2^(3B) - 1) / (d1 * 2^B + d0) - 2^B`, from the reciprocal of `d1` by algorithm 6 of Möller
    /// and Granlund, with products alone.
    pub(crate) const fn reciprocal_pair(d1: Limb, d0: Limb) -> Limb {
      // The reciprocal of `d1` lowered by the effect of `d0`, by at most four, each test a carry of
      // the low limbs of `(d1, d0) * (2^B + v)`.
      let mut v = $reciprocal(d1);
      let mut p = d1.wrapping_mul(v).wrapping_add(d0);
      if p < d0 {
        v = v.wrapping_sub(1);
        if p >= d1 {
          v = v.wrapping_sub(1);
          p = p.wrapping_sub(d1);
        }
        p = p.wrapping_sub(d1);
      }
      let (t0, t1) = $carrying_mul_add(v, d0, 0, 0);
      p = p.wrapping_add(t1);
      if p < t1 {
        v = v.wrapping_sub(1);
        if p > d1 || (p == d1 && t0 >= d0) {
          v = v.wrapping_sub(1);
        }
      }
      v
    }

    /// The quotient limb of the window `(u2, u1, u0)` by the pair `(d1, d0)`, whose top bit is set,
    /// and the two limbs of the remainder, high first, with `v` the reciprocal of the pair: two
    /// products and at most two corrections, by algorithm 5 of Möller and Granlund. Requires
    /// `(u2, u1) < (d1, d0)`, so that the quotient fits a limb.
    pub(crate) const fn quotient_limb(
      u2: Limb,
      u1: Limb,
      u0: Limb,
      d1: Limb,
      d0: Limb,
      v: Limb,
    ) -> (Limb, Limb, Limb) {
      // `v * u2 + (u2, u1)`: its high limb, plus one, is the quotient, one above it or, rarely, one
      // below, and the remainder that goes with it, modulo `2^(2B)`, tells which.
      let (low, high) = $carrying_mul_add(v, u2, u1, 0);
      let mut quotient = high + u2;
      // `(u1, u0) - quotient * (d1, d0) - (d1, d0)`, modulo `2^(2B)`.
      let r1 = u1.wrapping_sub(d1.wrapping_mul(quotient));
      let (r0, borrow) = u0.overflowing_sub(d0);
      let r1 = r1.wrapping_sub(d1).wrapping_sub(borrow as Limb);
      let (t0, t1) = $carrying_mul_add(d0, quotient, 0, 0);
      let (mut r0, borrow) = r0.overflowing_sub(t0);
      let mut r1 = r1.wrapping_sub(t1).wrapping_sub(borrow as Limb);
      quotient = quotient.wrapping_add(1);
      if r1 >= low {
        quotient = quotient.wrapping_sub(1);
        let (sum, carry) = r0.overflowing_add(d0);
        r0 = sum;
        r1 = r1.wrapping_add(d1).wrapping_add(carry as Limb);
      }
      if r1 > d1 || (r1 == d1 && r0 >= d0) {
        quotient += 1;
        let (difference, borrow) = r0.overflowing_sub(d0);
        r0 = difference;
        r1 = r1 - d1 - borrow as Limb;
      }
      (quotient, r1, r0)
    }

    /// Returns `true` if the `dp.len()` limbs of `np` from index `at` are below `dp`.
    const fn is_below(np: &[Limb], at: usize, dp: &[Limb]) -> bool {
      is_below_mag(part(np, at, dp.len()), MagSlice::<false>::plain(dp))
    }

    /// Subtracts `dp` from the `dp.len()` limbs of `np` from index `at`, which are at least `dp`.
    const fn subtract_at(np: &mut [Limb], at: usize, dp: &[Limb]) {
      let mut borrow = false;
      let mut i = 0;
      while i < dp.len() {
        let (difference, first) = np[at + i].overflowing_sub(dp[i]);
        let (difference, second) = difference.overflowing_sub(borrow as Limb);
        np[at + i] = difference;
        borrow = first || second;
        i += 1;
      }
      debug_assert!(!borrow, "the limbs were below the divisor");
    }

    /// Subtracts `q * dp[..len]` from the `len` limbs of `np` from index `at`, and returns the limb
    /// that the subtraction borrows from the limbs above them.
    const fn submul_limb(np: &mut [Limb], at: usize, dp: &[Limb], len: usize, q: Limb) -> Limb {
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < len {
        // `n - q * d - carry` is the complement of `q * d + !n + carry`, whose carry is the borrow.
        let (low, high) = $carrying_mul_add(q, dp[i], carry, !np[at + i]);
        np[at + i] = !low;
        carry = high;
        i += 1;
      }
      carry
    }

    /// Adds `dp` to the `dp.len()` limbs of `np` from index `at`, and returns the carry out of
    /// them.
    const fn add_back(np: &mut [Limb], at: usize, dp: &[Limb]) -> bool {
      let mut carry = false;
      let mut i = 0;
      while i < dp.len() {
        let (sum, first) = np[at + i].overflowing_add(dp[i]);
        let (sum, second) = sum.overflowing_add(carry as Limb);
        np[at + i] = sum;
        carry = first || second;
        i += 1;
      }
      carry
    }

    /// Divides the `np.len()` limbs of `np` by the `dp.len()` limbs of `dp`, whose top limb has its
    /// high bit set, with `v` the reciprocal of `dp`'s top two limbs. Leaves the remainder in the
    /// low `dp.len()` limbs of `np` and quotient limb `j` in `np[dp.len() + j]`, for each `j` below
    /// `np.len() - dp.len()`, and returns the quotient's top limb: 1 if the top `dp.len()` limbs of
    /// `np` were at least `dp`, and 0 otherwise. Requires `dp.len() >= 2` and
    /// `np.len() >= dp.len()`.
    const fn divide_schoolbook(np: &mut [Limb], dp: &[Limb], v: Limb) -> Limb {
      let (nn, dn) = (np.len(), dp.len());
      let (d1, d0) = (dp[dn - 1], dp[dn - 2]);
      // The top `dn` limbs, below `2 * dp`, lose `dp` once if they are not below it. Each window
      // below then has its top `dn` limbs below `dp`, so its quotient limb fits, and no limb above
      // `np` is read.
      let top = !is_below(np, nn - dn, dp);
      if top {
        subtract_at(np, nn - dn, dp);
      }
      let mut j = nn - dn;
      while j > 0 {
        j -= 1;
        // The window `np[j..=j + dn]`.
        let (u2, u1, u0) = (np[j + dn], np[j + dn - 1], np[j + dn - 2]);
        let quotient = if u2 == d1 && u1 == d0 {
          // `quotient_limb` requires the top two limbs below `(d1, d0)`. Here the quotient limb is
          // `2^B - 1` exactly: the window is below `dp * 2^B` and above `(2^B - 1) * dp`.
          // Subtracting `(2^B - 1) * dp` from its low `dn` limbs then borrows exactly its top limb.
          let borrow = submul_limb(np, j, dp, dn, Limb::MAX);
          debug_assert!(borrow == u2, "the window's top limb outlives the quotient limb");
          Limb::MAX
        } else {
          let (estimate, r1, r0) = quotient_limb(u2, u1, u0, d1, d0, v);
          // The step leaves the window's top three limbs less `estimate * (d1, d0)` in `(r1, r0)`;
          // the rest of `estimate * dp` comes off the low limbs, and their borrow off `(r1, r0)`.
          let borrow = submul_limb(np, j, dp, dn - 2, estimate);
          let (r0, low_borrow) = r0.overflowing_sub(borrow);
          let (r1, high_borrow) = r1.overflowing_sub(low_borrow as Limb);
          np[j + dn - 2] = r0;
          np[j + dn - 1] = r1;
          if high_borrow {
            // The estimate was one too large, which happens with a probability of about `2 / 2^B`.
            // The carry out of the addition cancels the borrow.
            let carry = add_back(np, j, dp);
            debug_assert!(carry, "the add-back cancels the borrow");
            estimate - 1
          } else {
            estimate
          }
        };
        // The remainder is in the `dn` limbs from `j`, and the window's top limb is free.
        np[j + dn] = quotient;
      }
      top as Limb
    }

    /// Divides the window of the top `dp.len()` limbs of `np` with `top` above them by `dp`, as a
    /// step of `divide_schoolbook` does, for a dividend whose storage has no limb for `top`.
    /// Leaves the remainder in those limbs, so that `np` divides on as it stands, and returns the
    /// quotient limb. Requires what `divide_schoolbook` does, and `top` below the top limb of `dp`.
    const fn divide_top_window(np: &mut [Limb], top: Limb, dp: &[Limb], v: Limb) -> Limb {
      let (nn, dn) = (np.len(), dp.len());
      let at = nn - dn;
      let (d1, d0) = (dp[dn - 1], dp[dn - 2]);
      let (estimate, r1, r0) = quotient_limb(top, np[nn - 1], np[nn - 2], d1, d0, v);
      let borrow = submul_limb(np, at, dp, dn - 2, estimate);
      let (r0, low_borrow) = r0.overflowing_sub(borrow);
      let (r1, high_borrow) = r1.overflowing_sub(low_borrow as Limb);
      np[nn - 2] = r0;
      np[nn - 1] = r1;
      if high_borrow {
        let carry = add_back(np, at, dp);
        debug_assert!(carry, "the add-back cancels the borrow");
        estimate - 1
      } else {
        estimate
      }
    }

    /// `qp -= 1` over `qp`; the borrow out.
    const fn decrement(qp: &mut [Limb]) -> bool {
      sub_assign(qp, &[1])
    }

    /// Divides `2 * n` limbs of `np` by the `n` limbs of `dp` (normalized, with reciprocal `v`)
    /// into `qp`, leaving the remainder in `np[..n]` and returning the quotient's top limb (GMP's
    /// `mpn_dcpi1_div_qr_n`).
    const fn divide_halves_n(
      qp: &mut [Limb],
      np: &mut [Limb],
      dp: &[Limb],
      v: Limb,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> Limb {
      let n = dp.len();
      let lo = n / 2;
      let hi = n - lo;
      debug_assert!(
        n >= 4 && np.len() == 2 * n && qp.len() == n,
        "invalid balanced halves lengths"
      );
      let (qlo, qhi) = qp.split_at_mut(lo);
      let mut qh = if hi < t.division_halves {
        let top = divide_schoolbook(part_mut(np, 2 * lo, 2 * hi), dp.split_at(lo).1, v);
        let mut i = 0;
        while i < hi {
          qhi[i] = np[2 * lo + hi + i];
          i += 1;
        }
        top
      } else {
        divide_halves_n(qhi, part_mut(np, 2 * lo, 2 * hi), dp.split_at(lo).1, v, scratch, t)
      };
      {
        let (tp, rest) = scratch.split_at_mut(n);
        multiply(tp, qhi, dp.split_at(lo).0, rest, t);
        let mut cy = sub_assign(part_mut(np, lo, n), tp) as usize;
        if qh != 0 {
          debug_assert!(qh == 1, "high quotient overflowed");
          cy += sub_assign(part_mut(np, n, lo), dp.split_at(lo).0) as usize;
        }
        while cy != 0 {
          qh -= decrement(qhi) as Limb;
          cy -= add_assign(part_mut(np, lo, n), dp) as usize;
        }
      }
      let ql = if lo < t.division_halves {
        let top = divide_schoolbook(part_mut(np, hi, 2 * lo), dp.split_at(hi).1, v);
        let mut i = 0;
        while i < lo {
          qlo[i] = np[hi + lo + i];
          i += 1;
        }
        top
      } else {
        divide_halves_n(qlo, part_mut(np, hi, 2 * lo), dp.split_at(hi).1, v, scratch, t)
      };
      {
        let (tp, rest) = scratch.split_at_mut(n);
        multiply(tp, dp.split_at(hi).0, qlo, rest, t);
        let mut cy = sub_assign(np.split_at_mut(n).0, tp) as usize;
        if ql != 0 {
          debug_assert!(ql == 1, "low quotient overflowed");
          cy += sub_assign(part_mut(np, lo, hi), dp.split_at(hi).0) as usize;
        }
        while cy != 0 {
          decrement(qlo);
          cy -= add_assign(np.split_at_mut(n).0, dp) as usize;
        }
      }
      qh
    }

    /// Divides `dn + m` limbs of `np` by `dp` (`m = qp.len() <= dn`), writing the quotient to `qp`,
    /// the remainder to `np[..dn]`, and returning the quotient's top limb.
    const fn divide_block(
      qp: &mut [Limb],
      np: &mut [Limb],
      dp: &[Limb],
      v: Limb,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> Limb {
      let (m, dn) = (qp.len(), dp.len());
      debug_assert!(
        m >= 1 && m <= dn && np.len() == dn + m && dn >= 2,
        "invalid block division lengths"
      );
      if m < t.division_halves {
        let qh = divide_schoolbook(np, dp, v);
        let mut i = 0;
        while i < m {
          qp[i] = np[dn + i];
          i += 1;
        }
        return qh;
      }
      let mut qh = divide_halves_n(
        qp,
        part_mut(np, dn - m, 2 * m),
        part(dp, dn - m, m),
        v,
        scratch,
        t,
      );
      if m < dn {
        let (tp, rest) = scratch.split_at_mut(dn);
        multiply(tp, qp, dp.split_at(dn - m).0, rest, t);
        let mut cy = sub_assign(np.split_at_mut(dn).0, tp) as usize;
        if qh != 0 {
          debug_assert!(qh == 1, "block quotient overflowed");
          cy += sub_assign(part_mut(np, m, dn - m), dp.split_at(dn - m).0) as usize;
        }
        while cy != 0 {
          qh -= decrement(qp) as Limb;
          cy -= add_assign(np.split_at_mut(dn).0, dp) as usize;
        }
      }
      qh
    }

    /// Divides `np` by `dp` (normalized, with reciprocal `v`) by halves, after Burnikel and
    /// Ziegler (GMP's `mpn_dcpi1_div_qr`), writing `np.len() - dp.len()` quotient limbs to `qp`,
    /// the remainder to `np[..dp.len()]`, and returning the quotient's top limb. Requires `scratch`
    /// to hold at least `divide_by_halves_need(np.len(), dp.len(), t)` limbs.
    const fn divide_by_halves(
      qp: &mut [Limb],
      np: &mut [Limb],
      dp: &[Limb],
      v: Limb,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> Limb {
      let (nn, dn) = (np.len(), dp.len());
      let qn = nn - dn;
      debug_assert!(
        nn > dn && dn >= 2 && qp.len() == qn,
        "invalid division by halves lengths"
      );
      if qn <= dn {
        return divide_block(qp, np, dp, v, scratch, t);
      }
      let first = (qn - 1) % dn + 1;
      let qh = divide_block(
        part_mut(qp, qn - first, first),
        part_mut(np, qn - first, dn + first),
        dp,
        v,
        scratch,
        t,
      );
      let mut j = qn - first;
      while j > 0 {
        j -= dn;
        let top = divide_halves_n(
          part_mut(qp, j, dn),
          part_mut(np, j, 2 * dn),
          dp,
          v,
          scratch,
          t,
        );
        debug_assert!(top == 0, "lower block carried out");
      }
      qh
    }

    /// At least the scratch limbs that `divide_halves_n` touches for `n` divisor limbs.
    const fn divide_halves_need(n: usize, t: Thresholds) -> usize {
      let lo = n / 2;
      let hi = n - lo;
      let high = if hi >= t.division_halves {
        divide_halves_need(hi, t)
      } else {
        0
      };
      let low = if lo >= t.division_halves {
        divide_halves_need(lo, t)
      } else {
        0
      };
      larger(
        larger(high, n.saturating_add(multiply_need(hi, lo, t))),
        low,
      )
    }

    /// At least the scratch limbs that `divide_block` touches for `m` quotient limbs and `dn`
    /// divisor limbs.
    const fn divide_block_need(m: usize, dn: usize, t: Thresholds) -> usize {
      if m < t.division_halves {
        0
      } else if m < dn {
        larger(
          divide_halves_need(m, t),
          dn.saturating_add(multiply_need(m, dn - m, t)),
        )
      } else {
        divide_halves_need(m, t)
      }
    }

    /// At least the scratch limbs that `divide_by_halves` touches for a dividend of `nn` limbs
    /// and a divisor of `dn` limbs.
    const fn divide_by_halves_need(nn: usize, dn: usize, t: Thresholds) -> usize {
      let qn = nn - dn;
      if qn <= dn {
        divide_block_need(qn, dn, t)
      } else {
        let first = (qn - 1) % dn + 1;
        larger(divide_block_need(first, dn, t), divide_halves_need(dn, t))
      }
    }

    /// Writes the low `len` limbs of `value`, shifted left by `shift` bits, to the low `len` limbs
    /// of `out`, and returns the bits that the shift moves out of them. Requires `shift < B`,
    /// `len <= value.len()` and `len <= out.len()`.
    const fn shift_left_into(out: &mut [Limb], value: &[Limb], len: usize, shift: u32) -> Limb {
      let mut carry: Limb = 0;
      let mut i = 0;
      while i < len {
        out[i] = value[i] << shift | carry;
        // A shift of zero moves nothing out of a limb, and the shift by `B` bits would overflow.
        carry = if shift == 0 {
          0
        } else {
          value[i] >> (Limb::BITS - shift)
        };
        i += 1;
      }
      carry
    }

    /// The low `len` limbs of `limbs`, shifted right by `shift` bits, as a value of `N` limbs.
    /// Requires `shift < B`, `len <= N` and `len <= limbs.len()`.
    const fn shift_right_from<const N: usize>(limbs: &[Limb], len: usize, shift: u32) -> [Limb; N] {
      let mut value = [0; N];
      let mut i = 0;
      while i < len {
        value[i] = limbs[i] >> shift;
        // A shift of zero takes no bits from the limb above, and the shift by `B` bits would
        // overflow.
        if shift > 0 && i + 1 < len {
          value[i] |= limbs[i + 1] << (Limb::BITS - shift);
        }
        i += 1;
      }
      value
    }

    /// `value >> shift`. Requires `shift < B`.
    #[cfg(any(feature = "maths", test))]
    pub(crate) const fn shr<const N: usize>(value: &[Limb; N], shift: u32) -> [Limb; N] {
      // The bits taken from the next limb below would be shifted by `B` bits, which overflows.
      if shift == 0 {
        return *value;
      }
      let mut shifted = [0; N];
      let mut i = 0;
      while i < N {
        shifted[i] = value[i] >> shift;
        if i + 1 < N {
          shifted[i] |= value[i + 1] << (Limb::BITS - shift);
        }
        i += 1;
      }
      shifted
    }

    /// The limbs of the local buffer of the stack-only shells beside the products, a kibibyte at
    /// every `WORK_STACK`, since they cannot take the heap. `div_rem`, `exact_quotient`,
    /// `overflowing_pow`, `gcd`, `checked_lcm_bits`, `extended_gcd` and the operations whose shells
    /// `work_shells!` writes compute in it short operands of a storage whose arrays hold more: a
    /// short operation in a wide storage then clears the buffer, and neither clears nor allocates
    /// arrays. Where a shell declares no arrays, its fallbacks take the buffer first.
    pub(crate) const LOCAL_LIMBS: usize = 1024 / LIMB_BYTES;

    /// The limbs of the local buffer of the stack-only products, `overflowing_mul` and
    /// `widening_mul`: a kibibyte, or `TABLE_BUDGET` where that is less. It takes their short
    /// operands of a wide storage, and where their arrays pass the budget, the operands whose need
    /// it holds, while rows, which take no working space, compute the others. Below `LOCAL_LIMBS`,
    /// it also tells `overflowing_pow_bounded` and `buffer_passes_budget` that the budget is below
    /// a kibibyte.
    const PRODUCT_LIMBS: usize = smaller($crate::TABLE_BUDGET, 1024) / LIMB_BYTES;

    /// Returns `true` if a shell that `TABLE_BUDGET` limits declares fewer arrays than the `arrays`
    /// of `limbs` limbs of its fast form: they pass the budget, and its plain form declares `plain`
    /// of them.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn over_budget(arrays: usize, plain: usize, limbs: usize) -> bool {
      arrays > plain
        && arrays.saturating_mul(limbs).saturating_mul(LIMB_BYTES) > $crate::TABLE_BUDGET
    }

    /// Returns `true` if the local buffer passes `TABLE_BUDGET` and is no smaller than the `plain`
    /// arrays of `limbs` limbs that the shell's plain form declares, which then takes its place.
    const fn buffer_passes_budget(plain: usize, limbs: usize) -> bool {
      PRODUCT_LIMBS < LOCAL_LIMBS && plain.saturating_mul(limbs) <= LOCAL_LIMBS
    }

    /// The limbs of the local buffer of a call that can take the heap, at most a kibibyte and
    /// capped at `WORK_STACK`: `with_work` computes in it before it allocates, and a fold of
    /// products takes its block only for a step that needs more.
    #[cfg(any(feature = "std", feature = "alloc"))]
    const SPILL_LIMBS: usize = $crate::LOCAL_WORK / LIMB_BYTES;

    /// Returns `true` when `arrays` arrays of `limbs` limbs exceed `WORK_STACK` bytes, saturating
    /// so wide sizes never wrap.
    #[cfg(any(feature = "std", feature = "alloc"))]
    pub(crate) const fn spills(arrays: usize, limbs: usize) -> bool {
      arrays.saturating_mul(limbs).saturating_mul(LIMB_BYTES) > $crate::WORK_STACK
    }

    /// Returns `true` if `need` limbs take at most `largest` bytes. A heap arm passes the largest
    /// allocation of the target, `isize::MAX` bytes, beyond which a block's layout is invalid and
    /// `vec!` panics before it allocates: a need past it computes as the const shell does.
    #[cfg(any(test, feature = "std", feature = "alloc"))]
    pub(crate) const fn fits_allocation(need: usize, largest: usize) -> bool {
      need <= largest / LIMB_BYTES
    }

    /// Calls `body` with `need` zeroed limbs of working space: from a local buffer of `SPILL_LIMBS`
    /// when it holds them, and otherwise from one zeroed heap allocation freed before this call
    /// returns, which the `zeroize` feature zeroes first. Requires `need` limbs to fit an
    /// allocation, as `fits_allocation` checks.
    #[cfg(any(feature = "std", feature = "alloc"))]
    pub(crate) fn with_work<T>(need: usize, body: impl FnOnce(&mut [Limb]) -> T) -> T {
      if need <= SPILL_LIMBS {
        let mut local: [Limb; SPILL_LIMBS] = [0; SPILL_LIMBS];
        body(local.split_at_mut(need).0)
      } else {
        let mut work = $crate::int::work::WorkBuf::new($crate::std::vec![0; need]);
        body(&mut work)
      }
    }

    /// Compile-time shape of a working-space region for a non-`const` kernel family.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    pub(crate) trait Region<const N: usize> {
      /// Number of storage arrays for the primary stack frame and spill check.
      const ARRAYS: usize;
      /// Closed-form limb bound checked against `ARRAYS * N`.
      const BOUND: usize;
      /// Primary stack-array count (zero when the fast form is skipped in favor of `PLAIN_ARRAYS`).
      const FAST_ARRAYS: usize = Self::ARRAYS;
      /// Optional stack-array count for a `PLAIN` fallback when the primary frame is not taken.
      const PLAIN_ARRAYS: usize = 0;
      /// Whether the primary stack-array frame is gated by `TABLE_BUDGET`.
      const BUDGETED: bool = false;
      /// Limb count compared against `TABLE_BUDGET` when `BUDGETED` holds.
      const BUDGET_LIMBS: usize = Self::BOUND;
      /// Whether the family can fall back to `PLAIN` thresholds in `LOCAL_LIMBS`.
      const HAS_PLAIN: bool = false;
      /// Whether the family scales a sliding-window table capacity (`pow_mod_neg_at_with`).
      const TABLE: bool = false;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct SingleArrayRegion;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize> Region<N> for SingleArrayRegion {
      const ARRAYS: usize = 1;
      const BOUND: usize = N;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    pub(crate) trait RegionBody<S, Out> {
      #[track_caller]
      fn run(self, work: &mut [Limb], t: Thresholds, cap: usize, state: S) -> Out;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    pub(crate) struct PlainBody<F>(pub(crate) F);

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<S, Out, F: FnOnce(&mut [Limb], Thresholds, usize, S) -> Out> RegionBody<S, Out>
      for PlainBody<F>
    {
      #[inline]
      #[track_caller]
      fn run(self, work: &mut [Limb], t: Thresholds, cap: usize, state: S) -> Out {
        (self.0)(work, t, cap, state)
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn region_spill_local<S, Out, B: RegionBody<S, Out>>(
      need: usize,
      t: Thresholds,
      cap: usize,
      state: S,
      body: B,
    ) -> Out {
      let mut local = [0; SPILL_LIMBS];
      body.run(local.split_at_mut(need).0, t, cap, state)
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    #[track_caller]
    fn region_heap<S, Out, B: RegionBody<S, Out>>(
      need: usize,
      t: Thresholds,
      cap: usize,
      state: S,
      body: B,
    ) -> Out {
      let mut work = $crate::int::work::WorkBuf::new($crate::std::vec![0; need]);
      body.run(&mut work, t, cap, state)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    #[track_caller]
    fn region_local<S, Out, B: RegionBody<S, Out>>(
      need: usize,
      t: Thresholds,
      cap: usize,
      state: S,
      body: B,
    ) -> Out {
      let mut local = [0; LOCAL_LIMBS];
      body.run(local.split_at_mut(need).0, t, cap, state)
    }

    #[cfg(all(
      not(target_pointer_width = "16"),
      any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      )
    ))]
    #[inline(never)]
    #[track_caller]
    fn region_arrays<const N: usize, const K: usize, S, Out, B: RegionBody<S, Out>>(
      t: Thresholds,
      cap: usize,
      state: S,
      body: B,
    ) -> Out {
      let mut buf = [[0; N]; K];
      body.run(buf.as_flattened_mut(), t, cap, state)
    }

    #[cfg(all(
      not(target_pointer_width = "16"),
      any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      )
    ))]
    #[inline]
    #[track_caller]
    fn try_region_arrays<const N: usize, F: Region<N>, const PLAIN_FALLBACK: bool, S, Out, B>(
      state: S,
      t: Thresholds,
      cap: usize,
      body: B,
    ) -> Result<Out, (S, B)>
    where
      B: RegionBody<S, Out>,
    {
      const COUNTS: [usize; 15] = $crate::int::limb_layer::REGION_ARRAY_COUNTS;
      if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[0]
          && arrays_fit_object(COUNTS[0], N)
      } {
        Ok(region_arrays::<N, { COUNTS[0] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[1]
          && arrays_fit_object(COUNTS[1], N)
      } {
        Ok(region_arrays::<N, { COUNTS[1] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[2]
          && arrays_fit_object(COUNTS[2], N)
      } {
        Ok(region_arrays::<N, { COUNTS[2] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[3]
          && arrays_fit_object(COUNTS[3], N)
      } {
        Ok(region_arrays::<N, { COUNTS[3] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[4]
          && arrays_fit_object(COUNTS[4], N)
      } {
        Ok(region_arrays::<N, { COUNTS[4] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[5]
          && arrays_fit_object(COUNTS[5], N)
      } {
        Ok(region_arrays::<N, { COUNTS[5] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[6]
          && arrays_fit_object(COUNTS[6], N)
      } {
        Ok(region_arrays::<N, { COUNTS[6] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[7]
          && arrays_fit_object(COUNTS[7], N)
      } {
        Ok(region_arrays::<N, { COUNTS[7] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[8]
          && arrays_fit_object(COUNTS[8], N)
      } {
        Ok(region_arrays::<N, { COUNTS[8] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[9]
          && arrays_fit_object(COUNTS[9], N)
      } {
        Ok(region_arrays::<N, { COUNTS[9] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[10]
          && arrays_fit_object(COUNTS[10], N)
      } {
        Ok(region_arrays::<N, { COUNTS[10] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[11]
          && arrays_fit_object(COUNTS[11], N)
      } {
        Ok(region_arrays::<N, { COUNTS[11] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[12]
          && arrays_fit_object(COUNTS[12], N)
      } {
        Ok(region_arrays::<N, { COUNTS[12] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[13]
          && arrays_fit_object(COUNTS[13], N)
      } {
        Ok(region_arrays::<N, { COUNTS[13] }, _, _, _>(t, cap, state, body))
      } else if const {
        (if PLAIN_FALLBACK { F::PLAIN_ARRAYS } else { F::FAST_ARRAYS }) == COUNTS[14]
          && arrays_fit_object(COUNTS[14], N)
      } {
        Ok(region_arrays::<N, { COUNTS[14] }, _, _, _>(t, cap, state, body))
      } else {
        Err((state, body))
      }
    }

    /// Lends a zeroed working-space region for family `F` from `SPILL_LIMBS`, `WorkBuf`,
    /// `LOCAL_LIMBS`, or `K` arrays in separate `#[inline(never)]` frames, or returns `Err(state)`
    /// when no region can be taken so the caller runs its single-array fallback.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    #[track_caller]
    pub(crate) fn with_region<const N: usize, F: Region<N>, S, Out, B>(
      place: Work,
      state: S,
      need: impl Fn(Thresholds, usize) -> usize,
      body: B,
    ) -> Result<Out, S>
    where
      B: RegionBody<S, Out>,
    {
      const {
        assert!(F::BOUND <= F::ARRAYS.saturating_mul(N));
        assert!(F::FAST_ARRAYS <= F::ARRAYS);
        assert!($crate::int::limb_layer::is_region_array_count(F::FAST_ARRAYS));
        assert!($crate::int::limb_layer::is_region_array_count(F::PLAIN_ARRAYS));
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(F::ARRAYS, N) } {
        let cap = if const { F::TABLE } {
          const { heap_table_limbs($crate::TABLE_BUDGET) }
        } else {
          0
        };
        let n = need(THRESHOLDS, cap);
        if fits_allocation(n, isize::MAX as usize) {
          if n <= SPILL_LIMBS {
            return Ok(region_spill_local(n, THRESHOLDS, cap, state, body));
          }
          return Ok(region_heap(n, THRESHOLDS, cap, state, body));
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      if const { F::TABLE } {
        #[cfg(not(target_pointer_width = "16"))]
        let (state, body) = if const { arrays_fit_object(F::ARRAYS, N) } {
          let stack_cap = const { table_arrays(N).saturating_mul(N) };
          if const { F::ARRAYS.saturating_mul(N) > LOCAL_LIMBS } {
            let n = need(THRESHOLDS, stack_cap);
            if n <= LOCAL_LIMBS {
              return Ok(region_local(n, THRESHOLDS, stack_cap, state, body));
            }
          }
          match try_region_arrays::<N, F, false, _, _, _>(state, THRESHOLDS, stack_cap, body) {
            Ok(out) => return Ok(out),
            Err(back) => back,
          }
        } else {
          (state, body)
        };
        let mut plain = false;
        loop {
          let t = if plain { PLAIN } else { THRESHOLDS };
          let mut cap = 0;
          if need(t, 0) <= LOCAL_LIMBS {
            cap = LOCAL_LIMBS;
            while need(t, cap) > LOCAL_LIMBS {
              cap /= 2;
            }
          }
          let n = need(t, cap);
          if n <= LOCAL_LIMBS {
            return Ok(region_local(n, t, cap, state, body));
          }
          if plain {
            return Err(state);
          }
          plain = true;
        }
      }
      if const { cfg!(target_pointer_width = "16") || F::ARRAYS.saturating_mul(N) > LOCAL_LIMBS } {
        let n = need(THRESHOLDS, 0);
        if n <= LOCAL_LIMBS {
          return Ok(region_local(n, THRESHOLDS, 0, state, body));
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      let (state, body) = if const {
        !F::BUDGETED || F::BUDGET_LIMBS.saturating_mul(LIMB_BYTES) <= $crate::TABLE_BUDGET
      } {
        match try_region_arrays::<N, F, false, _, _, _>(state, THRESHOLDS, 0, body) {
          Ok(out) => return Ok(out),
          Err(back) => back,
        }
      } else {
        (state, body)
      };
      if const {
        F::HAS_PLAIN
          && (F::PLAIN_ARRAYS == 0
            || cfg!(target_pointer_width = "16")
            || (F::ARRAYS.saturating_mul(N) > LOCAL_LIMBS
              && (!F::BUDGETED
                || F::BUDGET_LIMBS.saturating_mul(LIMB_BYTES) > $crate::TABLE_BUDGET)))
      } {
        let plain = need(PLAIN, 0);
        if plain <= LOCAL_LIMBS {
          return Ok(region_local(plain, PLAIN, 0, state, body));
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { F::PLAIN_ARRAYS > 0 } {
        match try_region_arrays::<N, F, true, _, _, _>(state, PLAIN, 0, body) {
          Ok(out) => return Ok(out),
          Err((s, _)) => return Err(s),
        }
      }
      Err(state)
    }

    /// A dividend of ln limbs and one spare limb, the divisor and any recursive
    /// scratch. A normalization carry includes the spare limb in the division.
    const fn div_rem_need(ln: usize, dn: usize, carry: bool, t: Thresholds) -> usize {
      let halves = if halves_for(ln, dn, t) {
        let nn = if carry { ln + 1 } else { ln };
        divide_by_halves_need(nn, dn, t)
      } else {
        0
      };
      ln.saturating_add(1)
        .saturating_add(dn)
        .saturating_add(halves)
    }

    /// The arrays of the storage that `div_rem` declares as its working space for a storage of `n`
    /// limbs: three hold the limbs of `div_rem_bound` below the storages where the division by
    /// halves runs, and stable Rust names no array of `2 * n + 1` limbs for a generic `n`; four
    /// from there.
    const fn div_rem_arrays(n: usize) -> usize {
      if n < 2 * THRESHOLDS.division_halves { 3 } else { 4 }
    }

    /// With a quotient destination the numerator and divisor need at most
    /// 2n+1 limbs. From twice the halves threshold, 4n also covers the recursive
    /// scratch. A missing quotient is charged separately in `division_bound`.
    const fn div_rem_bound(n: usize, t: Thresholds) -> usize {
      if n < 2 {
        0
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(2).saturating_add(1)
      } else {
        n.saturating_mul(4)
      }
    }

    /// The `B` bits of `high * 2^B + low` that start `shift` bits below the top of `high`. Requires
    /// `shift < B`.
    const fn top_bits(high: Limb, low: Limb, shift: u32) -> Limb {
      // A shift of zero takes no bits from the limb below, and the shift by `B` bits would
      // overflow.
      if shift == 0 {
        high
      } else {
        high << shift | low >> (Limb::BITS - shift)
      }
    }

    // Lengths, signs and the end of each complement carry chain survive
    // allocation without either a second scan or a storage-sized copy.
    #[inline]
    const fn div_operand<const SIGNED: bool>(a: MagSlice<'_, SIGNED>) -> DivOperand {
      DivOperand {
        len: a.len(),
        first: if SIGNED { a.first_nz } else { 0 },
        negative: a.is_negative(),
      }
    }

    #[inline]
    const fn div_view<const SIGNED: bool>(raw: &[Limb], span: DivOperand) -> MagSlice<'_, SIGNED> {
      MagSlice {
        limbs: raw.split_at(span.len).0,
        first_nz: if SIGNED { span.first } else { 0 },
        neg: SIGNED && span.negative,
      }
    }

    /// All comparisons here are on magnitudes. Among negative operands only
    /// the logical minimum has a magnitude of exactly `bits` bits.
    #[inline(always)]
    pub(crate) const fn division_plan<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) -> Result<DivPlan, DivError> {
      let b = mag_view::<N, SIGNED>(rhs);
      if b.is_zero() {
        return Err(DivError::Zero);
      }
      let a = mag_view::<N, SIGNED>(lhs);
      let kind = if b.is_one() {
        if a.is_negative() && b.is_negative() && a.bit_length() == bits {
          return Err(DivError::Overflow);
        }
        DivKind::Unit
      } else if b.len() == 1 && a.len() > 1 {
        DivKind::Word
      } else {
        match cmp_mag(a, b) {
          Ordering::Less => DivKind::Below,
          Ordering::Equal => DivKind::Equal,
          Ordering::Greater if b.len() == 1 => DivKind::Word,
          Ordering::Greater if a.len() == b.len() &&
            b.limb(b.len() - 1).leading_zeros()
              < a.limb(a.len() - 1).leading_zeros() + Limb::BITS / 2 => DivKind::Estimate,
          Ordering::Greater => DivKind::Long,
        }
      };
      Ok(DivPlan { lhs: div_operand(a), rhs: div_operand(b), kind })
    }

    struct Division<'a, 'o, const N: usize, const SIGNED: bool, const ZEROED: bool> {
      a: MagSlice<'a, SIGNED>,
      b: MagSlice<'a, SIGNED>,
      q: Option<&'o mut [Limb; N]>,
      r: Option<&'o mut [Limb; N]>,
      mode: DivMode,
    }

    #[inline]
    const fn needs_half(mode: DivMode) -> bool {
      matches!(mode, DivMode::Round(
        RoundingMode::HalfEven | RoundingMode::HalfUp | RoundingMode::HalfDown
      ))
    }

    // Compare 2r to d from the bottom. Each higher differing limb
    // supersedes the previous comparison. No doubled array is needed.
    #[inline]
    const fn compare_double(
      r: Limb, d: Limb, carry: Limb, lower: Ordering,
    ) -> (Limb, Ordering) {
      let twice = (r << 1) | carry;
      let order = if twice < d {
        Ordering::Less
      } else if twice > d {
        Ordering::Greater
      } else {
        lower
      };
      (r >> (Limb::BITS - 1), order)
    }

    const fn compare_half<const RS: bool, const DS: bool>(
      r: MagSlice<'_, RS>, d: MagSlice<'_, DS>,
    ) -> Ordering {
      let mut carry = 0;
      let mut order = Ordering::Equal;
      let mut i = 0;
      while i < d.len() {
        let word = if i < r.len() { r.limb(i) } else { 0 };
        (carry, order) = compare_double(word, d.limb(i), carry, order);
        i += 1;
      }
      if carry != 0 { Ordering::Greater } else { order }
    }

    #[inline]
    const fn round_increment(
      q: &[Limb], negative: bool, mode: RoundingMode, half: Ordering,
    ) -> bool {
      rounding::increments(
        mode, negative, false, half, q[0] & 1 != 0,
        matches!(mode, RoundingMode::Up05)
          && remainder_by_limb(MagSlice::<false>::plain(q), 5) == 0,
      )
    }

    /// Writes `|a| - |b|` into `out` and zeroes the spare limbs above `b.len()`
    /// unless `ZEROED` holds. Requires `a.len() == b.len()` and `|a| >= |b|`.
    #[inline]
    const fn sub_mag_into<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      out: &mut [Limb; N], a: MagSlice<'_, SIGNED>, b: MagSlice<'_, SIGNED>,
    ) {
      let n = b.len();
      let (low, high) = out.split_at_mut(n);
      if !a.is_negative() && !b.is_negative() {
        let a_lo = a.limbs.split_at(n).0;
        let b_lo = b.limbs.split_at(n).0;
        let mut borrow = false;
        let mut i = 0;
        if const { usize::BITS == 64 && Limb::BITS == 64 && N >= 16 } {
          while i + 1 < n {
            let x = a_lo[i] as u128 | ((a_lo[i + 1] as u128) << 64);
            let y = b_lo[i] as u128 | ((b_lo[i + 1] as u128) << 64);
            let (pair, first) = x.overflowing_sub(y);
            let (pair, second) = pair.overflowing_sub(borrow as u128);
            low[i] = pair as Limb;
            low[i + 1] = (pair >> 64) as Limb;
            borrow = first | second;
            i += 2;
          }
        }
        while i < n {
          (low[i], borrow) = add_sub_word::<true>(a_lo[i], b_lo[i], borrow);
          i += 1;
        }
        debug_assert!(!borrow);
      } else {
        a.copy_into(low);
        let borrow = sub_mag_assign(low, b);
        debug_assert!(!borrow);
      }
      if !ZEROED {
        clear(high);
      }
    }

    /// Writes `|a| - q * |b|` into `out` in one pass for non-negative inputs,
    /// returning the borrow limb and whether the result is zero.
    #[inline]
    const fn submul_mag_into<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      out: &mut [Limb; N], a: MagSlice<'_, SIGNED>, b: MagSlice<'_, SIGNED>, q: Limb,
    ) -> (Limb, bool) {
      let n = b.len();
      let (low, high) = out.split_at_mut(n);
      let (borrow, exact) = if !a.is_negative() && !b.is_negative() {
        let a_lo = a.limbs.split_at(n).0;
        let b_lo = b.limbs.split_at(n).0;
        let mut carry: Limb = 0;
        let mut any: Limb = 0;
        let mut i = 0;
        while i < n {
          let (prod_lo, prod_hi) = $carrying_mul_add(q, b_lo[i], carry, 0);
          let (diff, under) = a_lo[i].overflowing_sub(prod_lo);
          low[i] = diff;
          any |= diff;
          carry = prod_hi + under as Limb;
          i += 1;
        }
        (carry, any == 0)
      } else {
        a.copy_into(low);
        let borrow = submul_mag_limb(low, b, q);
        (borrow, zero_limbs(low) == n)
      };
      if !ZEROED {
        clear(high);
      }
      (borrow, exact)
    }

    impl<const N: usize, const SIGNED: bool, const ZEROED: bool>
      Division<'_, '_, N, SIGNED, ZEROED>
    {
      /// A nonzero remainder implies |divisor| >= 2, so a unit increase
      /// in quotient magnitude fits. Euclidean division increases it for
      /// a negative dividend even when the truncating quotient is zero.
      #[inline]
      const fn finish(self, exact: bool, half: Ordering, last: Limb) -> DivFlags {
        let euclid = matches!(self.mode, DivMode::Euclid) && self.a.is_negative() && !exact;
        let negative = self.a.is_negative() != self.b.is_negative();
        let mut away = euclid;
        if let (false, DivMode::Round(mode)) = (exact, self.mode) {
          away = match &self.q {
            Some(q) => round_increment(q.as_slice(), negative, mode, half),
            None => rounding::increments(mode, negative, false, half, last & 1 != 0, last % 5 == 0),
          };
        }
        if let Some(q) = self.q {
          if away {
            let carry = increment(q, 1);
            debug_assert!(!carry);
          }
          if negative {
            negate_in_place(q);
          }
        }
        if let Some(r) = self.r {
          if euclid {
            rsub_mag_assign(r.split_at_mut(self.b.len()).0, self.b);
          } else if !exact && self.a.is_negative() && !matches!(self.mode, DivMode::Multiple) {
            negate_in_place(r);
          }
        }
        DivFlags { exact, away }
      }

      /// Only the halves kernel needs separate quotient limbs. The returned
      /// top digit is a scalar. A normalization carry adds one low digit.
      const fn need(&self, t: Thresholds) -> usize {
        let (ln, dn) = (self.a.len(), self.b.len());
        let carry = self.a.limb(ln - 1).leading_zeros() < self.b.limb(dn - 1).leading_zeros();
        division_need(ln, dn, carry, self.q.is_none(), t)
      }

      /// A single pass subtracts the estimated product, keeping just the
      /// borrow and rounding facts when no remainder was requested.
      const fn subtract_digit(&self, digit: Limb) -> (Limb, bool, Ordering) {
        let (mut borrow, mut any, mut carry) = (0, 0, 0);
        let mut half = Ordering::Equal;
        let mut i = 0;
        while i < self.b.len() {
          let word = self.b.limb(i);
          let (low, high) = $carrying_mul_add(digit, word, borrow, 0);
          let (diff, under) = self.a.limb(i).overflowing_sub(low);
          borrow = high + under as Limb;
          any |= diff;
          if needs_half(self.mode) {
            (carry, half) = compare_double(diff, word, carry, half);
          }
          i += 1;
        }
        (borrow, any == 0, if carry != 0 { Ordering::Greater } else { half })
      }

      /// With equal leading bit positions the quotient is one. Otherwise
      /// the divisor's retained prefix has more than half a limb of bits.
      /// The estimate exceeds the true quotient by at most one, since the
      /// neglected fraction changes their ratio by less than one.
      #[inline]
      const fn estimate(mut self) -> DivFlags {
        let n = self.a.len();
        let top = self.a.limb(n - 1);
        let shift = top.leading_zeros();
        let other = self.b.limb(n - 1);
        let mut digit = if shift == other.leading_zeros() {
          1
        } else {
          top_bits(top, self.a.limb(n - 2), shift)
            / top_bits(other, self.b.limb(n - 2), shift)
        };
        let (exact, half) = if let Some(ref mut r) = self.r {
          if digit == 1 {
            // Preflight excluded equality, so the remainder cannot be zero.
            sub_mag_into::<N, SIGNED, ZEROED>(*r, self.a, self.b);
            let half = if needs_half(self.mode) {
              compare_half::<false, SIGNED>(MagSlice::plain(r.split_at(n).0), self.b)
            } else {
              Ordering::Less
            };
            (false, half)
          } else {
            let (borrow, mut exact) =
              submul_mag_into::<N, SIGNED, ZEROED>(*r, self.a, self.b, digit);
            if borrow != 0 {
              digit -= 1;
              let carry = add_mag_n(r.split_at_mut(n).0, self.b);
              debug_assert!(carry, "the add-back cancels the borrow");
              exact = zero_limbs(r.split_at(n).0) == n;
            }
            let half = if !exact && needs_half(self.mode) {
              compare_half::<false, SIGNED>(MagSlice::plain(r.split_at(n).0), self.b)
            } else {
              Ordering::Less
            };
            (exact, half)
          }
        } else if digit == 1 && !needs_half(self.mode) {
          (false, Ordering::Less)
        } else {
          let (borrow, exact, half) = self.subtract_digit(digit);
          if borrow == 0 {
            (exact, half)
          } else {
            digit -= 1;
            let (borrow, exact, half) = self.subtract_digit(digit);
            debug_assert!(borrow == 0);
            (exact, half)
          }
        };
        if let Some(ref mut q) = self.q {
          q[0] = digit;
          if !ZEROED {
            clear(q.split_at_mut(1).1);
          }
        }
        self.finish(exact, half, digit)
      }

      #[inline(always)]
      const fn dispatch(mut self, kind: DivKind) -> DivFlags {
        let mut half = Ordering::Less;
        let mut last = 0;
        let exact = match kind {
          DivKind::Unit => {
            if let Some(ref mut q) = self.q {
              if ZEROED {
                self.a.copy_into(q.split_at_mut(self.a.len()).0);
              } else {
                self.a.write_into(*q);
              }
            }
            if !ZEROED && let Some(ref mut r) = self.r {
              clear(*r);
            }
            true
          }
          DivKind::Below => {
            if !ZEROED && let Some(ref mut q) = self.q {
              clear(*q);
            }
            if let Some(ref mut r) = self.r {
              if ZEROED {
                self.a.copy_into(r.split_at_mut(self.a.len()).0);
              } else {
                self.a.write_into(*r);
              }
            }
            if needs_half(self.mode) {
              half = compare_half::<SIGNED, SIGNED>(self.a, self.b);
            }
            self.a.is_zero()
          }
          DivKind::Equal => {
            if let Some(ref mut q) = self.q {
              q[0] = 1;
              if !ZEROED {
                clear(q.split_at_mut(1).1);
              }
            }
            if !ZEROED && let Some(ref mut r) = self.r {
              clear(*r);
            }
            true
          }
          DivKind::Word => {
            let d = self.b.limb(0);
            let rem = if let Some(ref mut q) = self.q {
              divide_word::<SIGNED, true, false, ZEROED>(*q, self.a, d).0
            } else if matches!(self.mode, DivMode::Round(
              RoundingMode::HalfEven | RoundingMode::Up05
            )) {
              let (rem, digit) = divide_word::<SIGNED, false, true, false>(&mut [], self.a, d);
              last = digit;
              rem
            } else {
              remainder_by_limb::<SIGNED>(self.a, d)
            };
            if let Some(ref mut r) = self.r {
              r[0] = rem;
              if !ZEROED {
                clear(r.split_at_mut(1).1);
              }
            }
            if needs_half(self.mode) {
              half = if rem < d - rem { Ordering::Less }
                else if rem > d - rem { Ordering::Greater } else { Ordering::Equal };
            }
            rem == 0
          }
          DivKind::Estimate => return self.estimate(),
          DivKind::Long => return self.on_stack(),
        };
        self.finish(exact, half, last)
      }
    }

    // The limb radix is 6 modulo 10. A missing quotient needs only the
    // low decimal digit for HalfEven or Up05. The other modes ignore it.
    #[inline]
    const fn push_quotient_digit(last: Limb, word: Limb) -> Limb {
      (6 * last + word % 10) % 10
    }

    #[inline]
    const fn quotient_digit(low: &[Limb], high: Limb, mode: DivMode) -> Limb {
      if matches!(mode, DivMode::Round(RoundingMode::HalfEven)) {
        return if low.is_empty() { high } else { low[0] };
      }
      if !matches!(mode, DivMode::Round(RoundingMode::Up05)) {
        return 0;
      }
      let mut last = high % 10;
      let mut i = low.len();
      while i != 0 {
        i -= 1;
        last = push_quotient_digit(last, low[i]);
      }
      last
    }

    /// STORE, DIGIT and ZEROED are compile-time choices. No destination test,
    /// decimal reduction or sign conversion survives inside an unsigned
    /// quotient loop. `value` can have leading zero limbs.
    #[inline]
    const fn divide_word<
      const SIGNED: bool,
      const STORE: bool,
      const DIGIT: bool,
      const ZEROED: bool,
    >(
      out: &mut [Limb], value: MagSlice<'_, SIGNED>, divisor: Limb,
    ) -> (Limb, Limb) {
      let len = value.len();
      let q = if STORE {
        let (q, padding) = out.split_at_mut(len);
        if !ZEROED {
          clear(padding);
        }
        q
      } else {
        out
      };
      let mut last = 0;
      if len < RECIPROCAL_LIMBS {
        let mut rem = 0;
        let mut i = len;
        if i != 0 {
          i -= 1;
          let top = value.limb(i);
          if STORE { q[i] = top / divisor; }
          if DIGIT { last = (top / divisor) % 10; }
          rem = top % divisor;
        }
        while i != 0 {
          i -= 1;
          let (digit, next) = $div_rem_wide(rem, value.limb(i), divisor);
          if STORE { q[i] = digit; }
          if DIGIT { last = push_quotient_digit(last, digit); }
          rem = next;
        }
        return (rem, last);
      }
      let shift = divisor.leading_zeros();
      let d = divisor << shift;
      let v = $reciprocal(d);
      if shift == 0 {
        let mut rem = 0;
        let mut i = len;
        while i != 0 {
          i -= 1;
          let limb = value.limb(i);
          let (digit, next) = if rem == 0 {
            ((limb >= d) as Limb, if limb >= d { limb - d } else { limb })
          } else {
            div_2by1(rem, limb, d, v)
          };
          if STORE {
            q[i] = digit;
          }
          if DIGIT {
            last = push_quotient_digit(last, digit);
          }
          rem = next;
        }
        return (rem, last);
      }
      let right = Limb::BITS - shift;
      let mut prev = value.limb(len - 1);
      let mut rem = prev >> right;
      let mut i = len - 1;
      while i != 0 {
        let next_word = value.limb(i - 1);
        let limb = (prev << shift) | (next_word >> right);
        let (digit, next) = div_2by1(rem, limb, d, v);
        if STORE {
          q[i] = digit;
        }
        if DIGIT {
          last = push_quotient_digit(last, digit);
        }
        rem = next;
        prev = next_word;
        i -= 1;
      }
      let (digit, next) = div_2by1(rem, prev << shift, d, v);
      if STORE {
        q[0] = digit;
      }
      if DIGIT {
        last = push_quotient_digit(last, digit);
      }
      (next >> shift, last)
    }

    const fn halves_for(ln: usize, dn: usize, t: Thresholds) -> bool {
      dn >= t.division_halves && ln >= dn.saturating_add(t.division_halves)
    }

    const fn division_need(
      ln: usize, dn: usize, carry: bool, omit: bool, t: Thresholds,
    ) -> usize {
      let pair = div_rem_need(ln, dn, carry, t);
      if omit && halves_for(ln, dn, t) {
        pair.saturating_add(ln - dn + carry as usize)
      } else {
        pair
      }
    }

    // The extra quotient region, when live, holds nn-dn <= N-1 limbs.
    const fn division_bound(n: usize, omit: bool, t: Thresholds) -> usize {
      let pair = div_rem_bound(n, t);
      if omit && n >= t.division_halves.saturating_mul(2) {
        pair.saturating_add(n)
      } else {
        pair
      }
    }

    const fn division_arrays(n: usize, omit: bool) -> usize {
      let pair = div_rem_arrays(n);
      if omit && pair == 4 { 5 } else { pair }
    }

    impl<const N: usize, const SIGNED: bool, const ZEROED: bool>
      Division<'_, '_, N, SIGNED, ZEROED>
    {
      /// The shift preserves exactness and the comparison with half the
      /// divisor. Only a requested remainder is shifted back.
      #[inline]
      const fn normalized(
        &mut self, rem: &[Limb], dp: &[Limb], shift: u32, last: Limb,
      ) -> (bool, Ordering, Limb) {
        let exact = zero_limbs(rem) == rem.len();
        let half = if !exact && needs_half(self.mode) {
          compare_half::<false, false>(MagSlice::plain(rem), MagSlice::plain(dp))
        } else {
          Ordering::Less
        };
        if let Some(ref mut r) = self.r {
          let (low, padding) = r.split_at_mut(rem.len());
          right_shift_run(low, rem, 0, shift);
          if !ZEROED {
            clear(padding);
          }
        }
        (exact, half, last)
      }

      /// Schoolbook leaves the low quotient digits in the high part
      /// of np. The halves kernel needs a distinct output even when
      /// the caller will discard those digits.
      const fn long_in_raw(&mut self, work: &mut [Limb], t: &Thresholds) -> (bool, Ordering, Limb) {
        let (ln, dn) = (self.a.len(), self.b.len());
        debug_assert!(ln >= dn && dn >= 2 && work.len() >= self.need(*t));
        let (np, rest) = work.split_at_mut(ln + 1);
        let (dp, scratch) = rest.split_at_mut(dn);
        let shift = self.b.limb(dn - 1).leading_zeros();
        let lost = self.b.shift_left_into(dp, shift);
        debug_assert!(lost == 0);
        let top = self.a.shift_left_into(np.split_at_mut(ln).0, shift);
        np[ln] = top;
        let nn = ln + (top != 0) as usize;
        let (np, _) = np.split_at_mut(nn);
        let qn = nn - dn;
        let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
        let halves = if const { N < 2 * THRESHOLDS.division_halves }
          && t.division_halves >= THRESHOLDS.division_halves
        {
          false
        } else {
          halves_for(ln, dn, *t)
        };
        let high = if halves {
          if let Some(ref mut q) = self.q {
            divide_by_halves(q.split_at_mut(qn).0, np, dp, v, scratch, *t)
          } else {
            let (digits, rest) = scratch.split_at_mut(qn);
            divide_by_halves(digits, np, dp, v, rest, *t)
          }
        } else {
          divide_schoolbook(np, dp, v)
        };
        if let Some(ref mut q) = self.q {
          if !halves {
            copy_limbs(q.split_at_mut(qn).0, np.split_at(dn).1);
          }
          q[qn] = high;
          if !ZEROED {
            clear(q.split_at_mut(qn + 1).1);
          }
        }
        let last = if self.q.is_none() {
          let low = if halves { scratch.split_at(qn).0 } else { np.split_at(dn).1 };
          quotient_digit(low, high, self.mode)
        } else {
          0
        };
        self.normalized(np.split_at(dn).0, dp, shift, last)
      }

      #[cfg(test)]
      const fn long_in(mut self, work: &mut [Limb], t: Thresholds) -> DivFlags {
        let (exact, half, last) = self.long_in_raw(work, &t);
        self.finish(exact, half, last)
      }

      /// Each array fits separately. Keep the normalization carry in a
      /// scalar and consume that window first, even for a full dividend.
      #[inline(never)]
      const fn single_raw(&mut self) -> (bool, Ordering, Limb) {
        let (ln, dn) = (self.a.len(), self.b.len());
        let mut numerator = [0; N];
        let mut divisor = [0; N];
        let np = numerator.split_at_mut(ln).0;
        let dp = divisor.split_at_mut(dn).0;
        let shift = self.b.limb(dn - 1).leading_zeros();
        let lost = self.b.shift_left_into(dp, shift);
        debug_assert!(lost == 0);
        let top = self.a.shift_left_into(np, shift);
        let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
        let high = if top != 0 {
          let digit = divide_top_window(np, top, dp, v);
          let carry = divide_schoolbook(np, dp, v);
          debug_assert!(carry == 0);
          digit
        } else {
          divide_schoolbook(np, dp, v)
        };
        if let Some(ref mut q) = self.q {
          let qn = ln - dn;
          copy_limbs(q.split_at_mut(qn).0, np.split_at(dn).1);
          q[qn] = high;
          if !ZEROED {
            clear(q.split_at_mut(qn + 1).1);
          }
        }
        let last = if self.q.is_none() {
          quotient_digit(np.split_at(dn).1, high, self.mode)
        } else {
          0
        };
        self.normalized(np.split_at(dn).0, dp, shift, last)
      }

      #[cfg(test)]
      const fn single(mut self) -> DivFlags {
        let (exact, half, last) = self.single_raw();
        self.finish(exact, half, last)
      }

      #[inline(never)]
      const fn local_fast(&mut self, need: usize) -> (bool, Ordering, Limb) {
        let mut buf = [0; LOCAL_LIMBS];
        self.long_in_raw(buf.split_at_mut(need).0, &THRESHOLDS)
      }

      #[inline(never)]
      const fn local_plain(&mut self, need: usize) -> (bool, Ordering, Limb) {
        let mut buf = [0; LOCAL_LIMBS];
        self.long_in_raw(buf.split_at_mut(need).0, &PLAIN)
      }

      #[cfg(test)]
      #[inline(never)]
      const fn local(mut self, need: usize, t: Thresholds) -> DivFlags {
        let mut buf = [0; LOCAL_LIMBS];
        let (exact, half, last) = self.long_in_raw(buf.split_at_mut(need).0, &t);
        self.finish(exact, half, last)
      }

      #[cfg(not(target_pointer_width = "16"))]
      #[inline(never)]
      const fn arrays<const K: usize>(&mut self) -> (bool, Ordering, Limb) {
        let mut buf = [[0; N]; K];
        self.long_in_raw(buf.as_flattened_mut(), &THRESHOLDS)
      }

      #[inline]
      const fn on_stack(mut self) -> DivFlags {
        const {
          let pair = division_arrays(N, false).saturating_mul(N);
          let omitted = division_arrays(N, true).saturating_mul(N);
          assert!(division_bound(N, false, THRESHOLDS) <= pair);
          assert!(division_bound(N, true, THRESHOLDS) <= omitted);
        }
        let count = division_arrays(N, self.q.is_none());
        let (exact, half, last) = if const {
          cfg!(target_pointer_width = "16")
            || division_arrays(N, false).saturating_mul(N) > LOCAL_LIMBS
        } || (self.q.is_none() && const { division_arrays(N, true).saturating_mul(N) > LOCAL_LIMBS })
        {
          let need = self.need(THRESHOLDS);
          if need <= LOCAL_LIMBS {
            let res = self.local_fast(need);
            return self.finish(res.0, res.1, res.2);
          }
          self.on_stack_wide(count)
        } else {
          self.on_stack_wide(count)
        };
        self.finish(exact, half, last)
      }

      #[inline]
      const fn on_stack_wide(&mut self, count: usize) -> (bool, Ordering, Limb) {
        #[cfg(not(target_pointer_width = "16"))]
        {
          if const { div_rem_arrays(N) == 3 && arrays_fit_object(3, N) } {
            return self.arrays::<3>();
          }
          if const { div_rem_arrays(N) == 4 && arrays_fit_object(4, N) } && count == 4 {
            return self.arrays::<4>();
          }
          if const { div_rem_arrays(N) == 4 && arrays_fit_object(5, N) } {
            return self.arrays::<5>();
          }
        }
        #[cfg(target_pointer_width = "16")]
        let _ = count;
        let plain = self.need(PLAIN);
        if plain <= LOCAL_LIMBS {
          return self.local_plain(plain);
        }
        self.single_raw()
      }
    }

    #[inline]
    const fn division_request<'a, 'o, const N: usize, const SIGNED: bool, const ZEROED: bool>(
      q: Option<&'o mut [Limb; N]>, r: Option<&'o mut [Limb; N]>,
      lhs: &'a [Limb; N], rhs: &'a [Limb; N], plan: DivPlan, mode: DivMode,
    ) -> Division<'a, 'o, N, SIGNED, ZEROED> {
      Division { a: div_view::<SIGNED>(lhs, plan.lhs), b: div_view::<SIGNED>(rhs, plan.rhs), q, r, mode }
    }

    #[inline(always)]
    pub(crate) const fn division_into<
      const N: usize,
      const SIGNED: bool,
      const ZEROED: bool,
    >(
      q: Option<&mut [Limb; N]>, r: Option<&mut [Limb; N]>,
      lhs: &[Limb; N], rhs: &[Limb; N], plan: DivPlan, mode: DivMode,
    ) -> DivFlags {
      let request = division_request::<N, SIGNED, ZEROED>(q, r, lhs, rhs, plan, mode);
      request.dispatch(plan.kind)
    }

    #[inline(always)]
    pub(crate) fn division_into_at<
      const N: usize,
      const SIGNED: bool,
      const ZEROED: bool,
    >(
      q: Option<&mut [Limb; N]>, r: Option<&mut [Limb; N]>,
      lhs: &[Limb; N], rhs: &[Limb; N], plan: DivPlan, mode: DivMode, place: Work,
    ) -> DivFlags {
      let request = division_request::<N, SIGNED, ZEROED>(q, r, lhs, rhs, plan, mode);
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap()
        && matches!(plan.kind, DivKind::Long)
        && (const { spills(div_rem_arrays(N), N) }
          || (request.q.is_none() && const { spills(division_arrays(N, true), N) }))
      {
        let need = request.need(THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          let mut request = request;
          let (exact, half, last) =
            with_work(need, |work| request.long_in_raw(work, &THRESHOLDS));
          return request.finish(exact, half, last);
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      request.dispatch(plan.kind)
    }

    /// A next multiple is lhs with its remainder removed, plus one
    /// divisor only for equal signs and an inexact division. Compute on
    /// magnitudes so even the most negative divisor is representable.
    pub(crate) const fn finish_multiple<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], lhs: &[Limb; N], rhs: &[Limb; N],
      bits: u32, plan: DivPlan, exact: bool,
    ) -> bool {
      if exact {
        copy_limbs(out, lhs);
        return false;
      }
      let a = div_view::<SIGNED>(lhs, plan.lhs);
      let b = div_view::<SIGNED>(rhs, plan.rhs);
      let carry = if a.is_negative() == b.is_negative() {
        rsub_mag_assign(out.split_at_mut(b.len()).0, b);
        add_mag_assign(out, a)
      } else {
        rsub_mag_assign(out.split_at_mut(a.len()).0, a);
        false
      };
      finish_product::<N, SIGNED>(out, carry, a.is_negative(), bits, false)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn exact_long_need(ln: usize, dn: usize, carry: bool, t: Thresholds) -> usize {
      let base = div_rem_need(ln, dn, carry, t);
      if halves_for(ln, dn, t) {
        (ln - dn + 1).saturating_add(base)
      } else {
        base
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn exact_long_bound(n: usize, t: Thresholds) -> usize {
      n.saturating_add(div_rem_bound(n, t))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn exact_long_arrays(n: usize) -> usize {
      1 + div_rem_arrays(n)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn estimate_exact_digit<const SIGNED: bool>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
    ) -> Option<Limb> {
      let n = a.len();
      let top = a.limb(n - 1);
      let shift = top.leading_zeros();
      let other = b.limb(n - 1);
      if shift == other.leading_zeros() {
        // Preflight excluded equality, so a quotient of 1 always leaves a remainder.
        return None;
      }
      let mut digit =
        top_bits(top, a.limb(n - 2), shift) / top_bits(other, b.limb(n - 2), shift);
      if digit <= 1 {
        return None;
      }
      let check = |d: Limb| -> (Limb, bool) {
        let mut borrow: Limb = 0;
        let mut any: Limb = 0;
        let mut i = 0;
        while i < n {
          let (low, high) = $carrying_mul_add(d, b.limb(i), borrow, !a.limb(i));
          any |= !low;
          borrow = high;
          i += 1;
        }
        (borrow, any == 0)
      };
      let (borrow, exact) = check(digit);
      if borrow == 0 {
        if exact { Some(digit) } else { None }
      } else {
        digit -= 1;
        let (borrow, exact) = check(digit);
        debug_assert!(borrow == 0);
        if exact { Some(digit) } else { None }
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn exact_word_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      d: Limb,
      negative: bool,
      publish: impl FnOnce(&[Limb], Limb, bool) -> R,
    ) -> Option<R> {
      let mut buf = [0; N];
      let q = buf.split_at_mut(a.len()).0;
      let (rem, _) = divide_word::<SIGNED, true, false, true>(q, a, d);
      if rem == 0 {
        Some(publish(q, 0, negative))
      } else {
        None
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct ExactLongRegion;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize> Region<N> for ExactLongRegion {
      const ARRAYS: usize = exact_long_arrays(N);
      const BOUND: usize = exact_long_bound(N, THRESHOLDS);
      const HAS_PLAIN: bool = true;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn exact_long_in<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
      publish: impl FnOnce(&[Limb], Limb, bool) -> R,
    ) -> Option<R> {
      let (ln, dn) = (a.len(), b.len());
      let halves = if const { N < 2 * THRESHOLDS.division_halves }
        && t.division_halves >= THRESHOLDS.division_halves
      {
        false
      } else {
        halves_for(ln, dn, t)
      };
      let qn = ln - dn + 1;
      let (q_buf, div_work) = work.split_at_mut(if halves { qn } else { 0 });
      let (np, rest) = div_work.split_at_mut(ln + 1);
      let (dp, scratch) = rest.split_at_mut(dn);
      let shift = b.limb(dn - 1).leading_zeros();
      let lost = b.shift_left_into(dp, shift);
      debug_assert!(lost == 0);
      let top = a.shift_left_into(np.split_at_mut(ln).0, shift);
      np[ln] = top;
      let nn = ln + (top != 0) as usize;
      let np = np.split_at_mut(nn).0;
      let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
      if halves {
        let q_low_len = nn - dn;
        let high = divide_by_halves(q_buf.split_at_mut(q_low_len).0, np, dp, v, scratch, t);
        if zero_limbs(np.split_at(dn).0) != dn {
          return None;
        }
        if q_low_len < qn {
          q_buf[q_low_len] = high;
        } else {
          debug_assert!(high == 0);
        }
        Some(publish(q_buf, 0, a.is_negative() != b.is_negative()))
      } else {
        let high = divide_schoolbook(np, dp, v);
        if zero_limbs(np.split_at(dn).0) != dn {
          return None;
        }
        Some(publish(
          np.split_at(dn).1,
          high,
          a.is_negative() != b.is_negative(),
        ))
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn exact_long_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      publish: impl FnOnce(&[Limb], Limb, bool) -> R,
    ) -> Option<R> {
      let (ln, dn) = (a.len(), b.len());
      let mut numerator = [0; N];
      let mut divisor = [0; N];
      let np = numerator.split_at_mut(ln).0;
      let dp = divisor.split_at_mut(dn).0;
      let shift = b.limb(dn - 1).leading_zeros();
      let lost = b.shift_left_into(dp, shift);
      debug_assert!(lost == 0);
      let top = a.shift_left_into(np, shift);
      let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
      let high = if top != 0 {
        let digit = divide_top_window(np, top, dp, v);
        let carry = divide_schoolbook(np, dp, v);
        debug_assert!(carry == 0);
        digit
      } else {
        divide_schoolbook(np, dp, v)
      };
      if zero_limbs(np.split_at(dn).0) != dn {
        return None;
      }
      Some(publish(
        np.split_at(dn).1,
        high,
        a.is_negative() != b.is_negative(),
      ))
    }

    /// Computes an exact quotient for `DivKind::{Word, Estimate, Long}` inside working space,
    /// lending the quotient magnitude region to `publish` only when the remainder is zero.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    fn exact_word_in<const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      d: Limb,
      negative: bool,
      qn: usize,
      work: &mut [Limb],
      publish: impl FnOnce(&[Limb], Limb, bool) -> R,
    ) -> Option<R> {
      let q = work.split_at_mut(qn).0;
      let (rem, _) = divide_word::<SIGNED, true, false, true>(q, a, d);
      if rem == 0 {
        Some(publish(q, 0, negative))
      } else {
        None
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn exact_division_at_with<const N: usize, const SIGNED: bool, R>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      plan: DivPlan,
      place: Work,
      publish: impl FnOnce(&[Limb], Limb, bool) -> R,
    ) -> Option<R> {
      let a = div_view::<SIGNED>(lhs, plan.lhs);
      let b = div_view::<SIGNED>(rhs, plan.rhs);
      let negative = a.is_negative() != b.is_negative();
      match plan.kind {
        DivKind::Word => {
          let d = b.limb(0);
          if a.len() == 1 {
            let x = a.limb(0);
            if x % d != 0 {
              return None;
            }
            let q0 = x / d;
            return Some(publish(&[q0], 0, negative));
          }
          let qn = a.len();
          match with_region::<N, SingleArrayRegion, _, _, _>(
            place,
            publish,
            |_, _| qn,
            PlainBody(|work: &mut [Limb], _, _, publish| {
              exact_word_in::<SIGNED, R>(a, d, negative, qn, work, publish)
            }),
          ) {
            Ok(out) => out,
            Err(publish) => exact_word_single::<N, SIGNED, R>(a, d, negative, publish),
          }
        }
        DivKind::Estimate => {
          let digit = estimate_exact_digit::<SIGNED>(a, b)?;
          Some(publish(&[digit], 0, negative))
        }
        DivKind::Long => {
          let (ln, dn) = (a.len(), b.len());
          let shift = b.limb(dn - 1).leading_zeros();
          let carry = shift != 0 && (a.limb(ln - 1) >> (Limb::BITS - shift)) != 0;
          match with_region::<N, ExactLongRegion, _, _, _>(
            place,
            publish,
            |t, _| exact_long_need(ln, dn, carry, t),
            PlainBody(|work: &mut [Limb], t, _, publish| {
              exact_long_in::<N, SIGNED, R>(a, b, work, t, publish)
            }),
          ) {
            Ok(out) => out,
            Err(publish) => exact_long_single::<N, SIGNED, R>(a, b, publish),
          }
        }
        _ => unreachable!(),
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(always)]
    const fn mag_at<const SIGNED: bool>(
      word: Limb,
      index: usize,
      negative: bool,
      first_nz: usize,
    ) -> Limb {
      if !SIGNED || !negative {
        word
      } else if index < first_nz {
        0
      } else if index == first_nz {
        word.wrapping_neg()
      } else {
        !word
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    const fn divide_word_in_place<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      op: $crate::int::DivOperand,
      divisor: Limb,
    ) {
      let (len, neg, first_nz) = (op.len, op.negative, op.first);
      clear(acc.split_at_mut(len).1);
      if len < RECIPROCAL_LIMBS {
        let mut rem = 0;
        let mut i = len;
        if i != 0 {
          i -= 1;
          let top = mag_at::<SIGNED>(acc[i], i, neg, first_nz);
          acc[i] = top / divisor;
          rem = top % divisor;
        }
        while i != 0 {
          i -= 1;
          let word = mag_at::<SIGNED>(acc[i], i, neg, first_nz);
          let (digit, next) = $div_rem_wide(rem, word, divisor);
          acc[i] = digit;
          rem = next;
        }
        return;
      }
      let shift = divisor.leading_zeros();
      let d = divisor << shift;
      let v = $reciprocal(d);
      if shift == 0 {
        let mut rem = 0;
        let mut i = len;
        while i != 0 {
          i -= 1;
          let limb = mag_at::<SIGNED>(acc[i], i, neg, first_nz);
          let (digit, next) = if rem == 0 {
            ((limb >= d) as Limb, if limb >= d { limb - d } else { limb })
          } else {
            div_2by1(rem, limb, d, v)
          };
          acc[i] = digit;
          rem = next;
        }
        return;
      }
      let right = Limb::BITS - shift;
      let mut prev = mag_at::<SIGNED>(acc[len - 1], len - 1, neg, first_nz);
      let mut rem = prev >> right;
      let mut i = len - 1;
      while i != 0 {
        let next_word = mag_at::<SIGNED>(acc[i - 1], i - 1, neg, first_nz);
        let limb = (prev << shift) | (next_word >> right);
        let (digit, next) = div_2by1(rem, limb, d, v);
        acc[i] = digit;
        rem = next;
        prev = next_word;
        i -= 1;
      }
      let (digit, _) = div_2by1(rem, prev << shift, d, v);
      acc[0] = digit;
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    fn div_rem_long_assign_in<
      const N: usize,
      const SIGNED: bool,
      const REM: bool,
      const REVERSED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      plan: DivPlan,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let (ln, dn) = (plan.lhs.len, plan.rhs.len);
      let halves = if const { N < 2 * THRESHOLDS.division_halves }
        && t.division_halves >= THRESHOLDS.division_halves
      {
        false
      } else {
        halves_for(ln, dn, t)
      };
      let qn = ln - dn + 1;
      let (q_low, high, shift) = {
        let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
        let a = div_view::<SIGNED>(lhs, plan.lhs);
        let b = div_view::<SIGNED>(rhs, plan.rhs);
        let (q_buf, div_work) = work.split_at_mut(if !REM && halves { qn } else { 0 });
        let (np, rest) = div_work.split_at_mut(ln + 1);
        let (dp, scratch) = rest.split_at_mut(dn);
        let shift = b.limb(dn - 1).leading_zeros();
        let lost = b.shift_left_into(dp, shift);
        debug_assert!(lost == 0);
        let top = a.shift_left_into(np.split_at_mut(ln).0, shift);
        np[ln] = top;
        let nn = ln + (top != 0) as usize;
        let np = np.split_at_mut(nn).0;
        let q_low = nn - dn;
        let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
        let high = if halves {
          if REM {
            let (digits, rest) = scratch.split_at_mut(q_low);
            divide_by_halves(digits, np, dp, v, rest, t)
          } else {
            divide_by_halves(q_buf.split_at_mut(q_low).0, np, dp, v, scratch, t)
          }
        } else {
          divide_schoolbook(np, dp, v)
        };
        (q_low, high, shift)
      };
      let (q_buf, div_work) = work.split_at(if !REM && halves { qn } else { 0 });
      if REM {
        right_shift_run(acc.split_at_mut(dn).0, div_work.split_at(dn).0, 0, shift);
        clear(acc.split_at_mut(dn).1);
        if SIGNED && plan.lhs.negative {
          negate_in_place(acc);
        }
      } else {
        let q_src = if halves {
          q_buf.split_at(q_low).0
        } else {
          part(div_work, dn, q_low)
        };
        debug_assert!(q_low < N, "long division divisor has at least two limbs");
        copy_limbs(acc.split_at_mut(q_low).0, q_src);
        acc[q_low] = high;
        clear(acc.split_at_mut(q_low + 1).1);
        if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
          negate_in_place(acc);
        }
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    fn div_rem_long_assign_single<
      const N: usize,
      const SIGNED: bool,
      const REM: bool,
      const REVERSED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      plan: DivPlan,
    ) {
      let (ln, dn) = (plan.lhs.len, plan.rhs.len);
      let mut numerator = [0; N];
      let mut divisor = [0; N];
      let (high, shift) = {
        let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
        let a = div_view::<SIGNED>(lhs, plan.lhs);
        let b = div_view::<SIGNED>(rhs, plan.rhs);
        let np = numerator.split_at_mut(ln).0;
        let dp = divisor.split_at_mut(dn).0;
        let shift = b.limb(dn - 1).leading_zeros();
        let lost = b.shift_left_into(dp, shift);
        debug_assert!(lost == 0);
        let top = a.shift_left_into(np, shift);
        let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
        let high = if top != 0 {
          let digit = divide_top_window(np, top, dp, v);
          let carry = divide_schoolbook(np, dp, v);
          debug_assert!(carry == 0);
          digit
        } else {
          divide_schoolbook(np, dp, v)
        };
        (high, shift)
      };
      if REM {
        right_shift_run(acc.split_at_mut(dn).0, numerator.split_at(dn).0, 0, shift);
        clear(acc.split_at_mut(dn).1);
        if SIGNED && plan.lhs.negative {
          negate_in_place(acc);
        }
      } else {
        let qn = ln - dn;
        copy_limbs(acc.split_at_mut(qn).0, part(&numerator, dn, qn));
        acc[qn] = high;
        clear(acc.split_at_mut(qn + 1).1);
        if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
          negate_in_place(acc);
        }
      }
    }

    /// Computes truncating quotient (`!REM`) or remainder (`REM`) into `acc` in place, where
    /// `REVERSED` selects `other op acc` instead of `acc op other`. All domain checks run before
    /// any write or allocation.
    #[inline]
    #[track_caller]
    pub(crate) fn div_rem_assign_at<
      const N: usize,
      const SIGNED: bool,
      const REM: bool,
      const REVERSED: bool,
    >(
      acc: &mut [Limb; N],
      other: &[Limb; N],
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) {
      if uses_small_division::<N>(place) {
        let mut out = [0; N];
        let mut unused = [0; N];
        let res = {
          let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
          if REM {
            small_into::<N, SIGNED, false, true>(
              &mut unused,
              &mut out,
              lhs,
              rhs,
              bits,
              DivMode::Truncate,
            )
          } else {
            small_into::<N, SIGNED, true, false>(
              &mut out,
              &mut unused,
              lhs,
              rhs,
              bits,
              DivMode::Truncate,
            )
          }
        };
        match res {
          Ok(_) => *acc = out,
          Err(DivError::Zero) => {
            if REM {
              $crate::integer::arithmetic::domain::rem_by_zero();
            } else {
              $crate::integer::arithmetic::domain::div_by_zero();
            }
          }
          Err(DivError::Overflow) => match mode {
            $crate::int::AssignMode::Forward => {
              if REM {
                $crate::integer::arithmetic::overflow::rem();
              } else {
                $crate::integer::arithmetic::overflow::div();
              }
            }
            $crate::int::AssignMode::Wrapping => {
              if REM {
                clear(acc);
              } else if REVERSED {
                copy_limbs(acc, other);
              }
            }
            $crate::int::AssignMode::Saturating => {
              if REM {
                clear(acc);
              } else {
                bound_into(acc, bits, SIGNED, true);
              }
            }
          },
        }
        return;
      }
      let plan = {
        let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
        match division_plan::<N, SIGNED>(lhs, rhs, bits) {
          Ok(plan) => plan,
          Err(DivError::Zero) => {
            if REM {
              $crate::integer::arithmetic::domain::rem_by_zero();
            } else {
              $crate::integer::arithmetic::domain::div_by_zero();
            }
          }
          Err(DivError::Overflow) => match mode {
            $crate::int::AssignMode::Forward => {
              if REM {
                $crate::integer::arithmetic::overflow::rem();
              } else {
                $crate::integer::arithmetic::overflow::div();
              }
            }
            $crate::int::AssignMode::Wrapping => {
              if REM {
                clear(acc);
              } else if REVERSED {
                copy_limbs(acc, other);
              }
              return;
            }
            $crate::int::AssignMode::Saturating => {
              if REM {
                clear(acc);
              } else {
                bound_into(acc, bits, SIGNED, true);
              }
              return;
            }
          },
        }
      };
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap()
        && const {
          N.saturating_mul(LIMB_BYTES) > 64 || N.saturating_mul(LIMB_BYTES) > BOX_INLINE_BYTES
        }
      {
        match plan.kind {
          DivKind::Below => {
            if !REM {
              clear(acc);
            } else if REVERSED {
              copy_limbs(acc, other);
            }
          }
          DivKind::Equal => {
            clear(acc);
            if !REM && N > 0 {
              acc[0] = 1;
              if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
                negate_in_place(acc);
              }
            }
          }
          DivKind::Unit => {
            if REM {
              clear(acc);
            } else {
              if REVERSED {
                copy_limbs(acc, other);
              }
              if SIGNED && plan.rhs.negative {
                negate_in_place(acc);
              }
            }
          }
          DivKind::Word => {
            if REM {
              let rem = {
                let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
                let a = div_view::<SIGNED>(lhs, plan.lhs);
                let d = div_view::<SIGNED>(rhs, plan.rhs).limb(0);
                remainder_by_limb::<SIGNED>(a, d)
              };
              clear(acc);
              if N > 0 {
                acc[0] = rem;
                if SIGNED && plan.lhs.negative && rem != 0 {
                  negate_in_place(acc);
                }
              }
            } else if REVERSED {
              let d = div_view::<SIGNED>(acc, plan.rhs).limb(0);
              let a = div_view::<SIGNED>(other, plan.lhs);
              let _ = divide_word::<SIGNED, true, false, false>(acc, a, d);
              if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
                negate_in_place(acc);
              }
            } else {
              let d = div_view::<SIGNED>(other, plan.rhs).limb(0);
              divide_word_in_place::<N, SIGNED>(acc, plan.lhs, d);
              if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
                negate_in_place(acc);
              }
            }
          }
          DivKind::Estimate => {
            let digit = {
              let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
              let a = div_view::<SIGNED>(lhs, plan.lhs);
              let b = div_view::<SIGNED>(rhs, plan.rhs);
              let n = a.len();
              let top = a.limb(n - 1);
              let shift = top.leading_zeros();
              let btop = b.limb(n - 1);
              let mut digit = if shift == btop.leading_zeros() {
                1
              } else {
                top_bits(top, a.limb(n - 2), shift) / top_bits(btop, b.limb(n - 2), shift)
              };
              if (!REM || REVERSED) && digit != 1 {
                let mut borrow: Limb = 0;
                let mut i = 0;
                while i < n {
                  let (low, high) = $carrying_mul_add(digit, b.limb(i), borrow, 0);
                  let (_, under) = a.limb(i).overflowing_sub(low);
                  borrow = high + under as Limb;
                  i += 1;
                }
                if borrow != 0 {
                  digit -= 1;
                }
              }
              digit
            };
            if !REM {
              clear(acc);
              acc[0] = digit;
              if SIGNED && (plan.lhs.negative != plan.rhs.negative) {
                negate_in_place(acc);
              }
            } else {
              let n = plan.lhs.len;
              let mut i = 0;
              if digit == 1 {
                let mut bflag = false;
                while i < n {
                  let aw = if REVERSED { other[i] } else { acc[i] };
                  let bw = if REVERSED { acc[i] } else { other[i] };
                  let al = mag_at::<SIGNED>(aw, i, plan.lhs.negative, plan.lhs.first);
                  let bl = mag_at::<SIGNED>(bw, i, plan.rhs.negative, plan.rhs.first);
                  let (d, next) = add_sub_word::<true>(al, bl, bflag);
                  acc[i] = d;
                  bflag = next;
                  i += 1;
                }
                debug_assert!(!bflag);
              } else {
                let mut borrow: Limb = 0;
                while i < n {
                  let aw = if REVERSED { other[i] } else { acc[i] };
                  let bw = if REVERSED { acc[i] } else { other[i] };
                  let al = mag_at::<SIGNED>(aw, i, plan.lhs.negative, plan.lhs.first);
                  let bl = mag_at::<SIGNED>(bw, i, plan.rhs.negative, plan.rhs.first);
                  let (low, high) = $carrying_mul_add(digit, bl, borrow, 0);
                  let (diff, under) = al.overflowing_sub(low);
                  acc[i] = diff;
                  borrow = high + under as Limb;
                  i += 1;
                }
                if borrow != 0 {
                  debug_assert!(!REVERSED);
                  let b = div_view::<SIGNED>(other, plan.rhs);
                  let carry = add_mag_n(acc.split_at_mut(n).0, b);
                  debug_assert!(carry, "the add-back cancels the borrow");
                }
              }
              clear(acc.split_at_mut(n).1);
              if SIGNED && plan.lhs.negative {
                negate_in_place(acc);
              }
            }
          }
          DivKind::Long => {
            let (ln, dn) = (plan.lhs.len, plan.rhs.len);
            let carry = {
              let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
              let a = div_view::<SIGNED>(lhs, plan.lhs);
              let b = div_view::<SIGNED>(rhs, plan.rhs);
              a.limb(ln - 1).leading_zeros() < b.limb(dn - 1).leading_zeros()
            };
            if let Err(acc) = with_region::<N, MultipleLongRegion, _, _, _>(
              place,
              acc,
              |t, _| {
                if REM {
                  division_need(ln, dn, carry, true, t)
                } else {
                  exact_long_need(ln, dn, carry, t)
                }
              },
              PlainBody(|work: &mut [Limb], t, _, acc| {
                div_rem_long_assign_in::<N, SIGNED, REM, REVERSED>(acc, other, plan, work, t);
              }),
            ) {
              div_rem_long_assign_single::<N, SIGNED, REM, REVERSED>(acc, other, plan);
            }
          }
        }
        return;
      }
      let mut out = [0; N];
      {
        let (lhs, rhs) = if REVERSED { (other, &*acc) } else { (&*acc, other) };
        if REM {
          division_into_at::<N, SIGNED, true>(
            None,
            Some(&mut out),
            lhs,
            rhs,
            plan,
            DivMode::Truncate,
            place,
          );
        } else {
          division_into_at::<N, SIGNED, true>(
            Some(&mut out),
            None,
            lhs,
            rhs,
            plan,
            DivMode::Truncate,
            place,
          );
        }
      }
      *acc = out;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn mag_add_limb_fits<const SIGNED: bool>(
      a: MagSlice<'_, SIGNED>,
      delta: Limb,
      bits: u32,
    ) -> bool {
      debug_assert!(bits > 0);
      let top = ((bits - 1) / Limb::BITS) as usize;
      let sign: Limb = 1 << ((bits - 1) % Limb::BITS);
      let mask = sign | (sign - 1);
      let mut carry = delta;
      let mut low_any: Limb = 0;
      let mut i = 0;
      while i < top {
        let ai = if i < a.len() { a.limb(i) } else { 0 };
        let (w, c) = ai.overflowing_add(carry);
        low_any |= w;
        carry = c as Limb;
        i += 1;
      }
      let a_top = if top < a.len() { a.limb(top) } else { 0 };
      let (w_top, c_top) = a_top.overflowing_add(carry);
      if c_top {
        return false;
      }
      if !SIGNED {
        w_top <= mask
      } else if a.is_negative() {
        w_top < sign || (w_top == sign && low_any == 0)
      } else {
        w_top < sign
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn sub_mag_slice<const SIGNED: bool>(
      out: &mut [Limb],
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
    ) {
      let n = a.len();
      let mut borrow = false;
      let mut i = 0;
      while i < n {
        let (d1, b1) = a.limb(i).overflowing_sub(b.limb(i));
        let (d2, b2) = d1.overflowing_sub(borrow as Limb);
        out[i] = d2;
        borrow = b1 | b2;
        i += 1;
      }
      debug_assert!(!borrow);
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn submul_mag_slice<const SIGNED: bool>(
      out: &mut [Limb],
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      digit: Limb,
    ) -> (Limb, bool) {
      let n = a.len();
      let mut borrow: Limb = 0;
      let mut any: Limb = 0;
      let mut i = 0;
      while i < n {
        let (low, high) = $carrying_mul_add(digit, b.limb(i), borrow, !a.limb(i));
        let r = !low;
        out[i] = r;
        any |= r;
        borrow = high;
        i += 1;
      }
      (borrow, any == 0)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[track_caller]
    fn finish_multiple_region<const N: usize, const SIGNED: bool, R>(
      out: &mut [Limb],
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      bits: u32,
      checked: bool,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      rsub_mag_assign(out.split_at_mut(b.len()).0, b);
      let carry = add_mag_assign(out, a);
      let negative = a.is_negative();
      let (overflow, needs_finish) = if let Some(out_arr) = out.first_chunk_mut::<N>() {
        (
          finish_product::<N, SIGNED>(out_arr, carry, negative, bits, false),
          false,
        )
      } else {
        debug_assert!(!carry);
        let over = if SIGNED {
          let len = slice_significant(out);
          let trimmed = out.split_at(len).0;
          let p_bits = slice_bits(trimmed);
          if negative {
            p_bits > bits
              || (p_bits == bits && MagSlice::<false>::plain(trimmed).exponent_of_two().is_none())
          } else {
            p_bits >= bits
          }
        } else {
          slice_bits(out) > bits
        };
        (over, negative || over)
      };
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_add();
      }
      Some(publish(out, needs_finish, negative))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[track_caller]
    fn multiple_estimate_in<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      bits: u32,
      checked: bool,
      out: &mut [Limb],
      copy_lhs: impl FnOnce() -> R,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let dn = a.len();
      let top = a.limb(dn - 1);
      let shift = top.leading_zeros();
      let other = b.limb(dn - 1);
      let digit = if shift == other.leading_zeros() {
        1
      } else {
        top_bits(top, a.limb(dn - 2), shift) / top_bits(other, b.limb(dn - 2), shift)
      };
      let exact = if digit == 1 {
        sub_mag_slice(out.split_at_mut(dn).0, a, b);
        false
      } else {
        let (borrow, mut exact) = submul_mag_slice(out.split_at_mut(dn).0, a, b, digit);
        if borrow != 0 {
          let carry = add_mag_n(out.split_at_mut(dn).0, b);
          debug_assert!(carry, "the add-back cancels the borrow");
          exact = zero_limbs(out.split_at(dn).0) == dn;
        }
        exact
      };
      if exact {
        return Some(copy_lhs());
      }
      finish_multiple_region::<N, SIGNED, R>(out, a, b, bits, checked, publish)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    #[track_caller]
    fn multiple_estimate_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      bits: u32,
      checked: bool,
      rn: usize,
      copy_lhs: impl FnOnce() -> R,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let mut buf = [0; N];
      multiple_estimate_in::<N, SIGNED, R>(
        a,
        b,
        bits,
        checked,
        buf.split_at_mut(rn).0,
        copy_lhs,
        publish,
      )
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct MultipleLongRegion;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize> Region<N> for MultipleLongRegion {
      const ARRAYS: usize = division_arrays(N, true);
      const BOUND: usize = division_bound(N, true, THRESHOLDS);
      const HAS_PLAIN: bool = true;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[track_caller]
    fn multiple_long_in<const N: usize, const SIGNED: bool, R>(
      body: MultipleLongBody<'_, N, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
      copy_lhs: impl FnOnce() -> R,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let MultipleLongBody {
        a,
        b,
        bits,
        checked,
      } = body;
      let (ln, dn) = (a.len(), b.len());
      let shift = b.limb(dn - 1).leading_zeros();
      let exact = {
        let (np, rest) = work.split_at_mut(ln + 1);
        let (dp, scratch) = rest.split_at_mut(dn);
        let lost = b.shift_left_into(dp, shift);
        debug_assert!(lost == 0);
        let top = a.shift_left_into(np.split_at_mut(ln).0, shift);
        np[ln] = top;
        let nn = ln + (top != 0) as usize;
        let np = np.split_at_mut(nn).0;
        let qn = nn - dn;
        let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
        let halves = if const { N < 2 * THRESHOLDS.division_halves }
          && t.division_halves >= THRESHOLDS.division_halves
        {
          false
        } else {
          halves_for(ln, dn, t)
        };
        if halves {
          let (digits, h_rest) = scratch.split_at_mut(qn);
          let _ = divide_by_halves(digits, np, dp, v, h_rest, t);
        } else {
          let _ = divide_schoolbook(np, dp, v);
        }
        zero_limbs(np.split_at(dn).0) == dn
      };
      if exact {
        return Some(copy_lhs());
      }
      // The normalized remainder sits at `work[..dn]`; shift back in place and reuse `work[..rn]`
      // for `finish_multiple_region` without adding an extra array.
      let rn = smaller(N, ln + 1);
      if shift != 0 {
        shr_assign(work.split_at_mut(dn).0, shift);
      }
      clear(&mut work[dn..rn]);
      finish_multiple_region::<N, SIGNED, R>(
        work.split_at_mut(rn).0,
        a,
        b,
        bits,
        checked,
        publish,
      )
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    #[track_caller]
    fn multiple_long_single<const N: usize, const SIGNED: bool, R>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      plan: DivPlan,
      bits: u32,
      checked: bool,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let mut out = [0; N];
      let flags = division_into::<N, SIGNED, true>(
        None,
        Some(&mut out),
        lhs,
        rhs,
        plan,
        DivMode::Multiple,
      );
      let overflow = finish_multiple::<N, SIGNED>(&mut out, lhs, rhs, bits, plan, flags.exact);
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_add();
      }
      Some(publish(&out, false, plan.lhs.negative))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct MultipleEstimateBody<'a, const N: usize, const SIGNED: bool> {
      a: MagSlice<'a, SIGNED>,
      b: MagSlice<'a, SIGNED>,
      bits: u32,
      checked: bool,
      rn: usize,
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<
      const N: usize,
      const SIGNED: bool,
      R,
      C: FnOnce() -> R,
      P: FnOnce(&[Limb], bool, bool) -> R,
    > RegionBody<(C, P), Option<R>> for MultipleEstimateBody<'_, N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(
        self,
        work: &mut [Limb],
        _: Thresholds,
        _: usize,
        (copy_lhs, publish): (C, P),
      ) -> Option<R> {
        multiple_estimate_in::<N, SIGNED, R>(
          self.a,
          self.b,
          self.bits,
          self.checked,
          work.split_at_mut(self.rn).0,
          copy_lhs,
          publish,
        )
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct MultipleLongBody<'a, const N: usize, const SIGNED: bool> {
      a: MagSlice<'a, SIGNED>,
      b: MagSlice<'a, SIGNED>,
      bits: u32,
      checked: bool,
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<
      const N: usize,
      const SIGNED: bool,
      R,
      C: FnOnce() -> R,
      P: FnOnce(&[Limb], bool, bool) -> R,
    > RegionBody<(C, P), Option<R>> for MultipleLongBody<'_, N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(
        self,
        work: &mut [Limb],
        t: Thresholds,
        _: usize,
        (copy_lhs, publish): (C, P),
      ) -> Option<R> {
        multiple_long_in::<N, SIGNED, R>(self, work, t, copy_lhs, publish)
      }
    }

    /// Computes a pending same-sign next multiple for `DivKind::{Word, Estimate, Long}` inside
    /// working space, preserving `#[track_caller]` on overflow forwarding and avoiding any result
    /// allocation before acceptance or wrap.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[allow(
      clippy::too_many_arguments,
      reason = "unboxed result-builder callbacks avoid allocating on failure"
    )]
    #[inline]
    #[track_caller]
    pub(crate) fn multiple_at_with<const N: usize, const SIGNED: bool, R>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      plan: DivPlan,
      bits: u32,
      checked: bool,
      place: Work,
      copy_lhs: impl FnOnce() -> R,
      add_limb: impl FnOnce(Limb) -> R,
      publish: impl FnOnce(&[Limb], bool, bool) -> R,
    ) -> Option<R> {
      let a = div_view::<SIGNED>(lhs, plan.lhs);
      let b = div_view::<SIGNED>(rhs, plan.rhs);
      match plan.kind {
        DivKind::Word => {
          let d = b.limb(0);
          let rem = remainder_by_limb::<SIGNED>(a, d);
          if rem == 0 {
            return Some(copy_lhs());
          }
          let delta = d - rem;
          if !mag_add_limb_fits::<SIGNED>(a, delta, bits) {
            if checked {
              return None;
            }
            $crate::integer::arithmetic::overflow::forward_add();
          }
          Some(add_limb(delta))
        }
        DivKind::Estimate => {
          let rn = smaller(N, a.len() + 1);
          match with_region::<N, SingleArrayRegion, _, _, _>(
            place,
            (copy_lhs, publish),
            |_, _| rn,
            MultipleEstimateBody::<N, SIGNED> {
              a,
              b,
              bits,
              checked,
              rn,
            },
          ) {
            Ok(out) => out,
            Err((copy_lhs, publish)) => {
              multiple_estimate_single::<N, SIGNED, R>(a, b, bits, checked, rn, copy_lhs, publish)
            }
          }
        }
        DivKind::Long => {
          let (ln, dn) = (a.len(), b.len());
          let shift = b.limb(dn - 1).leading_zeros();
          let carry = shift != 0 && (a.limb(ln - 1) >> (Limb::BITS - shift)) != 0;
          match with_region::<N, MultipleLongRegion, _, _, _>(
            place,
            (copy_lhs, publish),
            |t, _| division_need(ln, dn, carry, true, t),
            MultipleLongBody::<N, SIGNED> {
              a,
              b,
              bits,
              checked,
            },
          ) {
            Ok(out) => out,
            Err((_, publish)) => {
              multiple_long_single::<N, SIGNED, R>(lhs, rhs, plan, bits, checked, publish)
            }
          }
        }
        _ => unreachable!(),
      }
    }

    /// Writes `|lhs| + delta` with `lhs`'s sign into zeroed `out`, wrapped and extended to `bits`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn write_mag_add_limb<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      plan: DivPlan,
      delta: Limb,
      bits: u32,
    ) {
      let a = div_view::<SIGNED>(lhs, plan.lhs);
      out[0] = delta;
      let carry = add_mag_assign(out, a);
      finish_product::<N, SIGNED>(out, carry, a.is_negative(), bits, false);
    }

    /// Whether array-returning division at width `N` may take the fixed-array kernel,
    /// which holds three arrays on the stack when a division needs working space.
    #[inline(always)]
    const fn uses_small_division<const N: usize>(place: Work) -> bool {
      if const { N * LIMB_BYTES > 64 } {
        return false;
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(3, N) } {
        return false;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      true
    }

    const fn small_takes_work<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      ln: usize,
      dn: usize,
    ) -> bool {
      dn >= 2
        && (ln > dn
          || (ln == dn
            && rhs[dn - 1].leading_zeros() >= lhs[ln - 1].leading_zeros() + Limb::BITS / 2))
    }

    /// `a - digit * b` over the low `dn` limbs, written into `r` if `R`: the borrow, and whether
    /// every limb is zero.
    #[inline(always)]
    const fn small_submul<const N: usize, const R: bool>(
      r: &mut [Limb],
      a: &[Limb; N],
      b: &[Limb; N],
      dn: usize,
      digit: Limb,
    ) -> (Limb, bool) {
      let mut carry: Limb = 0;
      let mut any: Limb = 0;
      let mut i = 0;
      while i < dn && i < N {
        let (low, high) = $carrying_mul_add(digit, b[i], carry, !a[i]);
        if R {
          r[i] = !low;
        }
        any |= !low;
        carry = high;
        i += 1;
      }
      (carry, any == 0)
    }

    /// Schoolbook division in caller-supplied working space `work` (`>= ln + dn + 1` limbs).
    const fn small_long_in<const N: usize, const Q: bool, const R: bool>(
      work: &mut [Limb],
      (q, r): (&mut [Limb], &mut [Limb]),
      (a, b): (&[Limb; N], &[Limb; N]),
      (ln, dn): (usize, usize),
    ) -> bool {
      let (np, rest) = work.split_at_mut(ln + 1);
      let (dp, _) = rest.split_at_mut(dn);
      let shift = b[dn - 1].leading_zeros();
      let lost = shift_left_into(dp, b, dn, shift);
      debug_assert!(lost == 0, "normalization dropped divisor bits");
      let top = shift_left_into(np, a, ln, shift);
      np[ln] = top;
      let nn = if top != 0 { ln + 1 } else { ln };
      let (np, _) = np.split_at_mut(nn);
      let v = reciprocal_pair(dp[dn - 1], dp[dn - 2]);
      let high = divide_schoolbook(np, dp, v);
      let (rem, digits) = np.split_at(dn);
      if Q {
        let mut j = 0;
        while j < digits.len() {
          q[j] = digits[j];
          j += 1;
        }
        q[digits.len()] = high;
      }
      if R {
        right_shift_run(r.split_at_mut(dn).0, rem, 0, shift);
      }
      zero_limbs(rem) == dn
    }

    /// The schoolbook division in three arrays on the stack.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn small_long<const N: usize, const Q: bool, const R: bool>(
      q: &mut [Limb],
      r: &mut [Limb],
      a: &[Limb; N],
      b: &[Limb; N],
      ln: usize,
      dn: usize,
    ) -> bool {
      let mut work: [[Limb; N]; 3] = [[0; N]; 3];
      small_long_in::<N, Q, R>(work.as_flattened_mut(), (q, r), (a, b), (ln, dn))
    }

    /// The schoolbook division in a 192-byte work buffer on 16-bit targets.
    #[cfg(target_pointer_width = "16")]
    #[inline(never)]
    const fn small_long<const N: usize, const Q: bool, const R: bool>(
      q: &mut [Limb],
      r: &mut [Limb],
      a: &[Limb; N],
      b: &[Limb; N],
      ln: usize,
      dn: usize,
    ) -> bool {
      let mut work: [Limb; 192 / LIMB_BYTES] = [0; 192 / LIMB_BYTES];
      small_long_in::<N, Q, R>(&mut work, (q, r), (a, b), (ln, dn))
    }

    /// Divides magnitudes of at most 64 bytes, of `dn` significant limbs in the divisor, and writes
    /// the quotient if `Q` and the remainder if `R` into the caller's zeroed limbs. Tells whether
    /// the division is exact.
    const fn small_divide<const N: usize, const Q: bool, const R: bool>(
      q: &mut [Limb],
      r: &mut [Limb],
      a: &[Limb; N],
      b: &[Limb; N],
      dn: usize,
    ) -> bool {
      let ln = significant_limbs(a);
      if small_takes_work(a, b, ln, dn) {
        return small_long::<N, Q, R>(q, r, a, b, ln, dn);
      }
      if ln >= dn {
        if dn == 1 {
          let value = MagSlice::plain(a.split_at(ln).0);
          let (rem, _) = divide_word::<false, Q, false, true>(q, value, b[0]);
          if R {
            r[0] = rem;
          }
          return rem == 0;
        }
        // From here on the dividend has as many limbs as the divisor.
        let (x, y) = (a[ln - 1].leading_zeros(), b[dn - 1].leading_zeros());
        if x == y {
          let order = cmp_below(a, b, dn);
          if !matches!(order, Ordering::Less) {
            if Q {
              q[0] = 1;
            }
            if R {
              let mut borrow = false;
              let mut i = 0;
              while i < dn && i < N {
                (r[i], borrow) = add_sub_word::<true>(a[i], b[i], borrow);
                i += 1;
              }
            }
            return matches!(order, Ordering::Equal);
          }
        } else if x < y {
          let mut digit =
            top_bits(a[ln - 1], a[ln - 2], x) / top_bits(b[dn - 1], b[dn - 2], x);
          let (borrow, mut exact) = small_submul::<N, R>(r, a, b, dn, digit);
          if borrow != 0 {
            // The digit was one too many, which is rare.
            digit -= 1;
            exact = small_submul::<N, R>(r, a, b, dn, digit).1;
          }
          if Q {
            q[0] = digit;
          }
          return exact;
        }
      }
      // The dividend is below the divisor.
      if R {
        copy_limbs(r, a.as_slice());
      }
      ln == 0
    }

    /// One division of at most 64 bytes, as `division_into` does it: writes the quotient if `Q` and
    /// the remainder if `R` into the caller's zeroed arrays, and leaves the other one alone.
    #[inline]
    pub(super) const fn small_into<
      const N: usize,
      const SIGNED: bool,
      const Q: bool,
      const R: bool,
    >(
      q: &mut [Limb; N],
      r: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
    ) -> Result<DivFlags, DivError> {
      if const { N == 0 } {
        return Err(DivError::Zero);
      }
      if const { N == 1 } {
        let raw_b = rhs[0];
        if raw_b == 0 {
          return Err(DivError::Zero);
        }
        let raw_a = lhs[0];
        let a_neg = SIGNED && (raw_a >> (Limb::BITS - 1)) != 0;
        let b_neg = SIGNED && (raw_b >> (Limb::BITS - 1)) != 0;
        let a_mag = if a_neg { raw_a.wrapping_neg() } else { raw_a };
        let b_mag = if b_neg { raw_b.wrapping_neg() } else { raw_b };
        if a_neg && b_neg && b_mag == 1 && Limb::BITS - a_mag.leading_zeros() == bits {
          return Err(DivError::Overflow);
        }
        let mut quo = a_mag / b_mag;
        let mut rem = a_mag % b_mag;
        let exact = rem == 0;
        let euclid = SIGNED && matches!(mode, DivMode::Euclid) && a_neg && !exact;
        let negative = SIGNED && (a_neg != b_neg);
        let mut away = euclid;
        if let (false, DivMode::Round(rm)) = (exact, mode) {
          away = $crate::int::$limb::rounds_away(quo, rem, b_mag, negative, rm);
        }
        if Q {
          if away {
            quo += 1;
          }
          if negative {
            quo = quo.wrapping_neg();
          }
          q[0] = quo;
        }
        if R {
          if euclid {
            rem = b_mag - rem;
          } else if !exact && a_neg && !matches!(mode, DivMode::Multiple) {
            rem = rem.wrapping_neg();
          }
          r[0] = rem;
        }
        return Ok(DivFlags { exact, away });
      }
      // The top limb of the dividend below that of the divisor: the quotient is zero.
      if !SIGNED
        && !matches!(mode, DivMode::Round(_))
        && let (Some(&a_top), Some(&b_top)) = (lhs.last(), rhs.last())
        && a_top < b_top
      {
        if R {
          *r = *lhs;
        }
        return Ok(DivFlags {
          exact: is_zero(lhs),
          away: false,
        });
      }
      let a_neg = SIGNED && limbs_fill(lhs, true) != 0;
      let b_neg = SIGNED && limbs_fill(rhs, true) != 0;
      let (mut a_mag, mut b_mag);
      let (a, b) = if SIGNED {
        (a_mag, b_mag) = (*lhs, *rhs);
        if a_neg {
          negate_in_place(&mut a_mag);
        }
        if b_neg {
          negate_in_place(&mut b_mag);
        }
        (&a_mag, &b_mag)
      } else {
        (lhs, rhs)
      };
      let dn = significant_limbs(b);
      if dn == 0 {
        return Err(DivError::Zero);
      }
      if a_neg
        && b_neg
        && dn == 1
        && b[0] == 1
        && significant_bits(a, significant_limbs(a)) == bits as u64
      {
        return Err(DivError::Overflow);
      }
      // A rounding reads the last digit of the quotient, and one to the nearest the remainder too.
      // `spare` holds the one that the caller does not want.
      let (rounds, nearest) = (matches!(mode, DivMode::Round(_)), needs_half(mode));
      let mut spare = [0; N];
      let exact = if Q && R {
        small_divide::<N, true, true>(q, r, a, b, dn)
      } else if Q && nearest {
        small_divide::<N, true, true>(q, &mut spare, a, b, dn)
      } else if Q {
        small_divide::<N, true, false>(q, &mut [], a, b, dn)
      } else if R && rounds {
        small_divide::<N, true, true>(&mut spare, r, a, b, dn)
      } else if R {
        small_divide::<N, false, true>(&mut [], r, a, b, dn)
      } else {
        debug_assert!(!rounds, "a rounding needs the quotient or the remainder");
        small_divide::<N, false, false>(&mut [], &mut [], a, b, dn)
      };
      let negative = a_neg != b_neg;
      let away = !exact
        && match mode {
          DivMode::Truncate | DivMode::Multiple => false,
          DivMode::Euclid => a_neg,
          DivMode::Round(rm) => {
            let quotient: &[Limb; N] = if Q { q } else { &spare };
            let half = if nearest {
              let rem: &[Limb; N] = if R { r } else { &spare };
              compare_half::<false, false>(MagSlice::plain(rem), MagSlice::plain(b))
            } else {
              Ordering::Less
            };
            round_increment(quotient.as_slice(), negative, rm, half)
          }
        };
      if Q {
        if away {
          let carry = increment(q, 1);
          debug_assert!(!carry);
        }
        if negative {
          negate_in_place(q);
        }
      }
      if R && a_neg && !matches!(mode, DivMode::Multiple) {
        if !matches!(mode, DivMode::Euclid) {
          negate_in_place(r);
        } else if away {
          rsub_mag_assign(r, MagSlice::<false>::plain(b));
        }
      }
      Ok(DivFlags { exact, away })
    }

    #[inline]
    pub(super) const fn small_next_multiple_of_bits<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      let mut out = [0; N];
      let exact = match small_into::<N, SIGNED, false, true>(
        &mut [0; N],
        &mut out,
        lhs,
        rhs,
        bits,
        DivMode::Multiple,
      ) {
        Ok(flags) => flags.exact,
        Err(DivError::Zero) => return None,
        // Every value is a multiple of -1, even the signed minimum.
        Err(DivError::Overflow) => return Some((*lhs, false)),
      };
      if exact {
        return Some((*lhs, false));
      }
      if !SIGNED {
        let delta = overflowing_sub(rhs, &out).0;
        return Some(overflowing_add_bits(lhs, &delta, bits));
      }
      let a_neg = limbs_fill(lhs, true) != 0;
      let b_neg = limbs_fill(rhs, true) != 0;
      let a_mag = if a_neg {
        let mut m = *lhs;
        negate_in_place(&mut m);
        m
      } else {
        *lhs
      };
      let carry = if a_neg == b_neg {
        let b_mag = if b_neg {
          let mut m = *rhs;
          negate_in_place(&mut m);
          m
        } else {
          *rhs
        };
        out = overflowing_sub(&b_mag, &out).0;
        add_n(&mut out, &a_mag)
      } else {
        out = overflowing_sub(&a_mag, &out).0;
        false
      };
      let overflow = finish_product::<N, true>(&mut out, carry, a_neg, bits, false);
      Some((out, overflow))
    }

    #[inline]
    pub(crate) const fn next_multiple_of_bits_for<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      if const { N * LIMB_BYTES <= 64 } {
        return small_next_multiple_of_bits::<N, SIGNED>(lhs, rhs, bits);
      }
      let plan = match division_plan::<N, SIGNED>(lhs, rhs, bits) {
        Ok(plan) => plan,
        Err(DivError::Zero) => return None,
        Err(DivError::Overflow) => return Some((*lhs, false)),
      };
      let mut out = [0; N];
      let flags = division_into::<N, SIGNED, true>(
        None, Some(&mut out), lhs, rhs, plan, DivMode::Multiple,
      );
      let overflow = finish_multiple::<N, SIGNED>(&mut out, lhs, rhs, bits, plan, flags.exact);
      Some((out, overflow))
    }

    #[inline]
    pub(crate) fn quotient_bits_at<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
      place: Work,
    ) -> Result<[Limb; N], DivError> {
      if uses_small_division::<N>(place) {
        let mut q = [0; N];
        return match small_into::<N, SIGNED, true, false>(
          &mut q,
          &mut [0; N],
          lhs,
          rhs,
          bits,
          mode,
        ) {
          Ok(_) => Ok(q),
          Err(error) => Err(error),
        };
      }
      let plan = division_plan::<N, SIGNED>(lhs, rhs, bits)?;
      let mut out = [0; N];
      division_into_at::<N, SIGNED, true>(Some(&mut out), None, lhs, rhs, plan, mode, place);
      Ok(out)
    }

    #[inline]
    pub(crate) fn remainder_bits_at<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
      place: Work,
    ) -> Result<[Limb; N], DivError> {
      if uses_small_division::<N>(place) {
        let mut r = [0; N];
        return match small_into::<N, SIGNED, false, true>(
          &mut [0; N],
          &mut r,
          lhs,
          rhs,
          bits,
          mode,
        ) {
          Ok(_) => Ok(r),
          Err(error) => Err(error),
        };
      }
      let plan = division_plan::<N, SIGNED>(lhs, rhs, bits)?;
      let mut out = [0; N];
      division_into_at::<N, SIGNED, true>(None, Some(&mut out), lhs, rhs, plan, mode, place);
      Ok(out)
    }

    #[cfg(any(test, feature = "num-traits"))]
    #[inline]
    pub(crate) fn quotient_remainder_bits_at<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      mode: DivMode,
      place: Work,
    ) -> Result<([Limb; N], [Limb; N]), DivError> {
      if uses_small_division::<N>(place) {
        let mut pair = ([0; N], [0; N]);
        return match small_into::<N, SIGNED, true, true>(
          &mut pair.0,
          &mut pair.1,
          lhs,
          rhs,
          bits,
          mode,
        ) {
          Ok(_) => Ok(pair),
          Err(error) => Err(error),
        };
      }
      let plan = division_plan::<N, SIGNED>(lhs, rhs, bits)?;
      let mut pair = ([0; N], [0; N]);
      division_into_at::<N, SIGNED, true>(
        Some(&mut pair.0),
        Some(&mut pair.1),
        lhs,
        rhs,
        plan,
        mode,
        place,
      );
      Ok(pair)
    }

    #[inline]
    pub(crate) fn exact_division_bits_at<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Result<Option<[Limb; N]>, DivError> {
      if uses_small_division::<N>(place) {
        let mut q = [0; N];
        return match small_into::<N, SIGNED, true, false>(
          &mut q,
          &mut [0; N],
          lhs,
          rhs,
          bits,
          DivMode::Truncate,
        ) {
          Ok(flags) => Ok(flags.exact.then_some(q)),
          Err(error) => Err(error),
        };
      }
      let plan = division_plan::<N, SIGNED>(lhs, rhs, bits)?;
      let mut q = [0; N];
      let flags = division_into_at::<N, SIGNED, true>(
        Some(&mut q),
        None,
        lhs,
        rhs,
        plan,
        DivMode::Truncate,
        place,
      );
      Ok(flags.exact.then_some(q))
    }

    #[inline]
    #[track_caller]
    pub(crate) fn multiple_bits_at<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      checked: bool,
      place: Work,
    ) -> Option<[Limb; N]> {
      if uses_small_division::<N>(place) {
        return $crate::int::accept_multiple(
          small_next_multiple_of_bits::<N, SIGNED>(lhs, rhs, bits),
          checked,
        );
      }
      let plan = match division_plan::<N, SIGNED>(lhs, rhs, bits) {
        Ok(plan) => plan,
        Err(DivError::Zero) => return None,
        Err(DivError::Overflow) => return Some(*lhs),
      };
      let mut out = [0; N];
      let flags = division_into_at::<N, SIGNED, true>(
        None,
        Some(&mut out),
        lhs,
        rhs,
        plan,
        DivMode::Multiple,
        place,
      );
      let overflow = finish_multiple::<N, SIGNED>(&mut out, lhs, rhs, bits, plan, flags.exact);
      $crate::int::accept_multiple(Some((out, overflow)), checked)
    }

    /// A result returned by value is its own destination. This adapter is
    /// also used for conditional exact quotients until divisibility is known.
    #[inline]
    pub(crate) const fn division_part<const N: usize, const SIGNED: bool, const REM: bool>(
      lhs: &[Limb; N], rhs: &[Limb; N], bits: u32, mode: DivMode,
    ) -> Result<([Limb; N], DivFlags), DivError> {
      if const { N * LIMB_BYTES <= 64 } {
        let mut out = [0; N];
        let res = if REM {
          small_into::<N, SIGNED, false, true>(&mut [0; N], &mut out, lhs, rhs, bits, mode)
        } else {
          small_into::<N, SIGNED, true, false>(&mut out, &mut [0; N], lhs, rhs, bits, mode)
        };
        return match res {
          Ok(flags) => Ok((out, flags)),
          Err(error) => Err(error),
        };
      }
      let plan = match division_plan::<N, SIGNED>(lhs, rhs, bits) {
        Ok(plan) => plan,
        Err(error) => return Err(error),
      };
      let mut out = [0; N];
      let flags = if REM {
        division_into::<N, SIGNED, true>(None, Some(&mut out), lhs, rhs, plan, mode)
      } else {
        division_into::<N, SIGNED, true>(Some(&mut out), None, lhs, rhs, plan, mode)
      };
      Ok((out, flags))
    }

    pub(crate) const fn division_pair<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N], rhs: &[Limb; N], bits: u32, mode: DivMode,
    ) -> Result<([Limb; N], [Limb; N], bool), DivError> {
      if const { N * LIMB_BYTES <= 64 } {
        let mut pair = ([0; N], [0; N]);
        return match small_into::<N, SIGNED, true, true>(
          &mut pair.0,
          &mut pair.1,
          lhs,
          rhs,
          bits,
          mode,
        ) {
          Ok(flags) => Ok((pair.0, pair.1, flags.away)),
          Err(error) => Err(error),
        };
      }
      let plan = match division_plan::<N, SIGNED>(lhs, rhs, bits) {
        Ok(plan) => plan,
        Err(error) => return Err(error),
      };
      let mut pair = ([0; N], [0; N]);
      let flags = division_into::<N, SIGNED, true>(
        Some(&mut pair.0), Some(&mut pair.1), lhs, rhs, plan, mode,
      );
      Ok((pair.0, pair.1, flags.away))
    }

    /// The caller supplies a nonzero divisor and a representable result.
    pub(crate) const fn rounded_pair<const N: usize, const SIGNED: bool>(
      lhs: &[Limb; N], rhs: &[Limb; N], mode: DivMode,
    ) -> ([Limb; N], [Limb; N], bool) {
      match division_pair::<N, SIGNED>(lhs, rhs, 0, mode) {
        Ok(pair) => pair,
        Err(_) => panic!("attempt to divide by zero"),
      }
    }

    /// Quotient and remainder of unsigned division, with a nonzero divisor.
    pub(crate) const fn div_rem<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (q, r, _) = rounded_pair::<N, false>(lhs, rhs, DivMode::Truncate);
      (q, r)
    }

    /// Rounded quotient, truncating remainder and whether rounding increased
    /// the quotient magnitude. Requires a nonzero divisor.
    #[cfg(test)]
    pub(crate) const fn round_div<const N: usize>(
      value: &[Limb; N], divisor: &[Limb; N], mode: RoundingMode,
    ) -> ([Limb; N], [Limb; N], bool) {
      rounded_pair::<N, false>(value, divisor, DivMode::Round(mode))
    }

    /// Writes the decimal digits of `value` to the end of `buf`, without leading zeros (zero is a
    /// single `0`), and returns the index of the first digit. Requires `buf` to hold every digit
    /// of `value`, which `DIGITS_PER_LIMB * N` bytes do.
    pub(crate) const fn write_digits_into<const N: usize>(
      value: &[Limb; N],
      buf: &mut [u8],
    ) -> usize {
      write_digits_owned(*value, buf)
    }

    const fn write_digits_owned<const N: usize>(mut value: [Limb; N], buf: &mut [u8]) -> usize {
      let mut start = buf.len();
      let (d, shift, v) = POW10_RECIPROCALS[MAX_STEP as usize - 1];
      let mut len = significant_limbs(&value);
      // Two significant limbs exceed TEN_POW, so every remainder here
      // has a nonzero quotient above it and needs all MAX_STEP places.
      while len > 1 {
        let (quotient, chunk) = div_rem_limb_by(&value, len, d, shift, v);
        value = quotient;
        len = significant_limbs(&value);
        let mut first = $crate::int::$limb::write_digits(chunk, buf.split_at_mut(start).0);
        start -= MAX_STEP as usize;
        while first > start {
          first -= 1;
          buf[first] = b'0';
        }
      }
      let top = if len == 0 { 0 } else { value[0] };
      $crate::int::$limb::write_digits(top, buf.split_at_mut(start).0)
    }

    /// `value * scale + chunk`. Requires a representable result.
    const fn append<const N: usize>(value: &[Limb; N], scale: Limb, chunk: Limb) -> [Limb; N] {
      let (appended, carry) = mul_add_limb(value, scale, chunk);
      debug_assert!(carry == 0, "appending digits overflowed");
      appended
    }

    /// Appends the ASCII digits in `bytes[start..end]` to `value`, computing `value * 10 + d` for
    /// each digit `d` and skipping every other byte, such as the separators `_` and `.`. Requires a
    /// representable result.
    pub(crate) const fn push_digits<const N: usize>(
      value: &[Limb; N],
      bytes: &[u8],
      start: usize,
      end: usize,
    ) -> [Limb; N] {
      let mut value = *value;
      // Gathers up to `MAX_STEP` digits in a limb and appends them with one multi-limb
      // multiplication. Each intermediate value is a prefix of the result, so it is representable
      // as well.
      let mut chunk: Limb = 0;
      let mut scale: Limb = 1;
      let mut i = start;
      while i < end {
        if const { Limb::BITS >= 64 }
          && scale <= const { (TEN_POW as u128 / 100_000_000) as Limb }
          && end - i >= 8
          && let Some(group) = input::decimal_eight_at(bytes, i)
        {
          chunk = chunk * (100_000_000u32 as Limb) + group as Limb;
          scale *= 100_000_000u32 as Limb;
          i += 8;
        } else {
          let byte = bytes[i];
          i += 1;
          if !byte.is_ascii_digit() {
            continue;
          }
          chunk = chunk * 10 + (byte - b'0') as Limb;
          scale *= 10;
        }
        if scale == TEN_POW {
          value = append(&value, scale, chunk);
          chunk = 0;
          scale = 1;
        }
      }
      append(&value, scale, chunk)
    }

    /// `value * scale + add` modulo `2^(B * N)`, and what carried out of the top limb, which is
    /// below `2^64`.
    const fn mul_add_chunk<const N: usize>(
      value: &[Limb; N],
      scale: u64,
      add: u64,
    ) -> ([Limb; N], u64) {
      // A limb of 128 bits holds the factor and the addend.
      if Limb::BITS > 64 {
        let (product, carry) = mul_add_limb(value, scale as Limb, add as Limb);
        return (product, carry as u64);
      }
      let mut product = [0; N];
      let mut carry = add;
      let mut i = 0;
      while i < N {
        // At most `(2^B - 1) * (2^64 - 1) + 2^64 - 1 < 2^B * 2^64`, so it fits in a `u128`, and
        // the bits above the limb fit in a `u64`.
        let wide = value[i] as u128 * scale as u128 + carry as u128;
        product[i] = wide as Limb;
        // The shift by the 128 bits of the widest limb would overflow; that limb returned above.
        carry = match wide.checked_shr(Limb::BITS) {
          Some(high) => high as u64,
          None => 0,
        };
        i += 1;
      }
      (product, carry)
    }

    /// `value * scale + chunk` if it is at most `2^limit - 1`, or `2^limit` if `power`, and `None`
    /// otherwise. Requires `limit <= B * N`, and `limit < B * N` if `power`.
    pub(crate) const fn append_chunk<const N: usize>(
      value: &[Limb; N],
      scale: u64,
      chunk: u64,
      limit: u32,
      power: bool,
    ) -> Option<[Limb; N]> {
      match mul_add_chunk(value, scale, chunk) {
        (next, 0) if fits_bits(&next, limit) || (power && eq(&next, &pow2(limit))) => Some(next),
        _ => None,
      }
    }

    /// Parses `digits`, the digits of `radix` without a sign, and `_` separators if `UNDERSCORES`,
    /// as a magnitude of at most `2^limit - 1`, or of at most `2^limit` if `power`, with the errors
    /// of the native `from_str_radix` from the left: a byte that is not a digit of `radix` is
    /// `InvalidDigit`, unless the digits before it already exceed the limit, which is
    /// `PosOverflow`, or `NegOverflow` if `negative`. No digits are zero. Requires
    /// `2 <= radix <= 36` and `limit <= B * N`, and `limit < B * N` if `power`.
    #[inline]
    pub(crate) const fn parse_magnitude<const N: usize, const UNDERSCORES: bool>(
      digits: &[u8],
      radix: u32,
      limit: u32,
      power: bool,
      negative: bool,
    ) -> Result<[Limb; N], ParseIntError> {
      let src = input::Input::text(digits, radix, UNDERSCORES);
      let bound = input::Limit {
        exponent: limit,
        inclusive: power,
        negative,
      };
      read_inline(src, bound, None)
    }

    /// Parses `src`, an optional `+` and the digits of `radix`, as a value of `bits` bits, with the
    /// errors of the native `from_str_radix`: `Empty` for no bytes, `InvalidDigit` for a lone sign,
    /// and those of [`parse_magnitude`] for the digits. A `-` is a byte that is not a digit, as for
    /// the native unsigned integers. Requires `2 <= radix <= 36` and `bits <= B * N`.
    #[inline]
    pub(crate) const fn from_str_radix_bits<const N: usize>(
      src: &[u8],
      radix: u32,
      bits: u32,
    ) -> Result<[Limb; N], ParseIntError> {
      let (input, _) = match input::Input::string(src, radix, bits, false) {
        Ok(parts) => parts,
        Err(e) => return Err(e),
      };
      parse_magnitude::<N, false>(input.bytes, radix, bits, false, false)
    }

    /// The integer whose digits in `radix`, a byte each, are `digits`, most significant first if
    /// `big_endian` and least significant first otherwise, as a value of `bits` bits, or `None` if
    /// a digit is not below `radix` or the value is `2^bits` or more. No digits are zero. Requires
    /// `2 <= radix <= 256` and `bits <= B * N`.
    #[inline]
    pub(crate) const fn checked_read_digits<const N: usize>(
      digits: &[u8],
      big_endian: bool,
      radix: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if const { N <= (1024 / Limb::BITS) as usize } && big_endian && radix == 10 {
        return fixed_decimal_be(digits, bits);
      }
      let src = input::Input::raw(digits, radix, big_endian);
      match read_inline(src, input::Limit::new(bits, false, false), None) {
        Ok(x) => Some(x),
        Err(_) => None,
      }
    }

    /// Returns `true` if `value < 2^bits`: every bit at index `bits` or above is zero.
    pub(crate) const fn fits_bits<const N: usize>(value: &[Limb; N], bits: u32) -> bool {
      let mut i = (bits / Limb::BITS) as usize;
      if i >= N {
        return true;
      }
      // In the limb at index `bits / B`, only the bits below index `bits` may be set, and in the
      // limbs above it, none.
      if value[i] >> (bits % Limb::BITS) != 0 {
        return false;
      }
      i += 1;
      while i < N {
        if value[i] != 0 {
          return false;
        }
        i += 1;
      }
      true
    }

    /// `2^bits - 1`, the largest value of `bits` bits. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn max_of_bits<const N: usize>(bits: u32) -> [Limb; N] {
      bound_of_bits(bits, false, true)
    }

    /// `value` modulo `2^bits`: every bit at index `bits` or above cleared. Requires
    /// `bits <= B * N`.
    pub(crate) const fn zero_extend<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      let mut out = *value;
      extend_assign(&mut out, bits, false);
      out
    }

    /// `lhs + rhs` modulo `2^bits`, and whether the sum is `2^bits` or more. Requires
    /// `bits <= B * N` and both values below `2^bits`.
    pub(crate) const fn overflowing_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_bits_into::<N, false, false>(&mut out, Some(lhs), rhs, false, bits);
      (out, flag)
    }

    /// `lhs - rhs` modulo `2^bits`, and whether `rhs > lhs`. Requires `bits <= B * N` and both
    /// values below `2^bits`.
    pub(crate) const fn overflowing_sub_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_bits_into::<N, true, false>(&mut out, Some(lhs), rhs, false, bits);
      (out, flag)
    }

    /// `lhs * rhs` modulo `2^bits`, and whether the product is `2^bits` or more. Requires
    /// `bits <= B * N` and both values below `2^bits`.
    pub(crate) const fn overflowing_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (raw, overflow) = overflowing_mul(lhs, rhs);
      (zero_extend(&raw, bits), overflow || !fits_bits(&raw, bits))
    }

    /// `lhs * rhs` modulo `2^bits`, and whether the product is `2^bits` or more, placing working
    /// space according to `place`. Requires `bits <= B * N` and both values below `2^bits`.
    #[inline]
    pub(crate) fn overflowing_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], bool) {
      let (mut raw, overflow) = overflowing_mul_at(lhs, rhs, place);
      let overflow = overflow || !fits_bits(&raw, bits);
      extend_assign(&mut raw, bits, false);
      (raw, overflow)
    }

    /// The limbs of a storage from which the checked products and powers of both layers ask the bit
    /// lengths of their operands before they multiply: in a shorter storage the product costs less
    /// than the question.
    pub(crate) const LENGTHS_FROM: usize = 9;

    /// Returns `true` if the bit lengths of `lhs` and `rhs` prove their product to be `2^bits` or
    /// more, as they do for nearly every product that is: the product of values of `a` and `b` bits
    /// is `2^(a + b - 2)` or more. Below `LENGTHS_FROM` limbs, `false`. Requires both values below
    /// `2^bits`, so that a zero operand proves nothing, and `la` and `lb` to be their significant
    /// limbs.
    const fn mul_overflows_by_length<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      la: usize,
      lb: usize,
      bits: u32,
    ) -> bool {
      N >= LENGTHS_FROM && significant_bits(lhs, la) + significant_bits(rhs, lb) >= bits as u64 + 2
    }

    /// `lhs * rhs` if it is below `2^bits`, or `None` otherwise, without a product where the bit
    /// lengths of the operands prove the overflow. Requires `bits <= B * N` and both values below
    /// `2^bits`.
    pub(crate) const fn checked_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if mul_overflows_by_length(lhs, rhs, la, lb, bits) {
        return None;
      }
      let mut product = [0; N];
      let overflow = overflowing_mul_into::<N, true>(&mut product, lhs, rhs, la, lb);
      if overflow || !fits_bits(&product, bits) {
        None
      } else {
        Some(product)
      }
    }

    /// `lhs * rhs` if it is below `2^bits`, or `None` otherwise, placing working space according to
    /// `place`: none where the bit lengths of the operands prove the overflow. Requires
    /// `bits <= B * N` and both values below `2^bits`.
    pub(crate) fn checked_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if mul_overflows_by_length(lhs, rhs, la, lb, bits) {
        return None;
      }
      let (product, overflow) = overflowing_mul_sized_at(lhs, rhs, la, lb, place);
      if overflow || !fits_bits(&product, bits) {
        None
      } else {
        Some(product)
      }
    }

    /// `-value` modulo `2^bits`, and whether `value` is not zero. Requires `bits <= B * N` and
    /// `value` below `2^bits`.
    pub(crate) const fn overflowing_neg_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_bits_into::<N, true, false>(&mut out, None, value, false, bits);
      (out, flag)
    }

    /// `lhs + rhs + carry` modulo `2^bits`, and whether the sum is `2^bits` or more. Requires
    /// `bits <= B * N` and both values below `2^bits`.
    pub(crate) const fn carrying_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: bool,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_bits_into::<N, false, false>(&mut out, Some(lhs), rhs, carry, bits);
      (out, flag)
    }

    /// `lhs - rhs - borrow` modulo `2^bits`, and whether the difference is negative. Requires
    /// `bits <= B * N` and both values below `2^bits`.
    pub(crate) const fn borrowing_sub_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      borrow: bool,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = add_sub_bits_into::<N, true, false>(&mut out, Some(lhs), rhs, borrow, bits);
      (out, flag)
    }

    /// `lhs + rhs` modulo `2^bits`, with `rhs` read in two's complement, and where the exact sum
    /// lies relative to `0..2^bits`: `Less` if negative, `Equal` if below `2^bits`, and `Greater`
    /// if `2^bits` or more. Requires `bits <= B * N`, `lhs < 2^bits`, and `rhs` within the signed
    /// range of `bits` bits.
    pub(crate) const fn add_signed_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], Ordering) {
      let mut out = [0; N];
      let order = mixed_into::<N, false, false>(Some(&mut out), lhs, rhs, bits);
      (out, order)
    }

    /// `lhs - rhs` modulo `2^bits`, with `rhs` read in two's complement, and where the exact
    /// difference lies relative to `0..2^bits`, as [`add_signed_bits`] reports the sum. Requires
    /// `bits <= B * N`, `lhs < 2^bits`, and `rhs` within the signed range of `bits` bits.
    pub(crate) const fn sub_signed_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], Ordering) {
      let mut out = [0; N];
      let order = mixed_into::<N, true, false>(Some(&mut out), lhs, rhs, bits);
      (out, order)
    }

    /// `lhs - rhs` as a two's complement integer of `bits` bits, sign-extended to `N` limbs, or
    /// `None` if it is outside the signed range of `bits` bits. Requires `bits <= B * N` and both
    /// values below `2^bits`.
    pub(crate) const fn checked_signed_diff_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      let mut out = [0; N];
      if signed_diff_into(Some(&mut out), lhs, rhs, bits) { Some(out) } else { None }
    }

    /// The limb at `index` of the `2 * N` limbs `low` and `high`, the low ones first, or zero
    /// beyond them.
    #[inline]
    const fn pair_limb<const N: usize>(low: &[Limb; N], high: &[Limb; N], index: usize) -> Limb {
      if index < N {
        low[index]
      } else if index - N < N {
        high[index - N]
      } else {
        0
      }
    }

    /// The bits of the `2 * N` limbs `low` and `high`, the low ones first, from index `shift` up,
    /// in `N` limbs. Requires `shift <= B * N`.
    const fn shift_right_pair<const N: usize>(
      low: &[Limb; N],
      high: &[Limb; N],
      shift: u32,
    ) -> [Limb; N] {
      // `shift / B` is at most `N`, which a `usize` holds.
      let limbs = (shift / Limb::BITS) as usize;
      let bits = shift % Limb::BITS;
      let mut shifted = [0; N];
      let mut i = 0;
      while i < N {
        shifted[i] = pair_limb(low, high, i + limbs) >> bits;
        // The low bits of the limb above, as in `shift_right`.
        if bits > 0 {
          shifted[i] |= pair_limb(low, high, i + limbs + 1) << (Limb::BITS - bits);
        }
        i += 1;
      }
      shifted
    }

    /// The value of the `2 * N` limbs `low` and `high`, the low ones first, split at bit `bits`:
    /// the value modulo `2^bits`, and the value divided by `2^bits`, rounded down, each in `N`
    /// limbs. Requires `bits <= B * N` and the value to be below `2^(2 * bits)`, or to have
    /// `2 * bits` bits in two's complement, whose quotient the second array then holds in two's
    /// complement. At the full width the limbs are returned as they are, and at zero bits the only
    /// such value, zero, is split into two zeros.
    pub(crate) const fn split_bits<const N: usize>(
      low: &[Limb; N],
      high: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], [Limb; N]) {
      // The quotient is read from the pair limb by limb, rather than as `low >> bits` and
      // `high << (B * N - bits)`: `B * N` can be more than a `u32` holds.
      (zero_extend(low, bits), shift_right_pair(low, high, bits))
    }

    /// The `2 * N` limbs `low` and `high`, the low ones first, with `addend` added to them: the
    /// carry out of `low` goes into `high`. Requires the sum to be below `2^(2 * B * N)`.
    const fn add_to_pair<const N: usize>(
      low: &[Limb; N],
      high: &[Limb; N],
      addend: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (low, carry) = overflowing_add(low, addend);
      if carry {
        // One more is the array of all ones less: that array is `-1` modulo `2^(B * N)`, and it
        // needs no limb 0 to be written, which no limbs have.
        (low, overflowing_sub(high, &[Limb::MAX; N]).0)
      } else {
        (low, *high)
      }
    }

    /// `lhs * rhs + carry` as two values of `bits` bits, the low one first: the sum modulo
    /// `2^bits`, and the sum divided by `2^bits`. Requires `bits <= B * N` and the three values
    /// below `2^bits`, so that the sum is below `2^(2 * bits)`.
    pub(crate) const fn carrying_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul(lhs, rhs);
      let (low, high) = add_to_pair(&low, &high, carry);
      split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry + add` as two values of `bits` bits, as [`carrying_mul_bits`] gives
    /// `lhs * rhs + carry`. Requires `bits <= B * N` and the four values below `2^bits`, so that
    /// the sum is below `2^(2 * bits)`.
    pub(crate) const fn carrying_mul_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      add: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul(lhs, rhs);
      let (low, high) = add_to_pair(&low, &high, carry);
      let (low, high) = add_to_pair(&low, &high, add);
      split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry` as two values of `bits` bits, the low one first, placing working space
    /// according to `place`. Requires `bits <= B * N` and the three values below `2^bits`.
    pub(crate) fn carrying_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul_at(lhs, rhs, place);
      let (low, high) = add_to_pair(&low, &high, carry);
      split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry + add` as two values of `bits` bits, placing working space according to
    /// `place`. Requires `bits <= B * N` and the four values below `2^bits`.
    pub(crate) fn carrying_mul_add_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      add: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul_at(lhs, rhs, place);
      let (low, high) = add_to_pair(&low, &high, carry);
      let (low, high) = add_to_pair(&low, &high, add);
      split_bits(&low, &high, bits)
    }

    /// `lhs & rhs`.
    pub(crate) const fn and<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      and_into(&mut out, lhs, rhs);
      out
    }

    /// `lhs ^ rhs`.
    pub(crate) const fn xor<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      xor_into(&mut out, lhs, rhs);
      out
    }

    /// `lhs | rhs`.
    pub(crate) const fn or<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      or_into(&mut out, lhs, rhs);
      out
    }

    /// `!value` modulo `2^bits`: every bit below index `bits` flipped. Requires `bits <= B * N` and
    /// `value < 2^bits`.
    #[inline]
    pub(crate) const fn not_bits<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      let mut out = [0; N];
      not_into(&mut out, value, bits, false);
      out
    }

    /// `value << shift` modulo `2^(B * N)`, zero for `shift >= B * N`.
    pub(crate) const fn shift_left<const N: usize>(value: &[Limb; N], shift: u32) -> [Limb; N] {
      let whole = shift / Limb::BITS;
      // The offset is compared before it is narrowed to `usize`, which can have fewer bits than
      // `u32`.
      if whole as u64 >= N as u64 {
        return [0; N];
      }
      let limbs = whole as usize;
      let bits = shift % Limb::BITS;
      let mut shifted = [0; N];
      let mut i = N;
      while i > limbs {
        i -= 1;
        let source = i - limbs;
        shifted[i] = value[source] << bits;
        // The top `bits` bits of the limb below: a shift by zero bits takes none, and the shift by
        // `B - bits` would overflow there.
        if bits > 0 && source > 0 {
          shifted[i] |= value[source - 1] >> (Limb::BITS - bits);
        }
      }
      shifted
    }

    /// `value >> shift`, zero for `shift >= B * N`.
    pub(crate) const fn shift_right<const N: usize>(value: &[Limb; N], shift: u32) -> [Limb; N] {
      let mut out = [0; N];
      shift_into::<N, false>(&mut out, value, shift, 0, false);
      out
    }

    /// The number of ones in `value`. Requires it to be below `2^32`, as it is in every value of a
    /// width.
    pub(crate) const fn count_ones<const N: usize>(value: &[Limb; N]) -> u32 {
      let mut count = 0;
      let mut i = 0;
      while i < N {
        count += value[i].count_ones();
        i += 1;
      }
      count
    }

    /// The number of ones in `value`, a value of `bits` bits, which has none above them.
    #[inline]
    pub(crate) const fn count_ones_bits<const N: usize>(value: &[Limb; N], _bits: u32) -> u32 {
      count_ones(value)
    }

    /// The index of the lowest one of `value`, or `None` for zero. Requires that index to be below
    /// `2^32`, as it is in every value of a width.
    pub(crate) const fn lowest_one<const N: usize>(value: &[Limb; N]) -> Option<u32> {
      let mut i = 0;
      while i < N {
        if value[i] != 0 {
          return Some(i as u32 * Limb::BITS + value[i].trailing_zeros());
        }
        i += 1;
      }
      None
    }

    /// The index of the highest one of `value`, or `None` for zero: a value of `bits` bits has none
    /// above them, so the width does not change it.
    #[inline]
    pub(crate) const fn highest_one_bits<const N: usize>(
      value: &[Limb; N],
      _bits: u32,
    ) -> Option<u32> {
      checked_ilog2(value)
    }

    /// The number of zeros of `value` from bit `bits - 1` down to its highest one, or `bits` for
    /// zero. Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn leading_zeros_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      match checked_ilog2(value) {
        Some(log) => bits - 1 - log,
        None => bits,
      }
    }

    /// The number of zeros of `value` below its lowest one, or `bits` for zero. Requires
    /// `value < 2^bits`.
    pub(crate) const fn trailing_zeros_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      match lowest_one(value) {
        Some(index) => index,
        None => bits,
      }
    }

    /// The number of ones of `value` from bit `bits - 1` down, the leading zeros of its complement
    /// in `bits` bits. Requires `bits <= B * N` and `value < 2^bits`.
    #[inline]
    pub(crate) const fn leading_ones_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      high_ones(value, bits)
    }

    /// The number of ones of `value` from bit 0 up, the trailing zeros of its complement in `bits`
    /// bits. Requires `bits <= B * N` and `value < 2^bits`.
    #[inline]
    pub(crate) const fn trailing_ones_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      low_ones(value, bits)
    }

    /// `value` with only its highest one, or zero for zero.
    pub(crate) const fn isolate_highest_one_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      match highest_one_bits(value, bits) {
        Some(index) => pow2(index),
        None => [0; N],
      }
    }

    /// `value` with only its lowest one, or zero for zero.
    pub(crate) const fn isolate_lowest_one_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      isolate_into(&mut out, lowest_one(value), bits, false);
      out
    }

    /// The bits of `value` below index `bits` in reverse order: bit `i` moves to bit
    /// `bits - 1 - i`. Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn reverse_bits_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      reverse_into::<N, false>(&mut out, value, bits, false);
      out
    }

    /// `value` rotated left by `n` places within `bits` bits: the bits shifted out past bit
    /// `bits - 1` come back at bit 0. Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn rotate_left_bits<const N: usize>(
      value: &[Limb; N],
      n: u32,
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      rotate_into::<N, true>(&mut out, value, n, bits, false);
      out
    }

    /// `value` rotated right by `n` places within `bits` bits, the left rotation by the rest of the
    /// width. Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn rotate_right_bits<const N: usize>(
      value: &[Limb; N],
      n: u32,
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      rotate_into::<N, false>(&mut out, value, n, bits, false);
      out
    }

    /// `value << (rhs % bits)` modulo `2^bits`, and whether `rhs >= bits`, as the native
    /// `overflowing_shl` gives them for its width; zero bits overflow on every amount. Requires
    /// `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn overflowing_shl_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = wrapping_shift_into::<N, true>(&mut out, value, rhs, bits, false);
      (out, flag)
    }

    /// `value >> (rhs % bits)`, and whether `rhs >= bits`, as [`overflowing_shl_bits`] gives them.
    /// Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn overflowing_shr_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let mut out = [0; N];
      let flag = wrapping_shift_into::<N, false>(&mut out, value, rhs, bits, false);
      (out, flag)
    }

    /// `value << rhs` modulo `2^bits`, which is zero for `rhs >= bits`. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn unbounded_shl_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      shift_into::<N, true>(&mut out, value, rhs, bits, false);
      out
    }

    /// `value >> rhs`, which is zero for `rhs >= bits`: a value of `bits` bits has no one above
    /// them, so the width does not change it.
    #[inline]
    pub(crate) const fn unbounded_shr_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      _bits: u32,
    ) -> [Limb; N] {
      shift_right(value, rhs)
    }

    /// `value << rhs` if `rhs < bits` and the shift moves no one out of `bits` bits, so that
    /// `>> rhs` gives `value` back, or `None` otherwise. Requires `bits <= B * N` and
    /// `value < 2^bits`.
    pub(crate) const fn shl_exact_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if shift_is_exact::<N, true>(value, rhs, bits, false) {
        Some(unbounded_shl_bits(value, rhs, bits))
      } else {
        None
      }
    }

    /// `value >> rhs` if `rhs < bits` and the shift moves no one out, so that `<< rhs` gives
    /// `value` back, or `None` otherwise. Requires `value < 2^bits`.
    pub(crate) const fn shr_exact_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if shift_is_exact::<N, false>(value, rhs, bits, false) {
        Some(unbounded_shr_bits(value, rhs, bits))
      } else {
        None
      }
    }

    /// `value`, a pattern of `bits` bits, read in two's complement: every bit at index `bits` or
    /// above set to bit `bits - 1`, or zero for zero bits. Requires `bits <= B * N` and
    /// `value < 2^bits`.
    pub(crate) const fn cast_signed_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      if bits == 0 {
        return [0; N];
      }
      let top = bits - 1;
      if (value[(top / Limb::BITS) as usize] >> (top % Limb::BITS)) & 1 == 1 {
        // The bits from index `bits` up, every bit that `max_of_bits` leaves clear.
        or(value, &xor(&max_of_bits(bits), &[Limb::MAX; N]))
      } else {
        *value
      }
    }

    /// `value` as the two's complement integer of `bits` bits, or the largest one,
    /// `2^(bits - 1) - 1`, if `value` is above it, which is when bit `bits - 1` is set; zero bits
    /// hold only zero. Requires `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn saturating_cast_signed_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      if bit(value, bits.wrapping_sub(1), bits) {
        // The largest value in two's complement has every bit below the sign bit: the complement
        // of the sign bit alone, which is the highest one of `value`.
        cast_signed_bits(&not_bits(&isolate_highest_one_bits(value, bits), bits), bits)
      } else {
        cast_signed_bits(value, bits)
      }
    }

    /// The bit at `index` of `value`, or `false` for `index >= bits`. Requires `bits <= B * N`.
    pub(crate) const fn bit<const N: usize>(value: &[Limb; N], index: u32, bits: u32) -> bool {
      index < bits && (value[(index / Limb::BITS) as usize] >> (index % Limb::BITS)) & 1 == 1
    }

    /// `value` with the bit at `index` set if `set`, and cleared otherwise, or `None` for
    /// `index >= bits`. Requires `bits <= B * N`.
    pub(crate) const fn with_bit<const N: usize>(
      value: &[Limb; N],
      index: u32,
      set: bool,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if index >= bits {
        return None;
      }
      let mut out = *value;
      set_bit_assign(&mut out, index, set, bits, false);
      Some(out)
    }

    /// `2^exp`. Requires `exp < B * N`.
    pub(crate) const fn pow2<const N: usize>(exp: u32) -> [Limb; N] {
      let mut power = [0; N];
      power[(exp / Limb::BITS) as usize] = 1 << (exp % Limb::BITS);
      power
    }

    /// `value` in limbs. Requires `value < 2^(B * N)`.
    #[cfg(test)]
    const fn from_u32<const N: usize>(value: u32) -> [Limb; N] {
      let mut limbs = [0; N];
      let mut rest = value;
      let mut i = 0;
      while rest != 0 {
        limbs[i] = rest as Limb;
        // A limb of 32 bits or more takes all of `value`, which a shift by the width of the limb
        // would overflow.
        rest = match rest.checked_shr(Limb::BITS) {
          Some(rest) => rest,
          None => 0,
        };
        i += 1;
      }
      limbs
    }

    /// The base-2 logarithm of `value` rounded down, the index of its highest set bit, or `None`
    /// for zero. Requires that index to be below `2^32`, as it is in every value of a width.
    pub(crate) const fn checked_ilog2<const N: usize>(value: &[Limb; N]) -> Option<u32> {
      match top_limb(value) {
        Some(i) => Some(i as u32 * Limb::BITS + value[i].ilog2()),
        None => None,
      }
    }

    /// `floor(log10(2) * 2^64)`.
    const LOG10_2: u128 = 0x4d10_4d42_7de7_fbcc;

    /// If e is the top bit, the value lies in `[2^e, 2^(e+1))`. The upper bound
    /// is strict, so subtract one before discarding the fractional bits. The
    /// interval has length less than log10(2) + 2^-31, hence at most one boundary.
    const fn decimal_interval(e: u32) -> (u32, u32) {
      let e = e as u128;
      let low = e * LOG10_2;
      let high = (e + 1) * (LOG10_2 + 1);
      ((low >> 64) as u32, ((high - 1) >> 64) as u32)
    }

    /// The least s with `2^s f² >= 64(e + 2f)`. With a one-limb base, f is
    /// in 1..=127. The largest s is 38, at f = 1 and e = u32::MAX - 1.
    const fn log_steps(e: u32, f: u32) -> u32 {
      debug_assert!(f > 0 && f < Limb::BITS && f <= e && e < u32::MAX);
      let f = f as u64;
      let below = (64 * (e as u64 + 2 * f) - 1) / (f * f);
      u64::BITS - below.leading_zeros()
    }

    /// A lower bound on 2^s log2(x), less than two units below it. The high
    /// 64 bits of x, padded on the right, represent a mantissa in `[1, 2)`.
    /// Truncating it loses less than 2^-62 in log2. Each squaring extracts
    /// one bit and the rounding losses, discounted by 2^(-step), total less
    /// than 2^-61 including the initial truncation. The tail is below 2^-s.
    const fn log2_lower(mut h: u64, e: u32, s: u32) -> u128 {
      debug_assert!(h.leading_zeros() == 0 && s <= 48);
      let mut v = e as u128;
      let mut i = 0;
      while i < s {
        let p = h as u128 * h as u128;
        let bit = p >> 127;
        v = (v << 1) | bit;
        h = (p >> (63 + bit as u32)) as u64;
        i += 1;
      }
      v
    }

    /// Scaled logarithm of a positive magnitude with top bit e.
    const fn scaled_log(value: &[Limb], e: u32, s: u32) -> u128 {
      let high = window(value, e.saturating_sub(63)) as u64;
      log2_lower(high << 63u32.saturating_sub(e), e, s)
    }

    /// Bounds for the integer logarithm when `value >= base >= 2`. From the top
    /// bits alone, `base^k <= value` implies `fk <= e`, and `base^k < 2^((f+1)k)`.
    /// Both bit counts fit in u32, so their top indices are below u32::MAX.
    const fn log_interval(
      value: &[Limb],
      base: &[Limb],
      e: u32,
      f: u32,
      refine: bool,
    ) -> (u32, u32) {
      debug_assert!(f > 0 && f <= e && e < u32::MAX);
      if e / 2 < f {
        return (1, 1);
      }
      // When the base occupies half the bits, avoid both divisions.
      // For f > 1, 2f <= e <= 2f+1 gives e/(f+1) = 1 and e/f = 2.
      let (mut low, mut high) = if e / 2 == f && f > 1 {
        (1, 2)
      } else {
        (e / (f + 1), e / f)
      };
      if refine && low != high {
        let s = if base.len() == 1 { log_steps(e, f) } else { 48 };
        let v = scaled_log(value, e, s);
        let b = scaled_log(base, f, s);
        // v/(b+2) <= log_base(value) < (v+2)/b. Since b >= f·2^s and
        // v < (e+1)·2^s, the width 2(1 + v/(b+2))/b is less than
        // 2(2 + e/f)/(f·2^s) <= 1/32. The upper endpoint is strict.
        let lower = v / (b + 2);
        let upper = (v + 1) / b;
        if lower > low as u128 {
          low = lower as u32;
        }
        if upper < high as u128 {
          high = upper as u32;
        }
        debug_assert!(low <= high && high - low <= 1);
      }
      (low, high)
    }

    /// Decides between `exp - 1` and `exp` by growing 10^exp from its first
    /// partial chunk. For a non-singleton decimal interval this power fits in
    /// the input's whole limbs. At a byte boundary rounding up log10(2)
    /// cannot cross an integer. The interval for 8 log10(2) contains no
    /// rational with denominator at most 2^29 (the maximum byte count).
    const fn decimal_log_plain(value: &[Limb], exp: u32, power: &mut [Limb]) -> u32 {
      let first = 1 + (exp - 1) % MAX_STEP;
      power[0] = Limb::pow(10, first);
      let mut len = 1;
      let mut done = first;
      while done < exp {
        let carry = scale_assign(power.split_at_mut(len).0, TEN_POW);
        if carry != 0 {
          debug_assert!(len < value.len());
          power[len] = carry;
          len += 1;
        }
        done += MAX_STEP;
      }
      exp - matches!(cmp_slices(power.split_at(len).0, value), Ordering::Greater) as u32
    }

    /// Tries `a * b` against `value`. Holding the final carry in a limb keeps
    /// the trial within one array even when the product would need one more.
    /// All three inputs are positive and trimmed.
    const fn log_product(
      out: &mut [Limb],
      a: &[Limb],
      b: &[Limb],
      value: &[Limb],
    ) -> Option<usize> {
      let mut len = a.len() + b.len() - 1;
      if len > value.len() {
        return None;
      }
      let mut carry = mul_limb(out.split_at_mut(a.len()).0, a, b[0]);
      let mut j = 1;
      while j < b.len() {
        out[a.len() + j - 1] = carry;
        carry = mul_limb_add(part_mut(out, j, a.len()), a, b[j]);
        j += 1;
      }
      if carry != 0 {
        if len == value.len() {
          return None;
        }
        out[len] = carry;
        len += 1;
      }
      if len == value.len() && is_below(value, 0, out.split_at(len).0) {
        None
      } else {
        Some(len)
      }
    }

    const LOG_FIXED_LIMBS: usize = (1024 / Limb::BITS) as usize;

    /// The largest power of `base >= 2` that fits in a limb, and its exponent.
    #[inline]
    const fn log_group(base: Limb) -> (Limb, u32) {
      // The square fits exactly when the upper half of the base is zero.
      if base >> (Limb::BITS / 2) != 0 {
        return (base, 1);
      }
      let step = Limb::MAX.ilog(base);
      (base.pow(step), step)
    }

    /// A one-limb base in at most 1024 bits of storage. Both arrays together
    /// take at most 256 bytes. The value has at least two significant limbs,
    /// so the first group always fits. Each success at least doubles the power.
    #[inline(never)]
    const fn log_fixed<const N: usize>(value: &[Limb; N], base: Limb) -> u32 {
      debug_assert!(N <= LOG_FIXED_LIMBS && base >= 2);
      let (mut factor, mut step) = log_group(base);
      let mut power = [0; N];
      power[0] = factor;
      let mut log = step;
      loop {
        match mul_add_limb(&power, factor, 0) {
          (product, 0) if le(&product, value) => {
            power = product;
            log += step;
          }
          _ if step > 1 => (factor, step) = (base, 1),
          _ => return log,
        }
      }
    }

    /// A single-limb base advances by its largest power in a limb until that
    /// step fails, then by individual factors. The first group always fits
    /// since the value has at least two limbs. Every success at least doubles
    /// the power, so the exponent never exceeds the index of the top bit.
    const fn log_plain<'a>(
      value: &[Limb],
      base: &[Limb],
      mut power: &'a mut [Limb],
      mut trial: &'a mut [Limb],
    ) -> u32 {
      let mut len = base.len();
      let mut step = 1;
      if len == 1 {
        (power[0], step) = log_group(base[0]);
      } else {
        copy_limbs(power.split_at_mut(len).0, base);
      }
      let group = [power[0]];
      let mut log = step;
      loop {
        let factor: &[Limb] = if step > 1 { &group } else { base };
        match log_product(trial, power.split_at(len).0, factor, value) {
          Some(next) => {
            (power, trial) = (trial, power);
            len = next;
            log += step;
          }
          None if step > 1 => step = 1,
          None => return log,
        }
      }
    }

    /// A one-limb base can amortize the shorter estimate as soon as the
    /// value exceeds 1024 bits. PLAIN must still use the two-array loop.
    const fn log_binary<const DECIMAL: bool>(n: usize, base_len: usize, t: Thresholds) -> bool {
      if DECIMAL {
        return n >= t.log_power;
      }
      if base_len == 1 {
        return n > LOG_FIXED_LIMBS && t.log_power != usize::MAX;
      }
      n > LOG_FIXED_LIMBS && n >= t.log_power
    }

    /// The power takes n limbs. Its product has input length sum at most n+1,
    /// with at most 5/2 times that many scratch limbs. Below twice the first
    /// multiplication or squaring threshold the product cannot recurse.
    const fn log_need<const DECIMAL: bool>(n: usize, t: Thresholds) -> usize {
      if n < 2 {
        return 0;
      }
      // A one-limb base reaches the binary path first, bounding every base.
      if !log_binary::<DECIMAL>(n, 1, t) {
        return if DECIMAL { n } else { n.saturating_mul(2) };
      }
      let sum = n.saturating_add(1);
      let mut need = n.saturating_add(sum);
      if sum >= smaller(t.karatsuba, t.square_karatsuba).saturating_mul(2) {
        need = need
          .saturating_add(sum.saturating_mul(2))
          .saturating_add(sum / 2);
      }
      need
    }

    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn log_arrays<const DECIMAL: bool>(n: usize) -> usize {
      if !log_binary::<DECIMAL>(n, 1, THRESHOLDS) {
        if DECIMAL { 1 } else { 2 }
      } else if log_need::<DECIMAL>(n, THRESHOLDS) <= n.saturating_mul(3) {
        3
      } else {
        5
      }
    }

    /// A plain comparison at the second power needs just the square.
    const fn log_work<const DECIMAL: bool>(
      n: usize,
      base_len: usize,
      high: u32,
      t: Thresholds,
    ) -> usize {
      if !DECIMAL && !log_binary::<false>(n, base_len, t) {
        let len = if high == 2 { base_len } else { n };
        len.saturating_mul(2)
      } else {
        log_need::<DECIMAL>(n, t)
      }
    }

    /// The interval has not decided the result. On the binary path `high` is
    /// the only remaining boundary. Equality belongs to the higher exponent.
    const fn log_in<const DECIMAL: bool>(
      value: &[Limb],
      base: &[Limb],
      low: u32,
      high: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> u32 {
      let n = value.len();
      debug_assert!(work.len() >= log_work::<DECIMAL>(n, base.len(), high, t));
      if log_binary::<DECIMAL>(n, base.len(), t) {
        debug_assert!(low < high && high - low == 1);
        let (power, scratch) = work.split_at_mut(n);
        return high - pow_le_in(power, base, high, value, scratch, t).is_none() as u32;
      }
      if DECIMAL {
        return decimal_log_plain(value, high, work);
      }
      if high == 2 {
        // The value is at least the base. A single square decides 1 or 2.
        let square = work.split_at_mut(2 * base.len()).0;
        square_basecase(square, base);
        let len = slice_significant(square);
        return 2 - matches!(cmp_slices(square.split_at(len).0, value), Ordering::Greater) as u32;
      }
      let (power, trial) = work.split_at_mut(n);
      log_plain(value, base, power, trial)
    }

    // Separate frames keep the full arrays off the short-operand buffer's path.
    #[inline(never)]
    const fn decimal_log_single<const N: usize>(value: &[Limb], high: u32) -> u32 {
      decimal_log_plain(value, high, &mut [0; N])
    }

    #[inline(never)]
    const fn log_single_arrays<const N: usize>(value: &[Limb], base: &[Limb]) -> u32 {
      log_plain(value, base, &mut [0; N], &mut [0; N])
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// The base-10 logarithm rounded down, or `None` for zero.
      const fn checked_ilog10;

      /// The decimal logarithm with working space placed according to `place`.
      fn checked_ilog10_at;

      entry<const N: usize>(value: &[Limb; N]) {
        let value = trim(value);
        match value {
          [] => return None,
          [word] => return Some(word.ilog10()),
          _ => {}
        }
        let (low, high) = decimal_interval(slice_bits(value) - 1);
        if low == high {
          return Some(low);
        }
      }
      body(value: &[Limb], low: u32, high: u32) -> u32 {
        |work, t| log_in::<true>(value, &[10], low, high, work, t)
      }
      need: |t| log_need::<true>(value.len(), t),
      bound: log_need::<true>,
      arrays: log_arrays::<true> => 1, 3, 5;
      single: decimal_log_single::<N>(value, high),
      budget: 1,
    }

    /// A short value and a short base in a wide storage both have long runs
    /// of high zero limbs. Test those four at a time before the final scan.
    #[inline]
    const fn log_trim<const N: usize>(value: &[Limb; N]) -> &[Limb] {
      if const { N <= LOG_FIXED_LIMBS } {
        return trim(value);
      }
      let mut n = N;
      while n >= 4 && (value[n - 1] | value[n - 2] | value[n - 3] | value[n - 4]) == 0 {
        n -= 4;
      }
      let head = value.split_at(n).0;
      head.split_at(slice_significant(head)).0
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// The logarithm in a trimmed base other than ten.
      const fn checked_log_other;

      /// The runtime form with working space placed according to `place`.
      fn checked_log_other_at;

      entry<const N: usize>(array: &[Limb; N], base: &[Limb]) {
        let value = log_trim(array);
        if base.is_empty() || slice_is_one(base) || value.is_empty() {
          return None;
        }
        if matches!(cmp_slices(value, base), Ordering::Less) {
          return Some(0);
        }
        if value.len() == 1 {
          return Some(value[0].ilog(base[0]));
        }
        let f = MagSlice::<false>::plain(base).bit_length() - 1;
        let power_of_two = slice_trailing_zeros(base) == f;
        if const { N <= LOG_FIXED_LIMBS } && base.len() == 1 && !power_of_two {
          return Some(log_fixed(array, base[0]));
        }
        let e = MagSlice::<false>::plain(value).bit_length() - 1;
        if power_of_two {
          return Some(e / f);
        }
        let refine = log_binary::<false>(value.len(), base.len(), THRESHOLDS);
        let (low, high) = log_interval(value, base, e, f, refine);
        if low == high {
          return Some(low);
        }
      }
      body(value: &[Limb], base: &[Limb], low: u32, high: u32) -> u32 {
        |work, t| log_in::<false>(value, base, low, high, work, t)
      }
      need: |t| log_work::<false>(value.len(), base.len(), high, t),
      bound: log_need::<false>,
      arrays: log_arrays::<false> => 2, 3, 5;
      single: log_single_arrays::<N>(value, base),
      budget: 2,
    }

    /// The logarithm rounded down, or `None` for zero or a base below two.
    pub(crate) const fn checked_ilog<const N: usize>(
      value: &[Limb; N],
      base: &[Limb; N],
    ) -> Option<u32> {
      let base = log_trim(base);
      if matches!(base, [10]) {
        checked_ilog10(value)
      } else {
        checked_log_other(value, base)
      }
    }

    pub(crate) fn checked_ilog_at<const N: usize>(
      value: &[Limb; N],
      base: &[Limb; N],
      place: Work,
    ) -> Option<u32> {
      let base = log_trim(base);
      if matches!(base, [10]) {
        checked_ilog10_at(value, place)
      } else {
        checked_log_other_at(value, base, place)
      }
    }

    /// `(lhs + rhs) / 2` rounded down, which cannot overflow.
    pub(crate) const fn midpoint<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      midpoint_into(&mut out, lhs, rhs, false);
      out
    }

    /// `|lhs - rhs|`.
    pub(crate) const fn abs_diff<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      abs_diff_into(&mut out, lhs, rhs, false);
      out
    }

    /// A 2-by-2 cofactor matrix of `simulate`, with positive entries up to `u64::MAX`, and the
    /// number of Euclidean quotient steps that produced it.
    #[derive(Clone, Copy)]
    struct Cofactors {
      u1: u64,
      v1: u64,
      u2: u64,
      v2: u64,
      steps: u32,
    }

    /// `x * c + carry` as `(low, high)` where `low` is a limb and `high` fits in `u64`: at most
    /// `(2^B - 1) * (2^64 - 1) + (2^64 - 1) = 2^B * (2^64 - 1) < 2^B * 2^64`.
    #[inline]
    const fn mul_cofactor(x: Limb, c: u64, carry: u64) -> (Limb, u64) {
      if Limb::BITS <= 64 {
        let wide = x as u128 * c as u128 + carry as u128;
        // Shifting a `u128` by 128 bits in the `u128` limb module would fail the compiler's
        // constant shift check, even though that module takes the `else` branch below.
        let high = match wide.checked_shr(Limb::BITS) {
          Some(high) => high as u64,
          None => 0,
        };
        (wide as Limb, high)
      } else {
        let (low, high) = $carrying_mul_add(x, c as Limb, carry as Limb, 0);
        (low, high as u64)
      }
    }

    /// Greatest common divisor of `a` and `b` using Stein's binary algorithm in `u64`.
    #[inline]
    const fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
      if a == 0 {
        return b;
      }
      if b == 0 {
        return a;
      }
      let (za, zb) = (a.trailing_zeros(), b.trailing_zeros());
      let shift = if za < zb { za } else { zb };
      a >>= za;
      b >>= zb;
      while a != b {
        let (min, diff) = if a < b { (a, b - a) } else { (b, a - b) };
        a = diff >> diff.trailing_zeros();
        b = min;
      }
      a << shift
    }

    /// Greatest common divisor of `a` and `b` in `u128`, by Stein's binary algorithm.
    const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
      if (a | b) <= u64::MAX as u128 {
        return gcd_u64(a as u64, b as u64) as u128;
      }
      if a == 0 {
        return b;
      }
      if b == 0 {
        return a;
      }
      let (za, zb) = (a.trailing_zeros(), b.trailing_zeros());
      let shift = if za < zb { za } else { zb };
      a >>= za;
      b >>= zb;
      if (a | b) <= u64::MAX as u128 {
        return (gcd_u64(a as u64, b as u64) as u128) << shift;
      }
      while a != b {
        if a < b {
          (a, b) = (b, a);
        }
        a -= b;
        a >>= a.trailing_zeros();
      }
      a << shift
    }

    /// Places `value` (`< 2^(B * N)`) into `N` limbs using its low and high 64-bit words.
    #[inline]
    const fn from_u128<const N: usize>(value: u128) -> [Limb; N] {
      let mut out = [0; N];
      set_word(&mut out, 0, value as u64);
      set_word(&mut out, 1, (value >> 64) as u64);
      out
    }

    /// Reads a slice whose bit width is at most 128 bits into a `u128`.
    #[inline]
    const fn slice_to_u128(limbs: &[Limb]) -> u128 {
      debug_assert!(
        (Limb::BITS as usize).saturating_mul(limbs.len()) <= 128,
        "slice exceeds 128 bits"
      );
      let mut value: u128 = 0;
      let mut i = 0;
      while i < limbs.len() {
        value |= (limbs[i] as u128) << (Limb::BITS * i as u32);
        i += 1;
      }
      value
    }

    /// The number of significant limbs of `limbs`: the index above its highest nonzero limb.
    #[inline]
    pub(crate) const fn slice_significant(limbs: &[Limb]) -> usize {
      let mut n = limbs.len();
      while n > 0 && limbs[n - 1] == 0 {
        n -= 1;
      }
      n
    }

    /// Returns `true` if the value of the trimmed `limbs` is one.
    #[inline]
    const fn slice_is_one(limbs: &[Limb]) -> bool {
      limbs.len() == 1 && limbs[0] == 1
    }

    /// The number of bits of the value in `limbs`, zero for zero. Counted in `u32`, as a 16-bit
    /// `usize` does not hold the bits of the widest storages.
    const fn slice_bits(limbs: &[Limb]) -> u32 {
      let n = slice_significant(limbs);
      if n == 0 {
        0
      } else {
        (n as u32 - 1) * Limb::BITS + (Limb::BITS - limbs[n - 1].leading_zeros())
      }
    }

    /// The number of zero limbs at the low end of `limbs`, all of them for zero.
    const fn zero_limbs(limbs: &[Limb]) -> usize {
      let mut n = 0;
      while n < limbs.len() && limbs[n] == 0 {
        n += 1;
      }
      n
    }

    /// The number of trailing zeros of the value in `limbs`, which is not zero, in `u32` as
    /// `slice_bits` counts.
    const fn slice_trailing_zeros(limbs: &[Limb]) -> u32 {
      let zeros = zero_limbs(limbs);
      zeros as u32 * Limb::BITS + limbs[zeros].trailing_zeros()
    }

    /// The low zero limbs that `lhs` and `rhs`, which are not zero, have in common. The greatest
    /// common divisor has them too, and the Bézout coefficients are those of the operands without
    /// them. So `extended_gcd` computes on the limbs from there up, in working space for those
    /// limbs, and writes the divisor above the common ones.
    const fn common_zero_limbs(lhs: &[Limb], rhs: &[Limb]) -> usize {
      smaller(zero_limbs(lhs), zero_limbs(rhs))
    }

    /// The low zero limbs that `gcd` and `checked_lcm_bits` leave out of `lhs` and of `rhs`, which
    /// are not zero: each operand's own, as a power of two in one of them alone divides neither the
    /// other nor their greatest common divisor. The operand with more of them keeps one, so that
    /// the divisor's trailing zeros, fewer than `B`, stay those of the other. For `za` and `zb` the
    /// counts and `a` and `b` the operands without them, the greatest common divisor is
    /// `2^(B * min(za, zb)) * gcd(a, b)` and the least common multiple
    /// `2^(B * max(za, zb)) * lcm(a, b)`.
    const fn own_zero_limbs(lhs: &[Limb], rhs: &[Limb]) -> (usize, usize) {
      let (za, zb) = (zero_limbs(lhs), zero_limbs(rhs));
      (za - (za > zb) as usize, zb - (zb > za) as usize)
    }

    /// Compares two trimmed slices (`ap` and `bp` with nonzero top limbs when non-empty).
    const fn cmp_slices(ap: &[Limb], bp: &[Limb]) -> Ordering {
      cmp_mag(MagSlice::<false>::plain(ap), MagSlice::plain(bp))
    }

    /// The 128 bits of `limbs` starting at bit `offset`, padded with zeros above `limbs`.
    const fn window(limbs: &[Limb], offset: u32) -> u128 {
      let whole = offset / Limb::BITS;
      if whole as u64 >= limbs.len() as u64 {
        return 0;
      }
      let mut idx = whole as usize;
      let bits = offset % Limb::BITS;
      let mut acc: u128 = 0;
      let mut filled: u32 = 0;
      if bits > 0 {
        acc = (limbs[idx] >> bits) as u128;
        filled = Limb::BITS - bits;
        idx += 1;
      }
      while filled < 128 && idx < limbs.len() {
        acc |= (limbs[idx] as u128) << filled;
        filled += Limb::BITS;
        idx += 1;
      }
      acc
    }

    /// Simulates Euclidean steps on the 128-bit prefixes `a1` and `a2` (Lehmer's reduction with
    /// Collins' single-test stopping condition when `!exact`, or exact steps on values up to 128
    /// bits when `exact`), keeping cofactors within `u64`.
    const fn simulate(mut a1: u128, mut a2: u128, exact: bool) -> Cofactors {
      let (mut u1, mut u2): (u64, u64) = (1, 0);
      let (mut v1, mut v2): (u64, u64) = (0, 1);
      let mut steps: u32 = 0;
      while a2 != 0 {
        let (q, r) = if a1 < a2 {
          (0, a1)
        } else {
          let d1 = a1 - a2;
          if d1 < a2 {
            (1, d1)
          } else {
            let d2 = d1 - a2;
            if d2 < a2 {
              (2, d2)
            } else {
              let d3 = d2 - a2;
              if d3 < a2 {
                (3, d3)
              } else {
                (a1 / a2, a1 % a2)
              }
            }
          }
        };
        if q > u64::MAX as u128 {
          break;
        }
        // `u1 + q * u2 <= (2^64 - 1) + (2^64 - 1)^2 = 2^128 - 2^64 < 2^128`.
        let nu = u1 as u128 + q * u2 as u128;
        let nv = v1 as u128 + q * v2 as u128;
        if nu > u64::MAX as u128 || nv > u64::MAX as u128 {
          break;
        }
        if !exact && (r < nv || a2 - r < v2 as u128 + nv) {
          break;
        }
        a1 = a2;
        a2 = r;
        u1 = u2;
        u2 = nu as u64;
        v1 = v2;
        v2 = nv as u64;
        steps += 1;
      }
      Cofactors { u1, v1, u2, v2, steps }
    }

    /// `lhs - rhs - borrow` in a limb, and whether it borrowed.
    #[inline]
    const fn sub_with_borrow(lhs: Limb, rhs: Limb, borrow: bool) -> (Limb, bool) {
      let (partial, first) = lhs.overflowing_sub(rhs);
      let (diff, second) = partial.overflowing_sub(borrow as Limb);
      (diff, first || second)
    }

    /// Applies the cofactor matrix `m` (of even step count if `even`) in place to `a` and `b` of
    /// equal length: `(u1 * a - v1 * b, v2 * b - u2 * a)` when `even`, and the negated signs when
    /// odd.
    const fn apply_matrix(a: &mut [Limb], b: &mut [Limb], m: Cofactors, even: bool) {
      debug_assert!(a.len() == b.len(), "matrix operands differ in length");
      let (mut ca1, mut cb1, mut ca2, mut cb2): (u64, u64, u64, u64) = (0, 0, 0, 0);
      let (mut ba, mut bb) = (false, false);
      let mut i = 0;
      while i < a.len() {
        let (ai, bi) = (a[i], b[i]);
        let (ua1, next_ca1) = mul_cofactor(ai, m.u1, ca1);
        let (vb1, next_cb1) = mul_cofactor(bi, m.v1, cb1);
        let (ua2, next_ca2) = mul_cofactor(ai, m.u2, ca2);
        let (vb2, next_cb2) = mul_cofactor(bi, m.v2, cb2);
        ca1 = next_ca1;
        cb1 = next_cb1;
        ca2 = next_ca2;
        cb2 = next_cb2;
        if even {
          (a[i], ba) = sub_with_borrow(ua1, vb1, ba);
          (b[i], bb) = sub_with_borrow(vb2, ua2, bb);
        } else {
          (a[i], ba) = sub_with_borrow(vb1, ua1, ba);
          (b[i], bb) = sub_with_borrow(ua2, vb2, bb);
        }
        i += 1;
      }
      debug_assert!(
        if even {
          ca1 == cb1 + ba as u64 && cb2 == ca2 + bb as u64
        } else {
          cb1 == ca1 + ba as u64 && ca2 == cb2 + bb as u64
        },
        "Lehmer matrix combination borrowed"
      );
    }

    /// Replaces the values of `a[..an]` and `b[..bn]`, trimmed, with the two remainders that the
    /// `m.steps` steps of `m`, one at least, leave, and returns their lengths. They are consecutive
    /// remainders of the two values, the second below the first: `simulate` stops before a step
    /// that the limbs below its windows could change. Requires `an` limbs of `b`.
    const fn apply_batch(
      a: &mut [Limb],
      b: &mut [Limb],
      (an, bn): (usize, usize),
      m: Cofactors,
    ) -> (usize, usize) {
      let mut i = bn;
      while i < an {
        b[i] = 0;
        i += 1;
      }
      apply_matrix(
        a.split_at_mut(an).0,
        b.split_at_mut(an).0,
        m,
        m.steps & 1 == 0,
      );
      let (an, bn) = (
        slice_significant(a.split_at(an).0),
        slice_significant(b.split_at(an).0),
      );
      debug_assert!(
        matches!(
          cmp_slices(a.split_at(an).0, b.split_at(bn).0),
          Ordering::Greater
        ),
        "a batch left its remainders out of order"
      );
      (an, bn)
    }

    /// Divides `value` in place by a nonzero single limb `divisor`, leaving the quotient in
    /// `value` and returning the remainder.
    const fn div_rem_limb_in_place(value: &mut [Limb], divisor: Limb) -> Limb {
      debug_assert!(divisor != 0, "attempt to divide by zero");
      let len = value.len();
      if len < RECIPROCAL_LIMBS {
        let mut remainder: Limb = 0;
        let mut i = len;
        if i > 0 {
          i -= 1;
          let top = value[i];
          value[i] = top / divisor;
          remainder = top % divisor;
        }
        while i > 0 {
          i -= 1;
          (value[i], remainder) = $div_rem_wide(remainder, value[i], divisor);
        }
        return remainder;
      }
      let shift = divisor.leading_zeros();
      let d = divisor << shift;
      let v = $reciprocal(d);
      div_rem_by_in_place(value, d, shift, v)
    }

    /// Divides a nonempty prefix by a precomputed normalized divisor.
    const fn div_rem_by_in_place(value: &mut [Limb], d: Limb, shift: u32, v: Limb) -> Limb {
      let len = value.len();
      let mut remainder = if shift == 0 {
        0
      } else {
        value[len - 1] >> (Limb::BITS - shift)
      };
      let mut i = len;
      while i > 0 {
        i -= 1;
        let mut limb = value[i] << shift;
        if shift > 0 && i > 0 {
          limb |= value[i - 1] >> (Limb::BITS - shift);
        }
        if remainder == 0 {
          let once = limb >= d;
          value[i] = once as Limb;
          remainder = if once { limb - d } else { limb };
        } else {
          (value[i], remainder) = div_2by1(remainder, limb, d, v);
        }
      }
      remainder >> shift
    }

    /// The thresholds at which a kernel of the gcd family whose scratch at `t` is `need` limbs runs
    /// in `room` limbs: `t` where they hold that scratch, and otherwise `PLAIN`, whose forms take
    /// none. The family's needs are closed forms in its operands' lengths, while a kernel's scratch
    /// depends on lengths that only the steps reach and is not monotone in them: the needs hold
    /// every kernel at `THRESHOLDS`, and at lower thresholds a kernel that would pass them takes
    /// its schoolbook form.
    const fn fitting(need: usize, room: usize, t: Thresholds) -> Thresholds {
      if need <= room { t } else { PLAIN }
    }

    /// Shifts the dividend `a[..an]` left by the `shift` bits that normalize its divisor to `dp`,
    /// with `v` the reciprocal of the top two limbs of `dp`, and returns the count of the limbs
    /// that are left to divide and the quotient limb above theirs. The bits that leave the top limb
    /// take the one above it. Where `a` has none, the window that they top, below `2^shift` and so
    /// below the top limb of `dp`, is divided here.
    const fn shift_dividend(
      a: &mut [Limb],
      an: usize,
      shift: u32,
      dp: &[Limb],
      v: Limb,
    ) -> (usize, Limb) {
      let top = if shift == 0 {
        0
      } else {
        shl_assign(a.split_at_mut(an).0, shift)
      };
      if top == 0 {
        (an, 0)
      } else if an < a.len() {
        a[an] = top;
        (an + 1, 0)
      } else {
        (an, divide_top_window(a, top, dp, v))
      }
    }

    /// Replaces `(a[..an], b[..bn])` (`A >= B > 0`) with `(B, A % B)` in place, returning the new
    /// `(an, bn)`. Requires `a.len() >= an`, `b.len() >= bn`, and `scratch` to hold the divisor's
    /// normalized copy, `bn` limbs where `bn >= 2`. The division by halves runs where the rest of
    /// `scratch` holds its quotient and its scratch, and schoolbook division otherwise.
    const fn rem_step_in_place(
      a: &mut [Limb],
      an: usize,
      b: &mut [Limb],
      bn: usize,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> (usize, usize) {
      debug_assert!(an >= bn && bn >= 1, "invalid division step lengths");
      if bn == 1 {
        let d = b[0];
        let rem = div_rem_limb_in_place(a.split_at_mut(an).0, d);
        a[0] = d;
        b[0] = rem;
        return (1, (rem != 0) as usize);
      }
      if an == bn {
        let (az, bz) = (a[an - 1].leading_zeros(), b[bn - 1].leading_zeros());
        if bz < az + Limb::BITS / 2 {
          if az == bz {
            let borrow = sub_assign(a.split_at_mut(bn).0, b.split_at(bn).0);
            debug_assert!(!borrow, "same-bit-length remainder borrowed");
          } else {
            let est = top_bits(a[an - 1], a[an - 2], az) / top_bits(b[bn - 1], b[bn - 2], az);
            if submul_limb(a.split_at_mut(bn).0, 0, b, bn, est) != 0 {
              // The estimate is one too large: add the divisor back, as only the remainder is kept.
              let carry = add_back(a.split_at_mut(bn).0, 0, b.split_at(bn).0);
              debug_assert!(carry, "the add-back cancels the borrow");
            }
          }
          let mut i = 0;
          while i < bn {
            (a[i], b[i]) = (b[i], a[i]);
            i += 1;
          }
          return (bn, slice_significant(b.split_at(bn).0));
        }
      }
      let shift = b[bn - 1].leading_zeros();
      let (dp, rest) = scratch.split_at_mut(bn);
      let lost = shift_left_into(dp, b, bn, shift);
      debug_assert!(lost == 0, "normalization dropped divisor bits");
      let v = reciprocal_pair(dp[bn - 1], dp[bn - 2]);
      let (nn, _) = shift_dividend(a, an, shift, dp, v);
      let qn = nn - bn;
      if bn >= t.division_halves
        && an >= bn + t.division_halves
        && qn.saturating_add(divide_by_halves_need(nn, bn, t)) <= rest.len()
      {
        let (qp, div_scratch) = rest.split_at_mut(qn);
        let _ = divide_by_halves(qp, a.split_at_mut(nn).0, dp, v, div_scratch, t);
      } else {
        let _ = divide_schoolbook(a.split_at_mut(nn).0, dp, v);
      }
      let mut i = 0;
      while i < bn {
        let mut rem_limb = a[i] >> shift;
        if shift > 0 && i + 1 < bn {
          rem_limb |= a[i + 1] << (Limb::BITS - shift);
        }
        a[i] = b[i];
        b[i] = rem_limb;
        i += 1;
      }
      (bn, slice_significant(b.split_at(bn).0))
    }

    /// Unit-determinant `2x2` cofactor matrix `[[m00, m01], [m10, m11]]`
    /// (`m00 * m11 - m01 * m10 == 1`) backed by four equal-length mutable working slices, with `n`
    /// (`1 <= n <= cap`) bounding the significant limb count of all four entries and every limb
    /// from `n` to `cap` kept zero.
    struct Matrix<'a> {
      m00: &'a mut [Limb],
      m01: &'a mut [Limb],
      m10: &'a mut [Limb],
      m11: &'a mut [Limb],
      n: usize,
    }

    /// Capacity per matrix entry for a half-GCD call on `n`-limb slices.
    #[inline]
    const fn hgcd_matrix_cap(n: usize) -> usize {
      n.div_ceil(2).saturating_add(1)
    }

    /// Total working limbs (`4 * cap`) occupied by a `Matrix` for `n`-limb slices.
    #[inline]
    const fn hgcd_matrix_limbs(n: usize) -> usize {
      hgcd_matrix_cap(n).saturating_mul(4)
    }

    /// Splits `4 * hgcd_matrix_cap(m_len)` limbs from `work`, initializes them to the `2x2`
    /// identity matrix `[[1, 0], [0, 1]]` with `n = 1`, and returns `(matrix, remaining_work)`.
    const fn init_hgcd_matrix(work: &mut [Limb], m_len: usize) -> (Matrix<'_>, &mut [Limb]) {
      let cap = hgcd_matrix_cap(m_len);
      let (mat_buf, rest) = work.split_at_mut(cap * 4);
      let (m00, after00) = mat_buf.split_at_mut(cap);
      let (m01, after01) = after00.split_at_mut(cap);
      let (m10, m11) = after01.split_at_mut(cap);
      m00[0] = 1;
      m01[0] = 0;
      m10[0] = 0;
      m11[0] = 1;
      let mut i = 1;
      while i < cap {
        m00[i] = 0;
        m01[i] = 0;
        m10[i] = 0;
        m11[i] = 0;
        i += 1;
      }
      (
        Matrix {
          m00,
          m01,
          m10,
          m11,
          n: 1,
        },
        rest,
      )
    }

    /// Right-multiplies one matrix row `(row0, row1)` of significant bound `mn` in place by the
    /// `u64` cofactor matrix `[[s00, s01], [s10, s11]]`, draining multi-limb `u64` carries across
    /// narrow limb types and returning the updated significant bound.
    const fn matrix_mul_scalar_row(
      row0: &mut [Limb],
      row1: &mut [Limb],
      mn: usize,
      s: (u64, u64, u64, u64),
    ) -> usize {
      let (s00, s01, s10, s11) = s;
      let (mut c0, mut d0, mut c1, mut d1): (u64, u64, u64, u64) = (0, 0, 0, 0);
      let (mut carry0, mut carry1) = (false, false);
      let mut i = 0;
      while i < mn || c0 != 0 || d0 != 0 || carry0 || c1 != 0 || d1 != 0 || carry1 {
        let x0 = if i < mn { row0[i] } else { 0 };
        let x1 = if i < mn { row1[i] } else { 0 };
        let (p0, next_c0) = mul_cofactor(x0, s00, c0);
        let (q0, next_d0) = mul_cofactor(x1, s10, d0);
        let (p1, next_c1) = mul_cofactor(x0, s01, c1);
        let (q1, next_d1) = mul_cofactor(x1, s11, d1);
        c0 = next_c0;
        d0 = next_d0;
        c1 = next_c1;
        d1 = next_d1;
        let (part0, f0) = p0.overflowing_add(q0);
        let (sum0, g0) = part0.overflowing_add(carry0 as Limb);
        row0[i] = sum0;
        carry0 = f0 || g0;
        let (part1, f1) = p1.overflowing_add(q1);
        let (sum1, g1) = part1.overflowing_add(carry1 as Limb);
        row1[i] = sum1;
        carry1 = f1 || g1;
        i += 1;
      }
      i
    }

    impl Matrix<'_> {
      /// Right-multiplies `self` in place by the `u64` matrix `[[s00, s01], [s10, s11]]` and trims
      /// `self.n` down to at least `1`.
      const fn mul_scalar(&mut self, s00: u64, s01: u64, s10: u64, s11: u64) {
        let mn = self.n;
        let s = (s00, s01, s10, s11);
        let r0 = matrix_mul_scalar_row(self.m00, self.m01, mn, s);
        let r1 = matrix_mul_scalar_row(self.m10, self.m11, mn, s);
        let mut new_n = larger(mn, larger(r0, r1));
        while new_n > 1
          && self.m00[new_n - 1] == 0
          && self.m01[new_n - 1] == 0
          && self.m10[new_n - 1] == 0
          && self.m11[new_n - 1] == 0
        {
          new_n -= 1;
        }
        self.n = new_n;
      }
    }

    /// Simulates half-GCD quotient steps on the 128-bit prefixes `a1 >= a2` with threshold
    /// `margin` (`>= 1`), stopping before any remainder could drop below the `s`-limb boundary.
    const fn simulate_hgcd(mut a1: u128, mut a2: u128, margin: u128) -> Cofactors {
      let (mut u1, mut u2): (u64, u64) = (1, 0);
      let (mut v1, mut v2): (u64, u64) = (0, 1);
      let mut steps: u32 = 0;
      while a2 != 0 {
        let (q, r) = if a1 < a2 {
          (0, a1)
        } else {
          let d1 = a1 - a2;
          if d1 < a2 {
            (1, d1)
          } else {
            let d2 = d1 - a2;
            if d2 < a2 {
              (2, d2)
            } else {
              let d3 = d2 - a2;
              if d3 < a2 {
                (3, d3)
              } else {
                (a1 / a2, a1 % a2)
              }
            }
          }
        };
        if q > u64::MAX as u128 {
          break;
        }
        let nu = u1 as u128 + q * u2 as u128;
        let nv = v1 as u128 + q * v2 as u128;
        if nu > u64::MAX as u128 || nv > u64::MAX as u128 {
          break;
        }
        if r < nv || r - nv < margin || a2 - r < v2 as u128 + nv {
          break;
        }
        a1 = a2;
        a2 = r;
        u1 = u2;
        u2 = nu as u64;
        v1 = v2;
        v2 = nv as u64;
        steps += 1;
      }
      Cofactors {
        u1,
        v1,
        u2,
        v2,
        steps,
      }
    }

    /// Applies positive-determinant slot-preserving half-GCD cofactors `(fa0, fb0, fa1, fb1)` in
    /// place to `ap` and `bp` of equal length:
    /// `(ap, bp) <- (fa0 * ap - fb0 * bp, fb1 * bp - fa1 * ap)`.
    const fn apply_hgcd_cofactors(
      ap: &mut [Limb],
      bp: &mut [Limb],
      factors: (u64, u64, u64, u64),
    ) {
      debug_assert!(ap.len() == bp.len(), "hgcd cofactor slices differ in length");
      let (fa0, fb0, fa1, fb1) = factors;
      let (mut ca0, mut cb0, mut ca1, mut cb1): (u64, u64, u64, u64) = (0, 0, 0, 0);
      let (mut ba, mut bb) = (false, false);
      let mut i = 0;
      while i < ap.len() {
        let (ai, bi) = (ap[i], bp[i]);
        let (pa0, next_ca0) = mul_cofactor(ai, fa0, ca0);
        let (pb0, next_cb0) = mul_cofactor(bi, fb0, cb0);
        let (pa1, next_ca1) = mul_cofactor(ai, fa1, ca1);
        let (pb1, next_cb1) = mul_cofactor(bi, fb1, cb1);
        ca0 = next_ca0;
        cb0 = next_cb0;
        ca1 = next_ca1;
        cb1 = next_cb1;
        (ap[i], ba) = sub_with_borrow(pa0, pb0, ba);
        (bp[i], bb) = sub_with_borrow(pb1, pa1, bb);
        i += 1;
      }
      debug_assert!(
        ca0 == cb0 + ba as u64 && cb1 == ca1 + bb as u64,
        "half-GCD cofactor combination borrowed"
      );
    }

    /// Adds `src[..mn] * q_slice` into `dst` (whose limbs above `mn` are zero) using `work` for the
    /// product and multiplication scratch, returning the new significant limb count of `dst`.
    const fn hgcd_subdiv_col_add(
      dst: &mut [Limb],
      src: &[Limb],
      mn: usize,
      q_slice: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let src_len = slice_significant(src.split_at(mn).0);
      if src_len == 0 {
        return slice_significant(dst.split_at(mn).0);
      }
      let plen = src_len + q_slice.len();
      let (prod, mul_ws) = work.split_at_mut(plen);
      multiply(prod, src.split_at(src_len).0, q_slice, mul_ws, t);
      let plen_sig = slice_significant(prod);
      let top = larger(mn, plen_sig);
      let carry = add_assign(dst.split_at_mut(top).0, prod.split_at(plen_sig).0);
      if carry {
        dst[top] = 1;
        top + 1
      } else {
        slice_significant(dst.split_at(top).0)
      }
    }

    /// Backed-off multi-limb division step for half-GCD when 128-bit simulation takes zero steps:
    /// divides the larger of `(ap, bp)` by the smaller inside `work` (backing off by one quotient
    /// unit when the remainder would have at most `s` limbs, and returning `0` without modifying
    /// `ap`, `bp`, or `mat` when `ap == bp` or the backed-off quotient is zero).
    const fn hgcd_subdiv_step(
      ap: &mut [Limb],
      bp: &mut [Limb],
      s: usize,
      mat: &mut Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let an = slice_significant(ap);
      let bn = slice_significant(bp);
      let (big, ln, small, sn, reduce_first) =
        match cmp_slices(ap.split_at(an).0, bp.split_at(bn).0) {
          Ordering::Equal => return 0,
          Ordering::Greater => (ap, an, bp, bn, true),
          Ordering::Less => (bp, bn, ap, an, false),
        };
      debug_assert!(sn > s && sn >= 2, "invalid half-GCD division step divisor");
      let qn_max = ln - sn + 1;
      let (qp, after_qp) = work.split_at_mut(qn_max);
      let mut qn;
      let mut rn;
      {
        let (np, after_np) = after_qp.split_at_mut(ln + 1);
        let (dp, div_scratch) = after_np.split_at_mut(sn);
        let shift = small[sn - 1].leading_zeros();
        let lost = shift_left_into(dp, small, sn, shift);
        debug_assert!(lost == 0, "normalization dropped divisor bits");
        let top = shift_left_into(np, big, ln, shift);
        np[ln] = top;
        let nn_div = if top != 0 { ln + 1 } else { ln };
        let q_low = nn_div - sn;
        let v = reciprocal_pair(dp[sn - 1], dp[sn - 2]);
        let high = if sn >= t.division_halves && ln >= sn + t.division_halves {
          divide_by_halves(
            qp.split_at_mut(q_low).0,
            np.split_at_mut(nn_div).0,
            dp,
            v,
            div_scratch,
            t,
          )
        } else {
          let h = divide_schoolbook(np.split_at_mut(nn_div).0, dp, v);
          let mut j = 0;
          while j < q_low {
            qp[j] = np[sn + j];
            j += 1;
          }
          h
        };
        if q_low < qn_max {
          qp[q_low] = high;
        } else {
          debug_assert!(high == 0, "shifted dividend produced extra quotient limb");
        }
        let mut i = 0;
        while i < sn {
          let mut rem_limb = np[i] >> shift;
          if shift > 0 && i + 1 < sn {
            rem_limb |= np[i + 1] << (Limb::BITS - shift);
          }
          np[i] = rem_limb;
          i += 1;
        }
        qn = slice_significant(qp);
        rn = slice_significant(np.split_at(sn).0);
        if rn <= s {
          if qn == 1 && qp[0] == 1 {
            return 0;
          }
          let borrow = decrement(qp.split_at_mut(qn).0);
          debug_assert!(!borrow, "quotient above one borrowed on decrement");
          qn = slice_significant(qp.split_at(qn).0);
          let mut k = 0;
          while k < sn {
            big[k] = np[k];
            k += 1;
          }
          while k < ln {
            big[k] = 0;
            k += 1;
          }
          let carry = add_assign(big.split_at_mut(sn).0, small.split_at(sn).0);
          if carry {
            debug_assert!(sn < ln, "backed-off remainder overflowed dividend length");
            big[sn] = 1;
          }
          rn = slice_significant(big.split_at(ln).0);
        } else {
          let mut k = 0;
          while k < sn {
            big[k] = np[k];
            k += 1;
          }
          while k < ln {
            big[k] = 0;
            k += 1;
          }
        }
      }
      let q_slice = qp.split_at(qn).0;
      let mn = mat.n;
      let (n0, n1) = if reduce_first {
        let a_len = hgcd_subdiv_col_add(mat.m01, mat.m00, mn, q_slice, after_qp, t);
        let b_len = hgcd_subdiv_col_add(mat.m11, mat.m10, mn, q_slice, after_qp, t);
        (a_len, b_len)
      } else {
        let a_len = hgcd_subdiv_col_add(mat.m00, mat.m01, mn, q_slice, after_qp, t);
        let b_len = hgcd_subdiv_col_add(mat.m10, mat.m11, mn, q_slice, after_qp, t);
        (a_len, b_len)
      };
      mat.n = larger(1, larger(n0, n1));
      larger(rn, sn)
    }

    /// Single half-GCD reduction step on `(ap[..nn], bp[..nn])` stopping above `s` limbs: tries a
    /// 128-bit prefix simulation first and falls back to `hgcd_subdiv_step` on wide quotients,
    /// returning the new upper bound on significant limbs (`0` when no step leaves both `> s`).
    const fn hgcd_step(
      nn: usize,
      ap: &mut [Limb],
      bp: &mut [Limb],
      s: usize,
      mat: &mut Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let an = slice_significant(ap.split_at(nn).0);
      let bn = slice_significant(bp.split_at(nn).0);
      if an <= s || bn <= s {
        return 0;
      }
      let cur_n = larger(an, bn);
      let top_a = Limb::BITS * (an as u32 - 1) + (Limb::BITS - 1 - ap[an - 1].leading_zeros());
      let top_b = Limb::BITS * (bn as u32 - 1) + (Limb::BITS - 1 - bp[bn - 1].leading_zeros());
      let top = if top_a >= top_b { top_a } else { top_b };
      let k = if top < 128 { 0 } else { top - 127 };
      let w_a = window(ap.split_at(an).0, k);
      let w_b = window(bp.split_at(bn).0, k);
      let bs = (Limb::BITS as u64) * (s as u64);
      let margin = if bs <= k as u64 {
        1u128
      } else {
        1u128 << (bs - k as u64) as u32
      };
      let swapped = matches!(cmp_slices(ap.split_at(an).0, bp.split_at(bn).0), Ordering::Less);
      let (a1, a2) = if swapped { (w_b, w_a) } else { (w_a, w_b) };
      let c = simulate_hgcd(a1, a2, margin);
      if c.steps > 0 {
        let mut i = an;
        while i < cur_n {
          ap[i] = 0;
          i += 1;
        }
        let mut j = bn;
        while j < cur_n {
          bp[j] = 0;
          j += 1;
        }
        let even = c.steps & 1 == 0;
        let factors = match (swapped, even) {
          (false, true) => (c.u1, c.v1, c.u2, c.v2),
          (false, false) => (c.u2, c.v2, c.u1, c.v1),
          (true, true) => (c.v2, c.u2, c.v1, c.u1),
          (true, false) => (c.v1, c.u1, c.v2, c.u2),
        };
        apply_hgcd_cofactors(
          ap.split_at_mut(cur_n).0,
          bp.split_at_mut(cur_n).0,
          factors,
        );
        mat.mul_scalar(factors.3, factors.1, factors.2, factors.0);
        let new_an = slice_significant(ap.split_at(cur_n).0);
        let new_bn = slice_significant(bp.split_at(cur_n).0);
        debug_assert!(new_an > s && new_bn > s, "half-GCD simulation breached s");
        return larger(new_an, new_bn);
      }
      hgcd_subdiv_step(
        ap.split_at_mut(cur_n).0,
        bp.split_at_mut(cur_n).0,
        s,
        mat,
        work,
        t,
      )
    }

    /// Adds `low * m_entry` into `target[..cur_len]` (zeroing `target` between `cur_len` and the
    /// product length if the product is longer), returning `(new_cur_len, top_carry)`.
    const fn hgcd_add_low_prod(
      target: &mut [Limb],
      mut cur_len: usize,
      low: &[Limb],
      m_entry: &[Limb],
      prod_buf: &mut [Limb],
      mul_ws: &mut [Limb],
      t: Thresholds,
    ) -> (usize, Limb) {
      if low.is_empty() || m_entry.is_empty() {
        return (cur_len, 0);
      }
      let plen = low.len() + m_entry.len();
      let prod = prod_buf.split_at_mut(plen).0;
      multiply(prod, low, m_entry, mul_ws, t);
      if plen > cur_len {
        let mut i = cur_len;
        while i < plen {
          target[i] = 0;
          i += 1;
        }
        cur_len = plen;
      }
      let carry = add_assign(target.split_at_mut(cur_len).0, prod);
      (cur_len, carry as Limb)
    }

    /// Subtracts `low * m_entry` from `(target[..cur_len], top_carry)` and commits any remaining
    /// `top_carry` into `target[cur_len]`, returning the updated length bound.
    const fn hgcd_sub_low_prod(
      target: &mut [Limb],
      mut cur_len: usize,
      mut top_carry: Limb,
      low: &[Limb],
      m_entry: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      if !low.is_empty() && !m_entry.is_empty() {
        let plen = low.len() + m_entry.len();
        let (prod, mul_ws) = work.split_at_mut(plen);
        multiply(prod, low, m_entry, mul_ws, t);
        if plen > cur_len {
          target[cur_len] = top_carry;
          top_carry = 0;
          let mut i = cur_len + 1;
          while i < plen {
            target[i] = 0;
            i += 1;
          }
          cur_len = plen;
        }
        let borrow = sub_assign(target.split_at_mut(cur_len).0, prod);
        debug_assert!(!borrow || top_carry > 0, "hgcd_adjust went negative");
        top_carry -= borrow as Limb;
      }
      if top_carry > 0 {
        target[cur_len] = top_carry;
        cur_len += 1;
      }
      cur_len
    }

    /// Applies `mat^-1 = [[m11, -m01], [-m10, m00]]` to the low `p` limbs of `(ap, bp)` and adds
    /// the already-reduced top parts `(ap[p..p + nn], bp[p..p + nn]) * 2^(B * p)` in place, using
    /// a single saved `p`-limb copy of `ap[..p]` and one `(p + mat.n)`-limb product buffer in
    /// `work`.
    const fn hgcd_adjust(
      mat: &Matrix<'_>,
      nn: usize,
      ap: &mut [Limb],
      bp: &mut [Limb],
      p: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let total_len = ap.len();
      debug_assert!(
        p >= 1 && bp.len() == total_len && p + nn <= total_len,
        "invalid hgcd_adjust lengths"
      );
      let mn = mat.n;
      let prod_cap = p + mn;
      let (a_low_copy, after_copy) = work.split_at_mut(p);
      copy_limbs(a_low_copy, ap.split_at(p).0);
      let an_low = slice_significant(a_low_copy);
      let bn_low = slice_significant(bp.split_at(p).0);

      let mut i = 0;
      while i < p {
        ap[i] = 0;
        i += 1;
      }
      let m00_n = slice_significant(mat.m00.split_at(mn).0);
      let m01_n = slice_significant(mat.m01.split_at(mn).0);
      let m10_n = slice_significant(mat.m10.split_at(mn).0);
      let m11_n = slice_significant(mat.m11.split_at(mn).0);

      let (a_len1, top_a) = {
        let (prod_buf, mul_ws) = after_copy.split_at_mut(prod_cap);
        hgcd_add_low_prod(
          ap,
          p + nn,
          a_low_copy.split_at(an_low).0,
          mat.m11.split_at(m11_n).0,
          prod_buf,
          mul_ws,
          t,
        )
      };
      let a_cur_len = hgcd_sub_low_prod(
        ap,
        a_len1,
        top_a,
        bp.split_at(bn_low).0,
        mat.m01.split_at(m01_n).0,
        after_copy,
        t,
      );
      let mut k = a_cur_len;
      while k < total_len {
        ap[k] = 0;
        k += 1;
      }

      // Compute `m00 * b_low` into `after_copy` before clearing `bp[..p]`.
      let (mut b_cur_len, mut top_b) = (p + nn, 0);
      if bn_low > 0 && m00_n > 0 {
        let plen = bn_low + m00_n;
        let (prod, mul_ws) = after_copy.split_at_mut(plen);
        multiply(prod, bp.split_at(bn_low).0, mat.m00.split_at(m00_n).0, mul_ws, t);
        let mut j = 0;
        while j < p {
          bp[j] = 0;
          j += 1;
        }
        if plen > b_cur_len {
          let mut z = b_cur_len;
          while z < plen {
            bp[z] = 0;
            z += 1;
          }
          b_cur_len = plen;
        }
        top_b = add_assign(bp.split_at_mut(b_cur_len).0, prod) as Limb;
      } else {
        let mut j = 0;
        while j < p {
          bp[j] = 0;
          j += 1;
        }
      }
      b_cur_len = hgcd_sub_low_prod(
        bp,
        b_cur_len,
        top_b,
        a_low_copy.split_at(an_low).0,
        mat.m10.split_at(m10_n).0,
        after_copy,
        t,
      );
      let mut z = b_cur_len;
      while z < total_len {
        bp[z] = 0;
        z += 1;
      }

      let new_an = slice_significant(ap.split_at(a_cur_len).0);
      let new_bn = slice_significant(bp.split_at(b_cur_len).0);
      larger(new_an, new_bn)
    }

    /// Multiplies one row `(row0, row1)` of significant bound `rn` in place on the right by `m_mat`
    /// using four unsigned multiplications, zeroing limbs above the result up to `row0.len()` and
    /// returning the new significant bound of the row.
    const fn matrix_mul_row_8(
      row0: &mut [Limb],
      row1: &mut [Limb],
      rn: usize,
      m_mat: &Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let mn = m_mat.n;
      let cap = row0.len();
      let plen = rn + mn;
      let (t0, after_t0) = work.split_at_mut(rn);
      let (prod_buf, mul_ws) = after_t0.split_at_mut(plen);
      copy_limbs(t0, row0.split_at(rn).0);
      let r0_n = slice_significant(t0);
      let r1_n = slice_significant(row1.split_at(rn).0);
      let m00_n = slice_significant(m_mat.m00.split_at(mn).0);
      let m01_n = slice_significant(m_mat.m01.split_at(mn).0);
      let m10_n = slice_significant(m_mat.m10.split_at(mn).0);
      let m11_n = slice_significant(m_mat.m11.split_at(mn).0);

      let mut i = 0;
      while i < cap {
        row0[i] = 0;
        i += 1;
      }
      if r0_n > 0 && m00_n > 0 {
        let l0 = r0_n + m00_n;
        let prod = prod_buf.split_at_mut(l0).0;
        multiply(prod, t0.split_at(r0_n).0, m_mat.m00.split_at(m00_n).0, mul_ws, t);
        let sig = slice_significant(prod);
        copy_limbs(row0.split_at_mut(sig).0, prod.split_at(sig).0);
      }
      if r1_n > 0 && m10_n > 0 {
        let l1 = r1_n + m10_n;
        let prod = prod_buf.split_at_mut(l1).0;
        multiply(prod, row1.split_at(r1_n).0, m_mat.m10.split_at(m10_n).0, mul_ws, t);
        let sig = slice_significant(prod);
        let carry = add_assign(row0, prod.split_at(sig).0);
        debug_assert!(!carry, "matrix product row0 overflowed capacity");
      }

      if r1_n > 0 && m11_n > 0 {
        let l1 = r1_n + m11_n;
        let prod = prod_buf.split_at_mut(l1).0;
        multiply(prod, row1.split_at(r1_n).0, m_mat.m11.split_at(m11_n).0, mul_ws, t);
        let sig = slice_significant(prod);
        let mut j = 0;
        while j < cap {
          row1[j] = if j < sig { prod[j] } else { 0 };
          j += 1;
        }
      } else {
        let mut j = 0;
        while j < cap {
          row1[j] = 0;
          j += 1;
        }
      }
      if r0_n > 0 && m01_n > 0 {
        let l0 = r0_n + m01_n;
        let prod = prod_buf.split_at_mut(l0).0;
        multiply(prod, t0.split_at(r0_n).0, m_mat.m01.split_at(m01_n).0, mul_ws, t);
        let sig = slice_significant(prod);
        let carry = add_assign(row1, prod.split_at(sig).0);
        debug_assert!(!carry, "matrix product row1 overflowed capacity");
      }

      larger(slice_significant(row0), slice_significant(row1))
    }

    /// Sign-magnitude sum `(-1)^a_neg * a + (-1)^b_neg * b` into `out`, returning whether the
    /// result is negative (`false` for zero).
    const fn sm_add(
      a: &[Limb],
      a_neg: bool,
      b: &[Limb],
      b_neg: bool,
      out: &mut [Limb],
    ) -> bool {
      let an = slice_significant(a);
      let bn = slice_significant(b);
      if a_neg == b_neg {
        let mut carry = false;
        let mut i = 0;
        while i < out.len() {
          let ai = if i < an { a[i] } else { 0 };
          let bi = if i < bn { b[i] } else { 0 };
          let (part, f0) = ai.overflowing_add(bi);
          let (sum, f1) = part.overflowing_add(carry as Limb);
          out[i] = sum;
          carry = f0 || f1;
          i += 1;
        }
        debug_assert!(!carry, "sm_add overflowed output buffer");
        return if slice_significant(out) > 0 { a_neg } else { false };
      }
      let (big, big_n, small, small_n, neg) = match cmp_slices(a.split_at(an).0, b.split_at(bn).0) {
        Ordering::Equal => {
          let mut i = 0;
          while i < out.len() {
            out[i] = 0;
            i += 1;
          }
          return false;
        }
        Ordering::Greater => (a, an, b, bn, a_neg),
        Ordering::Less => (b, bn, a, an, b_neg),
      };
      let mut borrow = false;
      let mut i = 0;
      while i < out.len() {
        let bi = if i < big_n { big[i] } else { 0 };
        let si = if i < small_n { small[i] } else { 0 };
        (out[i], borrow) = sub_with_borrow(bi, si, borrow);
        i += 1;
      }
      debug_assert!(!borrow, "sm_add subtraction borrowed");
      neg
    }

    /// In-place sign-magnitude update `acc <- (-1)^acc_neg * acc + (-1)^rhs_neg * rhs`, returning
    /// whether the updated accumulator is negative (`false` for zero).
    const fn sm_add_assign(
      acc: &mut [Limb],
      acc_neg: bool,
      rhs: &[Limb],
      rhs_neg: bool,
    ) -> bool {
      let an = slice_significant(acc);
      let bn = slice_significant(rhs);
      if acc_neg == rhs_neg {
        let mut carry = false;
        let mut i = 0;
        while i < acc.len() {
          let ai = if i < an { acc[i] } else { 0 };
          let bi = if i < bn { rhs[i] } else { 0 };
          let (part, f0) = ai.overflowing_add(bi);
          let (sum, f1) = part.overflowing_add(carry as Limb);
          acc[i] = sum;
          carry = f0 || f1;
          i += 1;
        }
        debug_assert!(!carry, "sm_add_assign overflowed accumulator");
        return if slice_significant(acc) > 0 { acc_neg } else { false };
      }
      match cmp_slices(acc.split_at(an).0, rhs.split_at(bn).0) {
        Ordering::Equal => {
          let mut i = 0;
          while i < acc.len() {
            acc[i] = 0;
            i += 1;
          }
          false
        }
        Ordering::Greater => {
          let mut borrow = false;
          let mut i = 0;
          while i < acc.len() {
            let ai = if i < an { acc[i] } else { 0 };
            let bi = if i < bn { rhs[i] } else { 0 };
            (acc[i], borrow) = sub_with_borrow(ai, bi, borrow);
            i += 1;
          }
          debug_assert!(!borrow, "sm_add_assign borrowed");
          acc_neg
        }
        Ordering::Less => {
          let mut borrow = false;
          let mut i = 0;
          while i < acc.len() {
            let ai = if i < an { acc[i] } else { 0 };
            let bi = if i < bn { rhs[i] } else { 0 };
            (acc[i], borrow) = sub_with_borrow(bi, ai, borrow);
            i += 1;
          }
          debug_assert!(!borrow, "sm_add_assign reverse borrowed");
          rhs_neg
        }
      }
    }

    /// Sign-magnitude product `((-1)^a_neg * a) * ((-1)^b_neg * b)` into `out`, zero-extending
    /// above the product and returning whether the result is negative (`false` for zero).
    const fn sm_mul(
      a: &[Limb],
      a_neg: bool,
      b: &[Limb],
      b_neg: bool,
      out: &mut [Limb],
      mul_ws: &mut [Limb],
      t: Thresholds,
    ) -> bool {
      let an = slice_significant(a);
      let bn = slice_significant(b);
      if an == 0 || bn == 0 {
        let mut i = 0;
        while i < out.len() {
          out[i] = 0;
          i += 1;
        }
        return false;
      }
      let plen = an + bn;
      multiply(
        out.split_at_mut(plen).0,
        a.split_at(an).0,
        b.split_at(bn).0,
        mul_ws,
        t,
      );
      let mut i = plen;
      while i < out.len() {
        out[i] = 0;
        i += 1;
      }
      if slice_significant(out) > 0 {
        a_neg != b_neg
      } else {
        false
      }
    }

    /// Multiplies `r_mat <- r_mat * m_mat` in place using Winograd's seven-product Strassen
    /// schedule over sign-magnitude buffers in `work`.
    const fn matrix_mul_strassen(
      r_mat: &mut Matrix<'_>,
      m_mat: &Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let (rn, mn, cap) = (r_mat.n, m_mat.n, r_mat.m00.len());
      let slen = rn + 1;
      let tlen = mn + 1;
      let plen = rn + mn + 2;

      let (s0, rest) = work.split_at_mut(slen);
      let (s1, rest) = rest.split_at_mut(slen);
      let (s2, rest) = rest.split_at_mut(slen);
      let (s3, rest) = rest.split_at_mut(slen);
      let (t0, rest) = rest.split_at_mut(tlen);
      let (t1, rest) = rest.split_at_mut(tlen);
      let (acc1, rest) = rest.split_at_mut(plen);
      let (acc2, rest) = rest.split_at_mut(plen);
      let (acc3, mul_ws) = rest.split_at_mut(plen);

      let s0_neg = sm_add(
        r_mat.m10.split_at(rn).0,
        false,
        r_mat.m11.split_at(rn).0,
        false,
        s0,
      );
      let s1_neg = sm_add(s0, s0_neg, r_mat.m00.split_at(rn).0, true, s1);
      let s2_neg = sm_add(
        r_mat.m00.split_at(rn).0,
        false,
        r_mat.m10.split_at(rn).0,
        true,
        s2,
      );
      let s3_neg = sm_add(r_mat.m01.split_at(rn).0, false, s1, !s1_neg, s3);

      let p0_neg = sm_mul(
        r_mat.m00.split_at(rn).0,
        false,
        m_mat.m00.split_at(mn).0,
        false,
        acc1,
        mul_ws,
        t,
      );
      let p1_neg = sm_mul(
        r_mat.m01.split_at(rn).0,
        false,
        m_mat.m10.split_at(mn).0,
        false,
        acc2,
        mul_ws,
        t,
      );

      let c00_neg = sm_add(acc1, p0_neg, acc2, p1_neg, acc3);
      debug_assert!(!c00_neg, "Strassen C00 went negative");
      let c00_len = slice_significant(acc3);
      let mut i = 0;
      while i < cap {
        r_mat.m00[i] = if i < c00_len { acc3[i] } else { 0 };
        i += 1;
      }

      let t0_neg = sm_add(
        m_mat.m01.split_at(mn).0,
        false,
        m_mat.m00.split_at(mn).0,
        true,
        t0,
      );
      let t1_neg = sm_add(m_mat.m11.split_at(mn).0, false, t0, !t0_neg, t1);

      let p3_neg = sm_mul(s1, s1_neg, t1, t1_neg, acc2, mul_ws, t);
      let u2_neg = sm_add_assign(acc1, p0_neg, acc2, p3_neg);

      let p2_neg = sm_mul(s0, s0_neg, t0, t0_neg, acc2, mul_ws, t);
      copy_limbs(s0.split_at_mut(rn).0, r_mat.m11.split_at(rn).0);
      s0[rn] = 0;

      let t2_neg = sm_add(
        m_mat.m11.split_at(mn).0,
        false,
        m_mat.m01.split_at(mn).0,
        true,
        t0,
      );
      let p4_neg = sm_mul(s2, s2_neg, t0, t2_neg, acc3, mul_ws, t);
      let u3_neg = sm_add_assign(acc3, p4_neg, acc1, u2_neg);

      let u2_p2_neg = sm_add_assign(acc1, u2_neg, acc2, p2_neg);
      let c11_neg = sm_add_assign(acc2, p2_neg, acc3, u3_neg);
      debug_assert!(!c11_neg, "Strassen C11 went negative");
      let c11_len = slice_significant(acc2);
      let mut j = 0;
      while j < cap {
        r_mat.m11[j] = if j < c11_len { acc2[j] } else { 0 };
        j += 1;
      }

      let t3_neg = sm_add(t1, t1_neg, m_mat.m10.split_at(mn).0, true, t0);
      let p6_neg = sm_mul(s0.split_at(rn).0, false, t0, t3_neg, acc2, mul_ws, t);
      let c10_neg = sm_add_assign(acc3, u3_neg, acc2, !p6_neg);
      debug_assert!(!c10_neg, "Strassen C10 went negative");
      let c10_len = slice_significant(acc3);
      let mut k = 0;
      while k < cap {
        r_mat.m10[k] = if k < c10_len { acc3[k] } else { 0 };
        k += 1;
      }

      let p5_neg = sm_mul(s3, s3_neg, m_mat.m11.split_at(mn).0, false, acc2, mul_ws, t);
      let c01_neg = sm_add_assign(acc1, u2_p2_neg, acc2, p5_neg);
      debug_assert!(!c01_neg, "Strassen C01 went negative");
      let c01_len = slice_significant(acc1);
      let mut z = 0;
      while z < cap {
        r_mat.m01[z] = if z < c01_len { acc1[z] } else { 0 };
        z += 1;
      }

      r_mat.n = larger(1, larger(larger(c00_len, c01_len), larger(c10_len, c11_len)));
      debug_assert!(r_mat.n <= cap, "Strassen matrix product overflowed capacity");
    }

    /// Multiplies `r_mat <- r_mat * m_mat` in place using `work`, switching from eight unsigned
    /// multiplications to Strassen's seven-product schedule when both matrix bounds reach
    /// `t.matrix_strassen`.
    const fn matrix_mul(
      r_mat: &mut Matrix<'_>,
      m_mat: &Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      if r_mat.n >= t.matrix_strassen && m_mat.n >= t.matrix_strassen {
        matrix_mul_strassen(r_mat, m_mat, work, t);
        return;
      }
      let rn = r_mat.n;
      let n0 = matrix_mul_row_8(r_mat.m00, r_mat.m01, rn, m_mat, work, t);
      let n1 = matrix_mul_row_8(r_mat.m10, r_mat.m11, rn, m_mat, work, t);
      r_mat.n = larger(1, larger(n0, n1));
    }

    /// Subquadratic half-GCD on equal-length slices `(ap, bp)` of length `n`: reduces `(ap, bp)` in
    /// place until the next quotient step would drop a remainder to `<= s = n / 2 + 1` limbs,
    /// accumulating the unit-determinant transformation `(a_orig; b_orig) = mat * (a'; b')` into
    /// `mat` (initialized to the identity by the caller) and returning the new limb bound `nn > s`
    /// (`0` when no reduction step is possible).
    const fn hgcd(
      ap: &mut [Limb],
      bp: &mut [Limb],
      mat: &mut Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let n = ap.len();
      debug_assert!(bp.len() == n, "hgcd operand slices differ in length");
      let s = n / 2 + 1;
      if n <= s {
        return 0;
      }
      let an = slice_significant(ap);
      let bn = slice_significant(bp);
      if an <= s || bn <= s {
        return 0;
      }

      let mut nn = larger(an, bn);
      let mut success = false;
      if n < t.hgcd {
        loop {
          let step_nn = hgcd_step(nn, ap, bp, s, mat, work, t);
          if step_nn == 0 {
            return if success { nn } else { 0 };
          }
          nn = step_nn;
          success = true;
        }
      }

      let n2 = (3 * n) / 4 + 1;
      let p1 = n / 2;
      let nn_sub = hgcd(
        ap.split_at_mut(p1).1,
        bp.split_at_mut(p1).1,
        mat,
        work,
        t,
      );
      if nn_sub > 0 {
        nn = hgcd_adjust(mat, nn_sub, ap, bp, p1, work, t);
        success = true;
      }

      while nn > n2 {
        let step_nn = hgcd_step(nn, ap, bp, s, mat, work, t);
        if step_nn == 0 {
          return if success { nn } else { 0 };
        }
        nn = step_nn;
        success = true;
      }

      if nn > s + 2 {
        let p2 = 2 * s - nn + 1;
        let m2 = nn - p2;
        let (mut mat1, sub_work) = init_hgcd_matrix(work, m2);
        let nn_sub2 = hgcd(
          part_mut(ap, p2, m2),
          part_mut(bp, p2, m2),
          &mut mat1,
          sub_work,
          t,
        );
        if nn_sub2 > 0 {
          nn = hgcd_adjust(
            &mat1,
            nn_sub2,
            ap.split_at_mut(nn).0,
            bp.split_at_mut(nn).0,
            p2,
            sub_work,
            t,
          );
          matrix_mul(mat, &mat1, sub_work, t);
          success = true;
        }
      }

      loop {
        let step_nn = hgcd_step(nn, ap, bp, s, mat, work, t);
        if step_nn == 0 {
          return if success { nn } else { 0 };
        }
        nn = step_nn;
        success = true;
      }
    }

    /// Returns `true` when `m00 + m10 > m01 + m11` for a non-identity unit-determinant matrix
    /// `mat`, deciding which slot was reduced last when a half-GCD step ends in `a' == b'`, with
    /// zero scratch allocation.
    const fn matrix_col0_gt_col1(mat: &Matrix<'_>) -> bool {
      let mn = mat.n;
      let (mut c0, mut c1) = (false, false);
      let mut ord_low = Ordering::Equal;
      let mut i = 0;
      while i < mn {
        let (p0, f0) = mat.m00[i].overflowing_add(mat.m10[i]);
        let (sum0, g0) = p0.overflowing_add(c0 as Limb);
        c0 = f0 || g0;
        let (p1, f1) = mat.m01[i].overflowing_add(mat.m11[i]);
        let (sum1, g1) = p1.overflowing_add(c1 as Limb);
        c1 = f1 || g1;
        if sum0 < sum1 {
          ord_low = Ordering::Less;
        } else if sum0 > sum1 {
          ord_low = Ordering::Greater;
        }
        i += 1;
      }
      if c0 != c1 {
        c0
      } else {
        matches!(ord_low, Ordering::Greater)
      }
    }

    /// Updates the unsigned cosequence pair `(s0, s1)` of equal capacity in place by the half-GCD
    /// matrix `mat`: `(s0, s1) <- (m11 * s0 + m01 * s1, m10 * s0 + m00 * s1)`.
    const fn apply_matrix_cosequence(
      s0: &mut [Limb],
      s1: &mut [Limb],
      mat: &Matrix<'_>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let cap = s0.len();
      debug_assert!(s1.len() == cap, "cosequence lengths differ");
      let mn = mat.n;
      let s0_n = slice_significant(s0);
      let s1_n = slice_significant(s1);
      let (s0_copy, after_copy) = work.split_at_mut(s0_n);
      copy_limbs(s0_copy, s0.split_at(s0_n).0);
      let (prod_buf, mul_ws) = after_copy.split_at_mut(cap + 1);

      let m00_n = slice_significant(mat.m00.split_at(mn).0);
      let m01_n = slice_significant(mat.m01.split_at(mn).0);
      let m10_n = slice_significant(mat.m10.split_at(mn).0);
      let m11_n = slice_significant(mat.m11.split_at(mn).0);

      let mut i = 0;
      while i < cap {
        s0[i] = 0;
        i += 1;
      }
      if m11_n > 0 && s0_n > 0 {
        let plen = m11_n + s0_n;
        debug_assert!(plen <= cap + 1, "cosequence product exceeds cap + 1");
        let prod = prod_buf.split_at_mut(plen).0;
        multiply(prod, mat.m11.split_at(m11_n).0, s0_copy, mul_ws, t);
        if plen == cap + 1 {
          debug_assert!(prod[cap] == 0, "cosequence product overflowed cap");
        }
        let copy_len = smaller(plen, cap);
        copy_limbs(s0.split_at_mut(copy_len).0, prod.split_at(copy_len).0);
      }
      if m01_n > 0 && s1_n > 0 {
        let plen = m01_n + s1_n;
        debug_assert!(plen <= cap + 1, "cosequence product exceeds cap + 1");
        let prod = prod_buf.split_at_mut(plen).0;
        multiply(prod, mat.m01.split_at(m01_n).0, s1.split_at(s1_n).0, mul_ws, t);
        if plen == cap + 1 {
          debug_assert!(prod[cap] == 0, "cosequence product overflowed cap");
        }
        let add_len = smaller(plen, cap);
        let carry = add_assign(s0, prod.split_at(add_len).0);
        debug_assert!(!carry, "cosequence addition overflowed cap");
      }

      if m00_n > 0 && s1_n > 0 {
        let plen = m00_n + s1_n;
        debug_assert!(plen <= cap + 1, "cosequence product exceeds cap + 1");
        let prod = prod_buf.split_at_mut(plen).0;
        multiply(prod, mat.m00.split_at(m00_n).0, s1.split_at(s1_n).0, mul_ws, t);
        if plen == cap + 1 {
          debug_assert!(prod[cap] == 0, "cosequence product overflowed cap");
        }
        let copy_len = smaller(plen, cap);
        let mut j = 0;
        while j < cap {
          s1[j] = if j < copy_len { prod[j] } else { 0 };
          j += 1;
        }
      } else {
        let mut j = 0;
        while j < cap {
          s1[j] = 0;
          j += 1;
        }
      }
      if m10_n > 0 && s0_n > 0 {
        let plen = m10_n + s0_n;
        debug_assert!(plen <= cap + 1, "cosequence product exceeds cap + 1");
        let prod = prod_buf.split_at_mut(plen).0;
        multiply(prod, mat.m10.split_at(m10_n).0, s0_copy, mul_ws, t);
        if plen == cap + 1 {
          debug_assert!(prod[cap] == 0, "cosequence product overflowed cap");
        }
        let add_len = smaller(plen, cap);
        let carry = add_assign(s1, prod.split_at(add_len).0);
        debug_assert!(!carry, "cosequence addition overflowed cap");
      }
    }

    /// Monotone upper bound on the working space of `hgcd_subdiv_step` across all lengths `<= n`
    /// with stopping threshold `s = n / 2 + 1`.
    const fn hgcd_subdiv_need_upto(n: usize, s: usize, t: Thresholds) -> usize {
      if n <= s {
        return 0;
      }
      let cap = hgcd_matrix_cap(n);
      let max_qn = n - s;
      let mut div_phase = n.saturating_mul(2).saturating_add(2);
      if n >= s.saturating_add(1).saturating_add(t.division_halves) {
        let max_sn = n - t.division_halves;
        let div_extra = larger(
          divide_halves_need_upto(max_qn, t),
          max_sn.saturating_add(multiply_need_upto(max_qn, max_sn - t.division_halves, t)),
        );
        div_phase = div_phase.saturating_add(div_extra);
      }
      let mul_phase = max_qn
        .saturating_add(cap.saturating_add(max_qn))
        .saturating_add(multiply_need_upto(cap, max_qn, t));
      larger(div_phase, mul_phase)
    }

    /// Monotone upper bound on the working space of `hgcd_adjust` for low length `<= p` and top
    /// half-GCD length `<= m_top`.
    const fn hgcd_adjust_need_upto(p: usize, m_top: usize, t: Thresholds) -> usize {
      let cap = hgcd_matrix_cap(m_top);
      p.saturating_add(p.saturating_add(cap))
        .saturating_add(multiply_need_upto(p, cap, t))
    }

    /// Monotone upper bound on the working space of `matrix_mul` for matrices with entry capacities
    /// `<= rn_cap` and `<= mn_cap`, covering both the eight-product and Strassen schedules.
    const fn matrix_mul_need_upto(rn_cap: usize, mn_cap: usize, t: Thresholds) -> usize {
      let base = rn_cap
        .saturating_mul(3)
        .saturating_add(mn_cap.saturating_mul(2))
        .saturating_add(multiply_need_upto(rn_cap, mn_cap, t));
      if rn_cap >= t.matrix_strassen && mn_cap >= t.matrix_strassen {
        let strassen = rn_cap
          .saturating_mul(7)
          .saturating_add(mn_cap.saturating_mul(5))
          .saturating_add(12)
          .saturating_add(multiply_need_upto(
            rn_cap.saturating_add(1),
            mn_cap.saturating_add(1),
            t,
          ));
        larger(base, strassen)
      } else {
        base
      }
    }

    /// Iterative `O(log n)` monotone upper bound on the working space of `hgcd` for any input slice
    /// length `<= n`: since the second recursive call's maximum length `2 * n2 - 2 * s - 1` is
    /// always strictly below the first recursive call's length `n - n / 2`, a single halving chain
    /// of at most 64 levels evaluates the recurrence without exponential branching.
    const fn hgcd_need_upto(n: usize, t: Thresholds) -> usize {
      if n <= 2 {
        return 0;
      }
      let min_rec = larger(t.hgcd, 3);
      let mut chain = [0usize; 64];
      let mut len = 0;
      let mut cur = n;
      while cur >= min_rec {
        chain[len] = cur;
        len += 1;
        let nxt = cur - cur / 2;
        if nxt >= cur {
          break;
        }
        cur = nxt;
      }
      let mut acc = if cur > 2 {
        hgcd_subdiv_need_upto(cur, cur / 2 + 1, t)
      } else {
        0
      };
      while len > 0 {
        len -= 1;
        let x = chain[len];
        let s = x / 2 + 1;
        let step = hgcd_subdiv_need_upto(x, s, t);
        let p1 = x / 2;
        let n1 = x - p1;
        let adj1 = hgcd_adjust_need_upto(p1, n1, t);
        let n2 = x.saturating_mul(3) / 4 + 1;
        let best_second = if n2 > s + 2 {
          let m2_max = n2.saturating_mul(2) - s.saturating_mul(2) - 1;
          let p2_max = s - 2;
          let m1_limbs = hgcd_matrix_limbs(m2_max);
          let adj2 = hgcd_adjust_need_upto(p2_max, m2_max, t);
          let mmul = matrix_mul_need_upto(hgcd_matrix_cap(x), hgcd_matrix_cap(m2_max), t);
          m1_limbs.saturating_add(larger(acc, larger(adj2, mmul)))
        } else {
          0
        };
        acc = larger(larger(step, acc), larger(adj1, best_second));
      }
      acc
    }

    /// Monotone upper bound on the scratch past `(a, b)` that a long half-GCD outer step in
    /// `gcd_long_steps` touches across all intermediate lengths `<= n` (`p = 2 * an / 3`).
    const fn gcd_hgcd_step_need_upto(n: usize, t: Thresholds) -> usize {
      let p_max = n.saturating_mul(2) / 3;
      let m_max = n - p_max;
      hgcd_matrix_limbs(m_max).saturating_add(larger(
        hgcd_need_upto(m_max, t),
        hgcd_adjust_need_upto(p_max, m_max, t),
      ))
    }

    /// Monotone upper bound on the scratch past `(a, b)` (and `s1` in `inv_mod_in`) that a long
    /// half-GCD outer step in `extended_gcd_long_steps` touches across all intermediate lengths
    /// `<= cap`, for a cosequence of at most `cap` limbs (covering both `p = an / 2` on the first
    /// step and `p = an / 3` thereafter).
    const fn coseq_hgcd_step_need_upto(cap: usize, t: Thresholds) -> usize {
      let m_max = cap - cap / 3;
      let p_max = cap / 2;
      let mat = hgcd_matrix_limbs(m_max);
      let mat_cap = hgcd_matrix_cap(m_max);
      let rec = hgcd_need_upto(m_max, t);
      let adj = hgcd_adjust_need_upto(p_max, m_max, t);
      let coseq = cap
        .saturating_add(cap.saturating_add(1))
        .saturating_add(multiply_need_upto(mat_cap, cap, t));
      mat.saturating_add(larger(rec, larger(adj, coseq)))
    }

    /// The limbs of working space that `gcd_region` and `gcd_in` take for nonzero operands of `la`
    /// and `lb` significant limbs, `n` the larger: `a` (`n + 1`) and `b` (`n`), and in a division
    /// step the divisor's normalized copy, at most `n` limbs. Where a step may divide by halves,
    /// from twice the threshold of the division by halves, `2 * n - 1` limbs more hold the
    /// quotient and the scratch of the halves, which every step takes at `THRESHOLDS`; a step at
    /// lower thresholds whose quotient and scratch pass them divides by schoolbook. From
    /// `t.gcd_long` limbs, a half-GCD step takes at most the limbs that `gcd_hgcd_step_need_upto`
    /// gives past the two values. It saturates, and at `PLAIN`, where no step divides by halves or
    /// is a half-GCD one, it is `3 * n + 1`.
    const fn gcd_need(la: usize, lb: usize, t: Thresholds) -> usize {
      let n = larger(la, lb);
      let need = if n == 0 {
        0
      } else if n < 2 {
        3
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(3).saturating_add(1)
      } else {
        n.saturating_mul(5)
      };
      if n < t.gcd_long {
        return need;
      }
      larger(
        need,
        n.saturating_mul(2)
          .saturating_add(1)
          .saturating_add(gcd_hgcd_step_need_upto(n, t)),
      )
    }

    /// Closed-form limb bound for `gcd` in a storage of `n` limbs: zero up to 128 bits, where
    /// `gcd_u128` handles every value without working space, `3 * n + 1` below the storages where
    /// the division by halves runs, `5 * n` below `t.gcd_long`, and `6 * n` from there.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn gcd_bound(n: usize, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(3).saturating_add(1)
      } else if n < t.gcd_long {
        n.saturating_mul(5)
      } else {
        n.saturating_mul(6)
      }
    }

    /// The arrays of the storage that `gcd` declares: none up to 128 bits, four below the storages
    /// where the division by halves runs (`n >= 2` holds there, so `3 * n + 1 <= 4 * n`), five
    /// below `THRESHOLDS.gcd_long`, and six from there.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    const fn gcd_arrays(n: usize) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n < 2 * THRESHOLDS.division_halves {
        4
      } else if n < THRESHOLDS.gcd_long {
        5
      } else {
        6
      }
    }

    /// Writes the larger of `lhs` and `rhs`, trimmed, to the low limbs of `a` and the other to
    /// those of `b`, with zeros above them, and returns their lengths and whether `a` holds `lhs`,
    /// as it does for equal values.
    const fn load_ordered<const SIGNED: bool>(
      a: &mut [Limb],
      b: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
    ) -> ((usize, usize), bool) {
      let in_order = !matches!(cmp_mag(lhs, rhs), Ordering::Less);
      let (high, low) = if in_order { (lhs, rhs) } else { (rhs, lhs) };
      high.write_into(a);
      low.write_into(b);
      ((high.len(), low.len()), in_order)
    }

    /// Reduces the values of `a[..an]` and `b[..bn]`, trimmed, the first at least the second and
    /// not zero, to their greatest common divisor by Lehmer's steps and by division steps:
    /// leaves it in the low limbs of `a` and returns the count of its limbs. Returns 0 instead
    /// where the divisor has at most `floor` bits, as soon as a remainder shows it: the divisor
    /// divides every remainder, and so is at most each that is not zero. Requires `an` limbs of `a`
    /// and of `b` and `bn` of `scratch`.
    const fn gcd_steps(
      a: &mut [Limb],
      b: &mut [Limb],
      (mut an, mut bn): (usize, usize),
      scratch: &mut [Limb],
      floor: u32,
      t: Thresholds,
    ) -> usize {
      while bn > 0 {
        if slice_bits(b.split_at(bn).0) <= floor {
          return 0;
        }
        let top_a = slice_bits(a.split_at(an).0) - 1;
        if top_a < 128 {
          let g = gcd_u128(
            slice_to_u128(a.split_at(an).0),
            slice_to_u128(b.split_at(bn).0),
          );
          // The divisor is at most the smaller value, whose limbs hold it.
          let mut i = 0;
          while i < bn {
            a[i] = (g >> (Limb::BITS * i as u32)) as Limb;
            i += 1;
          }
          (an, bn) = (slice_significant(a.split_at(bn).0), 0);
        } else {
          let offset = top_a - 127;
          let m = simulate(
            window(a.split_at(an).0, offset),
            window(b.split_at(bn).0, offset),
            false,
          );
          (an, bn) = if m.steps > 0 {
            apply_batch(a, b, (an, bn), m)
          } else {
            rem_step_in_place(a, an, b, bn, scratch, t)
          };
        }
      }
      if slice_bits(a.split_at(an).0) <= floor {
        0
      } else {
        an
      }
    }

    /// The steps that come before those of `gcd_steps`, on the same values and with the same
    /// `floor`, while the first value has at least `t.gcd_long` limbs: a half-GCD step reduces both
    /// by the matrix that `hgcd` finds for their top third, and where it finds none, a division
    /// step does. Returns the lengths of the two values that are left for `gcd_steps`, the second 0
    /// where the first is the divisor. A second value that is less than a half-GCD step above
    /// `floor` is left to it too: a batch or a few of Lehmer's then show the divisor's length, or
    /// end the steps. Requires `an` limbs of `a` and of `b`, zero above the second value, and
    /// `gcd_hgcd_step_need_upto(an, t)` of `scratch`.
    const fn gcd_long_steps(
      a: &mut [Limb],
      b: &mut [Limb],
      (mut an, mut bn): (usize, usize),
      scratch: &mut [Limb],
      floor: u32,
      t: Thresholds,
    ) -> (usize, usize) {
      while an >= t.gcd_long && slice_bits(b.split_at(bn).0) > floor {
        let p = 2 * an / 3;
        let m = an - p;
        // A half-GCD step takes about `m / 2` limbs off the values, all of them before it shows
        // that the second one reaches `floor`.
        let above = (slice_bits(b.split_at(bn).0) - floor) / Limb::BITS;
        if floor > 0 && (above as usize) < m / 2 {
          break;
        }
        // `hgcd` stops above `m / 2 + 1` limbs, so a shorter top part leaves it nothing to do.
        if bn > p + m / 2 + 1 {
          let (mut mat, rest) = init_hgcd_matrix(scratch, m);
          let nn = hgcd(part_mut(a, p, m), part_mut(b, p, m), &mut mat, rest, t);
          if nn > 0 {
            let (a_low, b_low) = (a.split_at_mut(an).0, b.split_at_mut(an).0);
            let nn = hgcd_adjust(&mat, nn, a_low, b_low, p, rest, t);
            (an, bn) = (
              slice_significant(a.split_at(nn).0),
              slice_significant(b.split_at(nn).0),
            );
            if matches!(
              cmp_slices(a.split_at(an).0, b.split_at(bn).0),
              Ordering::Less
            ) {
              // The adjustment leaves zeros above both values.
              swap_low(a, b, bn);
              (an, bn) = (bn, an);
            }
            continue;
          }
        }
        (an, bn) = rem_step_in_place(a, an, b, bn, scratch, t);
      }
      (an, bn)
    }

    /// Computes `gcd(lhs, rhs)` for nonzero trimmed magnitudes `lhs` and `rhs` into `out`,
    /// returning its significant limb count, or zero into `out`, returning 0, where the divisor has
    /// at most `floor` bits, as `gcd_steps` does, using `work` of at least
    /// `gcd_need(lhs.len(), rhs.len(), t)` limbs. The steps of `gcd_long_steps` come first where
    /// `LONG`.
    const fn gcd_region<const LONG: bool, const SIGNED: bool>(
      out: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      floor: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let (la, lb) = (lhs.len(), rhs.len());
      debug_assert!(
        la >= 1 && lb >= 1 && work.len() >= gcd_need(la, lb, t),
        "invalid gcd_region arguments"
      );
      let n = larger(la, lb);
      let (a, rest) = work.split_at_mut(n + 1);
      let (b, scratch) = rest.split_at_mut(n);
      let (mut lens, _) = load_ordered(a, b, lhs, rhs);
      if LONG {
        lens = gcd_long_steps(a, b, lens, scratch, floor, t);
      }
      let gn = gcd_steps(a, b, lens, scratch, floor, t);
      shift_right_padded(out, a.split_at(gn).0, 0);
      gn
    }

    /// Greatest common divisor of nonzero trimmed `lhs` and `rhs`, times `2^(B * at)`, written into
    /// zeroed `out` using `work` of at least `gcd_need(lhs.len(), rhs.len(), t)` limbs, with the
    /// half-GCD steps where `LONG`. Requires both operands, `at` limbs up, to fit `N` limbs.
    const fn gcd_body<const N: usize, const LONG: bool, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let limit = smaller(lhs.len(), rhs.len());
      let _ = gcd_region::<LONG, SIGNED>(part_mut(out, at, limit), lhs, rhs, 0, work, t);
    }

    /// `gcd_body` with the half-GCD steps where the storage holds values of `THRESHOLDS.gcd_long`
    /// limbs, from which `gcd` takes them: a narrower one compiles none of their code.
    const fn gcd_in<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      if const { N >= THRESHOLDS.gcd_long } {
        gcd_body::<N, true, SIGNED>(out, lhs, rhs, at, work, t);
      } else {
        gcd_body::<N, false, SIGNED>(out, lhs, rhs, at, work, t);
      }
    }

    /// `gcd_in` with the local buffer alone, kept in its own frame so short operands do not
    /// reserve full-width scratch.
    #[inline(never)]
    const fn gcd_local<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      need: usize,
      t: Thresholds,
    ) {
      let mut local: [Limb; LOCAL_LIMBS] = [0; LOCAL_LIMBS];
      let (work, _) = local.split_at_mut(need);
      gcd_in(out, lhs, rhs, at, work, t);
    }

    /// `gcd_in` with `K` arrays of the storage as its working space, kept in its own frame so
    /// short operands taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn gcd_on_arrays<const N: usize, const K: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      t: Thresholds,
    ) {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      gcd_in(out, lhs, rhs, at, work.as_flattened_mut(), t);
    }

    /// `gcd_in` with `K` arrays of the storage as its working space, or, in a storage whose arrays
    /// hold more than the local buffer, with that buffer for operands whose need it holds. `gcd`
    /// checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn gcd_on<const N: usize, const K: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      if const { K.saturating_mul(N) > LOCAL_LIMBS } {
        let need = gcd_need(lhs.len(), rhs.len(), THRESHOLDS);
        if need <= LOCAL_LIMBS {
          gcd_local(out, lhs, rhs, at, need, THRESHOLDS);
          return;
        }
      }
      gcd_on_arrays::<N, K, SIGNED>(out, lhs, rhs, at, THRESHOLDS);
    }

    /// The greatest common divisor of nonzero trimmed `lhs` and `rhs`, times `2^(B * at)`, written
    /// into zeroed `out` where no object of more than one array of the storage is declared: the
    /// steps of `gcd_region`, with the two values and the scratch of a division step in an array
    /// each. Leaves `out` zero where the divisor of `lhs` and `rhs` has at most `floor` bits.
    #[inline(never)]
    const fn gcd_single_arrays<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      floor: u32,
    ) {
      let (mut a, mut b, mut scratch) = ([0; N], [0; N], [0; N]);
      let (lens, _) = load_ordered(&mut a, &mut b, lhs, rhs);
      let gn = gcd_steps(&mut a, &mut b, lens, &mut scratch, floor, THRESHOLDS);
      shift_right_padded(part_mut(out, at, gn), &a, 0);
    }

    /// `gcd_in` where no arrays of the storage are declared: in the local buffer at `THRESHOLDS`
    /// where it holds the need, then at `PLAIN`, and otherwise in single arrays of the storage.
    const fn gcd_bounded<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      let need = gcd_need(lhs.len(), rhs.len(), THRESHOLDS);
      if need <= LOCAL_LIMBS {
        gcd_local(out, lhs, rhs, at, need, THRESHOLDS);
        return;
      }
      let plain_need = gcd_need(lhs.len(), rhs.len(), PLAIN);
      if plain_need <= LOCAL_LIMBS {
        gcd_local(out, lhs, rhs, at, plain_need, PLAIN);
        return;
      }
      gcd_single_arrays(out, lhs, rhs, at, 0);
    }

    /// Stack dispatch for `gcd` into zeroed `out` on nonzero reduced magnitudes above 128 bits.
    const fn gcd_stack_into<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      #[cfg(target_pointer_width = "16")]
      {
        gcd_bounded(out, lhs, rhs, at);
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The one check of the working space, as in `Division::on_stack`. The `6`, the `5` and the
        // `4` of the calls are `gcd_arrays(N)`.
        const { assert!(gcd_bound(N, THRESHOLDS) <= gcd_arrays(N).saturating_mul(N)) };
        if const { !arrays_fit_object(gcd_arrays(N), N) } {
          gcd_bounded(out, lhs, rhs, at);
        } else if const { gcd_arrays(N) == 6 } {
          gcd_on::<N, 6, SIGNED>(out, lhs, rhs, at);
        } else if const { gcd_arrays(N) == 5 } {
          gcd_on::<N, 5, SIGNED>(out, lhs, rhs, at);
        } else {
          gcd_on::<N, 4, SIGNED>(out, lhs, rhs, at);
        }
      }
    }

    /// Greatest common divisor of `lhs` and `rhs`: `0` when both are zero, and the other operand
    /// when one is zero. Operands of at most 128 bits run Stein's binary algorithm in `u128`;
    /// wider ones, without their low zero limbs, run subquadratic half-GCD steps from
    /// `THRESHOLDS.gcd_long` limbs down to Lehmer's 128-bit reduction with division steps when a
    /// quotient exceeds 64 bits, finishing in `u128`, in working space that this function declares:
    /// four arrays of the storage, five from the storages where the division by halves runs, or six
    /// from those where the half-GCD steps do, or a local buffer for short operands of a wide
    /// storage.
    pub(crate) const fn gcd<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if la == 0 {
        return *rhs;
      }
      if lb == 0 {
        return *lhs;
      }
      if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
        return from_u128(gcd_u128(a, b));
      }
      let (za, zb) = own_zero_limbs(lhs, rhs);
      let (a, b) = (
        MagSlice::<false>::plain(part(lhs, za, la - za)),
        MagSlice::<false>::plain(part(rhs, zb, lb - zb)),
      );
      let at = smaller(za, zb);
      let mut out = [0; N];
      gcd_stack_into(&mut out, a, b, at);
      out
    }

    /// Greatest common divisor of `lhs` and `rhs`, placing working space according to `place`.
    #[inline]
    pub(crate) fn gcd_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> [Limb; N] {
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      {
        let _ = place;
        gcd(lhs, rhs)
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        if !place.is_heap() || const { !spills(gcd_arrays(N), N) } {
          return gcd(lhs, rhs);
        }
        let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
        if la == 0 {
          return *rhs;
        }
        if lb == 0 {
          return *lhs;
        }
        if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
          return from_u128(gcd_u128(a, b));
        }
        const { assert!(gcd_bound(N, THRESHOLDS) <= gcd_arrays(N).saturating_mul(N)) };
        let (za, zb) = own_zero_limbs(lhs, rhs);
        let (a, b) = (
          MagSlice::<false>::plain(part(lhs, za, la - za)),
          MagSlice::<false>::plain(part(rhs, zb, lb - zb)),
        );
        let at = smaller(za, zb);
        let need = gcd_need(a.len(), b.len(), THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          let mut out = [0; N];
          with_work(need, |work| gcd_in(&mut out, a, b, at, work, THRESHOLDS));
          return out;
        }
        gcd(lhs, rhs)
      }
    }

    /// Greatest common divisor of `|lhs|` and `|rhs|` written directly into `out` (already zeroed
    /// when `ZEROED` holds), reading negative operands without stack copies when `SIGNED`.
    #[inline]
    pub(crate) const fn gcd_into<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) {
      if const { N == 1 } {
        let raw_a = lhs[0];
        let raw_b = rhs[0];
        let a = if SIGNED && (raw_a >> (Limb::BITS - 1)) != 0 {
          raw_a.wrapping_neg()
        } else {
          raw_a
        };
        let b = if SIGNED && (raw_b >> (Limb::BITS - 1)) != 0 {
          raw_b.wrapping_neg()
        } else {
          raw_b
        };
        out[0] = gcd_u128(a as u128, b as u128) as Limb;
        return;
      }
      let (a, b) = (mag_view::<N, SIGNED>(lhs), mag_view::<N, SIGNED>(rhs));
      if a.is_zero() {
        if ZEROED {
          b.copy_into(out.split_at_mut(b.len()).0);
        } else {
          b.write_into(out);
        }
        return;
      }
      if b.is_zero() {
        if ZEROED {
          a.copy_into(out.split_at_mut(a.len()).0);
        } else {
          a.write_into(out);
        }
        return;
      }
      if !ZEROED {
        clear(out);
      }
      if a.fits_u128() && b.fits_u128() {
        let g = gcd_u128(a.to_u128(), b.to_u128());
        set_word(out, 0, g as u64);
        set_word(out, 1, (g >> 64) as u64);
        return;
      }
      let (za, zb) = own_zero_limbs(a.limbs, b.limbs);
      let (a, b) = (a.drop_low_zeros(za), b.drop_low_zeros(zb));
      gcd_stack_into(out, a, b, smaller(za, zb));
    }

    /// Greatest common divisor of `|lhs|` and `|rhs|` written directly into `out` (already zeroed
    /// when `ZEROED` holds), placing working space according to `place`.
    #[inline]
    pub(crate) fn gcd_into_at<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) {
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      {
        let _ = place;
        gcd_into::<N, SIGNED, ZEROED>(out, lhs, rhs);
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        if !place.is_heap() || const { !spills(gcd_arrays(N), N) } {
          gcd_into::<N, SIGNED, ZEROED>(out, lhs, rhs);
          return;
        }
        let (a, b) = (mag_view::<N, SIGNED>(lhs), mag_view::<N, SIGNED>(rhs));
        if a.is_zero() {
          if ZEROED {
            b.copy_into(out.split_at_mut(b.len()).0);
          } else {
            b.write_into(out);
          }
          return;
        }
        if b.is_zero() {
          if ZEROED {
            a.copy_into(out.split_at_mut(a.len()).0);
          } else {
            a.write_into(out);
          }
          return;
        }
        if !ZEROED {
          clear(out);
        }
        if a.fits_u128() && b.fits_u128() {
          let g = gcd_u128(a.to_u128(), b.to_u128());
          set_word(out, 0, g as u64);
          set_word(out, 1, (g >> 64) as u64);
          return;
        }
        let (za, zb) = own_zero_limbs(a.limbs, b.limbs);
        let (a, b) = (a.drop_low_zeros(za), b.drop_low_zeros(zb));
        let at = smaller(za, zb);
        const { assert!(gcd_bound(N, THRESHOLDS) <= gcd_arrays(N).saturating_mul(N)) };
        let need = gcd_need(a.len(), b.len(), THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          with_work(need, |work| gcd_in(out, a, b, at, work, THRESHOLDS));
          return;
        }
        gcd_stack_into(out, a, b, at);
      }
    }

    /// Least common multiple of nonzero `a` and `b` of at most 128 bits, checked against `bits`
    /// bits in `N` limbs without working space.
    const fn checked_lcm_u128<const N: usize>(a: u128, b: u128, bits: u32) -> Option<[Limb; N]> {
      let q = a / gcd_u128(a, b);
      let (q0, q1) = (q as u64 as u128, q >> 64);
      let (b0, b1) = (b as u64 as u128, b >> 64);
      let p00 = q0 * b0;
      let w0 = p00 as u64;
      let p01 = q0 * b1 + (p00 >> 64);
      let p10 = q1 * b0 + (p01 as u64 as u128);
      let w1 = p10 as u64;
      let p11 = q1 * b1 + (p01 >> 64) + (p10 >> 64);
      let w2 = p11 as u64;
      let w3 = (p11 >> 64) as u64;
      let mut out = [0; N];
      set_word(&mut out, 0, w0);
      set_word(&mut out, 1, w1);
      set_word(&mut out, 2, w2);
      set_word(&mut out, 3, w3);
      if word(&out, 0) == w0
        && word(&out, 1) == w1
        && word(&out, 2) == w2
        && word(&out, 3) == w3
        && fits_bits(&out, bits)
      {
        Some(out)
      } else {
        None
      }
    }

    /// The limbs of working space that `checked_lcm_bits_in` takes for nonzero operands of `la`
    /// and `lb` limbs whose multiple has `n_storage` limbs of the storage, `n` the larger and `m`
    /// the smaller: those of `gcd_region`; then the exact quotient of the shorter operand by the
    /// greatest common divisor, at most `m` limbs, and the scratch of Hensel's division; then the
    /// product of that quotient by the longer one, which takes `n_storage + 1` limbs where it may
    /// pass the storage, and its scratch: below the Karatsuba threshold, `2 * n_storage + 1` for
    /// operands whose product may pass the storage and `m` for the others, and from it
    /// `4 * n_storage` and `m + 3 * n`. A division or a product at lower thresholds whose scratch
    /// passes what is left takes its form at `PLAIN`. It saturates.
    const fn checked_lcm_need(la: usize, lb: usize, n_storage: usize, t: Thresholds) -> usize {
      if la == 0 || lb == 0 {
        return 0;
      }
      let (n, m) = (larger(la, lb), smaller(la, lb));
      let g_need = gcd_need(la, lb, t);
      let p_need = if n < t.karatsuba {
        if la + lb > n_storage {
          n_storage.saturating_mul(2).saturating_add(1)
        } else {
          m
        }
      } else if la + lb > n_storage {
        n_storage.saturating_mul(4)
      } else {
        m.saturating_add(n.saturating_mul(3))
      };
      larger(g_need, p_need)
    }

    /// Closed-form limb bound for `checked_lcm_bits` in a storage of `n` limbs: zero up to 128
    /// bits, `3 * n + 1` below the Karatsuba threshold, `4 * n` below the storages where the
    /// division by halves runs, `5 * n` below `t.gcd_long`, and `6 * n` from there.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    const fn checked_lcm_bound(n: usize, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n < t.karatsuba {
        n.saturating_mul(3).saturating_add(1)
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(4)
      } else if n < t.gcd_long {
        n.saturating_mul(5)
      } else {
        n.saturating_mul(6)
      }
    }

    /// The arrays of the storage that `checked_lcm_bits` declares: none up to 128 bits, four below
    /// the storages where the division by halves runs, five below `THRESHOLDS.gcd_long`, and six
    /// from there.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    const fn checked_lcm_arrays(n: usize) -> usize {
      gcd_arrays(n)
    }

    /// `lhs` and `rhs`, the shorter first. Their least common multiple is the quotient of either by
    /// their greatest common divisor, times the other: that of the shorter one is the shorter
    /// quotient, for the division and for the product.
    const fn shorter_first<'a>(lhs: &'a [Limb], rhs: &'a [Limb]) -> (&'a [Limb], &'a [Limb]) {
      if lhs.len() > rhs.len() {
        (rhs, lhs)
      } else {
        (lhs, rhs)
      }
    }

    /// Whether the product of two nonzero factors of `a_bits` and `b_bits` bits is below `2^bits`,
    /// where those lengths decide it: the product is at least `2^(a_bits + b_bits - 2)` and below
    /// `2^(a_bits + b_bits)`, so that a sum of `bits + 1` alone leaves it to the product, `None`.
    /// The sum is in `u64`, as two lengths can pass a `u32`.
    const fn product_fits(a_bits: u32, b_bits: u32, bits: u32) -> Option<bool> {
      let sum = a_bits as u64 + b_bits as u64;
      if sum <= bits as u64 {
        Some(true)
      } else if sum >= bits as u64 + 2 {
        Some(false)
      } else {
        None
      }
    }

    /// The most bits of a greatest common divisor that prove the least common multiple of two
    /// operands of `a_bits` and `b_bits` bits to be `2^bits` or more, or 0 where none does: the
    /// operands are at least `2^(a_bits - 1)` and `2^(b_bits - 1)`, so that a divisor below `2^g`
    /// leaves a multiple above `2^(a_bits + b_bits - 2 - g)`. Requires one of the operands to be
    /// below `2^bits`, so that the result is below the bits of the other.
    const fn overflowing_gcd_bits(a_bits: u32, b_bits: u32, bits: u32) -> u32 {
      (a_bits as u64 + b_bits as u64).saturating_sub(bits as u64 + 2) as u32
    }

    /// Least common multiple of nonzero trimmed `lhs` and `rhs`, times `2^(B * at)`, checked
    /// against `bits` bits, computed in `work` of at least
    /// `checked_lcm_need(lhs.len(), rhs.len(), N - at, t)` limbs: the greatest common divisor into
    /// `out`, by Hensel's division its exact quotient of the shorter operand into `work`, and the
    /// product of that quotient and the longer operand, whose limbs go `at` limbs up. Nothing is
    /// computed past the point where the bit lengths prove that the multiple overflows. The
    /// divisor takes the half-GCD steps where `LONG`. Requires the lowest limb of `lhs` or of `rhs`
    /// not to be zero, and one of the two, `at` limbs up, to be below `2^bits`.
    const fn checked_lcm_bits_body<const N: usize, const LONG: bool>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      let room = N - at;
      debug_assert!(
        work.len() >= checked_lcm_need(lhs.len(), rhs.len(), room, t),
        "the working space is short"
      );
      let (lhs, rhs) = shorter_first(lhs, rhs);
      let lb = rhs.len();
      let bits_below = bits - at as u32 * Limb::BITS;
      let floor = overflowing_gcd_bits(slice_bits(lhs), slice_bits(rhs), bits_below);
      let mut out = [0; N];
      let gn = gcd_region::<LONG, false>(
        out.split_at_mut(lhs.len()).0,
        MagSlice::plain(lhs),
        MagSlice::plain(rhs),
        floor,
        work,
        t,
      );
      if gn == 0 {
        return None;
      }
      // One operand's lowest limb is not zero, nor is the divisor's then: `lhs` and the divisor
      // lose the divisor's trailing zeros, fewer than `B`, which leaves the quotient as it is.
      let shift = out[0].trailing_zeros();
      if shift > 0 {
        shr_assign(out.split_at_mut(gn).0, shift);
      }
      let dn = slice_significant(out.split_at(gn).0);
      let qn = (slice_bits(lhs) - shift).div_ceil(Limb::BITS) as usize - dn + 1;
      let dl = smaller(dn, qn);
      let (q_buf, rest) = work.split_at_mut(qn);
      shift_right_into(q_buf, lhs, 0, shift);
      let inverse = inverse_of_odd_limb(out[0]);
      let hensel_t = fitting(exact_divide_need(qn, dl, t), rest.len(), t);
      exact_divide_halves(q_buf, out.split_at(dl).0, inverse, rest, hensel_t);
      let lq = slice_significant(q_buf);
      let fits = product_fits(slice_bits(q_buf), slice_bits(rhs), bits_below);
      if matches!(fits, Some(false)) {
        return None;
      }
      // Two factors of `room + 2` limbs have `B * room + 2` bits or more, which `product_fits`
      // rejects.
      debug_assert!(
        lq + lb <= room + 1,
        "the product passes the storage by two limbs"
      );
      out = [0; N];
      let (qp, rest) = work.split_at_mut(lq);
      let product_need = multiply_need(lq, lb, t);
      if lq + lb <= room {
        let product_t = fitting(product_need, rest.len(), t);
        multiply(part_mut(&mut out, at, lq + lb), qp, rhs, rest, product_t);
      } else {
        let (wide, mul_scratch) = rest.split_at_mut(room + 1);
        let product_t = fitting(product_need, mul_scratch.len(), t);
        multiply(wide, qp, rhs, mul_scratch, product_t);
        if wide[room] != 0 {
          return None;
        }
        let mut i = 0;
        while i < room {
          out[at + i] = wide[i];
          i += 1;
        }
      }
      if fits.is_some() || fits_bits(&out, bits) {
        Some(out)
      } else {
        None
      }
    }

    /// `checked_lcm_bits_body` with the half-GCD steps where the storage holds values of
    /// `THRESHOLDS.gcd_long` limbs, as `gcd_in` takes them.
    const fn checked_lcm_bits_in<const N: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      if const { N >= THRESHOLDS.gcd_long } {
        checked_lcm_bits_body::<N, true>(lhs, rhs, at, bits, work, t)
      } else {
        checked_lcm_bits_body::<N, false>(lhs, rhs, at, bits, work, t)
      }
    }

    /// `checked_lcm_bits_in` with the local buffer alone, kept in its own frame so short operands
    /// do not reserve full-width scratch.
    #[inline(never)]
    const fn checked_lcm_bits_local<const N: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
      need: usize,
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      let mut local: [Limb; LOCAL_LIMBS] = [0; LOCAL_LIMBS];
      let (work, _) = local.split_at_mut(need);
      checked_lcm_bits_in(lhs, rhs, at, bits, work, t)
    }

    /// `checked_lcm_bits_in` with `K` arrays of the storage as its working space, kept in its own
    /// frame so short operands taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn checked_lcm_bits_on_arrays<const N: usize, const K: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      checked_lcm_bits_in(lhs, rhs, at, bits, work.as_flattened_mut(), t)
    }

    /// `checked_lcm_bits_in` with `K` arrays of the storage as its working space, or, in a storage
    /// whose arrays hold more than the local buffer, with that buffer for operands whose need it
    /// holds. `checked_lcm_bits` checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn checked_lcm_bits_on<const N: usize, const K: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if const { K.saturating_mul(N) > LOCAL_LIMBS } {
        let need = checked_lcm_need(lhs.len(), rhs.len(), N - at, THRESHOLDS);
        if need <= LOCAL_LIMBS {
          return checked_lcm_bits_local(lhs, rhs, at, bits, need, THRESHOLDS);
        }
      }
      checked_lcm_bits_on_arrays::<N, K>(lhs, rhs, at, bits, THRESHOLDS)
    }

    /// The least common multiple of nonzero trimmed `lhs` and `rhs`, times `2^(B * at)`, checked
    /// against `bits` bits, where no object of more than one array of the storage is declared: the
    /// greatest common divisor by `gcd_single_arrays`, its exact quotient of the shorter operand by
    /// `exact_quotient`, and the product of that quotient and the longer operand by
    /// `overflowing_mul`, each of which declares its own working space.
    #[inline(never)]
    const fn checked_lcm_bits_single_arrays<const N: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
    ) -> Option<[Limb; N]> {
      let (lhs, rhs) = shorter_first(lhs, rhs);
      let up = at as u32 * Limb::BITS;
      let floor = overflowing_gcd_bits(slice_bits(lhs), slice_bits(rhs), bits - up);
      let mut gcd = [0; N];
      gcd_single_arrays::<N, false>(&mut gcd, MagSlice::plain(lhs), MagSlice::plain(rhs), 0, floor);
      if is_zero(&gcd) {
        return None;
      }
      let quotient = exact_quotient(&shift_right_from(lhs, lhs.len(), 0), &gcd);
      let fits = product_fits(slice_bits(&quotient), slice_bits(rhs), bits - up);
      if matches!(fits, Some(false)) {
        return None;
      }
      let (product, overflow) = overflowing_mul(&quotient, &shift_right_from(rhs, rhs.len(), 0));
      if fits.is_none() && (overflow || !fits_bits(&product, bits - up)) {
        None
      } else {
        Some(shift_left(&product, up))
      }
    }

    /// `checked_lcm_bits_in` where no arrays of the storage are declared: in the local buffer at
    /// `THRESHOLDS` where it holds the need, then at `PLAIN`, and otherwise in single arrays of the
    /// storage.
    const fn checked_lcm_bits_bounded<const N: usize>(
      lhs: &[Limb],
      rhs: &[Limb],
      at: usize,
      bits: u32,
    ) -> Option<[Limb; N]> {
      let need = checked_lcm_need(lhs.len(), rhs.len(), N - at, THRESHOLDS);
      if need <= LOCAL_LIMBS {
        return checked_lcm_bits_local(lhs, rhs, at, bits, need, THRESHOLDS);
      }
      let plain_need = checked_lcm_need(lhs.len(), rhs.len(), N - at, PLAIN);
      if plain_need <= LOCAL_LIMBS {
        return checked_lcm_bits_local(lhs, rhs, at, bits, plain_need, PLAIN);
      }
      checked_lcm_bits_single_arrays(lhs, rhs, at, bits)
    }

    /// Least common multiple of `lhs` and `rhs` if it is below `2^bits`, or `None` if it is
    /// `2^bits` or more: `Some(0)` when either operand is zero. Requires `bits <= B * N` and both
    /// values below `2^bits`. Operands of more than 128 bits take working space that this function
    /// declares: four arrays of the storage, five from the storages where the division by halves
    /// runs, or six from those where the half-GCD steps do, or a local buffer for short operands of
    /// a wide storage.
    pub(crate) const fn checked_lcm_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if la == 0 || lb == 0 {
        return Some([0; N]);
      }
      if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
        return checked_lcm_u128(a, b, bits);
      }
      let (za, zb) = own_zero_limbs(lhs, rhs);
      let (lhs, rhs) = (part(lhs, za, la - za), part(rhs, zb, lb - zb));
      let at = larger(za, zb);
      #[cfg(target_pointer_width = "16")]
      {
        checked_lcm_bits_bounded(lhs, rhs, at, bits)
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The one check of the working space, as in `Division::on_stack`. The `6`, the `5` and the
        // `4` of the calls are `checked_lcm_arrays(N)`.
        const {
          assert!(checked_lcm_bound(N, THRESHOLDS) <= checked_lcm_arrays(N).saturating_mul(N))
        };
        if const { !arrays_fit_object(checked_lcm_arrays(N), N) } {
          return checked_lcm_bits_bounded(lhs, rhs, at, bits);
        }
        if const { checked_lcm_arrays(N) == 6 } {
          checked_lcm_bits_on::<N, 6>(lhs, rhs, at, bits)
        } else if const { checked_lcm_arrays(N) == 5 } {
          checked_lcm_bits_on::<N, 5>(lhs, rhs, at, bits)
        } else {
          checked_lcm_bits_on::<N, 4>(lhs, rhs, at, bits)
        }
      }
    }

    /// Least common multiple of `lhs` and `rhs` checked against `bits` bits, placing working space
    /// according to `place`. Requires `bits <= B * N` and both values below `2^bits`.
    pub(crate) fn checked_lcm_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if la == 0 || lb == 0 {
        return Some([0; N]);
      }
      if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
        return checked_lcm_u128(a, b, bits);
      }
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { spills(checked_lcm_arrays(N), N) } {
        const {
          assert!(checked_lcm_bound(N, THRESHOLDS) <= checked_lcm_arrays(N).saturating_mul(N))
        };
        let (za, zb) = own_zero_limbs(lhs, rhs);
        let (a, b) = (part(lhs, za, la - za), part(rhs, zb, lb - zb));
        let at = larger(za, zb);
        let need = checked_lcm_need(a.len(), b.len(), N - at, THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| checked_lcm_bits_in(a, b, at, bits, work, THRESHOLDS));
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      checked_lcm_bits(lhs, rhs, bits)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn checked_lcm_u128_words(a: u128, b: u128, bits: u32) -> Option<[u64; 4]> {
      let q = a / gcd_u128(a, b);
      let (q0, q1) = (q as u64 as u128, q >> 64);
      let (b0, b1) = (b as u64 as u128, b >> 64);
      let p00 = q0 * b0;
      let w0 = p00 as u64;
      let p01 = q0 * b1 + (p00 >> 64);
      let p10 = q1 * b0 + (p01 as u64 as u128);
      let w1 = p10 as u64;
      let p11 = q1 * b1 + (p01 >> 64) + (p10 >> 64);
      let w2 = p11 as u64;
      let w3 = (p11 >> 64) as u64;
      let words = [w0, w1, w2, w3];
      if bits < 256 {
        let top = (bits / 64) as usize;
        let rem = bits % 64;
        if rem == 0 {
          if words[top] != 0 {
            return None;
          }
        } else if (words[top] >> rem) != 0 {
          return None;
        }
        let mut i = top + 1;
        while i < 4 {
          if words[i] != 0 {
            return None;
          }
          i += 1;
        }
      }
      Some(words)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn checked_lcm_region_need<const SIGNED: bool>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      room: usize,
      t: Thresholds,
    ) -> usize {
      let (short, long) = if a.len() > b.len() { (b, a) } else { (a, b) };
      let rn = smaller(room, short.len().saturating_add(long.len()));
      let signed_copy = if long.is_negative() { long.len() } else { 0 };
      let g_need = gcd_need(short.len(), long.len(), t);
      let (n, m) = (long.len(), short.len());
      let p_need = if n < t.karatsuba {
        if m + n > room {
          room.saturating_mul(2).saturating_add(1)
        } else {
          m
        }
      } else if m + n > room {
        room.saturating_mul(4)
      } else {
        m.saturating_add(n.saturating_mul(3))
      };
      rn.saturating_add(larger(g_need, p_need.saturating_add(signed_copy)))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn checked_lcm_region_bound(n: usize, signed: bool, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else {
        checked_lcm_bound(n, t)
          .saturating_add(n)
          .saturating_add(if signed { n } else { 0 })
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn checked_lcm_region_arrays(n: usize, signed: bool) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else {
        checked_lcm_arrays(n) + 1 + signed as usize
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct CheckedLcmRegion<const SIGNED: bool>;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize, const SIGNED: bool> Region<N> for CheckedLcmRegion<SIGNED> {
      const ARRAYS: usize = checked_lcm_region_arrays(N, SIGNED);
      const BOUND: usize = checked_lcm_region_bound(N, SIGNED, THRESHOLDS);
      const HAS_PLAIN: bool = true;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn checked_lcm_region_body<const N: usize, const SIGNED: bool, const LONG: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      at: usize,
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
      publish: impl FnOnce(&[Limb], usize) -> R,
    ) -> Option<R> {
      let room = N - at;
      let (short, long) = if a.len() > b.len() { (b, a) } else { (a, b) };
      let rn = smaller(room, short.len().saturating_add(long.len()));
      debug_assert!(work.len() >= checked_lcm_region_need(a, b, room, t));
      let (out_reg, rest) = work.split_at_mut(rn);
      let bits_below = bits - at as u32 * Limb::BITS;
      let floor = overflowing_gcd_bits(short.bit_length(), long.bit_length(), bits_below);
      let gn = gcd_region::<LONG, SIGNED>(
        out_reg.split_at_mut(short.len()).0,
        short,
        long,
        floor,
        rest,
        t,
      );
      if gn == 0 {
        return None;
      }
      let shift = out_reg[0].trailing_zeros();
      if shift > 0 {
        shr_assign(out_reg.split_at_mut(gn).0, shift);
      }
      let dn = slice_significant(out_reg.split_at(gn).0);
      let qn = (short.bit_length() - shift).div_ceil(Limb::BITS) as usize - dn + 1;
      let dl = smaller(dn, qn);
      let (q_buf, h_rest) = rest.split_at_mut(qn);
      shift_right_mag(q_buf, short, shift);
      let inverse = inverse_of_odd_limb(out_reg[0]);
      let hensel_t = fitting(exact_divide_need(qn, dl, t), h_rest.len(), t);
      exact_divide_halves(q_buf, out_reg.split_at(dl).0, inverse, h_rest, hensel_t);
      let lq = slice_significant(q_buf);
      let fits = product_fits(slice_bits(q_buf), long.bit_length(), bits_below);
      if matches!(fits, Some(false)) {
        return None;
      }
      debug_assert!(lq + long.len() <= room + 1);
      clear(out_reg);
      let (qp, p_rest) = rest.split_at_mut(lq);
      let copy_len = if long.is_negative() { long.len() } else { 0 };
      let (long_buf, mul_rest) = p_rest.split_at_mut(copy_len);
      let rhs: &[Limb] = if long.is_negative() {
        long.copy_into(long_buf);
        long_buf
      } else {
        long.limbs
      };
      let lb = long.len();
      let product_need = multiply_need(lq, lb, t);
      if lq + lb <= room {
        let product_t = fitting(product_need, mul_rest.len(), t);
        multiply(out_reg.split_at_mut(lq + lb).0, qp, rhs, mul_rest, product_t);
      } else {
        let (wide, mul_scratch) = mul_rest.split_at_mut(room + 1);
        let product_t = fitting(product_need, mul_scratch.len(), t);
        multiply(wide, qp, rhs, mul_scratch, product_t);
        if wide[room] != 0 {
          return None;
        }
        copy_limbs(out_reg, wide.split_at(room).0);
      }
      if fits.is_some() || slice_bits(out_reg) <= bits_below {
        Some(publish(out_reg, at))
      } else {
        None
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn checked_lcm_region_in<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      at: usize,
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
      publish: impl FnOnce(&[Limb], usize) -> R,
    ) -> Option<R> {
      if const { N >= THRESHOLDS.gcd_long } {
        checked_lcm_region_body::<N, SIGNED, true, R>(a, b, at, bits, work, t, publish)
      } else {
        checked_lcm_region_body::<N, SIGNED, false, R>(a, b, at, bits, work, t, publish)
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn checked_lcm_region_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, SIGNED>,
      b: MagSlice<'_, SIGNED>,
      at: usize,
      bits: u32,
      publish: impl FnOnce(&[Limb], usize) -> R,
    ) -> Option<R> {
      let (mut sa, mut sb) = ([0; N], [0; N]);
      a.write_into(&mut sa);
      b.write_into(&mut sb);
      let lcm = checked_lcm_bits_single_arrays::<N>(
        sa.split_at(a.len()).0,
        sb.split_at(b.len()).0,
        at,
        bits,
      )?;
      Some(publish(&lcm, 0))
    }

    /// Least common multiple of `|lhs|` and `|rhs|` checked against `bits` bits, computing inside
    /// working space and lending the unshifted region and limb offset to `publish` on acceptance.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn checked_lcm_at_with<const N: usize, const SIGNED: bool, R>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
      zero: impl FnOnce() -> R,
      from_words: impl FnOnce([u64; 4]) -> R,
      publish: impl FnOnce(&[Limb], usize) -> R,
    ) -> Option<R> {
      let a_full = mag_view::<N, SIGNED>(lhs);
      let b_full = mag_view::<N, SIGNED>(rhs);
      if a_full.is_zero() || b_full.is_zero() {
        return Some(zero());
      }
      if a_full.fits_u128() && b_full.fits_u128() {
        return checked_lcm_u128_words(a_full.to_u128(), b_full.to_u128(), bits).map(from_words);
      }
      let (za_raw, zb_raw) = (zero_limbs(a_full.limbs), zero_limbs(b_full.limbs));
      let za = za_raw - (za_raw > zb_raw) as usize;
      let zb = zb_raw - (zb_raw > za_raw) as usize;
      let at = larger(za, zb);
      let a = a_full.drop_low_zeros(za);
      let b = b_full.drop_low_zeros(zb);
      match with_region::<N, CheckedLcmRegion<SIGNED>, _, _, _>(
        place,
        publish,
        |t, _| checked_lcm_region_need(a, b, N - at, t),
        PlainBody(|work: &mut [Limb], t, _, publish| {
          checked_lcm_region_in::<N, SIGNED, R>(a, b, at, bits, work, t, publish)
        }),
      ) {
        Ok(out) => out,
        Err(publish) => checked_lcm_region_single::<N, SIGNED, R>(a, b, at, bits, publish),
      }
    }

    /// The most limbs that a batch adds to the magnitudes of a cosequence: each new one is the sum
    /// of two products by cofactors below `2^64`, at most 65 bits longer than the longer of them.
    const BATCH_GROWTH: usize = 65u32.div_ceil(Limb::BITS) as usize;

    /// Applies the positive cofactor matrix `m` in place to the cosequence pair `(s0, s1)` of
    /// equal length: `(u1 * s0 + v1 * s1, u2 * s0 + v2 * s1)`.
    const fn apply_cosequence(s0: &mut [Limb], s1: &mut [Limb], m: Cofactors) {
      debug_assert!(s0.len() == s1.len(), "cosequence lengths differ");
      let (mut cs0, mut ct0, mut cs1, mut ct1): (u64, u64, u64, u64) = (0, 0, 0, 0);
      let (mut carry0, mut carry1) = (false, false);
      let mut i = 0;
      while i < s0.len() {
        let (x0, x1) = (s0[i], s1[i]);
        let (p0, next_cs0) = mul_cofactor(x0, m.u1, cs0);
        let (q0, next_ct0) = mul_cofactor(x1, m.v1, ct0);
        let (p1, next_cs1) = mul_cofactor(x0, m.u2, cs1);
        let (q1, next_ct1) = mul_cofactor(x1, m.v2, ct1);
        cs0 = next_cs0;
        ct0 = next_ct0;
        cs1 = next_cs1;
        ct1 = next_ct1;
        let (partial0, first0) = p0.overflowing_add(q0);
        let (sum0, second0) = partial0.overflowing_add(carry0 as Limb);
        s0[i] = sum0;
        carry0 = first0 || second0;
        let (partial1, first1) = p1.overflowing_add(q1);
        let (sum1, second1) = partial1.overflowing_add(carry1 as Limb);
        s1[i] = sum1;
        carry1 = first1 || second1;
        i += 1;
      }
      debug_assert!(
        cs0 == 0 && ct0 == 0 && !carry0 && cs1 == 0 && ct1 == 0 && !carry1,
        "Lehmer cosequence update overflowed"
      );
    }

    /// Divides `a[..an]` by `b[..bn]` (`A >= B > 0`), writing the quotient into `qp` (of length
    /// `an - bn + 1`) and replacing `(a, b)` with `(B, A % B)`. Returns `(new_an, new_bn, qn)`.
    /// Requires `a.len() >= an` and `b.len() >= bn`. The limbs of the dividend below the lowest
    /// nonzero one of the divisor are the remainder's, and the limbs above them divide: a power of
    /// two divides as one limb does. The divisor is normalized where it is, so that the quotient
    /// and a step's scratch have the working space to themselves. The division by halves runs where
    /// `scratch` holds its scratch, and schoolbook division otherwise.
    const fn div_rem_step_into_qp(
      qp: &mut [Limb],
      a: &mut [Limb],
      an: usize,
      b: &mut [Limb],
      bn: usize,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> (usize, usize, usize) {
      debug_assert!(
        an >= bn && bn >= 1 && qp.len() == an - bn + 1,
        "invalid quotient division step lengths"
      );
      let zeros = zero_limbs(b.split_at(bn).0);
      if zeros > 0 {
        let (a_low, a_high) = a.split_at_mut(zeros);
        let (b_low, b_high) = b.split_at_mut(zeros);
        let (an, bn) = (an - zeros, bn - zeros);
        let (an, bn, qn) = div_rem_step_into_qp(qp, a_high, an, b_high, bn, scratch, t);
        swap_low(a_low, b_low, zeros);
        let bn = if bn > 0 {
          zeros + bn
        } else {
          slice_significant(b_low)
        };
        return (zeros + an, bn, qn);
      }
      if bn == 1 {
        let d = b[0];
        let rem = div_rem_limb_in_place(a.split_at_mut(an).0, d);
        let mut i = 0;
        while i < an {
          qp[i] = a[i];
          i += 1;
        }
        let qn = slice_significant(qp);
        a[0] = d;
        b[0] = rem;
        return (1, (rem != 0) as usize, qn);
      }
      if an == bn {
        let (az, bz) = (a[an - 1].leading_zeros(), b[bn - 1].leading_zeros());
        if bz < az + Limb::BITS / 2 {
          if az == bz {
            let borrow = sub_assign(a.split_at_mut(bn).0, b.split_at(bn).0);
            debug_assert!(!borrow, "same-bit-length remainder borrowed");
            qp[0] = 1;
          } else {
            let mut est = top_bits(a[an - 1], a[an - 2], az) / top_bits(b[bn - 1], b[bn - 2], az);
            if submul_limb(a.split_at_mut(bn).0, 0, b, bn, est) != 0 {
              est -= 1;
              let carry = add_back(a.split_at_mut(bn).0, 0, b.split_at(bn).0);
              debug_assert!(carry, "the add-back cancels the borrow");
            }
            qp[0] = est;
          }
          let mut i = 0;
          while i < bn {
            (a[i], b[i]) = (b[i], a[i]);
            i += 1;
          }
          return (bn, slice_significant(b.split_at(bn).0), 1);
        }
      }
      let shift = b[bn - 1].leading_zeros();
      if shift > 0 {
        let lost = shl_assign(b.split_at_mut(bn).0, shift);
        debug_assert!(lost == 0, "normalization dropped divisor bits");
      }
      let dp = b.split_at(bn).0;
      let v = reciprocal_pair(dp[bn - 1], dp[bn - 2]);
      let (nn, above) = shift_dividend(a, an, shift, dp, v);
      let q_low = nn - bn;
      let high = if bn >= t.division_halves
        && an >= bn + t.division_halves
        && divide_by_halves_need(nn, bn, t) <= scratch.len()
      {
        divide_by_halves(
          qp.split_at_mut(q_low).0,
          a.split_at_mut(nn).0,
          dp,
          v,
          scratch,
          t,
        )
      } else {
        let high = divide_schoolbook(a.split_at_mut(nn).0, dp, v);
        let mut j = 0;
        while j < q_low {
          qp[j] = a[bn + j];
          j += 1;
        }
        high
      };
      if q_low < qp.len() {
        // One of the two is zero: the limbs left under a window divided above them have their top
        // ones below the divisor.
        qp[q_low] = above + high;
      } else {
        debug_assert!(high == 0, "shifted dividend produced extra quotient limb");
      }
      // The divisor and the remainder trade places as they lose the shift.
      let mut i = 0;
      while i < bn {
        let (mut remainder, mut divisor) = (a[i] >> shift, b[i] >> shift);
        if shift > 0 && i + 1 < bn {
          remainder |= a[i + 1] << (Limb::BITS - shift);
          divisor |= b[i + 1] << (Limb::BITS - shift);
        }
        (a[i], b[i]) = (divisor, remainder);
        i += 1;
      }
      (bn, slice_significant(b.split_at(bn).0), slice_significant(qp))
    }

    /// Writes `value >> shift` into `out`, padding with zero limbs past `value`.
    const fn shift_right_padded(out: &mut [Limb], value: &[Limb], shift: u32) {
      shift_right_mag(out, MagSlice::<false>::plain(value), shift);
    }

    /// Writes the magnitude `value`, shifted right by `shift` bits, into `out`, padding with zero
    /// limbs past `value`.
    #[inline]
    const fn shift_right_mag<const SIGNED: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, SIGNED>,
      shift: u32,
    ) {
      let (at, bits) = ((shift / Limb::BITS) as usize, shift % Limb::BITS);
      if bits == 0 {
        if !value.is_negative() {
          let start = smaller(at, value.len());
          let n = smaller(out.len(), value.len() - start);
          copy_limbs(out.split_at_mut(n).0, part(value.limbs, start, n));
          clear(out.split_at_mut(n).1);
          return;
        }
        if at <= value.first_nz && at < value.len() {
          value.drop_low_zeros(at).write_into(out);
          return;
        }
      }
      let mut i = 0;
      while i < out.len() {
        let src = at.saturating_add(i);
        let mut limb = if src < value.len() {
          value.limb(src) >> bits
        } else {
          0
        };
        if bits > 0 && src + 1 < value.len() {
          limb |= value.limb(src + 1) << (Limb::BITS - bits);
        }
        out[i] = limb;
        i += 1;
      }
    }

    /// Replaces `limbs` with its two's complement, `!limbs + 1`, over its length.
    #[inline]
    pub(crate) const fn negate_array_in_place<const N: usize>(limbs: &mut [Limb; N]) {
      let mut i = 0;
      if const { N <= (1024 / Limb::BITS) as usize } {
        let mut carry = true;
        while i < N {
          let (limb, next) = (!limbs[i]).overflowing_add(carry as Limb);
          limbs[i] = limb;
          carry = next;
          i += 1;
        }
        return;
      }
      while i < N && limbs[i] == 0 {
        i += 1;
      }
      if i == N {
        return;
      }
      limbs[i] = limbs[i].wrapping_neg();
      i += 1;
      while i < N {
        limbs[i] = !limbs[i];
        i += 1;
      }
    }

    #[inline]
    pub(crate) const fn negate_in_place(limbs: &mut [Limb]) {
      let len = limbs.len();
      let mut i = 0;
      if len <= (1024 / Limb::BITS) as usize {
        let mut carry = true;
        while i < len {
          let (limb, next) = (!limbs[i]).overflowing_add(carry as Limb);
          limbs[i] = limb;
          carry = next;
          i += 1;
        }
        return;
      }
      while i < len && limbs[i] == 0 {
        i += 1;
      }
      if i == len {
        return;
      }
      limbs[i] = limbs[i].wrapping_neg();
      i += 1;
      while i < len {
        limbs[i] = !limbs[i];
        i += 1;
      }
    }

    /// Sets the limbs of `value` from `len` up to the sign of the two's complement integer in its
    /// low `len` limbs: all ones where the top bit of limb `len - 1` is set, and zeros otherwise.
    /// Requires `1 <= len <= N`.
    const fn sign_fill<const N: usize>(value: &mut [Limb; N], len: usize) {
      let fill = if value[len - 1] >> (Limb::BITS - 1) != 0 {
        Limb::MAX
      } else {
        0
      };
      let mut i = len;
      while i < N {
        value[i] = fill;
        i += 1;
      }
    }

    /// Swaps the low `len` limbs of `x` and `y`.
    const fn swap_low(x: &mut [Limb], y: &mut [Limb], len: usize) {
      let mut i = 0;
      while i < len {
        (x[i], y[i]) = (y[i], x[i]);
        i += 1;
      }
    }

    /// Scalar Euclidean extended GCD on `u64` magnitudes: returns `(gcd, |x|, |y|, even)` where
    /// `x` is negative when `!even` and `y` is negative when `even`. Every intermediate cofactor
    /// stays at most `max(a, b)`.
    const fn extended_gcd_u64_raw(mut a: u64, mut b: u64) -> (u64, u64, u64, bool) {
      if a == 0 && b == 0 {
        return (0, 0, 0, true);
      }
      let (mut s0, mut s1): (u64, u64) = (1, 0);
      let (mut t0, mut t1): (u64, u64) = (0, 1);
      let mut even = true;
      if a < b {
        (a, b) = (b, a);
        (s0, s1) = (s1, s0);
        (t0, t1) = (t1, t0);
        even = false;
      }
      while b != 0 {
        let d1 = a - b;
        let (q, r) = if d1 < b {
          (1, d1)
        } else {
          let d2 = d1 - b;
          if d2 < b {
            (2, d2)
          } else {
            let d3 = d2 - b;
            if d3 < b {
              (3, d3)
            } else {
              (a / b, a % b)
            }
          }
        };
        a = b;
        b = r;
        (s0, s1) = (s1, s0 + q * s1);
        (t0, t1) = (t1, t0 + q * t1);
        even = !even;
      }
      (a, s0, t0, even)
    }

    /// Scalar Euclidean extended GCD on `u128` magnitudes: returns `(gcd, |x|, |y|, even)` where
    /// `x` is negative when `!even` and `y` is negative when `even`.
    #[inline]
    const fn extended_gcd_u128_raw(mut a: u128, mut b: u128) -> (u128, u128, u128, bool) {
      if (a | b) <= u64::MAX as u128 {
        let (g, s0, t0, even) = extended_gcd_u64_raw(a as u64, b as u64);
        return (g as u128, s0 as u128, t0 as u128, even);
      }
      let (mut s0, mut s1): (u128, u128) = (1, 0);
      let (mut t0, mut t1): (u128, u128) = (0, 1);
      let mut even = true;
      if a < b {
        (a, b) = (b, a);
        (s0, s1) = (s1, s0);
        (t0, t1) = (t1, t0);
        even = false;
      }
      while b != 0 {
        let d1 = a - b;
        let (q, r) = if d1 < b {
          (1, d1)
        } else {
          let d2 = d1 - b;
          if d2 < b {
            (2, d2)
          } else {
            let d3 = d2 - b;
            if d3 < b {
              (3, d3)
            } else {
              (a / b, a % b)
            }
          }
        };
        a = b;
        b = r;
        (s0, s1) = (s1, s0 + q * s1);
        (t0, t1) = (t1, t0 + q * t1);
        even = !even;
      }
      (a, s0, t0, even)
    }

    /// Extended greatest common divisor of `a` and `b` of at most 128 bits without working space,
    /// placing `x` and `y` in two's complement over `N` limbs.
    #[inline]
    const fn extended_gcd_u128<const N: usize>(
      a: u128,
      b: u128,
    ) -> ([Limb; N], [Limb; N], [Limb; N]) {
      let (g, s0, t0, even) = extended_gcd_u128_raw(a, b);
      if const { N == 1 } {
        let mut gcd = [0; N];
        let mut x = [0; N];
        let mut y = [0; N];
        gcd[0] = g as Limb;
        let x0 = s0 as Limb;
        let y0 = t0 as Limb;
        x[0] = if !even { x0.wrapping_neg() } else { x0 };
        y[0] = if even { y0.wrapping_neg() } else { y0 };
        return (gcd, x, y);
      }
      let gcd = from_u128(g);
      let mut x = from_u128(s0);
      if !even {
        negate_in_place(&mut x);
      }
      let mut y = from_u128(t0);
      if even {
        negate_in_place(&mut y);
      }
      (gcd, x, y)
    }

    /// Extended greatest common divisor of `a` and `b` of at most 128 bits without working space,
    /// placing `x` and `y` in two's complement over `N` limbs into `(gcd, x, y)` (already zeroed
    /// when `ZEROED` holds).
    #[inline]
    const fn extended_gcd_u128_into<const N: usize, const ZEROED: bool>(
      (gcd, x, y): (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      a: u128,
      b: u128,
    ) {
      let (g, s0, t0, even) = extended_gcd_u128_raw(a, b);
      if const { N == 1 } {
        gcd[0] = g as Limb;
        let x0 = s0 as Limb;
        let y0 = t0 as Limb;
        x[0] = if !even { x0.wrapping_neg() } else { x0 };
        y[0] = if even { y0.wrapping_neg() } else { y0 };
        return;
      }
      if !ZEROED {
        clear(gcd);
        clear(x);
        clear(y);
      }
      set_word(gcd, 0, g as u64);
      set_word(gcd, 1, (g >> 64) as u64);
      set_word(x, 0, s0 as u64);
      set_word(x, 1, (s0 >> 64) as u64);
      if !even {
        negate_in_place(x);
      }
      set_word(y, 0, t0 as u64);
      set_word(y, 1, (t0 >> 64) as u64);
      if even {
        negate_in_place(y);
      }
    }

    /// The limbs of working space that the steps of `extended_gcd_long_steps` and of
    /// `extended_gcd_steps` take for values of at most `n` limbs, beside the magnitudes of the
    /// cosequence. Lehmer's steps take `a` (`n + 1`) and `b` (`n`), and a division step the
    /// quotient, at most `n` limbs, then the scratch of the halves, or the cosequence product, at
    /// most `n + 1` limbs, and its scratch: `4 * n + 2` below the thresholds of the products and of
    /// the halves, and `6 * n` from them. A division or a product at lower thresholds whose scratch
    /// passes what is left takes its form at `PLAIN`. From `t.gcdext_long` limbs, a half-GCD step
    /// with its cosequence takes at most the limbs that `coseq_hgcd_step_need_upto` gives past the
    /// two values. It saturates.
    const fn gcdext_steps_need(n: usize, t: Thresholds) -> usize {
      let steps = if n < smaller(t.karatsuba, t.division_halves.saturating_mul(2)) {
        n.saturating_mul(4).saturating_add(2)
      } else {
        n.saturating_mul(6)
      };
      if n < t.gcdext_long {
        return steps;
      }
      larger(
        steps,
        n.saturating_mul(2)
          .saturating_add(1)
          .saturating_add(coseq_hgcd_step_need_upto(n, t)),
      )
    }

    /// The limbs of working space that `extended_gcd_in` takes for nonzero operands of `la` and
    /// `lb` significant limbs, `n` the larger; the cosequence pair lives in two of the three return
    /// arrays: those of the steps, or, for `bezout_coefficients`, the shifted operand, at most `n`
    /// limbs, and the scratch of its product, `n + low_product_need(n, t)` for Mulders' low product
    /// of `n` limbs, then the shifted divisor and the scratch of Hensel's division. It saturates.
    const fn extended_gcd_need(la: usize, lb: usize, t: Thresholds) -> usize {
      if la == 0 || lb == 0 {
        return 0;
      }
      let n = larger(la, lb);
      larger(
        gcdext_steps_need(n, t),
        n.saturating_mul(2).saturating_add(low_product_need(n, t)),
      )
    }

    /// Closed-form limb bound for `extended_gcd` in a storage of `n` limbs: zero up to 128 bits,
    /// `4 * n + 2` below the product and halves thresholds, `6 * n` below `t.gcdext_long`, and
    /// `9 * n` from there.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn extended_gcd_bound(n: usize, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n
        < smaller(
          t.karatsuba,
          smaller(t.low_product, t.division_halves.saturating_mul(2)),
        )
      {
        n.saturating_mul(4).saturating_add(2)
      } else if n < t.gcdext_long {
        n.saturating_mul(6)
      } else {
        n.saturating_mul(9)
      }
    }

    /// The arrays of the storage that `extended_gcd` declares: none up to 128 bits, five below the
    /// product and halves thresholds (`n >= 2` holds there, so `4 * n + 2 <= 5 * n`), six below
    /// `THRESHOLDS.gcdext_long`, and nine from there.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn extended_gcd_arrays(n: usize) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n
        < smaller(
          THRESHOLDS.karatsuba,
          smaller(THRESHOLDS.low_product, 2 * THRESHOLDS.division_halves),
        )
      {
        5
      } else if n < THRESHOLDS.gcdext_long {
        6
      } else {
        9
      }
    }

    /// The limbs `k` of the reconstruction of `bezout_coefficients`, from the bits of `other`, of
    /// `gcd`, of the tracked coefficient's magnitude and of `divisor`: `k = f / B + 1` for `f` the
    /// smaller of `d = other_bits - gcd_bits` and `e = other_bits + x_bits + 1 - divisor_bits`,
    /// with a negative `e` taken as zero, as `bezout_coefficients` derives. The sum reaches `2^32`
    /// at widths below it, so both bounds are in `u64`, and only the bounded result narrows: `f`
    /// is at most `d`, so `k` is at most the limbs of `other`.
    const fn reconstruction_limbs(
      other_bits: u32,
      gcd_bits: u32,
      x_bits: u32,
      divisor_bits: u32,
    ) -> usize {
      let d = other_bits as u64 - gcd_bits as u64;
      let e = (other_bits as u64 + x_bits as u64 + 1).saturating_sub(divisor_bits as u64);
      let f = if d < e { d } else { e };
      (f / Limb::BITS as u64 + 1) as usize
    }

    /// Completes `extended_gcd_in`'s pair from the coefficient that Lehmer's steps track, the one
    /// of `other`, and returns the coefficient `y` of `divisor`: `x` holds the magnitude of the
    /// tracked one in its low `divisor.len()` limbs and zeros above, and `negative` its sign. On
    /// return `x` holds that coefficient, and both are in two's complement over `N` limbs, with
    /// `gcd = other * x + divisor * y`. `gcd`, `other` and `divisor` hold their values' significant
    /// limbs, and `work` at least `other.len()` limbs. Euclid's coefficients bound `|x|` by
    /// `max(1, divisor / (2 * gcd))`, below `2^(B * divisor.len() - 1)`, so `x` takes its sign in
    /// those limbs.
    ///
    /// Where `x` is zero in all of its magnitude, `gcd = divisor * y` forces `divisor = gcd` and
    /// `y = 1`, which the function returns with `x` as it is. A truncation of `x` below `k` limbs
    /// is no such test: a nonzero coefficient can vanish modulo `2^(B * k)`.
    ///
    /// Otherwise `y = (gcd - other * x) / divisor` is an exact division, which Hensel's division
    /// computes from the low limbs up once each term loses the factor `2^c`, for `c` the trailing
    /// zeros of `gcd`, which both operands have and which leave `divisor >> c` odd. Two bounds give
    /// the length of `y`, for `bits(v)` the bits of `v`, with `2^(bits(v) - 1) <= v < 2^bits(v)`
    /// for `v > 0`:
    /// - Euclid's coefficients bound `|y|` by `max(1, other / (2 * gcd))`, and
    ///   `other / (2 * gcd) < 2^d` for `d = bits(other) - bits(gcd)`.
    /// - `|y| * divisor = |gcd - other * x|`, at most `other * (1 + |x|)` as `gcd <= other`, and
    ///   `1 + |x| <= 2^bits(|x|)`: so `|y| < 2^e`, and `y = 0` where `e <= 0`, for
    ///   `e = bits(other) + bits(|x|) + 1 - bits(divisor)`.
    ///
    /// So `|y| < 2^max(1, f)` for `f` the smaller of `d` and `e`, a negative `e` taken as zero, and
    /// `y` in two's complement takes `max(1, f) + 1` bits, which `k = f / B + 1` limbs hold, as
    /// `reconstruction_limbs` computes. As `d` is `bits(other >> c) - bits(gcd >> c)`, `k` is at
    /// most the significant limbs of `other >> c`. The product, the difference and the division run
    /// modulo `2^(B * k)`, and `y` is the integer of `k` limbs in two's complement: a short
    /// coefficient costs passes over the limbs, not a division of the operands' length. The
    /// product takes the limbs of `other` above its low zero ones, one for a power of two, and the
    /// significant limbs of the magnitude below as many: a row of limb products for each of a few,
    /// and the rectangular or Mulders' low product of `add_low_tail` for more. The product and the
    /// division take their thresholds by `fitting` in the rest of `work`.
    const fn bezout_coefficients<const N: usize, const SIGNED: bool>(
      (x, y): (&mut [Limb; N], &mut [Limb; N]),
      gcd: &[Limb],
      (other, divisor): (MagSlice<'_, SIGNED>, MagSlice<'_, SIGNED>),
      negative: bool,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let width = divisor.len();
      let x_bits = slice_bits(x.split_at(width).0);
      if x_bits == 0 {
        if divisor.is_negative() {
          let mut i = 0;
          while i < N {
            y[i] = Limb::MAX;
            i += 1;
          }
        } else {
          clear(y);
          if N > 0 {
            y[0] = 1;
          }
        }
        return;
      }
      let c = slice_trailing_zeros(gcd);
      let other_bits = other.bit_length();
      let k = reconstruction_limbs(other_bits, slice_bits(gcd), x_bits, divisor.bit_length());
      // `(gcd - other * x) >> c` modulo `2^(B * k)`, into `y[..k]`.
      {
        let (shifted, scratch) = work.split_at_mut(k);
        shift_right_mag(shifted, other, c);
        let (low, _) = y.split_at_mut(k);
        shift_right_padded(low, gcd, c);
        // The product has the low zero limbs of its operand, and starts above them.
        let zeros = zero_limbs(shifted);
        let len = k - zeros;
        let sn = slice_significant(x.split_at(len).0);
        if sn > 0 {
          // `add_low_tail` adds the product: a positive coefficient, whose product comes off, takes
          // it between two negations.
          if !negative {
            negate_in_place(low);
          }
          let product_t = fitting(add_low_tail_need(len, sn, t), scratch.len(), t);
          add_low_tail(
            low.split_at_mut(zeros).1,
            x.split_at(len).0,
            sn,
            shifted.split_at(zeros).1,
            scratch,
            product_t,
          );
          if !negative {
            negate_in_place(low);
          }
        }
      }
      {
        let (shifted, scratch) = work.split_at_mut(k);
        shift_right_mag(shifted, divisor, c);
        let dk = slice_significant(shifted);
        debug_assert!(
          dk >= 1 && shifted[0] & 1 == 1,
          "the shifted divisor is not odd"
        );
        let inverse = inverse_of_odd_limb(shifted[0]);
        let division_t = fitting(exact_divide_need(k, dk, t), scratch.len(), t);
        exact_divide_halves(
          y.split_at_mut(k).0,
          shifted.split_at(dk).0,
          inverse,
          scratch,
          division_t,
        );
      }
      if divisor.is_negative() {
        negate_in_place(y.split_at_mut(k).0);
      }
      sign_fill(y, k);
      if negative != other.is_negative() {
        negate_in_place(x.split_at_mut(width).0);
      }
      sign_fill(x, width);
    }

    /// `acc += ap * bp` for nonzero trimmed factors and a sum that fits `acc`: the product in
    /// `work`, at the thresholds that `fitting` finds for the rest of it, or, where `work` does not
    /// hold the product, a row at a time into `acc`.
    const fn add_product(
      acc: &mut [Limb],
      ap: &[Limb],
      bp: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let len = ap.len() + bp.len();
      if len <= work.len() {
        let (product, scratch) = work.split_at_mut(len);
        let product_t = fitting(multiply_need(ap.len(), bp.len(), t), scratch.len(), t);
        multiply(product, ap, bp, scratch, product_t);
        debug_assert!(
          slice_significant(product) <= acc.len(),
          "the product passes the limbs of the sum"
        );
        let carry = add_assign(acc, product.split_at(smaller(len, acc.len())).0);
        debug_assert!(!carry, "the sum passes its limbs");
      } else {
        let mut i = 0;
        while i < ap.len() {
          let carry = mul_limb_add(part_mut(acc, i, bp.len()), bp, ap[i]);
          let over = increment(acc.split_at_mut(i + bp.len()).1, carry);
          debug_assert!(!over, "the sum passes its limbs");
          i += 1;
        }
      }
    }

    /// Whether the steps of the extended greatest common divisor of `lhs` and `rhs`, neither zero,
    /// track the coefficient of `lhs`, and `bezout_coefficients` derives that of `rhs`, or the
    /// other way round. The derived one is a quotient by its operand, which has to be odd once it
    /// loses the trailing zeros of the greatest common divisor: it has no more of them than the
    /// other operand.
    const fn tracks_lhs<const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
    ) -> bool {
      slice_trailing_zeros(rhs.limbs) <= slice_trailing_zeros(lhs.limbs)
    }

    /// A division step on the values of `a[..an]` and `b[..bn]`, trimmed, the first at least the
    /// second and neither zero, with their magnitudes in `x` and `y`, both zero from limb `len` up,
    /// as `extended_gcd_steps` takes them all: replaces the values with the second one and the
    /// remainder, and the magnitudes with the second one and `x + q * y`, for `q` the quotient, or
    /// with `x` as it is where the remainder is zero. Returns the new `an`, `bn` and `len`. The
    /// quotient takes `an - bn + 1` limbs of `step_work`, and the scratch of the halves and the
    /// product of the cosequence take the rest, where they fit it.
    const fn div_step_with_cosequence(
      a: &mut [Limb],
      b: &mut [Limb],
      (an, bn, mut len): (usize, usize, usize),
      x: &mut [Limb],
      y: &mut [Limb],
      step_work: &mut [Limb],
      t: Thresholds,
    ) -> (usize, usize, usize) {
      let width = x.len();
      let (qp, rest) = step_work.split_at_mut(an - bn + 1);
      let (an, bn, qn) = div_rem_step_into_qp(qp, a, an, b, bn, rest, t);
      let sn = slice_significant(y.split_at(len).0);
      // A remainder of zero ends the steps, and nothing reads its magnitude.
      if sn > 0 && bn > 0 {
        // `q * y` is at most the next magnitude `x + q * y`, below `2^(B * width)`, and a quotient
        // of `qn` limbs times a magnitude of `sn` is at least `2^(B * (qn + sn - 2))`: the product
        // takes at most `width + 1` limbs, the top one zero.
        debug_assert!(qn + sn <= width + 1, "cosequence product exceeds its width");
        add_product(x, qp.split_at(qn).0, y.split_at(sn).0, rest, t);
        // The sum has at most a limb more than the longer of its terms. The magnitudes ascend after
        // a step of Euclid's algorithm, but a half-GCD step can leave `x` the longer.
        let most = larger(len, qn + sn) + 1;
        len = slice_significant(x.split_at(smaller(most, width)).0);
      }
      swap_low(x, y, len);
      (an, bn, len)
    }

    /// The steps that come before those of `extended_gcd_steps`, on the same values and
    /// magnitudes, while the first value has at least `t.gcdext_long` limbs: a half-GCD step
    /// reduces the values by the matrix that `hgcd` finds for their top limbs, half of them at the
    /// first step and two thirds after, and takes the magnitudes along by the same matrix, and
    /// where `hgcd` finds none, a division step does both. Returns the lengths that are left for
    /// `extended_gcd_steps`, the second 0 where the first value is the divisor, and whether the
    /// count of the steps of Euclid's algorithm is even.
    ///
    /// The matrix `m` has no negative entry and determinant one, `(a; b) = m * (a'; b')`, so that
    /// `x * b + y * a` stays the other operand and `x` and `y` still have as many limbs as it has.
    /// Two equal values end in the order that Euclid's algorithm leaves them, which the matrix
    /// tells: only its coefficients have the bounds of `bezout_coefficients`. Requires `an` limbs
    /// of `a` and of `b`, zero above the second value, and `coseq_hgcd_step_need_upto` of
    /// `step_work` for the larger of `an` and the limbs of `x`.
    const fn extended_gcd_long_steps(
      a: &mut [Limb],
      b: &mut [Limb],
      (mut an, mut bn, mut len): (usize, usize, usize),
      x: &mut [Limb],
      y: &mut [Limb],
      step_work: &mut [Limb],
      t: Thresholds,
    ) -> ((usize, usize, usize), bool) {
      let mut even = true;
      let mut first = true;
      while bn > 0 && an >= t.gcdext_long {
        let p = if first { an / 2 } else { an / 3 };
        first = false;
        let m = an - p;
        // `hgcd` stops above `m / 2 + 1` limbs, so a shorter top part leaves it nothing to do.
        if bn > p + m / 2 + 1 {
          let (mut mat, rest) = init_hgcd_matrix(step_work, m);
          let nn = hgcd(part_mut(a, p, m), part_mut(b, p, m), &mut mat, rest, t);
          if nn > 0 {
            let (a_low, b_low) = (a.split_at_mut(an).0, b.split_at_mut(an).0);
            let nn = hgcd_adjust(&mat, nn, a_low, b_low, p, rest, t);
            (an, bn) = (
              slice_significant(a.split_at(nn).0),
              slice_significant(b.split_at(nn).0),
            );
            // Each new magnitude is the sum of two products by entries of the matrix.
            let grown = smaller(len + mat.n + 1, x.len());
            let (x_low, y_low) = (x.split_at_mut(grown).0, y.split_at_mut(grown).0);
            apply_matrix_cosequence(x_low, y_low, &mat, rest, t);
            len = larger(slice_significant(x_low), slice_significant(y_low));
            let swap = match cmp_slices(a.split_at(an).0, b.split_at(bn).0) {
              Ordering::Greater => false,
              Ordering::Less => true,
              Ordering::Equal => matrix_col0_gt_col1(&mat),
            };
            if swap {
              // The adjustment leaves zeros above both values.
              swap_low(a, b, larger(an, bn));
              (an, bn) = (bn, an);
              swap_low(x, y, len);
              even = !even;
            }
            continue;
          }
        }
        (an, bn, len) = div_step_with_cosequence(a, b, (an, bn, len), x, y, step_work, t);
        even = !even;
      }
      ((an, bn, len), even)
    }

    /// The steps of `gcd_steps` with the cosequence of the coefficients of one operand, the tracked
    /// one, whose magnitudes for the values of `a` and `b` are in `x` and `y`, both zero from limb
    /// `len` up: at the start 1 and 0 where that operand is in `a`, and 0 and 1 where it is in `b`.
    /// Leaves the greatest common divisor in the low limbs of `a` and the magnitude of its
    /// coefficient in `x`, and returns the count of the divisor's limbs and whether that of the
    /// steps is even: the coefficient of the operand that was in `a` is negative after an odd
    /// count, and that of the other after an even one.
    ///
    /// Each step keeps `x * b + y * a` equal to the other operand, for `a` and `b` the two values,
    /// so that each magnitude is at most that operand over a remainder (Euclid's cofactor bound,
    /// `|s_i| <= untracked / r_(i - 1)`): `x` and `y` have as many limbs as it has. The magnitudes
    /// grow from one limb, and each step runs over the limbs that they have reached, which stay few
    /// where the greatest common divisor is long. A division step takes `step_work` as
    /// `div_step_with_cosequence` does.
    const fn extended_gcd_steps(
      a: &mut [Limb],
      b: &mut [Limb],
      (mut an, mut bn, mut len): (usize, usize, usize),
      x: &mut [Limb],
      y: &mut [Limb],
      step_work: &mut [Limb],
      t: Thresholds,
    ) -> (usize, bool) {
      let width = x.len();
      let mut even = true;
      while bn > 0 {
        let top_a = slice_bits(a.split_at(an).0) - 1;
        let m = if top_a < 128 {
          simulate(
            slice_to_u128(a.split_at(an).0),
            slice_to_u128(b.split_at(bn).0),
            true,
          )
        } else {
          let offset = top_a - 127;
          simulate(
            window(a.split_at(an).0, offset),
            window(b.split_at(bn).0, offset),
            false,
          )
        };
        if m.steps > 0 {
          (an, bn) = apply_batch(a, b, (an, bn), m);
          let grown = smaller(len + BATCH_GROWTH, width);
          let (x_low, y_low) = (x.split_at_mut(grown).0, y.split_at_mut(grown).0);
          apply_cosequence(x_low, y_low, m);
          len = larger(slice_significant(x_low), slice_significant(y_low));
          if m.steps & 1 == 1 {
            even = !even;
          }
        } else {
          (an, bn, len) = div_step_with_cosequence(a, b, (an, bn, len), x, y, step_work, t);
          even = !even;
        }
      }
      (an, even)
    }

    /// Extended greatest common divisor `(gcd, x, y)` of nonzero trimmed `lhs` and `rhs`, the
    /// divisor times `2^(B * at)`, with `x` and `y` in two's complement over `N` limbs, written
    /// into disjoint zeroed destinations `(gcd, x, y)` using `work` of at least
    /// `extended_gcd_need(lhs.len(), rhs.len(), t)` limbs: tracks one cosequence through the
    /// half-GCD steps, where `LONG`, and Lehmer's reduction, and derives the second coefficient by
    /// `bezout_coefficients`. Requires both operands, `at` limbs up, to fit `N` limbs.
    const fn extended_gcd_body<const N: usize, const LONG: bool, const SIGNED: bool>(
      (gcd, x, y): (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let (la, lb) = (lhs.len(), rhs.len());
      debug_assert!(
        la >= 1 && lb >= 1 && work.len() >= extended_gcd_need(la, lb, t),
        "the working space is short"
      );
      let n = larger(la, lb);
      let track_lhs = tracks_lhs(lhs, rhs);
      let (other, divisor, tracked, derived) = if track_lhs {
        (lhs, rhs, x, y)
      } else {
        (rhs, lhs, y, x)
      };
      let width = divisor.len();
      let (gn, negative) = {
        let (a, rest) = work.split_at_mut(n + 1);
        let (b, step_work) = rest.split_at_mut(n);
        let ((an, bn), in_order) = load_ordered(a, b, other, divisor);
        if in_order {
          tracked[0] = 1;
        } else {
          derived[0] = 1;
        }
        let (tx, ty) = (
          tracked.split_at_mut(width).0,
          derived.split_at_mut(width).0,
        );
        let mut lens = (an, bn, 1);
        let mut long_even = true;
        if LONG {
          (lens, long_even) = extended_gcd_long_steps(a, b, lens, tx, ty, step_work, t);
        }
        let (gn, even) = extended_gcd_steps(a, b, lens, tx, ty, step_work, t);
        shift_right_padded(part_mut(gcd, at, gn), a, 0);
        // The count of all the steps is even where both counts have one parity.
        (gn, in_order != (even == long_even))
      };
      let divided = part(gcd, at, gn);
      bezout_coefficients(
        (tracked, derived),
        divided,
        (other, divisor),
        negative,
        work,
        t,
      );
    }

    /// `extended_gcd_body` with the half-GCD steps where the storage holds values of
    /// `THRESHOLDS.gcdext_long` limbs, from which `extended_gcd` takes them: a narrower one
    /// compiles none of their code.
    const fn extended_gcd_in<const N: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      if const { N >= THRESHOLDS.gcdext_long } {
        extended_gcd_body::<N, true, SIGNED>(out, lhs, rhs, at, work, t);
      } else {
        extended_gcd_body::<N, false, SIGNED>(out, lhs, rhs, at, work, t);
      }
    }

    /// `extended_gcd_in` with the local buffer alone, kept in its own frame so short operands do
    /// not reserve full-width scratch.
    #[inline(never)]
    const fn extended_gcd_local<const N: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      need: usize,
      t: Thresholds,
    ) {
      let mut local: [Limb; LOCAL_LIMBS] = [0; LOCAL_LIMBS];
      let (work, _) = local.split_at_mut(need);
      extended_gcd_in(out, lhs, rhs, at, work, t);
    }

    /// `extended_gcd_in` with `K` arrays of the storage as its working space, kept in its own
    /// frame so short operands taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn extended_gcd_on_arrays<const N: usize, const K: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
      t: Thresholds,
    ) {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      extended_gcd_in(out, lhs, rhs, at, work.as_flattened_mut(), t);
    }

    /// `extended_gcd_in` with `K` arrays of the storage as its working space, or, in a storage
    /// whose arrays hold more than the local buffer, with that buffer for operands whose need it
    /// holds. `extended_gcd` checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn extended_gcd_on<const N: usize, const K: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      if const { K.saturating_mul(N) > LOCAL_LIMBS } {
        let need = extended_gcd_need(lhs.len(), rhs.len(), THRESHOLDS);
        if need <= LOCAL_LIMBS {
          extended_gcd_local(out, lhs, rhs, at, need, THRESHOLDS);
          return;
        }
      }
      extended_gcd_on_arrays::<N, K, SIGNED>(out, lhs, rhs, at, THRESHOLDS);
    }

    /// The extended greatest common divisor of nonzero trimmed `lhs` and `rhs`, the divisor times
    /// `2^(B * at)`, written into disjoint zeroed destinations `(gcd, x, y)` where no object of
    /// more than one array of the storage is declared: `extended_gcd_in` with the two values and
    /// the working space of a division step, which `bezout_coefficients` takes after the steps, in
    /// an array each.
    #[inline(never)]
    const fn extended_gcd_single_arrays<const N: usize, const SIGNED: bool>(
      (gcd, x, y): (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      let track_lhs = tracks_lhs(lhs, rhs);
      let (other, divisor, tracked, derived) = if track_lhs {
        (lhs, rhs, x, y)
      } else {
        (rhs, lhs, y, x)
      };
      let width = divisor.len();
      let (mut a, mut b, mut work) = ([0; N], [0; N], [0; N]);
      let ((an, bn), in_order) = load_ordered(&mut a, &mut b, other, divisor);
      if in_order {
        tracked[0] = 1;
      } else {
        derived[0] = 1;
      }
      let (gn, even) = extended_gcd_steps(
        &mut a,
        &mut b,
        (an, bn, 1),
        tracked.split_at_mut(width).0,
        derived.split_at_mut(width).0,
        &mut work,
        THRESHOLDS,
      );
      shift_right_padded(part_mut(gcd, at, gn), &a, 0);
      bezout_coefficients(
        (tracked, derived),
        a.split_at(gn).0,
        (other, divisor),
        in_order != even,
        &mut work,
        THRESHOLDS,
      );
    }

    /// `extended_gcd_in` where no arrays of the storage are declared: in the local buffer at
    /// `THRESHOLDS` where it holds the need, then at `PLAIN`, and otherwise in single arrays of the
    /// storage.
    const fn extended_gcd_bounded<const N: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      let need = extended_gcd_need(lhs.len(), rhs.len(), THRESHOLDS);
      if need <= LOCAL_LIMBS {
        extended_gcd_local(out, lhs, rhs, at, need, THRESHOLDS);
        return;
      }
      let plain_need = extended_gcd_need(lhs.len(), rhs.len(), PLAIN);
      if plain_need <= LOCAL_LIMBS {
        extended_gcd_local(out, lhs, rhs, at, plain_need, PLAIN);
        return;
      }
      extended_gcd_single_arrays(out, lhs, rhs, at);
    }

    /// Stack dispatch for `extended_gcd` into disjoint zeroed destinations on nonzero trimmed
    /// magnitudes above 128 bits.
    const fn extended_gcd_stack_into<const N: usize, const SIGNED: bool>(
      out: (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      at: usize,
    ) {
      #[cfg(target_pointer_width = "16")]
      {
        extended_gcd_bounded(out, lhs, rhs, at);
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The one check of the working space, as in `Division::on_stack`. The `9`, the `6` and the
        // `5` of the calls are `extended_gcd_arrays(N)`.
        const {
          assert!(extended_gcd_bound(N, THRESHOLDS) <= extended_gcd_arrays(N).saturating_mul(N))
        };
        if const { !arrays_fit_object(extended_gcd_arrays(N), N) } {
          extended_gcd_bounded(out, lhs, rhs, at);
        } else if const { extended_gcd_arrays(N) == 9 } {
          extended_gcd_on::<N, 9, SIGNED>(out, lhs, rhs, at);
        } else if const { extended_gcd_arrays(N) == 6 } {
          extended_gcd_on::<N, 6, SIGNED>(out, lhs, rhs, at);
        } else {
          extended_gcd_on::<N, 5, SIGNED>(out, lhs, rhs, at);
        }
      }
    }

    /// Applies the operand signs to the Bézout coefficients of a signed call in place.
    #[inline]
    const fn finish_signed_bezout<const N: usize, const SIGNED: bool>(
      x: &mut [Limb; N],
      y: &mut [Limb; N],
      a_neg: bool,
      b_neg: bool,
    ) {
      if SIGNED {
        if a_neg {
          negate_in_place(x);
        }
        if b_neg {
          negate_in_place(y);
        }
      }
    }

    /// Extended greatest common divisor `(gcd, x, y)` of `lhs` and `rhs`, with `x` and `y` in
    /// two's complement over `N` limbs satisfying `gcd = lhs * x + rhs * y` (and `(0, 0, 0)` when
    /// both operands are zero). Requires `B * N >= 2` when either operand is nonzero. Operands of
    /// more than 128 bits take working space that this function declares: five arrays of the
    /// storage, six from the thresholds of the products and of the division by halves, or nine from
    /// that of the half-GCD steps, or a local buffer for short operands of a wide storage.
    pub(crate) const fn extended_gcd<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N], [Limb; N]) {
      let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
      if la == 0 && lb == 0 {
        return ([0; N], [0; N], [0; N]);
      }
      if lb == 0 {
        return (*lhs, one(), [0; N]);
      }
      if la == 0 {
        return (*rhs, [0; N], one());
      }
      if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
        return extended_gcd_u128(a, b);
      }
      let (mut gcd, mut x, mut y) = ([0; N], [0; N], [0; N]);
      let at = common_zero_limbs(lhs, rhs);
      let (a, b) = (
        MagSlice::<false>::plain(part(lhs, at, la - at)),
        MagSlice::<false>::plain(part(rhs, at, lb - at)),
      );
      extended_gcd_stack_into((&mut gcd, &mut x, &mut y), a, b, at);
      (gcd, x, y)
    }

    /// Extended greatest common divisor `(gcd, x, y)` of `lhs` and `rhs`, placing working space
    /// according to `place`.
    #[inline]
    pub(crate) fn extended_gcd_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], [Limb; N], [Limb; N]) {
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      {
        let _ = place;
        extended_gcd(lhs, rhs)
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        if !place.is_heap() || const { !spills(extended_gcd_arrays(N), N) } {
          return extended_gcd(lhs, rhs);
        }
        let (la, lb) = (significant_limbs(lhs), significant_limbs(rhs));
        if la == 0 && lb == 0 {
          return ([0; N], [0; N], [0; N]);
        }
        if lb == 0 {
          return (*lhs, one(), [0; N]);
        }
        if la == 0 {
          return (*rhs, [0; N], one());
        }
        if let ((a, true), (b, true)) = (low_u128(lhs, 0), low_u128(rhs, 0)) {
          return extended_gcd_u128(a, b);
        }
        const {
          assert!(extended_gcd_bound(N, THRESHOLDS) <= extended_gcd_arrays(N).saturating_mul(N))
        };
        let at = common_zero_limbs(lhs, rhs);
        let (a, b) = (
          MagSlice::<false>::plain(part(lhs, at, la - at)),
          MagSlice::<false>::plain(part(rhs, at, lb - at)),
        );
        let need = extended_gcd_need(a.len(), b.len(), THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          let (mut gcd, mut x, mut y) = ([0; N], [0; N], [0; N]);
          with_work(need, |work| {
            extended_gcd_in((&mut gcd, &mut x, &mut y), a, b, at, work, THRESHOLDS);
          });
          return (gcd, x, y);
        }
        extended_gcd(lhs, rhs)
      }
    }

    /// Extended greatest common divisor of `lhs` and `rhs` written directly into disjoint
    /// destinations `(gcd, x, y)` (already zeroed when `ZEROED` holds), reading signed magnitudes
    /// without stack copies when `SIGNED`.
    #[inline]
    pub(crate) const fn extended_gcd_into<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      (gcd, x, y): (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) {
      if const { N == 1 } {
        let raw_a = lhs[0];
        let raw_b = rhs[0];
        let a_neg = SIGNED && (raw_a >> (Limb::BITS - 1)) != 0;
        let b_neg = SIGNED && (raw_b >> (Limb::BITS - 1)) != 0;
        let a = (if a_neg { raw_a.wrapping_neg() } else { raw_a }) as u128;
        let b = (if b_neg { raw_b.wrapping_neg() } else { raw_b }) as u128;
        let (g, s0, t0, even) = extended_gcd_u128_raw(a, b);
        gcd[0] = g as Limb;
        let x0 = s0 as Limb;
        let y0 = t0 as Limb;
        x[0] = if (!even) != a_neg {
          x0.wrapping_neg()
        } else {
          x0
        };
        y[0] = if even != b_neg {
          y0.wrapping_neg()
        } else {
          y0
        };
        return;
      }
      let (a, b) = (mag_view::<N, SIGNED>(lhs), mag_view::<N, SIGNED>(rhs));
      if a.is_zero() && b.is_zero() {
        if !ZEROED {
          clear(gcd);
          clear(x);
          clear(y);
        }
        return;
      }
      if b.is_zero() {
        if ZEROED {
          a.copy_into(gcd.split_at_mut(a.len()).0);
        } else {
          a.write_into(gcd);
          clear(x);
          clear(y);
        }
        if N > 0 {
          x[0] = 1;
        }
        finish_signed_bezout::<N, SIGNED>(x, y, a.is_negative(), false);
        return;
      }
      if a.is_zero() {
        if ZEROED {
          b.copy_into(gcd.split_at_mut(b.len()).0);
        } else {
          b.write_into(gcd);
          clear(x);
          clear(y);
        }
        if N > 0 {
          y[0] = 1;
        }
        finish_signed_bezout::<N, SIGNED>(x, y, false, b.is_negative());
        return;
      }
      if a.fits_u128() && b.fits_u128() {
        extended_gcd_u128_into::<N, ZEROED>((gcd, x, y), a.to_u128(), b.to_u128());
        finish_signed_bezout::<N, SIGNED>(x, y, a.is_negative(), b.is_negative());
        return;
      }
      if !ZEROED {
        clear(gcd);
        clear(x);
        clear(y);
      }
      let at = common_zero_limbs(a.limbs, b.limbs);
      let (a_trim, b_trim) = (a.drop_low_zeros(at), b.drop_low_zeros(at));
      extended_gcd_stack_into((gcd, x, y), a_trim, b_trim, at);
    }

    /// Extended greatest common divisor of `lhs` and `rhs` written directly into disjoint
    /// destinations `(gcd, x, y)` (already zeroed when `ZEROED` holds), placing working space
    /// according to `place`.
    #[inline]
    pub(crate) fn extended_gcd_into_at<const N: usize, const SIGNED: bool, const ZEROED: bool>(
      (gcd, x, y): (&mut [Limb; N], &mut [Limb; N], &mut [Limb; N]),
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) {
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      {
        let _ = place;
        extended_gcd_into::<N, SIGNED, ZEROED>((gcd, x, y), lhs, rhs);
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      {
        if !place.is_heap() || const { !spills(extended_gcd_arrays(N), N) } {
          extended_gcd_into::<N, SIGNED, ZEROED>((gcd, x, y), lhs, rhs);
          return;
        }
        let (a, b) = (mag_view::<N, SIGNED>(lhs), mag_view::<N, SIGNED>(rhs));
        if a.is_zero() && b.is_zero() {
          if !ZEROED {
            clear(gcd);
            clear(x);
            clear(y);
          }
          return;
        }
        if b.is_zero() {
          if ZEROED {
            a.copy_into(gcd.split_at_mut(a.len()).0);
          } else {
            a.write_into(gcd);
            clear(x);
            clear(y);
          }
          if N > 0 {
            x[0] = 1;
          }
          finish_signed_bezout::<N, SIGNED>(x, y, a.is_negative(), false);
          return;
        }
        if a.is_zero() {
          if ZEROED {
            b.copy_into(gcd.split_at_mut(b.len()).0);
          } else {
            b.write_into(gcd);
            clear(x);
            clear(y);
          }
          if N > 0 {
            y[0] = 1;
          }
          finish_signed_bezout::<N, SIGNED>(x, y, false, b.is_negative());
          return;
        }
        if a.fits_u128() && b.fits_u128() {
          extended_gcd_u128_into::<N, ZEROED>((gcd, x, y), a.to_u128(), b.to_u128());
          finish_signed_bezout::<N, SIGNED>(x, y, a.is_negative(), b.is_negative());
          return;
        }
        if !ZEROED {
          clear(gcd);
          clear(x);
          clear(y);
        }
        let at = common_zero_limbs(a.limbs, b.limbs);
        let (a_trim, b_trim) = (a.drop_low_zeros(at), b.drop_low_zeros(at));
        const {
          assert!(extended_gcd_bound(N, THRESHOLDS) <= extended_gcd_arrays(N).saturating_mul(N))
        };
        let need = extended_gcd_need(a_trim.len(), b_trim.len(), THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          with_work(need, |work| {
            extended_gcd_in((gcd, x, y), a_trim, b_trim, at, work, THRESHOLDS);
          });
          return;
        }
        extended_gcd_stack_into((gcd, x, y), a_trim, b_trim, at);
      }
    }

    $crate::int::limb_layer::division_rows!(self, false);

    /// Every multiple of zero is zero. A nonzero divisor needs no result arrays.
    pub(crate) const fn is_multiple_of<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> bool {
      if const { N * LIMB_BYTES <= 64 } {
        return match small_into::<N, false, false, false>(
          &mut [0; N],
          &mut [0; N],
          lhs,
          rhs,
          0,
          DivMode::Truncate,
        ) {
          Ok(flags) => flags.exact,
          Err(_) => is_zero(lhs),
        };
      }
      match division_plan::<N, false>(lhs, rhs, 0) {
        Ok(plan) => {
          division_into::<N, false, true>(None, None, lhs, rhs, plan, DivMode::Truncate).exact
        }
        Err(_) => is_zero(lhs),
      }
    }

    #[inline]
    pub(crate) fn is_multiple_of_at<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N], place: Work,
    ) -> bool {
      if uses_small_division::<N>(place) {
        return match small_into::<N, false, false, false>(
          &mut [0; N],
          &mut [0; N],
          lhs,
          rhs,
          0,
          DivMode::Truncate,
        ) {
          Ok(flags) => flags.exact,
          Err(_) => is_zero(lhs),
        };
      }
      match division_plan::<N, false>(lhs, rhs, 0) {
        Ok(plan) => {
          division_into_at::<N, false, true>(None, None, lhs, rhs, plan, DivMode::Truncate, place)
            .exact
        }
        Err(_) => is_zero(lhs),
      }
    }

    /// The inverse of the odd limb `d` modulo `2^B`: the limb `x` with `d * x = 1` modulo `2^B`.
    const fn inverse_of_odd_limb(d: Limb) -> Limb {
      // `3d xor 2` is the inverse modulo `2^5` of every odd `d`, and each step of Newton's
      // iteration doubles the number of low bits that are right.
      let mut inverse = d.wrapping_mul(3) ^ 2;
      let mut right = 5;
      while right < Limb::BITS {
        inverse = inverse.wrapping_mul(Limb::wrapping_sub(2, d.wrapping_mul(inverse)));
        right *= 2;
      }
      inverse
    }

    /// Writes the `out.len()` limbs of `value` from limb `at` on, shifted right by `shift` bits,
    /// to `out`: the low bits of each limb above come down into the one below, and beyond `value`
    /// there are none. Requires `shift < B` and `at + out.len() <= value.len()`.
    const fn shift_right_into(out: &mut [Limb], value: &[Limb], at: usize, shift: u32) {
      let mut i = 0;
      while i < out.len() {
        out[i] = value[at + i] >> shift;
        // A shift of zero takes no bits from the limb above, and the shift by `B` bits would
        // overflow.
        if shift > 0 && at + i + 1 < value.len() {
          out[i] |= value[at + i + 1] << (Limb::BITS - shift);
        }
        i += 1;
      }
    }

    /// The significant limbs of `value >> shift`, computed without the shift, and without `B * N`,
    /// which a 16-bit `usize` does not hold at the widest storages.
    const fn shifted_limbs(value: MagSlice<'_, true>, shift: u32) -> usize {
      let len = value.len();
      let (at, bits) = ((shift / Limb::BITS) as usize, shift % Limb::BITS);
      if len <= at {
        0
      } else if value.limb(len - 1) >> bits != 0 {
        len - at
      } else {
        len - at - 1
      }
    }

    /// Divides `np` by `dp` modulo `2^(B * np.len())` in place, leaving the quotient in `np`: each
    /// step finds the limb that clears the lowest limb of what remains, from `dp[0]` odd and its
    /// inverse modulo `2^B`. Requires `1 <= dp.len() <= np.len()`.
    const fn exact_divide_schoolbook(np: &mut [Limb], dp: &[Limb], inverse: Limb) {
      let (n, m) = (np.len(), dp.len());
      debug_assert!(
        m >= 1 && m <= n && dp[0] & 1 == 1 && dp[0].wrapping_mul(inverse) == 1,
        "invalid exact schoolbook arguments"
      );
      let mut i = 0;
      while i < n {
        let q = np[i].wrapping_mul(inverse);
        // The limbs from `n` up take no part in the quotient, and the last step writes straight to
        // `np[n - 1]`.
        if i + 1 < n {
          let len = smaller(m, n - i);
          let mut carry = submul_limb(np, i, dp, len, q);
          let mut k = i + len;
          while k < n && carry != 0 {
            let (difference, borrow) = np[k].overflowing_sub(carry);
            np[k] = difference;
            carry = borrow as Limb;
            k += 1;
          }
          debug_assert!(np[i] == 0, "Hensel step did not clear the limb");
        }
        np[i] = q;
        i += 1;
      }
    }

    /// Divides the `2 * n` limbs of `np` by the `n` limbs of `dp` from the low end, in place: the
    /// quotient modulo `2^(B * n)` takes `np[..n]`, and `np[n..]` becomes the limbs of
    /// `(np - quotient * dp) / 2^(B * n)`, whose borrow out of the top limb is returned (GMP's
    /// `mpn_sbpi1_bdiv_qr`). `dp[0]` is odd, with `inverse` its inverse modulo `2^B`.
    const fn exact_divide_qr_schoolbook(np: &mut [Limb], dp: &[Limb], inverse: Limb) -> Limb {
      let n = dp.len();
      debug_assert!(
        n >= 1 && np.len() == 2 * n && dp[0].wrapping_mul(inverse) == 1,
        "invalid exact schoolbook arguments"
      );
      let mut owed: Limb = 0;
      let mut i = 0;
      while i < n {
        let q = np[i].wrapping_mul(inverse);
        let high = submul_limb(np, i, dp, n, q);
        debug_assert!(np[i] == 0, "Hensel step did not clear the limb");
        // The step's high limb and the borrow of the step before come off the limb above the
        // window, and at most one of the two subtractions borrows.
        let (difference, first) = np[i + n].overflowing_sub(high);
        let (difference, second) = difference.overflowing_sub(owed);
        np[i + n] = difference;
        owed = (first || second) as Limb;
        np[i] = q;
        i += 1;
      }
      owed
    }

    /// `exact_divide_qr_schoolbook` by halves from `t.division_halves` limbs (GMP's
    /// `mpn_dcpi1_bdiv_qr_n`): the quotient's low half from the low limbs, its product by the
    /// divisor's other limbs taken off the rest, and the same for the high half. Returns the borrow
    /// out of the top limb, the sum of its four subtractions' borrows, and requires `scratch` to
    /// hold at least `exact_divide_qr_need(dp.len(), t)` limbs.
    const fn exact_divide_qr(
      np: &mut [Limb],
      dp: &[Limb],
      inverse: Limb,
      scratch: &mut [Limb],
      t: Thresholds,
    ) -> Limb {
      let n = dp.len();
      debug_assert!(n >= 1 && np.len() == 2 * n, "invalid Hensel halves lengths");
      if n < t.division_halves || n < 2 {
        return exact_divide_qr_schoolbook(np, dp, inverse);
      }
      let lo = n / 2;
      let hi = n - lo;
      let owed = exact_divide_qr(
        np.split_at_mut(2 * lo).0,
        dp.split_at(lo).0,
        inverse,
        scratch,
        t,
      );
      let mut out;
      {
        let (tp, rest) = scratch.split_at_mut(n);
        let (quotient, above) = np.split_at_mut(lo);
        multiply(tp, quotient, dp.split_at(lo).1, rest, t);
        out = sub_assign(above, tp) as Limb;
        out += sub_assign(above.split_at_mut(lo).1, &[owed]) as Limb;
      }
      let owed = exact_divide_qr(
        part_mut(np, lo, 2 * hi),
        dp.split_at(hi).0,
        inverse,
        scratch,
        t,
      );
      {
        let (tp, rest) = scratch.split_at_mut(n);
        let (low, above) = np.split_at_mut(n);
        multiply(tp, low.split_at(lo).1, dp.split_at(hi).1, rest, t);
        out += sub_assign(above, tp) as Limb;
        out += sub_assign(above.split_at_mut(hi).1, &[owed]) as Limb;
      }
      out
    }

    /// At least the scratch limbs that `exact_divide_qr` touches for a divisor of `n` limbs.
    const fn exact_divide_qr_need(n: usize, t: Thresholds) -> usize {
      if n < t.division_halves || n < 2 {
        0
      } else {
        let lo = n / 2;
        let hi = n - lo;
        larger(
          larger(exact_divide_qr_need(lo, t), exact_divide_qr_need(hi, t)),
          n.saturating_add(multiply_need(hi, lo, t)),
        )
      }
    }

    /// Divides `np` by `dp` modulo `2^(B * np.len())` in place, leaving the quotient in `np`, where
    /// `dp[0]` is odd with `inverse` its inverse modulo `2^B`. From a quotient and a divisor of
    /// `t.hensel_halves` limbs each it divides by halves (GMP's `mpn_dcpi1_bdiv_q`): blocks of the
    /// divisor's length, each leaving the remainder that the next one divides, a shorter block of
    /// the limbs that remain below the last `dp.len()`, and the last block's quotient alone.
    /// Requires `1 <= dp.len() <= np.len()` and `scratch` to hold at least
    /// `exact_divide_need(np.len(), dp.len(), t)` limbs.
    const fn exact_divide_halves(
      np: &mut [Limb],
      dp: &[Limb],
      inverse: Limb,
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      let (n, m) = (np.len(), dp.len());
      debug_assert!(m >= 1 && m <= n, "invalid Hensel halves lengths");
      if n < t.hensel_halves || m < t.hensel_halves || m <= 1 {
        exact_divide_schoolbook(np, dp, inverse);
        return;
      }
      let mut off = 0;
      while n - off >= 2 * m {
        let owed = exact_divide_qr(part_mut(np, off, 2 * m), dp, inverse, scratch, t);
        // The borrow out of `np` is dropped: the division works modulo `2^(B * n)`.
        if off + 2 * m < n {
          sub_assign(part_mut(np, off + 2 * m, n - off - 2 * m), &[owed]);
        }
        off += m;
      }
      // Here `m <= n - off < 2 * m`: the limbs below the last `m` are a shorter block.
      let rest = n - off;
      if rest > m {
        let k = rest - m;
        let owed = exact_divide_qr(
          part_mut(np, off, 2 * k),
          dp.split_at(k).0,
          inverse,
          scratch,
          t,
        );
        let (tp, spare) = scratch.split_at_mut(m);
        let (quotient, above) = part_mut(np, off, rest).split_at_mut(k);
        multiply(tp, quotient, dp.split_at(k).1, spare, t);
        sub_assign(above, tp);
        sub_assign(above.split_at_mut(k).1, &[owed]);
        off += k;
      }
      // The last `m` limbs need the quotient alone (GMP's `mpn_dcpi1_bdiv_q_n`): the low half with
      // its remainder, and of its product by the divisor's other limbs only the limbs below the
      // top.
      let mut len = m;
      while len >= t.hensel_halves && len >= 2 {
        let lo = len / 2;
        let hi = len - lo;
        let owed = exact_divide_qr(
          part_mut(np, off, 2 * lo),
          dp.split_at(lo).0,
          inverse,
          scratch,
          t,
        );
        let (tp, spare) = scratch.split_at_mut(lo);
        let (quotient, above) = part_mut(np, off, len).split_at_mut(lo);
        low_product(tp, quotient, part(dp, hi, lo), spare, t);
        sub_assign(above.split_at_mut(hi - lo).1, tp);
        if lo < hi {
          mul_limb_sub(above, quotient, dp[lo]);
          sub_assign(above.split_at_mut(lo).1, &[owed]);
        }
        off += lo;
        len = hi;
      }
      exact_divide_schoolbook(part_mut(np, off, len), dp.split_at(len).0, inverse);
    }

    /// At least the scratch limbs that `exact_divide_halves` touches for a quotient of `n` limbs
    /// and a divisor of `m` limbs.
    const fn exact_divide_need(n: usize, m: usize, t: Thresholds) -> usize {
      if n < t.hensel_halves || m < t.hensel_halves || m <= 1 {
        return 0;
      }
      let mut need = 0;
      let rest = if n >= m.saturating_mul(2) {
        need = exact_divide_qr_need(m, t);
        m + n % m
      } else {
        n
      };
      if rest > m {
        let k = rest - m;
        need = larger(
          need,
          larger(
            exact_divide_qr_need(k, t),
            m.saturating_add(multiply_need(k, m - k, t)),
          ),
        );
      }
      let mut len = m;
      while len >= t.hensel_halves && len >= 2 {
        let lo = len / 2;
        need = larger(
          need,
          larger(
            exact_divide_qr_need(lo, t),
            lo.saturating_add(low_product_need(lo, t)),
          ),
        );
        len -= lo;
      }
      need
    }

    /// Shift only the low words that Hensel division reads. The dividend
    /// goes straight into its quotient even when it is negative.
    const fn shift_magnitude(out: &mut [Limb], x: MagSlice<'_, true>, at: usize, shift: u32) {
      if !x.neg {
        shift_right_into(out, x.limbs, at, shift);
        return;
      }
      let mut i = 0;
      while i < out.len() {
        out[i] = x.limb(at + i) >> shift;
        if shift != 0 && at + i + 1 < x.len() {
          out[i] |= x.limb(at + i + 1) << (Limb::BITS - shift);
        }
        i += 1;
      }
    }

    /// A negative divisor or a sub-limb shift needs the low dl limbs
    /// in work unless the divisor is scalar. Since qn + dn = nn + 1,
    /// dl = min(qn, dn) never exceeds ceil(N/2).
    const fn exact_quotient_need(qn: usize, dl: usize, copy_divisor: bool, t: Thresholds) -> usize {
      let divisor = if copy_divisor && dl >= 2 { dl } else { 0 };
      divisor.saturating_add(exact_divide_need(qn, dl, t))
    }

    /// At least the limbs that `exact_quotient_in` uses for any two values of a storage of `n`
    /// limbs: the shifted divisor, at most half the storage, below the threshold of the division
    /// by halves, and twice the storage from it. A closed form; it saturates.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn exact_quotient_bound(n: usize, t: Thresholds) -> usize {
      if n < t.hensel_halves {
        n.div_ceil(2)
      } else {
        n.saturating_mul(2)
      }
    }

    /// The arrays of the storage that `exact_quotient` declares: one, and two from the threshold of
    /// the division by halves, which hold `exact_quotient_bound`.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn exact_quotient_arrays(n: usize) -> usize {
      if n < THRESHOLDS.hensel_halves { 1 } else { 2 }
    }

    pub(crate) const fn exact_quotient<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N],
    ) -> [Limb; N] {
      exact_magnitudes(operand_view(lhs, false), operand_view(rhs, false))
    }

    pub(crate) const fn signed_exact_quotient<const N: usize>(
      lhs: &[Limb; N], rhs: &[Limb; N], bits: u32,
    ) -> [Limb; N] {
      let (a, b) = (operand_view(lhs, true), operand_view(rhs, true));
      let mut q = exact_magnitudes::<N>(a, b);
      if a.neg != b.neg {
        negate_in_place(&mut q);
      }
      extend_assign(&mut q, bits, true);
      q
    }

    /// The quotient of `lhs / rhs` when `rhs` divides `lhs`, by Hensel's division in the array
    /// that it returns, which holds the low `qn` limbs of `lhs` shifted right by `shift`, the
    /// trailing zeros of `rhs`, and becomes the quotient limb by limb. `dl` is the count of the
    /// shifted divisor's limbs that the division reads, and `work` holds at least
    /// `exact_quotient_need` limbs.
    const fn exact_quotient_in<const N: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let (at, bits) = ((shift / Limb::BITS) as usize, shift % Limb::BITS);
      debug_assert!(
        work.len() >= exact_quotient_need(qn, dl, bits != 0 || rhs.neg, t),
        "the working space is short"
      );
      let mut quotient = [0; N];
      shift_magnitude(quotient.split_at_mut(qn).0, lhs, at, bits);
      if dl == 1 {
        // A divisor of one limb is a scalar, which takes no scratch and divides in place.
        let mut divisor: [Limb; 1] = [0];
        shift_magnitude(&mut divisor, rhs, at, bits);
        if divisor[0] != 1 {
          let inverse = inverse_of_odd_limb(divisor[0]);
          exact_divide_schoolbook(quotient.split_at_mut(qn).0, &divisor, inverse);
        }
      } else if bits == 0 && !rhs.neg {
        // A shift of whole limbs needs no copy: the divisor's limbs are read where they are.
        let divisor = part(rhs.limbs, at, dl);
        let inverse = inverse_of_odd_limb(divisor[0]);
        exact_divide_halves(quotient.split_at_mut(qn).0, divisor, inverse, work, t);
      } else {
        let (divisor, scratch) = work.split_at_mut(dl);
        shift_magnitude(divisor, rhs, at, bits);
        let inverse = inverse_of_odd_limb(divisor[0]);
        exact_divide_halves(quotient.split_at_mut(qn).0, divisor, inverse, scratch, t);
      }
      quotient
    }

    /// `exact_quotient_in` with the local buffer alone, kept in its own frame so short quotients
    /// do not reserve full-width scratch.
    #[inline(never)]
    const fn exact_quotient_local<const N: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
      need: usize,
      t: Thresholds,
    ) -> [Limb; N] {
      let mut local: [Limb; LOCAL_LIMBS] = [0; LOCAL_LIMBS];
      let (work, _) = local.split_at_mut(need);
      exact_quotient_in(lhs, rhs, shift, qn, dl, work, t)
    }

    /// `exact_quotient_in` with one storage array for a bit-shifted divisor under `PLAIN`
    /// thresholds, kept in its own frame so zero-scratch and local-buffer callers never reserve
    /// `[Limb; N]`.
    #[inline(never)]
    const fn exact_quotient_plain_array<const N: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
    ) -> [Limb; N] {
      let mut work: [Limb; N] = [0; N];
      exact_quotient_in(lhs, rhs, shift, qn, dl, &mut work, PLAIN)
    }

    /// `exact_quotient_in` with `K` arrays of the storage as its working space, kept in its own
    /// frame so short quotients taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn exact_quotient_on_arrays<const N: usize, const K: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
      t: Thresholds,
    ) -> [Limb; N] {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      exact_quotient_in(lhs, rhs, shift, qn, dl, work.as_flattened_mut(), t)
    }

    /// `exact_quotient_in` with `K` arrays of the storage as its working space, or, in a storage
    /// whose arrays hold more than the local buffer, with that buffer when `need` fits.
    /// `exact_quotient` checks that `K` arrays hold every need of the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn exact_quotient_on<const N: usize, const K: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
      need: usize,
    ) -> [Limb; N] {
      if const { K.saturating_mul(N) > LOCAL_LIMBS } && need <= LOCAL_LIMBS {
        return exact_quotient_local(lhs, rhs, shift, qn, dl, need, THRESHOLDS);
      }
      exact_quotient_on_arrays::<N, K>(lhs, rhs, shift, qn, dl, THRESHOLDS)
    }

    /// `exact_quotient` for a quotient whose `need` at `THRESHOLDS` is above zero, where no arrays
    /// of the storage are declared: in the local buffer where it holds that need; otherwise at
    /// `PLAIN`, with no working space for a divisor read where it is, and for a shifted one with
    /// its copy alone, in the local buffer where it holds it and in one array otherwise.
    const fn exact_quotient_bounded<const N: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
      shift: u32,
      qn: usize,
      dl: usize,
      need: usize,
    ) -> [Limb; N] {
      if need <= LOCAL_LIMBS {
        return exact_quotient_local(lhs, rhs, shift, qn, dl, need, THRESHOLDS);
      }
      let copy_divisor = rhs.neg || shift % Limb::BITS != 0;
      if !copy_divisor || dl == 1 {
        let mut none: [Limb; 0] = [];
        return exact_quotient_in(lhs, rhs, shift, qn, dl, &mut none, PLAIN);
      }
      if dl <= LOCAL_LIMBS {
        return exact_quotient_local(lhs, rhs, shift, qn, dl, dl, PLAIN);
      }
      exact_quotient_plain_array(lhs, rhs, shift, qn, dl)
    }

    /// The quotient of `lhs / rhs` when `rhs` divides `lhs`, by Hensel's division: from the lowest
    /// limb up, each quotient limb is the one that clears the lowest limb of what remains, so
    /// nothing is estimated, normalized or corrected, and no remainder is computed. At one limb it
    /// is the limb's own division. For a pair that `rhs` does not divide, some value of `N` limbs;
    /// for a zero `rhs`, zero. The quotient is computed in place in the array that it returns, and
    /// by halves from a quotient and a divisor of 180 limbs each (90 for limbs of 128 bits).
    const fn exact_magnitudes<const N: usize>(
      lhs: MagSlice<'_, true>,
      rhs: MagSlice<'_, true>,
    ) -> [Limb; N] {
      // Both operands lose the divisor's trailing zeros, which leaves an exact quotient as it is
      // and makes the divisor odd, so that its lowest limb has an inverse modulo `2^B`.
      if rhs.is_zero() || lhs.is_zero() {
        return [0; N];
      }
      let shift = slice_trailing_zeros(rhs.limbs);
      // One limb takes the limb's own division, which costs less than the chain of dependent
      // products of the divisor's inverse. The divisor is not zero here, and for a pair that it
      // does not divide the division gives the truncated quotient.
      if N == 1 {
        let mut quotient = [0; N];
        quotient[0] = lhs.limb(0) / rhs.limb(0);
        return quotient;
      }
      let (nn, dn) = (shifted_limbs(lhs, shift), shifted_limbs(rhs, shift));
      // The divisor keeps its lowest one, so it has at least one significant limb. A dividend with
      // fewer of them is below the divisor: it is zero when the division is exact, as the quotient
      // is.
      if nn < dn {
        return [0; N];
      }
      // Quotient limb `i` depends on the limbs up to `i` of the dividend and of the divisor alone.
      let qn = nn - dn + 1;
      let dl = smaller(dn, qn);
      let copy_divisor = rhs.neg || shift % Limb::BITS != 0;
      let need = exact_quotient_need(qn, dl, copy_divisor, THRESHOLDS);
      // A quotient below the threshold of the division by halves takes no working space when its
      // divisor is read where it is: shifted by whole limbs, or of one limb.
      if need == 0 {
        let mut none: [Limb; 0] = [];
        return exact_quotient_in(lhs, rhs, shift, qn, dl, &mut none, THRESHOLDS);
      }
      #[cfg(target_pointer_width = "16")]
      {
        exact_quotient_bounded(lhs, rhs, shift, qn, dl, need)
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The two literal array counts below are the cases of exact_quotient_arrays(N).
        const {
          assert!(exact_quotient_bound(N, THRESHOLDS) <= exact_quotient_arrays(N).saturating_mul(N))
        };
        if const { !arrays_fit_object(exact_quotient_arrays(N), N) } {
          return exact_quotient_bounded(lhs, rhs, shift, qn, dl, need);
        }
        if const { exact_quotient_arrays(N) == 2 } {
          exact_quotient_on::<N, 2>(lhs, rhs, shift, qn, dl, need)
        } else {
          exact_quotient_on::<N, 1>(lhs, rhs, shift, qn, dl, need)
        }
      }
    }

    /// The quotient of `lhs / rhs` when `rhs` divides `lhs`, as [`exact_quotient`] gives it,
    /// wrapped to `bits` bits: for any other pair, a value of `bits` bits. Requires `bits <= B * N`
    /// and both values below `2^bits`.
    #[inline]
    pub(crate) const fn exact_quotient_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      let mut q = exact_quotient(lhs, rhs);
      extend_assign(&mut q, bits, false);
      q
    }

    /// Copies the limbs of `product` below `N`, up to its top nonzero one, into `value`, and
    /// returns how many it copied and whether a limb of `product` from `N` up is nonzero. Requires
    /// `value` to hold the copied limbs.
    const fn keep_low<const N: usize>(product: &[Limb], value: &mut [Limb]) -> (usize, bool) {
      let mut overflow = false;
      let mut i = N;
      while i < product.len() {
        overflow |= product[i] != 0;
        i += 1;
      }
      let mut top = smaller(product.len(), N);
      while top > 0 && product[top - 1] == 0 {
        top -= 1;
      }
      i = 0;
      while i < top {
        value[i] = product[i];
        i += 1;
      }
      (top, overflow)
    }

    /// The significant bit length of `value` with `length` significant limbs.
    const fn significant_bits<const N: usize>(value: &[Limb; N], length: usize) -> u64 {
      if length == 0 {
        0
      } else {
        (length as u64) * (Limb::BITS as u64) - (value[length - 1].leading_zeros() as u64)
      }
    }

    /// The limbs needed to hold `bits` bits, capped at `n`.
    const fn limbs_of_bits(bits: u64, n: usize) -> usize {
      if bits == u64::MAX {
        return n;
      }
      let limbs = bits.div_ceil(Limb::BITS as u64);
      if limbs >= n as u64 { n } else { limbs as usize }
    }

    /// Region lengths `(power_len, prod_len, scratch_len)` that `overflowing_pow_in` needs for a
    /// base of `bits` significant bits to the power `exp` in a storage of `n` limbs, by the bit
    /// lengths of its run from the exponent's top bit: the power so far is squared for each lower
    /// bit and multiplied by the base where the bit is set. The base is read where it is. The last
    /// product is the power: one whose full product fits `n` limbs is written into the result, so
    /// it takes only its scratch.
    const fn pow_layout(bits: u64, exp: u32, n: usize, t: Thresholds) -> (usize, usize, usize) {
      if exp < 2 || bits == 0 || n == 0 {
        return (0, 0, 0);
      }
      let lb = limbs_of_bits(bits, n);
      let mut p_bits = bits;
      let mut power_len: usize = 0;
      let mut prod_len: usize = 0;
      let mut scratch_len: usize = 0;
      let mut i = exp.ilog2();
      while i > 0 {
        i -= 1;
        let multiplies = (exp >> i) & 1 == 1;
        let lp = limbs_of_bits(p_bits, n);
        // The first square is of the base, whose length is exact, so it takes its own need. The
        // later lengths are bounds, which `product_bound` covers for every length below them.
        if p_bits == bits {
          scratch_len = square_need(lp, t);
        } else if lp >= t.square_karatsuba {
          scratch_len = larger(scratch_len, product_bound(lp, t));
        }
        if i == 0 && !multiplies && lp.saturating_mul(2) <= n {
          break;
        }
        prod_len = larger(prod_len, lp.saturating_mul(2));
        p_bits = p_bits.saturating_mul(2);
        if i > 0 || multiplies {
          power_len = larger(power_len, limbs_of_bits(p_bits, n));
        }
        if multiplies {
          let lp = limbs_of_bits(p_bits, n);
          if smaller(lp, lb) >= t.karatsuba {
            scratch_len = larger(scratch_len, product_bound(larger(lp, lb), t));
          }
          if i == 0 && lp.saturating_add(lb) <= n {
            break;
          }
          prod_len = larger(prod_len, lp.saturating_add(lb));
          p_bits = p_bits.saturating_add(bits);
          if i > 0 {
            power_len = larger(power_len, limbs_of_bits(p_bits, n));
          }
        }
      }
      (power_len, prod_len, scratch_len)
    }

    /// At least the limbs of working space that `overflowing_pow_in` uses for a base of `bits`
    /// significant bits to the power `exp` in a storage of `n` limbs, bounded by
    /// `overflowing_pow_bound(n, t)`.
    const fn overflowing_pow_need(bits: u64, exp: u32, n: usize, t: Thresholds) -> usize {
      let (power_len, prod_len, scratch_len) = pow_layout(bits, exp, n, t);
      power_len
        .saturating_add(prod_len)
        .saturating_add(scratch_len)
    }

    /// At least the limbs that `overflowing_pow_in` uses for any base and exponent in a storage of
    /// `n` limbs: the power, a product of two arrays, and from the threshold of the products'
    /// scratch three arrays more.
    const fn overflowing_pow_bound(n: usize, t: Thresholds) -> usize {
      n.saturating_mul(3).saturating_add(product_bound(n, t))
    }

    /// The arrays of the storage that `overflowing_pow`'s fast form uses as its working space for a
    /// storage of `n` limbs: the power and a product of two arrays, and from the threshold of the
    /// products' scratch three more.
    const fn overflowing_pow_fast_arrays(n: usize) -> usize {
      if n < smaller(THRESHOLDS.karatsuba, THRESHOLDS.square_karatsuba) {
        3
      } else {
        6
      }
    }

    /// The arrays of the storage that `overflowing_pow` declares: six from the threshold of the
    /// products' scratch when six arrays fit `TABLE_BUDGET`, and three otherwise (using plain
    /// basecase products without scratch when six would exceed `TABLE_BUDGET`).
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn overflowing_pow_arrays(n: usize) -> usize {
      let fast = overflowing_pow_fast_arrays(n);
      if fast == 6 && fast.saturating_mul(n).saturating_mul(LIMB_BYTES) > $crate::TABLE_BUDGET {
        3
      } else {
        fast
      }
    }

    /// Thresholds for `overflowing_pow` on a storage of `n` limbs: `THRESHOLDS` when the fast
    /// form fits `TABLE_BUDGET`, and `PLAIN` when it falls back to three arrays.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn overflowing_pow_thresholds(n: usize) -> Thresholds {
      if overflowing_pow_arrays(n) < overflowing_pow_fast_arrays(n) {
        PLAIN
      } else {
        THRESHOLDS
      }
    }

    /// `base^exp` modulo `2^(B * N)`, and whether it is `2^(B * N)` or more, computed in `work`,
    /// which holds at least `overflowing_pow_need(bits, exp, N, t)` limbs. Requires `exp >= 2`
    /// and a base of `length` significant limbs, above one. Square-and-multiply from the highest
    /// bit of `exp` (GMP's `mpn_pow_1`): the power so far is squared for each lower bit, and
    /// multiplied by the base, read where it is, where the bit is set. Every value of the run is a
    /// factor of the power, so an overflowing step overflows the power, and the flag is exact. The
    /// last product, the power, is written into the result where its full product fits `N` limbs.
    const fn overflowing_pow_in<const N: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> ([Limb; N], bool) {
      let mut result = [0; N];
      let overflow = overflowing_pow_in_into(&mut result, base.split_at(length).0, exp, work, t);
      (result, overflow)
    }

    /// The caller zeroes the result. Early wrap to zero needs no write,
    /// and a short last product only overwrites the low prefix.
    /// Requires `exp >= 2` and `bp` to be the trimmed significant limbs of a magnitude above one.
    #[inline]
    const fn overflowing_pow_in_into<const N: usize>(
      result: &mut [Limb; N], bp: &[Limb], exp: u32, work: &mut [Limb], t: Thresholds,
    ) -> bool {
      let length = bp.len();
      debug_assert!(
        exp >= 2 && (length > 1 || (length == 1 && bp[0] > 1)),
        "overflowing_pow_in_into requires exp >= 2 and magnitude > 1"
      );
      let bits = (length as u64) * Limb::BITS as u64 - bp[length - 1].leading_zeros() as u64;
      debug_assert!(
        work.len() >= overflowing_pow_need(bits, exp, N, t),
        "the working space is short"
      );
      // A full-length base is at least radix^(N-1). For N >= 2 its cube
      // overflows N limbs, so the high product and the running copy of
      // the square are unnecessary. The square fits the product region.
      if const { N >= 2 && N <= (1024 / Limb::BITS) as usize && N < THRESHOLDS.karatsuba }
        && exp == 3 && length == N
      {
        let square = work.split_at_mut(2 * N).0;
        square_basecase(square, bp);
        low_product_basecase(result, square.split_at(N).0, bp);
        return true;
      }
      let (power_len, prod_len, _) = pow_layout(bits, exp, N, t);
      let (power, rest) = work.split_at_mut(power_len);
      let (product, scratch) = rest.split_at_mut(prod_len);
      let mut overflow = false;
      // The power so far has `lp` limbs: the base, until the first square is kept in `power`.
      let mut lp = length;
      let mut kept = false;
      let mut i = exp.ilog2();
      while i > 0 {
        i -= 1;
        let multiplies = (exp >> i) & 1 == 1;
        let last = i == 0 && !multiplies;
        debug_assert!(
          scratch.len() >= square_need(lp, t),
          "the working space is short"
        );
        {
          let into = if last && 2 * lp <= N {
            result.split_at_mut(2 * lp).0
          } else {
            product.split_at_mut(2 * lp).0
          };
          if kept {
            square(into, power.split_at(lp).0, scratch, t);
          } else {
            square(into, bp, scratch, t);
          }
        }
        if last {
          if 2 * lp > N {
            let mut j = 0;
            while j < N {
              result[j] = product[j];
              j += 1;
            }
            while j < 2 * lp {
              overflow |= product[j] != 0;
              j += 1;
            }
          }
          return overflow;
        }
        let (low, carried) = keep_low::<N>(product.split_at(2 * lp).0, power);
        lp = low;
        overflow |= carried;
        kept = true;
        // A nonzero power reaches zero only past `2^(B * N)`, and every later product keeps it
        // there. Nothing was written into the result.
        if lp == 0 {
          debug_assert!(overflow, "the power wrapped to zero");
          return true;
        }
        if multiplies {
          debug_assert!(
            scratch.len() >= multiply_need(lp, length, t),
            "the working space is short"
          );
          if i == 0 && lp + length <= N {
            multiply(
              result.split_at_mut(lp + length).0,
              power.split_at(lp).0,
              bp,
              scratch,
              t,
            );
            return overflow;
          }
          multiply(
            product.split_at_mut(lp + length).0,
            power.split_at(lp).0,
            bp,
            scratch,
            t,
          );
          if i == 0 {
            let mut j = 0;
            while j < N {
              result[j] = product[j];
              j += 1;
            }
            while j < lp + length {
              overflow |= product[j] != 0;
              j += 1;
            }
            return overflow;
          }
          let (low, carried) = keep_low::<N>(product.split_at(lp + length).0, power);
          lp = low;
          overflow |= carried;
          if lp == 0 {
            debug_assert!(overflow, "the power wrapped to zero");
            return true;
          }
        }
      }
      // `exp >= 2`, so the loop returns at the exponent's lowest bit.
      overflow
    }

    /// A power uses the existing running value, product and scratch regions.
    /// Only a negative base needs a separate contiguous magnitude, at most N limbs.
    const fn direct_pow_bound(n: usize, signed: bool, t: Thresholds) -> usize {
      overflowing_pow_bound(n, t).saturating_add(if signed { n } else { 0 })
    }

    const fn direct_pow_arrays(n: usize, signed: bool) -> usize {
      overflowing_pow_fast_arrays(n) + signed as usize
    }

    const fn direct_pow_fits(n: usize, signed: bool) -> bool {
      direct_pow_bound(n, signed, THRESHOLDS).saturating_mul(LIMB_BYTES) <= $crate::TABLE_BUDGET
    }

    const fn direct_pow_need(a: MagSlice<'_, true>, exp: u32, n: usize, t: Thresholds) -> usize {
      let need = overflowing_pow_need(a.bit_length() as u64, exp, n, t);
      if !a.neg || (exp == 2 && a.len() <= n / 2) {
        need
      } else {
        need.saturating_add(a.len())
      }
    }

    /// Computes `a^exp` into `out` using `work`. Requires `exp >= 2` and a magnitude above one.
    #[inline]
    const fn direct_pow_in<const N: usize>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32, work: &mut [Limb], t: Thresholds,
    ) -> bool {
      debug_assert!(
        exp >= 2 && !a.is_zero() && !a.is_one(),
        "direct_pow_in requires exp >= 2 and magnitude > 1"
      );
      debug_assert!(work.len() >= direct_pow_need(a, exp, N, t));
      if a.neg && exp == 2 && a.len() <= N / 2 {
        // With R = radix^len the borrowed words are x = R - |base|.
        // (R - x)^2 = x^2 - 2Rx modulo R^2. Correct the high half
        // in place so a final square needs neither a copy nor a general product.
        let (product, padding) = out.split_at_mut(2 * a.len());
        square(product, a.limbs, work, t);
        let high = product.split_at_mut(a.len()).1;
        sub_assign(high, a.limbs);
        sub_assign(high, a.limbs);
        clear(padding);
        return false;
      }
      let (copy, rest) = work.split_at_mut(if a.neg { a.len() } else { 0 });
      let base = product_operand(a.limbs, a, copy);
      clear(out);
      overflowing_pow_in_into(out, base, exp, rest, t)
    }

    /// The current power lives in the destination. One disjoint array holds
    /// its square, including on targets too small for a multi-array object.
    #[inline(never)]
    const fn direct_pow_rows<const N: usize>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32,
    ) -> bool {
      a.write_into(out);
      let mut lp = a.len();
      let mut overflow = false;
      let mut i = exp.ilog2();
      let mut temp = [0; N];
      while i > 0 {
        i -= 1;
        clear(&mut temp);
        overflow |= overflowing_mul_rows_into(&mut temp, out, out, lp, lp);
        if exp >> i & 1 != 0 {
          clear(out);
          overflow |= magnitude_rows(out, None, a, MagSlice::plain(trim(&temp)));
        } else {
          copy_limbs(out, &temp);
        }
        lp = significant_limbs(out);
        if lp == 0 {
          return true;
        }
      }
      overflow
    }

    #[inline]
    fn direct_pow_long<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32, place: Work,
    ) -> bool {
      const {
        let capacity = direct_pow_arrays(N, SIGNED).saturating_mul(N);
        assert!(direct_pow_bound(N, SIGNED, THRESHOLDS) <= capacity);
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(direct_pow_arrays(N, SIGNED), N) } {
        let need = direct_pow_need(a, exp, N, THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| direct_pow_in(out, a, exp, work, THRESHOLDS));
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      power_on_stack::<N, SIGNED>(out, a, exp)
    }

    /// The caller returns the original representation for exponent one.
    #[inline]
    const fn power_short<const N: usize>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32,
    ) -> Option<bool> {
      debug_assert!(exp != 1);
      let overflow = if exp == 0 {
        clear(out);
        if N == 0 {
          return Some(true);
        }
        out[0] = 1;
        false
      } else if a.is_zero() || a.is_one() {
        a.write_into(out);
        false
      } else if N == 1 {
        let (word, flag) = a.limb(0).overflowing_pow(exp);
        out[0] = word;
        flag
      } else if a.len() == 1 && a.limb(0).is_power_of_two() {
        clear(out);
        let bit = a.limb(0).trailing_zeros() as u64 * exp as u64;
        let index = bit / Limb::BITS as u64;
        if index < N as u64 {
          out[index as usize] = 1 << (bit % Limb::BITS as u64);
          false
        } else {
          true
        }
      } else {
        return None;
      };
      Some(overflow)
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn power_arrays<const N: usize, const K: usize>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32,
    ) -> bool {
      let mut buf = [[0; N]; K];
      let t = if K <= 4 { PLAIN } else { THRESHOLDS };
      direct_pow_in(out, a, exp, buf.as_flattened_mut(), t)
    }

    #[inline(never)]
    const fn power_local_into<const N: usize, const FAST: bool>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32, need: usize,
    ) -> bool {
      let mut buf = [0; LOCAL_LIMBS];
      let t = if FAST { THRESHOLDS } else { PLAIN };
      direct_pow_in(out, a, exp, buf.split_at_mut(need).0, t)
    }

    /// At small widths the fixed arrays already fit every exponent. Size
    /// the work at run time only when a smaller local frame can win.
    #[inline]
    const fn power_on_stack<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], a: MagSlice<'_, true>, exp: u32,
    ) -> bool {
      if const { cfg!(target_pointer_width = "16")
        || direct_pow_arrays(N, SIGNED).saturating_mul(N) > LOCAL_LIMBS }
      {
        let need = direct_pow_need(a, exp, N, THRESHOLDS);
        if need == 0 {
          return direct_pow_in(out, a, exp, &mut [], THRESHOLDS);
        }
        if need <= LOCAL_LIMBS {
          return power_local_into::<N, true>(out, a, exp, need);
        }
        if const { cfg!(target_pointer_width = "16") || !direct_pow_fits(N, SIGNED) }
        {
          let plain = direct_pow_need(a, exp, N, PLAIN);
          if plain <= LOCAL_LIMBS {
            return power_local_into::<N, false>(out, a, exp, plain);
          }
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        if const { overflowing_pow_fast_arrays(N) == 6
          && arrays_fit_object(direct_pow_arrays(N, SIGNED), N)
          && direct_pow_fits(N, SIGNED) }
        {
          if SIGNED {
            return power_arrays::<N, 7>(out, a, exp);
          }
          return power_arrays::<N, 6>(out, a, exp);
        }
        if const { SIGNED && arrays_fit_object(4, N) } {
          return power_arrays::<N, 4>(out, a, exp);
        }
        if const { !SIGNED && arrays_fit_object(3, N) } {
          return power_arrays::<N, 3>(out, a, exp);
        }
      }
      direct_pow_rows(out, a, exp)
    }

    pub(crate) const fn signed_power<const N: usize>(
      base: &[Limb; N], exp: u32, bits: u32,
    ) -> ([Limb; N], bool) {
      if exp == 1 {
        return (*base, false);
      }
      let mut out = [0; N];
      let a = operand_view(base, true);
      let carried = match power_short(&mut out, a, exp) {
        Some(flag) => flag,
        None => power_on_stack::<N, true>(&mut out, a, exp),
      };
      let negative = a.neg && exp & 1 != 0;
      let flag = finish_product::<N, true>(&mut out, carried, negative, bits, false);
      (out, flag)
    }

    #[inline]
    pub(crate) fn power_into_at<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], base: &[Limb; N], exp: u32, bits: u32, saturate: bool, place: Work,
    ) -> bool {
      if exp == 1 {
        copy_limbs(out, base);
        return false;
      }
      let a = operand_view(base, SIGNED);
      let negative = a.neg && exp & 1 != 0;
      if saturate && N >= LENGTHS_FROM && bits != 0
        && a.bit_length().saturating_sub(1) as u64 * exp as u64 >= bits as u64
      {
        bound_into(out, bits, SIGNED, !negative);
        return true;
      }
      let overflow = match power_short(out, a, exp) {
        Some(flag) => flag,
        None => direct_pow_long::<N, SIGNED>(out, a, exp, place),
      };
      finish_product::<N, SIGNED>(out, overflow, negative, bits, saturate)
    }

    /// Decides a checked or forwarded power before any result allocation.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn decide_power<const N: usize, const SIGNED: bool>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> $crate::int::PowerDecision {
      use $crate::int::PowerDecision;
      if exp == 0 {
        return if (!SIGNED && bits >= 1) || (SIGNED && bits >= 2) {
          PowerDecision::One
        } else {
          PowerDecision::Overflows
        };
      }
      if exp == 1 {
        return PowerDecision::CopyBase;
      }
      let a = operand_view(base, SIGNED);
      if a.is_zero() {
        return PowerDecision::Zero;
      }
      let negative = a.neg && (exp & 1 != 0);
      if a.is_one() {
        return if negative {
          PowerDecision::CopyBase
        } else if (!SIGNED && bits >= 1) || (SIGNED && bits >= 2) {
          PowerDecision::One
        } else {
          PowerDecision::Overflows
        };
      }
      if let Some(k) = a.exponent_of_two() {
        let bit = (k as u64).saturating_mul(exp as u64);
        return if !SIGNED {
          if bit < bits as u64 {
            PowerDecision::PowerOfTwo(bit as u32)
          } else {
            PowerDecision::Overflows
          }
        } else if bit < (bits as u64).saturating_sub(1) {
          if negative {
            PowerDecision::NegPowerOfTwo(bit as u32)
          } else {
            PowerDecision::PowerOfTwo(bit as u32)
          }
        } else if negative && bits > 0 && bit == (bits - 1) as u64 {
          PowerDecision::Min
        } else {
          PowerDecision::Overflows
        };
      }
      let a_bits = a.bit_length() as u64;
      let upper = a_bits.saturating_mul(exp as u64);
      if (!SIGNED && upper <= bits as u64) || (SIGNED && upper < bits as u64) {
        return PowerDecision::Fits;
      }
      if N >= LENGTHS_FROM
        && bits > 0
        && a_bits.saturating_sub(1).saturating_mul(exp as u64)
          >= (bits as u64).saturating_sub(SIGNED as u64)
      {
        return PowerDecision::Overflows;
      }
      PowerDecision::Open
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_pow_bound(n: usize, signed: bool, t: Thresholds) -> usize {
      n.saturating_add(direct_pow_bound(n, signed, t))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_pow_arrays(n: usize, signed: bool) -> usize {
      1 + direct_pow_arrays(n, signed)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn open_pow_need(a: MagSlice<'_, true>, exp: u32, n: usize, t: Thresholds) -> usize {
      n.saturating_add(direct_pow_need(a, exp, n, t))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[track_caller]
    fn open_pow_in<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, true>,
      exp: u32,
      bits: u32,
      checked: bool,
      work: &mut [Limb],
      t: Thresholds,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<R> {
      let (out_slice, rest) = work.split_at_mut(N);
      let Some(out_arr) = out_slice.first_chunk_mut::<N>() else {
        unreachable!();
      };
      let carried = direct_pow_in(out_arr, a, exp, rest, t);
      let negative = a.neg && (exp & 1 != 0);
      let overflow = finish_product::<N, SIGNED>(out_arr, carried, negative, bits, false);
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_pow();
      }
      Some(publish(out_arr))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct OpenPowRegion<const SIGNED: bool>;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize, const SIGNED: bool> Region<N> for OpenPowRegion<SIGNED> {
      const ARRAYS: usize = open_pow_arrays(N, SIGNED);
      const BOUND: usize = open_pow_bound(N, SIGNED, THRESHOLDS);
      const FAST_ARRAYS: usize = if overflowing_pow_fast_arrays(N) == 6 {
        <Self as Region<N>>::ARRAYS
      } else {
        0
      };
      const PLAIN_ARRAYS: usize = if SIGNED { 5 } else { 4 };
      const BUDGETED: bool = true;
      const HAS_PLAIN: bool = true;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    #[track_caller]
    fn open_pow_single<const N: usize, const SIGNED: bool, R>(
      a: MagSlice<'_, true>,
      exp: u32,
      bits: u32,
      checked: bool,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<R> {
      let mut out = [0; N];
      let carried = direct_pow_rows(&mut out, a, exp);
      let negative = a.neg && (exp & 1 != 0);
      let overflow = finish_product::<N, SIGNED>(&mut out, carried, negative, bits, false);
      if overflow {
        if checked {
          return None;
        }
        $crate::integer::arithmetic::overflow::forward_pow();
      }
      Some(publish(&out))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct OpenPowBody<'a, const N: usize, const SIGNED: bool> {
      a: MagSlice<'a, true>,
      exp: u32,
      bits: u32,
      checked: bool,
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize, const SIGNED: bool, R, P: FnOnce(&[Limb]) -> R> RegionBody<P, Option<R>>
      for OpenPowBody<'_, N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(self, work: &mut [Limb], t: Thresholds, _: usize, publish: P) -> Option<R> {
        open_pow_in::<N, SIGNED, R>(self.a, self.exp, self.bits, self.checked, work, t, publish)
      }
    }

    /// Computes an open power (where bit lengths did not decide overflow) inside working space,
    /// lending the finalized limbs to `publish` only when accepted or after overflow forwarding.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    #[track_caller]
    pub(crate) fn open_power_at_with<const N: usize, const SIGNED: bool, R>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
      checked: bool,
      place: Work,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<R> {
      let a = operand_view(base, SIGNED);
      match with_region::<N, OpenPowRegion<SIGNED>, _, _, _>(
        place,
        publish,
        |t, _| open_pow_need(a, exp, N, t),
        OpenPowBody::<N, SIGNED> {
          a,
          exp,
          bits,
          checked,
        },
      ) {
        Ok(out) => out,
        Err(publish) => open_pow_single::<N, SIGNED, R>(a, exp, bits, checked, publish),
      }
    }

    #[cfg(all(feature = "num-traits", any(feature = "std", feature = "alloc")))]
    #[track_caller]
    fn pow_assign_in_work<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      exp: u32,
      bits: u32,
      mode: $crate::int::AssignMode,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let (overflow, negative) = {
        let a = operand_view(&*acc, SIGNED);
        let negative = a.neg && (exp & 1 != 0);
        let (out_slice, rest) = work.split_at_mut(N);
        let Some(out_arr) = out_slice.first_chunk_mut::<N>() else {
          unreachable!();
        };
        let carried = direct_pow_in(out_arr, a, exp, rest, t);
        let overflow = finish_product::<N, SIGNED>(out_arr, carried, negative, bits, false);
        (overflow, negative)
      };
      if overflow {
        match mode {
          $crate::int::AssignMode::Forward => {
            $crate::integer::arithmetic::overflow::forward_pow();
          }
          $crate::int::AssignMode::Saturating => {
            bound_into(acc, bits, SIGNED, !negative);
            return;
          }
          $crate::int::AssignMode::Wrapping => {}
        }
      }
      copy_limbs(acc, work.split_at(N).0);
    }

    #[cfg(all(feature = "num-traits", any(feature = "std", feature = "alloc")))]
    #[inline(never)]
    #[track_caller]
    fn pow_assign_single<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      exp: u32,
      bits: u32,
      mode: $crate::int::AssignMode,
    ) {
      let mut out = [0; N];
      let overflow = {
        let a = operand_view(&*acc, SIGNED);
        let carried = direct_pow_rows(&mut out, a, exp);
        let negative = a.neg && (exp & 1 != 0);
        finish_product::<N, SIGNED>(
          &mut out,
          carried,
          negative,
          bits,
          matches!(mode, $crate::int::AssignMode::Saturating),
        )
      };
      if overflow && matches!(mode, $crate::int::AssignMode::Forward) {
        $crate::integer::arithmetic::overflow::forward_pow();
      }
      *acc = out;
    }

    #[cfg(all(feature = "num-traits", any(feature = "std", feature = "alloc")))]
    struct PowAssignBody<const N: usize, const SIGNED: bool> {
      exp: u32,
      bits: u32,
      mode: $crate::int::AssignMode,
    }

    #[cfg(all(feature = "num-traits", any(feature = "std", feature = "alloc")))]
    impl<const N: usize, const SIGNED: bool> RegionBody<&mut [Limb; N], ()>
      for PowAssignBody<N, SIGNED>
    {
      #[inline]
      #[track_caller]
      fn run(self, work: &mut [Limb], t: Thresholds, _: usize, acc: &mut [Limb; N]) {
        pow_assign_in_work::<N, SIGNED>(acc, self.exp, self.bits, self.mode, work, t);
      }
    }

    /// Raises `acc` to `exp` in place under `mode`, computing in working space for wide heap
    /// operands so a panicking overflow leaves `acc` unchanged and no width array is placed on the
    /// stack.
    #[cfg(feature = "num-traits")]
    #[inline]
    #[track_caller]
    pub(crate) fn pow_assign_at<const N: usize, const SIGNED: bool>(
      acc: &mut [Limb; N],
      exp: u32,
      bits: u32,
      mode: $crate::int::AssignMode,
      place: Work,
    ) {
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { N.saturating_mul(LIMB_BYTES) > BOX_INLINE_BYTES } {
        use $crate::int::{AssignMode, PowerDecision};
        match decide_power::<N, SIGNED>(acc, exp, bits) {
          PowerDecision::CopyBase => return,
          PowerDecision::Zero => {
            clear(acc);
            return;
          }
          PowerDecision::One => {
            clear(acc);
            if N > 0 {
              acc[0] = 1;
            }
            return;
          }
          PowerDecision::Min => {
            bound_into(acc, bits, SIGNED, false);
            return;
          }
          PowerDecision::PowerOfTwo(k) => {
            clear(acc);
            set_bit_assign(acc, k, true, bits, SIGNED);
            return;
          }
          PowerDecision::NegPowerOfTwo(k) => {
            clear(acc);
            set_bit_assign(acc, k, true, bits, SIGNED);
            negate_in_place(acc);
            return;
          }
          PowerDecision::Overflows => {
            match mode {
              AssignMode::Forward => $crate::integer::arithmetic::overflow::forward_pow(),
              AssignMode::Saturating => {
                let negative = SIGNED && limbs_fill(acc, true) != 0 && (exp & 1 != 0);
                bound_into(acc, bits, SIGNED, !negative);
                return;
              }
              AssignMode::Wrapping => {}
            }
            if exp == 0 {
              clear(acc);
              if N > 0 {
                acc[0] = 1;
              }
              extend_assign(acc, bits, SIGNED);
              return;
            }
            let (a_is_one, a_neg, a_pow2) = {
              let a = operand_view(&*acc, SIGNED);
              (a.is_one(), a.neg, a.exponent_of_two())
            };
            if a_is_one {
              clear(acc);
              if N > 0 {
                acc[0] = 1;
              }
              if a_neg && (exp & 1 != 0) {
                negate_in_place(acc);
              }
              extend_assign(acc, bits, SIGNED);
              return;
            }
            if let Some(k) = a_pow2 {
              let bit = (k as u64).saturating_mul(exp as u64);
              let negative = a_neg && (exp & 1 != 0);
              clear(acc);
              if bit < bits as u64 {
                set_bit_assign(acc, bit as u32, true, bits, SIGNED);
                if negative {
                  negate_in_place(acc);
                }
                extend_assign(acc, bits, SIGNED);
              }
              return;
            }
          }
          PowerDecision::Fits | PowerDecision::Open => {}
        }
        let (a_bits, a_len, a_neg) = {
          let a = operand_view(&*acc, SIGNED);
          (a.bit_length() as u64, a.len(), a.neg)
        };
        if let Err(acc) = with_region::<N, OpenPowRegion<SIGNED>, _, _, _>(
          place,
          acc,
          |t, _| {
            let base = overflowing_pow_need(a_bits, exp, N, t);
            N.saturating_add(if !a_neg || (exp == 2 && a_len <= N / 2) {
              base
            } else {
              base.saturating_add(a_len)
            })
          },
          PowAssignBody::<N, SIGNED> { exp, bits, mode },
        ) {
          pow_assign_single::<N, SIGNED>(acc, exp, bits, mode);
        }
        return;
      }
      let mut out = [0; N];
      let overflow = power_into_at::<N, SIGNED>(
        &mut out,
        acc,
        exp,
        bits,
        matches!(mode, $crate::int::AssignMode::Saturating),
        place,
      );
      if overflow && matches!(mode, $crate::int::AssignMode::Forward) {
        $crate::integer::arithmetic::overflow::forward_pow();
      }
      *acc = out;
    }

    /// `base^exp` modulo `2^(B * N)`, and whether it is `2^(B * N)` or more, using only single
    /// storage arrays and row products so it never declares a multi-array scratch object. It runs
    /// from the highest bit of `exp`, as `overflowing_pow_in` does: the power so far is squared for
    /// each lower bit, and multiplied by the base, read where it is, where the bit is set. Requires
    /// `N >= 2`, `exp >= 2`, and `base > 1`.
    #[inline(never)]
    const fn overflowing_pow_rows<const N: usize>(base: &[Limb; N], exp: u32) -> ([Limb; N], bool) {
      let lb = significant_limbs(base);
      let mut power = *base;
      let mut lp = lb;
      let mut overflow = false;
      let mut i = exp.ilog2();
      while i > 0 {
        i -= 1;
        let mut squared = [0; N];
        overflow |= overflowing_mul_rows_into(&mut squared, &power, &power, lp, lp);
        power = squared;
        lp = significant_limbs(&power);
        // A nonzero power reaches zero only past `2^(B * N)`, and every later product keeps it
        // there.
        if lp == 0 {
          debug_assert!(overflow, "the power wrapped to zero");
          return ([0; N], true);
        }
        if (exp >> i) & 1 == 1 {
          // One row for each limb of the base.
          let mut product = [0; N];
          overflow |= overflowing_mul_rows_into(&mut product, base, &power, lb, lp);
          power = product;
          lp = significant_limbs(&power);
          if lp == 0 {
            debug_assert!(overflow, "the power wrapped to zero");
            return ([0; N], true);
          }
        }
      }
      (power, overflow)
    }

    /// `(2^k)^exp` modulo `2^(B * N)`, and whether it is `2^(B * N)` or more, by a shift, after
    /// ruint's `pow_power_of_two`: the power is `2^(k * exp)`, which overflows exactly when
    /// `k * exp` is `B * N` or more. Requires `k < B`, so that `k * exp` is below `2^39`. It is
    /// computed in `u64` and compared with the storage by its limb, `k * exp / B`, as neither that
    /// limb nor `B * N` fits a 16-bit `usize` at every storage.
    const fn overflowing_pow_by_shift<const N: usize>(k: u32, exp: u32) -> ([Limb; N], bool) {
      let bit = k as u64 * exp as u64;
      let limb = bit / Limb::BITS as u64;
      let mut power = [0; N];
      if limb >= N as u64 {
        return (power, true);
      }
      power[limb as usize] = 1 << (bit % Limb::BITS as u64) as u32;
      (power, false)
    }

    /// `overflowing_pow_in` with the local buffer alone, kept in its own frame so short powers do
    /// not reserve full-width scratch.
    #[inline(never)]
    const fn overflowing_pow_local<const N: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
      need: usize,
      t: Thresholds,
    ) -> ([Limb; N], bool) {
      let mut local: [Limb; LOCAL_LIMBS] = [0; LOCAL_LIMBS];
      let (work, _) = local.split_at_mut(need);
      overflowing_pow_in(base, length, exp, work, t)
    }

    /// `overflowing_pow_in` with `K` arrays of the storage as its working space, kept in its own
    /// frame so short powers taking the local buffer never allocate `[[Limb; N]; K]`.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn overflowing_pow_on_arrays<const N: usize, const K: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
      t: Thresholds,
    ) -> ([Limb; N], bool) {
      let mut work: [[Limb; N]; K] = [[0; N]; K];
      overflowing_pow_in(base, length, exp, work.as_flattened_mut(), t)
    }

    /// `overflowing_pow_in` with `K` arrays of the storage as its working space, or, in a storage
    /// whose arrays hold more than the local buffer, with that buffer for a base and an exponent
    /// whose need it holds. `overflowing_pow_on_stack` checks that `K` arrays hold every need of
    /// the width.
    #[cfg(not(target_pointer_width = "16"))]
    const fn overflowing_pow_on<const N: usize, const K: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
    ) -> ([Limb; N], bool) {
      if const { K.saturating_mul(N) > LOCAL_LIMBS } {
        let need = overflowing_pow_need(significant_bits(base, length), exp, N, THRESHOLDS);
        if need <= LOCAL_LIMBS {
          return overflowing_pow_local(base, length, exp, need, THRESHOLDS);
        }
      }
      overflowing_pow_on_arrays::<N, K>(base, length, exp, THRESHOLDS)
    }

    /// `overflowing_pow` for a power that takes the working space where the arrays of its fast
    /// form are not declared: in the local buffer at `THRESHOLDS` where it holds the need, then at
    /// `PLAIN`, and otherwise in `K` arrays of the storage at `PLAIN`, or by rows where `K` is
    /// zero. Where `TABLE_BUDGET` is below a kibibyte, arrays that are no larger than the buffer
    /// are taken in its place. `overflowing_pow_on_stack` checks that `K` arrays hold every need of
    /// the width at `PLAIN`. Requires `N >= 2`, `exp >= 2`, and a base of `length` significant
    /// limbs, above one.
    const fn overflowing_pow_bounded<const N: usize, const K: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
    ) -> ([Limb; N], bool) {
      // The buffer is worth its stack where the budget holds it, or where the arrays take more.
      if const { K == 0 || PRODUCT_LIMBS == LOCAL_LIMBS || K.saturating_mul(N) > LOCAL_LIMBS } {
        let bits = significant_bits(base, length);
        let need = overflowing_pow_need(bits, exp, N, THRESHOLDS);
        if need <= LOCAL_LIMBS {
          return overflowing_pow_local(base, length, exp, need, THRESHOLDS);
        }
        let plain_need = overflowing_pow_need(bits, exp, N, PLAIN);
        if plain_need <= LOCAL_LIMBS {
          return overflowing_pow_local(base, length, exp, plain_need, PLAIN);
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { K > 0 } {
        return overflowing_pow_on_arrays::<N, K>(base, length, exp, PLAIN);
      }
      overflowing_pow_rows(base, exp)
    }

    /// `base^exp` modulo `2^(B * N)`, and whether it is `2^(B * N)` or more. Requires `N >= 1`.
    ///
    /// One limb is the limb's own power, and a power of zero or one, or to the exponent one, is
    /// the base itself. A base of one limb with one bit set, `2^k`, is a shift by `k * exp`. Every
    /// other power squares and multiplies from the exponent's highest bit, in working space that
    /// this function declares: three arrays of the storage, or six from the threshold of the
    /// products' scratch, and three at the plain thresholds where six pass `TABLE_BUDGET`, or a
    /// local buffer for a short base and exponent of a wide storage.
    pub(crate) const fn overflowing_pow<const N: usize>(
      base: &[Limb; N],
      exp: u32,
    ) -> ([Limb; N], bool) {
      if exp == 0 {
        return (one(), false);
      }
      if N == 1 {
        let (power, overflow) = base[0].overflowing_pow(exp);
        let mut value = [0; N];
        value[0] = power;
        return (value, overflow);
      }
      let length = significant_limbs(base);
      if exp == 1 || length == 0 || (length == 1 && base[0] == 1) {
        return (*base, false);
      }
      // The shift takes no working space, so it comes before either arm chooses some.
      if length == 1 && base[0].is_power_of_two() {
        return overflowing_pow_by_shift(base[0].trailing_zeros(), exp);
      }
      overflowing_pow_on_stack(base, length, exp)
    }

    /// `overflowing_pow` for a power that takes the working space, in the arrays or the local
    /// buffer that this function declares. Requires `N >= 2`, `exp >= 2`, and a base of `length`
    /// significant limbs, above one.
    const fn overflowing_pow_on_stack<const N: usize>(
      base: &[Limb; N],
      length: usize,
      exp: u32,
    ) -> ([Limb; N], bool) {
      #[cfg(target_pointer_width = "16")]
      {
        overflowing_pow_bounded::<N, 0>(base, length, exp)
      }
      #[cfg(not(target_pointer_width = "16"))]
      {
        // The one check of the working space, as in `widening_mul`. The `6` and the `3`s of the
        // calls are `overflowing_pow_arrays(N)`: the three of the fallback are at `PLAIN`, where
        // six arrays pass `TABLE_BUDGET`.
        const {
          assert!(
            overflowing_pow_bound(N, overflowing_pow_thresholds(N))
              <= overflowing_pow_arrays(N).saturating_mul(N)
          )
        };
        if const { !arrays_fit_object(overflowing_pow_arrays(N), N) } {
          return overflowing_pow_bounded::<N, 0>(base, length, exp);
        }
        if const { overflowing_pow_arrays(N) < overflowing_pow_fast_arrays(N) } {
          return overflowing_pow_bounded::<N, 3>(base, length, exp);
        }
        if const { overflowing_pow_arrays(N) == 6 } {
          overflowing_pow_on::<N, 6>(base, length, exp)
        } else {
          overflowing_pow_on::<N, 3>(base, length, exp)
        }
      }
    }

    /// `base^exp` modulo `2^(B * N)`, and whether it is `2^(B * N)` or more, placing working space
    /// according to `place`. Requires `N >= 1`.
    pub(crate) fn overflowing_pow_at<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      place: Work,
    ) -> ([Limb; N], bool) {
      if exp == 0 {
        return (one(), false);
      }
      if N == 1 {
        let (power, overflow) = base[0].overflowing_pow(exp);
        let mut value = [0; N];
        value[0] = power;
        return (value, overflow);
      }
      let length = significant_limbs(base);
      if exp == 1 || length == 0 || (length == 1 && base[0] == 1) {
        return (*base, false);
      }
      // The shift takes no working space, so it comes before the heap's arm, as in
      // `overflowing_pow`.
      if length == 1 && base[0].is_power_of_two() {
        return overflowing_pow_by_shift(base[0].trailing_zeros(), exp);
      }
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { spills(overflowing_pow_fast_arrays(N), N) } {
        const {
          assert!(
            overflowing_pow_bound(N, THRESHOLDS)
              <= overflowing_pow_fast_arrays(N).saturating_mul(N)
          )
        };
        let need = overflowing_pow_need(significant_bits(base, length), exp, N, THRESHOLDS);
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| {
            overflowing_pow_in(base, length, exp, work, THRESHOLDS)
          });
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      overflowing_pow_on_stack(base, length, exp)
    }

    /// `base^exp` modulo `2^bits`, and whether it is `2^bits` or more. Requires `bits <= B * N`
    /// and `base < 2^bits`.
    pub(crate) const fn overflowing_pow_bits<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      // No limbs hold zero bits, where `base^0 = 1` overflows.
      if N == 0 {
        return ([0; N], exp == 0);
      }
      // The full width holds one, so the power wraps to the width at the end, as for the native
      // integers.
      let (raw, overflow) = overflowing_pow(base, exp);
      (zero_extend(&raw, bits), overflow || !fits_bits(&raw, bits))
    }

    /// `base^exp` modulo `2^bits`, and whether it is `2^bits` or more, placing working space
    /// according to `place`. Requires `bits <= B * N` and `base < 2^bits`.
    pub(crate) fn overflowing_pow_bits_at<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
      place: Work,
    ) -> ([Limb; N], bool) {
      if N == 0 {
        return ([0; N], exp == 0);
      }
      let (raw, overflow) = overflowing_pow_at(base, exp, place);
      (zero_extend(&raw, bits), overflow || !fits_bits(&raw, bits))
    }

    /// Returns `true` if the bit length of `base` proves `base^exp` to be `2^bits` or more, as it
    /// does for nearly every power that is: the power of a base of `b` bits is `2^((b - 1) * exp)`
    /// or more. Below `LENGTHS_FROM` limbs, `false`. Requires `base` below `2^bits`.
    pub(crate) const fn pow_overflows_by_length<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> bool {
      // Zero bits hold only zero, of whose powers `0^0` alone, one, is outside their range.
      N >= LENGTHS_FROM
        && bits > 0
        && slice_bits(base).saturating_sub(1) as u64 * exp as u64 >= bits as u64
    }

    /// `base^exp` if it is below `2^bits`, or `None` otherwise, without a product where the bit
    /// length of the base proves the overflow. Requires `bits <= B * N` and `base < 2^bits`.
    pub(crate) const fn checked_pow_bits<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if pow_overflows_by_length(base, exp, bits) {
        return None;
      }
      match overflowing_pow_bits(base, exp, bits) {
        (power, false) => Some(power),
        (_, true) => None,
      }
    }

    /// `base^exp` if it is below `2^bits`, or `None` otherwise, placing working space according to
    /// `place`: none where the bit length of the base proves the overflow. Requires
    /// `bits <= B * N` and `base < 2^bits`.
    pub(crate) fn checked_pow_bits_at<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      if pow_overflows_by_length(base, exp, bits) {
        return None;
      }
      match overflowing_pow_bits_at(base, exp, bits, place) {
        (power, false) => Some(power),
        (_, true) => None,
      }
    }

    /// Divides `a` by a normalized `d`, returning the top quotient bit. The lower quotient
    /// limbs go to `q` and the remainder to the low `d.len()` limbs of `a`.
    const fn div_normalized(
      q: &mut [Limb],
      a: &mut [Limb],
      d: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> Limb {
      let n = d.len();
      debug_assert!(n != 0 && d[n - 1].leading_zeros() == 0 && a.len() == n + q.len());
      if q.is_empty() {
        if is_below(a, 0, d) {
          return 0;
        }
        subtract_at(a, 0, d);
        return 1;
      }
      if n == 1 {
        let r = div_rem_limb_in_place(a, d[0]);
        let top = a[q.len()];
        copy_limbs(q, a.split_at(q.len()).0);
        a[0] = r;
        return top;
      }
      let v = reciprocal_pair(d[n - 1], d[n - 2]);
      if n >= t.division_halves && q.len() >= t.division_halves
        && (t.division_halves >= THRESHOLDS.division_halves
          || divide_by_halves_need(a.len(), n, t) <= work.len())
      {
        return divide_by_halves(q, a, d, v, work, t);
      }
      let top = divide_schoolbook(a, d, v);
      copy_limbs(q, a.split_at(n).1);
      top
    }

    /// Zimmermann's square root of a normalized input of `2h` limbs. Writes the `h` root
    /// limbs and leaves `a - s²` in the low `h + 1` input limbs, between zero and `2s`.
    /// One of the top two input bits must be set.
    pub(crate) const fn sqrtrem(
      a: &mut [Limb],
      s: &mut [Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let h = s.len();
      debug_assert!(h > 0 && a.len() == 2 * h && a[2 * h - 1].leading_zeros() <= 1);
      if h == 1 {
        if Limb::BITS == 128 {
          // The double limb has no native type. Four halves take one extension step.
          let mut halves = [
            a[0] as u64,
            ((a[0] as u128) >> 64) as u64,
            a[1] as u64,
            ((a[1] as u128) >> 64) as u64,
          ];
          let mut root = [0; 2];
          $crate::int::unsigned::b64::sqrtrem(
            &mut halves,
            &mut root,
            &mut [0; 2],
            $crate::int::unsigned::b64::PLAIN,
          );
          s[0] = (root[0] as u128 | (root[1] as u128) << 64) as Limb;
          a[0] = (halves[0] as u128 | (halves[1] as u128) << 64) as Limb;
          a[1] = halves[2] as Limb;
        } else {
          let pair = (a[1] as u128).wrapping_shl(Limb::BITS) | a[0] as u128;
          let root = if Limb::BITS <= 32 {
            (pair as u64).isqrt() as u128
          } else {
            pair.isqrt()
          };
          let r = pair - root * root;
          s[0] = root as Limb;
          a[0] = r as Limb;
          a[1] = r.wrapping_shr(Limb::BITS) as Limb;
        }
        return;
      }

      // With b = β^l, write the input as (t² + r)b² + a1 b + a0. Normalization
      // gives 2t >= b. Halving D = rb + a1 first keeps the divisor t normalized.
      let l = h / 2;
      let p = h - l;
      let (q, high) = s.split_at_mut(l);
      sqrtrem(a.split_at_mut(2 * l).1, high, work, t);
      let window = part_mut(a, l, h + 1);
      let parity = shr_assign(window, 1);
      let top = div_normalized(q, window.split_at_mut(h).0, high, work, t);
      // D = 2tq + u. Restore u by doubling the remainder and putting back D's low bit.
      let carry = shl_assign(window.split_at_mut(p).0, 1);
      window[p] = carry;
      window[0] |= parity;

      // For S = tb + q the residual is ub + a0 - q². If negative, adding 2S - 1
      // suffices since q² <= b² <= 2tb. Only the low h + 1 limbs of the sum survive.
      let r = a.split_at_mut(h + 1).0;
      if top != 0 {
        // r = 2t in the high subproblem gives q = b, u = a1 and a negative
        // residual. Install S - 1 directly, even when S itself needs another bit.
        let mut i = 0;
        while i < l {
          q[i] = Limb::MAX;
          i += 1;
        }
        decrement(r.split_at_mut(2 * l).1);
      } else {
        let (squared, scratch) = work.split_at_mut(2 * l);
        square(squared, q, scratch, t);
        if !sub_assign(r, squared) {
          return;
        }
        decrement(s);
      }
      add_assign(r, s);
      add_assign(r, s);
      increment(r, 1);
    }

    /// The normalized input, then the maximum of the division and square regions of
    /// every extension. Each subproblem uses the high limbs of the same input.
    const fn sqrt_need(n: usize, t: Thresholds) -> usize {
      if n <= (128 / Limb::BITS) as usize {
        return 0;
      }
      let mut h = n.div_ceil(2);
      let input = h.saturating_mul(2);
      let mut scratch = 0;
      while h > 1 {
        let l = h / 2;
        if l >= t.division_halves {
          scratch = larger(scratch, divide_by_halves_need(h, h - l, t));
        }
        scratch = larger(scratch, (2 * l).saturating_add(square_need(l, t)));
        h -= l;
      }
      input.saturating_add(scratch)
    }

    const fn sqrt_in(out: &mut [Limb], value: &[Limb], work: &mut [Limb], t: Thresholds) {
      let n = value.len();
      let h = n.div_ceil(2);
      let (input, scratch) = work.split_at_mut(2 * h);
      // Pad odd counts at the high end before rounding the normalizing shift down
      // to an even number. The shift can include a whole limb.
      let shift = (value[n - 1].leading_zeros() + (n % 2) as u32 * Limb::BITS) & !1;
      if shift == 0 {
        copy_limbs(input, value);
      } else {
        let whole = (shift / Limb::BITS) as usize;
        input[0] = 0;
        let carry = shift_left_into(input.split_at_mut(whole).1, value, n, shift % Limb::BITS);
        debug_assert!(whole + n == input.len() && carry == 0);
      }
      let (root, rest) = out.split_at_mut(h);
      sqrtrem(input, root, scratch, t);
      // floor(floor(sqrt(v * 4^c)) / 2^c) = floor(sqrt(v)).
      if shift != 0 {
        shr_assign(root, shift / 2);
      }
      clear(rest);
    }

    /// The length of `base^exp` in `power`, or `None` if it exceeds `cap`. Both operands
    /// are positive and trimmed. `power` holds `cap.len()` limbs. The product occupies
    /// at most one more, followed by multiplication scratch.
    const fn pow_le_in(
      power: &mut [Limb],
      base: &[Limb],
      exp: u32,
      cap: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<usize> {
      let m = slice_bits(cap);
      let b = slice_bits(base);
      debug_assert!(b > 0 && m > 0 && power.len() == cap.len());
      if exp == 0 {
        power[0] = 1;
        return Some(1);
      }
      // The leading bit alone can prove excess, without computing a wrapped power.
      let least = (b - 1) as u64 * exp as u64;
      if least >= m as u64 {
        return None;
      }
      if slice_trailing_zeros(base) == b - 1 {
        let at = (least / Limb::BITS as u64) as usize;
        clear(power.split_at_mut(at).0);
        power[at] = 1 << (least as u32 % Limb::BITS);
        return Some(at + 1);
      }
      if matches!(cmp_slices(base, cap), Ordering::Greater) {
        return None;
      }
      let mut len = base.len();
      copy_limbs(power.split_at_mut(len).0, base);
      let mut bit = exp.ilog2();
      while bit > 0 {
        bit -= 1;
        let mut squaring = true;
        loop {
          let a = power.split_at(len).0;
          let rhs = if squaring { a } else { base };
          // The product has at least the sum of the bit lengths less one. When it
          // could fit, the sum of the limb counts is at most cap.len() + 1.
          if slice_bits(a) as u64 + slice_bits(rhs) as u64 > m as u64 + 1 {
            return None;
          }
          let (product, scratch) = work.split_at_mut(len + rhs.len());
          // The linear scratch bound applies at the production thresholds. With
          // lowered thresholds the fixed evaluation limbs of a Toom split can dominate.
          let kernels = if t.karatsuba < THRESHOLDS.karatsuba {
            let need = if squaring {
              square_need(len, t)
            } else {
              multiply_need(len, base.len(), t)
            };
            fitting(need, scratch.len(), t)
          } else {
            t
          };
          if squaring {
            square(product, a, scratch, kernels);
          } else {
            multiply(product, a, base, scratch, kernels);
          }
          len = slice_significant(product);
          let result = product.split_at(len).0;
          if matches!(cmp_slices(result, cap), Ordering::Greater) {
            return None;
          }
          copy_limbs(power.split_at_mut(len).0, result);
          if !squaring || exp >> bit & 1 == 0 {
            break;
          }
          squaring = false;
        }
      }
      Some(len)
    }

    /// Working space for a lift on n limbs. The shifted prefix and power use n+1
    /// and n. Beside them a product needs at most n+1 limbs plus 5/2 times that
    /// many scratch limbs. For division by d limbs the quotient and scratch use
    /// n-d+1 plus at most 7d/2. The prefix and power are normalized in place.
    const fn nth_root_need(n: usize, t: Thresholds) -> usize {
      if n <= (128 / Limb::BITS) as usize {
        return 0;
      }
      let plain = n.saturating_mul(3).saturating_add(2);
      if n.saturating_add(1) < smaller(t.karatsuba, t.square_karatsuba).saturating_mul(2)
        && n.saturating_add(1) < t.division_halves.saturating_mul(2)
      {
        plain
      } else {
        let sum = n.saturating_add(1);
        plain
          .saturating_add(sum.saturating_mul(2))
          .saturating_add(sum / 2)
      }
    }

    /// Divides the n significant limbs of `a` by `d`, with one spare high limb of
    /// `a`. Both are positive, `a >= d`. Returns the number of quotient limbs.
    const fn root_quotient(
      a: &mut [Limb],
      d: &mut [Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> usize {
      let n = a.len() - 1;
      let (q, scratch) = work.split_at_mut(n - d.len() + 1);
      let shift = d[d.len() - 1].leading_zeros();
      let mut nn = n;
      if shift != 0 {
        shl_assign(d, shift);
        let carry = shl_assign(a.split_at_mut(n).0, shift);
        if carry != 0 {
          a[n] = carry;
          nn += 1;
        }
      }
      let low = nn - d.len();
      let top = div_normalized(q.split_at_mut(low).0, a.split_at_mut(nn).0, d, scratch, t);
      if nn == n {
        q[low] = top;
      } else {
        debug_assert!(top == 0, "the normalization carry is below the divisor");
      }
      slice_significant(q)
    }

    /// Divides the Newton gap by the degree, which can exceed one limb.
    const fn divide_gap(gap: &mut [Limb], degree: u32) {
      if degree as Limb as u32 == degree {
        div_rem_limb_in_place(gap, degree as Limb);
      } else {
        // Only 8- and 16-bit limbs reach here. The remainder has at most 32 bits.
        let mut rest = 0u64;
        let mut i = gap.len();
        while i > 0 {
          i -= 1;
          let pair = rest.wrapping_shl(Limb::BITS) | gap[i] as u64;
          gap[i] = (pair / degree as u64) as Limb;
          rest = pair % degree as u64;
        }
      }
    }

    const fn scalar_root(value: u128, degree: u32) -> u128 {
      if degree == 2 {
        if value <= u64::MAX as u128 {
          (value as u64).isqrt() as u128
        } else {
          value.isqrt()
        }
      } else if value <= u64::MAX as u128 {
        $crate::int::u64::nth_root(value as u64, degree) as u128
      } else {
        $crate::int::u128::nth_root(value, degree)
      }
    }

    /// Writes the low limbs of `value` and zeroes the rest.
    const fn write_scalar_root(out: &mut [Limb], mut value: u128) {
      let mut i = 0;
      while i < out.len() && value != 0 {
        out[i] = value as Limb;
        value = match value.checked_shr(Limb::BITS) {
          Some(next) => next,
          None => 0,
        };
        i += 1;
      }
      clear(out.split_at_mut(i).1);
    }

    /// Shifts the upper bound by `e` bits. Its destination includes the extra
    /// bit when the bound is a power of two.
    const fn lift_seed(x: &mut [Limb], e: u32) {
      let whole = (e / Limb::BITS) as usize;
      if whole != 0 {
        let mut i = x.len();
        while i > whole {
          i -= 1;
          x[i] = x[i - whole];
        }
        clear(x.split_at_mut(whole).0);
      }
      let bits = e % Limb::BITS;
      if bits != 0 {
        shl_assign(x, bits);
      }
    }

    /// Bits omitted from the root and whether to take a second Newton step.
    /// Requires `m > 128`, `k >= 3` and `r = ceil(m/k)`.
    /// For real root ρ and positive error δ, the next error before rounding is
    /// at most (k-1)δ²/(2x) < δ²/2^p, by expanding (1-δ/x)^k to second order.
    /// Here p = 1 + (m-1)/k - ceil(log2(k-1)), since ρ >= 2^((m-1)/k).
    /// Starting within 2^e, the error is below one after one step for 2e <= p,
    /// or after two for 4e <= 3p. Use two only to reach a scalar child directly.
    const fn root_plan(m: u32, r: u32, k: u32) -> (u32, bool) {
      let c = (k - 2).ilog2() + 1;
      // Saving just one bit costs a power and quotient in place of one bit trial.
      if r < c + 4 {
        return (0, false);
      }
      let one = (r - c) / 2;
      if m - k * one > 128 {
        // Retaining the fraction of p can bring the child down to a scalar.
        let two = (3 * (m - 1 - (c - 1) * k) as u64 / (4 * k as u64)) as u32;
        if m - k * two <= 128 {
          return (two, true);
        }
      }
      (one, false)
    }

    /// One Newton step from `X = x << shift`, returning true if X is already the
    /// floor. The dividend is `v >> (shift*(k-1))`, with one spare high limb. Thus
    /// dividing by x^(k-1) gives exactly floor(v / X^(k-1)).
    const fn root_step(
      x: &mut [Limb],
      shift: u32,
      k: u32,
      dividend: &mut [Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) -> bool {
      let n = dividend.len() - 1;
      let prefix = dividend.split_at(n).0;
      let base = x.split_at(slice_significant(x)).0;
      // The divisor fits. For X > ρ, (k-1)(X-ρ) <= (k-1)2^e <= ρ
      // since the omitted count e is at most r-c-1. Thus
      // (ρ/X)^(k-1) >= 1 - (k-1)(X-ρ)/X >= 1/k and ρ >= k.
      if n <= (128 / Limb::BITS) as usize {
        debug_assert!(shift > 0);
        let y = slice_to_u128(base);
        let upper = y << shift;
        let q = slice_to_u128(prefix) / y.pow(k - 1);
        debug_assert!(q < upper);
        write_scalar_root(x, upper - 1 - (upper - 1 - q) / k as u128);
        return false;
      }
      let (power, scratch) = work.split_at_mut(n);
      let d = pow_le_in(power, base, k - 1, prefix, scratch, t)
        .expect("the Newton divisor fits the shifted dividend");
      let qn = root_quotient(dividend, power.split_at_mut(d).0, scratch, t);
      let q = scratch.split_at(qn).0;
      if shift == 0 && !matches!(cmp_slices(base, q), Ordering::Greater) {
        return true;
      }
      if shift != 0 {
        lift_seed(x, shift);
        debug_assert!(matches!(
          cmp_slices(x.split_at(slice_significant(x)).0, q), Ordering::Greater
        ));
      }
      // floor(((k-1)X + q) / k) without a wide sum. AM-GM keeps the
      // iterate at or above the floor of ρ.
      let gap = power.split_at_mut(x.len()).0;
      copy_limbs(gap, x);
      sub_assign(gap, q);
      decrement(gap);
      let len = slice_significant(gap);
      divide_gap(gap.split_at_mut(len).0, k);
      sub_assign(x, gap);
      decrement(x);
      false
    }

    /// Root of the m-bit prefix `value >> offset`, with `degree >= 3`. Each child
    /// gets the same workspace. On entry `out` is zero, with room for the upper
    /// bound as well as the root.
    const fn root_lift(
      out: &mut [Limb],
      value: MagSlice<'_, true>,
      offset: u32,
      m: u32,
      degree: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let n = m.div_ceil(Limb::BITS) as usize;
      let r = m.div_ceil(degree);
      let x = out.split_at_mut((r / Limb::BITS) as usize + 1).0;
      if m <= 128 {
        let prefix = work.split_at_mut(n).0;
        shift_right_mag(prefix, value, offset);
        write_scalar_root(x, scalar_root(slice_to_u128(prefix), degree));
        return;
      }

      let (e, twice) = root_plan(m, r, degree);
      // The leading bit is known. At most 34 bits remain to try.
      if e == 0 {
        let (prefix, tail) = work.split_at_mut(n);
        shift_right_mag(prefix, value, offset);
        let (power, scratch) = tail.split_at_mut(n);
        let mut bit = r - 1;
        x[(bit / Limb::BITS) as usize] = 1 << (bit % Limb::BITS);
        while bit != 0 {
          bit -= 1;
          let i = (bit / Limb::BITS) as usize;
          let mask = 1 << (bit % Limb::BITS);
          x[i] |= mask;
          let base = x.split_at(slice_significant(x)).0;
          if pow_le_in(power, base, degree, prefix, scratch, t).is_none() {
            x[i] ^= mask;
          }
        }
        return;
      }

      // If the child gives a, then (a+1)^degree exceeds the truncated prefix
      // by at least one. Thus ρ < (a+1) * 2^e <= ρ + 2^e, even at an exact power.
      let skip = e * degree;
      root_lift(x, value, offset + skip, m - skip, degree, work, t);
      increment(x, 1);
      // If one more factor of two makes the first division native, move it
      // from the even multiplier to the shift. This leaves the seed unchanged.
      let bits = m - skip + e;
      let shift = if bits > 128 && bits - 128 < degree && x[0] & 1 == 0 {
        shr_assign(x, 1);
        e + 1
      } else {
        e
      };
      // The child has at least c+1 root bits, and at least eleven for
      // cubes. Even with the extra shift, the dividend has room for r+1 bits.
      debug_assert!(shift <= r - 2);
      let drop = shift * (degree - 1);
      let first = (m - drop).div_ceil(Limb::BITS) as usize;
      let (short, tail) = work.split_at_mut(first + 1);
      shift_right_mag(short.split_at_mut(first).0, value, offset + drop);
      root_step(x, shift, degree, short, tail, t);

      let (dividend, tail) = work.split_at_mut(n + 1);
      if twice {
        shift_right_mag(dividend.split_at_mut(n).0, value, offset);
        if root_step(x, 0, degree, dividend, tail, t) {
          return;
        }
      }
      // Only the floor and its successor remain. The final power can use
      // the extra product limb, but needs no quotient.
      let cap: &[Limb] = if offset == 0 && !value.is_negative() {
        value.limbs
      } else {
        let prefix = dividend.split_at_mut(n).0;
        shift_right_mag(prefix, value, offset);
        prefix
      };
      let (power, scratch) = tail.split_at_mut(n);
      let base = x.split_at(slice_significant(x)).0;
      if pow_le_in(power, base, degree, cap, scratch, t).is_none() {
        decrement(x);
      }
    }

    /// Computes the root of a magnitude of more than 128 bits. Only odd degrees
    /// can have a negative input. The sign is applied by the caller.
    const fn root_in<const SQRT: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, true>,
      degree: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      debug_assert!(work.len() >= root_need::<SQRT>(value.len(), t));
      if SQRT {
        sqrt_in(out, value.limbs, work, t);
      } else {
        clear(out);
        root_lift(out, value, 0, value.bit_length(), degree, work, t);
      }
    }

    /// Restoring square root with one independent array when even the plain
    /// working space cannot be represented as one object.
    #[inline(never)]
    const fn sqrt_single<const N: usize>(out: &mut [Limb; N], value: MagSlice<'_, true>) {
      let mut rem = [0; N];
      clear(out);
      let bits = value.bit_length();
      let mut pairs = bits.div_ceil(2);
      while pairs != 0 {
        pairs -= 1;
        let low = pairs * 2;
        shl_assign(&mut rem, 2);
        rem[0] |= value.bit(low) as Limb;
        if low + 1 < bits {
          rem[0] |= (value.bit(low + 1) as Limb) << 1;
        }
        // The next bit fits exactly when the new remainder covers (2s+1)² - (2s)².
        shl_assign(out, 2);
        out[0] |= 1;
        let take = !is_below(&rem, 0, out);
        if take {
          subtract_at(&mut rem, 0, out);
        }
        shr_assign(out, 1);
        out[0] |= take as Limb;
      }
    }

    /// Compares `base^degree` with the magnitude in separate single arrays.
    #[inline(never)]
    const fn trial_fits<const N: usize>(
      base: &[Limb; N],
      degree: u32,
      value: MagSlice<'_, true>,
    ) -> bool {
      let mut power = *base;
      let mut temp = [0; N];
      let mut bit = degree.ilog2();
      while bit != 0 {
        bit -= 1;
        let mut squaring = true;
        loop {
          let factor = if squaring { &power } else { base };
          clear(&mut temp);
          if overflowing_mul_rows_into(
            &mut temp, &power, factor, significant_limbs(&power), significant_limbs(factor),
          ) || matches!(cmp_mag(MagSlice::plain(trim(&temp)), value), Ordering::Greater) {
            return false;
          }
          copy_limbs(&mut power, &temp);
          if !squaring || degree >> bit & 1 == 0 {
            break;
          }
          squaring = false;
        }
      }
      true
    }

    #[inline(never)]
    const fn root_single<const N: usize, const SQRT: bool>(
      out: &mut [Limb; N],
      value: MagSlice<'_, true>,
      degree: u32,
    ) {
      if SQRT {
        sqrt_single(out, value);
        return;
      }
      clear(out);
      let mut bit = value.bit_length().div_ceil(degree);
      while bit != 0 {
        bit -= 1;
        let i = (bit / Limb::BITS) as usize;
        let mask = 1 << (bit % Limb::BITS);
        out[i] |= mask;
        if !trial_fits(out, degree, value) {
          out[i] ^= mask;
        }
      }
    }

    /// Cases that need no working space after the single-limb and identity cases.
    #[inline]
    const fn root_short<const SQRT: bool>(
      out: &mut [Limb], value: MagSlice<'_, true>, degree: u32,
    ) -> bool {
      debug_assert!(value.len() >= 2 && degree >= 2);
      debug_assert!(!SQRT || (degree == 2 && !value.is_negative()));
      if value.fits_u128() {
        write_scalar_root(out, scalar_root(value.to_u128(), degree));
        return true;
      }
      // Above 128 bits a square root has only two shortcuts left, a
      // power of four and its predecessor. Their low words are 0 and MAX.
      if SQRT && value.limbs[0] != 0 && value.limbs[0] != Limb::MAX {
        return false;
      }
      let m = value.bit_length();
      if degree >= m {
        write_scalar_root(out, 1);
        return true;
      }
      if (m - 1).is_multiple_of(degree) && value.exponent_of_two().is_some() {
        let index = (m - 1) / degree;
        clear(out);
        out[(index / Limb::BITS) as usize] = 1 << (index % Limb::BITS);
        return true;
      }
      // The predecessor of (2^k)^degree has root 2^k - 1.
      if m.is_multiple_of(degree) && value.limb(0) == Limb::MAX {
        let mut i = 1;
        while i + 1 < value.len() && value.limb(i) == Limb::MAX {
          i += 1;
        }
        let high = value.limb(i);
        if i + 1 == value.len() && high & high.wrapping_add(1) == 0 {
          let bits = m / degree;
          let top = ((bits - 1) / Limb::BITS) as usize;
          let mut j = 0;
          while j < top {
            out[j] = Limb::MAX;
            j += 1;
          }
          out[top] = Limb::MAX >> (Limb::BITS - 1 - (bits - 1) % Limb::BITS);
          clear(out.split_at_mut(top + 1).1);
          return true;
        }
      }
      false
    }

    const fn root_need<const SQRT: bool>(n: usize, t: Thresholds) -> usize {
      if SQRT { sqrt_need(n, t) } else { nth_root_need(n, t) }
    }

    /// For h root limbs, l = floor(h/2), each extension uses at most 6l scratch
    /// limbs: 2l for the square and at most 4l for its scratch. Division takes
    /// at most 7(h-l)/2, and is schoolbook at l = 1. The plain form uses 2l.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn root_bound<const SQRT: bool>(n: usize, t: Thresholds) -> usize {
      if !SQRT {
        return nth_root_need(n, t);
      }
      if n <= (128 / Limb::BITS) as usize {
        return 0;
      }
      let h = n.div_ceil(2);
      let l = h / 2;
      let factor = if l < smaller(t.square_karatsuba, t.division_halves) { 2 } else { 6 };
      h.saturating_mul(2).saturating_add(l.saturating_mul(factor))
    }

    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn root_arrays<const SQRT: bool>(n: usize) -> usize {
      let plain: usize = if SQRT { 2 } else { 4 };
      if root_bound::<SQRT>(n, THRESHOLDS) <= plain.saturating_mul(n) {
        plain
      } else if SQRT {
        3
      } else {
        6
      }
    }

    // A short operand in wide storage must not reserve the full arrays in its caller.
    #[inline(never)]
    const fn root_local<const SQRT: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, true>,
      degree: u32,
      t: Thresholds,
    ) {
      root_in::<SQRT>(out, value, degree, &mut [0; LOCAL_LIMBS], t);
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn root_arrays_into<const N: usize, const SQRT: bool, const K: usize>(
      out: &mut [Limb; N],
      value: MagSlice<'_, true>,
      degree: u32,
      t: Thresholds,
    ) {
      let mut work = [[0; N]; K];
      root_in::<SQRT>(out, value, degree, work.as_flattened_mut(), t);
    }

    const fn root_on_stack<const N: usize, const SQRT: bool>(
      out: &mut [Limb; N],
      value: MagSlice<'_, true>,
      degree: u32,
    ) {
      #[cfg(not(target_pointer_width = "16"))]
      {
        const {
          assert!(root_bound::<SQRT>(N, THRESHOLDS) <= root_arrays::<SQRT>(N).saturating_mul(N));
          assert!(root_bound::<SQRT>(N, PLAIN) <= N.saturating_mul(if SQRT { 2 } else { 4 }));
        }
        if const {
          arrays_fit_object(root_arrays::<SQRT>(N), N)
            && !over_budget(root_arrays::<SQRT>(N), if SQRT { 2 } else { 4 }, N)
        } {
          if const { root_arrays::<SQRT>(N).saturating_mul(N) > LOCAL_LIMBS }
            && root_need::<SQRT>(value.len(), THRESHOLDS) <= LOCAL_LIMBS
          {
            return root_local::<SQRT>(out, value, degree, THRESHOLDS);
          }
          if const { root_arrays::<SQRT>(N) == 2 } {
            return root_arrays_into::<N, SQRT, 2>(out, value, degree, THRESHOLDS);
          }
          if const { root_arrays::<SQRT>(N) == 3 } {
            return root_arrays_into::<N, SQRT, 3>(out, value, degree, THRESHOLDS);
          }
          if const { root_arrays::<SQRT>(N) == 4 } {
            return root_arrays_into::<N, SQRT, 4>(out, value, degree, THRESHOLDS);
          }
          return root_arrays_into::<N, SQRT, 6>(out, value, degree, THRESHOLDS);
        }
      }
      if const { !buffer_passes_budget(if SQRT { 2 } else { 4 }, N) } {
        if root_need::<SQRT>(value.len(), THRESHOLDS) <= LOCAL_LIMBS {
          return root_local::<SQRT>(out, value, degree, THRESHOLDS);
        }
        if root_need::<SQRT>(value.len(), PLAIN) <= LOCAL_LIMBS {
          return root_local::<SQRT>(out, value, degree, PLAIN);
        }
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { arrays_fit_object(if SQRT { 2 } else { 4 }, N) } {
        if SQRT {
          return root_arrays_into::<N, SQRT, 2>(out, value, degree, PLAIN);
        }
        return root_arrays_into::<N, SQRT, 4>(out, value, degree, PLAIN);
      }
      root_single::<N, SQRT>(out, value, degree);
    }

    /// Writes a root of degree at least two of a magnitude of at least two limbs.
    /// A negative input requires an odd degree. `SQRT` is true exactly for degree two.
    pub(crate) const fn root_into<const N: usize, const SQRT: bool>(
      out: &mut [Limb; N],
      value: MagSlice<'_, true>,
      degree: u32,
    ) {
      if !root_short::<SQRT>(out, value, degree) && const { N > (128 / Limb::BITS) as usize } {
        root_on_stack::<N, SQRT>(out, value, degree);
      }
      if !SQRT && value.is_negative() {
        negate_in_place(out);
      }
    }

    /// The runtime form of `root_into`, with one block across all lifts.
    pub(crate) fn root_into_at<const N: usize, const SQRT: bool>(
      out: &mut [Limb; N],
      value: MagSlice<'_, true>,
      degree: u32,
      place: Work,
    ) {
      let heap = place.is_heap();
      #[cfg(any(feature = "std", feature = "alloc"))]
      if heap && const { N > (128 / Limb::BITS) as usize && spills(root_arrays::<SQRT>(N), N) } {
        if !root_short::<SQRT>(out, value, degree) {
          let need = root_need::<SQRT>(value.len(), THRESHOLDS);
          if fits_allocation(need, isize::MAX as usize) {
            with_work(need, |work| root_in::<SQRT>(out, value, degree, work, THRESHOLDS));
          } else {
            root_on_stack::<N, SQRT>(out, value, degree);
          }
        }
        if !SQRT && value.is_negative() {
          negate_in_place(out);
        }
        return;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = heap;
      root_into::<N, SQRT>(out, value, degree);
    }

    #[inline]
    const fn root_from_word<const N: usize>(root: Limb) -> [Limb; N] {
      let mut out = [0; N];
      out[0] = root;
      out
    }

    // Keep the magnitude view, result buffer and workspace dispatch out of
    // the frame that returns a single-limb root.
    #[inline(never)]
    const fn root_many<const N: usize, const SQRT: bool>(value: &[Limb], degree: u32) -> [Limb; N] {
      let mut out = [0; N];
      root_into::<N, SQRT>(&mut out, MagSlice::plain(value), degree);
      out
    }

    #[inline(never)]
    fn root_many_at<const N: usize, const SQRT: bool>(
      value: &[Limb],
      degree: u32,
      place: Work,
    ) -> [Limb; N] {
      let mut out = [0; N];
      root_into_at::<N, SQRT>(&mut out, MagSlice::plain(value), degree, place);
      out
    }

    /// The square root of `value`, rounded down.
    #[inline]
    pub(crate) const fn isqrt<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      match top_limb(value) {
        None => [0; N],
        Some(0) => root_from_word(value[0].isqrt()),
        Some(i) => root_many::<N, true>(value.split_at(i + 1).0, 2),
      }
    }

    #[inline]
    pub(crate) const fn checked_isqrt<const N: usize>(value: &[Limb; N]) -> Option<[Limb; N]> {
      Some(isqrt(value))
    }

    #[inline]
    pub(crate) fn checked_isqrt_at<const N: usize>(
      value: &[Limb; N],
      place: Work,
    ) -> Option<[Limb; N]> {
      Some(match top_limb(value) {
        None => [0; N],
        Some(0) => root_from_word(value[0].isqrt()),
        Some(i) => root_many_at::<N, true>(value.split_at(i + 1).0, 2, place),
      })
    }

    /// The `n`th root of `value`, rounded down. Requires `n >= 1`.
    #[inline]
    pub(crate) const fn nth_root<const N: usize>(value: &[Limb; N], n: u32) -> [Limb; N] {
      if n == 1 {
        return *value;
      }
      if n == 2 {
        return isqrt(value);
      }
      match top_limb(value) {
        None => [0; N],
        Some(0) => root_from_word($crate::int::$limb::nth_root(value[0], n)),
        Some(i) => root_many::<N, false>(value.split_at(i + 1).0, n),
      }
    }

    /// The `n`th root of `value`, rounded down, or `None` for degree zero.
    #[inline]
    pub(crate) const fn checked_nth_root<const N: usize>(
      value: &[Limb; N],
      n: u32,
    ) -> Option<[Limb; N]> {
      if n == 0 { None } else { Some(nth_root(value, n)) }
    }

    #[inline]
    pub(crate) fn checked_nth_root_at<const N: usize>(
      value: &[Limb; N],
      n: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      if n == 0 {
        return None;
      }
      if n == 1 {
        return Some(*value);
      }
      if n == 2 {
        return checked_isqrt_at(value, place);
      }
      Some(match top_limb(value) {
        None => [0; N],
        Some(0) => root_from_word($crate::int::$limb::nth_root(value[0], n)),
        Some(i) => root_many_at::<N, false>(value.split_at(i + 1).0, n, place),
      })
    }

    /// Default widening results above 128 bits are u64 arrays. The readers
    /// zero- or sign-extend the operands independently of their physical widths.
    /// A virtual magnitude avoids extending a short negative to the result width.
    #[inline]
    fn wide_operand(
      word: impl Fn(usize) -> u64, bits: u32, signed: bool,
    ) -> (usize, bool, impl Fn(usize) -> Limb) {
      let mut n = bits.div_ceil(64) as usize;
      let neg = signed && n != 0 && word(n - 1) >> 63 != 0;
      let mut first = 0;
      if neg {
        while first < n && word(first) == 0 {
          first += 1;
        }
      }
      let read = move |i| {
        let x = word(i);
        if !neg || i < first {
          x as Limb
        } else if i == first {
          x.wrapping_neg() as Limb
        } else {
          (!x) as Limb
        }
      };
      while n != 0 && read(n - 1) == 0 {
        n -= 1;
      }
      (n, neg, read)
    }

    /// Both operands must reach k words before we need scratch. At most
    /// N+1 words are live in the operands and again in the temporary product.
    /// For N >= 2k-1, 2(N+1) plus the kernel's 3N is at most 6N.
    const fn wide_words_arrays(n: usize) -> usize {
      if n.saturating_add(1) < 2 * THRESHOLDS.karatsuba { 0 } else { 6 }
    }

    const fn wide_words_bound(n: usize) -> usize {
      if wide_words_arrays(n) == 0 {
        0
      } else {
        n.saturating_add(1).saturating_mul(2).saturating_add(product_bound(n, THRESHOLDS))
      }
    }

    #[inline(never)]
    fn wide_words_local(need: usize, f: impl FnOnce(&mut [Limb])) {
      let mut buf = [0; PRODUCT_LIMBS];
      f(&mut buf[..need]);
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    fn wide_words_fixed<const N: usize>(need: usize, f: impl FnOnce(&mut [Limb])) {
      let mut buf: [[Limb; N]; 6] = [[0; N]; 6];
      f(&mut buf.as_flattened_mut()[..need]);
    }

    /// Empty scratch selects rows, including when the arrays would exceed
    /// the stack budget or the target's maximum object size.
    #[inline]
    fn wide_words_work<const N: usize>(need: usize, place: Work, f: impl FnOnce(&mut [Limb])) {
      const { assert!(wide_words_bound(N) <= wide_words_arrays(N).saturating_mul(N)) };
      debug_assert!(need <= wide_words_bound(N));
      if need == 0 {
        return f(&mut []);
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(wide_words_arrays(N), N) }
        && fits_allocation(need, isize::MAX as usize)
      {
        return with_work(need, f);
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      if need <= PRODUCT_LIMBS && const {
        cfg!(target_pointer_width = "16") || N.saturating_mul(6) > PRODUCT_LIMBS
      } {
        return wide_words_local(need, f);
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { arrays_fit_object(6, N)
        && N.saturating_mul(6 * LIMB_BYTES) <= $crate::TABLE_BUDGET }
      {
        return wide_words_fixed::<N>(need, f);
      }
      f(&mut []);
    }

    /// The two inputs have at most N+1 words together. Only at N+1 can
    /// the full product need an extra word. Its top word must be zero.
    const fn wide_words_need(la: usize, lb: usize, n: usize) -> usize {
      if smaller(la, lb) < THRESHOLDS.karatsuba {
        return 0;
      }
      let sum = la.saturating_add(lb);
      let space = if sum <= n { sum } else { sum.saturating_mul(2) };
      space.saturating_add(multiply_need(la, lb, THRESHOLDS))
    }

    #[inline]
    pub(crate) fn wide_words_at<const N: usize>(
      lhs: impl Fn(usize) -> u64, rhs: impl Fn(usize) -> u64,
      widths: (u32, u32), signed: bool, place: Work,
    ) -> [Limb; N] {
      const { assert!(Limb::BITS == 64) };
      debug_assert!(widths.0 as u64 + widths.1 as u64 <= 65536);
      let (la, na, a) = wide_operand(lhs, widths.0, signed);
      let (lb, nb, b) = wide_operand(rhs, widths.1, signed);
      let mut out = [0; N];
      if la == 0 || lb == 0 {
        return out;
      }
      let sum = la + lb;
      let need = if const { wide_words_arrays(N) == 0 } {
        0
      } else {
        wide_words_need(la, lb, N)
      };
      let compute = |work: &mut [Limb]| {
        if work.is_empty() {
          let mut i = 0;
          while i < la {
            let x = a(i);
            let mut carry = 0;
            let mut j = 0;
            while j < lb {
              (out[i + j], carry) = $carrying_mul_add(x, b(j), carry, out[i + j]);
              j += 1;
            }
            if i + lb < N {
              out[i + lb] = carry;
            } else {
              debug_assert!(carry == 0);
            }
            i += 1;
          }
        } else {
          debug_assert!(work.len() == need);
          let (ap, rest) = work.split_at_mut(la);
          let (bp, rest) = rest.split_at_mut(lb);
          for (i, x) in ap.iter_mut().enumerate() {
            *x = a(i);
          }
          for (i, x) in bp.iter_mut().enumerate() {
            *x = b(i);
          }
          if sum <= N {
            multiply(&mut out[..sum], ap, bp, rest, THRESHOLDS);
          } else {
            let (prod, scratch) = rest.split_at_mut(sum);
            multiply(prod, ap, bp, scratch, THRESHOLDS);
            debug_assert!(prod[N] == 0);
            out.copy_from_slice(&prod[..N]);
          }
        }
      };
      wide_words_work::<N>(need, place, compute);
      if na != nb {
        negate_in_place(&mut out);
      }
      out
    }

    /// The overflow of the next power is known before taking result storage.
    pub(crate) const fn next_exponent<const N: usize>(value: &[Limb; N]) -> u32 {
      match checked_ilog2(value) {
        Some(log) if matches!(lowest_one(value), Some(i) if i == log) => log,
        Some(log) => log + 1,
        None => 0,
      }
    }

    /// The caller rejects degree zero and a negative operand with even degree.
    #[inline]
    #[cfg(any(
      feature = "std", feature = "alloc", all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    pub(crate) fn root_result_at<const N: usize, const SIGNED: bool>(
      out: &mut [Limb; N], value: &[Limb; N], degree: u32, place: Work,
    ) {
      debug_assert!(degree > 0 && (degree & 1 != 0 || limbs_fill(value, SIGNED) == 0));
      if degree == 1 {
        copy_limbs(out, value);
        return;
      }
      let a = operand_view(value, SIGNED);
      if a.is_zero() {
        clear(out);
      } else if a.len() == 1 {
        let word = if degree == 2 {
          a.limb(0).isqrt()
        } else {
          $crate::int::$limb::nth_root(a.limb(0), degree)
        };
        write_scalar_root(out, word as u128);
        if a.neg {
          negate_in_place(out);
        }
      } else if degree == 2 {
        root_into_at::<N, true>(out, a, 2, place);
      } else {
        root_into_at::<N, false>(out, a, degree, place);
      }
    }

    /// The smallest power of two at least `value`, wrapped to `bits` bits, and whether it is
    /// `2^bits` or more, as it is at zero bits, where the power of two of zero is one. Requires
    /// `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn next_power_of_two_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let exp = next_exponent(value);
      // `2^exp` wraps to zero at `bits <= exp`.
      if exp < bits {
        (pow2(exp), false)
      } else {
        ([0; N], true)
      }
    }

    /// The limb at `index` of the limbs of `t` and the bit `over` above them, or zero above both.
    const fn limb_at(t: &[Limb], over: bool, index: usize) -> Limb {
      if index < t.len() {
        t[index]
      } else if index == t.len() {
        over as Limb
      } else {
        0
      }
    }

    /// Returns `true` if `inv` belongs to `modulus` at the width `bits`: if the lowest
    /// `min(64, bits)` bits of `modulus * inv` are all ones, as they are for `inv = -modulus^-1`
    /// modulo `2^64`. No `inv` belongs to an even modulus. Requires `bits >= 1`.
    const fn montgomery_inverse_matches<const N: usize>(
      modulus: &[Limb; N],
      inv: u64,
      bits: u32,
    ) -> bool {
      let ones = if bits >= 64 {
        u64::MAX
      } else {
        u64::MAX >> (64 - bits)
      };
      (word(modulus, 0).wrapping_mul(inv) & ones) == ones
    }

    /// The limb by which the steps of the reduction multiply: `inv`, which the check has found to
    /// be `-modulus^-1` modulo `2^min(64, bits)`, modulo `2^B`; for a limb of 128 bits it is
    /// lifted by a step of Newton's iteration, `y * (2 + m0 * y)`, which doubles the bits that are
    /// right. Products alone: a constant shift of 64 bits would not compile in the narrow limb
    /// modules.
    const fn montgomery_limb_inverse(m0: Limb, inv: u64) -> Limb {
      let y = inv as Limb;
      if Limb::BITS > 64 {
        y.wrapping_mul(Limb::wrapping_add(2, m0.wrapping_mul(y)))
      } else {
        y
      }
    }

    /// `lhs * rhs / 2^bits` modulo `modulus`, Montgomery's product at the width `bits`, into `out`,
    /// by CIOS: for each limb of `rhs` below `bits / B`, the product by that limb and the multiple
    /// of `modulus` that clears the lowest limb are added in one pass, and the cleared limb is
    /// dropped; a last step of `bits % B` bits clears those bits and shifts them out; one
    /// subtraction ends it. `lhs`, `modulus` and `out` have one length, which holds both values,
    /// and `rhs` holds `ceil(bits / B)` limbs and is below `2^bits`. Requires `inv` to be
    /// `-modulus^-1` modulo `2^B`, and `bits >= 1`. The result is below `modulus` when `lhs` is,
    /// and below `lhs` otherwise.
    // The caller can supply constant slice lengths and a constant number of whole steps.
    #[inline(always)]
    const fn montgomery_cios(
      out: &mut [Limb],
      lhs: &[Limb],
      rhs: &[Limb],
      modulus: &[Limb],
      inv: Limb,
      bits: u32,
    ) {
      let len = out.len();
      let mut k = 0;
      while k < len {
        out[k] = 0;
        k += 1;
      }
      // `out` and the bit `over` above its limbs hold the sum, which stays below `lhs + modulus`
      // after every step, whatever `rhs` is.
      let full = (bits / Limb::BITS) as usize;
      let rest = bits % Limb::BITS;
      let mut over = false;
      let mut i = 0;
      while i < full {
        let d = rhs[i];
        let (low, mut c1) = $carrying_mul_add(lhs[0], d, 0, out[0]);
        let q = low.wrapping_mul(inv);
        let (cleared, mut c2) = $carrying_mul_add(modulus[0], q, 0, low);
        debug_assert!(cleared == 0, "the step clears the lowest limb");
        let mut j = 1;
        while j < len {
          let (sum, carry) = $carrying_mul_add(lhs[j], d, c1, out[j]);
          c1 = carry;
          let (sum, carry) = $carrying_mul_add(modulus[j], q, c2, sum);
          c2 = carry;
          out[j - 1] = sum;
          j += 1;
        }
        let (top, first) = c1.overflowing_add(c2);
        let (top, second) = top.overflowing_add(over as Limb);
        out[len - 1] = top;
        over = first || second;
        i += 1;
      }
      if rest > 0 {
        // The last limb of `rhs` and `q` are below `2^rest`, and so are the carries: the sum fits
        // the limbs of `out` and a limb `top` above them, and drops its low `rest` bits, which are
        // zero.
        let d = rhs[full];
        let mask: Limb = (1 << rest) - 1;
        let (low, mut c1) = $carrying_mul_add(lhs[0], d, 0, out[0]);
        let q = low.wrapping_mul(inv) & mask;
        let (mut previous, mut c2) = $carrying_mul_add(modulus[0], q, 0, low);
        debug_assert!((previous & mask) == 0, "the last step clears the low bits");
        let mut j = 1;
        while j < len {
          let (sum, carry) = $carrying_mul_add(lhs[j], d, c1, out[j]);
          c1 = carry;
          let (sum, carry) = $carrying_mul_add(modulus[j], q, c2, sum);
          c2 = carry;
          out[j - 1] = previous >> rest | sum << (Limb::BITS - rest);
          previous = sum;
          j += 1;
        }
        let top = c1 + c2 + over as Limb;
        out[len - 1] = previous >> rest | top << (Limb::BITS - rest);
        over = top >> rest != 0;
      }
      // Below `lhs + modulus`: one subtraction brings it below `modulus` when `lhs` is, and below
      // `lhs` otherwise.
      if over || !is_below(out, 0, modulus) {
        let borrow = sub_assign(out, modulus);
        debug_assert!(borrow == over, "the subtraction borrows the bit above the limbs");
      }
    }

    /// The rows of Montgomery's reduction of the value of `t` at the width `bits`: for each limb
    /// below `bits / B` the multiple of `modulus` that clears it, and for the last `bits % B` bits
    /// the multiple that clears them, each added at its limb and carried up through `t`. Returns
    /// whether a carry left the top limb of `t`, which happens at most once. Requires `inv` to be
    /// `-modulus^-1` modulo `2^B`, and the rows within `t`: `ceil(bits / B) + modulus.len()` at
    /// most `t.len()`.
    #[inline]
    const fn montgomery_rows(t: &mut [Limb], modulus: &[Limb], inv: Limb, bits: u32) -> bool {
      let full = (bits / Limb::BITS) as usize;
      let rest = bits % Limb::BITS;
      let mut over = false;
      let mut i = 0;
      while i < full {
        let q = t[i].wrapping_mul(inv);
        let carry = mul_limb_add(part_mut(t, i, modulus.len()), modulus, q);
        debug_assert!(t[i] == 0, "the row clears its limb");
        // The row ends below the top limb of `t`, so the carry has a limb to go into.
        over |= increment(t.split_at_mut(i + modulus.len()).1, carry);
        i += 1;
      }
      if rest > 0 {
        let mask: Limb = (1 << rest) - 1;
        let q = t[full].wrapping_mul(inv) & mask;
        let carry = mul_limb_add(part_mut(t, full, modulus.len()), modulus, q);
        debug_assert!((t[full] & mask) == 0, "the last row clears its bits");
        over |= increment(t.split_at_mut(full + modulus.len()).1, carry);
      }
      over
    }

    /// The value of the limbs of `t` and the bit `over` above them, shifted right by `bits`, into
    /// `out`, less `modulus` if it is not below it: the end of Montgomery's reduction, whose
    /// shifted value is below twice the larger of the operand and the modulus. `out` and `modulus`
    /// have one length, which holds that value but its top bit.
    const fn montgomery_finish(
      out: &mut [Limb],
      t: &[Limb],
      over: bool,
      modulus: &[Limb],
      bits: u32,
    ) {
      let whole = (bits / Limb::BITS) as usize;
      let shift = bits % Limb::BITS;
      // The limbs of the shifted value, and above them its top bit.
      let mut top: Limb = 0;
      let mut j = 0;
      while j <= out.len() {
        let mut limb = limb_at(t, over, whole + j) >> shift;
        // A shift of zero takes no bits from the limb above: the shift by `B` would overflow.
        if shift > 0 {
          limb |= limb_at(t, over, whole + j + 1) << (Limb::BITS - shift);
        }
        if j < out.len() {
          out[j] = limb;
        } else {
          top = limb;
        }
        j += 1;
      }
      debug_assert!(top <= 1, "the shifted value is below twice the limbs");
      if top != 0 || !is_below(out, 0, modulus) {
        let borrow = sub_assign(out, modulus);
        debug_assert!(borrow == (top != 0), "the subtraction borrows the top bit");
      }
    }

    /// The inverse of the odd `value` modulo `2^(B * x.len())`, into `x`: one divided by the
    /// significant limbs that `value` has there, from the low end. `scratch` holds at least the
    /// limbs that `exact_divide_need` gives for these lengths.
    ///
    /// A value of `m` limbs takes about `m * n - m^2 / 2` limb products for `n` limbs, and fewer by
    /// halves. Newton's iteration would take two low products at each doubling of the limbs that
    /// are right, whatever `m` is: 0.8 to 1.1 of `n^2` up to 100 limbs. The division stays below it
    /// for every value up to some 3000 limbs, and for a value of at most half the width at any.
    const fn invert_odd(x: &mut [Limb], value: &[Limb], scratch: &mut [Limb], t: Thresholds) {
      let value = value.split_at(smaller(value.len(), x.len())).0;
      let divisor = value.split_at(slice_significant(value)).0;
      clear(x);
      x[0] = 1;
      exact_divide_halves(x, divisor, inverse_of_odd_limb(value[0]), scratch, t);
    }

    /// Closed-form bound on the scratch of `invert_odd` for any value and any width in a storage of
    /// `n` limbs: none below `t.hensel_halves`, and three arrays from there. Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn inv_ring_bound(n: usize, t: Thresholds) -> usize {
      if n < t.hensel_halves {
        0
      } else {
        n.saturating_mul(3)
      }
    }

    /// The arrays of the storage that hold the working space of `inv_ring_bits` for a storage of
    /// `n` limbs: none below the threshold of the division by halves, and three from it.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn inv_ring_arrays(n: usize) -> usize {
      if n < THRESHOLDS.hensel_halves { 0 } else { 3 }
    }

    /// Writes the inverse of the odd `value` modulo `2^bits` into the zeroed `out`, with the
    /// scratch in `work`. Requires `1 <= bits <= B * N` and `value < 2^bits`.
    const fn inv_ring_into<const N: usize>(
      out: &mut [Limb; N],
      value: &[Limb; N],
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let len = bits.div_ceil(Limb::BITS) as usize;
      invert_odd(out.split_at_mut(len).0, value, work, t);
      let rem = bits % Limb::BITS;
      if rem != 0 {
        let limbs: &mut [Limb] = out;
        limbs[len - 1] &= ((1 as Limb) << rem) - 1;
      }
    }

    /// The inverse of the odd `value` modulo `2^bits`, by `invert_odd` in the array that it
    /// returns, with the scratch in `work`. Requires `1 <= bits <= B * N` and `value < 2^bits`.
    const fn inv_ring_in<const N: usize>(
      value: &[Limb; N],
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut inverse = [0; N];
      inv_ring_into(&mut inverse, value, bits, work, t);
      inverse
    }

    /// Whether `value` has an inverse modulo `2^bits`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn inv_ring_ready<const N: usize>(value: &[Limb; N], bits: u32) -> bool {
      if bits == 0 {
        return true;
      }
      match value as &[Limb] {
        [low, ..] => *low & 1 != 0,
        [] => false,
      }
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// The inverse of `value` modulo `2^bits`: the value whose product with `value`, modulo
      /// `2^bits`, is one, or `None` for an even value. At zero bits, where one is zero, zero.
      /// Requires `bits <= B * N` and `value < 2^bits`.
      const fn inv_ring_bits;

      /// The inverse of `value` modulo `2^bits`, placing working space according to `place`.
      /// Requires `bits <= B * N` and `value < 2^bits`.
      fn inv_ring_bits_at;

      /// Writes the inverse of the odd `value` modulo `2^bits` into the zeroed `out`.
      fn inv_ring_bits_into;

      entry<const N: usize>(value: &[Limb; N], bits: u32) {
        if bits == 0 {
          return Some([0; N]);
        }
        let [low, ..] = value as &[Limb] else {
          return None;
        };
        // An even value has no inverse modulo a power of two.
        if *low & 1 == 0 {
          return None;
        }
        // Below the division by halves a width declares no working space.
        if const { N < THRESHOLDS.hensel_halves } {
          return Some(inv_ring_in(value, bits, &mut [], PLAIN));
        }
      }
      write(value: &[Limb; N], bits: u32) {
        |out, work, t| inv_ring_into(out, value, bits, work, t)
      }
      need: |t| exact_divide_need(
        bits.div_ceil(Limb::BITS) as usize,
        significant_limbs(value),
        t,
      ),
      bound: inv_ring_bound,
      arrays: inv_ring_arrays => 3;
      single: inv_ring_in(value, bits, &mut [], PLAIN),
      budget: 0,
    }

    /// Writes the inverse of `value` modulo `2^bits` into `out` (already zeroed when `ZEROED`
    /// holds). Requires `inv_ring_ready(value, bits)`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn inv_ring_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      value: &[Limb; N],
      bits: u32,
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      if bits == 0 {
        return;
      }
      if const { N < THRESHOLDS.hensel_halves } {
        inv_ring_into(out, value, bits, &mut [], PLAIN);
        return;
      }
      inv_ring_bits_into(out, (value, bits), place);
    }

    /// `lhs * rhs / 2^bits` modulo `modulus` by CIOS when the operands fill fewer than `N` limbs.
    #[inline(never)]
    const fn mul_redc_cios_short<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      len: usize,
      (inv, bits): (Limb, u32),
    ) -> [Limb; N] {
      let mut product = [0; N];
      montgomery_cios(
        product.split_at_mut(len).0,
        lhs.split_at(len).0,
        rhs,
        modulus.split_at(len).0,
        inv,
        bits,
      );
      product
    }

    /// `lhs * rhs / 2^bits` modulo `modulus` by CIOS over the first `len` limbs of `lhs` and of
    /// `modulus`, which hold both values, in the array that it returns. `rhs` adds steps, not
    /// limbs: the sum stays below `lhs + modulus`, which these limbs and one bit hold. Requires
    /// `inv` checked and lifted, and `bits >= 1`.
    #[inline]
    const fn mul_redc_cios<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      len: usize,
      reduction: (Limb, u32),
    ) -> [Limb; N] {
      if len == N {
        let mut product = [0; N];
        montgomery_cios(&mut product, lhs, rhs, modulus, reduction.0, reduction.1);
        product
      } else {
        mul_redc_cios_short(lhs, rhs, modulus, len, reduction)
      }
    }

    /// Writes `t / 2^bits` modulo `modulus` into the zeroed `out`, for the product `t` of an
    /// operand of `a` significant limbs with another value below `2^bits`, in `buffer`.
    #[inline]
    const fn montgomery_reduce_into<const N: usize>(
      out: &mut [Limb; N],
      buffer: &mut [Limb],
      modulus: &[Limb; N],
      a: usize,
      m: usize,
      inv: Limb,
      bits: u32,
    ) {
      let over = montgomery_rows(buffer, modulus.split_at(m).0, inv, bits);
      let out_len = larger(a, m);
      montgomery_finish(
        out.split_at_mut(out_len).0,
        buffer,
        over,
        modulus.split_at(out_len).0,
        bits,
      );
    }

    /// Whether `inv` matches `modulus` at width `bits` for Montgomery reduction.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn montgomery_ready<const N: usize>(
      modulus: &[Limb; N],
      inv: u64,
      bits: u32,
    ) -> bool {
      bits != 0 && !modulus.is_empty() && montgomery_inverse_matches(modulus, inv, bits)
    }

    /// Exact limbs of working space that `mul_redc_in` uses for nonzero operands of `a` and `b`
    /// significant limbs and an odd modulus of `m` significant limbs at `bits` bits: the reduction
    /// buffer of `max(a + b, ceil(bits / B) + m)` limbs and the product's scratch. It saturates.
    const fn mul_redc_need(a: usize, b: usize, m: usize, bits: u32, t: Thresholds) -> usize {
      let w = bits.div_ceil(Limb::BITS) as usize;
      larger(a.saturating_add(b), w.saturating_add(m)).saturating_add(multiply_need(a, b, t))
    }

    /// Closed-form bound on `mul_redc_need` for any operands of a storage of `n` limbs: zero below
    /// `t.karatsuba` (where CIOS runs in the result), and five arrays from `t.karatsuba` (two for
    /// the reduction buffer and at most three for `multiply`). Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn mul_redc_bound(n: usize, t: Thresholds) -> usize {
      if n < t.karatsuba {
        0
      } else {
        n.saturating_mul(5)
      }
    }

    /// The arrays of the storage that hold the working space of `mul_redc_bits` for a storage of
    /// `n` limbs: none below the Karatsuba threshold, where CIOS runs in the result, and five from
    /// it.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn mul_redc_arrays(n: usize) -> usize {
      if n < THRESHOLDS.karatsuba { 0 } else { 5 }
    }

    /// Writes `lhs * rhs / 2^bits` modulo `modulus` in the separated form into the zeroed `out`.
    const fn mul_redc_into<const N: usize>(
      out: &mut [Limb; N],
      (lhs, rhs, modulus): (&[Limb; N], &[Limb; N], &[Limb; N]),
      (a, b, m): (usize, usize, usize),
      (inv, bits): (Limb, u32),
      work: &mut [Limb],
      t: Thresholds,
    ) {
      debug_assert!(
        a > 0 && b > 0 && m > 0 && work.len() >= mul_redc_need(a, b, m, bits, t),
        "the working space is short"
      );
      let w = bits.div_ceil(Limb::BITS) as usize;
      let buf_len = larger(a + b, w + m);
      let (buffer, scratch) = work.split_at_mut(buf_len);
      multiply(
        buffer.split_at_mut(a + b).0,
        lhs.split_at(a).0,
        rhs.split_at(b).0,
        scratch,
        t,
      );
      let mut i = a + b;
      while i < buf_len {
        buffer[i] = 0;
        i += 1;
      }
      montgomery_reduce_into(out, buffer, modulus, a, m, inv, bits);
    }

    /// `lhs * rhs / 2^bits` modulo `modulus` in the separated form, with `a`, `b` and `m` the
    /// significant limbs of the three values, computed in `work`, which holds at least
    /// `mul_redc_need(a, b, m, bits, t)` limbs: the product of the significant limbs by `multiply`,
    /// then `montgomery_reduce_into`. Requires nonzero operands and `inv` checked and lifted.
    #[cfg(test)]
    const fn mul_redc_in<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      lens: (usize, usize, usize),
      reduction: (Limb, u32),
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      mul_redc_into(&mut out, (lhs, rhs, modulus), lens, reduction, work, t);
      out
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `lhs * rhs / 2^bits` modulo `modulus`, Montgomery's product at the width `bits`, or `None`
      /// if `inv` does not belong to `modulus`: if `bits == 0`, or if the lowest `min(64, bits)`
      /// bits of `modulus * inv` are not all ones, as for every even modulus. The result is below
      /// `modulus` when `lhs` is, and below `lhs` otherwise. Requires `bits <= B * N` and the
      /// three values below `2^bits`.
      const fn mul_redc_bits;

      /// `lhs * rhs / 2^bits` modulo `modulus`, placing working space according to `place`.
      /// Requires `bits <= B * N` and the three values below `2^bits`.
      #[inline]
      fn mul_redc_bits_at;

      /// Writes `lhs * rhs / 2^bits` modulo `modulus` into the zeroed `out`.
      fn mul_redc_bits_into;

      entry<const N: usize>(
        lhs: &[Limb; N],
        rhs: &[Limb; N],
        modulus: &[Limb; N],
        inv: u64,
        bits: u32,
      ) {
        if bits == 0 {
          return None;
        }
        let [m0, ..] = modulus as &[Limb] else {
          return None;
        };
        if !montgomery_inverse_matches(modulus, inv, bits) {
          return None;
        }
        let (a, b) = (significant_limbs(lhs), significant_limbs(rhs));
        if a == 0 || b == 0 {
          return Some([0; N]);
        }
        let lens = (a, b, significant_limbs(modulus));
        let reduction = (montgomery_limb_inverse(*m0, inv), bits);
        // From the Karatsuba threshold the product of the significant limbs and the rows cost fewer
        // limb products than CIOS, and below it a width declares no reduction buffer.
        if const { N < THRESHOLDS.karatsuba } {
          let len = larger(lens.0, lens.2);
          return Some(mul_redc_cios(lhs, rhs, modulus, len, reduction));
        }
      }
      write(
        lhs: &[Limb; N],
        rhs: &[Limb; N],
        modulus: &[Limb; N],
        lens: (usize, usize, usize),
        reduction: (Limb, u32),
      ) {
        |out, work, t| mul_redc_into(out, (lhs, rhs, modulus), lens, reduction, work, t)
      }
      need: |t| mul_redc_need(lens.0, lens.1, lens.2, reduction.1, t),
      bound: mul_redc_bound,
      arrays: mul_redc_arrays => 5;
      single: mul_redc_cios(lhs, rhs, modulus, larger(lens.0, lens.2), reduction),
      budget: 0,
    }

    /// Writes `lhs * rhs / 2^bits` modulo `modulus` by CIOS into `out` when `len < N`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    const fn montgomery_cios_short<const N: usize>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      len: usize,
      (inv, bits): (Limb, u32),
    ) {
      montgomery_cios(
        out.split_at_mut(len).0,
        lhs.split_at(len).0,
        rhs,
        modulus.split_at(len).0,
        inv,
        bits,
      );
    }

    /// Writes `lhs * rhs / 2^bits` modulo `modulus` into `out` (already zeroed when `ZEROED`
    /// holds). Requires `montgomery_ready(modulus, inv, bits)`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn mul_redc_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      (inv, bits): (u64, u32),
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let [m0, ..] = modulus as &[Limb] else {
        return;
      };
      let (a, b) = (significant_limbs(lhs), significant_limbs(rhs));
      if a == 0 || b == 0 {
        return;
      }
      let lens = (a, b, significant_limbs(modulus));
      let reduction = (montgomery_limb_inverse(*m0, inv), bits);
      if const { N < THRESHOLDS.karatsuba } {
        let len = larger(lens.0, lens.2);
        if len == N {
          montgomery_cios(out, lhs, rhs, modulus, reduction.0, reduction.1);
        } else {
          montgomery_cios_short(out, lhs, rhs, modulus, len, reduction);
        }
        return;
      }
      mul_redc_bits_into(out, (lhs, rhs, modulus, lens, reduction), place);
    }

    /// Exact limbs of working space that `square_redc_in` uses for a nonzero operand of `a`
    /// significant limbs and an odd modulus of `m` significant limbs at `bits` bits: the reduction
    /// buffer of `max(2 * a, ceil(bits / B) + m)` limbs and the squaring's scratch. It saturates.
    const fn square_redc_need(a: usize, m: usize, bits: u32, t: Thresholds) -> usize {
      let w = bits.div_ceil(Limb::BITS) as usize;
      larger(a.saturating_mul(2), w.saturating_add(m)).saturating_add(square_need(a, t))
    }

    /// Closed-form bound on `square_redc_need` for any operands of a storage of `n` limbs: zero at
    /// no limbs, two arrays below `t.square_karatsuba`, and five arrays from `t.square_karatsuba`.
    /// Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn square_redc_bound(n: usize, t: Thresholds) -> usize {
      if n == 0 {
        0
      } else if n < t.square_karatsuba {
        n.saturating_mul(2)
      } else {
        n.saturating_mul(5)
      }
    }

    /// The arrays of the storage that hold the working space of `square_redc_bits` for a storage of
    /// `n` limbs: none at no limbs, two below the squaring Karatsuba threshold, and five from it.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn square_redc_arrays(n: usize) -> usize {
      if n == 0 {
        0
      } else if n < THRESHOLDS.square_karatsuba {
        2
      } else {
        5
      }
    }

    /// Writes `value * value / 2^bits` modulo `modulus` in the separated form into the zeroed `out`.
    const fn square_redc_into<const N: usize>(
      out: &mut [Limb; N],
      value: &[Limb; N],
      modulus: &[Limb; N],
      (a, m): (usize, usize),
      (inv, bits): (Limb, u32),
      work: &mut [Limb],
      t: Thresholds,
    ) {
      debug_assert!(
        a > 0 && m > 0 && work.len() >= square_redc_need(a, m, bits, t),
        "the working space is short"
      );
      let w = bits.div_ceil(Limb::BITS) as usize;
      let buf_len = larger(2 * a, w + m);
      let (buffer, scratch) = work.split_at_mut(buf_len);
      square(
        buffer.split_at_mut(2 * a).0,
        value.split_at(a).0,
        scratch,
        t,
      );
      let mut i = 2 * a;
      while i < buf_len {
        buffer[i] = 0;
        i += 1;
      }
      montgomery_reduce_into(out, buffer, modulus, a, m, inv, bits);
    }

    /// `value * value / 2^bits` modulo `modulus` in the separated form, with `a` and `m` the
    /// significant limbs of the two values, computed in `work`, which holds at least
    /// `square_redc_need(a, m, bits, t)` limbs: the squaring of the significant limbs by `square`,
    /// which computes each product of two limbs once, then `montgomery_reduce_into`. Requires
    /// nonzero `value` and `inv` checked and lifted.
    #[cfg(any(test, not(target_pointer_width = "16")))]
    const fn square_redc_in<const N: usize>(
      value: &[Limb; N],
      modulus: &[Limb; N],
      lens: (usize, usize),
      reduction: (Limb, u32),
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      square_redc_into(&mut out, value, modulus, lens, reduction, work, t);
      out
    }

    /// `square_redc_in` with the schoolbook squaring, which takes no scratch, in two arrays of the
    /// storage, kept in its own frame, or, on a 16-bit target and where no object holds the two,
    /// CIOS, which takes no working space.
    #[inline(never)]
    const fn square_redc_plain<const N: usize>(
      value: &[Limb; N],
      modulus: &[Limb; N],
      lens: (usize, usize),
      reduction: (Limb, u32),
    ) -> [Limb; N] {
      #[cfg(not(target_pointer_width = "16"))]
      if const { arrays_fit_object(2, N) } {
        const { assert!(square_redc_bound(N, PLAIN) <= N.saturating_mul(2)) };
        let mut work: [[Limb; N]; 2] = [[0; N]; 2];
        let work = work.as_flattened_mut();
        return square_redc_in(value, modulus, lens, reduction, work, PLAIN);
      }
      mul_redc_cios(value, value, modulus, larger(lens.0, lens.1), reduction)
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `value * value / 2^bits` modulo `modulus`, as `mul_redc_bits` gives the product of
      /// `value` with itself, or `None` as it does.
      const fn square_redc_bits;

      /// `value * value / 2^bits` modulo `modulus`, placing working space according to `place`.
      /// Requires `bits <= B * N` and both values below `2^bits`.
      fn square_redc_bits_at;

      /// Writes `value * value / 2^bits` modulo `modulus` into the zeroed `out`.
      fn square_redc_bits_into;

      entry<const N: usize>(value: &[Limb; N], modulus: &[Limb; N], inv: u64, bits: u32) {
        if bits == 0 {
          return None;
        }
        let [m0, ..] = modulus as &[Limb] else {
          return None;
        };
        if !montgomery_inverse_matches(modulus, inv, bits) {
          return None;
        }
        let a = significant_limbs(value);
        if a == 0 {
          return Some([0; N]);
        }
        let lens = (a, significant_limbs(modulus));
        let reduction = (montgomery_limb_inverse(*m0, inv), bits);
      }
      write(
        value: &[Limb; N],
        modulus: &[Limb; N],
        lens: (usize, usize),
        reduction: (Limb, u32),
      ) {
        |out, work, t| square_redc_into(out, value, modulus, lens, reduction, work, t)
      }
      need: |t| square_redc_need(lens.0, lens.1, reduction.1, t),
      bound: square_redc_bound,
      arrays: square_redc_arrays => 2, 5;
      single: square_redc_plain(value, modulus, lens, reduction),
      budget: 2,
    }

    /// Writes `value * value / 2^bits` modulo `modulus` into `out` (already zeroed when `ZEROED`
    /// holds). Requires `montgomery_ready(modulus, inv, bits)`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn square_redc_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      value: &[Limb; N],
      modulus: &[Limb; N],
      (inv, bits): (u64, u32),
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let [m0, ..] = modulus as &[Limb] else {
        return;
      };
      let a = significant_limbs(value);
      if a == 0 {
        return;
      }
      let lens = (a, significant_limbs(modulus));
      let reduction = (montgomery_limb_inverse(*m0, inv), bits);
      square_redc_bits_into(out, (value, modulus, lens, reduction), place);
    }

    /// The value of a trimmed slice, or, where `SIGNED`, the magnitude of an integer in two's
    /// complement, which the arithmetic modulo a modulus reads without a copy. Its kernels are
    /// written once over this view, for both layers. `SIGNED` is a constant of each instance: where
    /// it is false, the view is the slice, and nothing reads the other two fields.
    ///
    /// The magnitude of a negative integer is `2^(B * n)` less the value of `limbs`, for their
    /// count `n`: to add it to `n` limbs is to subtract `limbs` from them, with a carry where that
    /// does not borrow, and the other way round. So the kernels of the slices compute with a
    /// magnitude of either sign.
    #[derive(Clone, Copy)]
    pub(crate) struct MagSlice<'a, const SIGNED: bool> {
      /// The low limbs of the integer, as many as the magnitude has significant ones.
      pub(crate) limbs: &'a [Limb],
      /// Whether the integer is negative.
      pub(crate) neg: bool,
      /// For a negative integer, the index of its lowest nonzero limb.
      pub(crate) first_nz: usize,
    }

    impl<'a, const SIGNED: bool> MagSlice<'a, SIGNED> {
      /// The value of the trimmed `limbs`.
      #[inline]
      pub(crate) const fn plain(limbs: &'a [Limb]) -> Self {
        Self {
          limbs,
          neg: false,
          first_nz: 0,
        }
      }

      /// The count of the significant limbs of the magnitude.
      #[inline]
      pub(crate) const fn len(&self) -> usize {
        self.limbs.len()
      }

      /// Whether the integer is negative, which it is only where `SIGNED`.
      #[inline]
      pub(crate) const fn is_negative(&self) -> bool {
        SIGNED && self.neg
      }

      /// Whether the magnitude is zero.
      #[inline]
      pub(crate) const fn is_zero(&self) -> bool {
        self.limbs.is_empty()
      }

      /// Whether the magnitude is one.
      #[inline]
      pub(crate) const fn is_one(&self) -> bool {
        self.limbs.len() == 1 && self.limb(0) == 1
      }

      /// Whether the magnitude is even, which it is where the integer is, as zero is.
      #[inline]
      pub(crate) const fn is_even(&self) -> bool {
        self.limbs.is_empty() || self.limbs[0] & 1 == 0
      }

      /// Limb `index` of the magnitude, for an index below `len`.
      #[inline]
      pub(crate) const fn limb(&self, index: usize) -> Limb {
        let limb = self.limbs[index];
        // The complement plus one, whose carry goes through the low zero limbs and ends in the
        // lowest nonzero one.
        if !SIGNED || !self.neg || index < self.first_nz {
          limb
        } else if index == self.first_nz {
          limb.wrapping_neg()
        } else {
          !limb
        }
      }

      /// Bit `index` of the magnitude, for an index below the bits of `len` limbs.
      #[inline]
      const fn bit(&self, index: u32) -> bool {
        ((self.limb((index / Limb::BITS) as usize) >> (index % Limb::BITS)) & 1) == 1
      }

      /// The number of bits of the magnitude, zero for zero.
      pub(crate) const fn bit_length(&self) -> u32 {
        let n = self.limbs.len();
        if n == 0 {
          0
        } else {
          (n as u32 - 1) * Limb::BITS + (Limb::BITS - self.limb(n - 1).leading_zeros())
        }
      }

      /// The exponent of the magnitude where it is a power of two.
      const fn exponent_of_two(&self) -> Option<u32> {
        if self.is_zero() {
          return None;
        }
        // The zeros below the lowest one are those of the integer.
        let zeros = slice_trailing_zeros(self.limbs);
        if zeros + 1 == self.bit_length() {
          Some(zeros)
        } else {
          None
        }
      }

      /// Whether the magnitude is at least `threshold`.
      const fn at_least(&self, threshold: u32) -> bool {
        // A magnitude of more limbs than 32 bits take is above every threshold.
        self.limbs.len() > 32u32.div_ceil(Limb::BITS) as usize
          || self.to_u128() >= threshold as u128
      }

      /// Whether the magnitude has at most as many limbs as 128 bits take.
      #[inline]
      pub(crate) const fn fits_u128(&self) -> bool {
        self.limbs.len() <= (128 / Limb::BITS) as usize
      }

      /// The magnitude, for which `fits_u128` holds.
      pub(crate) const fn to_u128(self) -> u128 {
        let value = slice_to_u128(self.limbs);
        if self.is_negative() {
          value.wrapping_neg() & (u128::MAX >> (128 - Limb::BITS * self.limbs.len() as u32))
        } else {
          value
        }
      }

      /// Writes the magnitude to `out`, of as many limbs.
      #[inline]
      pub(crate) const fn copy_into(&self, out: &mut [Limb]) {
        if !self.is_negative() {
          copy_limbs(out, self.limbs);
          return;
        }
        let n = self.limbs.len();
        let nz = self.first_nz;
        clear(out.split_at_mut(nz).0);
        out[nz] = self.limbs[nz].wrapping_neg();
        let mut i = nz + 1;
        while i < n {
          out[i] = !self.limbs[i];
          i += 1;
        }
      }

      /// Writes the low limbs of the magnitude to `out`, and zeros above it.
      #[inline]
      pub(crate) const fn write_into(&self, out: &mut [Limb]) {
        let n = smaller(self.limbs.len(), out.len());
        let (low, high) = out.split_at_mut(n);
        if !self.is_negative() {
          copy_limbs(low, self.limbs.split_at(n).0);
        } else if self.first_nz >= n {
          clear(low);
        } else {
          let nz = self.first_nz;
          clear(low.split_at_mut(nz).0);
          low[nz] = self.limbs[nz].wrapping_neg();
          let mut i = nz + 1;
          while i < n {
            low[i] = !self.limbs[i];
            i += 1;
          }
        }
        clear(high);
      }

      /// Writes the magnitude, shifted left by `shift` bits, to `out`, of as many limbs as it has,
      /// and returns the bits that the shift moves out of them. Requires `shift < B`.
      #[inline]
      const fn shift_left_into(&self, out: &mut [Limb], shift: u32) -> Limb {
        let n = self.limbs.len();
        let lost = shift_left_into(out, self.limbs, n, shift);
        if !self.is_negative() {
          return lost;
        }
        negate_in_place(out);
        if shift == 0 {
          0
        } else {
          self.limb(n - 1) >> (Limb::BITS - shift)
        }
      }
      /// Drops `count` low zero limbs from a nonzero magnitude (`count <= zero_limbs(self.limbs)`).
      #[inline]
      const fn drop_low_zeros(self, count: usize) -> Self {
        debug_assert!(
          count < self.limbs.len() && (!self.is_negative() || count <= self.first_nz),
          "drop_low_zeros dropped a nonzero limb"
        );
        Self {
          limbs: self.limbs.split_at(count).1,
          neg: self.neg,
          first_nz: if self.is_negative() {
            self.first_nz - count
          } else {
            0
          },
        }
      }
    }

    /// The view of `value`, signed when `SIGNED`.
    #[inline]
    const fn mag_view<const N: usize, const SIGNED: bool>(
      value: &[Limb; N],
    ) -> MagSlice<'_, SIGNED> {
      if !SIGNED {
        return MagSlice::plain(trim(value));
      }
      let view = operand_view(value, true);
      MagSlice {
        limbs: view.limbs,
        neg: view.neg,
        first_nz: view.first_nz,
      }
    }

    /// The view of `value`.
    pub(crate) const fn mag_slice<const N: usize>(value: &[Limb; N]) -> MagSlice<'_, false> {
      MagSlice::plain(trim(value))
    }

    /// Compares two magnitudes.
    const fn cmp_mag<const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
    ) -> Ordering {
      if lhs.len() < rhs.len() {
        return Ordering::Less;
      }
      if lhs.len() > rhs.len() {
        return Ordering::Greater;
      }
      let mut i = lhs.len();
      while i > 0 {
        i -= 1;
        let (a, b) = (lhs.limb(i), rhs.limb(i));
        if a < b {
          return Ordering::Less;
        }
        if a > b {
          return Ordering::Greater;
        }
      }
      Ordering::Equal
    }

    /// Whether the value of `acc` is below the magnitude `rhs`, of as many limbs.
    const fn is_below_mag<const SIGNED: bool>(acc: &[Limb], rhs: MagSlice<'_, SIGNED>) -> bool {
      let mut i = rhs.len();
      while i > 0 {
        i -= 1;
        let (a, b) = (acc[i], rhs.limb(i));
        if a != b {
          return a < b;
        }
      }
      false
    }

    /// `acc += rhs` for a magnitude of at most as many limbs, the carry through the rest of `acc`;
    /// the carry out of `acc`.
    const fn add_mag_assign<const SIGNED: bool>(
      acc: &mut [Limb],
      rhs: MagSlice<'_, SIGNED>,
    ) -> bool {
      if !rhs.is_negative() {
        return add_assign(acc, rhs.limbs);
      }
      let (low, high) = acc.split_at_mut(rhs.len());
      !sub_assign(low, rhs.limbs) && (high.is_empty() || increment(high, 1))
    }

    /// `acc += rhs` over their common length, equal; the carry out.
    const fn add_mag_n<const SIGNED: bool>(acc: &mut [Limb], rhs: MagSlice<'_, SIGNED>) -> bool {
      if rhs.is_negative() {
        !sub_assign(acc, rhs.limbs)
      } else {
        add_n(acc, rhs.limbs)
      }
    }

    /// `acc -= rhs` for a magnitude of at most as many limbs, the borrow through the rest of `acc`;
    /// the borrow out of `acc`.
    const fn sub_mag_assign<const SIGNED: bool>(
      acc: &mut [Limb],
      rhs: MagSlice<'_, SIGNED>,
    ) -> bool {
      if !rhs.is_negative() {
        return sub_assign(acc, rhs.limbs);
      }
      let (low, high) = acc.split_at_mut(rhs.len());
      !add_assign(low, rhs.limbs) && (high.is_empty() || decrement(high))
    }

    /// `acc = rhs - acc` for a value of `acc` that is at most `rhs`, over their common length,
    /// equal.
    pub(crate) const fn rsub_mag_assign<const SIGNED: bool>(
      acc: &mut [Limb],
      rhs: MagSlice<'_, SIGNED>,
    ) {
      if rhs.is_negative() {
        let carry = add_n(acc, rhs.limbs);
        negate_in_place(acc);
        // The sum passes the limbs only where `acc` is `rhs`, and leaves them zero there.
        debug_assert!(
          !carry || slice_significant(acc) == 0,
          "the difference borrowed"
        );
      } else {
        let borrow = rsub_assign(acc, rhs.limbs);
        debug_assert!(!borrow, "the difference borrowed");
      }
    }

    /// Subtracts `q * rhs` from `acc`, of as many limbs, and returns the limb that the subtraction
    /// borrows from the limbs above them.
    const fn submul_mag_limb<const SIGNED: bool>(
      acc: &mut [Limb],
      rhs: MagSlice<'_, SIGNED>,
      q: Limb,
    ) -> Limb {
      if rhs.is_negative() {
        // `q * 2^(B * n)` comes off above the limbs, less the carry of `q * limbs`, at most `q`.
        q - mul_limb_add(acc, rhs.limbs, q)
      } else {
        submul_limb(acc, 0, rhs.limbs, rhs.len(), q)
      }
    }

    /// `rp = lhs * rhs` for two magnitudes that are not zero. Requires what `multiply` does.
    const fn multiply_mag<const SIGNED: bool>(
      rp: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      scratch: &mut [Limb],
      t: Thresholds,
    ) {
      multiply(rp, lhs.limbs, rhs.limbs, scratch, t);
      // Each negative factor is `2^(B * n)` less the limbs that the product took for it: the
      // corrections, and the sign that they leave where one of the two is negative, are modulo
      // `2^(B * rp.len())`, which the product is below.
      if lhs.is_negative() {
        sub_assign(rp.split_at_mut(lhs.len()).1, rhs.limbs);
      }
      if rhs.is_negative() {
        sub_assign(rp.split_at_mut(rhs.len()).1, lhs.limbs);
      }
      if lhs.is_negative() != rhs.is_negative() {
        negate_in_place(rp);
      }
    }

    /// The remainder of `value` divided by a nonzero single limb `divisor`, without writing a
    /// quotient: short values below `RECIPROCAL_LIMBS` divide from the top limb down, and longer
    /// ones divide by the shifted divisor's reciprocal.
    #[inline]
    const fn remainder_by_limb<const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      divisor: Limb,
    ) -> Limb {
      debug_assert!(divisor != 0, "attempt to divide by zero");
      divide_word::<SIGNED, false, false, false>(&mut [], value, divisor).0
    }

    /// The magnitude `value` modulo a nonzero single limb `divisor`, without a division where it is
    /// below it.
    const fn limb_residue<const SIGNED: bool>(value: MagSlice<'_, SIGNED>, divisor: Limb) -> Limb {
      if value.is_zero() {
        0
      } else if value.len() == 1 && value.limb(0) < divisor {
        value.limb(0)
      } else {
        remainder_by_limb(value, divisor)
      }
    }

    /// Returns `true` when reducing the magnitude `value` modulo `modulus` requires working space:
    /// a modulus of at least two limbs and a dividend either longer than the modulus or at least
    /// `B / 2` bits wider at the same limb length.
    pub(crate) const fn rem_takes_work<const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> bool {
      let (vn, mn) = (value.len(), modulus.len());
      mn >= 2
        && (vn > mn
          || (vn == mn
            && modulus.limb(mn - 1).leading_zeros()
              >= value.limb(vn - 1).leading_zeros() + Limb::BITS / 2))
    }

    /// The limbs of working space that `residue_into` uses where `rem_takes_work` holds, for a
    /// dividend of `vn` significant limbs and a modulus of `mn`: the dividend with the limb above
    /// it, the modulus, and, for a long modulus and a long quotient, the quotient and the scratch
    /// of the division by halves for the normalized dividend, of `vn + 1` limbs where `carry`, the
    /// normalizing shift's carry out of the top limb, and of `vn` otherwise. It saturates.
    const fn rem_slice_need(vn: usize, mn: usize, carry: bool, t: Thresholds) -> usize {
      if mn < 2 || vn < mn {
        return 0;
      }
      let halves = if mn >= t.division_halves && vn >= mn.saturating_add(t.division_halves) {
        let nn = if carry { vn + 1 } else { vn };
        (nn - mn).saturating_add(divide_by_halves_need(nn, mn, t))
      } else {
        0
      };
      vn.saturating_add(1)
        .saturating_add(mn)
        .saturating_add(halves)
    }

    /// The larger of the two needs that `rem_slice_need` gives for `vn` and `mn`, for a caller that
    /// knows the lengths of the operands alone.
    const fn rem_slice_need_by_lengths(vn: usize, mn: usize, t: Thresholds) -> usize {
      larger(
        rem_slice_need(vn, mn, false, t),
        rem_slice_need(vn, mn, true, t),
      )
    }

    /// The limbs of working space that `residue_into` uses for the magnitude `value` and the
    /// nonzero `modulus`: none where `rem_takes_work` does not hold.
    pub(crate) const fn residue_need<const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      t: Thresholds,
    ) -> usize {
      if !rem_takes_work(value, modulus) {
        return 0;
      }
      let (vn, mn) = (value.len(), modulus.len());
      let carry = value.limb(vn - 1).leading_zeros() < modulus.limb(mn - 1).leading_zeros();
      rem_slice_need(vn, mn, carry, t)
    }

    /// Writes the magnitude `value` modulo the nonzero `modulus` into `out`, of as many limbs as
    /// `modulus`, using `work` only when `rem_takes_work` holds.
    pub(crate) const fn residue_into<const SIGNED: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let (vn, mn) = (value.len(), modulus.len());
      debug_assert!(mn >= 1 && out.len() == mn, "invalid residue_into lengths");
      if matches!(cmp_mag(value, modulus), Ordering::Less) {
        let (low, high) = out.split_at_mut(vn);
        value.copy_into(low);
        clear(high);
        return;
      }
      if mn == 1 {
        out[0] = remainder_by_limb(value, modulus.limb(0));
        return;
      }
      let shift = modulus.limb(mn - 1).leading_zeros();
      if vn == mn && shift < value.limb(vn - 1).leading_zeros() + Limb::BITS / 2 {
        value.copy_into(out);
        let vz = value.limb(vn - 1).leading_zeros();
        if vz == shift {
          let borrow = sub_mag_assign(out, modulus);
          debug_assert!(!borrow, "same-bit-length remainder borrowed");
        } else {
          let est = top_bits(value.limb(vn - 1), value.limb(vn - 2), vz)
            / top_bits(modulus.limb(mn - 1), modulus.limb(mn - 2), vz);
          if submul_mag_limb(out, modulus, est) != 0 {
            let carry = add_mag_n(out, modulus);
            debug_assert!(carry, "the add-back cancels the borrow");
          }
        }
        return;
      }
      debug_assert!(
        work.len() >= residue_need(value, modulus, t),
        "the working space is short"
      );
      let (np, rest) = work.split_at_mut(vn + 1);
      let (dp, rest) = rest.split_at_mut(mn);
      let lost = modulus.shift_left_into(dp, shift);
      debug_assert!(lost == 0, "normalization dropped divisor bits");
      let top = value.shift_left_into(np.split_at_mut(vn).0, shift);
      np[vn] = top;
      let nn = if top != 0 { vn + 1 } else { vn };
      let (np, _) = np.split_at_mut(nn);
      let v = reciprocal_pair(dp[mn - 1], dp[mn - 2]);
      if mn >= t.division_halves && vn >= mn + t.division_halves {
        let qn = nn - mn;
        let (qp, scratch) = rest.split_at_mut(qn);
        let _ = divide_by_halves(qp, np, dp, v, scratch, t);
      } else {
        let _ = divide_schoolbook(np, dp, v);
      }
      let mut i = 0;
      while i < mn {
        let mut limb = np[i] >> shift;
        if shift > 0 && i + 1 < mn {
          limb |= np[i + 1] << (Limb::BITS - shift);
        }
        out[i] = limb;
        i += 1;
      }
    }

    /// Replaces the residue in `acc`, of as many limbs as `modulus` and below it, with that of its
    /// negation.
    pub(crate) const fn negate_residue<const SIGNED: bool>(
      acc: &mut [Limb],
      modulus: MagSlice<'_, SIGNED>,
    ) {
      if slice_significant(acc) > 0 {
        rsub_mag_assign(acc, modulus);
      }
    }

    /// The value of `dividend[..len]`, trimmed, modulo the nonzero magnitude `modulus`, by a
    /// division step in `dividend` and in two arrays of the storage: the modulus, whose place the
    /// remainder takes, and its normalized copy.
    const fn remainder_in_place<const N: usize, const SIGNED: bool>(
      dividend: &mut [Limb],
      len: usize,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let (mut out, mut scratch) = ([0; N], [0; N]);
      let mn = modulus.len();
      let value = dividend.split_at(len).0;
      if len < mn || (len == mn && is_below_mag(value, modulus)) {
        copy_limbs(out.split_at_mut(len).0, value);
        return out;
      }
      modulus.copy_into(out.split_at_mut(mn).0);
      rem_step_in_place(dividend, len, &mut out, mn, &mut scratch, THRESHOLDS);
      out
    }

    /// The magnitude `value` modulo the nonzero `modulus`, in three arrays of the storage, each an
    /// object of its own.
    #[inline(never)]
    pub(crate) const fn residue_single_arrays<const N: usize, const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let mut dividend = [0; N];
      value.copy_into(dividend.split_at_mut(value.len()).0);
      remainder_in_place(&mut dividend, value.len(), modulus)
    }

    /// Builds a strictly increasing geometric ladder of at most 170 limb lengths from `min_t` up
    /// to `n`, independent of `n` at every interior point so monotone recurrences evaluated along
    /// the ladder stay monotone in `n`.
    const fn build_up_ladder(n: usize, min_t: usize) -> ([usize; 170], usize) {
      let mut pts = [0usize; 170];
      let mut len = 0;
      let mut cur = min_t;
      while cur < n {
        pts[len] = cur;
        len += 1;
        let step = if cur >= 3 { cur / 3 } else { 1 };
        if step >= n - cur {
          break;
        }
        cur += step;
      }
      pts[len] = n;
      len += 1;
      (pts, len)
    }

    /// Reads the value at the smallest ladder point in `pts[..end]` that is at least `target`, or
    /// zero below `min_t`.
    const fn lookup_up_ladder(
      pts: &[usize; 170],
      dp: &[usize; 170],
      end: usize,
      target: usize,
      min_t: usize,
    ) -> usize {
      if target < min_t {
        return 0;
      }
      let mut j = end - 1;
      while j > 0 && pts[j - 1] >= target {
        j -= 1;
      }
      dp[j]
    }

    /// Monotone `O(log n)` upper bound on `square_need(r, t)` for all `1 <= r <= n`.
    const fn square_need_upto(n: usize, t: Thresholds) -> usize {
      let min_t = larger(t.square_karatsuba, 2);
      if n < min_t {
        return 0;
      }
      let (pts, len) = build_up_ladder(n, min_t);
      let mut dp = [0usize; 170];
      let mut i = 0;
      while i < len {
        let x = pts[i];
        let mut best = if i > 0 { dp[i - 1] } else { 0 };
        let r_k = if t.square_toom3 > min_t {
          smaller(x, t.square_toom3 - 1)
        } else {
          0
        };
        if r_k >= min_t {
          let hk = r_k - r_k / 2;
          best = larger(
            best,
            hk.saturating_mul(2)
              .saturating_add(lookup_up_ladder(&pts, &dp, i, hk, min_t)),
          );
        }
        let min_3 = larger(t.square_toom3, 3);
        if x >= min_3 {
          let r_3 = if t.square_toom4 > t.square_toom3 {
            smaller(x, t.square_toom4 - 1)
          } else {
            x
          };
          if r_3 >= min_3 {
            let k3 = r_3.div_ceil(3);
            best = larger(
              best,
              k3.saturating_mul(6)
                .saturating_add(6)
                .saturating_add(lookup_up_ladder(&pts, &dp, i, k3 + 1, min_t)),
            );
          }
        }
        if x >= larger(t.square_toom4, 4) {
          let k4 = x.div_ceil(4);
          let rec = larger(k4 + 1, lookup_up_ladder(&pts, &dp, i, k4 + 1, min_t));
          best = larger(
            best,
            k4.saturating_mul(8).saturating_add(8).saturating_add(rec),
          );
        }
        dp[i] = best;
        i += 1;
      }
      dp[len - 1]
    }

    /// Monotone `O(log n)` upper bound on `multiply_need(a, b, t)` for all `1 <= b <= a <= n`.
    const fn mul_bal_need_upto(n: usize, t: Thresholds) -> usize {
      let min_t = larger(t.karatsuba, 2);
      if n < min_t {
        return 0;
      }
      let (pts, len) = build_up_ladder(n, min_t);
      let mut dp = [0usize; 170];
      let mut i = 0;
      while i < len {
        let x = pts[i];
        let mut best = if i > 0 { dp[i - 1] } else { 0 };
        let h = x - x / 2;
        best = larger(
          best,
          h.saturating_mul(2)
            .saturating_add(lookup_up_ladder(&pts, &dp, i, h, min_t)),
        );
        if x >= larger(t.toom3, 3) {
          let k3 = x.div_ceil(3);
          best = larger(
            best,
            k3.saturating_mul(6)
              .saturating_add(6)
              .saturating_add(lookup_up_ladder(&pts, &dp, i, k3 + 1, min_t)),
          );
        }
        if x >= larger(t.toom4, 4) {
          let k4 = x.div_ceil(4);
          let rec = larger(k4 + 1, lookup_up_ladder(&pts, &dp, i, k4 + 1, min_t));
          best = larger(
            best,
            k4.saturating_mul(8).saturating_add(8).saturating_add(rec),
          );
        }
        dp[i] = best;
        i += 1;
      }
      dp[len - 1]
    }

    /// Monotone `O(log n)` upper bound on `multiply_need(a, b, t)` for `1 <= a <= an` and
    /// `1 <= b <= bn`.
    const fn multiply_need_upto(an: usize, bn: usize, t: Thresholds) -> usize {
      let (an, bn) = if an < bn { (bn, an) } else { (an, bn) };
      let min_t = larger(t.karatsuba, 2);
      if bn < min_t {
        return 0;
      }
      let mut best = 0;
      let b_p2 = smaller(bn, an / 2);
      if b_p2 >= min_t {
        best = larger(
          best,
          b_p2.saturating_mul(2).saturating_add(mul_bal_need_upto(b_p2, t)),
        );
      }
      let b_p1 = smaller(bn, an.div_ceil(2));
      if b_p1 >= min_t {
        best = larger(
          best,
          (b_p1.saturating_mul(2) - 1).saturating_add(mul_bal_need_upto(b_p1, t)),
        );
      }
      let a_k = smaller(an, bn.saturating_mul(2) - 1);
      if a_k >= min_t {
        let hk = a_k - a_k / 2;
        best = larger(
          best,
          hk.saturating_mul(2).saturating_add(mul_bal_need_upto(hk, t)),
        );
      }
      let k3_max = (bn - 1) / 2;
      if k3_max >= 1 {
        let a_3 = smaller(an, k3_max.saturating_mul(3));
        if a_3 >= larger(t.toom3, 3) {
          let k3 = a_3.div_ceil(3);
          best = larger(
            best,
            k3.saturating_mul(6)
              .saturating_add(6)
              .saturating_add(mul_bal_need_upto(k3 + 1, t)),
          );
        }
      }
      let k4_max = (bn - 1) / 3;
      if k4_max >= 1 {
        let a_4 = smaller(an, k4_max.saturating_mul(4));
        if a_4 >= larger(t.toom4, 4) {
          let k4 = a_4.div_ceil(4);
          let rec = larger(k4 + 1, mul_bal_need_upto(k4 + 1, t));
          best = larger(
            best,
            k4.saturating_mul(8).saturating_add(8).saturating_add(rec),
          );
        }
      }
      best
    }

    /// Monotone `O(log n)` upper bound on `divide_halves_need(m, t)` for `m <= n`.
    const fn divide_halves_need_upto(n: usize, t: Thresholds) -> usize {
      let mut best = 0;
      let mut cur = n;
      let min_d = larger(t.division_halves, 2);
      while cur >= min_d {
        let hi = cur.div_ceil(2);
        let lo = cur / 2;
        best = larger(best, cur.saturating_add(multiply_need_upto(hi, lo, t)));
        cur = hi;
      }
      best
    }

    /// Monotone upper bound on `rem_slice_need(vn, mn, carry, t)` across `1 <= vn <= max_vn` and
    /// either `carry`. It saturates.
    const fn rem_slice_need_upto(max_vn: usize, mn: usize, t: Thresholds) -> usize {
      if mn < 2 || max_vn < mn {
        return 0;
      }
      let halves = if mn >= t.division_halves && max_vn >= mn.saturating_add(t.division_halves) {
        (max_vn + 1 - mn).saturating_add(larger(
          divide_halves_need_upto(mn, t),
          mn.saturating_add(multiply_need_upto(mn - 1, mn / 2, t)),
        ))
      } else {
        0
      };
      max_vn
        .saturating_add(1)
        .saturating_add(mn)
        .saturating_add(halves)
    }

    /// Monotone `O(log mn)` upper bound on `rem_wide_total_need(p, mn, carry, t)` for
    /// `1 <= p <= 2 * mn` and either `carry`.
    const fn rem_wide_2mn_upto(mn: usize, t: Thresholds) -> usize {
      if mn < 2 {
        return mn.saturating_mul(2);
      }
      if mn < t.division_halves {
        return mn.saturating_mul(3).saturating_add(1);
      }
      let mut best = mn
        .saturating_mul(4)
        .saturating_add(2)
        .saturating_add(divide_halves_need_upto(mn, t));
      if mn >= t.division_halves.saturating_add(t.karatsuba) {
        let m_hi = mn.saturating_mul(2) / 3;
        let half = mn / 2;
        let third = mn / 3;
        let b1 = mn
          .saturating_mul(3)
          .saturating_add(2)
          .saturating_add(m_hi.saturating_mul(2))
          .saturating_add(multiply_need_upto(m_hi, half, t));
        let b2 = mn
          .saturating_mul(3)
          .saturating_add(2)
          .saturating_add(half.saturating_mul(2))
          .saturating_add(multiply_need_upto(mn - t.division_halves, half, t));
        let b3 = mn
          .saturating_mul(5)
          .saturating_add(2)
          .saturating_add(mul_bal_need_upto(third, t));
        best = larger(larger(best, b1), larger(b2, b3));
      }
      best
    }

    /// Total limbs of `work` that `rem_wide_in` touches when `work[..pn]` holds the dividend, of
    /// `pn` significant limbs, and `divisor` has `mn`: with the dividend's own limbs, those of
    /// `rem_slice_need`, whose `carry` it takes. It saturates.
    const fn rem_wide_total_need(pn: usize, mn: usize, carry: bool, t: Thresholds) -> usize {
      if mn < 2 || pn < mn {
        pn
      } else {
        rem_slice_need(pn, mn, carry, t)
      }
    }

    /// The most that `rem_wide_total_need` gives for the product of two nonzero factors of `pn`
    /// limbs together, which has `pn` or `pn - 1` significant limbs: a longer dividend can take
    /// less scratch.
    const fn rem_product_need(pn: usize, mn: usize, t: Thresholds) -> usize {
      let shorter = pn.saturating_sub(1);
      larger(
        larger(
          rem_wide_total_need(pn, mn, false, t),
          rem_wide_total_need(pn, mn, true, t),
        ),
        larger(
          rem_wide_total_need(shorter, mn, false, t),
          rem_wide_total_need(shorter, mn, true, t),
        ),
      )
    }

    /// Reduces the dividend in `work[..pn]` modulo the nonzero magnitude `divisor` in place,
    /// writing the remainder into `out`, of as many limbs as `divisor`. Requires `work` to hold at
    /// least the limbs that `rem_wide_total_need` gives for the significant length of
    /// `work[..pn]`.
    const fn rem_wide_in<const SIGNED: bool>(
      out: &mut [Limb],
      work: &mut [Limb],
      pn: usize,
      divisor: MagSlice<'_, SIGNED>,
      t: Thresholds,
    ) {
      let mn = divisor.len();
      debug_assert!(
        mn >= 1 && out.len() == mn && work.len() >= pn,
        "invalid rem_wide_in lengths"
      );
      let pn_sig = slice_significant(work.split_at(pn).0);
      if pn_sig < mn {
        let (low, high) = out.split_at_mut(pn_sig);
        copy_limbs(low, work.split_at(pn_sig).0);
        clear(high);
        return;
      }
      if mn == 1 {
        let dividend = MagSlice::<false>::plain(work.split_at(pn_sig).0);
        out[0] = remainder_by_limb(dividend, divisor.limb(0));
        return;
      }
      let shift = divisor.limb(mn - 1).leading_zeros();
      debug_assert!(
        work.len() >= rem_wide_total_need(pn_sig, mn, work[pn_sig - 1].leading_zeros() < shift, t),
        "the working space is short"
      );
      let (dividend, rest) = work.split_at_mut(pn_sig + 1);
      let (dp, after_dp) = rest.split_at_mut(mn);
      let lost = divisor.shift_left_into(dp, shift);
      debug_assert!(lost == 0, "normalization dropped divisor bits");
      let top = if shift == 0 {
        0
      } else {
        shl_assign(dividend.split_at_mut(pn_sig).0, shift)
      };
      dividend[pn_sig] = top;
      let nn = if top != 0 { pn_sig + 1 } else { pn_sig };
      let (np, _) = dividend.split_at_mut(nn);
      let v = reciprocal_pair(dp[mn - 1], dp[mn - 2]);
      if mn >= t.division_halves && pn_sig >= mn + t.division_halves {
        let qn = nn - mn;
        let (qp, scratch) = after_dp.split_at_mut(qn);
        let _ = divide_by_halves(qp, np, dp, v, scratch, t);
      } else {
        let _ = divide_schoolbook(np, dp, v);
      }
      let mut i = 0;
      while i < mn {
        let mut limb = np[i] >> shift;
        if shift > 0 && i + 1 < mn {
          limb |= np[i + 1] << (Limb::BITS - shift);
        }
        out[i] = limb;
        i += 1;
      }
    }

    /// Whether `mul_mod_into` reduces operands of `long` limbs and of `other`, no more, before it
    /// multiplies them, modulo a modulus of `mn`. That saves the rows of the product and of its
    /// reduction for the limbs that `long` has above `mn`, and takes a division of its own, whose
    /// reciprocal and shifts cost about 16 limb products: an operand that is hardly longer than the
    /// modulus multiplies as it is.
    const fn reduces_first(long: usize, other: usize, mn: usize) -> bool {
      let more = long.saturating_sub(mn);
      more.saturating_mul(other) >= 16 && more.saturating_mul(8) >= mn
    }

    /// At least the limbs of working space that `mul_mod_into` takes for nonzero operands of `la`
    /// and `lb` significant limbs and a modulus of `mn`. It saturates.
    ///
    /// For operands that multiply as they are, the product and its scratch, or the reduction of any
    /// product of these lengths. Where `reduces_first` holds, the division that reduces the longer
    /// one, and then the same for its residue, of any length up to that of the modulus; the residue
    /// of a second one keeps `mn` limbs beside the division that gives it and beside the product.
    pub(crate) const fn mul_mod_need(la: usize, lb: usize, mn: usize, t: Thresholds) -> usize {
      let (long, other) = (larger(la, lb), smaller(la, lb));
      if !reduces_first(long, other, mn) {
        let pn = la.saturating_add(lb);
        return larger(
          pn.saturating_add(multiply_need(la, lb, t)),
          rem_product_need(pn, mn, t),
        );
      }
      let first = rem_slice_need_by_lengths(long, mn, t);
      let (kept, second) = if other > mn {
        (mn, rem_slice_need_by_lengths(other, mn, t))
      } else {
        (0, 0)
      };
      let factor = smaller(other, mn);
      let pn = mn.saturating_add(factor);
      let product = pn.saturating_add(multiply_need_upto(mn, factor, t));
      larger(
        larger(first, kept.saturating_add(larger(second, product))),
        smaller(rem_slice_need_upto(pn, mn, t), rem_wide_2mn_upto(mn, t)),
      )
    }

    /// Closed-form bound on `mul_mod_need` for any operands of a storage of `n` limbs: zero at no
    /// limbs, two at one limb, `3 * n + 1` below `t.karatsuba` and `t.division_halves`, `5 * n`
    /// below `t.division_halves`, and `7 * n` from there. Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn mul_mod_bound(n: usize, t: Thresholds) -> usize {
      if n == 0 {
        0
      } else if n == 1 {
        2
      } else if n < smaller(t.karatsuba, t.division_halves) {
        n.saturating_mul(3).saturating_add(1)
      } else if n < t.division_halves {
        n.saturating_mul(5)
      } else {
        n.saturating_mul(7)
      }
    }

    /// The arrays of the storage that hold the working space of `mul_mod` for a storage of `n`
    /// limbs.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn mul_mod_arrays(n: usize) -> usize {
      if n == 0 {
        0
      } else if n == 1 {
        2
      } else if n < smaller(THRESHOLDS.karatsuba, THRESHOLDS.division_halves) {
        4
      } else if n < THRESHOLDS.division_halves {
        5
      } else {
        7
      }
    }

    /// `lhs * rhs` modulo a single-limb modulus `m0` above one, with the sign that the operands'
    /// signs give the product, as a limb.
    #[inline]
    pub(crate) const fn mul_mod_one_limb_val<const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      m0: Limb,
    ) -> Limb {
      let (l0, r0) = (limb_residue(lhs, m0), limb_residue(rhs, m0));
      let (low, high) = $carrying_mul_add(l0, r0, 0, 0);
      let rem = if high == 0 {
        low % m0
      } else {
        $div_rem_wide(high, low, m0).1
      };
      if lhs.is_negative() != rhs.is_negative() && rem != 0 {
        m0 - rem
      } else {
        rem
      }
    }

    /// `lhs * rhs` modulo a modulus of the single limb `m0` above one, with the sign that the
    /// operands' signs give the product, without working space.
    pub(crate) const fn mul_mod_one_limb<const N: usize, const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      m0: Limb,
    ) -> [Limb; N] {
      let mut out = [0; N];
      if let [low, ..] = &mut out as &mut [Limb] {
        *low = mul_mod_one_limb_val(lhs, rhs, m0);
      }
      out
    }

    /// `lhs * rhs` modulo `modulus`, the operands not zero and `modulus` above one, with the sign
    /// that the operands' signs give the product, into `out`, of as many limbs as `modulus`,
    /// computed in `work` of at least `mul_mod_need(lhs.len(), rhs.len(), modulus.len(), t)` limbs.
    ///
    /// The operands multiply into the low limbs of `work`, where the wide product is reduced in
    /// place. Where `reduces_first` holds, those longer than the modulus are reduced before, so
    /// that the product costs what the modulus's length makes it and not what theirs do: the
    /// residue of the longer one is in `out`, and that of the other at the end of `work`.
    pub(crate) const fn mul_mod_into<const SIGNED: bool>(
      out: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let mn = modulus.len();
      debug_assert!(
        !lhs.is_zero()
          && !rhs.is_zero()
          && mn >= 1
          && work.len() >= mul_mod_need(lhs.len(), rhs.len(), mn, t),
        "the working space is short"
      );
      let (long, other) = if lhs.len() < rhs.len() {
        (rhs, lhs)
      } else {
        (lhs, rhs)
      };
      let pn;
      if !reduces_first(long.len(), other.len(), mn) {
        pn = long.len() + other.len();
        let (prod, scratch) = work.split_at_mut(pn);
        multiply_mag(prod, long, other, scratch, t);
      } else {
        residue_into(out, long, modulus, work, t);
        let long = MagSlice::plain(out.split_at(slice_significant(out)).0);
        if long.is_zero() {
          return;
        }
        if other.len() <= mn {
          pn = long.len() + other.len();
          let (prod, scratch) = work.split_at_mut(pn);
          multiply_mag(prod, long, other, scratch, t);
        } else {
          let (head, residue) = work.split_at_mut(work.len() - mn);
          residue_into(residue, other, modulus, head, t);
          let other = MagSlice::plain(residue.split_at(slice_significant(residue)).0);
          if other.is_zero() {
            clear(out);
            return;
          }
          pn = long.len() + other.len();
          let (prod, scratch) = head.split_at_mut(pn);
          multiply_mag(prod, long, other, scratch, t);
        }
      }
      rem_wide_in(out, work, pn, modulus, t);
      if lhs.is_negative() != rhs.is_negative() {
        negate_residue(out, modulus);
      }
    }

    /// `mul_mod_into` in an array of the storage.
    #[cfg(test)]
    pub(crate) const fn mul_mod_in<const N: usize, const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      mul_mod_into(out_mn, lhs, rhs, modulus, work, t);
      out
    }

    /// `lhs * rhs` modulo `modulus`, as `mul_mod_into` takes them, by the schoolbook product in an
    /// object of two arrays of the storage and a division step there.
    #[inline(never)]
    const fn mul_mod_wide_array<const N: usize, const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let mut wide: [[Limb; N]; 2] = [[0; N]; 2];
      let wide = wide.as_flattened_mut();
      let (product, _) = wide.split_at_mut(lhs.len() + rhs.len());
      multiply_mag(product, lhs, rhs, &mut [], PLAIN);
      let pn = slice_significant(product);
      let mut out: [Limb; N] = remainder_in_place(wide, pn, modulus);
      if lhs.is_negative() != rhs.is_negative() {
        negate_residue(out.split_at_mut(modulus.len()).0, modulus);
      }
      out
    }

    /// `mul_mod_wide_array` of the residues of `lhs` and `rhs`, each in an array of the storage.
    #[inline(never)]
    const fn mul_mod_of_residues<const N: usize, const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let first: [Limb; N] = residue_single_arrays(lhs, modulus);
      let second: [Limb; N] = residue_single_arrays(rhs, modulus);
      if is_zero(&first) || is_zero(&second) {
        return [0; N];
      }
      let (first, second) = (
        MagSlice::plain(trim(&first)),
        MagSlice::plain(trim(&second)),
      );
      let mut out: [Limb; N] = mul_mod_wide_array(first, second, modulus);
      if lhs.is_negative() != rhs.is_negative() {
        negate_residue(out.split_at_mut(modulus.len()).0, modulus);
      }
      out
    }

    /// `lhs * rhs` modulo `modulus`, as `mul_mod_into` takes them, in no object of more than two
    /// arrays of the storage: the operands are reduced first here too, where `reduces_first` holds.
    pub(crate) const fn mul_mod_single_arrays<const N: usize, const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let (long, other) = (larger(lhs.len(), rhs.len()), smaller(lhs.len(), rhs.len()));
      if reduces_first(long, other, modulus.len()) {
        mul_mod_of_residues(lhs, rhs, modulus)
      } else {
        mul_mod_wide_array(lhs, rhs, modulus)
      }
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `lhs * rhs` modulo `modulus`, or `None` if `modulus` is zero.
      const fn mul_mod;

      /// `lhs * rhs` modulo `modulus`, placing working space according to `place`.
      fn mul_mod_at;

      /// Writes `lhs * rhs` modulo `modulus` into the zeroed `out`.
      fn mul_mod_into_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        if modulus.is_one() {
          return Some([0; N]);
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if lhs.is_zero() || rhs.is_zero() {
          return Some([0; N]);
        }
        if modulus.len() == 1 {
          return Some(mul_mod_one_limb(lhs, rhs, modulus.limb(0)));
        }
      }
      write(
        lhs: MagSlice<'_, false>,
        rhs: MagSlice<'_, false>,
        modulus: MagSlice<'_, false>,
      ) {
        |out, work, t| mul_mod_into(out.split_at_mut(modulus.len()).0, lhs, rhs, modulus, work, t)
      }
      need: |t| mul_mod_need(lhs.len(), rhs.len(), modulus.len(), t),
      bound: mul_mod_bound,
      arrays: mul_mod_arrays => 2, 4, 5, 7;
      single: mul_mod_single_arrays(lhs, rhs, modulus),
    }

    /// Writes `lhs * rhs` modulo the nonzero `modulus` into `out` (already zeroed when `ZEROED`
    /// holds).
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn mul_mod_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let modulus = mag_slice(modulus);
      if modulus.is_one() {
        return;
      }
      let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
      if lhs.is_zero() || rhs.is_zero() {
        return;
      }
      if modulus.len() == 1 {
        if let [low, ..] = out as &mut [Limb] {
          *low = mul_mod_one_limb_val(lhs, rhs, modulus.limb(0));
        }
        return;
      }
      mul_mod_into_at(out, (lhs, rhs, modulus), place);
    }

    /// Exact limbs of working space that `add_sub_mod_in` uses for `lhs`, `rhs` and the nonzero
    /// `modulus`: zero whenever at most one multi-limb residue is needed and it takes no division
    /// working space, and otherwise the larger of the first residue's working space and the second
    /// residue's buffer plus its working space. It saturates.
    pub(crate) const fn add_mod_need<const SIGNED: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      t: Thresholds,
    ) -> usize {
      let mn = modulus.len();
      if mn < 2 {
        return 0;
      }
      // An operand below the modulus is its own residue, which takes no working space.
      let (first, second) = (residue_need(lhs, modulus, t), residue_need(rhs, modulus, t));
      if matches!(cmp_mag(lhs, modulus), Ordering::Less)
        || matches!(cmp_mag(rhs, modulus), Ordering::Less)
      {
        larger(first, second)
      } else {
        larger(first, mn.saturating_add(second))
      }
    }

    /// Closed-form bound on `add_mod_need` for any operands of a storage of `n` limbs: zero below
    /// two limbs, `3 * n + 1` below the storages where the division by halves runs, and `5 * n`
    /// from there. Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn add_mod_bound(n: usize, t: Thresholds) -> usize {
      if n < 2 {
        0
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(3).saturating_add(1)
      } else {
        n.saturating_mul(5)
      }
    }

    /// The arrays of the storage that hold the working space of `add_mod` and `sub_mod` for a
    /// storage of `n` limbs.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn add_mod_arrays(n: usize) -> usize {
      if n < 2 {
        0
      } else if n < 2 * THRESHOLDS.division_halves {
        4
      } else {
        5
      }
    }

    /// Adds the magnitude `term`, below `modulus`, to the residue in `acc`, modulo `modulus`.
    const fn add_below<const SIGNED: bool>(
      acc: &mut [Limb],
      term: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) {
      let carry = add_mag_assign(acc, term);
      reduce_sum(acc, carry, modulus);
    }

    /// Subtracts the magnitude `term`, below `modulus`, from the residue in `acc`, modulo
    /// `modulus`.
    const fn sub_below<const SIGNED: bool>(
      acc: &mut [Limb],
      term: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) {
      if sub_mag_assign(acc, term) {
        let carry = add_mag_n(acc, modulus);
        debug_assert!(carry, "modular subtraction add-back did not carry");
      }
    }

    /// Reduces the sum of two residues, in `acc` and the bit `carry` above it, modulo `modulus`.
    const fn reduce_sum<const SIGNED: bool>(
      acc: &mut [Limb],
      carry: bool,
      modulus: MagSlice<'_, SIGNED>,
    ) {
      if carry || !is_below_mag(acc, modulus) {
        let borrow = sub_mag_assign(acc, modulus);
        debug_assert!(borrow == carry, "modular addition adjustment mismatched");
      }
    }

    /// Subtracts `acc` from `lhs` (padded with zeros to `acc.len()`) in place in `acc`, returning
    /// whether the subtraction borrowed.
    const fn sub_from_padded(acc: &mut [Limb], lhs: &[Limb]) -> bool {
      let mut borrow = false;
      let mut i = 0;
      while i < acc.len() {
        let l = if i < lhs.len() { lhs[i] } else { 0 };
        let (partial, first) = l.overflowing_sub(acc[i]);
        let (limb, second) = partial.overflowing_sub(borrow as Limb);
        acc[i] = limb;
        borrow = first || second;
        i += 1;
      }
      borrow
    }

    /// `lhs + rhs`, or `lhs - rhs` where `SUB`, modulo `modulus`, into `acc` of as many limbs, for
    /// the magnitude of `rhs` below `modulus`: adds `rhs` to the residue of `lhs`, using `work`
    /// only when `rem_takes_work` holds for `lhs`.
    const fn add_sub_low_rhs<const SIGNED: bool, const SUB: bool>(
      acc: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      residue_into(acc, lhs, modulus, work, t);
      if lhs.is_negative() {
        negate_residue(acc, modulus);
      }
      if rhs.is_negative() != SUB {
        sub_below(acc, rhs, modulus);
      } else {
        add_below(acc, rhs, modulus);
      }
    }

    /// `lhs + rhs`, or `lhs - rhs` where `SUB`, modulo `modulus`, into `acc` of as many limbs, for
    /// the magnitude of `lhs` below `modulus`: adds `lhs` to the residue of `rhs`, using `work`
    /// only when `rem_takes_work` holds for `rhs`.
    const fn add_sub_low_lhs<const SIGNED: bool, const SUB: bool>(
      acc: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      residue_into(acc, rhs, modulus, work, t);
      if rhs.is_negative() != SUB {
        if !lhs.is_negative() {
          if sub_from_padded(acc, lhs.limbs) {
            let carry = add_mag_n(acc, modulus);
            debug_assert!(carry, "modular subtraction add-back did not carry");
          }
          return;
        }
        negate_residue(acc, modulus);
      }
      if lhs.is_negative() {
        sub_below(acc, lhs, modulus);
      } else {
        add_below(acc, lhs, modulus);
      }
    }

    /// `lhs + rhs`, or `lhs - rhs` where `SUB`, modulo `modulus`, into `out`, of as many limbs and
    /// zero at the start, when `add_mod_need` is zero (`modulus` of one limb, or at least one
    /// operand below `modulus` while the other takes no working space).
    pub(crate) const fn add_sub_short_into<const SIGNED: bool, const SUB: bool>(
      out: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) {
      if modulus.len() == 1 {
        let m0 = modulus.limb(0);
        if m0 > 1 {
          let (mut l0, mut r0) = (limb_residue(lhs, m0), limb_residue(rhs, m0));
          if lhs.is_negative() && l0 != 0 {
            l0 = m0 - l0;
          }
          if rhs.is_negative() && r0 != 0 {
            r0 = m0 - r0;
          }
          out[0] = if SUB {
            let (diff, borrow) = l0.overflowing_sub(r0);
            if borrow { diff.wrapping_add(m0) } else { diff }
          } else {
            let (sum, carry) = l0.overflowing_add(r0);
            if carry || sum >= m0 {
              sum.wrapping_sub(m0)
            } else {
              sum
            }
          };
        }
        return;
      }
      if matches!(cmp_mag(rhs, modulus), Ordering::Less) {
        add_sub_low_rhs::<SIGNED, SUB>(out, lhs, rhs, modulus, &mut [], THRESHOLDS);
      } else {
        add_sub_low_lhs::<SIGNED, SUB>(out, lhs, rhs, modulus, &mut [], THRESHOLDS);
      }
    }

    /// `add_sub_short_into` in an array of the storage.
    pub(crate) const fn add_sub_mod_short<const N: usize, const SIGNED: bool, const SUB: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      add_sub_short_into::<SIGNED, SUB>(out_mn, lhs, rhs, modulus);
      out
    }

    /// `lhs + rhs`, or `lhs - rhs` where `SUB`, modulo `modulus`, into `out`, of as many limbs,
    /// when `add_mod_need` is positive, computed in `work` of at least that many limbs.
    pub(crate) const fn add_sub_into<const SIGNED: bool, const SUB: bool>(
      out: &mut [Limb],
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let mn = modulus.len();
      debug_assert!(
        mn >= 2 && work.len() >= add_mod_need(lhs, rhs, modulus, t),
        "the working space is short"
      );
      if matches!(cmp_mag(rhs, modulus), Ordering::Less) {
        add_sub_low_rhs::<SIGNED, SUB>(out, lhs, rhs, modulus, work, t);
      } else if matches!(cmp_mag(lhs, modulus), Ordering::Less) {
        add_sub_low_lhs::<SIGNED, SUB>(out, lhs, rhs, modulus, work, t);
      } else {
        residue_into(out, lhs, modulus, work, t);
        if lhs.is_negative() {
          negate_residue(out, modulus);
        }
        let (rhs_r, rest) = work.split_at_mut(mn);
        residue_into(rhs_r, rhs, modulus, rest, t);
        if rhs.is_negative() {
          negate_residue(rhs_r, modulus);
        }
        if SUB {
          if sub_assign(out, rhs_r) {
            let carry = add_mag_n(out, modulus);
            debug_assert!(carry, "modular subtraction add-back did not carry");
          }
        } else {
          let carry = add_n(out, rhs_r);
          reduce_sum(out, carry, modulus);
        }
      }
    }

    /// `add_sub_into` in an array of the storage.
    #[cfg(test)]
    pub(crate) const fn add_sub_mod_in<const N: usize, const SIGNED: bool, const SUB: bool>(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      add_sub_into::<SIGNED, SUB>(out_mn, lhs, rhs, modulus, work, t);
      out
    }

    /// `lhs + rhs`, or `lhs - rhs` where `SUB`, modulo the nonzero `modulus`, each residue in
    /// single arrays of the storage.
    #[inline(never)]
    pub(crate) const fn add_sub_mod_single_arrays<
      const N: usize,
      const SIGNED: bool,
      const SUB: bool,
    >(
      lhs: MagSlice<'_, SIGNED>,
      rhs: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let mn = modulus.len();
      let mut out: [Limb; N] = residue_single_arrays(lhs, modulus);
      let out_mn = out.split_at_mut(mn).0;
      if lhs.is_negative() {
        negate_residue(out_mn, modulus);
      }
      let residue: [Limb; N] = residue_single_arrays(rhs, modulus);
      let residue = MagSlice::plain(trim(&residue));
      if rhs.is_negative() != SUB {
        sub_below(out_mn, residue, modulus);
      } else {
        add_below(out_mn, residue, modulus);
      }
      out
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `lhs + rhs` modulo `modulus`, or `None` if `modulus` is zero.
      const fn add_mod;

      /// `lhs + rhs` modulo `modulus`, placing working space according to `place`.
      fn add_mod_at;

      /// Writes `lhs + rhs` modulo `modulus` into the zeroed `out`.
      fn add_mod_into_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if add_mod_need(lhs, rhs, modulus, THRESHOLDS) == 0 {
          return Some(add_sub_mod_short::<N, false, false>(lhs, rhs, modulus));
        }
      }
      write(
        lhs: MagSlice<'_, false>,
        rhs: MagSlice<'_, false>,
        modulus: MagSlice<'_, false>,
      ) {
        |out, work, t| add_sub_into::<false, false>(
          out.split_at_mut(modulus.len()).0,
          lhs,
          rhs,
          modulus,
          work,
          t,
        )
      }
      need: |t| add_mod_need(lhs, rhs, modulus, t),
      bound: add_mod_bound,
      arrays: add_mod_arrays => 4, 5;
      single: add_sub_mod_single_arrays::<N, false, false>(lhs, rhs, modulus),
    }

    /// Writes `lhs + rhs` modulo the nonzero `modulus` into `out` (already zeroed when `ZEROED`
    /// holds).
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn add_mod_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let modulus = mag_slice(modulus);
      let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
      if add_mod_need(lhs, rhs, modulus, THRESHOLDS) == 0 {
        add_sub_short_into::<false, false>(out.split_at_mut(modulus.len()).0, lhs, rhs, modulus);
        return;
      }
      add_mod_into_at(out, (lhs, rhs, modulus), place);
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `lhs - rhs` modulo `modulus`, or `None` if `modulus` is zero.
      const fn sub_mod;

      /// `lhs - rhs` modulo `modulus`, placing working space according to `place`.
      fn sub_mod_at;

      /// Writes `lhs - rhs` modulo `modulus` into the zeroed `out`.
      fn sub_mod_into_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if add_mod_need(lhs, rhs, modulus, THRESHOLDS) == 0 {
          return Some(add_sub_mod_short::<N, false, true>(lhs, rhs, modulus));
        }
      }
      write(
        lhs: MagSlice<'_, false>,
        rhs: MagSlice<'_, false>,
        modulus: MagSlice<'_, false>,
      ) {
        |out, work, t| add_sub_into::<false, true>(
          out.split_at_mut(modulus.len()).0,
          lhs,
          rhs,
          modulus,
          work,
          t,
        )
      }
      need: |t| add_mod_need(lhs, rhs, modulus, t),
      bound: add_mod_bound,
      arrays: add_mod_arrays => 4, 5;
      single: add_sub_mod_single_arrays::<N, false, true>(lhs, rhs, modulus),
    }

    /// Writes `lhs - rhs` modulo the nonzero `modulus` into `out` (already zeroed when `ZEROED`
    /// holds).
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn sub_mod_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let modulus = mag_slice(modulus);
      let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
      if add_mod_need(lhs, rhs, modulus, THRESHOLDS) == 0 {
        add_sub_short_into::<false, true>(out.split_at_mut(modulus.len()).0, lhs, rhs, modulus);
        return;
      }
      sub_mod_into_at(out, (lhs, rhs, modulus), place);
    }

    /// Closed-form bound on `neg_mod`'s working space for any operands of a storage of `n` limbs:
    /// zero below two limbs, `2 * n + 1` below the storages where the division by halves runs, and
    /// `4 * n` from there. Saturates on overflow.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn neg_mod_bound(n: usize, t: Thresholds) -> usize {
      if n < 2 {
        0
      } else if n < t.division_halves.saturating_mul(2) {
        n.saturating_mul(2).saturating_add(1)
      } else {
        n.saturating_mul(4)
      }
    }

    /// The arrays of the storage that hold the working space of `neg_mod` for a storage of `n`
    /// limbs.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    pub(crate) const fn neg_mod_arrays(n: usize) -> usize {
      if n < 2 {
        0
      } else if n < 2 * THRESHOLDS.division_halves {
        3
      } else {
        4
      }
    }

    /// Writes `-value` modulo the nonzero `modulus` into `out` (of as many limbs as `modulus`),
    /// using `work` of at least `residue_need(value, modulus, t)` limbs.
    pub(crate) const fn neg_mod_into<const SIGNED: bool>(
      out_mn: &mut [Limb],
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      debug_assert!(
        work.len() >= residue_need(value, modulus, t),
        "the working space is short"
      );
      residue_into(out_mn, value, modulus, work, t);
      if !value.is_negative() {
        negate_residue(out_mn, modulus);
      }
    }

    /// `-value` modulo the nonzero `modulus`, computed in the array that it returns and, where
    /// `rem_takes_work` holds, in `work` of at least `residue_need(value, modulus, t)` limbs.
    pub(crate) const fn neg_mod_in<const N: usize, const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      neg_mod_into(out_mn, value, modulus, work, t);
      out
    }

    /// `-value` modulo the nonzero `modulus`, the residue in single arrays of the storage.
    #[inline(never)]
    pub(crate) const fn neg_mod_single_arrays<const N: usize, const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> [Limb; N] {
      let mut out: [Limb; N] = residue_single_arrays(value, modulus);
      if !value.is_negative() {
        negate_residue(out.split_at_mut(modulus.len()).0, modulus);
      }
      out
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `-value` modulo `modulus`, or `None` if `modulus` is zero.
      const fn neg_mod;

      /// `-value` modulo `modulus`, placing working space according to `place`.
      fn neg_mod_at;

      /// Writes `-value` modulo `modulus` into the zeroed `out`.
      fn neg_mod_into_at;

      entry<const N: usize>(value: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let value = mag_slice(value);
        if !rem_takes_work(value, modulus) {
          return Some(neg_mod_in(value, modulus, &mut [], THRESHOLDS));
        }
      }
      write(value: MagSlice<'_, false>, modulus: MagSlice<'_, false>) {
        |out, work, t| neg_mod_into(out.split_at_mut(modulus.len()).0, value, modulus, work, t)
      }
      need: |t| residue_need(value, modulus, t),
      bound: neg_mod_bound,
      arrays: neg_mod_arrays => 3, 4;
      single: neg_mod_single_arrays(value, modulus),
    }

    /// Writes `-value` modulo the nonzero `modulus` into `out` (already zeroed when `ZEROED`
    /// holds).
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn neg_mod_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      value: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let modulus = mag_slice(modulus);
      let value = mag_slice(value);
      if !rem_takes_work(value, modulus) {
        neg_mod_into(
          out.split_at_mut(modulus.len()).0,
          value,
          modulus,
          &mut [],
          THRESHOLDS,
        );
        return;
      }
      neg_mod_into_at(out, (value, modulus), place);
    }

    /// The inverse of `v`, or of `-v` where `negative`, modulo `m` (`m >= 2`) in `u128`, without
    /// Multiplicative inverse of `v` (negated if `negative`) modulo `m` (`m >= 2`), as a scalar.
    pub(crate) const fn inv_mod_u128_scalar(
      v: u128,
      negative: bool,
      m: u128,
    ) -> Option<u128> {
      if (v | m) & 1 == 0 {
        return None;
      }
      let mut r0 = m;
      let mut r1 = if v < m { v } else { v % m };
      let (mut t0, mut t1): (u128, u128) = (0, 1);
      let mut odd = false;
      while r1 != 0 {
        let mut r = r0 - r1;
        let mut q: u128 = 1;
        if r >= r1 {
          r -= r1;
          q = 2;
          if r >= r1 {
            r -= r1;
            q = 3;
            if r >= r1 {
              q = r0 / r1;
              r = r0 % r1;
            }
          }
        }
        (r0, r1) = (r1, r);
        (t0, t1) = (t1, t0 + q * t1);
        odd = !odd;
      }
      if r0 != 1 {
        return None;
      }
      // The coefficient of `v` is positive after an odd count of steps, and that of `-v` negative.
      Some(if odd != negative { t0 } else { m - t0 })
    }

    /// Multiplicative inverse of `v` (negated if `negative`) modulo `m`, into `N` limbs without
    /// working space, or `None` if they have a common factor.
    pub(crate) const fn inv_mod_u128<const N: usize>(
      v: u128,
      negative: bool,
      m: u128,
    ) -> Option<[Limb; N]> {
      match inv_mod_u128_scalar(v, negative, m) {
        Some(inv) => Some(from_u128(inv)),
        None => None,
      }
    }

    /// The limbs of working space that `inv_mod_in` takes for a value of `lv` significant limbs and
    /// a modulus of `lm` (`lm >= 1`): those of the division that reduces the value into the result,
    /// or one magnitude of the cosequence, of `lm` limbs, and those of the steps, `5 * lm + 2`
    /// below the thresholds of the products and of the halves and `7 * lm` from them. The other
    /// magnitude is in the result. It saturates.
    pub(crate) const fn inv_mod_need(lv: usize, lm: usize, t: Thresholds) -> usize {
      larger(
        rem_slice_need_by_lengths(lv, lm, t),
        lm.saturating_add(gcdext_steps_need(lm, t)),
      )
    }

    /// Closed-form bound on `inv_mod_need` for any operands of a storage of `n` limbs: zero up to
    /// 128 bits, `5 * n + 2` below the product and halves thresholds, `7 * n` below
    /// `t.gcdext_long`, and `10 * n` from there.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    pub(crate) const fn inv_mod_bound(n: usize, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n < smaller(t.karatsuba, t.division_halves.saturating_mul(2)) {
        n.saturating_mul(5).saturating_add(2)
      } else if n < t.gcdext_long {
        n.saturating_mul(7)
      } else {
        n.saturating_mul(10)
      }
    }

    /// The arrays of the storage that hold the working space of `inv_mod` for a storage of `n`
    /// limbs: none up to 128 bits, six below the product and halves thresholds (`n >= 2` holds
    /// there, so `5 * n + 2 <= 6 * n`), seven below `THRESHOLDS.gcdext_long`, and ten from there.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    pub(crate) const fn inv_mod_arrays(n: usize) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else if n < smaller(THRESHOLDS.karatsuba, 2 * THRESHOLDS.division_halves) {
        6
      } else if n < THRESHOLDS.gcdext_long {
        7
      } else {
        10
      }
    }

    /// Inverts the value of `b`, not zero, modulo that of `a`, above it and as long as `x`, both
    /// with zeros above them: by the half-GCD steps of `extended_gcd_long_steps`, where `LONG`, and
    /// those of `extended_gcd_steps`, which track the coefficient of `b` from the magnitudes 0 in
    /// `x` and 1 in `y`. Leaves the magnitude of the inverse in `x` and returns whether the count
    /// of all the steps is odd, and the inverse positive,
    /// or `None` if the two have a common factor.
    const fn euclid_invert<const LONG: bool>(
      x: &mut [Limb],
      y: &mut [Limb],
      a: &mut [Limb],
      b: &mut [Limb],
      step_work: &mut [Limb],
      t: Thresholds,
    ) -> Option<bool> {
      let mut lens = (x.len(), slice_significant(b), 1);
      let mut long_even = true;
      if LONG {
        (lens, long_even) = extended_gcd_long_steps(a, b, lens, x, y, step_work, t);
      }
      let (gn, even) = extended_gcd_steps(a, b, lens, x, y, step_work, t);
      if slice_is_one(a.split_at(gn).0) {
        // The count of all the steps is odd where one of the two counts is.
        Some(even != long_even)
      } else {
        None
      }
    }

    /// The inverse of the magnitude of `value` modulo `2^bits` (`bits >= 1`), into the low limbs of
    /// `out`, zero at the start, as `invert_into` returns it, or `None` for an even value, as zero
    /// is: by `invert_odd` on the limbs of the magnitude that count, which a negative value takes
    /// as a copy in `work`.
    const fn invert_modulo_power_of_two<const SIGNED: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, SIGNED>,
      bits: u32,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<bool> {
      if value.is_even() {
        return None;
      }
      let len = bits.div_ceil(Limb::BITS) as usize;
      let dn = smaller(value.len(), len);
      let copied = if value.is_negative() { dn } else { 0 };
      let (copy, scratch) = work.split_at_mut(copied);
      let divisor: &[Limb] = if value.is_negative() {
        value.write_into(copy);
        copy
      } else {
        value.limbs.split_at(dn).0
      };
      // The division runs on the significant limbs, and a shorter divisor can take more scratch.
      let divisor = divisor.split_at(slice_significant(divisor)).0;
      let out = out.split_at_mut(len).0;
      let division_t = fitting(exact_divide_need(len, divisor.len(), t), scratch.len(), t);
      invert_odd(out, divisor, scratch, division_t);
      let rem_bits = bits % Limb::BITS;
      if rem_bits != 0 {
        out[len - 1] &= ((1 as Limb) << rem_bits) - 1;
      }
      Some(true)
    }

    /// Runs `euclid_invert` on the residue of the magnitude of `value` modulo `modulus`, above one,
    /// with the half-GCD steps where `LONG`, or `invert_modulo_power_of_two`: leaves the magnitude
    /// of the inverse in `out`, of as many limbs as `modulus` and zero at the start, and returns
    /// whether it is positive, or `None` if the two have a common factor. Computes in `work` of at
    /// least `inv_mod_need(value.len(), modulus.len(), t)` limbs.
    pub(crate) const fn invert_into<const SIGNED: bool, const LONG: bool>(
      out: &mut [Limb],
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<bool> {
      let lm = modulus.len();
      debug_assert!(
        lm >= 1 && work.len() >= inv_mod_need(value.len(), lm, t),
        "the working space is short"
      );
      if let Some(bits) = modulus.exponent_of_two() {
        return invert_modulo_power_of_two(out, value, bits, work, t);
      }
      residue_into(out, value, modulus, work, t);
      let bn = slice_significant(out);
      if bn == 0 {
        return None;
      }
      let (s1, rest) = work.split_at_mut(lm);
      let (a, rest) = rest.split_at_mut(lm + 1);
      let (b, step_work) = rest.split_at_mut(lm);
      let mut i = 0;
      while i < bn {
        b[i] = out[i];
        out[i] = 0;
        i += 1;
      }
      clear(b.split_at_mut(bn).1);
      s1[0] = 1;
      clear(s1.split_at_mut(1).1);
      modulus.copy_into(a.split_at_mut(lm).0);
      a[lm] = 0;
      euclid_invert::<LONG>(out, s1, a, b, step_work, t)
    }

    /// Multiplicative inverse of `value` modulo `modulus` (`modulus > 1`), or `None` if they have a
    /// common factor, by `invert_into` in the array that this returns.
    pub(crate) const fn inv_mod_body<const N: usize, const SIGNED: bool, const LONG: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      let positive = match invert_into::<SIGNED, LONG>(out_mn, value, modulus, work, t) {
        Some(positive) => positive,
        None => return None,
      };
      // The inverse of a negative value is the negation of its magnitude's.
      if positive == value.is_negative() {
        rsub_mag_assign(out_mn, modulus);
      }
      Some(out)
    }

    /// `inv_mod_body` with the half-GCD steps where the storage holds values of
    /// `THRESHOLDS.gcdext_long` limbs, from which `inv_mod` takes them: a narrower one compiles
    /// none of their code.
    pub(crate) const fn inv_mod_in<const N: usize, const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) -> Option<[Limb; N]> {
      if const { N >= THRESHOLDS.gcdext_long } {
        inv_mod_body::<N, SIGNED, true>(value, modulus, work, t)
      } else {
        inv_mod_body::<N, SIGNED, false>(value, modulus, work, t)
      }
    }

    /// Multiplicative inverse of `value` modulo `modulus`, as `inv_mod_in` takes them, by the steps
    /// of `invert_into` in single arrays of the storage.
    #[inline(never)]
    pub(crate) const fn inv_mod_single_arrays<const N: usize, const SIGNED: bool>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
    ) -> Option<[Limb; N]> {
      let lm = modulus.len();
      let (mut x, mut work) = ([0; N], [0; N]);
      let x_mn = x.split_at_mut(lm).0;
      let inverse = if let Some(bits) = modulus.exponent_of_two() {
        invert_modulo_power_of_two(x_mn, value, bits, &mut work, THRESHOLDS)
      } else {
        let mut b: [Limb; N] = residue_single_arrays(value, modulus);
        if is_zero(&b) {
          return None;
        }
        let (mut a, mut y) = ([0; N], [0; N]);
        modulus.copy_into(a.split_at_mut(lm).0);
        y[0] = 1;
        let y_mn = y.split_at_mut(lm).0;
        euclid_invert::<false>(x_mn, y_mn, &mut a, &mut b, &mut work, THRESHOLDS)
      };
      let positive = match inverse {
        Some(positive) => positive,
        None => return None,
      };
      // The inverse of a negative value is the negation of its magnitude's.
      if positive == value.is_negative() {
        rsub_mag_assign(x_mn, modulus);
      }
      Some(x)
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// Multiplicative inverse of `value` modulo `modulus`: `None` if `modulus` is zero,
      /// `Some(None)` if `gcd(value, modulus) != 1`, and `Some(Some(inverse))` otherwise (`Some(0)`
      /// when `modulus` is one).
      const fn inv_mod;

      /// Multiplicative inverse of `value` modulo `modulus`, placing working space according to
      /// `place`.
      fn inv_mod_at;

      entry<const N: usize>(value: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        if modulus.is_one() {
          return Some(Some([0; N]));
        }
        let value = mag_slice(value);
        if value.is_zero() {
          return Some(None);
        }
        if value.fits_u128() && modulus.fits_u128() {
          return Some(inv_mod_u128(value.to_u128(), false, modulus.to_u128()));
        }
        if value.is_even() && modulus.is_even() {
          return Some(None);
        }
      }
      body(value: MagSlice<'_, false>, modulus: MagSlice<'_, false>) -> Option<[Limb; N]> {
        |work, t| inv_mod_in(value, modulus, work, t)
      }
      need: |t| inv_mod_need(value.len(), modulus.len(), t),
      bound: inv_mod_bound,
      arrays: inv_mod_arrays => 6, 7, 10;
      single: inv_mod_single_arrays(value, modulus),
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn inv_mod_region_need(lv: usize, lm: usize, t: Thresholds) -> usize {
      lm.saturating_add(inv_mod_need(lv, lm, t))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn inv_mod_region_bound(n: usize, t: Thresholds) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else {
        n.saturating_add(inv_mod_bound(n, t))
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    const fn inv_mod_region_arrays(n: usize) -> usize {
      if (Limb::BITS as usize).saturating_mul(n) <= 128 {
        0
      } else {
        1 + inv_mod_arrays(n)
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    struct InvModRegion;

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    impl<const N: usize> Region<N> for InvModRegion {
      const ARRAYS: usize = inv_mod_region_arrays(N);
      const BOUND: usize = inv_mod_region_bound(N, THRESHOLDS);
      const HAS_PLAIN: bool = true;
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn inv_mod_region_in<const N: usize, const SIGNED: bool, R>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<R> {
      let lm = modulus.len();
      let (out_mn, rest) = work.split_at_mut(lm);
      let positive = if const { N >= THRESHOLDS.gcdext_long } {
        invert_into::<SIGNED, true>(out_mn, value, modulus, rest, t)
      } else {
        invert_into::<SIGNED, false>(out_mn, value, modulus, rest, t)
      }?;
      if positive == value.is_negative() {
        rsub_mag_assign(out_mn, modulus);
      }
      Some(publish(out_mn))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn inv_mod_region_single<const N: usize, const SIGNED: bool, R>(
      value: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<R> {
      let inv = inv_mod_single_arrays::<N, SIGNED>(value, modulus)?;
      Some(publish(inv.split_at(modulus.len()).0))
    }

    /// Multiplicative inverse of `value` modulo `|modulus|`, computing inside working space and
    /// lending the residue region to `publish` only when the inverse exists.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn inv_mod_at_with<const N: usize, const SIGNED: bool, R>(
      value: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
      zero: impl FnOnce() -> R,
      from_u128_cb: impl FnOnce(u128) -> R,
      publish: impl FnOnce(&[Limb]) -> R,
    ) -> Option<Option<R>> {
      let modulus = mag_view::<N, SIGNED>(modulus);
      if modulus.is_zero() {
        return None;
      }
      if modulus.is_one() {
        return Some(Some(zero()));
      }
      let value = mag_view::<N, SIGNED>(value);
      if value.is_zero() {
        return Some(None);
      }
      if value.fits_u128() && modulus.fits_u128() {
        return Some(
          inv_mod_u128_scalar(value.to_u128(), value.is_negative(), modulus.to_u128())
            .map(from_u128_cb),
        );
      }
      if value.is_even() && modulus.is_even() {
        return Some(None);
      }
      Some(
        match with_region::<N, InvModRegion, _, _, _>(
          place,
          publish,
          |t, _| inv_mod_region_need(value.len(), modulus.len(), t),
          PlainBody(|work: &mut [Limb], t, _, publish| {
            inv_mod_region_in::<N, SIGNED, R>(value, modulus, work, t, publish)
          }),
        ) {
          Ok(out) => out,
          Err(publish) => inv_mod_region_single::<N, SIGNED, R>(value, modulus, publish),
        },
      )
    }

    /// Copies `src` into `dst` of equal length.
    #[inline]
    const fn copy_limbs(dst: &mut [Limb], src: &[Limb]) {
      debug_assert!(dst.len() == src.len(), "copy_limbs lengths differ");
      let mut i = 0;
      while i < dst.len() {
        dst[i] = src[i];
        i += 1;
      }
    }

    /// Sets every limb of `limbs` to zero.
    #[inline]
    pub(crate) const fn clear(limbs: &mut [Limb]) {
      let mut i = 0;
      while i < limbs.len() {
        limbs[i] = 0;
        i += 1;
      }
    }

    /// Bit index of the lowest set bit in `limbs`, or `None` if every limb is zero.
    const fn slice_lowest_one(limbs: &[Limb]) -> Option<u32> {
      let mut i = 0;
      while i < limbs.len() {
        if limbs[i] != 0 {
          return Some(i as u32 * Limb::BITS + limbs[i].trailing_zeros());
        }
        i += 1;
      }
      None
    }

    /// The window for an exponent of `bits` bits, 1 to 10: GMP's table of the bit lengths from
    /// which each wider window costs fewer multiplications (`mpn/generic/powm.c`).
    const fn window_bits(bits: u32) -> u32 {
      const STARTS: [u32; 9] = [7, 25, 81, 241, 673, 1793, 4609, 11521, 28161];
      let mut k = 0;
      while k < STARTS.len() && bits > STARTS[k] {
        k += 1;
      }
      k as u32 + 1
    }

    /// The window for an exponent of `bits` bits with a table of `entries` entries: GMP's, capped
    /// at what the table holds (`2^(window - 1) <= entries`).
    const fn window_width(bits: u32, entries: usize) -> u32 {
      let mut window = window_bits(bits);
      while window > 1 && (1usize << (window - 1)) > entries {
        window -= 1;
      }
      window
    }

    /// The arrays of the window table at `n` limbs for a byte budget of `budget`, a power of two
    /// from 1 to 64: `1` at no limbs (guarding the division by zero), and otherwise the entries
    /// `2^(w - 1)` for an exponent of the storage's own width, capped at what `budget` holds.
    const fn table_arrays_for(n: usize, budget: usize) -> usize {
      if n == 0 {
        return 1;
      }
      let width_bits = if n > (u32::MAX / Limb::BITS) as usize {
        u32::MAX
      } else {
        Limb::BITS * n as u32
      };
      let wanted: usize = 1usize << (window_bits(width_bits) - 1);
      let fit = budget / n.saturating_mul(LIMB_BYTES);
      let mut arrays: usize = 64;
      while arrays > 1 && (arrays > wanted || arrays > fit) {
        arrays /= 2;
      }
      arrays
    }

    /// The arrays of the stack window table at `n` limbs under `TABLE_BUDGET`.
    pub(crate) const fn table_arrays(n: usize) -> usize {
      table_arrays_for(n, $crate::TABLE_BUDGET)
    }

    /// The maximum table limbs on the heap for a byte budget of `budget` (`16 * budget` bytes,
    /// computed without overflowing narrow `usize`).
    #[cfg(any(test, feature = "std", feature = "alloc"))]
    pub(crate) const fn heap_table_limbs(budget: usize) -> usize {
      let q = budget / LIMB_BYTES;
      let rem = budget - q * LIMB_BYTES;
      q.saturating_mul(16).saturating_add((rem * 16) / LIMB_BYTES)
    }

    /// The window width for an exponent of `exp_bits` bits, a modulus of `mod_limbs` significant
    /// limbs, and a table capacity of `table_cap_limbs` limbs.
    const fn window_for_limbs(exp_bits: u32, mod_limbs: usize, table_cap_limbs: usize) -> u32 {
      if mod_limbs == 0 {
        1
      } else {
        window_width(exp_bits, table_cap_limbs / mod_limbs)
      }
    }

    /// The window width on the heap for an exponent of `exp_bits` bits, a modulus of `mod_limbs`
    /// significant limbs, and a byte budget of `budget` (capped at `16 * budget` bytes).
    #[cfg(test)]
    const fn heap_window(exp_bits: u32, mod_limbs: usize, budget: usize) -> u32 {
      window_for_limbs(exp_bits, mod_limbs, heap_table_limbs(budget))
    }

    /// The `count` bits of `exp` from index `low` up, at most 10, as an integer.
    const fn exp_bits<const SIGNED: bool>(exp: MagSlice<'_, SIGNED>, low: u32, count: u32) -> u32 {
      let mut value = 0;
      let mut i = count;
      while i > 0 {
        i -= 1;
        value = (value << 1) | exp.bit(low + i) as u32;
      }
      value
    }

    /// The next step of a left-to-right sliding window over the bits of `exp` below index `top`,
    /// at most `window` bits wide: the squarings, one for each zero above the next one and one for
    /// each bit of the window; the window's odd value `v` as the entry `v >> 1` of the table of
    /// odd powers, if a one remains; and the index below the bits that the step takes.
    const fn window_step<const SIGNED: bool>(
      exp: MagSlice<'_, SIGNED>,
      mut top: u32,
      window: u32,
    ) -> (u32, Option<usize>, u32) {
      let mut squarings = 0;
      while top > 0 && !exp.bit(top - 1) {
        squarings += 1;
        top -= 1;
      }
      if top == 0 {
        return (squarings, None, 0);
      }
      let width = if top < window { top } else { window };
      let mut low = top - width;
      let mut bits = exp_bits(exp, low, width);
      // The window ends in its lowest one: the zeros below it are the next step's squarings.
      let zeros = bits.trailing_zeros();
      bits >>= zeros;
      low += zeros;
      (squarings + (top - low), Some((bits >> 1) as usize), low)
    }

    /// The odd modulus of a Montgomery power with what its reduction reads, for `R = 2^(B * n)`
    /// and the modulus's `n` limbs.
    #[derive(Clone, Copy)]
    struct Montgomery<'a> {
      modulus: &'a [Limb],
      inverse: &'a [Limb],
      limb_inverse: Limb,
      thresholds: Thresholds,
    }

    /// `t / R` modulo the modulus, into `out`, for `t` of `2 * n` limbs below `modulus * R`: by
    /// rows of one limb below `whole_inverse`, and from it by the whole inverse (GMP's subtractive
    /// `redc_n`). `rest` holds `q * m` (`2 * n` limbs) and the products' scratch when `n` is at
    /// least `whole_inverse`.
    const fn montgomery_reduce(
      out: &mut [Limb],
      t: &mut [Limb],
      ctx: Montgomery<'_>,
      rest: &mut [Limb],
    ) {
      let n = out.len();
      if n < ctx.thresholds.whole_inverse {
        let bits = n as u32 * Limb::BITS;
        let over = montgomery_rows(t, ctx.modulus, ctx.limb_inverse, bits);
        montgomery_finish(out, t, over, ctx.modulus, bits);
        return;
      }
      let (qm, scratch) = rest.split_at_mut(2 * n);
      let (low, high) = t.split_at_mut(n);
      {
        let (q, _) = qm.split_at_mut(n);
        low_product(q, low, ctx.inverse, scratch, ctx.thresholds);
        copy_limbs(low, q);
      }
      multiply(qm, low, ctx.modulus, scratch, ctx.thresholds);
      copy_limbs(out, high);
      if sub_assign(out, qm.split_at(n).1) {
        let carry = add_n(out, ctx.modulus);
        debug_assert!(carry, "the modulus added back cancels the borrow");
      }
    }

    /// `acc * factor / R` modulo the modulus, into `acc`: below the Karatsuba threshold by CIOS
    /// into `work[..n]`, and from it by `multiply` into `work[..2 * n]` followed by
    /// `montgomery_reduce`.
    const fn montgomery_mul(
      acc: &mut [Limb],
      factor: &[Limb],
      ctx: Montgomery<'_>,
      work: &mut [Limb],
    ) {
      let n = acc.len();
      if n < ctx.thresholds.karatsuba {
        let (out, _) = work.split_at_mut(n);
        montgomery_cios(
          out,
          acc,
          factor,
          ctx.modulus,
          ctx.limb_inverse,
          n as u32 * Limb::BITS,
        );
        copy_limbs(acc, out);
      } else {
        let (t, rest) = work.split_at_mut(2 * n);
        multiply(t, acc, factor, rest, ctx.thresholds);
        montgomery_reduce(acc, t, ctx, rest);
      }
    }

    /// `acc^2 / R` modulo the modulus, into `acc`: `square` into `work[..2 * n]` followed by
    /// `montgomery_reduce`.
    const fn montgomery_square(acc: &mut [Limb], ctx: Montgomery<'_>, work: &mut [Limb]) {
      let n = acc.len();
      let (t, rest) = work.split_at_mut(2 * n);
      square(t, acc, rest, ctx.thresholds);
      montgomery_reduce(acc, t, ctx, rest);
    }

    /// At least the limbs of working space that `power_odd_region` touches for an exponent of
    /// `exp_bits` bits (`>= 2`), an odd modulus of `n` limbs (`>= 1`), and a table capacity of
    /// `table_cap_limbs` limbs. It saturates.
    const fn power_odd_need(
      exp_bits: u32,
      n: usize,
      table_cap_limbs: usize,
      t: Thresholds,
    ) -> usize {
      let w = window_for_limbs(exp_bits, n, table_cap_limbs);
      let table_len = (1usize << (w - 1)).saturating_mul(n);
      let to_mont = rem_wide_2mn_upto(n, t);
      let step = if n >= t.whole_inverse {
        n.saturating_mul(4).saturating_add(larger(
          low_product_need(n, t),
          larger(multiply_need(n, n, t), square_need(n, t)),
        ))
      } else {
        let mul_s = if n < t.karatsuba {
          0
        } else {
          multiply_need(n, n, t)
        };
        n.saturating_mul(2)
          .saturating_add(larger(square_need(n, t), mul_s))
      };
      let powers = table_len.saturating_add(larger(to_mont, step));
      if n < t.whole_inverse {
        return powers;
      }
      n.saturating_add(larger(exact_divide_need(n, n, t), powers))
    }

    /// Raises the residue in `acc` modulo the odd trimmed `odd_mod` (`> 1`), of as many limbs, to
    /// the power `exp` in place, by Montgomery's reduction with `R = 2^(B * n)` and a left-to-right
    /// sliding window over odd powers in `work`. Requires an exponent of at least two bits.
    const fn power_odd_region<const SIGNED: bool>(
      acc: &mut [Limb],
      exp: MagSlice<'_, SIGNED>,
      odd_mod: &[Limb],
      table_cap_limbs: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let n = odd_mod.len();
      let exp_bits = exp.bit_length();
      debug_assert!(
        n >= 1
          && acc.len() == n
          && exp_bits >= 2
          && work.len() >= power_odd_need(exp_bits, n, table_cap_limbs, t),
        "the working space is short"
      );
      let rn = slice_significant(acc);
      if rn == 0 {
        return;
      }
      let inv_len = if n >= t.whole_inverse { n } else { 0 };
      let (inv_whole, after_inv) = work.split_at_mut(inv_len);
      if n >= t.whole_inverse {
        invert_odd(inv_whole, odd_mod, after_inv, t);
      }
      let w = window_for_limbs(exp_bits, n, table_cap_limbs);
      let entries = 1usize << (w - 1);
      let (table, step_work) = after_inv.split_at_mut(entries * n);
      clear(step_work.split_at_mut(n).0);
      copy_limbs(part_mut(step_work, n, rn), acc.split_at(rn).0);
      let modulus = MagSlice::<false>::plain(odd_mod);
      rem_wide_in(table.split_at_mut(n).0, step_work, n + rn, modulus, t);
      let ctx = Montgomery {
        modulus: odd_mod,
        inverse: inv_whole,
        limb_inverse: inverse_of_odd_limb(odd_mod[0]).wrapping_neg(),
        thresholds: t,
      };
      if w > 1 {
        copy_limbs(acc, table.split_at(n).0);
        montgomery_square(acc, ctx, step_work);
        let mut idx = 1;
        while idx < entries {
          let (done, rest_table) = table.split_at_mut(idx * n);
          let (entry, _) = rest_table.split_at_mut(n);
          copy_limbs(entry, done.split_at((idx - 1) * n).1);
          montgomery_mul(entry, acc, ctx, step_work);
          idx += 1;
        }
      }
      let (_, first, mut top) = window_step(exp, exp_bits, w);
      let first_idx = match first {
        Some(idx) => idx,
        None => unreachable!(),
      };
      copy_limbs(acc, part(table, first_idx * n, n));
      while top > 0 {
        let (squarings, entry, next) = window_step(exp, top, w);
        let mut s = 0;
        while s < squarings {
          montgomery_square(acc, ctx, step_work);
          s += 1;
        }
        if let Some(entry_idx) = entry {
          montgomery_mul(acc, part(table, entry_idx * n, n), ctx, step_work);
        }
        top = next;
      }
      let (t_buf, rest) = step_work.split_at_mut(2 * n);
      let (low, high) = t_buf.split_at_mut(n);
      copy_limbs(low, acc);
      clear(high);
      montgomery_reduce(acc, t_buf, ctx, rest);
    }

    /// `acc * factor` modulo `2^(B * acc.len())`, into `acc`, using `work` for the product and
    /// `low_product`'s scratch.
    const fn low_mul(acc: &mut [Limb], factor: &[Limb], thresholds: Thresholds, work: &mut [Limb]) {
      let n = acc.len();
      let (t, scratch) = work.split_at_mut(n);
      low_product(t, acc, factor, scratch, thresholds);
      copy_limbs(acc, t);
    }

    /// `acc^2` modulo `2^(B * acc.len())`, into `acc`, using `work` for the product and
    /// `low_product`'s scratch.
    const fn low_square(acc: &mut [Limb], thresholds: Thresholds, work: &mut [Limb]) {
      let n = acc.len();
      let (t, scratch) = work.split_at_mut(n);
      low_product(t, acc, acc, scratch, thresholds);
      copy_limbs(acc, t);
    }

    /// Exact limbs of working space that `power_two_region` touches for an exponent of `exp_bits`
    /// bits, `len_two = ceil(t_bits / B)` limbs, and a table capacity of `table_cap_limbs` limbs.
    /// It saturates.
    const fn power_two_need(
      exp_bits: u32,
      len_two: usize,
      table_cap_limbs: usize,
      t: Thresholds,
    ) -> usize {
      let w = window_for_limbs(exp_bits, len_two, table_cap_limbs);
      let table_len = (1usize << (w - 1)).saturating_mul(len_two);
      table_len
        .saturating_add(len_two)
        .saturating_add(low_product_need(len_two, t))
    }

    /// `base^exp` modulo `2^t_bits` (`t_bits >= 1`), into `out` (of length `ceil(t_bits / B)`), by
    /// a sliding window with low products and an overflow-free trailing-zero cutoff
    /// (`exp >= ceil(t_bits / z)`). Requires an exponent of at least two bits.
    const fn power_two_region<const SIGNED: bool>(
      out: &mut [Limb],
      base: MagSlice<'_, SIGNED>,
      exp: MagSlice<'_, SIGNED>,
      t_bits: u32,
      table_cap_limbs: usize,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let len_two = t_bits.div_ceil(Limb::BITS) as usize;
      let exp_bits = exp.bit_length();
      debug_assert!(
        t_bits >= 1
          && out.len() == len_two
          && exp_bits >= 2
          && work.len() >= power_two_need(exp_bits, len_two, table_cap_limbs, t),
        "the working space is short"
      );
      // A magnitude has the trailing zeros of the limbs that it is read from.
      let vanishes = match slice_lowest_one(base.limbs) {
        None => true,
        Some(0) => false,
        Some(low_one) => low_one >= t_bits || exp.at_least(t_bits.div_ceil(low_one)),
      };
      if vanishes {
        clear(out);
        return;
      }
      let w = window_for_limbs(exp_bits, len_two, table_cap_limbs);
      let entries = 1usize << (w - 1);
      let (table, step_work) = work.split_at_mut(entries * len_two);
      base.write_into(table.split_at_mut(len_two).0);
      let rem_bits = t_bits % Limb::BITS;
      if rem_bits != 0 {
        table[len_two - 1] &= ((1 as Limb) << rem_bits) - 1;
      }
      if w > 1 {
        copy_limbs(out, table.split_at(len_two).0);
        low_square(out, t, step_work);
        let mut idx = 1;
        while idx < entries {
          let (done, rest_table) = table.split_at_mut(idx * len_two);
          let (entry, _) = rest_table.split_at_mut(len_two);
          copy_limbs(entry, done.split_at((idx - 1) * len_two).1);
          low_mul(entry, out, t, step_work);
          idx += 1;
        }
      }
      let (_, first, mut top) = window_step(exp, exp_bits, w);
      let first_idx = match first {
        Some(idx) => idx,
        None => unreachable!(),
      };
      copy_limbs(out, part(table, first_idx * len_two, len_two));
      while top > 0 {
        let (squarings, entry, next) = window_step(exp, top, w);
        let mut s = 0;
        while s < squarings {
          low_square(out, t, step_work);
          s += 1;
        }
        if let Some(entry_idx) = entry {
          low_mul(out, part(table, entry_idx * len_two, len_two), t, step_work);
        }
        top = next;
      }
      if rem_bits != 0 {
        out[len_two - 1] &= ((1 as Limb) << rem_bits) - 1;
      }
    }

    /// The most bits that `base^exp` can have, where they are fewer than `mod_bits`, the bits of a
    /// modulus: the power is then below the modulus, and its own residue. `None` where the lengths
    /// do not prove that, and for a base of zero. The power of a base of `b` bits has at most
    /// `b * exp` bits, and that of a power of two exactly `(b - 1) * exp + 1`.
    const fn short_power_bits<const SIGNED: bool>(
      base: MagSlice<'_, SIGNED>,
      exp: MagSlice<'_, SIGNED>,
      mod_bits: u32,
    ) -> Option<u32> {
      // The power of a base above one has more bits than `exp` counts: an exponent of more than 32
      // bits takes it past every modulus, and the bits of any other fit a `u64`.
      if exp.bit_length() > u32::BITS || base.is_zero() {
        return None;
      }
      let (base_bits, exp) = (base.bit_length() as u64, exp.to_u128() as u64);
      let mut most = (base_bits - 1) * exp + 1;
      if most < mod_bits as u64 && base.exponent_of_two().is_none() {
        most = base_bits * exp;
      }
      if most < mod_bits as u64 {
        Some(most as u32)
      } else {
        None
      }
    }

    /// At least the limbs of working space that `power_into` touches where `short_power_bits` gives
    /// `bits` for a positive exponent: none for a power of two, whose power is one bit, and
    /// otherwise the base, a product, at most one limb longer than the power, and its scratch. No
    /// square passes the power, so its factor has at most half of these limbs, rounded up. It
    /// saturates.
    const fn short_power_need<const SIGNED: bool>(
      base: MagSlice<'_, SIGNED>,
      bits: u32,
      t: Thresholds,
    ) -> usize {
      if base.exponent_of_two().is_some() {
        return 0;
      }
      let (bn, n) = (base.len(), bits.div_ceil(Limb::BITS) as usize);
      let scratch = larger(
        square_need_upto(n.div_ceil(2), t),
        multiply_need_upto(n, bn, t),
      );
      bn.saturating_add(n)
        .saturating_add(1)
        .saturating_add(scratch)
    }

    /// At least the limbs of working space that `power_into` touches for the same arguments. It
    /// saturates.
    pub(crate) const fn pow_mod_need<const SIGNED: bool>(
      base: MagSlice<'_, SIGNED>,
      exp: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      (t_bits, table_cap_limbs): (u32, usize),
      t: Thresholds,
    ) -> usize {
      let (bn, mn) = (base.len(), modulus.len());
      let (exp_bits, mod_bits) = (exp.bit_length(), modulus.bit_length());
      let from_inverse = exp.is_negative();
      // A negative exponent raises an inverse, whose length is not known here. Where that gives a
      // short power, the needs below hold what it takes: the inverse, of at most half the limbs of
      // the power, rounded up, and a product at most one limb longer than the power.
      if exp_bits > 1 && !from_inverse {
        if let Some(bits) = short_power_bits(base, exp, mod_bits) {
          return short_power_need(base, bits, t);
        }
      }
      if exp_bits <= 2 {
        let residue = if from_inverse {
          0
        } else {
          rem_slice_need_by_lengths(bn, mn, t)
        };
        if exp_bits <= 1 {
          return residue;
        }
        let products = larger(square_need_upto(mn, t), mul_bal_need_upto(mn, t));
        let product = mn.saturating_mul(2).saturating_add(products);
        let step = larger(product, rem_wide_2mn_upto(mn, t));
        return mn.saturating_add(larger(residue, step));
      }
      if t_bits == 0 {
        let residue = if from_inverse {
          0
        } else {
          rem_slice_need_by_lengths(bn, mn, t)
        };
        let copy = if modulus.is_negative() { mn } else { 0 };
        let power = power_odd_need(exp_bits, mn, table_cap_limbs, t);
        return larger(residue, copy.saturating_add(power));
      }
      let len_two = t_bits.div_ceil(Limb::BITS) as usize;
      let power_two = power_two_need(exp_bits, len_two, table_cap_limbs, t);
      if mod_bits == t_bits + 1 {
        let copy = if from_inverse { len_two } else { 0 };
        return copy.saturating_add(power_two);
      }
      let n_odd = (mod_bits - t_bits).div_ceil(Limb::BITS) as usize;
      let residue = if from_inverse {
        larger(mn, rem_slice_need_upto(mn, n_odd, t))
      } else {
        rem_slice_need_by_lengths(bn, n_odd, t)
      };
      let power_odd = power_odd_need(exp_bits, n_odd, table_cap_limbs, t);
      let combination = crt_combine_need(n_odd, len_two, t);
      n_odd.saturating_add(len_two).saturating_add(larger(
        larger(power_two, residue),
        larger(power_odd, combination),
      ))
    }

    /// At least the limbs of working space that `crt_recombine` touches past its two residues for
    /// an odd part of `n_odd` limbs and a power-of-two part of `len_two` limbs: those of its
    /// product. It saturates.
    const fn crt_combine_need(n_odd: usize, len_two: usize, t: Thresholds) -> usize {
      if len_two == 1 {
        0
      } else {
        n_odd
          .saturating_add(len_two)
          .saturating_add(multiply_need_upto(n_odd, len_two, t))
      }
    }

    /// Closed-form bound on `pow_mod_need` for any operands of a storage of `n` limbs under
    /// `table_arrays(n)` table arrays: zero at no limbs, `(K + 5) * n` below `t.karatsuba` and
    /// `t.division_halves`, `(K + 6) * n` below `t.division_halves`, `(K + 8) * n` below
    /// `t.whole_inverse`, and `(K + 10) * n` from there. Saturates on overflow.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    pub(crate) const fn pow_mod_bound(n: usize, t: Thresholds) -> usize {
      if n == 0 {
        return 0;
      }
      let k = table_arrays(n);
      if n < smaller(t.karatsuba, t.division_halves) {
        n.saturating_mul(k.saturating_add(5))
      } else if n < t.division_halves {
        n.saturating_mul(k.saturating_add(6))
      } else if n < t.whole_inverse {
        n.saturating_mul(k.saturating_add(8))
      } else {
        n.saturating_mul(k.saturating_add(10))
      }
    }

    /// The arrays of the storage that hold the working space of `pow_mod` for a storage of `n`
    /// limbs: none at no limbs, and `table_arrays(n) + 10` otherwise.
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    pub(crate) const fn pow_mod_arrays(n: usize) -> usize {
      if n == 0 {
        0
      } else {
        table_arrays(n) + 10
      }
    }

    /// Combines `out_mn[..n_odd]` (`power mod odd_mod`) and `r2` (`power mod 2^t_bits`) into
    /// `out_mn` (`power mod (odd_mod * 2^t_bits)`).
    const fn crt_recombine(
      out_mn: &mut [Limb],
      odd_mod: &[Limb],
      r2: &mut [Limb],
      t_bits: u32,
      rest: &mut [Limb],
      t: Thresholds,
    ) {
      let mn = out_mn.len();
      let n_odd = odd_mod.len();
      let len_two = r2.len();
      let common = smaller(len_two, n_odd);
      let _ = sub_assign(r2, out_mn.split_at(common).0);
      let rem_bits = t_bits % Limb::BITS;
      if rem_bits != 0 {
        r2[len_two - 1] &= ((1 as Limb) << rem_bits) - 1;
      }
      if slice_significant(r2) == 0 {
        return;
      }
      if len_two == 1 {
        let inv0 = inverse_of_odd_limb(odd_mod[0]);
        let mut x0 = r2[0].wrapping_mul(inv0);
        if rem_bits != 0 {
          x0 &= ((1 as Limb) << rem_bits) - 1;
        }
        if x0 != 0 {
          let carry = mul_limb_add(out_mn.split_at_mut(n_odd).0, odd_mod, x0);
          if carry != 0 {
            debug_assert!(n_odd < mn, "CRT limb carry exceeded modulus");
            out_mn[n_odd] = carry;
          }
        }
        return;
      }
      // The quotient modulo `2^t_bits` depends on the low limbs of the odd part alone.
      let divisor = odd_mod.split_at(common).0;
      let divisor = divisor.split_at(slice_significant(divisor)).0;
      let division_t = fitting(exact_divide_need(len_two, divisor.len(), t), rest.len(), t);
      exact_divide_halves(
        r2,
        divisor,
        inverse_of_odd_limb(divisor[0]),
        rest,
        division_t,
      );
      if rem_bits != 0 {
        r2[len_two - 1] &= ((1 as Limb) << rem_bits) - 1;
      }
      let xn = slice_significant(r2);
      if xn > 0 {
        let (prod, mul_sc) = rest.split_at_mut(n_odd + xn);
        multiply(prod, odd_mod, r2.split_at(xn).0, mul_sc, t);
        if n_odd + xn > mn {
          debug_assert!(prod[mn] == 0, "CRT product exceeded modulus");
        }
        let plen = smaller(n_odd + xn, mn);
        let carry = add_assign(out_mn, prod.split_at(plen).0);
        debug_assert!(!carry, "CRT sum overflowed modulus limbs");
      }
    }

    /// `base^exp`, for `base` above one, into `out`, which holds the power and is zero from the
    /// limbs of `base` up, without a reduction: a square for each bit of `exp` below the highest
    /// one, and a product with `base` for each that is set, over the limbs that the power has
    /// reached. The products take their thresholds by `fitting` in the rest of `work`.
    const fn short_power_into<const SIGNED: bool>(
      out: &mut [Limb],
      base: &[Limb],
      exp: MagSlice<'_, SIGNED>,
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let bn = base.len();
      copy_limbs(out.split_at_mut(bn).0, base);
      let mut len = bn;
      let mut i = exp.bit_length() - 1;
      while i > 0 {
        i -= 1;
        let (product, scratch) = work.split_at_mut(2 * len);
        let square_t = fitting(square_need(len, t), scratch.len(), t);
        square(product, out.split_at(len).0, scratch, square_t);
        len = slice_significant(product);
        copy_limbs(out.split_at_mut(len).0, product.split_at(len).0);
        if exp.bit(i) {
          let (product, scratch) = work.split_at_mut(len + bn);
          let product_t = fitting(multiply_need(len, bn, t), scratch.len(), t);
          multiply(product, out.split_at(len).0, base, scratch, product_t);
          len = slice_significant(product);
          copy_limbs(out.split_at_mut(len).0, product.split_at(len).0);
        }
      }
    }

    /// The magnitude `base` to the power `exp`, not zero, modulo `modulus`, above one with `t_bits`
    /// trailing zeros, into `out`, of as many limbs as `modulus` and zero at the start, computed in
    /// `work` of at least `pow_mod_need` limbs: plain products, and no reduction, for a power that
    /// `short_power_bits` proves to be below `modulus`, direct products for 1-bit and 2-bit
    /// exponents, windowed Montgomery reduction for odd moduli, windowed low products for pure
    /// powers of two, and Chinese Remainder Theorem recombination over `odd * 2^t` for composite
    /// even moduli.
    /// For a negative `exp`, `out` holds the inverse of `base` at the start, whose power this is.
    pub(crate) const fn power_into<const SIGNED: bool>(
      out: &mut [Limb],
      base: MagSlice<'_, SIGNED>,
      exp: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, SIGNED>,
      (t_bits, table_cap_limbs): (u32, usize),
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let mn = modulus.len();
      let (exp_bits, mod_bits) = (exp.bit_length(), modulus.bit_length());
      debug_assert!(
        out.len() == mn
          && exp_bits >= 1
          && mod_bits >= 2
          && work.len() >= pow_mod_need(base, exp, modulus, (t_bits, table_cap_limbs), t),
        "the working space is short"
      );
      let from_inverse = exp.is_negative();
      if exp_bits == 1 {
        if !from_inverse {
          residue_into(out, base, modulus, work, t);
        }
        return;
      }
      let raised = if from_inverse {
        MagSlice::plain(out.split_at(slice_significant(out)).0)
      } else {
        base
      };
      if let Some(bits) = short_power_bits(raised, exp, mod_bits) {
        let bn = raised.len();
        if raised.exponent_of_two().is_some() {
          // The power has the one bit at the top of its `bits`.
          let top = bits - 1;
          clear(out.split_at_mut(bn).0);
          out[(top / Limb::BITS) as usize] = 1 << (top % Limb::BITS);
        } else {
          let (factor, rest) = work.split_at_mut(bn);
          raised.copy_into(factor);
          short_power_into(out, factor, exp, rest, t);
        }
        return;
      }
      if exp_bits == 2 {
        let (b_red, rest) = work.split_at_mut(mn);
        if from_inverse {
          copy_limbs(b_red, out);
        } else {
          residue_into(b_red, base, modulus, rest, t);
        }
        let rn = slice_significant(b_red);
        if rn == 0 {
          return;
        }
        if rn == 1 && b_red[0] == 1 {
          out[0] = 1;
          return;
        }
        let (sq, sq_sc) = rest.split_at_mut(2 * rn);
        square(sq, b_red.split_at(rn).0, sq_sc, t);
        rem_wide_in(out, rest, 2 * rn, modulus, t);
        if exp.is_even() {
          return;
        }
        let sn = slice_significant(out);
        if sn == 0 {
          return;
        }
        let (prod, mul_sc) = rest.split_at_mut(sn + rn);
        multiply(prod, out.split_at(sn).0, b_red.split_at(rn).0, mul_sc, t);
        rem_wide_in(out, rest, sn + rn, modulus, t);
        return;
      }
      if t_bits == 0 {
        if !from_inverse {
          residue_into(out, base, modulus, work, t);
        }
        if modulus.is_negative() {
          // The reductions read the modulus as a slice.
          let (odd_mod, rest) = work.split_at_mut(mn);
          modulus.copy_into(odd_mod);
          power_odd_region(out, exp, odd_mod, table_cap_limbs, rest, t);
        } else {
          power_odd_region(out, exp, modulus.limbs, table_cap_limbs, work, t);
        }
        return;
      }
      let len_two = t_bits.div_ceil(Limb::BITS) as usize;
      if mod_bits == t_bits + 1 {
        if from_inverse {
          let (power, rest) = work.split_at_mut(len_two);
          let inverse = MagSlice::plain(out.split_at(slice_significant(out)).0);
          power_two_region(power, inverse, exp, t_bits, table_cap_limbs, rest, t);
          copy_limbs(out.split_at_mut(len_two).0, power);
        } else {
          let low = out.split_at_mut(len_two).0;
          power_two_region(low, base, exp, t_bits, table_cap_limbs, work, t);
        }
        return;
      }
      let n_odd = (mod_bits - t_bits).div_ceil(Limb::BITS) as usize;
      let (odd_mod, after_odd) = work.split_at_mut(n_odd);
      let (r2, rest) = after_odd.split_at_mut(len_two);
      shift_right_mag(odd_mod, modulus, t_bits);
      if from_inverse {
        let inverse = MagSlice::plain(out.split_at(slice_significant(out)).0);
        power_two_region(r2, inverse, exp, t_bits, table_cap_limbs, rest, t);
        // Its residue modulo the odd part takes the place of the inverse.
        copy_limbs(rest.split_at_mut(mn).0, out);
        let (low, high) = out.split_at_mut(n_odd);
        rem_wide_in(low, rest, mn, MagSlice::<false>::plain(odd_mod), t);
        clear(high);
      } else {
        power_two_region(r2, base, exp, t_bits, table_cap_limbs, rest, t);
        let low = out.split_at_mut(n_odd).0;
        residue_into(low, base, MagSlice::plain(odd_mod), rest, t);
      }
      let low = out.split_at_mut(n_odd).0;
      power_odd_region(low, exp, odd_mod, table_cap_limbs, rest, t);
      crt_recombine(out, odd_mod, r2, t_bits, rest, t);
    }

    /// `base^exp` modulo `modulus`, as `power_into` takes them, in an array of the storage.
    #[cfg(test)]
    const fn pow_mod_in<const N: usize>(
      base: MagSlice<'_, false>,
      exp: MagSlice<'_, false>,
      modulus: MagSlice<'_, false>,
      table: (u32, usize),
      work: &mut [Limb],
      t: Thresholds,
    ) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      power_into(out_mn, base, exp, modulus, table, work, t);
      out
    }

    /// `base^|exp|` modulo `modulus`, as `power_into` takes them, by a square for each bit of the
    /// exponent below its highest one and a product with the base for each that is set, each in the
    /// form of `mul_mod` that declares no `K` arrays: a table of powers takes arrays that this form
    /// does not have.
    #[inline(never)]
    pub(crate) const fn pow_mod_single_arrays<const N: usize, const SIGNED: bool>(
      base: MagSlice<'_, false>,
      exp: MagSlice<'_, SIGNED>,
      modulus: MagSlice<'_, false>,
    ) -> [Limb; N] {
      let residue: [Limb; N] = residue_single_arrays(base, modulus);
      let base = mag_slice(&residue);
      let mut power = residue;
      let mut i = exp.bit_length() - 1;
      while i > 0 {
        i -= 1;
        // The products take factors above zero, and a power of zero stays zero.
        if is_zero(&power) {
          return power;
        }
        let mut next = [0; N];
        mul_mod::bounded_into::<N>(&mut next, (mag_slice(&power), mag_slice(&power), modulus));
        power = next;
        if exp.bit(i) && !is_zero(&power) {
          let mut next = [0; N];
          mul_mod::bounded_into::<N>(&mut next, (mag_slice(&power), base, modulus));
          power = next;
        }
      }
      power
    }

    /// Minimum exponent bit length for fixed-array modular exponentiation.
    #[cfg(not(target_pointer_width = "16"))]
    pub(crate) const FIXED_POWER_MIN_BITS: u32 = 8;

    /// Stack arrays (16-entry table, base square, accumulator) of fixed-array modular
    /// exponentiation.
    #[cfg(all(
      not(target_pointer_width = "16"),
      any(feature = "std", feature = "alloc")
    ))]
    const FIXED_POWER_ARRAYS: usize = 18;

    /// Window width for fixed-array Montgomery exponentiation: binary through 24 bits (keeping
    /// sparse 17-bit exponents such as 65537 free of table setup), 3 through 96 bits, 4 through
    /// 384 bits, and 5 above.
    #[cfg(not(target_pointer_width = "16"))]
    const fn fixed_window(exp_bits: u32) -> u32 {
      if exp_bits <= 24 {
        1
      } else if exp_bits <= 96 {
        3
      } else if exp_bits <= 384 {
        4
      } else {
        5
      }
    }

    /// Whether a fixed Montgomery window table of `entries` arrays fits in one object and within
    /// `TABLE_BUDGET`.
    #[cfg(not(target_pointer_width = "16"))]
    const fn monty_table_fits<const N: usize>(entries: usize) -> bool {
      arrays_fit_object(entries, N)
        && entries.saturating_mul(N.saturating_mul(LIMB_BYTES)) <= $crate::TABLE_BUDGET
    }

    /// Number of odd-power table entries chosen by `power_fixed` for `N` limbs and `exp_bits`
    /// exponent bits (`0` for the binary loop), capped by `TABLE_BUDGET`.
    #[cfg(not(target_pointer_width = "16"))]
    const fn fixed_power_entries<const N: usize>(exp_bits: u32) -> usize {
      let w = fixed_window(exp_bits);
      if w >= 5 && const { monty_table_fits::<N>(16) } {
        16
      } else if w >= 4 && const { monty_table_fits::<N>(8) } {
        8
      } else if w >= 3 && const { monty_table_fits::<N>(4) } {
        4
      } else {
        0
      }
    }

    /// Whether a call at `N` limbs and `place` may run fixed-array modular exponentiation on the
    /// stack.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline]
    pub(crate) const fn uses_fixed_power<const N: usize>(place: Work) -> bool {
      if const { N == 0 || N * LIMB_BYTES > 128 } {
        return false;
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(FIXED_POWER_ARRAYS, N) } {
        return false;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      true
    }

    /// Binary fixed-array Montgomery exponentiation for exponents up to 24 bits.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn power_fixed_binary<const N: usize, const SIGNED: bool>(
      ctx: MontyCtx<'_, N>,
      base_m: &[Limb; N],
      exp: MagSlice<'_, SIGNED>,
      exp_bits: u32,
    ) -> [Limb; N] {
      let mut acc = *base_m;
      let mut i = exp_bits - 1;
      while i > 0 {
        i -= 1;
        acc = ctx.square(&acc);
        if exp.bit(i) {
          acc = ctx.mul(&acc, base_m);
        }
      }
      acc
    }

    /// Windowed fixed-array Montgomery exponentiation with `T = 1 << (W - 1)` odd powers.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn power_fixed_table<const N: usize, const W: u32, const T: usize, const SIGNED: bool>(
      ctx: MontyCtx<'_, N>,
      base_m: &[Limb; N],
      exp: MagSlice<'_, SIGNED>,
      exp_bits: u32,
    ) -> [Limb; N] {
      let mut table = [[0; N]; T];
      table[0] = *base_m;
      let base_sq = ctx.square(base_m);
      let mut idx = 1;
      while idx < T {
        table[idx] = ctx.mul(&table[idx - 1], &base_sq);
        idx += 1;
      }
      let (_, first, mut top) = window_step(exp, exp_bits, W);
      let first_idx = match first {
        Some(idx) => idx,
        None => unreachable!(),
      };
      let mut acc = table[first_idx];
      while top > 0 {
        let (squarings, entry, next) = window_step(exp, top, W);
        let mut s = 0;
        while s < squarings {
          acc = ctx.square(&acc);
          s += 1;
        }
        if let Some(entry_idx) = entry {
          acc = ctx.mul(&acc, &table[entry_idx]);
        }
        top = next;
      }
      acc
    }

    /// `base^exp` modulo an odd `modulus` that fills all `N` limbs (`N * LIMB_BYTES <= 128`),
    /// using fixed-array Montgomery multiplication. Requires `modulus > 1`, `exp >= 1`, and
    /// positive `base` magnitude below `2^(B * N)`.
    #[cfg(not(target_pointer_width = "16"))]
    pub(crate) const fn power_fixed<const N: usize, const SIGNED: bool>(
      base: &[Limb; N],
      exp: MagSlice<'_, SIGNED>,
      modulus: &[Limb; N],
    ) -> [Limb; N] {
      if const { N == 0 } {
        return [0; N];
      }
      let bits = (N as u32) * Limb::BITS;
      let setup = match monty_setup(modulus, bits) {
        Some(setup) => setup,
        None => unreachable!(),
      };
      let ctx = MontyCtx {
        modulus,
        neg_inv: setup.neg_inv,
        bits,
        len: N,
      };
      let base_m = ctx.mul(&setup.r2, base);
      if is_zero(&base_m) {
        return [0; N];
      }
      let exp_bits = exp.bit_length();
      let entries = fixed_power_entries::<N>(exp_bits);
      let acc = if entries == 16 && const { monty_table_fits::<N>(16) } {
        power_fixed_table::<N, 5, 16, SIGNED>(ctx, &base_m, exp, exp_bits)
      } else if entries == 8 && const { monty_table_fits::<N>(8) } {
        power_fixed_table::<N, 4, 8, SIGNED>(ctx, &base_m, exp, exp_bits)
      } else if entries == 4 && const { monty_table_fits::<N>(4) } {
        power_fixed_table::<N, 3, 4, SIGNED>(ctx, &base_m, exp, exp_bits)
      } else {
        power_fixed_binary(ctx, &base_m, exp, exp_bits)
      };
      ctx.decode(&acc)
    }

    $crate::int::limb_layer::work_shells! {
      in self;

      /// `base^exp` modulo `modulus`, or `None` if `modulus` is zero (`0` at `modulus == 1`, `1` at
      /// `exp == 0` when `modulus > 1`).
      const fn pow_mod;

      /// `base^exp` modulo `modulus`, placing working space according to `place` (with the heap
      /// window table capped at `16 * TABLE_BUDGET` bytes).
      fn pow_mod_at;

      /// Writes `base^exp` modulo `modulus` into the zeroed `out`.
      fn pow_mod_into_at;

      place: pow_place,
      entry<const N: usize>(base: &[Limb; N], exp: &[Limb; N], modulus: &[Limb; N]) {
        let (base_raw, mod_raw) = (base, modulus);
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        if modulus.is_one() {
          return Some([0; N]);
        }
        let exp = mag_slice(exp);
        if exp.is_zero() {
          return Some(one());
        }
        let base = mag_slice(base);
        if base.is_zero() {
          return Some([0; N]);
        }
        if base.is_one() {
          return Some(one());
        }
        if exp.is_one() && !rem_takes_work(base, modulus) {
          let mut out = [0; N];
          let out_mn = out.split_at_mut(modulus.len()).0;
          residue_into(out_mn, base, modulus, &mut [], THRESHOLDS);
          return Some(out);
        }
        #[cfg(not(target_pointer_width = "16"))]
        if const { N > 0 && N * LIMB_BYTES <= 128 }
          && uses_fixed_power::<N>(pow_place)
          && modulus.len() == N
          && modulus.limb(0) & 1 == 1
          && exp.bit_length() >= FIXED_POWER_MIN_BITS
        {
          return Some(power_fixed(base_raw, exp, mod_raw));
        }
        #[cfg(target_pointer_width = "16")]
        let _ = (base_raw, mod_raw, pow_place);
        let t_bits = slice_trailing_zeros(modulus.limbs);
        // The capacity of the window table: that of the stack's arrays.
        let cap = const { table_arrays(N).saturating_mul(N) };
      }
      write(
        base: MagSlice<'_, false>,
        exp: MagSlice<'_, false>,
        modulus: MagSlice<'_, false>,
        t_bits: u32,
        cap: usize,
      ) {
        |out, work, t| power_into(
          out.split_at_mut(modulus.len()).0,
          base,
          exp,
          modulus,
          (t_bits, cap),
          work,
          t,
        )
      }
      need: |t| pow_mod_need(base, exp, modulus, (t_bits, cap), t),
      bound: pow_mod_bound,
      arrays: pow_mod_arrays => 11, 12, 14, 18, 26, 42, 74;
      single: pow_mod_single_arrays(base, exp, modulus),
      table: cap,
      heap: { let cap = const { heap_table_limbs($crate::TABLE_BUDGET) }; },
    }

    /// Writes `base^exp` modulo the nonzero `modulus` into `out` (already zeroed when `ZEROED`
    /// holds).
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn pow_mod_row_into<const N: usize, const ZEROED: bool>(
      out: &mut [Limb; N],
      base: &[Limb; N],
      exp: &[Limb; N],
      modulus: &[Limb; N],
      place: Work,
    ) {
      if !ZEROED {
        clear(out);
      }
      let (base_raw, mod_raw) = (base, modulus);
      let modulus = mag_slice(modulus);
      if modulus.is_one() {
        return;
      }
      let exp = mag_slice(exp);
      if exp.is_zero() {
        if let [low, ..] = out as &mut [Limb] {
          *low = 1;
        }
        return;
      }
      let base = mag_slice(base);
      if base.is_zero() {
        return;
      }
      if base.is_one() {
        if let [low, ..] = out as &mut [Limb] {
          *low = 1;
        }
        return;
      }
      if exp.is_one() && !rem_takes_work(base, modulus) {
        residue_into(
          out.split_at_mut(modulus.len()).0,
          base,
          modulus,
          &mut [],
          THRESHOLDS,
        );
        return;
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { N > 0 && N * LIMB_BYTES <= 128 }
        && uses_fixed_power::<N>(place)
        && modulus.len() == N
        && modulus.limb(0) & 1 == 1
        && exp.bit_length() >= FIXED_POWER_MIN_BITS
      {
        *out = power_fixed(base_raw, exp, mod_raw);
        return;
      }
      #[cfg(target_pointer_width = "16")]
      let _ = (base_raw, mod_raw);
      let t_bits = slice_trailing_zeros(modulus.limbs);
      let cap = const { table_arrays(N).saturating_mul(N) };
      pow_mod_into_at(out, (base, exp, modulus, t_bits, cap), place);
    }

    /// Zero-extends or truncates `value` to `M` limbs.
    pub(crate) const fn resize<const N: usize, const M: usize>(value: &[Limb; N]) -> [Limb; M] {
      let mut resized = [0; M];
      let mut i = 0;
      while i < N && i < M {
        resized[i] = value[i];
        i += 1;
      }
      resized
    }

    /// `value` in `M` limbs, or `None` if it does not fit: a limb that truncation drops is not
    /// zero.
    pub(crate) const fn checked_resize<const N: usize, const M: usize>(
      value: &[Limb; N],
    ) -> Option<[Limb; M]> {
      let resized = resize::<N, M>(value);
      // Extending back restores every limb exactly when no dropped limb was nonzero.
      if eq(&resize::<M, N>(&resized), value) {
        Some(resized)
      } else {
        None
      }
    }

    /// Whether a signed power on an array up to 1024 bits takes the magnitude-first path.
    #[inline(always)]
    pub(crate) const fn uses_small_power<const N: usize>(place: Work) -> bool {
      if const { N * LIMB_BYTES > 128 } {
        return false;
      }
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(4, N) } {
        return false;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      true
    }

    /// The number of bytes of a limb.
    pub(crate) const LIMB_BYTES: usize = (Limb::BITS / 8) as usize;

    /// The byte of `value` at `index`: its bits from `8 * index` to `8 * index + 7`. Requires
    /// `index < B * N / 8`.
    #[inline]
    pub(crate) const fn byte_at<const N: usize>(value: &[Limb; N], index: usize) -> u8 {
      // The offset of the byte in bits, which a `u64` holds for every index of the limbs.
      let bit = 8 * index as u64;
      (value[(bit / Limb::BITS as u64) as usize] >> (bit % Limb::BITS as u64) as u32) as u8
    }

    /// The 64-bit word at `index` of the integer in `value`, its bits from `64 * index` to
    /// `64 * index + 63`, extended beyond the limbs by copies of `fill`: zero for an unsigned
    /// integer, and the bits of its sign for one in two's complement. A word joins `64 / B` limbs,
    /// the least significant first, or is the low or the high half of a limb of 128 bits.
    #[inline]
    pub(crate) const fn extended_word<const N: usize>(
      value: &[Limb; N],
      index: usize,
      fill: Limb,
    ) -> u64 {
      if const { Limb::BITS == 64 } {
        return if index < N {
          value[index] as u64
        } else {
          fill as u64
        };
      }
      if const { Limb::BITS == 128 } {
        let limb = if index / 2 < N { value[index / 2] } else { fill };
        return (limb as u128 >> (64 * (index % 2))) as u64;
      }
      let per_word = (u64::BITS / Limb::BITS) as usize;
      // The index of the first limb of the word, which saturates far beyond the limbs, where every
      // limb is the fill.
      let first = index.saturating_mul(per_word);
      let mut word = 0;
      let mut k = 0;
      while k < per_word {
        let i = first.saturating_add(k);
        let limb = if i < N { value[i] } else { fill };
        word |= (limb as u64) << (Limb::BITS * k as u32);
        k += 1;
      }
      word
    }

    /// The 64-bit word at `index` of `value`, as [`extended_word`] gives it: zero beyond the limbs.
    #[inline]
    pub(crate) const fn word<const N: usize>(value: &[Limb; N], index: usize) -> u64 {
      extended_word(value, index, 0)
    }

    /// The low 128 bits of `value`, extended beyond its limbs by copies of `fill`, and whether
    /// every limb above them is `fill`, so that those bits, extended by `fill`, hold the value.
    pub(crate) const fn low_u128<const N: usize>(value: &[Limb; N], fill: Limb) -> (u128, bool) {
      let high = extended_word(value, 1, fill) as u128;
      let low = high << 64 | extended_word(value, 0, fill) as u128;
      // 128 is a multiple of the bits of every limb type, so a limb is below the low 128 bits or
      // above them.
      let mut i = (128 / Limb::BITS) as usize;
      while i < N {
        if value[i] != fill {
          return (low, false);
        }
        i += 1;
      }
      (low, true)
    }

    /// Compares `value` with `rhs`, as integers: a value with a bit set from index 128 up is the
    /// greater, and another compares its low 128 bits.
    pub(crate) const fn compare_u128<const N: usize>(value: &[Limb; N], rhs: u128) -> Ordering {
      match low_u128(value, 0) {
        (low, true) => order::cmp_u128(low, rhs),
        (_, false) => Ordering::Greater,
      }
    }

    /// Compares `value` with `rhs`, as integers: `value` is above every negative `rhs`.
    #[inline]
    pub(crate) const fn compare_i128<const N: usize>(value: &[Limb; N], rhs: i128) -> Ordering {
      if rhs < 0 {
        Ordering::Greater
      } else {
        compare_u128(value, rhs as u128)
      }
    }

    /// The bits of the float of `format` nearest to `magnitude`, negated if `negative`, ties to
    /// even, or of the infinity of that sign if the magnitude rounds to `2^(2^(e - 1))` or more,
    /// for `e` bits of exponent. A magnitude of at most `p` bits, the precision of the format,
    /// converts exactly. A longer one keeps its top `p` bits, which round up when the bit below
    /// them, the guard bit, is set and either a lower bit is set or the top bits are odd; a carry
    /// out of them makes one bit more. Zero is `+0.0`, whatever `negative`.
    pub(crate) const fn magnitude_float_bits<const N: usize>(
      magnitude: &[Limb; N],
      negative: bool,
      format: FloatFormat,
    ) -> u64 {
      // The index of the highest one of the magnitude, the exponent of the float.
      let mut log = match checked_ilog2(magnitude) {
        Some(log) => log,
        None => return 0,
      };
      let precision = format.precision();
      // The significand, with its top bit at `precision - 1`, the implicit bit of the format.
      let significand = if log < precision {
        // At most `precision` bits, which the low word holds.
        word(magnitude, 0) << (precision - 1 - log)
      } else {
        let dropped = log + 1 - precision;
        let top = word(&shift_right(magnitude, dropped), 0);
        let guard = dropped - 1;
        let guard_set = (word(magnitude, (guard / 64) as usize) >> (guard % 64)) & 1 == 1;
        let sticky = match lowest_one(magnitude) {
          Some(lowest) => lowest < guard,
          None => false,
        };
        if !(guard_set && (sticky || top & 1 == 1)) {
          top
        } else if top + 1 == 1 << precision {
          log += 1;
          1 << (precision - 1)
        } else {
          top + 1
        }
      };
      let exponent_bits = format.exponent_bits();
      let fraction_bits = precision - 1;
      let sign = (negative as u64) << (fraction_bits + exponent_bits);
      // The biased exponent of every bit set marks the infinities.
      let infinite = (1 << exponent_bits) - 1;
      let biased = log as u64 + (1 << (exponent_bits - 1)) - 1;
      if biased >= infinite {
        sign | infinite << fraction_bits
      } else {
        sign | biased << fraction_bits | (significand & ((1 << fraction_bits) - 1))
      }
    }

    /// The bits of the float of `format` nearest to `value`, ties to even, or of the infinity
    /// above its range, as [`magnitude_float_bits`] gives them for a value that is not negative.
    #[inline]
    pub(crate) const fn float_bits<const N: usize>(value: &[Limb; N], format: FloatFormat) -> u64 {
      magnitude_float_bits(value, false, format)
    }

    /// The leading bits of the integer in `value`, read in two's complement if `negative`, which
    /// must then be its sign, and unsigned otherwise. It copies no limbs: it reads those above the
    /// highest one and below the lowest one, and three words.
    pub(crate) const fn leading_of<const N: usize>(value: &[Limb; N], negative: bool) -> Leading {
      // Flipped, the bits of a negative value are those of its magnitude less one.
      let flip: Limb = if negative { Limb::MAX } else { 0 };
      let flip_word: u64 = if negative { u64::MAX } else { 0 };
      let mut top = N;
      while top > 0 && value[top - 1] == flip {
        top -= 1;
      }
      // The bits below the window of 128 bits.
      let dropped = if top == 0 {
        0
      } else {
        let log = (top - 1) as u32 * Limb::BITS + (value[top - 1] ^ flip).ilog2();
        log.saturating_sub(127)
      };
      let (index, offset) = ((dropped / 64) as usize, dropped % 64);
      let low = (extended_word(value, index, flip) ^ flip_word) as u128;
      let middle = (extended_word(value, index + 1, flip) ^ flip_word) as u128;
      let high = (extended_word(value, index + 2, flip) ^ flip_word) as u128;
      let window = if offset == 0 {
        middle << 64 | low
      } else {
        (middle << 64 | low) >> offset | high << (128 - offset)
      };
      let whole = match lowest_one(value) {
        Some(lowest) => lowest >= dropped,
        None => true,
      };
      // The one that the flipped bits lack comes through the ones below the window, unless a one of
      // the value stands there and stops it.
      let (significand, carry) = window.overflowing_add((negative && whole) as u128);
      if carry {
        return Leading {
          negative,
          significand: 1 << 127,
          exponent: dropped + 1,
          sticky: false,
        };
      }
      Leading {
        negative,
        significand,
        exponent: dropped,
        sticky: !whole,
      }
    }

    /// The leading bits of `value`, an unsigned integer, as [`leading_of`] gives them.
    #[inline]
    pub(crate) const fn leading<const N: usize>(value: &[Limb; N]) -> Leading {
      leading_of(value, false)
    }

    /// Replaces `out` with `-out` modulo `2^(B * N)`.
    #[inline]
    pub(crate) const fn neg_assign<const N: usize>(out: &mut [Limb; N]) {
      let mut carry = true;
      let mut i = 0;
      while i < N {
        let (limb, overflow) = (!out[i]).overflowing_add(carry as Limb);
        out[i] = limb;
        carry = overflow;
        i += 1;
      }
    }

    /// Writes the integer of `rounded` (a 64-bit significand) into `out`, in two's complement if
    /// `signed`, overwriting every limb. Requires the value to be in the range of `B * N` bits.
    #[cfg(any(
      all(test, not(any(karat_test_integers, karat_test_floats))),
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn place_u64_into<const N: usize>(
      out: &mut [Limb; N],
      rounded: Rounded,
      signed: bool,
    ) {
      if rounded.significand == 0 {
        clear(out);
        return;
      }
      let whole = rounded.shift / Limb::BITS;
      if whole as u64 >= N as u64 {
        clear(out);
        debug_assert!(false, "the integer passes the limbs");
        return;
      }
      let start = whole as usize;
      let offset = rounded.shift % Limb::BITS;
      let neg = signed && rounded.negative;
      // For arrays up to 1024 bits, zero-fill, place the 64-bit significand directly (at most two
      // limbs when `Limb` is 64 or 128 bits), then negate in place if signed and negative.
      if const { N <= (1024 / Limb::BITS) as usize } {
        clear(out);
        if const { Limb::BITS >= 64 } {
          let sig = rounded.significand as Limb;
          out[start] = sig << offset;
          if offset != 0 {
            let high = sig >> (Limb::BITS - offset);
            if start + 1 < N {
              out[start + 1] = high;
            } else {
              debug_assert!(high == 0, "the integer passes the limbs");
            }
          }
        } else {
          let mut i = start;
          let mut rest = rounded.significand;
          let mut off = offset;
          while rest != 0 && i < N {
            out[i] = (rest as Limb) << off;
            rest >>= Limb::BITS - off;
            off = 0;
            i += 1;
          }
          debug_assert!(rest == 0, "the integer passes the limbs");
        }
        if neg {
          neg_assign(out);
        }
        return;
      }
      let mut i = 0;
      while i < start {
        out[i] = 0;
        i += 1;
      }
      let mut carry = true;
      if const { Limb::BITS >= 64 } {
        let sig = rounded.significand as Limb;
        let low = sig << offset;
        if neg {
          let (negated, overflow) = (!low).overflowing_add(carry as Limb);
          out[i] = negated;
          carry = overflow;
        } else {
          out[i] = low;
        }
        i += 1;
        if offset != 0 {
          let high = sig >> (Limb::BITS - offset);
          if i < N {
            if neg {
              let (negated, overflow) = (!high).overflowing_add(carry as Limb);
              out[i] = negated;
              carry = overflow;
            } else {
              out[i] = high;
            }
            i += 1;
          } else {
            debug_assert!(high == 0, "the integer passes the limbs");
          }
        }
      } else {
        let mut rest = rounded.significand;
        let mut off = offset;
        while rest != 0 && i < N {
          let word = (rest as Limb) << off;
          if neg {
            let (negated, overflow) = (!word).overflowing_add(carry as Limb);
            out[i] = negated;
            carry = overflow;
          } else {
            out[i] = word;
          }
          rest >>= Limb::BITS - off;
          off = 0;
          i += 1;
        }
        debug_assert!(rest == 0, "the integer passes the limbs");
      }
      let tail = if neg && !carry { Limb::MAX } else { 0 };
      while i < N {
        out[i] = tail;
        i += 1;
      }
    }

    /// The integer of `rounded` (a 64-bit significand), in two's complement if `signed`. Requires
    /// the value to be in the range of `B * N` bits.
    #[inline]
    const fn place_u64<const N: usize>(rounded: Rounded, signed: bool) -> [Limb; N] {
      let mut out = [0; N];
      if rounded.significand != 0 {
        let whole = rounded.shift / Limb::BITS;
        if whole as u64 >= N as u64 {
          debug_assert!(false, "the integer passes the limbs");
        } else {
          let start = whole as usize;
          let offset = rounded.shift % Limb::BITS;
          let neg = signed && rounded.negative;
          if !neg || const { N <= (1024 / Limb::BITS) as usize } {
            if const { Limb::BITS >= 64 } {
              let sig = rounded.significand as Limb;
              out[start] = sig << offset;
              if offset != 0 {
                let high = sig >> (Limb::BITS - offset);
                if start + 1 < N {
                  out[start + 1] = high;
                } else {
                  debug_assert!(high == 0, "the integer passes the limbs");
                }
              }
            } else {
              let mut i = start;
              let mut rest = rounded.significand;
              let mut off = offset;
              while rest != 0 && i < N {
                out[i] = (rest as Limb) << off;
                rest >>= Limb::BITS - off;
                off = 0;
                i += 1;
              }
              debug_assert!(rest == 0, "the integer passes the limbs");
            }
            if neg {
              neg_assign(&mut out);
            }
          } else {
            let mut i = start;
            let mut carry = true;
            if const { Limb::BITS >= 64 } {
              let sig = rounded.significand as Limb;
              let (negated, overflow) = (!(sig << offset)).overflowing_add(carry as Limb);
              out[i] = negated;
              carry = overflow;
              i += 1;
              if offset != 0 {
                let high = sig >> (Limb::BITS - offset);
                if i < N {
                  let (negated, overflow) = (!high).overflowing_add(carry as Limb);
                  out[i] = negated;
                  carry = overflow;
                  i += 1;
                } else {
                  debug_assert!(high == 0, "the integer passes the limbs");
                }
              }
            } else {
              let mut rest = rounded.significand;
              let mut off = offset;
              while rest != 0 && i < N {
                let word = (rest as Limb) << off;
                let (negated, overflow) = (!word).overflowing_add(carry as Limb);
                out[i] = negated;
                carry = overflow;
                rest >>= Limb::BITS - off;
                off = 0;
                i += 1;
              }
              debug_assert!(rest == 0, "the integer passes the limbs");
            }
            if !carry {
              while i < N {
                out[i] = Limb::MAX;
                i += 1;
              }
            }
          }
        }
      }
      out
    }

    /// Writes the integer of `rounded` into `out`, in two's complement if `signed`, overwriting
    /// every limb. Requires the value to be in the range of `B * N` bits.
    #[cfg(any(
      all(test, not(any(karat_test_integers, karat_test_floats))),
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn place_wide_into<const N: usize>(
      out: &mut [Limb; N],
      rounded: Rounded<u128>,
      signed: bool,
    ) {
      if rounded.significand == 0 {
        clear(out);
        return;
      }
      let whole = rounded.shift / Limb::BITS;
      if whole as u64 >= N as u64 {
        clear(out);
        debug_assert!(false, "the integer passes the limbs");
        return;
      }
      let start = whole as usize;
      let mut i = 0;
      while i < start {
        out[i] = 0;
        i += 1;
      }
      let neg = signed && rounded.negative;
      let mut carry = true;
      let mut rest = rounded.significand;
      let mut offset = rounded.shift % Limb::BITS;
      while rest != 0 && i < N {
        let word = (rest as Limb) << offset;
        if neg {
          let (negated, overflow) = (!word).overflowing_add(carry as Limb);
          out[i] = negated;
          carry = overflow;
        } else {
          out[i] = word;
        }
        // The limb took the low `B - offset` bits, which can be all 128.
        rest = match rest.checked_shr(Limb::BITS - offset) {
          Some(rest) => rest,
          None => 0,
        };
        offset = 0;
        i += 1;
      }
      debug_assert!(rest == 0, "the integer passes the limbs");
      let tail = if neg && !carry { Limb::MAX } else { 0 };
      while i < N {
        out[i] = tail;
        i += 1;
      }
    }

    /// `rounded`, a float rounded to an integer, as a value of `bits` bits, or the error of a value
    /// outside their range: `NegOverflow` for a negative value but zero, and `PosOverflow` for a
    /// magnitude of more than `bits` bits. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn place_magnitude<const N: usize>(
      rounded: Rounded,
      bits: u32,
    ) -> Result<[Limb; N], FromFloatError> {
      match float::check_range(rounded, bits, false) {
        Ok(()) => Ok(place_u64(rounded, false)),
        Err(error) => Err(error),
      }
    }

    /// `rounded`, a float rounded to an integer, as a value of `bits` bits in two's complement, or
    /// the error of a value outside their range. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn place_magnitude_signed<const N: usize>(
      rounded: Rounded,
      bits: u32,
    ) -> Result<[Limb; N], FromFloatError> {
      match float::check_range(rounded, bits, true) {
        Ok(()) => Ok(place_u64(rounded, true)),
        Err(error) => Err(error),
      }
    }

    /// The integer of `rounded`. Requires it to be zero or positive, and below `2^(B * N)`.
    #[inline]
    pub(crate) const fn place_wide<const N: usize>(rounded: Rounded<u128>) -> [Limb; N] {
      let mut limbs = [0; N];
      if rounded.significand != 0 {
        let whole = rounded.shift / Limb::BITS;
        if whole as u64 >= N as u64 {
          debug_assert!(false, "the integer passes the limbs");
        } else {
          let mut rest = rounded.significand;
          let mut offset = rounded.shift % Limb::BITS;
          let mut i = whole as usize;
          while rest != 0 && i < N {
            limbs[i] = (rest as Limb) << offset;
            // The limb took the low `B - offset` bits, which can be all 128.
            rest = match rest.checked_shr(Limb::BITS - offset) {
              Some(rest) => rest,
              None => 0,
            };
            offset = 0;
            i += 1;
          }
          debug_assert!(rest == 0, "the integer passes the limbs");
        }
      }
      limbs
    }

    /// The negative two's complement integer of `rounded`. Requires `rounded.negative` and the
    /// value to be in the range of `B * N` bits.
    #[inline]
    pub(crate) const fn place_wide_negative<const N: usize>(rounded: Rounded<u128>) -> [Limb; N] {
      let mut out = [0; N];
      if rounded.significand != 0 {
        let whole = rounded.shift / Limb::BITS;
        if whole as u64 >= N as u64 {
          debug_assert!(false, "the integer passes the limbs");
        } else {
          let mut i = whole as usize;
          let mut carry = true;
          let mut rest = rounded.significand;
          let mut offset = rounded.shift % Limb::BITS;
          while rest != 0 && i < N {
            let word = (rest as Limb) << offset;
            let (negated, overflow) = (!word).overflowing_add(carry as Limb);
            out[i] = negated;
            carry = overflow;
            // The limb took the low `B - offset` bits, which can be all 128.
            rest = match rest.checked_shr(Limb::BITS - offset) {
              Some(rest) => rest,
              None => 0,
            };
            offset = 0;
            i += 1;
          }
          debug_assert!(rest == 0, "the integer passes the limbs");
          if !carry {
            while i < N {
              out[i] = Limb::MAX;
              i += 1;
            }
          }
        }
      }
      out
    }

    /// Writes the low `out.len()` bytes of `value` to `out`, least significant first, or most
    /// significant first if `big_endian`. The upper layer writes with it too: the limbs hold the
    /// bits of a value of either sign, and for one in two's complement the copies of its sign above
    /// them. Requires `out.len() <= B * N / 8`.
    pub(crate) const fn write_bytes<const N: usize>(
      value: &[Limb; N],
      out: &mut [u8],
      big_endian: bool,
    ) {
      let len = out.len();
      let mut k = 0;
      while k < len {
        out[slice::index(len, k, big_endian)] = byte_at(value, k);
        k += 1;
      }
    }

    /// Writes `N` full limbs from `chunks` in little-endian or big-endian byte order. The fixed
    /// trip count `N` lets little-endian reads copy directly and big-endian reads swap in parallel.
    #[inline(always)]
    const fn read_full_chunks<const N: usize>(
      out: &mut [Limb; N],
      chunks: &[[u8; LIMB_BYTES]; N],
      big_endian: bool,
    ) {
      let mut i = 0;
      if !big_endian {
        while i < N {
          out[i] = Limb::from_le_bytes(chunks[i]);
          i += 1;
        }
      } else {
        while i < N {
          out[i] = Limb::from_be_bytes(chunks[N - 1 - i]);
          i += 1;
        }
      }
    }

    /// Builds `N` full limbs from `chunks` in little-endian or big-endian byte order.
    #[inline(always)]
    const fn from_full_chunks<const N: usize>(
      chunks: &[[u8; LIMB_BYTES]; N],
      big_endian: bool,
    ) -> [Limb; N] {
      let mut out = [0; N];
      read_full_chunks(&mut out, chunks, big_endian);
      out
    }

    /// Builds `N` limbs from `chunks.len() < N` full chunks, an optional final partial limb `rem`,
    /// and trailing copies of `fill`.
    #[inline(always)]
    const fn read_partial_bytes<const N: usize>(
      chunks: &[[u8; LIMB_BYTES]],
      rem: &[u8],
      big_endian: bool,
      fill: u8,
    ) -> [Limb; N] {
      let mut out = [Limb::from_le_bytes([fill; LIMB_BYTES]); N];
      let count = chunks.len();
      let mut i = 0;
      if !big_endian {
        while i < count {
          out[i] = Limb::from_le_bytes(chunks[i]);
          i += 1;
        }
        if !rem.is_empty() {
          let mut buf = [fill; LIMB_BYTES];
          let (head, _) = buf.split_at_mut(rem.len());
          head.copy_from_slice(rem);
          out[i] = Limb::from_le_bytes(buf);
        }
      } else {
        while i < count {
          out[i] = Limb::from_be_bytes(chunks[count - 1 - i]);
          i += 1;
        }
        if !rem.is_empty() {
          let mut buf = [fill; LIMB_BYTES];
          let (_, tail) = buf.split_at_mut(LIMB_BYTES - rem.len());
          tail.copy_from_slice(rem);
          out[i] = Limb::from_be_bytes(buf);
        }
      }
      out
    }

    /// Writes the low `B * N` bits of the integer in `bytes`, least significant byte first, or
    /// most significant first if `big_endian`, extended beyond its bytes by copies of `fill`, into
    /// `out`, overwriting every limb.
    #[cfg(any(
      all(test, not(any(karat_test_integers, karat_test_floats))),
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn read_bytes_into<const N: usize>(
      out: &mut [Limb; N],
      bytes: &[u8],
      big_endian: bool,
      fill: u8,
    ) {
      let cap = N * LIMB_BYTES;
      if !big_endian {
        let src = match bytes.split_at_checked(cap) {
          Some((head, _)) => head,
          None => bytes,
        };
        let (chunks, rem) = src.as_chunks::<LIMB_BYTES>();
        if let Some(full) = chunks.first_chunk::<N>() {
          read_full_chunks(out, full, false);
          return;
        }
        let mut i = 0;
        while i < chunks.len() {
          out[i] = Limb::from_le_bytes(chunks[i]);
          i += 1;
        }
        if !rem.is_empty() {
          let mut buf = [fill; LIMB_BYTES];
          let (head, _) = buf.split_at_mut(rem.len());
          head.copy_from_slice(rem);
          out[i] = Limb::from_le_bytes(buf);
          i += 1;
        }
        let fill_limb = Limb::from_le_bytes([fill; LIMB_BYTES]);
        while i < N {
          out[i] = fill_limb;
          i += 1;
        }
      } else {
        let src = match bytes.len().checked_sub(cap) {
          Some(start) => bytes.split_at(start).1,
          None => bytes,
        };
        let (rem, chunks) = src.as_rchunks::<LIMB_BYTES>();
        if let Some(full) = chunks.first_chunk::<N>() {
          read_full_chunks(out, full, true);
          return;
        }
        let count = chunks.len();
        let mut i = 0;
        while i < count {
          out[i] = Limb::from_be_bytes(chunks[count - 1 - i]);
          i += 1;
        }
        if !rem.is_empty() {
          let mut buf = [fill; LIMB_BYTES];
          let (_, tail) = buf.split_at_mut(LIMB_BYTES - rem.len());
          tail.copy_from_slice(rem);
          out[i] = Limb::from_be_bytes(buf);
          i += 1;
        }
        let fill_limb = Limb::from_be_bytes([fill; LIMB_BYTES]);
        while i < N {
          out[i] = fill_limb;
          i += 1;
        }
      }
    }

    /// The low `B * N` bits of the integer in `bytes`, least significant byte first, or most
    /// significant first if `big_endian`, extended beyond its bytes by copies of `fill`: zero for
    /// an unsigned integer, and the bits of its sign for one in two's complement.
    #[inline]
    pub(crate) const fn read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      fill: u8,
    ) -> [Limb; N] {
      let cap = N * LIMB_BYTES;
      if !big_endian {
        let src = match bytes.split_at_checked(cap) {
          Some((head, _)) => head,
          None => bytes,
        };
        let (chunks, rem) = src.as_chunks::<LIMB_BYTES>();
        if let Some(full) = chunks.first_chunk::<N>() {
          from_full_chunks(full, false)
        } else {
          read_partial_bytes(chunks, rem, false, fill)
        }
      } else {
        let src = match bytes.len().checked_sub(cap) {
          Some(start) => bytes.split_at(start).1,
          None => bytes,
        };
        let (rem, chunks) = src.as_rchunks::<LIMB_BYTES>();
        if let Some(full) = chunks.first_chunk::<N>() {
          from_full_chunks(full, true)
        } else {
          read_partial_bytes(chunks, rem, true, fill)
        }
      }
    }

    /// The integer in `bytes`, least significant byte first, or most significant first if
    /// `big_endian`, unsigned, as a value of `bits` bits, or `None` if it is `2^bits` or more,
    /// whatever the number of bytes. No bytes are zero. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn checked_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if slice::fits_bits(bytes, big_endian, bits, false) {
        Some(read_bytes(bytes, big_endian, 0))
      } else {
        None
      }
    }

    /// The integer in `bytes`, read as [`checked_read_bytes`] reads it, modulo `2^bits`. Requires
    /// `bits <= B * N`.
    #[inline]
    pub(crate) const fn wrapping_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> [Limb; N] {
      let mut out = read_bytes(bytes, big_endian, 0);
      extend_assign(&mut out, bits, false);
      out
    }

    /// The integer in `bytes`, read as [`checked_read_bytes`] reads it, or `2^bits - 1`, the
    /// largest value of `bits` bits, if it is above that. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn saturating_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> [Limb; N] {
      if slice::fits_bits(bytes, big_endian, bits, false) {
        read_bytes(bytes, big_endian, 0)
      } else {
        bound_of_bits(bits, false, true)
      }
    }

    /// Bits `start..start + bits` of `source`, zero-extended to `N` limbs: bit `start + k` of
    /// `source` becomes bit `k`, and every bit from `bits` up is zero. Requires `bits <= B * N`
    /// and `start + bits <= 128`.
    #[inline]
    pub(crate) const fn extract_bits<const N: usize>(
      source: u128,
      start: u32,
      bits: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      extract_into(&mut out, source, start, bits, false);
      out
    }

    /// The low `bits / 8` bytes of `value` in reverse order: the limbs that hold the width,
    /// reversed limb by limb and byte by byte, hold them above the bytes of the top limb that are
    /// above the width, which a shift removes. Requires `bits` to be a multiple of 8,
    /// `bits <= B * N` and `value < 2^bits`.
    pub(crate) const fn swap_bytes_bits<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      let mut out = [0; N];
      reverse_into::<N, true>(&mut out, value, bits, false);
      out
    }

    /// The limb that extends the integer in `limbs`, least significant limb first, read in two's
    /// complement if `signed`: `Limb::MAX`, the copies of its sign, if the top bit of its last limb
    /// is set, and zero otherwise, as for an unsigned integer and for no limbs.
    #[inline]
    pub(crate) const fn limbs_fill(limbs: &[Limb], signed: bool) -> Limb {
      match limbs.last() {
        Some(&top) if signed && top >> (Limb::BITS - 1) != 0 => Limb::MAX,
        _ => 0,
      }
    }

    /// Returns `true` if the integer in `limbs`, least significant limb first, read in two's
    /// complement if `signed` and unsigned otherwise, is within the range of `bits` bits: every bit
    /// from index `bits` up is zero for an unsigned integer, and every bit from index `bits - 1` up
    /// copies the sign for a signed one, whose zero bits hold only zero, as for an unsigned one.
    #[inline]
    pub(crate) const fn limbs_fit_bits(limbs: &[Limb], bits: u32, signed: bool) -> bool {
      // The lowest bit that must equal the bits of `fill`, and `fill`.
      let (low, fill) = if signed && bits > 0 {
        (bits - 1, limbs_fill(limbs, true))
      } else {
        (bits, 0)
      };
      // The index of the limb that holds bit `low`, compared before it is narrowed to `usize`,
      // which can have fewer bits than `u32`, and the bits below `low` in that limb.
      let (first, below) = ((low / Limb::BITS) as u64, low % Limb::BITS);
      let len = limbs.len();
      let mut k = if first < len as u64 {
        first as usize
      } else {
        len
      };
      while k < len {
        let differ = limbs[k] ^ fill;
        let excess = if k as u64 == first {
          differ >> below
        } else {
          differ
        };
        if excess != 0 {
          return false;
        }
        k += 1;
      }
      true
    }

    /// Writes the low `B * N` bits of the integer in `limbs`, least significant limb first,
    /// extended beyond its limbs by copies of `fill`, into `out`, overwriting every limb.
    #[cfg(any(
      all(test, not(any(karat_test_integers, karat_test_floats))),
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) const fn read_limbs_into<const N: usize>(
      out: &mut [Limb; N],
      limbs: &[Limb],
      fill: Limb,
    ) {
      if let Some(head) = limbs.first_chunk::<N>() {
        out.copy_from_slice(head);
      } else {
        let (head, tail) = out.split_at_mut(limbs.len());
        head.copy_from_slice(limbs);
        let mut i = 0;
        while i < tail.len() {
          tail[i] = fill;
          i += 1;
        }
      }
    }

    /// The low `B * N` bits of the integer in `limbs`, least significant limb first, extended
    /// beyond its limbs by copies of `fill`: zero for an unsigned integer, and the bits of its sign
    /// for one in two's complement.
    #[inline]
    pub(crate) const fn read_limbs<const N: usize>(limbs: &[Limb], fill: Limb) -> [Limb; N] {
      if let Some(head) = limbs.first_chunk::<N>() {
        *head
      } else {
        let mut value = [fill; N];
        let (head, _) = value.split_at_mut(limbs.len());
        head.copy_from_slice(limbs);
        value
      }
    }

    /// The integer in `limbs`, least significant limb first, unsigned, as a value of `bits` bits,
    /// or `None` if it is `2^bits` or more, whatever the number of limbs. No limbs are zero.
    /// Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn checked_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> Option<[Limb; N]> {
      if limbs_fit_bits(limbs, bits, false) {
        Some(read_limbs(limbs, 0))
      } else {
        None
      }
    }

    /// The integer in `limbs`, read as [`checked_read_limbs`] reads it, modulo `2^bits`. Requires
    /// `bits <= B * N`.
    #[inline]
    pub(crate) const fn wrapping_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> [Limb; N] {
      let mut out = read_limbs(limbs, 0);
      extend_assign(&mut out, bits, false);
      out
    }

    /// The integer in `limbs`, read as [`checked_read_limbs`] reads it, or `2^bits - 1`, the
    /// largest value of `bits` bits, if it is above that. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn saturating_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> [Limb; N] {
      if limbs_fit_bits(limbs, bits, false) {
        read_limbs(limbs, 0)
      } else {
        bound_of_bits(bits, false, true)
      }
    }
  };
  (signed limb: $limb:ident, signed: $signed:ident, unsigned: $unsigned:ident) => {
    use ::core::{cmp::Ordering, num::ParseIntError};

    use $crate::int::unsigned::$unsigned;
    #[cfg(test)]
    use $crate::rounding::RoundingMode;
    use $crate::{
      FromFloatError,
      int::{
        DivError, DivMode,
        float::{FloatFormat, Leading, Rounded},
        order, slice,
      },
      layout::Work,
    };

    /// The type of a limb: an unsigned integer of `B` bits.
    type Limb = $limb;

    /// The signed integer of `B` bits, which reads the top limb with its sign.
    type SignedLimb = $signed;

    #[inline]
    pub(crate) const fn is_negative<const N: usize>(value: &[Limb; N]) -> bool {
      // No limbs hold only zero, and have no top limb.
      N > 0 && (value[N - 1] as SignedLimb) < 0
    }

    #[inline]
    pub(crate) const fn is_zero<const N: usize>(value: &[Limb; N]) -> bool {
      $unsigned::is_zero(value)
    }

    #[inline]
    pub(crate) const fn is_positive<const N: usize>(value: &[Limb; N]) -> bool {
      !is_negative(value) && !is_zero(value)
    }

    /// Returns `true` if `value` is one, which no limbs hold.
    #[inline]
    pub(crate) const fn is_one<const N: usize>(value: &[Limb; N]) -> bool {
      $unsigned::is_one(value)
    }

    /// `-1`, `0` or `1` as the sign of `value`.
    pub(crate) const fn signum<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      $unsigned::signum_into(&mut out, value);
      out
    }

    /// Compares `lhs` and `rhs`: the top limbs as `SignedLimb`, then the others as `Limb`, most
    /// significant first.
    pub(crate) const fn cmp<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> Ordering {
      // No limbs hold only zero, and have no top limb.
      if N == 0 {
        return Ordering::Equal;
      }
      let lhs_top = lhs[N - 1] as SignedLimb;
      let rhs_top = rhs[N - 1] as SignedLimb;
      if lhs_top < rhs_top {
        Ordering::Less
      } else if lhs_top > rhs_top {
        Ordering::Greater
      } else {
        $unsigned::cmp_below(lhs, rhs, N - 1)
      }
    }

    #[inline]
    pub(crate) const fn le<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> bool {
      !matches!(cmp(lhs, rhs), Ordering::Greater)
    }

    /// `lhs + rhs`, or `None` if the sum is not representable.
    pub(crate) const fn checked_add<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> Option<[Limb; N]> {
      let (sum, _) = $unsigned::overflowing_add(lhs, rhs);
      // The sum overflows exactly when the operands have the same sign and the wrapped sum
      // the other.
      if is_negative(lhs) == is_negative(rhs) && is_negative(&sum) != is_negative(lhs) {
        None
      } else {
        Some(sum)
      }
    }

    /// `lhs - rhs`, or `None` if the difference is not representable.
    pub(crate) const fn checked_sub<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> Option<[Limb; N]> {
      let (difference, _) = $unsigned::overflowing_sub(lhs, rhs);
      // The difference overflows exactly when the operands have different signs and the wrapped
      // difference has the sign of `rhs`.
      if is_negative(lhs) != is_negative(rhs) && is_negative(&difference) != is_negative(lhs) {
        None
      } else {
        Some(difference)
      }
    }

    /// `-value` modulo `2^(B * N)`: `!value + 1`, which maps `MIN` to itself.
    pub(crate) const fn wrapping_neg<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      let mut negated = [0; N];
      let mut carry = true;
      let mut i = 0;
      while i < N {
        let (limb, overflow) = (!value[i]).overflowing_add(carry as Limb);
        negated[i] = limb;
        carry = overflow;
        i += 1;
      }
      negated
    }

    /// `-value`. Requires `value != MIN`.
    #[inline]
    pub(crate) const fn neg<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      let negated = wrapping_neg(value);
      debug_assert!(
        $unsigned::is_zero(value) || is_negative(value) != is_negative(&negated),
        "negation overflowed"
      );
      negated
    }

    /// `|value|`. Requires `value != MIN`.
    #[inline]
    pub(crate) const fn abs<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      if is_negative(value) {
        neg(value)
      } else {
        *value
      }
    }

    /// `|value|` as an unsigned integer, which also holds `|MIN| = 2^(B * N - 1)`.
    #[inline]
    pub(crate) const fn unsigned_abs<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      let mut out = [0; N];
      $unsigned::magnitude_into(&mut out, value);
      out
    }

    /// The value with the magnitude `magnitude`, negated if `negative`, or `None` if it is not
    /// representable.
    const fn checked_from_magnitude<const N: usize>(
      magnitude: &[Limb; N],
      negative: bool,
    ) -> Option<[Limb; N]> {
      if !negative {
        return if is_negative(magnitude) {
          None
        } else {
          Some(*magnitude)
        };
      }
      // A magnitude from 1 to `2^(B * N - 1)` negates to a value with the sign bit set.
      let negated = wrapping_neg(magnitude);
      if $unsigned::is_zero(magnitude) || is_negative(&negated) {
        Some(negated)
      } else {
        None
      }
    }

    /// The value with the magnitude `magnitude`, negated if `negative`. Requires it to be
    /// representable.
    #[inline]
    const fn from_magnitude<const N: usize>(magnitude: &[Limb; N], negative: bool) -> [Limb; N] {
      debug_assert!(
        checked_from_magnitude(magnitude, negative).is_some(),
        "signed result overflowed"
      );
      if negative {
        wrapping_neg(magnitude)
      } else {
        *magnitude
      }
    }

    /// `10^exp`. Requires `10^exp` to be representable.
    #[inline]
    pub(crate) const fn pow10<const N: usize>(exp: u32) -> [Limb; N] {
      from_magnitude(&$unsigned::pow10(exp), false)
    }

    /// `10^digits - 1`, the largest magnitude with `digits` decimal digits. Requires `10^digits`
    /// to be representable.
    #[inline]
    pub(crate) const fn max_magnitude<const N: usize>(digits: u32) -> [Limb; N] {
      from_magnitude(&$unsigned::max_magnitude(digits), false)
    }

    /// `lhs * rhs`. Requires the product to be representable.
    #[inline]
    pub(crate) const fn mul<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      let magnitude = $unsigned::mul(&unsigned_abs(lhs), &unsigned_abs(rhs));
      from_magnitude(&magnitude, is_negative(lhs) != is_negative(rhs))
    }

    /// `value * 10^exp`. Requires the product to be representable.
    #[inline]
    pub(crate) const fn mul_pow10<const N: usize>(value: &[Limb; N], exp: u32) -> [Limb; N] {
      from_magnitude(
        &$unsigned::mul_pow10(&unsigned_abs(value), exp),
        is_negative(value),
      )
    }

    /// `value * 10^exp`, or `None` if the product is not representable.
    pub(crate) const fn checked_mul_pow10<const N: usize>(
      value: &[Limb; N],
      exp: u32,
    ) -> Option<[Limb; N]> {
      match $unsigned::checked_mul_pow10(&unsigned_abs(value), exp) {
        Some(magnitude) => checked_from_magnitude(&magnitude, is_negative(value)),
        None => None,
      }
    }

    /// Quotient and remainder of `value / 10^exp`, rounding toward zero. As with `/` and `%`, both
    /// have the sign of `value`.
    pub(crate) const fn div_rem_pow10<const N: usize>(
      value: &[Limb; N],
      exp: u32,
    ) -> ([Limb; N], [Limb; N]) {
      let (quotient, remainder) = $unsigned::div_rem_pow10(&unsigned_abs(value), exp);
      // Both magnitudes are at most `|value|`, so each is exact with the sign of `value`.
      let negative = is_negative(value);
      (
        from_magnitude(&quotient, negative),
        from_magnitude(&remainder, negative),
      )
    }

    /// Quotient and remainder of `lhs / rhs`, rounding toward zero. As with `/` and `%`, the
    /// remainder has the sign of `lhs`. Requires `rhs != 0`, and `rhs != -1` if `lhs == MIN`.
    pub(crate) const fn div_rem<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      // The magnitudes are unsigned, which also holds `|MIN|`. The quotient's magnitude is at
      // most `|lhs|`, and the remainder's below `|rhs|`.
      let (quotient, remainder) = $unsigned::div_rem(&unsigned_abs(lhs), &unsigned_abs(rhs));
      (
        from_magnitude(&quotient, is_negative(lhs) != is_negative(rhs)),
        from_magnitude(&remainder, is_negative(lhs)),
      )
    }

    /// Quotient and remainder of `lhs / rhs` rounded toward zero, placing working space according
    /// to `place`. Requires `rhs != 0`, and `rhs != -1` if `lhs == MIN`.
    pub(crate) fn div_rem_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (quotient, remainder) =
        $unsigned::div_rem_at(&unsigned_abs(lhs), &unsigned_abs(rhs), place);
      (
        from_magnitude(&quotient, is_negative(lhs) != is_negative(rhs)),
        from_magnitude(&remainder, is_negative(lhs)),
      )
    }

    /// `value / divisor` rounded to an integer with `mode`, the remainder of the division rounded
    /// toward zero, which has the sign of `value`, and whether `mode` rounded the quotient away
    /// from zero. Requires `divisor > 0`.
    pub(crate) const fn round_div<const N: usize>(
      value: &[Limb; N],
      divisor: &[Limb; N],
      mode: RoundingMode,
    ) -> ([Limb; N], [Limb; N], bool) {
      let (quotient, remainder) = div_rem(value, divisor);
      // The sign of the value, which the quotient loses when it is zero. A positive divisor is its
      // own magnitude.
      let negative = is_negative(value);
      let away = $unsigned::rounds_away(
        &unsigned_abs(&quotient),
        &unsigned_abs(&remainder),
        divisor,
        negative,
        mode,
      );
      // Rounding away needs a nonzero remainder, so the divisor is at least 2 and `|quotient|` at
      // most half of `|value|`: one step further from zero is representable, so the wrapping
      // arithmetic is exact.
      let rounded = if !away {
        quotient
      } else if negative {
        $unsigned::overflowing_sub(&quotient, &$unsigned::one()).0
      } else {
        $unsigned::overflowing_add(&quotient, &$unsigned::one()).0
      };
      (rounded, remainder, away)
    }

    /// Writes the decimal digits of `|value|` to the end of `buf`, without leading zeros (zero is a
    /// single `0`), and returns the index of the first digit. Requires `buf` to hold every digit
    /// of `|value|`, which `DIGITS_PER_LIMB * N` bytes of the lower layer do.
    #[inline]
    pub(crate) const fn write_digits_into<const N: usize>(
      value: &[Limb; N],
      buf: &mut [u8],
    ) -> usize {
      $unsigned::write_digits_into(&unsigned_abs(value), buf)
    }

    /// Appends the ASCII digits in `bytes[start..end]` to `value`, computing `value * 10 + d` for
    /// each digit `d` and skipping every other byte, such as the separators `_` and `.`. Requires
    /// `value` not to be negative and a representable result.
    #[inline]
    pub(crate) const fn push_digits<const N: usize>(
      value: &[Limb; N],
      bytes: &[u8],
      start: usize,
      end: usize,
    ) -> [Limb; N] {
      from_magnitude(&$unsigned::push_digits(value, bytes, start, end), false)
    }

    /// Parses `src`, an optional `+` or `-` and the digits of `radix`, as a value of `bits` bits in
    /// two's complement, with the errors of the native `from_str_radix`: `Empty` for no bytes,
    /// `InvalidDigit` for a lone sign, and those of `parse_magnitude` for the magnitude, which is
    /// at most `2^(bits - 1) - 1`, or `2^(bits - 1)` after `-`, and zero at zero bits. Requires
    /// `2 <= radix <= 36` and `bits <= B * N`.
    #[inline]
    pub(crate) const fn from_str_radix_bits<const N: usize>(
      src: &[u8],
      radix: u32,
      bits: u32,
    ) -> Result<[Limb; N], ParseIntError> {
      let (input, limit) = match $crate::int::input::Input::string(src, radix, bits, true) {
        Ok(parts) => parts,
        Err(e) => return Err(e),
      };
      match $unsigned::parse_magnitude::<N, false>(
        input.bytes, radix, limit.exponent, limit.inclusive, limit.negative,
      ) {
        // A magnitude of at most `2^(bits - 1)` negates in `N` limbs to a value whose bits above
        // the width copy its sign.
        Ok(magnitude) if limit.negative => Ok(wrapping_neg(&magnitude)),
        result => result,
      }
    }

    /// Sign-extends or truncates `value` to `M` limbs.
    pub(crate) const fn resize<const N: usize, const M: usize>(value: &[Limb; N]) -> [Limb; M] {
      let fill = if is_negative(value) { Limb::MAX } else { 0 };
      let mut resized = [fill; M];
      let mut i = 0;
      while i < N && i < M {
        resized[i] = value[i];
        i += 1;
      }
      resized
    }

    /// `value` in `M` limbs, or `None` if it is not representable in `M` limbs.
    pub(crate) const fn checked_resize<const N: usize, const M: usize>(
      value: &[Limb; N],
    ) -> Option<[Limb; M]> {
      let resized = resize::<N, M>(value);
      // Sign-extending back restores every limb exactly when truncation dropped only copies of the
      // sign bit that remains.
      if $unsigned::eq(&resize::<M, N>(&resized), value) {
        Some(resized)
      } else {
        None
      }
    }

    /// `value` with every bit at index `bits - 1` or above set to bit `bits - 1`: the two's
    /// complement integer of `bits` bits in the low bits of `value`, sign-extended to `N` limbs, or
    /// zero for zero bits. Requires `bits <= B * N`.
    pub(crate) const fn sign_extend<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      // Zero bits hold only zero, and have no sign bit to copy.
      if bits == 0 {
        return [0; N];
      }
      let top = ((bits - 1) / Limb::BITS) as usize;
      // Shifting bit `bits - 1` to the top of its limb and back with an arithmetic shift copies it
      // into the bits above.
      let shift = Limb::BITS - 1 - (bits - 1) % Limb::BITS;
      let mut extended = *value;
      extended[top] = (((value[top] << shift) as SignedLimb) >> shift) as Limb;
      let fill = if (extended[top] as SignedLimb) < 0 {
        Limb::MAX
      } else {
        0
      };
      let mut i = top + 1;
      while i < N {
        extended[i] = fill;
        i += 1;
      }
      extended
    }

    /// Returns `true` if `value` is within the range of `bits` bits, from `-2^(bits - 1)` to
    /// `2^(bits - 1) - 1`, or is zero for zero bits. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn fits_bits<const N: usize>(value: &[Limb; N], bits: u32) -> bool {
      // Sign-extending from bit `bits - 1` changes only a value outside the range.
      $unsigned::eq(&sign_extend(value, bits), value)
    }

    /// `2^(bits - 1) - 1`, the largest value of `bits` bits, or zero for zero bits. Requires
    /// `bits <= B * N`.
    #[inline]
    pub(crate) const fn max_of_bits<const N: usize>(bits: u32) -> [Limb; N] {
      if bits == 0 {
        [0; N]
      } else {
        $unsigned::max_of_bits(bits - 1)
      }
    }

    /// `-2^(bits - 1)`, the smallest value of `bits` bits, or zero for zero bits. Requires
    /// `bits <= B * N`.
    pub(crate) const fn min_of_bits<const N: usize>(bits: u32) -> [Limb; N] {
      // Complementing the largest value, which is zero at zero bits, would give -1.
      if bits == 0 {
        return [0; N];
      }
      // Every bit from index `bits - 1` up is set, and every bit below it is clear.
      let mut min = max_of_bits::<N>(bits);
      let mut i = 0;
      while i < N {
        min[i] = !min[i];
        i += 1;
      }
      min
    }

    /// `lhs + rhs` wrapped to `bits` bits, and whether the sum is outside the range of `bits`
    /// bits. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn overflowing_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (raw, _) = $unsigned::overflowing_add(lhs, rhs);
      // The sum overflows `B * N` bits when the operands have the same sign and the wrapped sum
      // the other.
      let overflow = is_negative(lhs) == is_negative(rhs) && is_negative(&raw) != is_negative(lhs);
      let wrapped = sign_extend(&raw, bits);
      (wrapped, overflow || !$unsigned::eq(&wrapped, &raw))
    }

    /// `lhs - rhs` wrapped to `bits` bits, and whether the difference is outside the range of
    /// `bits` bits. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn overflowing_sub_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (raw, _) = $unsigned::overflowing_sub(lhs, rhs);
      // The difference overflows `B * N` bits when the operands have different signs and the
      // wrapped difference has the sign of `rhs`.
      let overflow = is_negative(lhs) != is_negative(rhs) && is_negative(&raw) != is_negative(lhs);
      let wrapped = sign_extend(&raw, bits);
      (wrapped, overflow || !$unsigned::eq(&wrapped, &raw))
    }

    /// Sign-extends the `magnitude` (negated if `negative`) to `B * N` limbs, wraps it to `bits`
    /// bits, and returns whether the value is outside the range of `bits` bits (or `carried` is
    /// set).
    #[inline]
    const fn finish_bits<const N: usize>(
      magnitude: [Limb; N],
      carried: bool,
      negative: bool,
      bits: u32,
    ) -> ([Limb; N], bool) {
      // The wrapped result is the magnitude modulo `2^(B * N)` with the sign, and it overflows
      // `B * N` bits when the magnitude does not fit them with that sign.
      let raw = if negative {
        wrapping_neg(&magnitude)
      } else {
        magnitude
      };
      let overflow = carried || checked_from_magnitude(&magnitude, negative).is_none();
      let wrapped = sign_extend(&raw, bits);
      (wrapped, overflow || !$unsigned::eq(&wrapped, &raw))
    }

    /// `lhs * rhs` wrapped to `bits` bits, and whether the product is outside the range of `bits`
    /// bits. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn overflowing_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let negative = is_negative(lhs) != is_negative(rhs);
      let (magnitude, carried) = $unsigned::overflowing_mul(&unsigned_abs(lhs), &unsigned_abs(rhs));
      finish_bits(magnitude, carried, negative, bits)
    }

    /// `lhs * rhs` wrapped to `bits` bits, and whether the product is outside the range of `bits`
    /// bits, placing working space according to `place`. Requires `bits <= B * N` and both values
    /// within that range.
    pub(crate) fn overflowing_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], bool) {
      let negative = is_negative(lhs) != is_negative(rhs);
      let (magnitude, carried) =
        $unsigned::overflowing_mul_at(&unsigned_abs(lhs), &unsigned_abs(rhs), place);
      finish_bits(magnitude, carried, negative, bits)
    }

    /// `lhs * rhs` wrapped to `bits` bits, and whether the product is outside the range of `bits`
    /// bits, as a step of a fold of products whose steps share `work`: the product of the
    /// magnitudes is the lower layer's `overflowing_mul_in_fold`. Requires `bits <= B * N` and both
    /// values within that range.
    pub(crate) fn overflowing_mul_bits_in_fold<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
      work: &mut $unsigned::ProductWork,
    ) -> ([Limb; N], bool) {
      let negative = is_negative(lhs) != is_negative(rhs);
      let (magnitude, carried) =
        $unsigned::overflowing_mul_in_fold(&unsigned_abs(lhs), &unsigned_abs(rhs), place, work);
      finish_bits(magnitude, carried, negative, bits)
    }

    /// The bits of `value` below the copies of its sign: `m` for a value from `2^(m - 1)` to
    /// `2^m - 1` and for one from `-2^m` to `-2^(m - 1) - 1`, and none for 0 and -1. Requires them
    /// to be fewer than `2^32`, as they are in every value of a width.
    const fn bits_below_sign<const N: usize>(value: &[Limb; N]) -> u32 {
      let fill = if is_negative(value) { Limb::MAX } else { 0 };
      let mut i = N;
      while i > 0 {
        i -= 1;
        let differ = value[i] ^ fill;
        if differ != 0 {
          return i as u32 * Limb::BITS + (Limb::BITS - differ.leading_zeros());
        }
      }
      0
    }

    /// Returns `true` if the bit lengths of `lhs` and `rhs` prove their product to be outside the
    /// range of `bits` bits, as they do for nearly every product that is. With `m` and `n` bits
    /// below their signs, the magnitude of the product is `2^(m + n - 2)` or more, and above it if
    /// one of them is negative: from `m + n = bits + 1` on, a positive product is above
    /// `2^(bits - 1) - 1` and a negative one below `-2^(bits - 1)`. Below `LENGTHS_FROM` limbs,
    /// `false`. Requires both values within the range of `bits` bits, so that 0 and -1 prove
    /// nothing.
    const fn mul_overflows_by_length<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> bool {
      N >= $unsigned::LENGTHS_FROM
        && bits_below_sign(lhs) as u64 + bits_below_sign(rhs) as u64 > bits as u64
    }

    /// `lhs * rhs` if it is within the range of `bits` bits, or `None` otherwise, without a product
    /// where the bit lengths of the operands prove the overflow. Requires `bits <= B * N` and both
    /// values within that range.
    pub(crate) const fn checked_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      if mul_overflows_by_length(lhs, rhs, bits) {
        return None;
      }
      match overflowing_mul_bits(lhs, rhs, bits) {
        (product, false) => Some(product),
        (_, true) => None,
      }
    }

    /// `lhs * rhs` if it is within the range of `bits` bits, or `None` otherwise, placing working
    /// space according to `place`: none where the bit lengths of the operands prove the overflow.
    /// Requires `bits <= B * N` and both values within that range.
    pub(crate) fn checked_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      if mul_overflows_by_length(lhs, rhs, bits) {
        return None;
      }
      match overflowing_mul_bits_at(lhs, rhs, bits, place) {
        (product, false) => Some(product),
        (_, true) => None,
      }
    }

    /// `lhs * rhs` if it is within the range of `bits` bits, or `None` otherwise, as a step of a
    /// fold of products whose steps share `work`, as [`overflowing_mul_bits_in_fold`] computes it:
    /// a step takes no block where the bit lengths of the operands prove its overflow. Requires
    /// `bits <= B * N` and both values within that range.
    pub(crate) fn checked_mul_bits_in_fold<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
      work: &mut $unsigned::ProductWork,
    ) -> Option<[Limb; N]> {
      if mul_overflows_by_length(lhs, rhs, bits) {
        return None;
      }
      match overflowing_mul_bits_in_fold(lhs, rhs, bits, place, work) {
        (product, false) => Some(product),
        (_, true) => None,
      }
    }

    /// `-value` wrapped to `bits` bits, and whether `value` is the smallest value of `bits` bits,
    /// whose negation is outside the range. Requires `bits <= B * N` and `value` within that
    /// range.
    pub(crate) const fn overflowing_neg_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let raw = wrapping_neg(value);
      // Only `MIN` of `B * N` bits, whose sign the negation keeps, negates out of range. Zero
      // keeps its sign as well, and does not overflow.
      let overflow = !$unsigned::is_zero(value) && is_negative(&raw) == is_negative(value);
      let wrapped = sign_extend(&raw, bits);
      (wrapped, overflow || !$unsigned::eq(&wrapped, &raw))
    }

    /// `lhs + rhs + carry` wrapped to `bits` bits, and whether the exact sum is outside the range
    /// of `bits` bits. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn carrying_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: bool,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (sum, overflow) = overflowing_add_bits(lhs, rhs, bits);
      if !carry {
        return (sum, overflow);
      }
      // Zero bits hold neither one nor minus one, so a carry is outside their range, as in the
      // lower layer.
      if bits == 0 {
        return (sum, true);
      }
      // One more is minus one less, and minus one is within the range from one bit.
      let (sum, stepped) = overflowing_sub_bits(&sum, &[Limb::MAX; N], bits);
      // The exact sum is outside the range exactly when one of the two steps is: both are only for
      // a sum of `MIN - 1`, which wraps to `MAX`, and one more is `MIN`.
      (sum, overflow != stepped)
    }

    /// `lhs - rhs - borrow` wrapped to `bits` bits, and whether the exact difference is outside
    /// the range of `bits` bits. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn borrowing_sub_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      borrow: bool,
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (difference, overflow) = overflowing_sub_bits(lhs, rhs, bits);
      if !borrow {
        return (difference, overflow);
      }
      // Zero bits hold neither one nor minus one, so a borrow is outside their range, as in the
      // lower layer.
      if bits == 0 {
        return (difference, true);
      }
      // One less is minus one more, and minus one is within the range from one bit.
      let (difference, stepped) = overflowing_add_bits(&difference, &[Limb::MAX; N], bits);
      // The exact difference is outside the range exactly when one of the two steps is: both are
      // only for a difference of `MAX + 1`, which wraps to `MIN`, and one less is `MAX`.
      (difference, overflow != stepped)
    }

    /// `lhs + rhs` wrapped to `bits` bits, with `rhs` unsigned, and whether the exact sum is
    /// outside the range of `bits` bits. Requires `bits <= B * N`, `lhs` within that range, and
    /// `rhs < 2^bits`.
    pub(crate) const fn add_unsigned_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (raw, carry) = $unsigned::overflowing_add(lhs, rhs);
      let overflow = match (is_negative(lhs), carry) {
        // The limbs of a negative `lhs` read as `2^(B * N)` more than it: without a carry the
        // sum is negative, and no less than `lhs`.
        (true, false) => false,
        // The sum is `2^(B * N)` or more.
        (false, true) => true,
        // The sum is `raw`, read as an unsigned integer.
        _ => is_negative(&raw) || !$unsigned::limbs_fit_bits(&raw, bits, true),
      };
      (sign_extend(&raw, bits), overflow)
    }

    /// `lhs - rhs` wrapped to `bits` bits, with `rhs` unsigned, and whether the exact difference
    /// is outside the range of `bits` bits. Requires `bits <= B * N`, `lhs` within that range, and
    /// `rhs < 2^bits`.
    pub(crate) const fn sub_unsigned_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      let (raw, borrow) = $unsigned::overflowing_sub(lhs, rhs);
      let overflow = match (is_negative(lhs), borrow) {
        // The difference is not negative, and no more than `lhs`.
        (false, false) => false,
        // The limbs of a negative `lhs` read as `2^(B * N)` more than it: with a borrow the
        // difference is below `-2^(B * N)`.
        (true, true) => true,
        // The difference is `2^(B * N)` less than `raw` read as an unsigned integer: `raw` in two's
        // complement where that is negative, and below `-2^(B * N - 1)` otherwise.
        _ => !is_negative(&raw) || !$unsigned::limbs_fit_bits(&raw, bits, true),
      };
      (sign_extend(&raw, bits), overflow)
    }

    /// `-(high * 2^(B * N) + low)` modulo `2^(2 * B * N)`, the two's complement of the pair, the
    /// low `N` limbs first: each limb complemented, and one added through both halves.
    const fn negate_pair<const N: usize>(
      low: &[Limb; N],
      high: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (mut negated_low, mut negated_high) = ([0; N], [0; N]);
      let mut carry = true;
      let mut i = 0;
      while i < N {
        (negated_low[i], carry) = (!low[i]).overflowing_add(carry as Limb);
        i += 1;
      }
      i = 0;
      while i < N {
        (negated_high[i], carry) = (!high[i]).overflowing_add(carry as Limb);
        i += 1;
      }
      (negated_low, negated_high)
    }

    /// `lhs * rhs` in the two's complement of `2 * N` limbs, in two arrays, the low `N` limbs
    /// first. It is within the range of `2 * B * N` bits, so it does not overflow. The lower layer
    /// multiplies the magnitudes, which hold `|MIN|` too, over their significant limbs, so that a
    /// short negative value costs what a short positive one does; the pair is negated when exactly
    /// one operand is negative.
    pub(crate) const fn widening_mul<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = $unsigned::widening_mul(&unsigned_abs(lhs), &unsigned_abs(rhs));
      if is_negative(lhs) != is_negative(rhs) {
        negate_pair(&low, &high)
      } else {
        (low, high)
      }
    }

    /// `lhs * rhs` in the two's complement of `2 * N` limbs, placing working space according to
    /// `place`.
    pub(crate) fn widening_mul_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = $unsigned::widening_mul_at(&unsigned_abs(lhs), &unsigned_abs(rhs), place);
      if is_negative(lhs) != is_negative(rhs) {
        negate_pair(&low, &high)
      } else {
        (low, high)
      }
    }

    /// The `2 * N` limbs `low` and `high` of a value in two's complement, the low ones first, with
    /// `addend` sign-extended to them and added. Requires the sum to be within the range of
    /// `2 * B * N` bits.
    const fn add_to_pair<const N: usize>(
      low: &[Limb; N],
      high: &[Limb; N],
      addend: &[Limb; N],
    ) -> ([Limb; N], [Limb; N]) {
      let (low, carry) = $unsigned::overflowing_add(low, addend);
      // The high limbs of a negative addend are all ones, minus one, which a carry out of the low
      // limbs cancels. One more alone is the array of all ones less, and one less alone is that
      // array more.
      let high = match (carry, is_negative(addend)) {
        (true, false) => $unsigned::overflowing_sub(high, &[Limb::MAX; N]).0,
        (false, true) => $unsigned::overflowing_add(high, &[Limb::MAX; N]).0,
        _ => *high,
      };
      (low, high)
    }

    /// `lhs * rhs + carry` as two values of `bits` bits, the low one first: the sum modulo
    /// `2^bits`, unsigned, and the sum divided by `2^bits`, rounded down, within the range of
    /// `bits` bits. Requires `bits <= B * N` and the three values within that range, so that the
    /// sum is within the range of `2 * bits` bits.
    pub(crate) const fn carrying_mul_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul(lhs, rhs);
      let (low, high) = add_to_pair(&low, &high, carry);
      // The sum has `2 * bits` bits in two's complement, so the bits that the split takes from
      // index `bits` up are the quotient sign-extended.
      $unsigned::split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry + add` as two values of `bits` bits, as [`carrying_mul_bits`] gives
    /// `lhs * rhs + carry`. Requires `bits <= B * N` and the four values within the range of
    /// `bits` bits, so that the sum is within the range of `2 * bits` bits.
    pub(crate) const fn carrying_mul_add_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      add: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul(lhs, rhs);
      let (low, high) = add_to_pair(&low, &high, carry);
      let (low, high) = add_to_pair(&low, &high, add);
      // As in `carrying_mul_bits`, the quotient that the split takes is sign-extended.
      $unsigned::split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry` as two values of `bits` bits, placing working space according to
    /// `place`. Requires `bits <= B * N` and the three values within that range.
    pub(crate) fn carrying_mul_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul_at(lhs, rhs, place);
      let (low, high) = add_to_pair(&low, &high, carry);
      $unsigned::split_bits(&low, &high, bits)
    }

    /// `lhs * rhs + carry + add` as two values of `bits` bits, placing working space according to
    /// `place`. Requires `bits <= B * N` and the four values within that range.
    pub(crate) fn carrying_mul_add_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      carry: &[Limb; N],
      add: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> ([Limb; N], [Limb; N]) {
      let (low, high) = widening_mul_at(lhs, rhs, place);
      let (low, high) = add_to_pair(&low, &high, carry);
      let (low, high) = add_to_pair(&low, &high, add);
      $unsigned::split_bits(&low, &high, bits)
    }

    /// Returns `true` if `value` is -1, which has every bit set. No limbs hold only zero.
    const fn is_minus_one<const N: usize>(value: &[Limb; N]) -> bool {
      N > 0 && $unsigned::eq(value, &[Limb::MAX; N])
    }

    /// The quotient and the remainder of `lhs / rhs` rounded toward zero, the remainder with the
    /// sign of `lhs`, and whether the quotient is outside the range of `bits` bits, as it is only
    /// for `MIN / -1`, whose quotient wraps to `MIN` with the remainder zero; or `None` if `rhs` is
    /// zero. Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn div_rem_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      if $unsigned::is_zero(rhs) {
        return None;
      }
      // `lhs / -1` is `-lhs`. At a partial width `MIN / -1` does not overflow the storage, so the
      // negation at the width detects it; at the full width `div_rem` would not accept it.
      if is_minus_one(rhs) {
        let (quotient, overflow) = overflowing_neg_bits(lhs, bits);
        return Some((quotient, [0; N], overflow));
      }
      let (quotient, remainder) = div_rem(lhs, rhs);
      Some((quotient, remainder, false))
    }

    /// `div_rem_bits` placing working space according to `place`. Requires `bits <= B * N` and
    /// both values within that range.
    pub(crate) fn div_rem_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      if $unsigned::is_zero(rhs) {
        return None;
      }
      if is_minus_one(rhs) {
        let (quotient, overflow) = overflowing_neg_bits(lhs, bits);
        return Some((quotient, [0; N], overflow));
      }
      let (quotient, remainder) = div_rem_at(lhs, rhs, place);
      Some((quotient, remainder, false))
    }

    /// Converts a truncating division `(quotient, remainder, overflow)` to the Euclidean one.
    #[inline]
    const fn finish_div_rem_euclid<const N: usize>(
      rhs: &[Limb; N],
      division: Option<([Limb; N], [Limb; N], bool)>,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      match division {
        // A negative remainder needs `|rhs| >= 2`, so the quotient one step further from zero and
        // the remainder moved by `|rhs|`, between zero and `|rhs|`, are in range, and the wrapping
        // arithmetic is exact.
        Some((quotient, remainder, _)) if is_negative(&remainder) => Some(if is_negative(rhs) {
          (
            $unsigned::overflowing_add(&quotient, &$unsigned::one()).0,
            $unsigned::overflowing_sub(&remainder, rhs).0,
            false,
          )
        } else {
          (
            $unsigned::overflowing_sub(&quotient, &$unsigned::one()).0,
            $unsigned::overflowing_add(&remainder, rhs).0,
            false,
          )
        }),
        division => division,
      }
    }

    /// The Euclidean quotient and remainder of `lhs / rhs`, the remainder never negative, and
    /// whether the quotient is outside the range of `bits` bits, as [`div_rem_bits`] gives them.
    pub(crate) const fn div_rem_euclid_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      finish_div_rem_euclid(rhs, div_rem_bits(lhs, rhs, bits))
    }

    /// `div_rem_euclid_bits` placing working space according to `place`.
    pub(crate) fn div_rem_euclid_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<([Limb; N], [Limb; N], bool)> {
      finish_div_rem_euclid(rhs, div_rem_bits_at(lhs, rhs, bits, place))
    }

    /// Adjusts a truncating division result to the floor quotient.
    #[inline]
    const fn finish_div_floor<const N: usize>(
      rhs: &[Limb; N],
      division: Option<([Limb; N], [Limb; N], bool)>,
    ) -> Option<([Limb; N], bool)> {
      match division {
        // The quotient rounded toward zero is one above the floor when the remainder, of the sign
        // of `lhs`, differs in sign from `rhs`; then `|rhs| >= 2`, and one less is in range.
        Some((quotient, remainder, _))
          if !$unsigned::is_zero(&remainder) && is_negative(&remainder) != is_negative(rhs) =>
        {
          Some(($unsigned::overflowing_sub(&quotient, &$unsigned::one()).0, false))
        }
        Some((quotient, _, overflow)) => Some((quotient, overflow)),
        None => None,
      }
    }

    /// `lhs / rhs` rounded down, and whether it is outside the range of `bits` bits, as it is only
    /// for `MIN / -1`; or `None` if `rhs` is zero. Requires `bits <= B * N` and both values within
    /// that range.
    pub(crate) const fn div_floor_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      finish_div_floor(rhs, div_rem_bits(lhs, rhs, bits))
    }

    /// `div_floor_bits` placing working space according to `place`. Requires `bits <= B * N` and
    /// both values within that range.
    pub(crate) fn div_floor_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<([Limb; N], bool)> {
      finish_div_floor(rhs, div_rem_bits_at(lhs, rhs, bits, place))
    }

    /// Adjusts a truncating division result to the ceiling quotient.
    #[inline]
    const fn finish_div_ceil<const N: usize>(
      rhs: &[Limb; N],
      division: Option<([Limb; N], [Limb; N], bool)>,
    ) -> Option<([Limb; N], bool)> {
      match division {
        // The quotient rounded toward zero is one below the ceiling when the remainder has the
        // sign of `rhs`; then `|rhs| >= 2`, and one more is in range.
        Some((quotient, remainder, _))
          if !$unsigned::is_zero(&remainder) && is_negative(&remainder) == is_negative(rhs) =>
        {
          Some(($unsigned::overflowing_add(&quotient, &$unsigned::one()).0, false))
        }
        Some((quotient, _, overflow)) => Some((quotient, overflow)),
        None => None,
      }
    }

    /// `lhs / rhs` rounded up, and whether it is outside the range of `bits` bits, as it is only
    /// for `MIN / -1`; or `None` if `rhs` is zero. Requires `bits <= B * N` and both values within
    /// that range.
    pub(crate) const fn div_ceil_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      finish_div_ceil(rhs, div_rem_bits(lhs, rhs, bits))
    }

    /// `div_ceil_bits` placing working space according to `place`. Requires `bits <= B * N` and
    /// both values within that range.
    pub(crate) fn div_ceil_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<([Limb; N], bool)> {
      finish_div_ceil(rhs, div_rem_bits_at(lhs, rhs, bits, place))
    }

    /// Completes signed `next_multiple_of_bits` from the truncating `remainder` of `lhs / rhs`.
    #[inline]
    const fn finish_next_multiple_of<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      remainder: &[Limb; N],
      bits: u32,
    ) -> ([Limb; N], bool) {
      // The remainder of the division rounded toward negative infinity, which has the sign of
      // `rhs`: a remainder of the other sign plus `rhs`, which then differ in sign.
      let differs = !$unsigned::is_zero(remainder) && is_negative(remainder) != is_negative(rhs);
      let rounded = if differs {
        $unsigned::overflowing_add(remainder, rhs).0
      } else {
        *remainder
      };
      if $unsigned::is_zero(&rounded) {
        return (*lhs, false);
      }
      // `rounded` has the sign of `rhs` and a smaller magnitude, so `rhs - rounded` is exact and
      // within the range of `bits` bits.
      overflowing_add_bits(lhs, &$unsigned::overflowing_sub(rhs, &rounded).0, bits)
    }

    /// For a positive `rhs` the smallest multiple of `rhs` at least `lhs`, and for a negative `rhs`
    /// the largest at most `lhs`, wrapped to `bits` bits, and whether it is outside the range of
    /// `bits` bits; or `None` if `rhs` is zero. Requires `bits <= B * N` and both values within
    /// that range.
    pub(crate) const fn next_multiple_of_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<([Limb; N], bool)> {
      if $unsigned::is_zero(rhs) {
        return None;
      }
      // Every value is a multiple of -1, and `MIN / -1` would overflow the division below.
      if is_minus_one(rhs) {
        return Some((*lhs, false));
      }
      let remainder = div_rem(lhs, rhs).1;
      Some(finish_next_multiple_of(lhs, rhs, &remainder, bits))
    }

    /// `next_multiple_of_bits` placing working space according to `place`. Requires `bits <= B * N`
    /// and both values within that range.
    pub(crate) fn next_multiple_of_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<([Limb; N], bool)> {
      if $unsigned::is_zero(rhs) {
        return None;
      }
      if is_minus_one(rhs) {
        return Some((*lhs, false));
      }
      let remainder = div_rem_at(lhs, rhs, place).1;
      Some(finish_next_multiple_of(lhs, rhs, &remainder, bits))
    }

    /// `lhs / rhs` if `rhs` divides `lhs` and the quotient is within the range of `bits` bits, or
    /// `None` if `rhs` is zero, the division leaves a remainder, or `lhs` is `MIN` and `rhs` is -1.
    /// Requires `bits <= B * N` and both values within that range.
    pub(crate) const fn checked_div_exact_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      match div_rem_bits(lhs, rhs, bits) {
        Some((quotient, remainder, false)) if $unsigned::is_zero(&remainder) => Some(quotient),
        _ => None,
      }
    }

    /// `checked_div_exact_bits` placing working space according to `place`. Requires
    /// `bits <= B * N` and both values within that range.
    pub(crate) fn checked_div_exact_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      match div_rem_bits_at(lhs, rhs, bits, place) {
        Some((quotient, remainder, false)) if $unsigned::is_zero(&remainder) => Some(quotient),
        _ => None,
      }
    }

    /// The quotient of `lhs / rhs` when `rhs` divides `lhs` and the quotient is within the range of
    /// `bits` bits: the lower layer's quotient of the magnitudes, with the sign of the quotient.
    /// For any other pair, a value within that range: `MIN / -1` gives `MIN`. Requires
    /// `bits <= B * N` and both values within that range.
    pub(crate) const fn exact_quotient_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      let magnitude = $unsigned::exact_quotient(&unsigned_abs(lhs), &unsigned_abs(rhs));
      // The quotient is negative when exactly one operand is. `MIN / -1` keeps the magnitude
      // `2^(bits - 1)` with a positive sign, which the extension to the width wraps to `MIN`.
      let quotient = if is_negative(lhs) != is_negative(rhs) {
        wrapping_neg(&magnitude)
      } else {
        magnitude
      };
      sign_extend(&quotient, bits)
    }

    /// `value >> 1`, an arithmetic shift: the sign bit stays.
    const fn sar1<const N: usize>(value: &[Limb; N]) -> [Limb; N] {
      let mut shifted = $unsigned::shr(value, 1);
      if N > 0 {
        shifted[N - 1] |= value[N - 1] & (1 << (Limb::BITS - 1));
      }
      shifted
    }

    /// `(lhs + rhs) / 2` rounded toward zero, which cannot overflow.
    pub(crate) const fn midpoint<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      // `lhs + rhs = 2 * (lhs & rhs) + (lhs ^ rhs)`, so this is the floor of the half sum. On
      // values sign-extended from a width, every step stays sign-extended.
      let odd = $unsigned::xor(lhs, rhs);
      let floor = $unsigned::overflowing_add(&$unsigned::and(lhs, rhs), &sar1(&odd)).0;
      // The floor of an odd negative sum is one below the quotient rounded toward zero.
      if is_negative(&floor) && odd[0] & 1 == 1 {
        $unsigned::overflowing_add(&floor, &$unsigned::one()).0
      } else {
        floor
      }
    }

    /// `|lhs - rhs|` as an unsigned integer, which holds it: the difference of two values within
    /// the range of `bits` bits is below `2^bits`.
    pub(crate) const fn abs_diff<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      if matches!(cmp(lhs, rhs), Ordering::Less) {
        $unsigned::overflowing_sub(rhs, lhs).0
      } else {
        $unsigned::overflowing_sub(lhs, rhs).0
      }
    }

    /// Greatest common divisor of `|lhs|` and `|rhs|` as an unsigned integer, which also holds
    /// `|MIN|`: `0` when both are zero.
    pub(crate) const fn gcd<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      $unsigned::gcd(&unsigned_abs(lhs), &unsigned_abs(rhs))
    }

    /// Greatest common divisor of `|lhs|` and `|rhs|` as an unsigned integer, placing working space
    /// according to `place`.
    pub(crate) fn gcd_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> [Limb; N] {
      $unsigned::gcd_at(&unsigned_abs(lhs), &unsigned_abs(rhs), place)
    }

    /// Least common multiple of `|lhs|` and `|rhs|` as an unsigned integer if it is below
    /// `2^bits`, or `None` if it is `2^bits` or more: `Some(0)` when either operand is zero.
    /// Requires `bits <= B * N` and both values within the range of `bits` bits.
    pub(crate) const fn checked_lcm_bits<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
    ) -> Option<[Limb; N]> {
      $unsigned::checked_lcm_bits(&unsigned_abs(lhs), &unsigned_abs(rhs), bits)
    }

    /// Least common multiple of `|lhs|` and `|rhs|` as an unsigned integer checked against `bits`
    /// bits, placing working space according to `place`. Requires `bits <= B * N` and both values
    /// within the range of `bits` bits.
    pub(crate) fn checked_lcm_bits_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      $unsigned::checked_lcm_bits_at(&unsigned_abs(lhs), &unsigned_abs(rhs), bits, place)
    }

    /// Extended greatest common divisor `(gcd, x, y)` of `lhs` and `rhs`: `gcd` as an unsigned
    /// integer, and `x` and `y` in two's complement over `N` limbs satisfying
    /// `gcd = lhs * x + rhs * y` (and `(0, 0, 0)` when both operands are zero).
    pub(crate) const fn extended_gcd<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
    ) -> ([Limb; N], [Limb; N], [Limb; N]) {
      let (gcd, mut x, mut y) = $unsigned::extended_gcd(&unsigned_abs(lhs), &unsigned_abs(rhs));
      if is_negative(lhs) {
        x = wrapping_neg(&x);
      }
      if is_negative(rhs) {
        y = wrapping_neg(&y);
      }
      (gcd, x, y)
    }

    /// Extended greatest common divisor `(gcd, x, y)` of `lhs` and `rhs`, placing working space
    /// according to `place`.
    pub(crate) fn extended_gcd_at<const N: usize>(
      lhs: &[Limb; N],
      rhs: &[Limb; N],
      place: Work,
    ) -> ([Limb; N], [Limb; N], [Limb; N]) {
      let (gcd, mut x, mut y) =
        $unsigned::extended_gcd_at(&unsigned_abs(lhs), &unsigned_abs(rhs), place);
      if is_negative(lhs) {
        x = wrapping_neg(&x);
      }
      if is_negative(rhs) {
        y = wrapping_neg(&y);
      }
      (gcd, x, y)
    }

    /// The magnitude of `value`, read without a copy.
    pub(crate) const fn mag_slice<const N: usize>(value: &[Limb; N]) -> $unsigned::MagSlice<'_, true> {
      if !is_negative(value) {
        return $unsigned::MagSlice::plain($unsigned::trim(value));
      }
      let mut first_nz = 0;
      while first_nz < N && value[first_nz] == 0 {
        first_nz += 1;
      }
      let mut len = first_nz + 1;
      let mut i = N;
      while i > first_nz + 1 {
        if value[i - 1] != Limb::MAX {
          len = i;
          break;
        }
        i -= 1;
      }
      $unsigned::MagSlice {
        limbs: value.split_at(len).0,
        neg: true,
        first_nz,
      }
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// `lhs + rhs` modulo `|modulus|`, in `0..|modulus|`, or `None` if `modulus` is zero.
      const fn add_mod;

      /// `lhs + rhs` modulo `|modulus|`, placing working space according to `place`.
      fn add_mod_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if $unsigned::add_mod_need(lhs, rhs, modulus, $unsigned::THRESHOLDS) == 0 {
          return Some($unsigned::add_sub_mod_short::<N, true, false>(lhs, rhs, modulus));
        }
      }
      body(
        lhs: $unsigned::MagSlice<'_, true>,
        rhs: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
      ) -> [Limb; N] {
        |work, t| $unsigned::add_sub_mod_in::<N, true, false>(lhs, rhs, modulus, work, t)
      }
      need: |t| $unsigned::add_mod_need(lhs, rhs, modulus, t),
      bound: $unsigned::add_mod_bound,
      arrays: $unsigned::add_mod_arrays => 4, 5;
      single: $unsigned::add_sub_mod_single_arrays::<N, true, false>(lhs, rhs, modulus),
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// `lhs - rhs` modulo `|modulus|`, in `0..|modulus|`, or `None` if `modulus` is zero.
      const fn sub_mod;

      /// `lhs - rhs` modulo `|modulus|`, placing working space according to `place`.
      fn sub_mod_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if $unsigned::add_mod_need(lhs, rhs, modulus, $unsigned::THRESHOLDS) == 0 {
          return Some($unsigned::add_sub_mod_short::<N, true, true>(lhs, rhs, modulus));
        }
      }
      body(
        lhs: $unsigned::MagSlice<'_, true>,
        rhs: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
      ) -> [Limb; N] {
        |work, t| $unsigned::add_sub_mod_in::<N, true, true>(lhs, rhs, modulus, work, t)
      }
      need: |t| $unsigned::add_mod_need(lhs, rhs, modulus, t),
      bound: $unsigned::add_mod_bound,
      arrays: $unsigned::add_mod_arrays => 4, 5;
      single: $unsigned::add_sub_mod_single_arrays::<N, true, true>(lhs, rhs, modulus),
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// `-value` modulo `|modulus|`, in `0..|modulus|`, or `None` if `modulus` is zero.
      const fn neg_mod;

      /// `-value` modulo `|modulus|`, placing working space according to `place`.
      fn neg_mod_at;

      entry<const N: usize>(value: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        let value = mag_slice(value);
        if !$unsigned::rem_takes_work(value, modulus) {
          let t = $unsigned::THRESHOLDS;
          return Some($unsigned::neg_mod_in(value, modulus, &mut [], t));
        }
      }
      body(
        value: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
      ) -> [Limb; N] {
        |work, t| $unsigned::neg_mod_in(value, modulus, work, t)
      }
      need: |t| $unsigned::residue_need(value, modulus, t),
      bound: $unsigned::neg_mod_bound,
      arrays: $unsigned::neg_mod_arrays => 3, 4;
      single: $unsigned::neg_mod_single_arrays(value, modulus),
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// `lhs * rhs` modulo `|modulus|`, in `0..|modulus|`, or `None` if `modulus` is zero.
      const fn mul_mod;

      /// `lhs * rhs` modulo `|modulus|`, placing working space according to `place`.
      fn mul_mod_at;

      entry<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        if modulus.is_one() {
          return Some([0; N]);
        }
        let (lhs, rhs) = (mag_slice(lhs), mag_slice(rhs));
        if lhs.is_zero() || rhs.is_zero() {
          return Some([0; N]);
        }
        if modulus.len() == 1 {
          return Some($unsigned::mul_mod_one_limb(lhs, rhs, modulus.limb(0)));
        }
      }
      body(
        lhs: $unsigned::MagSlice<'_, true>,
        rhs: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
      ) -> [Limb; N] {
        |work, t| $unsigned::mul_mod_in(lhs, rhs, modulus, work, t)
      }
      need: |t| $unsigned::mul_mod_need(lhs.len(), rhs.len(), modulus.len(), t),
      bound: $unsigned::mul_mod_bound,
      arrays: $unsigned::mul_mod_arrays => 2, 4, 5, 7;
      single: $unsigned::mul_mod_single_arrays(lhs, rhs, modulus),
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// Multiplicative inverse of `value` modulo `|modulus|`, in `0..|modulus|`: `None` if
      /// `modulus` is zero, `Some(None)` if `gcd(value, |modulus|) != 1`, and
      /// `Some(Some(inverse))` otherwise (`Some(0)` at `|modulus| == 1`).
      const fn inv_mod;

      /// Multiplicative inverse of `value` modulo `|modulus|`, placing working space according to
      /// `place`.
      fn inv_mod_at;

      entry<const N: usize>(value: &[Limb; N], modulus: &[Limb; N]) {
        let modulus = mag_slice(modulus);
        if modulus.is_zero() {
          return None;
        }
        if modulus.is_one() {
          return Some(Some([0; N]));
        }
        let value = mag_slice(value);
        if value.is_zero() {
          return Some(None);
        }
        if value.fits_u128() && modulus.fits_u128() {
          let (v, m) = (value.to_u128(), modulus.to_u128());
          return Some($unsigned::inv_mod_u128(v, value.is_negative(), m));
        }
        if value.is_even() && modulus.is_even() {
          return Some(None);
        }
      }
      body(
        value: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
      ) -> Option<[Limb; N]> {
        |work, t| $unsigned::inv_mod_in(value, modulus, work, t)
      }
      need: |t| $unsigned::inv_mod_need(value.len(), modulus.len(), t),
      bound: $unsigned::inv_mod_bound,
      arrays: $unsigned::inv_mod_arrays => 6, 7, 10;
      single: $unsigned::inv_mod_single_arrays(value, modulus),
    }

    /// `|modulus| - 1` (`|modulus| >= 2`) in `N` limbs, without working space.
    const fn mag_minus_one<const N: usize>(modulus: $unsigned::MagSlice<'_, true>) -> [Limb; N] {
      let mut out = [0; N];
      let out_mn = out.split_at_mut(modulus.len()).0;
      out_mn[0] = 1;
      $unsigned::rsub_mag_assign(out_mn, modulus);
      out
    }

    /// Whether `base^exp` is the negation of the power that its magnitudes give: the inverse that a
    /// negative `exp` raises has the sign of `base` already.
    const fn negates_power(
      base: $unsigned::MagSlice<'_, true>,
      exp: $unsigned::MagSlice<'_, true>,
    ) -> bool {
      base.is_negative() && !exp.is_negative() && !exp.is_even()
    }

    /// At least the limbs of working space that `pow_mod_in` touches for `exp`, not zero, and
    /// `|modulus| >= 2` with `t_bits` trailing zeros: the larger of what the inverse that a
    /// negative `exp` raises takes and what `power_into` does. It saturates.
    const fn pow_mod_need(
      base: $unsigned::MagSlice<'_, true>,
      exp: $unsigned::MagSlice<'_, true>,
      modulus: $unsigned::MagSlice<'_, true>,
      table: (u32, usize),
      t: $unsigned::Thresholds,
    ) -> usize {
      let power = $unsigned::pow_mod_need(base, exp, modulus, table, t);
      if !exp.is_negative() || (base.fits_u128() && modulus.fits_u128()) {
        return power;
      }
      $unsigned::larger($unsigned::inv_mod_need(base.len(), modulus.len(), t), power)
    }

    /// `base^exp` modulo `|modulus|` (`exp` not zero and `|modulus| >= 2`), or `None` when `exp` is
    /// negative and `gcd(base, |modulus|) != 1`: the power of the magnitude of `base`, by
    /// `power_into`, negated for a negative `base` and an odd `exp`, or that of the inverse of
    /// `base` for a negative `exp`, which takes the half-GCD steps where `LONG`.
    const fn pow_mod_body<const N: usize, const LONG: bool>(
      base: $unsigned::MagSlice<'_, true>,
      exp: $unsigned::MagSlice<'_, true>,
      modulus: $unsigned::MagSlice<'_, true>,
      table: (u32, usize),
      work: &mut [Limb],
      t: $unsigned::Thresholds,
    ) -> Option<[Limb; N]> {
      debug_assert!(
        work.len() >= pow_mod_need(base, exp, modulus, table, t),
        "the working space is short"
      );
      let mut out = [0; N];
      if exp.is_negative() {
        let inverse = if base.fits_u128() && modulus.fits_u128() {
          let (b, m) = (base.to_u128(), modulus.to_u128());
          $unsigned::inv_mod_u128(b, base.is_negative(), m)
        } else {
          $unsigned::inv_mod_body::<N, true, LONG>(base, modulus, work, t)
        };
        out = match inverse {
          Some(inverse) => inverse,
          None => return None,
        };
        // One is its own power.
        if is_one(&out) {
          return Some(out);
        }
      }
      let out_mn = out.split_at_mut(modulus.len()).0;
      $unsigned::power_into(out_mn, base, exp, modulus, table, work, t);
      if negates_power(base, exp) {
        $unsigned::negate_residue(out_mn, modulus);
      }
      Some(out)
    }

    /// `pow_mod_body` with the half-GCD steps where the storage holds values of
    /// `THRESHOLDS.gcdext_long` limbs, as `inv_mod_in` of the lower layer takes them.
    const fn pow_mod_in<const N: usize>(
      base: $unsigned::MagSlice<'_, true>,
      exp: $unsigned::MagSlice<'_, true>,
      modulus: $unsigned::MagSlice<'_, true>,
      table: (u32, usize),
      work: &mut [Limb],
      t: $unsigned::Thresholds,
    ) -> Option<[Limb; N]> {
      if const { N >= $unsigned::THRESHOLDS.gcdext_long } {
        pow_mod_body::<N, true>(base, exp, modulus, table, work, t)
      } else {
        pow_mod_body::<N, false>(base, exp, modulus, table, work, t)
      }
    }

    /// `base^exp` modulo `|modulus|`, as `pow_mod_in` takes them: the residue of the magnitude of
    /// `base`, or the inverse of `base` for a negative `exp`, to the power `|exp|` as
    /// `pow_mod_single_arrays` of the lower layer gives it, without a table of powers.
    #[inline(never)]
    const fn pow_mod_single_arrays<const N: usize>(
      base: $unsigned::MagSlice<'_, true>,
      exp: $unsigned::MagSlice<'_, true>,
      modulus: $unsigned::MagSlice<'_, true>,
    ) -> Option<[Limb; N]> {
      let residue: [Limb; N] = if exp.is_negative() {
        match $unsigned::inv_mod_single_arrays(base, modulus) {
          Some(inverse) => inverse,
          None => return None,
        }
      } else {
        $unsigned::residue_single_arrays(base, modulus)
      };
      let mut magnitude: [Limb; N] = [0; N];
      modulus.write_into(&mut magnitude);
      let mut power: [Limb; N] = $unsigned::pow_mod_single_arrays(
        $unsigned::mag_slice(&residue),
        exp,
        $unsigned::mag_slice(&magnitude),
      );
      if negates_power(base, exp) {
        $unsigned::negate_residue(power.split_at_mut(modulus.len()).0, modulus);
      }
      Some(power)
    }

    $crate::int::limb_layer::work_shells! {
      in $unsigned;

      /// `base^exp` modulo `|modulus|`, in `0..|modulus|`: `None` if `modulus` is zero,
      /// `Some(None)` if `exp` is negative and `gcd(base, |modulus|) != 1`, and
      /// `Some(Some(power))` otherwise (`Some(0)` at `|modulus| == 1`, `Some(1)` at `exp == 0`
      /// when `|modulus| > 1`).
      const fn pow_mod;

      /// `base^exp` modulo `|modulus|`, placing working space according to `place` (with the heap
      /// window table capped at `16 * TABLE_BUDGET` bytes).
      fn pow_mod_at;

      entry<const N: usize>(base: &[Limb; N], exp: &[Limb; N], modulus: &[Limb; N]) {
        let t_bits = match lowest_one(modulus) {
          Some(t_bits) => t_bits,
          None => return None,
        };
        let modulus = mag_slice(modulus);
        if modulus.is_one() {
          return Some(Some([0; N]));
        }
        let exp = mag_slice(exp);
        if exp.is_zero() {
          return Some(Some($unsigned::one()));
        }
        let base = mag_slice(base);
        if base.is_zero() {
          return if exp.is_negative() {
            Some(None)
          } else {
            Some(Some([0; N]))
          };
        }
        if base.is_one() {
          return if !base.is_negative() || exp.is_even() {
            Some(Some($unsigned::one()))
          } else {
            Some(Some(mag_minus_one(modulus)))
          };
        }
        if exp.is_one() {
          if !exp.is_negative() && !$unsigned::rem_takes_work(base, modulus) {
            let mut out = [0; N];
            let out_mn = out.split_at_mut(modulus.len()).0;
            let t = $unsigned::THRESHOLDS;
            $unsigned::residue_into(out_mn, base, modulus, &mut [], t);
            if base.is_negative() {
              $unsigned::negate_residue(out_mn, modulus);
            }
            return Some(Some(out));
          }
          if exp.is_negative() && base.fits_u128() && modulus.fits_u128() {
            let (b, m) = (base.to_u128(), modulus.to_u128());
            return Some($unsigned::inv_mod_u128(b, base.is_negative(), m));
          }
        }
        // The power of an inverse, which an even base has only for an odd modulus.
        if exp.is_negative() && base.is_even() && modulus.is_even() {
          return Some(None);
        }
        // The capacity of the window table: that of the stack's arrays.
        let cap = const { $unsigned::table_arrays(N).saturating_mul(N) };
      }
      body(
        base: $unsigned::MagSlice<'_, true>,
        exp: $unsigned::MagSlice<'_, true>,
        modulus: $unsigned::MagSlice<'_, true>,
        t_bits: u32,
        cap: usize,
      ) -> Option<[Limb; N]> {
        |work, t| pow_mod_in(base, exp, modulus, (t_bits, cap), work, t)
      }
      need: |t| pow_mod_need(base, exp, modulus, (t_bits, cap), t),
      bound: $unsigned::pow_mod_bound,
      arrays: $unsigned::pow_mod_arrays => 11, 12, 14, 18, 26, 42, 74;
      single: pow_mod_single_arrays(base, exp, modulus),
      table: cap,
      heap: { let cap = const { $unsigned::heap_table_limbs($crate::TABLE_BUDGET) }; },
    }

    /// `base^exp` wrapped to `bits` bits, and whether it is outside the range of `bits` bits.
    /// Requires `bits <= B * N` and `base` within that range.
    pub(crate) const fn overflowing_pow_bits<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      // No limbs hold zero bits, where `base^0 = 1` overflows.
      if N == 0 {
        return ([0; N], exp == 0);
      }
      // The full width holds one, so a base of magnitude one never overflows on its own square,
      // and the width decides at the end, as for the native integers: one bit, which holds no one,
      // overflows on `(-1)^0` and `(-1)^2` but not on `(-1)^3`.
      let negative = is_negative(base) && exp % 2 == 1;
      let (magnitude, carried) = $unsigned::overflowing_pow(&unsigned_abs(base), exp);
      finish_bits(magnitude, carried, negative, bits)
    }

    /// `base^exp` wrapped to `bits` bits, and whether it is outside the range of `bits` bits,
    /// placing working space according to `place`. Requires `bits <= B * N` and `base` within that
    /// range.
    pub(crate) fn overflowing_pow_bits_at<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
      place: Work,
    ) -> ([Limb; N], bool) {
      if N == 0 {
        return ([0; N], exp == 0);
      }
      let negative = is_negative(base) && exp % 2 == 1;
      let (magnitude, carried) = $unsigned::overflowing_pow_at(&unsigned_abs(base), exp, place);
      finish_bits(magnitude, carried, negative, bits)
    }

    /// `base^exp` if it is within the range of `bits` bits, or `None` otherwise, without a product
    /// where the bit length of the base's magnitude proves the overflow: a magnitude of `2^bits` is
    /// outside the range on either side. Requires `bits <= B * N` and `base` within that range.
    pub(crate) const fn checked_pow_bits<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      // No limbs hold zero bits, where `base^0 = 1` overflows.
      if N == 0 {
        return if exp == 0 { None } else { Some([0; N]) };
      }
      let base_magnitude = unsigned_abs(base);
      if $unsigned::pow_overflows_by_length(&base_magnitude, exp, bits) {
        return None;
      }
      let negative = is_negative(base) && exp % 2 == 1;
      let (magnitude, carried) = $unsigned::overflowing_pow(&base_magnitude, exp);
      match finish_bits(magnitude, carried, negative, bits) {
        (power, false) => Some(power),
        (_, true) => None,
      }
    }

    /// `base^exp` if it is within the range of `bits` bits, or `None` otherwise, placing working
    /// space according to `place`: none where the bit length of the base's magnitude proves the
    /// overflow. Requires `bits <= B * N` and `base` within that range.
    pub(crate) fn checked_pow_bits_at<const N: usize>(
      base: &[Limb; N],
      exp: u32,
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      if N == 0 {
        return if exp == 0 { None } else { Some([0; N]) };
      }
      let base_magnitude = unsigned_abs(base);
      if $unsigned::pow_overflows_by_length(&base_magnitude, exp, bits) {
        return None;
      }
      let negative = is_negative(base) && exp % 2 == 1;
      let (magnitude, carried) = $unsigned::overflowing_pow_at(&base_magnitude, exp, place);
      match finish_bits(magnitude, carried, negative, bits) {
        (power, false) => Some(power),
        (_, true) => None,
      }
    }

    /// The square root of `value`, rounded down, or `None` if `value` is negative.
    #[inline]
    pub(crate) const fn checked_isqrt<const N: usize>(value: &[Limb; N]) -> Option<[Limb; N]> {
      if is_negative(value) {
        None
      } else {
        Some($unsigned::isqrt(value))
      }
    }

    #[inline]
    pub(crate) fn checked_isqrt_at<const N: usize>(
      value: &[Limb; N],
      place: Work,
    ) -> Option<[Limb; N]> {
      if is_negative(value) {
        None
      } else {
        $unsigned::checked_isqrt_at(value, place)
      }
    }

    #[inline]
    const fn negative_word_root<const N: usize>(word: Limb, n: u32) -> [Limb; N] {
      let mut out = [Limb::MAX; N];
      out[0] = $crate::int::$limb::nth_root(word, n).wrapping_neg();
      out
    }

    #[inline(never)]
    const fn negative_root_many<const N: usize>(
      mag: $unsigned::MagSlice<'_, true>,
      n: u32,
    ) -> [Limb; N] {
      let mut out = [0; N];
      $unsigned::root_into::<N, false>(&mut out, mag, n);
      out
    }

    #[inline(never)]
    fn negative_root_many_at<const N: usize>(
      mag: $unsigned::MagSlice<'_, true>,
      n: u32,
      place: Work,
    ) -> [Limb; N] {
      let mut out = [0; N];
      $unsigned::root_into_at::<N, false>(&mut out, mag, n, place);
      out
    }

    /// The `n`th root of `value`, rounded toward zero, or `None` if `n` is zero or `value` is
    /// negative and `n` even.
    #[inline]
    pub(crate) const fn checked_nth_root<const N: usize>(
      value: &[Limb; N],
      n: u32,
    ) -> Option<[Limb; N]> {
      if !is_negative(value) {
        return $unsigned::checked_nth_root(value, n);
      }
      if n.is_multiple_of(2) {
        return None;
      }
      if n == 1 {
        return Some(*value);
      }
      let mag = mag_slice(value);
      if mag.len() == 1 {
        return Some(negative_word_root(mag.limb(0), n));
      }
      Some(negative_root_many(mag, n))
    }

    #[inline]
    pub(crate) fn checked_nth_root_at<const N: usize>(
      value: &[Limb; N],
      n: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      if !is_negative(value) {
        return $unsigned::checked_nth_root_at(value, n, place);
      }
      if n.is_multiple_of(2) {
        return None;
      }
      if n == 1 {
        return Some(*value);
      }
      let mag = mag_slice(value);
      if mag.len() == 1 {
        return Some(negative_word_root(mag.limb(0), n));
      }
      Some(negative_root_many_at(mag, n, place))
    }

    /// The logarithm of `value` to the base `base`, rounded down, or `None` if `value` is not
    /// positive or `base` is below 2.
    pub(crate) const fn checked_ilog<const N: usize>(
      value: &[Limb; N],
      base: &[Limb; N],
    ) -> Option<u32> {
      if is_negative(value) || is_negative(base) {
        None
      } else {
        $unsigned::checked_ilog(value, base)
      }
    }

    pub(crate) fn checked_ilog_at<const N: usize>(
      value: &[Limb; N],
      base: &[Limb; N],
      place: Work,
    ) -> Option<u32> {
      if is_negative(value) || is_negative(base) {
        None
      } else {
        $unsigned::checked_ilog_at(value, base, place)
      }
    }

    /// The base-2 logarithm of `value` rounded down, or `None` if `value` is not positive.
    pub(crate) const fn checked_ilog2<const N: usize>(value: &[Limb; N]) -> Option<u32> {
      if is_negative(value) {
        None
      } else {
        $unsigned::checked_ilog2(value)
      }
    }

    /// The base-10 logarithm of `value` rounded down, or `None` if `value` is not positive.
    pub(crate) const fn checked_ilog10<const N: usize>(value: &[Limb; N]) -> Option<u32> {
      if is_negative(value) {
        None
      } else {
        $unsigned::checked_ilog10(value)
      }
    }

    pub(crate) fn checked_ilog10_at<const N: usize>(value: &[Limb; N], place: Work) -> Option<u32> {
      if is_negative(value) {
        None
      } else {
        $unsigned::checked_ilog10_at(value, place)
      }
    }

    /// The unsigned integer `value` in `M` limbs of two's complement, or `None` if it is not
    /// representable.
    pub(crate) const fn checked_from_unsigned<const N: usize, const M: usize>(
      value: &[Limb; N],
    ) -> Option<[Limb; M]> {
      match $unsigned::checked_resize::<N, M>(value) {
        Some(resized) if !is_negative(&resized) => Some(resized),
        _ => None,
      }
    }

    /// `value` as an unsigned integer of `M` limbs, or `None` if it is negative or does not fit.
    pub(crate) const fn checked_to_unsigned<const N: usize, const M: usize>(
      value: &[Limb; N],
    ) -> Option<[Limb; M]> {
      if is_negative(value) {
        None
      } else {
        $unsigned::checked_resize(value)
      }
    }

    /// `lhs & rhs`, limb by limb, as the lower layer computes it: the copies of the signs combine
    /// as the signs do.
    #[inline]
    pub(crate) const fn and<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      $unsigned::and(lhs, rhs)
    }

    /// `lhs | rhs`, as [`and`] computes it.
    #[inline]
    pub(crate) const fn or<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      $unsigned::or(lhs, rhs)
    }

    /// `lhs ^ rhs`, as [`and`] computes it.
    #[inline]
    pub(crate) const fn xor<const N: usize>(lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
      $unsigned::xor(lhs, rhs)
    }

    /// `!value`: every bit flipped, which keeps the copies of the sign, or zero for zero bits.
    /// Requires `bits <= B * N` and `value` within the range of `bits` bits.
    pub(crate) const fn not_bits<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      // Zero bits hold only zero, whose flipped limbs would read as -1.
      if bits == 0 {
        return [0; N];
      }
      $unsigned::xor(value, &[Limb::MAX; N])
    }

    /// `value >> shift`, an arithmetic shift: the bits shifted in copy the sign, and a shift of
    /// `B * N` bits or more leaves the sign alone, 0 or -1.
    pub(crate) const fn sar<const N: usize>(value: &[Limb; N], shift: u32) -> [Limb; N] {
      let fill = if is_negative(value) { Limb::MAX } else { 0 };
      let whole = shift / Limb::BITS;
      // The offset is compared before it is narrowed to `usize`, which can have fewer bits than
      // `u32`.
      if whole as u64 >= N as u64 {
        return [fill; N];
      }
      let limbs = whole as usize;
      let bits = shift % Limb::BITS;
      let mut shifted = [fill; N];
      let mut i = 0;
      while i + limbs < N {
        let source = i + limbs;
        // The limb above the top one reads as a copy of the sign.
        let next = if source + 1 < N { value[source + 1] } else { fill };
        // The shift by `B - bits` would overflow at zero bits, which take nothing from `next`.
        shifted[i] = if bits == 0 {
          value[source]
        } else {
          (value[source] >> bits) | (next << (Limb::BITS - bits))
        };
        i += 1;
      }
      shifted
    }

    /// The number of ones of `value` in `bits` bits, without the copies of the sign above them.
    /// Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn count_ones_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      $unsigned::count_ones(&$unsigned::zero_extend(value, bits))
    }

    /// The number of zeros of `value` from bit `bits - 1` down to its highest one: none for a
    /// negative value, whose bit `bits - 1` is one, and `bits` for zero. Requires `bits <= B * N`
    /// and `value` within the range of `bits` bits.
    pub(crate) const fn leading_zeros_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      if is_negative(value) {
        0
      } else {
        $unsigned::leading_zeros_bits(value, bits)
      }
    }

    /// The number of zeros of `value` below its lowest one, or `bits` for zero: a value other than
    /// zero has a one below index `bits`, so the lower layer counts them.
    #[inline]
    pub(crate) const fn trailing_zeros_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      $unsigned::trailing_zeros_bits(value, bits)
    }

    /// The number of ones of `value` from bit `bits - 1` down: the leading zeros of the complement
    /// for a negative value, and none for a value at least zero. Requires `bits <= B * N` and
    /// `value` within the range of `bits` bits.
    pub(crate) const fn leading_ones_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      if is_negative(value) {
        $unsigned::leading_zeros_bits(&not_bits(value, bits), bits)
      } else {
        0
      }
    }

    /// The number of ones of `value` from bit 0 up, the trailing zeros of its complement: `bits`
    /// for -1. Requires `bits <= B * N` and `value` within the range of `bits` bits.
    #[inline]
    pub(crate) const fn trailing_ones_bits<const N: usize>(value: &[Limb; N], bits: u32) -> u32 {
      $unsigned::trailing_zeros_bits(&not_bits(value, bits), bits)
    }

    /// The index of the highest one of `value` in `bits` bits: the sign bit, `bits - 1`, for a
    /// negative value, or `None` for zero. Requires `value` within the range of `bits` bits.
    pub(crate) const fn highest_one_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> Option<u32> {
      if is_negative(value) {
        Some(bits - 1)
      } else {
        $unsigned::checked_ilog2(value)
      }
    }

    /// The index of the lowest one of `value`, or `None` for zero, as the lower layer finds it: a
    /// value other than zero has a one below the copies of its sign.
    #[inline]
    pub(crate) const fn lowest_one<const N: usize>(value: &[Limb; N]) -> Option<u32> {
      $unsigned::lowest_one(value)
    }

    /// `value` with only its highest one in `bits` bits: `MIN` for a negative value, whose highest
    /// one is the sign bit, or zero for zero. Requires `bits <= B * N` and `value` within the range
    /// of `bits` bits.
    pub(crate) const fn isolate_highest_one_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      if is_negative(value) {
        min_of_bits(bits)
      } else {
        $unsigned::isolate_highest_one_bits(value, bits)
      }
    }

    /// `value` with only its lowest one, sign-extended from `bits` bits: `MIN` for `MIN`, whose
    /// lowest one is the sign bit, or zero for zero. Requires `bits <= B * N` and `value` within
    /// the range of `bits` bits.
    pub(crate) const fn isolate_lowest_one_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      match $unsigned::lowest_one(value) {
        Some(index) => sign_extend(&$unsigned::pow2(index), bits),
        None => [0; N],
      }
    }

    /// The `bits` bits of `value` in reverse order, read in two's complement: old bit 0 is the new
    /// sign bit. Requires `bits <= B * N` and `value` within the range of `bits` bits.
    pub(crate) const fn reverse_bits_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      let pattern = $unsigned::zero_extend(value, bits);
      sign_extend(&$unsigned::reverse_bits_bits(&pattern, bits), bits)
    }

    /// The `bits` bits of `value` rotated left by `n` places, read in two's complement, so that
    /// the rotation can change the sign. Requires `bits <= B * N` and `value` within the range of
    /// `bits` bits.
    pub(crate) const fn rotate_left_bits<const N: usize>(
      value: &[Limb; N],
      n: u32,
      bits: u32,
    ) -> [Limb; N] {
      let pattern = $unsigned::zero_extend(value, bits);
      sign_extend(&$unsigned::rotate_left_bits(&pattern, n, bits), bits)
    }

    /// The `bits` bits of `value` rotated right by `n` places, read in two's complement, as
    /// [`rotate_left_bits`] reads them.
    pub(crate) const fn rotate_right_bits<const N: usize>(
      value: &[Limb; N],
      n: u32,
      bits: u32,
    ) -> [Limb; N] {
      let pattern = $unsigned::zero_extend(value, bits);
      sign_extend(&$unsigned::rotate_right_bits(&pattern, n, bits), bits)
    }

    /// `value << (rhs % bits)` wrapped to `bits` bits, whose bit `bits - 1` is the new sign, and
    /// whether `rhs >= bits`; zero bits overflow on every amount. Requires `bits <= B * N` and
    /// `value` within the range of `bits` bits.
    pub(crate) const fn overflowing_shl_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      // Zero bits hold only zero, and take no remainder by zero.
      if bits == 0 {
        return ([0; N], true);
      }
      let amount = if rhs < bits { rhs } else { rhs % bits };
      (sign_extend(&$unsigned::shift_left(value, amount), bits), rhs >= bits)
    }

    /// `value >> (rhs % bits)`, an arithmetic shift, and whether `rhs >= bits`, as
    /// [`overflowing_shl_bits`] gives them. Requires `value` within the range of `bits` bits.
    pub(crate) const fn overflowing_shr_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> ([Limb; N], bool) {
      if bits == 0 {
        return ([0; N], true);
      }
      let amount = if rhs < bits { rhs } else { rhs % bits };
      (sar(value, amount), rhs >= bits)
    }

    /// `value << rhs` wrapped to `bits` bits, which is zero for `rhs >= bits`. Requires
    /// `bits <= B * N`.
    #[inline]
    pub(crate) const fn unbounded_shl_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> [Limb; N] {
      sign_extend(&$unsigned::shift_left(value, rhs), bits)
    }

    /// `value >> rhs`, an arithmetic shift, which is 0 or -1 for `rhs >= bits`: the bits of
    /// `value` from bit `bits - 1` up already copy the sign, so the width does not change it.
    #[inline]
    pub(crate) const fn unbounded_shr_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      _bits: u32,
    ) -> [Limb; N] {
      sar(value, rhs)
    }

    /// `value << rhs` if every bit that the shift moves out of `bits` bits, and the new bit
    /// `bits - 1`, equal the sign, so that `>> rhs` gives `value` back, or `None` otherwise.
    /// Requires `bits <= B * N` and `value` within the range of `bits` bits.
    pub(crate) const fn shl_exact_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      // `rhs` below the leading zeros or ones keeps the sign and every bit above it, so the shifted
      // limbs hold the copies of the sign above the width; and `rhs < bits`.
      if rhs < leading_zeros_bits(value, bits) || rhs < leading_ones_bits(value, bits) {
        Some($unsigned::shift_left(value, rhs))
      } else {
        None
      }
    }

    /// `value >> rhs`, an arithmetic shift, if `rhs < bits` and the shift moves no one out, so
    /// that `<< rhs` gives `value` back, or `None` otherwise. Requires `value` within the range of
    /// `bits` bits.
    pub(crate) const fn shr_exact_bits<const N: usize>(
      value: &[Limb; N],
      rhs: u32,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if rhs < bits && rhs <= trailing_zeros_bits(value, bits) {
        Some(sar(value, rhs))
      } else {
        None
      }
    }

    /// The `bits` bits of `value`, its two's complement, as an unsigned pattern of `bits` bits.
    /// Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn cast_unsigned_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      $unsigned::zero_extend(value, bits)
    }

    /// `value` as an unsigned integer of `bits` bits, or zero if `value` is negative, which is
    /// when bit `bits - 1` is set. Requires `bits <= B * N` and `value` within the range of `bits`
    /// bits.
    pub(crate) const fn saturating_cast_unsigned_bits<const N: usize>(
      value: &[Limb; N],
      bits: u32,
    ) -> [Limb; N] {
      if bit(value, bits.wrapping_sub(1), bits) {
        // A negative value saturates to zero.
        [0; N]
      } else {
        cast_unsigned_bits(value, bits)
      }
    }

    /// The bit at `index` of `value`, or `false` for `index >= bits`, which reads no copy of the
    /// sign. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn bit<const N: usize>(value: &[Limb; N], index: u32, bits: u32) -> bool {
      $unsigned::bit(value, index, bits)
    }

    /// `value` with the bit at `index` set if `set`, and cleared otherwise, sign-extended from
    /// `bits` bits, so that a change of the sign bit changes its copies, or `None` for
    /// `index >= bits`. Requires `bits <= B * N` and `value` within the range of `bits` bits.
    pub(crate) const fn with_bit<const N: usize>(
      value: &[Limb; N],
      index: u32,
      set: bool,
      bits: u32,
    ) -> Option<[Limb; N]> {
      match $unsigned::with_bit(value, index, set, bits) {
        Some(changed) => Some(sign_extend(&changed, bits)),
        None => None,
      }
    }

    /// The 64-bit word at `index` of `value` in two's complement, its bits from `64 * index` to
    /// `64 * index + 63`, as the lower layer's `extended_word` gives it: copies of the sign beyond
    /// the limbs.
    #[inline]
    pub(crate) const fn word<const N: usize>(value: &[Limb; N], index: usize) -> u64 {
      // Arithmetic shift copies the sign without a value-dependent test in constant-time equality.
      let fill = match value.last() {
        Some(&top) => ((top as SignedLimb) >> (Limb::BITS - 1)) as Limb,
        None => 0,
      };
      $unsigned::extended_word(value, index, fill)
    }

    /// Compares `value` with `rhs`, as integers: a negative `value` is below every `rhs`.
    #[inline]
    pub(crate) const fn compare_u128<const N: usize>(value: &[Limb; N], rhs: u128) -> Ordering {
      if is_negative(value) {
        Ordering::Less
      } else {
        $unsigned::compare_u128(value, rhs)
      }
    }

    /// Compares `value` with `rhs`, as integers: `value` compares as an `i128` if its bits from
    /// index 127 up copy its sign, and is otherwise below every `rhs` if negative and above every
    /// `rhs` if not.
    pub(crate) const fn compare_i128<const N: usize>(value: &[Limb; N], rhs: i128) -> Ordering {
      let negative = is_negative(value);
      let fill = if negative { Limb::MAX } else { 0 };
      match $unsigned::low_u128(value, fill) {
        // The limbs above the low 128 bits and bit 127 copy the sign: an `i128` holds the value.
        (low, true) if ((low as i128) < 0) == negative => order::cmp_i128(low as i128, rhs),
        _ if negative => Ordering::Less,
        _ => Ordering::Greater,
      }
    }

    /// The bits of the float of `format` nearest to `value`, ties to even, or of the infinity of
    /// its sign beyond the range of the float, as the lower layer's `magnitude_float_bits` gives
    /// them for the magnitude and the sign of `value`: zero is `+0.0`.
    #[inline]
    pub(crate) const fn float_bits<const N: usize>(value: &[Limb; N], format: FloatFormat) -> u64 {
      $unsigned::magnitude_float_bits(&unsigned_abs(value), is_negative(value), format)
    }

    /// The leading bits of `value`, an integer in two's complement, as the lower layer gives them.
    #[inline]
    pub(crate) const fn leading<const N: usize>(value: &[Limb; N]) -> Leading {
      $unsigned::leading_of(value, is_negative(value))
    }

    /// `rounded`, a float rounded to an integer, as a value of `bits` bits in two's complement, or
    /// the error of a value outside their range: `NegOverflow` below `-2^(bits - 1)`, and
    /// `PosOverflow` above `2^(bits - 1) - 1`. Requires `bits <= B * N`.
    pub(crate) const fn place_magnitude<const N: usize>(
      rounded: Rounded,
      bits: u32,
    ) -> Result<[Limb; N], FromFloatError> {
      match float::check_range(rounded, bits, true) {
        Ok(()) => {
          // The magnitude is at most `2^(bits - 1)`, so its negation holds copies of its sign from
          // bit `bits - 1` up, as a value of `bits` bits does.
          let magnitude =
            $unsigned::shift_left(&$unsigned::from_u64(rounded.significand), rounded.shift);
          Ok(if rounded.negative {
            wrapping_neg(&magnitude)
          } else {
            magnitude
          })
        }
        Err(error) => Err(error),
      }
    }

    /// The integer of `rounded` in two's complement.
    /// Requires it to be in the range of `B * N` bits.
    pub(crate) const fn place_wide<const N: usize>(rounded: Rounded<u128>) -> [Limb; N] {
      // The magnitude is at most `2^(B * N - 1)`, whose limbs negate to themselves.
      let magnitude = $unsigned::place_wide(rounded);
      if rounded.negative {
        wrapping_neg(&magnitude)
      } else {
        magnitude
      }
    }

    /// The integer in `bytes`, least significant byte first, or most significant first if
    /// `big_endian`, in two's complement of `8 * bytes.len()` bits, as a value of `bits` bits, or
    /// `None` if it is outside their range, whatever the number of bytes. No bytes are zero, and
    /// zero bits hold only zero. Requires `bits <= B * N`.
    pub(crate) const fn checked_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> Option<[Limb; N]> {
      if slice::fits_bits(bytes, big_endian, bits, true) {
        let fill = slice::fill(bytes, big_endian, true);
        Some($unsigned::read_bytes(bytes, big_endian, fill))
      } else {
        None
      }
    }

    /// The integer in `bytes`, read as [`checked_read_bytes`] reads it, reduced modulo `2^bits`
    /// into the range of `bits` bits, or zero for zero bits. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn wrapping_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> [Limb; N] {
      let fill = slice::fill(bytes, big_endian, true);
      sign_extend(&$unsigned::read_bytes(bytes, big_endian, fill), bits)
    }

    /// The integer in `bytes`, read as [`checked_read_bytes`] reads it, or the bound of the range
    /// of `bits` bits that it passes: the smallest value below the range, which only a negative
    /// integer is, and the largest above it. Requires `bits <= B * N`.
    pub(crate) const fn saturating_read_bytes<const N: usize>(
      bytes: &[u8],
      big_endian: bool,
      bits: u32,
    ) -> [Limb; N] {
      match checked_read_bytes(bytes, big_endian, bits) {
        Some(value) => value,
        None if slice::fill(bytes, big_endian, true) != 0 => min_of_bits(bits),
        None => max_of_bits(bits),
      }
    }

    /// Bits `start..start + bits` of `source` in two's complement, sign-extended to `N` limbs,
    /// or zero at zero bits: bit `start + k` of `source` becomes bit `k`, and bit `bits - 1` is
    /// copied above it. Requires `bits <= B * N` and `start + bits <= 128`.
    #[inline]
    pub(crate) const fn extract_bits<const N: usize>(
      source: u128,
      start: u32,
      bits: u32,
    ) -> [Limb; N] {
      wrapping_read_bytes(&source.unbounded_shr(start).to_le_bytes(), false, bits)
    }

    /// The low `bits / 8` bytes of `value` in reverse order, read in two's complement: the old
    /// low byte holds the new sign bit. Requires `bits` to be a multiple of 8, `bits <= B * N` and
    /// `value` within the range of `bits` bits.
    #[inline]
    pub(crate) const fn swap_bytes_bits<const N: usize>(value: &[Limb; N], bits: u32) -> [Limb; N] {
      let pattern = $unsigned::zero_extend(value, bits);
      sign_extend(&$unsigned::swap_bytes_bits(&pattern, bits), bits)
    }

    /// The integer in `limbs`, least significant limb first, in two's complement of the bits of
    /// its limbs, as a value of `bits` bits, or `None` if it is outside their range, whatever the
    /// number of limbs. No limbs are zero, and zero bits hold only zero. Requires `bits <= B * N`.
    pub(crate) const fn checked_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> Option<[Limb; N]> {
      if $unsigned::limbs_fit_bits(limbs, bits, true) {
        Some($unsigned::read_limbs(limbs, $unsigned::limbs_fill(limbs, true)))
      } else {
        None
      }
    }

    /// The integer in `limbs`, read as [`checked_read_limbs`] reads it, reduced modulo `2^bits`
    /// into the range of `bits` bits, or zero for zero bits. Requires `bits <= B * N`.
    #[inline]
    pub(crate) const fn wrapping_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> [Limb; N] {
      let fill = $unsigned::limbs_fill(limbs, true);
      sign_extend(&$unsigned::read_limbs(limbs, fill), bits)
    }

    /// The integer in `limbs`, read as [`checked_read_limbs`] reads it, or the bound of the range
    /// of `bits` bits that it passes: the smallest value below the range, which only a negative
    /// integer is, and the largest above it. Requires `bits <= B * N`.
    pub(crate) const fn saturating_read_limbs<const N: usize>(
      limbs: &[Limb],
      bits: u32,
    ) -> [Limb; N] {
      match checked_read_limbs(limbs, bits) {
        Some(value) => value,
        None if $unsigned::limbs_fill(limbs, true) != 0 => min_of_bits(bits),
        None => max_of_bits(bits),
      }
    }
  };
}

pub(crate) use limb_layer;
pub(crate) use work_shells;

#[cfg(all(test, not(any(karat_test_integers, karat_test_floats))))]
pub(super) mod tests;
