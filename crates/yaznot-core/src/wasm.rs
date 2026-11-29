//! Zero-bundler `wasm-bindgen` bindings (`--target no-modules --no-modules-global yaznotTextWasm`).

use wasm_bindgen::prelude::*;

use crate::data;
use crate::html;
use crate::markdown::{LineJoinMode, markdown_to_html};
use crate::search::{SearchIndex, SearchInputItem};
use crate::stats;
use crate::text;
use crate::trash;

#[wasm_bindgen]
pub fn escape_html_wasm(s: &str) -> String {
    text::escape_html(s)
}

#[wasm_bindgen]
pub fn html_to_text_wasm(s: &str) -> String {
    html::html_to_text(s)
}

#[wasm_bindgen]
pub fn count_words_wasm(s: &str) -> usize {
    html::count_words_in_html(s)
}

#[wasm_bindgen]
pub fn sanitize_html_wasm(s: &str) -> String {
    html::sanitize_html(s)
}

#[wasm_bindgen]
pub fn markdown_to_html_wasm(md: &str, join_with_space: bool) -> String {
    let mode = if join_with_space {
        LineJoinMode::Space
    } else {
        LineJoinMode::Br
    };
    markdown_to_html(md, mode)
}

#[wasm_bindgen]
pub fn html_to_plain_text_wasm(s: &str) -> String {
    html::html_to_plain_text(s)
}

#[wasm_bindgen]
pub fn html_to_markdown_wasm(s: &str) -> String {
    html::html_to_markdown(s)
}

#[wasm_bindgen]
pub fn tr_lower_wasm(s: &str) -> String {
    text::tr_lower(s)
}

#[wasm_bindgen]
pub fn slugify_wasm(s: &str) -> String {
    text::slugify(s)
}

#[wasm_bindgen]
pub fn sanitize_file_name_wasm(s: &str) -> String {
    text::sanitize_file_name(s)
}

#[wasm_bindgen]
pub fn quick_hash_wasm(s: &str) -> String {
    text::quick_hash(s)
}

#[wasm_bindgen]
pub fn normalize_sections_wasm(json: &str) -> Result<String, JsValue> {
    data::normalize_sections_json(json).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub struct WasmSearchIndex {
    inner: SearchIndex,
}

#[wasm_bindgen]
impl WasmSearchIndex {
    #[wasm_bindgen(constructor)]
    pub fn new(entries_json: &str) -> Result<Self, JsValue> {
        let items: Vec<SearchInputItem> = serde_json::from_str(entries_json)
            .map_err(|e| JsValue::from_str(&format!("Error: {e}")))?;
        Ok(Self {
            inner: SearchIndex::new(items),
        })
    }

    pub fn query_json(&self, q: &str, limit: usize) -> Result<String, JsValue> {
        let matches = self.inner.query(q, limit);
        serde_json::to_string(&matches).map_err(|e| JsValue::from_str(&format!("Error: {e}")))
    }
}

#[wasm_bindgen]
pub fn compute_stats_wasm(sections_json: &str, hidden_json: &str) -> Result<String, JsValue> {
    stats::compute_stats_json(sections_json, hidden_json).map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn prune_expired_trash_wasm(trash_json: &str, cutoff_ms: f64) -> Result<String, JsValue> {
    trash::prune_expired_trash_json(trash_json, cutoff_ms.max(0.0) as u64)
        .map_err(|e| JsValue::from_str(&e))
}

#[wasm_bindgen]
pub fn merge_sections_wasm(existing_json: &str, imported_json: &str) -> Result<String, JsValue> {
    trash::merge_sections_json(existing_json, imported_json).map_err(|e| JsValue::from_str(&e))
}
