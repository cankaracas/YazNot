//! Runtime Supabase & OAuth configuration loader (`config.json`) + normalized app URL resolver.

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

/// Normalize a browser `location.pathname` into a directory base ending with `/`.
/// Examples:
/// - `"/app/"` -> `"/app/"`
/// - `"/app"` -> `"/app/"`
/// - `"/app/index.html"` -> `"/app/"`
/// - `"/"` or `""` -> `"/"`
pub fn normalize_app_base_path(pathname: &str) -> String {
    let trimmed = pathname.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    if trimmed.ends_with('/') {
        return trimmed.to_string();
    }
    if let Some((dir, last)) = trimmed.rsplit_once('/')
        && last.contains('.')
    {
        if dir.is_empty() {
            return "/".to_string();
        }
        return format!("{dir}/");
    }
    format!("{trimmed}/")
}

/// Resolve an app-relative asset path (e.g. `config.json`, `service-worker.js`, `stt/stt-worker.js`)
/// against `origin` and `pathname`, safely handling `/app` without a trailing slash.
pub fn resolve_app_url_from_parts(origin: &str, pathname: &str, relative_path: &str) -> String {
    let rel = relative_path
        .trim_start_matches("./")
        .trim_start_matches('/');
    let base = normalize_app_base_path(pathname);
    let clean_origin = origin.trim().trim_end_matches('/');
    if clean_origin.is_empty() || clean_origin == "null" {
        return format!("{base}{rel}");
    }
    format!("{clean_origin}{base}{rel}")
}

/// Resolve an app-relative asset path against the current `window.location`.
pub fn resolve_app_url(relative_path: &str) -> String {
    let Some(window) = web_sys::window() else {
        return relative_path.to_string();
    };
    let loc = window.location();
    let origin = loc.origin().unwrap_or_default();
    let pathname = loc.pathname().unwrap_or_else(|_| "/".to_string());
    resolve_app_url_from_parts(&origin, &pathname, relative_path)
}

/// Fetch and parse `config.json` via `web_sys::Window::fetch_with_str`.
pub async fn load_config() -> Result<AppConfig, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let url = resolve_app_url("config.json");
    let resp_val = JsFuture::from(window.fetch_with_str(&url)).await?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|e| CloudError::new(format!("unexpected fetch response: {e:?}")))?;

    if !resp.ok() {
        return Err(CloudError::http(
            resp.status(),
            format!("failed to load config.json ({url}): {}", resp.status_text()),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_base_path_handles_trailing_slash_and_html() {
        assert_eq!(normalize_app_base_path(""), "/");
        assert_eq!(normalize_app_base_path("/"), "/");
        assert_eq!(normalize_app_base_path("/app"), "/app/");
        assert_eq!(normalize_app_base_path("/app/"), "/app/");
        assert_eq!(normalize_app_base_path("/app/index.html"), "/app/");
        assert_eq!(normalize_app_base_path("/index.html"), "/");
    }

    #[test]
    fn resolve_app_url_handles_no_trailing_slash() {
        assert_eq!(
            resolve_app_url_from_parts("https://yaznot.vercel.app", "/app", "config.json"),
            "https://yaznot.vercel.app/app/config.json"
        );
        assert_eq!(
            resolve_app_url_from_parts("https://yaznot.vercel.app", "/app/", "./stt/stt-worker.js"),
            "https://yaznot.vercel.app/app/stt/stt-worker.js"
        );
        assert_eq!(
            resolve_app_url_from_parts("http://127.0.0.1:4176", "/", "service-worker.js"),
            "http://127.0.0.1:4176/service-worker.js"
        );
    }
}
