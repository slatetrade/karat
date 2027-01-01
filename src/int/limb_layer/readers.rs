//! Input kernels over live limbs. Only 64- and 128-bit working words
//! instantiate the tree. Both directions share the unshifted power ladder.

#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
macro_rules! input_tree {
  () => {
    /// K chunks, 2J-1 ladder words and a disjoint K-word product.
    /// A product with operand lengths summing to at most K needs at
    /// most floor(5K/2) scratch. The ladder's squares also fit there
    /// together with the product region.
    pub(crate) const fn input_need(k: usize) -> usize {
      let j = output::low_span(k);
      let need = k.saturating_mul(2).saturating_add(j.saturating_mul(2) - 1);
      // Even the narrowest eligible tree (750 byte limbs) has at
      // least 94 slots, enough for a recursive product.
      debug_assert!(k >= 2 * THRESHOLDS.karatsuba);
      need
        .saturating_add(k.saturating_mul(2))
        .saturating_add(k / 2)
    }

    /// Little-endian groups to a little-endian magnitude. Every k-slot
    /// node has value below C^k, including a padded or all-zero low part.
    const fn read_chunks_in(x: &mut [Limb], ladder: &[Limb], c: Limb, work: &mut [Limb]) -> usize {
      let k = x.len();
      if k <= input::LEAF {
        // Horner moves the accumulator down one word per group. Read
        // each word just before its slot can be overwritten.
        let mut used = 0;
        let mut i = k;
        while i != 0 {
          i -= 1;
          let mut carry = x[i];
          let mut h = 0;
          while h < used {
            let (lo, hi) = carrying_mul_add(x[i + 1 + h], c, carry, 0);
            x[i + h] = lo;
            carry = hi;
            h += 1;
          }
          x[i + used] = carry;
          used += (carry != 0) as usize;
        }
        return used;
      }
      let j = output::low_span(k);
      let (low, high) = x.split_at_mut(j);
      let a = read_chunks_in(low, ladder, c, work);
      let b = read_chunks_in(high, ladder, c, work);
      if b == 0 {
        return a;
      }
      let factor = part(ladder, j - 1, j);
      let d = slice_significant(factor);
      let (product, scratch) = work.split_at_mut(k);
      // b <= k-j and d <= j, so even the untrimmed product fits.
      let (dst, pad) = product.split_at_mut(b + d);
      multiply(
        dst,
        high.split_at(b).0,
        factor.split_at(d).0,
        scratch,
        THRESHOLDS,
      );
      clear(pad);
      let carry = add_assign(product, low.split_at(a).0);
      debug_assert!(!carry);
      copy_limbs(x, product);
      slice_significant(x)
    }

    pub(crate) const fn input_tree_in(
      src: input::Input<'_>,
      plan: input::Plan,
      limit: input::Limit,
      work: &mut [Limb],
    ) -> Result<usize, ParseIntError> {
      let group = plan.group;
      let scan = plan.scan;
      let k = group.slots(scan);
      debug_assert!(k > input::LEAF && work.len() >= input_need(k));
      let (x, tail) = work.split_at_mut(k);
      let (ladder, scratch) = tail.split_at_mut(2 * output::low_span(k) - 1);
      let c = group.power as Limb;
      fill_ladder(ladder, c, scratch, THRESHOLDS);
      let mut left = 1 + ((scan.count - 1) % group.width as u64) as u32;
      let mut at = k;
      let mut i = scan.start;
      if const { Limb::BITS == 64 } && src.decimal_text() {
        debug_assert!(group.width == 19);
        let (word, got) = src.group::<true>(&mut i, scan.end, left);
        debug_assert!(got == left);
        at -= 1;
        x[at] = word as Limb;
        left = group.width;
        while i < scan.end {
          let word = input::decimal_nineteen_at(src.bytes, i);
          i += 19;
          at -= 1;
          x[at] = word as Limb;
        }
      } else {
        let mut chunk: Limb = 0;
        while i < scan.end {
          let digit = src.digit(i);
          i += 1;
          if digit == input::SKIP {
            continue;
          }
          // The scan excluded invalid bytes. A full group is below C.
          chunk = chunk * src.radix as Limb + digit as Limb;
          left -= 1;
          if left == 0 {
            at -= 1;
            x[at] = chunk;
            chunk = 0;
            left = group.width;
          }
        }
      }
      debug_assert!(at == 0 && left == group.width);
      let n = read_chunks_in(x, ladder, c, scratch);
      // The cap permits a final group past the storage width. Test the
      // full value before narrowing to the destination or reporting junk.
      if !input_fits(x, n, limit) {
        Err(limit.overflow())
      } else if scan.end != src.bytes.len() {
        Err(parse_errors::INVALID_DIGIT)
      } else {
        Ok(n)
      }
    }
  };
}

#[cfg(any(
  test,
  feature = "std",
  feature = "alloc",
  not(target_pointer_width = "16")
))]
pub(crate) use input_tree;

