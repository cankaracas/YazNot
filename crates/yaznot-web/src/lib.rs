//! YazNot WASM Entry Point — Local-first boot (< 80ms), OAuth callback capture, background sync, and Service Worker registration.

#![forbid(unsafe_code)]

mod dom;
mod shortcuts;
mod state;
mod theme;
mod ui;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use yaznot_cloud::auth;
use yaznot_cloud::idb;
use yaznot_cloud::js_err::now_ms;
use yaznot_cloud::native_bridge;
use yaznot_cloud::rest;
use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::models::{
    self, BackupPayload, SectionsEnvelope, Settings, TrashEnvelope,
    migrate_legacy_records_with_lang,
};

thread_local! {
    static DEFERRED_INSTALL_PROMPT: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

use state::{
    AUTO_BACKUP_INTERVAL_MS, AUTO_BACKUP_PREFIX, ActiveView, AppState, SharedState, uid_scoped_key,
};

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&JsValue::from_str(&format!("[yaznot panic] {info}")));
    }));
    let state: SharedState = Rc::new(RefCell::new(AppState::new()));

    ui::shell::mount_shell();
    theme::inject_mobile_css();
    theme::setup_visual_viewport();
    {
        let st = state.borrow();
        ui::shell::apply_lang(st.lang);
        theme::apply_settings(&st.settings);
    }
    ui::shell::update_sync_indicator(&state);
    setup_pwa_install(&state);
    setup_network_listeners(&state);

    ui::shell::setup_shell_events(&state);
    ui::auth_view::setup_auth_events(&state);
    ui::views::setup_views_events(&state);
    ui::editor::setup_editor_events(&state);
    ui::reader::setup_reader_events(&state);
    ui::palette::setup_palette_events(&state);
    ui::modals::setup_modals_events(&state);
    ui::stt::setup_stt_events(&state);
    shortcuts::setup_shortcuts(&state);
    shortcuts::setup_back_navigation(&state);
    shortcuts::setup_memory_saver(&state);

    // Notify user & re-open login cleanly if refresh token is permanently revoked/expired
    let st_exp = state.clone();
    rest::set_auth_expired_handler(Box::new(move || {
        if !dom::body().class_list().contains("auth-locked") {
            let lang = st_exp.borrow().lang;
            ui::shell::show_toast(
                lang.pick(
                    "Oturumun süresi doldu. Lütfen tekrar giriş yap.",
                    "Your session expired. Please sign in again.",
                ),
                Some("warning"),
                None,
            );
            ui::auth_view::open_auth_overlay(&st_exp, false);
        }
    }));

    register_service_worker(&state);
    setup_lifecycle_flushes(&state);

    let st_boot = state.clone();
    spawn_local(async move {
        boot_async(st_boot).await;
    });
}

