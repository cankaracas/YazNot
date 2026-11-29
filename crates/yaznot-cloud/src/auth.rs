//! Pure-Rust Supabase GoTrue REST client, PKCE S256, and OAuth URL/callback handling.

use std::collections::HashMap;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Headers, Request, RequestInit, RequestMode, Response};

use crate::config::AppConfig;
use crate::js_err::{now_ms, CloudError};
use crate::vault::{archive_session, KeyValueStorage, Session, SessionUser};

pub const PKCE_VERIFIER_KEY: &str = "yaznot_pkce_verifier";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthCallback {
    PkceCode {
        code: String,
    },
    ImplicitTokens {
        access_token: String,
        refresh_token: String,
        expires_in: Option<u64>,
        token_type: Option<String>,
    },
    Error {
        error: String,
        description: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct GoTrueErrorBody {
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

/// Generate a cryptographic PKCE `(code_verifier, code_challenge)` pair (S256).
pub fn generate_pkce_pair() -> Result<(String, String), CloudError> {
    let mut entropy = [0u8; 32];
    getrandom::fill(&mut entropy)
        .map_err(|e| CloudError::new(format!("getrandom failed: {e}")))?;
    let verifier = URL_SAFE_NO_PAD.encode(entropy);
    let challenge = compute_pkce_challenge(&verifier);
    Ok((verifier, challenge))
}

/// Compute the S256 PKCE `code_challenge` from a `code_verifier`.
pub fn compute_pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

/// Percent-encode a query parameter value (RFC 3986 unreserved characters preserved).
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push('%');
                out.push(hex_upper(byte >> 4));
                out.push(hex_upper(byte & 0x0F));
            }
        }
    }
    out
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

/// Percent-decode a `application/x-www-form-urlencoded` or query component.
pub fn decode_uri_component(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parse `a=b&c=d` (with optional leading `?` or `#`) into a key-value map.
pub fn parse_query_params(raw: &str) -> HashMap<String, String> {
    let trimmed = raw.trim().trim_start_matches('?').trim_start_matches('#');
    let mut map = HashMap::new();
    if trimmed.is_empty() {
        return map;
    }
    for pair in trimmed.split('&') {
        if pair.is_empty() {
            continue;
        }
        let mut parts = pair.splitn(2, '=');
        let k = decode_uri_component(parts.next().unwrap_or(""));
        let v = decode_uri_component(parts.next().unwrap_or(""));
        if !k.is_empty() {
            map.insert(k, v);
        }
    }
    map
}

/// Build the Supabase GoTrue Google OAuth URL.
/// - On web (`is_desktop == false`): uses PKCE S256 (`code_challenge` + `code_challenge_method=s256`).
/// - On desktop (`is_desktop == true`): uses implicit flow with `prompt=select_account`.
pub fn build_google_oauth_url(
    cfg: &AppConfig,
    redirect_to: &str,
    is_desktop: bool,
    code_challenge: Option<&str>,
) -> String {
    let base = cfg.supabase_url.trim_end_matches('/');
    let mut url = format!(
        "{base}/auth/v1/authorize?provider=google&redirect_to={}&prompt=select_account",
        encode_uri_component(redirect_to),
    );
    if !is_desktop
        && let Some(challenge) = code_challenge {
            url.push_str("&code_challenge=");
            url.push_str(&encode_uri_component(challenge));
            url.push_str("&code_challenge_method=s256");
        }
    url
}

/// Parse `?code=...` or `#access_token=...` from `location.search` and `location.hash`.
pub fn parse_oauth_callback(query: &str, hash: &str) -> Option<OAuthCallback> {
    let h = parse_query_params(hash);
    if let Some(err) = h.get("error").filter(|s| !s.is_empty()) {
        return Some(OAuthCallback::Error {
            error: err.clone(),
            description: h.get("error_description").cloned(),
        });
    }
    if let Some(access_token) = h.get("access_token").filter(|s| !s.is_empty()) {
        return Some(OAuthCallback::ImplicitTokens {
            access_token: access_token.clone(),
            refresh_token: h.get("refresh_token").cloned().unwrap_or_default(),
            expires_in: h.get("expires_in").and_then(|v| v.parse::<u64>().ok()),
            token_type: h.get("token_type").cloned(),
        });
    }

    let q = parse_query_params(query);
    if let Some(err) = q.get("error").filter(|s| !s.is_empty()) {
        return Some(OAuthCallback::Error {
            error: err.clone(),
            description: q.get("error_description").cloned(),
        });
    }
    if let Some(code) = q.get("code").filter(|s| !s.is_empty()) {
        return Some(OAuthCallback::PkceCode { code: code.clone() });
    }
    None
}

async fn gotrue_request(
    cfg: &AppConfig,
    method: &str,
    path: &str,
    bearer_token: Option<&str>,
    body: Option<&str>,
) -> Result<(u16, String), CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let url = format!("{}{}", cfg.supabase_url.trim_end_matches('/'), path);

    let init = RequestInit::new();
    init.set_method(method);
    init.set_mode(RequestMode::Cors);

    let headers = Headers::new()?;
    headers.set("apikey", &cfg.supabase_key)?;
    if let Some(token) = bearer_token {
        headers.set("Authorization", &format!("Bearer {token}"))?;
    }
    if let Some(json_body) = body {
        headers.set("Content-Type", "application/json")?;
        init.set_body(&wasm_bindgen::JsValue::from_str(json_body));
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

    if !(200..300).contains(&status) {
        let msg = serde_json::from_str::<GoTrueErrorBody>(&text)
            .ok()
            .and_then(|e| e.error_description.or(e.msg).or(e.message).or(e.error))
            .unwrap_or_else(|| {
                if text.is_empty() {
                    resp.status_text()
                } else {
                    text.clone()
                }
            });
        return Err(CloudError::http(status, msg));
    }

    Ok((status, text))
}

#[derive(Serialize)]
struct SendOtpBody<'a> {
    email: &'a str,
    create_user: bool,
}

