use crate::model::PrettySource;
use crate::parse::{detect_columns, parse_pretty_document};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub fn parse_pretty_document_json(
    entrypoint: &str,
    files_json: &str,
    assets_json: &str,
) -> Result<String, JsValue> {
    let files: Vec<PrettySource> =
        serde_json::from_str(files_json).map_err(|err| JsValue::from_str(&err.to_string()))?;
    let assets: Vec<String> =
        serde_json::from_str(assets_json).map_err(|err| JsValue::from_str(&err.to_string()))?;
    let doc = parse_pretty_document(entrypoint, &files, &assets);
    serde_json::to_string(&doc).map_err(|err| JsValue::from_str(&err.to_string()))
}

#[wasm_bindgen]
pub fn detect_columns_json(source: &str) -> u8 {
    detect_columns(source)
}