async fn boot_async(state: SharedState) {
    let store = WebLocalStorage;
    match yaznot_cloud::config::load_config().await {
        Ok(cfg) => {
            state.borrow_mut().config = Some(cfg);
        }
        Err(err) => {
            web_sys::console::warn_1(&JsValue::from_str(&format!(
                "[yaznot] config.json load failed: {err}"
            )));
        }
    }

    let supa_url = state
        .borrow()
        .config
        .as_ref()
        .map(|c| c.supabase_url.clone())
        .unwrap_or_default();

    let mut oauth_err: Option<yaznot_cloud::js_err::CloudError> = None;
    let cfg_opt = state.borrow().config.clone();
    if let Some(cfg) = cfg_opt {
        // Handle OAuth PKCE / Implicit redirect callback if present in URL
        if let Err(e) = auth::handle_oauth_callback(&cfg, &store).await {
            oauth_err = Some(e);
            if let Ok(history) = dom::window().history() {
                let clean_path = dom::window()
                    .location()
                    .pathname()
                    .unwrap_or_else(|_| "/".to_string());
                let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&clean_path));
            }
        }
    }

    let uid = vault::resolve_initial_active_uid(&store, &supa_url, now_ms());
    state.borrow_mut().active_uid = uid.clone();

    if uid.is_none() {
        ui::auth_view::open_auth_overlay(&state, false);
        if let Some(err) = oauth_err {
            let lang = state.borrow().lang;
            let (friendly, _) = state::describe_cloud_auth_error(lang, &err);
            ui::auth_view::set_auth_status(&friendly, Some("error"));
            ui::shell::show_toast(&friendly, Some("danger"), None);
        }
        return;
    }

    if let Some(err) = oauth_err {
        let lang = state.borrow().lang;
        let (friendly, _) = state::describe_cloud_auth_error(lang, &err);
        ui::shell::show_toast(&friendly, Some("danger"), None);
    }

    // One-time legacy IndexedDB key migration
    if let Some(ref u) = uid {
        let _ = idb::migrate_legacy_local_data(&store, u).await;
    }

    // 1. LOCAL-FIRST INSTANT RENDER (< 80ms, zero network wait, direct JSON string decode)
    let uid_ref = uid.as_deref();
    let settings_json = idb::raw_get_json_str(&idb::ns_key(uid_ref, "settings"))
        .await
        .ok()
        .flatten();
    let sections_json = idb::raw_get_json_str(&idb::ns_key(uid_ref, "sections"))
        .await
        .ok()
        .flatten();
    let mut trash_json = idb::raw_get_json_str(&idb::ns_key(uid_ref, "trash"))
        .await
        .ok()
        .flatten();
    if trash_json.is_none() {
        trash_json = idb::raw_get_json_str(&idb::ns_key(uid_ref, "yaznot_trash_v1"))
            .await
            .ok()
            .flatten();
    }

    {
        let mut st = state.borrow_mut();
        if let Some(sv) = settings_json {
            match serde_json::from_str::<Settings>(&sv) {
                Ok(s) => st.settings = s,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!(
                    "[yaznot] settings parse err: {e}"
                ))),
            }
        }
        if let Some(secv) = sections_json {
            match serde_json::from_str::<SectionsEnvelope>(&secv) {
                Ok(env) => st.sections = env.sections,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!(
                    "[yaznot] sections parse err: {e}"
                ))),
            }
        }
        if let Some(tv) = trash_json {
            match serde_json::from_str::<TrashEnvelope>(&tv) {
                Ok(env) => st.trash = env.items,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!(
                    "[yaznot] trash parse err: {e}"
                ))),
            }
        }
        st.prune_old_trash();
        st.normalize_all();
        if let Some(first) = st.visible_sections().first() {
            st.active_section_id = Some(first.id.clone());
            st.active_view = ActiveView::Section;
        } else {
            st.active_view = ActiveView::Empty;
        }
        theme::apply_settings(&st.settings);
    }

    ui::shell::render_sidebar(&state);
    ui::views::render_current_view(&state);
    dom::set_hidden("guide-fab", false);
    ui::modals::maybe_open_first_run_guide(&state);

    // 2. BACKGROUND CLOUD SYNC + LEGACY MIGRATION + AUTO-BACKUP
    sync_from_cloud_once(&state).await;
    maybe_auto_backup(&state).await;
    refresh_pending_shares_badge(&state).await;
    setup_background_timers(&state);
}

