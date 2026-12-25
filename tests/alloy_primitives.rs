//! Integration tests for the `alloy-primitives` (`1`, `no_std`, `target_has_atomic = "ptr"`)
//! lossless bidirectional `From` conversions.
#![cfg(all(feature = "alloy-primitives", target_has_atomic = "ptr"))]

use ::alloy_primitives::{self as alloy, aliases, ruint::Bits as AlloyBits};
use karat::{
  B8, B128, B160, B256, B2048, FixedBits, FixedBytes, FixedHash, H8, H256, Int, Uint, b, b0, b1,
  b64, b160, b256, b512, h, i0, i1, i7, i65, i160, i256, i512, i1024, i4096, n,
  typenum::{U0, U7, U8, U12, U16, U32, U64, U128, U160, U256, U2048},
  u0, u1, u7, u65, u160, u200, u256, u512, u1024, u2048, u4096,
  web3::{Address, BlockNonce, Bloom, CompressedPubkey, EthSignature, Selector, Signature, TxHash},
};

fn assert_uint_roundtrip<K, const BITS: usize, const LIMBS: usize>(
  karat_val: K,
  alloy_val: alloy::Uint<BITS, LIMBS>,
) where
  K: Clone + core::fmt::Debug + core::fmt::Display + Eq + From<alloy::Uint<BITS, LIMBS>>,
  alloy::Uint<BITS, LIMBS>: From<K>,
{
  assert_eq!(karat_val.to_string(), alloy_val.to_string());
  // The path names the trait: `Uint` has a function `from` of its own, for other types.
  assert_eq!(
    <alloy::Uint<BITS, LIMBS> as From<K>>::from(karat_val.clone()),
    alloy_val
  );
  assert_eq!(K::from(alloy_val), karat_val);
}

fn assert_int_roundtrip<K, const BITS: usize, const LIMBS: usize>(
  karat_val: K,
  alloy_val: alloy::Signed<BITS, LIMBS>,
) where
  K: Clone + core::fmt::Debug + core::fmt::Display + Eq + From<alloy::Signed<BITS, LIMBS>>,
  alloy::Signed<BITS, LIMBS>: From<K>,
{
  assert_eq!(karat_val.to_string(), alloy_val.to_string());
  assert_eq!(
    <alloy::Signed<BITS, LIMBS> as From<K>>::from(karat_val.clone()),
    alloy_val
  );
  assert_eq!(K::from(alloy_val), karat_val);
}

fn assert_bits_roundtrip<K, const BITS: usize, const LIMBS: usize>(
  karat_val: K,
  alloy_val: AlloyBits<BITS, LIMBS>,
) where
  K: Clone + core::fmt::Debug + Eq + From<AlloyBits<BITS, LIMBS>>,
  AlloyBits<BITS, LIMBS>: From<K>,
{
  assert_eq!(
    <AlloyBits<BITS, LIMBS> as From<K>>::from(karat_val.clone()),
    alloy_val
  );
  assert_eq!(K::from(alloy_val), karat_val);
}