#[derive(Serialize)]
struct VerifyOtpBody<'a> {
    email: &'a str,
    token: &'a str,
    #[serde(rename = "type")]
    otp_type: &'a str,
}

#[derive(Serialize)]
struct RefreshBody<'a> {
    refresh_token: &'a str,
}

#[derive(Serialize)]
struct PkceBody<'a> {
    auth_code: &'a str,
    code_verifier: &'a str,
}

/// POST `/auth/v1/otp`
pub async fn send_otp(cfg: &AppConfig, email: &str) -> Result<(), CloudError> {
    let body = serde_json::to_string(&SendOtpBody {
        email,
        create_user: true,
    })?;
    gotrue_request(cfg, "POST", "/auth/v1/otp", None, Some(&body)).await?;
    Ok(())
}

/// POST `/auth/v1/verify`
pub async fn verify_otp(cfg: &AppConfig, email: &str, token: &str) -> Result<Session, CloudError> {
    let body = serde_json::to_string(&VerifyOtpBody {
        email,
        token,
        otp_type: "email",
    })?;
    let (_, text) = gotrue_request(cfg, "POST", "/auth/v1/verify", None, Some(&body)).await?;
    let session: Session = serde_json::from_str(&text)?;
    Ok(session)
}

/// POST `/auth/v1/token?grant_type=refresh_token`
pub async fn refresh_session(
    cfg: &AppConfig,
    refresh_token: &str,
) -> Result<Session, CloudError> {
    let body = serde_json::to_string(&RefreshBody { refresh_token })?;
    let (_, text) = gotrue_request(
        cfg,
        "POST",
        "/auth/v1/token?grant_type=refresh_token",
        None,
        Some(&body),
    )
    .await?;
    let session: Session = serde_json::from_str(&text)?;
    Ok(session)
}