macro_rules! input_rows {
  () => {
    use $crate::int::input;
    $crate::int::limb_layer::stream_rows!();

    /// The crossover counts storage limbs even for packed inputs.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const INPUT_LIMBS: usize = if Limb::BITS == 128 { 375 } else { 750 };
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const INPUT_BITS: u32 = (INPUT_LIMBS as u32 - 1) * Limb::BITS;

    /// A checked magnitude in a borrowed conversion region. The element
    /// type of a tree may differ from the destination limb.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    enum Parsed<'a> {
      #[cfg(any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      ))]
      Scalar(u128),
      #[cfg(any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      ))]
      Native(&'a [Limb]),
      #[cfg(any(
        feature = "std",
        feature = "alloc",
        not(target_pointer_width = "16")
      ))]
      Words(&'a [u64]),
      #[cfg(any(
        feature = "std",
        feature = "alloc",
        not(target_pointer_width = "16")
      ))]
      Wide(&'a [u128]),
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr"),
      not(target_pointer_width = "16")
    ))]
    impl Parsed<'_> {
      #[cfg(any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      ))]
      const fn is_zero(&self) -> bool {
        match *self {
          Self::Scalar(value) => value == 0,
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            all(feature = "triomphe", target_has_atomic = "ptr")
          ))]
          Self::Native(x) => slice_significant(x) == 0,
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            not(target_pointer_width = "16")
          ))]
          Self::Words(x) => {
            let mut i = 0;
            while i < x.len() {
              if x[i] != 0 {
                return false;
              }
              i += 1;
            }
            true
          }
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            not(target_pointer_width = "16")
          ))]
          Self::Wide(x) => {
            let mut i = 0;
            while i < x.len() {
              if x[i] != 0 {
                return false;
              }
              i += 1;
            }
            true
          }
        }
      }

      #[inline]
      const fn write_into<const N: usize>(self, out: &mut [Limb; N]) {
        match self {
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            all(feature = "triomphe", target_has_atomic = "ptr")
          ))]
          Self::Scalar(value) => {
            set_word(out, 0, value as u64);
            set_word(out, 1, (value >> 64) as u64);
          }
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            all(feature = "triomphe", target_has_atomic = "ptr")
          ))]
          Self::Native(x) => copy_limbs(out.split_at_mut(x.len()).0, x),
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            not(target_pointer_width = "16")
          ))]
          Self::Words(x) => {
            let mut i = 0;
            while i < x.len() {
              set_word(out, i, x[i]);
              i += 1;
            }
          }
          #[cfg(any(
            feature = "std",
            feature = "alloc",
            not(target_pointer_width = "16")
          ))]
          Self::Wide(x) => {
            debug_assert!(Limb::BITS == 128);
            let mut i = 0;
            while i < x.len() {
              out[i] = x[i] as Limb;
              i += 1;
            }
          }
        }
      }

      #[inline]
      const fn into_array<const N: usize>(self) -> [Limb; N] {
        let mut out = [0; N];
        self.write_into(&mut out);
        out
      }
    }

    /// `used` is the significant length. A negative boundary must
    /// have its high bit alone, with all lower words zero.
    const fn input_fits(x: &[Limb], used: usize, limit: input::Limit) -> bool {
      debug_assert!(used != 0);
      let high = x[used - 1];
      let width =
        (used as u64 - 1) * Limb::BITS as u64 + (Limb::BITS - high.leading_zeros()) as u64;
      width <= limit.exponent as u64
        || (limit.inclusive
          && width == limit.exponent as u64 + 1
          && high.is_power_of_two()
          && slice_significant(x.split_at(used - 1).0) == 0)
    }

    /// Multiply just the live prefix. A u64 carry can span several
    /// narrow limbs. Reject it before any access past the region.
    /// The input or the added chunk must be nonzero, and the scale positive.
    #[inline]
    pub(crate) const fn append_chunk_assign(
      x: &mut [Limb],
      used: usize,
      scale: u64,
      chunk: u64,
      limit: input::Limit,
    ) -> Option<usize> {
      let mut carry = chunk;
      let mut i = 0;
      while i < used {
        (x[i], carry) = mul_cofactor(x[i], scale, carry);
        i += 1;
      }
      store_input_carry(x, used, carry, limit)
    }

    const fn store_input_carry(
      x: &mut [Limb],
      mut used: usize,
      mut carry: u64,
      limit: input::Limit,
    ) -> Option<usize> {
      while carry != 0 {
        if used == x.len() {
          return None;
        }
        x[used] = carry as Limb;
        used += 1;
        carry = carry.unbounded_shr(Limb::BITS);
      }
      if input_fits(x, used, limit) {
        Some(used)
      } else {
        None
      }
    }

    /// The valid digits of a partial group decide overflow before a
    /// following invalid byte. A failed group contains no earlier junk.
    const fn plain_into<const DECIMAL: bool>(
      x: &mut [Limb],
      src: input::Input<'_>,
      mut pos: usize,
      end: usize,
      limit: input::Limit,
    ) -> Result<usize, ParseIntError> {
      let (factor, width) = output::chunk_of(src.radix as u64);
      let mut used = 0;
      while pos < end {
        let (chunk, count) = src.group::<DECIMAL>(&mut pos, end, width);
        if count != 0 {
          debug_assert!(used != 0 || chunk != 0);
          let scale = if count == width {
            factor
          } else {
            (src.radix as u64).pow(count)
          };
          used = match append_chunk_assign(x, used, scale, chunk, limit) {
            Some(n) => n,
            None => return Err(limit.overflow()),
          };
        }
        if count < width {
          break;
        }
      }
      if pos < src.bytes.len() {
        Err(parse_errors::INVALID_DIGIT)
      } else {
        Ok(used)
      }
    }

    /// A full-array product on the common widths. Seed with the first
    /// nonzero group without multiplying a zero accumulator.
    #[inline]
    const fn fixed_input<const N: usize, const DECIMAL: bool>(
      src: input::Input<'_>,
      limit: input::Limit,
      mut pos: usize,
    ) -> Result<[Limb; N], ParseIntError> {
      let (factor, width) = if DECIMAL {
        const { output::chunk_of(10) }
      } else {
        output::chunk_of(src.radix as u64)
      };
      let mut x = [0; N];
      let mut started = false;
      while pos < src.bytes.len() {
        let (chunk, count) = src.group::<DECIMAL>(&mut pos, src.bytes.len(), width);
        if count != 0 {
          if !started {
            debug_assert!(chunk != 0);
            if !limit.scalar(chunk as u128) {
              return Err(limit.overflow());
            }
            set_word(&mut x, 0, chunk);
            started = true;
          } else {
            let scale = if count == width {
              factor
            } else {
              (src.radix as u64).pow(count)
            };
            x = match append_chunk(&x, scale, chunk, limit.exponent, limit.inclusive) {
              Some(value) => value,
              None => return Err(limit.overflow()),
            };
          }
        }
        if count < width {
          break;
        }
      }
      if pos == src.bytes.len() {
        Ok(x)
      } else {
        Err(parse_errors::INVALID_DIGIT)
      }
    }

    /// A byte slice has just one failure result, so it can be grouped
    /// from the right. Only the leading group can be short. Seed it
    /// directly and use a constant multiplier for every following group.
    #[inline]
    const fn fixed_decimal_be<const N: usize>(mut digits: &[u8], bits: u32) -> Option<[Limb; N]> {
      while let [0, rest @ ..] = digits {
        digits = rest;
      }
      let len = digits.len();
      let first = if len <= 19 { len } else { 1 + (len - 1) % 19 };
      let (head, mut rest) = digits.split_at(first);
      let mut seed = 0u64;
      let mut i = 0;
      while i < head.len() {
        let digit = head[i];
        if digit > 9 {
          return None;
        }
        seed = seed * 10 + digit as u64;
        i += 1;
      }
      if bits < 64 && seed >> bits != 0 {
        return None;
      }
      let mut value = [0; N];
      set_word(&mut value, 0, seed);
      while let Some((group, tail)) = rest.split_first_chunk::<19>() {
        let Some(chunk) = input::raw_decimal_group(group) else {
          return None;
        };
        let Some(next) = append_chunk(&value, 10u64.pow(19), chunk, bits, false) else {
          return None;
        };
        value = next;
        rest = tail;
      }
      debug_assert!(rest.is_empty());
      Some(value)
    }

    /// Raw digits or unseparated text. Track the scale alongside the
    /// group so a short final group never needs a separate power.
    #[inline]
    const fn fixed_radix<const N: usize, const RAW: bool>(
      src: input::Input<'_>,
      limit: input::Limit,
      mut pos: usize,
    ) -> Result<[Limb; N], ParseIntError> {
      let radix = src.radix;
      let width = output::RADIX_WIDTH[radix as usize] as usize;
      let mut value = [0; N];
      let mut first = true;
      while pos < src.bytes.len() {
        let end = pos + smaller(width, src.bytes.len() - pos);
        let (mut chunk, mut scale) = (0u64, 1u64);
        while pos < end {
          let digit = if RAW {
            let i = if matches!(src.kind, input::Kind::Big) {
              pos
            } else {
              src.bytes.len() - 1 - pos
            };
            let d = src.bytes[i] as u32;
            if d >= radix {
              return Err(parse_errors::INVALID_DIGIT);
            }
            d
          } else {
            let d = input::ASCII_DIGIT[src.bytes[pos] as usize] as u32;
            if d >= radix {
              break;
            }
            d
          };
          pos += 1;
          chunk = chunk * radix as u64 + digit as u64;
          scale *= radix as u64;
        }
        // Check even a short seed before storing it in a narrow array.
        if first {
          if limit.exponent < 64 && !limit.scalar(chunk as u128) {
            return Err(limit.overflow());
          }
          set_word(&mut value, 0, chunk);
          first = false;
        } else if scale != 1 {
          value = match append_chunk(&value, scale, chunk, limit.exponent, limit.inclusive) {
            Some(next) => next,
            None => return Err(limit.overflow()),
          };
        }
        // The valid prefix of a failed group can already be out of range.
        if pos < end {
          return Err(parse_errors::INVALID_DIGIT);
        }
      }
      Ok(value)
    }

    /// At most ceil(capacity/4) significant hex digits can fit. They
    /// fit the physical array and every proper prefix is in range, so
    /// any invalid byte precedes overflow even when read backwards.
    const fn hex_input<const N: usize>(
      mut src: input::Input<'_>,
      limit: input::Limit,
    ) -> Result<[Limb; N], ParseIntError> {
      let whole = (limit.exponent / 4) as u64;
      if src.bytes.len() as u64 > whole {
        while let [b'0', rest @ ..] = src.bytes {
          src.bytes = rest;
        }
        let cap = limit.capacity().div_ceil(4) as u64;
        if src.bytes.len() as u64 > cap {
          // A valid prefix of cap + 1 digits is already too large.
          let scan = src.scan::<false>(cap);
          return if scan.fits_binary(4, limit) {
            Err(parse_errors::INVALID_DIGIT)
          } else {
            Err(limit.overflow())
          };
        }
      }
      let (head, groups) = src.bytes.as_rchunks::<8>();
      let mut out = [0; N];
      let mut i = groups.len();
      while i != 0 {
        i -= 1;
        let Some(word) = input::hex_eight(u64::from_be_bytes(groups[i])) else {
          return Err(parse_errors::INVALID_DIGIT);
        };
        // The last starting bit fits u32 even if the rounded end does not.
        let pos = (groups.len() - 1 - i) as u32 * 32;
        place_group(&mut out, pos, word as u64);
      }
      if !head.is_empty() {
        let mut word = 0;
        let mut j = 0;
        while j < head.len() {
          let Some(digit) = (head[j] as char).to_digit(16) else {
            return Err(parse_errors::INVALID_DIGIT);
          };
          word = (word << 4) | digit as u64;
          j += 1;
        }
        place_group(&mut out, groups.len() as u32 * 32, word);
      }
      if src.bytes.len() as u64 > whole {
        // The first byte was nonzero and all digits have passed validation.
        let used = (src.bytes.len() - 1) / (Limb::BITS as usize / 4) + 1;
        if !input_fits(&out, used, limit) {
          return Err(limit.overflow());
        }
      }
      Ok(out)
    }

    /// A valid nonzero group starts below the limit. Only the last
    /// partial group can straddle the top of the destination.
    const fn pack_into(out: &mut [Limb], src: input::Input<'_>, start: usize, shift: u32) -> bool {
      let mut pos = src.bytes.len();
      let mut offset = 0u64;
      while pos > start {
        pos -= 1;
        let digit = src.digit(pos);
        if digit == input::INVALID {
          return false;
        }
        if digit == input::SKIP {
          continue;
        }
        let i = (offset / Limb::BITS as u64) as usize;
        let at = (offset % Limb::BITS as u64) as u32;
        out[i] |= (digit as Limb) << at;
        if at + shift > Limb::BITS && i + 1 < out.len() {
          out[i + 1] |= (digit as Limb) >> (Limb::BITS - at);
        }
        offset += shift as u64;
      }
      true
    }

    const fn binary_input<const N: usize>(
      src: input::Input<'_>,
      limit: input::Limit,
      known: Option<input::Scan>,
    ) -> Result<[Limb; N], ParseIntError> {
      let shift = src.radix.ilog2();
      // If even full groups fit, overflow is impossible. A backward
      // pass can validate the digits while packing them.
      let start = if src.bytes.len() as u64 <= (limit.exponent / shift) as u64 {
        0
      } else {
        let scan = match known {
          Some(s) => s,
          None => src.scan::<false>(limit.capacity().div_ceil(shift) as u64),
        };
        if !scan.fits_binary(shift, limit) {
          return Err(limit.overflow());
        }
        if scan.end != src.bytes.len() {
          return Err(parse_errors::INVALID_DIGIT);
        }
        if scan.count == 0 {
          return Ok([0; N]);
        }
        scan.start
      };
      let mut out = [0; N];
      if pack_into(&mut out, src, start, shift) {
        Ok(out)
      } else {
        Err(parse_errors::INVALID_DIGIT)
      }
    }

    /// The largest group of a working word. C^ceil(M/f) >= 2^M for
    /// f=floor(log2 C), even at the inclusive negative limit.
    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn input_group(radix: u32) -> input::Group {
      if Limb::BITS == 128 {
        let (power, width) = if radix == 10 {
          (TEN_POW, MAX_STEP)
        } else {
          log_group(radix as Limb)
        };
        input::Group {
          power: power as u128,
          width,
        }
      } else {
        let (power, width) = output::chunk_of(radix as u64);
        input::Group {
          power: power as u128,
          width,
        }
      }
    }

    #[cfg(any(test, feature = "std", feature = "alloc", not(target_pointer_width = "16")))]
    const fn input_plan<const N: usize, const SCALAR: bool>(
      src: input::Input<'_>,
      limit: input::Limit,
      known: Option<input::Scan>,
    ) -> Result<input::Plan, ParseIntError> {
      let group = input_group(src.radix);
      let cap = group.cap(limit);
      let scan = match known {
        Some(s) => s,
        None => src.scan::<SCALAR>(cap),
      };
      let f = src.radix.ilog2();
      // Validate the next byte before charging a digit. One digit
      // beyond the cap proves overflow even if junk follows it.
      if scan.count > cap
        || (scan.count != 0 && (scan.count - 1) * f as u64 >= limit.capacity() as u64)
      {
        return Err(limit.overflow());
      }
      let mut upper = scan.count * (f + 1) as u64;
      if const { N >= INPUT_LIMBS } && upper > INPUT_BITS as u64 && limit.capacity() > INPUT_BITS {
        // Use the tight estimate only when a tree is possible. This
        // upper bound may choose an algorithm but can never reject.
        let h = (src.radix as u64) << (63 - f);
        let log = log2_lower(h, f, 48) + 2;
        upper = (log * scan.count as u128).div_ceil(1u128 << 48) as u64;
      }
      if scan.end != src.bytes.len() && (src.is_raw() || upper <= limit.exponent as u64) {
        return Err(parse_errors::INVALID_DIGIT);
      }
      let bits = if upper < limit.capacity() as u64 {
        upper as u32
      } else {
        limit.capacity()
      };
      Ok(input::Plan { group, scan, bits })
    }

    #[cfg(not(target_pointer_width = "16"))]
    #[inline(never)]
    const fn stack_input_tree<const N: usize>(
      src: input::Input<'_>,
      plan: input::Plan,
      limit: input::Limit,
    ) -> Result<[Limb; N], ParseIntError> {
      if const { Limb::BITS == 128 } {
        let mut arrays = [[0u128; N]; 8];
        let work = arrays.as_flattened_mut();
        let n = match $crate::int::unsigned::b128::input_tree_in(src, plan, limit, work) {
          Ok(n) => n,
          Err(e) => return Err(e),
        };
        Ok(Parsed::Wide(work.split_at(n).0).into_array())
      } else {
        // The number of u64 arrays with the size of eight storage arrays.
        let mut arrays = [[0u64; N]; LIMB_BYTES];
        let work = arrays.as_flattened_mut();
        let n = match $crate::int::unsigned::b64::input_tree_in(src, plan, limit, work) {
          Ok(n) => n,
          Err(e) => return Err(e),
        };
        Ok(Parsed::Words(work.split_at(n).0).into_array())
      }
    }

    #[inline]
    const fn read_inline<const N: usize>(
      src: input::Input<'_>,
      limit: input::Limit,
      known: Option<input::Scan>,
    ) -> Result<[Limb; N], ParseIntError> {
      if src.radix == 16 && matches!(src.kind, input::Kind::Text) {
        return hex_input(src, limit);
      }
      if src.radix.is_power_of_two() {
        return binary_input(src, limit, known);
      }
      if const { N <= (1024 / Limb::BITS) as usize } {
        let start = src.plain_start(known);
        return match src.kind {
          input::Kind::Text if src.radix == 10 => fixed_input::<N, true>(src, limit, start),
          input::Kind::Text if src.radix > 10 || const { N > (512 / Limb::BITS) as usize } => {
            fixed_radix::<N, false>(src, limit, start)
          }
          input::Kind::Text | input::Kind::Literal => fixed_input::<N, false>(src, limit, start),
          input::Kind::Big | input::Kind::Little => fixed_radix::<N, true>(src, limit, start),
        };
      }
      #[cfg(target_pointer_width = "16")]
      let (start, end) = (src.plain_start(known), src.bytes.len());
      #[cfg(not(target_pointer_width = "16"))]
      let (start, end) = if const {
        N >= INPUT_LIMBS && arrays_fit_object(8, N) && !over_budget(8, 1, N)
      }
        && limit.capacity() > INPUT_BITS
        && src.bytes.len() as u64 > (INPUT_BITS / (src.radix.ilog2() + 1)) as u64
      {
        // K <= ceil(8N*W/(7u)), J <= 2K/3. Even with recursive
        // multiplication the regions total less than 35K/6 words.
        const {
          let capacity = N.saturating_mul(if Limb::BITS == 128 { 8 } else { LIMB_BYTES });
          if N >= INPUT_LIMBS {
            let k = capacity.div_ceil(7);
            assert!(5 * k + (k * 5) / 6 <= capacity);
          }
        }
        let plan = match input_plan::<N, false>(src, limit, known) {
          Ok(p) => p,
          Err(e) => return Err(e),
        };
        if plan.bits > INPUT_BITS {
          return stack_input_tree::<N>(src, plan, limit);
        }
        (plan.scan.start, plan.scan.end)
      } else {
        (src.plain_start(known), src.bytes.len())
      };
      let mut out = [0; N];
      let result = if src.decimal_text() {
        plain_into::<true>(&mut out, src, start, end, limit)
      } else {
        plain_into::<false>(&mut out, src, start, end, limit)
      };
      match result {
        Ok(_) => Ok(out),
        Err(e) => Err(e),
      }
    }

    /// A token validated by the literal grammar. Reuse its scan so
    /// even a separated binary token needs just one further traversal.
    pub(crate) const fn literal_magnitude<const N: usize>(
      src: input::Input<'_>,
      scan: input::Scan,
      limit: input::Limit,
    ) -> Result<[Limb; N], ParseIntError> {
      read_inline(src, limit, Some(scan))
    }

    #[cfg(any(feature = "std", feature = "alloc"))]
    fn with_input_work<const N: usize, R>(
      src: input::Input<'_>,
      limit: input::Limit,
      known: Option<input::Scan>,
      finish: impl FnOnce(Parsed<'_>) -> R,
    ) -> Result<R, ParseIntError> {
      let plan = input_plan::<N, true>(src, limit, known)?;
      if let Some(value) = plan.scan.scalar {
        if !limit.scalar(value) {
          return Err(limit.overflow());
        }
        if plan.scan.end != src.bytes.len() {
          return Err(parse_errors::INVALID_DIGIT);
        }
        return Ok(finish(Parsed::Scalar(value)));
      }
      if limit.capacity() <= 128 {
        return Err(limit.overflow());
      }
      if const { N >= INPUT_LIMBS } && plan.bits > INPUT_BITS {
        let k = plan.group.slots(plan.scan);
        if const { Limb::BITS == 128 } {
          use $crate::int::unsigned::b128 as words;
          let need = words::input_need(k);
          if words::fits_allocation(need, isize::MAX as usize) {
            return words::with_work(need, |work| {
              let n = words::input_tree_in(src, plan, limit, work)?;
              Ok(finish(Parsed::Wide(&work[..n])))
            });
          }
        } else {
          use $crate::int::unsigned::b64 as words;
          let need = words::input_need(k);
          if words::fits_allocation(need, isize::MAX as usize) {
            return words::with_work(need, |work| {
              let n = words::input_tree_in(src, plan, limit, work)?;
              Ok(finish(Parsed::Words(&work[..n])))
            });
          }
        }
      }
      // The possible significant length is at most the storage width,
      // so the fallback always fits an allocation of its own.
      let need = plan.bits.div_ceil(Limb::BITS) as usize;
      with_work(need, |work| {
        let n = if src.decimal_text() {
          plain_into::<true>(work, src, plan.scan.start, plan.scan.end, limit)?
        } else {
          plain_into::<false>(work, src, plan.scan.start, plan.scan.end, limit)?
        };
        Ok(finish(Parsed::Native(&work[..n])))
      })
    }

    #[inline]
    fn read_at<const N: usize>(
      src: input::Input<'_>,
      limit: input::Limit,
      place: Work,
    ) -> Result<[Limb; N], ParseIntError> {
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap()
        && const { spills(if N >= INPUT_LIMBS { 8 } else { 1 }, N) }
        && !src.radix.is_power_of_two()
      {
        return with_input_work::<N, _>(src, limit, None, |value| value.into_array());
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      read_inline(src, limit, None)
    }

    #[inline]
    pub(crate) fn read_ruint_at<const N: usize>(
      digits: &[u8],
      radix: u32,
      bits: u32,
      place: Work,
    ) -> Result<[Limb; N], ParseIntError> {
      let limit = input::Limit::new(bits, false, false);
      if radix == 10 {
        // Syntax precedes range. Keep the eight-digit decoder for
        // unseparated strings, without copying or accepting a sign.
        let mut separated = false;
        for &d in digits {
          if d == b'_' {
            separated = true;
          } else if !d.is_ascii_digit() {
            return Err(parse_errors::INVALID_DIGIT);
          }
        }
        return read_at(input::Input::text(digits, radix, separated), limit, place);
      }
      // Within this field overflow can only occur at the very last
      // digit, so the packed hex reader already gives syntax priority.
      if radix == 16 && digits.len() as u64 <= bits.div_ceil(4) as u64 && !digits.contains(&b'_') {
        return hex_input(input::Input::text(digits, 16, false), limit);
      }
      let src = input::Input::text(digits, radix, true);
      if digits.len() as u64 <= (bits / radix.ilog2()) as u64 {
        return binary_input(src, limit, None);
      }
      let scan = src.scan::<false>(u64::MAX);
      if scan.end != digits.len() {
        return Err(parse_errors::INVALID_DIGIT);
      }
      binary_input(src, limit, Some(scan))
    }

    #[inline]
    pub(crate) const fn hex_input_digits<const N: usize>(
      digits: &[u8],
      bits: u32,
    ) -> Result<[Limb; N], ParseIntError> {
      hex_input(
        input::Input::text(digits, 16, false),
        input::Limit::new(bits, false, false),
      )
    }

    #[cfg(feature = "async-graphql")]
    #[inline]
    pub(crate) fn negative_hex_at<const N: usize>(
      digits: &[u8],
      bits: u32,
      place: Work,
    ) -> Result<[Limb; N], ParseIntError> {
      let src = input::Input::text(digits, 16, false);
      let mut out = read_at(src, input::Limit::new(bits, true, true), place)?;
      negate_in_place(&mut out);
      Ok(out)
    }

    #[inline]
    pub(crate) fn from_str_radix_bits_at<const N: usize>(
      bytes: &[u8],
      radix: u32,
      bits: u32,
      signed: bool,
      place: Work,
    ) -> Result<[Limb; N], ParseIntError> {
      let (src, limit) = input::Input::string(bytes, radix, bits, signed)?;
      let mut out = read_at(src, limit, place)?;
      if limit.negative {
        negate_in_place(&mut out);
      }
      Ok(out)
    }

    #[inline]
    pub(crate) fn checked_read_digits_at<const N: usize>(
      digits: &[u8],
      be: bool,
      radix: u32,
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      // The small plain reader needs at most one array. Keep its
      // direct Option path when it fits or cannot spill.
      if const { N <= (1024 / Limb::BITS) as usize }
        && (const {
          !cfg!(any(feature = "std", feature = "alloc"))
            || N.saturating_mul(LIMB_BYTES) <= $crate::WORK_STACK
        } || !place.is_heap())
      {
        return checked_read_digits(digits, be, radix, bits);
      }
      read_at(
        input::Input::raw(digits, radix, be),
        input::Limit::new(bits, false, false),
        place,
      )
      .ok()
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn pack_validated_hex<const N: usize>(out: &mut [Limb; N], digits: &[u8]) {
      let (head, groups) = digits.as_rchunks::<8>();
      let mut i = groups.len();
      while i != 0 {
        i -= 1;
        let Some(word) = input::hex_eight(u64::from_be_bytes(groups[i])) else {
          unreachable!();
        };
        let pos = (groups.len() - 1 - i) as u32 * 32;
        place_group(out, pos, word as u64);
      }
      if !head.is_empty() {
        let mut word = 0;
        let mut j = 0;
        while j < head.len() {
          let Some(digit) = (head[j] as char).to_digit(16) else {
            unreachable!();
          };
          word = (word << 4) | digit as u64;
          j += 1;
        }
        place_group(out, groups.len() as u32 * 32, word);
      }
    }

    /// Validates a power-of-two input read-only, and rejects zero where `nonzero`.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    fn binary_scan(
      src: input::Input<'_>,
      limit: input::Limit,
      nonzero: bool,
      known: Option<input::Scan>,
    ) -> Result<input::Scan, ParseIntError> {
      let shift = src.radix.ilog2();
      let scan = match known {
        Some(s) => s,
        None => src.scan::<false>(limit.capacity().div_ceil(shift) as u64),
      };
      if !scan.fits_binary(shift, limit) {
        return Err(limit.overflow());
      }
      if scan.end != src.bytes.len() {
        return Err(parse_errors::INVALID_DIGIT);
      }
      if nonzero && scan.count == 0 {
        return Err(parse_errors::ZERO);
      }
      Ok(scan)
    }

    /// Validates a power-of-two input read-only and packs directly into the freshly allocated
    /// owner, avoiding any stack array of the width.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn binary_at_with<const N: usize, P>(
      src: input::Input<'_>,
      limit: input::Limit,
      nonzero: bool,
      known: Option<input::Scan>,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      let scan = binary_scan(src, limit, nonzero, known)?;
      if scan.count == 0 {
        return Ok(alloc_zero());
      }
      let shift = src.radix.ilog2();
      let mut value = alloc_zero();
      let out = payload_mut(&mut value);
      if src.radix == 16 && matches!(src.kind, input::Kind::Text) {
        pack_validated_hex(out, src.bytes.split_at(scan.start).1);
      } else {
        let ok = pack_into(out, src, scan.start, shift);
        debug_assert!(ok);
      }
      if limit.negative {
        negate_in_place(out);
      }
      Ok(value)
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
    fn stack_input_tree_with<const N: usize, R>(
      src: input::Input<'_>,
      plan: input::Plan,
      limit: input::Limit,
      finish: impl FnOnce(Parsed<'_>) -> Result<R, ParseIntError>,
    ) -> Result<R, ParseIntError> {
      if const { Limb::BITS == 128 } {
        let mut arrays = [[0u128; N]; 8];
        let work = arrays.as_flattened_mut();
        let n = $crate::int::unsigned::b128::input_tree_in(src, plan, limit, work)?;
        finish(Parsed::Wide(work.split_at(n).0))
      } else {
        let mut arrays = [[0u64; N]; LIMB_BYTES];
        let work = arrays.as_flattened_mut();
        let n = $crate::int::unsigned::b64::input_tree_in(src, plan, limit, work)?;
        finish(Parsed::Words(work.split_at(n).0))
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn plain_region_local<const N: usize, R>(
      src: input::Input<'_>,
      start: usize,
      end: usize,
      limit: input::Limit,
      finish: impl FnOnce(Parsed<'_>) -> Result<R, ParseIntError>,
    ) -> Result<R, ParseIntError> {
      let mut buf = [0; LOCAL_LIMBS];
      let n = smaller(N, LOCAL_LIMBS);
      let used = if src.decimal_text() {
        plain_into::<true>(buf.split_at_mut(n).0, src, start, end, limit)?
      } else {
        plain_into::<false>(buf.split_at_mut(n).0, src, start, end, limit)?
      };
      finish(Parsed::Native(buf.split_at(used).0))
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn plain_region_array<const N: usize, R>(
      src: input::Input<'_>,
      start: usize,
      end: usize,
      limit: input::Limit,
      finish: impl FnOnce(Parsed<'_>) -> Result<R, ParseIntError>,
    ) -> Result<R, ParseIntError> {
      let mut buf = [0; N];
      let used = if src.decimal_text() {
        plain_into::<true>(&mut buf, src, start, end, limit)?
      } else {
        plain_into::<false>(&mut buf, src, start, end, limit)?
      };
      finish(Parsed::Native(buf.split_at(used).0))
    }

    /// Reads the magnitude of `src`, whose radix is no power of two, into working space and gives
    /// it to `finish`. A `known` scan has kept the scalar of a short one.
    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn with_magnitude<const N: usize, R>(
      src: input::Input<'_>,
      limit: input::Limit,
      place: Work,
      known: Option<input::Scan>,
      finish: impl FnOnce(Parsed<'_>) -> Result<R, ParseIntError>,
    ) -> Result<R, ParseIntError> {
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && const { spills(if N >= INPUT_LIMBS { 8 } else { 1 }, N) } {
        return with_input_work::<N, _>(src, limit, known, finish)?;
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      #[cfg(target_pointer_width = "16")]
      let (start, end) = (src.plain_start(known), src.bytes.len());
      #[cfg(not(target_pointer_width = "16"))]
      let (start, end) = if const {
        N >= INPUT_LIMBS && arrays_fit_object(8, N) && !over_budget(8, 1, N)
      }
        && limit.capacity() > INPUT_BITS
        && src.bytes.len() as u64 > (INPUT_BITS / (src.radix.ilog2() + 1)) as u64
      {
        let plan = input_plan::<N, false>(src, limit, known)?;
        if plan.bits > INPUT_BITS {
          return stack_input_tree_with::<N, R>(src, plan, limit, finish);
        }
        (plan.scan.start, plan.scan.end)
      } else {
        (src.plain_start(known), src.bytes.len())
      };
      let rem_digits = (end - start) as u64;
      let upper_limbs = rem_digits
        .saturating_mul((src.radix.ilog2() + 1) as u64)
        .div_ceil(Limb::BITS as u64);
      if const { cfg!(target_pointer_width = "16") || N > LOCAL_LIMBS }
        && upper_limbs <= LOCAL_LIMBS as u64
      {
        plain_region_local::<N, R>(src, start, end, limit, finish)
      } else {
        plain_region_array::<N, R>(src, start, end, limit, finish)
      }
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn read_at_with<const N: usize, P>(
      src: input::Input<'_>,
      limit: input::Limit,
      nonzero: bool,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      if src.radix.is_power_of_two() {
        return binary_at_with::<N, P>(src, limit, nonzero, None, alloc_zero, payload_mut);
      }
      with_magnitude::<N, P>(src, limit, place, None, |parsed| {
        if nonzero && parsed.is_zero() {
          return Err(parse_errors::ZERO);
        }
        let mut value = alloc_zero();
        let out = payload_mut(&mut value);
        parsed.write_into(out);
        if limit.negative {
          negate_in_place(out);
        }
        Ok(value)
      })
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn from_str_radix_at_with<const N: usize, const SIGNED: bool, P>(
      bytes: &[u8],
      radix: u32,
      bits: u32,
      nonzero: bool,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      let (src, limit) = input::Input::string(bytes, radix, bits, SIGNED)?;
      read_at_with::<N, P>(src, limit, nonzero, place, alloc_zero, payload_mut)
    }

    /// `true` if [`from_str_radix_at_with`] reads `bytes`. It stores no result: a power of two, a
    /// value of up to 128 bits and a text of too few digits to pass the width are only scanned, and
    /// a longer text is read into working space alone.
    #[cfg(all(
      feature = "async-graphql",
      any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      )
    ))]
    pub(crate) fn reads_str_radix_at<const N: usize>(
      bytes: &[u8],
      radix: u32,
      bits: u32,
      signed: bool,
      nonzero: bool,
      place: Work,
    ) -> bool {
      let Ok((src, limit)) = input::Input::string(bytes, radix, bits, signed) else {
        return false;
      };
      if src.radix.is_power_of_two() {
        return binary_scan(src, limit, nonzero, None).is_ok();
      }
      let log = src.radix.ilog2();
      // `count` digits are at least `radix^(count - 1)`, so a longer text holds too large a number.
      let cap = u64::from(limit.capacity() / log) + 1;
      let scan = src.scan::<true>(cap);
      if scan.end != src.bytes.len() || scan.count > cap {
        return false;
      }
      if let Some(value) = scan.scalar {
        return limit.scalar(value) && (!nonzero || value != 0);
      }
      // They are below `radix^count`, so only a number of nearly the full width is read.
      scan.count * u64::from(log + 1) <= u64::from(limit.exponent)
        || with_magnitude::<N, _>(src, limit, place, Some(scan), |_| Ok(())).is_ok()
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn checked_read_digits_at_with<const N: usize, P>(
      digits: &[u8],
      be: bool,
      radix: u32,
      bits: u32,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Option<P> {
      read_at_with::<N, P>(
        input::Input::raw(digits, radix, be),
        input::Limit::new(bits, false, false),
        false,
        place,
        alloc_zero,
        payload_mut,
      )
      .ok()
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn read_ruint_at_with<const N: usize, P>(
      digits: &[u8],
      radix: u32,
      bits: u32,
      nonzero: bool,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      let limit = input::Limit::new(bits, false, false);
      if radix == 10 {
        let mut separated = false;
        for &d in digits {
          if d == b'_' {
            separated = true;
          } else if !d.is_ascii_digit() {
            return Err(parse_errors::INVALID_DIGIT);
          }
        }
        return read_at_with::<N, P>(
          input::Input::text(digits, radix, separated),
          limit,
          nonzero,
          place,
          alloc_zero,
          payload_mut,
        );
      }
      let src = input::Input::text(digits, radix, true);
      let scan = src.scan::<false>(u64::MAX);
      if scan.end != digits.len() {
        return Err(parse_errors::INVALID_DIGIT);
      }
      binary_at_with::<N, P>(src, limit, nonzero, Some(scan), alloc_zero, payload_mut)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline]
    pub(crate) fn read_hex_digits_at_with<const N: usize, P>(
      digits: &[u8],
      bits: u32,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      binary_at_with::<N, P>(
        input::Input::text(digits, 16, false),
        input::Limit::new(bits, false, false),
        false,
        None,
        alloc_zero,
        payload_mut,
      )
    }

    #[cfg(all(
      feature = "async-graphql",
      any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      )
    ))]
    #[inline]
    pub(crate) fn negative_hex_at_with<const N: usize, P>(
      digits: &[u8],
      bits: u32,
      nonzero: bool,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Result<P, ParseIntError> {
      binary_at_with::<N, P>(
        input::Input::text(digits, 16, false),
        input::Limit::new(bits, true, true),
        nonzero,
        None,
        alloc_zero,
        payload_mut,
      )
    }

    /// `true` if [`negative_hex_at_with`] reads `digits`.
    #[cfg(all(
      feature = "async-graphql",
      any(
        feature = "std",
        feature = "alloc",
        all(feature = "triomphe", target_has_atomic = "ptr")
      )
    ))]
    #[inline]
    pub(crate) fn reads_negative_hex_at(digits: &[u8], bits: u32, nonzero: bool) -> bool {
      let src = input::Input::text(digits, 16, false);
      binary_scan(src, input::Limit::new(bits, true, true), nonzero, None).is_ok()
    }
  };
}

pub(crate) use input_rows;

/// The 256-bit binary prefix is common to all arrays. Other streams
/// can leave scalar arithmetic when a group exceeds 128 bits.
macro_rules! stream_rows {
  () => {
    /// Store a group at a validated offset in previously unused bits.
    #[inline]
    pub(crate) const fn place_group(x: &mut [Limb], pos: u32, mut group: u64) {
      let mut i = (pos / Limb::BITS) as usize;
      let mut offset = pos % Limb::BITS;
      while group != 0 {
        x[i] |= (group as Limb) << offset;
        group = group.unbounded_shr(Limb::BITS - offset);
        offset = 0;
        i += 1;
      }
    }

    pub(crate) fn reverse_groups(x: &mut [Limb], bits: u32) {
      let used = bits.div_ceil(Limb::BITS) as usize;
      let live = &mut x[..used];
      live.reverse();
      for word in live.iter_mut() {
        *word = word.reverse_bits();
      }
      let excess = bits % Limb::BITS;
      if excess != 0 {
        shr_assign(live, Limb::BITS - excess);
      }
    }

    fn finish_binary<I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      x: &mut [Limb],
      prefix: &[u64; 4],
      mut pos: u32,
      pending: (u32, u64),
    ) -> Option<()> {
      for (index, &word) in prefix.iter().enumerate() {
        place_group(x, index as u32 * 64, word);
      }
      place_group(x, pending.0, pending.1);
      while let Some((at, word)) = stream.next_bits(&mut pos).ok()? {
        place_group(x, at, word);
      }
      if stream.be {
        reverse_groups(x, pos);
      }
      Some(())
    }

    #[inline(never)]
    fn binary_stream_array<const N: usize, I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      prefix: &[u64; 4],
      pos: u32,
      pending: (u32, u64),
    ) -> Option<[Limb; N]> {
      let mut out = [0; N];
      finish_binary(stream, &mut out, prefix, pos, pending)?;
      Some(out)
    }

    fn binary_stream<const N: usize, I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      place: Work,
    ) -> Option<[Limb; N]> {
      use $crate::int::unsigned::b64;
      let mut prefix = [0u64; 4];
      let mut pos = 0;
      while let Some((start, word)) = stream.next_bits(&mut pos).ok()? {
        // A final partial little-endian group can end beyond bit 256
        // while its last nonzero bit is still in the four words.
        let end = if stream.be {
          pos
        } else {
          start + (64 - word.leading_zeros())
        };
        if end > 256 {
          #[cfg(any(feature = "std", feature = "alloc"))]
          if place.is_heap() && const { spills(1, N) } {
            let need = stream.bits.div_ceil(Limb::BITS) as usize;
            return with_work(need, |x| {
              finish_binary(stream, x, &prefix, pos, (start, word))?;
              Some(Parsed::Native(x).into_array())
            });
          }
          #[cfg(not(any(feature = "std", feature = "alloc")))]
          let _ = place;
          return binary_stream_array(stream, &prefix, pos, (start, word));
        }
        b64::place_group(&mut prefix, start, word);
      }
      if stream.be {
        b64::reverse_groups(&mut prefix, pos);
      }
      let mut out = [0; N];
      for (i, word) in prefix.into_iter().enumerate() {
        set_word(&mut out, i, word);
      }
      Some(out)
    }

    /// Store a u128 at the bottom of a zeroed region wider than 128 bits.
    const fn seed_words(x: &mut [Limb], value: u128) -> usize {
      place_group(x, 0, value as u64);
      place_group(x, 64, (value >> 64) as u64);
      (128 - value.leading_zeros()).div_ceil(Limb::BITS) as usize
    }

    /// Add weight * chunk directly. The old value is below the
    /// weight. The carry is at most the multiplier, even with the
    /// addition of a full limb: (β-1)m + m + (β-1) < β(m+1).
    const fn add_weighted(
      value: &mut [Limb],
      weight: &[Limb],
      chunk: u64,
      limit: input::Limit,
    ) -> Option<usize> {
      let mut carry = 0;
      let mut i = 0;
      while i < weight.len() {
        let (product, high) = mul_cofactor(weight[i], chunk, carry);
        let (sum, overflow) = product.overflowing_add(value[i]);
        value[i] = sum;
        carry = high + overflow as u64;
        i += 1;
      }
      store_input_carry(value, i, carry, limit)
    }

    fn finish_stream<I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      seed: input::Seed,
      mut chunk: input::Chunk,
      value: &mut [Limb],
      weight: &mut [Limb],
    ) -> Option<usize> {
      let limit = input::Limit::new(stream.bits, false, false);
      let mut used = seed_words(value, seed.value);
      let mut gap = seed.gap;
      let mut wn = if stream.be {
        0
      } else {
        seed_words(weight, seed.weight)
      };
      loop {
        if stream.be {
          used = append_chunk_assign(value, used, chunk.scale, chunk.value, limit)?;
        } else {
          if chunk.value != 0 {
            if stream.past_weight(gap) {
              return None;
            }
            while gap > 0 {
              wn = append_chunk_assign(weight, wn, stream.factor, 0, limit)?;
              gap -= 1;
            }
            used = add_weighted(value, &weight[..wn], chunk.value, limit)?;
          }
          gap = gap.saturating_add(1);
        }
        chunk = match stream.next_chunk().ok()? {
          Some(next) => next,
          None => return Some(used),
        };
      }
    }

    /// A separate frame keeps the weight off the big-endian path.
    #[inline(never)]
    fn stream_with_weight<const N: usize, I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      seed: input::Seed,
      next: input::Chunk,
      value: &mut [Limb; N],
    ) -> Option<usize> {
      finish_stream(stream, seed, next, value, &mut [0; N])
    }

    #[inline(never)]
    fn stream_array<const N: usize, I: Iterator<Item = u64>>(
      stream: &mut input::Stream<I>,
      seed: input::Seed,
      next: input::Chunk,
    ) -> Option<[Limb; N]> {
      let mut value = [0; N];
      if stream.be {
        finish_stream(stream, seed, next, &mut value, &mut [])?;
      } else {
        stream_with_weight(stream, seed, next, &mut value)?;
      }
      Some(value)
    }

    pub(crate) fn read_base<const N: usize, I: Iterator<Item = u64>>(
      digits: I,
      base: u64,
      be: bool,
      bits: u32,
      place: Work,
    ) -> Option<[Limb; N]> {
      let mut stream = input::Stream::new(digits, base, be, bits);
      if base.is_power_of_two() {
        return binary_stream(&mut stream, place);
      }
      let seed = stream.scalar()?;
      let Some(next) = seed.pending else {
        return Some(from_u128(seed.value));
      };
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && spills(if be { 1 } else { 2 }, N) {
        let n = bits.div_ceil(Limb::BITS) as usize;
        let need = if be { n } else { n.saturating_mul(2) };
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| {
            let (value, weight) = work.split_at_mut(n);
            let used = finish_stream(&mut stream, seed, next, value, weight)?;
            Some(Parsed::Native(&value[..used]).into_array())
          });
        }
      }
      stream_array(&mut stream, seed, next)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn binary_stream_array_with<const N: usize, I: Iterator<Item = u64>, P>(
      stream: &mut input::Stream<I>,
      prefix: &[u64; 4],
      pos: u32,
      pending: (u32, u64),
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Option<P> {
      let mut buf = [0; N];
      finish_binary(stream, &mut buf, prefix, pos, pending)?;
      let mut value = alloc_zero();
      copy_limbs(payload_mut(&mut value), &buf);
      Some(value)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    fn binary_stream_with<const N: usize, I: Iterator<Item = u64>, P>(
      stream: &mut input::Stream<I>,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Option<P> {
      use $crate::int::unsigned::b64;
      let mut prefix = [0u64; 4];
      let mut pos = 0;
      while let Some((start, word)) = stream.next_bits(&mut pos).ok()? {
        let end = if stream.be {
          pos
        } else {
          start + (64 - word.leading_zeros())
        };
        if end > 256 {
          #[cfg(any(feature = "std", feature = "alloc"))]
          if place.is_heap() && const { spills(1, N) } {
            let need = stream.bits.div_ceil(Limb::BITS) as usize;
            return with_work(need, |x| {
              finish_binary(stream, x, &prefix, pos, (start, word))?;
              let mut value = alloc_zero();
              Parsed::Native(x).write_into(payload_mut(&mut value));
              Some(value)
            });
          }
          #[cfg(not(any(feature = "std", feature = "alloc")))]
          let _ = place;
          return binary_stream_array_with::<N, I, P>(
            stream,
            &prefix,
            pos,
            (start, word),
            alloc_zero,
            payload_mut,
          );
        }
        b64::place_group(&mut prefix, start, word);
      }
      if stream.be {
        b64::reverse_groups(&mut prefix, pos);
      }
      let mut value = alloc_zero();
      let out = payload_mut(&mut value);
      for (i, word) in prefix.into_iter().enumerate() {
        set_word(out, i, word);
      }
      Some(value)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    #[inline(never)]
    fn stream_array_with<const N: usize, I: Iterator<Item = u64>, P>(
      stream: &mut input::Stream<I>,
      seed: input::Seed,
      next: input::Chunk,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Option<P> {
      let mut buf = [0; N];
      let used = if stream.be {
        finish_stream(stream, seed, next, &mut buf, &mut [])?
      } else {
        stream_with_weight(stream, seed, next, &mut buf)?
      };
      let mut value = alloc_zero();
      copy_limbs(
        payload_mut(&mut value).split_at_mut(used).0,
        buf.split_at(used).0,
      );
      Some(value)
    }

    #[cfg(any(
      feature = "std",
      feature = "alloc",
      all(feature = "triomphe", target_has_atomic = "ptr")
    ))]
    pub(crate) fn read_base_at_with<const N: usize, I: Iterator<Item = u64>, P>(
      digits: I,
      base: u64,
      be: bool,
      bits: u32,
      place: Work,
      alloc_zero: fn() -> P,
      payload_mut: fn(&mut P) -> &mut [Limb; N],
    ) -> Option<P> {
      let mut stream = input::Stream::new(digits, base, be, bits);
      if base.is_power_of_two() {
        return binary_stream_with::<N, I, P>(&mut stream, place, alloc_zero, payload_mut);
      }
      let seed = stream.scalar()?;
      let Some(next) = seed.pending else {
        let mut value = alloc_zero();
        Parsed::Scalar(seed.value).write_into(payload_mut(&mut value));
        return Some(value);
      };
      #[cfg(any(feature = "std", feature = "alloc"))]
      if place.is_heap() && spills(if be { 1 } else { 2 }, N) {
        let n = bits.div_ceil(Limb::BITS) as usize;
        let need = if be { n } else { n.saturating_mul(2) };
        if fits_allocation(need, isize::MAX as usize) {
          return with_work(need, |work| {
            let (buf, weight) = work.split_at_mut(n);
            let used = finish_stream(&mut stream, seed, next, buf, weight)?;
            let mut value = alloc_zero();
            Parsed::Native(&buf[..used]).write_into(payload_mut(&mut value));
            Some(value)
          });
        }
      }
      #[cfg(not(any(feature = "std", feature = "alloc")))]
      let _ = place;
      stream_array_with::<N, I, P>(&mut stream, seed, next, alloc_zero, payload_mut)
    }
  };
}

pub(crate) use stream_rows;
