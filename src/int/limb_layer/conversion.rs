//! Conversion between a magnitude and equal-width groups of digits. Narrow arrays
//! pack into 64-bit words, so only the 64- and 128-bit layers need the tree.

macro_rules! chunk_tree {
  () => {
    #[cfg(any(
      test,
      feature = "std",
      feature = "alloc",
      not(target_pointer_width = "16")
    ))]
    $crate::int::limb_layer::input_tree!();

    /// A non-power-of-two radix in `3..=255`. The largest power C in one
    /// word has floor(log2 C) >= B-8 since C times the radix no longer fits.
    #[derive(Clone, Copy)]
    struct RadixPlan {
      power: Limb,
      digits: u32,
      slots: usize,
      span: usize,
    }

    const fn radix_plan(radix: u32, bits: u32) -> RadixPlan {
      debug_assert!((radix >= 3 && radix <= 255) && !radix.is_power_of_two());
      let (power, digits) = if radix == 10 {
        (TEN_POW, MAX_STEP)
      } else {
        log_group(radix as Limb)
      };
      let slots = bits.div_ceil(power.ilog2()) as usize;
      debug_assert!(slots > $crate::int::output::LEAF);
      let span = $crate::int::output::low_span(slots);
      RadixPlan {
        power,
        digits,
        slots,
        span,
      }
    }

    /// The slots `[j-1, 2j-1)` hold C^j for j = 1, 2, 4, ... . Each square
    /// has at most twice the length of its input. Keep the powers unshifted.
    const fn fill_ladder(p: &mut [Limb], c: Limb, work: &mut [Limb], t: Thresholds) {
      p[0] = c;
      let mut j = 1;
      while j <= p.len() / 2 {
        let (prev, rest) = p.split_at_mut(2 * j - 1);
        let a = prev.split_at(j - 1).1;
        let n = slice_significant(a);
        let dst = rest.split_at_mut(2 * j).0;
        let (product, padding) = dst.split_at_mut(2 * n);
        square(product, a.split_at(n).0, work, t);
        clear(padding);
        j *= 2;
      }
    }

    /// Replace x by the remainder and quotient at C^j. The quotient is below
    /// C^(k-j), so even after normalization the dividend has at most d+k-j
    /// words. The high quotient bit must vanish when all k-j slots are in use.
    const fn split_chunks(
      x: &mut [Limb],
      n: usize,
      divisor: &[Limb],
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let j = divisor.len();
      let d = slice_significant(divisor);
      let divisor = divisor.split_at(d).0;
      let src = x.split_at(n).0;
      if matches!(cmp_slices(src, divisor), Ordering::Less) {
        // The high slots are already zero.
        return;
      }
      let (num, work) = work.split_at_mut(n + 1);
      let (den, scratch) = work.split_at_mut(d);
      let shift = divisor[d - 1].leading_zeros();
      let lost = shift_left_into(den, divisor, d, shift);
      debug_assert!(lost == 0);
      num[n] = shift_left_into(num, src, n, shift);
      let nn = n + (num[n] != 0) as usize;
      let (low, high) = x.split_at_mut(j);
      let (q, top) = high.split_at_mut(nn - d);
      let bit = div_normalized(q, num.split_at_mut(nn).0, den, scratch, t);
      clear(top);
      if top.is_empty() {
        debug_assert!(bit == 0);
      } else {
        top[0] = bit;
      }
      let (r, padding) = low.split_at_mut(d);
      copy_limbs(r, num.split_at(d).0);
      clear(padding);
      if shift != 0 {
        shr_assign(r, shift);
      }
    }

    /// The k words hold a value below C^k. Each child retains its full span,
    /// including a subtree of zeros. Only the caller trims the final result.
    const fn emit_chunks_in(
      x: &mut [Limb],
      ladder: &[Limb],
      divisor: (Limb, u32, Limb),
      work: &mut [Limb],
      t: Thresholds,
    ) {
      let mut n = slice_significant(x);
      if n == 0 {
        return;
      }
      let k = x.len();
      if k <= $crate::int::output::LEAF {
        // After a division the quotient fits in one fewer slot. Store the
        // remainder there, then reverse all slots, including high zeros.
        let (d, shift, v) = divisor;
        let mut end = k;
        while n != 0 {
          let digit = div_rem_by_in_place(x.split_at_mut(n).0, d, shift, v);
          end -= 1;
          n = slice_significant(x.split_at(n).0);
          debug_assert!(n <= end);
          x[end] = digit;
        }
        let mut i = 0;
        while i < k / 2 {
          x.swap(i, k - i - 1);
          i += 1;
        }
        return;
      }
      let j = $crate::int::output::low_span(k);
      split_chunks(x, n, part(ladder, j - 1, j), work, t);
      let (low, high) = x.split_at_mut(j);
      emit_chunks_in(low, ladder, divisor, work, t);
      emit_chunks_in(high, ladder, divisor, work, t);
    }

    /// K slots, 2J-1 ladder words, a+1 normalized dividend words and at
    /// most J divisor words. The last two regions also cover the 2J scratch
    /// for squaring, since J <= 2K/3 <= 2 ceil(8a/7)/3 <= a for a >= 32.
    /// Division by halves can require a further floor(7J/2) words.
    const fn output_need(a: usize, plan: RadixPlan, t: Thresholds) -> usize {
      let j = plan.span;
      debug_assert!(j <= a);
      let need = plan
        .slots
        .saturating_add(a)
        .saturating_add(j.saturating_mul(3));
      if j >= t.division_halves && a.saturating_add(1) >= t.division_halves.saturating_mul(2) {
        need
          .saturating_add(j.saturating_mul(3))
          .saturating_add(j / 2)
      } else {
        need
      }
    }

    fn write_tree<R>(
      a: usize,
      plan: RadixPlan,
      read: impl Fn(usize) -> Limb,
      finish: impl FnOnce(&[Limb], u32) -> R,
      work: &mut [Limb],
    ) -> R {
      debug_assert!(work.len() >= output_need(a, plan, THRESHOLDS));
      let (x, rest) = work.split_at_mut(plan.slots);
      for (i, word) in x[..a].iter_mut().enumerate() {
        *word = read(i);
      }
      clear(&mut x[a..]);
      let (ladder, scratch) = rest.split_at_mut(2 * plan.span - 1);
      fill_ladder(ladder, plan.power, scratch, THRESHOLDS);
      let shift = plan.power.leading_zeros();
      let d = plan.power << shift;
      let divisor = (d, shift, reciprocal(d));
      emit_chunks_in(x, ladder, divisor, scratch, THRESHOLDS);
      finish(&x[..slice_significant(x)], plan.digits)
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    fn tree_arrays<const N: usize, const A: usize, R>(f: impl FnOnce(&mut [Limb]) -> R) -> R {
      let mut work = [[0; N]; A];
      f(work.as_flattened_mut())
    }

    #[inline(never)]
    fn tree_local<R>(f: impl FnOnce(&mut [Limb]) -> R) -> R {
      f(&mut [0; PRODUCT_LIMBS])
    }

    /// A arrays of packed words occupy eight original arrays. The slot
    /// bound K <= 8a/7 + 1 and J <= 2K/3 give at most 16K/3 + a words
    /// from 32 live words on. A failed layout or budget check leaves the
    /// caller free to use the plain conversion without having called finish.
    pub(crate) fn with_output_tree<const N: usize, const A: usize, R>(
      bits: u32,
      radix: u32,
      place: Work,
      read: impl Fn(usize) -> Limb,
      finish: impl FnOnce(&[Limb], u32) -> R,
    ) -> Option<R> {
      const {
        // capacity is eight times the storage width in working words.
        // ceil(capacity/7) bounds K, including a partial packed word.
        let capacity = A.saturating_mul(N);
        if capacity >= 8 * $crate::int::output::TREE_WORDS {
          let k = capacity.div_ceil(7);
          assert!(5 * k + k / 3 + capacity.div_ceil(8) <= capacity);
        }
      }
      let a = bits.div_ceil(Limb::BITS) as usize;
      if a < $crate::int::output::TREE_WORDS {
        return None;
      }
      let plan = radix_plan(radix, bits);
      let need = output_need(a, plan, THRESHOLDS);
      debug_assert!(need <= A.saturating_mul(N));
      let run = |w: &mut [Limb]| write_tree(a, plan, read, finish, w);
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(A, N) } && fits_allocation(need, isize::MAX as usize) {
        return Some(with_work(need, run));
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      if need <= PRODUCT_LIMBS {
        return Some(tree_local(run));
      }
      #[cfg(not(target_pointer_width = "16"))]
      if const { arrays_fit_object(A, N) && !over_budget(A, 0, N) } {
        return Some(tree_arrays::<N, A, _>(run));
      }
      None
    }
  };
}