/// POST `/auth/v1/token?grant_type=pkce`
pub async fn exchange_pkce(
    cfg: &AppConfig,
    auth_code: &str,
    code_verifier: &str,
) -> Result<Session, CloudError> {
    let body = serde_json::to_string(&PkceBody {
        auth_code,
        code_verifier,
    })?;
    let (_, text) = gotrue_request(
        cfg,
        "POST",
        "/auth/v1/token?grant_type=pkce",
        None,
        Some(&body),
    )
    .await?;
    let session: Session = serde_json::from_str(&text)?;
    Ok(session)
}

/// GET `/auth/v1/user`
pub async fn fetch_user(cfg: &AppConfig, access_token: &str) -> Result<SessionUser, CloudError> {
    let (_, text) = gotrue_request(cfg, "GET", "/auth/v1/user", Some(access_token), None).await?;
    let user: SessionUser = serde_json::from_str(&text)?;
    Ok(user)
}

/// POST `/auth/v1/logout?scope=local`
pub async fn sign_out_remote(cfg: &AppConfig, access_token: &str) -> Result<(), CloudError> {
    gotrue_request(
        cfg,
        "POST",
        "/auth/v1/logout?scope=local",
        Some(access_token),
        None,
    )
    .await?;
    Ok(())
}

fn clean_oauth_location(window: &web_sys::Window, location: &web_sys::Location) {
    if let Ok(history) = window.history() {
        let clean_path = location.pathname().unwrap_or_else(|_| "/".to_string());
        let _ = history.replace_state_with_url(
            &wasm_bindgen::JsValue::NULL,
            "",
            Some(&clean_path),
        );
    }
}

fn oauth_error_message(error: &str, description: Option<&str>) -> CloudError {
    let msg = match description.map(str::trim).filter(|d| !d.is_empty()) {
        Some(desc) if !error.is_empty() && desc != error => format!("{error}: {desc}"),
        Some(desc) => desc.to_string(),
        None => error.to_string(),
    };
    CloudError::new(msg)
}

fn take_pkce_verifier(store: &dyn KeyValueStorage) -> Result<String, CloudError> {
    let verifier = store.get(PKCE_VERIFIER_KEY).unwrap_or_default();
    store.remove(PKCE_VERIFIER_KEY);
    if verifier.is_empty() {
        return Err(CloudError::new("PKCE code_verifier missing"));
    }
    Ok(verifier)
}

