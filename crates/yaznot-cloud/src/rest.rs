//! Pure-Rust PostgREST client for `kv_store` and `shares` with single-flight 401 token refresh.

use std::cell::RefCell;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

use yaznot_core::models::ShareRow;

use crate::auth::{encode_uri_component, refresh_session};
use crate::config::AppConfig;
use crate::js_err::{CloudError, now_ms};
use crate::vault::{KeyValueStorage, Session, archive_session, load_active_session};

thread_local! {
    /// Single-flight promise coalescing concurrent 401 token refreshes so Supabase
    /// single-use refresh tokens are never sent twice in parallel.
    static REFRESH_IN_FLIGHT: RefCell<Option<js_sys::Promise>> = const { RefCell::new(None) };
    static AUTH_EXPIRED_CB: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Register a UI callback invoked when a session refresh permanently fails (HTTP 400/401/403).
pub fn set_auth_expired_handler(cb: Box<dyn Fn()>) {
    AUTH_EXPIRED_CB.with(|slot| *slot.borrow_mut() = Some(cb));
}

fn notify_auth_expired() {
    AUTH_EXPIRED_CB.with(|slot| {
        if let Some(cb) = slot.borrow().as_ref() {
            cb();
        }
    });
}

fn is_permanent_refresh_failure(err: &CloudError) -> bool {
    matches!(err.status, Some(400 | 401 | 403))
}

async fn refresh_single_flight(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    failed_access_token: &str,
) -> Result<Session, CloudError> {
    // Wait if another request is already refreshing.
    let existing = REFRESH_IN_FLIGHT.with(|slot| slot.borrow().clone());
    if let Some(p) = existing {
        let _ = JsFuture::from(p).await;
        if let Some(latest) = load_active_session(store)
            && latest.access_token != failed_access_token
        {
            return Ok(latest);
        }
        return Err(CloudError::http(401, "session refresh failed"));
    }

    // Re-check vault in case a just-finished refresh already rotated the token.
    let current = load_active_session(store).ok_or_else(|| CloudError::new("no-user"))?;
    if current.access_token != failed_access_token && !current.access_token.is_empty() {
        return Ok(current);
    }
    if current.refresh_token.is_empty() {
        notify_auth_expired();
        return Err(CloudError::http(401, "missing refresh token"));
    }

    let resolve_cell: Rc<RefCell<Option<js_sys::Function>>> = Rc::new(RefCell::new(None));
    let res_init = resolve_cell.clone();
    let gate = js_sys::Promise::new(&mut |resolve, _reject| {
        *res_init.borrow_mut() = Some(resolve);
    });
    REFRESH_IN_FLIGHT.with(|slot| *slot.borrow_mut() = Some(gate));

    struct RefreshGateGuard(Rc<RefCell<Option<js_sys::Function>>>);
    impl Drop for RefreshGateGuard {
        fn drop(&mut self) {
            REFRESH_IN_FLIGHT.with(|slot| {
                let _ = slot.try_borrow_mut().map(|mut g| *g = None);
            });
            if let Ok(mut f_opt) = self.0.try_borrow_mut()
                && let Some(f) = f_opt.take()
            {
                let _ = f.call0(&wasm_bindgen::JsValue::NULL);
            }
        }
    }
    let _guard = RefreshGateGuard(resolve_cell);

    match refresh_session(cfg, &current.refresh_token).await {
        Ok(refreshed) => {
            archive_session(store, &refreshed, now_ms());
            Ok(refreshed)
        }
        Err(err) => {
            if is_permanent_refresh_failure(&err) {
                notify_auth_expired();
            }
            Err(err)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KvRow {
    pub value: Value,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
struct KvUpdatedAtRow {
    updated_at: String,
}

pub fn parse_upsert_updated_at(resp_text: &str) -> Option<String> {
    let trimmed = resp_text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rows: Vec<KvUpdatedAtRow> = serde_json::from_str(trimmed).ok()?;
    rows.into_iter()
        .next()
        .map(|r| r.updated_at)
        .filter(|s| !s.is_empty())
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

/// Execute a PostgREST request with proactive expiry check and single-flight 401 token refresh.
async fn rest_with_refresh(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    method: &str,
    path: &str,
    prefer: Option<&str>,
    body: Option<&str>,
) -> Result<String, CloudError> {
    let mut session: Session =
        load_active_session(store).ok_or_else(|| CloudError::new("no-user"))?;

    // Proactively refresh if token expires within 30s to avoid wasted 401 round-trips.
    let now_s = now_ms() / 1000;
    if let Some(exp) = session.expires_at
        && exp <= now_s + 30
        && !session.refresh_token.is_empty()
        && let Ok(refreshed) = refresh_single_flight(cfg, store, &session.access_token).await
    {
        session = refreshed;
    }

    let (status, text) =
        send_rest_once(cfg, method, path, &session.access_token, prefer, body).await?;

    if status == 401 {
        let refreshed = refresh_single_flight(cfg, store, &session.access_token).await?;
        let (retry_status, retry_text) =
            send_rest_once(cfg, method, path, &refreshed.access_token, prefer, body).await?;
        if retry_status == 401 {
            notify_auth_expired();
        }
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

/// POST `/rest/v1/kv_store?on_conflict=user_id,key&select=updated_at` with
/// `Prefer: resolution=merge-duplicates,return=representation`.
pub async fn kv_upsert(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
    key: &str,
    value: &Value,
    updated_at_iso: &str,
) -> Result<Option<String>, CloudError> {
    let body = serde_json::to_string(&KvUpsertPayload {
        user_id: uid,
        key,
        value,
        updated_at: updated_at_iso,
    })?;
    let text = rest_with_refresh(
        cfg,
        store,
        "POST",
        "/rest/v1/kv_store?on_conflict=user_id,key&select=updated_at",
        Some("resolution=merge-duplicates,return=representation"),
        Some(&body),
    )
    .await?;
    Ok(parse_upsert_updated_at(&text))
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

/// POST `/rest/v1/kv_store?on_conflict=user_id,key&select=updated_at` using a pre-serialized
/// `value_json` string.
pub async fn kv_upsert_raw(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
    uid: &str,
    key: &str,
    value_json: &str,
    updated_at_iso: &str,
) -> Result<Option<String>, CloudError> {
    let body = format_kv_upsert_raw_body(uid, key, value_json, updated_at_iso)?;
    let text = rest_with_refresh(
        cfg,
        store,
        "POST",
        "/rest/v1/kv_store?on_conflict=user_id,key&select=updated_at",
        Some("resolution=merge-duplicates,return=representation"),
        Some(&body),
    )
    .await?;
    Ok(parse_upsert_updated_at(&text))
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
    let path = format!("/rest/v1/shares?id=eq.{}", encode_uri_component(share_id),);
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
    use super::{format_kv_upsert_raw_body, parse_upsert_updated_at};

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

    #[test]
    fn parse_upsert_updated_at_handles_valid_empty_and_invalid() {
        assert_eq!(
            parse_upsert_updated_at(r#"[{"updated_at":"2026-12-27T16:00:00.123+00:00"}]"#),
            Some("2026-12-27T16:00:00.123+00:00".to_string())
        );
        assert_eq!(parse_upsert_updated_at(""), None);
        assert_eq!(parse_upsert_updated_at("[]"), None);
        assert_eq!(parse_upsert_updated_at(r#"[{"updated_at":""}]"#), None);
        assert_eq!(parse_upsert_updated_at("not json"), None);
    }
}
