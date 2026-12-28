//! Arithmetic on canonical residues. The logical width determines the radix even when the
//! last limb is partial or the storage has extra limbs.

macro_rules! monty_rows {
  () => {
    /// The parts of a parameter set computed from its odd modulus.
    pub(crate) struct MontySetup<const N: usize> {
      pub(crate) one: [Limb; N],
      pub(crate) r2: [Limb; N],
      pub(crate) neg_inv: Limb,
      pub(crate) len: usize,
    }

    /// `R² mod m` by shifting `R mod m` by exactly `bits` and taking the wide remainder.
    /// The modulus and the radix occupy the same number of limbs. The extra space holds the
    /// normalization carry and the divisor, with room for the halves where they fit.
    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn monty_shift<const N: usize, const K: usize>(
      one: &[Limb; N],
      modulus: &[Limb; N],
      bits: u32,
      n: usize,
    ) -> [Limb; N] {
      let mut arrays = [[0; N]; K];
      let work = arrays.as_flattened_mut();
      let shift = bits % Limb::BITS;
      let first = (bits / Limb::BITS) as usize;
      copy_limbs(part_mut(work, first, n), one.split_at(n).0);
      if shift != 0 {
        let carry = shl_assign(part_mut(work, first, n), shift);
        work[first + n] = carry;
      }
      // Plain division needs at most 3n + 1 limbs for a dividend of at most 2n limbs.
      let t = fitting(rem_wide_2mn_upto(n, THRESHOLDS), work.len(), THRESHOLDS);
      let mut out = [0; N];
      rem_wide_in(out.split_at_mut(n).0, work, 2 * n, mag_slice(modulus), t);
      out
    }

    const fn monty_r2<const N: usize>(
      one: &[Limb; N],
      modulus: &[Limb; N],
      bits: u32,
      n: usize,
    ) -> [Limb; N] {
      #[cfg(not(target_pointer_width = "16"))]
      if n > 1 && n == N {
        if const { N >= THRESHOLDS.division_halves && arrays_fit_object(7, N) } {
          return monty_shift::<N, 7>(one, modulus, bits, n);
        }
        if const { arrays_fit_object(4, N) } {
          return monty_shift::<N, 4>(one, modulus, bits, n);
        }
      }
      #[cfg(target_pointer_width = "16")]
      let _ = (bits, n);
      // For a short modulus the product has at most 2n limbs. The bounded product can also
      // use its local buffer when the storage has many more than n limbs.
      match mul_mod(one, one, modulus) {
        Some(square) => square,
        None => unreachable!(),
      }
    }

    /// Requires the modulus to fit in `bits`. Zero bits have no odd modulus.
    pub(crate) const fn monty_setup<const N: usize>(
      modulus: &[Limb; N],
      bits: u32,
    ) -> Option<MontySetup<N>> {
      let [low, ..] = modulus as &[Limb] else {
        return None;
      };
      if bits == 0 || *low & 1 == 0 {
        return None;
      }
      let m = mag_slice(modulus);
      let one = if m.is_one() {
        [0; N]
      } else if m.bit_length() == bits {
        overflowing_neg_bits(modulus, bits).0
      } else {
        // An odd m > 1 cannot divide R. Hence ((R - 1) mod m) + 1 is still below m.
        let mut r = div_rem(&max_of_bits(bits), modulus).1;
        let carry = increment(&mut r, 1);
        debug_assert!(!carry);
        r
      };
      let r2 = monty_r2(&one, modulus, bits, m.len());
      Some(MontySetup {
        one,
        r2,
        neg_inv: inverse_of_odd_limb(*low).wrapping_neg(),
        len: m.len(),
      })
    }

    /// `neg_inv` cancels a low limb of `modulus`. The length includes any padding used to
    /// specialize a small product, but never exceeds the number of limbs in the logical width.
    #[derive(Clone, Copy)]
    pub(crate) struct MontyCtx<'a, const N: usize> {
      pub(crate) modulus: &'a [Limb; N],
      pub(crate) neg_inv: Limb,
      pub(crate) bits: u32,
      pub(crate) len: usize,
    }

    impl<const N: usize> MontyCtx<'_, N> {
      #[inline]
      pub(crate) const fn add(self, lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
        let mut out = *lhs;
        let (acc, _) = out.split_at_mut(self.len);
        let modulus = self.modulus.split_at(self.len).0;
        let carry = add_n(acc, rhs.split_at(self.len).0);
        if carry || !is_below(acc, 0, modulus) {
          let borrow = sub_assign(acc, modulus);
          debug_assert!(carry == borrow);
        }
        out
      }

      #[inline]
      pub(crate) const fn sub(self, lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
        let mut out = *lhs;
        let (acc, _) = out.split_at_mut(self.len);
        if sub_assign(acc, rhs.split_at(self.len).0) {
          let carry = add_n(acc, self.modulus.split_at(self.len).0);
          debug_assert!(carry);
        }
        out
      }

      #[inline]
      pub(crate) const fn halve(self, value: &[Limb; N]) -> [Limb; N] {
        let mut out = *value;
        let (acc, _) = out.split_at_mut(self.len);
        // For an odd encoding the even representative z + m may need one extra bit.
        let carry = acc[0] & 1 != 0 && add_n(acc, self.modulus.split_at(self.len).0);
        let low = shr_assign(acc, 1);
        debug_assert!(low == 0);
        acc[self.len - 1] |= (carry as Limb) << (Limb::BITS - 1);
        out
      }

      /// Requires `lhs < m` and `rhs < R`. In particular the cached R² is the left input
      /// when encoding an unrestricted integer.
      #[inline(always)]
      pub(crate) const fn mul(self, lhs: &[Limb; N], rhs: &[Limb; N]) -> [Limb; N] {
        if self.len != N {
          return mul_redc_cios(lhs, rhs, self.modulus, self.len, (self.neg_inv, self.bits));
        }
        let mut out = [0; N];
        montgomery_cios(&mut out, lhs, rhs, self.modulus, self.neg_inv, self.bits);
        out
      }

      /// Divide by R modulo m. For a digit of radix d the running residue z is below m,
      /// so z + q*m < d*m. Dropping the cleared digit leaves a residue below m again.
      #[inline]
      pub(crate) const fn decode(self, value: &[Limb; N]) -> [Limb; N] {
        let mut out = *value;
        let (z, _) = out.split_at_mut(self.len);
        let m = self.modulus.split_at(self.len).0;
        let mut bits = self.bits;
        while bits >= Limb::BITS {
          let q = z[0].wrapping_mul(self.neg_inv);
          let top = mul_limb_add(z, m, q);
          debug_assert!(z[0] == 0);
          let mut j = 1;
          while j < self.len {
            z[j - 1] = z[j];
            j += 1;
          }
          z[self.len - 1] = top;
          bits -= Limb::BITS;
        }
        if bits != 0 {
          let q = z[0].wrapping_mul(self.neg_inv) & ((1 << bits) - 1);
          let top = mul_limb_add(z, m, q);
          let low = shr_assign(z, bits);
          debug_assert!(low == 0);
          z[self.len - 1] |= top << (Limb::BITS - bits);
        }
        out
      }

      #[inline]
      pub(crate) const fn square(self, value: &[Limb; N]) -> [Limb; N] {
        // Below five limbs the separate square saves at most six products at the cost of
        // a second pass through the double-width buffer.
        if self.len <= 4 {
          return self.mul(value, value);
        }
        // Keep the two fixed-length passes together when no recursion scratch is needed.
        #[cfg(not(target_pointer_width = "16"))]
        if const { N <= 16 && N < THRESHOLDS.square_karatsuba } && self.len == N {
          let mut wide = [[0; N]; 2];
          let t = wide.as_flattened_mut();
          square_basecase(t, value);
          return montgomery_reduce_slice(t, self.modulus, N, N, self.neg_inv, self.bits);
        }
        square_redc_bits::on_stack::<N>((
          value,
          self.modulus,
          (self.len, self.len),
          (self.neg_inv, self.bits),
        ))
      }

      #[inline]
      pub(crate) fn square_at(self, value: &[Limb; N], place: Work) -> [Limb; N] {
        if self.len <= 4 {
          return self.mul(value, value);
        }
        self.with_square_work(place, |work| self.square_in(value, work))
      }

      /// One loan for the entire power. A stack-only call can use the ordinary bounded
      /// square for each step, including its CIOS fallback on a small target.
      #[inline]
      fn with_square_work<T>(self, place: Work, body: impl FnOnce(&mut [Limb]) -> T) -> T {
        #[cfg(any(feature = "std", feature = "alloc"))]
        if place.is_heap() && self.len > 4 && const { spills(square_redc_arrays(N), N) } {
          let need = square_redc_need(self.len, self.len, self.bits, THRESHOLDS);
          if fits_allocation(need, isize::MAX as usize) {
            return with_work(need, body);
          }
        }
        #[cfg(not(any(feature = "std", feature = "alloc")))]
        let _ = place;
        body(&mut [])
      }

      #[inline]
      const fn square_in(self, value: &[Limb; N], work: &mut [Limb]) -> [Limb; N] {
        if work.is_empty() {
          self.square(value)
        } else {
          square_redc_in(
            value,
            self.modulus,
            (self.len, self.len),
            (self.neg_inv, self.bits),
            work,
            THRESHOLDS,
          )
        }
      }

      /// The leading one supplies the base directly. Each subsequent bit appends one
      /// square and, for a set bit, one multiplication to the running power.
      const fn power_word(
        self,
        base: &[Limb; N],
        acc: &mut [Limb; N],
        mut word: u64,
        started: bool,
        work: &mut [Limb],
      ) -> bool {
        let mut remaining = 64;
        if !started {
          if word == 0 {
            return false;
          }
          *acc = *base;
          remaining = 63 - word.leading_zeros();
          word = word.wrapping_shl(64 - remaining);
        }
        while remaining != 0 {
          *acc = self.square_in(acc, work);
          if word >> 63 != 0 {
            *acc = self.mul(acc, base);
          }
          word <<= 1;
          remaining -= 1;
        }
        true
      }

      pub(crate) const fn pow_words(
        self,
        base: &[Limb; N],
        one: &[Limb; N],
        exp: &[u64],
      ) -> [Limb; N] {
        let mut acc = *one;
        let mut i = exp.len();
        let mut started = false;
        while i > 0 {
          i -= 1;
          started = self.power_word(base, &mut acc, exp[i], started, &mut []);
        }
        acc
      }

      pub(crate) fn pow_at(
        self,
        base: &[Limb; N],
        one: &[Limb; N],
        mut words: usize,
        read: impl Fn(usize) -> u64,
        place: Work,
      ) -> [Limb; N] {
        while words > 0 && read(words - 1) == 0 {
          words -= 1;
        }
        if words == 0 {
          return *one;
        }
        if words == 1 && read(0) == 1 {
          return *base;
        }
        self.with_square_work(place, |work| {
          let mut acc = *base;
          let mut started = false;
          while words > 0 {
            words -= 1;
            started = self.power_word(base, &mut acc, read(words), started, work);
          }
          acc
        })
      }
    }
  };
}

pub(crate) use monty_rows;
