//! Typed bindings to `window.__TAURI__.core.invoke` plus web fallbacks.

use js_sys::{Array, Function, Object, Reflect};
use serde::Serialize;
use serde_json::{Value, json};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, HtmlIFrameElement, Url};

use yaznot_core::text::escape_html_simple;

use crate::js_err::CloudError;

/// Returns `true` if `window.__TAURI__.core.invoke` is a callable function.
pub fn is_available() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(tauri) = Reflect::get(&window, &JsValue::from_str("__TAURI__")) else {
        return false;
    };
    if tauri.is_null() || tauri.is_undefined() {
        return false;
    }
    let Ok(core) = Reflect::get(&tauri, &JsValue::from_str("core")) else {
        return false;
    };
    if core.is_null() || core.is_undefined() {
        return false;
    }
    Reflect::get(&core, &JsValue::from_str("invoke"))
        .map(|v| v.is_function())
        .unwrap_or(false)
}

async fn invoke_raw(command: &str, args: Value) -> Result<Value, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let tauri = Reflect::get(&window, &JsValue::from_str("__TAURI__"))?;
    let core = Reflect::get(&tauri, &JsValue::from_str("core"))?;
    let invoke_val = Reflect::get(&core, &JsValue::from_str("invoke"))?;
    let invoke_fn: Function = invoke_val
        .dyn_into()
        .map_err(|_| CloudError::new("__TAURI__.core.invoke is not a function"))?;

    let args_json = serde_json::to_string(&args)?;
    let js_args = js_sys::JSON::parse(&args_json)?;
    let promise_val = invoke_fn.call2(&core, &JsValue::from_str(command), &js_args)?;
    let promise: js_sys::Promise = promise_val
        .dyn_into()
        .map_err(|_| CloudError::new("__TAURI__.core.invoke did not return a Promise"))?;

    let res = JsFuture::from(promise).await?;
    if res.is_null() || res.is_undefined() {
        return Ok(Value::Null);
    }
    let res_json = js_sys::JSON::stringify(&res)?
        .as_string()
        .ok_or_else(|| CloudError::new("failed to stringify Tauri response"))?;
    Ok(serde_json::from_str(&res_json)?)
}

pub async fn pick_image() -> Result<Value, CloudError> {
    invoke_raw("pick_image", json!({})).await
}

pub async fn export_backup<T: Serialize>(payload: &T) -> Result<Value, CloudError> {
    let val = serde_json::to_value(payload)?;
    invoke_raw("export_backup", json!({ "payload": val })).await
}

pub async fn import_backup(path: Option<&str>) -> Result<Value, CloudError> {
    invoke_raw("import_backup", json!({ "path": path })).await
}

pub async fn find_backups() -> Result<Value, CloudError> {
    invoke_raw("find_backups", json!({})).await
}

pub async fn auto_backup<T: Serialize>(payload: &T) -> Result<Value, CloudError> {
    let val = serde_json::to_value(payload)?;
    invoke_raw("auto_backup", json!({ "payload": val })).await
}

pub async fn open_backups_folder() -> Result<Value, CloudError> {
    invoke_raw("open_backups_folder", json!({})).await
}

pub async fn confirm(opts: &Value) -> Result<Value, CloudError> {
    invoke_raw("confirm", json!({ "opts": opts })).await
}

pub async fn load_legacy(key: &str) -> Result<Value, CloudError> {
    invoke_raw("load_legacy", json!({ "key": key })).await
}

pub async fn google_sign_in(url: &str) -> Result<Value, CloudError> {
    invoke_raw("google_sign_in", json!({ "url": url })).await
}

pub async fn save_text_file(title: &str, text: &str, ext: &str) -> Result<Value, CloudError> {
    invoke_raw(
        "save_text_file",
        json!({ "title": title, "text": text, "ext": ext }),
    )
    .await
}

pub async fn export_pdf(title: &str, html: &str) -> Result<Value, CloudError> {
    invoke_raw("export_pdf", json!({ "title": title, "html": html })).await
}

pub async fn extract_pdf_text(bytes: &[u8]) -> Result<Value, CloudError> {
    invoke_raw("extract_pdf_text", json!({ "bytes": bytes })).await
}

pub async fn save_guide_pdf(lang: &str) -> Result<Value, CloudError> {
    invoke_raw("save_guide_pdf", json!({ "lang": lang })).await
}

pub async fn open_external(url: &str) -> Result<Value, CloudError> {
    invoke_raw("open_external", json!({ "url": url })).await
}

pub async fn set_memory_level(low: bool) -> Result<Value, CloudError> {
    invoke_raw("set_memory_level", json!({ "low": low })).await
}

pub async fn trim_helper_processes() -> Result<Value, CloudError> {
    invoke_raw("trim_helper_processes", json!({})).await
}

pub async fn set_stt_busy(busy: bool) -> Result<Value, CloudError> {
    invoke_raw("set_stt_busy", json!({ "busy": busy })).await
}

// ===== Web fallbacks =====

fn trigger_blob_download(content: &str, file_name: &str, mime: &str) -> Result<Value, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let document = window
        .document()
        .ok_or_else(|| CloudError::new("document not available"))?;
    let body = document
        .body()
        .ok_or_else(|| CloudError::new("document.body not available"))?;

    let parts = Array::new();
    parts.push(&JsValue::from_str(content));
    let bag = BlobPropertyBag::new();
    bag.set_type(mime);
    let blob = Blob::new_with_str_sequence_and_options(&parts, &bag)?;
    let url = Url::create_object_url_with_blob(&blob)?;

    let a = document.create_element("a")?;
    a.set_attribute("href", &url)?;
    a.set_attribute("download", file_name)?;
    body.append_child(&a)?;
    if let Some(html_el) = a.dyn_ref::<web_sys::HtmlElement>() {
        html_el.click();
    }
    body.remove_child(&a)?;

    let url_clone = url.clone();
    let revoke_cb = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&url_clone);
    });
    let _ = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke_cb.unchecked_ref(), 2000);

    Ok(json!({ "ok": true, "filePath": file_name }))
}