pub(crate) async fn sync_from_cloud_once(state: &SharedState) {
    {
        let mut st = state.borrow_mut();
        if st.sync_in_flight || st.sections_persist_in_flight {
            st.sync_pending_rerun = true;
            return;
        }
        st.sync_in_flight = true;
        st.sync_pending_rerun = false;
    }

    struct SyncInFlightGuard {
        state: SharedState,
        engine: Option<yaznot_cloud::sync::SyncEngine>,
    }
    impl Drop for SyncInFlightGuard {
        fn drop(&mut self) {
            if let Ok(mut st) = self.state.try_borrow_mut() {
                if let Some(engine) = self.engine.take() {
                    st.sync = engine;
                }
                st.sync_in_flight = false;
            }
        }
    }

    let engine = std::mem::take(&mut state.borrow_mut().sync);
    let mut guard = SyncInFlightGuard {
        state: state.clone(),
        engine: Some(engine),
    };

    loop {
        let (cfg, uid, start_gen, persist_busy) = {
            let mut st = state.borrow_mut();
            let busy = st.sections_persist_in_flight || st.sections_persist_dirty;
            if busy {
                st.sync_pending_rerun = true;
            }
            (
                st.config.clone(),
                st.active_uid.clone(),
                st.sections_gen,
                busy,
            )
        };
        if persist_busy {
            break;
        }
        let (Some(cfg), Some(uid)) = (cfg, uid) else {
            break;
        };
        if !dom::window().navigator().on_line() {
            break;
        }
        let store = WebLocalStorage;
        let Some(engine) = guard.engine.as_mut() else {
            break;
        };
        let mut dirty_merged = engine
            .sync_dirty_keys(&cfg, &store, &uid)
            .await
            .unwrap_or(false);

        let trash_res = engine
            .sync_from_cloud(&cfg, &store, &uid, "trash")
            .await
            .ok();
        let res = engine
            .sync_from_cloud(&cfg, &store, &uid, "sections")
            .await
            .ok();

        if trash_res.as_ref().is_some_and(|r| r.needs_push)
            || res.as_ref().is_some_and(|r| r.needs_push)
        {
            dirty_merged |= engine
                .sync_dirty_keys(&cfg, &store, &uid)
                .await
                .unwrap_or(false);
        }

        // Generation & dirty guard: if the user edited anything locally while sync awaits were
        // running, never overwrite `st.sections` or revert the open editor!
        let local_mutated = {
            let mut st = state.borrow_mut();
            let sections_dirty = yaznot_cloud::sync::is_dirty(&store, Some(&uid), "sections");
            let mutated = st.sections_gen != start_gen
                || st.sections_persist_in_flight
                || st.sections_persist_dirty
                || sections_dirty;
            if mutated && !st.sections_persist_in_flight && sections_dirty {
                st.sync_pending_rerun = true;
            }
            mutated
        };

        if !local_mutated {
            if let Some(res) = res
                && (res.changed || dirty_merged)
                && let Some(val) = res.value
                && let Ok(env) = serde_json::from_value::<SectionsEnvelope>(val)
            {
                let new_sig = models::sections_signature(&env.sections);
                enum UiUpdate {
                    None,
                    SidebarOnly,
                    Views,
                    Editor,
                }
                let (ui_update, need_repersist) = {
                    let mut st = state.borrow_mut();
                    if yaznot_cloud::sync::should_apply_cloud_sig(
                        &st.last_sections_sig,
                        &new_sig,
                        &st.recent_pushed_sigs,
                    ) {
                        let is_editor = st.active_view == ActiveView::Editor;
                        let renaming_title = matches!(
                            st.prompt_kind,
                            Some(state::ModalPromptKind::RenameEditorTitle)
                        );
                        let editor_busy =
                            st.editor_dirty || st.editor_save_timer.is_some() || renaming_title;
                        if is_editor {
                            let cur_sec = st
                                .editing_section_id
                                .clone()
                                .or_else(|| st.active_section_id.clone());
                            let cur_grp = st.active_group_id.clone();
                            let cur_item = st.active_item_id.clone();
                            let active_backup = cur_sec
                                .as_deref()
                                .zip(cur_item.as_deref())
                                .and_then(|(s, i)| st.find_item(s, cur_grp.as_deref(), i).cloned());
                            let incoming_item = cur_sec
                                .as_deref()
                                .zip(cur_item.as_deref())
                                .and_then(|(s, i)| {
                                    let sec = env.sections.iter().find(|sec| sec.id == s)?;
                                    match cur_grp.as_deref() {
                                        Some(gid) => sec
                                            .groups
                                            .as_ref()?
                                            .iter()
                                            .find(|g| g.id == gid)?
                                            .items
                                            .iter()
                                            .find(|it| it.id == i)
                                            .cloned(),
                                        None => sec
                                            .items
                                            .as_ref()?
                                            .iter()
                                            .find(|it| it.id == i)
                                            .cloned(),
                                    }
                                });
                            let active_changed_remotely =
                                match (active_backup.as_ref(), incoming_item.as_ref()) {
                                    (Some(local), Some(remote)) => {
                                        ui::editor::can_refresh_open_editor(
                                            st.editor_dirty || renaming_title,
                                            st.editor_save_timer.is_some(),
                                            local.updated_at,
                                            remote.updated_at,
                                        ) && (remote.title != local.title
                                            || remote.content != local.content)
                                    }
                                    _ => false,
                                };
                            let keep_local_active = editor_busy
                                || match (active_backup.as_ref(), incoming_item.as_ref()) {
                                    (Some(local), Some(remote)) => {
                                        local.updated_at >= remote.updated_at
                                    }
                                    (Some(_), None) => true,
                                    _ => false,
                                };
                            let local_differs_from_incoming =
                                match (active_backup.as_ref(), incoming_item.as_ref()) {
                                    (Some(local), Some(remote)) => {
                                        local.title != remote.title
                                            || local.content != remote.content
                                            || local.updated_at != remote.updated_at
                                    }
                                    (Some(_), None) => true,
                                    _ => false,
                                };
                            st.sections = env.sections;
                            st.normalize_all();
                            let mut repersist = false;
                            if keep_local_active
                                && let (Some(s), Some(i), Some(orig)) =
                                    (cur_sec, cur_item, active_backup)
                                && let Some(slot) = st.find_item_mut(&s, cur_grp.as_deref(), &i)
                            {
                                *slot = orig;
                                if local_differs_from_incoming {
                                    repersist = true;
                                }
                            }
                            st.last_sections_sig = models::sections_signature(&st.sections);
                            if active_changed_remotely {
                                (UiUpdate::Editor, repersist)
                            } else {
                                (UiUpdate::SidebarOnly, repersist)
                            }
                        } else {
                            st.sections = env.sections;
                            st.normalize_all();
                            st.last_sections_sig = models::sections_signature(&st.sections);
                            if st.active_section_id.is_none() || st.active_view == ActiveView::Empty
                            {
                                st.active_section_id =
                                    st.visible_sections().first().map(|s| s.id.clone());
                                if st.active_section_id.is_some() {
                                    st.active_view = ActiveView::Section;
                                }
                            }
                            (UiUpdate::Views, false)
                        }
                    } else {
                        (UiUpdate::None, false)
                    }
                };
                if need_repersist {
                    state::persist_sections_async(state);
                }
                match ui_update {
                    UiUpdate::Views => {
                        ui::shell::render_sidebar(state);
                        ui::views::render_current_view(state);
                    }
                    UiUpdate::SidebarOnly => {
                        ui::shell::render_sidebar(state);
                    }
                    UiUpdate::Editor => {
                        ui::shell::render_sidebar(state);
                        ui::editor::refresh_open_editor_from_state(state);
                        let msg = state
                            .borrow()
                            .lang
                            .pick("Buluttan güncellendi", "Updated from cloud");
                        ui::shell::show_toast(msg, Some("info"), None);
                    }
                    UiUpdate::None => {}
                }
            } else if state.borrow().sections.is_empty() {
                // Legacy courses/books migration if both local and cloud sections are empty
                let c = idb::raw_get(&idb::ns_key(Some(&uid), "courses"))
                    .await
                    .ok()
                    .flatten();
                let b = idb::raw_get(&idb::ns_key(Some(&uid), "books"))
                    .await
                    .ok()
                    .flatten();
                let lang = state.borrow().lang;
                let migrated =
                    migrate_legacy_records_with_lang(c.as_ref(), b.as_ref(), now_ms(), lang);
                if !migrated.is_empty() {
                    {
                        let mut st = state.borrow_mut();
                        st.sections = migrated;
                        st.normalize_all();
                        st.active_section_id = st.visible_sections().first().map(|s| s.id.clone());
                        st.active_view = ActiveView::Section;
                    }
                    state::persist_sections_async(state);
                    ui::shell::render_sidebar(state);
                    ui::views::render_current_view(state);
                }
            }

            if let Some(trash_res) = trash_res
                && trash_res.changed
                && let Some(val) = trash_res.value
                && let Ok(env) = serde_json::from_value::<TrashEnvelope>(val)
            {
                let mut st = state.borrow_mut();
                st.trash = env.items;
                st.prune_old_trash();
                drop(st);
                ui::shell::render_sidebar(state);
            }

            // Clear stuck "Saving..." status when editor is clean and deferred save finished syncing.
            let clear_saving_msg = {
                let st = state.borrow();
                if st.active_view == ActiveView::Editor
                    && !st.editor_dirty
                    && st.editor_save_timer.is_none()
                    && !st.sections_persist_in_flight
                    && !st.sections_persist_dirty
                    && !yaznot_cloud::sync::is_dirty(&store, Some(&uid), "sections")
                {
                    Some(st.lang.pick("Kaydedildi", "Saved"))
                } else {
                    None
                }
            };
            if let Some(msg) = clear_saving_msg
                && let Some(el) = dom::by_id("editor-save-status")
            {
                el.set_text_content(Some(msg));
                el.set_class_name("save-status");
            }
        }

        ui::shell::update_sync_indicator(state);

        let mut st = state.borrow_mut();
        if !st.sync_pending_rerun {
            break;
        }
        st.sync_pending_rerun = false;
    }
}

