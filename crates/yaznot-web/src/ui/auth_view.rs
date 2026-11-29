//! Login & Add-Account overlay (Google OAuth + Email OTP + 60s resend cooldown + TR/EN switch).

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::KeyboardEvent;

use yaznot_cloud::auth;
use yaznot_cloud::native_bridge;
use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::text::normalize_email;

use crate::dom;
use crate::state::{LANG_KEY, SharedState, describe_cloud_auth_error};

pub fn open_auth_overlay(state: &SharedState, add_mode: bool) {
    let lang = {
        let mut st = state.borrow_mut();
        st.auth_add_mode = add_mode;
        st.lang
    };
    dom::set_hidden("auth-overlay", false);
    dom::toggle_body_class("auth-locked", true);
    if let Some(app) = dom::by_id("app") {
        let _ = app.set_attribute("inert", "");
        let _ = app.set_attribute("aria-hidden", "true");
    }
    dom::set_hidden("auth-cancel", !add_mode);
    crate::ui::shell::apply_lang(lang);
    update_auth_subtitle(state);
    if let Some(inp) = dom::input_by_id("auth-email") {
        inp.set_value("");
    }
    show_email_step(state);
    set_auth_status(
        if add_mode {
            lang.pick(
                "Yeni hesap ekleniyor; diğer hesapların açık kalır.",
                "Adding a new account; your existing accounts stay signed in.",
            )
        } else {
            ""
        },
        None,
    );
    dom::focus_id("auth-email");
}

fn update_auth_subtitle(state: &SharedState) {
    let (add_mode, lang) = {
        let st = state.borrow();
        (st.auth_add_mode, st.lang)
    };
    dom::set_text(
        "auth-subtitle",
        if add_mode {
            lang.pick(
                "Mevcut oturumun açık kalacak. Eklemek istediğin hesabın e-postasını gir.",
                "Your current session stays open. Enter the email of the account you want to add.",
            )
        } else {
            lang.pick(
                "Notlarına her cihazdan erişmek için giriş yap",
                "Sign in to reach your notes from any device.",
            )
        },
    );
}

pub fn close_auth_overlay() {
    dom::set_hidden("auth-overlay", true);
    dom::toggle_body_class("auth-locked", false);
    if let Some(app) = dom::by_id("app") {
        let _ = app.remove_attribute("inert");
        let _ = app.remove_attribute("aria-hidden");
    }
    set_auth_status("", None);
}

fn show_email_step(state: &SharedState) {
    dom::set_hidden("auth-step-code", true);
    dom::set_hidden("auth-step-email", false);
    if let Some(c) = dom::input_by_id("auth-code") {
        c.set_value("");
    }
    update_send_button(state);
}

pub fn set_auth_status(msg: &str, kind: Option<&str>) {
    if let Some(el) = dom::by_id("auth-status") {
        el.set_text_content(Some(msg));
        let cls = match kind {
            Some(k) => format!("auth-status auth-status-{k}"),
            None => "auth-status".to_string(),
        };
        el.set_class_name(&cls);
    }
}

fn update_send_button(state: &SharedState) {
    let (lang, cd) = {
        let st = state.borrow();
        (st.lang, st.auth_cooldown)
    };
    if let Some(btn) = dom::by_id("auth-send").and_then(|e| e.dyn_into::<web_sys::HtmlButtonElement>().ok()) {
        if cd > 0 {
            btn.set_disabled(true);
            btn.set_text_content(Some(&format!(
                "{} ({cd} {})",
                lang.pick("Tekrar gönder", "Resend"),
                lang.pick("sn", "s")
            )));
        } else {
            btn.set_disabled(false);
            btn.set_text_content(Some(lang.pick("Giriş kodu gönder", "Send sign-in code")));
        }
    }
}

fn start_cooldown(state: &SharedState, seconds: u32) {
    {
        let mut st = state.borrow_mut();
        if let Some(prev) = st.auth_cooldown_timer.take() {
            dom::window().clear_interval_with_handle(prev);
        }
        st.auth_cooldown = seconds.min(300);
    }
    update_send_button(state);
    let st_c = state.clone();
    let tick = Closure::<dyn FnMut()>::new(move || {
        let rem = {
            let mut st = st_c.borrow_mut();
            if st.auth_cooldown > 0 {
                st.auth_cooldown -= 1;
            }
            if st.auth_cooldown == 0
                && let Some(id) = st.auth_cooldown_timer.take()
            {
                dom::window().clear_interval_with_handle(id);
            }
            st.auth_cooldown
        };
        update_send_button(&st_c);
        let _ = rem;
    });
    if let Ok(id) = dom::window().set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        1000,
    ) {
        state.borrow_mut().auth_cooldown_timer = Some(id);
    }
    tick.forget();
}

