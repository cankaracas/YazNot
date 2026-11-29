//! Pure-Rust PostgREST client for `kv_store` and `shares` with automatic 401 token refresh.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

use yaznot_core::models::ShareRow;

use crate::auth::{encode_uri_component, refresh_session};
use crate::config::AppConfig;
use crate::js_err::{now_ms, CloudError};
use crate::vault::{archive_session, load_active_session, KeyValueStorage, Session};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KvRow {
    pub value: Value,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
struct KvUpsertPayload<'a> {
    user_id: &'a str,
    key: &'a str,
    value: &'a Value,
    updated_at: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShareInsertPayload<'a> {
    pub sender_id: &'a str,
    pub receiver_email: &'a str,
    pub content_type: &'a str,
    pub content_data: &'a Value,
    pub message: Option<&'a str>,
    pub status: &'a str,
}

#[derive(Debug, Clone, Serialize)]
struct ShareStatusUpdate<'a> {
    status: &'a str,
}

async fn send_rest_once(
    cfg: &AppConfig,
    method: &str,
    path: &str,
    access_token: &str,
    prefer: Option<&str>,
    body: Option<&str>,
) -> Result<(u16, String), CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let url = format!("{}{}", cfg.supabase_url.trim_end_matches('/'), path);

    let init = RequestInit::new();
    init.set_method(method);
    init.set_mode(RequestMode::Cors);

    let headers = Headers::new()?;
    headers.set("apikey", &cfg.supabase_key)?;
    headers.set("Authorization", &format!("Bearer {access_token}"))?;
    if let Some(p) = prefer {
        headers.set("Prefer", p)?;
    }
    if let Some(json_body) = body {
        headers.set("Content-Type", "application/json")?;
        init.set_body(&wasm_bindgen::JsValue::from_str(json_body));
        if json_body.len() <= 55_000 {
            let _ = js_sys::Reflect::set(
                &init,
                &wasm_bindgen::JsValue::from_str("keepalive"),
                &wasm_bindgen::JsValue::TRUE,
            );
        }
    }
    init.set_headers(&headers);

    let request = Request::new_with_str_and_init(&url, &init)?;
    let resp_val = JsFuture::from(window.fetch_with_request(&request)).await?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|e| CloudError::new(format!("unexpected fetch response: {e:?}")))?;

    let status = resp.status();
    let text_val = JsFuture::from(resp.text()?).await?;
    let text = text_val.as_string().unwrap_or_default();
    Ok((status, text))
}

/// Execute a PostgREST request with automatic single-retry token refresh on HTTP 401.
async fn rest_with_refresh(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    method: &str,
    path: &str,
    prefer: Option<&str>,
    body: Option<&str>,
) -> Result<String, CloudError> {
    let session: Session = load_active_session(store)
        .ok_or_else(|| CloudError::new("no-user"))?;

    let (status, text) =
        send_rest_once(cfg, method, path, &session.access_token, prefer, body).await?;

    if status == 401 && !session.refresh_token.is_empty() {
        let refreshed = refresh_session(cfg, &session.refresh_token).await?;
        archive_session(store, &refreshed, now_ms());
        let (retry_status, retry_text) = send_rest_once(
            cfg,
            method,
            path,
            &refreshed.access_token,
            prefer,
            body,
        )
        .await?;
        if !(200..300).contains(&retry_status) {
            return Err(CloudError::http(retry_status, retry_text));
        }
        return Ok(retry_text);
    }

    if !(200..300).contains(&status) {
        return Err(CloudError::http(status, text));
    }
    Ok(text)
}

/// GET `/rest/v1/kv_store?select=value,updated_at&user_id=eq.<uid>&key=eq.<key>&limit=1`
pub async fn kv_get(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
    key: &str,
) -> Result<Option<KvRow>, CloudError> {
    let path = format!(
        "/rest/v1/kv_store?select=value,updated_at&user_id=eq.{}&key=eq.{}&limit=1",
        encode_uri_component(uid),
        encode_uri_component(key),
    );
    let text = rest_with_refresh(cfg, store, "GET", &path, None, None).await?;
    let rows: Vec<KvRow> = serde_json::from_str(&text)?;
    Ok(rows.into_iter().next())
}