async fn refresh_pending_shares_badge(state: &SharedState) {
    let cfg = state.borrow().config.clone();
    let Some(cfg) = cfg else { return };
    if !dom::window().navigator().on_line() {
        return;
    }
    let store = WebLocalStorage;
    let active_uid = state.borrow().active_uid.clone();
    let email = vault::list_accounts(&store, active_uid.as_deref())
        .into_iter()
        .find(|a| a.active)
        .map(|a| a.email)
        .unwrap_or_default();
    if email.is_empty() {
        return;
    }
    if let Ok(rows) = rest::shares_list_incoming(&cfg, &store, &email).await {
        let cnt = rows.iter().filter(|r| r.status == "pending").count();
        let changed = {
            let mut st = state.borrow_mut();
            if st.pending_shares_count != cnt {
                st.pending_shares_count = cnt;
                true
            } else {
                false
            }
        };
        if changed {
            ui::shell::update_shares_badge(cnt);
        }
    }
}

async fn maybe_auto_backup(state: &SharedState) {
    let (is_desktop, uid, payload_opt) = {
        let st = state.borrow();
        if !st.is_desktop || st.sections.is_empty() {
            (st.is_desktop, st.active_uid.clone(), None)
        } else {
            (
                true,
                st.active_uid.clone(),
                Some(BackupPayload {
                    yaznot_version: "1.0.0".to_string(),
                    exported_at: yaznot_cloud::js_err::iso_now(),
                    account_uid: st.active_uid.clone(),
                    sections: st.sections.clone(),
                    settings: st.settings.clone(),
                }),
            )
        }
    };
    if !is_desktop {
        return;
    }
    let Some(payload) = payload_opt else { return };
    let store = WebLocalStorage;
    let key = uid_scoped_key(AUTO_BACKUP_PREFIX, uid.as_deref());
    let now = now_ms() as u64;
    let last = vault::KeyValueStorage::get(&store, &key)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    if now.saturating_sub(last) < AUTO_BACKUP_INTERVAL_MS {
        return;
    }
    if native_bridge::auto_backup(&payload).await.is_ok() {
        vault::KeyValueStorage::set(&store, &key, &now.to_string());
    }
}

