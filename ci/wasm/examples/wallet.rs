use karat::{
  Decimal,
  traits::WasmValue,
  typenum::{U8, U10},
  u256,
  wasm::WasmError,
};
use wasm_bindgen::prelude::{JsValue, wasm_bindgen};

type Price = Decimal<U10, U8>;

#[wasm_bindgen]
pub fn price(value: JsValue) -> Result<JsValue, WasmError> {
  Price::from_js(&value)?.to_js()
}

#[wasm_bindgen]
pub fn balance(value: JsValue) -> Result<JsValue, WasmError> {
  u256::from_js(&value)?.to_js()
}
