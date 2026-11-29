//! YazNot WASM Entry Point — Local-first boot (< 80ms), OAuth callback capture, background sync, and Service Worker registration.

#![forbid(unsafe_code)]

mod dom;
mod shortcuts;
mod state;
mod theme;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;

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
    self, BackupPayload, SectionsEnvelope, Settings, TrashEnvelope, migrate_legacy_records,
};

use state::{AUTO_BACKUP_INTERVAL_MS, AUTO_BACKUP_PREFIX, ActiveView, AppState, SharedState, uid_scoped_key};

#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&JsValue::from_str(&format!("[yaznot panic] {info}")));
    }));
    let state: SharedState = Rc::new(RefCell::new(AppState::new()));

    ui::shell::mount_shell();
    theme::inject_mobile_css();
    {
        let st = state.borrow();
        ui::shell::apply_lang(st.lang);
        theme::apply_settings(&st.settings);
    }

    ui::shell::setup_shell_events(&state);
    ui::auth_view::setup_auth_events(&state);
    ui::views::setup_views_events(&state);
    ui::editor::setup_editor_events(&state);
    ui::reader::setup_reader_events(&state);
    ui::palette::setup_palette_events(&state);
    ui::modals::setup_modals_events(&state);
    ui::stt::setup_stt_events(&state);
    shortcuts::setup_shortcuts(&state);
    shortcuts::setup_memory_saver(&state);

    register_service_worker(&state);
    setup_lifecycle_flushes(&state);

    let st_boot = state.clone();
    spawn_local(async move {
        boot_async(st_boot).await;
    });
}

