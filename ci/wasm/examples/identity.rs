use wasm_bindgen::prelude::{JsValue, wasm_bindgen};

#[wasm_bindgen]
pub fn identity(value: JsValue) -> JsValue {
  value
}
