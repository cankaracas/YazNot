//! Login & Add-Account overlay (Google OAuth + Email OTP + 60s resend cooldown + TR/EN switch).

use std::cell::{Cell, RefCell};

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlButtonElement, KeyboardEvent};

use yaznot_cloud::auth;
use yaznot_cloud::config::{self, AppConfig};
use yaznot_cloud::native_bridge;
use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::i18n::Lang;
use yaznot_core::text::normalize_email;

use crate::dom;
use crate::state::{LANG_KEY, SharedState, describe_cloud_auth_error};

thread_local! {
    static COOLDOWN_CB: RefCell<Option<Closure<dyn FnMut()>>> = const { RefCell::new(None) };
    static AUTH_BUSY: Cell<bool> = const { Cell::new(false) };
}

fn set_auth_btn_disabled(id: &str, disabled: bool) {
    if let Some(btn) = dom::by_id(id).and_then(|e| e.dyn_into::<HtmlButtonElement>().ok()) {
        btn.set_disabled(disabled);
    }
}

fn set_auth_busy(state: &SharedState, busy: bool) {
    AUTH_BUSY.with(|b| b.set(busy));
    set_auth_btn_disabled("auth-google", busy);
    set_auth_btn_disabled("auth-verify", busy);
    if busy {
        set_auth_btn_disabled("auth-send", true);
    } else {
        update_send_button(state);
    }
}

pub fn update_auth_lang_buttons(lang: Lang) {
    let is_tr = lang == Lang::Tr;
    if let Some(tr_btn) = dom::by_id("auth-lang-tr") {
        let _ = if is_tr {
            tr_btn.class_list().add_1("active")
        } else {
            tr_btn.class_list().remove_1("active")
        };
        let _ = tr_btn.set_attribute("aria-pressed", if is_tr { "true" } else { "false" });
    }
    if let Some(en_btn) = dom::by_id("auth-lang-en") {
        let _ = if !is_tr {
            en_btn.class_list().add_1("active")
        } else {
            en_btn.class_list().remove_1("active")
        };
        let _ = en_btn.set_attribute("aria-pressed", if !is_tr { "true" } else { "false" });
    }
}

async fn ensure_config(state: &SharedState, lang: Lang) -> Option<AppConfig> {
    if let Some(cfg) = state.borrow().config.clone() {
        return Some(cfg);
    }
    match config::load_config().await {
        Ok(cfg) => {
            state.borrow_mut().config = Some(cfg.clone());
            Some(cfg)
        }
        Err(err) => {
            web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&format!(
                "[yaznot] config.json load failed: {err}"
            )));
            set_auth_status(
                lang.pick(
                    "Sunucu yapılandırması yüklenemedi. İnternet bağlantını kontrol edip tekrar dene.",
                    "Could not load app configuration. Check your connection and try again.",
                ),
                Some("error"),
            );
            None
        }
    }
}