async fn boot_async(state: SharedState) {
    let store = WebLocalStorage;
    if let Ok(cfg) = yaznot_cloud::config::load_config().await {
        state.borrow_mut().config = Some(cfg);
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

    // 1. LOCAL-FIRST INSTANT RENDER (< 80ms, zero network wait)
    let uid_ref = uid.as_deref();
    let settings_val = idb::raw_get(&idb::ns_key(uid_ref, "settings")).await.ok().flatten();
    let sections_val = idb::raw_get(&idb::ns_key(uid_ref, "sections")).await.ok().flatten();
    let mut trash_val = idb::raw_get(&idb::ns_key(uid_ref, "trash")).await.ok().flatten();
    if trash_val.is_none() {
        trash_val = idb::raw_get(&idb::ns_key(uid_ref, "yaznot_trash_v1")).await.ok().flatten();
    }

    {
        let mut st = state.borrow_mut();
        if let Some(sv) = settings_val {
            match serde_json::from_value::<Settings>(sv) {
                Ok(s) => st.settings = s,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!("[yaznot] settings parse err: {e}"))),
            }
        }
        if let Some(secv) = sections_val {
            match serde_json::from_value::<SectionsEnvelope>(secv) {
                Ok(env) => st.sections = env.sections,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!("[yaznot] sections parse err: {e}"))),
            }
        }
        if let Some(tv) = trash_val {
            match serde_json::from_value::<TrashEnvelope>(tv) {
                Ok(env) => st.trash = env.items,
                Err(e) => web_sys::console::error_1(&JsValue::from_str(&format!("[yaznot] trash parse err: {e}"))),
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

async fn sync_from_cloud_once(state: &SharedState) {
    {
        let mut st = state.borrow_mut();
        if st.sync_in_flight {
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
            let mut st = self.state.borrow_mut();
            if let Some(engine) = self.engine.take() {
                st.sync = engine;
            }
            st.sync_in_flight = false;
        }
    }

    let engine = std::mem::take(&mut state.borrow_mut().sync);
    let mut guard = SyncInFlightGuard {
        state: state.clone(),
        engine: Some(engine),
    };

    loop {
        let (cfg, uid) = {
            let st = state.borrow();
            (st.config.clone(), st.active_uid.clone())
        };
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
        let dirty_merged = engine.sync_dirty_keys(&cfg, &store, &uid).await.unwrap_or(false);

        let trash_res = engine.sync_from_cloud(&cfg, &store, &uid, "trash").await.ok();
        let res = engine.sync_from_cloud(&cfg, &store, &uid, "sections").await.ok();

        if let Some(res) = res
            && (res.changed || dirty_merged)
            && let Some(val) = res.value
            && let Ok(env) = serde_json::from_value::<SectionsEnvelope>(val)
        {
            let new_sig = models::sections_signature(&env.sections);
            enum UiUpdate {
                None,
                Views,
                Editor,
            }
            let ui_update = {
                let mut st = state.borrow_mut();
                if new_sig != st.last_sections_sig {
                    let is_editor = st.active_view == ActiveView::Editor;
                    if is_editor && st.editor_dirty {
                        // Preserve currently edited item while updating other notes
                        let cur_sec = st.editing_section_id.clone();
                        let cur_grp = st.active_group_id.clone();
                        let cur_item = st.active_item_id.clone();
                        let active_backup = cur_sec.as_deref().zip(cur_item.as_deref()).and_then(|(s, i)| {
                            st.find_item(s, cur_grp.as_deref(), i).cloned()
                        });
                        st.sections = env.sections;
                        st.normalize_all();
                        if let (Some(s), Some(i), Some(orig)) = (cur_sec, cur_item, active_backup)
                            && let Some(slot) = st.find_item_mut(&s, cur_grp.as_deref(), &i)
                        {
                            *slot = orig;
                        }
                        st.last_sections_sig = models::sections_signature(&st.sections);
                        UiUpdate::None
                    } else {
                        st.sections = env.sections;
                        st.normalize_all();
                        st.last_sections_sig = models::sections_signature(&st.sections);
                        if is_editor {
                            UiUpdate::Editor
                        } else {
                            if st.active_section_id.is_none() || st.active_view == ActiveView::Empty {
                                st.active_section_id =
                                    st.visible_sections().first().map(|s| s.id.clone());
                                if st.active_section_id.is_some() {
                                    st.active_view = ActiveView::Section;
                                }
                            }
                            UiUpdate::Views
                        }
                    }
                } else {
                    UiUpdate::None
                }
            };
            match ui_update {
                UiUpdate::Views => {
                    ui::shell::render_sidebar(state);
                    ui::views::render_current_view(state);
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
            let c = idb::raw_get(&idb::ns_key(Some(&uid), "courses")).await.ok().flatten();
            let b = idb::raw_get(&idb::ns_key(Some(&uid), "books")).await.ok().flatten();
            let migrated = migrate_legacy_records(c.as_ref(), b.as_ref(), now_ms() as u64);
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
                || s.editor_save_timer.is_some()
                || (s.active_view == ActiveView::Editor && s.editor_dirty)
        };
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

    // Online event
    let st_on = state.clone();
    dom::on_event(dom::window().as_ref(), "online", move |_| {
        ui::shell::update_sync_indicator(&st_on);
        let s = st_on.clone();
        spawn_local(async move { sync_from_cloud_once(&s).await });
    });
    let st_off = state.clone();
    dom::on_event(dom::window().as_ref(), "offline", move |_| {
        ui::shell::update_sync_indicator(&st_off);
    });
}

fn setup_lifecycle_flushes(state: &SharedState) {
    let st_v = state.clone();
    dom::on_event(dom::document().as_ref(), "visibilitychange", move |_| {
        if dom::document().hidden() {
            ui::editor::flush_editor_save(&st_v);
        } else {
            let s = st_v.clone();
            spawn_local(async move { sync_from_cloud_once(&s).await });
        }
    });
    let st_f = state.clone();
    let last_focus_ms = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    dom::on_event(dom::window().as_ref(), "focus", move |_| {
        let now = now_ms();
        if now.saturating_sub(last_focus_ms.get()) < 3_000 {
            return;
        }
        last_focus_ms.set(now);
        let busy = {
            let s = st_f.borrow();
            s.restore_busy || s.editor_save_timer.is_some() || (s.active_view == ActiveView::Editor && s.editor_dirty)
        };
        if !busy {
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

fn register_service_worker(state: &SharedState) {
    if state.borrow().is_desktop {
        return;
    }
    let proto = dom::window().location().protocol().unwrap_or_default();
    if proto != "http:" && proto != "https:" {
        return;
    }
    let sw = dom::window().navigator().service_worker();
    spawn_local(async move {
        let _ = JsFuture::from(sw.register("service-worker.js")).await;
    });
}