#[test]
fn uint_roundtrip_all_widths_and_inline_storages() {
  assert_uint_roundtrip(u0::ZERO, aliases::U0::ZERO);

  assert_uint_roundtrip(u1::ZERO, aliases::U1::ZERO);
  assert_uint_roundtrip(u1::ONE, aliases::U1::ONE);

  assert_uint_roundtrip(u7::ZERO, alloy::Uint::<7, 1>::ZERO);
  assert_uint_roundtrip(u7::new(42), alloy::Uint::<7, 1>::from_limbs([42]));
  assert_uint_roundtrip(u7::MAX, alloy::Uint::<7, 1>::MAX);

  assert_uint_roundtrip(Uint::<U8>::ZERO, alloy::U8::ZERO);
  assert_uint_roundtrip(Uint::<U8>::MAX, alloy::U8::MAX);
  assert_uint_roundtrip(Uint::<U16>::new(0x1234), alloy::U16::from_limbs([0x1234]));
  assert_uint_roundtrip(
    Uint::<U32>::new(0xdead_beef),
    alloy::U32::from_limbs([0xdead_beef]),
  );
  assert_uint_roundtrip(Uint::<U64>::MAX, alloy::U64::MAX);

  let k65_max = u65::MAX;
  assert_uint_roundtrip(k65_max, alloy::Uint::<65, 2>::MAX);
  assert_uint_roundtrip(
    u65::from(0x0123_4567_89ab_cdef_u64),
    alloy::Uint::<65, 2>::from_limbs([0x0123_4567_89ab_cdef, 0]),
  );
  assert_uint_roundtrip(
    Uint::<U128>::new(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210),
    alloy::U128::from_limbs([0xfedc_ba98_7654_3210, 0x0123_4567_89ab_cdef]),
  );

  let u160_limbs = [0x1111_2222_3333_4444, 0x5555_6666_7777_8888, 0x9999_aaaa];
  let alloy_u160 = alloy::U160::from_limbs(u160_limbs);
  assert_uint_roundtrip(u160::ZERO, alloy::U160::ZERO);
  assert_uint_roundtrip(u160::MAX, alloy::U160::MAX);
  assert_uint_roundtrip(u160::checked_from_limbs(u160_limbs).unwrap(), alloy_u160);

  assert_uint_roundtrip(u200::MAX, aliases::U200::MAX);
  assert_uint_roundtrip(
    u200::checked_from_limbs([1, 2, 3, 0xff]).unwrap(),
    aliases::U200::from_limbs([1, 2, 3, 0xff]),
  );

  let u256_limbs = [
    0x0102_0304_0506_0708,
    0x1112_1314_1516_1718,
    0x2122_2324_2526_2728,
    0x3132_3334_3536_3738,
  ];
  let alloy_u256 = alloy::U256::from_limbs(u256_limbs);
  assert_uint_roundtrip(u256::ZERO, alloy::U256::ZERO);
  assert_uint_roundtrip(u256::ONE, alloy::U256::ONE);
  assert_uint_roundtrip(u256::MAX, alloy::U256::MAX);
  assert_uint_roundtrip(u256::from_limbs(u256_limbs), alloy_u256);

  assert_uint_roundtrip(u512::MAX, alloy::U512::MAX);
  assert_uint_roundtrip(u1024::MAX, aliases::U1024::MAX);
  assert_uint_roundtrip(u2048::MAX, aliases::U2048::MAX);
  assert_uint_roundtrip(u4096::MAX, aliases::U4096::MAX);

  // Non-default inline storages.
  assert_uint_roundtrip(
    Uint::<U7, u16>::new(127),
    alloy::Uint::<7, 1>::from_limbs([127]),
  );
  assert_uint_roundtrip(Uint::<U256, [u8; 32]>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U256, [u16; 16]>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U256, [u32; 8]>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U256, [u128; 2]>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U160, [u8; 20]>::from(alloy_u160), alloy_u160);
  assert_uint_roundtrip(Uint::<U160, [u32; 5]>::from(alloy_u160), alloy_u160);
}

