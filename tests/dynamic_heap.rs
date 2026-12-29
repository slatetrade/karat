//! Integration tests for heap-backed [`DynamicDecimal`] storages (`Box`, `Rc`, `Arc`,
//! `triomphe::Arc`) and `zeroize` wiping.

#![cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr"),
  feature = "zeroize"
))]

#[cfg(any(
  feature = "std",
  feature = "alloc",
  all(feature = "triomphe", target_has_atomic = "ptr")
))]
mod heap_storages {
  #[cfg(any(feature = "std", feature = "alloc"))]
  use std::rc::Rc;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  use std::sync::Arc;

  use karat::{
    DynamicDecimal, DynamicDecimalError, Int, Uint,
    traits::{ArrayInteger, FromLimbs, VariableScale},
    typenum::{U28, U76, U96, U128, U256, U307, U308, U1024},
  };
  use num_bigint::{BigInt, Sign};
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  use triomphe::Arc as TriompheArc;

  const TEST_SCALES: [i32; 5] = [i32::MIN, -1, 0, 1, i32::MAX];

  fn max_magnitude(digits: u32) -> BigInt {
    BigInt::from(10_u32).pow(digits) - BigInt::from(1_u32)
  }

  fn bigint_to_u32_signed<const N: usize>(value: &BigInt) -> [u32; N] {
    let fill = if value.sign() == Sign::Minus {
      0xff_u8
    } else {
      0x00_u8
    };
    let mut bytes = vec![fill; 4 * N];
    let raw = value.to_signed_bytes_le();
    assert!(raw.len() <= bytes.len());
    bytes[..raw.len()].copy_from_slice(&raw);
    let mut limbs = [0_u32; N];
    for (i, chunk) in bytes.chunks_exact(4).enumerate() {
      limbs[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    limbs
  }

  fn bigint_to_u32_unsigned<const N: usize>(value: &BigInt) -> [u32; N] {
    assert_ne!(value.sign(), Sign::Minus);
    let mut bytes = vec![0_u8; 4 * N];
    let (_, raw) = value.to_bytes_le();
    assert!(raw.len() <= bytes.len());
    bytes[..raw.len()].copy_from_slice(&raw);
    let mut limbs = [0_u32; N];
    for (i, chunk) in bytes.chunks_exact(4).enumerate() {
      limbs[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    limbs
  }

  fn bigint_to_u64_signed<const N: usize>(value: &BigInt) -> [u64; N] {
    let fill = if value.sign() == Sign::Minus {
      0xff_u8
    } else {
      0x00_u8
    };
    let mut bytes = vec![fill; 8 * N];
    let raw = value.to_signed_bytes_le();
    assert!(raw.len() <= bytes.len());
    bytes[..raw.len()].copy_from_slice(&raw);
    let mut limbs = [0_u64; N];
    for (i, chunk) in bytes.chunks_exact(8).enumerate() {
      limbs[i] = u64::from_le_bytes([
        chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
      ]);
    }
    limbs
  }

  fn bigint_to_u64_unsigned<const N: usize>(value: &BigInt) -> [u64; N] {
    assert_ne!(value.sign(), Sign::Minus);
    let mut bytes = vec![0_u8; 8 * N];
    let (_, raw) = value.to_bytes_le();
    assert!(raw.len() <= bytes.len());
    bytes[..raw.len()].copy_from_slice(&raw);
    let mut limbs = [0_u64; N];
    for (i, chunk) in bytes.chunks_exact(8).enumerate() {
      limbs[i] = u64::from_le_bytes([
        chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
      ]);
    }
    limbs
  }

  fn assert_abi_layout<D, R>() {
    let expected_align = align_of::<R>().max(align_of::<i32>());
    let scale_offset = size_of::<R>().next_multiple_of(align_of::<i32>());
    let expected_size = (scale_offset + size_of::<i32>()).next_multiple_of(expected_align);
    assert_eq!(align_of::<DynamicDecimal<D, R>>(), expected_align);
    assert_eq!(size_of::<DynamicDecimal<D, R>>(), expected_size);
  }

  #[cfg(target_has_atomic = "ptr")]
  fn assert_send_sync<T: Send + Sync>() {}

  fn check_variable_scale_heap<T: VariableScale>(
    pos: T::Repr,
    neg: Option<T::Repr>,
    zero_repr: T::Repr,
    one_repr: T::Repr,
    expected_digits: u32,
    expected_signed: bool,
  ) where
    T::Repr: PartialEq + core::fmt::Debug,
  {
    assert_eq!(T::DIGITS, expected_digits);
    assert_eq!(T::SIGNED, expected_signed);
    assert_eq!(T::zero().into_parts(), (zero_repr.clone(), 0));
    assert_eq!(T::one().into_parts(), (one_repr, 0));
    assert_eq!(T::default().into_parts(), (zero_repr, 0));
    assert!(T::zero().is_zero() && !T::zero().is_negative() && !T::zero().is_positive());
    assert!(!T::one().is_zero() && !T::one().is_negative() && T::one().is_positive());

    let val = T::from_parts(pos.clone(), -5).unwrap();
    assert_eq!(val.as_repr(), &pos);
    assert_eq!(val.as_parts(), (&pos, -5));
    assert_eq!(val.scale(), -5);
    assert!(!val.is_zero() && !val.is_negative() && val.is_positive());

    let cloned = val.clone();
    assert_eq!(cloned.into_parts(), (pos.clone(), -5));

    let mut dst = T::one();
    dst.clone_from(&val);
    assert_eq!(dst.into_parts(), (pos, -5));

    if let Some(neg_repr) = neg {
      let neg_val = T::from_parts(neg_repr.clone(), 11).unwrap();
      assert!(!neg_val.is_zero() && neg_val.is_negative() && !neg_val.is_positive());
      assert_eq!(neg_val.into_parts(), (neg_repr, 11));
    }
  }

  macro_rules! check_pointer_boundaries {
    ($pointer:ident) => {{
      // Small 96-bit signed u32 array: reject MIN, accept +/-(10^28 - 1), reject +/-10^28.
      type S96 = DynamicDecimal<U28, Int<U96, $pointer<[u32; 3]>>>;
      type U96T = DynamicDecimal<U28, Uint<U96, $pointer<[u32; 3]>>>;
      type S128 = DynamicDecimal<karat::typenum::U38, Int<U128, $pointer<[u64; 2]>>>;
      type S256 = DynamicDecimal<U76, Int<U256, $pointer<[u64; 4]>>>;
      type S307 = DynamicDecimal<U307, Int<U1024, $pointer<[u64; 16]>>>;
      type U308T = DynamicDecimal<U308, Uint<U1024, $pointer<[u64; 16]>>>;
      type U308B32 = DynamicDecimal<U308, Uint<U1024, $pointer<[u32; 32]>>>;

      assert_abi_layout::<U28, Int<U96, $pointer<[u32; 3]>>>();
      assert_abi_layout::<U76, Int<U256, $pointer<[u64; 4]>>>();
      assert_abi_layout::<U308, Uint<U1024, $pointer<[u64; 16]>>>();

      let min96 = Int::<U96, $pointer<[u32; 3]>>::from_limbs([0, 0, 0x8000_0000]);
      assert_eq!(
        S96::from_parts(min96, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      let lim28 = max_magnitude(28);
      for &scale in &TEST_SCALES {
        let p = Int::<U96, $pointer<[u32; 3]>>::from_limbs(bigint_to_u32_signed(&lim28));
        let n = Int::<U96, $pointer<[u32; 3]>>::from_limbs(bigint_to_u32_signed(&-&lim28));
        let ok_p = S96::from_parts(p.clone(), scale).unwrap();
        let ok_n = S96::from_parts(n.clone(), scale).unwrap();
        assert!(ok_p.is_positive() && !ok_p.is_negative() && !ok_p.is_zero());
        assert!(ok_n.is_negative() && !ok_n.is_positive() && !ok_n.is_zero());
        assert_eq!(ok_p.into_parts(), (p, scale));
        assert_eq!(ok_n.into_parts(), (n, scale));
      }
      let over28 =
        Int::<U96, $pointer<[u32; 3]>>::from_limbs(bigint_to_u32_signed(&(&lim28 + 1_u32)));
      assert_eq!(
        S96::from_parts(over28, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      let ulim28 = Uint::<U96, $pointer<[u32; 3]>>::from_limbs(bigint_to_u32_unsigned(&lim28));
      let uover28 =
        Uint::<U96, $pointer<[u32; 3]>>::from_limbs(bigint_to_u32_unsigned(&(&lim28 + 1_u32)));
      assert!(U96T::from_parts(ulim28, 3).is_ok());
      assert_eq!(
        U96T::from_parts(uover28, 3).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      // 128-bit signed u64 array (cap row, width == 128 mask edge case).
      let min128 = Int::<U128, $pointer<[u64; 2]>>::from_limbs([0, 0x8000_0000_0000_0000]);
      assert_eq!(
        S128::from_parts(min128, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );
      let neg1_128 = Int::<U128, $pointer<[u64; 2]>>::from_limbs([u64::MAX, u64::MAX]);
      let d128 = S128::from_parts(neg1_128.clone(), -2).unwrap();
      assert!(d128.is_negative());
      assert_eq!(d128.into_parts(), (neg1_128, -2));

      // Wide layout-backed 256-bit, 1024-bit signed 307, and 1024-bit unsigned 308 (b64 & b32).
      let lim76 = max_magnitude(76);
      let p76 = Int::<U256, $pointer<[u64; 4]>>::from_limbs(bigint_to_u64_signed(&lim76));
      let n76 = Int::<U256, $pointer<[u64; 4]>>::from_limbs(bigint_to_u64_signed(&-&lim76));
      let over76 =
        Int::<U256, $pointer<[u64; 4]>>::from_limbs(bigint_to_u64_signed(&(&lim76 + 1_u32)));
      assert!(S256::from_parts(p76.clone(), 4).is_ok());
      assert!(S256::from_parts(n76.clone(), -4).is_ok());
      assert_eq!(
        S256::from_parts(over76, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      let lim307 = max_magnitude(307);
      let n307 = Int::<U1024, $pointer<[u64; 16]>>::from_limbs(bigint_to_u64_signed(&-&lim307));
      let min307 = {
        let mut limbs = [0_u64; 16];
        limbs[15] = 0x8000_0000_0000_0000;
        Int::<U1024, $pointer<[u64; 16]>>::from_limbs(limbs)
      };
      assert!(S307::from_parts(n307, i32::MAX).is_ok());
      assert_eq!(
        S307::from_parts(min307, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      let lim308 = max_magnitude(308);
      let ok308 = Uint::<U1024, $pointer<[u64; 16]>>::from_limbs(bigint_to_u64_unsigned(&lim308));
      let over308 =
        Uint::<U1024, $pointer<[u64; 16]>>::from_limbs(bigint_to_u64_unsigned(&(&lim308 + 1_u32)));
      assert!(U308T::from_parts(ok308, 0).is_ok());
      assert_eq!(
        U308T::from_parts(over308, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      let ok308_b32 =
        Uint::<U1024, $pointer<[u32; 32]>>::from_limbs(bigint_to_u32_unsigned(&lim308));
      let over308_b32 =
        Uint::<U1024, $pointer<[u32; 32]>>::from_limbs(bigint_to_u32_unsigned(&(&lim308 + 1_u32)));
      assert!(U308B32::from_parts(ok308_b32, i32::MIN).is_ok());
      assert_eq!(
        U308B32::from_parts(over308_b32, 0).err(),
        Some(DynamicDecimalError::OutOfRange)
      );

      check_variable_scale_heap::<S96>(
        FromLimbs::from_limbs([7, 0, 0]),
        Some(FromLimbs::from_limbs([u32::MAX, u32::MAX, u32::MAX])),
        FromLimbs::from_limbs([0, 0, 0]),
        FromLimbs::from_limbs([1, 0, 0]),
        28,
        true,
      );
      check_variable_scale_heap::<S256>(
        FromLimbs::from_limbs([7, 0, 0, 0]),
        Some(FromLimbs::from_limbs([u64::MAX; 4])),
        FromLimbs::from_limbs([0; 4]),
        FromLimbs::from_limbs([1, 0, 0, 0]),
        76,
        true,
      );
      check_variable_scale_heap::<U308T>(
        FromLimbs::from_limbs({
          let mut l = [0_u64; 16];
          l[0] = 7;
          l
        }),
        None,
        FromLimbs::from_limbs([0; 16]),
        FromLimbs::from_limbs({
          let mut l = [0_u64; 16];
          l[0] = 1;
          l
        }),
        308,
        false,
      );
    }};
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn box_pointer_identity_independent_clone_and_boundaries() {
    type Box96 = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
    type Box256 = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;

    // Box pointer identity is preserved through from_parts -> as_repr -> into_parts.
    let raw96 = Int::<U96, Box<[u32; 3]>>::from_limbs([42, 0, 0]);
    let ptr96 = raw96.as_limbs().as_ptr();
    let d96 = Box96::from_parts(raw96, -9).unwrap();
    assert!(core::ptr::eq(d96.as_repr().as_limbs().as_ptr(), ptr96));

    // Cloning a boxed dynamic decimal creates an independent allocation.
    let cloned96 = d96.clone();
    assert!(!core::ptr::eq(
      d96.as_repr().as_limbs().as_ptr(),
      cloned96.as_repr().as_limbs().as_ptr()
    ));
    assert_eq!(cloned96.as_parts(), (d96.as_repr(), -9));

    // `clone_from` reuses the target's existing Box allocation.
    let mut target96 = Box96::one();
    let target_ptr = target96.as_repr().as_limbs().as_ptr();
    target96.clone_from(&d96);
    assert!(core::ptr::eq(
      target96.as_repr().as_limbs().as_ptr(),
      target_ptr
    ));
    assert_eq!(target96.as_parts(), (d96.as_repr(), -9));

    let (back96, scale96) = d96.into_parts();
    assert!(core::ptr::eq(back96.as_limbs().as_ptr(), ptr96));
    assert_eq!(scale96, -9);
    // Clones remain intact after the original is moved out.
    assert_eq!(cloned96.as_repr().as_limbs(), &[42, 0, 0]);
    assert_eq!(target96.as_repr().as_limbs(), &[42, 0, 0]);

    let raw256 = Int::<U256, Box<[u64; 4]>>::from_limbs([99, 1, 0, 0]);
    let ptr256 = raw256.as_limbs().as_ptr();
    let d256 = Box256::from_parts(raw256, 18).unwrap();
    assert!(core::ptr::eq(d256.as_repr().as_limbs().as_ptr(), ptr256));
    let (back256, scale256) = d256.into_parts();
    assert!(core::ptr::eq(back256.as_limbs().as_ptr(), ptr256));
    assert_eq!(scale256, 18);

    #[cfg(target_has_atomic = "ptr")]
    {
      assert_send_sync::<Box96>();
      assert_send_sync::<Box256>();
    }

    check_pointer_boundaries!(Box);
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn rc_shared_clones_and_boundaries() {
    type Rc96 = DynamicDecimal<U28, Int<U96, Rc<[u32; 3]>>>;

    let raw = Int::<U96, Rc<[u32; 3]>>::from_limbs([77, 1, 0]);
    let ptr = raw.as_limbs().as_ptr();
    let a = Rc96::from_parts(raw, 5).unwrap();
    let b = a.clone();
    assert!(core::ptr::eq(a.as_repr().as_limbs().as_ptr(), ptr));
    assert!(core::ptr::eq(b.as_repr().as_limbs().as_ptr(), ptr));

    let (moved, scale) = a.into_parts();
    assert!(core::ptr::eq(moved.as_limbs().as_ptr(), ptr));
    assert_eq!(scale, 5);
    drop(moved);
    // Remaining shared clone stays valid and readable.
    assert_eq!(b.as_repr().as_limbs(), &[77, 1, 0]);
    assert_eq!(b.scale(), 5);

    check_pointer_boundaries!(Rc);
  }

  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  #[test]
  fn arc_shared_clones_and_boundaries() {
    type Arc96 = DynamicDecimal<U28, Int<U96, Arc<[u32; 3]>>>;

    assert_send_sync::<Arc96>();

    let raw = Int::<U96, Arc<[u32; 3]>>::from_limbs([88, 2, 0]);
    let ptr = raw.as_limbs().as_ptr();
    let a = Arc96::from_parts(raw, -4).unwrap();
    let b = a.clone();
    assert!(core::ptr::eq(a.as_repr().as_limbs().as_ptr(), ptr));
    assert!(core::ptr::eq(b.as_repr().as_limbs().as_ptr(), ptr));

    drop(a);
    assert_eq!(b.as_repr().as_limbs(), &[88, 2, 0]);
    assert_eq!(b.scale(), -4);

    check_pointer_boundaries!(Arc);
  }

  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  #[test]
  fn triomphe_arc_shared_clones_and_boundaries() {
    type TArc96 = DynamicDecimal<U28, Int<U96, TriompheArc<[u32; 3]>>>;

    assert_send_sync::<TArc96>();

    let raw = Int::<U96, TriompheArc<[u32; 3]>>::from_limbs([99, 3, 0]);
    let ptr = raw.as_limbs().as_ptr();
    let a = TArc96::from_parts(raw, 12).unwrap();
    let b = a.clone();
    assert!(core::ptr::eq(a.as_repr().as_limbs().as_ptr(), ptr));
    assert!(core::ptr::eq(b.as_repr().as_limbs().as_ptr(), ptr));

    drop(a);
    assert_eq!(b.as_repr().as_limbs(), &[99, 3, 0]);
    assert_eq!(b.scale(), 12);

    check_pointer_boundaries!(TriompheArc);
  }
}

#[cfg(feature = "zeroize")]
mod zeroize_support {
  #[cfg(any(feature = "std", feature = "alloc"))]
  use std::rc::Rc;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  use std::sync::Arc;

  use ::zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
  use karat::{
    DynamicDecimal, Int, i1024,
    typenum::{U0, U18, U28, U29, U95, U96, U307, U308},
    u1024,
  };
  #[cfg(any(feature = "std", feature = "alloc"))]
  use karat::{
    Uint,
    traits::{ArrayInteger, FromLimbs},
    typenum::{U76, U256, U1024},
  };
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  use triomphe::Arc as TriompheArc;

  struct ZeroizeProbe<T>(core::marker::PhantomData<T>);

  trait ImplementsZeroize {
    fn implements_zeroize(&self) -> bool;
  }

  impl<T: Zeroize> ImplementsZeroize for ZeroizeProbe<T> {
    fn implements_zeroize(&self) -> bool {
      true
    }
  }

  trait DoesNotImplementZeroize {
    fn implements_zeroize(&self) -> bool;
  }

  impl<T> DoesNotImplementZeroize for &ZeroizeProbe<T> {
    fn implements_zeroize(&self) -> bool {
      false
    }
  }

  macro_rules! implements_zeroize {
    ($ty:ty) => {{
      let probe = &ZeroizeProbe::<$ty>(core::marker::PhantomData);
      probe.implements_zeroize()
    }};
  }

  fn assert_zeroize_on_drop<T: ZeroizeOnDrop>(_: &T) {}

  #[test]
  fn inline_zeroize_wipes_coefficient_and_scale() {
    let mut native = DynamicDecimal::<U18, i64>::from_parts(-123_456_789, 7).unwrap();
    native.zeroize();
    assert_eq!(native.into_parts(), (0, 0));
    assert!(native.is_zero());

    let mut compact = DynamicDecimal::<U28, Int<U96, [u32; 3]>>::from_parts(
      Int::<U96, [u32; 3]>::from_limbs([9, 8, 7]),
      -5,
    )
    .unwrap();
    compact.zeroize();
    assert_eq!(
      compact.into_parts(),
      (Int::<U96, [u32; 3]>::from_limbs([0, 0, 0]), 0)
    );
    assert!(compact.is_zero());

    let mut wide307 = DynamicDecimal::<U307, i1024>::from_parts(i1024::ONE, i32::MAX).unwrap();
    wide307.zeroize();
    assert_eq!(wide307.into_parts(), (i1024::ZERO, 0));

    let mut wide308 = DynamicDecimal::<U308, u1024>::from_parts(u1024::ONE, i32::MIN).unwrap();
    wide308.zeroize();
    assert_eq!(wide308.into_parts(), (u1024::ZERO, 0));

    let guarded = Zeroizing::new(DynamicDecimal::<U18, i64>::from_parts(42, 2).unwrap());
    assert_zeroize_on_drop(&guarded);

    assert!(implements_zeroize!(DynamicDecimal<U18, i64>));
    assert!(implements_zeroize!(DynamicDecimal<U28, Int<U96, [u32; 3]>>));
    assert!(implements_zeroize!(DynamicDecimal<U307, i1024>));
    assert!(implements_zeroize!(DynamicDecimal<U308, u1024>));
    assert!(!implements_zeroize!(DynamicDecimal<U0, i64>));
    assert!(!implements_zeroize!(DynamicDecimal<U29, Int<U96, [u32; 3]>>));
    assert!(!implements_zeroize!(DynamicDecimal<U28, Int<U95, [u32; 3]>>));
    assert!(!implements_zeroize!(DynamicDecimal<U308, i1024>));
    #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
    assert!(!implements_zeroize!(
      DynamicDecimal<U28, Int<U96, TriompheArc<[u32; 3]>>>
    ));
  }

  #[cfg(any(feature = "std", feature = "alloc"))]
  #[test]
  fn box_zeroize_wipes_in_place_and_shared_excluded() {
    type Box96 = DynamicDecimal<U28, Int<U96, Box<[u32; 3]>>>;
    type Box256 = DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    type Box308 = DynamicDecimal<U308, Uint<U1024, Box<[u64; 16]>>>;

    let mut b96 = Box96::from_parts(FromLimbs::from_limbs([123, 456, 7]), 9).unwrap();
    let ptr96 = b96.as_repr().as_limbs().as_ptr();
    b96.zeroize();
    assert!(core::ptr::eq(b96.as_repr().as_limbs().as_ptr(), ptr96));
    assert_eq!(b96.as_repr().as_limbs(), &[0, 0, 0]);
    assert_eq!(b96.scale(), 0);
    assert!(b96.is_zero());

    let mut b256 = Box256::from_parts(FromLimbs::from_limbs([1, 2, 3, 0]), -12).unwrap();
    let ptr256 = b256.as_repr().as_limbs().as_ptr();
    b256.zeroize();
    assert!(core::ptr::eq(b256.as_repr().as_limbs().as_ptr(), ptr256));
    assert_eq!(b256.as_repr().as_limbs(), &[0; 4]);
    assert_eq!(b256.scale(), 0);
    assert!(b256.is_zero());

    let mut limbs308 = [0_u64; 16];
    limbs308[0] = 99;
    let mut b308 = Box308::from_parts(FromLimbs::from_limbs(limbs308), i32::MAX).unwrap();
    let ptr308 = b308.as_repr().as_limbs().as_ptr();
    b308.zeroize();
    assert!(core::ptr::eq(b308.as_repr().as_limbs().as_ptr(), ptr308));
    assert_eq!(b308.as_repr().as_limbs(), &[0; 16]);
    assert_eq!(b308.scale(), 0);
    assert!(b308.is_zero());

    let guarded = Zeroizing::new(Box96::one());
    assert_zeroize_on_drop(&guarded);

    assert!(implements_zeroize!(Box96));
    assert!(implements_zeroize!(Box256));
    assert!(implements_zeroize!(Box308));
    assert!(!implements_zeroize!(DynamicDecimal<U308, Int<U1024, Box<[u64; 16]>>>));
    assert!(!implements_zeroize!(DynamicDecimal<U28, Int<U96, Rc<[u32; 3]>>>));
    assert!(!implements_zeroize!(DynamicDecimal<U76, Int<U256, Rc<[u64; 4]>>>));
    #[cfg(target_has_atomic = "ptr")]
    {
      assert!(!implements_zeroize!(DynamicDecimal<U28, Int<U96, Arc<[u32; 3]>>>));
      assert!(!implements_zeroize!(DynamicDecimal<U76, Int<U256, Arc<[u64; 4]>>>));
    }
  }
}