pub(crate) use chunk_tree;

macro_rules! output_rows {
  () => {
    use $crate::int::output;

    impl<const SIGNED: bool> MagSlice<'_, SIGNED> {
      /// Word i of the magnitude in little-endian order, zero-extended
      /// through a partial word and beyond the end.
      #[inline]
      const fn output_word(&self, i: usize) -> u64 {
        if Limb::BITS == 128 {
          if i / 2 >= self.len() {
            return 0;
          }
          return ((self.limb(i / 2) as u128) >> (64 * (i % 2))) as u64;
        }
        let per = (64 / Limb::BITS) as usize;
        let at = i * per;
        let mut word = 0u64;
        let mut j = 0;
        while j < per && at + j < self.len() {
          word |= (self.limb(at + j) as u64) << (j as u32 * Limb::BITS);
          j += 1;
        }
        word
      }
    }

    /// Replace just this word. In a 128-bit limb the other half may still
    /// hold unread input or an already computed quotient.
    const fn replace_word(a: &mut [Limb], i: usize, word: u64) {
      if Limb::BITS == 128 {
        let shift = 64 * (i % 2);
        let mask = (u64::MAX as u128) << shift;
        a[i / 2] = ((a[i / 2] as u128 & !mask) | ((word as u128) << shift)) as Limb;
        return;
      }
      let per = (64 / Limb::BITS) as usize;
      let at = i * per;
      let mut j = 0;
      while j < per && at + j < a.len() {
        a[at + j] = (word >> (j as u32 * Limb::BITS)) as Limb;
        j += 1;
      }
    }

    /// Divide the significant 64-bit words in place, returning the new
    /// word count and remainder. A nonzero word divisor removes at most
    /// one significant word.
    #[inline]
    pub(crate) const fn div_rem_chunk_assign(
      a: &mut [Limb],
      words: usize,
      divisor: u64,
    ) -> (usize, u64) {
      debug_assert!(divisor != 0);
      if words == 0 {
        return (0, 0);
      }
      let mut high = MagSlice::<false>::plain(a).output_word(words - 1);
      if words == 1 {
        let q = high / divisor;
        replace_word(a, 0, q);
        return ((q != 0) as usize, high % divisor);
      }
      let shift = divisor.leading_zeros();
      let d = divisor << shift;
      let v = $crate::int::unsigned::b64::reciprocal(d);
      let mut rem = high.unbounded_shr(64 - shift);
      let mut i = words;
      let mut len = words;
      while i != 0 {
        i -= 1;
        let low = if i == 0 {
          0
        } else {
          MagSlice::<false>::plain(a).output_word(i - 1)
        };
        let u = (high << shift) | low.unbounded_shr(64 - shift);
        let (q, r) = if rem == 0 {
          let once = u >= d;
          (once as u64, if once { u - d } else { u })
        } else {
          $crate::int::unsigned::b64::div_2by1(rem, u, d, v)
        };
        if i == words - 1 && q == 0 {
          len -= 1;
        }
        replace_word(a, i, q);
        rem = r;
        high = low;
      }
      (len, rem >> shift)
    }

    /// Width in original limbs at which 32 working words fit.
    const TREE_LIMBS: usize = output::TREE_WORDS
      * (if Limb::BITS < 64 {
        (64 / Limb::BITS) as usize
      } else {
        1
      });

    fn output_tree<const N: usize, const S: bool, F: output::ChunkSink>(
      value: MagSlice<'_, S>,
      radix: u32,
      place: Work,
      finish: &mut F,
    ) -> Option<F::Result> {
      if const { N < TREE_LIMBS } {
        return None;
      }
      if const { Limb::BITS == 128 } {
        $crate::int::unsigned::b128::with_output_tree::<N, 8, _>(
          value.bit_length(),
          radix,
          place,
          |i| value.limb(i) as u128,
          |x, s| finish.write(x, s),
        )
      } else {
        // A packed array of u64 words costs 64/B storage arrays.
        $crate::int::unsigned::b64::with_output_tree::<N, { LIMB_BYTES }, _>(
          value.bit_length(),
          radix,
          place,
          |i| value.output_word(i),
          |x, s| finish.write(x, s),
        )
      }
    }

    /// Store the first remainders in the extra slots and the others
    /// above the shrinking quotient. After t divisions it is below
    /// C^(slots-t), leaving at least one free slot per new remainder.
    fn decimal_parts<const S: bool>(
      value: MagSlice<'_, S>,
      a: &mut [Limb],
      extra: &mut [Limb],
      out: &mut output::Decimal<'_, '_>,
    ) -> core::fmt::Result {
      value.copy_into(a);
      let (d, shift, v) = POW10_RECIPROCALS[MAX_STEP as usize - 1];
      let mut len = a.len();
      let mut used = 0;
      let mut end = len;
      while len > 0 {
        let rem = div_rem_by_in_place(&mut a[..len], d, shift, v);
        len = slice_significant(&a[..len]);
        if used < extra.len() {
          extra[used] = rem;
          used += 1;
        } else {
          end -= 1;
          debug_assert!(len <= end);
          a[end] = rem;
        }
      }
      a[end..].reverse();
      out.parts(&extra[..used], &a[end..], MAX_STEP)
    }

    #[inline(never)]
    fn decimal_separate<const N: usize, const S: bool>(
      value: MagSlice<'_, S>,
      slots: usize,
      out: &mut output::Decimal<'_, '_>,
    ) -> core::fmt::Result {
      let mut a = [0; N];
      let mut b = [0; N];
      decimal_parts(
        value,
        &mut a[..value.len()],
        &mut b[..slots - value.len()],
        out,
      )
    }

    /// Preserve fixed bounds on both the division and the byte buffer
    /// for small types. The largest buffer holds ceil(1024 log10(2)).
    #[inline(never)]
    fn decimal_fixed<const N: usize, const BYTES: usize>(
      raw: &[Limb; N],
      out: &mut output::Decimal<'_, '_>,
    ) -> core::fmt::Result {
      let mut magnitude = *raw;
      if out.negative {
        negate_in_place(&mut magnitude);
      }
      let mut buf = [0; BYTES];
      let start = write_digits_owned(magnitude, &mut buf);
      out.bytes(&buf[start..])
    }

    #[inline(never)]
    fn output_local<R>(run: impl FnOnce(&mut [Limb]) -> R) -> R {
      run(&mut [0; LOCAL_LIMBS])
    }

    /// `value` is the trimmed magnitude of `raw`. Keep the original
    /// array for the fixed writer so its copy has a constant size.
    pub(crate) fn fmt_magnitude<const N: usize, const S: bool>(
      raw: &[Limb; N],
      value: MagSlice<'_, S>,
      f: &mut core::fmt::Formatter<'_>,
      marker: Option<u8>,
      place: Work,
    ) -> core::fmt::Result {
      let mut out = output::Decimal {
        f,
        negative: value.is_negative(),
        marker,
      };
      if value.fits_u128() {
        return out.scalar(value.to_u128());
      }
      if let Some(result) = output_tree::<N, S, _>(value, 10, place, &mut out) {
        return result;
      }
      // floor(log2 C) >= B/2, so at most 2N limbs for the plain form.
      let slots = value.bit_length().div_ceil(TEN_POW.ilog2()) as usize;
      debug_assert!(slots <= 2 * value.len());
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap()
        && const { spills(if N >= TREE_LIMBS { 8 } else { 2 }, N) }
        && fits_allocation(slots, isize::MAX as usize)
      {
        return with_work(slots, |work| {
          let (a, b) = work.split_at_mut(value.len());
          decimal_parts(value, a, b, &mut out)
        });
      }
      if const { N <= (256 / Limb::BITS) as usize } {
        return decimal_fixed::<N, 78>(raw, &mut out);
      }
      if const { N <= (512 / Limb::BITS) as usize } {
        return decimal_fixed::<N, 155>(raw, &mut out);
      }
      if const { N <= (1024 / Limb::BITS) as usize } {
        return decimal_fixed::<N, 309>(raw, &mut out);
      }
      if const { N.saturating_mul(2) > LOCAL_LIMBS } && slots <= LOCAL_LIMBS {
        return output_local(|work| {
          let (a, b) = work[..slots].split_at_mut(value.len());
          decimal_parts(value, a, b, &mut out)
        });
      }
      decimal_separate::<N, S>(value, slots, &mut out)
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline]
    fn radix_plain(a: &mut [Limb], mut words: usize, radix: u32, out: &mut output::Bytes) {
      let (power, width) = output::chunk_of(radix as u64);
      while words > 0 {
        let (len, chunk) = div_rem_chunk_assign(a, words, power);
        out.chunk(chunk, width, len == 0);
        words = len;
      }
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    #[inline(never)]
    fn radix_array<const N: usize, const S: bool>(
      value: MagSlice<'_, S>,
      radix: u32,
      out: &mut output::Bytes,
    ) {
      let mut a = [0; N];
      value.write_into(&mut a);
      radix_plain(&mut a, value.bit_length().div_ceil(64) as usize, radix, out);
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    pub(crate) fn radix_bytes<const N: usize, const S: bool>(
      value: MagSlice<'_, S>,
      radix: u32,
      kind: output::OutputKind,
      place: Work,
    ) -> $crate::std::vec::Vec<u8> {
      if value.fits_u128() {
        return output::scalar_bytes(value.to_u128(), value.is_negative(), radix, kind);
      }
      let bits = value.bit_length();
      let mut out = output::Bytes::new(bits, radix, kind, value.is_negative());
      if radix.is_power_of_two() {
        let shift = radix.ilog2();
        for i in 0..bits.div_ceil(shift) {
          let bit = i * shift;
          let word = (bit / Limb::BITS) as usize;
          let offset = bit % Limb::BITS;
          let mut digit = value.limb(word) >> offset;
          if offset + shift > Limb::BITS && word + 1 < value.len() {
            digit |= value.limb(word + 1) << (Limb::BITS - offset);
          }
          out.push((digit & (radix - 1) as Limb) as u8);
        }
      } else if output_tree::<N, S, _>(value, radix, place, &mut out).is_none() {
        let n = value.len();
        let plain = |w: &mut [Limb]| {
          let a = &mut w[..n];
          value.copy_into(a);
          radix_plain(a, bits.div_ceil(64) as usize, radix, &mut out);
        };
        if place.is_heap() && const { spills(if N >= TREE_LIMBS { 8 } else { 1 }, N) } {
          with_work(n, plain);
        } else if const { N > LOCAL_LIMBS } && n <= LOCAL_LIMBS {
          output_local(plain);
        } else {
          radix_array::<N, S>(value, radix, &mut out);
        }
      }
      out.finish()
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    pub(crate) fn base_tree<const N: usize>(
      value: &[Limb; N],
      base: u32,
      digits: &mut [u64],
      place: Work,
    ) -> Option<usize> {
      output_tree::<N, false, _>(
        mag_slice(value),
        base,
        place,
        &mut output::Base {
          digits,
          base: base as u64,
        },
      )
    }
  };
}

pub(crate) use output_rows;