fn setup_background_timers(state: &SharedState) {
    // 15s cloud refresh
    let st_15 = state.clone();
    let cb_15 = Closure::<dyn FnMut()>::new(move || {
        let busy = {
            let s = st_15.borrow();
            s.restore_busy
                || s.sections_persist_in_flight
                || s.editor_save_timer.is_some()
                || (s.active_view == ActiveView::Editor && s.editor_dirty)
        } || ui::modals::any_modal_open();
        if !busy {
            let s = st_15.clone();
            spawn_local(async move { sync_from_cloud_once(&s).await });
        }
    });
    let _ = dom::window().set_interval_with_callback_and_timeout_and_arguments_0(
        cb_15.as_ref().unchecked_ref(),
        15_000,
    );
    cb_15.forget();

    // 30s shares badge poll
    let st_30 = state.clone();
    let cb_30 = Closure::<dyn FnMut()>::new(move || {
        let s = st_30.clone();
        spawn_local(async move { refresh_pending_shares_badge(&s).await });
    });
    let _ = dom::window().set_interval_with_callback_and_timeout_and_arguments_0(
        cb_30.as_ref().unchecked_ref(),
        30_000,
    );
    cb_30.forget();
}

fn setup_network_listeners(state: &SharedState) {
    let was_offline = Rc::new(Cell::new(!dom::window().navigator().on_line()));
    let st_on = state.clone();
    let wo_on = was_offline.clone();
    dom::on_event(dom::window().as_ref(), "online", move |_| {
        ui::shell::update_sync_indicator(&st_on);
        let came_back = wo_on.replace(false);
        let (lang, has_uid) = {
            let st = st_on.borrow();
            (st.lang, st.active_uid.is_some())
        };
        if came_back && has_uid {
            ui::shell::show_toast(
                lang.pick("Bağlantı sağlandı, eşitleniyor…", "Back online, syncing…"),
                Some("info"),
                None,
            );
        }
        if has_uid {
            let s = st_on.clone();
            spawn_local(async move {
                sync_from_cloud_once(&s).await;
                refresh_pending_shares_badge(&s).await;
            });
        }
    });
    let st_off = state.clone();
    let wo_off = was_offline;
    dom::on_event(dom::window().as_ref(), "offline", move |_| {
        wo_off.set(true);
        ui::shell::update_sync_indicator(&st_off);
    });
}