pub fn setup_auth_events(state: &SharedState) {
    let st_cancel = state.clone();
    dom::on_click_id("auth-cancel", move |_| {
        if st_cancel.borrow().auth_add_mode {
            close_auth_overlay();
        }
    });

    let st_back = state.clone();
    dom::on_click_id("auth-back", move |_| {
        show_email_step(&st_back);
        set_auth_status("", None);
        dom::focus_id("auth-email");
    });

    // TR / EN switch directly on auth card (instant reactive update without wiping form state!)
    for (id, code) in [("auth-lang-tr", "tr"), ("auth-lang-en", "en")] {
        let st_l = state.clone();
        dom::on_click_id(id, move |_| {
            let next = yaznot_core::i18n::Lang::from_code(code);
            vault::KeyValueStorage::set(&WebLocalStorage, LANG_KEY, next.code());
            st_l.borrow_mut().lang = next;
            crate::ui::shell::apply_lang(next);
            crate::ui::shell::update_sync_indicator(&st_l);
            update_auth_subtitle(&st_l);
            update_send_button(&st_l);
        });
    }

    // Google OAuth
    let st_g = state.clone();
    dom::on_click_id("auth-google", move |_| {
        let (cfg, lang, is_desktop) = {
            let st = st_g.borrow();
            (st.config.clone(), st.lang, st.is_desktop)
        };
        let Some(cfg) = cfg else { return; };
        set_auth_status(lang.pick("Google açılıyor...", "Opening Google..."), None);
        let st_done = st_g.clone();
        spawn_local(async move {
            let store = WebLocalStorage;
            let redirect_to = if is_desktop {
                cfg.oauth_redirect.clone()
            } else {
                let loc = dom::window().location();
                let origin = loc.origin().unwrap_or_default();
                let path = loc.pathname().unwrap_or_else(|_| "/".to_string());
                format!("{origin}{path}")
            };
            let challenge_opt = if !is_desktop {
                match auth::generate_pkce_pair() {
                    Ok((verifier, challenge)) => {
                        vault::KeyValueStorage::set(&store, auth::PKCE_VERIFIER_KEY, &verifier);
                        Some(challenge)
                    }
                    Err(e) => {
                        set_auth_status(&format!("{} {e}", lang.pick("Hata:", "Error:")), Some("error"));
                        return;
                    }
                }
            } else {
                None
            };
            let url = auth::build_google_oauth_url(&cfg, &redirect_to, is_desktop, challenge_opt.as_deref());
            if !is_desktop {
                set_auth_status(lang.pick("Google ile giriş yapılıyor...", "Signing in with Google..."), Some("ok"));
                let _ = dom::window().location().set_href(&url);
                return;
            }
            match native_bridge::google_sign_in(&url).await {
                Ok(res) if res.get("ok").and_then(|v| v.as_bool()) == Some(true) => {
                    let hash = res.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    let query = res.get("query").and_then(|v| v.as_str()).unwrap_or("");
                    let combined = if !hash.is_empty() { format!("#{hash}") } else { format!("?{query}") };
                    if let Some(auth::OAuthCallback::ImplicitTokens { access_token, refresh_token, expires_in, token_type }) =
                        auth::parse_oauth_callback("", &combined)
                    {
                        match auth::fetch_user(&cfg, &access_token).await {
                            Ok(user) => {
                                let now_s = yaznot_cloud::js_err::now_ms() / 1000;
                                let sess = vault::Session {
                                    access_token,
                                    refresh_token,
                                    expires_at: expires_in.map(|e| now_s + e),
                                    expires_in,
                                    token_type,
                                    user,
                                    extra: Default::default(),
                                };
                                vault::archive_session(&store, &sess, yaznot_cloud::js_err::now_ms());
                                finish_login(&st_done);
                            }
                            Err(e) => set_auth_status(&format!("{} {e}", lang.pick("Hata:", "Error:")), Some("error")),
                        }
                    } else {
                        set_auth_status(lang.pick("Oturum anahtarı alınamadı", "Could not retrieve session token"), Some("error"));
                    }
                }
                Ok(res) => {
                    let err = res.get("error").and_then(|v| v.as_str()).unwrap_or("Giriş iptal edildi");
                    set_auth_status(&format!("{} {err}", lang.pick("Hata:", "Error:")), Some("error"));
                }
                Err(e) => set_auth_status(&format!("{} {e}", lang.pick("Hata:", "Error:")), Some("error")),
            }
        });
    });

    // Send OTP
    let st_send = state.clone();
    dom::on_click_id("auth-send", move |_| {
        let (cfg, lang, cd) = {
            let st = st_send.borrow();
            (st.config.clone(), st.lang, st.auth_cooldown)
        };
        if cd > 0 { return; }
        let Some(cfg) = cfg else { return; };
        let email = dom::input_by_id("auth-email")
            .map(|i| normalize_email(&i.value()))
            .unwrap_or_default();
        if !email.contains('@') {
            set_auth_status(lang.pick("Geçerli bir e-posta gir.", "Enter a valid email."), Some("error"));
            return;
        }
        if let Some(i) = dom::input_by_id("auth-email") {
            i.set_value(&email);
        }
        set_auth_status(&format!("{email} {}", lang.pick("adresine gönderiliyor...", "sending code...")), None);
        let st_done = st_send.clone();
        spawn_local(async move {
            match auth::send_otp(&cfg, &email).await {
                Ok(()) => {
                    st_done.borrow_mut().auth_email = email.clone();
                    dom::set_hidden("auth-step-email", true);
                    dom::set_hidden("auth-step-code", false);
                    set_auth_status(
                        &format!(
                            "{email} {}",
                            lang.pick(
                                "adresine giriş kodu gönderildi. Gelmezse Gereksiz/Spam ve karantina klasörlerini kontrol et.",
                                "received a sign-in code. Check Spam/quarantine if it does not arrive."
                            )
                        ),
                        Some("ok"),
                    );
                    start_cooldown(&st_done, 60);
                    dom::focus_id("auth-code");
                }
                Err(e) => {
                    let (msg, cd_opt) = describe_cloud_auth_error(lang, &e);
                    set_auth_status(&format!("{} {msg}", lang.pick("Hata:", "Error:")), Some("error"));
                    if let Some(s) = cd_opt {
                        start_cooldown(&st_done, s + 2);
                    }
                }
            }
        });
    });

    // Verify OTP
    let st_ver = state.clone();
    dom::on_click_id("auth-verify", move |_| {
        let (cfg, lang, email) = {
            let st = st_ver.borrow();
            (st.config.clone(), st.lang, st.auth_email.clone())
        };
        let Some(cfg) = cfg else { return; };
        let code = dom::input_by_id("auth-code")
            .map(|i| i.value().trim().to_string())
            .unwrap_or_default();
        if code.is_empty() { return; }
        set_auth_status(lang.pick("Doğrulanıyor...", "Verifying..."), None);
        let st_done = st_ver.clone();
        spawn_local(async move {
            let store = WebLocalStorage;
            match auth::verify_otp(&cfg, &email, &code).await {
                Ok(sess) => {
                    vault::archive_session(&store, &sess, yaznot_cloud::js_err::now_ms());
                    finish_login(&st_done);
                }
                Err(e) => {
                    let (msg, _) = describe_cloud_auth_error(lang, &e);
                    set_auth_status(&format!("{} {msg}", lang.pick("Hata:", "Error:")), Some("error"));
                }
            }
        });
    });

    // Enter key on email & code inputs
    if let Some(em) = dom::by_id("auth-email") {
        dom::on_event(em.as_ref(), "keydown", |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>() && ke.key() == "Enter"
                && let Some(btn) = dom::html_by_id("auth-send")
            {
                btn.click();
            }
        });
    }
    if let Some(cd) = dom::by_id("auth-code") {
        dom::on_event(cd.as_ref(), "keydown", |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>() && ke.key() == "Enter"
                && let Some(btn) = dom::html_by_id("auth-verify")
            {
                btn.click();
            }
        });
    }
}

fn finish_login(state: &SharedState) {
    let (lang, add_mode) = {
        let st = state.borrow();
        (st.lang, st.auth_add_mode)
    };
    set_auth_status(
        if add_mode {
            lang.pick("Hesap eklendi, yükleniyor...", "Account added, loading...")
        } else {
            lang.pick("Giriş başarılı, yükleniyor...", "Signed in, loading...")
        },
        Some("ok"),
    );
    let _ = dom::window().location().reload();
}
