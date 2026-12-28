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
      modulus: MagSlice<'_, false>,
      bits: u32,
    ) -> [Limb; N] {
      debug_assert!(modulus.len() == N);
      let mut arrays = [[0; N]; K];
      let work = arrays.as_flattened_mut();
      let shift = bits % Limb::BITS;
      let first = (bits / Limb::BITS) as usize;
      let digits = part_mut(work, first, N);
      if shift == 0 {
        copy_limbs(digits, one);
      } else {
        let carry = shift_left_into(digits, one, N, shift);
        work[first + N] = carry;
      }
      // Plain division needs at most 3N + 1 limbs for a dividend of at most 2N limbs.
      let t = const {
        fitting(
          rem_wide_2mn_upto(N, THRESHOLDS),
          K.saturating_mul(N),
          THRESHOLDS,
        )
      };
      let mut out = [0; N];
      rem_wide_in(&mut out, work, 2 * N, modulus, t);
      out
    }

    const fn monty_r2<const N: usize>(
      one: &[Limb; N],
      modulus: MagSlice<'_, false>,
      bits: u32,
    ) -> [Limb; N] {
      #[cfg(not(target_pointer_width = "16"))]
      if N > 1 && modulus.len() == N {
        if const { N >= THRESHOLDS.division_halves && arrays_fit_object(7, N) } {
          return monty_shift::<N, 7>(one, modulus, bits);
        }
        if const { arrays_fit_object(4, N) } {
          return monty_shift::<N, 4>(one, modulus, bits);
        }
      }
      #[cfg(target_pointer_width = "16")]
      let _ = bits;
      // The reduced radix is zero only modulo one. Both factors share its trimmed view.
      let r = mag_slice(one);
      if r.is_zero() {
        return [0; N];
      }
      if modulus.len() == 1 {
        return mul_mod_one_limb(r, r, modulus.limb(0));
      }
      mul_mod::on_stack::<N>((r, r, modulus))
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
      let r2 = monty_r2(&one, m, bits);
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

      /// A square uses the same interleaved rows as a product, avoiding a second pass
      /// over a double-width buffer.
      #[inline(always)]
      pub(crate) const fn square(self, value: &[Limb; N]) -> [Limb; N] {
        self.mul(value, value)
      }

      /// The leading one supplies the base directly. Each subsequent bit appends one
      /// square and, for a set bit, one multiplication to the running power.
      const fn power_word(
        self,
        base: &[Limb; N],
        acc: &mut [Limb; N],
        mut word: u64,
        started: bool,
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
          *acc = self.square(acc);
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
          started = self.power_word(base, &mut acc, exp[i], started);
        }
        acc
      }

      pub(crate) fn pow_at(
        self,
        base: &[Limb; N],
        one: &[Limb; N],
        mut words: usize,
        read: impl Fn(usize) -> u64,
      ) -> [Limb; N] {
        let mut acc = *one;
        let mut started = false;
        while words > 0 {
          words -= 1;
          started = self.power_word(base, &mut acc, read(words), started);
        }
        acc
      }
    }
  };
}

pub(crate) use monty_rows;
