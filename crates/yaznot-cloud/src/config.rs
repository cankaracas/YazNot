//! Runtime Supabase & OAuth configuration loader (`config.json`).

use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::Response;

use crate::js_err::CloudError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(alias = "supabase_url")]
    pub supabase_url: String,
    #[serde(alias = "supabase_key")]
    pub supabase_key: String,
    #[serde(default = "default_oauth_redirect", alias = "oauth_redirect")]
    pub oauth_redirect: String,
}

fn default_oauth_redirect() -> String {
    "https://yaznot.vercel.app/app/".to_string()
}

/// Fetch and parse `config.json` via `web_sys::Window::fetch_with_str`.
pub async fn load_config() -> Result<AppConfig, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let resp_val = JsFuture::from(window.fetch_with_str("config.json")).await?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|e| CloudError::new(format!("unexpected fetch response: {e:?}")))?;

    if !resp.ok() {
        return Err(CloudError::http(
            resp.status(),
            format!("failed to load config.json: {}", resp.status_text()),
        ));
    }

    let text_val = JsFuture::from(resp.text()?).await?;
    let text = text_val
        .as_string()
        .ok_or_else(|| CloudError::new("config.json response body is not a string"))?;
    let mut cfg: AppConfig = serde_json::from_str(&text)?;
    cfg.supabase_url = cfg.supabase_url.trim_end_matches('/').to_string();
    Ok(cfg)
}
