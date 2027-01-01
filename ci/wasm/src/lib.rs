//! A client that exercises the public API through the generated JavaScript exports.

use core::hint::black_box;

use karat::{
  B256, Decimal, DynamicDecimal, FixedBits, FixedBytes, FixedHash, Float, H160, H256, HalfEven,
  Int, NonZeroInt, NonZeroUint, Rounded, Saturating, Scaled, Uint, Wrapping, X87, aliases, bf16,
  f4e2m1, f6e2m3, f6e3m2, f8e4m3, f8e5m2, f80, i256,
  traits::WasmValue,
  typenum::{
    Diff, Sum, U, U0, U1, U2, U7, U8, U10, U12, U15, U18, U64, U76, U128, U256, U308, U65536,
    U131072,
  },
  u256, u1024,
  wasm::WasmError,
};
use wasm_bindgen::prelude::{JsValue, wasm_bindgen};

type Price = Decimal<U10, U8>;
type Quote = Scaled<Price>;
type Extra = Sum<U65536, U1>;
type TooWide = Sum<U131072, U1>;

#[wasm_bindgen]
pub fn client_features() -> String {
  [
    cfg!(feature = "alloc").then_some("alloc"),
    cfg!(feature = "std").then_some("std"),
    cfg!(feature = "eip55").then_some("eip55"),
    cfg!(feature = "bs58").then_some("bs58"),
    cfg!(feature = "zeroize").then_some("zeroize"),
    cfg!(feature = "triomphe").then_some("triomphe"),
  ]
  .into_iter()
  .flatten()
  .collect::<Vec<_>>()
  .join(",")
}

#[wasm_bindgen]
pub fn atomic_pointers() -> bool {
  cfg!(target_has_atomic = "ptr")
}

macro_rules! echo {
  ($($name:ident: $ty:ty;)+) => {$(
    #[wasm_bindgen]
    pub fn $name(value: JsValue) -> Result<JsValue, WasmError> {
      <$ty>::from_js(&value)?.to_js()
    }
  )+};
}

macro_rules! widths {
  ($($bits:literal => $u:ident, $i:ident;)+) => {$(
    echo! {
      $u: Uint<U<$bits>>;
      $i: Int<U<$bits>>;
    }
  )+};
}

widths! {
  0 => uint0, int0;
  1 => uint1, int1;
  7 => uint7, int7;
  8 => uint8, int8;
  9 => uint9, int9;
  12 => uint12, int12;
  16 => uint16, int16;
  31 => uint31, int31;
  32 => uint32, int32;
  33 => uint33, int33;
  53 => uint53, int53;
  63 => uint63, int63;
  64 => uint64, int64;
  65 => uint65, int65;
  127 => uint127, int127;
  128 => uint128, int128;
  129 => uint129, int129;
  255 => uint255, int255;
  256 => wei, change;
  257 => uint257, int257;
  4096 => uint4096, int4096;
  65536 => uint65536, int65536;
}

echo! {
  uint65535: Uint<Diff<U65536, U1>>;
  int65535: Int<Diff<U65536, U1>>;
  uint65537: Uint<Extra, [u128; 1024]>;
  int65537: Int<Extra, [u128; 1024]>;
  uint131072: Uint<U131072, [u128; 1024]>;
  int131072: Int<U131072, [u128; 1024]>;
  too_wide: Uint<TooWide, [u128; 2048]>;
  padded: Int<U7, [u8; 16]>;
  payment: NonZeroUint<U256>;
  offset: NonZeroInt<U7>;
  unit: NonZeroInt<U1>;
  unsigned_unit: NonZeroUint<U1>;
  counter: Wrapping<u256>;
  position: Saturating<i256>;
  nested: Wrapping<Saturating<NonZeroInt<U7>>>;
  price: Price;
  quote: Quote;
  tick: Rounded<Quote, HalfEven>;
  rounded_price: Rounded<Price, HalfEven>;
  unsigned_price: Decimal<U10, U8, u64>;
  fraction: Decimal<U0, U2>;
  whole: Decimal<U2, U0>;
  large_quote: Scaled<Decimal<U308, U0, u1024>>;
  dyn_i64: DynamicDecimal<U18, i64>;
  dyn_u64: DynamicDecimal<U18, u64>;
  dyn_i256: DynamicDecimal<U76, Int<U256>>;
  digest: B256;
  flags: FixedBits<U12>;
  flag_bytes: FixedBytes<U12>;
  empty_bytes: FixedBytes<U0>;
  empty_bits: FixedBits<U0>;
  large_bytes: FixedBytes<U131072, [u128; 1024]>;
  too_many_bits: FixedBits<TooWide, [u128; 2048]>;
  hash: H256;
  address: H160;
  short_hash: FixedHash<U12>;
  empty_hash: FixedHash<U0>;
  large_hash: FixedHash<U131072, [u128; 1024]>;
  too_long_hash: FixedHash<TooWide, [u128; 2048]>;
  extended: f80;
  packed: Float<U15, U64, X87, [u8; 10]>;
  quad: aliases::f128;
}