pub(crate) fn refresh_pwa_install_ui(state: &SharedState) {
    let (is_desktop, lang) = {
        let st = state.borrow();
        (st.is_desktop, st.lang)
    };
    if is_desktop || dom::is_standalone_pwa() {
        dom::set_hidden("pwa-install-sidebar-btn", true);
        dom::set_hidden("pwa-install-card", true);
        return;
    }
    let has_prompt = DEFERRED_INSTALL_PROMPT.with(|slot| slot.borrow().is_some());
    if has_prompt {
        dom::set_hidden("pwa-install-sidebar-btn", false);
        dom::set_hidden("pwa-install-card", false);
        dom::set_text(
            "pwa-install-title",
            lang.pick("YazNot'u Uygulama Olarak Yükle", "Install YazNot as an App"),
        );
        dom::set_text(
            "pwa-install-desc",
            lang.pick(
                "Ana ekrandan tek dokunuşla aç, tam ekran ve çevrimdışı hızlı çalışsın.",
                "Open from your home screen in one tap with full-screen offline support.",
            ),
        );
        dom::set_hidden("btn-pwa-install", false);
    } else if dom::is_ios_safari() {
        dom::set_hidden("pwa-install-sidebar-btn", true);
        dom::set_hidden("pwa-install-card", false);
        dom::set_text(
            "pwa-install-title",
            lang.pick("Ana Ekrana Ekle", "Add to Home Screen"),
        );
        dom::set_text(
            "pwa-install-desc",
            lang.pick(
                "Safari'de alt çubuktaki Paylaş (↑) düğmesine dokunup “Ana Ekrana Ekle”yi seç; tam ekran uygulama gibi açılır.",
                "In Safari, tap the Share (↑) button and choose “Add to Home Screen” for a full-screen app experience.",
            ),
        );
        dom::set_hidden("btn-pwa-install", true);
    } else {
        dom::set_hidden("pwa-install-sidebar-btn", true);
        dom::set_hidden("pwa-install-card", true);
    }
}