/// POST `/rest/v1/kv_store?on_conflict=user_id,key` with `Prefer: resolution=merge-duplicates`.
pub async fn kv_upsert(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
    key: &str,
    value: &Value,
    updated_at_iso: &str,
) -> Result<(), CloudError> {
    let body = serde_json::to_string(&KvUpsertPayload {
        user_id: uid,
        key,
        value,
        updated_at: updated_at_iso,
    })?;
    rest_with_refresh(
        cfg,
        store,
        "POST",
        "/rest/v1/kv_store?on_conflict=user_id,key",
        Some("resolution=merge-duplicates"),
        Some(&body),
    )
    .await?;
    Ok(())
}

pub fn format_kv_upsert_raw_body(
    uid: &str,
    key: &str,
    value_json: &str,
    updated_at_iso: &str,
) -> Result<String, CloudError> {
    Ok(format!(
        r#"{{"user_id":{},"key":{},"value":{value_json},"updated_at":{}}}"#,
        serde_json::to_string(uid)?,
        serde_json::to_string(key)?,
        serde_json::to_string(updated_at_iso)?,
    ))
}

/// POST `/rest/v1/kv_store?on_conflict=user_id,key` using a pre-serialized `value_json` string.
pub async fn kv_upsert_raw(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
    key: &str,
    value_json: &str,
    updated_at_iso: &str,
) -> Result<(), CloudError> {
    let body = format_kv_upsert_raw_body(uid, key, value_json, updated_at_iso)?;
    rest_with_refresh(
        cfg,
        store,
        "POST",
        "/rest/v1/kv_store?on_conflict=user_id,key",
        Some("resolution=merge-duplicates"),
        Some(&body),
    )
    .await?;
    Ok(())
}

/// POST `/rest/v1/shares`
pub async fn shares_insert(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    payload: &ShareInsertPayload<'_>,
) -> Result<(), CloudError> {
    let body = serde_json::to_string(payload)?;
    rest_with_refresh(
        cfg,
        store,
        "POST",
        "/rest/v1/shares",
        Some("return=minimal"),
        Some(&body),
    )
    .await?;
    Ok(())
}

/// GET `/rest/v1/shares?select=*&receiver_email=eq.<email>&order=created_at.desc&limit=100`
pub async fn shares_list_incoming(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    email: &str,
) -> Result<Vec<ShareRow>, CloudError> {
    let normalized = email.trim().to_lowercase();
    let path = format!(
        "/rest/v1/shares?select=*&receiver_email=eq.{}&order=created_at.desc&limit=100",
        encode_uri_component(&normalized),
    );
    let text = rest_with_refresh(cfg, store, "GET", &path, None, None).await?;
    let rows: Vec<ShareRow> = serde_json::from_str(&text)?;
    Ok(rows)
}

/// GET `/rest/v1/shares?select=*&sender_id=eq.<uid>&order=created_at.desc&limit=100`
pub async fn shares_list_sent(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
) -> Result<Vec<ShareRow>, CloudError> {
    let path = format!(
        "/rest/v1/shares?select=*&sender_id=eq.{}&order=created_at.desc&limit=100",
        encode_uri_component(uid),
    );
    let text = rest_with_refresh(cfg, store, "GET", &path, None, None).await?;
    let rows: Vec<ShareRow> = serde_json::from_str(&text)?;
    Ok(rows)
}

/// PATCH `/rest/v1/shares?id=eq.<share_id>`
pub async fn shares_update_status(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    share_id: &str,
    status: &str,
) -> Result<(), CloudError> {
    let path = format!(
        "/rest/v1/shares?id=eq.{}",
        encode_uri_component(share_id),
    );
    let body = serde_json::to_string(&ShareStatusUpdate { status })?;
    rest_with_refresh(
        cfg,
        store,
        "PATCH",
        &path,
        Some("return=minimal"),
        Some(&body),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::format_kv_upsert_raw_body;

    #[test]
    fn kv_upsert_raw_body_matches_typed_payload() {
        let raw_val = r#"{"sections":[]}"#;
        let raw_body =
            format_kv_upsert_raw_body("u1", "sections", raw_val, "2026-01-01T00:00:00Z").unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw_body).unwrap();
        assert_eq!(parsed["user_id"], "u1");
        assert_eq!(parsed["key"], "sections");
        assert_eq!(parsed["value"]["sections"], serde_json::json!([]));
        assert_eq!(parsed["updated_at"], "2026-01-01T00:00:00Z");
    }
}