/// Download plain/markdown/HTML text with UTF-8 BOM for Windows Notepad compatibility.
pub fn download_blob_text(text: &str, file_name: &str, mime: &str) -> Result<Value, CloudError> {
    let with_bom = format!("\u{FEFF}{text}");
    trigger_blob_download(&with_bom, file_name, mime)
}

/// Download a JSON backup file in the browser.
pub fn download_json<T: Serialize>(payload: &T, file_name: &str) -> Result<Value, CloudError> {
    let json_text = serde_json::to_string_pretty(payload)?;
    trigger_blob_download(&json_text, file_name, "application/json")
}

/// Build standalone printable HTML document matching `ui/cloud-api.js:buildPdfHtml`.
pub fn build_pdf_html(title: &str, html: &str) -> String {
    build_pdf_html_with_lang(title, html, "tr")
}

/// Build standalone printable HTML document with an explicit BCP-47 language code (`"tr"` or `"en"`).
pub fn build_pdf_html_with_lang(title: &str, html: &str, lang_code: &str) -> String {
    let lang = if lang_code.eq_ignore_ascii_case("en") {
        "en"
    } else {
        "tr"
    };
    let fallback_title = if lang == "en" { "Document" } else { "Belge" };
    let safe_title = escape_html_simple(if title.is_empty() {
        fallback_title
    } else {
        title
    });
    format!(
        "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
<title>{safe_title}</title>\
<style>\
html,body{{margin:0;padding:0;background:#fff;color:#111;}}\
body{{font-family:\"Segoe UI\",Roboto,Arial,Helvetica,sans-serif;font-size:13pt;line-height:1.6;padding:40px;}}\
h1,h2,h3{{font-weight:700;color:#111;margin:0.6em 0 0.3em;page-break-after:avoid;}}\
p,div{{margin:0.4em 0;}}\
img{{max-width:100%;height:auto;}}\
b,strong{{font-weight:700;}}\
i,em{{font-style:italic;}}\
u{{text-decoration:underline;}}\
</style></head><body>{html}</body></html>"
    )
}

/// Print HTML via a hidden `<iframe>` in the browser ("Save as PDF").
pub fn print_html_iframe(title: &str, html: &str) -> Result<Value, CloudError> {
    print_html_iframe_with_lang(title, html, "tr")
}

/// Print HTML via a hidden `<iframe>` in the browser with language-aware document metadata.
pub fn print_html_iframe_with_lang(
    title: &str,
    html: &str,
    lang_code: &str,
) -> Result<Value, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let document = window
        .document()
        .ok_or_else(|| CloudError::new("document not available"))?;
    let body = document
        .body()
        .ok_or_else(|| CloudError::new("document.body not available"))?;

    let iframe_el = document.create_element("iframe")?;
    iframe_el.set_attribute(
        "style",
        "position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden;",
    )?;
    body.append_child(&iframe_el)?;

    let iframe: HtmlIFrameElement = iframe_el
        .dyn_into()
        .map_err(|_| CloudError::new("failed to cast iframe"))?;
    let content_win = iframe
        .content_window()
        .ok_or_else(|| CloudError::new("iframe contentWindow unavailable"))?;
    let iframe_doc = content_win
        .document()
        .ok_or_else(|| CloudError::new("iframe document unavailable"))?;

    let full_html = build_pdf_html_with_lang(title, html, lang_code);
    // Write via document.open / write / close using Reflect to support arbitrary HTML strings.
    let open_fn: Function = Reflect::get(&iframe_doc, &JsValue::from_str("open"))?.dyn_into()?;
    let write_fn: Function = Reflect::get(&iframe_doc, &JsValue::from_str("write"))?.dyn_into()?;
    let close_fn: Function = Reflect::get(&iframe_doc, &JsValue::from_str("close"))?.dyn_into()?;
    let _ = open_fn.call0(&iframe_doc)?;
    let _ = write_fn.call1(&iframe_doc, &JsValue::from_str(&full_html))?;
    let _ = close_fn.call0(&iframe_doc)?;

    let win_for_print = content_win.clone();
    let print_cb = Closure::once_into_js(move || {
        let _ = win_for_print.focus();
        let _ = win_for_print.print();
    });
    let _ =
        window.set_timeout_with_callback_and_timeout_and_arguments_0(print_cb.unchecked_ref(), 400);

    let iframe_node: web_sys::Node = iframe.into();
    let cleanup_cb = Closure::once_into_js(move || {
        if let Some(parent) = iframe_node.parent_node() {
            let _ = parent.remove_child(&iframe_node);
        }
    });
    let _ = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(cleanup_cb.unchecked_ref(), 60_000);

    Ok(json!({ "ok": true, "printed": true }))
}

/// Open an external `http://` or `https://` URL in a new browser tab.
pub fn open_external_url(url: &str) -> Result<Value, CloudError> {
    let lower = url.trim().to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Ok(json!({ "ok": false, "error": "Gecersiz baglanti" }));
    }
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer")?;
    Ok(json!({ "ok": true }))
}

#[allow(dead_code)]
fn _unused_object_marker(_: Object) {}