#[cfg(any(feature = "alloc", feature = "std"))]
mod heap {
  use std::rc::Rc;

  use super::*;
  use karat::typenum::{U18, U60, U320};

  echo! {
    boxed: Uint<U65536, Box<[u64; 1024]>>;
    shared: NonZeroInt<U256, Rc<[u64; 4]>>;
    boxed_quote: Scaled<Decimal<U60, U18, Uint<U320, Box<[u64; 5]>>>>;
    dyn_boxed: DynamicDecimal<U76, Int<U256, Box<[u64; 4]>>>;
    dyn_growable: karat::GrowableDecimal<karat::typenum::U4096>;
    dyn_long: karat::GrowableDecimal<U131072>;
    rc_flags: FixedBits<U12, Rc<[u32; 2]>>;
    boxed_address: FixedHash<karat::typenum::U160, Box<[u8; 20]>>;
  }
  #[cfg(target_has_atomic = "ptr")]
  echo! { arc_bytes: FixedBytes<U256, std::sync::Arc<[u64; 4]>>; }
  #[cfg(all(feature = "triomphe", target_has_atomic = "ptr"))]
  echo! { triomphe_int: Int<U256, triomphe::Arc<[u64; 4]>>; }
}

#[wasm_bindgen]
pub fn integer_text(value: JsValue) -> Result<String, WasmError> {
  Ok(i256::from_js(&value)?.to_string())
}

#[wasm_bindgen]
pub fn minimum() -> Result<JsValue, WasmError> {
  i256::MIN.to_js()
}

#[wasm_bindgen]
pub fn too_wide_output() -> Result<JsValue, WasmError> {
  Uint::<TooWide, [u128; 2048]>::ZERO.to_js()
}

#[wasm_bindgen]
pub fn too_many_bytes_output() -> Result<JsValue, WasmError> {
  FixedBytes::<TooWide, [u128; 2048]>::ZERO.to_js()
}

#[wasm_bindgen]
pub fn too_long_hash_output() -> Result<JsValue, WasmError> {
  FixedHash::<TooWide, [u128; 2048]>::ZERO.to_js()
}

#[wasm_bindgen]
pub fn quote_parts(value: JsValue) -> Result<String, WasmError> {
  let x = Quote::from_js(&value)?;
  Ok(format!("{}@{}", x.value().into_repr(), x.scale()))
}

#[wasm_bindgen]
pub fn hidden_scale() -> Result<JsValue, WasmError> {
  Quote::new(karat::dec!(1.25), 0).to_js()
}

#[wasm_bindgen]
pub fn hash_bytes(value: JsValue) -> Result<JsValue, WasmError> {
  H256::from_js(&value)?.as_fixed_bytes().to_js()
}

#[wasm_bindgen]
pub fn hash_text(value: JsValue) -> Result<JsValue, WasmError> {
  H256::from_fixed_bytes(B256::from_js(&value)?).to_js()
}

#[wasm_bindgen]
pub fn flag_value(value: JsValue) -> Result<u16, WasmError> {
  Ok(FixedBits::<U12>::from_js(&value)?.as_uint().value())
}

#[wasm_bindgen]
pub fn flag_pattern() -> Result<JsValue, WasmError> {
  FixedBits::from_uint(Uint::<U12>::new(0x0faa)).to_js()
}

#[wasm_bindgen]
pub fn client_memory() -> JsValue {
  wasm_bindgen::memory()
}

#[cfg(feature = "eip55")]
#[wasm_bindgen]
pub fn recipient(value: JsValue) -> Result<JsValue, WasmError> {
  Ok(H160::from_js_eip55(&value)?.to_js_eip55())
}