pub fn open_auth_overlay(state: &SharedState, add_mode: bool) {
    let lang = {
        let mut st = state.borrow_mut();
        st.auth_add_mode = add_mode;
        st.lang
    };
    dom::set_hidden("auth-overlay", false);
    dom::toggle_body_class("auth-locked", true);
    // Lock ONLY the inner workspace shell (#app-shell) and sidebar reveal button —
    // NEVER the outer #app mount root which also contains #auth-overlay!
    for id in ["app-shell", "sidebar-reveal"] {
        if let Some(el) = dom::by_id(id) {
            let _ = el.set_attribute("inert", "");
            let _ = el.set_attribute("aria-hidden", "true");
        }
    }
    dom::set_hidden("auth-cancel", !add_mode);
    crate::ui::shell::apply_lang(lang);
    update_auth_lang_buttons(lang);
    update_auth_subtitle(state);
    set_auth_busy(state, false);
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
    for id in ["app-shell", "sidebar-reveal"] {
        if let Some(el) = dom::by_id(id) {
            let _ = el.remove_attribute("inert");
            let _ = el.remove_attribute("aria-hidden");
        }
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
    let busy = AUTH_BUSY.with(|b| b.get());
    if let Some(btn) = dom::by_id("auth-send").and_then(|e| e.dyn_into::<HtmlButtonElement>().ok())
    {
        if cd > 0 {
            btn.set_disabled(true);
            btn.set_text_content(Some(&format!(
                "{} ({cd} {})",
                lang.pick("Tekrar gönder", "Resend"),
                lang.pick("sn", "s")
            )));
        } else {
            btn.set_disabled(busy);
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

    let timer_id = COOLDOWN_CB.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            let st_c = state.clone();
            let tick = Closure::<dyn FnMut()>::new(move || {
                {
                    let mut st = st_c.borrow_mut();
                    if st.auth_cooldown > 0 {
                        st.auth_cooldown -= 1;
                    }
                    if st.auth_cooldown == 0
                        && let Some(id) = st.auth_cooldown_timer.take()
                    {
                        dom::window().clear_interval_with_handle(id);
                    }
                }
                update_send_button(&st_c);
            });
            *guard = Some(tick);
        }
        guard.as_ref().and_then(|cb| {
            dom::window()
                .set_interval_with_callback_and_timeout_and_arguments_0(
                    cb.as_ref().unchecked_ref(),
                    1000,
                )
                .ok()
        })
    });
    if let Some(id) = timer_id {
        state.borrow_mut().auth_cooldown_timer = Some(id);
    }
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
            let next = Lang::from_code(code);
            vault::KeyValueStorage::set(&WebLocalStorage, LANG_KEY, next.code());
            st_l.borrow_mut().lang = next;
            crate::ui::shell::apply_lang(next);
            update_auth_lang_buttons(next);
            crate::ui::shell::update_sync_indicator(&st_l);
            crate::refresh_pwa_install_ui(&st_l);
            update_auth_subtitle(&st_l);
            update_send_button(&st_l);
        });
    }

    // Google OAuth
    let st_g = state.clone();
    dom::on_click_id("auth-google", move |_| {
        if AUTH_BUSY.with(|b| b.get()) {
            return;
        }
        let (lang, is_desktop) = {
            let st = st_g.borrow();
            (st.lang, st.is_desktop)
        };
        set_auth_busy(&st_g, true);
        set_auth_status(lang.pick("Google açılıyor...", "Opening Google..."), None);
        let st_done = st_g.clone();
        spawn_local(async move {
            let Some(cfg) = ensure_config(&st_done, lang).await else {
                set_auth_busy(&st_done, false);
                return;
            };
            let store = WebLocalStorage;
            let redirect_to = if is_desktop {
                cfg.oauth_redirect.clone()
            } else {
                config::resolve_app_url("")
            };
            let challenge_opt = if !is_desktop {
                match auth::generate_pkce_pair() {
                    Ok((verifier, challenge)) => {
                        vault::KeyValueStorage::set(&store, auth::PKCE_VERIFIER_KEY, &verifier);
                        Some(challenge)
                    }
                    Err(e) => {
                        set_auth_status(
                            &format!("{} {e}", lang.pick("Hata:", "Error:")),
                            Some("error"),
                        );
                        set_auth_busy(&st_done, false);
                        return;
                    }
                }
            } else {
                None
            };
            let url = auth::build_google_oauth_url(
                &cfg,
                &redirect_to,
                is_desktop,
                challenge_opt.as_deref(),
            );
            if !is_desktop {
                set_auth_status(
                    lang.pick("Google ile giriş yapılıyor...", "Signing in with Google..."),
                    Some("ok"),
                );
                let _ = dom::window().location().set_href(&url);
                return;
            }
            match native_bridge::google_sign_in(&url).await {
                Ok(res) if res.get("ok").and_then(|v| v.as_bool()) == Some(true) => {
                    let hash = res.get("hash").and_then(|v| v.as_str()).unwrap_or("");
                    let query = res.get("query").and_then(|v| v.as_str()).unwrap_or("");
                    match auth::parse_oauth_callback(query, hash) {
                        Some(auth::OAuthCallback::ImplicitTokens {
                            access_token,
                            refresh_token,
                            expires_in,
                            token_type,
                        }) => match auth::fetch_user(&cfg, &access_token).await {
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
                                vault::archive_session(
                                    &store,
                                    &sess,
                                    yaznot_cloud::js_err::now_ms(),
                                );
                                finish_login(&st_done);
                                return;
                            }
                            Err(e) => {
                                set_auth_status(
                                    &format!("{} {e}", lang.pick("Hata:", "Error:")),
                                    Some("error"),
                                );
                            }
                        },
                        Some(auth::OAuthCallback::Error { error, description }) => {
                            let detail = description.unwrap_or(error);
                            set_auth_status(
                                &format!("{} {detail}", lang.pick("Hata:", "Error:")),
                                Some("error"),
                            );
                        }
                        _ => {
                            set_auth_status(
                                lang.pick(
                                    "Oturum anahtarı alınamadı",
                                    "Could not retrieve session token",
                                ),
                                Some("error"),
                            );
                        }
                    }
                }
                Ok(res) => {
                    let err = res
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or_else(|| lang.pick("Giriş iptal edildi", "Sign-in cancelled"));
                    set_auth_status(
                        &format!("{} {err}", lang.pick("Hata:", "Error:")),
                        Some("error"),
                    );
                }
                Err(e) => set_auth_status(
                    &format!("{} {e}", lang.pick("Hata:", "Error:")),
                    Some("error"),
                ),
            }
            set_auth_busy(&st_done, false);
        });
    });

    // Send OTP
    let st_send = state.clone();
    dom::on_click_id("auth-send", move |_| {
        if AUTH_BUSY.with(|b| b.get()) {
            return;
        }
        let (lang, cd) = {
            let st = st_send.borrow();
            (st.lang, st.auth_cooldown)
        };
        if cd > 0 {
            return;
        }
        let email = dom::input_by_id("auth-email")
            .map(|i| normalize_email(&i.value()))
            .unwrap_or_default();
        if !email.contains('@') {
            set_auth_status(
                lang.pick("Geçerli bir e-posta gir.", "Enter a valid email."),
                Some("error"),
            );
            return;
        }
        if let Some(i) = dom::input_by_id("auth-email") {
            i.set_value(&email);
        }
        set_auth_busy(&st_send, true);
        let sending_msg = match lang {
            Lang::Tr => format!("{email} adresine giriş kodu gönderiliyor…"),
            Lang::En => format!("Sending sign-in code to {email}…"),
        };
        set_auth_status(&sending_msg, None);
        let st_done = st_send.clone();
        spawn_local(async move {
            let Some(cfg) = ensure_config(&st_done, lang).await else {
                set_auth_busy(&st_done, false);
                return;
            };
            match auth::send_otp(&cfg, &email).await {
                Ok(()) => {
                    st_done.borrow_mut().auth_email = email.clone();
                    dom::set_hidden("auth-step-email", true);
                    dom::set_hidden("auth-step-code", false);
                    let sent_msg = match lang {
                        Lang::Tr => format!(
                            "{email} adresine giriş kodu gönderildi. Gelmezse Gereksiz/Spam ve karantina klasörlerini kontrol et."
                        ),
                        Lang::En => format!(
                            "Sign-in code sent to {email}. Check Spam or quarantine if it does not arrive."
                        ),
                    };
                    set_auth_status(&sent_msg, Some("ok"));
                    start_cooldown(&st_done, 60);
                    dom::focus_id("auth-code");
                }
                Err(e) => {
                    let (msg, cd_opt) = describe_cloud_auth_error(lang, &e);
                    set_auth_status(
                        &format!("{} {msg}", lang.pick("Hata:", "Error:")),
                        Some("error"),
                    );
                    if let Some(s) = cd_opt {
                        start_cooldown(&st_done, s + 2);
                    }
                }
            }
            set_auth_busy(&st_done, false);
        });
    });

    // Verify OTP
    let st_ver = state.clone();
    dom::on_click_id("auth-verify", move |_| {
        if AUTH_BUSY.with(|b| b.get()) {
            return;
        }
        let (lang, email) = {
            let st = st_ver.borrow();
            (st.lang, st.auth_email.clone())
        };
        let code = dom::input_by_id("auth-code")
            .map(|i| i.value().trim().to_string())
            .unwrap_or_default();
        if code.is_empty() {
            set_auth_status(
                lang.pick("Giriş kodunu gir.", "Enter the sign-in code."),
                Some("error"),
            );
            return;
        }
        set_auth_busy(&st_ver, true);
        set_auth_status(lang.pick("Doğrulanıyor...", "Verifying..."), None);
        let st_done = st_ver.clone();
        spawn_local(async move {
            let Some(cfg) = ensure_config(&st_done, lang).await else {
                set_auth_busy(&st_done, false);
                return;
            };
            let store = WebLocalStorage;
            match auth::verify_otp(&cfg, &email, &code).await {
                Ok(sess) => {
                    vault::archive_session(&store, &sess, yaznot_cloud::js_err::now_ms());
                    finish_login(&st_done);
                    return;
                }
                Err(e) => {
                    let (msg, _) = describe_cloud_auth_error(lang, &e);
                    set_auth_status(
                        &format!("{} {msg}", lang.pick("Hata:", "Error:")),
                        Some("error"),
                    );
                }
            }
            set_auth_busy(&st_done, false);
        });
    });

    // Enter key on email & code inputs
    if let Some(em) = dom::by_id("auth-email") {
        dom::on_event(em.as_ref(), "keydown", |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
                && let Some(btn) = dom::html_by_id("auth-send")
            {
                btn.click();
            }
        });
    }
    if let Some(cd) = dom::by_id("auth-code") {
        dom::on_event(cd.as_ref(), "keydown", |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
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