#[test]
fn int_roundtrip_all_widths_and_inline_storages() {
  assert_int_roundtrip(i0::ZERO, aliases::I0::ZERO);

  // 1-bit signed integer holds only `0` and `-1`.
  assert_int_roundtrip(i1::ZERO, aliases::I1::ZERO);
  assert_int_roundtrip(i1::MIN, aliases::I1::MINUS_ONE);
  assert_int_roundtrip(i1::MIN, aliases::I1::MIN);

  // Partial-width signed values exercise top-limb masking (`Int -> Signed`) and sign-extension
  // (`Signed -> Int`).
  assert_int_roundtrip(i7::MIN, alloy::Signed::<7, 1>::MIN);
  assert_int_roundtrip(i7::new(-1), alloy::Signed::<7, 1>::MINUS_ONE);
  assert_int_roundtrip(i7::ZERO, alloy::Signed::<7, 1>::ZERO);
  assert_int_roundtrip(i7::ONE, alloy::Signed::<7, 1>::ONE);
  assert_int_roundtrip(i7::MAX, alloy::Signed::<7, 1>::MAX);

  assert_int_roundtrip(Int::<U8>::MIN, alloy::I8::MIN);
  assert_int_roundtrip(Int::<U8>::MAX, alloy::I8::MAX);
  assert_int_roundtrip(Int::<U64>::MIN, alloy::I64::MIN);
  assert_int_roundtrip(Int::<U64>::MAX, alloy::I64::MAX);

  assert_int_roundtrip(i65::MIN, alloy::Signed::<65, 2>::MIN);
  assert_int_roundtrip(i65::from(-1i8), alloy::Signed::<65, 2>::MINUS_ONE);
  assert_int_roundtrip(i65::ZERO, alloy::Signed::<65, 2>::ZERO);
  assert_int_roundtrip(i65::ONE, alloy::Signed::<65, 2>::ONE);
  assert_int_roundtrip(i65::MAX, alloy::Signed::<65, 2>::MAX);

  assert_int_roundtrip(Int::<U128>::MIN, alloy::I128::MIN);
  assert_int_roundtrip(Int::<U128>::MAX, alloy::I128::MAX);

  let neg_i160: i160 = "-123456789012345678901234567890123456789".parse().unwrap();
  let alloy_neg_i160: alloy::I160 = neg_i160.into();
  assert_int_roundtrip(i160::MIN, alloy::I160::MIN);
  assert_int_roundtrip(i160::from(-1i8), alloy::I160::MINUS_ONE);
  assert_int_roundtrip(i160::ZERO, alloy::I160::ZERO);
  assert_int_roundtrip(i160::ONE, alloy::I160::ONE);
  assert_int_roundtrip(i160::MAX, alloy::I160::MAX);
  assert_int_roundtrip(neg_i160, alloy_neg_i160);

  let neg_i256: i256 = n!(-987_654_321_098_765_432_109_876_543_210);
  let alloy_neg_i256: alloy::I256 = neg_i256.into();
  assert_int_roundtrip(i256::MIN, alloy::I256::MIN);
  assert_int_roundtrip(i256::from(-1i8), alloy::I256::MINUS_ONE);
  assert_int_roundtrip(i256::ZERO, alloy::I256::ZERO);
  assert_int_roundtrip(i256::ONE, alloy::I256::ONE);
  assert_int_roundtrip(i256::MAX, alloy::I256::MAX);
  assert_int_roundtrip(neg_i256, alloy_neg_i256);

  assert_int_roundtrip(i512::MIN, aliases::I512::MIN);
  assert_int_roundtrip(i512::MAX, aliases::I512::MAX);
  assert_int_roundtrip(i1024::MIN, alloy::Signed::<1024, 16>::MIN);
  assert_int_roundtrip(i1024::MAX, alloy::Signed::<1024, 16>::MAX);
  assert_int_roundtrip(i4096::MIN, alloy::Signed::<4096, 64>::MIN);
  assert_int_roundtrip(i4096::MAX, alloy::Signed::<4096, 64>::MAX);

  // Non-default inline storages.
  assert_int_roundtrip(Int::<U7, i16>::new(-64), alloy::Signed::<7, 1>::MIN);
  assert_int_roundtrip(Int::<U160, [u8; 20]>::from(alloy_neg_i160), alloy_neg_i160);
  assert_int_roundtrip(Int::<U256, [u8; 32]>::from(alloy_neg_i256), alloy_neg_i256);
  assert_int_roundtrip(Int::<U256, [u32; 8]>::from(alloy_neg_i256), alloy_neg_i256);
  assert_int_roundtrip(Int::<U256, [u128; 2]>::from(alloy_neg_i256), alloy_neg_i256);
}