#[cfg(feature = "eip55")]
#[wasm_bindgen]
pub fn lenient(value: JsValue) -> Result<JsValue, WasmError> {
  Ok(H160::from_js_eip55_lenient(&value)?.to_js_eip55())
}

#[cfg(feature = "bs58")]
mod base58 {
  use karat::{
    typenum::U9,
    web3::{Pubkey, Signature},
  };

  use super::*;

  // Observe each direction separately through the default bytes or hexadecimal text.
  macro_rules! pair {
    ($ty:ty, $decode:ident, $encode:ident) => {
      #[wasm_bindgen]
      pub fn $decode(value: JsValue) -> Result<JsValue, WasmError> {
        <$ty>::from_js_base58(&value)?.to_js()
      }

      #[wasm_bindgen]
      pub fn $encode(value: JsValue) -> Result<JsValue, WasmError> {
        <$ty>::from_js(&value)?.to_js_base58()
      }
    };
  }

  pair!(Pubkey, key_from_base58, key_to_base58);
  pair!(Signature, signature_from_base58, signature_to_base58);
  pair!(B256, bytes_from_base58, bytes_to_base58);
  pair!(FixedBytes<U0>, empty_from_base58, empty_to_base58);
  pair!(FixedHash<U9>, nine_from_base58, nine_to_base58);
  pair!(FixedBytes<U12>, twelve_from_base58, twelve_to_base58);
  pair!(FixedHash<U1>, bit_from_base58, bit_to_base58);
  pair!(FixedBytes<U131072, [u128; 1024]>, wide_from_base58, wide_to_base58);

  type Beyond = FixedHash<TooWide, [u128; 2048]>;

  #[wasm_bindgen]
  pub fn oversized_from_base58(value: JsValue) -> Result<JsValue, WasmError> {
    Beyond::from_js_base58(&value)?.to_js_base58()
  }

  #[wasm_bindgen]
  pub fn oversized_to_base58() -> Result<JsValue, WasmError> {
    Beyond::ZERO.to_js_base58()
  }
}

macro_rules! small_float {
  ($ty:ty, $echo:ident, $decode:ident, $encode:ident) => {
    echo! { $echo: $ty; }

    #[wasm_bindgen]
    pub fn $decode(value: JsValue) -> Result<JsValue, WasmError> {
      <$ty>::from_js_bits(&value)?.to_js()
    }

    #[wasm_bindgen]
    pub fn $encode(value: JsValue) -> Result<JsValue, WasmError> {
      Ok(<$ty>::from_js(&value)?.to_js_bits())
    }
  };
}

small_float!(aliases::f16, half, decode_half, encode_half);
small_float!(bf16, brain, decode_brain, encode_brain);
small_float!(f8e4m3, e4m3, decode_e4m3, encode_e4m3);
small_float!(f8e5m2, e5m2, decode_e5m2, encode_e5m2);
small_float!(f6e2m3, e2m3, decode_e2m3, encode_e2m3);
small_float!(f6e3m2, e3m2, decode_e3m2, encode_e3m2);
small_float!(f4e2m1, e2m1, decode_e2m1, encode_e2m1);

#[wasm_bindgen]
pub fn half_bits(value: JsValue) -> Result<JsValue, WasmError> {
  Ok(aliases::f16::from_js_bits(&value)?.to_js_bits())
}

#[wasm_bindgen]
pub fn quad_pattern(value: JsValue) -> Result<String, WasmError> {
  Ok(format!(
    "{:032x}",
    aliases::f128::from_js(&value)?.to_bits()
  ))
}

#[wasm_bindgen]
pub fn extended_one() -> Result<JsValue, WasmError> {
  f80::from_bits(0x3fff_8000_0000_0000_0001).to_js()
}

// Each timed call crosses the boundary in only one direction with an amount.
// The comparison also gives the caller an independent check on every read.
macro_rules! measure {
  ($ty:ty, $read:ident, $write:ident) => {
    #[wasm_bindgen]
    pub fn $read(value: JsValue) -> Result<bool, WasmError> {
      Ok(black_box(<$ty>::from_js(&value)?) == <$ty>::MAX)
    }

    #[wasm_bindgen]
    pub fn $write() -> Result<JsValue, WasmError> {
      black_box(<$ty>::MAX).to_js()
    }
  };
}

measure!(Uint<U64>, read64, write64);
measure!(Uint<U128>, read128, write128);
measure!(u256, read256, write256);
measure!(Price, read_price, write_price);
