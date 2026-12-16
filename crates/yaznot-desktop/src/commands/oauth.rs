use percent_encoding::percent_decode_str;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;

use crate::results::OAuthResult;

const AUTH_TIMEOUT: Duration = Duration::from_secs(300);

fn query_param(raw: &str, key: &str) -> Option<String> {
    raw.split('&').find_map(|part| {
        let mut pieces = part.splitn(2, '=');
        if pieces.next() == Some(key) {
            pieces.next().map(|value| {
                percent_decode_str(&value.replace('+', " "))
                    .decode_utf8_lossy()
                    .into_owned()
            })
        } else {
            None
        }
    })
}

fn oauth_error(raw: &str) -> Option<String> {
    let code = query_param(raw, "error")?;
    if code.is_empty() {
        return None;
    }
    if let Some(description) = query_param(raw, "error_description").filter(|s| !s.is_empty()) {
        Some(description)
    } else {
        Some(format!("Google girişi tamamlanamadı ({code})"))
    }
}

fn configured_supabase_host(app: &AppHandle) -> Option<String> {
    let asset = app.asset_resolver().get("config.json".to_string())?;
    let val: serde_json::Value = serde_json::from_slice(&asset.bytes).ok()?;
    let url_str = val.get("supabaseUrl")?.as_str()?;
    let parsed = url_str.parse::<tauri::Url>().ok()?;
    parsed.host_str().map(str::to_ascii_lowercase)
}

fn is_allowed_oauth_url(parsed: &tauri::Url, configured_host: Option<&str>) -> bool {
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    if lower == "accounts.google.com" {
        return true;
    }
    if lower.ends_with(".supabase.co") && lower.len() > ".supabase.co".len() {
        return true;
    }
    configured_host.is_some_and(|allowed| lower == allowed.to_ascii_lowercase())
}

fn parse_oauth_redirect(target: &tauri::Url) -> Option<OAuthResult> {
    let fragment = target.fragment().unwrap_or("");
    let query = target.query().unwrap_or("");
    let has_token = query_param(fragment, "access_token").is_some_and(|v| !v.is_empty())
        || query_param(query, "access_token").is_some_and(|v| !v.is_empty());
    let has_code = query_param(query, "code").is_some_and(|v| !v.is_empty())
        || query_param(fragment, "code").is_some_and(|v| !v.is_empty());
    let error = oauth_error(fragment).or_else(|| oauth_error(query));
    let is_auth_scheme = target.scheme() == "yaznot";
    if !is_auth_scheme && !has_token && !has_code && error.is_none() {
        return None;
    }
    let ok = (has_token || has_code) && error.is_none();
    Some(OAuthResult {
        ok,
        canceled: if !ok && error.is_none() {
            Some(true)
        } else {
            None
        },
        hash: target.fragment().map(str::to_string),
        query: target.query().map(str::to_string),
        error,
    })
}