#[test]
fn fixed_bits_roundtrip_inline_storages() {
  assert_bits_roundtrip(b0::ZERO, AlloyBits::<0, 0>::ZERO);
  assert_bits_roundtrip(b1::ZERO, AlloyBits::<1, 1>::ZERO);
  assert_bits_roundtrip(b1::from_uint(u1::ONE), AlloyBits::from(aliases::U1::ONE));

  let b7 = FixedBits::<U7>::from_uint(u7::new(0x55));
  assert_bits_roundtrip(b7, AlloyBits::from(alloy::Uint::<7, 1>::from_limbs([0x55])));

  let b12 = FixedBits::<U12>::from_uint(Uint::<U12>::new(0xabc));
  assert_bits_roundtrip(
    b12,
    AlloyBits::from(alloy::Uint::<12, 1>::from_limbs([0xabc])),
  );

  let k64 = b64::from_uint(Uint::<U64>::new(0x0123_4567_89ab_cdef));
  assert_bits_roundtrip(
    k64,
    AlloyBits::from(alloy::U64::from_limbs([0x0123_4567_89ab_cdef])),
  );

  let a160 = AlloyBits::from(alloy::U160::from_limbs([1, 2, 0xabcd_ef01]));
  assert_bits_roundtrip(b160::from(a160), a160);
  assert_bits_roundtrip(FixedBits::<U160, [u32; 5]>::from(a160), a160);

  let a256 = AlloyBits::from(alloy::U256::from_limbs([11, 22, 33, 44]));
  assert_bits_roundtrip(b256::from(a256), a256);
  assert_bits_roundtrip(FixedBits::<U256, [u8; 32]>::from(a256), a256);

  let a512 = AlloyBits::from(alloy::U512::MAX);
  assert_bits_roundtrip(b512::from(a512), a512);
}