fn trigger_pwa_install(state: &SharedState) {
    let prompt_ev = DEFERRED_INSTALL_PROMPT.with(|slot| slot.borrow_mut().take());
    let Some(ev) = prompt_ev else {
        refresh_pwa_install_ui(state);
        return;
    };
    let st_c = state.clone();
    spawn_local(async move {
        if let Ok(prompt_fn) = Reflect::get(&ev, &JsValue::from_str("prompt"))
            && let Ok(func) = prompt_fn.dyn_into::<Function>()
        {
            if let Ok(ret) = func.call0(&ev)
                && let Ok(p) = ret.dyn_into::<js_sys::Promise>()
            {
                let _ = JsFuture::from(p).await;
            }
            if let Ok(choice_val) = Reflect::get(&ev, &JsValue::from_str("userChoice"))
                && let Ok(choice_p) = choice_val.dyn_into::<js_sys::Promise>()
                && let Ok(res) = JsFuture::from(choice_p).await
            {
                let outcome = Reflect::get(&res, &JsValue::from_str("outcome"))
                    .ok()
                    .and_then(|v| v.as_string())
                    .unwrap_or_default();
                if outcome == "accepted" {
                    let lang = st_c.borrow().lang;
                    ui::shell::show_toast(
                        lang.pick("YazNot ana ekrana eklendi", "YazNot added to home screen"),
                        Some("success"),
                        None,
                    );
                }
            }
        }
        refresh_pwa_install_ui(&st_c);
    });
}

fn setup_pwa_install(state: &SharedState) {
    if state.borrow().is_desktop {
        return;
    }
    refresh_pwa_install_ui(state);

    let st_bip = state.clone();
    dom::on_event(dom::window().as_ref(), "beforeinstallprompt", move |e| {
        e.prevent_default();
        DEFERRED_INSTALL_PROMPT.with(|slot| {
            *slot.borrow_mut() = Some(e.into());
        });
        refresh_pwa_install_ui(&st_bip);
    });

    let st_inst = state.clone();
    dom::on_event(dom::window().as_ref(), "appinstalled", move |_| {
        DEFERRED_INSTALL_PROMPT.with(|slot| {
            *slot.borrow_mut() = None;
        });
        refresh_pwa_install_ui(&st_inst);
    });

    let st_btn1 = state.clone();
    dom::on_click_id("pwa-install-sidebar-btn", move |_| {
        ui::shell::close_mobile_sidebar();
        trigger_pwa_install(&st_btn1);
    });
    let st_btn2 = state.clone();
    dom::on_click_id("btn-pwa-install", move |_| {
        trigger_pwa_install(&st_btn2);
    });
}

fn setup_lifecycle_flushes(state: &SharedState) {
    // Share a single resume timestamp across `visibilitychange` and `focus` so Android app resume
    // never triggers duplicate back-to-back cloud syncs.
    let last_resume_ms = Rc::new(std::cell::Cell::new(0_u64));

    let st_v = state.clone();
    let lr_v = last_resume_ms.clone();
    dom::on_event(dom::document().as_ref(), "visibilitychange", move |_| {
        if dom::document().hidden() {
            ui::editor::flush_editor_save(&st_v);
        } else {
            let now = now_ms();
            if now.saturating_sub(lr_v.get()) < 3_000 {
                return;
            }
            let busy = {
                let s = st_v.borrow();
                s.active_uid.is_none()
                    || s.restore_busy
                    || s.sections_persist_in_flight
                    || s.editor_save_timer.is_some()
                    || (s.active_view == ActiveView::Editor && s.editor_dirty)
            } || ui::modals::any_modal_open();
            if !busy {
                lr_v.set(now);
                let s = st_v.clone();
                spawn_local(async move { sync_from_cloud_once(&s).await });
            }
        }
    });

    let st_f = state.clone();
    let lr_f = last_resume_ms;
    dom::on_event(dom::window().as_ref(), "focus", move |_| {
        let now = now_ms();
        if now.saturating_sub(lr_f.get()) < 3_000 {
            return;
        }
        let busy = {
            let s = st_f.borrow();
            s.active_uid.is_none()
                || s.restore_busy
                || s.sections_persist_in_flight
                || s.editor_save_timer.is_some()
                || (s.active_view == ActiveView::Editor && s.editor_dirty)
        } || ui::modals::any_modal_open();
        if !busy {
            lr_f.set(now);
            let s = st_f.clone();
            spawn_local(async move { sync_from_cloud_once(&s).await });
        }
    });
    let st_p = state.clone();
    dom::on_event(dom::window().as_ref(), "pagehide", move |_| {
        ui::editor::flush_editor_save(&st_p);
    });
    let st_b = state.clone();
    dom::on_event(dom::window().as_ref(), "beforeunload", move |_| {
        ui::editor::flush_editor_save(&st_b);
    });
}

