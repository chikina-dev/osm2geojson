use crate::ir::Feature;
use wasm_bindgen::prelude::*;

pub trait OutputWriter {
    fn begin(&mut self) -> Result<(), JsValue>;
    fn add_feature(&mut self, feature: &Feature) -> Result<(), JsValue>;
    fn end(&mut self) -> Result<(), JsValue>;
}

pub mod geojson;
pub mod parquet;