#[test]
fn fixed_bytes_and_fixed_hash_roundtrip_inline_storages() {
  // Zero-byte width.
  let fb0 = FixedBytes::<U0>::ZERO;
  let fh0 = FixedHash::<U0>::ZERO;
  let alloy_fb0 = alloy::FixedBytes::<0>::ZERO;
  assert_eq!(alloy::FixedBytes::<0>::from(fb0), alloy_fb0);
  assert_eq!(FixedBytes::<U0>::from(alloy_fb0), fb0);
  assert_eq!(alloy::FixedBytes::<0>::from(fh0), alloy_fb0);
  assert_eq!(FixedHash::<U0>::from(alloy_fb0), fh0);

  // Single byte.
  let b8 = B8::from_be_bytes([0xab]);
  let h8 = H8::from_be_bytes([0xcd]);
  assert_eq!(aliases::B8::from(b8), aliases::B8::new([0xab]));
  assert_eq!(B8::from(aliases::B8::new([0xab])), b8);
  assert_eq!(aliases::B8::from(h8), aliases::B8::new([0xcd]));
  assert_eq!(H8::from(aliases::B8::new([0xcd])), h8);

  // `web3::Selector` <-> `alloy::Selector` (`FixedBytes<4>`) and
  // `web3::BlockNonce` <-> `alloy::B64` (`FixedBytes<8>`).
  let sel: Selector = b!("0xa905_9cbb");
  let alloy_sel: alloy::Selector = alloy::Selector::from(sel);
  assert_eq!(alloy_sel.as_slice(), &[0xa9, 0x05, 0x9c, 0xbb]);
  assert_eq!(Selector::from(alloy_sel), sel);

  let nonce: BlockNonce = b!("0x0102_0304_0506_0708");
  let alloy_nonce = alloy::B64::from(nonce);
  assert_eq!(alloy_nonce.as_slice(), &nonce.to_be_bytes());
  assert_eq!(BlockNonce::from(alloy_nonce), nonce);

  // 128-bit and 160-bit byte sequences.
  let b128_raw = [
    0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
  ];
  let b128 = B128::from_be_bytes(b128_raw);
  assert_eq!(alloy::B128::from(b128), alloy::B128::new(b128_raw));
  assert_eq!(B128::from(alloy::B128::new(b128_raw)), b128);

  let b160_raw = [0x42u8; 20];
  let b160 = B160::from_be_bytes(b160_raw);
  assert_eq!(aliases::B160::from(b160), aliases::B160::new(b160_raw));
  assert_eq!(B160::from(aliases::B160::new(b160_raw)), b160);

  // 256-bit `TxHash` and `B256` across multiple inline storages.
  let tx_raw: [u8; 32] = core::array::from_fn(|i| (i as u8).wrapping_mul(7).wrapping_add(1));
  let tx: TxHash = H256::from_be_bytes(tx_raw);
  let alloy_tx = alloy::B256::from(tx);
  assert_eq!(alloy_tx.as_slice(), &tx_raw);
  assert_eq!(TxHash::from(alloy_tx), tx);

  let fb256 = B256::from_be_bytes(tx_raw);
  assert_eq!(alloy::B256::from(fb256), alloy_tx);
  assert_eq!(B256::from(alloy_tx), fb256);

  let fb256_bytes = FixedBytes::<U256, [u8; 32]>::from(alloy_tx);
  assert_eq!(alloy::B256::from(fb256_bytes), alloy_tx);
  let fh256_u32 = FixedHash::<U256, [u32; 8]>::from(alloy_tx);
  assert_eq!(alloy::B256::from(fh256_u32), alloy_tx);

  // Non-power-of-two Web3 byte widths: 33-byte compressed pubkey, 64-byte signature, 65-byte
  // recoverable signature.
  let pubkey_raw: [u8; 33] = core::array::from_fn(|i| if i == 0 { 0x02 } else { i as u8 });
  let pubkey = CompressedPubkey::from_be_bytes(pubkey_raw);
  let alloy_pubkey = alloy::FixedBytes::<33>::from(pubkey);
  assert_eq!(alloy_pubkey.as_slice(), &pubkey_raw);
  assert_eq!(CompressedPubkey::from(alloy_pubkey), pubkey);

  let sig64_raw: [u8; 64] = core::array::from_fn(|i| (i as u8) ^ 0x5a);
  let sig64 = Signature::from_be_bytes(sig64_raw);
  let alloy_sig64 = alloy::B512::from(sig64);
  assert_eq!(alloy_sig64.as_slice(), &sig64_raw);
  assert_eq!(Signature::from(alloy_sig64), sig64);

  let sig65_raw: [u8; 65] = core::array::from_fn(|i| if i == 64 { 27 } else { i as u8 });
  let sig65 = EthSignature::from_be_bytes(sig65_raw);
  let alloy_sig65 = alloy::FixedBytes::<65>::from(sig65);
  assert_eq!(alloy_sig65.as_slice(), &sig65_raw);
  assert_eq!(EthSignature::from(alloy_sig65), sig65);

  // Non-default narrow storages.
  let fb32_arr = FixedBytes::<U32, [u8; 4]>::from(alloy_sel);
  assert_eq!(alloy::Selector::from(fb32_arr), alloy_sel);
  let fb64_u16 = FixedBytes::<U64, [u16; 4]>::from(alloy_nonce);
  assert_eq!(alloy::B64::from(fb64_u16), alloy_nonce);
  let fb128_u64 = FixedBytes::<U128, [u64; 2]>::from(alloy::B128::new(b128_raw));
  assert_eq!(alloy::B128::from(fb128_u64), alloy::B128::new(b128_raw));
}