fn prompt_sw_update(
    state: &SharedState,
    waiting: Option<web_sys::ServiceWorker>,
    toast_shown: &Rc<Cell<bool>>,
    user_approved_reload: &Rc<Cell<bool>>,
) {
    if toast_shown.replace(true) {
        return;
    }
    let lang = state.borrow().lang;
    let st_act = state.clone();
    let approve = user_approved_reload.clone();
    ui::shell::show_toast(
        lang.pick(
            "Yeni YazNot sürümü hazır",
            "A new version of YazNot is ready",
        ),
        Some("info"),
        Some((
            lang.pick("Güncelle", "Update"),
            Box::new(move || {
                ui::editor::flush_editor_save(&st_act);
                approve.set(true);
                if let Some(worker) = waiting {
                    let msg = Object::new();
                    let _ = Reflect::set(
                        &msg,
                        &JsValue::from_str("type"),
                        &JsValue::from_str("SKIP_WAITING"),
                    );
                    let _ = worker.post_message(&msg);
                    // Fallback reload in case controllerchange doesn't fire on older WebKit
                    let cb = Closure::once_into_js(|| {
                        let _ = dom::window().location().reload();
                    });
                    let _ = dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
                        cb.unchecked_ref(),
                        1_200,
                    );
                } else {
                    let _ = dom::window().location().reload();
                }
            }),
        )),
    );
}

fn register_service_worker(state: &SharedState) {
    if state.borrow().is_desktop {
        return;
    }
    let proto = dom::window().location().protocol().unwrap_or_default();
    if proto != "http:" && proto != "https:" {
        return;
    }
    let sw = dom::window().navigator().service_worker();
    let had_controller = sw.controller().is_some();
    let reloaded = Rc::new(Cell::new(false));
    let toast_shown = Rc::new(Cell::new(false));
    let user_approved_reload = Rc::new(Cell::new(false));

    let rel_c = reloaded.clone();
    let shown_c = toast_shown.clone();
    let approve_c = user_approved_reload.clone();
    let st_sw = state.clone();
    dom::on_event(sw.as_ref(), "controllerchange", move |_| {
        if !had_controller || rel_c.get() {
            return;
        }
        if approve_c.get() {
            rel_c.set(true);
            let _ = dom::window().location().reload();
        } else {
            // Non-disruptive update toast instead of sudden reload
            prompt_sw_update(&st_sw, None, &shown_c, &approve_c);
        }
    });

    let sw_url = yaznot_cloud::config::resolve_app_url("service-worker.js");
    let st_reg = state.clone();
    let shown_reg = toast_shown;
    let approve_reg = user_approved_reload;
    spawn_local(async move {
        if let Ok(reg_v) = JsFuture::from(sw.register(&sw_url)).await
            && let Ok(reg) = reg_v.dyn_into::<web_sys::ServiceWorkerRegistration>()
        {
            if let Some(waiting) = reg.waiting()
                && sw.controller().is_some()
            {
                prompt_sw_update(&st_reg, Some(waiting), &shown_reg, &approve_reg);
            }
            let reg_ev = reg.clone();
            let sw_ev = sw.clone();
            let st_uf = st_reg.clone();
            let shown_uf = shown_reg.clone();
            let approve_uf = approve_reg.clone();
            dom::on_event(reg.as_ref(), "updatefound", move |_| {
                if let Some(inst) = reg_ev.installing() {
                    let w_ref = inst.clone();
                    let sw_sc = sw_ev.clone();
                    let st_sc = st_uf.clone();
                    let shown_sc = shown_uf.clone();
                    let approve_sc = approve_uf.clone();
                    dom::on_event(inst.as_ref(), "statechange", move |_| {
                        let state_str = Reflect::get(&w_ref, &JsValue::from_str("state"))
                            .ok()
                            .and_then(|v| v.as_string())
                            .unwrap_or_default();
                        if state_str == "installed" && sw_sc.controller().is_some() {
                            prompt_sw_update(&st_sc, Some(w_ref.clone()), &shown_sc, &approve_sc);
                        }
                    });
                }
            });
            let _ = reg.update();
        }
    });
}