/// Check `window.location` for `?code=` or `#access_token=`, complete login, and archive session.
pub async fn handle_oauth_callback(
    cfg: &AppConfig,
    store: &dyn KeyValueStorage,
) -> Result<Option<Session>, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let location = window.location();
    let search = location.search().unwrap_or_default();
    let hash = location.hash().unwrap_or_default();

    let Some(parsed) = parse_oauth_callback(&search, &hash) else {
        return Ok(None);
    };

    // Strip ?code= / ?error= / #access_token= / #error= immediately so errors
    // or failed exchanges never leave stale OAuth params in the address bar.
    clean_oauth_location(&window, &location);

    let session = match parsed {
        OAuthCallback::Error { error, description } => {
            return Err(oauth_error_message(&error, description.as_deref()));
        }
        OAuthCallback::PkceCode { code } => {
            let verifier = take_pkce_verifier(store)?;
            exchange_pkce(cfg, &code, &verifier).await?
        }
        OAuthCallback::ImplicitTokens {
            access_token,
            refresh_token,
            expires_in,
            token_type,
        } => {
            let user = fetch_user(cfg, &access_token).await?;
            let now_s = now_ms() / 1000;
            Session {
                access_token,
                refresh_token,
                expires_at: expires_in.map(|e| now_s + e),
                expires_in,
                token_type,
                user,
                extra: HashMap::new(),
            }
        }
    };

    archive_session(store, &session, now_ms());

    Ok(Some(session))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> AppConfig {
        AppConfig {
            supabase_url: "https://example.supabase.co".to_string(),
            supabase_key: "anon_key".to_string(),
            oauth_redirect: "https://yaznot.vercel.app/app/".to_string(),
        }
    }

    #[test]
    fn test_pkce_s256_challenge_rfc7636() {
        // RFC 7636 Appendix B test vector:
        // verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
        // challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(compute_pkce_challenge(verifier), expected);

        let (v, c) = generate_pkce_pair().unwrap();
        assert_eq!(v.len(), 43);
        assert!(!v.contains('='));
        assert_eq!(c, compute_pkce_challenge(&v));
    }

    #[test]
    fn test_build_google_oauth_url_web_and_desktop() {
        let cfg = test_cfg();
        let web_url = build_google_oauth_url(
            &cfg,
            "https://yaznot.vercel.app/app/",
            false,
            Some("abc_challenge"),
        );
        assert!(web_url.starts_with("https://example.supabase.co/auth/v1/authorize?"));
        assert!(web_url.contains("provider=google"));
        assert!(web_url.contains("prompt=select_account"));
        assert!(web_url.contains("code_challenge=abc_challenge"));
        assert!(web_url.contains("code_challenge_method=s256"));
        assert!(web_url.contains("redirect_to=https%3A%2F%2Fyaznot.vercel.app%2Fapp%2F"));

        let desktop_url = build_google_oauth_url(
            &cfg,
            "https://yaznot.vercel.app/app/",
            true,
            Some("ignored_on_desktop"),
        );
        assert!(desktop_url.contains("prompt=select_account"));
        assert!(!desktop_url.contains("code_challenge"));
        assert!(!desktop_url.contains("code_challenge_method"));
    }

    #[test]
    fn test_parse_oauth_callback_variants() {
        assert_eq!(parse_oauth_callback("", ""), None);
        assert_eq!(parse_oauth_callback("?foo=bar", "#section"), None);

        assert_eq!(
            parse_oauth_callback("?code=pkce_123&state=xyz", ""),
            Some(OAuthCallback::PkceCode {
                code: "pkce_123".to_string()
            })
        );

        assert_eq!(
            parse_oauth_callback(
                "",
                "#access_token=at_1&refresh_token=rt_1&expires_in=3600&token_type=bearer"
            ),
            Some(OAuthCallback::ImplicitTokens {
                access_token: "at_1".to_string(),
                refresh_token: "rt_1".to_string(),
                expires_in: Some(3600),
                token_type: Some("bearer".to_string()),
            })
        );

        assert_eq!(
            parse_oauth_callback("", "#error=access_denied&error_description=User+cancelled"),
            Some(OAuthCallback::Error {
                error: "access_denied".to_string(),
                description: Some("User cancelled".to_string()),
            })
        );

        assert_eq!(
            parse_oauth_callback("?error=server_error&error_description=Temporarily+unavailable", ""),
            Some(OAuthCallback::Error {
                error: "server_error".to_string(),
                description: Some("Temporarily unavailable".to_string()),
            })
        );
    }

    #[test]
    fn test_oauth_error_message_formatting() {
        let err = oauth_error_message("access_denied", Some("User cancelled"));
        assert_eq!(err.message, "access_denied: User cancelled");

        let err_empty_desc = oauth_error_message("access_denied", Some("   "));
        assert_eq!(err_empty_desc.message, "access_denied");

        let err_same = oauth_error_message("access_denied", Some("access_denied"));
        assert_eq!(err_same.message, "access_denied");

        let err_none = oauth_error_message("server_error", None);
        assert_eq!(err_none.message, "server_error");
    }

    #[test]
    fn test_take_pkce_verifier_missing_and_present() {
        let store = crate::vault::MemoryStorage::new();

        let missing = take_pkce_verifier(&store).unwrap_err();
        assert_eq!(missing.message, "PKCE code_verifier missing");

        store.set(PKCE_VERIFIER_KEY, "");
        let empty = take_pkce_verifier(&store).unwrap_err();
        assert_eq!(empty.message, "PKCE code_verifier missing");
        assert_eq!(store.get(PKCE_VERIFIER_KEY), None);

        store.set(PKCE_VERIFIER_KEY, "verifier_abc");
        let ok = take_pkce_verifier(&store).unwrap();
        assert_eq!(ok, "verifier_abc");
        assert_eq!(store.get(PKCE_VERIFIER_KEY), None);
    }
}