#[test]
fn domain_wrappers_address_and_bloom_inline_storages() {
  let vitalik: Address = h!("0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045");
  let expected_bytes = vitalik.to_be_bytes();

  let alloy_addr = alloy::Address::from(vitalik);
  assert_eq!(alloy_addr.as_slice(), &expected_bytes);
  assert_eq!(Address::from(alloy_addr), vitalik);
  assert_eq!(alloy::Address::from(Address::ZERO), alloy::Address::ZERO);
  assert_eq!(Address::from(alloy::Address::ZERO), Address::ZERO);

  // `Address` conversion works across non-default `FixedHash<U160, R>` storages too.
  let addr_u64 = FixedHash::<U160, [u64; 3]>::from(alloy_addr);
  assert_eq!(addr_u64.to_be_bytes(), expected_bytes);
  assert_eq!(alloy::Address::from(addr_u64), alloy_addr);

  let addr_u32 = FixedHash::<U160, [u32; 5]>::from(alloy_addr);
  assert_eq!(addr_u32.to_be_bytes(), expected_bytes);
  assert_eq!(alloy::Address::from(addr_u32), alloy_addr);

  // `Bloom` (`B2048`) <-> `alloy::Bloom` and `aliases::B2048`.
  let bloom_raw: [u8; 256] = core::array::from_fn(|i| i as u8);
  let bloom = Bloom::from_be_bytes(bloom_raw);
  let alloy_bloom = alloy::Bloom::from(bloom);
  assert_eq!(alloy_bloom.as_slice(), &bloom_raw);
  assert_eq!(Bloom::from(alloy_bloom), bloom);
  assert_eq!(alloy::Bloom::from(Bloom::ZERO), alloy::Bloom::ZERO);
  assert_eq!(Bloom::from(alloy::Bloom::ZERO), Bloom::ZERO);

  let alloy_b2048 = aliases::B2048::from(bloom);
  assert_eq!(alloy_b2048.as_slice(), &bloom_raw);
  assert_eq!(B2048::from(alloy_b2048), bloom);

  let bloom_bytes = FixedBytes::<U2048, [u8; 256]>::from(alloy_bloom);
  assert_eq!(bloom_bytes.to_be_bytes(), bloom_raw);
  assert_eq!(alloy::Bloom::from(bloom_bytes), alloy_bloom);

  let bloom_u32 = FixedBytes::<U2048, [u32; 64]>::from(alloy_bloom);
  assert_eq!(bloom_u32.to_be_bytes(), bloom_raw);
  assert_eq!(alloy::Bloom::from(bloom_u32), alloy_bloom);
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn heap_storages_roundtrip() {
  use std::{rc::Rc, sync::Arc};

  use karat::web3::BoxedBloom;

  let alloy_u256 = alloy::U256::from_limbs([1, 2, 3, 4]);
  assert_uint_roundtrip(Uint::<U256, Box<[u64; 4]>>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U256, Rc<[u64; 4]>>::from(alloy_u256), alloy_u256);
  assert_uint_roundtrip(Uint::<U256, Arc<[u64; 4]>>::from(alloy_u256), alloy_u256);

  let alloy_i160 = alloy::I160::MIN;
  assert_int_roundtrip(Int::<U160, Box<[u64; 3]>>::from(alloy_i160), alloy_i160);
  assert_int_roundtrip(Int::<U160, Rc<[u64; 3]>>::from(alloy_i160), alloy_i160);
  assert_int_roundtrip(Int::<U160, Arc<[u64; 3]>>::from(alloy_i160), alloy_i160);

  let alloy_bits = AlloyBits::from(alloy_u256);
  assert_bits_roundtrip(
    FixedBits::<U256, Box<[u64; 4]>>::from(alloy_bits),
    alloy_bits,
  );
  assert_bits_roundtrip(
    FixedBits::<U256, Rc<[u64; 4]>>::from(alloy_bits),
    alloy_bits,
  );
  assert_bits_roundtrip(
    FixedBits::<U256, Arc<[u64; 4]>>::from(alloy_bits),
    alloy_bits,
  );

  let raw_tx: [u8; 32] = core::array::from_fn(|i| (255 - i) as u8);
  let alloy_tx = alloy::B256::new(raw_tx);
  for check in [
    alloy::B256::from(FixedBytes::<U256, Box<[u64; 4]>>::from(alloy_tx)),
    alloy::B256::from(FixedBytes::<U256, Rc<[u8; 32]>>::from(alloy_tx)),
    alloy::B256::from(FixedBytes::<U256, Arc<[u64; 4]>>::from(alloy_tx)),
    alloy::B256::from(FixedHash::<U256, Box<[u64; 4]>>::from(alloy_tx)),
    alloy::B256::from(FixedHash::<U256, Rc<[u64; 4]>>::from(alloy_tx)),
    alloy::B256::from(FixedHash::<U256, Arc<[u8; 32]>>::from(alloy_tx)),
  ] {
    assert_eq!(check, alloy_tx);
  }

  let alloy_addr = alloy::Address::new([0x3c; 20]);
  assert_eq!(
    alloy::Address::from(FixedHash::<U160, Box<[u8; 20]>>::from(alloy_addr)),
    alloy_addr
  );
  assert_eq!(
    alloy::Address::from(FixedHash::<U160, Rc<[u64; 3]>>::from(alloy_addr)),
    alloy_addr
  );
  assert_eq!(
    alloy::Address::from(FixedHash::<U160, Arc<[u8; 20]>>::from(alloy_addr)),
    alloy_addr
  );

  let bloom_raw: [u8; 256] = core::array::from_fn(|i| (i as u8).wrapping_mul(3));
  let alloy_bloom = alloy::Bloom::new(bloom_raw);
  let boxed_bloom = BoxedBloom::from(alloy_bloom);
  assert_eq!(boxed_bloom.to_be_bytes(), bloom_raw);
  assert_eq!(alloy::Bloom::from(boxed_bloom), alloy_bloom);
  assert_eq!(
    alloy::Bloom::from(FixedBytes::<U2048, Rc<[u64; 32]>>::from(alloy_bloom)),
    alloy_bloom
  );
  assert_eq!(
    alloy::Bloom::from(FixedBytes::<U2048, Arc<[u8; 256]>>::from(alloy_bloom)),
    alloy_bloom
  );
}

#[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
#[test]
fn triomphe_storages_roundtrip() {
  use triomphe::Arc as TriompheArc;

  let alloy_u256 = alloy::U256::from_limbs([9, 8, 7, 6]);
  assert_uint_roundtrip(
    Uint::<U256, TriompheArc<[u64; 4]>>::from(alloy_u256),
    alloy_u256,
  );

  let alloy_i160 = alloy::I160::MINUS_ONE;
  assert_int_roundtrip(
    Int::<U160, TriompheArc<[u64; 3]>>::from(alloy_i160),
    alloy_i160,
  );

  let alloy_bits = AlloyBits::from(alloy_u256);
  assert_bits_roundtrip(
    FixedBits::<U256, TriompheArc<[u64; 4]>>::from(alloy_bits),
    alloy_bits,
  );

  let alloy_tx = alloy::B256::new([0x77; 32]);
  assert_eq!(
    alloy::B256::from(FixedBytes::<U256, TriompheArc<[u64; 4]>>::from(alloy_tx)),
    alloy_tx
  );
  assert_eq!(
    alloy::B256::from(FixedHash::<U256, TriompheArc<[u8; 32]>>::from(alloy_tx)),
    alloy_tx
  );

  let alloy_addr = alloy::Address::new([0x99; 20]);
  assert_eq!(
    alloy::Address::from(FixedHash::<U160, TriompheArc<[u8; 20]>>::from(alloy_addr)),
    alloy_addr
  );

  let alloy_bloom = alloy::Bloom::new([0xaa; 256]);
  assert_eq!(
    alloy::Bloom::from(FixedBytes::<U2048, TriompheArc<[u64; 32]>>::from(
      alloy_bloom
    )),
    alloy_bloom
  );
}