/// Google girişini uygulama içi bir pencerede yürütür; dönen https veya
/// `yaznot://auth` adresindeki token'ları veya PKCE kodunu yakalar.
#[tauri::command]
pub async fn google_sign_in(app: AppHandle, window: WebviewWindow, url: String) -> OAuthResult {
    if let Err(message) = crate::commands::require_main(&window) {
        return OAuthResult {
            ok: false,
            error: Some(message),
            ..Default::default()
        };
    }
    let Ok(parsed) = url.parse::<tauri::Url>() else {
        return OAuthResult {
            ok: false,
            error: Some("Geçersiz giriş adresi".into()),
            ..Default::default()
        };
    };
    let extra_host = configured_supabase_host(&app);
    if !is_allowed_oauth_url(&parsed, extra_host.as_deref()) {
        return OAuthResult {
            ok: false,
            error: Some("Bu giriş adresine izin verilmiyor".into()),
            ..Default::default()
        };
    }

    let label = format!(
        "auth-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let (tx, rx) = oneshot::channel::<OAuthResult>();
    let sender = Arc::new(Mutex::new(Some(tx)));

    // WebView2 bazen aynı kullanıcı verisi klasöründe ikinci bir pencere
    // açamıyor (HRESULT 0x8007139F). Giriş penceresine kendi veri klasörünü ver.
    let auth_data_dir = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("oauth-webview");
    let _ = std::fs::create_dir_all(&auth_data_dir);

    let navigator = sender.clone();
    let builder = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(parsed))
        .data_directory(auth_data_dir)
        .additional_browser_args(crate::window_state::LOW_RAM_BROWSER_ARGS)
        .title("YazNot — Giriş")
        .inner_size(520.0, 720.0)
        .resizable(false)
        .center()
        .on_navigation(move |target| {
            let Some(result) = parse_oauth_redirect(target) else {
                return true;
            };
            if let Some(tx) = navigator.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = tx.send(result);
            }
            false
        });

    let window = match builder.build() {
        Ok(window) => window,
        Err(err) => {
            eprintln!("[oauth] webview olusturulamadi: {err}");
            return OAuthResult {
                ok: false,
                error: Some(
                    "Google giriş penceresi açılamadı. Uygulamayı yeniden başlatmayı dene.".into(),
                ),
                ..Default::default()
            };
        }
    };

    let on_close = sender.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed)
            && let Some(tx) = on_close.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            let _ = tx.send(OAuthResult {
                ok: false,
                canceled: Some(true),
                ..Default::default()
            });
        }
    });

    let result = match tokio::time::timeout(AUTH_TIMEOUT, rx).await {
        Ok(Ok(value)) => value,
        Ok(Err(_)) => OAuthResult {
            ok: false,
            canceled: Some(true),
            ..Default::default()
        },
        Err(_) => OAuthResult {
            ok: false,
            canceled: Some(true),
            error: Some("Giriş zaman aşımına uğradı".into()),
            ..Default::default()
        },
    };

    let _ = window.close();
    crate::memory::schedule_post_child_trim(&app);
    result
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_oauth_url, parse_oauth_redirect};

    #[test]
    fn oauth_url_allowlist_permits_supabase_google_and_configured_host() {
        let supa = "https://abc.supabase.co/auth/v1/authorize?provider=google"
            .parse::<tauri::Url>()
            .unwrap();
        let google = "https://accounts.google.com/o/oauth2/v2/auth"
            .parse::<tauri::Url>()
            .unwrap();
        let custom = "https://auth.example.org/auth/v1/authorize"
            .parse::<tauri::Url>()
            .unwrap();
        let evil = "https://evil.example.com/phish"
            .parse::<tauri::Url>()
            .unwrap();
        let http = "http://abc.supabase.co/auth/v1/authorize"
            .parse::<tauri::Url>()
            .unwrap();

        assert!(is_allowed_oauth_url(&supa, None));
        assert!(is_allowed_oauth_url(&google, None));
        assert!(is_allowed_oauth_url(&custom, Some("auth.example.org")));
        assert!(!is_allowed_oauth_url(&evil, Some("auth.example.org")));
        assert!(!is_allowed_oauth_url(&http, None));
    }

    #[test]
    fn oauth_redirect_parses_implicit_pkce_error_and_ignores_normal_nav() {
        let normal = "https://accounts.google.com/signin?foo_access_token=1"
            .parse::<tauri::Url>()
            .unwrap();
        assert!(parse_oauth_redirect(&normal).is_none());

        let implicit = "https://yaznot.vercel.app/app/#access_token=tok123&refresh_token=ref"
            .parse::<tauri::Url>()
            .unwrap();
        let res = parse_oauth_redirect(&implicit).expect("implicit callback");
        assert!(res.ok);
        assert!(res.hash.unwrap().contains("access_token=tok123"));

        let pkce = "yaznot://auth?code=pkce_xyz".parse::<tauri::Url>().unwrap();
        let res = parse_oauth_redirect(&pkce).expect("pkce callback");
        assert!(res.ok);
        assert_eq!(res.query.as_deref(), Some("code=pkce_xyz"));

        let err_cb = "yaznot://auth?error=access_denied&error_description=User+denied"
            .parse::<tauri::Url>()
            .unwrap();
        let res = parse_oauth_redirect(&err_cb).expect("error callback");
        assert!(!res.ok);
        assert_eq!(res.error.as_deref(), Some("User denied"));
    }
}
